use dmstudio_data::{AppDataPaths, CatalogProvider, OsCredentialStore, Registry, UserSettings};
use dmstudio_resolver::{estimate_fit, parse_measured_profiles, FitProfile, FitQuery, FitResult};
use dmstudio_worker::backend::Backend;
use dmstudio_worker::supervisor::{file_sha256, WorkerConfig, WorkerSupervisor};
use serde::Serialize;
use std::path::PathBuf;
use std::time::Duration;
use tauri::{Manager, State};

mod hardware;

const API_VERSION: &str = "1.0";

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
        ],
    }
}

struct StorageState {
    registry: Registry,
    credentials: OsCredentialStore,
    recovery_backup: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct DataRecoveryStatus {
    recovered: bool,
    backup_path: Option<String>,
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
            app.manage(StorageState {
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
            get_data_recovery_status
        ])
        .run(tauri::generate_context!())
        .expect("error while running DM Studio");
}

#[cfg(test)]
mod tests {
    use super::{core_capabilities, core_status, ServiceState, API_VERSION};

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
                "data.recovery"
            ]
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
