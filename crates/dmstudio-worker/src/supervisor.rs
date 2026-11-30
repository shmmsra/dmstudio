use crate::backend::Backend;
use crate::protocol::{
    read_frame, validate_image_to_image, validate_loras, validate_mask, validate_model_files,
    validate_reference_image, write_frame, GenerationStage, ModelComponent, ResidentModel,
    SamplingOptions, WorkerCommand, WorkerEvent, WorkerEventKind, WorkerImageInput, WorkerLora,
    WorkerMaskInput, WorkerReferenceImage, WorkerRequest, EXTENDED_COMPONENTS_CAPABILITY,
    IMAGE_TO_IMAGE_CAPABILITY, IMAGE_TO_IMAGE_LARGE_SOURCE_CAPABILITY,
    IMAGE_TO_IMAGE_LORA_CAPABILITY, INPAINTING_CAPABILITY, INPAINTING_FILL_CAPABILITY,
    INPAINTING_LORA_CAPABILITY, INPAINTING_REGION_CAPABILITY, LEGACY_MAX_SOURCE_IMAGE_BYTES,
    LORA_CAPABILITY, MAX_CUSTOM_SIGMAS, MAX_RESIDENT_LIMIT, PROTOCOL_VERSION,
    REFERENCE_IMAGE_CAPABILITY, RESIDENCY_CAPABILITY, SAMPLING_SCHEDULE_CAPABILITY,
};
use dmstudio_resolver::{FitQuery, ValidatedOffloadProfile};
use sha2::{Digest, Sha256};
use std::collections::VecDeque;
use std::ffi::{OsStr, OsString};
use std::fmt;
use std::io::{self, BufReader, BufWriter, Read};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Condvar, Mutex, RwLock, RwLockReadGuard, TryLockError, Weak};
use std::thread;
use std::time::{Duration, Instant};

/// Binds measured workloads to the request semantics below: batch one, runtime
/// sampling defaults (no overrides), no previews, batched CFG on Metal only
/// (needs patches/ggml), automatic fit, and flash attention enabled. Change it whenever those semantics change.
pub const EXECUTION_POLICY: &str =
    "sdcpp-worker-v3-batch1-runtime-defaults-no-preview-batched-cfg-metal-auto-fit-flash-attn-on";
const EXECUTION_POLICY_FLASH_ATTN_OFF: &str =
    "sdcpp-worker-v3-batch1-runtime-defaults-no-preview-batched-cfg-metal-auto-fit-flash-attn-off";
pub const FLASH_ATTENTION_ENV: &str = "DMS_FLASH_ATTN";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlashAttentionMode {
    On,
    Off,
}

impl FlashAttentionMode {
    pub fn from_env_value(value: Option<&OsStr>) -> Result<Self, &'static str> {
        match value {
            None => Ok(Self::On),
            Some(value) if value == "on" => Ok(Self::On),
            Some(value) if value == "off" => Ok(Self::Off),
            Some(_) => Err("DMS_FLASH_ATTN must be 'on' or 'off'"),
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::On => "on",
            Self::Off => "off",
        }
    }

    pub const fn execution_policy(self) -> &'static str {
        match self {
            Self::On => EXECUTION_POLICY,
            Self::Off => EXECUTION_POLICY_FLASH_ATTN_OFF,
        }
    }
}

pub fn file_sha256(path: &std::path::Path) -> io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut digest = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let count = io::Read::read(&mut file, &mut buffer)?;
        if count == 0 {
            break;
        }
        digest.update(&buffer[..count]);
    }
    Ok(format!("{:x}", digest.finalize()))
}

pub fn bytes_sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

const STDERR_LIMIT_BYTES: usize = 32 * 1024;
const STDERR_DRAIN_TIMEOUT: Duration = Duration::from_secs(1);
const POLL_INTERVAL: Duration = Duration::from_millis(50);

#[derive(Debug, Clone)]
pub struct WorkerConfig {
    pub executable: PathBuf,
    pub arguments: Vec<OsString>,
    pub environment: Vec<(OsString, OsString)>,
    pub bridge_library: Option<PathBuf>,
    pub backend: Backend,
    pub startup_timeout: Duration,
    pub request_timeout: Duration,
    pub idle_ttl: Duration,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GenerationRequest {
    pub job_id: String,
    pub model_path: String,
    pub output_path: String,
    pub prompt: String,
    pub width: u32,
    pub height: u32,
    pub steps: u32,
    pub seed: i64,
    pub sampling: SamplingOptions,
    pub preview_path: Option<String>,
    pub hardware_key: Option<String>,
    pub fit_query: FitQuery,
    pub offload_retry_profile: Option<ValidatedOffloadProfile>,
    /// Role-specific files for a multi-file model; `model_path` is empty when
    /// these are set (DMS-040).
    pub components: Vec<ModelComponent>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkerError {
    Configuration(String),
    UnsupportedProtocol(String),
    BackendMismatch {
        expected: String,
        actual: String,
    },
    WorkerExited(String),
    Protocol(String),
    JobFailed {
        code: String,
        message: String,
    },
    Cancelled,
    Timeout(String),
    Io(String),
    /// A generation is using the worker; residency changes wait for it.
    Busy,
}

impl fmt::Display for WorkerError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Configuration(message) => write!(formatter, "{message}"),
            Self::UnsupportedProtocol(version) => {
                write!(
                    formatter,
                    "worker protocol version '{version}' is unsupported"
                )
            }
            Self::BackendMismatch { expected, actual } => write!(
                formatter,
                "worker backend mismatch: expected {expected}, received {actual}"
            ),
            Self::WorkerExited(diagnostics) => {
                write!(formatter, "worker exited unexpectedly{diagnostics}")
            }
            Self::Protocol(message) => write!(formatter, "worker protocol error: {message}"),
            Self::JobFailed { code, message } => {
                write!(formatter, "worker job failed ({code}): {message}")
            }
            Self::Cancelled => write!(formatter, "generation was cancelled"),
            Self::Timeout(diagnostics) => write!(formatter, "worker timed out{diagnostics}"),
            Self::Io(message) => write!(formatter, "worker I/O error: {message}"),
            Self::Busy => write!(formatter, "the worker is busy with a generation"),
        }
    }
}

impl std::error::Error for WorkerError {}

/// Live updates for one generation attempt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GenerationUpdate {
    Stage(GenerationStage),
    Progress {
        step: u32,
        total_steps: u32,
    },
    /// A new preview was written to the request's `preview_path`.
    Preview {
        step: u32,
        total_steps: u32,
    },
}

struct Process {
    child: Child,
    stdin: BufWriter<ChildStdin>,
    events: Receiver<io::Result<WorkerEvent>>,
    stderr: StderrCapture,
    next_request_id: u64,
    workload: Option<dmstudio_resolver::WorkloadIdentity>,
    capabilities: Vec<String>,
    /// Shared with the supervisor so status reads never wait for a job.
    resident: Arc<Mutex<Vec<ResidentModel>>>,
    resident_limit: Option<u32>,
}

impl Process {
    fn has_capability(&self, capability: &str) -> bool {
        self.capabilities.iter().any(|item| item == capability)
    }

    fn record_resident(&self, models: Vec<ResidentModel>) {
        if let Ok(mut resident) = self.resident.lock() {
            *resident = models;
        }
    }

    /// Sends a residency command and waits for the worker's `resident` reply.
    fn residency_command(
        &mut self,
        command: WorkerCommand,
        timeout: Duration,
    ) -> Result<(), WorkerError> {
        let request_id = self.next_request_id;
        self.next_request_id = self.next_request_id.saturating_add(1);
        write_frame(
            &mut self.stdin,
            &WorkerRequest {
                protocol_version: PROTOCOL_VERSION.to_owned(),
                request_id,
                command,
            },
        )
        .map_err(|error| WorkerError::Io(error.to_string()))?;
        match self.events.recv_timeout(timeout) {
            Ok(Ok(event)) => {
                validate_event(&event, request_id)?;
                match event.event {
                    WorkerEventKind::Resident { models } => {
                        self.record_resident(models);
                        Ok(())
                    }
                    _ => Err(WorkerError::Protocol(
                        "worker did not report its resident models".to_owned(),
                    )),
                }
            }
            Ok(Err(error)) => Err(WorkerError::Protocol(error.to_string())),
            Err(RecvTimeoutError::Timeout) => Err(WorkerError::Timeout(
                " while changing resident models".to_owned(),
            )),
            Err(RecvTimeoutError::Disconnected) => Err(WorkerError::WorkerExited(String::new())),
        }
    }

    /// Brings the worker's limit in line with the user's setting.
    fn apply_resident_limit(
        &mut self,
        limit: Option<u32>,
        timeout: Duration,
    ) -> Result<(), WorkerError> {
        let Some(max_models) = limit else {
            return Ok(());
        };
        if self.resident_limit == limit || !self.has_capability(RESIDENCY_CAPABILITY) {
            return Ok(());
        }
        self.residency_command(WorkerCommand::SetResidentLimit { max_models }, timeout)?;
        self.resident_limit = limit;
        Ok(())
    }
    fn failure_diagnostics(&mut self) -> String {
        let kill_error = self.child.kill().err();
        let wait_error = self.child.wait().err();
        let mut details = diagnostics(&self.stderr);
        if let Some(error) = wait_error {
            details.push_str(&format!("; could not reap worker: {error}"));
            if let Some(error) = kill_error {
                details.push_str(&format!("; could not terminate worker: {error}"));
            }
        }
        details
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        self.record_resident(Vec::new());
    }
}

/// What the worker holds in memory, for status displays.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResidentSnapshot {
    /// Most recently used first; empty when no worker is running.
    pub models: Vec<ResidentModel>,
    /// A generation holds the worker, so residency cannot change now.
    pub busy: bool,
    /// The user's limit, or `None` for the backend default.
    pub limit: Option<u32>,
}

#[derive(Default)]
struct State {
    process: Option<Process>,
    last_active: Option<Instant>,
}

struct Inner {
    config: WorkerConfig,
    flash_attention: Result<FlashAttentionMode, &'static str>,
    generation: RwLock<()>,
    state: Mutex<State>,
    idle_wakeup: Condvar,
    resident: Arc<Mutex<Vec<ResidentModel>>>,
    resident_limit: Mutex<Option<u32>>,
}

#[derive(Clone)]
pub struct WorkerSupervisor {
    inner: Arc<Inner>,
}

#[derive(Clone, Copy, Default)]
struct WorkerImageInputs<'a> {
    source: Option<&'a WorkerImageInput>,
    mask: Option<&'a WorkerMaskInput>,
    reference: Option<&'a WorkerReferenceImage>,
}

impl WorkerSupervisor {
    pub fn new(mut config: WorkerConfig) -> Self {
        let value = config
            .environment
            .iter()
            .rev()
            .find(|(name, _)| Self::attention_environment_key(name))
            .map(|(_, value)| value.clone())
            .or_else(|| std::env::var_os(FLASH_ATTENTION_ENV));
        let flash_attention = FlashAttentionMode::from_env_value(value.as_deref());
        if let Ok(mode) = flash_attention {
            config
                .environment
                .push((FLASH_ATTENTION_ENV.into(), mode.as_str().into()));
        }
        let inner = Arc::new(Inner {
            config,
            flash_attention,
            generation: RwLock::new(()),
            state: Mutex::new(State::default()),
            idle_wakeup: Condvar::new(),
            resident: Arc::default(),
            resident_limit: Mutex::new(None),
        });
        spawn_idle_reaper(Arc::downgrade(&inner));
        Self { inner }
    }

    pub fn resident_models(&self) -> ResidentSnapshot {
        ResidentSnapshot {
            models: self
                .inner
                .resident
                .lock()
                .map(|models| models.clone())
                .unwrap_or_default(),
            busy: self.inner.generation.try_read().is_err(),
            limit: self.resident_limit(),
        }
    }

    fn idle_access(&self) -> Result<RwLockReadGuard<'_, ()>, WorkerError> {
        self.inner
            .generation
            .try_read()
            .map_err(|error| match error {
                TryLockError::WouldBlock => WorkerError::Busy,
                TryLockError::Poisoned(_) => {
                    WorkerError::Configuration("worker generation lock was poisoned".into())
                }
            })
    }

    pub fn resident_limit(&self) -> Option<u32> {
        self.inner
            .resident_limit
            .lock()
            .map(|limit| *limit)
            .unwrap_or_default()
    }

    /// Stores the user's limit (1 to `MAX_RESIDENT_LIMIT`, or `None` for the
    /// backend default). A running idle worker applies it now; otherwise the
    /// next job does.
    pub fn set_resident_limit(&self, limit: Option<u32>) -> Result<(), WorkerError> {
        if limit.is_some_and(|limit| !(1..=MAX_RESIDENT_LIMIT).contains(&limit)) {
            return Err(WorkerError::Configuration(format!(
                "the loaded model limit must be from 1 to {MAX_RESIDENT_LIMIT}"
            )));
        }
        *self
            .inner
            .resident_limit
            .lock()
            .map_err(|_| WorkerError::Configuration("resident limit lock was poisoned".into()))? =
            limit;
        let _idle = match self.idle_access() {
            Ok(idle) => idle,
            Err(WorkerError::Busy) => return Ok(()),
            Err(error) => return Err(error),
        };
        let mut state = self
            .inner
            .state
            .lock()
            .map_err(|_| WorkerError::Configuration("worker state lock was poisoned".into()))?;
        let Some(process) = state.process.as_mut() else {
            return Ok(());
        };
        let limit =
            *self.inner.resident_limit.lock().map_err(|_| {
                WorkerError::Configuration("resident limit lock was poisoned".into())
            })?;
        // The backend default cannot be restored in place; restart on next use.
        let restart = limit.is_none() && process.resident_limit.is_some();
        if restart
            || process
                .apply_resident_limit(limit, self.inner.config.startup_timeout)
                .is_err()
        {
            state.process = None;
            state.last_active = None;
        }
        Ok(())
    }

    /// Frees one resident model. Fails with `Busy` while a job runs.
    pub fn unload_model(&self, model: &ResidentModel) -> Result<(), WorkerError> {
        let _idle = self.idle_access()?;
        let mut state = self
            .inner
            .state
            .lock()
            .map_err(|_| WorkerError::Configuration("worker state lock was poisoned".into()))?;
        let Some(process) = state.process.as_mut() else {
            return Ok(());
        };
        let result = if process.has_capability(RESIDENCY_CAPABILITY) {
            process.residency_command(
                WorkerCommand::UnloadModel {
                    model: model.clone(),
                },
                self.inner.config.startup_timeout,
            )
        } else {
            Err(WorkerError::Protocol(
                "worker cannot unload a single model".to_owned(),
            ))
        };
        if result.is_err() {
            // Stopping the worker still frees the memory.
            state.process = None;
            state.last_active = None;
        }
        Ok(())
    }

    /// Stops the worker, freeing every resident model. Fails with `Busy`
    /// while a job runs.
    pub fn unload_all(&self) -> Result<(), WorkerError> {
        let _idle = self.idle_access()?;
        let mut state = self
            .inner
            .state
            .lock()
            .map_err(|_| WorkerError::Configuration("worker state lock was poisoned".into()))?;
        state.process = None;
        state.last_active = None;
        Ok(())
    }

    pub fn execution_policy(&self) -> Result<&'static str, &'static str> {
        self.inner
            .flash_attention
            .map(FlashAttentionMode::execution_policy)
    }

    pub fn is_configured(&self) -> bool {
        self.inner.config.executable.is_file()
            && self
                .inner
                .config
                .bridge_library
                .as_ref()
                .is_some_and(|path| path.is_file())
            && matches!(
                Backend::for_current_platform(),
                Ok(backend) if backend == self.inner.config.backend
            )
    }

    pub fn generate(
        &self,
        request: &GenerationRequest,
        cancelled: &AtomicBool,
        mut on_progress: impl FnMut(u32, u32),
    ) -> Result<String, WorkerError> {
        self.generate_with_updates(request, cancelled, |update| {
            if let GenerationUpdate::Progress { step, total_steps } = update {
                on_progress(step, total_steps);
            }
        })
    }

    pub fn generate_with_updates(
        &self,
        request: &GenerationRequest,
        cancelled: &AtomicBool,
        mut on_update: impl FnMut(GenerationUpdate),
    ) -> Result<String, WorkerError> {
        self.generate_internal(
            request,
            &[],
            WorkerImageInputs::default(),
            cancelled,
            &mut on_update,
        )
    }

    pub fn generate_with_image(
        &self,
        request: &GenerationRequest,
        image: &WorkerImageInput,
        cancelled: &AtomicBool,
        mut on_update: impl FnMut(GenerationUpdate),
    ) -> Result<String, WorkerError> {
        validate_image_to_image(image)
            .map_err(|error| WorkerError::Configuration(error.to_owned()))?;
        self.generate_internal(
            request,
            &[],
            WorkerImageInputs {
                source: Some(image),
                ..WorkerImageInputs::default()
            },
            cancelled,
            &mut on_update,
        )
    }

    pub fn generate_with_reference(
        &self,
        request: &GenerationRequest,
        image: &WorkerReferenceImage,
        cancelled: &AtomicBool,
        mut on_update: impl FnMut(GenerationUpdate),
    ) -> Result<String, WorkerError> {
        validate_reference_image(image)
            .map_err(|error| WorkerError::Configuration(error.to_owned()))?;
        self.generate_internal(
            request,
            &[],
            WorkerImageInputs {
                reference: Some(image),
                ..WorkerImageInputs::default()
            },
            cancelled,
            &mut on_update,
        )
    }

    pub fn generate_with_mask(
        &self,
        request: &GenerationRequest,
        image: &WorkerImageInput,
        mask: &WorkerMaskInput,
        cancelled: &AtomicBool,
        mut on_update: impl FnMut(GenerationUpdate),
    ) -> Result<String, WorkerError> {
        validate_image_to_image(image)
            .map_err(|error| WorkerError::Configuration(error.to_owned()))?;
        validate_mask(mask).map_err(|error| WorkerError::Configuration(error.to_owned()))?;
        self.generate_internal(
            request,
            &[],
            WorkerImageInputs {
                source: Some(image),
                mask: Some(mask),
                reference: None,
            },
            cancelled,
            &mut on_update,
        )
    }

    pub fn generate_with_mask_and_loras(
        &self,
        request: &GenerationRequest,
        image: &WorkerImageInput,
        mask: &WorkerMaskInput,
        loras: &[WorkerLora],
        cancelled: &AtomicBool,
        mut on_update: impl FnMut(GenerationUpdate),
    ) -> Result<String, WorkerError> {
        validate_image_to_image(image)
            .map_err(|error| WorkerError::Configuration(error.to_owned()))?;
        validate_mask(mask).map_err(|error| WorkerError::Configuration(error.to_owned()))?;
        validate_loras(loras).map_err(|error| WorkerError::Configuration(error.to_owned()))?;
        self.generate_internal(
            request,
            loras,
            WorkerImageInputs {
                source: Some(image),
                mask: Some(mask),
                reference: None,
            },
            cancelled,
            &mut on_update,
        )
    }

    pub fn generate_with_loras_and_updates(
        &self,
        request: &GenerationRequest,
        loras: &[WorkerLora],
        cancelled: &AtomicBool,
        mut on_update: impl FnMut(GenerationUpdate),
    ) -> Result<String, WorkerError> {
        validate_loras(loras).map_err(|error| WorkerError::Configuration(error.to_owned()))?;
        self.generate_internal(
            request,
            loras,
            WorkerImageInputs::default(),
            cancelled,
            &mut on_update,
        )
    }

    pub fn generate_with_image_and_loras(
        &self,
        request: &GenerationRequest,
        image: &WorkerImageInput,
        loras: &[WorkerLora],
        cancelled: &AtomicBool,
        mut on_update: impl FnMut(GenerationUpdate),
    ) -> Result<String, WorkerError> {
        validate_image_to_image(image)
            .map_err(|error| WorkerError::Configuration(error.to_owned()))?;
        validate_loras(loras).map_err(|error| WorkerError::Configuration(error.to_owned()))?;
        self.generate_internal(
            request,
            loras,
            WorkerImageInputs {
                source: Some(image),
                ..WorkerImageInputs::default()
            },
            cancelled,
            &mut on_update,
        )
    }

    fn generate_internal(
        &self,
        request: &GenerationRequest,
        loras: &[WorkerLora],
        images: WorkerImageInputs<'_>,
        cancelled: &AtomicBool,
        on_update: &mut impl FnMut(GenerationUpdate),
    ) -> Result<String, WorkerError> {
        if cancelled.load(Ordering::Relaxed) {
            return Err(WorkerError::Cancelled);
        }
        if images.mask.is_some() && images.source.is_none() {
            return Err(WorkerError::Configuration(
                "inpainting requires a source image".to_owned(),
            ));
        }
        if !loras.is_empty()
            && (request.fit_query.workload.is_some() || request.offload_retry_profile.is_some())
        {
            return Err(WorkerError::Configuration(
                "LoRA jobs cannot use measured base-model or validated offload profiles".to_owned(),
            ));
        }
        if (images.source.is_some() || images.reference.is_some())
            && (request.fit_query.workload.is_some() || request.offload_retry_profile.is_some())
        {
            return Err(WorkerError::Configuration(
                "image-to-image cannot use a measured base-model or validated offload profile"
                    .to_owned(),
            ));
        }
        let execution_policy = self
            .execution_policy()
            .map_err(|error| WorkerError::Configuration(error.to_owned()))?;
        if let Some(workload) = &request.fit_query.workload {
            if !request.components.is_empty() {
                return Err(WorkerError::Configuration(
                    "measured workload identities apply only to a single checkpoint".to_owned(),
                ));
            }
            let bridge = self.inner.config.bridge_library.as_ref().ok_or_else(|| {
                WorkerError::Configuration("workload identity requires a native bridge".to_owned())
            })?;
            if workload.backend != self.inner.config.backend.as_str()
                || workload.execution_policy != execution_policy
                || workload.steps != request.steps
                || workload.prompt != request.prompt
                || !request.sampling.is_default()
                || request.preview_path.is_some()
                || request.fit_query.width != request.width
                || request.fit_query.height != request.height
            {
                return Err(WorkerError::Configuration(
                    "measured workload settings do not match the generation request".to_owned(),
                ));
            }
            let model_digest =
                file_sha256(std::path::Path::new(&request.model_path)).map_err(|error| {
                    WorkerError::Configuration(format!("cannot verify model identity: {error}"))
                })?;
            let bridge_digest = file_sha256(bridge).map_err(|error| {
                WorkerError::Configuration(format!("cannot verify bridge identity: {error}"))
            })?;
            if model_digest != workload.model_sha256 || bridge_digest != workload.bridge_sha256 {
                return Err(WorkerError::Configuration(
                    "model or bridge digest does not match the measured workload".to_owned(),
                ));
            }
        }
        if request
            .offload_retry_profile
            .as_ref()
            .is_some_and(|profile| {
                !profile.matches(request.hardware_key.as_deref(), &request.fit_query)
                    || request.fit_query.width != request.width
                    || request.fit_query.height != request.height
            })
        {
            return Err(WorkerError::Configuration(
                "validated offload profile does not match the generation request".to_owned(),
            ));
        }
        let _generation = self.inner.generation.write().map_err(|_| {
            WorkerError::Configuration("worker generation lock was poisoned".into())
        })?;
        let start_with_offload = request
            .offload_retry_profile
            .as_ref()
            .is_some_and(ValidatedOffloadProfile::start_with_offload);
        let result = self.generate_attempt(
            request,
            loras,
            images,
            start_with_offload,
            cancelled,
            on_update,
        );
        match result {
            Err(WorkerError::JobFailed { ref code, .. })
                if code == "out_of_memory"
                    && request.offload_retry_profile.is_some()
                    && !start_with_offload =>
            {
                self.generate_attempt(request, loras, images, true, cancelled, on_update)
            }
            result => result,
        }
    }

    fn attention_environment_key(name: &OsStr) -> bool {
        if cfg!(windows) {
            name.to_string_lossy()
                .eq_ignore_ascii_case(FLASH_ATTENTION_ENV)
        } else {
            name == FLASH_ATTENTION_ENV
        }
    }

    fn generate_attempt(
        &self,
        request: &GenerationRequest,
        loras: &[WorkerLora],
        images: WorkerImageInputs<'_>,
        offload_to_cpu: bool,
        cancelled: &AtomicBool,
        on_update: &mut impl FnMut(GenerationUpdate),
    ) -> Result<String, WorkerError> {
        let WorkerImageInputs {
            source: image,
            mask,
            reference,
        } = images;
        if cancelled.load(Ordering::Relaxed) {
            return Err(WorkerError::Cancelled);
        }
        validate_generation(request)?;
        let mut state = self
            .inner
            .state
            .lock()
            .map_err(|_| WorkerError::Configuration("worker state lock was poisoned".into()))?;

        if state
            .process
            .as_ref()
            .is_some_and(|process| process.workload != request.fit_query.workload)
            || state
                .last_active
                .is_some_and(|last_active| last_active.elapsed() >= self.inner.config.idle_ttl)
        {
            state.process = None;
        }

        if state.process.is_none() {
            let mut process = spawn_process(
                &self.inner.config,
                self.resident_limit(),
                Arc::clone(&self.inner.resident),
            )?;
            process.workload = request.fit_query.workload.clone();
            state.process = Some(process);
        }

        let process = state.process.as_mut().expect("process was started");
        if let Err(error) =
            process.apply_resident_limit(self.resident_limit(), self.inner.config.startup_timeout)
        {
            state.process = None;
            return Err(error);
        }
        let process = state.process.as_mut().expect("process was started");
        if request
            .components
            .iter()
            .any(|component| component.slot.is_extended())
            && !process.has_capability(EXTENDED_COMPONENTS_CAPABILITY)
        {
            return Err(WorkerError::Protocol(
                "worker does not support extended model components; rebuild or reinstall the generation runtime"
                    .to_owned(),
            ));
        }
        if request.sampling.has_custom_schedule()
            && !process.has_capability(SAMPLING_SCHEDULE_CAPABILITY)
        {
            return Err(WorkerError::Protocol(
                "worker does not support custom sampling schedules; rebuild or reinstall the generation runtime"
                    .to_owned(),
            ));
        }
        if reference.is_some() && !process.has_capability(REFERENCE_IMAGE_CAPABILITY) {
            return Err(WorkerError::Protocol(
                "worker does not support reference-image jobs; rebuild or reinstall the generation runtime"
                    .to_owned(),
            ));
        }
        if mask.is_some()
            && !process
                .capabilities
                .iter()
                .any(|capability| capability == INPAINTING_CAPABILITY)
        {
            return Err(WorkerError::Protocol(
                "worker does not support inpainting; rebuild or reinstall the generation runtime"
                    .to_owned(),
            ));
        }
        if mask.is_some()
            && !loras.is_empty()
            && !process
                .capabilities
                .iter()
                .any(|capability| capability == INPAINTING_LORA_CAPABILITY)
        {
            return Err(WorkerError::Protocol(
                "worker does not support inpainting with LoRA adapters; rebuild or reinstall the generation runtime"
                    .to_owned(),
            ));
        }
        if mask.is_some_and(|mask| mask.region.is_some())
            && !process
                .capabilities
                .iter()
                .any(|capability| capability == INPAINTING_REGION_CAPABILITY)
        {
            return Err(WorkerError::Protocol(
                "worker does not support inpainting around the mask; rebuild or reinstall the generation runtime"
                    .to_owned(),
            ));
        }
        if mask.is_some_and(|mask| !mask.content.is_original())
            && !process
                .capabilities
                .iter()
                .any(|capability| capability == INPAINTING_FILL_CAPABILITY)
        {
            return Err(WorkerError::Protocol(
                "worker does not support filling the masked area from its surroundings; rebuild or reinstall the generation runtime"
                    .to_owned(),
            ));
        }
        if !loras.is_empty()
            && !process
                .capabilities
                .iter()
                .any(|capability| capability == LORA_CAPABILITY)
        {
            return Err(WorkerError::Protocol(
                "worker does not support LoRA jobs; rebuild or reinstall the generation runtime"
                    .to_owned(),
            ));
        }
        if image.is_some()
            && !process
                .capabilities
                .iter()
                .any(|capability| capability == IMAGE_TO_IMAGE_CAPABILITY)
        {
            return Err(WorkerError::Protocol(
                "worker does not support image-to-image jobs; rebuild or reinstall the generation runtime"
                    .to_owned(),
            ));
        }
        if image.is_some()
            && mask.is_none()
            && !loras.is_empty()
            && !process
                .capabilities
                .iter()
                .any(|capability| capability == IMAGE_TO_IMAGE_LORA_CAPABILITY)
        {
            return Err(WorkerError::Protocol(
                "worker does not support image-to-image with LoRA adapters; rebuild or reinstall the generation runtime"
                    .to_owned(),
            ));
        }
        if let Some(image) = image.filter(|_| {
            !process
                .capabilities
                .iter()
                .any(|capability| capability == IMAGE_TO_IMAGE_LARGE_SOURCE_CAPABILITY)
        }) {
            let source_changed = |message: String| WorkerError::JobFailed {
                code: "source_image_changed".to_owned(),
                message,
            };
            let metadata = std::fs::metadata(&image.path).map_err(|error| {
                source_changed(format!("cannot inspect the retained source image: {error}"))
            })?;
            if !metadata.is_file() {
                return Err(source_changed(
                    "the retained source image is not a file".to_owned(),
                ));
            }
            if metadata.len() > LEGACY_MAX_SOURCE_IMAGE_BYTES as u64 {
                return Err(WorkerError::JobFailed {
                    code: "source_image_worker_too_old".to_owned(),
                    message: "worker does not support reference images larger than 16 MiB; rebuild or reinstall the generation runtime".to_owned(),
                });
            }
        }
        let request_id = process.next_request_id;
        process.next_request_id = process.next_request_id.saturating_add(1);
        let generation = WorkerCommand::Generate {
            job_id: request.job_id.clone(),
            model_path: request.model_path.clone(),
            output_path: request.output_path.clone(),
            prompt: request.prompt.clone(),
            width: request.width,
            height: request.height,
            steps: request.steps,
            seed: request.seed,
            offload_to_cpu,
            sampling: request.sampling.clone(),
            preview_path: request.preview_path.clone(),
            components: request.components.clone(),
        };
        let command = if let Some(reference) = reference {
            WorkerCommand::GenerateWithReference {
                generation: Box::new(generation),
                image: reference.clone(),
            }
        } else {
            match (image, mask, loras.is_empty()) {
                (Some(image), Some(mask), true) => WorkerCommand::GenerateWithMask {
                    generation: Box::new(generation),
                    image: image.clone(),
                    mask: mask.clone(),
                },
                (Some(image), Some(mask), false) => WorkerCommand::GenerateWithMaskAndLoras {
                    generation: Box::new(generation),
                    image: image.clone(),
                    mask: mask.clone(),
                    loras: loras.to_vec(),
                },
                (Some(image), None, true) => WorkerCommand::GenerateWithImage {
                    generation: Box::new(generation),
                    image: image.clone(),
                },
                (None, None, false) => WorkerCommand::GenerateWithLoras {
                    generation: Box::new(generation),
                    loras: loras.to_vec(),
                },
                (None, None, true) => generation,
                (Some(image), None, false) => WorkerCommand::GenerateWithImageAndLoras {
                    generation: Box::new(generation),
                    image: image.clone(),
                    loras: loras.to_vec(),
                },
                _ => unreachable!("mask requests were validated before worker startup"),
            }
        };
        let protocol_request = WorkerRequest {
            protocol_version: PROTOCOL_VERSION.to_owned(),
            request_id,
            command,
        };
        if let Err(error) = write_frame(&mut process.stdin, &protocol_request) {
            let diagnostics = process.failure_diagnostics();
            state.process = None;
            return Err(if error.kind() == io::ErrorKind::BrokenPipe {
                WorkerError::WorkerExited(diagnostics)
            } else {
                WorkerError::Io(format!("{error}{diagnostics}"))
            });
        }

        let started = Instant::now();
        let result = loop {
            if cancelled.load(Ordering::Relaxed) {
                state.process = None;
                break Err(WorkerError::Cancelled);
            }

            if started.elapsed() >= self.inner.config.request_timeout {
                let diagnostics = process.failure_diagnostics();
                state.process = None;
                break Err(WorkerError::Timeout(diagnostics));
            }

            match process.events.recv_timeout(POLL_INTERVAL) {
                Ok(Ok(event)) => {
                    if let Err(error) = validate_event(&event, request_id) {
                        let diagnostics = process.failure_diagnostics();
                        state.process = None;
                        break Err(WorkerError::Protocol(format!("{error}{diagnostics}")));
                    }
                    match event.event {
                        WorkerEventKind::Stage { job_id, stage } if job_id == request.job_id => {
                            on_update(GenerationUpdate::Stage(stage))
                        }
                        WorkerEventKind::Progress {
                            job_id,
                            step,
                            total_steps,
                        } if job_id == request.job_id => {
                            on_update(GenerationUpdate::Progress { step, total_steps })
                        }
                        WorkerEventKind::Preview {
                            job_id,
                            step,
                            total_steps,
                        } if job_id == request.job_id && request.preview_path.is_some() => {
                            on_update(GenerationUpdate::Preview { step, total_steps })
                        }
                        WorkerEventKind::Resident { models } => process.record_resident(models),
                        WorkerEventKind::Completed {
                            job_id,
                            output_path,
                        } if job_id == request.job_id => break Ok(output_path),
                        WorkerEventKind::Failed {
                            job_id,
                            code,
                            message,
                        } if job_id == request.job_id => {
                            let diagnostics = process.failure_diagnostics();
                            state.process = None;
                            let message = format!("{message}{diagnostics}");
                            break Err(if code == "bridge_incompatible" {
                                WorkerError::Protocol(message)
                            } else {
                                WorkerError::JobFailed { code, message }
                            });
                        }
                        _ => {
                            let diagnostics = process.failure_diagnostics();
                            state.process = None;
                            break Err(WorkerError::Protocol(format!(
                                "unexpected event for job {}{diagnostics}",
                                request.job_id
                            )));
                        }
                    }
                }
                Ok(Err(error)) => {
                    let diagnostics = process.failure_diagnostics();
                    state.process = None;
                    break Err(if error.kind() == io::ErrorKind::UnexpectedEof {
                        WorkerError::WorkerExited(diagnostics)
                    } else {
                        WorkerError::Protocol(format!("{error}{diagnostics}"))
                    });
                }
                Err(RecvTimeoutError::Timeout) => {
                    if let Some(status) = process
                        .child
                        .try_wait()
                        .map_err(|error| WorkerError::Io(error.to_string()))?
                    {
                        let diagnostics = process.failure_diagnostics();
                        state.process = None;
                        break Err(WorkerError::WorkerExited(format!(
                            " with status {status}{diagnostics}"
                        )));
                    }
                }
                Err(RecvTimeoutError::Disconnected) => {
                    let diagnostics = process.failure_diagnostics();
                    state.process = None;
                    break Err(WorkerError::WorkerExited(diagnostics));
                }
            }
        };

        state.last_active = Some(Instant::now());
        self.inner.idle_wakeup.notify_all();
        result
    }
}

fn validate_generation(request: &GenerationRequest) -> Result<(), WorkerError> {
    validate_model_files(&request.model_path, &request.components)
        .map_err(|message| WorkerError::Configuration(message.to_owned()))?;
    if request.job_id.is_empty()
        || request.output_path.is_empty()
        || request.prompt.trim().is_empty()
        || request.width == 0
        || request.height == 0
        || request.steps == 0
    {
        return Err(WorkerError::Configuration(
            "generation requires job/model/output paths, a prompt, and nonzero dimensions and steps"
                .to_owned(),
        ));
    }
    if request.width > 16_384 || request.height > 16_384 || request.steps > 10_000 {
        return Err(WorkerError::Configuration(
            "generation dimensions or step count exceed the worker limits".to_owned(),
        ));
    }
    if request
        .sampling
        .cfg_scale
        .is_some_and(|cfg| !cfg.is_finite() || !(0.0..=100.0).contains(&cfg))
    {
        return Err(WorkerError::Configuration(
            "guidance scale must be a finite value from 0 to 100".to_owned(),
        ));
    }
    if request
        .sampling
        .flow_shift
        .is_some_and(|shift| !shift.is_finite() || shift <= 0.0)
    {
        return Err(WorkerError::Configuration(
            "flow shift must be a finite value greater than zero".to_owned(),
        ));
    }
    if let Some(sigmas) = &request.sampling.sigmas {
        let valid = sigmas.len() >= 2
            && sigmas.len() <= MAX_CUSTOM_SIGMAS
            && sigmas
                .iter()
                .all(|sigma| sigma.is_finite() && (0.0..=1.0).contains(sigma))
            && sigmas.windows(2).all(|pair| pair[0] > pair[1])
            && sigmas.len() == request.steps as usize + 1;
        if !valid {
            return Err(WorkerError::Configuration(
                "custom sigmas must be finite values in [0, 1], strictly descending, and contain exactly one more value than the sampling steps"
                    .to_owned(),
            ));
        }
    }
    if request
        .preview_path
        .as_deref()
        .is_some_and(|path| path.is_empty() || path == request.output_path)
    {
        return Err(WorkerError::Configuration(
            "preview path must be non-empty and differ from the output path".to_owned(),
        ));
    }
    Ok(())
}

fn spawn_process(
    config: &WorkerConfig,
    resident_limit: Option<u32>,
    resident: Arc<Mutex<Vec<ResidentModel>>>,
) -> Result<Process, WorkerError> {
    if !config.executable.is_file() {
        return Err(WorkerError::Configuration(format!(
            "worker executable was not found at {}",
            config.executable.display()
        )));
    }

    let mut command = Command::new(&config.executable);
    command
        .args(&config.arguments)
        .envs(config.environment.iter().cloned())
        .arg("--backend")
        .arg(config.backend.as_str())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;

        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    if let Some(bridge_library) = &config.bridge_library {
        command.env("DMS_SD_BRIDGE", bridge_library);
    }
    if let Some(limit) = resident_limit {
        command.arg("--max-resident").arg(limit.to_string());
    }
    let mut child = command
        .spawn()
        .map_err(|error| WorkerError::Io(error.to_string()))?;
    let stdin = child
        .stdin
        .take()
        .ok_or_else(|| WorkerError::Io("worker stdin was not captured".to_owned()))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| WorkerError::Io("worker stdout was not captured".to_owned()))?;
    let stderr_pipe = child
        .stderr
        .take()
        .ok_or_else(|| WorkerError::Io("worker stderr was not captured".to_owned()))?;
    let (sender, events) = mpsc::channel();
    thread::spawn(move || {
        let mut stdout = BufReader::new(stdout);
        loop {
            let event = read_frame(&mut stdout);
            let finished = event.is_err();
            if sender.send(event).is_err() || finished {
                break;
            }
        }
    });
    let stderr = capture_stderr(stderr_pipe);

    let mut process = Process {
        child,
        stdin: BufWriter::new(stdin),
        events,
        stderr,
        next_request_id: 1,
        workload: None,
        capabilities: Vec::new(),
        resident,
        resident_limit,
    };
    match process.events.recv_timeout(config.startup_timeout) {
        Ok(Ok(event)) => {
            validate_event(&event, 0)?;
            match event.event {
                WorkerEventKind::Ready {
                    backend,
                    capabilities,
                } if backend == config.backend.as_str() => {
                    process.capabilities = capabilities;
                }
                WorkerEventKind::Ready { backend, .. } => {
                    return Err(WorkerError::BackendMismatch {
                        expected: config.backend.as_str().to_owned(),
                        actual: backend,
                    })
                }
                _ => {
                    return Err(WorkerError::Protocol(
                        "worker did not send a ready event".to_owned(),
                    ))
                }
            }
        }
        Ok(Err(error)) => {
            let diagnostics = process.failure_diagnostics();
            return Err(if error.kind() == io::ErrorKind::UnexpectedEof {
                WorkerError::WorkerExited(diagnostics)
            } else {
                WorkerError::Protocol(format!("{error}{diagnostics}"))
            });
        }
        Err(RecvTimeoutError::Timeout) => {
            let diagnostics = process.failure_diagnostics();
            return Err(WorkerError::Timeout(format!(
                " while waiting for the worker ready event{diagnostics}"
            )));
        }
        Err(RecvTimeoutError::Disconnected) => {
            return Err(WorkerError::WorkerExited(process.failure_diagnostics()))
        }
    }
    Ok(process)
}

fn validate_event(event: &WorkerEvent, request_id: u64) -> Result<(), WorkerError> {
    if event.protocol_version != PROTOCOL_VERSION {
        return Err(WorkerError::UnsupportedProtocol(
            event.protocol_version.clone(),
        ));
    }
    if event.request_id != request_id {
        return Err(WorkerError::Protocol(format!(
            "expected request id {request_id}, received {}",
            event.request_id
        )));
    }
    Ok(())
}

struct StderrCapture {
    buffer: Arc<Mutex<VecDeque<u8>>>,
    completed: Receiver<io::Result<()>>,
}

fn capture_stderr(reader: impl Read + Send + 'static) -> StderrCapture {
    let buffer = Arc::new(Mutex::new(VecDeque::new()));
    let sink = Arc::clone(&buffer);
    let (sender, completed) = mpsc::channel();
    thread::spawn(move || {
        let result = drain_stderr(reader, sink);
        let _ = sender.send(result);
    });
    StderrCapture { buffer, completed }
}

fn drain_stderr(mut reader: impl Read, sink: Arc<Mutex<VecDeque<u8>>>) -> io::Result<()> {
    let mut bytes = [0u8; 4096];
    loop {
        match reader.read(&mut bytes) {
            Ok(0) => return Ok(()),
            Ok(count) => {
                let mut buffer = sink
                    .lock()
                    .map_err(|_| io::Error::other("worker stderr buffer lock was poisoned"))?;
                buffer.extend(&bytes[..count]);
                while buffer.len() > STDERR_LIMIT_BYTES {
                    buffer.pop_front();
                }
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        }
    }
}

fn diagnostics(stderr: &StderrCapture) -> String {
    let collection_error = match stderr.completed.recv_timeout(STDERR_DRAIN_TIMEOUT) {
        Ok(Ok(())) => None,
        Ok(Err(error)) => Some(format!("; stderr collection failed: {error}")),
        Err(RecvTimeoutError::Timeout) => Some("; stderr collection timed out".to_owned()),
        Err(RecvTimeoutError::Disconnected) => {
            Some("; stderr collector disconnected before completion".to_owned())
        }
    };
    let mut details = match stderr.buffer.lock() {
        Ok(buffer) if buffer.is_empty() => String::new(),
        Ok(buffer) => format!(
            "; stderr: {}",
            String::from_utf8_lossy(&buffer.iter().copied().collect::<Vec<_>>())
                .trim()
                .replace('\n', " | ")
        ),
        Err(_) => "; worker stderr buffer lock was poisoned".to_owned(),
    };
    if let Some(error) = collection_error {
        details.push_str(&error);
    }
    details
}

fn spawn_idle_reaper(inner: Weak<Inner>) {
    thread::spawn(move || loop {
        let Some(inner) = inner.upgrade() else {
            break;
        };
        let Ok(mut state) = inner.state.lock() else {
            break;
        };
        let Some(last_active) = state.last_active else {
            let (_state, _) = inner
                .idle_wakeup
                .wait_timeout(state, POLL_INTERVAL)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            continue;
        };
        let remaining = inner.config.idle_ttl.saturating_sub(last_active.elapsed());
        if remaining.is_zero() {
            state.process = None;
            state.last_active = None;
            continue;
        }
        let (_state, _) = inner
            .idle_wakeup
            .wait_timeout(state, remaining.min(POLL_INTERVAL))
            .unwrap_or_else(|poisoned| poisoned.into_inner());
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn idle_supervisor() -> WorkerSupervisor {
        WorkerSupervisor::new(WorkerConfig {
            executable: PathBuf::new(),
            arguments: Vec::new(),
            environment: Vec::new(),
            bridge_library: None,
            backend: Backend::for_current_platform().unwrap_or(Backend::Metal),
            startup_timeout: Duration::from_secs(1),
            request_timeout: Duration::from_secs(1),
            idle_ttl: Duration::from_secs(60),
        })
    }

    #[test]
    fn idle_state_contention_does_not_report_a_generation() {
        let supervisor = idle_supervisor();
        let state = supervisor.inner.state.lock().unwrap();
        let snapshot = supervisor.resident_models();
        drop(state);
        assert!(!snapshot.busy, "idle housekeeping is not a generation");
    }

    fn assert_idle_control_waits(
        operation: impl FnOnce(WorkerSupervisor) -> Result<(), WorkerError> + Send + 'static,
    ) {
        let supervisor = idle_supervisor();
        let state = supervisor.inner.state.lock().unwrap();
        let worker = supervisor.clone();
        let (entered, entered_rx) = mpsc::channel();
        let (completed, completed_rx) = mpsc::channel();
        let thread = thread::spawn(move || {
            entered.send(()).unwrap();
            completed.send(operation(worker)).unwrap();
        });
        entered_rx.recv_timeout(Duration::from_secs(1)).unwrap();
        let early = completed_rx.recv_timeout(Duration::from_millis(100));
        drop(state);
        let (returned_early, result) = match early {
            Ok(result) => (true, result),
            Err(RecvTimeoutError::Timeout) => (
                false,
                completed_rx.recv_timeout(Duration::from_secs(2)).unwrap(),
            ),
            Err(error) => panic!("control thread disconnected: {error}"),
        };
        thread.join().unwrap();
        assert!(!returned_early, "idle state contention must be waited out");
        assert_eq!(result, Ok(()));
    }

    #[test]
    fn unloading_waits_for_idle_state_contention() {
        assert_idle_control_waits(|supervisor| supervisor.unload_all());
        assert_idle_control_waits(|supervisor| {
            supervisor.unload_model(&ResidentModel {
                model_path: "/models/test.safetensors".to_owned(),
                components: Vec::new(),
                offload_to_cpu: false,
            })
        });
    }

    #[test]
    fn setting_a_limit_waits_for_idle_state_contention() {
        assert_idle_control_waits(|supervisor| supervisor.set_resident_limit(Some(1)));
    }

    #[test]
    fn a_poisoned_idle_state_is_reported_as_an_error_not_busy() {
        let supervisor = idle_supervisor();
        let inner = Arc::clone(&supervisor.inner);
        assert!(thread::spawn(move || {
            let _state = inner.state.lock().unwrap();
            panic!("poison state for regression test");
        })
        .join()
        .is_err());
        assert!(!supervisor.resident_models().busy);
        assert!(matches!(
            supervisor.unload_all(),
            Err(WorkerError::Configuration(message)) if message.contains("poisoned")
        ));
        assert!(matches!(
            supervisor.set_resident_limit(Some(1)),
            Err(WorkerError::Configuration(message)) if message.contains("poisoned")
        ));
    }

    #[test]
    fn flash_attention_modes_are_explicit_and_have_distinct_policies() {
        assert_eq!(
            FlashAttentionMode::from_env_value(None),
            Ok(FlashAttentionMode::On)
        );
        assert_eq!(
            FlashAttentionMode::from_env_value(Some(OsStr::new("on"))),
            Ok(FlashAttentionMode::On)
        );
        assert_eq!(
            FlashAttentionMode::from_env_value(Some(OsStr::new("off"))),
            Ok(FlashAttentionMode::Off)
        );
        for invalid in ["", "auto", "OFF", "1"] {
            assert!(FlashAttentionMode::from_env_value(Some(OsStr::new(invalid))).is_err());
        }
        assert_ne!(
            FlashAttentionMode::On.execution_policy(),
            FlashAttentionMode::Off.execution_policy()
        );
    }

    #[test]
    #[cfg(unix)]
    fn rejects_non_unicode_flash_attention_modes() {
        use std::os::unix::ffi::OsStrExt;
        assert!(FlashAttentionMode::from_env_value(Some(OsStr::from_bytes(b"\xff"))).is_err());
    }

    #[test]
    fn diagnostics_wait_for_the_stderr_collector_before_taking_a_snapshot() {
        let buffer = Arc::new(Mutex::new(VecDeque::new()));
        let sink = Arc::clone(&buffer);
        let (release, gate) = mpsc::channel();
        let (completed_sender, completed) = mpsc::channel();
        let reader = thread::spawn(move || {
            gate.recv().unwrap();
            sink.lock()
                .unwrap()
                .extend(b"final crash diagnostic".iter().copied());
            completed_sender.send(Ok(())).unwrap();
        });
        let capture = StderrCapture { buffer, completed };
        let (sender, received) = mpsc::channel();
        let collector = thread::spawn(move || {
            sender.send(diagnostics(&capture)).unwrap();
        });

        let early = received.recv_timeout(Duration::from_millis(50));
        release.send(()).unwrap();
        reader.join().unwrap();
        collector.join().unwrap();
        let details = early.unwrap_or_else(|_| received.recv().unwrap());
        assert_eq!(details, "; stderr: final crash diagnostic");
    }

    #[test]
    fn stderr_capture_keeps_only_the_bounded_tail_without_requiring_a_newline() {
        let mut bytes = vec![b'x'; STDERR_LIMIT_BYTES * 2];
        bytes.extend_from_slice(b"final crash diagnostic");
        let capture = capture_stderr(io::Cursor::new(bytes));
        let details = diagnostics(&capture);
        assert!(details.ends_with("final crash diagnostic"));
        assert_eq!(capture.buffer.lock().unwrap().len(), STDERR_LIMIT_BYTES);
        assert_eq!(details.len(), STDERR_LIMIT_BYTES + "; stderr: ".len());
    }

    #[test]
    fn stderr_read_failures_are_reported_in_diagnostics() {
        struct FailedReader;
        impl Read for FailedReader {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Err(io::Error::other("simulated read failure"))
            }
        }
        let capture = capture_stderr(FailedReader);
        assert_eq!(
            diagnostics(&capture),
            "; stderr collection failed: simulated read failure"
        );
    }

    #[test]
    fn stderr_collection_times_out_instead_of_waiting_forever() {
        let (_sender, completed) = mpsc::channel();
        let capture = StderrCapture {
            buffer: Arc::new(Mutex::new(VecDeque::new())),
            completed,
        };
        let started = Instant::now();
        assert_eq!(diagnostics(&capture), "; stderr collection timed out");
        assert!(started.elapsed() < STDERR_DRAIN_TIMEOUT + Duration::from_secs(2));
    }
}
