use dmstudio_data::{
    AppDataPaths, CatalogProvider, ComponentStore, DownloadPhase, DownloadSpec, OsCredentialStore,
    RegisteredComponent, Registry, StoredComponent, UserSettings,
};
use dmstudio_resolver::{
    estimate_fit, parse_measured_profiles, parse_recipe, plan_catalog_dependencies,
    plan_dependencies, Architecture, DependencyPlan, DependencyPlanStatus, DependencyStatus,
    DetectionOutcome, FitProfile, FitQuery, FitResult, LocalCompatibility, LocalComponent, Recipe,
    RecipeStatus, SourceReference,
};
use dmstudio_worker::backend::Backend;
use dmstudio_worker::supervisor::{file_sha256, WorkerConfig, WorkerSupervisor};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};

mod hardware;

const API_VERSION: &str = "1.0";
const DEPENDENCY_PROGRESS_EVENT: &str = "dependency-download-progress";
const PROGRESS_EVENT_INTERVAL: Duration = Duration::from_millis(250);

/// Recipes compiled into the app. Remote recipe updates stay gated until
/// DMS-029 implements index signing and rollback.
const BUNDLED_RECIPES: &[&str] = &[include_str!(
    "../../../../recipes/stable-diffusion-1-5.yaml"
)];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ServiceHealth {
    state: ServiceState,
    message: Option<&'static str>,
    recovery: Option<&'static str>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
enum ServiceState {
    Available,
    Unavailable,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct CoreStatus {
    api_version: &'static str,
    core: ServiceHealth,
    worker: ServiceHealth,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct CoreCapabilities {
    api_version: &'static str,
    capabilities: Vec<&'static str>,
}

fn core_status(worker_available: bool) -> CoreStatus {
    CoreStatus {
        api_version: API_VERSION,
        core: ServiceHealth {
            state: ServiceState::Available,
            message: None,
            recovery: None,
        },
        worker: ServiceHealth {
            state: if worker_available {
                ServiceState::Available
            } else {
                ServiceState::Unavailable
            },
            message: if worker_available {
                Some("The local inference worker is configured.")
            } else {
                Some("The local inference worker is not installed or configured.")
            },
            recovery: if worker_available {
                None
            } else {
                Some("Configure the local worker and native bridge to enable generation.")
            },
        },
    }
}

fn core_capabilities() -> CoreCapabilities {
    CoreCapabilities {
        api_version: API_VERSION,
        capabilities: vec![
            "core.health",
            "core.capabilities",
            "hardware.fit",
            "settings.read",
            "settings.write",
            "catalog.credentials",
            "data.recovery",
            "model.catalog.list",
            "model.dependencies.plan",
            "model.dependencies.download",
        ],
    }
}

struct StorageState {
    registry: Registry,
    component_store: ComponentStore,
    credentials: OsCredentialStore,
    recovery_backup: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct DataRecoveryStatus {
    recovered: bool,
    backup_path: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct DependencyPlanResponse {
    api_version: &'static str,
    plan: DependencyPlan,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct DependencyDownloadResponse {
    api_version: &'static str,
    downloaded: Vec<StoredComponent>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct CatalogRecipe {
    id: String,
    revision: u64,
    display_name: String,
    status: RecipeStatus,
    architecture: Architecture,
    license_hint: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct CatalogRecipesResponse {
    api_version: &'static str,
    recipes: Vec<CatalogRecipe>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct DependencyDownloadProgress {
    requirement_id: String,
    phase: DownloadPhase,
    received_bytes: u64,
    total_bytes: Option<u64>,
}

#[derive(Default)]
struct DownloadGate(AtomicBool);

struct DownloadPermit<'a>(&'a AtomicBool);

impl DownloadGate {
    fn acquire(&self) -> Result<DownloadPermit<'_>, String> {
        self.0
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map(|_| DownloadPermit(&self.0))
            .map_err(|_| "Another dependency download is already in progress.".to_owned())
    }
}

impl Drop for DownloadPermit<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

struct BundledRecipe {
    yaml: &'static str,
    recipe: Recipe,
}

fn bundled_recipes() -> Result<Vec<BundledRecipe>, String> {
    BUNDLED_RECIPES
        .iter()
        .map(|yaml| {
            parse_recipe(yaml)
                .map(|recipe| BundledRecipe { yaml, recipe })
                .map_err(|error| format!("Bundled recipe is invalid: {error}"))
        })
        .collect()
}

fn bundled_recipe(recipe_id: &str) -> Result<BundledRecipe, String> {
    bundled_recipes()?
        .into_iter()
        .find(|bundled| bundled.recipe.id == recipe_id)
        .ok_or_else(|| format!("Unknown catalog recipe: {recipe_id}"))
}

fn plan_for(
    recipe: &Recipe,
    detection: Option<&DetectionOutcome>,
    local_inventory: &[LocalComponent],
) -> DependencyPlan {
    match detection {
        Some(detection) => plan_dependencies(recipe, detection, local_inventory),
        None => plan_catalog_dependencies(recipe, local_inventory),
    }
}

#[tauri::command]
fn get_user_settings(storage: State<'_, StorageState>) -> Result<UserSettings, String> {
    storage
        .registry
        .get_settings()
        .map_err(|error| error.to_string())
}

#[tauri::command]
fn set_user_settings(
    settings: UserSettings,
    storage: State<'_, StorageState>,
) -> Result<(), String> {
    storage
        .registry
        .set_settings(&settings)
        .map_err(|error| error.to_string())
}

#[tauri::command]
fn store_catalog_credential(
    provider: String,
    credential: String,
    storage: State<'_, StorageState>,
) -> Result<(), String> {
    if credential.is_empty() {
        return Err("Catalog credential must not be empty.".to_owned());
    }
    let provider = CatalogProvider::parse(&provider).map_err(|error| error.to_string())?;
    storage
        .credentials
        .set(provider, &credential)
        .map_err(|error| error.to_string())
}

#[tauri::command]
fn remove_catalog_credential(
    provider: String,
    storage: State<'_, StorageState>,
) -> Result<(), String> {
    let provider = CatalogProvider::parse(&provider).map_err(|error| error.to_string())?;
    storage
        .credentials
        .remove(provider)
        .map_err(|error| error.to_string())
}

#[tauri::command]
fn get_data_recovery_status(storage: State<'_, StorageState>) -> DataRecoveryStatus {
    DataRecoveryStatus {
        recovered: storage.recovery_backup.is_some(),
        backup_path: storage.recovery_backup.clone(),
    }
}

#[tauri::command]
fn list_catalog_recipes() -> Result<CatalogRecipesResponse, String> {
    Ok(CatalogRecipesResponse {
        api_version: API_VERSION,
        recipes: bundled_recipes()?
            .into_iter()
            .map(|bundled| CatalogRecipe {
                id: bundled.recipe.id,
                revision: bundled.recipe.revision,
                display_name: bundled.recipe.display_name,
                status: bundled.recipe.status,
                architecture: bundled.recipe.architecture,
                license_hint: bundled.recipe.license_hint,
            })
            .collect(),
    })
}

#[tauri::command]
fn get_dependency_plan(
    recipe_id: String,
    detection: Option<DetectionOutcome>,
    storage: State<'_, StorageState>,
) -> Result<DependencyPlanResponse, String> {
    let bundled = bundled_recipe(&recipe_id)?;
    let records = storage
        .registry
        .list_components()
        .map_err(|error| error.to_string())?;
    let local_inventory = local_components(records)?;
    Ok(DependencyPlanResponse {
        api_version: API_VERSION,
        plan: plan_for(&bundled.recipe, detection.as_ref(), &local_inventory),
    })
}

#[tauri::command]
async fn confirm_dependency_download(
    app: AppHandle,
    recipe_id: String,
    detection: Option<DetectionOutcome>,
    approved_plan: DependencyPlan,
    confirmed: bool,
    storage: State<'_, StorageState>,
) -> Result<DependencyDownloadResponse, String> {
    if !confirmed {
        return Err("Explicit confirmation is required before downloading components.".to_owned());
    }

    let bundled = bundled_recipe(&recipe_id)?;
    let records = storage
        .registry
        .list_components()
        .map_err(|error| error.to_string())?;
    let current_plan = plan_for(
        &bundled.recipe,
        detection.as_ref(),
        &local_components(records)?,
    );
    validate_dependency_approval(&current_plan, &approved_plan, confirmed)?;

    let registry = storage.registry.clone();
    let component_store = storage.component_store.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let gate = app.state::<DownloadGate>();
        let _permit = gate.acquire()?;
        let latest_components = registry
            .list_components()
            .map_err(|error| error.to_string())?;
        let latest_plan = plan_for(
            &bundled.recipe,
            detection.as_ref(),
            &local_components(latest_components)?,
        );
        validate_dependency_approval(&latest_plan, &approved_plan, true)?;
        let downloaded = download_planned_components(
            bundled.yaml,
            &bundled.recipe,
            &latest_plan,
            &registry,
            &component_store,
            |progress| {
                let _ = app.emit(DEPENDENCY_PROGRESS_EVENT, progress);
            },
        )?;
        Ok(DependencyDownloadResponse {
            api_version: API_VERSION,
            downloaded,
        })
    })
    .await
    .map_err(|error| format!("Dependency download task failed: {error}"))?
}

fn validate_dependency_approval(
    current: &DependencyPlan,
    approved: &DependencyPlan,
    confirmed: bool,
) -> Result<(), String> {
    if !confirmed {
        return Err("Explicit confirmation is required before downloading components.".to_owned());
    }
    if current != approved {
        return Err(
            "The dependency plan changed; review the current plan before confirming downloads."
                .to_owned(),
        );
    }
    if current.status == DependencyPlanStatus::NeedsResolution {
        return Err(format!(
            "Cannot download unresolved dependencies: {}",
            current.unresolved.join("; ")
        ));
    }
    Ok(())
}

fn local_components(records: Vec<RegisteredComponent>) -> Result<Vec<LocalComponent>, String> {
    let mut components = Vec::new();
    for record in records {
        let Some(role) = record.role.as_deref() else {
            continue;
        };
        let role = match role {
            "checkpoint" => dmstudio_resolver::DependencyRole::Checkpoint,
            "diffusion-model" => dmstudio_resolver::DependencyRole::DiffusionModel,
            "text-encoder" => dmstudio_resolver::DependencyRole::TextEncoder,
            "vae" => dmstudio_resolver::DependencyRole::Vae,
            _ => return Err(format!("Unsupported local component role: {role}")),
        };
        let compatibility = match record.compatibility_status.as_deref() {
            Some("verified") => LocalCompatibility::Verified,
            Some("uncertain") | None => LocalCompatibility::Uncertain,
            Some(status) => {
                return Err(format!(
                    "Unsupported local component compatibility status: {status}"
                ));
            }
        };
        components.push(LocalComponent {
            sha256: record.sha256.clone(),
            role,
            size_bytes: record.size_bytes,
            source: source_from_registered_component(&record),
            compatibility,
        });
    }
    Ok(components)
}

fn source_from_registered_component(record: &RegisteredComponent) -> Option<SourceReference> {
    let source_uri = record.source_uri.as_deref()?;
    let source = source_uri.strip_prefix("https://huggingface.co/")?;
    let (repo_id, remainder) = source.split_once("/resolve/")?;
    let (uri_revision, file) = remainder.split_once('/')?;
    let revision = record
        .source_revision
        .as_deref()
        .filter(|revision| revision == &uri_revision)
        .filter(|revision| {
            revision.len() == 40 && revision.bytes().all(|byte| byte.is_ascii_hexdigit())
        })
        .map(str::to_owned);
    Some(SourceReference::HuggingFace {
        repo_id: repo_id.to_owned(),
        file: file.to_owned(),
        revision,
        sha256: None,
    })
}

fn download_planned_components(
    recipe_yaml: &str,
    recipe: &Recipe,
    plan: &DependencyPlan,
    registry: &Registry,
    component_store: &ComponentStore,
    mut report: impl FnMut(DependencyDownloadProgress),
) -> Result<Vec<StoredComponent>, String> {
    let recipe_revision = registry
        .register_recipe_revision(&recipe.id, recipe.revision, recipe_yaml, "bundled")
        .map_err(|error| error.to_string())?;
    let mut downloaded = Vec::new();
    for planned in &plan.components {
        if planned.status != DependencyStatus::Downloadable {
            continue;
        }
        let requirement = recipe
            .dependencies
            .iter()
            .find(|requirement| requirement.id == planned.requirement_id)
            .ok_or_else(|| {
                format!(
                    "The approved dependency {} is no longer present in the recipe.",
                    planned.requirement_id
                )
            })?;
        let Some(SourceReference::HuggingFace {
            repo_id,
            file,
            revision,
            sha256,
        }) = requirement.source.as_ref()
        else {
            return Err(format!(
                "Dependency {} has no supported download source.",
                requirement.id
            ));
        };
        let source_revision = revision.as_deref().unwrap_or("main");
        let spec = DownloadSpec {
            source_uri: hugging_face_resolve_url(repo_id, source_revision, file),
            source_type: "huggingface".to_owned(),
            revision: Some(source_revision.to_owned()),
            license: recipe.license_hint.clone(),
            expected_sha256: sha256.clone(),
            format: file.rsplit('.').next().map(str::to_ascii_lowercase),
        };
        let mut last_report: Option<Instant> = None;
        let mut last_phase = None;
        let stored = component_store
            .download(&spec, |progress| {
                let finished = progress.total_bytes == Some(progress.received_bytes);
                if last_phase != Some(progress.phase)
                    || finished
                    || last_report.is_none_or(|last| last.elapsed() >= PROGRESS_EVENT_INTERVAL)
                {
                    last_phase = Some(progress.phase);
                    last_report = Some(Instant::now());
                    report(DependencyDownloadProgress {
                        requirement_id: requirement.id.clone(),
                        phase: progress.phase,
                        received_bytes: progress.received_bytes,
                        total_bytes: progress.total_bytes.or(requirement.size_bytes),
                    });
                }
            })
            .map_err(|error| format!("{}: {error}", requirement.id))?;
        let compatibility = if sha256.is_some() || revision.is_some() {
            "verified"
        } else {
            "uncertain"
        };
        component_store
            .associate_recipe_component(
                &recipe_revision,
                &stored,
                requirement.role.as_str(),
                compatibility,
            )
            .map_err(|error| error.to_string())?;
        downloaded.push(stored);
    }
    Ok(downloaded)
}

fn hugging_face_resolve_url(repo_id: &str, revision: &str, file: &str) -> String {
    let encoded_file = file
        .split('/')
        .map(|part| {
            part.bytes()
                .map(|byte| {
                    if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
                        char::from(byte).to_string()
                    } else {
                        format!("%{byte:02X}")
                    }
                })
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("/");
    format!("https://huggingface.co/{repo_id}/resolve/{revision}/{encoded_file}")
}

#[tauri::command]
fn get_core_status(worker: State<'_, WorkerSupervisor>) -> CoreStatus {
    core_status(worker.is_configured())
}

#[tauri::command]
fn get_capabilities() -> CoreCapabilities {
    core_capabilities()
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct HardwareFitResponse {
    api_version: &'static str,
    hardware: hardware::HardwareReport,
    fit: FitResult,
    reference: FitQuery,
}

struct FitRuntime {
    bridge_library: Option<PathBuf>,
}

#[tauri::command]
fn get_hardware_fit(
    query: Option<FitQuery>,
    runtime: State<'_, FitRuntime>,
) -> Result<HardwareFitResponse, String> {
    let profiles = measured_fit_profiles()?;
    let reference = query.unwrap_or_else(|| {
        let profile = &profiles[0];
        FitQuery {
            recipe_id: profile.recipe_id.clone(),
            quantization: profile.quantization.clone(),
            width: profile.width,
            height: profile.height,
            workload: profile.workload.clone(),
        }
    });
    let hardware = hardware::detect_hardware();
    let bridge_digest = runtime
        .bridge_library
        .as_deref()
        .map(file_sha256)
        .transpose()
        .map_err(|error| format!("Cannot verify the configured reference bridge: {error}"));
    let bridge_digest = bridge_digest.and_then(|digest| {
        digest.ok_or_else(|| "No native bridge is configured for the reference check.".to_owned())
    });
    let fit = reference_fit(
        &reference,
        &hardware.snapshot,
        &profiles,
        bridge_digest.as_deref().map_err(String::as_str),
    );
    Ok(HardwareFitResponse {
        api_version: API_VERSION,
        hardware,
        fit,
        reference,
    })
}

fn reference_fit(
    query: &FitQuery,
    hardware: &dmstudio_resolver::HardwareSnapshot,
    profiles: &[FitProfile],
    bridge_digest: Result<&str, &str>,
) -> FitResult {
    let verified = query.workload.as_ref().is_some_and(|identity| {
        bridge_digest.is_ok_and(|digest| digest == identity.bridge_sha256)
            && identity.execution_policy == dmstudio_worker::supervisor::EXECUTION_POLICY
            && Backend::for_current_platform()
                .is_ok_and(|backend| backend.as_str() == identity.backend)
    });
    let mut fit = estimate_fit(query, hardware, if verified { profiles } else { &[] });
    if !verified {
        fit.limitations.push(match bridge_digest {
            Err(error) => error.to_owned(),
            Ok(_) => "The configured native build or execution policy does not match the reference workload.".to_owned(),
        });
    }
    fit.limitations.push("Reference memory forecast only: no local model has been selected or verified by this panel. It does not rate arbitrary models or settings.".to_owned());
    fit
}

fn measured_fit_profiles() -> Result<Vec<FitProfile>, String> {
    let profiles = parse_measured_profiles(include_str!(
        "../../../../crates/dmstudio-resolver/profiles/measured-v1.json"
    ))?;
    if profiles.is_empty() {
        return Err("The reference profile registry is empty.".to_owned());
    }
    Ok(profiles)
}

pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let paths =
                AppDataPaths::create(app.path().app_data_dir()?, app.path().app_cache_dir()?)?;
            let registry = Registry::open(paths.registry_path())?;
            let recovery_backup = registry
                .recovery_backup()
                .map(|path| path.to_string_lossy().into_owned());
            app.manage(DownloadGate::default());
            app.manage(StorageState {
                component_store: ComponentStore::open(&paths, registry.clone())?,
                registry,
                credentials: OsCredentialStore::default(),
                recovery_backup,
            });

            let resource_dir = app.path().resource_dir()?;
            let executable_name = if cfg!(windows) {
                "dmstudio-inference-worker.exe"
            } else {
                "dmstudio-inference-worker"
            };
            let executable = if cfg!(debug_assertions) {
                std::env::current_exe()?.with_file_name(executable_name)
            } else {
                resource_dir.join(executable_name)
            };
            let bridge_name = if cfg!(target_os = "macos") {
                "libdmstudio-sdcpp-bridge.dylib"
            } else if cfg!(windows) {
                "dmstudio-sdcpp-bridge.dll"
            } else {
                "libdmstudio-sdcpp-bridge.so"
            };
            let bridge_library = std::env::var_os("DMS_SD_BRIDGE")
                .map(PathBuf::from)
                .or_else(|| Some(resource_dir.join(bridge_name)));
            let backend = Backend::for_current_platform().unwrap_or(Backend::Metal);
            app.manage(FitRuntime {
                bridge_library: bridge_library.clone(),
            });
            app.manage(WorkerSupervisor::new(WorkerConfig {
                executable,
                arguments: Vec::new(),
                environment: Vec::new(),
                bridge_library,
                backend,
                startup_timeout: Duration::from_secs(10),
                request_timeout: Duration::from_secs(60 * 60),
                idle_ttl: Duration::from_secs(10 * 60),
            }));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_core_status,
            get_capabilities,
            get_hardware_fit,
            get_user_settings,
            set_user_settings,
            store_catalog_credential,
            remove_catalog_credential,
            get_data_recovery_status,
            list_catalog_recipes,
            get_dependency_plan,
            confirm_dependency_download
        ])
        .run(tauri::generate_context!())
        .expect("error while running DM Studio");
}

#[cfg(test)]
mod tests {
    use super::{
        bundled_recipe, bundled_recipes, core_capabilities, core_status, hugging_face_resolve_url,
        plan_for, validate_dependency_approval, DownloadGate, ServiceState, API_VERSION,
    };
    use dmstudio_resolver::{Architecture, DependencyPlan, DependencyPlanStatus};

    #[test]
    fn reports_core_health_and_unavailable_worker_with_recovery_guidance() {
        let status = core_status(false);

        assert_eq!(status.api_version, API_VERSION);
        assert_eq!(status.core.state, ServiceState::Available);
        assert_eq!(status.worker.state, ServiceState::Unavailable);
        assert!(status.worker.message.is_some());
        assert!(status.worker.recovery.is_some());
    }

    #[test]
    fn reports_a_configured_worker_without_claiming_generation_capabilities() {
        let status = core_status(true);

        assert_eq!(status.worker.state, ServiceState::Available);
        assert_eq!(
            status.worker.message,
            Some("The local inference worker is configured.")
        );
        assert_eq!(status.worker.recovery, None);
    }

    #[test]
    fn advertises_implemented_core_and_hardware_capabilities() {
        let capabilities = core_capabilities();

        assert_eq!(capabilities.api_version, API_VERSION);
        assert_eq!(
            capabilities.capabilities,
            [
                "core.health",
                "core.capabilities",
                "hardware.fit",
                "settings.read",
                "settings.write",
                "catalog.credentials",
                "data.recovery",
                "model.catalog.list",
                "model.dependencies.plan",
                "model.dependencies.download"
            ]
        );
    }

    #[test]
    fn dependency_download_requires_confirmation_and_the_unchanged_reviewed_plan() {
        let plan = DependencyPlan {
            recipe_id: "sd15".to_owned(),
            recipe_revision: 1,
            architecture: Architecture::StableDiffusion15,
            status: DependencyPlanStatus::ReadyToDownload,
            components: Vec::new(),
            unresolved: Vec::new(),
        };
        assert!(validate_dependency_approval(&plan, &plan, true).is_ok());
        assert!(validate_dependency_approval(&plan, &plan, false)
            .unwrap_err()
            .contains("Explicit confirmation"));

        let mut stale = plan.clone();
        stale.recipe_revision = 2;
        assert!(validate_dependency_approval(&plan, &stale, true)
            .unwrap_err()
            .contains("plan changed"));

        let mut unresolved = plan.clone();
        unresolved.status = DependencyPlanStatus::NeedsResolution;
        unresolved.unresolved = vec!["source missing".to_owned()];
        assert!(validate_dependency_approval(&unresolved, &unresolved, true)
            .unwrap_err()
            .contains("source missing"));
    }

    #[test]
    fn bundled_catalog_recipes_parse_and_plan_without_a_detected_model() {
        let recipes = bundled_recipes().unwrap();
        assert!(recipes
            .iter()
            .any(|bundled| bundled.recipe.id == "stable-diffusion-1-5"));
        let sd15 = bundled_recipe("stable-diffusion-1-5").unwrap();
        let plan = plan_for(&sd15.recipe, None, &[]);
        assert_eq!(plan.status, DependencyPlanStatus::ReadyToDownload);
        assert!(bundled_recipe("unknown-recipe")
            .err()
            .unwrap()
            .contains("Unknown catalog recipe"));
    }

    #[test]
    fn allows_only_one_dependency_download_at_a_time() {
        let gate = DownloadGate::default();
        let permit = gate.acquire().unwrap();
        assert!(gate
            .acquire()
            .err()
            .unwrap()
            .contains("already in progress"));
        drop(permit);
        assert!(gate.acquire().is_ok());
    }

    #[test]
    fn encodes_hugging_face_file_paths_without_changing_path_segments() {
        assert_eq!(
            hugging_face_resolve_url("owner/model", "revision", "sub dir/model#.safetensors"),
            "https://huggingface.co/owner/model/resolve/revision/sub%20dir/model%23.safetensors"
        );
    }

    #[test]
    fn generic_queries_cannot_claim_the_reference_workload() {
        let profiles = super::measured_fit_profiles().unwrap();
        let query = dmstudio_resolver::FitQuery {
            recipe_id: "stable-diffusion-1-5".to_owned(),
            quantization: None,
            width: 512,
            height: 512,
            workload: None,
        };
        let hardware = super::hardware::detect_hardware();
        let fit = super::reference_fit(&query, &hardware.snapshot, &profiles, Ok("unverified"));
        assert_eq!(fit.status, dmstudio_resolver::FitStatus::Unknown);
        assert!(fit.peak_memory.is_none());
    }

    #[test]
    fn reference_requires_the_verified_native_build_and_current_capacity() {
        use dmstudio_resolver::{FitQuery, FitStatus, GpuMemory, GpuMemoryKind, HardwareSnapshot};
        let profiles = super::measured_fit_profiles().unwrap();
        let profile = &profiles[0];
        let query = FitQuery {
            recipe_id: profile.recipe_id.clone(),
            quantization: profile.quantization.clone(),
            width: profile.width,
            height: profile.height,
            workload: profile.workload.clone(),
        };
        let mut hardware = HardwareSnapshot {
            hardware_key: Some(profile.hardware_key.clone()),
            system_total_bytes: profile.system_total_bytes,
            system_used_bytes: Some(0),
            system_available_bytes: profile.system_total_bytes,
            gpu: Some(GpuMemory {
                vendor: None,
                model: None,
                kind: GpuMemoryKind::Unified,
                total_bytes: None,
                available_bytes: None,
                working_set_limit_bytes: profile.system_total_bytes,
            }),
        };
        let digest = &query.workload.as_ref().unwrap().bridge_sha256;
        let fit = super::reference_fit(&query, &hardware, &profiles, Ok(digest));
        if cfg!(target_os = "macos") {
            assert_eq!(fit.status, FitStatus::Fits);
            assert_eq!(
                fit.peak_memory.unwrap().shared_budget_bytes,
                Some(7 * 1024u64.pow(3))
            );
        } else {
            assert_eq!(fit.status, FitStatus::Unknown);
        }
        for digest in [Ok("different-build"), Err("cannot read native bridge")] {
            let fit = super::reference_fit(&query, &hardware, &profiles, digest);
            assert_eq!(fit.status, FitStatus::Unknown);
            assert!(fit.peak_memory.is_none());
        }
        hardware.system_available_bytes = Some(0);
        assert_eq!(
            super::reference_fit(&query, &hardware, &profiles, Ok(digest)).status,
            FitStatus::Unknown
        );
    }
}
