use dmstudio_resolver::{detect_lora_safetensors_header, LoraDetectionOutcome};
use dmstudio_worker::backend::Backend;
use dmstudio_worker::fill::fill_from_surroundings;
use dmstudio_worker::inpaint::{InpaintRegion, PaintedBounds};
use dmstudio_worker::protocol::{
    read_frame, validate_image_to_image, validate_loras, validate_mask, validate_model_files,
    validate_reference_image, write_frame, ComponentSlot, FeatherPlacement, GenerationStage,
    MaskedContent, ModelComponent, ResidentModel, SamplingOptions, WorkerCommand, WorkerEvent,
    WorkerEventKind, WorkerImageInput, WorkerLora, WorkerMaskInput, WorkerReferenceImage,
    WorkerRequest, DEFAULT_RESIDENT_LIMIT, EXTENDED_COMPONENTS_CAPABILITY,
    IMAGE_TO_IMAGE_CAPABILITY, IMAGE_TO_IMAGE_LARGE_SOURCE_CAPABILITY,
    IMAGE_TO_IMAGE_LORA_CAPABILITY, INPAINTING_CAPABILITY, INPAINTING_FILL_CAPABILITY,
    INPAINTING_LORA_CAPABILITY, INPAINTING_REGION_CAPABILITY, LORA_CAPABILITY, MAX_INPAINT_FEATHER,
    MAX_RESIDENT_LIMIT, MAX_SOURCE_IMAGE_BYTES, MAX_SOURCE_IMAGE_PIXELS, PROTOCOL_VERSION,
    REFERENCE_IMAGE_CAPABILITY, RESIDENCY_CAPABILITY, SAMPLING_SCHEDULE_CAPABILITY,
};
use dmstudio_worker::supervisor::{
    bytes_sha256, file_sha256, FlashAttentionMode, FLASH_ATTENTION_ENV,
};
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
    init_image_data: *const u8,
    init_image_width: i32,
    init_image_height: i32,
    strength: f32,
    sigmas: *const f32,
    sigmas_count: i32,
    flow_shift: f32,
}
/// Mirrors `dms_sd_mask_params` in `native/src/sd_cpp_bridge.h`.
#[repr(C)]
struct NativeMaskParams {
    mask_data: *const u8,
    blend_alpha: *const u8,
    width: i32,
    height: i32,
}
#[repr(C)]
struct NativeReferenceImage {
    data: *const u8,
    width: i32,
    height: i32,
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
type GenerateWithReference = unsafe extern "C" fn(
    *mut c_void,
    *const NativeGenerationParams,
    *const NativeReferenceImage,
    Option<ProgressCallback>,
    Option<ProgressCallback>,
    *mut c_void,
    *mut c_char,
    usize,
) -> i32;
type GenerateWithMask = unsafe extern "C" fn(
    *mut c_void,
    *const NativeGenerationParams,
    *const NativeMaskParams,
    Option<ProgressCallback>,
    Option<ProgressCallback>,
    *mut c_void,
    *mut c_char,
    usize,
) -> i32;
type GenerateWithMaskAndLoras = unsafe extern "C" fn(
    *mut c_void,
    *const NativeGenerationParams,
    *const NativeMaskParams,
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
    library: Library,
    context: *mut c_void,
    generate: Generate,
    generate_with_loras: GenerateWithLoras,
    destroy: Destroy,
    identity: ContextIdentity,
    #[cfg(target_os = "macos")]
    process_memory_footprint: ProcessMemoryFootprint,
}

/// What a resident runtime context was created for. Every context is created
/// in runtime-LoRA mode and adapters are passed per generation, so one context
/// serves any adapter selection or weight, including none, without a rebuild.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ContextIdentity {
    files: ModelFiles,
    backend: Backend,
    offload_to_cpu: bool,
}

trait Resident {
    fn identity(&self) -> &ContextIdentity;
}

impl Resident for ContextIdentity {
    fn identity(&self) -> &ContextIdentity {
        self
    }
}

impl Resident for LoadedModel {
    fn identity(&self) -> &ContextIdentity {
        &self.identity
    }
}

/// Runtime contexts kept loaded between jobs, most recently used first.
/// Switching between resident models skips reloading weights.
struct Residency<T> {
    entries: Vec<T>,
}

impl<T> Default for Residency<T> {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
        }
    }
}

impl<T: Resident> Residency<T> {
    fn take(&mut self, requested: &ContextIdentity) -> Option<T> {
        let index = self
            .entries
            .iter()
            .position(|entry| entry.identity() == requested)?;
        Some(self.entries.remove(index))
    }

    /// Makes room for a new context: drops everything for CPU-offload jobs
    /// (memory is already short), otherwise the least recent.
    fn prepare_load(&mut self, requested: &ContextIdentity, capacity: usize) {
        if requested.offload_to_cpu {
            self.entries.clear();
            return;
        }
        self.entries.truncate(capacity.saturating_sub(1));
    }

    fn push_front(&mut self, entry: T) {
        self.entries.insert(0, entry);
    }

    fn trim(&mut self, keep_extras: bool) {
        if !keep_extras {
            self.entries.truncate(1);
        }
    }

    fn clear(&mut self) {
        self.entries.clear();
    }

    /// Drops the context created for `requested`; reports whether one existed.
    fn remove(&mut self, requested: &ContextIdentity) -> bool {
        self.take(requested).is_some()
    }

    fn limit_to(&mut self, capacity: usize) {
        self.entries.truncate(capacity);
    }

    fn resident_models(&self) -> Vec<ResidentModel> {
        self.entries
            .iter()
            .map(|entry| {
                let identity = entry.identity();
                identity.files.resident_model(identity.offload_to_cpu)
            })
            .collect()
    }
}

/// Discrete VRAM is invisible to the system-memory gate, so only unified
/// memory keeps more than one model resident. The user's limit (DMS-080) can
/// lower or raise the Metal default within the protocol maximum.
fn resident_capacity(backend: Backend, requested: Option<u32>) -> usize {
    match backend {
        Backend::Metal => requested
            .unwrap_or(DEFAULT_RESIDENT_LIMIT)
            .clamp(1, MAX_RESIDENT_LIMIT) as usize,
        Backend::Cuda => 1,
    }
}

const MIN_FREE_FOR_EXTRA_CONTEXTS: u64 = 6 * 1024 * 1024 * 1024;

fn keeps_extra_contexts(available_bytes: u64, total_bytes: u64) -> bool {
    available_bytes >= (total_bytes / 4).max(MIN_FREE_FOR_EXTRA_CONTEXTS)
}

fn system_memory_allows_extra_contexts() -> bool {
    let mut system = sysinfo::System::new();
    system.refresh_memory();
    let (available, total) = (system.available_memory(), system.total_memory());
    let keep = keeps_extra_contexts(available, total);
    eprintln!(
        "DMS080_RESIDENCY available_bytes={available} total_bytes={total} keep_extra_contexts={keep}"
    );
    keep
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

    fn resident_model(&self, offload_to_cpu: bool) -> ResidentModel {
        ResidentModel {
            model_path: self
                .model_path
                .as_ref()
                .map(|path| path.to_string_lossy().into_owned())
                .unwrap_or_default(),
            components: self
                .components
                .iter()
                .map(|(slot, path)| ModelComponent {
                    slot: *slot,
                    path: path.to_string_lossy().into_owned(),
                })
                .collect(),
            offload_to_cpu,
        }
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
    image: Option<WorkerImageInput>,
    mask: Option<WorkerMaskInput>,
    reference: Option<WorkerReferenceImage>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SourceImage {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

#[derive(Debug, PartialEq, Eq)]
struct MaskImage {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

struct PreparedMaskedInput {
    source: SourceImage,
    mask: MaskImage,
    alpha: Vec<u8>,
}

fn decode_source_image(source: &WorkerImageInput) -> Result<SourceImage, String> {
    decode_png_image(source, false)
}

fn decode_png_image(source: &WorkerImageInput, mask: bool) -> Result<SourceImage, String> {
    let path = std::path::Path::new(&source.path);
    let changed =
        || "source_image_changed:the source image is missing, changed, or invalid".to_owned();
    let metadata = std::fs::metadata(path).map_err(|_| changed())?;
    if !metadata.is_file() || metadata.len() > MAX_SOURCE_IMAGE_BYTES as u64 {
        return Err(changed());
    }
    let file = std::fs::File::open(path).map_err(|_| changed())?;
    let mut encoded = Vec::new();
    file.take((MAX_SOURCE_IMAGE_BYTES + 1) as u64)
        .read_to_end(&mut encoded)
        .map_err(|_| changed())?;
    if encoded.len() > MAX_SOURCE_IMAGE_BYTES
        || !bytes_sha256(&encoded).eq_ignore_ascii_case(&source.sha256)
    {
        return Err(changed());
    }
    let mut decoder = png::Decoder::new(std::io::Cursor::new(encoded));
    decoder.set_transformations(png::Transformations::EXPAND);
    let mut reader = decoder.read_info().map_err(|_| changed())?;
    let (width, height) = (reader.info().width, reader.info().height);
    let pixel_count = u64::from(width)
        .checked_mul(u64::from(height))
        .filter(|count| *count > 0 && *count <= MAX_SOURCE_IMAGE_PIXELS)
        .ok_or_else(changed)?;
    let pixel_count = usize::try_from(pixel_count).map_err(|_| changed())?;
    let rgb_bytes = pixel_count.checked_mul(3).ok_or_else(changed)?;
    let decoded_size = reader.output_buffer_size().ok_or_else(changed)?;
    if decoded_size > pixel_count.checked_mul(8).ok_or_else(changed)? {
        return Err(changed());
    }
    let mut decoded = vec![0; decoded_size];
    let frame = reader.next_frame(&mut decoded).map_err(|_| changed())?;
    if mask && frame.bit_depth != png::BitDepth::Eight {
        return Err(changed());
    }
    let bytes = &decoded[..frame.buffer_size()];
    let (channels, grayscale, alpha) = match frame.color_type {
        png::ColorType::Rgb => (3, false, false),
        png::ColorType::Rgba => (4, false, true),
        png::ColorType::Grayscale => (1, true, false),
        png::ColorType::GrayscaleAlpha => (2, true, true),
        _ => return Err(changed()),
    };
    let sample_bytes = match frame.bit_depth {
        png::BitDepth::Eight => 1,
        png::BitDepth::Sixteen => 2,
        _ => return Err(changed()),
    };
    let stride = channels * sample_bytes;
    if bytes.len() != pixel_count.checked_mul(stride).ok_or_else(changed)? {
        return Err(changed());
    }
    let pixels = if !grayscale && !alpha && sample_bytes == 1 {
        bytes.to_vec()
    } else {
        let mut pixels = Vec::with_capacity(rgb_bytes);
        for pixel in bytes.chunks_exact(stride) {
            if alpha
                && pixel[(channels - 1) * sample_bytes..]
                    .iter()
                    .any(|byte| *byte != 255)
            {
                return Err(changed());
            }
            if grayscale {
                pixels.extend_from_slice(&[pixel[0]; 3]);
            } else {
                pixels.extend_from_slice(&[pixel[0], pixel[sample_bytes], pixel[2 * sample_bytes]]);
            }
        }
        pixels
    };
    Ok(SourceImage {
        width: frame.width,
        height: frame.height,
        pixels,
    })
}

fn decode_mask(mask: &WorkerMaskInput) -> Result<MaskImage, String> {
    let invalid =
        || "mask_image_changed:the mask is missing, changed, empty, or invalid".to_owned();
    let image = decode_png_image(
        &WorkerImageInput {
            path: mask.path.clone(),
            sha256: mask.sha256.clone(),
            strength: 1.0,
        },
        true,
    )
    .map_err(|_| invalid())?;
    let mut pixels = Vec::with_capacity(image.pixels.len() / 3);
    for pixel in image.pixels.chunks_exact(3) {
        match pixel {
            [0, 0, 0] => pixels.push(0),
            [255, 255, 255] => pixels.push(255),
            _ => return Err(invalid()),
        }
    }
    if !pixels.contains(&255) {
        return Err(invalid());
    }
    Ok(MaskImage {
        width: image.width,
        height: image.height,
        pixels,
    })
}

fn box_blur_mask(pixels: &[u8], width: usize, height: usize, radius: usize) -> Vec<u8> {
    if radius == 0 {
        return pixels.to_vec();
    }
    let diameter = 2 * radius + 1;
    let mut horizontal = vec![0; pixels.len()];
    let mut output = vec![0; pixels.len()];
    for y in 0..height {
        let row = &pixels[y * width..(y + 1) * width];
        let mut sum = (0..diameter)
            .map(|offset| u32::from(row[offset.saturating_sub(radius).min(width - 1)]))
            .sum::<u32>();
        for x in 0..width {
            horizontal[y * width + x] = ((sum + (diameter / 2) as u32) / diameter as u32) as u8;
            sum -= u32::from(row[x.saturating_sub(radius)]);
            sum += u32::from(row[(x + radius + 1).min(width - 1)]);
        }
    }
    for x in 0..width {
        let mut sum = (0..diameter)
            .map(|offset| {
                u32::from(horizontal[offset.saturating_sub(radius).min(height - 1) * width + x])
            })
            .sum::<u32>();
        for y in 0..height {
            output[y * width + x] = ((sum + (diameter / 2) as u32) / diameter as u32) as u8;
            sum -= u32::from(horizontal[y.saturating_sub(radius) * width + x]);
            sum += u32::from(horizontal[(y + radius + 1).min(height - 1) * width + x]);
        }
    }
    output
}

fn prepare_masked_input(
    source: &SourceImage,
    mask: &MaskImage,
    width: u32,
    height: u32,
    feather: u32,
    placement: FeatherPlacement,
) -> Result<PreparedMaskedInput, String> {
    let invalid = || "mask_image_changed:the mask does not match the source or output".to_owned();
    let source_count = u64::from(source.width) * u64::from(source.height);
    let output_count = u64::from(width) * u64::from(height);
    if source.width == 0
        || source.height == 0
        || width == 0
        || height == 0
        || source_count > MAX_SOURCE_IMAGE_PIXELS
        || output_count > MAX_SOURCE_IMAGE_PIXELS
        || source.width != mask.width
        || source.height != mask.height
        || source.pixels.len() as u64 != source_count * 3
        || mask.pixels.len() as u64 != source_count
        || feather > MAX_INPAINT_FEATHER
    {
        return Err(invalid());
    }
    let (crop_width, crop_height) = if u64::from(source.width) * u64::from(height)
        > u64::from(source.height) * u64::from(width)
    {
        (
            (u64::from(source.height) * u64::from(width) / u64::from(height)).max(1) as u32,
            source.height,
        )
    } else {
        (
            source.width,
            (u64::from(source.width) * u64::from(height) / u64::from(width)).max(1) as u32,
        )
    };
    let x_offset = (source.width - crop_width) / 2;
    let y_offset = (source.height - crop_height) / 2;
    let mut source_pixels = Vec::with_capacity(output_count as usize * 3);
    let mut mask_pixels = Vec::with_capacity(output_count as usize);
    for y in 0..height {
        let sy = y_offset
            + ((u64::from(2 * y + 1) * u64::from(crop_height)) / u64::from(2 * height)) as u32;
        for x in 0..width {
            let sx = x_offset
                + ((u64::from(2 * x + 1) * u64::from(crop_width)) / u64::from(2 * width)) as u32;
            let index = (u64::from(sy) * u64::from(source.width) + u64::from(sx)) as usize;
            source_pixels.extend_from_slice(&source.pixels[index * 3..index * 3 + 3]);
            mask_pixels.push(mask.pixels[index]);
        }
    }
    if !mask_pixels.contains(&255) {
        return Err(
            "mask_region_outside_output:the painted area is empty after cropping or resizing"
                .to_owned(),
        );
    }
    let alpha = feather_alpha(&mask_pixels, width, height, feather, placement);
    if !alpha.iter().any(|value| *value != 0) {
        return Err(
            "mask_region_too_small:the painted area is too small for the selected feather"
                .to_owned(),
        );
    }
    Ok(PreparedMaskedInput {
        source: SourceImage {
            width,
            height,
            pixels: source_pixels,
        },
        mask: MaskImage {
            width,
            height,
            pixels: mask_pixels,
        },
        alpha,
    })
}

/// Resamples an RGB image with a separable tent filter whose support widens
/// when shrinking, so downscaling averages instead of skipping pixels.
fn resize_rgb(pixels: &[u8], width: u32, height: u32, to_width: u32, to_height: u32) -> Vec<u8> {
    fn weights(source: u32, target: u32) -> Vec<(usize, Vec<f32>)> {
        let scale = f64::from(source) / f64::from(target);
        let support = scale.max(1.0);
        (0..target)
            .map(|index| {
                let center = (f64::from(index) + 0.5) * scale - 0.5;
                let first = ((center - support).floor() + 1.0).max(0.0) as usize;
                let last = ((center + support).ceil() - 1.0).min(f64::from(source) - 1.0) as usize;
                let last = last.max(first);
                let mut taps = (first..=last)
                    .map(|tap| (1.0 - ((tap as f64 - center).abs() / support)).max(0.0) as f32)
                    .collect::<Vec<_>>();
                let total = taps.iter().sum::<f32>();
                if total > 0.0 {
                    taps.iter_mut().for_each(|tap| *tap /= total);
                } else {
                    taps = vec![0.0; taps.len()];
                    let nearest =
                        (center.round().clamp(first as f64, last as f64) as usize) - first;
                    taps[nearest] = 1.0;
                }
                (first, taps)
            })
            .collect()
    }
    if width == to_width && height == to_height {
        return pixels.to_vec();
    }
    let (width, height) = (width as usize, height as usize);
    let columns = weights(width as u32, to_width);
    let rows = weights(height as u32, to_height);
    let mut horizontal = vec![0f32; to_width as usize * height * 3];
    for y in 0..height {
        for (x, (first, taps)) in columns.iter().enumerate() {
            let mut sum = [0f32; 3];
            for (offset, weight) in taps.iter().enumerate() {
                let index = (y * width + first + offset) * 3;
                for channel in 0..3 {
                    sum[channel] += f32::from(pixels[index + channel]) * weight;
                }
            }
            horizontal[(y * to_width as usize + x) * 3..][..3].copy_from_slice(&sum);
        }
    }
    let mut output = vec![0u8; to_width as usize * to_height as usize * 3];
    for (y, (first, taps)) in rows.iter().enumerate() {
        for x in 0..to_width as usize {
            for channel in 0..3 {
                let value = taps
                    .iter()
                    .enumerate()
                    .map(|(offset, weight)| {
                        horizontal[((first + offset) * to_width as usize + x) * 3 + channel]
                            * weight
                    })
                    .sum::<f32>();
                output[(y * to_width as usize + x) * 3 + channel] =
                    value.round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    output
}

fn feather_alpha(
    mask: &[u8],
    width: u32,
    height: u32,
    feather: u32,
    placement: FeatherPlacement,
) -> Vec<u8> {
    let mut alpha = box_blur_mask(mask, width as usize, height as usize, feather as usize);
    if placement == FeatherPlacement::Inside {
        for (alpha, painted) in alpha.iter_mut().zip(mask) {
            if *painted == 0 {
                *alpha = 0;
            }
        }
    }
    alpha
}

/// What the worker needs after generation to paste the generated area back
/// into the full-resolution source.
struct RegionComposite {
    source: SourceImage,
    region: InpaintRegion,
    /// Blend weights for the area, at source resolution.
    alpha: Vec<u8>,
}

/// Crops the context area of an "around mask" job and scales it to the
/// generation size. The area must belong to this source and contain every
/// painted pixel, as computed by the app when it queued the job.
fn prepare_region_input(
    source: SourceImage,
    mask: &MaskImage,
    region: InpaintRegion,
    width: u32,
    height: u32,
    feather: u32,
    placement: FeatherPlacement,
) -> Result<(PreparedMaskedInput, RegionComposite), String> {
    let invalid =
        || "mask_image_changed:the mask or inpainting area does not match the source".to_owned();
    let source_count = u64::from(source.width) * u64::from(source.height);
    if width == 0
        || height == 0
        || u64::from(width) * u64::from(height) > MAX_SOURCE_IMAGE_PIXELS
        || source.width != mask.width
        || source.height != mask.height
        || source.pixels.len() as u64 != source_count * 3
        || mask.pixels.len() as u64 != source_count
        || region.source_width != source.width
        || region.source_height != source.height
        || !region.is_within_source()
        || feather > MAX_INPAINT_FEATHER
    {
        return Err(invalid());
    }
    let painted =
        PaintedBounds::of_mask(&mask.pixels, mask.width, mask.height).ok_or_else(invalid)?;
    if !region.contains(&painted) {
        return Err(invalid());
    }
    let (x0, y0) = (region.x as usize, region.y as usize);
    let (region_width, region_height) = (region.width as usize, region.height as usize);
    let mut area_pixels = Vec::with_capacity(region_width * region_height * 3);
    let mut area_mask = Vec::with_capacity(region_width * region_height);
    for y in y0..y0 + region_height {
        let row = y * source.width as usize;
        area_pixels
            .extend_from_slice(&source.pixels[(row + x0) * 3..(row + x0 + region_width) * 3]);
        area_mask.extend_from_slice(&mask.pixels[row + x0..row + x0 + region_width]);
    }
    let generated_pixels = resize_rgb(&area_pixels, region.width, region.height, width, height);
    // A generated pixel is painted when any source pixel it covers is, so thin
    // strokes survive downscaling.
    let mut generated_mask = vec![0u8; width as usize * height as usize];
    for y in 0..height as usize {
        let top = y * region_height / height as usize;
        let bottom = ((y + 1) * region_height)
            .div_ceil(height as usize)
            .max(top + 1);
        for x in 0..width as usize {
            let left = x * region_width / width as usize;
            let right = ((x + 1) * region_width)
                .div_ceil(width as usize)
                .max(left + 1);
            if (top..bottom.min(region_height)).any(|row| {
                area_mask[row * region_width + left..row * region_width + right.min(region_width)]
                    .contains(&255)
            }) {
                generated_mask[y * width as usize + x] = 255;
            }
        }
    }
    let scale = f64::from(width) / f64::from(region.width);
    let generated_feather = (f64::from(feather) * scale).round() as u32;
    let generated_alpha = feather_alpha(
        &generated_mask,
        width,
        height,
        generated_feather.min(MAX_INPAINT_FEATHER),
        placement,
    );
    let alpha = feather_alpha(&area_mask, region.width, region.height, feather, placement);
    if !alpha.iter().any(|value| *value != 0) || !generated_alpha.iter().any(|value| *value != 0) {
        return Err(
            "mask_region_too_small:the painted area is too small for the selected feather"
                .to_owned(),
        );
    }
    Ok((
        PreparedMaskedInput {
            source: SourceImage {
                width,
                height,
                pixels: generated_pixels,
            },
            mask: MaskImage {
                width,
                height,
                pixels: generated_mask,
            },
            alpha: generated_alpha,
        },
        RegionComposite {
            source,
            region,
            alpha,
        },
    ))
}

/// Starts the painted area from its surroundings instead of the source
/// pixels. Around-mask jobs fill the full-resolution area, which is also what
/// the result is blended into, and rescale it to the generation size.
fn fill_masked_content(
    prepared: &mut PreparedMaskedInput,
    region: Option<(&mut RegionComposite, &MaskImage)>,
) {
    let Some((composite, mask)) = region else {
        fill_from_surroundings(
            &mut prepared.source.pixels,
            &prepared.mask.pixels,
            prepared.source.width,
            prepared.source.height,
        );
        return;
    };
    let area = composite.region;
    let (x0, y0) = (area.x as usize, area.y as usize);
    let (area_width, area_height) = (area.width as usize, area.height as usize);
    let source_width = composite.source.width as usize;
    let mut pixels = Vec::with_capacity(area_width * area_height * 3);
    let mut area_mask = Vec::with_capacity(area_width * area_height);
    for y in y0..y0 + area_height {
        let row = y * source_width;
        pixels.extend_from_slice(
            &composite.source.pixels[(row + x0) * 3..(row + x0 + area_width) * 3],
        );
        area_mask.extend_from_slice(&mask.pixels[row + x0..row + x0 + area_width]);
    }
    if !fill_from_surroundings(&mut pixels, &area_mask, area.width, area.height) {
        return;
    }
    for y in 0..area_height {
        let row = (y0 + y) * source_width;
        composite.source.pixels[(row + x0) * 3..(row + x0 + area_width) * 3]
            .copy_from_slice(&pixels[y * area_width * 3..(y + 1) * area_width * 3]);
    }
    prepared.source.pixels = resize_rgb(
        &pixels,
        area.width,
        area.height,
        prepared.source.width,
        prepared.source.height,
    );
}

fn read_ppm(path: &str) -> Result<SourceImage, String> {
    let bytes =
        std::fs::read(path).map_err(|error| format!("cannot read the generated image: {error}"))?;
    let invalid = || "the generated image is not a valid PPM".to_owned();
    let mut fields = Vec::new();
    let mut offset = 0;
    while fields.len() < 4 {
        while bytes.get(offset).is_some_and(u8::is_ascii_whitespace) {
            offset += 1;
        }
        let start = offset;
        while bytes
            .get(offset)
            .is_some_and(|byte| !byte.is_ascii_whitespace())
        {
            offset += 1;
        }
        if start == offset {
            return Err(invalid());
        }
        fields.push(std::str::from_utf8(&bytes[start..offset]).map_err(|_| invalid())?);
    }
    let parse = |field: &str| field.parse::<u32>().map_err(|_| invalid());
    let (width, height) = (parse(fields[1])?, parse(fields[2])?);
    if fields[0] != "P6" || parse(fields[3])? != 255 || width == 0 || height == 0 {
        return Err(invalid());
    }
    let pixels = bytes.get(offset + 1..).ok_or_else(invalid)?;
    if pixels.len() as u64 != u64::from(width) * u64::from(height) * 3 {
        return Err(invalid());
    }
    Ok(SourceImage {
        width,
        height,
        pixels: pixels.to_vec(),
    })
}

/// Scales the generated area back to its source size and blends it into the
/// full-resolution source; pixels with zero weight stay bit-identical.
fn composite_region(composite: RegionComposite, generated: &SourceImage) -> SourceImage {
    let RegionComposite {
        mut source,
        region,
        alpha,
    } = composite;
    let area = resize_rgb(
        &generated.pixels,
        generated.width,
        generated.height,
        region.width,
        region.height,
    );
    let (region_width, source_width) = (region.width as usize, source.width as usize);
    for y in 0..region.height as usize {
        for x in 0..region_width {
            let weight = u32::from(alpha[y * region_width + x]);
            if weight == 0 {
                continue;
            }
            let target = ((region.y as usize + y) * source_width + region.x as usize + x) * 3;
            let generated = (y * region_width + x) * 3;
            for channel in 0..3 {
                let original = u32::from(source.pixels[target + channel]);
                let replacement = u32::from(area[generated + channel]);
                source.pixels[target + channel] =
                    ((original * (255 - weight) + replacement * weight + 127) / 255) as u8;
            }
        }
    }
    source
}

fn write_ppm_atomically(path: &str, image: &SourceImage) -> Result<(), String> {
    let temporary = format!("{path}.region.tmp");
    let mut bytes = format!("P6\n{} {}\n255\n", image.width, image.height).into_bytes();
    bytes.extend_from_slice(&image.pixels);
    std::fs::write(&temporary, bytes)
        .and_then(|()| std::fs::rename(&temporary, path))
        .map_err(|error| {
            let _ = std::fs::remove_file(&temporary);
            format!("cannot save the full-resolution image: {error}")
        })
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

fn require_sampling_progress(library: &Library) -> Result<(), String> {
    let capability = unsafe { library.get::<unsafe extern "C" fn() -> i32>(b"dms_sd_sampling_progress_v1\0") }
        .map_err(|error| {
            format!("bridge_incompatible:native inference bridge lacks sampling-specific progress; rebuild it with `make native`: {error}")
        })?;
    if unsafe { capability() } != 1 {
        return Err(
            "bridge_incompatible:native inference bridge has an unsupported sampling-progress capability; rebuild it with `make native`"
                .to_owned(),
        );
    }
    Ok(())
}

fn require_sampling_schedule(library: &Library) -> Result<(), String> {
    let capability = unsafe {
        library.get::<unsafe extern "C" fn() -> i32>(b"dms_sd_sampling_schedule_v1\0")
    }
    .map_err(|error| {
        format!("bridge_incompatible:native inference bridge lacks custom sampling schedules; rebuild it with `make native`: {error}")
    })?;
    if unsafe { capability() } != 1 {
        return Err("bridge_incompatible:native inference bridge has an unsupported custom sampling schedule capability; rebuild it with `make native`".to_owned());
    }
    Ok(())
}

fn image_lora_generator(library: &Library) -> Result<GenerateWithLoras, String> {
    unsafe { library.get::<GenerateWithLoras>(b"dms_sd_generate_with_image_and_loras\0") }
        .map(|symbol| *symbol)
        .map_err(|error| {
            format!("bridge_incompatible:native inference bridge lacks image-to-image with LoRA support; rebuild it with `make native`: {error}")
        })
}

fn mask_generator(library: &Library) -> Result<GenerateWithMask, String> {
    unsafe { library.get::<GenerateWithMask>(b"dms_sd_generate_with_mask_v1\0") }
        .map(|symbol| *symbol)
        .map_err(|error| {
            format!("bridge_incompatible:native inference bridge lacks inpainting support; rebuild it with `make native`: {error}")
        })
}

fn mask_lora_generator(library: &Library) -> Result<GenerateWithMaskAndLoras, String> {
    unsafe { library.get::<GenerateWithMaskAndLoras>(b"dms_sd_generate_with_mask_and_loras_v1\0") }
        .map(|symbol| *symbol)
        .map_err(|error| {
            format!("bridge_incompatible:native inference bridge lacks inpainting with LoRA support; rebuild it with `make native`: {error}")
        })
}

fn load_model(
    identity: ContextIdentity,
    flash_attention: FlashAttentionMode,
    require_custom_schedule: bool,
) -> Result<LoadedModel, String> {
    let bridge_path =
        std::env::var_os("DMS_SD_BRIDGE").ok_or("native inference bridge is not configured")?;
    let library = unsafe { Library::new(bridge_path) }.map_err(|error| error.to_string())?;
    require_sampling_progress(&library)?;
    if require_custom_schedule {
        require_sampling_schedule(&library)?;
    }
    if identity
        .files
        .components
        .iter()
        .any(|(slot, _)| slot.is_extended())
    {
        let capability = unsafe {
            library.get::<unsafe extern "C" fn() -> i32>(b"dms_sd_extended_components_v1\0")
        }
        .map_err(|error| {
            format!("bridge_incompatible:native inference bridge lacks extended model component support; rebuild it with `make native`: {error}")
        })?;
        if unsafe { capability() } != 1 {
            return Err("bridge_incompatible:native inference bridge has an unsupported extended model component capability; rebuild it with `make native`".to_owned());
        }
    }
    let create: Create = *unsafe { library.get(b"dms_sd_create_with_loras\0") }
        .map_err(|error| {
            format!("bridge_incompatible:native inference bridge is outdated or missing required flash-attention or LoRA support; rebuild it with `make native`: {error}")
        })?;
    let generate: Generate =
        *unsafe { library.get(b"dms_sd_generate_ex\0") }.map_err(|error| error.to_string())?;
    let destroy: Destroy =
        *unsafe { library.get(b"dms_sd_destroy\0") }.map_err(|error| error.to_string())?;
    let generate_with_loras: GenerateWithLoras =
        *unsafe { library.get(b"dms_sd_generate_with_loras\0") }.map_err(|error| {
            format!("bridge_incompatible:native inference bridge lacks required LoRA support; rebuild it with `make native`: {error}")
        })?;
    #[cfg(target_os = "macos")]
    let process_memory_footprint: ProcessMemoryFootprint =
        *unsafe { library.get(b"dms_sd_process_memory_footprint\0") }
            .map_err(|error| error.to_string())?;

    let model_strings = identity.files.native_strings()?;
    let model_files = model_strings.files();
    let backend_name =
        CString::new(identity.backend.as_str()).map_err(|error| error.to_string())?;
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
            i32::from(identity.offload_to_cpu),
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
        library,
        context,
        generate,
        generate_with_loras,
        destroy,
        identity,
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
    capacity: usize,
    flash_attention: FlashAttentionMode,
    resident: &mut Residency<LoadedModel>,
    output: &Arc<Mutex<io::Stdout>>,
) -> Result<(), String> {
    for lora in &generation.loras {
        verify_lora_file(lora)?;
    }
    let mut source_image = generation
        .image
        .as_ref()
        .map(decode_source_image)
        .transpose()?;
    let reference_image = generation
        .reference
        .as_ref()
        .map(|reference| {
            decode_source_image(&WorkerImageInput {
                path: reference.path.clone(),
                sha256: reference.sha256.clone(),
                strength: 1.0,
            })
        })
        .transpose()?;
    let mut prepared_mask = None;
    let mut region_composite = None;
    if let Some(mask) = &generation.mask {
        let source = source_image
            .as_ref()
            .ok_or("mask_image_changed:inpainting requires a source image")?;
        let decoded = decode_mask(mask)?;
        let mut prepared = if let Some(region) = mask.region {
            let source = source_image
                .take()
                .ok_or("mask_image_changed:inpainting requires a source image")?;
            let (prepared, composite) = prepare_region_input(
                source,
                &decoded,
                region,
                generation.width,
                generation.height,
                mask.feather,
                mask.placement,
            )?;
            region_composite = Some(composite);
            prepared
        } else {
            prepare_masked_input(
                source,
                &decoded,
                generation.width,
                generation.height,
                mask.feather,
                mask.placement,
            )?
        };
        if mask.content == MaskedContent::Surroundings {
            fill_masked_content(
                &mut prepared,
                region_composite
                    .as_mut()
                    .map(|composite| (composite, &decoded)),
            );
        }
        source_image = Some(prepared.source);
        prepared_mask = Some((prepared.mask, prepared.alpha));
    }
    let requested = ContextIdentity {
        files: generation.files.clone(),
        backend,
        offload_to_cpu: generation.offload_to_cpu,
    };
    let model = match resident.take(&requested) {
        Some(model) => {
            eprintln!("DMS080_RESIDENCY context_reused=true");
            model
        }
        None => {
            eprintln!("DMS080_RESIDENCY context_reused=false");
            if let Some(missing) = generation.files.missing() {
                return Err(format!("model_load_failed:{missing}"));
            }
            emit(
                output,
                generation.request_id,
                WorkerEventKind::Stage {
                    job_id: generation.job_id.clone(),
                    stage: GenerationStage::LoadingModel,
                },
            )?;
            resident.prepare_load(&requested, capacity);
            if !resident.entries.is_empty() && !system_memory_allows_extra_contexts() {
                resident.clear();
            }
            let mut result = load_model(
                requested.clone(),
                flash_attention,
                generation.sampling.has_custom_schedule(),
            );
            if result
                .as_ref()
                .is_err_and(|error| error.starts_with("out_of_memory:"))
                && !resident.entries.is_empty()
            {
                eprintln!(
                    "DMS080_RESIDENCY evicting resident contexts after a load ran out of memory"
                );
                resident.clear();
                result = load_model(
                    requested,
                    flash_attention,
                    generation.sampling.has_custom_schedule(),
                );
            }
            result.map_err(|error| {
                if error.starts_with("out_of_memory:") || error.starts_with("bridge_incompatible:")
                {
                    error
                } else {
                    format!("model_load_failed:{error}")
                }
            })?
        }
    };
    resident.push_front(model);
    if resident.entries.len() > 1 {
        resident.trim(system_memory_allows_extra_contexts());
    }
    eprintln!(
        "DMS080_RESIDENCY resident_contexts={}",
        resident.entries.len()
    );
    emit(
        output,
        generation.request_id,
        WorkerEventKind::Stage {
            job_id: generation.job_id.clone(),
            stage: GenerationStage::Preparing,
        },
    )?;
    let model = &mut resident.entries[0];
    if generation.sampling.has_custom_schedule() {
        require_sampling_schedule(&model.library)?;
    }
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
    let sigmas = generation.sampling.sigmas.as_deref().unwrap_or_default();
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
        init_image_data: source_image
            .as_ref()
            .map_or(std::ptr::null(), |image| image.pixels.as_ptr()),
        init_image_width: source_image.as_ref().map_or(0, |image| image.width as i32),
        init_image_height: source_image.as_ref().map_or(0, |image| image.height as i32),
        strength: generation
            .image
            .as_ref()
            .map_or(-1.0, |image| image.strength),
        sigmas: if sigmas.is_empty() {
            std::ptr::null()
        } else {
            sigmas.as_ptr()
        },
        sigmas_count: i32::try_from(sigmas.len()).map_err(|error| error.to_string())?,
        flow_shift: generation.sampling.flow_shift.unwrap_or(-1.0),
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
    let lora_generator = if generation.loras.is_empty() {
        None
    } else if generation.image.is_some() && generation.mask.is_none() {
        Some(image_lora_generator(&model.library)?)
    } else {
        Some(model.generate_with_loras)
    };
    let native_mask = prepared_mask
        .as_ref()
        .map(|(mask, alpha)| NativeMaskParams {
            mask_data: mask.pixels.as_ptr(),
            blend_alpha: alpha.as_ptr(),
            width: mask.width as i32,
            height: mask.height as i32,
        });
    let mask_lora_generator = if native_mask.is_some() && !native_loras.is_empty() {
        Some(mask_lora_generator(&model.library)?)
    } else {
        None
    };
    let mask_generator = if native_mask.is_some() && native_loras.is_empty() {
        Some(mask_generator(&model.library)?)
    } else {
        None
    };
    let reference_generator = if reference_image.is_some() {
        Some(
            *unsafe { model.library.get::<GenerateWithReference>(b"dms_sd_generate_with_reference_v1\0") }
                .map_err(|error| format!("bridge_incompatible:native inference bridge lacks reference-image support; rebuild it with `make native`: {error}"))?,
        )
    } else {
        None
    };
    let status = unsafe {
        if let (Some(generate_with_reference), Some(reference)) =
            (reference_generator, reference_image.as_ref())
        {
            let reference = NativeReferenceImage {
                data: reference.pixels.as_ptr(),
                width: reference.width as i32,
                height: reference.height as i32,
            };
            generate_with_reference(
                model.context,
                &params,
                &reference,
                Some(write_progress),
                preview_callback,
                (&progress_sink as *const ProgressSink).cast_mut().cast(),
                error.as_mut_ptr(),
                error.len(),
            )
        } else if let (Some(generate_with_mask_and_loras), Some(mask)) =
            (mask_lora_generator, native_mask.as_ref())
        {
            generate_with_mask_and_loras(
                model.context,
                &params,
                mask,
                native_loras.as_ptr(),
                native_loras.len(),
                Some(write_progress),
                preview_callback,
                (&progress_sink as *const ProgressSink).cast_mut().cast(),
                error.as_mut_ptr(),
                error.len(),
            )
        } else if let (Some(generate_with_mask), Some(mask)) =
            (mask_generator, native_mask.as_ref())
        {
            generate_with_mask(
                model.context,
                &params,
                mask,
                Some(write_progress),
                preview_callback,
                (&progress_sink as *const ProgressSink).cast_mut().cast(),
                error.as_mut_ptr(),
                error.len(),
            )
        } else if let Some(generate_with_loras) = lora_generator {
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
    if let Some(composite) = region_composite {
        let generated = read_ppm(&generation.output_path)
            .map_err(|error| format!("generation failed: {error}"))?;
        if (generated.width, generated.height) != (generation.width, generation.height) {
            return Err("generation failed: the generated image has an unexpected size".to_owned());
        }
        write_ppm_atomically(
            &generation.output_path,
            &composite_region(composite, &generated),
        )
        .map_err(|error| format!("generation failed: {error}"))?;
    }
    emit(
        output,
        generation.request_id,
        WorkerEventKind::Resident {
            models: resident.resident_models(),
        },
    )?;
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
    let mut resident_limit = std::env::args()
        .skip_while(|argument| argument != "--max-resident")
        .nth(1)
        .map(|value| parse_resident_limit(&value))
        .transpose()?;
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
            capabilities: vec![
                EXTENDED_COMPONENTS_CAPABILITY.to_owned(),
                SAMPLING_SCHEDULE_CAPABILITY.to_owned(),
                LORA_CAPABILITY.to_owned(),
                IMAGE_TO_IMAGE_CAPABILITY.to_owned(),
                REFERENCE_IMAGE_CAPABILITY.to_owned(),
                IMAGE_TO_IMAGE_LORA_CAPABILITY.to_owned(),
                IMAGE_TO_IMAGE_LARGE_SOURCE_CAPABILITY.to_owned(),
                INPAINTING_CAPABILITY.to_owned(),
                INPAINTING_LORA_CAPABILITY.to_owned(),
                INPAINTING_REGION_CAPABILITY.to_owned(),
                INPAINTING_FILL_CAPABILITY.to_owned(),
                RESIDENCY_CAPABILITY.to_owned(),
            ],
        },
    )?;
    let stdin = io::stdin();
    let mut input = BufReader::new(stdin.lock());
    let mut resident = Residency::default();
    loop {
        let request: WorkerRequest =
            read_frame(&mut input).map_err(|error| format!("invalid worker request: {error}"))?;
        if request.protocol_version != PROTOCOL_VERSION {
            return Err(format!(
                "unsupported worker protocol version '{}'",
                request.protocol_version
            ));
        }
        let (command, loras, image, mask, reference) = match request.command {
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
                (*generation, loras, None, None, None)
            }
            WorkerCommand::GenerateWithReference { generation, image } => {
                let WorkerCommand::Generate { job_id, .. } = generation.as_ref() else {
                    return Err("reference command must contain one generation request".to_owned());
                };
                if let Err(message) = validate_reference_image(&image) {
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
                (*generation, Vec::new(), None, None, Some(image))
            }
            WorkerCommand::GenerateWithImage { generation, image } => {
                let WorkerCommand::Generate { job_id, .. } = generation.as_ref() else {
                    return Err("image command must contain one generation request".to_owned());
                };
                if let Err(message) = validate_image_to_image(&image) {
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
                (*generation, Vec::new(), Some(image), None, None)
            }
            WorkerCommand::GenerateWithImageAndLoras {
                generation,
                image,
                loras,
            } => {
                let WorkerCommand::Generate { job_id, .. } = generation.as_ref() else {
                    return Err(
                        "image and LoRA command must contain one generation request".to_owned()
                    );
                };
                if let Err(message) =
                    validate_image_to_image(&image).and_then(|()| validate_loras(&loras))
                {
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
                (*generation, loras, Some(image), None, None)
            }
            WorkerCommand::GenerateWithMask {
                generation,
                image,
                mask,
            } => {
                let WorkerCommand::Generate { job_id, .. } = generation.as_ref() else {
                    return Err("mask command must contain one generation request".to_owned());
                };
                if let Err(message) =
                    validate_image_to_image(&image).and_then(|()| validate_mask(&mask))
                {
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
                (*generation, Vec::new(), Some(image), Some(mask), None)
            }
            WorkerCommand::GenerateWithMaskAndLoras {
                generation,
                image,
                mask,
                loras,
            } => {
                let WorkerCommand::Generate { job_id, .. } = generation.as_ref() else {
                    return Err(
                        "mask and LoRA command must contain one generation request".to_owned()
                    );
                };
                if let Err(message) = validate_image_to_image(&image)
                    .and_then(|()| validate_mask(&mask))
                    .and_then(|()| validate_loras(&loras))
                {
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
                (*generation, loras, Some(image), Some(mask), None)
            }
            command => (command, Vec::new(), None, None, None),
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
                    image,
                    mask,
                    reference,
                };
                if let Err(message) = handle_generate(
                    generation,
                    backend,
                    resident_capacity(backend, resident_limit),
                    flash_attention,
                    &mut resident,
                    &output,
                ) {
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
                    resident.clear();
                }
            }
            WorkerCommand::UnloadModel { model } => {
                if let Ok(files) = ModelFiles::new(&model.model_path, &model.components) {
                    resident.remove(&ContextIdentity {
                        files,
                        backend,
                        offload_to_cpu: model.offload_to_cpu,
                    });
                }
                emit(
                    &output,
                    request.request_id,
                    WorkerEventKind::Resident {
                        models: resident.resident_models(),
                    },
                )?;
            }
            WorkerCommand::SetResidentLimit { max_models } => {
                resident_limit = Some(max_models.clamp(1, MAX_RESIDENT_LIMIT));
                resident.limit_to(resident_capacity(backend, resident_limit));
                emit(
                    &output,
                    request.request_id,
                    WorkerEventKind::Resident {
                        models: resident.resident_models(),
                    },
                )?;
            }
            WorkerCommand::Shutdown => {
                emit(&output, request.request_id, WorkerEventKind::Stopped)?;
                return Ok(());
            }
            WorkerCommand::GenerateWithLoras { .. } => {
                return Err("nested LoRA commands are unsupported".to_owned());
            }
            WorkerCommand::GenerateWithImage { .. } => {
                return Err("nested image-to-image commands are unsupported".to_owned());
            }
            WorkerCommand::GenerateWithReference { .. } => {
                return Err("nested reference-image commands are unsupported".to_owned());
            }
            WorkerCommand::GenerateWithImageAndLoras { .. } => {
                return Err("nested image and LoRA commands are unsupported".to_owned());
            }
            WorkerCommand::GenerateWithMask { .. } => {
                return Err("nested inpainting commands are unsupported".to_owned());
            }
            WorkerCommand::GenerateWithMaskAndLoras { .. } => {
                return Err("nested inpainting and LoRA commands are unsupported".to_owned());
            }
        }
    }
}

fn parse_resident_limit(value: &str) -> Result<u32, String> {
    value
        .parse::<u32>()
        .ok()
        .filter(|limit| (1..=MAX_RESIDENT_LIMIT).contains(limit))
        .ok_or_else(|| format!("--max-resident must be from 1 to {MAX_RESIDENT_LIMIT}"))
}

/// Splits a `code:` prefix from a generation error; unprefixed errors are
/// generic inference failures.
fn failure_code(message: &str) -> (&'static str, &str) {
    for code in [
        "out_of_memory",
        "model_load_failed",
        "bridge_incompatible",
        "lora_failed",
        "source_image_changed",
        "mask_image_changed",
        "mask_region_outside_output",
        "mask_region_too_small",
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
    use super::{
        composite_region, decode_mask, decode_source_image, failure_code, fill_masked_content,
        keeps_extra_contexts, parse_resident_limit, prepare_masked_input, prepare_region_input,
        read_ppm, resident_capacity, resize_rgb, verify_lora_file, write_ppm_atomically, Backend,
        ContextIdentity, MaskImage, ModelFiles, Residency, SourceImage,
    };
    use dmstudio_worker::inpaint::InpaintRegion;
    use dmstudio_worker::protocol::{
        ComponentSlot, FeatherPlacement, MaskedContent, ModelComponent, WorkerImageInput,
        WorkerLora, WorkerMaskInput,
    };
    use dmstudio_worker::supervisor::file_sha256;
    use std::ffi::CStr;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_SOURCE: AtomicU64 = AtomicU64::new(0);

    fn context(model: &str, backend: Backend, offload: bool) -> ContextIdentity {
        ContextIdentity {
            files: ModelFiles::new(model, &[]).unwrap(),
            backend,
            offload_to_cpu: offload,
        }
    }

    #[test]
    fn a_context_never_serves_other_files_backends_or_offload_policies() {
        let mut residency = Residency::default();
        residency.push_front(context("/models/a.safetensors", Backend::Metal, false));
        for requested in [
            context("/models/b.safetensors", Backend::Metal, false),
            context("/models/a.safetensors", Backend::Cuda, false),
            context("/models/a.safetensors", Backend::Metal, true),
        ] {
            assert!(residency.take(&requested).is_none(), "{requested:?}");
        }
    }

    fn residency(models: &[&str]) -> Residency<ContextIdentity> {
        let mut residency = Residency::default();
        for model in models.iter().rev() {
            residency.push_front(context(model, Backend::Metal, false));
        }
        residency
    }

    fn resident_models(residency: &Residency<ContextIdentity>) -> Vec<String> {
        residency
            .entries
            .iter()
            .map(|entry| {
                entry
                    .files
                    .model_path
                    .as_ref()
                    .unwrap()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect()
    }

    #[test]
    fn a_resident_context_is_reused_and_becomes_most_recent() {
        let mut residency = residency(&["/a", "/b"]);
        let reused = residency
            .take(&context("/b", Backend::Metal, false))
            .expect("b is resident");
        residency.push_front(reused);
        assert_eq!(resident_models(&residency), ["/b", "/a"]);
    }

    #[test]
    fn loading_evicts_the_least_recent_context_to_make_room() {
        let mut residency = residency(&["/a", "/b"]);
        let requested = context("/c", Backend::Metal, false);
        assert!(residency.take(&requested).is_none());
        residency.prepare_load(&requested, 2);
        assert_eq!(resident_models(&residency), ["/a"]);
        residency.prepare_load(&requested, 1);
        assert!(residency.entries.is_empty());
    }

    #[test]
    fn an_offload_job_keeps_no_other_context_resident() {
        let mut residency = residency(&["/a"]);
        residency.prepare_load(&context("/b", Backend::Metal, true), 2);
        assert!(residency.entries.is_empty());
    }

    #[test]
    fn extra_contexts_are_trimmed_when_memory_is_low() {
        let mut residency = residency(&["/a", "/b"]);
        residency.trim(true);
        assert_eq!(resident_models(&residency), ["/a", "/b"]);
        residency.trim(false);
        assert_eq!(resident_models(&residency), ["/a"]);
    }

    #[test]
    fn extra_contexts_need_a_quarter_of_memory_or_six_gibibytes_free() {
        const GIB: u64 = 1024 * 1024 * 1024;
        assert!(keeps_extra_contexts(12 * GIB, 48 * GIB));
        assert!(!keeps_extra_contexts(12 * GIB - 1, 48 * GIB));
        assert!(keeps_extra_contexts(6 * GIB, 16 * GIB));
        assert!(!keeps_extra_contexts(6 * GIB - 1, 16 * GIB));
    }

    #[test]
    fn the_user_limit_applies_only_to_unified_memory_backends() {
        assert_eq!(resident_capacity(Backend::Metal, None), 2);
        assert_eq!(resident_capacity(Backend::Metal, Some(1)), 1);
        assert_eq!(resident_capacity(Backend::Metal, Some(3)), 3);
        assert_eq!(resident_capacity(Backend::Metal, Some(9)), 3);
        assert_eq!(resident_capacity(Backend::Cuda, None), 1);
        assert_eq!(resident_capacity(Backend::Cuda, Some(3)), 1);
        assert!(parse_resident_limit("0").is_err());
        assert!(parse_resident_limit("4").is_err());
        assert_eq!(parse_resident_limit("3"), Ok(3));
    }

    #[test]
    fn a_resident_model_can_be_unloaded_or_limited_and_is_reported_in_order() {
        let mut residency = residency(&["/a", "/b", "/c"]);
        assert!(residency.remove(&context("/b", Backend::Metal, false)));
        assert!(!residency.remove(&context("/a", Backend::Metal, true)));
        let reported = residency.resident_models();
        assert_eq!(reported.len(), 2);
        assert_eq!(reported[0].model_path, "/a");
        assert_eq!(reported[1].model_path, "/c");
        residency.limit_to(1);
        assert_eq!(resident_models(&residency), ["/a"]);
    }

    #[cfg(unix)]
    #[test]
    fn a_bridge_without_the_combined_entry_point_fails_closed() {
        let library: libloading::Library = libloading::os::unix::Library::this().into();
        let error = super::image_lora_generator(&library).err().unwrap();
        assert!(error.starts_with("bridge_incompatible:"));
        let error = super::mask_lora_generator(&library).err().unwrap();
        assert!(error.starts_with("bridge_incompatible:"));
        assert!(error.contains("inpainting with LoRA"));
    }

    fn source_png(color: png::ColorType, pixels: &[u8]) -> WorkerImageInput {
        source_png_with_depth(color, png::BitDepth::Eight, pixels)
    }

    fn mask_png(color: png::ColorType, pixels: &[u8]) -> WorkerMaskInput {
        let image = source_png(color, pixels);
        WorkerMaskInput {
            path: image.path,
            sha256: image.sha256,
            feather: 0,
            placement: FeatherPlacement::Inside,
            region: None,
            content: MaskedContent::Original,
        }
    }

    #[test]
    fn masks_require_nonempty_binary_opaque_content_and_a_matching_identity() {
        let white = mask_png(png::ColorType::Grayscale, &[255]);
        assert_eq!(
            decode_mask(&white).unwrap(),
            MaskImage {
                width: 1,
                height: 1,
                pixels: vec![255],
            }
        );
        assert!(decode_mask(&mask_png(png::ColorType::Grayscale, &[0])).is_err());
        assert!(decode_mask(&mask_png(png::ColorType::Grayscale, &[127])).is_err());
        assert!(decode_mask(&mask_png(png::ColorType::Rgba, &[255, 255, 255, 254])).is_err());
        assert!(decode_mask(&mask_png(png::ColorType::Rgb, &[255, 0, 0])).is_err());
        let sixteen_bit = source_png_with_depth(
            png::ColorType::Grayscale,
            png::BitDepth::Sixteen,
            &[255, 255],
        );
        assert!(decode_mask(&WorkerMaskInput {
            path: sixteen_bit.path,
            sha256: sixteen_bit.sha256,
            feather: 0,
            placement: FeatherPlacement::Inside,
            region: None,
            content: MaskedContent::Original,
        })
        .is_err());
        assert!(decode_mask(&WorkerMaskInput {
            sha256: "a".repeat(64),
            ..white
        })
        .is_err());
    }

    fn gradient_source(width: u32, height: u32) -> SourceImage {
        SourceImage {
            width,
            height,
            pixels: (0..width * height)
                .flat_map(|index| {
                    let (x, y) = (index % width, index / width);
                    [
                        (x * 7 % 256) as u8,
                        (y * 5 % 256) as u8,
                        ((x + y) % 256) as u8,
                    ]
                })
                .collect(),
        }
    }

    fn square_mask(width: u32, height: u32, x: u32, y: u32, size: u32) -> MaskImage {
        MaskImage {
            width,
            height,
            pixels: (0..width * height)
                .map(|index| {
                    let (px, py) = (index % width, index / width);
                    if (x..x + size).contains(&px) && (y..y + size).contains(&py) {
                        255
                    } else {
                        0
                    }
                })
                .collect(),
        }
    }

    fn region(x: u32, y: u32, width: u32, height: u32, source: (u32, u32)) -> InpaintRegion {
        InpaintRegion {
            x,
            y,
            width,
            height,
            source_width: source.0,
            source_height: source.1,
        }
    }

    #[test]
    fn tent_resampling_keeps_flat_colors_and_averages_when_shrinking() {
        let flat = [10u8, 20, 30].repeat(12 * 8);
        assert_eq!(resize_rgb(&flat, 12, 8, 5, 3), [10u8, 20, 30].repeat(15));
        assert_eq!(
            resize_rgb(&flat, 12, 8, 31, 17),
            [10u8, 20, 30].repeat(31 * 17)
        );
        let stripes = (0..8)
            .flat_map(|x| if x % 2 == 0 { [0u8; 3] } else { [255u8; 3] })
            .collect::<Vec<_>>();
        let shrunk = resize_rgb(&stripes, 8, 1, 2, 1);
        assert!(
            shrunk.iter().all(|value| (100..=155).contains(value)),
            "{shrunk:?}"
        );
    }

    #[test]
    fn around_mask_input_crops_the_area_and_scales_it_to_the_generation_size() {
        let source = gradient_source(400, 300);
        let mask = square_mask(400, 300, 200, 100, 2);
        let area = region(150, 50, 200, 100, (400, 300));
        let (prepared, composite) = prepare_region_input(
            source.clone(),
            &mask,
            area,
            128,
            64,
            8,
            FeatherPlacement::Inside,
        )
        .unwrap();
        assert_eq!((prepared.source.width, prepared.source.height), (128, 64));
        assert_eq!(prepared.source.pixels.len(), 128 * 64 * 3);
        // A 2-pixel stroke still covers a generated pixel after shrinking.
        assert!(prepared.mask.pixels.contains(&255));
        assert!(prepared.alpha.iter().any(|value| *value != 0));
        assert_eq!(composite.alpha.len(), 200 * 100);
        assert_eq!(composite.source, source);
    }

    #[test]
    fn surroundings_fill_replaces_the_painted_object_for_both_inpaint_areas() {
        let (width, height) = (400u32, 300u32);
        let mask = square_mask(width, height, 200, 100, 40);
        let mut source = SourceImage {
            width,
            height,
            pixels: [20u8, 80, 200].repeat((width * height) as usize),
        };
        for (index, painted) in mask.pixels.iter().enumerate() {
            if *painted != 0 {
                source.pixels[index * 3..index * 3 + 3].copy_from_slice(&[230, 10, 10]);
            }
        }
        let no_object = |pixels: &[u8]| pixels.chunks(3).all(|pixel| pixel == [20, 80, 200]);

        let mut whole =
            prepare_masked_input(&source, &mask, 200, 150, 0, FeatherPlacement::Inside).unwrap();
        assert!(!no_object(&whole.source.pixels));
        fill_masked_content(&mut whole, None);
        assert!(no_object(&whole.source.pixels));

        let area = region(150, 50, 200, 200, (width, height));
        let (mut prepared, mut composite) = prepare_region_input(
            source.clone(),
            &mask,
            area,
            64,
            64,
            0,
            FeatherPlacement::Inside,
        )
        .unwrap();
        fill_masked_content(&mut prepared, Some((&mut composite, &mask)));
        assert!(no_object(&prepared.source.pixels));
        assert!(no_object(&composite.source.pixels));
    }

    #[test]
    fn around_mask_input_rejects_areas_that_do_not_match_the_mask_or_source() {
        let source = gradient_source(400, 300);
        let mask = square_mask(400, 300, 200, 100, 20);
        let prepare = |area| {
            prepare_region_input(
                source.clone(),
                &mask,
                area,
                64,
                64,
                0,
                FeatherPlacement::Inside,
            )
            .err()
            .unwrap()
        };
        for area in [
            region(150, 50, 200, 100, (401, 300)),
            region(250, 50, 100, 100, (400, 300)),
            region(350, 250, 100, 100, (400, 300)),
        ] {
            assert!(prepare(area).starts_with("mask_image_changed:"), "{area:?}");
        }
    }

    #[test]
    fn around_mask_composite_is_full_resolution_and_preserves_unpainted_pixels() {
        let source = gradient_source(400, 300);
        let mask = square_mask(400, 300, 220, 110, 40);
        let area = region(150, 50, 200, 200, (400, 300));
        let (prepared, composite) = prepare_region_input(
            source.clone(),
            &mask,
            area,
            64,
            64,
            4,
            FeatherPlacement::Inside,
        )
        .unwrap();
        let generated = SourceImage {
            width: 64,
            height: 64,
            pixels: [250u8, 0, 250].repeat(64 * 64),
        };
        assert_eq!(prepared.source.width, generated.width);
        let output = composite_region(composite, &generated);
        assert_eq!((output.width, output.height), (400, 300));
        for (index, painted) in mask.pixels.iter().enumerate() {
            let pixel = &output.pixels[index * 3..index * 3 + 3];
            if *painted == 0 {
                assert_eq!(
                    pixel,
                    &source.pixels[index * 3..index * 3 + 3],
                    "pixel {index}"
                );
            }
        }
        let center = (130 * 400 + 240) * 3;
        assert_eq!(&output.pixels[center..center + 3], &[250, 0, 250]);

        let path = std::env::temp_dir().join(format!("dms-region-{}.ppm", std::process::id()));
        let path = path.to_string_lossy().into_owned();
        write_ppm_atomically(&path, &output).unwrap();
        assert_eq!(read_ppm(&path).unwrap(), output);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn source_and_mask_share_crop_and_inside_feather_preserves_unpainted_pixels() {
        let index = |x: usize, y: usize, width: usize| y * width + x;
        let source = SourceImage {
            width: 6,
            height: 4,
            pixels: (0..24).flat_map(|value| [value, value, value]).collect(),
        };
        let mut pixels = vec![0; 24];
        pixels[index(3, 1, 6)] = 255;
        let mask = MaskImage {
            width: 6,
            height: 4,
            pixels,
        };
        let prepared =
            prepare_masked_input(&source, &mask, 4, 4, 1, FeatherPlacement::Inside).unwrap();
        assert_eq!((prepared.source.width, prepared.source.height), (4, 4));
        assert_eq!(prepared.source.pixels[0], 1);
        assert_eq!(prepared.source.pixels[index(2, 1, 4) * 3], 9);
        assert_eq!(prepared.mask.pixels[index(2, 1, 4)], 255);
        assert!(prepared
            .alpha
            .iter()
            .zip(&prepared.mask.pixels)
            .all(|(alpha, painted)| *painted != 0 || *alpha == 0));
        assert!(prepared.alpha[index(2, 1, 4)] > 0);

        let across =
            prepare_masked_input(&source, &mask, 4, 4, 1, FeatherPlacement::AcrossBoundary)
                .unwrap();
        assert!(across.alpha[index(1, 1, 4)] > 0);
        assert_eq!(across.alpha[index(0, 3, 4)], 0);
        assert!(prepare_masked_input(
            &source,
            &MaskImage {
                width: 5,
                height: 4,
                pixels: vec![255; 20],
            },
            4,
            4,
            0,
            FeatherPlacement::Inside
        )
        .is_err());
        let mut cropped_out = vec![0; 24];
        cropped_out[0] = 255;
        assert!(prepare_masked_input(
            &source,
            &MaskImage {
                width: 6,
                height: 4,
                pixels: cropped_out,
            },
            4,
            4,
            0,
            FeatherPlacement::Inside
        )
        .is_err());
    }

    #[test]
    fn source_and_mask_remain_aligned_when_resizing_and_changing_aspect_ratio() {
        let source = SourceImage {
            width: 6,
            height: 4,
            pixels: (0..24).flat_map(|value| [value, value, value]).collect(),
        };
        let mut pixels = vec![0; 24];
        pixels[9] = 255;
        pixels[15] = 255;
        let mask = MaskImage {
            width: 6,
            height: 4,
            pixels,
        };
        for (width, height, expected_painted) in [(8, 8, 8), (3, 2, 1), (4, 2, 1), (2, 4, 2)] {
            let prepared =
                prepare_masked_input(&source, &mask, width, height, 0, FeatherPlacement::Inside)
                    .unwrap();
            assert_eq!(
                prepared
                    .mask
                    .pixels
                    .iter()
                    .filter(|pixel| **pixel == 255)
                    .count(),
                expected_painted
            );
            assert_eq!(prepared.alpha, prepared.mask.pixels);
            for (rgb, painted) in prepared
                .source
                .pixels
                .chunks_exact(3)
                .zip(&prepared.mask.pixels)
            {
                assert_eq!(*painted == 255, matches!(rgb[0], 9 | 15));
            }
        }
    }

    #[test]
    fn feather_rejects_a_painted_area_that_rounds_to_zero_opacity() {
        let source = SourceImage {
            width: 256,
            height: 256,
            pixels: vec![0; 256 * 256 * 3],
        };
        let mut pixels = vec![0; 256 * 256];
        pixels[128 * 256 + 128] = 255;
        let mask = MaskImage {
            width: 256,
            height: 256,
            pixels,
        };
        assert!(
            prepare_masked_input(&source, &mask, 256, 256, 64, FeatherPlacement::Inside)
                .err()
                .unwrap()
                .starts_with("mask_region_too_small:")
        );
    }

    #[test]
    fn cropped_away_eye_has_specific_recovery_and_survives_portrait_output() {
        let source = SourceImage {
            width: 1080,
            height: 1920,
            pixels: vec![0; 1080 * 1920 * 3],
        };
        let mut pixels = vec![0; 1080 * 1920];
        for y in 200..230 {
            for x in 780..810 {
                pixels[y * 1080 + x] = 255;
            }
        }
        let mask = MaskImage {
            width: 1080,
            height: 1920,
            pixels,
        };
        let failure = prepare_masked_input(&source, &mask, 512, 512, 0, FeatherPlacement::Inside)
            .err()
            .unwrap();
        assert_eq!(failure_code(&failure).0, "mask_region_outside_output");
        assert!(
            prepare_masked_input(&source, &mask, 512, 768, 0, FeatherPlacement::Inside).is_ok()
        );
    }

    fn source_png_with_depth(
        color: png::ColorType,
        depth: png::BitDepth,
        pixels: &[u8],
    ) -> WorkerImageInput {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../tmp/dms063-worker-tests");
        std::fs::create_dir_all(&root).unwrap();
        let temporary = root.join(format!(
            "source-{}-{}.partial",
            std::process::id(),
            NEXT_SOURCE.fetch_add(1, Ordering::Relaxed)
        ));
        let mut bytes = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut bytes, 1, 1);
            encoder.set_color(color);
            encoder.set_depth(depth);
            encoder
                .write_header()
                .unwrap()
                .write_image_data(pixels)
                .unwrap();
        }
        std::fs::write(&temporary, bytes).unwrap();
        let sha256 = file_sha256(&temporary).unwrap();
        let path = root.join(format!("{sha256}.png"));
        std::fs::rename(temporary, &path).unwrap();
        WorkerImageInput {
            path: path.to_string_lossy().into_owned(),
            sha256,
            strength: 0.5,
        }
    }

    #[test]
    fn decodes_only_opaque_content_addressed_source_pngs() {
        let rgb = source_png(png::ColorType::Rgb, &[1, 2, 3]);
        assert_eq!(
            decode_source_image(&rgb).unwrap(),
            SourceImage {
                width: 1,
                height: 1,
                pixels: vec![1, 2, 3],
            }
        );
        let grayscale = source_png(png::ColorType::Grayscale, &[7]);
        assert_eq!(decode_source_image(&grayscale).unwrap().pixels, [7, 7, 7]);
        let opaque_alpha = source_png(png::ColorType::Rgba, &[4, 5, 6, 255]);
        assert_eq!(
            decode_source_image(&opaque_alpha).unwrap().pixels,
            [4, 5, 6]
        );

        let transparent = source_png(png::ColorType::Rgba, &[4, 5, 6, 254]);
        assert!(decode_source_image(&transparent)
            .unwrap_err()
            .contains("source_image_changed"));

        let changed = source_png(png::ColorType::Rgb, &[9, 8, 7]);
        std::fs::write(&changed.path, b"changed").unwrap();
        assert!(decode_source_image(&changed)
            .unwrap_err()
            .contains("source_image_changed"));
        for source in [rgb, grayscale, opaque_alpha, transparent, changed] {
            std::fs::remove_file(source.path).unwrap();
        }
    }

    #[test]
    fn rejects_partial_16_bit_alpha_before_downconverting_source_pixels() {
        let opaque = source_png_with_depth(
            png::ColorType::Rgba,
            png::BitDepth::Sixteen,
            &[0x11, 0x11, 0x22, 0x22, 0x33, 0x33, 0xff, 0xff],
        );
        assert_eq!(
            decode_source_image(&opaque).unwrap().pixels,
            [0x11, 0x22, 0x33]
        );
        let transparent = source_png_with_depth(
            png::ColorType::Rgba,
            png::BitDepth::Sixteen,
            &[0x11, 0x11, 0x22, 0x22, 0x33, 0x33, 0xff, 0xfe],
        );
        assert!(decode_source_image(&transparent).is_err());
        let grayscale = source_png_with_depth(
            png::ColorType::GrayscaleAlpha,
            png::BitDepth::Sixteen,
            &[0x12, 0x34, 0xff, 0xff],
        );
        assert_eq!(decode_source_image(&grayscale).unwrap().pixels, [0x12; 3]);
        let transparent_grayscale = source_png_with_depth(
            png::ColorType::GrayscaleAlpha,
            png::BitDepth::Sixteen,
            &[0x12, 0x34, 0xff, 0xfe],
        );
        assert!(decode_source_image(&transparent_grayscale).is_err());
        std::fs::remove_file(opaque.path).unwrap();
        std::fs::remove_file(transparent.path).unwrap();
        std::fs::remove_file(grayscale.path).unwrap();
        std::fs::remove_file(transparent_grayscale.path).unwrap();
    }

    #[test]
    fn decodes_a_retained_png_at_64_mib_and_rejects_larger_files() {
        let mut source = source_png(png::ColorType::Rgb, &[141, 142, 143]);
        std::fs::OpenOptions::new()
            .write(true)
            .open(&source.path)
            .unwrap()
            .set_len(64 * 1024 * 1024)
            .unwrap();
        let sha256 = file_sha256(std::path::Path::new(&source.path)).unwrap();
        let path = std::path::Path::new(&source.path)
            .parent()
            .unwrap()
            .join(format!("{sha256}.png"));
        std::fs::rename(&source.path, &path).unwrap();
        source.path = path.to_string_lossy().into_owned();
        source.sha256 = sha256;
        assert_eq!(
            decode_source_image(&source).unwrap().pixels,
            [141, 142, 143]
        );
        std::fs::OpenOptions::new()
            .write(true)
            .open(&path)
            .unwrap()
            .set_len(64 * 1024 * 1024 + 1)
            .unwrap();
        assert!(decode_source_image(&source).is_err());
        std::fs::remove_file(path).unwrap();
    }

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
        let extended = ModelFiles::new(
            "",
            &[
                component(ComponentSlot::DiffusionModel, "/m/moss.gguf"),
                component(ComponentSlot::Llm, "/m/encoder.gguf"),
                component(ComponentSlot::LlmVision, "/m/vision.gguf"),
                component(ComponentSlot::Tokenizer, "/m/tokenizer.json"),
            ],
        )
        .unwrap();
        assert_eq!(
            native_pairs(&extended),
            [
                ("diffusion_model", "/m/moss.gguf"),
                ("llm", "/m/encoder.gguf"),
                ("llm_vision", "/m/vision.gguf"),
                ("tokenizer", "/m/tokenizer.json"),
            ]
            .map(|(slot, path)| (slot.to_owned(), path.to_owned()))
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
        let with_tokenizer = |tokenizer| {
            ModelFiles::new(
                "",
                &[
                    component(ComponentSlot::DiffusionModel, "/m/flux.gguf"),
                    component(ComponentSlot::Tokenizer, tokenizer),
                ],
            )
            .unwrap()
        };
        assert_ne!(
            with_tokenizer("/m/tokenizer-a.json"),
            with_tokenizer("/m/tokenizer-b.json")
        );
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
