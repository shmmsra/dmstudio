//! Saved generation outputs: reproducibility metadata embedded in PNG text
//! chunks, and listing of the outputs directory for the gallery (ADR-021).
//! Saved files retain their original metadata; the registry can add separate
//! source evidence and image-level display annotations.

use serde::{Deserialize, Serialize};
use std::fmt;
use std::fs;
use std::io::{self, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// iTXt keyword holding DM Studio's versioned JSON metadata.
pub const METADATA_KEYWORD: &str = "dmstudio";
/// Automatic1111-style summary for other tools; DM Studio never reads it.
pub const PARAMETERS_KEYWORD: &str = "parameters";
pub const METADATA_SCHEMA: &str = "dmstudio.generation";
pub const METADATA_VERSION: u32 = 1;
pub const LORA_METADATA_VERSION: u32 = 2;
pub const IMAGE_TO_IMAGE_METADATA_VERSION: u32 = 3;
pub const IMAGE_TO_IMAGE_LORA_METADATA_VERSION: u32 = 4;
pub const INPAINTING_METADATA_VERSION: u32 = 5;
/// Inpainting that generated only a context area around the mask (ADR-037).
pub const AROUND_MASK_METADATA_VERSION: u32 = 6;
/// Inpainting whose painted area started from its surroundings, for either area.
pub const MASKED_CONTENT_METADATA_VERSION: u32 = 7;
/// Inpainting with an explicit LoRA selection, for either area and content.
pub const INPAINTING_LORA_METADATA_VERSION: u32 = 8;
/// A strengthless reference-image edit.
pub const REFERENCE_IMAGE_METADATA_VERSION: u32 = 9;
pub const MAX_LORAS: usize = 8;
const MAX_INPAINT_FEATHER: u32 = 64;
const MAX_OUTPUT_NAME_CHARS: usize = 128;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub name: String,
    pub version: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComponentInfo {
    pub role: String,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelInfo {
    pub display_name: String,
    pub architecture: String,
    pub components: Vec<ComponentInfo>,
}

/// The setup (recipe) or family settings card whose bounds applied.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsInfo {
    /// `setup` or `family`.
    pub kind: String,
    pub id: String,
    pub revision: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeInfo {
    pub name: String,
    /// The runtime source version this build of DM Studio pins.
    pub version: String,
    pub backend: String,
    /// Digest of the native bridge that ran the job, when it could be read.
    pub bridge_sha256: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoraInfo {
    pub display_name: String,
    pub sha256: String,
    pub weight: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageToImageInfo {
    pub source_sha256: String,
    pub strength: f32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReferenceImageInfo {
    pub source_sha256: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FeatherPlacement {
    Inside,
    AcrossBoundary,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InpaintingInfo {
    pub mask_sha256: String,
    pub feather: u32,
    pub placement: FeatherPlacement,
    #[serde(default, skip_serializing_if = "InpaintArea::is_whole_image")]
    pub area: InpaintArea,
    /// The generated context area, in source pixels (around-mask only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_box: Option<ContextBox>,
    /// The size the context area was generated at (around-mask only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generation_width: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generation_height: Option<u32>,
    /// Omitted means the painted area started from the source pixels.
    #[serde(default, skip_serializing_if = "MaskedContent::is_original")]
    pub content: MaskedContent,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MaskedContent {
    #[default]
    Original,
    Surroundings,
}

impl MaskedContent {
    fn is_original(&self) -> bool {
        *self == Self::Original
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InpaintArea {
    #[default]
    WholeImage,
    AroundMask,
}

impl InpaintArea {
    fn is_whole_image(&self) -> bool {
        *self == Self::WholeImage
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ContextBox {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// Everything needed to understand and repeat a generation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RatingSource {
    Civitai,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum ContentRating {
    #[default]
    Unknown,
    PotentialNsfw {
        source: RatingSource,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GenerationMetadata {
    #[serde(default)]
    pub content_rating: ContentRating,
    pub schema: String,
    pub version: u32,
    pub app: AppInfo,
    pub created_at_unix_ms: u64,
    pub job_id: String,
    pub model: ModelInfo,
    pub settings: SettingsInfo,
    pub prompt: String,
    pub negative_prompt: String,
    pub width: u32,
    pub height: u32,
    pub steps: u32,
    pub cfg_scale: f32,
    /// Job sampler name, for example `euler_a`.
    pub sampler: String,
    /// Job scheduler name, for example `discrete`.
    pub scheduler: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flow_shift: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sigmas: Option<Vec<f32>>,
    pub seed: i64,
    pub runtime: RuntimeInfo,
    /// Present in adapter-aware metadata, including an explicitly empty list.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loras: Option<Vec<LoraInfo>>,
    /// Present when the image was generated from a retained PNG source.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_to_image: Option<ImageToImageInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference_image: Option<ReferenceImageInfo>,
    /// Present only for a mask-aware generation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inpainting: Option<InpaintingInfo>,
}

fn valid_sampling_schedule(metadata: &GenerationMetadata) -> bool {
    if metadata
        .flow_shift
        .is_some_and(|flow_shift| !flow_shift.is_finite() || flow_shift <= 0.0)
    {
        return false;
    }
    let Some(sigmas) = &metadata.sigmas else {
        return true;
    };
    sigmas.len() >= 2
        && sigmas.len() <= 10_001
        && sigmas.len() == metadata.steps as usize + 1
        && sigmas
            .iter()
            .all(|sigma| sigma.is_finite() && (0.0..=1.0).contains(sigma))
        && sigmas.windows(2).all(|pair| pair[0] > pair[1])
}

pub(crate) fn valid_metadata(metadata: &GenerationMetadata) -> bool {
    if metadata.schema != METADATA_SCHEMA || !valid_sampling_schedule(metadata) {
        return false;
    }
    if metadata.version == REFERENCE_IMAGE_METADATA_VERSION {
        return metadata.loras.is_none()
            && metadata.image_to_image.is_none()
            && metadata.inpainting.is_none()
            && metadata.reference_image.as_ref().is_some_and(|image| {
                image.source_sha256.len() == 64
                    && image
                        .source_sha256
                        .bytes()
                        .all(|byte| byte.is_ascii_hexdigit())
            });
    }
    if metadata.reference_image.is_some() {
        return false;
    }
    match (
        metadata.version,
        &metadata.loras,
        &metadata.image_to_image,
        &metadata.inpainting,
    ) {
        (METADATA_VERSION, None, None, None) => true,
        (LORA_METADATA_VERSION, Some(loras), None, None) => valid_loras(loras),
        (IMAGE_TO_IMAGE_METADATA_VERSION, None, Some(image), None) => valid_image_to_image(image),
        (IMAGE_TO_IMAGE_LORA_METADATA_VERSION, Some(loras), Some(image), None) => {
            valid_loras(loras) && valid_image_to_image(image)
        }
        (INPAINTING_METADATA_VERSION, None, Some(image), Some(mask)) => {
            valid_image_to_image(image)
                && valid_inpainting(mask, metadata)
                && mask.area == InpaintArea::WholeImage
                && mask.content == MaskedContent::Original
        }
        (AROUND_MASK_METADATA_VERSION, None, Some(image), Some(mask)) => {
            valid_image_to_image(image)
                && valid_inpainting(mask, metadata)
                && mask.area == InpaintArea::AroundMask
                && mask.content == MaskedContent::Original
        }
        (MASKED_CONTENT_METADATA_VERSION, None, Some(image), Some(mask)) => {
            valid_image_to_image(image)
                && valid_inpainting(mask, metadata)
                && mask.content == MaskedContent::Surroundings
        }
        (INPAINTING_LORA_METADATA_VERSION, Some(loras), Some(image), Some(mask)) => {
            valid_loras(loras) && valid_image_to_image(image) && valid_inpainting(mask, metadata)
        }
        _ => false,
    }
}

fn valid_inpainting(mask: &InpaintingInfo, metadata: &GenerationMetadata) -> bool {
    let area_fields = match mask.area {
        InpaintArea::WholeImage => {
            mask.context_box.is_none()
                && mask.generation_width.is_none()
                && mask.generation_height.is_none()
        }
        InpaintArea::AroundMask => {
            mask.generation_width.is_some_and(|width| width > 0)
                && mask.generation_height.is_some_and(|height| height > 0)
                && mask.context_box.is_some_and(|area| {
                    area.width > 0
                        && area.height > 0
                        && u64::from(area.x) + u64::from(area.width) <= u64::from(metadata.width)
                        && u64::from(area.y) + u64::from(area.height) <= u64::from(metadata.height)
                })
        }
    };
    area_fields
        && mask.mask_sha256.len() == 64
        && mask
            .mask_sha256
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit())
        && mask.feather <= MAX_INPAINT_FEATHER
}

fn valid_loras(loras: &[LoraInfo]) -> bool {
    let mut hashes = std::collections::BTreeSet::new();
    loras.len() <= MAX_LORAS
        && loras.iter().all(|lora| {
            !lora.display_name.trim().is_empty()
                && lora.display_name.len() <= 512
                && lora.sha256.len() == 64
                && lora.sha256.bytes().all(|byte| byte.is_ascii_hexdigit())
                && hashes.insert(lora.sha256.to_ascii_lowercase())
                && lora.weight.is_finite()
                && (-2.0..=2.0).contains(&lora.weight)
        })
}

fn valid_image_to_image(image: &ImageToImageInfo) -> bool {
    image.source_sha256.len() == 64
        && image
            .source_sha256
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit())
        && image.strength.is_finite()
        && (0.05..=1.0).contains(&image.strength)
}

impl GenerationMetadata {
    pub fn checkpoint_sha256(&self) -> Option<&str> {
        self.model
            .components
            .iter()
            .find(|component| component.role == "checkpoint")
            .map(|component| component.sha256.as_str())
    }

    /// The file that identifies the model: its checkpoint, or the diffusion
    /// model of a multi-file model.
    pub fn model_sha256(&self) -> Option<&str> {
        self.checkpoint_sha256().or_else(|| {
            self.model
                .components
                .iter()
                .find(|component| component.role == "diffusion-model")
                .map(|component| component.sha256.as_str())
        })
    }
}

/// What a saved image says about how it was made.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum MetadataState {
    Recorded {
        metadata: Box<GenerationMetadata>,
    },
    /// No DM Studio metadata, for example an image saved before DMS-027.
    Missing,
    /// Metadata from a different schema or a newer version.
    Unsupported {
        version: Option<u64>,
    },
    Malformed,
    /// The file is not a readable PNG.
    Unreadable,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GalleryImage {
    /// File name inside the outputs directory; the gallery's identifier.
    pub name: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub size_bytes: u64,
    pub modified_unix_ms: u64,
    pub metadata: MetadataState,
    pub source_content_rating: ContentRating,
    pub content_rating_override: Option<bool>,
}

impl GalleryImage {
    /// The recorded creation time, falling back to the file's modification time.
    pub fn created_unix_ms(&self) -> u64 {
        match &self.metadata {
            MetadataState::Recorded { metadata } => metadata.created_at_unix_ms,
            _ => self.modified_unix_ms,
        }
    }
}

#[derive(Debug)]
pub enum GalleryError {
    InvalidName,
    NotFound,
    Io(io::Error),
}

impl fmt::Display for GalleryError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidName => formatter.write_str("This isn't a saved image name."),
            Self::NotFound => formatter.write_str("This image is no longer on this device."),
            Self::Io(error) => write!(formatter, "The image couldn't be accessed: {error}"),
        }
    }
}

impl std::error::Error for GalleryError {}

impl From<io::Error> for GalleryError {
    fn from(error: io::Error) -> Self {
        if error.kind() == io::ErrorKind::NotFound {
            Self::NotFound
        } else {
            Self::Io(error)
        }
    }
}

fn sampler_label(name: &str) -> &str {
    match name {
        "euler" => "Euler",
        "euler_a" => "Euler a",
        "heun" => "Heun",
        "dpmpp2m" => "DPM++ 2M",
        other => other,
    }
}

fn schedule_label(name: &str) -> Option<&str> {
    match name {
        "discrete" => None,
        "karras" => Some("Karras"),
        "exponential" => Some("Exponential"),
        "sgm_uniform" => Some("SGM Uniform"),
        other => Some(other),
    }
}

/// Quotes a value the way Automatic1111 does when it would break the list.
fn a1111_value(value: &str) -> String {
    if value.contains([',', ':', '\n', '"']) {
        serde_json::to_string(value).unwrap_or_default()
    } else {
        value.to_owned()
    }
}

/// An Automatic1111-style `parameters` summary for other tools.
pub fn a1111_parameters(metadata: &GenerationMetadata) -> String {
    let mut text = metadata.prompt.clone();
    if !metadata.negative_prompt.is_empty() {
        text.push_str("\nNegative prompt: ");
        text.push_str(&metadata.negative_prompt);
    }
    let mut fields = vec![
        format!("Steps: {}", metadata.steps),
        format!("Sampler: {}", sampler_label(&metadata.sampler)),
    ];
    if let Some(schedule) = schedule_label(&metadata.scheduler) {
        fields.push(format!("Schedule type: {schedule}"));
    }
    fields.push(format!("CFG scale: {}", metadata.cfg_scale));
    fields.push(format!("Seed: {}", metadata.seed));
    fields.push(format!("Size: {}x{}", metadata.width, metadata.height));
    if let Some(sha256) = metadata.model_sha256() {
        fields.push(format!(
            "Model hash: {}",
            sha256.get(..10).unwrap_or(sha256)
        ));
    }
    fields.push(format!(
        "Model: {}",
        a1111_value(&metadata.model.display_name)
    ));
    fields.push(format!(
        "Version: {}",
        a1111_value(&format!("{} {}", metadata.app.name, metadata.app.version))
    ));
    text.push('\n');
    text.push_str(&fields.join(", "));
    text
}

fn is_latin1(text: &str) -> bool {
    text.chars().all(|character| (character as u32) <= 0xff)
}

/// Encodes 8-bit RGB pixels as PNG, embedding metadata when given.
pub fn write_png(
    writer: impl Write,
    width: u32,
    height: u32,
    rgb: &[u8],
    metadata: Option<&GenerationMetadata>,
) -> Result<(), png::EncodingError> {
    write_png_pixels(writer, width, height, rgb, metadata, png::ColorType::Rgb)
}

/// Encodes 8-bit RGBA pixels as PNG, embedding metadata when given.
pub fn write_png_rgba(
    writer: impl Write,
    width: u32,
    height: u32,
    rgba: &[u8],
    metadata: Option<&GenerationMetadata>,
) -> Result<(), png::EncodingError> {
    write_png_pixels(writer, width, height, rgba, metadata, png::ColorType::Rgba)
}

fn write_png_pixels(
    writer: impl Write,
    width: u32,
    height: u32,
    pixels: &[u8],
    metadata: Option<&GenerationMetadata>,
    color: png::ColorType,
) -> Result<(), png::EncodingError> {
    let mut encoder = png::Encoder::new(writer, width, height);
    encoder.set_color(color);
    encoder.set_depth(png::BitDepth::Eight);
    if let Some(metadata) = metadata {
        let json = serde_json::to_string(metadata)
            .map_err(|error| png::EncodingError::IoError(io::Error::other(error)))?;
        encoder.add_itxt_chunk(METADATA_KEYWORD.to_owned(), json)?;
        let parameters = a1111_parameters(metadata);
        if is_latin1(&parameters) {
            encoder.add_text_chunk(PARAMETERS_KEYWORD.to_owned(), parameters)?;
        } else {
            encoder.add_itxt_chunk(PARAMETERS_KEYWORD.to_owned(), parameters)?;
        }
    }
    let mut writer = encoder.write_header()?;
    writer.write_image_data(pixels)?;
    writer.finish()
}

/// Writes a PNG beside `destination` and renames it into place, so readers
/// never observe a partial image.
pub fn save_png(
    destination: &Path,
    width: u32,
    height: u32,
    rgb: &[u8],
    metadata: Option<&GenerationMetadata>,
) -> Result<(), String> {
    save_png_pixels(
        destination,
        width,
        height,
        rgb,
        metadata,
        png::ColorType::Rgb,
    )
}

/// Atomically saves an RGBA PNG without discarding its alpha channel.
pub fn save_png_rgba(
    destination: &Path,
    width: u32,
    height: u32,
    rgba: &[u8],
    metadata: Option<&GenerationMetadata>,
) -> Result<(), String> {
    save_png_pixels(
        destination,
        width,
        height,
        rgba,
        metadata,
        png::ColorType::Rgba,
    )
}

fn save_png_pixels(
    destination: &Path,
    width: u32,
    height: u32,
    pixels: &[u8],
    metadata: Option<&GenerationMetadata>,
    color: png::ColorType,
) -> Result<(), String> {
    let partial = destination.with_extension("png.partial");
    let result = fs::File::create(&partial)
        .map_err(|error| error.to_string())
        .and_then(|file| {
            write_png_pixels(BufWriter::new(file), width, height, pixels, metadata, color)
                .map_err(|error| error.to_string())
        })
        .and_then(|()| fs::rename(&partial, destination).map_err(|error| error.to_string()));
    if result.is_err() {
        let _ = fs::remove_file(&partial);
    }
    result
}

fn parse_metadata(text: &str) -> MetadataState {
    #[derive(Deserialize)]
    struct Probe {
        schema: Option<String>,
        version: Option<u64>,
    }
    let Ok(probe) = serde_json::from_str::<Probe>(text) else {
        return MetadataState::Malformed;
    };
    if probe.schema.as_deref() != Some(METADATA_SCHEMA) || !matches!(probe.version, Some(1..=9)) {
        return MetadataState::Unsupported {
            version: probe.version,
        };
    }
    match serde_json::from_str::<GenerationMetadata>(text) {
        Ok(metadata) if valid_metadata(&metadata) => MetadataState::Recorded {
            metadata: Box::new(metadata),
        },
        _ => MetadataState::Malformed,
    }
}

/// Reads dimensions and metadata from the chunks before the image data.
pub fn read_png_metadata(path: &Path) -> io::Result<(Option<(u32, u32)>, MetadataState)> {
    let file = fs::File::open(path)?;
    let Ok(reader) = png::Decoder::new(BufReader::new(file)).read_info() else {
        return Ok((None, MetadataState::Unreadable));
    };
    let info = reader.info();
    let dimensions = Some((info.width, info.height));
    let state = match info
        .utf8_text
        .iter()
        .find(|chunk| chunk.keyword == METADATA_KEYWORD)
    {
        None => MetadataState::Missing,
        Some(chunk) => match chunk.get_text() {
            Ok(text) => parse_metadata(&text),
            Err(_) => MetadataState::Malformed,
        },
    };
    Ok((dimensions, state))
}

pub(crate) fn is_output_name(name: &str) -> bool {
    !name.is_empty()
        && name.chars().count() <= MAX_OUTPUT_NAME_CHARS
        && !name.starts_with('.')
        && name.ends_with(".png")
        && name
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || "._-".contains(character))
}

/// Resolves a gallery name to a regular file directly inside `outputs_dir`.
pub fn output_path(outputs_dir: &Path, name: &str) -> Result<PathBuf, GalleryError> {
    if !is_output_name(name) {
        return Err(GalleryError::InvalidName);
    }
    let path = outputs_dir.join(name);
    let metadata = fs::symlink_metadata(&path)?;
    if !metadata.file_type().is_file() {
        return Err(GalleryError::NotFound);
    }
    Ok(path)
}

fn unix_ms(metadata: &fs::Metadata) -> u64 {
    metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or_default()
}

pub fn output_info(outputs_dir: &Path, name: &str) -> Result<GalleryImage, GalleryError> {
    let path = output_path(outputs_dir, name)?;
    let file_metadata = fs::metadata(&path)?;
    let (dimensions, metadata) = match read_png_metadata(&path) {
        Ok(result) => result,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Err(error.into()),
        Err(_) => (None, MetadataState::Unreadable),
    };
    Ok(GalleryImage {
        name: name.to_owned(),
        width: dimensions.map(|(width, _)| width),
        height: dimensions.map(|(_, height)| height),
        size_bytes: file_metadata.len(),
        modified_unix_ms: unix_ms(&file_metadata),
        metadata,
        source_content_rating: ContentRating::Unknown,
        content_rating_override: None,
    })
}

/// Lists saved PNGs, newest first. Partial files, other files, folders, and
/// links are ignored.
pub fn list_outputs(outputs_dir: &Path) -> io::Result<Vec<GalleryImage>> {
    match list_outputs_cached(outputs_dir, &std::collections::BTreeMap::new()) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        result => result,
    }
}

pub(crate) fn list_outputs_cached(
    outputs_dir: &Path,
    cached: &std::collections::BTreeMap<String, GalleryImage>,
) -> io::Result<Vec<GalleryImage>> {
    let entries = fs::read_dir(outputs_dir)?;
    let mut images = Vec::new();
    for entry in entries {
        let entry = entry?;
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if !is_output_name(&name) {
            continue;
        }
        let file_metadata = match fs::symlink_metadata(entry.path()) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        };
        if !file_metadata.file_type().is_file() {
            continue;
        }
        if let Some(image) = cached.get(&name).filter(|image| {
            image.size_bytes == file_metadata.len()
                && image.modified_unix_ms == unix_ms(&file_metadata)
                && image.metadata != MetadataState::Unreadable
        }) {
            images.push(image.clone());
            continue;
        }
        let (dimensions, metadata) = match read_png_metadata(&entry.path()) {
            Ok(result) => result,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(_) => (None, MetadataState::Unreadable),
        };
        images.push(GalleryImage {
            source_content_rating: ContentRating::Unknown,
            content_rating_override: None,
            name,
            width: dimensions.map(|(width, _)| width),
            height: dimensions.map(|(_, height)| height),
            size_bytes: file_metadata.len(),
            modified_unix_ms: unix_ms(&file_metadata),
            metadata,
        });
    }
    images.sort_by(|left, right| {
        right
            .created_unix_ms()
            .cmp(&left.created_unix_ms())
            .then_with(|| right.name.cmp(&left.name))
    });
    Ok(images)
}

/// Permanently deletes a saved image.
pub fn delete_output(outputs_dir: &Path, name: &str) -> Result<(), GalleryError> {
    let path = output_path(outputs_dir, name)?;
    fs::remove_file(path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../tmp/dms027-gallery-tests")
            .join(format!("{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        root
    }

    fn sample_metadata() -> GenerationMetadata {
        GenerationMetadata {
            content_rating: ContentRating::Unknown,
            schema: METADATA_SCHEMA.to_owned(),
            version: METADATA_VERSION,
            app: AppInfo {
                name: "DM Studio".to_owned(),
                version: "0.1.0".to_owned(),
            },
            created_at_unix_ms: 1_793_456_000_000,
            job_id: "gen-1-1".to_owned(),
            model: ModelInfo {
                display_name: "Realistic Vision, v5.1".to_owned(),
                architecture: "stable-diffusion-1.5".to_owned(),
                components: vec![ComponentInfo {
                    role: "checkpoint".to_owned(),
                    sha256: "ab".repeat(32),
                }],
            },
            settings: SettingsInfo {
                kind: "family".to_owned(),
                id: "stable-diffusion-1-5".to_owned(),
                revision: 1,
            },
            prompt: "A café in Kyōto at dusk — 🌆".to_owned(),
            negative_prompt: "blurry".to_owned(),
            width: 4,
            height: 3,
            steps: 20,
            cfg_scale: 7.5,
            sampler: "dpmpp2m".to_owned(),
            scheduler: "karras".to_owned(),
            flow_shift: None,
            sigmas: None,
            seed: 4_294_967_295,
            runtime: RuntimeInfo {
                name: "stable-diffusion.cpp".to_owned(),
                version: "e41fbcf455e0fbb45e08bd535b00d6cba865e921".to_owned(),
                backend: "metal".to_owned(),
                bridge_sha256: Some("cd".repeat(32)),
            },
            loras: None,
            image_to_image: None,
            reference_image: None,
            inpainting: None,
        }
    }

    fn pixels() -> Vec<u8> {
        (0..4 * 3 * 3).map(|value| value as u8).collect()
    }

    #[test]
    fn reference_edit_metadata_is_versioned_and_excludes_other_edit_inputs() {
        let mut metadata = sample_metadata();
        metadata.version = REFERENCE_IMAGE_METADATA_VERSION;
        metadata.reference_image = Some(ReferenceImageInfo {
            source_sha256: "ab".repeat(32),
        });
        assert!(valid_metadata(&metadata));
        let json = serde_json::to_value(&metadata).unwrap();
        assert_eq!(json["referenceImage"]["sourceSha256"], "ab".repeat(32));
        assert!(json["referenceImage"].get("strength").is_none());
        metadata.version = METADATA_VERSION;
        assert!(!valid_metadata(&metadata));
        metadata.version = REFERENCE_IMAGE_METADATA_VERSION;
        metadata.image_to_image = Some(ImageToImageInfo {
            source_sha256: "ab".repeat(32),
            strength: 0.75,
        });
        assert!(!valid_metadata(&metadata));
        metadata.image_to_image = None;
        metadata.reference_image.as_mut().unwrap().source_sha256 = "bad".to_owned();
        assert!(!valid_metadata(&metadata));
    }

    #[test]
    fn source_refresh_and_image_annotations_do_not_rewrite_pngs() {
        let directory = temp_dir("content-annotations");
        let path = directory.join("gen-1.png");
        save_png(&path, 4, 3, &pixels(), Some(&sample_metadata())).unwrap();
        let original = fs::read(&path).unwrap();
        let registry = crate::Registry::open(directory.join("registry.sqlite3")).unwrap();
        registry
            .record_mature_civitai_model(&"ab".repeat(32))
            .unwrap();
        let mut image = output_info(&directory, "gen-1.png").unwrap();
        registry
            .annotate_gallery_images(std::slice::from_mut(&mut image))
            .unwrap();
        assert!(matches!(
            image.source_content_rating,
            ContentRating::PotentialNsfw { .. }
        ));
        let MetadataState::Recorded { metadata } = &image.metadata else {
            panic!("missing metadata");
        };
        assert_eq!(metadata.content_rating, ContentRating::Unknown);
        registry.set_image_content_rating(&image, false).unwrap();
        registry
            .annotate_gallery_images(std::slice::from_mut(&mut image))
            .unwrap();
        assert_eq!(image.content_rating_override, Some(false));
        registry.set_image_content_rating(&image, true).unwrap();
        registry
            .annotate_gallery_images(std::slice::from_mut(&mut image))
            .unwrap();
        assert_eq!(image.content_rating_override, Some(true));
        assert_eq!(fs::read(&path).unwrap(), original);
        assert!(output_info(&directory, "../gen-1.png").is_err());
        assert!(output_info(&directory, "missing.png").is_err());
        fs::remove_dir_all(directory).unwrap();
    }

    type TextChunks = Vec<(String, String)>;

    /// Latin-1 (tEXt) and UTF-8 (iTXt) chunks as keyword/text pairs.
    fn text_chunks(path: &Path) -> (TextChunks, TextChunks) {
        let reader = png::Decoder::new(BufReader::new(fs::File::open(path).unwrap()))
            .read_info()
            .unwrap();
        let info = reader.info();
        (
            info.uncompressed_latin1_text
                .iter()
                .map(|chunk| (chunk.keyword.clone(), chunk.text.clone()))
                .collect(),
            info.utf8_text
                .iter()
                .map(|chunk| (chunk.keyword.clone(), chunk.get_text().unwrap()))
                .collect(),
        )
    }

    #[test]
    fn multi_file_models_are_identified_by_their_diffusion_model() {
        let mut metadata = sample_metadata();
        assert!(metadata.checkpoint_sha256().is_some());
        assert_eq!(metadata.model_sha256(), metadata.checkpoint_sha256());
        metadata.model.components = [
            ("diffusion-model", "d"),
            ("text-encoder-clip-l", "c"),
            ("text-encoder-t5-xxl", "e"),
            ("vae", "f"),
        ]
        .into_iter()
        .map(|(role, digit)| ComponentInfo {
            role: role.to_owned(),
            sha256: digit.repeat(64),
        })
        .collect();
        assert_eq!(metadata.checkpoint_sha256(), None);
        let diffusion_model = "d".repeat(64);
        assert_eq!(metadata.model_sha256(), Some(diffusion_model.as_str()));
        assert!(a1111_parameters(&metadata).contains("Model hash: dddddddddd"));
    }

    #[test]
    fn metadata_round_trips_through_a_saved_png_with_unicode_prompts() {
        let root = temp_dir("round-trip");
        let path = root.join("gen-1-1.png");
        let metadata = sample_metadata();
        save_png(&path, 4, 3, &pixels(), Some(&metadata)).unwrap();
        assert!(!root.join("gen-1-1.png.partial").exists());

        let (dimensions, state) = read_png_metadata(&path).unwrap();
        assert_eq!(dimensions, Some((4, 3)));
        assert_eq!(
            state,
            MetadataState::Recorded {
                metadata: Box::new(metadata.clone())
            }
        );

        let mut reader = png::Decoder::new(BufReader::new(fs::File::open(&path).unwrap()))
            .read_info()
            .unwrap();
        let mut decoded = vec![0; reader.output_buffer_size().unwrap()];
        let frame = reader.next_frame(&mut decoded).unwrap();
        assert_eq!(&decoded[..frame.buffer_size()], pixels().as_slice());

        // Non-Latin-1 prompts force the A1111 summary into an iTXt chunk.
        let (latin1, utf8) = text_chunks(&path);
        assert!(latin1.is_empty());
        let parameters = &utf8
            .iter()
            .find(|(keyword, _)| keyword == PARAMETERS_KEYWORD)
            .unwrap()
            .1;
        assert_eq!(parameters, &a1111_parameters(&metadata));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn sampling_schedule_metadata_is_validated_and_round_trips() {
        let mut metadata = sample_metadata();
        metadata.steps = 3;
        metadata.flow_shift = Some(3.0);
        metadata.sigmas = Some(vec![1.0, 0.875, 0.5, 0.0]);
        let root = temp_dir("sampling-schedule");
        let path = root.join("scheduled.png");
        save_png(&path, 4, 3, &pixels(), Some(&metadata)).unwrap();
        assert_eq!(
            read_png_metadata(&path).unwrap().1,
            MetadataState::Recorded {
                metadata: Box::new(metadata.clone())
            }
        );

        for flow_shift in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            metadata.flow_shift = Some(flow_shift);
            assert!(!valid_metadata(&metadata));
        }
        metadata.flow_shift = None;
        for sigmas in [
            vec![],
            vec![1.0, 0.5],
            vec![0.0, 0.5, 0.25, 0.0],
            vec![1.0, 0.5, 0.5, 0.0],
            vec![1.0, f32::NAN, 0.5, 0.0],
            vec![1.0, 1.5, 0.5, 0.0],
        ] {
            metadata.sigmas = Some(sigmas);
            assert!(!valid_metadata(&metadata));
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn rgba_png_retains_pixels_and_generation_metadata() {
        let root = temp_dir("rgba-round-trip");
        let path = root.join("alpha.png");
        let metadata = sample_metadata();
        let pixels = [12, 34, 56, 0, 78, 90, 123, 128];
        save_png_rgba(&path, 2, 1, &pixels, Some(&metadata)).unwrap();
        assert_eq!(
            read_png_metadata(&path).unwrap().1,
            MetadataState::Recorded {
                metadata: Box::new(metadata)
            }
        );
        let mut reader = png::Decoder::new(BufReader::new(fs::File::open(&path).unwrap()))
            .read_info()
            .unwrap();
        let mut decoded = vec![0; reader.output_buffer_size().unwrap()];
        let frame = reader.next_frame(&mut decoded).unwrap();
        assert_eq!(frame.color_type, png::ColorType::Rgba);
        assert_eq!(&decoded[..frame.buffer_size()], &pixels);
    }

    #[test]
    fn source_ratings_round_trip_and_legacy_metadata_remains_unknown() {
        let root = temp_dir("content-rating");
        let path = root.join("flagged.png");
        let mut metadata = sample_metadata();
        metadata.content_rating = ContentRating::PotentialNsfw {
            source: RatingSource::Civitai,
        };
        save_png(&path, 4, 3, &pixels(), Some(&metadata)).unwrap();
        assert_eq!(
            read_png_metadata(&path).unwrap().1,
            MetadataState::Recorded {
                metadata: Box::new(metadata.clone())
            }
        );
        let mut legacy = serde_json::to_value(metadata).unwrap();
        legacy.as_object_mut().unwrap().remove("contentRating");
        assert_eq!(
            serde_json::from_value::<GenerationMetadata>(legacy)
                .unwrap()
                .content_rating,
            ContentRating::Unknown
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn adapter_metadata_requires_a_valid_explicit_v2_list() {
        let mut metadata = serde_json::to_value(sample_metadata()).unwrap();
        metadata["version"] = serde_json::json!(2);
        metadata["loras"] = serde_json::json!([{
            "displayName": "Detail adapter",
            "sha256": "a".repeat(64),
            "weight": -0.5
        }]);
        let MetadataState::Recorded { metadata: recorded } = parse_metadata(&metadata.to_string())
        else {
            panic!("valid v2 adapter metadata must be readable");
        };
        assert_eq!(
            serde_json::to_value(recorded).unwrap()["loras"],
            metadata["loras"]
        );

        metadata["loras"] = serde_json::json!([]);
        assert!(matches!(
            parse_metadata(&metadata.to_string()),
            MetadataState::Recorded { .. }
        ));
        metadata.as_object_mut().unwrap().remove("loras");
        assert_eq!(
            parse_metadata(&metadata.to_string()),
            MetadataState::Malformed
        );
        metadata["loras"] = serde_json::json!([{
            "displayName": "Invalid",
            "sha256": "a".repeat(64),
            "weight": 2.1
        }]);
        assert_eq!(
            parse_metadata(&metadata.to_string()),
            MetadataState::Malformed
        );
        metadata["version"] = serde_json::json!(1);
        assert_eq!(
            parse_metadata(&metadata.to_string()),
            MetadataState::Malformed
        );
    }

    #[test]
    fn image_to_image_metadata_round_trips_only_valid_source_identity_and_strength() {
        let mut metadata = sample_metadata();
        metadata.version = IMAGE_TO_IMAGE_METADATA_VERSION;
        metadata.image_to_image = Some(ImageToImageInfo {
            source_sha256: "ab".repeat(32),
            strength: 0.75,
        });
        let root = temp_dir("image-to-image-metadata");
        let path = root.join("generated.png");
        save_png(&path, 4, 3, &pixels(), Some(&metadata)).unwrap();
        assert_eq!(
            read_png_metadata(&path).unwrap().1,
            MetadataState::Recorded {
                metadata: Box::new(metadata.clone())
            }
        );

        for (sha256, strength) in [
            ("not-a-hash".to_owned(), 0.75),
            ("ab".repeat(32), 0.049),
            ("ab".repeat(32), 1.01),
            ("ab".repeat(32), f32::NAN),
        ] {
            metadata.image_to_image = Some(ImageToImageInfo {
                source_sha256: sha256,
                strength,
            });
            assert!(!valid_metadata(&metadata));
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn inpainting_metadata_requires_a_valid_source_and_mask_without_loras() {
        let mut metadata = serde_json::to_value(sample_metadata()).unwrap();
        metadata["version"] = serde_json::json!(5);
        metadata["imageToImage"] =
            serde_json::json!({"sourceSha256": "a".repeat(64), "strength": 0.75});
        metadata["inpainting"] = serde_json::json!({
            "maskSha256": "b".repeat(64),
            "feather": 12,
            "placement": "across_boundary"
        });
        assert!(matches!(
            parse_metadata(&metadata.to_string()),
            MetadataState::Recorded { .. }
        ));
        let valid = metadata.clone();
        for invalid in [
            serde_json::json!({"maskSha256": "bad", "feather": 12, "placement": "inside"}),
            serde_json::json!({"maskSha256": "b".repeat(64), "feather": 65, "placement": "inside"}),
            serde_json::json!({"maskSha256": "b".repeat(64), "feather": 1, "placement": "unknown"}),
        ] {
            metadata["inpainting"] = invalid;
            assert_eq!(
                parse_metadata(&metadata.to_string()),
                MetadataState::Malformed
            );
        }
        metadata = valid.clone();
        metadata.as_object_mut().unwrap().remove("imageToImage");
        assert_eq!(
            parse_metadata(&metadata.to_string()),
            MetadataState::Malformed
        );
        metadata = valid.clone();
        metadata["loras"] = serde_json::json!([]);
        assert_eq!(
            parse_metadata(&metadata.to_string()),
            MetadataState::Malformed
        );
        metadata = valid;
        metadata["version"] = serde_json::json!(3);
        assert_eq!(
            parse_metadata(&metadata.to_string()),
            MetadataState::Malformed
        );
    }

    #[test]
    fn around_mask_metadata_records_a_context_box_inside_the_full_size_output() {
        let mut metadata = serde_json::to_value(sample_metadata()).unwrap();
        metadata["version"] = serde_json::json!(6);
        metadata["width"] = serde_json::json!(1080);
        metadata["height"] = serde_json::json!(1920);
        metadata["imageToImage"] =
            serde_json::json!({"sourceSha256": "a".repeat(64), "strength": 1.0});
        let around = serde_json::json!({
            "maskSha256": "b".repeat(64),
            "feather": 25,
            "placement": "inside",
            "area": "around_mask",
            "contextBox": {"x": 583, "y": 56, "width": 405, "height": 405},
            "generationWidth": 512,
            "generationHeight": 512
        });
        metadata["inpainting"] = around.clone();
        let MetadataState::Recorded { metadata: parsed } = parse_metadata(&metadata.to_string())
        else {
            panic!("around-mask metadata must parse");
        };
        assert_eq!(serde_json::to_value(&parsed.inpainting).unwrap(), around);
        let valid = metadata.clone();
        for (field, value) in [
            (
                "contextBox",
                serde_json::json!({"x": 900, "y": 0, "width": 405, "height": 405}),
            ),
            ("contextBox", serde_json::Value::Null),
            ("generationWidth", serde_json::Value::Null),
            ("area", serde_json::json!("whole_image")),
        ] {
            metadata = valid.clone();
            metadata["inpainting"][field] = value;
            assert_eq!(
                parse_metadata(&metadata.to_string()),
                MetadataState::Malformed,
                "{field}"
            );
        }
        metadata = valid;
        metadata["version"] = serde_json::json!(5);
        assert_eq!(
            parse_metadata(&metadata.to_string()),
            MetadataState::Malformed,
            "whole-image metadata cannot carry an around-mask area"
        );
    }

    #[test]
    fn filled_masked_content_requires_version_seven_for_either_area() {
        let mut metadata = serde_json::to_value(sample_metadata()).unwrap();
        metadata["version"] = serde_json::json!(7);
        metadata["width"] = serde_json::json!(1080);
        metadata["height"] = serde_json::json!(1920);
        metadata["imageToImage"] =
            serde_json::json!({"sourceSha256": "a".repeat(64), "strength": 1.0});
        let whole = serde_json::json!({
            "maskSha256": "b".repeat(64),
            "feather": 8,
            "placement": "inside",
            "content": "surroundings"
        });
        let around = serde_json::json!({
            "maskSha256": "b".repeat(64),
            "feather": 8,
            "placement": "inside",
            "area": "around_mask",
            "contextBox": {"x": 0, "y": 0, "width": 512, "height": 512},
            "generationWidth": 512,
            "generationHeight": 512,
            "content": "surroundings"
        });
        for inpainting in [&whole, &around] {
            metadata["inpainting"] = inpainting.clone();
            let MetadataState::Recorded { metadata: parsed } =
                parse_metadata(&metadata.to_string())
            else {
                panic!("filled metadata must parse");
            };
            assert_eq!(
                serde_json::to_value(&parsed.inpainting).unwrap(),
                *inpainting
            );
            assert_eq!(
                parsed.inpainting.unwrap().content,
                MaskedContent::Surroundings
            );
        }
        let mut original = whole.clone();
        original.as_object_mut().unwrap().remove("content");
        metadata["inpainting"] = original;
        assert_eq!(
            parse_metadata(&metadata.to_string()),
            MetadataState::Malformed,
            "version 7 always records a filled area"
        );
        metadata["version"] = serde_json::json!(5);
        metadata["inpainting"] = whole.clone();
        assert_eq!(
            parse_metadata(&metadata.to_string()),
            MetadataState::Malformed,
            "older versions cannot carry a filled area"
        );
        metadata["version"] = serde_json::json!(7);
        let mut unknown = whole;
        unknown["content"] = serde_json::json!("noise");
        metadata["inpainting"] = unknown;
        assert_eq!(
            parse_metadata(&metadata.to_string()),
            MetadataState::Malformed
        );
    }

    #[test]
    fn masked_adapter_metadata_preserves_all_inputs_for_both_areas_and_contents() {
        let mut metadata = serde_json::to_value(sample_metadata()).unwrap();
        metadata["version"] = serde_json::json!(8);
        metadata["width"] = serde_json::json!(1080);
        metadata["height"] = serde_json::json!(1920);
        metadata["imageToImage"] =
            serde_json::json!({"sourceSha256": "a".repeat(64), "strength": 0.75});
        metadata["loras"] =
            serde_json::json!([{"displayName": "Style", "sha256": "c".repeat(64), "weight": 0.75}]);
        let whole = serde_json::json!({
            "maskSha256": "b".repeat(64),
            "feather": 8,
            "placement": "inside"
        });
        let around = serde_json::json!({
            "maskSha256": "b".repeat(64),
            "feather": 8,
            "placement": "inside",
            "area": "around_mask",
            "contextBox": {"x": 0, "y": 0, "width": 512, "height": 512},
            "generationWidth": 512,
            "generationHeight": 512
        });
        for area in [&whole, &around] {
            for filled in [false, true] {
                let mut mask = area.clone();
                if filled {
                    mask["content"] = serde_json::json!("surroundings");
                }
                metadata["inpainting"] = mask;
                let MetadataState::Recorded { metadata: recorded } =
                    parse_metadata(&metadata.to_string())
                else {
                    panic!("masked LoRA metadata must parse");
                };
                assert_eq!(
                    serde_json::to_value(&recorded.loras).unwrap(),
                    metadata["loras"]
                );
            }
        }
        metadata["loras"] = serde_json::json!([]);
        assert!(matches!(
            parse_metadata(&metadata.to_string()),
            MetadataState::Recorded { .. }
        ));
        let valid = metadata.clone();
        for missing in ["loras", "imageToImage", "inpainting"] {
            metadata = valid.clone();
            metadata.as_object_mut().unwrap().remove(missing);
            assert_eq!(
                parse_metadata(&metadata.to_string()),
                MetadataState::Malformed,
                "{missing} is required"
            );
        }
        metadata = valid;
        metadata["inpainting"]["contextBox"]["x"] = serde_json::json!(1080);
        assert_eq!(
            parse_metadata(&metadata.to_string()),
            MetadataState::Malformed
        );
    }

    #[test]
    fn combined_metadata_requires_and_preserves_a_valid_source_and_adapter_list() {
        let mut metadata = sample_metadata();
        metadata.version = IMAGE_TO_IMAGE_LORA_METADATA_VERSION;
        metadata.image_to_image = Some(ImageToImageInfo {
            source_sha256: "ab".repeat(32),
            strength: 0.65,
        });
        metadata.loras = Some(vec![LoraInfo {
            display_name: "Style".to_owned(),
            sha256: "cd".repeat(32),
            weight: 0.75,
        }]);
        let json = serde_json::to_string(&metadata).unwrap();
        assert_eq!(
            parse_metadata(&json),
            MetadataState::Recorded {
                metadata: Box::new(metadata.clone())
            }
        );

        metadata.loras = Some(Vec::new());
        assert!(valid_metadata(&metadata));
        metadata.loras = None;
        assert!(!valid_metadata(&metadata));
        metadata.loras = Some(vec![LoraInfo {
            display_name: "Style".to_owned(),
            sha256: "cd".repeat(32),
            weight: 2.01,
        }]);
        assert!(!valid_metadata(&metadata));
        metadata.loras = Some(Vec::new());
        metadata.image_to_image.as_mut().unwrap().strength = 0.049;
        assert!(!valid_metadata(&metadata));
        metadata.image_to_image.as_mut().unwrap().strength = 0.65;
        metadata.loras = Some(vec![
            LoraInfo {
                display_name: "Style".to_owned(),
                sha256: "cd".repeat(32),
                weight: 1.0,
            },
            LoraInfo {
                display_name: "Duplicate".to_owned(),
                sha256: "CD".repeat(32),
                weight: 0.5,
            },
        ]);
        assert!(!valid_metadata(&metadata));
        metadata.loras = Some(Vec::new());
        metadata.image_to_image = None;
        assert!(!valid_metadata(&metadata));
    }

    #[test]
    fn writes_an_automatic1111_summary_as_latin1_text_when_possible() {
        let mut metadata = sample_metadata();
        metadata.prompt = "a red kite".to_owned();
        assert_eq!(
            a1111_parameters(&metadata),
            "a red kite\nNegative prompt: blurry\nSteps: 20, Sampler: DPM++ 2M, \
             Schedule type: Karras, CFG scale: 7.5, Seed: 4294967295, Size: 4x3, \
             Model hash: ababababab, Model: \"Realistic Vision, v5.1\", Version: DM Studio 0.1.0"
        );
        metadata.negative_prompt.clear();
        metadata.scheduler = "discrete".to_owned();
        metadata.sampler = "euler_a".to_owned();
        let text = a1111_parameters(&metadata);
        assert!(!text.contains("Negative prompt"));
        assert!(!text.contains("Schedule type"));
        assert!(text.contains("Sampler: Euler a,"));

        let root = temp_dir("latin1");
        let path = root.join("kite.png");
        save_png(&path, 4, 3, &pixels(), Some(&metadata)).unwrap();
        let (latin1, utf8) = text_chunks(&path);
        assert_eq!(latin1, vec![(PARAMETERS_KEYWORD.to_owned(), text)]);
        assert_eq!(utf8.len(), 1);
        assert_eq!(utf8[0].0, METADATA_KEYWORD);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn reports_missing_unsupported_malformed_and_unreadable_metadata() {
        let root = temp_dir("states");
        let plain = root.join("plain.png");
        save_png(&plain, 4, 3, &pixels(), None).unwrap();
        assert_eq!(
            read_png_metadata(&plain).unwrap(),
            (Some((4, 3)), MetadataState::Missing)
        );

        let write_chunk = |name: &str, text: &str| {
            let path = root.join(name);
            let mut encoder =
                png::Encoder::new(BufWriter::new(fs::File::create(&path).unwrap()), 4, 3);
            encoder.set_color(png::ColorType::Rgb);
            encoder.set_depth(png::BitDepth::Eight);
            encoder
                .add_itxt_chunk(METADATA_KEYWORD.to_owned(), text.to_owned())
                .unwrap();
            let mut writer = encoder.write_header().unwrap();
            writer.write_image_data(&pixels()).unwrap();
            writer.finish().unwrap();
            read_png_metadata(&path).unwrap().1
        };
        let mut newer = serde_json::to_value(sample_metadata()).unwrap();
        newer["version"] = (REFERENCE_IMAGE_METADATA_VERSION + 1).into();
        assert_eq!(
            write_chunk("newer.png", &newer.to_string()),
            MetadataState::Unsupported {
                version: Some(u64::from(REFERENCE_IMAGE_METADATA_VERSION + 1))
            }
        );
        assert_eq!(
            write_chunk("other.png", r#"{"schema":"other","version":1}"#),
            MetadataState::Unsupported { version: Some(1) }
        );
        let mut incomplete = serde_json::to_value(sample_metadata()).unwrap();
        incomplete.as_object_mut().unwrap().remove("seed");
        assert_eq!(
            write_chunk("incomplete.png", &incomplete.to_string()),
            MetadataState::Malformed
        );
        assert_eq!(write_chunk("garbage.png", "{"), MetadataState::Malformed);

        let broken = root.join("broken.png");
        fs::write(&broken, b"not a png").unwrap();
        assert_eq!(
            read_png_metadata(&broken).unwrap(),
            (None, MetadataState::Unreadable)
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn lists_saved_pngs_newest_first_and_ignores_everything_else() {
        let root = temp_dir("list");
        assert!(list_outputs(&root.join("absent")).unwrap().is_empty());

        let mut older = sample_metadata();
        older.created_at_unix_ms = 1_000;
        save_png(&root.join("b-older.png"), 4, 3, &pixels(), Some(&older)).unwrap();
        let mut newer = sample_metadata();
        newer.created_at_unix_ms = 3_000;
        save_png(&root.join("a-newer.png"), 4, 3, &pixels(), Some(&newer)).unwrap();
        save_png(&root.join("legacy.png"), 4, 3, &pixels(), None).unwrap();
        fs::write(root.join("job.png.partial"), b"partial").unwrap();
        fs::write(root.join("notes.txt"), b"text").unwrap();
        fs::write(root.join(".hidden.png"), b"hidden").unwrap();
        fs::create_dir_all(root.join("folder.png")).unwrap();

        let images = list_outputs(&root).unwrap();
        let names: Vec<_> = images.iter().map(|image| image.name.as_str()).collect();
        // The legacy image sorts by its (current) modification time.
        assert_eq!(names, ["legacy.png", "a-newer.png", "b-older.png"]);
        assert_eq!(images[0].metadata, MetadataState::Missing);
        assert_eq!((images[1].width, images[1].height), (Some(4), Some(3)));
        assert!(images[1].size_bytes > 0);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn resolves_and_deletes_only_plain_output_files() {
        let root = temp_dir("paths");
        let outputs = root.join("outputs");
        fs::create_dir_all(&outputs).unwrap();
        fs::write(root.join("outside.png"), b"keep").unwrap();
        save_png(&outputs.join("gen-1-1.png"), 4, 3, &pixels(), None).unwrap();

        for name in [
            "",
            "../outside.png",
            "..",
            ".hidden.png",
            "nested/gen.png",
            "gen.txt",
            "gen 1.png",
            &format!("{}.png", "a".repeat(MAX_OUTPUT_NAME_CHARS)),
        ] {
            assert!(matches!(
                output_path(&outputs, name),
                Err(GalleryError::InvalidName)
            ));
        }
        assert!(matches!(
            output_path(&outputs, "absent.png"),
            Err(GalleryError::NotFound)
        ));
        assert_eq!(
            output_path(&outputs, "gen-1-1.png").unwrap(),
            outputs.join("gen-1-1.png")
        );

        delete_output(&outputs, "gen-1-1.png").unwrap();
        assert!(!outputs.join("gen-1-1.png").exists());
        assert!(matches!(
            delete_output(&outputs, "gen-1-1.png"),
            Err(GalleryError::NotFound)
        ));
        assert!(root.join("outside.png").exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn does_not_follow_links_out_of_the_outputs_directory() {
        let root = temp_dir("links");
        let outputs = root.join("outputs");
        fs::create_dir_all(&outputs).unwrap();
        let outside = root.join("outside.png");
        save_png(&outside, 4, 3, &pixels(), None).unwrap();
        std::os::unix::fs::symlink(&outside, outputs.join("link.png")).unwrap();
        assert!(list_outputs(&outputs).unwrap().is_empty());
        assert!(matches!(
            output_path(&outputs, "link.png"),
            Err(GalleryError::NotFound)
        ));
        assert!(delete_output(&outputs, "link.png").is_err());
        assert!(outside.exists());
        fs::remove_dir_all(root).unwrap();
    }
}
