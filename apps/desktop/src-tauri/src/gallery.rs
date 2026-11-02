//! Tauri adapter for the gallery: saved outputs, their embedded metadata, and
//! "re-run with these settings" checks (DMS-027, ADR-021). Saved PNGs in the
//! outputs directory are the only source of truth.

use super::generation::{
    generation_models, generation_spec, metadata_components, GenerationInput, GenerationModel,
    GenerationState, ReadyModel, MAX_SEED,
};
use super::{StorageState, API_VERSION};
use dmstudio_data::gallery::{
    self, ComponentInfo, GalleryError, GalleryImage, GenerationMetadata, RuntimeInfo,
};
use dmstudio_resolver::{AllowedCategory, GenerationSettings};
use dmstudio_worker::queue::SettingsKind;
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
    /// Everything this image used is available unchanged.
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

/// Compares an image's recorded settings with what this device can run now.
/// Matches the model only by checksum and never substitutes another model.
fn rerun_check(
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
    let candidates = models
        .iter()
        .filter_map(|(model, ready)| Some((model, ready.as_ref()?)))
        .filter(|(_, ready)| {
            ready.model_sha256 == sha256
                && same_components(
                    &metadata_components(&ready.model_sha256, &ready.components),
                    &metadata.model.components,
                )
        })
        .collect::<Vec<_>>();
    let Some((model, ready)) = candidates
        .iter()
        .find(|(_, ready)| {
            settings_kind_name(ready.settings.kind) == metadata.settings.kind
                && ready.settings.id == metadata.settings.id
        })
        .or_else(|| candidates.first())
        .copied()
    else {
        return blocked(vec![difference(
            "model_missing",
            true,
            format!(
                "{} isn't ready on this device. DM Studio won't use a different model in its place. Download or import that exact file (checksum begins {}) in Models, then try again.",
                metadata.model.display_name,
                short(sha256)
            ),
        )]);
    };

    let mut differences = Vec::new();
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

    let (Some(sampler), Some(scheduler)) = (
        sampler_category(&metadata.sampler),
        scheduler_category(&metadata.scheduler),
    ) else {
        differences.push(difference(
            "setting_unavailable",
            true,
            format!(
                "This image used sampler \"{}\" with scheduler \"{}\", which this version of DM Studio can't use.",
                metadata.sampler, metadata.scheduler
            ),
        ));
        return blocked(differences);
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
    let input = GenerationInput {
        model_id: model.id.clone(),
        prompt: metadata.prompt.clone(),
        negative_prompt: metadata.negative_prompt.clone(),
        settings: GenerationSettings {
            width: metadata.width,
            height: metadata.height,
            steps: metadata.steps,
            cfg_scale: f64::from(metadata.cfg_scale),
            sampler,
            scheduler,
        },
        seed: Some(seed),
    };
    if let Err(error) = generation_spec(input.clone(), ready, seed) {
        differences.push(difference(
            "setting_out_of_range",
            true,
            format!(
                "This image's recorded settings can't be used with {} now: {error}",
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
        let mut images = gallery::list_outputs(&outputs_dir)
            .map_err(|error| format!("The gallery couldn't be read: {error}"))?;
        registry
            .annotate_gallery_images(&mut images)
            .map_err(|error| error.to_string())?;
        Ok::<_, String>(images)
    })
    .await
    .map_err(|error| format!("Gallery listing task failed: {error}"))??;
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

#[tauri::command]
pub async fn check_gallery_rerun(
    name: String,
    storage: State<'_, StorageState>,
    generation: State<'_, GenerationState>,
) -> Result<GalleryRerunResponse, String> {
    let outputs_dir = generation.paths.outputs_dir.clone();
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
        let (status, differences, request) = rerun_check(&metadata, &models, &runtime.info());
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
pub fn delete_gallery_image(
    name: String,
    confirmed: bool,
    generation: State<'_, GenerationState>,
    storage: State<'_, StorageState>,
) -> Result<(), String> {
    if !confirmed {
        return Err("Confirm deleting this image first.".to_owned());
    }
    gallery::delete_output(&generation.paths.outputs_dir, &name).map_err(gallery_error)?;
    storage
        .registry
        .remove_image_content_rating(&name)
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generation::GenerationModelKind;
    use dmstudio_data::gallery::{AppInfo, ModelInfo, SettingsInfo};
    use dmstudio_worker::protocol::ComponentSlot;
    use dmstudio_worker::queue::SpecComponent;

    const SHA: &str = "6ce0161689b3853acaa03779ec93eafe75a02f4ced659bee03f50797806fa2fa";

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
            seed: 1234,
            runtime: runtime(),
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
            }
        );
        let json = serde_json::to_value(&request).unwrap();
        assert_eq!(json["modelId"], "setup:stable-diffusion-1-5");
        assert_eq!(json["settings"]["cfgScale"], 6.5);
        assert_eq!(json["settings"]["sampler"], "dpmpp2m");
    }

    #[test]
    fn missing_models_block_rerun_without_substituting_another_model() {
        let (status, differences, request) =
            rerun_check(&metadata(), &ready_setup(&"f".repeat(64)), &runtime());
        assert_eq!(status, RerunStatus::Blocked);
        assert!(request.is_none());
        assert_eq!(codes(&differences), ["model_missing"]);
        assert!(differences[0].blocking);
        assert!(differences[0].message.contains("Stable Diffusion 1.5"));
        assert!(differences[0].message.contains("6ce016168"));
        assert!(differences[0]
            .message
            .contains("won't use a different model"));

        let mut unrecorded = metadata();
        unrecorded.model.components.clear();
        let (status, differences, _) = rerun_check(&unrecorded, &ready_setup(SHA), &runtime());
        assert_eq!(status, RerunStatus::Blocked);
        assert_eq!(codes(&differences), ["model_not_recorded"]);
    }

    #[test]
    fn multi_file_reruns_require_every_recorded_component_unchanged() {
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
        assert_eq!(status, RerunStatus::Blocked);
        assert!(request.is_none());
        assert_eq!(codes(&differences), ["model_missing"]);

        // A single checkpoint with the diffusion model's checksum is not a substitute.
        let (status, _, _) = rerun_check(&recorded, &ready_setup(&"d".repeat(64)), &runtime());
        assert_eq!(status, RerunStatus::Blocked);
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
