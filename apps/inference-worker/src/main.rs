use dmstudio_resolver::{detect_lora_safetensors_header, LoraDetectionOutcome};
use dmstudio_worker::backend::Backend;
use dmstudio_worker::protocol::{
    read_frame, validate_loras, validate_model_files, write_frame, ComponentSlot, ModelComponent,
    SamplingOptions, WorkerCommand, WorkerEvent, WorkerEventKind, WorkerLora, WorkerRequest,
    LORA_CAPABILITY, PROTOCOL_VERSION,
};
use dmstudio_worker::supervisor::{file_sha256, FlashAttentionMode, FLASH_ATTENTION_ENV};
use libloading::Library;
use std::ffi::{c_char, c_void, CStr, CString};
use std::io::{self, BufReader, Read};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// Mirrors `dms_sd_model_file` in `native/src/sd_cpp_bridge.h`.
#[repr(C)]
struct NativeModelFile {
    slot: *const c_char,
    path: *const c_char,
}
#[repr(C)]
struct NativeLora {
    path: *const c_char,
    weight: f32,
}
/// The bridge's slot for a full checkpoint.
const CHECKPOINT_SLOT: &str = "model";
type Create = unsafe extern "C" fn(
    *const NativeModelFile,
    usize,
    *const c_char,
    i32,
    i32,
    *const c_char,
    *mut c_char,
    usize,
) -> *mut c_void;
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
type GenerateWithLoras = unsafe extern "C" fn(
    *mut c_void,
    *const NativeGenerationParams,
    *const NativeLora,
    usize,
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
    generate_with_loras: Option<GenerateWithLoras>,
    destroy: Destroy,
    files: ModelFiles,
    backend: Backend,
    offload_to_cpu: bool,
    loras: Vec<WorkerLora>,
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

/// The files a resident model was loaded from: one checkpoint, or
/// role-specific components sorted by slot.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ModelFiles {
    model_path: Option<PathBuf>,
    components: Vec<(ComponentSlot, PathBuf)>,
}

impl ModelFiles {
    fn new(model_path: &str, components: &[ModelComponent]) -> Result<Self, String> {
        validate_model_files(model_path, components).map_err(str::to_owned)?;
        let mut components = components
            .iter()
            .map(|component| (component.slot, PathBuf::from(&component.path)))
            .collect::<Vec<_>>();
        components.sort();
        Ok(Self {
            model_path: (!model_path.is_empty()).then(|| PathBuf::from(model_path)),
            components,
        })
    }

    /// Names the first file that is not present, by role.
    fn missing(&self) -> Option<String> {
        if let Some(path) = &self.model_path {
            return (!path.is_file())
                .then(|| format!("the model file is missing: {}", path.display()));
        }
        self.components
            .iter()
            .find(|(_, path)| !path.is_file())
            .map(|(slot, path)| format!("the {} file is missing: {}", slot.label(), path.display()))
    }

    /// `(slot, path)` pairs for the bridge, which maps slot names to runtime
    /// inputs.
    fn native_strings(&self) -> Result<NativeModelStrings, String> {
        let text = |value: &str| CString::new(value).map_err(|error| error.to_string());
        let pairs = match &self.model_path {
            Some(path) => vec![(CHECKPOINT_SLOT, path)],
            None => self
                .components
                .iter()
                .map(|(slot, path)| (slot.runtime_name(), path))
                .collect(),
        };
        pairs
            .into_iter()
            .map(|(slot, path)| Ok((text(slot)?, text(&path.to_string_lossy())?)))
            .collect::<Result<Vec<_>, String>>()
            .map(NativeModelStrings)
    }
}

/// Owns the C strings `NativeModelFile` entries point into.
struct NativeModelStrings(Vec<(CString, CString)>);

impl NativeModelStrings {
    fn files(&self) -> Vec<NativeModelFile> {
        self.0
            .iter()
            .map(|(slot, path)| NativeModelFile {
                slot: slot.as_ptr(),
                path: path.as_ptr(),
            })
            .collect()
    }
}

struct GenerationInput {
    request_id: u64,
    job_id: String,
    files: ModelFiles,
    output_path: String,
    prompt: String,
    width: u32,
    height: u32,
    steps: u32,
    seed: i64,
    offload_to_cpu: bool,
    sampling: SamplingOptions,
    preview_path: Option<String>,
    loras: Vec<WorkerLora>,
}

fn verify_lora_file(lora: &WorkerLora) -> Result<(), String> {
    let path = std::path::Path::new(&lora.path);
    let actual = file_sha256(path)
        .map_err(|error| format!("lora_failed:cannot verify {}: {error}", lora.path))?;
    if !actual.eq_ignore_ascii_case(&lora.sha256) {
        return Err(format!(
            "lora_failed:the selected LoRA has changed: {}",
            lora.path
        ));
    }
    let mut file = std::fs::File::open(path)
        .map_err(|error| format!("lora_failed:cannot read {}: {error}", lora.path))?;
    let mut header = Vec::new();
    file.by_ref()
        .take(8)
        .read_to_end(&mut header)
        .map_err(|error| format!("lora_failed:cannot read {}: {error}", lora.path))?;
    let length = header
        .get(..8)
        .and_then(|prefix| <[u8; 8]>::try_from(prefix).ok())
        .map(u64::from_le_bytes)
        .filter(|length| *length <= 16 * 1024 * 1024)
        .ok_or_else(|| format!("lora_failed:invalid SafeTensors header in {}", lora.path))?;
    file.take(length)
        .read_to_end(&mut header)
        .map_err(|error| format!("lora_failed:cannot read {}: {error}", lora.path))?;
    if !matches!(
        detect_lora_safetensors_header("adapter.safetensors", &header),
        LoraDetectionOutcome::Detected(_)
    ) {
        return Err(format!(
            "lora_failed:{} is not a recognized SafeTensors LoRA adapter",
            lora.path
        ));
    }
    Ok(())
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
    files: &ModelFiles,
    backend: Backend,
    offload_to_cpu: bool,
    flash_attention: FlashAttentionMode,
    loras: &[WorkerLora],
) -> Result<LoadedModel, String> {
    let bridge_path =
        std::env::var_os("DMS_SD_BRIDGE").ok_or("native inference bridge is not configured")?;
    let library = unsafe { Library::new(bridge_path) }.map_err(|error| error.to_string())?;
    let create_symbol: &[u8] = if loras.is_empty() {
        b"dms_sd_create_with_flash_attention\0"
    } else {
        b"dms_sd_create_with_loras\0"
    };
    let create: Create = *unsafe { library.get(create_symbol) }
        .map_err(|error| {
            format!("bridge_incompatible:native inference bridge is outdated or missing required flash-attention or LoRA support; rebuild it with `make native`: {error}")
        })?;
    let generate: Generate =
        *unsafe { library.get(b"dms_sd_generate_ex\0") }.map_err(|error| error.to_string())?;
    let destroy: Destroy =
        *unsafe { library.get(b"dms_sd_destroy\0") }.map_err(|error| error.to_string())?;
    let generate_with_loras: Option<GenerateWithLoras> = if loras.is_empty() {
        None
    } else {
        Some(
            *unsafe { library.get(b"dms_sd_generate_with_loras\0") }.map_err(|error| {
                format!("bridge_incompatible:native inference bridge lacks required LoRA support; rebuild it with `make native`: {error}")
            })?,
        )
    };
    #[cfg(target_os = "macos")]
    let process_memory_footprint: ProcessMemoryFootprint =
        *unsafe { library.get(b"dms_sd_process_memory_footprint\0") }
            .map_err(|error| error.to_string())?;

    let model_strings = files.native_strings()?;
    let model_files = model_strings.files();
    let backend_name = CString::new(backend.as_str()).map_err(|error| error.to_string())?;
    let attention_mode = match flash_attention {
        FlashAttentionMode::On => c"on",
        FlashAttentionMode::Off => c"off",
    };
    let mut error = vec![0 as c_char; 2048];
    let context = unsafe {
        create(
            model_files.as_ptr(),
            model_files.len(),
            backend_name.as_ptr(),
            i32::from(offload_to_cpu),
            0,
            attention_mode.as_ptr(),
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
        generate_with_loras,
        destroy,
        files: files.clone(),
        backend,
        offload_to_cpu,
        loras: loras.to_vec(),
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
    flash_attention: FlashAttentionMode,
    loaded: &mut Option<LoadedModel>,
    output: &Arc<Mutex<io::Stdout>>,
) -> Result<(), String> {
    for lora in &generation.loras {
        verify_lora_file(lora)?;
    }
    if loaded.as_ref().is_some_and(|model| {
        model.files != generation.files
            || model.backend != backend
            || model.offload_to_cpu != generation.offload_to_cpu
            || model.loras != generation.loras
    }) {
        *loaded = None;
    }
    if loaded.is_none() {
        if let Some(missing) = generation.files.missing() {
            return Err(format!("model_load_failed:{missing}"));
        }
        *loaded = Some(
            load_model(
                &generation.files,
                backend,
                generation.offload_to_cpu,
                flash_attention,
                &generation.loras,
            )
            .map_err(|error| {
                if error.starts_with("out_of_memory:") || error.starts_with("bridge_incompatible:")
                {
                    error
                } else {
                    format!("model_load_failed:{error}")
                }
            })?,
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
    let lora_paths = generation
        .loras
        .iter()
        .map(|lora| CString::new(lora.path.as_str()).map_err(|error| error.to_string()))
        .collect::<Result<Vec<_>, _>>()?;
    let native_loras = generation
        .loras
        .iter()
        .zip(&lora_paths)
        .map(|(lora, path)| NativeLora {
            path: path.as_ptr(),
            weight: lora.weight,
        })
        .collect::<Vec<_>>();
    let preview_callback = preview_path
        .as_ref()
        .map(|_| write_preview as ProgressCallback);
    let status = unsafe {
        if let Some(generate_with_loras) = model.generate_with_loras {
            generate_with_loras(
                model.context,
                &params,
                native_loras.as_ptr(),
                native_loras.len(),
                Some(write_progress),
                preview_callback,
                (&progress_sink as *const ProgressSink).cast_mut().cast(),
                error.as_mut_ptr(),
                error.len(),
            )
        } else {
            (model.generate)(
                model.context,
                &params,
                Some(write_progress),
                preview_callback,
                (&progress_sink as *const ProgressSink).cast_mut().cast(),
                error.as_mut_ptr(),
                error.len(),
            )
        }
    };
    #[cfg(target_os = "macos")]
    log_process_memory_footprint(model);
    if status != 0 {
        let message = error_text(&error);
        return Err(if status == 2 {
            format!("out_of_memory:{message}")
        } else if !generation.loras.is_empty() {
            format!("lora_failed:{message}")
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
    let flash_attention =
        FlashAttentionMode::from_env_value(std::env::var_os(FLASH_ATTENTION_ENV).as_deref())
            .map_err(str::to_owned)?;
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
            capabilities: vec![LORA_CAPABILITY.to_owned()],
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
        let (command, loras) = match request.command {
            WorkerCommand::GenerateWithLoras { generation, loras } => {
                if !matches!(generation.as_ref(), WorkerCommand::Generate { .. }) {
                    return Err("LoRA command must contain one generation request".to_owned());
                }
                if let Err(message) = validate_loras(&loras) {
                    let WorkerCommand::Generate { job_id, .. } = generation.as_ref() else {
                        unreachable!("the nested command was checked");
                    };
                    emit(
                        &output,
                        request.request_id,
                        WorkerEventKind::Failed {
                            job_id: job_id.clone(),
                            code: "invalid_request".to_owned(),
                            message: message.to_owned(),
                        },
                    )?;
                    continue;
                }
                (*generation, loras)
            }
            command => (command, Vec::new()),
        };
        match command {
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
                components,
            } => {
                let files = match ModelFiles::new(&model_path, &components) {
                    Ok(files) => files,
                    Err(message) => {
                        emit(
                            &output,
                            request.request_id,
                            WorkerEventKind::Failed {
                                job_id,
                                code: "invalid_request".to_owned(),
                                message,
                            },
                        )?;
                        continue;
                    }
                };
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
                    files,
                    output_path,
                    prompt,
                    width,
                    height,
                    steps,
                    seed,
                    offload_to_cpu,
                    sampling,
                    preview_path,
                    loras,
                };
                if let Err(message) =
                    handle_generate(generation, backend, flash_attention, &mut loaded, &output)
                {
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
            WorkerCommand::GenerateWithLoras { .. } => {
                return Err("nested LoRA commands are unsupported".to_owned());
            }
        }
    }
}

/// Splits a `code:` prefix from a generation error; unprefixed errors are
/// generic inference failures.
fn failure_code(message: &str) -> (&'static str, &str) {
    for code in [
        "out_of_memory",
        "model_load_failed",
        "bridge_incompatible",
        "lora_failed",
    ] {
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
    use super::{failure_code, verify_lora_file, ModelFiles};
    use dmstudio_worker::protocol::{ComponentSlot, ModelComponent, WorkerLora};
    use dmstudio_worker::supervisor::file_sha256;
    use std::ffi::CStr;

    fn component(slot: ComponentSlot, path: &str) -> ModelComponent {
        ModelComponent {
            slot,
            path: path.to_owned(),
        }
    }

    #[test]
    fn verifies_adapter_content_and_identity_before_loading() {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../tmp/dms020-worker-verification");
        std::fs::create_dir_all(&root).unwrap();
        let path = root.join(format!("adapter-{}.safetensors", std::process::id()));
        let json = br#"{
          "lora_unet_a.lora_down.weight":{"dtype":"F16","shape":[8,768],"data_offsets":[0,0]},
          "lora_unet_a.lora_up.weight":{"dtype":"F16","shape":[320,8],"data_offsets":[0,0]}
        }"#;
        let mut bytes = (json.len() as u64).to_le_bytes().to_vec();
        bytes.extend_from_slice(json);
        std::fs::write(&path, &bytes).unwrap();
        let mut adapter = WorkerLora {
            path: path.to_str().unwrap().to_owned(),
            sha256: file_sha256(&path).unwrap(),
            weight: 1.0,
        };
        assert!(verify_lora_file(&adapter).is_ok());
        std::fs::write(&path, vec![b'x'; bytes.len()]).unwrap();
        assert!(verify_lora_file(&adapter).unwrap_err().contains("changed"));
        adapter.sha256 = file_sha256(&path).unwrap();
        assert!(verify_lora_file(&adapter)
            .unwrap_err()
            .contains("SafeTensors"));
        std::fs::remove_file(&path).unwrap();
        assert!(verify_lora_file(&adapter).is_err());
    }

    fn native_pairs(files: &ModelFiles) -> Vec<(String, String)> {
        let strings = files.native_strings().unwrap();
        strings
            .files()
            .iter()
            .map(|file| {
                let text = |pointer| {
                    unsafe { CStr::from_ptr(pointer) }
                        .to_str()
                        .unwrap()
                        .to_owned()
                };
                (text(file.slot), text(file.path))
            })
            .collect()
    }

    #[test]
    fn sends_each_file_with_its_bridge_slot_name() {
        let files = ModelFiles::new(
            "",
            &[
                component(ComponentSlot::Vae, "/m/ae.safetensors"),
                component(ComponentSlot::T5xxl, "/m/t5.safetensors"),
                component(ComponentSlot::DiffusionModel, "/m/flux.gguf"),
                component(ComponentSlot::ClipL, "/m/clip_l.safetensors"),
            ],
        )
        .unwrap();
        let pairs = native_pairs(&files);
        let expected = [
            ("diffusion_model", "/m/flux.gguf"),
            ("clip_l", "/m/clip_l.safetensors"),
            ("t5xxl", "/m/t5.safetensors"),
            ("vae", "/m/ae.safetensors"),
        ]
        .map(|(slot, path)| (slot.to_owned(), path.to_owned()));
        assert_eq!(pairs, expected);

        let checkpoint = ModelFiles::new("/m/sd15.safetensors", &[]).unwrap();
        assert_eq!(
            native_pairs(&checkpoint),
            [("model".to_owned(), "/m/sd15.safetensors".to_owned())]
        );
    }

    #[test]
    fn resident_models_match_only_the_same_component_set_in_any_order() {
        let forward = ModelFiles::new(
            "",
            &[
                component(ComponentSlot::DiffusionModel, "/m/flux.gguf"),
                component(ComponentSlot::Vae, "/m/ae.safetensors"),
            ],
        )
        .unwrap();
        let reversed = ModelFiles::new(
            "",
            &[
                component(ComponentSlot::Vae, "/m/ae.safetensors"),
                component(ComponentSlot::DiffusionModel, "/m/flux.gguf"),
            ],
        )
        .unwrap();
        let other_vae = ModelFiles::new(
            "",
            &[
                component(ComponentSlot::DiffusionModel, "/m/flux.gguf"),
                component(ComponentSlot::Vae, "/m/other.safetensors"),
            ],
        )
        .unwrap();
        assert_eq!(forward, reversed);
        assert_ne!(forward, other_vae);
        assert!(
            ModelFiles::new("/m/a.safetensors", &[component(ComponentSlot::Vae, "/v")]).is_err()
        );
    }

    #[test]
    fn names_the_missing_component_by_role() {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../tmp/dms040-worker-tests");
        std::fs::create_dir_all(&root).unwrap();
        let present = root.join("present.gguf");
        std::fs::write(&present, b"x").unwrap();
        let files = ModelFiles::new(
            "",
            &[
                component(ComponentSlot::DiffusionModel, present.to_str().unwrap()),
                component(
                    ComponentSlot::T5xxl,
                    root.join("absent-t5.safetensors").to_str().unwrap(),
                ),
            ],
        )
        .unwrap();
        let missing = files.missing().unwrap();
        assert!(
            missing.starts_with("the T5-XXL text encoder file is missing"),
            "{missing}"
        );
        let complete = ModelFiles::new(
            "",
            &[component(
                ComponentSlot::DiffusionModel,
                present.to_str().unwrap(),
            )],
        )
        .unwrap();
        assert_eq!(complete.missing(), None);
    }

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
            failure_code("bridge_incompatible:rebuild the bridge"),
            ("bridge_incompatible", "rebuild the bridge")
        );
        assert_eq!(
            failure_code("generate_image failed"),
            ("inference_failed", "generate_image failed")
        );
    }
}
