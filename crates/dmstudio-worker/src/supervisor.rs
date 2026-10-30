use crate::backend::Backend;
use crate::protocol::{
    read_frame, write_frame, SamplingOptions, WorkerCommand, WorkerEvent, WorkerEventKind,
    WorkerRequest, PROTOCOL_VERSION,
};
use dmstudio_resolver::{FitQuery, ValidatedOffloadProfile};
use sha2::{Digest, Sha256};
use std::collections::VecDeque;
use std::ffi::OsString;
use std::fmt;
use std::io::{self, BufRead, BufReader, BufWriter};
use std::path::PathBuf;
use std::process::{Child, ChildStderr, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Condvar, Mutex, Weak};
use std::thread;
use std::time::{Duration, Instant};

/// Binds measured workloads to the request semantics below: batch one, runtime
/// sampling defaults (no overrides), no previews, batched CFG off, and
/// automatic fit. Change it whenever those semantics change.
pub const EXECUTION_POLICY: &str =
    "sdcpp-worker-v2-batch1-runtime-defaults-no-preview-batched-cfg-off-auto-fit";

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

const STDERR_LIMIT_BYTES: usize = 32 * 1024;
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
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkerError {
    Configuration(String),
    UnsupportedProtocol(String),
    BackendMismatch { expected: String, actual: String },
    WorkerExited(String),
    Protocol(String),
    JobFailed { code: String, message: String },
    Cancelled,
    Timeout(String),
    Io(String),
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
        }
    }
}

impl std::error::Error for WorkerError {}

/// Live updates for one generation attempt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GenerationUpdate {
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
    stderr: Arc<Mutex<VecDeque<u8>>>,
    next_request_id: u64,
    workload: Option<dmstudio_resolver::WorkloadIdentity>,
}

impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[derive(Default)]
struct State {
    process: Option<Process>,
    last_active: Option<Instant>,
}

struct Inner {
    config: WorkerConfig,
    state: Mutex<State>,
    idle_wakeup: Condvar,
}

#[derive(Clone)]
pub struct WorkerSupervisor {
    inner: Arc<Inner>,
}

impl WorkerSupervisor {
    pub fn new(config: WorkerConfig) -> Self {
        let inner = Arc::new(Inner {
            config,
            state: Mutex::new(State::default()),
            idle_wakeup: Condvar::new(),
        });
        spawn_idle_reaper(Arc::downgrade(&inner));
        Self { inner }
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
        if cancelled.load(Ordering::Relaxed) {
            return Err(WorkerError::Cancelled);
        }
        if let Some(workload) = &request.fit_query.workload {
            let bridge = self.inner.config.bridge_library.as_ref().ok_or_else(|| {
                WorkerError::Configuration("workload identity requires a native bridge".to_owned())
            })?;
            if workload.backend != self.inner.config.backend.as_str()
                || workload.execution_policy != EXECUTION_POLICY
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
        let start_with_offload = request
            .offload_retry_profile
            .as_ref()
            .is_some_and(ValidatedOffloadProfile::start_with_offload);
        let result = self.generate_attempt(request, start_with_offload, cancelled, &mut on_update);
        match result {
            Err(WorkerError::JobFailed { ref code, .. })
                if code == "out_of_memory"
                    && request.offload_retry_profile.is_some()
                    && !start_with_offload =>
            {
                self.generate_attempt(request, true, cancelled, &mut on_update)
            }
            result => result,
        }
    }

    fn generate_attempt(
        &self,
        request: &GenerationRequest,
        offload_to_cpu: bool,
        cancelled: &AtomicBool,
        on_update: &mut impl FnMut(GenerationUpdate),
    ) -> Result<String, WorkerError> {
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
            let mut process = spawn_process(&self.inner.config)?;
            process.workload = request.fit_query.workload.clone();
            state.process = Some(process);
        }

        let process = state.process.as_mut().expect("process was started");
        let request_id = process.next_request_id;
        process.next_request_id = process.next_request_id.saturating_add(1);
        let protocol_request = WorkerRequest {
            protocol_version: PROTOCOL_VERSION.to_owned(),
            request_id,
            command: WorkerCommand::Generate {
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
            },
        };
        if let Err(error) = write_frame(&mut process.stdin, &protocol_request) {
            let diagnostics = diagnostics(&process.stderr);
            state.process = None;
            return Err(WorkerError::Io(format!("{error}{diagnostics}")));
        }

        let started = Instant::now();
        let result = loop {
            if cancelled.load(Ordering::Relaxed) {
                state.process = None;
                break Err(WorkerError::Cancelled);
            }

            if started.elapsed() >= self.inner.config.request_timeout {
                let diagnostics = diagnostics(&process.stderr);
                state.process = None;
                break Err(WorkerError::Timeout(diagnostics));
            }

            match process.events.recv_timeout(POLL_INTERVAL) {
                Ok(Ok(event)) => {
                    if let Err(error) = validate_event(&event, request_id) {
                        let diagnostics = diagnostics(&process.stderr);
                        state.process = None;
                        break Err(WorkerError::Protocol(format!("{error}{diagnostics}")));
                    }
                    match event.event {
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
                        WorkerEventKind::Completed {
                            job_id,
                            output_path,
                        } if job_id == request.job_id => break Ok(output_path),
                        WorkerEventKind::Failed {
                            job_id,
                            code,
                            message,
                        } if job_id == request.job_id => {
                            state.process = None;
                            break Err(WorkerError::JobFailed { code, message });
                        }
                        _ => {
                            let diagnostics = diagnostics(&process.stderr);
                            state.process = None;
                            break Err(WorkerError::Protocol(format!(
                                "unexpected event for job {}{diagnostics}",
                                request.job_id
                            )));
                        }
                    }
                }
                Ok(Err(error)) => {
                    let diagnostics = diagnostics(&process.stderr);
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
                        let diagnostics = diagnostics(&process.stderr);
                        state.process = None;
                        break Err(WorkerError::WorkerExited(format!(
                            " with status {status}{diagnostics}"
                        )));
                    }
                }
                Err(RecvTimeoutError::Disconnected) => {
                    let diagnostics = diagnostics(&process.stderr);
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
    if request.job_id.is_empty()
        || request.model_path.is_empty()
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

fn spawn_process(config: &WorkerConfig) -> Result<Process, WorkerError> {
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
    if let Some(bridge_library) = &config.bridge_library {
        command.env("DMS_SD_BRIDGE", bridge_library);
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
            if sender.send(read_frame(&mut stdout)).is_err() {
                break;
            }
        }
    });
    let stderr = Arc::new(Mutex::new(VecDeque::new()));
    let stderr_sink = Arc::clone(&stderr);
    thread::spawn(move || drain_stderr(stderr_pipe, stderr_sink));

    let process = Process {
        child,
        stdin: BufWriter::new(stdin),
        events,
        stderr,
        next_request_id: 1,
        workload: None,
    };
    match process.events.recv_timeout(config.startup_timeout) {
        Ok(Ok(event)) => {
            validate_event(&event, 0)?;
            match event.event {
                WorkerEventKind::Ready { backend } if backend == config.backend.as_str() => {}
                WorkerEventKind::Ready { backend } => {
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
        Ok(Err(error)) => return Err(WorkerError::Protocol(error.to_string())),
        Err(RecvTimeoutError::Timeout) => {
            return Err(WorkerError::Timeout(
                " while waiting for the worker ready event".to_owned(),
            ))
        }
        Err(RecvTimeoutError::Disconnected) => {
            return Err(WorkerError::WorkerExited(diagnostics(&process.stderr)))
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

fn drain_stderr(stderr: ChildStderr, sink: Arc<Mutex<VecDeque<u8>>>) {
    let mut reader = BufReader::new(stderr);
    let mut line = Vec::new();
    loop {
        line.clear();
        match reader.read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {
                if let Ok(mut buffer) = sink.lock() {
                    for byte in &line {
                        buffer.push_back(*byte);
                    }
                    while buffer.len() > STDERR_LIMIT_BYTES {
                        buffer.pop_front();
                    }
                }
            }
        }
    }
}

fn diagnostics(stderr: &Arc<Mutex<VecDeque<u8>>>) -> String {
    let Ok(buffer) = stderr.lock() else {
        return String::new();
    };
    if buffer.is_empty() {
        return String::new();
    }
    format!(
        "; stderr: {}",
        String::from_utf8_lossy(&buffer.iter().copied().collect::<Vec<_>>())
            .trim()
            .replace('\n', " | ")
    )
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
