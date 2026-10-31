use dmstudio_worker::backend::Backend;
use dmstudio_worker::protocol::{
    read_frame, write_frame, SamplingOptions, WorkerCommand, WorkerEvent, WorkerEventKind,
    WorkerRequest, PROTOCOL_VERSION,
};
use libloading::Library;
use std::ffi::{c_char, c_void, CStr, CString};
use std::io::{self, BufReader};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

type Create =
    unsafe extern "C" fn(*const c_char, *const c_char, i32, i32, *mut c_char, usize) -> *mut c_void;
/// Mirrors `dms_sd_generation_params` in `native/src/sd_cpp_bridge.h`.
#[repr(C)]
struct NativeGenerationParams {
    prompt: *const c_char,
    negative_prompt: *const c_char,
    output_path: *const c_char,
    preview_path: *const c_char,
    sample_method: *const c_char,
    scheduler: *const c_char,
    width: i32,
    height: i32,
    steps: i32,
    cfg_scale: f32,
    seed: i64,
}
type Generate = unsafe extern "C" fn(
    *mut c_void,
    *const NativeGenerationParams,
    Option<ProgressCallback>,
    Option<ProgressCallback>,
    *mut c_void,
    *mut c_char,
    usize,
) -> i32;
type Destroy = unsafe extern "C" fn(*mut c_void);
type ProgressCallback = unsafe extern "C" fn(i32, i32, *mut c_void);
#[cfg(target_os = "macos")]
type ProcessMemoryFootprint = unsafe extern "C" fn(*mut u64, *mut u64) -> i32;

struct LoadedModel {
    _library: Library,
    context: *mut c_void,
    generate: Generate,
    destroy: Destroy,
    model_path: PathBuf,
    backend: Backend,
    offload_to_cpu: bool,
    #[cfg(target_os = "macos")]
    process_memory_footprint: ProcessMemoryFootprint,
}

impl Drop for LoadedModel {
    fn drop(&mut self) {
        unsafe { (self.destroy)(self.context) };
    }
}

struct ProgressSink {
    output: Arc<Mutex<io::Stdout>>,
    request_id: u64,
    job_id: String,
}

struct GenerationInput {
    request_id: u64,
    job_id: String,
    model_path: String,
    output_path: String,
    prompt: String,
    width: u32,
    height: u32,
    steps: u32,
    seed: i64,
    offload_to_cpu: bool,
    sampling: SamplingOptions,
    preview_path: Option<String>,
}

fn write_sink_event(user_data: *mut c_void, event: impl FnOnce(String) -> WorkerEventKind) {
    if user_data.is_null() {
        return;
    }
    let sink = unsafe { &*(user_data.cast::<ProgressSink>()) };
    let Ok(mut output) = sink.output.lock() else {
        return;
    };
    let event = WorkerEvent {
        protocol_version: PROTOCOL_VERSION.to_owned(),
        request_id: sink.request_id,
        event: event(sink.job_id.clone()),
    };
    let _ = write_frame(&mut *output, &event);
}

unsafe extern "C" fn write_progress(step: i32, steps: i32, user_data: *mut c_void) {
    if step < 0 || steps <= 0 {
        return;
    }
    write_sink_event(user_data, |job_id| WorkerEventKind::Progress {
        job_id,
        step: step as u32,
        total_steps: steps as u32,
    });
}

unsafe extern "C" fn write_preview(step: i32, steps: i32, user_data: *mut c_void) {
    if step < 0 || steps <= 0 {
        return;
    }
    write_sink_event(user_data, |job_id| WorkerEventKind::Preview {
        job_id,
        step: step as u32,
        total_steps: steps as u32,
    });
}

fn optional_c_string(value: Option<&str>) -> Result<Option<CString>, String> {
    value
        .map(|value| CString::new(value).map_err(|error| error.to_string()))
        .transpose()
}

fn c_string_pointer(value: &Option<CString>) -> *const c_char {
    value
        .as_ref()
        .map_or(std::ptr::null(), |value| value.as_ptr())
}

fn load_model(
    model_path: &str,
    backend: Backend,
    offload_to_cpu: bool,
) -> Result<LoadedModel, String> {
    let bridge_path =
        std::env::var_os("DMS_SD_BRIDGE").ok_or("native inference bridge is not configured")?;
    let library = unsafe { Library::new(bridge_path) }.map_err(|error| error.to_string())?;
    let create: Create =
        *unsafe { library.get(b"dms_sd_create\0") }.map_err(|error| error.to_string())?;
    let generate: Generate =
        *unsafe { library.get(b"dms_sd_generate_ex\0") }.map_err(|error| error.to_string())?;
    let destroy: Destroy =
        *unsafe { library.get(b"dms_sd_destroy\0") }.map_err(|error| error.to_string())?;
    #[cfg(target_os = "macos")]
    let process_memory_footprint: ProcessMemoryFootprint =
        *unsafe { library.get(b"dms_sd_process_memory_footprint\0") }
            .map_err(|error| error.to_string())?;

    let model_path = CString::new(model_path).map_err(|error| error.to_string())?;
    let backend_name = CString::new(backend.as_str()).map_err(|error| error.to_string())?;
    let mut error = vec![0 as c_char; 2048];
    let context = unsafe {
        create(
            model_path.as_ptr(),
            backend_name.as_ptr(),
            i32::from(offload_to_cpu),
            0,
            error.as_mut_ptr(),
            error.len(),
        )
    };
    if context.is_null() {
        return Err(error_text(&error));
    }

    Ok(LoadedModel {
        _library: library,
        context,
        generate,
        destroy,
        model_path: PathBuf::from(model_path.to_string_lossy().into_owned()),
        backend,
        offload_to_cpu,
        #[cfg(target_os = "macos")]
        process_memory_footprint,
    })
}

fn error_text(buffer: &[c_char]) -> String {
    unsafe { CStr::from_ptr(buffer.as_ptr()) }
        .to_string_lossy()
        .into_owned()
}

fn emit(
    output: &Arc<Mutex<io::Stdout>>,
    request_id: u64,
    event: WorkerEventKind,
) -> Result<(), String> {
    let mut output = output
        .lock()
        .map_err(|_| "worker output lock was poisoned".to_owned())?;
    write_frame(
        &mut *output,
        &WorkerEvent {
            protocol_version: PROTOCOL_VERSION.to_owned(),
            request_id,
            event,
        },
    )
    .map_err(|error| error.to_string())
}

fn handle_generate(
    generation: GenerationInput,
    backend: Backend,
    loaded: &mut Option<LoadedModel>,
    output: &Arc<Mutex<io::Stdout>>,
) -> Result<(), String> {
    let requested_model_path = PathBuf::from(&generation.model_path);
    if loaded.as_ref().is_some_and(|model| {
        model.model_path != requested_model_path
            || model.backend != backend
            || model.offload_to_cpu != generation.offload_to_cpu
    }) {
        *loaded = None;
    }
    if loaded.is_none() {
        *loaded = Some(
            load_model(&generation.model_path, backend, generation.offload_to_cpu).map_err(
                |error| {
                    if error.starts_with("out_of_memory:") {
                        error
                    } else {
                        format!("model_load_failed:{error}")
                    }
                },
            )?,
        );
    }
    let model = loaded.as_mut().expect("model is loaded");
    let prompt = CString::new(generation.prompt).map_err(|error| error.to_string())?;
    let output_path_c =
        CString::new(generation.output_path.as_str()).map_err(|error| error.to_string())?;
    let negative_prompt = optional_c_string(generation.sampling.negative_prompt.as_deref())?;
    let preview_path = optional_c_string(generation.preview_path.as_deref())?;
    let sample_method = optional_c_string(
        generation
            .sampling
            .sampler
            .map(|sampler| sampler.runtime_name()),
    )?;
    let scheduler = optional_c_string(
        generation
            .sampling
            .scheduler
            .map(|scheduler| scheduler.runtime_name()),
    )?;
    let params = NativeGenerationParams {
        prompt: prompt.as_ptr(),
        negative_prompt: c_string_pointer(&negative_prompt),
        output_path: output_path_c.as_ptr(),
        preview_path: c_string_pointer(&preview_path),
        sample_method: c_string_pointer(&sample_method),
        scheduler: c_string_pointer(&scheduler),
        width: i32::try_from(generation.width).map_err(|error| error.to_string())?,
        height: i32::try_from(generation.height).map_err(|error| error.to_string())?,
        steps: i32::try_from(generation.steps).map_err(|error| error.to_string())?,
        cfg_scale: generation.sampling.cfg_scale.unwrap_or(-1.0),
        seed: generation.seed,
    };
    let mut error = vec![0 as c_char; 2048];
    let progress_sink = ProgressSink {
        output: Arc::clone(output),
        request_id: generation.request_id,
        job_id: generation.job_id,
    };
    let status = unsafe {
        (model.generate)(
            model.context,
            &params,
            Some(write_progress),
            preview_path
                .as_ref()
                .map(|_| write_preview as ProgressCallback),
            (&progress_sink as *const ProgressSink).cast_mut().cast(),
            error.as_mut_ptr(),
            error.len(),
        )
    };
    #[cfg(target_os = "macos")]
    log_process_memory_footprint(model);
    if status != 0 {
        let message = error_text(&error);
        return Err(if status == 2 {
            format!("out_of_memory:{message}")
        } else {
            format!("generation failed: {message}")
        });
    }
    emit(
        output,
        generation.request_id,
        WorkerEventKind::Completed {
            job_id: progress_sink.job_id,
            output_path: generation.output_path,
        },
    )
}

#[cfg(target_os = "macos")]
fn log_process_memory_footprint(model: &LoadedModel) {
    let mut current_bytes = 0;
    let mut lifetime_peak_bytes = 0;
    let status =
        unsafe { (model.process_memory_footprint)(&mut current_bytes, &mut lifetime_peak_bytes) };
    if status == 0 {
        eprintln!(
            "DMS010_PROCESS_MEMORY current_phys_footprint_bytes={current_bytes} lifetime_max_phys_footprint_bytes={lifetime_peak_bytes}"
        );
    } else {
        eprintln!(
            "DMS010_PROCESS_MEMORY unavailable error_code={}",
            std::io::Error::last_os_error()
                .raw_os_error()
                .unwrap_or_default()
        );
    }
}

fn run() -> Result<(), String> {
    let backend_name = std::env::args()
        .skip_while(|argument| argument != "--backend")
        .nth(1)
        .ok_or("--backend is required")?;
    let backend = Backend::parse(&backend_name).map_err(|error| error.to_string())?;
    let platform_backend = Backend::for_current_platform().map_err(|error| error.to_string())?;
    if backend != platform_backend {
        return Err(format!(
            "backend '{}' is not supported on {}",
            backend.as_str(),
            std::env::consts::OS
        ));
    }

    let output = Arc::new(Mutex::new(io::stdout()));
    emit(
        &output,
        0,
        WorkerEventKind::Ready {
            backend: backend.as_str().to_owned(),
        },
    )?;
    let stdin = io::stdin();
    let mut input = BufReader::new(stdin.lock());
    let mut loaded = None;
    loop {
        let request: WorkerRequest =
            read_frame(&mut input).map_err(|error| format!("invalid worker request: {error}"))?;
        if request.protocol_version != PROTOCOL_VERSION {
            return Err(format!(
                "unsupported worker protocol version '{}'",
                request.protocol_version
            ));
        }
        match request.command {
            WorkerCommand::Generate {
                job_id,
                model_path,
                output_path,
                prompt,
                width,
                height,
                steps,
                seed,
                offload_to_cpu,
                sampling,
                preview_path,
            } => {
                if width == 0
                    || height == 0
                    || steps == 0
                    || sampling
                        .cfg_scale
                        .is_some_and(|cfg| !cfg.is_finite() || cfg < 0.0)
                {
                    emit(
                        &output,
                        request.request_id,
                        WorkerEventKind::Failed {
                            job_id,
                            code: "invalid_request".to_owned(),
                            message: "dimensions and steps must be greater than zero and guidance must be a finite non-negative value".to_owned(),
                        },
                    )?;
                    continue;
                }
                let generation = GenerationInput {
                    request_id: request.request_id,
                    job_id: job_id.clone(),
                    model_path,
                    output_path,
                    prompt,
                    width,
                    height,
                    steps,
                    seed,
                    offload_to_cpu,
                    sampling,
                    preview_path,
                };
                if let Err(message) = handle_generate(generation, backend, &mut loaded, &output) {
                    let (code, message) = failure_code(&message);
                    let _ = emit(
                        &output,
                        request.request_id,
                        WorkerEventKind::Failed {
                            job_id,
                            code: code.to_owned(),
                            message: message.to_owned(),
                        },
                    );
                    loaded = None;
                }
            }
            WorkerCommand::Shutdown => {
                emit(&output, request.request_id, WorkerEventKind::Stopped)?;
                return Ok(());
            }
        }
    }
}

/// Splits a `code:` prefix from a generation error; unprefixed errors are
/// generic inference failures.
fn failure_code(message: &str) -> (&'static str, &str) {
    for code in ["out_of_memory", "model_load_failed"] {
        if let Some(detail) = message
            .strip_prefix(code)
            .and_then(|rest| rest.strip_prefix(':'))
        {
            return (code, detail);
        }
    }
    ("inference_failed", message)
}

fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::failure_code;

    #[test]
    fn classifies_prefixed_failures_and_defaults_to_inference_failed() {
        assert_eq!(
            failure_code("out_of_memory:alloc failed"),
            ("out_of_memory", "alloc failed")
        );
        assert_eq!(
            failure_code("model_load_failed:new_sd_ctx failed"),
            ("model_load_failed", "new_sd_ctx failed")
        );
        assert_eq!(
            failure_code("model_load_failedish"),
            ("inference_failed", "model_load_failedish")
        );
        assert_eq!(
            failure_code("generate_image failed"),
            ("inference_failed", "generate_image failed")
        );
    }
}
