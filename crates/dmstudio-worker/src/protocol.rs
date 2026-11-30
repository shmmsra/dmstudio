use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::io::{self, Read, Write};

pub const PROTOCOL_VERSION: &str = "1.0";
pub const MAX_FRAME_BYTES: usize = 1024 * 1024;
pub const LORA_CAPABILITY: &str = "lora_v1";
pub const IMAGE_TO_IMAGE_CAPABILITY: &str = "image_to_image_v1";
pub const REFERENCE_IMAGE_CAPABILITY: &str = "reference_image_v1";
pub const IMAGE_TO_IMAGE_LORA_CAPABILITY: &str = "image_to_image_lora_v1";
pub const IMAGE_TO_IMAGE_LARGE_SOURCE_CAPABILITY: &str = "image_to_image_large_source_v1";
pub const INPAINTING_CAPABILITY: &str = "inpainting_v1";
pub const INPAINTING_LORA_CAPABILITY: &str = "inpainting_lora_v1";
pub const INPAINTING_REGION_CAPABILITY: &str = "inpainting_region_v1";
pub const INPAINTING_FILL_CAPABILITY: &str = "inpainting_fill_v1";
pub const EXTENDED_COMPONENTS_CAPABILITY: &str = "extended_components_v1";
pub const SAMPLING_SCHEDULE_CAPABILITY: &str = "sampling_schedule_v1";
pub const MAX_CUSTOM_SIGMAS: usize = 10_001;
/// The worker reports resident models and accepts `unload_model` and
/// `set_resident_limit`.
pub const RESIDENCY_CAPABILITY: &str = "residency_v1";
/// The largest resident-model limit a worker accepts.
pub const MAX_RESIDENT_LIMIT: u32 = 3;
/// Models a unified-memory worker keeps loaded when the user sets no limit.
pub const DEFAULT_RESIDENT_LIMIT: u32 = 2;
pub const MAX_INPAINT_FEATHER: u32 = 64;
pub const LEGACY_MAX_SOURCE_IMAGE_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_SOURCE_IMAGE_BYTES: usize = 64 * 1024 * 1024;
pub const MAX_SOURCE_IMAGE_PIXELS: u64 = 16 * 1024 * 1024;
pub const MAX_LORAS: usize = 8;

/// Sampling methods the worker accepts; names match the pinned runtime.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sampler {
    Euler,
    EulerA,
    Heun,
    Dpmpp2m,
}

impl Sampler {
    pub fn runtime_name(self) -> &'static str {
        match self {
            Self::Euler => "euler",
            Self::EulerA => "euler_a",
            Self::Heun => "heun",
            Self::Dpmpp2m => "dpm++2m",
        }
    }
}

/// Noise schedules the worker accepts; names match the pinned runtime.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scheduler {
    Discrete,
    Karras,
    Exponential,
    SgmUniform,
    Flux,
}

impl Scheduler {
    pub fn runtime_name(self) -> &'static str {
        match self {
            Self::Discrete => "discrete",
            Self::Karras => "karras",
            Self::Exponential => "exponential",
            Self::SgmUniform => "sgm_uniform",
            Self::Flux => "flux",
        }
    }
}

/// Optional sampling overrides. Absent values use the runtime's defaults,
/// which keeps older v1 requests valid.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SamplingOptions {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub negative_prompt: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cfg_scale: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sampler: Option<Sampler>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scheduler: Option<Scheduler>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flow_shift: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sigmas: Option<Vec<f32>>,
}

impl SamplingOptions {
    pub fn is_default(&self) -> bool {
        self == &Self::default()
    }

    pub fn has_custom_schedule(&self) -> bool {
        self.flow_shift.is_some() || self.sigmas.is_some()
    }
}

/// Runtime slots a separately distributed model file is loaded into (DMS-040).
/// A new slot is a variant here plus a row in the native bridge's slot table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ComponentSlot {
    DiffusionModel,
    ClipL,
    T5xxl,
    Vae,
    Llm,
    LlmVision,
    Tokenizer,
}

impl ComponentSlot {
    /// The slot name on the wire and in the native bridge's slot table.
    pub fn runtime_name(self) -> &'static str {
        match self {
            Self::DiffusionModel => "diffusion_model",
            Self::ClipL => "clip_l",
            Self::T5xxl => "t5xxl",
            Self::Vae => "vae",
            Self::Llm => "llm",
            Self::LlmVision => "llm_vision",
            Self::Tokenizer => "tokenizer",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::DiffusionModel => "diffusion model",
            Self::ClipL => "CLIP-L text encoder",
            Self::T5xxl => "T5-XXL text encoder",
            Self::Vae => "VAE",
            Self::Llm => "LLM text encoder",
            Self::LlmVision => "LLM vision encoder",
            Self::Tokenizer => "tokenizer",
        }
    }

    pub fn is_extended(self) -> bool {
        matches!(self, Self::Llm | Self::LlmVision | Self::Tokenizer)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelComponent {
    pub slot: ComponentSlot,
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkerLora {
    pub path: String,
    pub sha256: String,
    pub weight: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkerImageInput {
    pub path: String,
    pub sha256: String,
    pub strength: f32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkerReferenceImage {
    pub path: String,
    pub sha256: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FeatherPlacement {
    Inside,
    AcrossBoundary,
}

/// What the painted area starts from before denoising.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MaskedContent {
    /// The source pixels, so the result tends to keep the original shape.
    #[default]
    Original,
    /// Colors spread from the unpainted surroundings, for removing objects.
    Surroundings,
}

impl MaskedContent {
    pub fn is_original(&self) -> bool {
        *self == Self::Original
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkerMaskInput {
    pub path: String,
    pub sha256: String,
    pub feather: u32,
    pub placement: FeatherPlacement,
    /// Present for "around mask" jobs: only this area of the full-resolution
    /// source is generated, at the command's width and height, and pasted back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub region: Option<crate::inpaint::InpaintRegion>,
    /// Omitted for original content so workers without the fill capability
    /// keep accepting ordinary masks.
    #[serde(default, skip_serializing_if = "MaskedContent::is_original")]
    pub content: MaskedContent,
}

pub fn validate_mask(mask: &WorkerMaskInput) -> Result<(), &'static str> {
    if mask.sha256.len() != 64 || !mask.sha256.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("the mask requires a valid SHA-256 checksum");
    }
    if mask.path.is_empty() || mask.path.contains('\0') {
        return Err("the mask path is invalid");
    }
    let expected_name = format!("{}.png", mask.sha256);
    if !std::path::Path::new(&mask.path)
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.eq_ignore_ascii_case(&expected_name))
    {
        return Err("the mask must use its content-addressed PNG name");
    }
    if mask.feather > MAX_INPAINT_FEATHER {
        return Err("mask feather must be between 0 and 64 output pixels");
    }
    if mask.region.is_some_and(|region| !region.is_within_source()) {
        return Err("the inpainting area must lie inside the source image");
    }
    Ok(())
}

fn validate_source_identity(path: &str, sha256: &str) -> Result<(), &'static str> {
    if sha256.len() != 64 || !sha256.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("the source image requires a valid SHA-256 checksum");
    }
    if path.is_empty() || path.contains('\0') {
        return Err("the source image path is invalid");
    }
    let expected_name = format!("{sha256}.png");
    if !std::path::Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.eq_ignore_ascii_case(&expected_name))
    {
        return Err("the source image must use its content-addressed PNG name");
    }
    Ok(())
}

pub fn validate_reference_image(image: &WorkerReferenceImage) -> Result<(), &'static str> {
    validate_source_identity(&image.path, &image.sha256)
}

pub fn validate_image_to_image(image: &WorkerImageInput) -> Result<(), &'static str> {
    validate_source_identity(&image.path, &image.sha256)?;
    if !image.strength.is_finite() || !(0.05..=1.0).contains(&image.strength) {
        return Err("source image strength must be from 0.05 to 1.0");
    }
    Ok(())
}

pub fn validate_loras(loras: &[WorkerLora]) -> Result<(), &'static str> {
    if loras.is_empty() || loras.len() > MAX_LORAS {
        return Err("select between one and eight LoRA adapters");
    }
    let mut hashes = std::collections::BTreeSet::new();
    let mut paths = std::collections::BTreeSet::new();
    for lora in loras {
        if lora.sha256.len() != 64 || !lora.sha256.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err("each LoRA requires a valid SHA-256 checksum");
        }
        let path = std::path::Path::new(&lora.path);
        let safe_extension = path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extension.eq_ignore_ascii_case("safetensors"));
        let managed_name = path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.eq_ignore_ascii_case(&lora.sha256));
        if lora.path.is_empty() || lora.path.contains('\0') || !(safe_extension || managed_name) {
            return Err("LoRA adapters require SafeTensors files or content-addressed paths");
        }
        if !hashes.insert(lora.sha256.to_ascii_lowercase()) || !paths.insert(&lora.path) {
            return Err("each LoRA adapter may be selected only once");
        }
        if !lora.weight.is_finite() || !(-2.0..=2.0).contains(&lora.weight) {
            return Err("LoRA weights must be finite values from -2 to 2");
        }
    }
    Ok(())
}

/// A generation loads either one full checkpoint (`model_path`) or a set of
/// role-specific components that includes a diffusion model, never both.
pub fn validate_model_files(
    model_path: &str,
    components: &[ModelComponent],
) -> Result<(), &'static str> {
    if components.is_empty() {
        return if model_path.is_empty() {
            Err("a model path or model components are required")
        } else {
            Ok(())
        };
    }
    if !model_path.is_empty() {
        return Err("a request cannot set both a model path and model components");
    }
    if components.iter().any(|component| component.path.is_empty()) {
        return Err("model component paths must not be empty");
    }
    if components
        .iter()
        .any(|component| component.slot == ComponentSlot::Tokenizer && component.path.contains('='))
    {
        return Err("tokenizer must be a single file path, not a tokenizer assignment");
    }
    let mut slots = components
        .iter()
        .map(|component| component.slot)
        .collect::<Vec<_>>();
    slots.sort();
    slots.dedup();
    if slots.len() != components.len() {
        return Err("each model component slot may appear only once");
    }
    if !slots.contains(&ComponentSlot::DiffusionModel) {
        return Err("model components must include a diffusion model");
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
// One command per job crosses the pipe, so the variant size is irrelevant and
// boxing fields would only complicate every request literal.
#[allow(clippy::large_enum_variant)]
pub enum WorkerCommand {
    Generate {
        job_id: String,
        /// A full single-file checkpoint; empty (and omitted) when
        /// `components` is used.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        model_path: String,
        output_path: String,
        prompt: String,
        width: u32,
        height: u32,
        steps: u32,
        seed: i64,
        #[serde(default)]
        offload_to_cpu: bool,
        #[serde(default, flatten)]
        sampling: SamplingOptions,
        /// When present, the worker writes in-progress previews to this path
        /// and sends `preview` events.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        preview_path: Option<String>,
        /// Role-specific files for models split across several files.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        components: Vec<ModelComponent>,
    },
    /// A separate command prevents an older worker from ignoring adapter fields.
    GenerateWithLoras {
        generation: Box<WorkerCommand>,
        loras: Vec<WorkerLora>,
    },
    /// A separate command prevents an older worker from silently ignoring the
    /// source image and strength.
    GenerateWithImage {
        generation: Box<WorkerCommand>,
        image: WorkerImageInput,
    },
    GenerateWithReference {
        generation: Box<WorkerCommand>,
        image: WorkerReferenceImage,
    },
    /// Both inputs need their own command and capability to prevent old
    /// workers from silently dropping one of them.
    GenerateWithImageAndLoras {
        generation: Box<WorkerCommand>,
        image: WorkerImageInput,
        loras: Vec<WorkerLora>,
    },
    /// Masked generation is a separate capability; old workers must fail
    /// rather than silently treating it as ordinary image-to-image.
    GenerateWithMask {
        generation: Box<WorkerCommand>,
        image: WorkerImageInput,
        mask: WorkerMaskInput,
    },
    GenerateWithMaskAndLoras {
        generation: Box<WorkerCommand>,
        image: WorkerImageInput,
        mask: WorkerMaskInput,
        loras: Vec<WorkerLora>,
    },
    /// Drops one resident model; answered with `resident`.
    UnloadModel {
        model: ResidentModel,
    },
    /// Changes how many models may stay loaded; answered with `resident`.
    SetResidentLimit {
        max_models: u32,
    },
    Shutdown,
}

/// A model context the worker keeps loaded between jobs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResidentModel {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub model_path: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub components: Vec<ModelComponent>,
    #[serde(default)]
    pub offload_to_cpu: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkerRequest {
    pub protocol_version: String,
    pub request_id: u64,
    pub command: WorkerCommand,
}

/// Work before the first sampling step that the UI can name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GenerationStage {
    /// The desktop is reading the model file to confirm its checksum.
    CheckingModel,
    /// The worker is creating a model context; never sent when one is reused.
    LoadingModel,
    /// Inputs are being prepared or encoded before sampling.
    Preparing,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WorkerEventKind {
    Ready {
        backend: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        capabilities: Vec<String>,
    },
    Stage {
        job_id: String,
        stage: GenerationStage,
    },
    Progress {
        job_id: String,
        step: u32,
        total_steps: u32,
    },
    /// A new preview image was written to the request's `preview_path`.
    Preview {
        job_id: String,
        step: u32,
        total_steps: u32,
    },
    Completed {
        job_id: String,
        output_path: String,
    },
    Failed {
        job_id: String,
        code: String,
        message: String,
    },
    /// The models now loaded, most recently used first. Sent before a job's
    /// `completed` event and in reply to residency commands.
    Resident {
        models: Vec<ResidentModel>,
    },
    Stopped,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkerEvent {
    pub protocol_version: String,
    pub request_id: u64,
    pub event: WorkerEventKind,
}

pub fn write_frame<W, T>(writer: &mut W, value: &T) -> io::Result<()>
where
    W: Write,
    T: Serialize,
{
    let payload = serde_json::to_vec(value)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    if payload.len() > MAX_FRAME_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "worker protocol frame exceeds the 1 MiB limit",
        ));
    }
    let length = u32::try_from(payload.len()).map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "worker protocol frame length cannot be represented",
        )
    })?;
    writer.write_all(&length.to_le_bytes())?;
    writer.write_all(&payload)?;
    writer.flush()
}

pub fn read_frame<R, T>(reader: &mut R) -> io::Result<T>
where
    R: Read,
    T: DeserializeOwned,
{
    let mut length_bytes = [0; 4];
    reader.read_exact(&mut length_bytes)?;
    let length = u32::from_le_bytes(length_bytes) as usize;
    if length > MAX_FRAME_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "worker protocol frame exceeds the 1 MiB limit",
        ));
    }

    let mut payload = vec![0; length];
    reader.read_exact(&mut payload)?;
    serde_json::from_slice(&payload)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}
