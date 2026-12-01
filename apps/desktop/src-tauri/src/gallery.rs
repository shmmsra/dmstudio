//! Tauri adapter for the gallery: saved outputs, their embedded metadata, and
//! "re-run with these settings" checks. PNGs keep portable metadata; the
//! SQLite index serves listings (ADR-032).

use super::generation::{
    apply_around_mask_region, generation_loras, generation_models, generation_spec,
    inpainting_backend_supported, inpainting_model_identity_supported, metadata_components,
    validate_retained_mask, validate_retained_source_image, GenerationInput, GenerationLora,
    GenerationModel, GenerationPaths, GenerationState, LoraRerun, LoraRerunSource, LoraSelection,
    ReadyModel, MAX_SEED,
};
use super::{StorageState, API_VERSION};
use dmstudio_data::gallery::{
    self, ComponentInfo, GalleryError, GalleryImage, GenerationMetadata, RuntimeInfo,
};
use dmstudio_resolver::{validate_generation_settings, AllowedCategory, GenerationSettings};
use dmstudio_worker::inpaint::{InpaintArea, InpaintRegion};
use dmstudio_worker::queue::SettingsKind;
use dmstudio_worker::supervisor::file_sha256;
use serde::Serialize;
use std::fs;
use tauri::{AppHandle, State};
use tauri_plugin_opener::OpenerExt;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GalleryImagesResponse {
    api_version: &'static str,
    images: Vec<GalleryImage>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RerunStatus {
    /// Model/settings match. A retained image source is checked separately.
    Ready,
    /// Re-run is possible; `differences` explains what is not the same.
    Changed,
    /// Re-run is not possible; `differences` explains why.
    Blocked,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RerunDifference {
    code: &'static str,
    blocking: bool,
    message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GalleryRerunResponse {
    api_version: &'static str,
    name: String,
    status: RerunStatus,
    differences: Vec<RerunDifference>,
    /// The Create request that repeats this image; absent when blocked.
    request: Option<GenerationInput>,
}

fn sampler_category(name: &str) -> Option<AllowedCategory> {
    match name {
        "euler" => Some(AllowedCategory::Euler),
        "euler_a" => Some(AllowedCategory::EulerA),
        "heun" => Some(AllowedCategory::Heun),
        "dpmpp2m" => Some(AllowedCategory::Dpmpp2m),
        _ => None,
    }
}

fn scheduler_category(name: &str) -> Option<AllowedCategory> {
    match name {
        "discrete" => Some(AllowedCategory::Normal),
        "karras" => Some(AllowedCategory::Karras),
        "exponential" => Some(AllowedCategory::Exponential),
        "sgm_uniform" => Some(AllowedCategory::SgmUniform),
        "flux" => Some(AllowedCategory::Flux),
        _ => None,
    }
}

fn short(value: &str) -> &str {
    value.get(..12).unwrap_or(value)
}

fn kind_name(kind: &str) -> &str {
    match kind {
        "setup" => "setup",
        "family" => "family default",
        other => other,
    }
}

fn settings_kind_name(kind: SettingsKind) -> &'static str {
    match kind {
        SettingsKind::Setup => "setup",
        SettingsKind::Family => "family",
    }
}

fn difference(code: &'static str, blocking: bool, message: String) -> RerunDifference {
    RerunDifference {
        code,
        blocking,
        message,
    }
}

fn runtime_differences(recorded: &RuntimeInfo, current: &RuntimeInfo) -> Option<RerunDifference> {
    if recorded.name != current.name || recorded.version != current.version {
        return Some(difference(
            "runtime_changed",
            false,
            format!(
                "This image was made with image engine {} {}; this device has {} {}. The new image may not match exactly.",
                recorded.name,
                short(&recorded.version),
                current.name,
                short(&current.version)
            ),
        ));
    }
    if recorded.backend != current.backend {
        return Some(difference(
            "backend_changed",
            false,
            format!(
                "This image was made with the {} graphics backend; this device uses {}. The new image may not match exactly.",
                recorded.backend.to_uppercase(),
                current.backend.to_uppercase()
            ),
        ));
    }
    match (&recorded.bridge_sha256, &current.bridge_sha256) {
        (Some(recorded), Some(current)) if recorded != current => Some(difference(
            "runtime_build_changed",
            false,
            "This image was made with a different build of the image engine. The new image may not match exactly.".to_owned(),
        )),
        _ => None,
    }
}

fn recorded_lora_differences(
    loras: &[gallery::LoraInfo],
    inventory: &[GenerationLora],
) -> Vec<RerunDifference> {
    let missing = loras
        .iter()
        .filter(|recorded| {
            !inventory.iter().any(|adapter| {
                adapter.available && adapter.sha256.eq_ignore_ascii_case(&recorded.sha256)
            })
        })
        .map(|recorded| format!("{} ({})", recorded.display_name, short(&recorded.sha256)))
        .collect::<Vec<_>>();
    if missing.is_empty() {
        Vec::new()
    } else {
        vec![difference(
            "loras_missing",
            false,
            format!(
                "These recorded LoRAs are missing or changed: {}. Re-import them, or explicitly confirm their removal or replacement in Create.",
                missing.join(", ")
            ),
        )]
    }
}

/// Compares an image's recorded settings with what this device can run now.
/// Prefers the exact file set, otherwise explains the first ready replacement.
pub(super) fn rerun_check(
    metadata: &GenerationMetadata,
    models: &[(GenerationModel, Option<ReadyModel>)],
    runtime: &RuntimeInfo,
) -> (RerunStatus, Vec<RerunDifference>, Option<GenerationInput>) {
    let blocked = |differences| (RerunStatus::Blocked, differences, None);
    let Some(sha256) = metadata.model_sha256() else {
        return blocked(vec![difference(
            "model_not_recorded",
            true,
            "This image doesn't record which model file made it, so it can't be repeated."
                .to_owned(),
        )]);
    };
    if metadata.model.components.iter().any(|component| {
        component.sha256.len() != 64
            || !component
                .sha256
                .bytes()
                .all(|byte| byte.is_ascii_hexdigit())
    }) {
        return blocked(vec![difference(
            "model_not_recorded",
            true,
            "This image doesn't contain valid model-file checksums, so it can't be repeated."
                .to_owned(),
        )]);
    }
    let available = models
        .iter()
        .filter_map(|(model, ready)| Some((model, ready.as_ref()?)))
        .filter(|(_, ready)| {
            if metadata.reference_image.is_some() {
                ready.reference_image
            } else if ready.reference_image {
                false
            } else if metadata.inpainting.is_some() {
                inpainting_backend_supported(&runtime.backend)
                    && inpainting_model_identity_supported(
                        &ready.architecture,
                        &ready.model_sha256,
                        &ready.components,
                    )
            } else {
                !ready.inpainting_only
            }
        })
        .collect::<Vec<_>>();
    let candidates = available
        .iter()
        .copied()
        .filter(|(_, ready)| {
            ready.model_sha256.eq_ignore_ascii_case(sha256)
                && same_components(
                    &metadata_components(&ready.model_sha256, &ready.components),
                    &metadata.model.components,
                )
        })
        .collect::<Vec<_>>();
    let exact = candidates
        .iter()
        .find(|(_, ready)| {
            settings_kind_name(ready.settings.kind) == metadata.settings.kind
                && ready.settings.id == metadata.settings.id
        })
        .or_else(|| candidates.first())
        .copied();
    let (model, ready, replaced) = match exact {
        Some((model, ready)) => (model, ready, false),
        None => match available.first().copied() {
            Some((model, ready)) => (model, ready, true),
            None => {
                return blocked(vec![difference(
                    "model_missing",
                    true,
                    format!(
                        "{} (checksum begins {}) isn't ready on this device, and no model is ready to create with. Download or import a model in Models, then try again.",
                        metadata.model.display_name,
                        short(sha256)
                    ),
                )]);
            }
        },
    };

    let mut differences = Vec::new();
    if replaced {
        differences.push(difference(
            "model_replaced",
            false,
            format!(
                "{} or its recorded files aren't ready on this device. Re-run will use {} with a different file set; the new image may be different.",
                metadata.model.display_name, model.display_name
            ),
        ));
    } else {
        let recorded = &metadata.settings;
        let current = &ready.settings;
        let same_source =
            settings_kind_name(current.kind) == recorded.kind && current.id == recorded.id;
        if same_source && current.revision != recorded.revision {
            differences.push(difference(
                "settings_changed",
                false,
                format!(
                    "This image used {} settings revision {}; this device now has revision {}. The image's own size, steps, guidance, sampler, and scheduler are reused; only the allowed ranges come from the new revision.",
                    model.settings_name, recorded.revision, current.revision
                ),
            ));
        } else if !same_source {
            differences.push(difference(
                "settings_source_changed",
                false,
                format!(
                    "This image used the \"{}\" {} settings; on this device the same file uses the {} {} settings. The image's own values are reused.",
                    recorded.id,
                    kind_name(&recorded.kind),
                    model.settings_name,
                    kind_name(settings_kind_name(current.kind))
                ),
            ));
        }
    }

    let around_mask = metadata
        .inpainting
        .as_ref()
        .filter(|mask| mask.area == gallery::InpaintArea::AroundMask);
    let recorded_settings = match (
        sampler_category(&metadata.sampler),
        scheduler_category(&metadata.scheduler),
    ) {
        (Some(sampler), Some(scheduler)) => Some(GenerationSettings {
            // Around-mask images are saved at source size but generated smaller.
            width: around_mask
                .and_then(|mask| mask.generation_width)
                .unwrap_or(metadata.width),
            height: around_mask
                .and_then(|mask| mask.generation_height)
                .unwrap_or(metadata.height),
            steps: metadata.steps,
            cfg_scale: f64::from(metadata.cfg_scale),
            sampler,
            scheduler,
            flow_shift: metadata.flow_shift.map(f64::from),
            sigmas: metadata
                .sigmas
                .as_ref()
                .map(|values| values.iter().map(|value| f64::from(*value)).collect()),
        }),
        _ => None,
    };
    let settings = match recorded_settings {
        Some(settings)
            if !replaced || validate_generation_settings(&ready.options, &settings).is_ok() =>
        {
            settings
        }
        _ if replaced => {
            differences.push(difference(
                "settings_defaulted",
                false,
                format!(
                    "The saved settings aren't supported by {}. Its recommended defaults will be used instead.",
                    model.display_name
                ),
            ));
            ready.options.defaults.clone()
        }
        _ => {
            differences.push(difference(
                "setting_unavailable",
                true,
                format!(
                    "This image used sampler \"{}\" with scheduler \"{}\", which this version of DM Studio can't use.",
                    metadata.sampler, metadata.scheduler
                ),
            ));
            return blocked(differences);
        }
    };
    let seed = u64::try_from(metadata.seed)
        .ok()
        .filter(|seed| *seed <= MAX_SEED);
    let Some(seed) = seed else {
        differences.push(difference(
            "setting_out_of_range",
            true,
            format!(
                "This image's seed {} is outside the range DM Studio can use (0 to {MAX_SEED}).",
                metadata.seed
            ),
        ));
        return blocked(differences);
    };
    let negative_prompt = if replaced
        && ready.options.cfg_scale.maximum <= 1.0
        && !metadata.negative_prompt.trim().is_empty()
    {
        differences.push(difference(
            "negative_prompt_unavailable",
            false,
            format!(
                "{} doesn't use a negative prompt, so the saved negative prompt won't be used.",
                model.display_name
            ),
        ));
        String::new()
    } else {
        metadata.negative_prompt.clone()
    };
    let input = GenerationInput {
        model_id: model.id.clone(),
        prompt: metadata.prompt.clone(),
        negative_prompt,
        settings,
        seed: Some(seed),
        loras: metadata.loras.as_ref().map(|loras| {
            loras
                .iter()
                .map(|lora| LoraSelection {
                    sha256: lora.sha256.clone(),
                    weight: lora.weight,
                })
                .collect()
        }),
        image_to_image: metadata.image_to_image.as_ref().map(|image| {
            dmstudio_worker::queue::ImageToImageSpec {
                source_sha256: image.source_sha256.clone(),
                strength: image.strength,
            }
        }),
        inpainting: metadata.inpainting.as_ref().map(|mask| {
            dmstudio_worker::queue::InpaintingSpec {
                mask_sha256: mask.mask_sha256.clone(),
                feather: mask.feather,
                placement: match mask.placement {
                    gallery::FeatherPlacement::Inside => {
                        dmstudio_worker::protocol::FeatherPlacement::Inside
                    }
                    gallery::FeatherPlacement::AcrossBoundary => {
                        dmstudio_worker::protocol::FeatherPlacement::AcrossBoundary
                    }
                },
                area: match mask.area {
                    gallery::InpaintArea::WholeImage => InpaintArea::WholeImage,
                    gallery::InpaintArea::AroundMask => InpaintArea::AroundMask,
                },
                region: mask.context_box.map(|area| InpaintRegion {
                    x: area.x,
                    y: area.y,
                    width: area.width,
                    height: area.height,
                    source_width: metadata.width,
                    source_height: metadata.height,
                }),
                content: match mask.content {
                    gallery::MaskedContent::Original => {
                        dmstudio_worker::protocol::MaskedContent::Original
                    }
                    gallery::MaskedContent::Surroundings => {
                        dmstudio_worker::protocol::MaskedContent::Surroundings
                    }
                },
            }
        }),
        lora_confirmation: None,
        reference_image: metadata.reference_image.as_ref().map(|image| {
            dmstudio_worker::queue::ReferenceImageSpec {
                source_sha256: image.source_sha256.clone(),
            }
        }),
        lora_rerun: None,
    };
    if let Err(error) = generation_spec(input.clone(), ready, seed) {
        differences.push(difference(
            "setting_out_of_range",
            true,
            format!(
                "This image's saved request can't be used with {} now: {error}",
                model.settings_name
            ),
        ));
        return blocked(differences);
    }

    differences.extend(runtime_differences(&metadata.runtime, runtime));
    let status = if differences.is_empty() {
        RerunStatus::Ready
    } else {
        RerunStatus::Changed
    };
    (status, differences, Some(input))
}

pub(super) fn rerun_check_with_inputs(
    metadata: &GenerationMetadata,
    models: &[(GenerationModel, Option<ReadyModel>)],
    runtime: &RuntimeInfo,
    paths: &GenerationPaths,
) -> (RerunStatus, Vec<RerunDifference>, Option<GenerationInput>) {
    let (mut status, mut differences, mut request) = rerun_check(metadata, models, runtime);
    if let Some(image) = &metadata.reference_image {
        if let Err(error) = validate_retained_source_image(paths, &image.source_sha256) {
            status = RerunStatus::Blocked;
            differences.push(difference(
                "source_unavailable",
                true,
                format!("The recorded reference image is unavailable: {error} Start a new session in Create and select a reference image."),
            ));
            request = None;
        }
    }
    if let (Some(mask), Some(source)) = (
        metadata.inpainting.as_ref(),
        metadata.image_to_image.as_ref(),
    ) {
        match validate_retained_mask(paths, &mask.mask_sha256, &source.source_sha256) {
            Err(error) => {
                status = RerunStatus::Blocked;
                differences.push(difference(
                    "mask_unavailable",
                    true,
                    format!(
                        "The recorded mask or source is unavailable: {error} Select the source and paint a new mask in Create."
                    ),
                ));
                request = None;
            }
            Ok(geometry) => {
                let ready = request.as_ref().and_then(|input| {
                    models
                        .iter()
                        .find(|(model, _)| model.id == input.model_id)
                        .and_then(|(_, ready)| ready.as_ref())
                });
                if let (Some(input), Some(ready)) = (request.clone(), ready) {
                    let mut placed = input.clone();
                    match apply_around_mask_region(&mut placed, ready, Some(geometry)) {
                        Err(error) => {
                            status = RerunStatus::Blocked;
                            differences.push(difference("setting_out_of_range", true, error));
                            request = None;
                        }
                        Ok(())
                            if placed.inpainting.as_ref().and_then(|mask| mask.region)
                                != input.inpainting.as_ref().and_then(|mask| mask.region)
                                || placed.settings.width != input.settings.width
                                || placed.settings.height != input.settings.height =>
                        {
                            if status == RerunStatus::Ready {
                                status = RerunStatus::Changed;
                            }
                            differences.push(difference(
                                "inpainting_area_changed",
                                false,
                                format!(
                                    "The area around the mask will be generated at {} × {} for this model instead of the recorded size.",
                                    placed.settings.width, placed.settings.height
                                ),
                            ));
                            request = Some(placed);
                        }
                        Ok(()) => {}
                    }
                }
            }
        }
    }
    (status, differences, request)
}

/// Whether two component lists name the same files in the same roles.
fn same_components(left: &[ComponentInfo], right: &[ComponentInfo]) -> bool {
    let key = |components: &[ComponentInfo]| {
        let mut key = components
            .iter()
            .map(|component| {
                (
                    component.role.clone(),
                    component.sha256.to_ascii_lowercase(),
                )
            })
            .collect::<Vec<_>>();
        key.sort();
        key
    };
    key(left) == key(right)
}

fn gallery_error(error: GalleryError) -> String {
    error.to_string()
}

#[tauri::command]
pub async fn list_gallery_images(
    generation: State<'_, GenerationState>,
    storage: State<'_, StorageState>,
) -> Result<GalleryImagesResponse, String> {
    let outputs_dir = generation.paths.outputs_dir.clone();
    let registry = storage.registry.clone();
    let images = tauri::async_runtime::spawn_blocking(move || {
        registry
            .list_gallery_index(&outputs_dir)
            .map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| format!("Gallery listing task failed: {error}"))??;
    Ok(GalleryImagesResponse {
        api_version: API_VERSION,
        images,
    })
}

#[tauri::command]
pub async fn sync_gallery_images(
    generation: State<'_, GenerationState>,
    storage: State<'_, StorageState>,
) -> Result<GalleryImagesResponse, String> {
    let outputs = generation.paths.outputs_dir.clone();
    let registry = storage.registry.clone();
    let images = tauri::async_runtime::spawn_blocking(move || {
        registry
            .sync_gallery_index(&outputs)
            .map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| format!("Gallery synchronization task failed: {error}"))??;
    super::generation::prune_generation_source_images(&generation)?;
    Ok(GalleryImagesResponse {
        api_version: API_VERSION,
        images,
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GalleryImageResponse {
    api_version: &'static str,
    image: GalleryImage,
}

#[tauri::command]
pub async fn get_gallery_image_details(
    name: String,
    generation: State<'_, GenerationState>,
    storage: State<'_, StorageState>,
) -> Result<GalleryImageResponse, String> {
    let outputs = generation.paths.outputs_dir.clone();
    let registry = storage.registry.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut image = gallery::output_info(&outputs, &name).map_err(gallery_error)?;
        registry
            .annotate_gallery_images(std::slice::from_mut(&mut image))
            .map_err(|error| error.to_string())?;
        Ok(GalleryImageResponse {
            api_version: API_VERSION,
            image,
        })
    })
    .await
    .map_err(|error| format!("Image details task failed: {error}"))?
}

#[tauri::command]
pub async fn set_gallery_image_content_rating(
    name: String,
    flagged: bool,
    generation: State<'_, GenerationState>,
    storage: State<'_, StorageState>,
) -> Result<GalleryImageResponse, String> {
    let outputs = generation.paths.outputs_dir.clone();
    let registry = storage.registry.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut image = gallery::output_info(&outputs, &name).map_err(gallery_error)?;
        registry
            .set_image_content_rating(&image, flagged)
            .map_err(|error| error.to_string())?;
        registry
            .annotate_gallery_images(std::slice::from_mut(&mut image))
            .map_err(|error| error.to_string())?;
        Ok(GalleryImageResponse {
            api_version: API_VERSION,
            image,
        })
    })
    .await
    .map_err(|error| format!("Image label task failed: {error}"))?
}

/// Returns a saved image's PNG bytes.
#[tauri::command]
pub async fn get_gallery_image(
    name: String,
    generation: State<'_, GenerationState>,
) -> Result<tauri::ipc::Response, String> {
    let outputs_dir = generation.paths.outputs_dir.clone();
    let bytes = tauri::async_runtime::spawn_blocking(move || {
        let path = gallery::output_path(&outputs_dir, &name).map_err(gallery_error)?;
        fs::read(path).map_err(|error| gallery_error(error.into()))
    })
    .await
    .map_err(|error| format!("Image read task failed: {error}"))??;
    Ok(tauri::ipc::Response::new(bytes))
}

fn gallery_thumbnail(input: impl std::io::BufRead + std::io::Seek) -> Result<Vec<u8>, String> {
    let mut decoder = png::Decoder::new_with_limits(
        input,
        png::Limits {
            bytes: 128 * 1024 * 1024,
        },
    );
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().map_err(|error| error.to_string())?;
    let size = reader
        .output_buffer_size()
        .filter(|size| *size <= 128 * 1024 * 1024)
        .ok_or("The saved image is too large to preview.")?;
    let mut pixels = vec![0; size];
    let info = reader
        .next_frame(&mut pixels)
        .map_err(|error| error.to_string())?;
    pixels.truncate(info.buffer_size());
    let has_alpha = matches!(
        info.color_type,
        png::ColorType::Rgba | png::ColorType::GrayscaleAlpha
    );
    let image = match info.color_type {
        png::ColorType::Rgb => image::RgbImage::from_raw(info.width, info.height, pixels)
            .map(image::DynamicImage::ImageRgb8),
        png::ColorType::Rgba => image::RgbaImage::from_raw(info.width, info.height, pixels)
            .map(image::DynamicImage::ImageRgba8),
        png::ColorType::Grayscale => image::GrayImage::from_raw(info.width, info.height, pixels)
            .map(image::DynamicImage::ImageLuma8),
        png::ColorType::GrayscaleAlpha => {
            image::GrayAlphaImage::from_raw(info.width, info.height, pixels)
                .map(image::DynamicImage::ImageLumaA8)
        }
        png::ColorType::Indexed => None,
    }
    .ok_or("The saved image could not be decoded.")?;
    let thumbnail = image.thumbnail(info.width.min(256), info.height.min(256));
    let mut bytes = Vec::new();
    if has_alpha {
        let rgba = thumbnail.to_rgba8();
        gallery::write_png_rgba(&mut bytes, rgba.width(), rgba.height(), rgba.as_raw(), None)
            .map_err(|error| error.to_string())?;
    } else {
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 85)
            .encode_image(&thumbnail.to_rgb8())
            .map_err(|error| error.to_string())?;
    }
    Ok(bytes)
}

#[tauri::command]
pub async fn get_gallery_thumbnail(
    name: String,
    generation: State<'_, GenerationState>,
) -> Result<tauri::ipc::Response, String> {
    let outputs = generation.paths.outputs_dir.clone();
    let bytes = tauri::async_runtime::spawn_blocking(move || {
        let path = gallery::output_path(&outputs, &name).map_err(gallery_error)?;
        let file = fs::File::open(path).map_err(|error| error.to_string())?;
        if file.metadata().map_err(|error| error.to_string())?.len() > 64 * 1024 * 1024 {
            return Err("The saved image is too large to preview.".to_owned());
        }
        gallery_thumbnail(std::io::BufReader::new(file))
    })
    .await
    .map_err(|error| format!("Thumbnail task failed: {error}"))??;
    Ok(tauri::ipc::Response::new(bytes))
}

#[tauri::command]
pub async fn check_gallery_rerun(
    name: String,
    storage: State<'_, StorageState>,
    generation: State<'_, GenerationState>,
) -> Result<GalleryRerunResponse, String> {
    let outputs_dir = generation.paths.outputs_dir.clone();
    let generation_paths = generation.paths.clone();
    let registry = storage.registry.clone();
    let store = storage.component_store.clone();
    let runtime = std::sync::Arc::clone(&generation.runtime);
    tauri::async_runtime::spawn_blocking(move || {
        let path = gallery::output_path(&outputs_dir, &name).map_err(gallery_error)?;
        let (_, state) =
            gallery::read_png_metadata(&path).map_err(|error| gallery_error(error.into()))?;
        let gallery::MetadataState::Recorded { metadata } = state else {
            return Err("This image doesn't record the settings that made it.".to_owned());
        };
        let models = generation_models(&registry, &store)?;
        let (mut status, mut differences, mut request) =
            rerun_check_with_inputs(&metadata, &models, &runtime.info(), &generation_paths);
        if let (Some(input), Some(recorded)) = (request.as_mut(), metadata.loras.as_ref()) {
            differences.extend(recorded_lora_differences(
                recorded,
                &generation_loras(&registry, &store)?,
            ));
            if !differences.is_empty() {
                status = RerunStatus::Changed;
            }
            let digest = file_sha256(&path).map_err(|error| error.to_string())?;
            let (_, current) =
                gallery::read_png_metadata(&path).map_err(|error| gallery_error(error.into()))?;
            if current
                != (gallery::MetadataState::Recorded {
                    metadata: metadata.clone(),
                })
                || file_sha256(&path).map_err(|error| error.to_string())? != digest
            {
                return Err(
                    "The source image changed while it was being checked. Try again.".to_owned(),
                );
            }
            let recorded_loras = input
                .loras
                .clone()
                .ok_or_else(|| "The recorded LoRA selection is unavailable.".to_owned())?;
            input.lora_rerun = Some(LoraRerun {
                source: LoraRerunSource::Gallery {
                    id: name.clone(),
                    sha256: digest,
                },
                recorded_loras,
                confirmation: None,
            });
        }
        Ok(GalleryRerunResponse {
            api_version: API_VERSION,
            name,
            status,
            differences,
            request,
        })
    })
    .await
    .map_err(|error| format!("Re-run check task failed: {error}"))?
}

#[tauri::command]
pub fn reveal_gallery_image(
    app: AppHandle,
    name: String,
    generation: State<'_, GenerationState>,
) -> Result<(), String> {
    let path = gallery::output_path(&generation.paths.outputs_dir, &name).map_err(gallery_error)?;
    app.opener()
        .reveal_item_in_dir(path)
        .map_err(|error| format!("Cannot show the image in its folder: {error}"))
}

/// Permanently deletes a saved image after the user confirmed it in the UI.
#[tauri::command]
pub async fn delete_gallery_image(
    name: String,
    confirmed: bool,
    generation: State<'_, GenerationState>,
    storage: State<'_, StorageState>,
) -> Result<(), String> {
    if !confirmed {
        return Err("Confirm deleting this image first.".to_owned());
    }
    let registry = storage.registry.clone();
    let outputs = generation.paths.outputs_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        registry
            .delete_indexed_output(&outputs, &name)
            .map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| format!("Image deletion task failed: {error}"))??;
    super::generation::prune_generation_source_images(&generation)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generation::GenerationModelKind;
    use dmstudio_data::gallery::{AppInfo, ModelInfo, SettingsInfo};
    use dmstudio_worker::protocol::ComponentSlot;
    use dmstudio_worker::queue::SpecComponent;

    const SHA: &str = "6ce0161689b3853acaa03779ec93eafe75a02f4ced659bee03f50797806fa2fa";

    #[test]
    fn thumbnails_bound_dimensions_preserve_aspect_and_do_not_upscale() {
        for (width, height, expected) in [
            (2000, 3000, (171, 256)),
            (3000, 2000, (256, 171)),
            (32, 16, (32, 16)),
        ] {
            let mut png = Vec::new();
            {
                let mut encoder = png::Encoder::new(&mut png, width, height);
                encoder.set_color(png::ColorType::Rgb);
                encoder.set_depth(png::BitDepth::Eight);
                encoder
                    .write_header()
                    .unwrap()
                    .write_image_data(&vec![120; (width * height * 3) as usize])
                    .unwrap();
            }
            let bytes = gallery_thumbnail(std::io::Cursor::new(png)).unwrap();
            let decoded = image::load_from_memory(&bytes).unwrap();
            assert_eq!((decoded.width(), decoded.height()), expected);
            assert!(bytes.len() < 64 * 1024);
        }
    }

    #[test]
    fn thumbnails_reject_invalid_or_oversized_images() {
        assert!(gallery_thumbnail(std::io::Cursor::new(b"not a PNG")).is_err());
        let mut bytes = Vec::new();
        let mut encoder = png::Encoder::new(&mut bytes, 100_000, 100_000);
        encoder.set_color(png::ColorType::Rgba);
        encoder.write_header().unwrap().finish().unwrap();
        assert!(gallery_thumbnail(std::io::Cursor::new(bytes)).is_err());
    }

    #[test]
    fn thumbnails_preserve_transparency() {
        let mut bytes = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut bytes, 2, 1);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            encoder
                .write_header()
                .unwrap()
                .write_image_data(&[255, 0, 0, 0, 0, 0, 255, 128])
                .unwrap();
        }
        let thumbnail = gallery_thumbnail(std::io::Cursor::new(bytes)).unwrap();
        let mut reader = png::Decoder::new(std::io::Cursor::new(thumbnail))
            .read_info()
            .unwrap();
        let mut decoded = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut decoded).unwrap();
        assert_eq!(info.color_type, png::ColorType::Rgba);
        assert_eq!(
            &decoded[..info.buffer_size()],
            &[255, 0, 0, 0, 0, 0, 255, 128]
        );
    }

    #[test]
    fn thumbnails_normalize_png_color_formats() {
        for color in [
            png::ColorType::Rgb,
            png::ColorType::Rgba,
            png::ColorType::Grayscale,
            png::ColorType::GrayscaleAlpha,
            png::ColorType::Indexed,
        ] {
            let mut bytes = Vec::new();
            {
                let mut encoder = png::Encoder::new(&mut bytes, 2, 1);
                encoder.set_color(color);
                encoder.set_depth(png::BitDepth::Eight);
                if color == png::ColorType::Indexed {
                    encoder.set_palette(vec![120, 120, 120]);
                }
                encoder
                    .write_header()
                    .unwrap()
                    .write_image_data(&vec![
                        if color == png::ColorType::Indexed {
                            0
                        } else {
                            120
                        };
                        2 * color.samples()
                    ])
                    .unwrap();
            }
            let thumbnail = gallery_thumbnail(std::io::Cursor::new(bytes)).unwrap();
            let dimensions = if thumbnail.starts_with(b"\x89PNG\r\n\x1a\n") {
                let reader = png::Decoder::new(std::io::Cursor::new(thumbnail))
                    .read_info()
                    .unwrap();
                (reader.info().width, reader.info().height)
            } else {
                let decoded = image::load_from_memory(&thumbnail).unwrap();
                (decoded.width(), decoded.height())
            };
            assert_eq!(dimensions, (2, 1));
        }
    }

    fn runtime() -> RuntimeInfo {
        RuntimeInfo {
            name: dmstudio_worker::RUNTIME_NAME.to_owned(),
            version: dmstudio_worker::PINNED_RUNTIME_VERSION.to_owned(),
            backend: "metal".to_owned(),
            bridge_sha256: Some("b".repeat(64)),
        }
    }

    fn metadata() -> GenerationMetadata {
        GenerationMetadata {
            content_rating: dmstudio_data::gallery::ContentRating::Unknown,
            schema: gallery::METADATA_SCHEMA.to_owned(),
            version: gallery::METADATA_VERSION,
            app: AppInfo {
                name: "DM Studio".to_owned(),
                version: "0.1.0".to_owned(),
            },
            created_at_unix_ms: 1,
            job_id: "gen-1-1".to_owned(),
            model: ModelInfo {
                display_name: "Stable Diffusion 1.5".to_owned(),
                architecture: "stable-diffusion-1.5".to_owned(),
                components: vec![ComponentInfo {
                    role: "checkpoint".to_owned(),
                    sha256: SHA.to_owned(),
                }],
            },
            settings: SettingsInfo {
                kind: "setup".to_owned(),
                id: "stable-diffusion-1-5".to_owned(),
                revision: 3,
            },
            prompt: "a red kite".to_owned(),
            negative_prompt: "blurry".to_owned(),
            width: 768,
            height: 512,
            steps: 30,
            cfg_scale: 6.5,
            sampler: "dpmpp2m".to_owned(),
            scheduler: "karras".to_owned(),
            flow_shift: None,
            sigmas: None,
            seed: 1234,
            runtime: runtime(),
            loras: None,
            image_to_image: None,
            reference_image: None,
            inpainting: None,
        }
    }

    /// The bundled SD 1.5 setup as Create would list it once its file is present.
    fn ready_setup(sha256: &str) -> Vec<(GenerationModel, Option<ReadyModel>)> {
        crate::generation::tests_support::ready_setup_models(sha256)
    }

    fn codes(differences: &[RerunDifference]) -> Vec<&'static str> {
        differences
            .iter()
            .map(|difference| difference.code)
            .collect()
    }

    #[test]
    fn rerun_reuses_every_recorded_value_when_nothing_changed() {
        let (status, differences, request) =
            rerun_check(&metadata(), &ready_setup(SHA), &runtime());
        assert_eq!(status, RerunStatus::Ready);
        assert!(differences.is_empty());
        let request = request.unwrap();
        assert_eq!(request.model_id, "setup:stable-diffusion-1-5");
        assert_eq!(request.prompt, "a red kite");
        assert_eq!(request.negative_prompt, "blurry");
        assert_eq!(request.seed, Some(1234));
        assert_eq!(
            request.settings,
            GenerationSettings {
                width: 768,
                height: 512,
                steps: 30,
                cfg_scale: 6.5,
                sampler: AllowedCategory::Dpmpp2m,
                scheduler: AllowedCategory::Karras,
                flow_shift: None,
                sigmas: None,
            }
        );
        let json = serde_json::to_value(&request).unwrap();
        assert_eq!(json["modelId"], "setup:stable-diffusion-1-5");
        assert_eq!(json["settings"]["cfgScale"], 6.5);
        assert_eq!(json["settings"]["sampler"], "dpmpp2m");
    }

    #[test]
    fn editing_or_deleting_a_custom_setup_keeps_recorded_settings_for_the_exact_files() {
        let mut recorded = metadata();
        recorded.settings.id = "custom:portraits".to_owned();
        recorded.settings.revision = 1;
        let mut models = ready_setup(SHA);
        models[0].0.id = "custom:portraits:2".to_owned();
        let ready = models[0].1.as_mut().unwrap();
        ready.settings.id = "custom:portraits".to_owned();
        ready.settings.revision = 2;
        ready.options.defaults.steps = 40;
        let (_, differences, request) = rerun_check(&recorded, &models, &runtime());
        assert!(!differences.is_empty());
        let request = request.unwrap();
        assert_eq!(request.settings.steps, recorded.steps);
        assert_eq!(request.settings.cfg_scale, f64::from(recorded.cfg_scale));
        assert_eq!(request.seed, Some(u64::try_from(recorded.seed).unwrap()));
        // Deleting the configuration still permits the exact local file through
        // another ready setup, with the existing explicit provenance warning.
        let (_, differences, request) = rerun_check(&recorded, &ready_setup(SHA), &runtime());
        assert!(!differences.is_empty());
        assert_eq!(request.unwrap().settings.steps, recorded.steps);
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn image_to_image_reruns_restore_the_retained_source_and_strength() {
        use dmstudio_data::gallery::ImageToImageInfo;

        let mut recorded = metadata();
        recorded.version = gallery::IMAGE_TO_IMAGE_METADATA_VERSION;
        recorded.image_to_image = Some(ImageToImageInfo {
            source_sha256: "d".repeat(64),
            strength: 0.65,
        });
        let (status, differences, request) = rerun_check(&recorded, &ready_setup(SHA), &runtime());
        assert_eq!(status, RerunStatus::Ready);
        assert!(differences.is_empty());
        let image = request.unwrap().image_to_image.unwrap();
        assert_eq!(image.source_sha256, "d".repeat(64));
        assert_eq!(image.strength, 0.65);
    }

    #[test]
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    fn reference_reruns_keep_the_reference_and_require_a_compatible_edit_setup() {
        let mut recorded = metadata();
        recorded.version = gallery::REFERENCE_IMAGE_METADATA_VERSION;
        recorded.reference_image = Some(gallery::ReferenceImageInfo {
            source_sha256: "d".repeat(64),
        });
        let mut models = ready_setup(SHA);
        let ready = models[0].1.as_mut().unwrap();
        ready.architecture = "qwen-image-2-1".to_owned();
        ready.reference_image = true;
        ready
            .components
            .push(dmstudio_worker::queue::SpecComponent {
                slot: dmstudio_worker::protocol::ComponentSlot::DiffusionModel,
                sha256: SHA.to_owned(),
            });
        ready
            .components
            .push(dmstudio_worker::queue::SpecComponent {
                slot: dmstudio_worker::protocol::ComponentSlot::LlmVision,
                sha256: "e".repeat(64),
            });
        recorded.model.components = metadata_components(&ready.model_sha256, &ready.components);
        let (status, differences, request) = rerun_check(&recorded, &models, &runtime());
        assert_eq!(status, RerunStatus::Ready, "{differences:?}");
        assert_eq!(
            request.unwrap().reference_image.unwrap().source_sha256,
            "d".repeat(64)
        );
        models[0].1.as_mut().unwrap().reference_image = false;
        assert_eq!(
            rerun_check(&recorded, &models, &runtime()).0,
            RerunStatus::Blocked
        );
    }

    #[test]
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    fn inpainting_reruns_restore_masks_and_explain_standard_checkpoint_replacements() {
        let mut recorded = metadata();
        recorded.version = gallery::INPAINTING_METADATA_VERSION;
        recorded.image_to_image = Some(gallery::ImageToImageInfo {
            source_sha256: "d".repeat(64),
            strength: 0.75,
        });
        recorded.inpainting = Some(gallery::InpaintingInfo {
            mask_sha256: "e".repeat(64),
            feather: 12,
            placement: gallery::FeatherPlacement::AcrossBoundary,
            area: gallery::InpaintArea::WholeImage,
            context_box: None,
            generation_width: None,
            generation_height: None,
            content: gallery::MaskedContent::Original,
        });
        let (status, differences, request) = rerun_check(&recorded, &ready_setup(SHA), &runtime());
        assert_eq!(status, RerunStatus::Ready);
        assert!(differences.is_empty());
        let mask = request.unwrap().inpainting.unwrap();
        assert_eq!(mask.mask_sha256, "e".repeat(64));
        assert_eq!(mask.feather, 12);
        assert_eq!(
            mask.placement,
            dmstudio_worker::protocol::FeatherPlacement::AcrossBoundary
        );
        let (status, differences, request) =
            rerun_check(&recorded, &ready_setup(&"f".repeat(64)), &runtime());
        assert_eq!(status, RerunStatus::Changed);
        assert!(!differences.is_empty());
        assert_eq!(
            request.unwrap().inpainting.unwrap().mask_sha256,
            mask.mask_sha256
        );

        recorded.version = gallery::AROUND_MASK_METADATA_VERSION;
        recorded.width = 1080;
        recorded.height = 1920;
        if let Some(mask) = recorded.inpainting.as_mut() {
            mask.area = gallery::InpaintArea::AroundMask;
            mask.context_box = Some(gallery::ContextBox {
                x: 583,
                y: 56,
                width: 405,
                height: 405,
            });
            mask.generation_width = Some(512);
            mask.generation_height = Some(512);
        }
        let (status, differences, request) = rerun_check(&recorded, &ready_setup(SHA), &runtime());
        assert_eq!(status, RerunStatus::Ready, "{differences:?}");
        let request = request.unwrap();
        assert_eq!(
            (request.settings.width, request.settings.height),
            (512, 512)
        );
        let mask = request.inpainting.unwrap();
        assert_eq!(mask.area, InpaintArea::AroundMask);
        assert_eq!(
            mask.region,
            Some(InpaintRegion {
                x: 583,
                y: 56,
                width: 405,
                height: 405,
                source_width: 1080,
                source_height: 1920,
            })
        );
        assert!(mask.content.is_original());

        recorded.version = gallery::MASKED_CONTENT_METADATA_VERSION;
        if let Some(mask) = recorded.inpainting.as_mut() {
            mask.content = gallery::MaskedContent::Surroundings;
        }
        let (status, _, request) = rerun_check(&recorded, &ready_setup(SHA), &runtime());
        assert_eq!(status, RerunStatus::Ready);
        assert_eq!(
            request.unwrap().inpainting.unwrap().content,
            dmstudio_worker::protocol::MaskedContent::Surroundings
        );
    }

    #[test]
    fn adapter_aware_reruns_preserve_recorded_selections() {
        for loras in [
            Vec::new(),
            vec![gallery::LoraInfo {
                display_name: "adapter".to_owned(),
                sha256: "a".repeat(64),
                weight: 1.0,
            }],
        ] {
            let mut recorded = metadata();
            recorded.version = gallery::LORA_METADATA_VERSION;
            recorded.loras = Some(loras.clone());
            let (status, differences, request) =
                rerun_check(&recorded, &ready_setup(SHA), &runtime());
            assert_eq!(status, RerunStatus::Ready);
            assert!(differences.is_empty());
            let selections = request.unwrap().loras.unwrap();
            assert_eq!(selections.len(), loras.len());
            for (selection, lora) in selections.iter().zip(loras) {
                assert_eq!(selection.sha256, lora.sha256);
                assert_eq!(selection.weight, lora.weight);
            }
        }
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn combined_reruns_keep_both_source_and_adapter_snapshots() {
        use dmstudio_data::gallery::ImageToImageInfo;

        let mut recorded = metadata();
        recorded.version = gallery::IMAGE_TO_IMAGE_LORA_METADATA_VERSION;
        recorded.image_to_image = Some(ImageToImageInfo {
            source_sha256: "d".repeat(64),
            strength: 0.65,
        });
        recorded.loras = Some(vec![gallery::LoraInfo {
            display_name: "Style".to_owned(),
            sha256: "a".repeat(64),
            weight: 0.75,
        }]);
        let (status, differences, request) = rerun_check(&recorded, &ready_setup(SHA), &runtime());
        assert_eq!(status, RerunStatus::Ready);
        assert!(differences.is_empty());
        let request = request.unwrap();
        assert_eq!(
            request.image_to_image.unwrap().source_sha256,
            "d".repeat(64)
        );
        assert_eq!(request.loras.unwrap()[0].weight, 0.75);
    }

    #[test]
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    fn masked_adapter_reruns_restore_source_mask_area_and_explicit_selections() {
        let mut recorded = metadata();
        recorded.version = gallery::INPAINTING_LORA_METADATA_VERSION;
        recorded.width = 1080;
        recorded.height = 1920;
        recorded.image_to_image = Some(gallery::ImageToImageInfo {
            source_sha256: "d".repeat(64),
            strength: 0.65,
        });
        recorded.inpainting = Some(gallery::InpaintingInfo {
            mask_sha256: "e".repeat(64),
            feather: 12,
            placement: gallery::FeatherPlacement::AcrossBoundary,
            area: gallery::InpaintArea::AroundMask,
            context_box: Some(gallery::ContextBox {
                x: 583,
                y: 56,
                width: 405,
                height: 405,
            }),
            generation_width: Some(512),
            generation_height: Some(512),
            content: gallery::MaskedContent::Surroundings,
        });
        for loras in [
            Vec::new(),
            vec![gallery::LoraInfo {
                display_name: "Style".to_owned(),
                sha256: "a".repeat(64),
                weight: -0.5,
            }],
        ] {
            recorded.loras = Some(loras.clone());
            let (status, differences, request) =
                rerun_check(&recorded, &ready_setup(SHA), &runtime());
            assert_eq!(status, RerunStatus::Ready, "{differences:?}");
            let request = request.unwrap();
            assert_eq!(
                request.image_to_image.unwrap().source_sha256,
                "d".repeat(64)
            );
            let mask = request.inpainting.unwrap();
            assert_eq!(mask.mask_sha256, "e".repeat(64));
            assert_eq!(mask.area, InpaintArea::AroundMask);
            assert_eq!(
                mask.content,
                dmstudio_worker::protocol::MaskedContent::Surroundings
            );
            assert_eq!(mask.region.unwrap().source_width, 1080);
            let selections = request.loras.unwrap();
            assert_eq!(selections.len(), loras.len());
            for (selection, lora) in selections.iter().zip(loras) {
                assert_eq!(selection.sha256, lora.sha256);
                assert_eq!(selection.weight, lora.weight);
            }
        }
    }

    #[test]
    fn missing_recorded_adapters_are_reported_for_review() {
        let loras = vec![gallery::LoraInfo {
            display_name: "Old style".to_owned(),
            sha256: "a".repeat(64),
            weight: 0.75,
        }];
        let differences = recorded_lora_differences(&loras, &[]);
        assert_eq!(codes(&differences), ["loras_missing"]);
        assert!(!differences[0].blocking);
        assert!(differences[0].message.contains("Old style"));
    }

    #[test]
    fn missing_models_use_the_first_ready_model_and_keep_compatible_settings() {
        let mut models = ready_setup(&"f".repeat(64));
        models[0].0.id = "setup:replacement".to_owned();
        models.extend(crate::generation::tests_support::ready_family_file_models(
            &"e".repeat(64),
        ));
        let (status, differences, request) = rerun_check(&metadata(), &models, &runtime());
        assert_eq!(status, RerunStatus::Changed);
        assert_eq!(codes(&differences), ["model_replaced"]);
        assert!(!differences[0].blocking);
        assert!(differences[0].message.contains("Stable Diffusion 1.5"));
        assert!(differences[0].message.contains("may"));
        let request = request.unwrap();
        assert_eq!(request.model_id, "setup:replacement");
        assert_eq!(request.prompt, "a red kite");
        assert_eq!(request.negative_prompt, "blurry");
        assert_eq!(request.seed, Some(1234));
        assert_eq!(request.settings.width, 768);
        assert_eq!(request.settings.steps, 30);
        assert_eq!(request.settings.sampler, AllowedCategory::Dpmpp2m);
    }

    #[test]
    fn missing_models_still_block_when_no_model_is_ready_or_recorded() {
        let (status, differences, request) = rerun_check(&metadata(), &[], &runtime());
        assert_eq!(status, RerunStatus::Blocked);
        assert!(request.is_none());
        assert_eq!(codes(&differences), ["model_missing"]);
        assert!(differences[0].blocking);
        assert!(differences[0].message.to_lowercase().contains("no model"));

        let mut unrecorded = metadata();
        unrecorded.model.components.clear();
        let (status, differences, _) = rerun_check(&unrecorded, &ready_setup(SHA), &runtime());
        assert_eq!(status, RerunStatus::Blocked);
        assert_eq!(codes(&differences), ["model_not_recorded"]);
    }

    #[test]
    fn invalid_recorded_component_checksums_block_replacement() {
        for invalid in [String::new(), "a".repeat(63), "g".repeat(64)] {
            let mut recorded = metadata();
            recorded.model.components[0].sha256 = invalid.clone();
            let (status, differences, request) =
                rerun_check(&recorded, &ready_setup(&"f".repeat(64)), &runtime());
            assert_eq!(status, RerunStatus::Blocked, "invalid checksum {invalid}");
            assert_eq!(codes(&differences), ["model_not_recorded"]);
            assert!(request.is_none());
        }

        let mut recorded = metadata();
        recorded.model.components.push(ComponentInfo {
            role: "vae".to_owned(),
            sha256: String::new(),
        });
        let (status, differences, request) = rerun_check(&recorded, &ready_setup(SHA), &runtime());
        assert_eq!(status, RerunStatus::Blocked);
        assert_eq!(codes(&differences), ["model_not_recorded"]);
        assert!(request.is_none());
    }

    #[test]
    fn exact_recorded_model_matches_uppercase_checksums() {
        let mut recorded = metadata();
        recorded.model.components[0].sha256 = SHA.to_ascii_uppercase();
        let mut models = ready_setup(&"f".repeat(64));
        models[0].0.id = "setup:replacement".to_owned();
        models.extend(ready_setup(SHA));
        let (status, differences, request) = rerun_check(&recorded, &models, &runtime());
        assert_eq!(status, RerunStatus::Ready, "{differences:?}");
        assert_eq!(request.unwrap().model_id, "setup:stable-diffusion-1-5");
    }

    #[test]
    fn original_model_is_preferred_over_an_earlier_replacement() {
        let mut models = ready_setup(&"f".repeat(64));
        models[0].0.id = "setup:replacement".to_owned();
        models.extend(ready_setup(SHA));
        let (status, differences, request) = rerun_check(&metadata(), &models, &runtime());
        assert_eq!(status, RerunStatus::Ready, "{differences:?}");
        assert_eq!(request.unwrap().model_id, "setup:stable-diffusion-1-5");
    }

    #[test]
    fn replacement_skips_unready_setups_and_uses_the_first_ready_entry() {
        let mut models = ready_setup(&"a".repeat(64));
        models[0].1 = None;
        models.extend(crate::generation::tests_support::ready_family_file_models(
            &"b".repeat(64),
        ));
        models.extend(crate::generation::tests_support::ready_family_file_models(
            &"c".repeat(64),
        ));
        let (status, differences, request) = rerun_check(&metadata(), &models, &runtime());
        assert_eq!(status, RerunStatus::Changed, "{differences:?}");
        assert_eq!(
            request.unwrap().model_id,
            format!("file:{}", "b".repeat(64))
        );
    }

    #[test]
    fn fallback_defaults_replace_incompatible_settings_and_explain_negative_prompt() {
        let mut models = ready_setup(&"f".repeat(64));
        models[0].0.id = "setup:flux".to_owned();
        models[0].0.settings_name = "FLUX.1 schnell".to_owned();
        let options = &mut models[0].1.as_mut().unwrap().options;
        options.defaults = GenerationSettings {
            width: 1024,
            height: 1024,
            steps: 4,
            cfg_scale: 1.0,
            sampler: AllowedCategory::Euler,
            scheduler: AllowedCategory::Normal,
            flow_shift: None,
            sigmas: None,
        };
        options.steps.maximum = 8.0;
        options.cfg_scale.minimum = 1.0;
        options.cfg_scale.maximum = 1.0;
        options.samplers = vec![AllowedCategory::Euler];
        options.schedulers = vec![AllowedCategory::Normal];
        let defaults = options.defaults.clone();

        let (status, differences, request) = rerun_check(&metadata(), &models, &runtime());
        assert_eq!(status, RerunStatus::Changed);
        assert_eq!(
            codes(&differences),
            [
                "model_replaced",
                "settings_defaulted",
                "negative_prompt_unavailable"
            ]
        );
        assert!(differences.iter().all(|difference| !difference.blocking));
        let request = request.unwrap();
        assert_eq!(request.model_id, "setup:flux");
        assert_eq!(request.settings, defaults);
        assert_eq!(request.prompt, "a red kite");
        assert_eq!(request.negative_prompt, "");
        assert_eq!(request.seed, Some(1234));
    }

    #[test]
    fn unknown_sampling_uses_defaults_only_for_a_replacement() {
        let mut recorded = metadata();
        recorded.sampler = "future-sampler".to_owned();
        let replacement = ready_setup(&"f".repeat(64));
        let (status, differences, request) = rerun_check(&recorded, &replacement, &runtime());
        assert_eq!(status, RerunStatus::Changed);
        assert_eq!(
            codes(&differences),
            ["model_replaced", "settings_defaulted"]
        );
        assert_eq!(
            request.unwrap().settings,
            replacement[0].1.as_ref().unwrap().options.defaults
        );

        let (status, differences, request) = rerun_check(&recorded, &ready_setup(SHA), &runtime());
        assert_eq!(status, RerunStatus::Blocked);
        assert_eq!(codes(&differences), ["setting_unavailable"]);
        assert!(request.is_none());

        recorded.seed = -1;
        let (status, differences, request) = rerun_check(&recorded, &replacement, &runtime());
        assert_eq!(status, RerunStatus::Blocked);
        assert!(codes(&differences).contains(&"setting_out_of_range"));
        assert!(request.is_none());
    }

    #[test]
    fn changed_multi_file_components_require_an_explicit_replacement_warning() {
        let slots = [
            (ComponentSlot::DiffusionModel, "diffusion-model", "d"),
            (ComponentSlot::ClipL, "text-encoder-clip-l", "c"),
            (ComponentSlot::T5xxl, "text-encoder-t5-xxl", "e"),
            (ComponentSlot::Vae, "vae", "f"),
        ];
        let mut recorded = metadata();
        recorded.model.components = slots
            .iter()
            .map(|(_, role, digit)| ComponentInfo {
                role: (*role).to_owned(),
                sha256: digit.repeat(64),
            })
            .collect();
        let models = |vae: &str| {
            let mut models = ready_setup(&"d".repeat(64));
            models[0].1.as_mut().unwrap().components = slots
                .iter()
                .map(|(slot, _, digit)| SpecComponent {
                    slot: *slot,
                    sha256: if *slot == ComponentSlot::Vae {
                        vae.repeat(64)
                    } else {
                        digit.repeat(64)
                    },
                })
                .collect();
            models
        };
        let (status, differences, request) = rerun_check(&recorded, &models("f"), &runtime());
        assert_eq!(status, RerunStatus::Ready, "{differences:?}");
        assert_eq!(request.unwrap().model_id, "setup:stable-diffusion-1-5");

        let (status, differences, request) = rerun_check(&recorded, &models("9"), &runtime());
        assert_eq!(status, RerunStatus::Changed);
        assert!(request.is_some());
        assert_eq!(codes(&differences), ["model_replaced"]);
        assert!(!differences[0].blocking);

        // A checkpoint is a replacement, not an exact match for the component set.
        let (status, differences, request) =
            rerun_check(&recorded, &ready_setup(&"d".repeat(64)), &runtime());
        assert_eq!(status, RerunStatus::Changed);
        assert_eq!(codes(&differences), ["model_replaced"]);
        assert!(request.is_some());
    }

    #[test]
    fn changed_settings_revisions_and_sources_are_explained_but_allowed() {
        let mut older = metadata();
        older.settings.revision = 1;
        let (status, differences, request) = rerun_check(&older, &ready_setup(SHA), &runtime());
        assert_eq!(status, RerunStatus::Changed);
        assert_eq!(codes(&differences), ["settings_changed"]);
        assert!(!differences[0].blocking);
        assert!(differences[0].message.contains("revision 1"));
        assert!(differences[0].message.contains("revision 3"));
        assert_eq!(request.unwrap().settings.steps, 30);

        let mut family = metadata();
        family.settings.kind = "family".to_owned();
        let (status, differences, request) = rerun_check(&family, &ready_setup(SHA), &runtime());
        assert_eq!(status, RerunStatus::Changed);
        assert_eq!(codes(&differences), ["settings_source_changed"]);
        assert_eq!(request.unwrap().model_id, "setup:stable-diffusion-1-5");
    }

    #[test]
    fn values_outside_current_ranges_block_rerun_with_the_reason() {
        let mut too_large = metadata();
        too_large.width = 2048;
        let (status, differences, request) = rerun_check(&too_large, &ready_setup(SHA), &runtime());
        assert_eq!(status, RerunStatus::Blocked);
        assert!(request.is_none());
        assert_eq!(codes(&differences), ["setting_out_of_range"]);
        assert!(differences[0].message.contains("Stable Diffusion 1.5"));

        let mut unknown_sampler = metadata();
        unknown_sampler.sampler = "lcm".to_owned();
        let (status, differences, _) = rerun_check(&unknown_sampler, &ready_setup(SHA), &runtime());
        assert_eq!(status, RerunStatus::Blocked);
        assert_eq!(codes(&differences), ["setting_unavailable"]);
        assert!(differences[0].message.contains("lcm"));

        for seed in [-1, MAX_SEED as i64 + 1] {
            let mut bad_seed = metadata();
            bad_seed.seed = seed;
            let (status, differences, _) = rerun_check(&bad_seed, &ready_setup(SHA), &runtime());
            assert_eq!(status, RerunStatus::Blocked);
            assert_eq!(codes(&differences), ["setting_out_of_range"]);
        }

        let mut empty_prompt = metadata();
        empty_prompt.prompt = "  ".to_owned();
        let (status, _, _) = rerun_check(&empty_prompt, &ready_setup(SHA), &runtime());
        assert_eq!(status, RerunStatus::Blocked);
    }

    #[test]
    fn different_engine_versions_backends_and_builds_are_noted() {
        let mut other_version = metadata();
        other_version.runtime.version = "0123456789abcdef".to_owned();
        let (status, differences, request) =
            rerun_check(&other_version, &ready_setup(SHA), &runtime());
        assert_eq!(status, RerunStatus::Changed);
        assert_eq!(codes(&differences), ["runtime_changed"]);
        assert!(differences[0].message.contains("0123456789ab"));
        assert!(request.is_some());

        let mut other_backend = metadata();
        other_backend.runtime.backend = "cuda".to_owned();
        let (_, differences, _) = rerun_check(&other_backend, &ready_setup(SHA), &runtime());
        assert_eq!(codes(&differences), ["backend_changed"]);
        assert!(differences[0].message.contains("CUDA"));

        let mut other_build = metadata();
        other_build.runtime.bridge_sha256 = Some("c".repeat(64));
        let (_, differences, _) = rerun_check(&other_build, &ready_setup(SHA), &runtime());
        assert_eq!(codes(&differences), ["runtime_build_changed"]);

        let mut unknown_build = metadata();
        unknown_build.runtime.bridge_sha256 = None;
        let (status, _, _) = rerun_check(&unknown_build, &ready_setup(SHA), &runtime());
        assert_eq!(status, RerunStatus::Ready);
    }

    #[test]
    fn rerun_prefers_the_recorded_settings_source_for_the_same_file() {
        let mut models = ready_setup(SHA);
        models.extend(crate::generation::tests_support::ready_family_file_models(
            SHA,
        ));
        assert_eq!(models[1].0.kind, GenerationModelKind::File);
        let (_, differences, request) = rerun_check(&metadata(), &models, &runtime());
        assert!(differences.is_empty());
        assert_eq!(request.unwrap().model_id, "setup:stable-diffusion-1-5");

        let mut family = metadata();
        family.settings = SettingsInfo {
            kind: "family".to_owned(),
            id: "stable-diffusion-1-5".to_owned(),
            revision: 1,
        };
        let (status, differences, request) = rerun_check(&family, &models, &runtime());
        assert_eq!(status, RerunStatus::Ready, "{differences:?}");
        assert_eq!(request.unwrap().model_id, format!("file:{SHA}"));
    }
}
