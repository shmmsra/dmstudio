use dmstudio_data::{
    AppDataPaths, BookmarkKind, CatalogCredentialStore, CatalogProvider, CivitaiClient,
    CivitaiFile, CivitaiModel, CivitaiModelKind, CivitaiVersionExamples, ComponentStore, DataError,
    DownloadCancellation, DownloadJob, DownloadJobKind, DownloadJobStatus, DownloadPhase,
    DownloadProgress, DownloadSpec, FileRemovalReview, HuggingFaceClient, HuggingFaceModel,
    LocalImportRecord, McpCredentialStore, ModelBookmark, ModelBookmarks, PartialDownload,
    RegisteredComponent, Registry, StoredComponent, UserSettings, CIVITAI_SOURCE_TYPE,
};
use dmstudio_resolver::{
    detect_gguf_header_with, detect_lora_safetensors_header, detect_safetensors_header_with,
    estimate_fit, file_usability, parse_measured_profiles, parse_model_family, parse_recipe,
    plan_catalog_dependencies, plan_dependencies, Architecture, ComponentRole, Confidence,
    DependencyPlan, DependencyPlanStatus, DependencyRole, DependencyStatus, DetectionOutcome,
    DetectionProfile, FileUsability, FitProfile, FitQuery, FitResult, GatedAccess,
    LocalCompatibility, LocalComponent, LoraDetection, LoraDetectionOutcome, ModelFamily, Recipe,
    RecipeStatus, SourceReference,
};
use dmstudio_worker::backend::Backend;
use dmstudio_worker::supervisor::{file_sha256, WorkerConfig, WorkerSupervisor};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_opener::OpenerExt;

#[cfg(test)]
mod app_path_parity;
#[cfg(test)]
mod flux_app_path;
mod gallery;
mod generation;
mod hardware;
#[cfg(test)]
mod image_to_image_app_path;
#[cfg(all(test, target_os = "macos"))]
mod inpainting_app_path;
mod loaded_models;
mod logging;
#[cfg(all(test, target_os = "macos"))]
mod lora_app_path;
mod mcp;
#[cfg(all(test, target_os = "macos"))]
mod model_families_app_path;
#[cfg(test)]
mod sdxl_app_path;

const API_VERSION: &str = "1.0";
/// The worker stops, freeing every loaded model, after this long unused.
const WORKER_IDLE_TTL: Duration = Duration::from_secs(10 * 60);
const DOWNLOAD_QUEUE_EVENT: &str = "download-queue-changed";
const PROGRESS_EVENT_INTERVAL: Duration = Duration::from_millis(250);

/// Recipes compiled into the app, pinned by `recipes/index.lock.json`
/// (DMS-029, ADR-023). The app accepts no remote or imported recipes until a
/// signed recipe index exists (DMS-019).
const BUNDLED_RECIPES: &[&str] = &[
    include_str!("../../../../recipes/stable-diffusion-1-5.yaml"),
    include_str!("../../../../recipes/stable-diffusion-xl.yaml"),
    include_str!("../../../../recipes/flux-1-schnell.yaml"),
    include_str!("../../../../recipes/stable-diffusion-1-5-stickers.yaml"),
    include_str!("../../../../recipes/stable-diffusion-xl-pixel-art.yaml"),
    include_str!("../../../../recipes/stable-diffusion-xl-inpainting.yaml"),
    include_str!("../../../../recipes/moss-image-base.yaml"),
    include_str!("../../../../recipes/moss-image-sft.yaml"),
    include_str!("../../../../recipes/krea-2-raw.yaml"),
    include_str!("../../../../recipes/krea-2-turbo.yaml"),
    include_str!("../../../../recipes/qwen-image.yaml"),
    include_str!("../../../../recipes/qwen-image-2-1.yaml"),
    include_str!("../../../../recipes/qwen-image-2-1-turbo.yaml"),
    include_str!("../../../../recipes/qwen-image-2-1-edit.yaml"),
    include_str!("../../../../recipes/qwen-image-2-1-turbo-edit.yaml"),
];

/// Per-family generation settings cards compiled into the app (DMS-043),
/// pinned by the same recipe lock.
const BUNDLED_FAMILIES: &[&str] = &[
    include_str!("../../../../recipes/families/stable-diffusion-1-5.yaml"),
    include_str!("../../../../recipes/families/stable-diffusion-xl.yaml"),
    include_str!("../../../../recipes/families/flux-1.yaml"),
    include_str!("../../../../recipes/families/moss-image.yaml"),
    include_str!("../../../../recipes/families/krea-2.yaml"),
    include_str!("../../../../recipes/families/qwen-image.yaml"),
    include_str!("../../../../recipes/families/qwen-image-2-1.yaml"),
];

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
            "hardware.estimate",
            "settings.read",
            "settings.write",
            "catalog.credentials",
            "diagnostics.local",
            "data.recovery",
            "model.catalog.list",
            "model.bookmarks",
            "model.catalog.huggingface.search",
            "model.catalog.huggingface.details",
            "model.catalog.huggingface.description",
            "model.catalog.huggingface.inspect",
            "model.catalog.huggingface.download",
            "model.catalog.civitai.search",
            "model.catalog.civitai.details",
            "model.catalog.civitai.inspect",
            "model.catalog.civitai.download",
            "model.local.import",
            "model.dependencies.plan",
            "model.dependencies.download",
            "generation.text_to_image",
            "generation.gallery",
        ],
    }
}

struct StorageState {
    registry: Registry,
    component_store: ComponentStore,
    credentials: CatalogCredentialStore,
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
    license_hint: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct DownloadJobResponse {
    api_version: &'static str,
    job: DownloadQueueProgress,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct DownloadJobsResponse {
    api_version: &'static str,
    jobs: Vec<DownloadQueueProgress>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct DownloadQueueProgress {
    #[serde(flatten)]
    job: DownloadJob,
    source: DownloadSource,
}

#[derive(Debug, Clone, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "lowercase",
    rename_all_fields = "camelCase"
)]
enum DownloadSource {
    Huggingface {
        model_id: String,
        revision: String,
        file_path: String,
        sha256: String,
    },
    Civitai {
        model_id: String,
        version_id: u64,
        file_id: u64,
        sha256: String,
    },
    Recipe {
        recipe_id: String,
    },
}

impl TryFrom<DownloadJob> for DownloadQueueProgress {
    type Error = String;

    fn try_from(job: DownloadJob) -> Result<Self, Self::Error> {
        let payload = serde_json::from_str::<DownloadJobPayload>(&job.payload_json)
            .map_err(|error| format!("Cannot read download source identity: {error}"))?;
        let source = match payload {
            DownloadJobPayload::HuggingFaceFile {
                repo_id,
                file_path,
                revision,
                sha256,
            } => DownloadSource::Huggingface {
                model_id: repo_id,
                file_path,
                revision,
                sha256,
            },
            DownloadJobPayload::CivitaiFile {
                model_id,
                version_id,
                file_id,
                sha256,
                ..
            } => DownloadSource::Civitai {
                model_id: model_id.to_string(),
                version_id,
                file_id,
                sha256,
            },
            DownloadJobPayload::Recipe { recipe_id, .. } => DownloadSource::Recipe { recipe_id },
        };
        Ok(Self { job, source })
    }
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
    loras: Vec<RecipeLora>,
    sample_prompts: Vec<RecipeSamplePrompt>,
    gated_access: Option<CatalogGatedAccess>,
}

/// The license page a gated setup links to; the pinned verification file stays
/// in the backend.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct CatalogGatedAccess {
    license_name: String,
    repo_id: String,
}

/// A LoRA a setup ships and applies by default (DMS-020).
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RecipeLora {
    pub(crate) sha256: String,
    pub(crate) display_name: String,
    pub(crate) weight: f32,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RecipeSamplePrompt {
    pub(crate) prompt: String,
    pub(crate) negative_prompt: Option<String>,
}

/// The pinned LoRAs a recipe applies by default, in declaration order.
pub(crate) fn recipe_loras(recipe: &Recipe) -> Vec<RecipeLora> {
    recipe
        .dependencies
        .iter()
        .filter(|dependency| dependency.role == DependencyRole::Lora)
        .filter_map(|dependency| {
            let Some(SourceReference::HuggingFace {
                file,
                sha256: Some(sha256),
                ..
            }) = &dependency.source
            else {
                return None;
            };
            Some(RecipeLora {
                sha256: sha256.to_ascii_lowercase(),
                display_name: file.rsplit('/').next().unwrap_or(file).to_owned(),
                weight: dependency.default_weight?,
            })
        })
        .collect()
}

pub(crate) fn recipe_sample_prompts(recipe: &Recipe) -> Vec<RecipeSamplePrompt> {
    recipe
        .sample_prompts
        .iter()
        .map(|sample| RecipeSamplePrompt {
            prompt: sample.prompt.clone(),
            negative_prompt: sample.negative_prompt.clone(),
        })
        .collect()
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
struct DownloadGate {
    busy: AtomicBool,
    active: Mutex<Option<Arc<ActiveTransfer>>>,
}

struct ActiveTransfer {
    partial: PartialDownload,
    cancellation: Arc<DownloadCancellation>,
    received: AtomicU64,
    total: AtomicU64,
    phase: AtomicU8,
}

struct DownloadPermit<'a>(&'a DownloadGate);

impl DownloadGate {
    fn acquire(&self) -> Result<DownloadPermit<'_>, String> {
        self.busy
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map(|_| DownloadPermit(self))
            .map_err(|_| "Another model file operation is already in progress. Wait for it before changing files.".to_owned())
    }

    fn active(&self) -> Result<Option<Arc<ActiveTransfer>>, String> {
        self.active
            .lock()
            .map(|active| active.clone())
            .map_err(|_| {
                "Download state is unavailable. Restart the app before changing files.".to_owned()
            })
    }

    fn track(
        &self,
        partial: PartialDownload,
        cancellation: Arc<DownloadCancellation>,
    ) -> Result<Arc<ActiveTransfer>, String> {
        let active = Arc::new(ActiveTransfer {
            partial,
            cancellation,
            received: AtomicU64::new(0),
            total: AtomicU64::new(0),
            phase: AtomicU8::new(0),
        });
        *self
            .active
            .lock()
            .map_err(|_| "Download state is unavailable.".to_owned())? = Some(active.clone());
        Ok(active)
    }

    fn cancel(&self, id: &str) -> Result<bool, String> {
        let active = self
            .active
            .lock()
            .map_err(|_| "Download state is unavailable.".to_owned())?;
        if let Some(active) = active.as_ref().filter(|active| active.partial.id == id) {
            active
                .cancellation
                .cancel()
                .map_err(|error| error.to_string())?;
            return Ok(true);
        }
        Ok(false)
    }
}

#[derive(Default, Clone)]
struct DownloadQueueState(Arc<DownloadQueueInner>);

#[derive(Default)]
struct DownloadQueueInner {
    running: AtomicBool,
    active: Mutex<Option<ActiveQueueJob>>,
}

struct ActiveQueueJob {
    id: String,
    cancellation: Arc<DownloadCancellation>,
}

impl Drop for DownloadPermit<'_> {
    fn drop(&mut self) {
        match self.0.active.lock() {
            Ok(mut active) => *active = None,
            Err(error) => eprintln!("Cannot clear download state: {error}"),
        }
        self.0.busy.store(false, Ordering::Release);
    }
}

impl ActiveTransfer {
    fn snapshot(&self) -> PartialDownload {
        let mut partial = self.partial.clone();
        partial.received_bytes = self.received.load(Ordering::Acquire);
        partial.total_bytes = match self.total.load(Ordering::Acquire) {
            0 => None,
            total => Some(total),
        };
        partial.state = if self.cancellation.is_cancelled() {
            "cancelling"
        } else {
            match self.phase.load(Ordering::Acquire) {
                1 => "verifying",
                2 => "saving",
                _ => "downloading",
            }
        }
        .to_owned();
        partial
    }
}

struct DownloadSession<'a> {
    gate: &'a DownloadGate,
    store: &'a ComponentStore,
    credential: Option<&'a str>,
}

impl DownloadSession<'_> {
    fn download(
        &self,
        spec: &DownloadSpec,
        cancellation: Arc<DownloadCancellation>,
        mut report: impl FnMut(DownloadProgress),
    ) -> Result<StoredComponent, String> {
        let active = self.gate.track(
            self.store
                .partial_download(spec)
                .map_err(|error| error.to_string())?,
            cancellation.clone(),
        )?;
        self.store
            .download_cancellable(spec, self.credential, &active.cancellation, |progress| {
                active
                    .received
                    .store(progress.received_bytes, Ordering::Release);
                active
                    .total
                    .store(progress.total_bytes.unwrap_or(0), Ordering::Release);
                active.phase.store(
                    match progress.phase {
                        DownloadPhase::Downloading => 0,
                        DownloadPhase::Verifying => 1,
                        DownloadPhase::Saving => 2,
                    },
                    Ordering::Release,
                );
                report(progress);
            })
            .map_err(|error| error.to_string())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
enum DownloadJobPayload {
    HuggingFaceFile {
        repo_id: String,
        file_path: String,
        revision: String,
        sha256: String,
    },
    CivitaiFile {
        model_id: u64,
        version_id: u64,
        file_id: u64,
        file_name: String,
        sha256: String,
    },
    Recipe {
        recipe_id: String,
        detection: Option<DetectionOutcome>,
        approved_plan: DependencyPlan,
    },
}

fn emit_download_job(app: &AppHandle, job: &DownloadJob) {
    match DownloadQueueProgress::try_from(job.clone()) {
        Ok(progress) => {
            if let Err(error) = app.emit(DOWNLOAD_QUEUE_EVENT, progress) {
                log::error!("Cannot emit download progress: {error}");
            }
        }
        Err(error) => log::error!("{error}"),
    }
}

fn update_download_job(
    app: &AppHandle,
    registry: &Registry,
    job: &mut DownloadJob,
    status: DownloadJobStatus,
    received_bytes: u64,
    total_bytes: Option<u64>,
    error: Option<String>,
) -> Result<(), String> {
    registry
        .set_download_job_progress(
            &job.id,
            status,
            received_bytes,
            total_bytes,
            error.as_deref(),
        )
        .map_err(|failure| failure.to_string())?;
    job.status = status;
    job.received_bytes = received_bytes;
    job.total_bytes = total_bytes;
    job.error = error;
    emit_download_job(app, job);
    Ok(())
}

fn start_download_queue(app: AppHandle) {
    let queue = app.state::<DownloadQueueState>().0.clone();
    if queue
        .running
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return;
    }
    tauri::async_runtime::spawn_blocking(move || run_download_queue(app, queue));
}

fn run_download_queue(app: AppHandle, queue: Arc<DownloadQueueInner>) {
    let storage = app.state::<StorageState>();
    let registry = storage.registry.clone();
    let component_store = storage.component_store.clone();
    let credentials = storage.credentials.clone();
    let gate = app.state::<DownloadGate>();

    loop {
        let permit = loop {
            match gate.acquire() {
                Ok(permit) => break permit,
                Err(_) => std::thread::sleep(Duration::from_millis(100)),
            }
        };
        let claimed = {
            let mut active = match queue.active.lock() {
                Ok(active) => active,
                Err(error) => {
                    eprintln!("Download queue state is unavailable: {error}");
                    queue.running.store(false, Ordering::Release);
                    return;
                }
            };
            match registry.claim_next_queued_download_job() {
                Ok(Some(job)) => {
                    let cancellation = Arc::new(DownloadCancellation::default());
                    *active = Some(ActiveQueueJob {
                        id: job.id.clone(),
                        cancellation: cancellation.clone(),
                    });
                    Some((job, cancellation))
                }
                Ok(None) => None,
                Err(error) => {
                    eprintln!("Cannot claim the next download job: {error}");
                    queue.running.store(false, Ordering::Release);
                    return;
                }
            }
        };

        let Some((mut job, cancellation)) = claimed else {
            drop(permit);
            queue.running.store(false, Ordering::Release);
            if registry
                .next_queued_download_job()
                .is_ok_and(|pending| pending.is_some())
            {
                start_download_queue(app.clone());
            }
            return;
        };
        emit_download_job(&app, &job);

        let started = Instant::now();
        logging::event("download_started");
        let result = execute_download_job(
            &app,
            &registry,
            &component_store,
            &credentials,
            &gate,
            &job,
            cancellation.clone(),
        );
        logging::elapsed("download_finished", started, result.is_ok());
        match registry
            .list_download_jobs()
            .map_err(|error| error.to_string())
        {
            Ok(jobs) => {
                if let Some(latest) = jobs.into_iter().find(|candidate| candidate.id == job.id) {
                    job = latest;
                }
            }
            Err(error) => eprintln!("Cannot read final download progress: {error}"),
        }
        match queue.active.lock() {
            Ok(mut active) => *active = None,
            Err(error) => eprintln!("Cannot clear active download job: {error}"),
        }
        let terminal = match result {
            Ok(()) => (DownloadJobStatus::Completed, None),
            Err(_) if cancellation.is_cancelled() => (
                DownloadJobStatus::Cancelled,
                Some("Download cancelled. Its partial data was deleted.".to_owned()),
            ),
            Err(error) => (DownloadJobStatus::Failed, Some(error)),
        };
        if let Err(error) = registry.set_download_job_progress(
            &job.id,
            terminal.0,
            job.received_bytes,
            job.total_bytes,
            terminal.1.as_deref(),
        ) {
            eprintln!("Cannot save download job result: {error}");
        } else {
            job.status = terminal.0;
            job.error = terminal.1;
            emit_download_job(&app, &job);
        }
        drop(permit);
    }
}

fn execute_download_job(
    app: &AppHandle,
    registry: &Registry,
    component_store: &ComponentStore,
    credentials: &CatalogCredentialStore,
    gate: &DownloadGate,
    job: &DownloadJob,
    cancellation: Arc<DownloadCancellation>,
) -> Result<(), String> {
    let payload: DownloadJobPayload = serde_json::from_str(&job.payload_json)
        .map_err(|error| format!("The saved download job is invalid: {error}"))?;
    match (job.kind, payload) {
        (
            DownloadJobKind::HuggingFaceFile,
            DownloadJobPayload::HuggingFaceFile {
                repo_id,
                file_path,
                revision,
                sha256,
            },
        ) => {
            let token = credentials
                .get_optional(CatalogProvider::HuggingFace)
                .map_err(|error| error.to_string())?;
            let model = HuggingFaceClient::new()
                .and_then(|client| client.get_model(&repo_id, token.as_deref()))
                .map_err(|error| error.to_string())?;
            if model.gated && token.is_none() {
                return Err(
                    "This model is gated. Save an authorized Hugging Face token, then retry."
                        .to_owned(),
                );
            }
            if model.revision.as_deref() != Some(revision.as_str()) {
                return Err(
                    "The Hugging Face model revision changed. Inspect the model again before retrying."
                        .to_owned(),
                );
            }
            let file = model
                .files
                .iter()
                .find(|file| file.path == file_path)
                .ok_or_else(|| {
                    "The selected file is no longer listed by Hugging Face. Inspect it again."
                        .to_owned()
                })?;
            let expected_sha256 = sha256.to_ascii_lowercase();
            if file.sha256.as_deref() != Some(expected_sha256.as_str()) {
                return Err(
                    "The selected file checksum changed or is unavailable. Inspect it again."
                        .to_owned(),
                );
            }
            let mut bookmark = hugging_face_bookmark(&model);
            bookmark.file_hashes = vec![expected_sha256.clone()];
            let spec = DownloadSpec {
                source_uri: hugging_face_resolve_url(&repo_id, &revision, &file_path),
                source_type: "huggingface".to_owned(),
                revision: Some(revision),
                license: model.license,
                expected_sha256: Some(expected_sha256),
                format: file_path.rsplit('.').next().map(str::to_ascii_lowercase),
            };
            download_catalog_file(
                app,
                registry,
                component_store,
                gate,
                job,
                &spec,
                token.as_deref(),
                &file_path,
                cancellation,
            )?;
            registry
                .bookmark_downloaded_model(&bookmark, &format!("job:{}", job.id))
                .map_err(|error| {
                    format!("File downloaded, but its model bookmark could not be saved: {error}")
                })
        }
        (
            DownloadJobKind::CivitaiFile,
            DownloadJobPayload::CivitaiFile {
                model_id,
                version_id,
                file_id,
                file_name,
                sha256,
            },
        ) => {
            let api_key = credentials
                .get_optional(CatalogProvider::Civitai)
                .map_err(|error| error.to_string())?;
            let include_mature = registry
                .get_settings()
                .map_err(|error| error.to_string())?
                .show_mature_catalog_results;
            let model = CivitaiClient::new()
                .and_then(|client| client.get_model(model_id, api_key.as_deref(), include_mature))
                .map_err(|error| error.to_string())?;
            let spec = civitai_download_spec(&model, version_id, file_id, &file_name, &sha256)?;
            registry
                .record_civitai_model_ratings(&model)
                .map_err(|error| error.to_string())?;
            download_catalog_file(
                app,
                registry,
                component_store,
                gate,
                job,
                &spec,
                api_key.as_deref(),
                &file_name,
                cancellation,
            )
            .map_err(|error| civitai_download_error(error, api_key.is_some()))?;
            let mut bookmark = civitai_bookmark(&model);
            bookmark.file_hashes = vec![sha256];
            registry
                .bookmark_downloaded_model(&bookmark, &format!("job:{}", job.id))
                .map_err(|error| {
                    format!("File downloaded, but its model bookmark could not be saved: {error}")
                })
        }
        (
            DownloadJobKind::Recipe,
            DownloadJobPayload::Recipe {
                recipe_id,
                detection,
                approved_plan,
            },
        ) => {
            let bundled = bundled_recipe(&recipe_id)?;
            let current_plan = plan_for(
                &bundled.recipe,
                detection.as_ref(),
                &present_local_components(registry, component_store)?,
            );
            validate_dependency_retry(&current_plan, &approved_plan)?;
            let token = credentials
                .get_optional(CatalogProvider::HuggingFace)
                .map_err(|error| error.to_string())?;
            if current_plan
                .components
                .iter()
                .any(|component| component.status == DependencyStatus::Downloadable)
            {
                check_gated_access(bundled.recipe.gated_access.as_ref(), token.as_deref())?;
            }
            let session = DownloadSession {
                gate,
                store: component_store,
                credential: token.as_deref(),
            };
            download_planned_components(
                bundled.yaml,
                &bundled.recipe,
                &current_plan,
                registry,
                &session,
                &job.id,
                cancellation.clone(),
                |progress| {
                    update_job_from_recipe_progress(app, registry, job, progress, &cancellation)
                },
            )?;
            Ok(())
        }
        _ => Err("The saved download job type does not match its payload.".to_owned()),
    }
}

/// Downloads one pinned catalog file, reports queue progress, and registers
/// the verified result in My models.
#[allow(clippy::too_many_arguments)]
fn download_catalog_file(
    app: &AppHandle,
    registry: &Registry,
    component_store: &ComponentStore,
    gate: &DownloadGate,
    job: &DownloadJob,
    spec: &DownloadSpec,
    credential: Option<&str>,
    file_name: &str,
    cancellation: Arc<DownloadCancellation>,
) -> Result<(), String> {
    let catalog = DetectionCatalog::bundled()?;
    let session = DownloadSession {
        gate,
        store: component_store,
        credential,
    };
    let mut last_report: Option<Instant> = None;
    let mut last_phase = None;
    let component = session.download(spec, cancellation.clone(), |progress| {
        let finished = progress.total_bytes == Some(progress.received_bytes);
        if last_phase != Some(progress.phase)
            || finished
            || last_report.is_none_or(|last| last.elapsed() >= PROGRESS_EVENT_INTERVAL)
        {
            last_phase = Some(progress.phase);
            last_report = Some(Instant::now());
            update_job_from_progress(app, registry, job, progress, &cancellation);
        }
    })?;
    register_downloaded_file(registry, component_store, &component, file_name, &catalog)?;
    Ok(())
}

/// Re-verifies a queued CivitAI file against the current model listing so a
/// changed, removed, or newly blocked file is never downloaded silently.
fn civitai_download_spec(
    model: &CivitaiModel,
    version_id: u64,
    file_id: u64,
    file_name: &str,
    sha256: &str,
) -> Result<DownloadSpec, String> {
    let version = model
        .versions
        .iter()
        .find(|version| version.id == version_id)
        .ok_or_else(|| {
            "The selected CivitAI version is no longer listed. Open the model again.".to_owned()
        })?;
    let file = version
        .files
        .iter()
        .find(|file| file.id == file_id)
        .ok_or_else(|| {
            "The selected file is no longer listed by CivitAI. Open the model again.".to_owned()
        })?;
    if let Some(reason) = &file.blocked_reason {
        return Err(reason.clone());
    }
    if model.kind == CivitaiModelKind::Lora
        && (!file.name.to_ascii_lowercase().ends_with(".safetensors")
            || file.format.as_deref() != Some("SafeTensor"))
    {
        return Err("Only SafeTensors LoRA adapters can be downloaded.".to_owned());
    }
    let expected_sha256 = sha256.to_ascii_lowercase();
    if file.name != file_name || file.sha256.as_deref() != Some(expected_sha256.as_str()) {
        return Err(
            "The selected CivitAI file changed. Open the model again before retrying.".to_owned(),
        );
    }
    Ok(DownloadSpec {
        source_uri: CivitaiFile::download_url(version_id, file_id)
            .map_err(|error| error.to_string())?,
        source_type: CIVITAI_SOURCE_TYPE.to_owned(),
        revision: Some(version_id.to_string()),
        license: Some(model.permissions_summary()),
        expected_sha256: Some(expected_sha256),
        format: file_name.rsplit('.').next().map(str::to_ascii_lowercase),
    })
}

/// Replaces the downloader's generic authorization failure with CivitAI's
/// sign-in and early-access guidance.
fn civitai_download_error(error: String, api_key_saved: bool) -> String {
    if !error.contains("requires authorization or is gated") {
        return error;
    }
    if api_key_saved {
        "CivitAI denied this download. The creator may limit it to early access, or your API key's account lacks access.".to_owned()
    } else {
        "This CivitAI file requires sign-in. Save a CivitAI API key in Settings, then retry."
            .to_owned()
    }
}

fn validate_civitai_download_request(file_name: &str, sha256: &str) -> Result<(), String> {
    let extension = file_name
        .rsplit_once('.')
        .map(|(_, extension)| extension.to_ascii_lowercase());
    if file_name.is_empty()
        || file_name.len() > 1024
        || file_name.contains(['/', '\\'])
        || file_name.bytes().any(|byte| byte.is_ascii_control())
        || matches!(file_name, "." | "..")
    {
        return Err("CivitAI file name is invalid.".to_owned());
    }
    if !matches!(extension.as_deref(), Some("safetensors" | "gguf")) {
        return Err("Only SafeTensors and GGUF files can be downloaded.".to_owned());
    }
    if sha256.len() != 64 || !sha256.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("Model download requires the SHA-256 published by CivitAI.".to_owned());
    }
    Ok(())
}

fn update_job_from_progress(
    app: &AppHandle,
    registry: &Registry,
    original: &DownloadJob,
    progress: DownloadProgress,
    cancellation: &DownloadCancellation,
) {
    let status = if cancellation.is_cancelled() {
        DownloadJobStatus::Cancelling
    } else {
        match progress.phase {
            DownloadPhase::Downloading => DownloadJobStatus::Downloading,
            DownloadPhase::Verifying => DownloadJobStatus::Verifying,
            DownloadPhase::Saving => DownloadJobStatus::Saving,
        }
    };
    update_job_progress_event(
        app,
        registry,
        original,
        status,
        progress.received_bytes,
        progress.total_bytes,
        cancellation,
    );
}

fn update_job_from_recipe_progress(
    app: &AppHandle,
    registry: &Registry,
    original: &DownloadJob,
    progress: DependencyDownloadProgress,
    cancellation: &DownloadCancellation,
) {
    update_job_progress_event(
        app,
        registry,
        original,
        if cancellation.is_cancelled() {
            DownloadJobStatus::Cancelling
        } else {
            match progress.phase {
                DownloadPhase::Downloading => DownloadJobStatus::Downloading,
                DownloadPhase::Verifying => DownloadJobStatus::Verifying,
                DownloadPhase::Saving => DownloadJobStatus::Saving,
            }
        },
        progress.received_bytes,
        progress.total_bytes,
        cancellation,
    );
}

fn update_job_progress_event(
    app: &AppHandle,
    registry: &Registry,
    original: &DownloadJob,
    status: DownloadJobStatus,
    received_bytes: u64,
    total_bytes: Option<u64>,
    cancellation: &DownloadCancellation,
) {
    let mut job = original.clone();
    if let Err(error) = update_download_job(
        app,
        registry,
        &mut job,
        if cancellation.is_cancelled() {
            DownloadJobStatus::Cancelling
        } else {
            status
        },
        received_bytes,
        total_bytes,
        None,
    ) {
        eprintln!("Cannot persist download progress: {error}");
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

fn bundled_families() -> Result<Vec<ModelFamily>, String> {
    BUNDLED_FAMILIES
        .iter()
        .map(|yaml| {
            parse_model_family(yaml)
                .map_err(|error| format!("Bundled model family is invalid: {error}"))
        })
        .collect()
}

/// Bundled detection rules (recipes and family cards) plus the family cards
/// that decide whether a recognized file can generate.
#[derive(Default)]
struct DetectionCatalog {
    recipes: Vec<Recipe>,
    families: Vec<ModelFamily>,
}

impl DetectionCatalog {
    fn bundled() -> Result<Self, String> {
        Ok(Self {
            recipes: bundled_recipes()?
                .into_iter()
                .map(|bundled| bundled.recipe)
                .collect(),
            families: bundled_families()?,
        })
    }

    fn profiles(&self) -> Vec<DetectionProfile<'_>> {
        // A setup that adds LoRAs reuses its base model's detection rules;
        // only the base recipe should describe what a file is (DMS-020).
        self.recipes
            .iter()
            .filter(|recipe| {
                !recipe.reference_image
                    && !recipe
                        .dependencies
                        .iter()
                        .any(|dependency| dependency.role == DependencyRole::Lora)
            })
            .map(Recipe::detection_profile)
            .chain(self.families.iter().map(ModelFamily::detection_profile))
            .collect()
    }

    fn usability(&self, outcome: &DetectionOutcome) -> FileUsability {
        file_usability(outcome, &self.families)
    }

    /// Usability of a stored detection result; unreadable results are unrecognized.
    fn stored_usability(&self, detection_json: &str) -> FileUsability {
        match serde_json::from_str::<DetectionOutcome>(detection_json) {
            Ok(outcome) => self.usability(&outcome),
            Err(_) => FileUsability::Unrecognized {
                code: "unreadable_detection".to_owned(),
                reason: "The stored detection result could not be read.".to_owned(),
            },
        }
    }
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

fn require_gated_access(
    access: Option<&GatedAccess>,
    token: Option<&str>,
    check: impl FnOnce(&str, &str, &str, &str) -> Result<Vec<u8>, String>,
) -> Result<(), String> {
    let Some(access) = access else {
        return Ok(());
    };
    let repo = access.repo_id.as_str();
    let guidance = format!(
        "Review and accept the {} and request access at https://huggingface.co/{repo}; save an authorized Hugging Face token in Settings.",
        access.license_name
    );
    let token = token
        .filter(|token| !token.is_empty())
        .ok_or_else(|| guidance.clone())?;
    let bytes = check(repo, &access.revision, &access.file, token)
        .map_err(|error| format!("Cannot verify access to {repo}: {error}"))?;
    if bytes.is_empty() {
        return Err(format!("Cannot verify access to {repo}: empty response."));
    }
    Ok(())
}

fn check_gated_access(access: Option<&GatedAccess>, token: Option<&str>) -> Result<(), String> {
    require_gated_access(access, token, |repo, revision, file, token| {
        HuggingFaceClient::new()
            .and_then(|client| client.read_file_range(repo, revision, file, 0, 1, Some(token)))
            .map_err(|error| error.to_string())
    })
}

fn gated_access_is_needed(recipe: &Recipe, plan: &DependencyPlan) -> bool {
    recipe.gated_access.is_some()
        && plan
            .components
            .iter()
            .any(|component| component.status == DependencyStatus::Downloadable)
}

fn apply_gated_access_result(plan: &mut DependencyPlan, result: Result<(), String>) {
    if let Err(error) = result {
        plan.status = DependencyPlanStatus::NeedsResolution;
        plan.unresolved.push(error);
    }
}

fn dependency_plan_response(
    recipe: &Recipe,
    detection: Option<&DetectionOutcome>,
    local_inventory: &[LocalComponent],
) -> DependencyPlanResponse {
    DependencyPlanResponse {
        api_version: API_VERSION,
        plan: plan_for(recipe, detection, local_inventory),
        license_hint: recipe.license_hint.clone(),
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

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct McpConnectionSettings {
    api_version: &'static str,
    enabled: bool,
    running: bool,
    url: String,
    access_token: Option<String>,
}

#[tauri::command]
fn get_mcp_connection_settings(
    storage: State<'_, StorageState>,
    server: State<'_, mcp::McpServerState>,
) -> Result<McpConnectionSettings, String> {
    let enabled = storage
        .registry
        .get_settings()
        .map_err(|error| error.to_string())?
        .mcp_server_enabled;
    let access_token = McpCredentialStore::new(storage.registry.clone())
        .get_optional()
        .map_err(|error| error.to_string())?;
    Ok(McpConnectionSettings {
        api_version: API_VERSION,
        enabled,
        running: server.is_running(),
        url: mcp::connection_url(),
        access_token,
    })
}

#[tauri::command]
async fn set_mcp_server_enabled(
    enabled: bool,
    app: AppHandle,
    storage: State<'_, StorageState>,
    server: State<'_, mcp::McpServerState>,
) -> Result<McpConnectionSettings, String> {
    let credentials = McpCredentialStore::new(storage.registry.clone());
    let mut settings = storage
        .registry
        .get_settings()
        .map_err(|error| error.to_string())?;
    let was_enabled = settings.mcp_server_enabled;

    if enabled {
        let token = match credentials
            .get_optional()
            .map_err(|error| error.to_string())?
        {
            Some(token) => token,
            None => {
                let token = mcp::generate_access_token()?;
                credentials.set(&token).map_err(|error| error.to_string())?;
                token
            }
        };
        server.set_token(token)?;
        server.start(app.clone())?;
    } else {
        server.stop().await?;
    }

    settings.mcp_server_enabled = enabled;
    if let Err(error) = storage.registry.set_settings(&settings) {
        if enabled {
            let _ = server.stop().await;
        } else if was_enabled {
            if let Some(token) = credentials
                .get_optional()
                .map_err(|credential_error| credential_error.to_string())?
            {
                server.set_token(token)?;
                server.start(app)?;
            }
        }
        return Err(error.to_string());
    }

    get_mcp_connection_settings(storage, server)
}

#[tauri::command]
fn rotate_mcp_access_token(
    storage: State<'_, StorageState>,
    server: State<'_, mcp::McpServerState>,
) -> Result<McpConnectionSettings, String> {
    let token = mcp::generate_access_token()?;
    McpCredentialStore::new(storage.registry.clone())
        .set(&token)
        .map_err(|error| error.to_string())?;
    server.set_token(token)?;
    get_mcp_connection_settings(storage, server)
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
fn get_catalog_credential_status(
    provider: String,
    storage: State<'_, StorageState>,
) -> Result<CatalogCredentialStatus, String> {
    let provider = CatalogProvider::parse(&provider).map_err(|error| error.to_string())?;
    let available = storage
        .credentials
        .get_optional(provider)
        .map_err(|error| error.to_string())?
        .is_some();
    Ok(CatalogCredentialStatus {
        api_version: API_VERSION,
        available,
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CatalogCredentialStatus {
    api_version: &'static str,
    available: bool,
}

fn hugging_face_model_page_url(repo_id: &str) -> Result<String, String> {
    let parts: Vec<_> = repo_id.split('/').collect();
    if parts.len() != 2
        || parts.iter().any(|part| {
            part.is_empty()
                || *part == "."
                || *part == ".."
                || !part
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte))
        })
    {
        return Err("Invalid Hugging Face repository ID.".to_owned());
    }
    Ok(format!("https://huggingface.co/{repo_id}"))
}

#[tauri::command]
fn open_hugging_face_model_page(repo_id: String, app: AppHandle) -> Result<(), String> {
    let url = hugging_face_model_page_url(&repo_id)?;
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|error| format!("Could not open the model page: {error}"))
}

fn model_description_link_url(url: &str) -> Result<String, String> {
    let parsed = tauri::Url::parse(url).map_err(|_| "Invalid description link.".to_owned())?;
    let host = parsed.host_str().unwrap_or_default().to_ascii_lowercase();
    if parsed.scheme() != "https"
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || !host.contains('.')
        || host.parse::<std::net::IpAddr>().is_ok()
        || ["localhost", "local", "internal"]
            .iter()
            .any(|suffix| host == *suffix || host.ends_with(&format!(".{suffix}")))
    {
        return Err(
            "Description links must use a public HTTPS domain without credentials.".to_owned(),
        );
    }
    Ok(parsed.into())
}

#[tauri::command]
fn open_model_description_link(url: String, app: AppHandle) -> Result<(), String> {
    app.opener()
        .open_url(model_description_link_url(&url)?, None::<&str>)
        .map_err(|error| format!("Could not open the description link: {error}"))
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
                loras: recipe_loras(&bundled.recipe),
                sample_prompts: recipe_sample_prompts(&bundled.recipe),
                gated_access: bundled.recipe.gated_access.as_ref().map(|access| {
                    CatalogGatedAccess {
                        license_name: access.license_name.clone(),
                        repo_id: access.repo_id.clone(),
                    }
                }),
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

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ModelBookmarksResponse {
    api_version: &'static str,
    #[serde(flatten)]
    state: ModelBookmarks,
}

#[tauri::command]
fn list_model_bookmarks(
    storage: State<'_, StorageState>,
) -> Result<ModelBookmarksResponse, String> {
    Ok(ModelBookmarksResponse {
        api_version: API_VERSION,
        state: storage
            .registry
            .list_model_bookmarks()
            .map_err(|error| error.to_string())?,
    })
}

#[tauri::command]
fn set_model_bookmark(
    bookmark: ModelBookmark,
    bookmarked: bool,
    storage: State<'_, StorageState>,
) -> Result<ModelBookmarksResponse, String> {
    if bookmark.kind == BookmarkKind::Local {
        return Err("Bookmark the source model page, not an individual file.".to_owned());
    }
    if bookmarked && bookmark.kind == BookmarkKind::Recipe {
        bundled_recipe(&bookmark.model_id)?;
    }
    Ok(ModelBookmarksResponse {
        api_version: API_VERSION,
        state: storage
            .registry
            .set_model_bookmark(&bookmark, bookmarked)
            .map_err(|error| error.to_string())?,
    })
}

fn hugging_face_bookmark(model: &HuggingFaceModel) -> ModelBookmark {
    ModelBookmark {
        kind: BookmarkKind::HuggingFace,
        model_id: model.id.clone(),
        display_name: model.id.clone(),
        creator: model.id.split('/').next().map(str::to_owned),
        architecture: model.base_model.clone(),
        source_path: None,
        mature: None,
        file_hashes: model
            .files
            .iter()
            .filter(|file| validate_hugging_face_file_path(&file.path).is_ok())
            .filter_map(|file| file.sha256.clone())
            .collect(),
    }
}

fn civitai_bookmark(model: &CivitaiModel) -> ModelBookmark {
    ModelBookmark {
        kind: BookmarkKind::Civitai,
        model_id: model.id.to_string(),
        display_name: model.name.clone(),
        creator: model.creator.clone(),
        architecture: model
            .versions
            .first()
            .and_then(|version| version.base_model.clone()),
        source_path: None,
        mature: Some(model.nsfw),
        file_hashes: model
            .versions
            .iter()
            .flat_map(|version| &version.files)
            .filter(|file| {
                file.name.rsplit_once('.').is_some_and(|(_, extension)| {
                    matches!(
                        extension.to_ascii_lowercase().as_str(),
                        "safetensors" | "gguf"
                    )
                })
            })
            .filter_map(|file| file.sha256.clone())
            .collect(),
    }
}

fn civitai_visibility_error(ids: &[u64], message: &str, warning: Option<&str>) -> String {
    let warning = warning
        .map(|warning| format!(" {warning}."))
        .unwrap_or_default();
    format!(
        "CIVITAI_VISIBILITY_UNKNOWN: {}",
        serde_json::json!({
            "modelIds": ids,
            "message": format!("{message}.{warning} Check local storage, then retry."),
        })
    )
}

fn observe_civitai_models(
    registry: &Registry,
    sequence: Result<i64, DataError>,
    models: &mut [CivitaiModel],
) -> Result<Option<String>, String> {
    let warning = sequence
        .and_then(|sequence| {
            registry.observe_catalog_models(
                sequence,
                &models.iter().map(civitai_bookmark).collect::<Vec<_>>(),
            )
        })
        .err()
        .map(|error| format!("Cannot refresh model bookmarks: {error}"));
    let ids: Vec<_> = models.iter().map(|model| model.id).collect();
    for model in models {
        if !model.nsfw {
            model.nsfw = registry
                .is_known_mature_civitai_model(model.id)
                .map_err(|error| {
                    civitai_visibility_error(
                        &ids,
                        &format!("Cannot check model visibility: {error}"),
                        warning.as_deref(),
                    )
                })?;
        }
    }
    Ok(warning)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct HuggingFaceModelsResponse {
    api_version: &'static str,
    models: Vec<HuggingFaceModel>,
    bookmark_warning: Option<String>,
}

#[tauri::command]
async fn search_hugging_face_models(
    query: String,
    model_types: Option<Vec<String>>,
    storage: State<'_, StorageState>,
) -> Result<HuggingFaceModelsResponse, String> {
    let token = if model_types.is_some() {
        storage
            .credentials
            .get_optional(CatalogProvider::HuggingFace)
            .map_err(|error| error.to_string())?
    } else {
        None
    };
    let registry = storage.registry.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let sequence = registry.begin_catalog_observation();
        let models = HuggingFaceClient::new()
            .and_then(|client| match model_types {
                Some(types) => client.search_model_types(&query, &types, token.as_deref()),
                None => client.search_models(&query),
            })
            .map_err(|error| error.to_string())?;
        let bookmark_warning = sequence
            .and_then(|sequence| {
                registry.observe_catalog_models(
                    sequence,
                    &models.iter().map(hugging_face_bookmark).collect::<Vec<_>>(),
                )
            })
            .err()
            .map(|error| format!("Cannot refresh model bookmarks: {error}"));
        Ok(HuggingFaceModelsResponse {
            api_version: API_VERSION,
            models,
            bookmark_warning,
        })
    })
    .await
    .map_err(|error| format!("Hugging Face search task failed: {error}"))?
}

#[tauri::command]
async fn get_hugging_face_model(
    repo_id: String,
    storage: State<'_, StorageState>,
) -> Result<HuggingFaceModelResponse, String> {
    let token = storage
        .credentials
        .get_optional(CatalogProvider::HuggingFace)
        .map_err(|error| error.to_string())?;
    let credential_available = token.is_some();
    let registry = storage.registry.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let sequence = registry.begin_catalog_observation();
        let model = HuggingFaceClient::new()
            .and_then(|client| client.get_model(&repo_id, token.as_deref()))
            .map_err(|error| error.to_string())?;
        let bookmark_warning = sequence
            .and_then(|sequence| {
                registry.observe_catalog_models(sequence, &[hugging_face_bookmark(&model)])
            })
            .err()
            .map(|error| format!("Cannot refresh model bookmarks: {error}"));
        Ok(HuggingFaceModelResponse {
            api_version: API_VERSION,
            model,
            credential_available,
            bookmark_warning,
        })
    })
    .await
    .map_err(|error| format!("Hugging Face model detail task failed: {error}"))?
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct HuggingFaceModelResponse {
    api_version: &'static str,
    model: HuggingFaceModel,
    credential_available: bool,
    bookmark_warning: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ModelCardResponse {
    api_version: &'static str,
    text: String,
}

#[tauri::command]
async fn get_hugging_face_description(
    repo_id: String,
    revision: String,
    storage: State<'_, StorageState>,
) -> Result<ModelCardResponse, String> {
    let token = storage
        .credentials
        .get_optional(CatalogProvider::HuggingFace)
        .map_err(|error| error.to_string())?;
    tauri::async_runtime::spawn_blocking(move || {
        let text = HuggingFaceClient::new()
            .and_then(|client| client.read_model_card(&repo_id, &revision, token.as_deref()))
            .map_err(|error| error.to_string())?;
        Ok(ModelCardResponse {
            api_version: API_VERSION,
            text,
        })
    })
    .await
    .map_err(|error| format!("Model card task failed: {error}"))?
}

#[tauri::command]
fn enqueue_hugging_face_download(
    app: AppHandle,
    repo_id: String,
    file_path: String,
    revision: String,
    sha256: String,
    confirmed: bool,
    storage: State<'_, StorageState>,
) -> Result<DownloadJobResponse, String> {
    if !confirmed {
        return Err(
            "Explicit confirmation is required before downloading a model file.".to_owned(),
        );
    }
    validate_hugging_face_file_path(&file_path)?;
    validate_hugging_face_download_identity(&revision, &sha256)?;

    let payload = serde_json::to_string(&DownloadJobPayload::HuggingFaceFile {
        repo_id,
        file_path: file_path.clone(),
        revision,
        sha256,
    })
    .map_err(|error| format!("Cannot save download request: {error}"))?;
    let display_name = file_path.rsplit('/').next().unwrap_or(&file_path);
    let job = storage
        .registry
        .enqueue_download_job(display_name, DownloadJobKind::HuggingFaceFile, &payload)
        .map_err(|error| error.to_string())?;
    start_download_queue(app);
    Ok(DownloadJobResponse {
        api_version: API_VERSION,
        job: job.try_into()?,
    })
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct CivitaiModelsResponse {
    api_version: &'static str,
    models: Vec<CivitaiModel>,
    /// Whether models CivitAI marks as mature were excluded from this search.
    mature_hidden: bool,
    hidden_model_ids: Vec<u64>,
    bookmark_warning: Option<String>,
}

fn show_mature_catalog_results(storage: &StorageState) -> Result<bool, String> {
    storage
        .registry
        .get_settings()
        .map(|settings| settings.show_mature_catalog_results)
        .map_err(|error| error.to_string())
}

fn finish_civitai_search(
    registry: &Registry,
    sequence: Result<i64, DataError>,
    mut models: Vec<CivitaiModel>,
) -> Result<CivitaiModelsResponse, String> {
    let bookmark_warning = observe_civitai_models(registry, sequence, &mut models)?;
    let ids: Vec<_> = models.iter().map(|model| model.id).collect();
    let include_mature = registry
        .get_settings()
        .map_err(|error| {
            civitai_visibility_error(
                &ids,
                &format!("Cannot check model visibility: {error}"),
                bookmark_warning.as_deref(),
            )
        })?
        .show_mature_catalog_results;
    let hidden_model_ids = if include_mature {
        Vec::new()
    } else {
        models
            .iter()
            .filter(|model| model.nsfw)
            .map(|model| model.id)
            .collect()
    };
    if !include_mature {
        models.retain(|model| !model.nsfw);
    }
    Ok(CivitaiModelsResponse {
        api_version: API_VERSION,
        models,
        mature_hidden: !include_mature,
        hidden_model_ids,
        bookmark_warning,
    })
}

#[tauri::command]
async fn search_civitai_models(
    query: String,
    model_types: Option<Vec<String>>,
    storage: State<'_, StorageState>,
) -> Result<CivitaiModelsResponse, String> {
    search_civitai_types(
        query,
        storage,
        model_types.unwrap_or_else(|| vec!["checkpoint".to_owned()]),
    )
    .await
}

#[tauri::command]
async fn search_civitai_loras(
    query: String,
    storage: State<'_, StorageState>,
) -> Result<CivitaiModelsResponse, String> {
    search_civitai_types(query, storage, vec!["lora".to_owned()]).await
}

async fn search_civitai_types(
    query: String,
    storage: State<'_, StorageState>,
    model_types: Vec<String>,
) -> Result<CivitaiModelsResponse, String> {
    let include_mature = show_mature_catalog_results(&storage)?;
    let registry = storage.registry.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let sequence = registry.begin_catalog_observation();
        let models = CivitaiClient::new()
            .and_then(|client| client.search_model_types(&query, include_mature, &model_types))
            .map_err(|error| error.to_string())?;
        finish_civitai_search(&registry, sequence, models)
    })
    .await
    .map_err(|error| format!("CivitAI search task failed: {error}"))?
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct CivitaiModelResponse {
    api_version: &'static str,
    model: CivitaiModel,
    credential_available: bool,
    bookmark_warning: Option<String>,
}

fn finish_civitai_detail(
    registry: &Registry,
    sequence: Result<i64, DataError>,
    mut model: CivitaiModel,
    credential_available: bool,
) -> Result<CivitaiModelResponse, String> {
    let bookmark_warning =
        observe_civitai_models(registry, sequence, std::slice::from_mut(&mut model))?;
    if model.nsfw
        && !registry
            .get_settings()
            .map_err(|error| {
                civitai_visibility_error(
                    &[model.id],
                    &format!("Cannot check model visibility: {error}"),
                    bookmark_warning.as_deref(),
                )
            })?
            .show_mature_catalog_results
    {
        let warning = bookmark_warning
            .map(|warning| format!(" {warning}. Check local storage, then retry."))
            .unwrap_or_default();
        return Err(format!(
            "CIVITAI_MATURE_HIDDEN: CivitAI marks this model as mature. Turn on mature CivitAI models in Settings to view it.{warning}"
        ));
    }
    registry
        .record_civitai_model_ratings(&model)
        .map_err(|error| {
            if model.nsfw {
                civitai_visibility_error(
                    &[model.id],
                    &format!("Cannot save model ratings: {error}"),
                    bookmark_warning.as_deref(),
                )
            } else {
                error.to_string()
            }
        })?;
    Ok(CivitaiModelResponse {
        api_version: API_VERSION,
        model,
        credential_available,
        bookmark_warning,
    })
}

#[tauri::command]
async fn get_civitai_model(
    model_id: u64,
    storage: State<'_, StorageState>,
) -> Result<CivitaiModelResponse, String> {
    let api_key = storage
        .credentials
        .get_optional(CatalogProvider::Civitai)
        .map_err(|error| error.to_string())?;
    let credential_available = api_key.is_some();
    let registry = storage.registry.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let sequence = registry.begin_catalog_observation();
        let model = CivitaiClient::new()
            .and_then(|client| client.get_model(model_id, api_key.as_deref(), true))
            .map_err(|error| error.to_string())?;
        finish_civitai_detail(&registry, sequence, model, credential_available)
    })
    .await
    .map_err(|error| format!("CivitAI model detail task failed: {error}"))?
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct CivitaiVersionExamplesResponse {
    api_version: &'static str,
    examples: CivitaiVersionExamples,
}

#[tauri::command]
async fn get_civitai_version_examples(
    model_id: u64,
    version_id: u64,
    storage: State<'_, StorageState>,
) -> Result<CivitaiVersionExamplesResponse, String> {
    let include_mature = show_mature_catalog_results(&storage)?;
    tauri::async_runtime::spawn_blocking(move || {
        let examples = CivitaiClient::new()
            .and_then(|client| client.get_version_examples(model_id, version_id, include_mature))
            .map_err(|error| error.to_string())?;
        Ok(CivitaiVersionExamplesResponse {
            api_version: API_VERSION,
            examples,
        })
    })
    .await
    .map_err(|error| format!("CivitAI version examples task failed: {error}"))?
}

/// Header-only compatibility checks for CivitAI files. File names and block
/// reasons come from a fresh model listing, not the caller. Each result's
/// `filePath` is the CivitAI file ID.
#[tauri::command]
async fn check_civitai_files(
    model_id: u64,
    version_id: u64,
    file_ids: Vec<u64>,
    storage: State<'_, StorageState>,
) -> Result<RemoteFileChecksResponse, String> {
    if file_ids.is_empty() || file_ids.len() > MAX_REMOTE_CHECKS {
        return Err(format!(
            "Check between 1 and {MAX_REMOTE_CHECKS} files at a time."
        ));
    }
    let api_key = storage
        .credentials
        .get_optional(CatalogProvider::Civitai)
        .map_err(|error| error.to_string())?;
    let include_mature = show_mature_catalog_results(&storage)?;
    let catalog = DetectionCatalog::bundled()?;
    tauri::async_runtime::spawn_blocking(move || {
        let client = CivitaiClient::new().map_err(|error| error.to_string())?;
        let model = client
            .get_model(model_id, api_key.as_deref(), include_mature)
            .map_err(|error| error.to_string())?;
        let version = model
            .versions
            .iter()
            .find(|version| version.id == version_id)
            .ok_or_else(|| "This CivitAI version is no longer listed.".to_owned())?;
        let checks = file_ids
            .into_iter()
            .map(|file_id| {
                let key = file_id.to_string();
                if model.kind == CivitaiModelKind::Lora {
                    let outcome = match version.files.iter().find(|file| file.id == file_id) {
                        None => Err("This file is no longer listed by CivitAI.".to_owned()),
                        Some(file) => match &file.blocked_reason {
                            Some(reason) => Err(reason.clone()),
                            None => detect_lora_header(&file.name, |start, length| {
                                client
                                    .read_file_range(
                                        version_id,
                                        file_id,
                                        start,
                                        length,
                                        api_key.as_deref(),
                                    )
                                    .map_err(|error| error.to_string())
                            }),
                        },
                    };
                    return remote_lora_compatibility(key, outcome);
                }
                let outcome = match version.files.iter().find(|file| file.id == file_id) {
                    None => Err("This file is no longer listed by CivitAI.".to_owned()),
                    Some(file) => match &file.blocked_reason {
                        Some(reason) => Err(reason.clone()),
                        None => detect_model_header(&file.name, &catalog, |start, length| {
                            client
                                .read_file_range(
                                    version_id,
                                    file_id,
                                    start,
                                    length,
                                    api_key.as_deref(),
                                )
                                .map_err(|error| error.to_string())
                        }),
                    },
                };
                remote_compatibility(key, outcome, &catalog)
            })
            .collect();
        Ok(RemoteFileChecksResponse {
            api_version: API_VERSION,
            checks,
        })
    })
    .await
    .map_err(|error| format!("CivitAI file check task failed: {error}"))?
}

#[allow(clippy::too_many_arguments)]
#[tauri::command]
fn enqueue_civitai_download(
    app: AppHandle,
    model_id: u64,
    version_id: u64,
    file_id: u64,
    file_name: String,
    sha256: String,
    confirmed: bool,
    storage: State<'_, StorageState>,
) -> Result<DownloadJobResponse, String> {
    if !confirmed {
        return Err(
            "Explicit confirmation is required before downloading a model file.".to_owned(),
        );
    }
    CivitaiModel::page_url(model_id, None).map_err(|error| error.to_string())?;
    CivitaiFile::download_url(version_id, file_id).map_err(|error| error.to_string())?;
    validate_civitai_download_request(&file_name, &sha256)?;
    let payload = serde_json::to_string(&DownloadJobPayload::CivitaiFile {
        model_id,
        version_id,
        file_id,
        file_name: file_name.clone(),
        sha256,
    })
    .map_err(|error| format!("Cannot save download request: {error}"))?;
    let job = storage
        .registry
        .enqueue_download_job(&file_name, DownloadJobKind::CivitaiFile, &payload)
        .map_err(|error| error.to_string())?;
    start_download_queue(app);
    Ok(DownloadJobResponse {
        api_version: API_VERSION,
        job: job.try_into()?,
    })
}

#[tauri::command]
fn open_civitai_model_page(
    model_id: u64,
    version_id: Option<u64>,
    app: AppHandle,
) -> Result<(), String> {
    let url = CivitaiModel::page_url(model_id, version_id).map_err(|error| error.to_string())?;
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|error| format!("Could not open the model page: {error}"))
}

fn register_downloaded_file(
    registry: &Registry,
    store: &ComponentStore,
    component: &StoredComponent,
    file_name: &str,
    catalog: &DetectionCatalog,
) -> Result<LocalImportRecord, String> {
    let _inventory_lock = store.inventory_lock().map_err(|error| error.to_string())?;
    if !registry
        .list_components()
        .map_err(|error| error.to_string())?
        .iter()
        .any(|record| record.sha256 == component.sha256)
    {
        return Err(
            "The downloaded file was removed by another operation. Refresh files before retrying."
                .to_owned(),
        );
    }
    let outcome = if component
        .path
        .try_exists()
        .map_err(|error| error.to_string())?
    {
        detect_import_file(&component.path, file_name, catalog)?
    } else {
        ImportDetection::Model(DetectionOutcome::Unsupported(
            dmstudio_resolver::UnsupportedReason {
                code: "missing_local_file".to_owned(),
                reason: "The stored model file is missing.".to_owned(),
            },
        ))
    };
    let (status, architecture, role, confident, format) = outcome.fields();
    let imported = LocalImportRecord {
        display_name: file_name
            .rsplit('/')
            .next()
            .unwrap_or("Model file")
            .to_owned(),
        architecture,
        status: status.to_owned(),
        source_path: component
            .path
            .to_str()
            .ok_or_else(|| "Stored model path cannot be represented as Unicode.".to_owned())?
            .to_owned(),
        sha256: Some(component.sha256.clone()),
        format,
        size_bytes: component.size_bytes,
        detection_json: outcome.json()?,
        relative_path: Some(
            store
                .relative_path(component)
                .map_err(|error| error.to_string())?,
        ),
        role,
        confident,
    };
    registry
        .register_local_import(&imported)
        .map_err(|error| error.to_string())?;
    Ok(imported)
}

fn validate_hugging_face_file_path(file_path: &str) -> Result<(), String> {
    if file_path.is_empty()
        || file_path.len() > 1024
        || file_path.starts_with('/')
        || file_path.contains('\\')
        || file_path.bytes().any(|byte| byte.is_ascii_control())
        || file_path
            .split('/')
            .any(|segment| segment.is_empty() || matches!(segment, "." | ".."))
    {
        return Err("Hugging Face file path is invalid.".to_owned());
    }
    let extension = file_path
        .rsplit('/')
        .next()
        .and_then(|name| name.rsplit_once('.').map(|(_, extension)| extension));
    if !extension.is_some_and(|extension| {
        matches!(
            extension.to_ascii_lowercase().as_str(),
            "safetensors" | "gguf"
        )
    }) {
        return Err("Only SafeTensors and GGUF files can be downloaded.".to_owned());
    }
    Ok(())
}

fn validate_hugging_face_download_identity(revision: &str, sha256: &str) -> Result<(), String> {
    if revision.len() != 40 || !revision.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("Model download requires a pinned Hugging Face revision.".to_owned());
    }
    if sha256.len() != 64 || !sha256.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("Model download requires a verified SHA-256 from the model card.".to_owned());
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct LocalImportsResponse {
    api_version: &'static str,
    imports: Vec<LocalImportFile>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct LocalImportFile {
    #[serde(flatten)]
    imported: LocalImportRecord,
    file_path: String,
    available: bool,
    /// Whether the file can generate on its own with its family's defaults.
    usability: FileUsability,
    /// Mask-based readiness is independent of text-to-image readiness.
    inpainting_support: LocalInpaintingSupport,
    /// When the file was first added to My models.
    #[serde(skip_serializing_if = "Option::is_none")]
    added_at: Option<String>,
    #[serde(skip)]
    inpainting_checkpoint: Option<dmstudio_resolver::InpaintingCheckpoint>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct LocalInpaintingSupport {
    supported: bool,
    inpainting_only: bool,
    reason: Option<String>,
}

fn inspect_import_file(
    mut imported: LocalImportRecord,
    store: &ComponentStore,
    catalog: &DetectionCatalog,
) -> Result<LocalImportFile, String> {
    let path = store
        .local_import_path(&imported)
        .map_err(|error| error.to_string())?;
    let available = match fs::metadata(&path) {
        Ok(metadata) => metadata.is_file() && metadata.len() == imported.size_bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => false,
        Err(error) => {
            return Err(format!(
                "Cannot inspect local file {}: {error}",
                path.display()
            ));
        }
    };
    if stored_lora_detection(&imported).is_some() {
        imported.role = Some("lora".to_owned());
    }
    let inpainting = if imported.sha256.is_some() {
        let stored = serde_json::from_str::<DetectionOutcome>(&imported.detection_json).ok();
        // Older stored detections predate the UNet input-shape evidence that
        // identifies dedicated inpainting checkpoints, so re-read the header.
        let outcome = match stored {
            Some(outcome)
                if available
                    && matches!(
                        catalog.stored_usability(&imported.detection_json),
                        FileUsability::VariantNotSupported { .. }
                    )
                    && !has_unet_input_evidence(&outcome) =>
            {
                Some(detect_model_file_named(
                    &path,
                    &imported.display_name,
                    catalog,
                )?)
            }
            outcome => outcome,
        };
        outcome.as_ref().and_then(|outcome| {
            dmstudio_resolver::inpainting_checkpoint_usability(outcome, &catalog.families)
        })
    } else {
        None
    };
    let supported =
        available && inpainting.is_some() && generation::current_inpainting_backend_supported();
    Ok(LocalImportFile {
        file_path: path
            .to_str()
            .ok_or_else(|| "Stored model path cannot be represented as Unicode.".to_owned())?
            .to_owned(),
        usability: catalog.stored_usability(&imported.detection_json),
        inpainting_support: LocalInpaintingSupport {
            supported,
            inpainting_only: inpainting
                .as_ref()
                .is_some_and(|checkpoint| checkpoint.inpainting_only),
            reason: (!supported).then(|| {
                if !available {
                    "The model file is missing or changed.".to_owned()
                } else {
                    "Inpainting requires a ready SD 1.5 or SDXL checkpoint, or a dedicated SD 1.5 or SDXL inpainting checkpoint, on an Apple silicon Mac with Metal."
                        .to_owned()
                }
            }),
        },
        imported,
        available,
        added_at: None,
        inpainting_checkpoint: inpainting,
    })
}

fn has_unet_input_evidence(outcome: &DetectionOutcome) -> bool {
    matches!(outcome, DetectionOutcome::Detected(detection)
        if detection.evidence.iter().any(|evidence| evidence.rule_id == "unet-input-channels-v1"))
}

fn local_import_files(
    registry: &Registry,
    store: &ComponentStore,
) -> Result<LocalImportsResponse, String> {
    let catalog = DetectionCatalog::bundled()?;
    let _inventory_lock = store.inventory_lock().map_err(|error| error.to_string())?;
    let mut known = registry
        .list_local_imports()
        .map_err(|error| error.to_string())?
        .into_iter()
        .filter_map(|imported| imported.sha256)
        .collect::<std::collections::HashSet<_>>();
    for record in registry
        .list_components()
        .map_err(|error| error.to_string())?
    {
        if record.status != "available"
            || record.relative_path.is_none()
            || !known.insert(record.sha256.clone())
        {
            continue;
        }
        let component = StoredComponent {
            path: store
                .stored_component_path(&record.sha256)
                .map_err(|error| error.to_string())?,
            sha256: record.sha256.clone(),
            size_bytes: record.size_bytes.unwrap_or(0),
        };
        if record.relative_path.as_deref()
            != Some(
                store
                    .relative_path(&component)
                    .map_err(|error| error.to_string())?
                    .as_str(),
            )
        {
            return Err("Stored component has an invalid managed path.".to_owned());
        }
        let fallback = format!(
            "{}.{}",
            record.sha256,
            record.format.as_deref().unwrap_or("model")
        );
        let file_name = record
            .source_uri
            .as_deref()
            .and_then(|uri| uri.split('?').next())
            .and_then(|uri| uri.rsplit('/').next())
            .filter(|name| !name.is_empty())
            .unwrap_or(&fallback);
        register_downloaded_file(registry, store, &component, file_name, &catalog)?;
    }
    let added_at = registry
        .local_import_added_at()
        .map_err(|error| error.to_string())?;
    Ok(LocalImportsResponse {
        api_version: API_VERSION,
        imports: registry
            .list_local_imports()
            .map_err(|error| error.to_string())?
            .into_iter()
            .map(|imported| {
                let mut file = inspect_import_file(imported, store, &catalog)?;
                refresh_stale_detection(&mut file, registry, &catalog)?;
                file.added_at = added_at.get(&file.imported.source_path).cloned();
                Ok(file)
            })
            .collect::<Result<Vec<_>, String>>()?,
    })
}

/// Whether a stored result may change under the current detection rules:
/// legacy managed downloads stored without a format, files whose mixed
/// component roles predate the complete-checkpoint role, checkpoints checked
/// before a family requirement existed, and files of an architecture that had
/// no bundled rules when they were added.
fn detection_may_be_stale(
    imported: &LocalImportRecord,
    outcome: &DetectionOutcome,
    catalog: &DetectionCatalog,
) -> bool {
    match outcome {
        DetectionOutcome::Detected(detection) => {
            detection.component_role == ComponentRole::Unknown
                || matches!(
                    catalog.usability(outcome),
                    FileUsability::VariantNotSupported { .. }
                )
        }
        DetectionOutcome::Unsupported(reason) => {
            reason.code == "unknown_architecture"
                || (reason.code == "unsupported_file_format"
                    && imported.relative_path.is_some()
                    && imported.format.is_none())
        }
        DetectionOutcome::Ambiguous(_) => false,
    }
}

fn pinned_component_matches(
    catalog: &DetectionCatalog,
    size_bytes: u64,
    sha256: Option<&str>,
) -> bool {
    catalog.recipes.iter().any(|recipe| {
        recipe.dependencies.iter().any(|dependency| {
            let Some(SourceReference::HuggingFace {
                sha256: Some(expected),
                ..
            }) = &dependency.source
            else {
                return false;
            };
            dependency.size_bytes.is_none_or(|size| size == size_bytes)
                && sha256.is_none_or(|actual| expected.eq_ignore_ascii_case(actual))
        })
    })
}

fn detection_can_have_identity(detection: &ImportDetection) -> bool {
    match detection {
        ImportDetection::Lora(_) => true,
        ImportDetection::Model(DetectionOutcome::Detected(_) | DetectionOutcome::Ambiguous(_)) => {
            true
        }
        ImportDetection::Model(DetectionOutcome::Unsupported(reason)) => {
            matches!(
                reason.code.as_str(),
                "unknown_architecture" | "header_too_large"
            )
        }
    }
}

/// Re-checks stale headers and hashes possible pinned components once.
fn refresh_stale_detection(
    file: &mut LocalImportFile,
    registry: &Registry,
    catalog: &DetectionCatalog,
) -> Result<(), String> {
    if !file.available || !is_model_candidate(Path::new(&file.imported.display_name)) {
        return Ok(());
    }
    let Ok(previous) = serde_json::from_str::<DetectionOutcome>(&file.imported.detection_json)
    else {
        return Ok(());
    };
    let may_hash = file.imported.sha256.is_none()
        && pinned_component_matches(catalog, file.imported.size_bytes, None);
    if !may_hash && !detection_may_be_stale(&file.imported, &previous, catalog) {
        return Ok(());
    }
    let path = PathBuf::from(&file.file_path);
    let outcome = detect_import_file(&path, &file.imported.display_name, catalog)?;
    let needs_hash = file.imported.sha256.is_none()
        && (outcome.fields().0 == "detected"
            || (may_hash && detection_can_have_identity(&outcome)));
    if !needs_hash && matches!(&outcome, ImportDetection::Model(current) if *current == previous) {
        return Ok(());
    }
    let (status, architecture, role, confident, format) = outcome.fields();
    let imported = &mut file.imported;
    if needs_hash {
        imported.sha256 = Some(
            file_sha256(&path)
                .map_err(|error| format!("Cannot hash {}: {error}", path.display()))?,
        );
    }
    imported.status = status.to_owned();
    imported.architecture = architecture;
    imported.role = role;
    imported.confident = confident;
    imported.format = format.or(imported.format.take());
    imported.detection_json = outcome.json()?;
    registry
        .register_local_import(imported)
        .map_err(|error| error.to_string())?;
    file.usability = catalog.stored_usability(&imported.detection_json);
    Ok(())
}

#[tauri::command]
async fn list_local_imports(
    storage: State<'_, StorageState>,
) -> Result<LocalImportsResponse, String> {
    let registry = storage.registry.clone();
    let store = storage.component_store.clone();
    tauri::async_runtime::spawn_blocking(move || local_import_files(&registry, &store))
        .await
        .map_err(|error| format!("Local file inspection task failed: {error}"))?
}

#[tauri::command]
fn list_download_jobs(storage: State<'_, StorageState>) -> Result<DownloadJobsResponse, String> {
    Ok(DownloadJobsResponse {
        api_version: API_VERSION,
        jobs: storage
            .registry
            .list_download_jobs()
            .map_err(|error| error.to_string())?
            .into_iter()
            .map(DownloadQueueProgress::try_from)
            .collect::<Result<Vec<_>, _>>()?,
    })
}

#[tauri::command]
fn retry_download_job(
    app: AppHandle,
    id: String,
    storage: State<'_, StorageState>,
) -> Result<DownloadJobResponse, String> {
    storage
        .registry
        .retry_download_job(&id)
        .map_err(|error| error.to_string())?;
    let job = storage
        .registry
        .list_download_jobs()
        .map_err(|error| error.to_string())?
        .into_iter()
        .find(|job| job.id == id)
        .ok_or_else(|| "Download job no longer exists.".to_owned())?;
    emit_download_job(&app, &job);
    start_download_queue(app);
    Ok(DownloadJobResponse {
        api_version: API_VERSION,
        job: job.try_into()?,
    })
}

#[tauri::command]
fn cancel_download_job(
    app: AppHandle,
    id: String,
    storage: State<'_, StorageState>,
) -> Result<DownloadJobResponse, String> {
    let queue = app.state::<DownloadQueueState>();
    let active = queue
        .0
        .active
        .lock()
        .map_err(|_| "Download queue state is unavailable.".to_owned())?;
    let job = if let Some(active_job) = active.as_ref().filter(|job| job.id == id) {
        active_job
            .cancellation
            .cancel()
            .map_err(|error| error.to_string())?;
        let mut job = storage
            .registry
            .list_download_jobs()
            .map_err(|error| error.to_string())?
            .into_iter()
            .find(|job| job.id == id)
            .ok_or_else(|| "Download job no longer exists.".to_owned())?;
        storage
            .registry
            .set_download_job_progress(
                &id,
                DownloadJobStatus::Cancelling,
                job.received_bytes,
                job.total_bytes,
                Some("Waiting for the current network operation to stop."),
            )
            .map_err(|error| error.to_string())?;
        job.status = DownloadJobStatus::Cancelling;
        job.error = Some("Waiting for the current network operation to stop.".to_owned());
        job
    } else {
        storage
            .registry
            .cancel_inactive_download_job(&id)
            .map_err(|error| error.to_string())?;
        storage
            .registry
            .list_download_jobs()
            .map_err(|error| error.to_string())?
            .into_iter()
            .find(|job| job.id == id)
            .ok_or_else(|| "Download job no longer exists.".to_owned())?
    };
    emit_download_job(&app, &job);
    Ok(DownloadJobResponse {
        api_version: API_VERSION,
        job: job.try_into()?,
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PartialDownloadsResponse {
    api_version: &'static str,
    downloads: Vec<PartialDownload>,
}

#[tauri::command]
async fn list_partial_downloads(
    app: AppHandle,
    storage: State<'_, StorageState>,
) -> Result<PartialDownloadsResponse, String> {
    let store = storage.component_store.clone();
    let mut downloads =
        tauri::async_runtime::spawn_blocking(move || store.list_partial_downloads())
            .await
            .map_err(|error| format!("Cannot inspect partial downloads: {error}"))?
            .map_err(|error| error.to_string())?;
    if let Some(active) = app.state::<DownloadGate>().active()? {
        downloads.retain(|partial| partial.id != active.partial.id);
        downloads.push(active.snapshot());
    }
    Ok(PartialDownloadsResponse {
        api_version: API_VERSION,
        downloads,
    })
}

#[tauri::command]
async fn remove_partial_download(
    app: AppHandle,
    id: String,
    confirmed: bool,
    storage: State<'_, StorageState>,
) -> Result<(), String> {
    if !confirmed {
        return Err("Confirm before deleting partial download data.".to_owned());
    }
    if app.state::<DownloadGate>().cancel(&id)? {
        return Ok(());
    }
    let store = storage.component_store.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let gate = app.state::<DownloadGate>();
        let _permit = gate.acquire()?;
        store
            .remove_partial_download(&id)
            .map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| format!("Partial download deletion failed: {error}"))?
}

#[tauri::command]
async fn review_local_file_removal(
    source_path: String,
    storage: State<'_, StorageState>,
) -> Result<FileRemovalResponse, String> {
    let store = storage.component_store.clone();
    let review =
        tauri::async_runtime::spawn_blocking(move || store.review_import_removal(&source_path))
            .await
            .map_err(|error| format!("Cannot review file deletion: {error}"))?
            .map_err(|error| error.to_string())?;
    Ok(FileRemovalResponse {
        api_version: API_VERSION,
        review,
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FileRemovalResponse {
    api_version: &'static str,
    review: FileRemovalReview,
}

#[tauri::command]
async fn remove_local_file(
    app: AppHandle,
    approved: FileRemovalReview,
    confirmed: bool,
    storage: State<'_, StorageState>,
) -> Result<(), String> {
    if !confirmed {
        return Err("Confirm before removing a local file.".to_owned());
    }
    let store = storage.component_store.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let gate = app.state::<DownloadGate>();
        let _permit = gate.acquire()?;
        store
            .remove_import(&approved)
            .map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| format!("Local file removal failed: {error}"))?
}

fn registered_import_file(
    source_path: &str,
    registry: &Registry,
    store: &ComponentStore,
) -> Result<PathBuf, String> {
    let imported = registry
        .list_local_imports()
        .map_err(|error| error.to_string())?
        .into_iter()
        .find(|imported| imported.source_path == source_path)
        .ok_or_else(|| "This file is not registered in your local library.".to_owned())?;
    let file = inspect_import_file(imported, store, &DetectionCatalog::default())?;
    if !file.available {
        return Err("The local file is missing or its size changed. Refresh files and download or import it again.".to_owned());
    }
    Ok(PathBuf::from(file.file_path))
}

#[tauri::command]
fn reveal_local_model_file(
    app: AppHandle,
    source_path: String,
    storage: State<'_, StorageState>,
) -> Result<(), String> {
    let path = registered_import_file(&source_path, &storage.registry, &storage.component_store)?;
    app.opener()
        .reveal_item_in_dir(path)
        .map_err(|error| format!("Cannot reveal the local model file: {error}"))
}

#[tauri::command]
async fn import_local_models(
    app: AppHandle,
    paths: Vec<String>,
    copy_into_store: bool,
    storage: State<'_, StorageState>,
) -> Result<LocalImportsResponse, String> {
    if paths.is_empty() || paths.len() > 64 {
        return Err("Select between 1 and 64 local model files or folders.".to_owned());
    }
    let catalog = DetectionCatalog::bundled()?;
    let registry = storage.registry.clone();
    let component_store = storage.component_store.clone();
    let paths = paths.into_iter().map(PathBuf::from).collect::<Vec<_>>();
    tauri::async_runtime::spawn_blocking(move || {
        let gate = app.state::<DownloadGate>();
        let _permit = gate.acquire()?;
        let _inventory_lock = component_store
            .inventory_lock()
            .map_err(|error| error.to_string())?;
        let files = collect_local_model_files(&paths, &catalog)?;
        if files.is_empty() {
            return Err("No supported model files were found in the selected folders.".to_owned());
        }
        for path in files {
            import_local_model_file(
                &path,
                copy_into_store,
                &registry,
                &component_store,
                &catalog,
            )?;
        }
        local_import_files(&registry, &component_store)
    })
    .await
    .map_err(|error| format!("Local model import task failed: {error}"))?
}

fn import_local_model_file(
    path: &Path,
    copy_into_store: bool,
    registry: &Registry,
    component_store: &ComponentStore,
    catalog: &DetectionCatalog,
) -> Result<(), String> {
    let canonical = path
        .canonicalize()
        .map_err(|error| format!("Cannot resolve selected file {}: {error}", path.display()))?;
    let metadata = fs::metadata(&canonical).map_err(|error| {
        format!(
            "Cannot inspect selected file {}: {error}",
            canonical.display()
        )
    })?;
    let file_name = canonical
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default();
    if Path::new(file_name)
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("json"))
    {
        return import_local_tokenizer(
            &canonical,
            metadata.len(),
            copy_into_store,
            registry,
            component_store,
            catalog,
        );
    }
    let detection = detect_import_file(&canonical, file_name, catalog)?;
    let (status, architecture, role, confident, format) = detection.fields();
    let is_detected = status == "detected";
    let should_hash = is_detected
        || (detection_can_have_identity(&detection)
            && pinned_component_matches(catalog, metadata.len(), None));
    let sha256 = if should_hash {
        Some(
            file_sha256(&canonical)
                .map_err(|error| format!("Cannot hash {}: {error}", canonical.display()))?,
        )
    } else {
        None
    };
    let is_pinned = sha256
        .as_deref()
        .is_some_and(|digest| pinned_component_matches(catalog, metadata.len(), Some(digest)));
    let relative_path = if copy_into_store && (is_detected || is_pinned) {
        let component = component_store
            .import_local_copy(&canonical)
            .map_err(|error| error.to_string())?;
        if sha256.as_deref() != Some(component.sha256.as_str()) {
            return Err(format!(
                "The selected file changed while it was being copied: {}. Import it again.",
                canonical.display()
            ));
        }
        Some(
            component_store
                .relative_path(&component)
                .map_err(|error| error.to_string())?,
        )
    } else {
        None
    };
    let record = LocalImportRecord {
        display_name: file_name.to_owned(),
        architecture,
        status: status.to_owned(),
        source_path: canonical
            .to_str()
            .ok_or_else(|| {
                format!(
                    "Selected path cannot be stored as Unicode: {}",
                    canonical.display()
                )
            })?
            .to_owned(),
        sha256,
        format,
        size_bytes: metadata.len(),
        detection_json: detection.json()?,
        relative_path,
        role,
        confident,
    };
    registry
        .register_local_import(&record)
        .map_err(|error| error.to_string())?;
    Ok(())
}

const MAX_TOKENIZER_BYTES: u64 = 64 * 1024 * 1024;

fn tokenizer_pin_matches(catalog: &DetectionCatalog, size: u64, sha256: Option<&str>) -> bool {
    size <= MAX_TOKENIZER_BYTES
        && catalog.recipes.iter().any(|recipe| {
            recipe.dependencies.iter().any(|requirement| {
                let Some(SourceReference::HuggingFace {
                    file,
                    revision: Some(_),
                    sha256: Some(expected),
                    ..
                }) = &requirement.source
                else {
                    return false;
                };
                requirement.role == DependencyRole::Tokenizer
                    && Path::new(file)
                        .extension()
                        .and_then(|extension| extension.to_str())
                        .is_some_and(|extension| extension.eq_ignore_ascii_case("json"))
                    && requirement.size_bytes == Some(size)
                    && sha256.is_none_or(|actual| expected.eq_ignore_ascii_case(actual))
            })
        })
}

fn import_local_tokenizer(
    path: &Path,
    size: u64,
    copy_into_store: bool,
    registry: &Registry,
    store: &ComponentStore,
    catalog: &DetectionCatalog,
) -> Result<(), String> {
    if !tokenizer_pin_matches(catalog, size, None) {
        return Err("The selected JSON file is not a trusted tokenizer asset.".to_owned());
    }
    let sha256 =
        file_sha256(path).map_err(|error| format!("Cannot hash {}: {error}", path.display()))?;
    if !tokenizer_pin_matches(catalog, size, Some(&sha256)) {
        return Err(
            "The selected JSON file does not match a trusted tokenizer checksum.".to_owned(),
        );
    }
    validate_tokenizer_file(path, size, &sha256)?;
    let relative_path = if copy_into_store {
        let component = store
            .import_local_copy(path)
            .map_err(|error| error.to_string())?;
        if component.sha256 != sha256 {
            return Err("The tokenizer changed while it was being copied.".to_owned());
        }
        Some(
            store
                .relative_path(&component)
                .map_err(|error| error.to_string())?,
        )
    } else {
        None
    };
    let detection = DetectionOutcome::Unsupported(dmstudio_resolver::UnsupportedReason {
        code: "tokenizer_asset".to_owned(),
        reason: "This tokenizer is a setup component, not a standalone model.".to_owned(),
    });
    let record = LocalImportRecord {
        display_name: path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| "Tokenizer filename cannot be represented as Unicode.".to_owned())?
            .to_owned(),
        architecture: None,
        status: "unsupported".to_owned(),
        source_path: path
            .to_str()
            .ok_or_else(|| "Tokenizer path cannot be represented as Unicode.".to_owned())?
            .to_owned(),
        sha256: Some(sha256),
        format: Some("json".to_owned()),
        size_bytes: size,
        detection_json: serde_json::to_string(&detection).map_err(|error| error.to_string())?,
        relative_path,
        role: None,
        confident: false,
    };
    registry
        .register_local_import(&record)
        .map_err(|error| error.to_string())?;
    Ok(())
}

fn validate_tokenizer_file(path: &Path, size: u64, sha256: &str) -> Result<(), String> {
    if size > MAX_TOKENIZER_BYTES {
        return Err("The tokenizer exceeds the supported size limit.".to_owned());
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .and_then(|file| file.take(MAX_TOKENIZER_BYTES + 1).read_to_end(&mut bytes))
        .map_err(|error| format!("Cannot read tokenizer {}: {error}", path.display()))?;
    if bytes.len() as u64 != size {
        return Err("The tokenizer changed while it was being imported.".to_owned());
    }
    let json: serde_json::Value = serde_json::from_slice(&bytes)
        .map_err(|error| format!("The tokenizer JSON is invalid: {error}"))?;
    if !json.get("model").is_some_and(serde_json::Value::is_object) {
        return Err("The tokenizer JSON does not contain a model object.".to_owned());
    }
    if file_sha256(path).map_err(|error| format!("Cannot hash {}: {error}", path.display()))?
        != sha256
    {
        return Err("The tokenizer changed while it was being imported.".to_owned());
    }
    Ok(())
}

#[tauri::command]
async fn pick_local_model_paths(app: AppHandle, folder: bool) -> Result<Vec<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    tauri::async_runtime::spawn_blocking(move || {
        let dialog = app.dialog().file();
        let picked = if folder {
            dialog
                .set_title("Import a model folder")
                .blocking_pick_folder()
                .map(|path| vec![path])
        } else {
            dialog
                .set_title("Import model files")
                .add_filter(
                    "Model files and trusted tokenizer",
                    &["safetensors", "gguf", "ckpt", "pt", "bin", "json"],
                )
                .blocking_pick_files()
        };
        picked
            .unwrap_or_default()
            .into_iter()
            .map(|path| {
                let path = path
                    .into_path()
                    .map_err(|error| format!("Cannot use the selected path: {error}"))?;
                path.to_str().map(str::to_owned).ok_or_else(|| {
                    format!(
                        "Selected path cannot be represented as Unicode: {}",
                        path.display()
                    )
                })
            })
            .collect()
    })
    .await
    .map_err(|error| format!("File picker failed: {error}"))?
}

const MAX_IMPORT_DEPTH: usize = 8;
const MAX_IMPORT_FILES: usize = 128;
const MAX_MODEL_HEADER_BYTES: u64 = 16 * 1024 * 1024 + 8;

fn collect_local_model_files(
    paths: &[PathBuf],
    catalog: &DetectionCatalog,
) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();
    for path in paths {
        let metadata = fs::symlink_metadata(path)
            .map_err(|error| format!("Cannot access selected path {}: {error}", path.display()))?;
        if metadata.file_type().is_symlink() {
            return Err(format!(
                "Symbolic links are not followed during model import: {}",
                path.display()
            ));
        }
        if metadata.is_dir() {
            collect_directory_files(path, 0, &mut files, catalog)?;
        } else if metadata.is_file() {
            files.push(path.clone());
        } else {
            return Err(format!(
                "Selected path is not a regular file or folder: {}",
                path.display()
            ));
        }
        if files.len() > MAX_IMPORT_FILES {
            return Err(format!(
                "Import is limited to {MAX_IMPORT_FILES} model files at a time."
            ));
        }
    }
    files.sort();
    files.dedup();
    Ok(files)
}

fn collect_directory_files(
    directory: &Path,
    depth: usize,
    files: &mut Vec<PathBuf>,
    catalog: &DetectionCatalog,
) -> Result<(), String> {
    if depth > MAX_IMPORT_DEPTH {
        return Err(format!(
            "Model folder exceeds the {MAX_IMPORT_DEPTH}-level scan limit: {}",
            directory.display()
        ));
    }
    let mut entries = fs::read_dir(directory)
        .map_err(|error| format!("Cannot scan model folder {}: {error}", directory.display()))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| format!("Cannot read model folder {}: {error}", directory.display()))?;
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let path = entry.path();
        let metadata = fs::symlink_metadata(&path)
            .map_err(|error| format!("Cannot inspect {}: {error}", path.display()))?;
        if metadata.file_type().is_symlink() {
            return Err(format!(
                "Symbolic links are not followed during model import: {}",
                path.display()
            ));
        }
        if metadata.is_dir() {
            collect_directory_files(&path, depth + 1, files, catalog)?;
        } else if metadata.is_file()
            && (is_model_candidate(&path)
                || (path
                    .file_name()
                    .is_some_and(|name| name == "tokenizer.json")
                    && tokenizer_pin_matches(catalog, metadata.len(), None)))
        {
            files.push(path);
            if files.len() > MAX_IMPORT_FILES {
                return Err(format!(
                    "Import is limited to {MAX_IMPORT_FILES} model files at a time."
                ));
            }
        }
    }
    Ok(())
}

fn is_model_candidate(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            matches!(
                extension.to_ascii_lowercase().as_str(),
                "safetensors" | "gguf" | "ckpt" | "pt" | "bin"
            )
        })
}

enum ImportDetection {
    Model(DetectionOutcome),
    Lora(LoraDetection),
}

impl ImportDetection {
    fn fields(
        &self,
    ) -> (
        &'static str,
        Option<String>,
        Option<String>,
        bool,
        Option<String>,
    ) {
        match self {
            Self::Model(outcome) => local_detection_fields(outcome),
            Self::Lora(detection) => (
                "detected",
                detection
                    .family
                    .as_ref()
                    .map(|family| family.as_str().to_owned()),
                Some("lora".to_owned()),
                false,
                Some("safetensors".to_owned()),
            ),
        }
    }

    fn json(&self) -> Result<String, String> {
        let result = match self {
            Self::Model(outcome) => serde_json::to_string(outcome),
            Self::Lora(detection) => {
                serde_json::to_string(&LoraDetectionOutcome::Detected(detection.clone()))
            }
        };
        result.map_err(|error| format!("Cannot serialize local detection result: {error}"))
    }
}

fn stored_lora_detection(imported: &LocalImportRecord) -> Option<LoraDetection> {
    if imported.status != "detected" || imported.format.as_deref() != Some("safetensors") {
        return None;
    }
    match serde_json::from_str(&imported.detection_json) {
        Ok(LoraDetectionOutcome::Detected(detection)) => Some(detection),
        _ => None,
    }
}

fn detect_import_file(
    path: &Path,
    file_name: &str,
    catalog: &DetectionCatalog,
) -> Result<ImportDetection, String> {
    if Path::new(file_name)
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("safetensors"))
    {
        let mut file = fs::File::open(path)
            .map_err(|error| format!("Cannot open model file {}: {error}", path.display()))?;
        let mut header = Vec::new();
        file.by_ref()
            .take(8)
            .read_to_end(&mut header)
            .map_err(|error| format!("Cannot read model header {}: {error}", path.display()))?;
        if let Some(length) = header
            .get(..8)
            .and_then(|prefix| <[u8; 8]>::try_from(prefix).ok())
            .map(u64::from_le_bytes)
            .filter(|length| *length <= MAX_MODEL_HEADER_BYTES - 8)
        {
            file.take(length)
                .read_to_end(&mut header)
                .map_err(|error| format!("Cannot read model header {}: {error}", path.display()))?;
        }
        if let LoraDetectionOutcome::Detected(detection) =
            detect_lora_safetensors_header(file_name, &header)
        {
            return Ok(ImportDetection::Lora(detection));
        }
    }
    detect_model_file_named(path, file_name, catalog).map(ImportDetection::Model)
}

#[cfg(test)]
fn detect_local_model_file(
    path: &Path,
    catalog: &DetectionCatalog,
) -> Result<DetectionOutcome, String> {
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default();
    detect_model_file_named(path, file_name, catalog)
}

/// Detects a local file from its header only, using `file_name` for the format.
fn detect_model_file_named(
    path: &Path,
    file_name: &str,
    catalog: &DetectionCatalog,
) -> Result<DetectionOutcome, String> {
    let mut file = None;
    detect_model_header(file_name, catalog, |start, length| {
        if file.is_none() {
            file =
                Some(fs::File::open(path).map_err(|error| {
                    format!("Cannot open model file {}: {error}", path.display())
                })?);
        }
        let file = file.as_mut().expect("file is open");
        file.seek(SeekFrom::Start(start))
            .map_err(|error| format!("Cannot read model header {}: {error}", path.display()))?;
        let mut bytes = Vec::new();
        file.by_ref()
            .take(length)
            .read_to_end(&mut bytes)
            .map_err(|error| format!("Cannot read model header {}: {error}", path.display()))?;
        Ok(bytes)
    })
}

const GGUF_INITIAL_HEADER_BYTES: u64 = 1024 * 1024;
const MAX_GGUF_HEADER_BYTES: u64 = 16 * 1024 * 1024;
const MAX_REMOTE_CHECKS: usize = 24;

/// Detects a local or remote model from header bytes only, so both paths apply
/// identical rules. `fetch(start, length)` must return at most `length` bytes
/// beginning at `start`.
fn detect_model_header(
    file_name: &str,
    catalog: &DetectionCatalog,
    mut fetch: impl FnMut(u64, u64) -> Result<Vec<u8>, String>,
) -> Result<DetectionOutcome, String> {
    let profiles = catalog.profiles();
    let extension = Path::new(file_name)
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match extension.as_str() {
        "safetensors" => {
            let mut header = fetch(0, 8)?;
            let Some(length) = header
                .get(..8)
                .and_then(|prefix| <[u8; 8]>::try_from(prefix).ok())
                .map(u64::from_le_bytes)
            else {
                return Ok(detect_safetensors_header_with(
                    file_name, &header, &profiles,
                ));
            };
            header.truncate(8);
            if length > 0 && length <= MAX_MODEL_HEADER_BYTES - 8 {
                header.extend(fetch(8, length)?);
            }
            Ok(detect_safetensors_header_with(
                file_name, &header, &profiles,
            ))
        }
        "gguf" => {
            let header = fetch(0, GGUF_INITIAL_HEADER_BYTES)?;
            let outcome = detect_gguf_header_with(file_name, &header, &profiles);
            let truncated = header.len() as u64 == GGUF_INITIAL_HEADER_BYTES
                && matches!(&outcome, DetectionOutcome::Unsupported(reason) if reason.code == "invalid_header");
            if !truncated {
                return Ok(outcome);
            }
            let header = fetch(0, MAX_GGUF_HEADER_BYTES)?;
            Ok(detect_gguf_header_with(file_name, &header, &profiles))
        }
        "ckpt" | "pt" | "bin" => Ok(detect_safetensors_header_with(file_name, &[], &profiles)),
        _ => Ok(DetectionOutcome::Unsupported(
            dmstudio_resolver::UnsupportedReason {
                code: "unsupported_file_format".to_owned(),
                reason: "Supported model file formats are SafeTensors and GGUF.".to_owned(),
            },
        )),
    }
}

fn detect_lora_header(
    file_name: &str,
    mut fetch: impl FnMut(u64, u64) -> Result<Vec<u8>, String>,
) -> Result<LoraDetectionOutcome, String> {
    if !file_name.to_ascii_lowercase().ends_with(".safetensors") {
        return Ok(detect_lora_safetensors_header(file_name, &[]));
    }
    let mut header = fetch(0, 8)?;
    if let Some(length) = header
        .get(..8)
        .and_then(|prefix| <[u8; 8]>::try_from(prefix).ok())
        .map(u64::from_le_bytes)
    {
        header.truncate(8);
        if length > 0 && length <= MAX_MODEL_HEADER_BYTES - 8 {
            header.extend(fetch(8, length)?);
        }
    }
    Ok(detect_lora_safetensors_header(file_name, &header))
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct RemoteFileCompatibility {
    file_path: String,
    status: &'static str,
    architecture: Option<String>,
    role: Option<String>,
    code: Option<String>,
    reason: Option<String>,
    /// The same readiness rule My models applies after download; `None` when
    /// the header could not be checked.
    usability: Option<FileUsability>,
    /// A dedicated inpainting checkpoint: blocked for text-to-image but usable
    /// with a painted mask after download.
    inpainting_only: bool,
}

fn remote_lora_compatibility(
    file_path: String,
    outcome: Result<LoraDetectionOutcome, String>,
) -> RemoteFileCompatibility {
    let (status, architecture, code, reason) = match outcome {
        Ok(LoraDetectionOutcome::Detected(detection)) => (
            "detected",
            detection.family.map(|family| family.as_str().to_owned()),
            None,
            None,
        ),
        Ok(LoraDetectionOutcome::NotLora) => (
            "unsupported",
            None,
            Some("not_lora".to_owned()),
            Some("The file header does not contain recognizable LoRA tensors.".to_owned()),
        ),
        Ok(LoraDetectionOutcome::Unsupported(reason)) => {
            ("unsupported", None, Some(reason.code), Some(reason.reason))
        }
        Err(error) => ("unchecked", None, None, Some(error)),
    };
    RemoteFileCompatibility {
        file_path,
        status,
        architecture,
        role: Some("lora".to_owned()),
        code,
        reason,
        usability: None,
        inpainting_only: false,
    }
}

fn remote_compatibility(
    file_path: String,
    outcome: Result<DetectionOutcome, String>,
    catalog: &DetectionCatalog,
) -> RemoteFileCompatibility {
    let outcome = match outcome {
        Ok(outcome) => outcome,
        Err(error) => {
            return RemoteFileCompatibility {
                file_path,
                status: "unchecked",
                architecture: None,
                role: None,
                code: None,
                reason: Some(error),
                usability: None,
                inpainting_only: false,
            };
        }
    };
    let (status, architecture, role, _, _) = local_detection_fields(&outcome);
    let (code, reason) = match &outcome {
        DetectionOutcome::Detected(_) if status == "detected" => (None, None),
        DetectionOutcome::Detected(detection) => (
            Some("unsupported_component_role".to_owned()),
            Some(format!(
                "Recognized as {}, but this kind of component is not supported yet.",
                detection.architecture.as_str()
            )),
        ),
        DetectionOutcome::Ambiguous(ambiguity) => {
            (Some("ambiguous".to_owned()), Some(ambiguity.reason.clone()))
        }
        DetectionOutcome::Unsupported(reason) => {
            (Some(reason.code.clone()), Some(reason.reason.clone()))
        }
    };
    RemoteFileCompatibility {
        file_path,
        status,
        architecture,
        role,
        code,
        reason,
        inpainting_only: dmstudio_resolver::inpainting_checkpoint_usability(
            &outcome,
            &catalog.families,
        )
        .is_some_and(|checkpoint| checkpoint.inpainting_only),
        usability: Some(catalog.usability(&outcome)),
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct RemoteFileChecksResponse {
    api_version: &'static str,
    checks: Vec<RemoteFileCompatibility>,
}

#[tauri::command]
async fn check_hugging_face_files(
    repo_id: String,
    revision: String,
    file_paths: Vec<String>,
    storage: State<'_, StorageState>,
) -> Result<RemoteFileChecksResponse, String> {
    if file_paths.is_empty() || file_paths.len() > MAX_REMOTE_CHECKS {
        return Err(format!(
            "Check between 1 and {MAX_REMOTE_CHECKS} files at a time."
        ));
    }
    for path in &file_paths {
        validate_hugging_face_file_path(path)?;
    }
    let token = storage
        .credentials
        .get_optional(CatalogProvider::HuggingFace)
        .map_err(|error| error.to_string())?;
    let catalog = DetectionCatalog::bundled()?;
    tauri::async_runtime::spawn_blocking(move || {
        let client = HuggingFaceClient::new().map_err(|error| error.to_string())?;
        let checks = file_paths
            .into_iter()
            .map(|path| {
                let file_name = path.rsplit('/').next().unwrap_or(&path).to_owned();
                let outcome = detect_model_header(&file_name, &catalog, |start, length| {
                    client
                        .read_file_range(
                            &repo_id,
                            &revision,
                            &path,
                            start,
                            length,
                            token.as_deref(),
                        )
                        .map_err(|error| error.to_string())
                });
                remote_compatibility(path, outcome, &catalog)
            })
            .collect();
        Ok(RemoteFileChecksResponse {
            api_version: API_VERSION,
            checks,
        })
    })
    .await
    .map_err(|error| format!("Hugging Face file check task failed: {error}"))?
}

fn local_detection_fields(
    outcome: &DetectionOutcome,
) -> (
    &'static str,
    Option<String>,
    Option<String>,
    bool,
    Option<String>,
) {
    match outcome {
        DetectionOutcome::Detected(detection) => {
            let role = match &detection.component_role {
                ComponentRole::Checkpoint => Some("checkpoint"),
                ComponentRole::DiffusionModel => Some("diffusion-model"),
                ComponentRole::TextEncoder => Some("text-encoder"),
                ComponentRole::Vae => Some("vae"),
                ComponentRole::Unknown | ComponentRole::Lora => None,
            };
            let status = if role.is_some() {
                "detected"
            } else {
                "unsupported"
            };
            (
                status,
                Some(detection.architecture.as_str().to_owned()),
                role.map(str::to_owned),
                detection.confidence == Confidence::High,
                Some(
                    match &detection.format {
                        dmstudio_resolver::FileFormat::SafeTensors => "safetensors",
                        dmstudio_resolver::FileFormat::Gguf => "gguf",
                    }
                    .to_owned(),
                ),
            )
        }
        DetectionOutcome::Ambiguous(_) => ("ambiguous", None, None, false, None),
        DetectionOutcome::Unsupported(_) => ("unsupported", None, None, false, None),
    }
}

#[tauri::command]
async fn get_dependency_plan(
    recipe_id: String,
    detection: Option<DetectionOutcome>,
    storage: State<'_, StorageState>,
) -> Result<DependencyPlanResponse, String> {
    let bundled = bundled_recipe(&recipe_id)?;
    let local_inventory = present_local_components(&storage.registry, &storage.component_store)?;
    let mut response =
        dependency_plan_response(&bundled.recipe, detection.as_ref(), &local_inventory);
    if gated_access_is_needed(&bundled.recipe, &response.plan) {
        let token = storage
            .credentials
            .get_optional(CatalogProvider::HuggingFace)
            .map_err(|error| error.to_string())?;
        let access = bundled.recipe.gated_access.clone();
        let result = tauri::async_runtime::spawn_blocking(move || {
            check_gated_access(access.as_ref(), token.as_deref())
        })
        .await
        .map_err(|error| format!("Model access verification task failed: {error}"))?;
        apply_gated_access_result(&mut response.plan, result);
    }
    Ok(response)
}

#[tauri::command]
async fn confirm_dependency_download(
    app: AppHandle,
    recipe_id: String,
    detection: Option<DetectionOutcome>,
    approved_plan: DependencyPlan,
    confirmed: bool,
    storage: State<'_, StorageState>,
) -> Result<DownloadJobResponse, String> {
    if !confirmed {
        return Err("Explicit confirmation is required before downloading components.".to_owned());
    }

    let bundled = bundled_recipe(&recipe_id)?;
    let current_plan = plan_for(
        &bundled.recipe,
        detection.as_ref(),
        &present_local_components(&storage.registry, &storage.component_store)?,
    );
    validate_dependency_approval(&current_plan, &approved_plan, confirmed)?;

    if gated_access_is_needed(&bundled.recipe, &current_plan) {
        let token = storage
            .credentials
            .get_optional(CatalogProvider::HuggingFace)
            .map_err(|error| error.to_string())?;
        let access = bundled.recipe.gated_access.clone();
        tauri::async_runtime::spawn_blocking(move || {
            check_gated_access(access.as_ref(), token.as_deref())
        })
        .await
        .map_err(|error| format!("Model access verification task failed: {error}"))??;
    }

    let payload = serde_json::to_string(&DownloadJobPayload::Recipe {
        recipe_id: recipe_id.clone(),
        detection,
        approved_plan,
    })
    .map_err(|error| format!("Cannot save download request: {error}"))?;
    let job = storage
        .registry
        .enqueue_download_job(
            &bundled.recipe.display_name,
            DownloadJobKind::Recipe,
            &payload,
        )
        .map_err(|error| error.to_string())?;
    start_download_queue(app);
    Ok(DownloadJobResponse {
        api_version: API_VERSION,
        job: job.try_into()?,
    })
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

fn validate_dependency_retry(
    current: &DependencyPlan,
    approved: &DependencyPlan,
) -> Result<(), String> {
    let mut expected = approved.clone();
    for (current_component, expected_component) in
        current.components.iter().zip(&mut expected.components)
    {
        let safely_cached = expected_component.status == DependencyStatus::Downloadable
            && current_component.status == DependencyStatus::Cached
            && current_component.requirement_id == expected_component.requirement_id
            && current_component.role == expected_component.role
            && current_component.source == expected_component.source
            && current_component.size_bytes == expected_component.size_bytes
            && current_component.local_sha256.is_some();
        if safely_cached {
            expected_component.status = DependencyStatus::Cached;
            expected_component.local_sha256 = current_component.local_sha256.clone();
            expected_component.explanation = current_component.explanation.clone();
        }
    }
    if current.components.len() == expected.components.len() {
        expected.status = current.status.clone();
    }
    if current != &expected {
        return Err(
            "The dependency plan changed; review the current plan before retrying downloads."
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
        if record.status != "available" {
            continue;
        }
        let role = match record.role.as_deref() {
            None | Some("unknown") => dmstudio_resolver::DependencyRole::Unknown,
            Some("checkpoint") => dmstudio_resolver::DependencyRole::Checkpoint,
            Some("diffusion-model") => dmstudio_resolver::DependencyRole::DiffusionModel,
            Some("text-encoder") => dmstudio_resolver::DependencyRole::TextEncoder,
            Some("text-encoder-llm") => dmstudio_resolver::DependencyRole::TextEncoderLlm,
            Some("vision-encoder-llm") => dmstudio_resolver::DependencyRole::VisionEncoderLlm,
            Some("tokenizer") => dmstudio_resolver::DependencyRole::Tokenizer,
            Some("vae") => dmstudio_resolver::DependencyRole::Vae,
            Some("lora") => dmstudio_resolver::DependencyRole::Lora,
            Some(role) => return Err(format!("Unsupported local component role: {role}")),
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

fn present_local_components(
    registry: &Registry,
    store: &ComponentStore,
) -> Result<Vec<LocalComponent>, String> {
    let catalog = DetectionCatalog::bundled()?;
    let _inventory_lock = store.inventory_lock().map_err(|error| error.to_string())?;
    let present = |path: &Path, size: Option<u64>| -> Result<bool, String> {
        match fs::metadata(path) {
            Ok(metadata) => {
                Ok(metadata.is_file() && size.is_none_or(|size| size == metadata.len()))
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(format!(
                "Cannot inspect local file {}: {error}",
                path.display()
            )),
        }
    };
    let mut available = std::collections::HashSet::new();
    for imported in registry
        .list_local_imports()
        .map_err(|error| error.to_string())?
    {
        let mut file = inspect_import_file(imported, store, &catalog)?;
        if file.imported.sha256.is_none()
            && pinned_component_matches(&catalog, file.imported.size_bytes, None)
        {
            refresh_stale_detection(&mut file, registry, &catalog)?;
        }
        let imported = file.imported;
        if let Some(sha256) = &imported.sha256 {
            let path = store
                .local_import_path(&imported)
                .map_err(|error| error.to_string())?;
            if present(&path, Some(imported.size_bytes))? {
                if tokenizer_pin_matches(&catalog, imported.size_bytes, Some(sha256)) {
                    validate_tokenizer_file(&path, imported.size_bytes, sha256)?;
                }
                available.insert(sha256.clone());
            }
        }
    }
    let records = registry
        .list_components()
        .map_err(|error| error.to_string())?;
    for record in &records {
        if record.status == "available" && record.relative_path.is_some() {
            let path = store
                .stored_component_path(&record.sha256)
                .map_err(|error| error.to_string())?;
            if present(&path, record.size_bytes)? {
                if let Some(size) = record
                    .size_bytes
                    .filter(|size| tokenizer_pin_matches(&catalog, *size, Some(&record.sha256)))
                {
                    validate_tokenizer_file(&path, size, &record.sha256)?;
                }
                available.insert(record.sha256.clone());
            }
        }
    }
    local_components(
        records
            .into_iter()
            .filter(|record| available.contains(&record.sha256))
            .collect(),
    )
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

#[allow(clippy::too_many_arguments)]
fn download_planned_components(
    recipe_yaml: &str,
    recipe: &Recipe,
    plan: &DependencyPlan,
    registry: &Registry,
    session: &DownloadSession<'_>,
    download_event: &str,
    cancellation: Arc<DownloadCancellation>,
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
        if requirement.role == DependencyRole::Tokenizer
            && (!file.to_ascii_lowercase().ends_with(".json")
                || revision.is_none()
                || sha256.is_none()
                || requirement
                    .size_bytes
                    .is_none_or(|size| size > MAX_TOKENIZER_BYTES))
        {
            return Err(format!(
                "Tokenizer {} requires a size-bounded JSON file pinned by revision and SHA-256.",
                requirement.id
            ));
        }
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
        let mut report_progress = |progress: DownloadProgress| {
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
        };
        let stored = session
            .download(&spec, cancellation.clone(), &mut report_progress)
            .map_err(|error| format!("{}: {error}", requirement.id))?;
        if requirement.role == DependencyRole::Tokenizer {
            validate_tokenizer_file(&stored.path, stored.size_bytes, &stored.sha256)
                .map_err(|error| format!("{}: {error}", requirement.id))?;
        }
        if requirement.role == DependencyRole::Lora {
            // Recipe associations cover model slots only; an adapter is
            // registered like any downloaded LoRA so Create can apply it.
            register_downloaded_file(
                registry,
                session.store,
                &stored,
                file,
                &DetectionCatalog::bundled()?,
            )?;
        } else {
            record_setup_component(session.store, &recipe_revision, requirement, &stored)?;
        }
        registry
            .bookmark_downloaded_model(
                &ModelBookmark {
                    kind: BookmarkKind::HuggingFace,
                    model_id: repo_id.clone(),
                    display_name: repo_id.clone(),
                    creator: repo_id.split('/').next().map(str::to_owned),
                    architecture: None,
                    source_path: None,
                    mature: None,
                    file_hashes: vec![stored.sha256.clone()],
                },
                &format!("recipe:{download_event}:{}", requirement.id),
            )
            .map_err(|error| {
                format!("File downloaded, but its model bookmark could not be saved: {error}")
            })?;
        downloaded.push(stored);
    }
    Ok(downloaded)
}

/// Records a stored file as the setup requirement it satisfies, so readiness
/// finds it by role. Files from a pinned source are recorded as verified.
fn record_setup_component(
    store: &ComponentStore,
    recipe_revision: &str,
    requirement: &dmstudio_resolver::ComponentRequirement,
    stored: &StoredComponent,
) -> Result<(), String> {
    let pinned = matches!(
        &requirement.source,
        Some(SourceReference::HuggingFace { sha256, revision, .. })
            if sha256.is_some() || revision.is_some()
    );
    store
        .associate_recipe_component(
            recipe_revision,
            stored,
            requirement.role.as_str(),
            if pinned { "verified" } else { "uncertain" },
        )
        .map_err(|error| error.to_string())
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
    execution_policy: Result<&'static str, &'static str>,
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
        runtime.execution_policy,
    );
    Ok(HardwareFitResponse {
        api_version: API_VERSION,
        hardware,
        fit,
        reference,
    })
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct FitEstimatesResponse {
    api_version: &'static str,
    estimates: Vec<dmstudio_resolver::FitEstimate>,
}

const MAX_FIT_ESTIMATES: usize = 256;

fn fit_estimates(
    queries: &[dmstudio_resolver::EstimateQuery],
    hardware: impl FnOnce() -> dmstudio_resolver::HardwareSnapshot,
) -> Result<Vec<dmstudio_resolver::FitEstimate>, String> {
    if queries.len() > MAX_FIT_ESTIMATES {
        return Err(format!(
            "At most {MAX_FIT_ESTIMATES} fit estimates can be requested at once."
        ));
    }
    let hardware = hardware();
    Ok(queries
        .iter()
        .map(|query| dmstudio_resolver::estimate_memory(query, &hardware))
        .collect())
}

/// Advisory size-based estimates (ADR-018). Detects hardware once per batch.
#[tauri::command(async)]
fn estimate_model_fit(
    queries: Vec<dmstudio_resolver::EstimateQuery>,
) -> Result<FitEstimatesResponse, String> {
    Ok(FitEstimatesResponse {
        api_version: API_VERSION,
        estimates: fit_estimates(&queries, || hardware::detect_hardware().snapshot)?,
    })
}

fn reference_fit(
    query: &FitQuery,
    hardware: &dmstudio_resolver::HardwareSnapshot,
    profiles: &[FitProfile],
    bridge_digest: Result<&str, &str>,
    execution_policy: Result<&str, &str>,
) -> FitResult {
    let verified = query.workload.as_ref().is_some_and(|identity| {
        bridge_digest.is_ok_and(|digest| digest == identity.bridge_sha256)
            && execution_policy.is_ok_and(|policy| identity.execution_policy == policy)
            && Backend::for_current_platform()
                .is_ok_and(|backend| backend.as_str() == identity.backend)
    });
    let mut fit = estimate_fit(query, hardware, if verified { profiles } else { &[] });
    if !verified {
        fit.limitations.push(match (bridge_digest, execution_policy) {
            (Err(error), _) | (_, Err(error)) => error.to_owned(),
            _ => "The configured native build or execution policy does not match the measured reference workload. Re-measuring is optional; the advisory estimate still applies.".to_owned(),
        });
    }
    fit.limitations.push("Optional measured evidence for one exact reference workload. It does not rate other models or settings; use the advisory estimate for those.".to_owned());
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

/// Where `make native` places the bridge in a repository checkout (DMS-041).
fn native_development_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(3)
        .expect("desktop crate lives at apps/desktop/src-tauri")
        .join("target")
        .join("native")
        .join("bin")
}

fn bridge_library_path(
    override_path: Option<std::ffi::OsString>,
    development_dir: Option<&Path>,
    resource_dir: &Path,
    bridge_name: &str,
) -> PathBuf {
    override_path
        .map(PathBuf::from)
        .unwrap_or_else(|| development_dir.unwrap_or(resource_dir).join(bridge_name))
}

pub fn run() {
    tauri::Builder::default()
        .plugin(logging::plugin())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            logging::event("app_starting");
            let paths =
                AppDataPaths::create(app.path().app_data_dir()?, app.path().app_cache_dir()?)?;
            let registry = Registry::open(paths.registry_path())?;
            registry.mark_running_download_jobs_interrupted()?;
            let credentials = CatalogCredentialStore::new(registry.clone());
            let recovery_backup = registry
                .recovery_backup()
                .map(|path| path.to_string_lossy().into_owned());
            app.manage(DownloadGate::default());
            app.manage(DownloadQueueState::default());
            app.manage(mcp::McpServerState::default());
            app.manage(StorageState {
                component_store: ComponentStore::open(&paths, registry.clone())?,
                registry,
                credentials,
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
            let bridge_library = Some(bridge_library_path(
                std::env::var_os("DMS_SD_BRIDGE"),
                cfg!(debug_assertions)
                    .then(native_development_dir)
                    .as_deref(),
                &resource_dir,
                bridge_name,
            ));
            let backend = Backend::for_current_platform().unwrap_or(Backend::Metal);
            let runtime_bridge_library = bridge_library.clone();
            let supervisor = WorkerSupervisor::new(WorkerConfig {
                executable,
                arguments: Vec::new(),
                environment: Vec::new(),
                bridge_library: bridge_library.clone(),
                backend,
                startup_timeout: Duration::from_secs(10),
                request_timeout: Duration::from_secs(60 * 60),
                idle_ttl: WORKER_IDLE_TTL,
            });
            let max_loaded_models = app
                .state::<StorageState>()
                .registry
                .get_settings()?
                .max_loaded_models;
            if let Err(error) = supervisor.set_resident_limit(max_loaded_models) {
                log::warn!("ignoring the saved loaded model limit: {error}");
            }
            app.manage(FitRuntime {
                bridge_library,
                execution_policy: supervisor.execution_policy(),
            });
            let storage = app.state::<StorageState>();
            let queue_events = app.handle().clone();
            app.manage(generation::GenerationState::new(
                supervisor.clone(),
                storage.component_store.clone(),
                storage.registry.clone(),
                generation::GenerationPaths::create(paths.data_dir(), paths.cache_dir())?,
                generation::RuntimeIdentity::new(backend, runtime_bridge_library),
                move |job| {
                    let _ = queue_events.emit(generation::GENERATION_QUEUE_EVENT, job);
                },
            ));
            app.manage(supervisor);
            let storage = app.state::<StorageState>();
            let mcp_server = app.state::<mcp::McpServerState>();
            if storage.registry.get_settings()?.mcp_server_enabled {
                let credentials = McpCredentialStore::new(storage.registry.clone());
                let token = match credentials.get_optional()? {
                    Some(token) => token,
                    None => {
                        let token = mcp::generate_access_token().map_err(std::io::Error::other)?;
                        credentials.set(&token)?;
                        token
                    }
                };
                if let Err(error) = mcp_server
                    .set_token(token)
                    .and_then(|()| mcp_server.start(app.handle().clone()))
                {
                    logging::event("mcp_server_start_failed");
                    log::error!("{error}");
                }
            }
            start_download_queue(app.handle().clone());
            logging::event("app_ready");
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            logging::get_logging_status,
            logging::record_ui_diagnostic,
            get_core_status,
            get_capabilities,
            get_hardware_fit,
            estimate_model_fit,
            get_user_settings,
            set_user_settings,
            loaded_models::get_loaded_models,
            loaded_models::unload_loaded_model,
            loaded_models::unload_all_loaded_models,
            loaded_models::set_max_loaded_models,
            get_mcp_connection_settings,
            set_mcp_server_enabled,
            rotate_mcp_access_token,
            store_catalog_credential,
            get_catalog_credential_status,
            open_hugging_face_model_page,
            open_model_description_link,
            remove_catalog_credential,
            get_data_recovery_status,
            list_catalog_recipes,
            list_model_bookmarks,
            set_model_bookmark,
            search_hugging_face_models,
            get_hugging_face_model,
            get_hugging_face_description,
            check_hugging_face_files,
            enqueue_hugging_face_download,
            search_civitai_models,
            search_civitai_loras,
            get_civitai_model,
            get_civitai_version_examples,
            check_civitai_files,
            enqueue_civitai_download,
            open_civitai_model_page,
            list_local_imports,
            list_download_jobs,
            retry_download_job,
            cancel_download_job,
            reveal_local_model_file,
            list_partial_downloads,
            remove_partial_download,
            review_local_file_removal,
            remove_local_file,
            import_local_models,
            pick_local_model_paths,
            get_dependency_plan,
            confirm_dependency_download,
            generation::get_generation_options,
            generation::get_setup_editor,
            generation::save_custom_setup,
            generation::delete_custom_setup,
            generation::pick_generation_source_image,
            generation::use_gallery_image_as_source,
            generation::use_civitai_example_as_source,
            generation::get_generation_source_image,
            generation::release_generation_source_image,
            generation::save_generation_mask,
            generation::get_generation_mask,
            generation::release_generation_mask,
            generation::enqueue_generation,
            generation::list_generation_jobs,
            generation::cancel_generation,
            generation::retry_generation,
            generation::get_generation_image,
            gallery::list_gallery_images,
            gallery::sync_gallery_images,
            gallery::get_gallery_image_details,
            gallery::set_gallery_image_content_rating,
            gallery::get_gallery_image,
            gallery::get_gallery_thumbnail,
            gallery::check_gallery_rerun,
            gallery::reveal_gallery_image,
            gallery::delete_gallery_image
        ])
        .run(tauri::generate_context!())
        .expect("error while running DM Studio");
}

#[cfg(test)]
mod tests {
    use super::{
        bridge_library_path, bundled_recipe, bundled_recipes, civitai_download_error,
        civitai_download_spec, collect_local_model_files, core_capabilities, core_status,
        detect_local_model_file, hugging_face_model_page_url, hugging_face_resolve_url,
        native_development_dir, plan_for, validate_civitai_download_request,
        validate_dependency_approval, validate_dependency_retry,
        validate_hugging_face_download_identity, validate_hugging_face_file_path, DetectionCatalog,
        DetectionOutcome, DownloadGate, ServiceState, API_VERSION,
    };
    use dmstudio_data::{
        AppDataPaths, ComponentStore, DownloadCancellation, LocalImportRecord, Registry,
    };
    use dmstudio_resolver::{
        Architecture, BundledData, BundledKind, DependencyPlan, DependencyPlanStatus,
        DependencyRole, DependencyStatus, FileUsability, PlannedComponent, SourceReference,
    };
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    #[test]
    fn setup_dependency_inventory_includes_adapters_but_rejects_unknown_roles() {
        let record = |role: Option<&str>| dmstudio_data::RegisteredComponent {
            sha256: "a".repeat(64),
            format: Some("safetensors".to_owned()),
            size_bytes: Some(12),
            relative_path: None,
            status: "available".to_owned(),
            role: role.map(str::to_owned),
            compatibility_status: Some("uncertain".to_owned()),
            source_uri: None,
            source_revision: None,
            source_license: None,
        };
        let components = super::local_components(vec![
            record(Some("checkpoint")),
            record(Some("lora")),
            record(Some("text-encoder-llm")),
            record(Some("vision-encoder-llm")),
            record(Some("tokenizer")),
            record(Some("unknown")),
            record(None),
        ])
        .unwrap();
        let roles: Vec<_> = components.iter().map(|component| component.role).collect();
        assert_eq!(
            roles,
            [
                DependencyRole::Checkpoint,
                DependencyRole::Lora,
                DependencyRole::TextEncoderLlm,
                DependencyRole::VisionEncoderLlm,
                DependencyRole::Tokenizer,
                DependencyRole::Unknown,
                DependencyRole::Unknown
            ]
        );
        assert!(super::local_components(vec![record(Some("not-a-role"))]).is_err());
    }

    #[test]
    fn bridge_override_takes_precedence_over_every_default_location() {
        let path = bridge_library_path(
            Some("/custom/bridge.dylib".into()),
            Some(Path::new("/repo/target/native/bin")),
            Path::new("/resources"),
            "libdmstudio-sdcpp-bridge.dylib",
        );
        assert_eq!(path, PathBuf::from("/custom/bridge.dylib"));
    }

    #[test]
    fn development_builds_use_the_native_build_directory() {
        let path = bridge_library_path(
            None,
            Some(Path::new("/repo/target/native/bin")),
            Path::new("/resources"),
            "dmstudio-sdcpp-bridge.dll",
        );
        assert_eq!(
            path,
            Path::new("/repo/target/native/bin").join("dmstudio-sdcpp-bridge.dll")
        );
    }

    #[test]
    fn release_builds_use_the_bundled_resource_directory() {
        let path = bridge_library_path(
            None,
            None,
            Path::new("/resources"),
            "libdmstudio-sdcpp-bridge.so",
        );
        assert_eq!(
            path,
            Path::new("/resources").join("libdmstudio-sdcpp-bridge.so")
        );
    }

    #[test]
    fn native_development_directory_is_target_native_bin_at_the_repository_root() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(3)
            .unwrap();
        assert!(root.join("Cargo.lock").is_file());
        assert_eq!(
            native_development_dir(),
            root.join("target").join("native").join("bin")
        );
    }

    #[test]
    fn model_page_links_only_open_valid_hugging_face_repository_pages() {
        assert_eq!(
            hugging_face_model_page_url("owner/model.v1-GGUF").unwrap(),
            "https://huggingface.co/owner/model.v1-GGUF"
        );
        for invalid in [
            "",
            "owner",
            "../model",
            "owner/..",
            "owner/model/extra",
            "owner/model?x=1",
            "owner/model#x",
            "https://evil.example/a",
            "owner\\model/name",
        ] {
            assert!(hugging_face_model_page_url(invalid).is_err(), "{invalid}");
        }
    }

    fn temp_dir() -> PathBuf {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(3)
            .unwrap();
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let directory = root.join("tmp").join(format!(
            "dmstudio-import-test-{}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&directory).unwrap();
        directory
    }

    #[test]
    fn downloaded_models_keep_their_format_when_stored_under_a_content_hash() {
        let directory = temp_dir();
        let paths = AppDataPaths::create(directory.join("data"), directory.join("cache")).unwrap();
        let registry = Registry::open(paths.registry_path()).unwrap();
        let store = ComponentStore::open(&paths, registry.clone()).unwrap();
        let json =
            include_bytes!("../../../../crates/dmstudio-resolver/tests/fixtures/sd15.header.json");
        let mut bytes = (json.len() as u64).to_le_bytes().to_vec();
        bytes.extend_from_slice(json);
        let original = directory.join("checkpoint.safetensors");
        fs::write(&original, bytes).unwrap();
        let component = store.import_local_copy(&original).unwrap();
        let catalog = DetectionCatalog::bundled().unwrap();
        let outcome =
            super::detect_model_file_named(&component.path, "checkpoint.safetensors", &catalog)
                .unwrap();
        assert!(matches!(outcome, DetectionOutcome::Detected(_)));
        let legacy = detect_local_model_file(&component.path, &catalog).unwrap();
        let imported = LocalImportRecord {
            display_name: "checkpoint.safetensors".to_owned(),
            architecture: None,
            status: "unsupported".to_owned(),
            source_path: component.path.to_str().unwrap().to_owned(),
            sha256: Some(component.sha256.clone()),
            format: None,
            size_bytes: component.size_bytes,
            detection_json: serde_json::to_string(&legacy).unwrap(),
            relative_path: Some(store.relative_path(&component).unwrap()),
            role: None,
            confident: false,
        };
        registry.register_local_import(&imported).unwrap();
        let list = super::local_import_files(&registry, &store).unwrap();
        assert_eq!(list.imports[0].imported.status, "detected");
        assert_eq!(
            list.imports[0].imported.format.as_deref(),
            Some("safetensors")
        );
        assert_eq!(registry.list_local_imports().unwrap()[0].status, "detected");
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn managed_lora_import_keeps_its_identity_and_is_not_a_checkpoint() {
        let directory = temp_dir();
        let paths = AppDataPaths::create(directory.join("data"), directory.join("cache")).unwrap();
        let registry = Registry::open(paths.registry_path()).unwrap();
        let store = ComponentStore::open(&paths, registry.clone()).unwrap();
        let json = br#"{
          "lora_unet_a_attn2_to_k.lora_down.weight":{"dtype":"F16","shape":[8,768],"data_offsets":[0,0]},
          "lora_unet_a_attn2_to_k.lora_up.weight":{"dtype":"F16","shape":[320,8],"data_offsets":[0,0]}
        }"#;
        let mut bytes = (json.len() as u64).to_le_bytes().to_vec();
        bytes.extend_from_slice(json);
        let original = directory.join("adapter.safetensors");
        fs::write(&original, bytes).unwrap();
        let component = store.import_local_copy(&original).unwrap();
        let catalog = DetectionCatalog::bundled().unwrap();
        let imported = super::register_downloaded_file(
            &registry,
            &store,
            &component,
            "adapter.safetensors",
            &catalog,
        )
        .unwrap();
        assert_eq!(imported.role.as_deref(), Some("lora"));
        assert_eq!(
            imported.architecture.as_deref(),
            Some("stable-diffusion-1.5")
        );
        let listed = super::local_import_files(&registry, &store).unwrap();
        assert_eq!(listed.imports[0].imported.role.as_deref(), Some("lora"));
        assert_eq!(
            registry.list_components().unwrap()[0]
                .compatibility_status
                .as_deref(),
            Some("uncertain")
        );
        assert!(!matches!(
            listed.imports[0].usability,
            FileUsability::Ready { .. }
        ));
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn remote_header_checks_fetch_only_the_safetensors_header() {
        let catalog = DetectionCatalog::bundled().unwrap();
        let json =
            include_bytes!("../../../../crates/dmstudio-resolver/tests/fixtures/sd15.header.json");
        let mut file = (json.len() as u64).to_le_bytes().to_vec();
        file.extend_from_slice(json);
        file.extend_from_slice(&[0; 4096]);
        let mut reads = Vec::new();
        let outcome = super::detect_model_header("model.safetensors", &catalog, |start, length| {
            reads.push((start, length));
            let start = usize::try_from(start).unwrap();
            let end = (start + usize::try_from(length).unwrap()).min(file.len());
            Ok(file[start..end].to_vec())
        })
        .unwrap();
        assert!(matches!(outcome, DetectionOutcome::Detected(_)));
        assert_eq!(reads, vec![(0, 8), (8, json.len() as u64)]);

        let summary =
            super::remote_compatibility("model.safetensors".to_owned(), Ok(outcome), &catalog);
        assert_eq!(summary.status, "detected");
        assert_eq!(
            summary.architecture.as_deref(),
            Some("stable-diffusion-1.5")
        );

        let mut reads = 0;
        let outcome = super::detect_model_header("model.bin", &catalog, |_, _| {
            reads += 1;
            Ok(Vec::new())
        })
        .unwrap();
        assert_eq!(reads, 0, "unsupported formats never touch the network");
        let summary = super::remote_compatibility("model.bin".to_owned(), Ok(outcome), &catalog);
        assert_eq!(summary.status, "unsupported");
        assert!(summary.reason.is_some());

        let summary =
            super::remote_compatibility("x.gguf".to_owned(), Err("offline".to_owned()), &catalog);
        assert_eq!(summary.status, "unchecked");
        assert_eq!(summary.reason.as_deref(), Some("offline"));
    }

    #[test]
    fn remote_lora_checks_are_bounded_and_do_not_treat_adapters_as_checkpoints() {
        let json = br#"{
          "lora_unet_a_attn2_to_k.lora_down.weight":{"dtype":"F16","shape":[8,768],"data_offsets":[0,0]},
          "lora_unet_a_attn2_to_k.lora_up.weight":{"dtype":"F16","shape":[320,8],"data_offsets":[0,0]}
        }"#;
        let mut bytes = (json.len() as u64).to_le_bytes().to_vec();
        bytes.extend_from_slice(json);
        bytes.extend_from_slice(&[0; 20]);
        let mut reads = Vec::new();
        let outcome = super::detect_lora_header("style.safetensors", |start, length| {
            reads.push((start, length));
            let start = usize::try_from(start).unwrap();
            let end = (start + usize::try_from(length).unwrap()).min(bytes.len());
            Ok(bytes[start..end].to_vec())
        })
        .unwrap();
        assert!(matches!(
            outcome,
            dmstudio_resolver::LoraDetectionOutcome::Detected(_)
        ));
        assert_eq!(reads, [(0, 8), (8, json.len() as u64)]);
        let check = super::remote_lora_compatibility("1".to_owned(), Ok(outcome));
        assert_eq!(check.role.as_deref(), Some("lora"));
        assert_eq!(check.architecture.as_deref(), Some("stable-diffusion-1.5"));
        assert!(check.usability.is_none());

        let mut reads = 0;
        let outcome = super::detect_lora_header("style.gguf", |_, _| {
            reads += 1;
            Ok(Vec::new())
        })
        .unwrap();
        assert!(matches!(
            outcome,
            dmstudio_resolver::LoraDetectionOutcome::Unsupported(_)
        ));
        assert_eq!(reads, 0);
    }

    #[test]
    fn remote_gguf_checks_expand_the_read_only_when_metadata_is_truncated() {
        let mut reads = Vec::new();
        let outcome = super::detect_model_header(
            "model.gguf",
            &DetectionCatalog::default(),
            |start, length| {
                reads.push((start, length));
                Ok(vec![0; usize::try_from(length).unwrap()])
            },
        )
        .unwrap();
        assert!(matches!(outcome, DetectionOutcome::Unsupported(_)));
        assert_eq!(
            reads,
            vec![(0, 1024 * 1024), (0, 16 * 1024 * 1024)],
            "a full first read retries once with the 16 MiB metadata cap"
        );

        let mut reads = 0;
        super::detect_model_header("small.gguf", &DetectionCatalog::default(), |_, _| {
            reads += 1;
            Ok(b"GGUF".to_vec())
        })
        .unwrap();
        assert_eq!(reads, 1, "a short file is not read again");
    }

    #[test]
    fn local_library_persists_locations_checks_presence_and_reveals_only_registered_files() {
        let directory = temp_dir();
        let paths = AppDataPaths::create(directory.join("data"), directory.join("cache")).unwrap();
        let registry = Registry::open(paths.registry_path()).unwrap();
        let store = ComponentStore::open(&paths, registry.clone()).unwrap();
        let original = directory.join("original.safetensors");
        fs::write(&original, b"local model bytes").unwrap();
        let mut imported = LocalImportRecord {
            display_name: "original.safetensors".to_owned(),
            architecture: None,
            status: "unsupported".to_owned(),
            source_path: original.to_str().unwrap().to_owned(),
            sha256: Some(super::file_sha256(&original).unwrap()),
            format: Some("safetensors".to_owned()),
            size_bytes: fs::metadata(&original).unwrap().len(),
            detection_json: "{}".to_owned(),
            relative_path: None,
            role: None,
            confident: false,
        };
        registry.register_local_import(&imported).unwrap();
        let list = super::local_import_files(&registry, &store).unwrap();
        assert!(list.imports[0].available);
        assert_eq!(list.imports[0].file_path, imported.source_path);
        assert_eq!(
            super::registered_import_file(&imported.source_path, &registry, &store).unwrap(),
            original
        );
        assert!(super::registered_import_file("unregistered", &registry, &store).is_err());
        fs::write(&original, b"changed").unwrap();
        assert!(
            !super::local_import_files(&registry, &store)
                .unwrap()
                .imports[0]
                .available
        );
        assert!(super::registered_import_file(&imported.source_path, &registry, &store).is_err());

        fs::write(&original, b"local model bytes").unwrap();
        let component = store.import_local_copy(&original).unwrap();
        imported.relative_path = Some(store.relative_path(&component).unwrap());
        registry.register_local_import(&imported).unwrap();
        fs::remove_file(&original).unwrap();
        let reopened = Registry::open(paths.registry_path()).unwrap();
        let list = super::local_import_files(&reopened, &store).unwrap();
        assert!(list.imports[0].available);
        assert_eq!(Path::new(&list.imports[0].file_path), component.path);
        assert_eq!(
            super::registered_import_file(&imported.source_path, &reopened, &store).unwrap(),
            component.path
        );
        let json = serde_json::to_value(&list).unwrap();
        assert_eq!(json["imports"][0]["sourcePath"], imported.source_path);
        assert_eq!(json["imports"][0]["available"], true);
        assert_eq!(
            json["imports"][0]["filePath"],
            component.path.to_str().unwrap()
        );
        imported.relative_path = Some("../outside".to_owned());
        assert!(
            super::inspect_import_file(imported.clone(), &store, &DetectionCatalog::default())
                .is_err()
        );
        fs::remove_file(&component.path).unwrap();
        assert!(
            !super::local_import_files(&reopened, &store)
                .unwrap()
                .imports[0]
                .available
        );
        assert!(super::registered_import_file(&imported.source_path, &reopened, &store).is_err());
        fs::remove_dir_all(directory).unwrap();
    }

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
    fn reports_a_configured_worker_as_available_without_recovery_guidance() {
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
                "hardware.estimate",
                "settings.read",
                "settings.write",
                "catalog.credentials",
                "diagnostics.local",
                "data.recovery",
                "model.catalog.list",
                "model.bookmarks",
                "model.catalog.huggingface.search",
                "model.catalog.huggingface.details",
                "model.catalog.huggingface.description",
                "model.catalog.huggingface.inspect",
                "model.catalog.huggingface.download",
                "model.catalog.civitai.search",
                "model.catalog.civitai.details",
                "model.catalog.civitai.inspect",
                "model.catalog.civitai.download",
                "model.local.import",
                "model.dependencies.plan",
                "model.dependencies.download",
                "generation.text_to_image",
                "generation.gallery"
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
    fn dependency_retry_accepts_only_downloaded_components_becoming_verified_cached() {
        let source = SourceReference::HuggingFace {
            repo_id: "owner/model".to_owned(),
            file: "model.safetensors".to_owned(),
            revision: Some("revision".to_owned()),
            sha256: Some("a".repeat(64)),
        };
        let approved = DependencyPlan {
            recipe_id: "sd15".to_owned(),
            recipe_revision: 1,
            architecture: Architecture::StableDiffusion15,
            status: DependencyPlanStatus::ReadyToDownload,
            components: vec![PlannedComponent {
                requirement_id: "checkpoint".to_owned(),
                role: DependencyRole::Checkpoint,
                status: DependencyStatus::Downloadable,
                source: Some(source.clone()),
                size_bytes: Some(100),
                local_sha256: None,
                explanation: "Needs download.".to_owned(),
            }],
            unresolved: Vec::new(),
        };
        let mut current = approved.clone();
        current.status = DependencyPlanStatus::Complete;
        current.components[0].status = DependencyStatus::Cached;
        current.components[0].local_sha256 = Some("a".repeat(64));
        current.components[0].explanation = "Verified local component.".to_owned();

        assert!(validate_dependency_retry(&current, &approved).is_ok());

        current.components[0].source = Some(SourceReference::HuggingFace {
            repo_id: "different/model".to_owned(),
            file: "model.safetensors".to_owned(),
            revision: Some("revision".to_owned()),
            sha256: Some("a".repeat(64)),
        });
        assert!(validate_dependency_retry(&current, &approved)
            .unwrap_err()
            .contains("plan changed"));
    }

    #[test]
    fn dependency_plan_exposes_restricted_model_terms_before_confirmation() {
        let bundled = bundled_recipe("qwen-image-2-1").unwrap();
        let response = super::dependency_plan_response(&bundled.recipe, None, &[]);
        let json = serde_json::to_value(response).unwrap();
        assert!(json["licenseHint"]
            .as_str()
            .unwrap()
            .contains("non-commercial research"));
        assert_eq!(json["plan"]["recipeId"], "qwen-image-2-1");
    }

    #[test]
    fn updated_family_recipes_register_without_replacing_existing_revision_history() {
        let directory = temp_dir();
        let registry = Registry::open(directory.join("registry.sqlite3")).unwrap();
        for id in [
            "moss-image-base",
            "moss-image-sft",
            "krea-2-raw",
            "krea-2-turbo",
            "qwen-image",
            "qwen-image-2-1",
            "qwen-image-2-1-turbo",
        ] {
            let bundled = bundled_recipe(id).unwrap();
            let legacy_yaml = format!(
                "# Earlier development recipe contents.\n{}",
                bundled.yaml.replacen(
                    &format!("revision: {}", bundled.recipe.revision),
                    "revision: 1",
                    1,
                )
            );
            let legacy_id = registry
                .register_recipe_revision(id, 1, &legacy_yaml, "bundled")
                .unwrap();
            let updated_id = registry
                .register_recipe_revision(id, bundled.recipe.revision, bundled.yaml, "bundled")
                .unwrap_or_else(|error| panic!("{id}: {error}"));
            assert_ne!(legacy_id, updated_id);
            assert_eq!(
                registry
                    .register_recipe_revision(id, 1, &legacy_yaml, "bundled")
                    .unwrap(),
                legacy_id
            );
            assert!(registry
                .register_recipe_revision(id, 1, bundled.yaml, "bundled")
                .is_err());
        }
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn krea_setups_pin_the_encoder_filename_present_in_the_upstream_revision() {
        for id in ["krea-2-raw", "krea-2-turbo"] {
            let bundled = bundled_recipe(id).unwrap();
            let encoder = bundled
                .recipe
                .dependencies
                .iter()
                .find(|component| component.id == "krea-qwen3vl-llm")
                .unwrap();
            assert_eq!(
                encoder.source,
                Some(dmstudio_resolver::SourceReference::HuggingFace {
                    repo_id: "Qwen/Qwen3-VL-4B-Instruct-GGUF".to_owned(),
                    file: "Qwen3VL-4B-Instruct-Q4_K_M.gguf".to_owned(),
                    revision: Some("1cd86afb9a95c410a6038ab3b40d8b578c892266".to_owned()),
                    sha256: Some(
                        "66358cb18bb6b3b1b6675aa412c7a88ef01d228f481184d13668e5201c730a0a"
                            .to_owned(),
                    ),
                })
            );
            assert_eq!(encoder.size_bytes, Some(2_497_281_664));
        }
    }

    #[test]
    fn gated_setups_require_access_to_the_official_model_declared_by_the_recipe() {
        for (recipe, expected_repo, expected_file) in [
            ("krea-2-raw", "krea/Krea-2-Raw", "raw.safetensors"),
            ("krea-2-turbo", "krea/Krea-2-Turbo", "turbo.safetensors"),
        ] {
            let bundled = bundled_recipe(recipe).unwrap();
            let access = bundled.recipe.gated_access.as_ref();
            assert_eq!(access.unwrap().license_name, "Krea 2 Community License");
            let missing = super::require_gated_access(access, None, |_, _, _, _| {
                panic!("must not check without a token")
            })
            .unwrap_err();
            assert!(missing.contains("Krea 2 Community License"));
            assert!(missing.contains(expected_repo));
            assert!(missing.contains("authorized Hugging Face token"));
            let failure =
                "HTTP 403: This file is gated. Save an authorized Hugging Face token in Settings to inspect it.";
            let denied = super::require_gated_access(access, Some("test-token"), |_, _, _, _| {
                Err(failure.to_owned())
            })
            .unwrap_err();
            assert_eq!(
                denied,
                format!("Cannot verify access to {expected_repo}: {failure}")
            );
            assert!(
                super::require_gated_access(access, Some("test-token"), |_, _, _, _| {
                    Ok(Vec::new())
                })
                .is_err()
            );
            super::require_gated_access(
                access,
                Some("test-token"),
                |repo, revision, file, token| {
                    assert_eq!(
                        (repo, file, token),
                        (expected_repo, expected_file, "test-token")
                    );
                    assert_eq!(revision.len(), 40);
                    Ok(vec![1])
                },
            )
            .unwrap();
            let mut plan = super::plan_for(&bundled.recipe, None, &[]);
            assert!(super::gated_access_is_needed(&bundled.recipe, &plan));
            super::apply_gated_access_result(&mut plan, Err(missing.clone()));
            assert_eq!(plan.status, DependencyPlanStatus::NeedsResolution);
            assert!(plan.unresolved.contains(&missing));
        }
        let qwen = bundled_recipe("qwen-image").unwrap();
        assert!(qwen.recipe.gated_access.is_none());
        assert!(!super::gated_access_is_needed(
            &qwen.recipe,
            &super::plan_for(&qwen.recipe, None, &[])
        ));
        super::require_gated_access(None, None, |_, _, _, _| {
            panic!("ungated recipes must not require access")
        })
        .unwrap();
    }

    #[test]
    fn catalog_recipes_expose_only_the_license_page_of_gated_setups() {
        let catalog = serde_json::to_value(super::list_catalog_recipes().unwrap()).unwrap();
        let recipes = catalog["recipes"].as_array().unwrap();
        let access = |id: &str| {
            recipes.iter().find(|recipe| recipe["id"] == id).unwrap()["gatedAccess"].clone()
        };
        assert_eq!(
            access("krea-2-turbo"),
            serde_json::json!({
                "licenseName": "Krea 2 Community License",
                "repoId": "krea/Krea-2-Turbo"
            })
        );
        assert_eq!(access("krea-2-raw")["repoId"], "krea/Krea-2-Raw");
        assert!(access("moss-image-base").is_null());
    }

    #[test]
    fn bundled_catalog_recipes_parse_and_plan_without_a_detected_model() {
        let recipes = bundled_recipes().unwrap();
        assert!(recipes
            .iter()
            .any(|bundled| bundled.recipe.id == "stable-diffusion-1-5"));
        for id in ["stable-diffusion-1-5", "stable-diffusion-xl"] {
            let bundled = bundled_recipe(id).unwrap();
            let plan = plan_for(&bundled.recipe, None, &[]);
            assert_eq!(plan.status, DependencyPlanStatus::ReadyToDownload, "{id}");
        }
        assert!(bundled_recipe("unknown-recipe")
            .err()
            .unwrap()
            .contains("Unknown catalog recipe"));
    }

    #[test]
    fn lora_setups_list_their_adapters_and_prompts_without_adding_detection_rules() {
        let recipes = super::list_catalog_recipes().unwrap().recipes;
        let pixel = recipes
            .iter()
            .find(|recipe| recipe.id == "stable-diffusion-xl-pixel-art")
            .unwrap();
        assert_eq!(
            pixel.loras,
            [super::RecipeLora {
                sha256: "4234637cb80c998f41e348e6a6cb6bc20d8d038b2b0f256b6129b3b5e353eef7"
                    .to_owned(),
                display_name: "pixel-art-xl.safetensors".to_owned(),
                weight: 1.0,
            }]
        );
        assert!(pixel
            .sample_prompts
            .iter()
            .all(|sample| sample.prompt.starts_with("pixel art")));
        let base = recipes
            .iter()
            .find(|recipe| recipe.id == "stable-diffusion-xl")
            .unwrap();
        assert!(base.loras.is_empty() && base.sample_prompts.is_empty());

        let catalog = super::DetectionCatalog::bundled().unwrap();
        let profile_ids: Vec<_> = catalog
            .profiles()
            .iter()
            .map(|profile| profile.id.to_owned())
            .collect();
        assert!(profile_ids.iter().any(|id| id == "stable-diffusion-xl"));
        assert!(!profile_ids.iter().any(
            |id| id == "stable-diffusion-xl-pixel-art" || id == "stable-diffusion-1-5-stickers"
        ));
        assert!(!profile_ids
            .iter()
            .any(|id| id == "qwen-image-2-1-edit" || id == "qwen-image-2-1-turbo-edit"));
    }

    #[test]
    fn bundled_recipes_and_family_cards_match_the_recipe_lock() {
        let lock = dmstudio_resolver::parse_recipe_lock(include_str!(
            "../../../../recipes/index.lock.json"
        ))
        .unwrap();
        let bundled: Vec<_> = super::BUNDLED_RECIPES
            .iter()
            .map(|yaml| BundledData {
                kind: BundledKind::Recipe,
                yaml,
            })
            .chain(super::BUNDLED_FAMILIES.iter().map(|yaml| BundledData {
                kind: BundledKind::Family,
                yaml,
            }))
            .collect();
        dmstudio_resolver::check_bundled_data(
            &lock,
            &bundled,
            dmstudio_worker::PINNED_RUNTIME_VERSION,
        )
        .unwrap_or_else(|error| panic!("recipes/index.lock.json: {error}"));
    }

    #[test]
    fn every_recipe_file_is_bundled_under_the_recipe_lock() {
        let recipes = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../recipes");
        for (directory, bundled) in [
            (recipes.clone(), super::BUNDLED_RECIPES),
            (recipes.join("families"), super::BUNDLED_FAMILIES),
        ] {
            let files: Vec<_> = std::fs::read_dir(&directory)
                .unwrap()
                .map(|entry| entry.unwrap().path())
                .filter(|path| {
                    path.extension()
                        .is_some_and(|extension| extension == "yaml")
                })
                .collect();
            assert_eq!(files.len(), bundled.len(), "{}", directory.display());
            for path in files {
                let yaml = std::fs::read_to_string(&path).unwrap();
                assert!(
                    bundled.contains(&yaml.as_str()),
                    "{} is not bundled",
                    path.display()
                );
            }
        }
    }

    #[test]
    fn cancellation_targets_only_the_active_transfer_and_releases_state_after_exit() {
        let gate = DownloadGate::default();
        let permit = gate.acquire().unwrap();
        let active = gate
            .track(
                super::PartialDownload {
                    id: "a".repeat(64),
                    display_name: "test.safetensors".to_owned(),
                    file_path: PathBuf::from("test.part"),
                    received_bytes: 0,
                    total_bytes: None,
                    state: "downloading".to_owned(),
                    warning: None,
                },
                Arc::new(DownloadCancellation::default()),
            )
            .unwrap();
        assert!(!gate.cancel(&"b".repeat(64)).unwrap());
        assert!(!active.cancellation.is_cancelled());
        gate.cancel(&"a".repeat(64)).unwrap();
        assert_eq!(
            gate.active().unwrap().unwrap().snapshot().state,
            "cancelling"
        );
        drop(permit);
        assert!(gate.active().unwrap().is_none());
        assert!(!gate.cancel(&"a".repeat(64)).unwrap());
        assert!(gate.acquire().is_ok());
    }

    #[test]
    fn setup_files_are_recorded_by_role_and_verified_only_from_pinned_sources() {
        let directory = temp_dir();
        let paths = AppDataPaths::create(directory.join("data"), directory.join("cache")).unwrap();
        let registry = Registry::open(paths.registry_path()).unwrap();
        let store = ComponentStore::open(&paths, registry.clone()).unwrap();
        let revision = registry
            .register_recipe_revision("test-recipe", 1, "test", "bundled")
            .unwrap();
        let requirement = |id: &str, sha256: Option<&str>, revision: Option<&str>| {
            dmstudio_resolver::ComponentRequirement {
                id: id.to_owned(),
                role: DependencyRole::Checkpoint,
                text_encoder: None,
                source: Some(SourceReference::HuggingFace {
                    repo_id: "owner/model".to_owned(),
                    file: format!("{id}.safetensors"),
                    revision: revision.map(str::to_owned),
                    sha256: sha256.map(str::to_owned),
                }),
                size_bytes: None,
                default_weight: None,
            }
        };
        let cases = [
            ("by-hash", Some("a".repeat(64)), None, "verified"),
            ("by-revision", None, Some("abc123"), "verified"),
            ("floating", None, None, "uncertain"),
        ];
        for (id, sha256, source_revision, expected) in cases {
            let original = directory.join(format!("{id}.safetensors"));
            fs::write(&original, id.as_bytes()).unwrap();
            let stored = store.import_local_copy(&original).unwrap();
            super::record_setup_component(
                &store,
                &revision,
                &requirement(id, sha256.as_deref(), source_revision),
                &stored,
            )
            .unwrap();
            let recorded = registry
                .list_components()
                .unwrap()
                .into_iter()
                .find(|component| component.sha256 == stored.sha256)
                .unwrap();
            assert_eq!(recorded.role.as_deref(), Some("checkpoint"), "{id}");
            assert_eq!(
                recorded.compatibility_status.as_deref(),
                Some(expected),
                "{id}"
            );
        }
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn recipe_downloads_are_visible_and_removable_in_the_local_file_library() {
        let directory = temp_dir();
        let paths = AppDataPaths::create(directory.join("data"), directory.join("cache")).unwrap();
        let registry = Registry::open(paths.registry_path()).unwrap();
        let store = ComponentStore::open(&paths, registry.clone()).unwrap();
        let original = directory.join("checkpoint.safetensors");
        fs::write(&original, b"model bytes").unwrap();
        let component = store.import_local_copy(&original).unwrap();
        let revision = registry
            .register_recipe_revision("test-recipe", 1, "test", "bundled")
            .unwrap();
        store
            .associate_recipe_component(&revision, &component, "checkpoint", "verified")
            .unwrap();
        assert!(registry.list_local_imports().unwrap().is_empty());
        let listed = super::local_import_files(&registry, &store).unwrap();
        assert_eq!(listed.imports.len(), 1);
        assert_eq!(
            listed.imports[0].imported.display_name,
            "checkpoint.safetensors"
        );
        let review = store
            .review_import_removal(&listed.imports[0].imported.source_path)
            .unwrap();
        assert_eq!(review.affected_recipes, vec!["test-recipe@1"]);
        store.remove_import(&review).unwrap();
        assert!(super::local_import_files(&registry, &store)
            .unwrap()
            .imports
            .is_empty());
        assert!(registry.list_components().unwrap().is_empty());
        assert!(original.exists());
        fs::remove_dir_all(directory).unwrap();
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
    fn validates_hugging_face_file_paths_and_pinned_download_metadata() {
        assert!(validate_hugging_face_file_path("sub dir/model.safetensors").is_ok());
        for path in [
            "",
            "/model.safetensors",
            "sub//model.safetensors",
            "../model.safetensors",
            "sub/../model.safetensors",
            r"sub\model.safetensors",
            "model.ckpt",
            "README.md",
        ] {
            assert!(validate_hugging_face_file_path(path).is_err(), "{path:?}");
        }

        assert!(validate_hugging_face_download_identity(&"a".repeat(40), &"b".repeat(64)).is_ok());
        assert!(validate_hugging_face_download_identity("main", &"b".repeat(64)).is_err());
        assert!(validate_hugging_face_download_identity(&"a".repeat(40), "not-a-hash").is_err());
    }

    #[test]
    fn local_folder_import_selects_model_files_without_indexing_unrelated_assets() {
        let directory = temp_dir();
        let models = directory.join("models");
        fs::create_dir_all(models.join("nested")).unwrap();
        fs::write(models.join("checkpoint.safetensors"), b"header").unwrap();
        fs::write(models.join("nested/component.gguf"), b"header").unwrap();
        fs::write(models.join("preview.png"), b"not a model").unwrap();

        let files = collect_local_model_files(
            std::slice::from_ref(&models),
            &DetectionCatalog::bundled().unwrap(),
        )
        .unwrap();

        assert_eq!(
            files,
            [
                models.join("checkpoint.safetensors"),
                models.join("nested/component.gguf")
            ]
        );
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn unsupported_local_checkpoint_formats_are_registered_as_unsupported() {
        let directory = temp_dir();
        let path = directory.join("legacy.ckpt");
        fs::write(&path, b"not deserialized").unwrap();
        let catalog = DetectionCatalog::bundled().unwrap();

        let outcome = detect_local_model_file(&path, &catalog).unwrap();

        assert!(matches!(
            outcome,
            DetectionOutcome::Unsupported(reason)
                if reason.code == "unsupported_checkpoint_format"
        ));
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn estimates_every_query_in_order_against_one_hardware_snapshot() {
        use dmstudio_resolver::{
            EstimateQuery, EstimateStatus, GpuMemory, GpuMemoryKind, HardwareSnapshot,
        };
        const GIB: u64 = 1024 * 1024 * 1024;
        let query = |architecture: &str, weight_bytes: Option<u64>| EstimateQuery {
            architecture: Some(architecture.to_owned()),
            weight_bytes,
            width: None,
            height: None,
        };
        let mut detections = 0;
        let estimates = super::fit_estimates(
            &[
                query("stable-diffusion-1.5", Some(2 * GIB)),
                query("flux.1", Some(30 * GIB)),
                query("stable-diffusion-xl", None),
            ],
            || {
                detections += 1;
                HardwareSnapshot {
                    hardware_key: None,
                    system_total_bytes: Some(16 * GIB),
                    system_used_bytes: None,
                    system_available_bytes: Some(12 * GIB),
                    gpu: Some(GpuMemory {
                        vendor: None,
                        model: None,
                        kind: GpuMemoryKind::Unified,
                        total_bytes: None,
                        available_bytes: None,
                        working_set_limit_bytes: Some(10 * GIB),
                    }),
                }
            },
        )
        .unwrap();
        assert_eq!(detections, 1);
        assert_eq!(
            estimates
                .iter()
                .map(|estimate| estimate.status)
                .collect::<Vec<_>>(),
            [
                EstimateStatus::LikelyFits,
                EstimateStatus::LikelyTooLarge,
                EstimateStatus::Unknown
            ]
        );
        assert_eq!((estimates[0].width, estimates[0].height), (512, 512));
        assert_eq!(estimates[0].available_bytes, Some(10 * GIB));
    }

    #[test]
    fn rejects_oversized_estimate_batches_without_detecting_hardware() {
        let queries = vec![
            dmstudio_resolver::EstimateQuery {
                architecture: None,
                weight_bytes: Some(1),
                width: None,
                height: None,
            };
            super::MAX_FIT_ESTIMATES + 1
        ];
        assert!(super::fit_estimates(&queries, || unreachable!()).is_err());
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
        let fit = super::reference_fit(
            &query,
            &hardware.snapshot,
            &profiles,
            Ok("unverified"),
            Ok(dmstudio_worker::supervisor::EXECUTION_POLICY),
        );
        assert_eq!(fit.status, dmstudio_resolver::FitStatus::Unknown);
        assert!(fit.peak_memory.is_none());
    }

    #[test]
    fn reference_requires_the_verified_native_build_and_current_capacity() {
        use dmstudio_resolver::{FitQuery, FitStatus, GpuMemory, GpuMemoryKind, HardwareSnapshot};
        let mut profiles = super::measured_fit_profiles().unwrap();
        profiles[0].workload.as_mut().unwrap().execution_policy =
            dmstudio_worker::supervisor::EXECUTION_POLICY.to_owned();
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
        let policy = dmstudio_worker::supervisor::EXECUTION_POLICY;
        let fit = super::reference_fit(&query, &hardware, &profiles, Ok(digest), Ok(policy));
        if cfg!(target_os = "macos") {
            assert_eq!(fit.status, FitStatus::Fits);
            assert_eq!(
                fit.peak_memory.unwrap().shared_budget_bytes,
                Some(8 * 1024u64.pow(3))
            );
        } else {
            assert_eq!(fit.status, FitStatus::Unknown);
        }
        for digest in [Ok("different-build"), Err("cannot read native bridge")] {
            let fit = super::reference_fit(&query, &hardware, &profiles, digest, Ok(policy));
            assert_eq!(fit.status, FitStatus::Unknown);
            assert!(fit.peak_memory.is_none());
            assert!(fit
                .limitations
                .iter()
                .any(|limitation| limitation.contains("advisory estimate")));
        }
        let off_policy = dmstudio_worker::supervisor::FlashAttentionMode::Off.execution_policy();
        let fit = super::reference_fit(&query, &hardware, &profiles, Ok(digest), Ok(off_policy));
        assert_eq!(fit.status, FitStatus::Unknown);
        assert!(fit.peak_memory.is_none());
        let fit = super::reference_fit(
            &query,
            &hardware,
            &profiles,
            Ok(digest),
            Err("invalid attention mode"),
        );
        assert_eq!(fit.status, FitStatus::Unknown);
        assert!(fit
            .limitations
            .iter()
            .any(|limitation| limitation.contains("invalid attention mode")));
        hardware.system_available_bytes = Some(0);
        assert_eq!(
            super::reference_fit(&query, &hardware, &profiles, Ok(digest), Ok(policy)).status,
            FitStatus::Unknown
        );
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn older_measured_reference_does_not_match_the_new_attention_policy() {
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
        let hardware = HardwareSnapshot {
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
        let fit = super::reference_fit(
            &query,
            &hardware,
            &profiles,
            Ok(digest),
            Ok(dmstudio_worker::supervisor::EXECUTION_POLICY),
        );
        assert_eq!(
            fit.status,
            FitStatus::Unknown,
            "an older measured policy must not claim to measure deterministic attention"
        );
    }

    const REALISTIC_VISION: &[u8] = include_bytes!(
        "../../../../crates/dmstudio-resolver/tests/fixtures/held-out/realistic-vision.header.json"
    );
    const SDXL_BASE: &[u8] = include_bytes!(
        "../../../../crates/dmstudio-resolver/tests/fixtures/held-out/sdxl-base.header.json"
    );
    const DREAMSHAPER8_UNET: &[u8] = include_bytes!(
        "../../../../crates/dmstudio-resolver/tests/fixtures/held-out/dreamshaper8.header.json"
    );
    const FLUX_FP8: &[u8] = include_bytes!(
        "../../../../crates/dmstudio-resolver/tests/fixtures/held-out/flux-fp8.header.json"
    );

    /// A SafeTensors file with a real model header and placeholder weights.
    fn model_file(directory: &Path, name: &str, header: &[u8]) -> PathBuf {
        let mut bytes = (header.len() as u64).to_le_bytes().to_vec();
        bytes.extend_from_slice(header);
        bytes.extend_from_slice(&[0; 4096]);
        let path = directory.join(name);
        fs::write(&path, bytes).unwrap();
        path
    }

    /// Registers a kept-in-place import the way `import_local_models` does.
    fn import_in_place(registry: &Registry, catalog: &DetectionCatalog, path: &Path) {
        let outcome = detect_local_model_file(path, catalog).unwrap();
        let (status, architecture, role, confident, format) =
            super::local_detection_fields(&outcome);
        registry
            .register_local_import(&LocalImportRecord {
                display_name: path.file_name().unwrap().to_str().unwrap().to_owned(),
                architecture,
                status: status.to_owned(),
                source_path: path.to_str().unwrap().to_owned(),
                sha256: (status == "detected").then(|| super::file_sha256(path).unwrap()),
                format,
                size_bytes: fs::metadata(path).unwrap().len(),
                detection_json: serde_json::to_string(&outcome).unwrap(),
                relative_path: None,
                role,
                confident,
            })
            .unwrap();
    }

    #[test]
    fn recognized_checkpoints_are_ready_and_other_files_state_why_not() {
        let directory = temp_dir();
        let paths = AppDataPaths::create(directory.join("data"), directory.join("cache")).unwrap();
        let registry = Registry::open(paths.registry_path()).unwrap();
        let store = ComponentStore::open(&paths, registry.clone()).unwrap();
        let catalog = DetectionCatalog::bundled().unwrap();
        for (name, header) in [
            ("a-realistic-vision.safetensors", REALISTIC_VISION),
            ("b-sdxl.safetensors", SDXL_BASE),
            ("c-unet.safetensors", DREAMSHAPER8_UNET),
            ("d-flux.safetensors", FLUX_FP8),
        ] {
            import_in_place(&registry, &catalog, &model_file(&directory, name, header));
        }
        let unknown = directory.join("e-unknown.safetensors");
        fs::write(&unknown, b"\x02\0\0\0\0\0\0\0{}").unwrap();
        import_in_place(&registry, &catalog, &unknown);

        let json =
            serde_json::to_value(super::local_import_files(&registry, &store).unwrap()).unwrap();
        let imports = json["imports"].as_array().unwrap();
        assert_eq!(imports[0]["status"], "detected");
        assert_eq!(
            imports[0]["usability"],
            serde_json::json!({
                "status": "ready",
                "architecture": "stable-diffusion-1.5",
                "familyId": "stable-diffusion-1-5",
                "familyRevision": 1
            })
        );
        assert_eq!(
            imports[1]["usability"],
            serde_json::json!({
                "status": "ready",
                "architecture": "stable-diffusion-xl",
                "familyId": "stable-diffusion-xl",
                "familyRevision": 2
            })
        );
        assert_eq!(
            imports[2]["usability"],
            serde_json::json!({
                "status": "incomplete",
                "architecture": "stable-diffusion-1.5",
                "role": "diffusion-model"
            })
        );
        assert_eq!(
            imports[3]["usability"],
            serde_json::json!({
                "status": "family_not_supported",
                "architecture": "flux.1"
            })
        );
        assert_eq!(imports[4]["usability"]["status"], "unrecognized");
        let components = registry.list_components().unwrap();
        assert!(components.iter().any(|component| {
            component.role.as_deref() == Some("checkpoint")
                && component.compatibility_status.as_deref() == Some("verified")
        }));
        fs::remove_dir_all(directory).unwrap();
    }

    fn with_unet_input_channels(header: &[u8], channels: u64) -> Vec<u8> {
        let mut json: serde_json::Value = serde_json::from_slice(header).unwrap();
        json["model.diffusion_model.input_blocks.0.0.weight"]["shape"][1] = channels.into();
        serde_json::to_vec(&json).unwrap()
    }

    #[test]
    fn dedicated_inpainting_checkpoints_are_mask_only_and_instruct_edit_stays_blocked() {
        let directory = temp_dir();
        let paths = AppDataPaths::create(directory.join("data"), directory.join("cache")).unwrap();
        let registry = Registry::open(paths.registry_path()).unwrap();
        let store = ComponentStore::open(&paths, registry.clone()).unwrap();
        let catalog = DetectionCatalog::bundled().unwrap();
        for (name, header, channels) in [
            ("a-sd15-inpainting.safetensors", REALISTIC_VISION, 9),
            ("b-sdxl-inpainting.safetensors", SDXL_BASE, 9),
            ("c-sd15-instruct.safetensors", REALISTIC_VISION, 8),
        ] {
            let header = with_unet_input_channels(header, channels);
            import_in_place(&registry, &catalog, &model_file(&directory, name, &header));
        }
        // A result stored before the UNet input-shape evidence existed is re-read.
        let mut stale = registry.list_local_imports().unwrap().remove(0);
        let DetectionOutcome::Detected(mut detection) =
            serde_json::from_str::<DetectionOutcome>(&stale.detection_json).unwrap()
        else {
            panic!("fixture should be detected");
        };
        detection
            .evidence
            .retain(|evidence| evidence.rule_id != "unet-input-channels-v1");
        stale.detection_json =
            serde_json::to_string(&DetectionOutcome::Detected(detection)).unwrap();
        registry.register_local_import(&stale).unwrap();

        let listed = super::local_import_files(&registry, &store).unwrap();
        let backend = crate::generation::current_inpainting_backend_supported();
        for file in &listed.imports[..2] {
            assert!(matches!(
                file.usability,
                FileUsability::VariantNotSupported { .. }
            ));
            assert!(
                file.inpainting_support.inpainting_only,
                "{}",
                file.imported.display_name
            );
            assert_eq!(file.inpainting_support.supported, backend);
        }
        assert_eq!(
            listed.imports[1]
                .inpainting_checkpoint
                .as_ref()
                .unwrap()
                .family_id,
            "stable-diffusion-xl"
        );
        let instruct = &listed.imports[2];
        assert!(!instruct.inpainting_support.supported);
        assert!(!instruct.inpainting_support.inpainting_only);
        assert!(instruct.inpainting_checkpoint.is_none());
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn listing_rechecks_stale_results_and_hashes_newly_usable_files_once() {
        let directory = temp_dir();
        let paths = AppDataPaths::create(directory.join("data"), directory.join("cache")).unwrap();
        let registry = Registry::open(paths.registry_path()).unwrap();
        let store = ComponentStore::open(&paths, registry.clone()).unwrap();
        let path = model_file(&directory, "fine-tune.safetensors", REALISTIC_VISION);
        let catalog = DetectionCatalog::bundled().unwrap();
        let DetectionOutcome::Detected(mut legacy) =
            detect_local_model_file(&path, &catalog).unwrap()
        else {
            panic!("fixture should be detected");
        };
        // Results stored before DMS-043 reported mixed roles as unknown and
        // left the file unhashed.
        legacy.component_role = dmstudio_resolver::ComponentRole::Unknown;
        registry
            .register_local_import(&LocalImportRecord {
                display_name: "fine-tune.safetensors".to_owned(),
                architecture: Some("stable-diffusion-1.5".to_owned()),
                status: "unsupported".to_owned(),
                source_path: path.to_str().unwrap().to_owned(),
                sha256: None,
                format: Some("safetensors".to_owned()),
                size_bytes: fs::metadata(&path).unwrap().len(),
                detection_json: serde_json::to_string(&DetectionOutcome::Detected(legacy)).unwrap(),
                relative_path: None,
                role: None,
                confident: true,
            })
            .unwrap();

        let listed = super::local_import_files(&registry, &store).unwrap();
        let file = &listed.imports[0];
        assert!(matches!(file.usability, FileUsability::Ready { .. }));
        assert_eq!(file.imported.status, "detected");
        let sha256 = super::file_sha256(&path).unwrap();
        assert_eq!(file.imported.sha256.as_deref(), Some(sha256.as_str()));
        let stored = registry.list_local_imports().unwrap().remove(0);
        assert_eq!(stored.sha256.as_deref(), Some(sha256.as_str()));
        assert!(stored
            .detection_json
            .contains("\"component_role\":\"checkpoint\""));

        // A current result is not rewritten on the next listing.
        let before = registry.list_local_imports().unwrap();
        super::local_import_files(&registry, &store).unwrap();
        assert_eq!(registry.list_local_imports().unwrap(), before);

        // A checkpoint stored before a family requirement existed is re-checked.
        let mut stored = registry.list_local_imports().unwrap().remove(0);
        let DetectionOutcome::Detected(mut detection) =
            serde_json::from_str::<DetectionOutcome>(&stored.detection_json).unwrap()
        else {
            panic!("stored result should be detected");
        };
        detection
            .evidence
            .retain(|evidence| evidence.rule_id != "sd15-text-to-image-unet-input-v1");
        stored.detection_json =
            serde_json::to_string(&DetectionOutcome::Detected(detection)).unwrap();
        stored.role = Some("checkpoint".to_owned());
        stored.confident = true;
        registry.register_local_import(&stored).unwrap();
        let listed = super::local_import_files(&registry, &store).unwrap();
        assert!(matches!(
            listed.imports[0].usability,
            FileUsability::Ready { .. }
        ));
        assert!(registry.list_local_imports().unwrap()[0]
            .detection_json
            .contains("sd15-text-to-image-unet-input-v1"));
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn existing_unclassified_import_matches_pinned_setup_without_becoming_a_checkpoint() {
        let directory = temp_dir();
        let paths = AppDataPaths::create(directory.join("data"), directory.join("cache")).unwrap();
        let registry = Registry::open(paths.registry_path()).unwrap();
        let store = ComponentStore::open(&paths, registry.clone()).unwrap();
        let path = model_file(
            &directory,
            "encoder.safetensors",
            br#"{"unfamiliar.weight":{"dtype":"F32","shape":[1],"data_offsets":[0,4]}}"#,
        );
        let sha256 = super::file_sha256(&path).unwrap();
        let mut recipe = bundled_recipe("flux-1-schnell").unwrap().recipe;
        let dependency = recipe
            .dependencies
            .iter_mut()
            .find(|dependency| dependency.id == "flux-t5-xxl")
            .unwrap();
        dependency.size_bytes = Some(fs::metadata(&path).unwrap().len());
        let Some(SourceReference::HuggingFace {
            sha256: expected, ..
        }) = &mut dependency.source
        else {
            panic!("expected pinned source");
        };
        *expected = Some(sha256.clone());
        let catalog = DetectionCatalog {
            recipes: vec![recipe.clone()],
            families: Vec::new(),
        };
        import_in_place(&registry, &catalog, &path);
        assert!(registry.list_local_imports().unwrap()[0].sha256.is_none());
        let mut file = super::inspect_import_file(
            registry.list_local_imports().unwrap().remove(0),
            &store,
            &catalog,
        )
        .unwrap();

        super::refresh_stale_detection(&mut file, &registry, &catalog).unwrap();

        assert_eq!(file.imported.sha256.as_deref(), Some(sha256.as_str()));
        assert_eq!(file.imported.status, "unsupported");
        assert!(file.imported.role.is_none());
        let inventory = super::local_components(registry.list_components().unwrap()).unwrap();
        let plan = dmstudio_resolver::plan_catalog_dependencies(&recipe, &inventory);
        let component = plan
            .components
            .iter()
            .find(|component| component.requirement_id == "flux-t5-xxl")
            .unwrap();
        assert_eq!(
            component.status,
            dmstudio_resolver::DependencyStatus::Cached
        );
        assert_eq!(component.local_sha256.as_deref(), Some(sha256.as_str()));
        let previous = registry.list_local_imports().unwrap();
        super::refresh_stale_detection(&mut file, &registry, &catalog).unwrap();
        assert_eq!(registry.list_local_imports().unwrap(), previous);

        fs::remove_file(&path).unwrap();
        let inventory = super::present_local_components(&registry, &store).unwrap();
        let plan = dmstudio_resolver::plan_catalog_dependencies(&recipe, &inventory);
        assert_eq!(
            plan.components
                .iter()
                .find(|component| component.requirement_id == "flux-t5-xxl")
                .unwrap()
                .status,
            dmstudio_resolver::DependencyStatus::Downloadable
        );
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn oversized_gguf_header_reuses_only_an_exact_trusted_pin() {
        let directory = temp_dir();
        let paths = AppDataPaths::create(directory.join("data"), directory.join("cache")).unwrap();
        let registry = Registry::open(paths.registry_path()).unwrap();
        let store = ComponentStore::open(&paths, registry.clone()).unwrap();
        let path = directory.join("encoder.gguf");
        let mut bytes = b"GGUF".to_vec();
        bytes.extend(3_u32.to_le_bytes());
        bytes.extend(1_u64.to_le_bytes());
        bytes.extend(100_001_u64.to_le_bytes());
        fs::write(&path, &bytes).unwrap();
        let sha256 = super::file_sha256(&path).unwrap();
        let mut recipe = bundled_recipe("moss-image-base").unwrap().recipe;
        let dependency = recipe
            .dependencies
            .iter_mut()
            .find(|dependency| dependency.role == DependencyRole::TextEncoderLlm)
            .unwrap();
        dependency.size_bytes = Some(bytes.len() as u64);
        let Some(SourceReference::HuggingFace {
            sha256: expected, ..
        }) = &mut dependency.source
        else {
            panic!("expected pinned source");
        };
        *expected = Some(sha256.clone());
        let catalog = DetectionCatalog {
            recipes: vec![recipe.clone()],
            families: Vec::new(),
        };

        super::import_local_model_file(&path, false, &registry, &store, &catalog).unwrap();
        let imported = registry.list_local_imports().unwrap().remove(0);
        assert_eq!(imported.status, "unsupported");
        assert!(imported.detection_json.contains("header_too_large"));
        assert_eq!(imported.sha256.as_deref(), Some(sha256.as_str()));
        assert!(imported.role.is_none());
        let inventory = super::local_components(registry.list_components().unwrap()).unwrap();
        let plan = dmstudio_resolver::plan_catalog_dependencies(&recipe, &inventory);
        let planned = plan
            .components
            .iter()
            .find(|item| item.role == DependencyRole::TextEncoderLlm)
            .unwrap();
        assert_eq!(planned.status, DependencyStatus::Cached);

        let mut different = bytes;
        different[16..24].copy_from_slice(&100_002_u64.to_le_bytes());
        let wrong = directory.join("wrong.gguf");
        fs::write(&wrong, &different).unwrap();
        super::import_local_model_file(&wrong, true, &registry, &store, &catalog).unwrap();
        let wrong = registry
            .list_local_imports()
            .unwrap()
            .into_iter()
            .find(|item| item.display_name == "wrong.gguf")
            .unwrap();
        assert!(wrong.relative_path.is_none());
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn new_unclassified_imports_copy_only_exact_pinned_bytes() {
        let directory = temp_dir();
        let paths = AppDataPaths::create(directory.join("data"), directory.join("cache")).unwrap();
        let registry = Registry::open(paths.registry_path()).unwrap();
        let store = ComponentStore::open(&paths, registry.clone()).unwrap();
        let header = br#"{"unfamiliar.weight":{"dtype":"F32","shape":[1],"data_offsets":[0,4]}}"#;
        let pinned = model_file(&directory, "pinned.safetensors", header);
        let sha256 = super::file_sha256(&pinned).unwrap();
        let mut recipe = bundled_recipe("flux-1-schnell").unwrap().recipe;
        let dependency = recipe
            .dependencies
            .iter_mut()
            .find(|dependency| dependency.id == "flux-t5-xxl")
            .unwrap();
        dependency.size_bytes = Some(fs::metadata(&pinned).unwrap().len());
        let Some(SourceReference::HuggingFace {
            sha256: expected, ..
        }) = &mut dependency.source
        else {
            panic!("expected pinned source");
        };
        *expected = Some(sha256.clone());
        let catalog = DetectionCatalog {
            recipes: vec![recipe],
            families: Vec::new(),
        };

        super::import_local_model_file(&pinned, true, &registry, &store, &catalog).unwrap();
        let imported = registry.list_local_imports().unwrap().remove(0);
        assert_eq!(imported.status, "unsupported");
        assert!(imported.role.is_none());
        assert_eq!(imported.sha256.as_deref(), Some(sha256.as_str()));
        assert!(imported.relative_path.is_some());
        assert_eq!(
            super::file_sha256(&store.local_import_path(&imported).unwrap()).unwrap(),
            sha256
        );

        let different = model_file(&directory, "different.safetensors", header);
        let mut bytes = fs::read(&different).unwrap();
        *bytes.last_mut().unwrap() = 1;
        fs::write(&different, bytes).unwrap();
        super::import_local_model_file(&different, true, &registry, &store, &catalog).unwrap();
        let imported = registry
            .list_local_imports()
            .unwrap()
            .into_iter()
            .find(|record| record.display_name == "different.safetensors")
            .unwrap();
        assert_eq!(imported.status, "unsupported");
        assert!(imported.role.is_none());
        assert_ne!(imported.sha256.as_deref(), Some(sha256.as_str()));
        assert!(imported.relative_path.is_none());
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn tokenizer_import_requires_exact_trusted_identity_and_valid_json() {
        let directory = temp_dir();
        let paths = AppDataPaths::create(directory.join("data"), directory.join("cache")).unwrap();
        let registry = Registry::open(paths.registry_path()).unwrap();
        let store = ComponentStore::open(&paths, registry.clone()).unwrap();
        let tokenizer = directory.join("tokenizer.json");
        fs::write(&tokenizer, br#"{"version":"1.0","model":{"type":"BPE"}}"#).unwrap();
        let sha256 = super::file_sha256(&tokenizer).unwrap();
        let mut recipe = bundled_recipe("flux-1-schnell").unwrap().recipe;
        let dependency = recipe
            .dependencies
            .iter_mut()
            .find(|dependency| dependency.id == "flux-t5-xxl")
            .unwrap();
        dependency.role = DependencyRole::Tokenizer;
        dependency.text_encoder = None;
        dependency.size_bytes = Some(fs::metadata(&tokenizer).unwrap().len());
        let Some(SourceReference::HuggingFace {
            file,
            sha256: expected,
            ..
        }) = &mut dependency.source
        else {
            panic!("expected pinned source");
        };
        *file = "tokenizer.json".to_owned();
        *expected = Some(sha256.clone());
        let catalog = DetectionCatalog {
            recipes: vec![recipe],
            families: Vec::new(),
        };
        let unrelated = directory.join("unrelated.json");
        fs::write(&unrelated, fs::read(&tokenizer).unwrap()).unwrap();
        let files =
            super::collect_local_model_files(std::slice::from_ref(&directory), &catalog).unwrap();
        assert!(files.contains(&tokenizer));
        assert!(!files.contains(&unrelated));
        super::import_local_model_file(&tokenizer, true, &registry, &store, &catalog).unwrap();
        let imported = registry.list_local_imports().unwrap().remove(0);
        assert_eq!(imported.status, "unsupported");
        assert!(imported.role.is_none());
        assert_eq!(imported.sha256.as_deref(), Some(sha256.as_str()));
        assert_eq!(imported.format.as_deref(), Some("json"));
        assert!(imported.relative_path.is_some());

        let wrong = directory.join("other.json");
        fs::write(&wrong, br#"{"version":"1.0","model":{"type":"BAD"}}"#).unwrap();
        assert!(super::import_local_model_file(&wrong, true, &registry, &store, &catalog).is_err());
        assert_eq!(registry.list_local_imports().unwrap().len(), 1);

        let invalid = directory.join("invalid.json");
        fs::write(&invalid, b"{").unwrap();
        let mut invalid_catalog = catalog;
        let requirement = invalid_catalog.recipes[0]
            .dependencies
            .iter_mut()
            .find(|dependency| dependency.role == DependencyRole::Tokenizer)
            .unwrap();
        requirement.size_bytes = Some(1);
        let Some(SourceReference::HuggingFace { sha256, .. }) = &mut requirement.source else {
            panic!("expected pinned source");
        };
        *sha256 = Some(super::file_sha256(&invalid).unwrap());
        assert!(super::import_local_model_file(
            &invalid,
            false,
            &registry,
            &store,
            &invalid_catalog
        )
        .is_err());
        assert_eq!(registry.list_local_imports().unwrap().len(), 1);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn bundled_moss_and_krea_signatures_require_independent_diffusion_tensors() {
        let catalog = DetectionCatalog::bundled().unwrap();
        type Signatures<'a> = &'a [(&'a str, &'a [u64])];
        let cases: &[(&str, Signatures<'_>)] = &[
            (
                "moss-image",
                &[
                    ("video_embedder.weight", &[3072, 128]),
                    ("shared_block_modulation.weight", &[18432, 3072]),
                ],
            ),
            (
                "krea-2",
                &[
                    ("txtfusion.projector.weight", &[12]),
                    ("txtfusion.layerwise_blocks.0.attn.wq.weight", &[2560, 2560]),
                ],
            ),
        ];
        for (architecture, signatures) in cases {
            let tensors = signatures
                .iter()
                .map(|(name, shape)| dmstudio_resolver::TensorSignature {
                    name: (*name).to_owned(),
                    dtype: "F32".to_owned(),
                    shape: shape.to_vec(),
                })
                .collect::<Vec<_>>();
            let outcome = dmstudio_resolver::detect_tensor_signatures_with(
                "renamed.gguf",
                dmstudio_resolver::FileFormat::Gguf,
                &tensors,
                &catalog.profiles(),
            );
            let DetectionOutcome::Detected(detection) = outcome else {
                panic!("{architecture}: expected recognition: {outcome:?}");
            };
            assert_eq!(detection.architecture.as_str(), *architecture);
            assert_eq!(
                detection.component_role,
                dmstudio_resolver::ComponentRole::DiffusionModel
            );
            assert!(matches!(
                catalog.usability(&DetectionOutcome::Detected(detection)),
                FileUsability::Incomplete { .. }
            ));
            assert!(matches!(
                dmstudio_resolver::detect_tensor_signatures_with(
                    "renamed.gguf",
                    dmstudio_resolver::FileFormat::Gguf,
                    &tensors[..1],
                    &catalog.profiles(),
                ),
                DetectionOutcome::Ambiguous(_)
            ));
            let prefixed = tensors
                .iter()
                .map(|tensor| dmstudio_resolver::TensorSignature {
                    name: format!("model.diffusion_model.{}", tensor.name),
                    ..tensor.clone()
                })
                .collect::<Vec<_>>();
            assert!(matches!(
                dmstudio_resolver::detect_tensor_signatures_with(
                    "renamed.gguf",
                    dmstudio_resolver::FileFormat::Gguf,
                    &prefixed,
                    &catalog.profiles(),
                ),
                DetectionOutcome::Detected(detection)
                    if detection.architecture.as_str() == *architecture
                        && detection.component_role == dmstudio_resolver::ComponentRole::DiffusionModel
            ));
            let mut mixed = tensors;
            mixed.push(dmstudio_resolver::TensorSignature {
                name: "text_encoder.example.weight".to_owned(),
                dtype: "F32".to_owned(),
                shape: vec![1],
            });
            assert!(matches!(
                dmstudio_resolver::detect_tensor_signatures_with(
                    "renamed.gguf",
                    dmstudio_resolver::FileFormat::Gguf,
                    &mixed,
                    &catalog.profiles(),
                ),
                DetectionOutcome::Detected(detection)
                    if detection.component_role == dmstudio_resolver::ComponentRole::Unknown
            ));
        }
        let conflicting = cases
            .iter()
            .flat_map(|(_, signatures)| *signatures)
            .map(|(name, shape)| dmstudio_resolver::TensorSignature {
                name: (*name).to_owned(),
                dtype: "F32".to_owned(),
                shape: shape.to_vec(),
            })
            .collect::<Vec<_>>();
        assert!(matches!(
            dmstudio_resolver::detect_tensor_signatures_with(
                "conflicting.gguf",
                dmstudio_resolver::FileFormat::Gguf,
                &conflicting,
                &catalog.profiles(),
            ),
            DetectionOutcome::Ambiguous(_)
        ));
    }

    #[test]
    fn bundled_qwen_signatures_disambiguate_flux_and_reject_other_variants() {
        let catalog = DetectionCatalog::bundled().unwrap();
        let tensor = |name: &str, shape: &[u64]| dmstudio_resolver::TensorSignature {
            name: name.to_owned(),
            dtype: "F32".to_owned(),
            shape: shape.to_vec(),
        };
        let original = vec![
            tensor("img_in.weight", &[3072, 64]),
            tensor("transformer_blocks.0.img_mod.1.weight", &[18432, 3072]),
            tensor(
                "transformer_blocks.0.img_mlp.net.0.proj.weight",
                &[12288, 3072],
            ),
        ];
        let qwen21 = vec![
            tensor("img_in.weight", &[4096, 64]),
            tensor("txt_in.text_norm.weight", &[4096]),
            tensor("txt_in.in_layer.weight", &[4096, 4096]),
        ];
        let detect = |tensors: &[dmstudio_resolver::TensorSignature]| {
            dmstudio_resolver::detect_tensor_signatures_with(
                "renamed.gguf",
                dmstudio_resolver::FileFormat::Gguf,
                tensors,
                &catalog.profiles(),
            )
        };
        for (tensors, architecture) in [(&original, "qwen-image"), (&qwen21, "qwen-image-2-1")] {
            assert!(matches!(
                detect(tensors),
                DetectionOutcome::Detected(detection)
                    if detection.architecture.as_str() == architecture
                        && detection.component_role == dmstudio_resolver::ComponentRole::DiffusionModel
            ));
            let prefixed = tensors
                .iter()
                .map(|tensor| dmstudio_resolver::TensorSignature {
                    name: format!("model.diffusion_model.{}", tensor.name),
                    ..tensor.clone()
                })
                .collect::<Vec<_>>();
            assert!(matches!(
                detect(&prefixed),
                DetectionOutcome::Detected(detection)
                    if detection.architecture.as_str() == architecture
            ));
            assert!(!matches!(
                detect(&tensors[..2]),
                DetectionOutcome::Detected(_)
            ));
            assert!(!matches!(
                detect(&tensors[1..]),
                DetectionOutcome::Detected(_)
            ));
            let mut conflicting = tensors.clone();
            conflicting.push(tensor("double_blocks.0.img_attn.qkv.weight", &[9216, 3072]));
            assert!(matches!(
                detect(&conflicting),
                DetectionOutcome::Ambiguous(_)
            ));
        }
        let mut layered = original.clone();
        layered.push(tensor("time_text_embed.addition_t_embedding.weight", &[1]));
        assert!(!matches!(detect(&layered), DetectionOutcome::Detected(_)));
        let mut mage = original;
        mage[0].shape = vec![3072, 128];
        assert!(!matches!(detect(&mage), DetectionOutcome::Detected(_)));
        let mut mixed = mage;
        mixed.extend(qwen21);
        assert!(!matches!(detect(&mixed), DetectionOutcome::Detected(_)));
    }

    #[test]
    #[ignore = "requires the licensed DMS-085 local reference model files"]
    fn bundled_moss_and_krea_detect_the_actual_reference_gguf_headers() {
        let directory =
            PathBuf::from(std::env::var_os("DMS_085_REFERENCE").expect("set DMS_085_REFERENCE"));
        let catalog = DetectionCatalog::bundled().unwrap();
        for (name, architecture) in [
            ("moss-base-q4.gguf", "moss-image"),
            ("moss-sft-q4.gguf", "moss-image"),
            ("krea-raw-q4.gguf", "krea-2"),
            ("krea-turbo-q4.gguf", "krea-2"),
            ("qwen-image-q4.gguf", "qwen-image"),
            ("qwen21-q4.gguf", "qwen-image-2-1"),
        ] {
            let outcome = detect_local_model_file(&directory.join(name), &catalog).unwrap();
            assert!(
                matches!(outcome, DetectionOutcome::Detected(ref detection)
                    if detection.architecture.as_str() == architecture
                        && detection.component_role == dmstudio_resolver::ComponentRole::DiffusionModel),
                "{name}: {outcome:?}"
            );
        }
    }

    #[test]
    fn pre_download_checks_match_the_usability_shown_after_download() {
        let directory = temp_dir();
        let catalog = DetectionCatalog::bundled().unwrap();
        for (name, header) in [
            ("ready.safetensors", REALISTIC_VISION),
            ("sdxl.safetensors", SDXL_BASE),
            ("unet.safetensors", DREAMSHAPER8_UNET),
            ("flux.safetensors", FLUX_FP8),
        ] {
            let path = model_file(&directory, name, header);
            let bytes = fs::read(&path).unwrap();
            let remote = super::detect_model_header(name, &catalog, |start, length| {
                let start = usize::try_from(start).unwrap();
                let end = (start + usize::try_from(length).unwrap()).min(bytes.len());
                Ok(bytes[start..end].to_vec())
            })
            .unwrap();
            let check = super::remote_compatibility(name.to_owned(), Ok(remote), &catalog);
            let local = detect_local_model_file(&path, &catalog).unwrap();
            assert_eq!(check.usability, Some(catalog.usability(&local)), "{name}");
        }
        let check = super::remote_compatibility(
            "ready.safetensors".to_owned(),
            detect_local_model_file(&directory.join("ready.safetensors"), &catalog),
            &catalog,
        );
        assert_eq!(check.status, "detected");
        assert_eq!(check.role.as_deref(), Some("checkpoint"));
        assert!(matches!(check.usability, Some(FileUsability::Ready { .. })));
        assert!(!check.inpainting_only);
        for (name, header, channels, inpainting_only) in [
            ("sd15-inpainting.safetensors", REALISTIC_VISION, 9, true),
            ("sdxl-inpainting.safetensors", SDXL_BASE, 9, true),
            ("instruct.safetensors", REALISTIC_VISION, 8, false),
        ] {
            let header = with_unet_input_channels(header, channels);
            let bytes = fs::read(model_file(&directory, name, &header)).unwrap();
            let remote = super::detect_model_header(name, &catalog, |start, length| {
                let start = usize::try_from(start).unwrap();
                let end = (start + usize::try_from(length).unwrap()).min(bytes.len());
                Ok(bytes[start..end].to_vec())
            })
            .unwrap();
            let check = super::remote_compatibility(name.to_owned(), Ok(remote), &catalog);
            assert!(matches!(
                check.usability,
                Some(FileUsability::VariantNotSupported { .. })
            ));
            assert_eq!(check.inpainting_only, inpainting_only, "{name}");
        }
        fs::remove_dir_all(directory).unwrap();
    }

    fn civitai_model(file_name: &str, blocked_reason: Option<&str>) -> dmstudio_data::CivitaiModel {
        dmstudio_data::CivitaiModel {
            id: 4384,
            name: "DreamShaper".to_owned(),
            kind: dmstudio_data::CivitaiModelKind::Checkpoint,
            creator: Some("Lykon".to_owned()),
            description: None,
            nsfw: false,
            availability: Some("Public".to_owned()),
            commercial_use: vec!["Image".to_owned()],
            versions: vec![dmstudio_data::CivitaiVersion {
                id: 128713,
                name: "8".to_owned(),
                description: None,
                base_model: Some("SD 1.5".to_owned()),
                availability: Some("Public".to_owned()),
                files: vec![dmstudio_data::CivitaiFile {
                    id: 93211,
                    name: file_name.to_owned(),
                    kind: Some("Model".to_owned()),
                    format: Some("SafeTensor".to_owned()),
                    precision: Some("fp16".to_owned()),
                    size_variant: Some("pruned".to_owned()),
                    size_bytes: Some(2_132_625_894),
                    sha256: Some("a".repeat(64)),
                    auto_v2: Some("0123456789".to_owned()),
                    primary: true,
                    pickle_scan: Some("Success".to_owned()),
                    virus_scan: Some("Success".to_owned()),
                    blocked_reason: blocked_reason.map(str::to_owned),
                }],
            }],
        }
    }

    #[test]
    fn bookmark_catalog_observations_keep_newer_mature_flags_on_stale_results() {
        let directory = temp_dir();
        let registry = Registry::open(directory.join("registry.sqlite3")).unwrap();
        let safe = civitai_model("model.safetensors", None);
        registry
            .set_model_bookmark(&super::civitai_bookmark(&safe), true)
            .unwrap();
        let older = registry.begin_catalog_observation().unwrap();
        let newer = registry.begin_catalog_observation().unwrap();
        let mut mature = safe.clone();
        mature.nsfw = true;
        super::observe_civitai_models(&registry, Ok(newer), std::slice::from_mut(&mut mature))
            .unwrap();
        let mut stale = safe;
        super::observe_civitai_models(&registry, Ok(older), std::slice::from_mut(&mut stale))
            .unwrap();
        assert!(
            stale.nsfw,
            "stale safe results must not expose a known mature model"
        );
        let state = registry.list_model_bookmarks().unwrap();
        assert!(state.bookmarks.is_empty());
        assert_eq!(state.hidden_count, 1);
        let response = serde_json::to_value(super::ModelBookmarksResponse {
            api_version: API_VERSION,
            state,
        })
        .unwrap();
        assert_eq!(response["apiVersion"], API_VERSION);
        assert_eq!(response["hiddenCount"], 1);
        assert_eq!(response["bookmarks"], serde_json::json!([]));
        drop(registry);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn catalog_results_remain_available_when_bookmark_refresh_fails() {
        let directory = temp_dir();
        let registry = Registry::open(directory.join("registry.sqlite3")).unwrap();
        let mut model = civitai_model("model.safetensors", None);
        let warning =
            super::observe_civitai_models(&registry, Ok(0), std::slice::from_mut(&mut model))
                .unwrap();
        assert!(warning
            .unwrap()
            .contains("catalog observation token is invalid"));
        assert_eq!(model.name, "DreamShaper");
        drop(registry);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn a_mature_catalog_result_stays_identified_when_registry_reads_fail() {
        let directory = temp_dir();
        let path = directory.join("registry.sqlite3");
        let registry = Registry::open(&path).unwrap();
        let sequence = registry.begin_catalog_observation().unwrap();
        fs::remove_file(&path).unwrap();
        let mut model = civitai_model("model.safetensors", None);
        model.nsfw = true;
        let warning = super::observe_civitai_models(
            &registry,
            Ok(sequence),
            std::slice::from_mut(&mut model),
        )
        .unwrap();
        assert!(warning.is_some());
        assert!(model.nsfw);
        drop(registry);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn civitai_search_reports_filtered_ids_when_bookmark_refresh_fails() {
        let directory = temp_dir();
        let registry = Registry::open(directory.join("registry.sqlite3")).unwrap();
        let mut model = civitai_model("model.safetensors", None);
        model.nsfw = true;
        let response = super::finish_civitai_search(&registry, Ok(0), vec![model]).unwrap();
        assert!(response.models.is_empty());
        assert_eq!(response.hidden_model_ids, vec![4384]);
        assert!(response.bookmark_warning.is_some());
        drop(registry);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn civitai_search_visibility_errors_identify_affected_models_without_metadata() {
        let directory = temp_dir();
        let path = directory.join("registry.sqlite3");
        let registry = Registry::open(&path).unwrap();
        let sequence = registry.begin_catalog_observation().unwrap();
        fs::remove_file(&path).unwrap();
        let mut mature = civitai_model("model.safetensors", None);
        mature.nsfw = true;
        let mut safe = mature.clone();
        safe.id = 4385;
        safe.nsfw = false;
        let error =
            super::finish_civitai_search(&registry, Ok(sequence), vec![mature, safe]).unwrap_err();
        let payload = error.strip_prefix("CIVITAI_VISIBILITY_UNKNOWN: ").unwrap();
        let payload: serde_json::Value = serde_json::from_str(payload).unwrap();
        assert_eq!(payload["modelIds"], serde_json::json!([4384, 4385]));
        assert!(payload["message"]
            .as_str()
            .unwrap()
            .contains("Cannot check model visibility"));
        assert!(!error.contains("DreamShaper"));
        drop(registry);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn civitai_detail_tags_settings_errors_after_a_mature_result() {
        let directory = temp_dir();
        let path = directory.join("registry.sqlite3");
        let registry = Registry::open(&path).unwrap();
        let sequence = registry.begin_catalog_observation().unwrap();
        fs::remove_file(&path).unwrap();
        let mut model = civitai_model("model.safetensors", None);
        model.nsfw = true;
        let error =
            super::finish_civitai_detail(&registry, Ok(sequence), model, false).unwrap_err();
        let payload = error.strip_prefix("CIVITAI_VISIBILITY_UNKNOWN: ").unwrap();
        let payload: serde_json::Value = serde_json::from_str(payload).unwrap();
        assert_eq!(payload["modelIds"], serde_json::json!([4384]));
        assert!(payload["message"]
            .as_str()
            .unwrap()
            .contains("Cannot check model visibility"));
        assert!(payload["message"]
            .as_str()
            .unwrap()
            .contains("Cannot refresh model bookmarks"));
        drop(registry);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn bookmark_evidence_excludes_non_model_files() {
        let model = dmstudio_data::HuggingFaceModel {
            id: "owner/model".to_owned(),
            revision: None,
            downloads: None,
            likes: None,
            pipeline_tag: None,
            gated: false,
            license: None,
            base_model: None,
            files: vec![
                dmstudio_data::HuggingFaceFile {
                    path: "model.safetensors".to_owned(),
                    size_bytes: None,
                    sha256: Some("a".repeat(64)),
                },
                dmstudio_data::HuggingFaceFile {
                    path: "README.md".to_owned(),
                    size_bytes: None,
                    sha256: Some("b".repeat(64)),
                },
            ],
        };
        assert_eq!(
            super::hugging_face_bookmark(&model).file_hashes,
            ["a".repeat(64)]
        );
        assert!(super::civitai_bookmark(&civitai_model("notes.txt", None))
            .file_hashes
            .is_empty());
    }

    #[test]
    fn refreshing_civitai_details_recovers_source_evidence_without_a_download() {
        let directory = temp_dir();
        let registry = Registry::open(directory.join("registry.sqlite3")).unwrap();
        let mut model = civitai_model("nsfw_v10.safetensors", None);
        registry.record_civitai_model_ratings(&model).unwrap();
        assert_eq!(
            registry.model_content_rating(&"a".repeat(64)).unwrap(),
            dmstudio_data::gallery::ContentRating::Unknown,
            "a file name is not source-rating evidence"
        );
        model.nsfw = true;
        registry.record_civitai_model_ratings(&model).unwrap();
        assert!(matches!(
            registry.model_content_rating(&"a".repeat(64)).unwrap(),
            dmstudio_data::gallery::ContentRating::PotentialNsfw { .. }
        ));
        model.nsfw = false;
        registry.record_civitai_model_ratings(&model).unwrap();
        assert!(
            matches!(
                registry.model_content_rating(&"a".repeat(64)).unwrap(),
                dmstudio_data::gallery::ContentRating::PotentialNsfw { .. }
            ),
            "later missing flags cannot erase positive evidence"
        );
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn description_links_accept_only_https_domains_without_embedded_credentials() {
        assert_eq!(
            super::model_description_link_url("https://example.com/guide").unwrap(),
            "https://example.com/guide"
        );
        for value in [
            "javascript:alert(1)",
            "file:///private/model",
            "http://example.com",
            "https://secret@example.com",
            "https://localhost/a",
            "https://127.0.0.1/a",
            "https://[::1]/a",
            "https://host.local/a",
        ] {
            assert!(super::model_description_link_url(value).is_err(), "{value}");
        }
    }

    #[test]
    fn civitai_downloads_are_pinned_to_the_reviewed_version_file_and_checksum() {
        let model = civitai_model("dreamshaper_8.safetensors", None);
        let spec = civitai_download_spec(
            &model,
            128713,
            93211,
            "dreamshaper_8.safetensors",
            &"A".repeat(64),
        )
        .unwrap();
        assert_eq!(
            spec.source_uri,
            "https://civitai.com/api/download/models/128713?fileId=93211"
        );
        assert_eq!(spec.source_type, "civitai");
        assert_eq!(spec.revision.as_deref(), Some("128713"));
        assert_eq!(spec.expected_sha256, Some("a".repeat(64)));
        assert_eq!(
            spec.license.as_deref(),
            Some("CivitAI permissions: commercial use Image")
        );
        assert_eq!(spec.format.as_deref(), Some("safetensors"));

        for (version, file, name, sha, expected) in [
            (
                1,
                93211,
                "dreamshaper_8.safetensors",
                "a".repeat(64),
                "version",
            ),
            (
                128713,
                1,
                "dreamshaper_8.safetensors",
                "a".repeat(64),
                "no longer listed",
            ),
            (
                128713,
                93211,
                "renamed.safetensors",
                "a".repeat(64),
                "changed",
            ),
            (
                128713,
                93211,
                "dreamshaper_8.safetensors",
                "b".repeat(64),
                "changed",
            ),
        ] {
            let error = civitai_download_spec(&model, version, file, name, &sha).unwrap_err();
            assert!(error.contains(expected), "{error}");
        }
        let blocked = civitai_model("dreamshaper_8.safetensors", Some("Not scanned."));
        assert_eq!(
            civitai_download_spec(
                &blocked,
                128713,
                93211,
                "dreamshaper_8.safetensors",
                &"a".repeat(64)
            )
            .unwrap_err(),
            "Not scanned."
        );
    }

    #[test]
    fn civitai_lora_download_rejects_gguf_even_with_stale_unblocked_metadata() {
        let mut model = civitai_model("adapter.gguf", None);
        model.kind = dmstudio_data::CivitaiModelKind::Lora;
        model.versions[0].files[0].format = Some("GGUF".to_owned());
        let error = civitai_download_spec(&model, 128713, 93211, "adapter.gguf", &"a".repeat(64))
            .unwrap_err();
        assert!(error.contains("SafeTensors"));
    }

    #[test]
    fn civitai_authorization_failures_explain_sign_in_and_early_access() {
        let generic = "Download source requires authorization or is gated. Sign in.".to_owned();
        assert!(civitai_download_error(generic.clone(), false).contains("Save a CivitAI API key"));
        assert!(civitai_download_error(generic, true).contains("early access"));
        assert_eq!(
            civitai_download_error("Checksum mismatch.".to_owned(), false),
            "Checksum mismatch."
        );
    }

    #[test]
    fn civitai_download_requests_require_safe_names_and_published_checksums() {
        assert!(validate_civitai_download_request("model.safetensors", &"a".repeat(64)).is_ok());
        assert!(validate_civitai_download_request("model.GGUF", &"a".repeat(64)).is_ok());
        for name in [
            "",
            "../model.safetensors",
            "dir/model.safetensors",
            "model.ckpt",
            "model.sft",
            "a\nb.gguf",
        ] {
            assert!(
                validate_civitai_download_request(name, &"a".repeat(64)).is_err(),
                "{name:?}"
            );
        }
        assert!(validate_civitai_download_request("model.safetensors", "abc").is_err());
    }

    #[test]
    fn download_wire_identity_is_exact_and_never_exposes_the_persisted_payload() {
        for (payload, expected) in [
            (
                serde_json::json!({"kind":"hugging_face_file", "repoId":"owner/model",
                    "filePath":"weights/model.safetensors", "revision":"b".repeat(40), "sha256":"a".repeat(64)}),
                serde_json::json!({"kind":"huggingface", "modelId":"owner/model",
                    "filePath":"weights/model.safetensors", "revision":"b".repeat(40), "sha256":"a".repeat(64)}),
            ),
            (
                serde_json::json!({"kind":"civitai_file", "modelId":4384,
                    "versionId":128713, "fileId":93211, "fileName":"model.safetensors", "sha256":"a".repeat(64)}),
                serde_json::json!({"kind":"civitai", "modelId":"4384",
                    "versionId":128713, "fileId":93211, "sha256":"a".repeat(64)}),
            ),
        ] {
            let job = dmstudio_data::DownloadJob {
                id: "c".repeat(64),
                display_name: "model.safetensors".to_owned(),
                kind: if payload["kind"] == "civitai_file" {
                    dmstudio_data::DownloadJobKind::CivitaiFile
                } else {
                    dmstudio_data::DownloadJobKind::HuggingFaceFile
                },
                payload_json: payload.to_string(),
                status: dmstudio_data::DownloadJobStatus::Downloading,
                received_bytes: 128,
                total_bytes: Some(1024),
                error: None,
            };
            let json =
                serde_json::to_value(super::DownloadQueueProgress::try_from(job.clone()).unwrap())
                    .unwrap();
            assert_eq!(json["source"], expected);
            assert_eq!(json["receivedBytes"], 128);
            assert!(json.get("payloadJson").is_none());
            assert!(
                super::DownloadQueueProgress::try_from(dmstudio_data::DownloadJob {
                    payload_json: "{}".to_owned(),
                    ..job
                })
                .is_err()
            );
        }
    }

    #[test]
    fn civitai_job_payloads_round_trip_with_their_kind_tag() {
        let payload = super::DownloadJobPayload::CivitaiFile {
            model_id: 4384,
            version_id: 128713,
            file_id: 93211,
            file_name: "dreamshaper_8.safetensors".to_owned(),
            sha256: "a".repeat(64),
        };
        let json = serde_json::to_value(&payload).unwrap();
        assert_eq!(json["kind"], "civitai_file");
        assert_eq!(json["versionId"], 128713);
        let parsed: super::DownloadJobPayload = serde_json::from_value(json).unwrap();
        assert!(matches!(
            parsed,
            super::DownloadJobPayload::CivitaiFile { file_id: 93211, .. }
        ));
    }

    /// Measures detection coverage for public CivitAI checkpoint results by
    /// reading headers only. Override the corpus with `DMS_CIVITAI_QUERIES`
    /// (comma-separated) and `DMS_CIVITAI_MODELS_PER_QUERY`; set
    /// `DMS_CIVITAI_API_KEY` to also inspect sign-in-required files.
    #[test]
    #[ignore = "live network: reads CivitAI checkpoint headers to measure detection coverage"]
    fn live_civitai_detection_coverage() {
        use dmstudio_data::CivitaiClient;
        use std::collections::{BTreeMap, BTreeSet};

        let queries: Vec<String> = std::env::var("DMS_CIVITAI_QUERIES")
            .map(|value| {
                value
                    .split(',')
                    .map(|query| query.trim().to_owned())
                    .collect()
            })
            .unwrap_or_else(|_| {
                [
                    "stable diffusion 1.5",
                    "sdxl",
                    "flux",
                    "realistic",
                    "anime",
                    "pony",
                ]
                .map(str::to_owned)
                .to_vec()
            });
        let per_query: usize = std::env::var("DMS_CIVITAI_MODELS_PER_QUERY")
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(5);
        let client = CivitaiClient::new().unwrap();
        let api_key = std::env::var("DMS_CIVITAI_API_KEY")
            .ok()
            .filter(|key| !key.is_empty());
        eprintln!("signed in: {}", api_key.is_some());
        let catalog = DetectionCatalog::bundled().unwrap();
        let mut seen = BTreeSet::new();
        let mut by_format: BTreeMap<(String, String), u32> = BTreeMap::new();
        let mut by_base: BTreeMap<(String, String), u32> = BTreeMap::new();
        for query in &queries {
            let models = client.search_models(query, false).unwrap();
            assert!(models.iter().all(|model| !model.nsfw));
            for model in models.into_iter().take(per_query) {
                if !seen.insert(model.id) {
                    continue;
                }
                let Some(version) = model.versions.first() else {
                    continue;
                };
                for file in &version.files {
                    let outcome = match &file.blocked_reason {
                        Some(reason) => format!("not downloadable ({reason})"),
                        None => {
                            std::thread::sleep(std::time::Duration::from_millis(250));
                            let detected = super::detect_model_header(
                                &file.name,
                                &catalog,
                                |start, length| {
                                    client
                                        .read_file_range(
                                            version.id,
                                            file.id,
                                            start,
                                            length,
                                            api_key.as_deref(),
                                        )
                                        .map_err(|error| error.to_string())
                                },
                            );
                            let check =
                                super::remote_compatibility(file.name.clone(), detected, &catalog);
                            let usability = check
                                .usability
                                .as_ref()
                                .and_then(|usability| serde_json::to_value(usability).ok())
                                .and_then(|value| value["status"].as_str().map(str::to_owned))
                                .unwrap_or_else(|| "unknown".to_owned());
                            match (check.status, check.reason.as_deref()) {
                                ("unchecked", Some(reason))
                                    if reason.contains("requires sign-in") =>
                                {
                                    "unchecked (creator requires sign-in)".to_owned()
                                }
                                ("unchecked", reason) => {
                                    format!("unchecked ({})", reason.unwrap_or("unknown error"))
                                }
                                (status, _) => format!(
                                    "{status} {} usability={usability}",
                                    check.architecture.unwrap_or_else(|| "-".to_owned())
                                ),
                            }
                        }
                    };
                    let format = file.format.clone().unwrap_or_else(|| "unknown".to_owned());
                    let base = version
                        .base_model
                        .clone()
                        .unwrap_or_else(|| "unknown".to_owned());
                    eprintln!(
                        "{}\t{}\t{}\t{format}\t{base}\t{outcome}",
                        model.id, version.id, file.name
                    );
                    *by_format.entry((format, outcome.clone())).or_default() += 1;
                    *by_base.entry((base, outcome)).or_default() += 1;
                }
            }
        }
        eprintln!(
            "\nmodels={} queries={queries:?} per_query={per_query}",
            seen.len()
        );
        eprintln!("\n| File format | Outcome | Files |\n|---|---|---|");
        for ((format, outcome), count) in &by_format {
            eprintln!("| {format} | {outcome} | {count} |");
        }
        eprintln!("\n| Declared base model | Outcome | Files |\n|---|---|---|");
        for ((base, outcome), count) in &by_base {
            eprintln!("| {base} | {outcome} | {count} |");
        }
        assert!(!seen.is_empty());
    }

    #[test]
    #[ignore = "live network: downloads a 454 KB public Hugging Face fixture"]
    fn live_hugging_face_search_inspect_download_detect_and_register() {
        use dmstudio_data::{
            AppDataPaths, ComponentStore, DownloadSpec, HuggingFaceClient, LocalImportRecord,
            Registry,
        };

        const REPO: &str = "peft-internal-testing/tiny-random-gpt2";
        const FILE: &str = "model.safetensors";
        let client = HuggingFaceClient::new().unwrap();
        let results = client.search_models("tiny-random-gpt2").unwrap();
        assert!(results.iter().any(|model| model.id == REPO));

        let model = client.get_model(REPO, None).unwrap();
        assert!(!model.gated);
        let revision = model.revision.clone().unwrap();
        let file = model.files.iter().find(|file| file.path == FILE).unwrap();
        let sha256 = file.sha256.clone().unwrap();
        validate_hugging_face_file_path(FILE).unwrap();
        validate_hugging_face_download_identity(&revision, &sha256).unwrap();

        let directory = temp_dir();
        let paths = AppDataPaths::create(directory.join("data"), directory.join("cache")).unwrap();
        let registry = Registry::open(paths.registry_path()).unwrap();
        let store = ComponentStore::open(&paths, registry.clone()).unwrap();
        let spec = DownloadSpec {
            source_uri: hugging_face_resolve_url(REPO, &revision, FILE),
            source_type: "huggingface".to_owned(),
            revision: Some(revision.clone()),
            license: model.license.clone(),
            expected_sha256: Some(sha256.clone()),
            format: Some("safetensors".to_owned()),
        };
        let mut progress_events = 0;
        let component = store.download(&spec, |_| progress_events += 1).unwrap();
        assert_eq!(component.sha256, sha256);
        assert_eq!(Some(component.size_bytes), file.size_bytes);
        assert!(progress_events > 0);

        let catalog = DetectionCatalog::bundled().unwrap();
        let outcome = super::detect_model_file_named(&component.path, FILE, &catalog).unwrap();
        let remote = super::detect_model_header(FILE, &catalog, |start, length| {
            client
                .read_file_range(REPO, &revision, FILE, start, length, None)
                .map_err(|error| error.to_string())
        })
        .unwrap();
        assert_eq!(
            remote, outcome,
            "header-only inspection must match full-file detection"
        );
        let (status, architecture, role, confident, format) =
            super::local_detection_fields(&outcome);
        assert_ne!(
            status, "detected",
            "GPT-2 must not be claimed as a diffusion component"
        );
        let imported = LocalImportRecord {
            display_name: FILE.to_owned(),
            architecture,
            status: status.to_owned(),
            source_path: component.path.to_str().unwrap().to_owned(),
            sha256: Some(component.sha256.clone()),
            format,
            size_bytes: component.size_bytes,
            detection_json: serde_json::to_string(&outcome).unwrap(),
            relative_path: Some(store.relative_path(&component).unwrap()),
            role,
            confident,
        };
        registry.register_local_import(&imported).unwrap();
        let listed = registry.list_local_imports().unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].sha256.as_deref(), Some(sha256.as_str()));
        eprintln!(
            "live import: status={} format={:?}",
            listed[0].status, listed[0].format
        );

        // Re-downloading the same pinned file must be idempotent.
        let again = store.download(&spec, |_| {}).unwrap();
        assert_eq!(again.path, component.path);
        fs::remove_dir_all(directory).unwrap();
    }
}

#[cfg(test)]
mod window_config_tests {
    use serde_json::{json, Value};
    use std::path::Path;

    fn read_json(name: &str) -> Value {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(name);
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap())
            .unwrap_or_else(|error| panic!("{} is not valid JSON: {error}", path.display()))
    }

    fn main_window(config: &Value) -> &serde_json::Map<String, Value> {
        let windows = config["app"]["windows"].as_array().unwrap();
        assert_eq!(windows.len(), 1, "DM Studio has one main window");
        windows[0].as_object().unwrap()
    }

    #[test]
    fn main_window_opens_maximized_with_a_documented_minimum_size() {
        let config = read_json("tauri.conf.json");
        let window = main_window(&config);
        assert_eq!(window["title"], "DM Studio");
        assert_eq!(window["maximized"], true);
        assert_eq!(window["width"], 1200);
        assert_eq!(window["height"], 800);
        assert_eq!(window["minWidth"], 960);
        assert_eq!(window["minHeight"], 640);
        assert!(window.get("titleBarStyle").is_none());
        assert!(window.get("decorations").is_none());
    }

    #[test]
    fn macos_window_overlays_a_hidden_native_title_and_keeps_shared_settings() {
        let base = read_json("tauri.conf.json");
        let macos = read_json("tauri.macos.conf.json");
        let mut expected = main_window(&base).clone();
        expected.insert("titleBarStyle".to_owned(), json!("Overlay"));
        expected.insert("hiddenTitle".to_owned(), json!(true));
        // Tauri replaces arrays when merging platform configuration, so the
        // macOS window must repeat every shared window setting.
        assert_eq!(main_window(&macos), &expected);
        let mut keys: Vec<_> = macos.as_object().unwrap().keys().collect();
        keys.sort();
        assert_eq!(keys, ["$schema", "app"]);
    }

    #[test]
    fn app_icons_are_listed_for_every_platform_and_exist() {
        let config = read_json("tauri.conf.json");
        let icons: Vec<&str> = config["bundle"]["icon"]
            .as_array()
            .unwrap()
            .iter()
            .map(|icon| icon.as_str().unwrap())
            .collect();
        // Tauri uses the first PNG as the window/taskbar icon and the ICNS
        // file as the macOS Dock icon during development.
        assert_eq!(
            icons.iter().find(|icon| icon.ends_with(".png")),
            Some(&"icons/icon.png")
        );
        for required in [
            "icons/icon.icns",
            "icons/icon.ico",
            "icons/32x32.png",
            "icons/128x128.png",
            "icons/128x128@2x.png",
        ] {
            assert!(icons.contains(&required), "missing {required}");
        }
        for icon in icons {
            assert!(
                Path::new(env!("CARGO_MANIFEST_DIR")).join(icon).is_file(),
                "{icon} does not exist"
            );
        }
        let source =
            std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("icons/icon.svg"))
                .unwrap();
        assert!(
            source.contains("rotate(-8"),
            "the app icon is the tilted D brand mark"
        );
    }

    #[test]
    fn main_window_may_be_dragged_and_themed_from_the_interface() {
        let capability = read_json("capabilities/default.json");
        let permissions = capability["permissions"].as_array().unwrap();
        for permission in [
            "core:default",
            "core:window:allow-start-dragging",
            "core:window:allow-set-theme",
        ] {
            assert!(
                permissions.contains(&json!(permission)),
                "missing {permission}"
            );
        }
    }
}
