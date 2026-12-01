//! In-memory text-to-image job queue: one active job, FIFO order, cancellation,
//! and retry. Jobs do not survive an app restart; saved outputs do.

use crate::inpaint::{InpaintArea, InpaintRegion};
use crate::protocol::{
    ComponentSlot, FeatherPlacement, GenerationStage, MaskedContent, Sampler, Scheduler,
};
use crate::supervisor::{GenerationUpdate, WorkerError};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

/// Finished jobs beyond this count are forgotten, oldest first.
const RETAINED_FINISHED_JOBS: usize = 100;

/// Where a job's settings came from: a bundled setup (recipe) or the
/// family settings card applied to a recognized file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SettingsKind {
    Setup,
    Family,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsSource {
    pub kind: SettingsKind,
    /// Recipe id or family-card id.
    pub id: String,
    /// The immutable revision whose defaults and bounds applied.
    pub revision: u64,
}

/// One file of a multi-file model, identified by checksum.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpecComponent {
    pub slot: ComponentSlot,
    pub sha256: String,
}

#[cfg(test)]
mod mask_recovery_tests {
    use super::*;
    #[test]
    fn cropped_and_tiny_regions_are_not_reported_as_changed_files() {
        for code in ["mask_region_outside_output", "mask_region_too_small"] {
            let failure = GenerationFailure::from_worker_error(&WorkerError::JobFailed {
                code: code.to_owned(),
                message: "region cannot be used".to_owned(),
            })
            .unwrap();
            assert_eq!(failure.code, code);
            assert!(!failure.message.contains("missing"));
            assert!(!failure.message.contains("changed"));
            assert!(failure.recovery.contains("output") || failure.recovery.contains("feather"));
        }
        let failure = GenerationFailure::from_worker_error(&WorkerError::JobFailed {
            code: "mask_image_changed".to_owned(),
            message: "bytes changed".to_owned(),
        })
        .unwrap();
        assert!(failure.message.contains("missing, changed"));
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpecLora {
    pub display_name: String,
    pub sha256: String,
    pub weight: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageToImageSpec {
    pub source_sha256: String,
    pub strength: f32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReferenceImageSpec {
    pub source_sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InpaintingSpec {
    pub mask_sha256: String,
    pub feather: u32,
    pub placement: FeatherPlacement,
    #[serde(default)]
    pub area: InpaintArea,
    /// The context area of an "around mask" job, computed when it is queued.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub region: Option<InpaintRegion>,
    /// What the painted area starts from; omitted means the source pixels.
    #[serde(default, skip_serializing_if = "MaskedContent::is_original")]
    pub content: MaskedContent,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GenerationSpec {
    pub settings: SettingsSource,
    pub model_display_name: String,
    /// Resolver architecture id of the model, for example `stable-diffusion-1.5`.
    pub architecture: String,
    /// Checksum of the model file the job loads: the checkpoint, or the
    /// diffusion model of a multi-file model.
    pub model_sha256: String,
    /// Every file of a multi-file model, including the diffusion model; empty
    /// for a single checkpoint.
    pub components: Vec<SpecComponent>,
    /// `None` is a legacy no-adapter job; `Some([])` records explicit removal.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loras: Option<Vec<SpecLora>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image_to_image: Option<ImageToImageSpec>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reference_image: Option<ReferenceImageSpec>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inpainting: Option<InpaintingSpec>,
    pub prompt: String,
    pub negative_prompt: String,
    pub width: u32,
    pub height: u32,
    pub steps: u32,
    pub cfg_scale: f32,
    pub sampler: Sampler,
    pub scheduler: Scheduler,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flow_shift: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sigmas: Option<Vec<f32>>,
    pub seed: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GenerationJobStatus {
    Queued,
    Running,
    Completed,
    Failed,
    Cancelled,
}

impl GenerationJobStatus {
    pub fn is_finished(self) -> bool {
        matches!(self, Self::Completed | Self::Failed | Self::Cancelled)
    }
}

/// A user-facing explanation of why a job failed, with a next step.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GenerationFailure {
    pub code: String,
    pub message: String,
    pub recovery: String,
    /// Technical detail for diagnostics; not the primary explanation.
    pub details: String,
}

impl GenerationFailure {
    /// Returns `None` for cancellation, which is not a failure.
    pub fn from_worker_error(error: &WorkerError) -> Option<Self> {
        let (code, message, recovery) = match error {
            WorkerError::Cancelled => return None,
            WorkerError::Configuration(_) => (
                "runtime_unavailable",
                "The image engine couldn't start this job.",
                "Check that the model's files are still on this device and the generation runtime is configured (Settings → Advanced diagnostics), then retry.",
            ),
            WorkerError::WorkerExited(_) => (
                "worker_crashed",
                "The image engine stopped unexpectedly.",
                "Retry — DM Studio restarts the engine automatically. If it keeps happening, try a smaller image size or fewer steps.",
            ),
            WorkerError::JobFailed { code, .. } if code == "out_of_memory" => (
                "out_of_memory",
                "This device ran out of memory while creating the image.",
                "Close other memory-heavy apps or choose a smaller image size, then retry.",
            ),
            WorkerError::JobFailed { code, .. } if code == "model_load_failed" => (
                "model_load_failed",
                "DM Studio couldn't load this model file.",
                "The file may be damaged, incomplete, or a variant the image engine doesn't support. Choose another model, or remove the file in Models and download or import it again.",
            ),
            WorkerError::JobFailed { code, .. } if code == "lora_failed" => (
                "lora_failed",
                "The image engine couldn't apply the selected LoRA adapters.",
                "Check that every selected adapter is unchanged and compatible with the model, then retry.",
            ),
            WorkerError::JobFailed { code, .. } if code == "source_image_changed" => (
                "source_image_changed",
                "The source image is missing, changed, or no longer valid.",
                "Choose the image again in Create, then retry the image-to-image job.",
            ),
            WorkerError::JobFailed { code, .. } if code == "mask_image_changed" => (
                "mask_image_changed",
                "The mask is missing, changed, empty, or no longer matches the source image.",
                "Paint and save the mask again in Create, then retry.",
            ),
            WorkerError::JobFailed { code, .. } if code == "mask_region_outside_output" => (
                "mask_region_outside_output",
                "The painted area does not survive the output crop or resizing.",
                "Choose output dimensions that include the painted area, or paint a larger area inside the crop in Create, then retry.",
            ),
            WorkerError::JobFailed { code, .. } if code == "mask_region_too_small" => (
                "mask_region_too_small",
                "The painted area is too small for the selected feather.",
                "Reduce feathering or paint a larger area at the selected output size in Create, then retry.",
            ),
            WorkerError::JobFailed { code, .. } if code == "source_image_worker_too_old" => (
                "source_image_worker_too_old",
                "The installed image engine cannot use reference images larger than 16 MiB.",
                "Choose a smaller reference image, or rebuild or reinstall the generation runtime.",
            ),
            WorkerError::JobFailed { .. } => (
                "generation_failed",
                "The image engine couldn't create this image.",
                "Retry. If it fails again, try different settings.",
            ),
            WorkerError::Timeout(_) => (
                "timed_out",
                "The image engine stopped responding, so the job was stopped.",
                "Retry. If it happens again, try a smaller image size or fewer steps.",
            ),
            WorkerError::UnsupportedProtocol(_)
            | WorkerError::BackendMismatch { .. }
            | WorkerError::Protocol(_)
            | WorkerError::Io(_)
            | WorkerError::Busy => (
                "runtime_error",
                "The image engine returned an unexpected response.",
                "Retry — DM Studio restarts the engine automatically. If it persists, rebuild or reinstall the generation runtime.",
            ),
        };
        Some(Self {
            code: code.to_owned(),
            message: message.to_owned(),
            recovery: recovery.to_owned(),
            details: error.to_string(),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GenerationJob {
    pub id: String,
    pub spec: GenerationSpec,
    /// Monotonically increasing for every state change, starting at zero.
    pub update_sequence: u64,
    pub status: GenerationJobStatus,
    pub step: u32,
    pub total_steps: u32,
    /// Named work before the first sampling step; cleared once sampling reports.
    #[serde(default)]
    pub stage: Option<GenerationStage>,
    /// Step of the latest preview, when the runtime produced one.
    pub preview_step: Option<u32>,
    pub cancel_requested: bool,
    pub output_path: Option<String>,
    pub failure: Option<GenerationFailure>,
    pub retry_of: Option<String>,
}

impl GenerationJob {
    fn next_snapshot(&mut self) -> Self {
        self.update_sequence = self
            .update_sequence
            .checked_add(1)
            .expect("generation job update sequence exhausted");
        self.clone()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QueueError {
    UnknownJob(String),
    NotCancellable(String),
    NotRetryable(String),
}

impl fmt::Display for QueueError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownJob(id) => write!(formatter, "generation job {id} was not found"),
            Self::NotCancellable(id) => {
                write!(formatter, "generation job {id} has already finished")
            }
            Self::NotRetryable(id) => write!(
                formatter,
                "only failed or cancelled generation jobs can be retried ({id})"
            ),
        }
    }
}

impl std::error::Error for QueueError {}

/// Runs one job to completion and returns the output path.
pub trait GenerationExecutor: Send + Sync + 'static {
    fn execute(
        &self,
        job: &GenerationJob,
        cancelled: &AtomicBool,
        on_update: &mut dyn FnMut(GenerationUpdate),
    ) -> Result<String, WorkerError>;
}

struct State {
    jobs: Vec<GenerationJob>,
    active: Option<(String, Arc<AtomicBool>)>,
    next_id: u64,
    shutdown: bool,
    notifications: Sender<GenerationJob>,
}

impl State {
    fn publish(&self, snapshot: &GenerationJob) {
        // Enqueue while holding the state lock; observers run on a separate thread.
        self.notifications
            .send(snapshot.clone())
            .unwrap_or_else(|_| panic!("generation queue notification dispatcher stopped"));
    }
}

struct Inner {
    state: Mutex<State>,
    wake: Condvar,
    executor: Box<dyn GenerationExecutor>,
    session: String,
}

/// Owns the background thread that runs queued jobs. Dropping the queue stops
/// accepting work after the active job returns. Observer callbacks run in
/// state-change order on a separate thread; a slow observer does not block the
/// queue, but its pending snapshots accumulate in memory.
pub struct GenerationQueue {
    inner: Arc<Inner>,
}

impl GenerationQueue {
    pub fn new(
        executor: impl GenerationExecutor,
        observer: impl Fn(&GenerationJob) + Send + Sync + 'static,
    ) -> Self {
        let session = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_millis())
            .unwrap_or_default();
        let (notifications, updates) = mpsc::channel();
        let inner = Arc::new(Inner {
            state: Mutex::new(State {
                jobs: Vec::new(),
                active: None,
                next_id: 1,
                shutdown: false,
                notifications,
            }),
            wake: Condvar::new(),
            executor: Box::new(executor),
            session: format!("{session:x}"),
        });
        thread::spawn(move || {
            for snapshot in updates {
                observer(&snapshot);
            }
        });
        let runner = Arc::clone(&inner);
        thread::spawn(move || run(runner));
        Self { inner }
    }

    pub fn enqueue(&self, spec: GenerationSpec) -> GenerationJob {
        self.insert(spec, None)
    }

    pub fn list(&self) -> Vec<GenerationJob> {
        self.lock().jobs.clone()
    }

    pub fn get(&self, id: &str) -> Option<GenerationJob> {
        self.lock().jobs.iter().find(|job| job.id == id).cloned()
    }

    /// Cancels a queued job immediately or asks the running job to stop.
    pub fn cancel(&self, id: &str) -> Result<GenerationJob, QueueError> {
        let snapshot = {
            let mut state = self.lock();
            let active = state.active.clone();
            let job = state
                .jobs
                .iter_mut()
                .find(|job| job.id == id)
                .ok_or_else(|| QueueError::UnknownJob(id.to_owned()))?;
            match job.status {
                GenerationJobStatus::Queued => job.status = GenerationJobStatus::Cancelled,
                GenerationJobStatus::Running => {
                    job.cancel_requested = true;
                    if let Some((active_id, flag)) = active {
                        if active_id == id {
                            flag.store(true, Ordering::Relaxed);
                        }
                    }
                }
                _ => return Err(QueueError::NotCancellable(id.to_owned())),
            }
            let snapshot = job.next_snapshot();
            state.publish(&snapshot);
            snapshot
        };
        Ok(snapshot)
    }

    /// Queues a new job with the same settings, including the same seed.
    pub fn retry(&self, id: &str) -> Result<GenerationJob, QueueError> {
        let spec = {
            let state = self.lock();
            let job = state
                .jobs
                .iter()
                .find(|job| job.id == id)
                .ok_or_else(|| QueueError::UnknownJob(id.to_owned()))?;
            if !matches!(
                job.status,
                GenerationJobStatus::Failed | GenerationJobStatus::Cancelled
            ) {
                return Err(QueueError::NotRetryable(id.to_owned()));
            }
            job.spec.clone()
        };
        Ok(self.insert(spec, Some(id.to_owned())))
    }

    fn insert(&self, spec: GenerationSpec, retry_of: Option<String>) -> GenerationJob {
        let snapshot = {
            let mut state = self.lock();
            let id = format!("gen-{}-{}", self.inner.session, state.next_id);
            state.next_id += 1;
            let job = GenerationJob {
                id,
                spec,
                update_sequence: 0,
                status: GenerationJobStatus::Queued,
                step: 0,
                total_steps: 0,
                stage: None,
                preview_step: None,
                cancel_requested: false,
                output_path: None,
                failure: None,
                retry_of,
            };
            state.jobs.push(job.clone());
            prune_finished(&mut state.jobs);
            state.publish(&job);
            job
        };
        self.inner.wake.notify_all();
        snapshot
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.inner
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl Drop for GenerationQueue {
    fn drop(&mut self) {
        if let Ok(mut state) = self.inner.state.lock() {
            state.shutdown = true;
            if let Some((_, flag)) = &state.active {
                flag.store(true, Ordering::Relaxed);
            }
        }
        self.inner.wake.notify_all();
    }
}

fn prune_finished(jobs: &mut Vec<GenerationJob>) {
    let finished = jobs.iter().filter(|job| job.status.is_finished()).count();
    let mut excess = finished.saturating_sub(RETAINED_FINISHED_JOBS);
    jobs.retain(|job| {
        if excess > 0 && job.status.is_finished() {
            excess -= 1;
            false
        } else {
            true
        }
    });
}

fn run(inner: Arc<Inner>) {
    loop {
        let (job, cancelled) = {
            let mut state = inner
                .state
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            loop {
                if state.shutdown {
                    return;
                }
                if let Some(job) = state
                    .jobs
                    .iter_mut()
                    .find(|job| job.status == GenerationJobStatus::Queued)
                {
                    job.status = GenerationJobStatus::Running;
                    job.total_steps = job.spec.steps;
                    let job = job.next_snapshot();
                    let cancelled = Arc::new(AtomicBool::new(false));
                    state.active = Some((job.id.clone(), Arc::clone(&cancelled)));
                    state.publish(&job);
                    break (job, cancelled);
                }
                state = inner
                    .wake
                    .wait(state)
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
            }
        };

        let update_inner = Arc::clone(&inner);
        let job_id = job.id.clone();
        let mut on_update = move |update: GenerationUpdate| {
            update_job(&update_inner, &job_id, |job| match update {
                GenerationUpdate::Stage(stage) => job.stage = Some(stage),
                GenerationUpdate::Progress { step, total_steps } => {
                    job.stage = None;
                    job.step = step;
                    job.total_steps = total_steps;
                }
                GenerationUpdate::Preview { step, .. } => job.preview_step = Some(step),
            });
        };
        let result = inner.executor.execute(&job, &cancelled, &mut on_update);

        {
            let mut state = inner
                .state
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            state.active = None;
            let job = state
                .jobs
                .iter_mut()
                .find(|candidate| candidate.id == job.id)
                .expect("active generation job disappeared before completion");
            match &result {
                Ok(output) => {
                    job.status = GenerationJobStatus::Completed;
                    job.step = job.total_steps;
                    job.output_path = Some(output.clone());
                }
                Err(error) => match GenerationFailure::from_worker_error(error) {
                    None => job.status = GenerationJobStatus::Cancelled,
                    Some(failure) => {
                        job.status = GenerationJobStatus::Failed;
                        job.failure = Some(failure);
                    }
                },
            }
            let snapshot = job.next_snapshot();
            prune_finished(&mut state.jobs);
            state.publish(&snapshot);
        }
    }
}

fn update_job(inner: &Inner, id: &str, change: impl FnOnce(&mut GenerationJob)) {
    let mut state = inner
        .state
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let job = state
        .jobs
        .iter_mut()
        .find(|job| job.id == id)
        .expect("active generation job disappeared during an update");
    change(job);
    let snapshot = job.next_snapshot();
    state.publish(&snapshot);
}
