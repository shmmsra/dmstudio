//! Tauri adapter for text-to-image generation: readiness, the job queue, and
//! output/preview images. Queue semantics live in `dmstudio_worker::queue`.

use super::{
    bundled_recipes, inspect_import_file, present_local_components, recipe_loras,
    recipe_sample_prompts, stored_lora_detection, DetectionCatalog, RecipeLora, RecipeSamplePrompt,
    StorageState, API_VERSION,
};
use dmstudio_data::gallery::{
    self, AppInfo, ComponentInfo, GenerationMetadata, ImageToImageInfo, InpaintingInfo, LoraInfo,
    ModelInfo, ReferenceImageInfo, RuntimeInfo, SettingsInfo,
};
use dmstudio_data::{ComponentStore, Registry, SavedSetup};
use dmstudio_resolver::{
    family_generation_options, generation_options, missing_required_components,
    plan_catalog_dependencies, setup_stack_problems, validate_generation_settings, AllowedCategory,
    ComponentRequirement, CustomSetup, DependencyPlanStatus, DependencyRole, FileUsability,
    GenerationOptions, GenerationSettings, LocalComponent, ModelSlot, Recipe, SetupFile, SetupLora,
    SetupProfile, SetupProfileKind, SetupPrompt, SourceReference,
};
use dmstudio_worker::backend::Backend;
use dmstudio_worker::inpaint::{
    around_mask_context, GenerationSizeRules, InpaintArea, PaintedBounds,
};
use dmstudio_worker::protocol::{
    ComponentSlot, FeatherPlacement, GenerationStage, MaskedContent, ModelComponent, ResidentModel,
    Sampler, SamplingOptions, Scheduler, WorkerImageInput, WorkerLora, WorkerMaskInput,
    WorkerReferenceImage, MAX_INPAINT_FEATHER, MAX_LORAS, MAX_SOURCE_IMAGE_BYTES,
    MAX_SOURCE_IMAGE_PIXELS,
};
use dmstudio_worker::queue::{
    GenerationExecutor, GenerationJob, GenerationQueue, GenerationSpec, ImageToImageSpec,
    InpaintingSpec, ReferenceImageSpec, SettingsKind, SettingsSource, SpecComponent, SpecLora,
};
use dmstudio_worker::supervisor::{
    bytes_sha256, file_sha256, GenerationRequest, GenerationUpdate, WorkerError, WorkerSupervisor,
};
use dmstudio_worker::{PINNED_RUNTIME_VERSION, RUNTIME_NAME};
use image::{GenericImageView, ImageDecoder};
use serde::{Deserialize, Serialize};
use std::collections::hash_map::RandomState;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::hash::{BuildHasher, Hasher};
use std::io::{self, Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager, State};

pub const GENERATION_QUEUE_EVENT: &str = "generation-queue-changed";
const MAX_PROMPT_CHARS: usize = 2_000;
#[cfg(test)]
pub(super) const VALIDATED_IMAGE_TO_IMAGE_MODEL_SHA256: &str =
    "6ce0161689b3853acaa03779ec93eafe75a02f4ced659bee03f50797806fa2fa";
const IMAGE_TO_IMAGE_UNVERIFIED_REASON: &str =
    "Image-to-image is enabled only for supported model families on macOS with Metal. Text-to-image remains available.";
const REFERENCE_IMAGE_UNVERIFIED_REASON: &str =
    "Reference editing requires a ready Qwen-Image 2.1 edit setup on an Apple silicon Mac with Metal.";
const INPAINTING_UNVERIFIED_REASON: &str =
    "Inpainting supports ready standard or dedicated 9-channel SD 1.5/SDXL checkpoints, complete FLUX.1 setups, and the verified MOSS-Image Base, MOSS-Image SFT and Krea 2 Turbo stacks on an Apple silicon Mac with Metal.";
const INPAINTING_PLATFORM_REASON: &str =
    "Inpainting is unavailable on this device. It requires an Apple silicon Mac with Metal.";
#[cfg(test)]
const VALIDATED_FLUX_DIFFUSION_SHA256: &str =
    "098c424cfa97526d9227da984563ad1509298f7573458ed210cd5ba0220ab635";
#[cfg(test)]
const VALIDATED_FLUX_CLIP_SHA256: &str =
    "660c6f5b1abae9dc498ac2d21e1347d2abdb0cf6c0c0c8576cd796491d9a6cdd";
#[cfg(test)]
const VALIDATED_FLUX_T5_SHA256: &str =
    "6e480b09fae049a72d2a8c5fbccb8d3e92febeb233bbe9dfe7256958a9167635";
#[cfg(test)]
const VALIDATED_FLUX_VAE_SHA256: &str =
    "afc8e28272cd15db3919bacdb6918ce9c1ed22e96cb12c4d5ed0fba823529e38";
/// Seeds are limited to 32 bits so they round-trip exactly through JavaScript.
pub(crate) const MAX_SEED: u64 = u32::MAX as u64;
const APP_NAME: &str = "DM Studio";

#[derive(Debug, Clone)]
pub struct GenerationPaths {
    /// Worker-owned PPM outputs and previews; cleared at launch.
    pub work_dir: PathBuf,
    /// Saved PNG outputs.
    pub outputs_dir: PathBuf,
    /// Opaque, content-addressed PNG sources retained for re-runs.
    pub source_images_dir: PathBuf,
    /// Opaque, binary masks retained for queued jobs and re-runs.
    pub mask_images_dir: PathBuf,
}

impl GenerationPaths {
    pub fn create(data_dir: &Path, cache_dir: &Path) -> std::io::Result<Self> {
        let paths = Self {
            work_dir: cache_dir.join("generation"),
            outputs_dir: data_dir.join("outputs"),
            source_images_dir: data_dir.join("generation-sources"),
            mask_images_dir: data_dir.join("generation-masks"),
        };
        if paths.work_dir.exists() {
            fs::remove_dir_all(&paths.work_dir)?;
        }
        fs::create_dir_all(&paths.work_dir)?;
        fs::create_dir_all(&paths.outputs_dir)?;
        fs::create_dir_all(&paths.source_images_dir)?;
        fs::create_dir_all(&paths.mask_images_dir)?;
        prune_orphaned_source_images(&paths, &HashSet::new()).map_err(std::io::Error::other)?;
        prune_orphaned_masks(&paths, &HashSet::new()).map_err(std::io::Error::other)?;
        Ok(paths)
    }

    fn raw_output(&self, job_id: &str) -> PathBuf {
        self.work_dir.join(format!("{job_id}.ppm"))
    }

    fn preview(&self, job_id: &str) -> PathBuf {
        self.work_dir.join(format!("{job_id}.preview.ppm"))
    }

    fn saved_output(&self, job_id: &str) -> PathBuf {
        self.outputs_dir.join(format!("{job_id}.png"))
    }
}

/// Identifies the image engine that runs jobs, for output metadata and re-run checks.
pub struct RuntimeIdentity {
    backend: Backend,
    bridge_library: Option<PathBuf>,
    /// Bridge digest keyed by file size and modification time.
    bridge_digest: Mutex<Option<(u64, SystemTime, String)>>,
}

impl RuntimeIdentity {
    pub fn new(backend: Backend, bridge_library: Option<PathBuf>) -> Self {
        Self {
            backend,
            bridge_library,
            bridge_digest: Mutex::new(None),
        }
    }

    pub fn info(&self) -> RuntimeInfo {
        RuntimeInfo {
            name: RUNTIME_NAME.to_owned(),
            version: PINNED_RUNTIME_VERSION.to_owned(),
            backend: self.backend.as_str().to_owned(),
            bridge_sha256: self.bridge_sha256(),
        }
    }

    fn bridge_sha256(&self) -> Option<String> {
        let path = self.bridge_library.as_ref()?;
        let metadata = fs::metadata(path).ok()?;
        let key = (metadata.len(), metadata.modified().ok()?);
        let mut cache = self
            .bridge_digest
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some((size, modified, digest)) = cache.as_ref() {
            if (*size, *modified) == key {
                return Some(digest.clone());
            }
        }
        let digest = file_sha256(path).ok()?;
        *cache = Some((key.0, key.1, digest.clone()));
        Some(digest)
    }
}

pub struct GenerationState {
    pub queue: GenerationQueue,
    pub paths: GenerationPaths,
    pub runtime: Arc<RuntimeIdentity>,
    selected_source_images: Mutex<HashSet<String>>,
    selected_masks: Arc<Mutex<HashSet<String>>>,
}

impl GenerationState {
    /// `observer` receives every job change, for example to notify the UI.
    pub fn new(
        supervisor: WorkerSupervisor,
        component_store: ComponentStore,
        registry: Registry,
        paths: GenerationPaths,
        runtime: RuntimeIdentity,
        observer: impl Fn(&GenerationJob) + Send + Sync + 'static,
    ) -> Self {
        let runtime = Arc::new(runtime);
        let model_verification = Mutex::new(ModelVerification::new(registry.clone()));
        let executor = DesktopExecutor {
            supervisor,
            component_store,
            registry,
            paths: paths.clone(),
            runtime: Arc::clone(&runtime),
            model_verification,
        };
        let queue = GenerationQueue::new(executor, observer);
        Self {
            queue,
            paths,
            runtime,
            selected_source_images: Mutex::new(HashSet::new()),
            selected_masks: Arc::new(Mutex::new(HashSet::new())),
        }
    }
}

struct DesktopExecutor {
    supervisor: WorkerSupervisor,
    component_store: ComponentStore,
    registry: Registry,
    paths: GenerationPaths,
    runtime: Arc<RuntimeIdentity>,
    model_verification: Mutex<ModelVerification>,
}

impl GenerationExecutor for DesktopExecutor {
    fn execute(
        &self,
        job: &GenerationJob,
        cancelled: &AtomicBool,
        on_update: &mut dyn FnMut(GenerationUpdate),
    ) -> Result<String, WorkerError> {
        let started = std::time::Instant::now();
        crate::logging::event("generation_started");
        let result = (|| {
            // Resolve under the shared inventory lock so a concurrent removal cannot be
            // observed half-done. The lock is not held while generating: download
            // cleanup needs it exclusively, and a loaded model stays usable if its
            // file is removed later.
            let (files, loras) = (|| {
                let _inventory = self
                    .component_store
                    .inventory_lock()
                    .map_err(|error| error.to_string())?;
                let files = job_files(&self.component_store, &self.registry, &job.spec)?;
                let loras = job_lora_files(&self.component_store, &self.registry, &job.spec)?;
                Ok::<_, String>((files, loras))
            })()
            .map_err(WorkerError::Configuration)?;
            if job.spec.inpainting.is_some()
                && (!inpainting_backend_supported(self.runtime.backend.as_str())
                    || job.spec.image_to_image.is_none()
                    || !inpainting_model_identity_supported(
                        &job.spec.architecture,
                        &job.spec.model_sha256,
                        &job.spec.components,
                    ))
            {
                return Err(WorkerError::Configuration(
                    INPAINTING_UNVERIFIED_REASON.to_owned(),
                ));
            }
            if job.spec.loras.is_some()
                || job.spec.inpainting.is_some()
                || job.spec.reference_image.is_some()
                || (job.spec.image_to_image.is_some()
                    && requires_verified_editing_stack(&job.spec.architecture))
            {
                let verification_started = std::time::Instant::now();
                let verification = self
                    .model_verification
                    .lock()
                    .map_err(|_| {
                        WorkerError::Configuration("Model verification is unavailable.".to_owned())
                    })?
                    .verify_job(&files, &job.spec, &mut || {
                        on_update(GenerationUpdate::Stage(GenerationStage::CheckingModel));
                    });
                crate::logging::elapsed(
                    "generation_model_verification",
                    verification_started,
                    verification.is_ok(),
                );
                verification.map_err(WorkerError::Configuration)?;
            }
            let content_rating = job_content_rating(&self.registry, &job.spec)
                .map_err(WorkerError::Configuration)?;
            let image = job
                .spec
                .image_to_image
                .as_ref()
                .map(|image| {
                    let path = self
                        .paths
                        .source_images_dir
                        .join(format!("{}.png", image.source_sha256));
                    let unchanged = file_sha256(&path)
                        .is_ok_and(|actual| actual.eq_ignore_ascii_case(&image.source_sha256));
                    if !unchanged {
                        return Err(WorkerError::JobFailed {
                            code: "source_image_changed".to_owned(),
                            message: "The selected source image is missing or changed.".to_owned(),
                        });
                    }
                    Ok(WorkerImageInput {
                        path: path.to_string_lossy().into_owned(),
                        sha256: image.source_sha256.clone(),
                        strength: image.strength,
                    })
                })
                .transpose()?;
            let reference = job
                .spec
                .reference_image
                .as_ref()
                .map(|image| {
                    let path = source_image_path(&self.paths, &image.source_sha256)
                        .map_err(WorkerError::Configuration)?;
                    if !file_sha256(&path)
                        .is_ok_and(|actual| actual.eq_ignore_ascii_case(&image.source_sha256))
                    {
                        return Err(WorkerError::JobFailed {
                            code: "source_image_changed".to_owned(),
                            message: "The selected reference image is missing or changed."
                                .to_owned(),
                        });
                    }
                    Ok(WorkerReferenceImage {
                        path: path.to_string_lossy().into_owned(),
                        sha256: image.source_sha256.clone(),
                    })
                })
                .transpose()?;
            let mask = job
                .spec
                .inpainting
                .as_ref()
                .map(|mask| {
                    let path = mask_image_path(&self.paths, &mask.mask_sha256).map_err(|_| {
                        WorkerError::JobFailed {
                            code: "mask_image_changed".to_owned(),
                            message: "The selected mask identity is invalid.".to_owned(),
                        }
                    })?;
                    if !file_sha256(&path)
                        .is_ok_and(|actual| actual.eq_ignore_ascii_case(&mask.mask_sha256))
                    {
                        return Err(WorkerError::JobFailed {
                            code: "mask_image_changed".to_owned(),
                            message: "The selected mask is missing or changed.".to_owned(),
                        });
                    }
                    Ok(WorkerMaskInput {
                        path: path.to_string_lossy().into_owned(),
                        sha256: mask.mask_sha256.clone(),
                        feather: mask.feather,
                        placement: mask.placement,
                        region: mask.region,
                        content: mask.content,
                    })
                })
                .transpose()?;
            let raw_output = self.paths.raw_output(&job.id);
            let preview = self.paths.preview(&job.id);
            let request = generation_request(job, files, &raw_output, &preview);
            crate::logging::elapsed("generation_preparation", started, true);
            // Replace "Checking model file…" (or the queue's default) with the stage the
            // worker reaches first, so "Preparing image…" never precedes a model load.
            // Worker spawn time then counts as loading, which only happens for cold models.
            let resident = self.supervisor.resident_models().models;
            on_update(GenerationUpdate::Stage(
                if resident
                    .iter()
                    .any(|model| resident_matches(model, &request))
                {
                    GenerationStage::Preparing
                } else {
                    GenerationStage::LoadingModel
                },
            ));
            let worker_started = std::time::Instant::now();
            let generated = if let Some(reference) = reference.as_ref() {
                if image.is_some() || mask.is_some() || !loras.is_empty() {
                    Err(WorkerError::Configuration(
                        "Reference editing cannot be combined with other edits or LoRAs."
                            .to_owned(),
                    ))
                } else {
                    self.supervisor
                        .generate_with_reference(&request, reference, cancelled, on_update)
                }
            } else {
                match (image.as_ref(), mask.as_ref(), loras.is_empty()) {
                    (Some(image), Some(mask), true) => self
                        .supervisor
                        .generate_with_mask(&request, image, mask, cancelled, on_update),
                    (Some(image), Some(mask), false) => {
                        self.supervisor.generate_with_mask_and_loras(
                            &request, image, mask, &loras, cancelled, on_update,
                        )
                    }
                    (Some(image), None, false) => self.supervisor.generate_with_image_and_loras(
                        &request, image, &loras, cancelled, on_update,
                    ),
                    (Some(image), None, true) => self
                        .supervisor
                        .generate_with_image(&request, image, cancelled, on_update),
                    (None, None, false) => self
                        .supervisor
                        .generate_with_loras_and_updates(&request, &loras, cancelled, on_update),
                    (None, None, true) => self
                        .supervisor
                        .generate_with_updates(&request, cancelled, on_update),
                    _ => Err(WorkerError::Configuration(
                        "Inpainting requires a source image.".to_owned(),
                    )),
                }
            };
            crate::logging::elapsed("generation_worker", worker_started, generated.is_ok());
            let result = generated.and_then(|_| {
                let saved = self.paths.saved_output(&job.id);
                let mut metadata = output_metadata(job, self.runtime.info(), SystemTime::now());
                metadata.content_rating = content_rating;
                self.registry
                    .publish_gallery_output(
                        &self.paths.outputs_dir,
                        &format!("{}.png", job.id),
                        || ppm_file_to_png(&raw_output, &saved, Some(&metadata)),
                    )
                    .map_err(|error| {
                        WorkerError::Io(format!(
                            "cannot save and index the generated image: {error}"
                        ))
                    })
                    .map(|()| saved.to_string_lossy().into_owned())
            });
            let _ = fs::remove_file(&raw_output);
            let _ = fs::remove_file(&preview);
            result
        })();
        crate::logging::elapsed("generation_finished", started, result.is_ok());
        match &result {
            Err(WorkerError::Cancelled) => crate::logging::event("generation_cancelled"),
            Err(WorkerError::WorkerExited(_)) => crate::logging::event("worker_crashed"),
            Err(WorkerError::Timeout(_)) => crate::logging::event("worker_timed_out"),
            Err(WorkerError::Configuration(_)) => {
                crate::logging::event("runtime_configuration_error")
            }
            Err(WorkerError::JobFailed { code, .. }) if code == "out_of_memory" => {
                crate::logging::event("worker_out_of_memory")
            }
            Err(_) => crate::logging::event("generation_failed"),
            Ok(_) => {}
        }
        result
    }
}

pub(crate) fn job_sampler_name(sampler: Sampler) -> &'static str {
    match sampler {
        Sampler::Euler => "euler",
        Sampler::EulerA => "euler_a",
        Sampler::Heun => "heun",
        Sampler::Dpmpp2m => "dpmpp2m",
    }
}

pub(crate) fn job_scheduler_name(scheduler: Scheduler) -> &'static str {
    match scheduler {
        Scheduler::Discrete => "discrete",
        Scheduler::Karras => "karras",
        Scheduler::Exponential => "exponential",
        Scheduler::SgmUniform => "sgm_uniform",
        Scheduler::Flux => "flux",
    }
}

/// Reproducibility metadata embedded in a job's saved PNG (ADR-021).
fn output_metadata(
    job: &GenerationJob,
    runtime: RuntimeInfo,
    created_at: SystemTime,
) -> GenerationMetadata {
    let spec = &job.spec;
    let region = spec.inpainting.as_ref().and_then(|mask| mask.region);
    GenerationMetadata {
        content_rating: gallery::ContentRating::Unknown,
        schema: gallery::METADATA_SCHEMA.to_owned(),
        version: if spec.reference_image.is_some() {
            gallery::REFERENCE_IMAGE_METADATA_VERSION
        } else {
            match (&spec.loras, &spec.image_to_image, &spec.inpainting) {
                (Some(_), _, Some(_)) => gallery::INPAINTING_LORA_METADATA_VERSION,
                (_, _, Some(mask)) if !mask.content.is_original() => {
                    gallery::MASKED_CONTENT_METADATA_VERSION
                }
                (_, _, Some(mask)) if mask.region.is_some() => {
                    gallery::AROUND_MASK_METADATA_VERSION
                }
                (_, _, Some(_)) => gallery::INPAINTING_METADATA_VERSION,
                (Some(_), Some(_), None) => gallery::IMAGE_TO_IMAGE_LORA_METADATA_VERSION,
                (Some(_), None, None) => gallery::LORA_METADATA_VERSION,
                (None, Some(_), None) => gallery::IMAGE_TO_IMAGE_METADATA_VERSION,
                (None, None, None) => gallery::METADATA_VERSION,
            }
        },
        app: AppInfo {
            name: APP_NAME.to_owned(),
            version: env!("CARGO_PKG_VERSION").to_owned(),
        },
        created_at_unix_ms: created_at
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_millis() as u64)
            .unwrap_or_default(),
        job_id: job.id.clone(),
        model: ModelInfo {
            display_name: spec.model_display_name.clone(),
            architecture: spec.architecture.clone(),
            components: metadata_components(&spec.model_sha256, &spec.components),
        },
        settings: SettingsInfo {
            kind: match spec.settings.kind {
                SettingsKind::Setup => "setup",
                SettingsKind::Family => "family",
            }
            .to_owned(),
            id: spec.settings.id.clone(),
            revision: spec.settings.revision,
        },
        prompt: spec.prompt.clone(),
        negative_prompt: spec.negative_prompt.clone(),
        width: region.map_or(spec.width, |region| region.source_width),
        height: region.map_or(spec.height, |region| region.source_height),
        steps: spec.steps,
        cfg_scale: spec.cfg_scale,
        sampler: job_sampler_name(spec.sampler).to_owned(),
        scheduler: job_scheduler_name(spec.scheduler).to_owned(),
        flow_shift: spec.flow_shift,
        sigmas: spec.sigmas.clone(),
        seed: spec.seed,
        runtime,
        image_to_image: spec.image_to_image.as_ref().map(|image| ImageToImageInfo {
            source_sha256: image.source_sha256.clone(),
            strength: image.strength,
        }),
        reference_image: spec
            .reference_image
            .as_ref()
            .map(|image| ReferenceImageInfo {
                source_sha256: image.source_sha256.clone(),
            }),
        inpainting: spec.inpainting.as_ref().map(|mask| InpaintingInfo {
            mask_sha256: mask.mask_sha256.clone(),
            feather: mask.feather,
            placement: match mask.placement {
                FeatherPlacement::Inside => gallery::FeatherPlacement::Inside,
                FeatherPlacement::AcrossBoundary => gallery::FeatherPlacement::AcrossBoundary,
            },
            area: if mask.region.is_some() {
                gallery::InpaintArea::AroundMask
            } else {
                gallery::InpaintArea::WholeImage
            },
            context_box: mask.region.map(|region| gallery::ContextBox {
                x: region.x,
                y: region.y,
                width: region.width,
                height: region.height,
            }),
            generation_width: mask.region.map(|_| spec.width),
            generation_height: mask.region.map(|_| spec.height),
            content: match mask.content {
                MaskedContent::Original => gallery::MaskedContent::Original,
                MaskedContent::Surroundings => gallery::MaskedContent::Surroundings,
            },
        }),
        loras: spec.loras.as_ref().map(|loras| {
            loras
                .iter()
                .map(|lora| LoraInfo {
                    display_name: lora.display_name.clone(),
                    sha256: lora.sha256.clone(),
                    weight: lora.weight,
                })
                .collect()
        }),
    }
}

/// How a saved image names its model files: one `checkpoint`, or each
/// component of a multi-file model by role.
pub(crate) fn metadata_components(
    model_sha256: &str,
    components: &[SpecComponent],
) -> Vec<ComponentInfo> {
    if components.is_empty() {
        return vec![ComponentInfo {
            role: "checkpoint".to_owned(),
            sha256: model_sha256.to_owned(),
        }];
    }
    components
        .iter()
        .map(|component| ComponentInfo {
            role: match component.slot {
                ComponentSlot::DiffusionModel => "diffusion-model",
                ComponentSlot::ClipL => "text-encoder-clip-l",
                ComponentSlot::T5xxl => "text-encoder-t5-xxl",
                ComponentSlot::Vae => "vae",
                ComponentSlot::Llm => "text-encoder-llm",
                ComponentSlot::LlmVision => "vision-encoder-llm",
                ComponentSlot::Tokenizer => "tokenizer",
            }
            .to_owned(),
            sha256: component.sha256.clone(),
        })
        .collect()
}

/// A job's files on this device: one checkpoint path, or role-specific
/// component paths.
pub(crate) type JobFiles = (Option<PathBuf>, Vec<ModelComponent>);

/// Whether the worker would reuse `resident` for `request`. Desktop requests
/// carry no offload profile, so their first attempt never offloads to CPU.
fn resident_matches(resident: &ResidentModel, request: &GenerationRequest) -> bool {
    let sorted = |components: &[ModelComponent]| {
        let mut files = components
            .iter()
            .map(|component| (component.slot, component.path.clone()))
            .collect::<Vec<_>>();
        files.sort();
        files
    };
    !resident.offload_to_cpu
        && resident.model_path == request.model_path
        && sorted(&resident.components) == sorted(&request.components)
}

fn job_lora_files(
    store: &ComponentStore,
    registry: &Registry,
    spec: &GenerationSpec,
) -> Result<Vec<WorkerLora>, String> {
    spec.loras
        .iter()
        .flatten()
        .map(|lora| {
            let path = model_file(store, registry, &lora.sha256).ok_or_else(|| {
                format!(
                    "The selected LoRA {} is missing or changed. Import it again or remove it from this request.",
                    lora.display_name
                )
            })?;
            Ok(WorkerLora {
                path: path
                    .to_str()
                    .ok_or_else(|| "LoRA path cannot be represented as Unicode.".to_owned())?
                    .to_owned(),
                sha256: lora.sha256.clone(),
                weight: lora.weight,
            })
        })
        .collect()
}

#[derive(Debug, PartialEq, Eq)]
struct ModelFileStamp {
    size: u64,
    modified: SystemTime,
    #[cfg(unix)]
    identity: (u64, u64, i64, i64),
}

impl ModelFileStamp {
    fn read(path: &Path) -> io::Result<Self> {
        let metadata = fs::metadata(path)?;
        if !metadata.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Not a model file",
            ));
        }
        Ok(Self {
            size: metadata.len(),
            modified: metadata.modified()?,
            #[cfg(unix)]
            identity: {
                use std::os::unix::fs::MetadataExt;
                (
                    metadata.dev(),
                    metadata.ino(),
                    metadata.ctime(),
                    metadata.ctime_nsec(),
                )
            },
        })
    }

    /// Stable text form for the persisted cache; `None` where no reliable change
    /// marker exists, which keeps full verification on those platforms.
    fn persisted_key(&self) -> Option<String> {
        #[cfg(unix)]
        {
            let modified = self
                .modified
                .duration_since(SystemTime::UNIX_EPOCH)
                .ok()?
                .as_nanos();
            let (device, inode, ctime, ctime_nsec) = self.identity;
            Some(format!(
                "v1:{}:{modified}:{device}:{inode}:{ctime}:{ctime_nsec}",
                self.size
            ))
        }
        #[cfg(not(unix))]
        {
            None
        }
    }
}

#[derive(Default)]
struct ModelVerification {
    entries: HashMap<PathBuf, (ModelFileStamp, String)>,
    /// Successful verifications survive app restarts when the file stamp is unchanged.
    persisted: Option<Registry>,
    #[cfg(test)]
    hash_reads: u32,
}

impl ModelVerification {
    fn new(persisted: Registry) -> Self {
        Self {
            persisted: Some(persisted),
            ..Self::default()
        }
    }

    #[cfg(test)]
    fn verify_with(
        &mut self,
        path: &Path,
        expected: &str,
        hash: impl FnOnce(&Path) -> io::Result<String>,
    ) -> Result<(), String> {
        self.verify_file(path, expected, hash, &mut || {})
    }

    fn persisted_digest(&self, path: &Path, stamp: &ModelFileStamp) -> Option<String> {
        let (store, key) = self.persisted.as_ref().zip(stamp.persisted_key())?;
        match store.verified_file(path, &key) {
            Ok(digest) => digest,
            Err(error) => {
                let _ = error;
                crate::logging::event("generation_model_verification_store_failed");
                None
            }
        }
    }

    fn verify_file(
        &mut self,
        path: &Path,
        expected: &str,
        hash: impl FnOnce(&Path) -> io::Result<String>,
        before_hash: &mut dyn FnMut(),
    ) -> Result<(), String> {
        let failure = |error| format!("Cannot verify model file {}: {error}", path.display());
        let before = ModelFileStamp::read(path).map_err(failure)?;
        // Unix ctime catches same-size edits even when mtime is restored.
        // Without that change marker, keep the full verification.
        if let Some((stamp, digest)) = self.entries.get(path).filter(|_| cfg!(unix)) {
            if *stamp == before && digest.eq_ignore_ascii_case(expected) {
                crate::logging::event("generation_model_verification_cache_hit");
                return Ok(());
            }
        }
        self.entries.remove(path);
        if let Some(digest) = self.persisted_digest(path, &before) {
            if digest.eq_ignore_ascii_case(expected) {
                crate::logging::event("generation_model_verification_persisted_hit");
                self.entries.insert(path.to_owned(), (before, digest));
                return Ok(());
            }
        }
        before_hash();
        #[cfg(test)]
        {
            self.hash_reads += 1;
        }
        let actual = hash(path).map_err(failure)?;
        if ModelFileStamp::read(path).map_err(failure)? != before {
            return Err(format!(
                "The model file {} changed during verification.",
                path.display()
            ));
        }
        if !actual.eq_ignore_ascii_case(expected) {
            if let Some(store) = &self.persisted {
                if let Err(error) = store.forget_verified_file(path) {
                    let _ = error;
                    crate::logging::event("generation_model_verification_store_failed");
                }
            }
            return Err(format!(
                "The model file {} changed since the job was prepared. Refresh the model and review the request again.",
                path.display()
            ));
        }
        if let (Some(store), Some(key)) = (&self.persisted, before.persisted_key()) {
            if let Err(error) = store.record_verified_file(path, &actual, &key) {
                let _ = error;
                crate::logging::event("generation_model_verification_store_failed");
            }
        }
        if cfg!(unix) {
            self.entries.insert(path.to_owned(), (before, actual));
        }
        Ok(())
    }

    /// `before_hash` runs once, only when a full checksum read is needed.
    fn verify_job(
        &mut self,
        files: &JobFiles,
        spec: &GenerationSpec,
        before_hash: &mut dyn FnMut(),
    ) -> Result<(), String> {
        let mut expected = Vec::new();
        if let Some(path) = &files.0 {
            expected.push((path.as_path(), spec.model_sha256.as_str()));
        }
        for component in &files.1 {
            let identity = spec
                .components
                .iter()
                .find(|candidate| candidate.slot == component.slot)
                .ok_or_else(|| "The model component identity is missing.".to_owned())?;
            expected.push((Path::new(&component.path), identity.sha256.as_str()));
        }
        let mut notified = false;
        let mut notice = || {
            if !std::mem::replace(&mut notified, true) {
                before_hash();
            }
        };
        for (path, sha256) in expected {
            self.verify_file(path, sha256, file_sha256, &mut notice)?;
        }
        Ok(())
    }
}

fn job_content_rating(
    registry: &Registry,
    spec: &GenerationSpec,
) -> Result<gallery::ContentRating, String> {
    let mut identities = vec![spec.model_sha256.as_str()];
    identities.extend(
        spec.components
            .iter()
            .map(|component| component.sha256.as_str()),
    );
    identities.extend(spec.loras.iter().flatten().map(|lora| lora.sha256.as_str()));
    for sha256 in identities {
        let rating = registry
            .model_content_rating(sha256)
            .map_err(|error| error.to_string())?;
        if matches!(rating, gallery::ContentRating::PotentialNsfw { .. }) {
            return Ok(rating);
        }
    }
    Ok(gallery::ContentRating::Unknown)
}

/// Finds every file a job loads; names the first missing one by role.
fn job_files(
    store: &ComponentStore,
    registry: &Registry,
    spec: &GenerationSpec,
) -> Result<JobFiles, String> {
    if spec.components.is_empty() {
        return model_file(store, registry, &spec.model_sha256)
            .map(|path| (Some(path), Vec::new()))
            .ok_or_else(|| {
                "The model file is no longer on this device. Download it again from Models."
                    .to_owned()
            });
    }
    spec.components
        .iter()
        .map(|component| {
            model_file(store, registry, &component.sha256)
                .map(|path| ModelComponent {
                    slot: component.slot,
                    path: path.to_string_lossy().into_owned(),
                })
                .ok_or_else(|| {
                    format!(
                        "This setup's {} file is no longer on this device. Download the setup's files again from Models.",
                        component.slot.label()
                    )
                })
        })
        .collect::<Result<Vec<_>, _>>()
        .map(|components| (None, components))
}

fn generation_request(
    job: &GenerationJob,
    (model_path, components): JobFiles,
    raw_output: &Path,
    preview: &Path,
) -> GenerationRequest {
    let spec = &job.spec;
    GenerationRequest {
        job_id: job.id.clone(),
        model_path: model_path
            .map(|path| path.to_string_lossy().into_owned())
            .unwrap_or_default(),
        output_path: raw_output.to_string_lossy().into_owned(),
        prompt: spec.prompt.clone(),
        width: spec.width,
        height: spec.height,
        steps: spec.steps,
        seed: spec.seed,
        sampling: SamplingOptions {
            negative_prompt: Some(spec.negative_prompt.clone()).filter(|text| !text.is_empty()),
            cfg_scale: Some(spec.cfg_scale),
            sampler: Some(spec.sampler),
            scheduler: Some(spec.scheduler),
            flow_shift: spec.flow_shift,
            sigmas: spec.sigmas.clone(),
        },
        preview_path: Some(preview.to_string_lossy().into_owned()),
        hardware_key: None,
        fit_query: dmstudio_resolver::FitQuery {
            recipe_id: spec.settings.id.clone(),
            quantization: None,
            width: spec.width,
            height: spec.height,
            workload: None,
        },
        offload_retry_profile: None,
        components,
    }
}

/// Finds a present, registered model file by checksum: a managed copy first,
/// then an import kept in its original location whose size is unchanged.
fn model_file(store: &ComponentStore, registry: &Registry, sha256: &str) -> Option<PathBuf> {
    let stored = store.stored_component_path(sha256).ok()?;
    if stored.is_file() {
        return Some(stored);
    }
    registry
        .list_local_imports()
        .ok()?
        .into_iter()
        .filter(|import| import.sha256.as_deref() == Some(sha256))
        .filter_map(|import| {
            let path = store.local_import_path(&import).ok()?;
            fs::metadata(&path)
                .is_ok_and(|metadata| metadata.is_file() && metadata.len() == import.size_bytes)
                .then_some(path)
        })
        .next()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GenerationReadiness {
    Ready,
    NeedsFiles,
    Unavailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GenerationModelKind {
    /// A bundled setup (recipe) with pinned files.
    Setup,
    /// A recognized file using its family's settings card.
    File,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageToImageSupport {
    supported: bool,
    reason: Option<String>,
}

fn image_to_image_support(model: &GenerationModel, metal_on_macos: bool) -> ImageToImageSupport {
    let supported = metal_on_macos
        && image_to_image_platform_supported(&model.architecture, std::env::consts::ARCH)
        && model_accepts_image_to_image(model);
    ImageToImageSupport {
        supported,
        reason: (!supported).then(|| {
            if model.inpainting_only {
                "This checkpoint can only generate with a painted mask.".to_owned()
            } else {
                IMAGE_TO_IMAGE_UNVERIFIED_REASON.to_owned()
            }
        }),
    }
}

fn inpainting_platform_supported(os: &str, arch: &str, backend: &str) -> bool {
    os == "macos" && arch == "aarch64" && backend == "metal"
}

pub(crate) fn inpainting_backend_supported(backend: &str) -> bool {
    inpainting_platform_supported(std::env::consts::OS, std::env::consts::ARCH, backend)
}

pub(crate) fn current_inpainting_backend_supported() -> bool {
    Backend::for_current_platform()
        .is_ok_and(|backend| inpainting_backend_supported(backend.as_str()))
}

fn checkpoint_readiness(
    inpainting_only: bool,
    backend_supported: bool,
) -> (GenerationReadiness, Option<String>) {
    if !inpainting_only {
        (GenerationReadiness::Ready, None)
    } else if backend_supported {
        (
            GenerationReadiness::Ready,
            Some("This checkpoint requires a painted mask.".to_owned()),
        )
    } else {
        (
            GenerationReadiness::Unavailable,
            Some(INPAINTING_PLATFORM_REASON.to_owned()),
        )
    }
}

pub(crate) fn inpainting_model_identity_supported(
    architecture: &str,
    model_sha256: &str,
    components: &[SpecComponent],
) -> bool {
    let valid_hash =
        |hash: &str| hash.len() == 64 && hash.bytes().all(|byte| byte.is_ascii_hexdigit());
    if !valid_hash(model_sha256)
        || components
            .iter()
            .any(|component| !valid_hash(&component.sha256))
    {
        return false;
    }
    match architecture {
        "stable-diffusion-1.5" | "stable-diffusion-xl" if components.is_empty() => true,
        "flux.1" if components.len() == 4 => [
            ComponentSlot::DiffusionModel,
            ComponentSlot::ClipL,
            ComponentSlot::T5xxl,
            ComponentSlot::Vae,
        ]
        .into_iter()
        .all(|slot| {
            components.iter().any(|component| {
                component.slot == slot
                    && (slot != ComponentSlot::DiffusionModel
                        || component.sha256.eq_ignore_ascii_case(model_sha256))
            })
        }),
        "moss-image" | "krea-2" => verified_editing_stack(architecture, model_sha256, components),
        _ => false,
    }
}

fn verified_editing_stack(
    architecture: &str,
    model_sha256: &str,
    components: &[SpecComponent],
) -> bool {
    const MOSS_DIFFUSION: [&str; 2] = [
        "bf696d92122756ddcc6518d8ef9ffd648fa1de0931571432e0c43837d7f1371b",
        "902dbb0364d8b313cd91792b3cfe7c87b987386f0c5414986f3f1027b82b2225",
    ];
    let (diffusion, companions): (&[&str], &[(ComponentSlot, &str)]) = match architecture {
        "moss-image" => (
            &MOSS_DIFFUSION,
            &[
                (
                    ComponentSlot::Llm,
                    "03b74727a860a56338e042c4420bb3f04b2fec5734175f4cb9fa853daf52b7e8",
                ),
                (
                    ComponentSlot::Vae,
                    "868fe7b343cc8f3a19dbcfcafbc3d5f888802be3f89bd81b65b3621a066ce8f3",
                ),
                (
                    ComponentSlot::Tokenizer,
                    "06b9509352d2af50381ab2247e083b80d32d5c0aba91c272ca9ff729b6a0e523",
                ),
            ],
        ),
        "krea-2" => (
            &["273a98be1afe317bc7228403b6434647eaf866cebe6aff1980c401b950473807"],
            &[
                (
                    ComponentSlot::Llm,
                    "66358cb18bb6b3b1b6675aa412c7a88ef01d228f481184d13668e5201c730a0a",
                ),
                (
                    ComponentSlot::Vae,
                    "2fc39d31359a4b0a64f55876d8ff7fa8d780956ae2cb13463b0223e15148976b",
                ),
            ],
        ),
        "qwen-image-2-1" => (
            &["8940e8b522af886e0c0f5afddf720e82dd223cb9a43580b5f61c4d740452ac20"],
            &[
                (
                    ComponentSlot::Llm,
                    "67d1659bfe71b89d50b45a4ad1a9e5b997e5bb16ce5da66a6a6167abd569e9e2",
                ),
                (
                    ComponentSlot::Vae,
                    "bb21f7473051e1ac368515dd3f2e15cd44d7a11748ee8823e1ddca3e4876b7c9",
                ),
            ],
        ),
        _ => return false,
    };
    components.len() == companions.len() + 1
        && diffusion
            .iter()
            .any(|sha| sha.eq_ignore_ascii_case(model_sha256))
        && companions
            .iter()
            .copied()
            .chain([(ComponentSlot::DiffusionModel, model_sha256)])
            .all(|(slot, sha)| {
                components.iter().any(|component| {
                    component.slot == slot && component.sha256.eq_ignore_ascii_case(sha)
                })
            })
}

fn image_to_image_stack_supported(
    architecture: &str,
    identity: Option<(&str, &[SpecComponent])>,
) -> bool {
    matches!(
        architecture,
        "stable-diffusion-1.5" | "stable-diffusion-xl" | "flux.1"
    ) || identity
        .is_some_and(|(sha, components)| verified_editing_stack(architecture, sha, components))
}

fn model_stack_identity(model: &GenerationModel) -> Option<(&str, &[SpecComponent])> {
    model
        .model_sha256
        .as_deref()
        .map(|sha| (sha, model.components.as_slice()))
        .or_else(|| {
            model
                .pinned_identity
                .as_ref()
                .map(|(sha, components)| (sha.as_str(), components.as_slice()))
        })
}

fn model_accepts_image_to_image(model: &GenerationModel) -> bool {
    !model.inpainting_only
        && !model.reference_image
        && image_to_image_stack_supported(&model.architecture, model_stack_identity(model))
}

fn requires_verified_editing_stack(architecture: &str) -> bool {
    matches!(architecture, "moss-image" | "krea-2" | "qwen-image-2-1")
}

fn image_to_image_platform_supported(architecture: &str, cpu: &str) -> bool {
    !requires_verified_editing_stack(architecture) || cpu == "aarch64"
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
enum CapabilityKind {
    TextToImage,
    ImageToImage,
    ReferenceEditing,
    Inpainting,
    Lora,
    TransparentOutput,
}

/// Whether a setup's pinned files support a workflow. This is fixed by the
/// setup, not by downloads or the engine on this device (DMS-092).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
enum CapabilityStatus {
    Supported,
    Unsupported,
    /// Only for unpinned local files whose layout cannot be inspected yet.
    Unknown,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct GenerationCapability {
    id: CapabilityKind,
    status: CapabilityStatus,
    reason: Option<String>,
    /// Why this device cannot run a supported capability.
    #[serde(skip_serializing_if = "Option::is_none")]
    device_reason: Option<String>,
}

/// Bundled checkpoints pinned by SHA-256 that are dedicated 9-channel
/// inpainting checkpoints, so their layout is known before download.
const PINNED_INPAINTING_ONLY_CHECKPOINTS: &[&str] =
    &["fe1b97fe6544814eb6fc8ce53f04ad8d339ec6946b58b0afd566fcc47813fa8a"];

fn pinned_inpainting_only(checkpoint_sha256: &str) -> bool {
    PINNED_INPAINTING_ONLY_CHECKPOINTS
        .iter()
        .any(|pinned| pinned.eq_ignore_ascii_case(checkpoint_sha256))
}

fn requirement_sha256(requirement: &ComponentRequirement) -> Option<String> {
    match &requirement.source {
        Some(SourceReference::HuggingFace {
            sha256: Some(sha256),
            ..
        }) => Some(sha256.to_ascii_lowercase()),
        _ => None,
    }
}

/// The model checksum and components a recipe pins, known before download.
fn recipe_pinned_identity(recipe: &Recipe) -> Option<(String, Vec<SpecComponent>)> {
    let files: Vec<_> = recipe
        .dependencies
        .iter()
        .filter(|dependency| dependency.role != DependencyRole::Lora)
        .collect();
    if let [checkpoint] = files.as_slice() {
        if checkpoint.role == DependencyRole::Checkpoint {
            return Some((requirement_sha256(checkpoint)?, Vec::new()));
        }
    }
    let mut components = files
        .into_iter()
        .map(|dependency| {
            Some(SpecComponent {
                slot: component_slot(dependency)?,
                sha256: requirement_sha256(dependency)?,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    components.sort_by_key(|component| component.slot);
    let diffusion = components
        .iter()
        .find(|component| component.slot == ComponentSlot::DiffusionModel)?
        .sha256
        .clone();
    Some((diffusion, components))
}

/// Readiness messages that describe this device rather than the setup.
fn device_restriction(model: &GenerationModel) -> bool {
    model.readiness == GenerationReadiness::Unavailable
        && matches!(
            model.message.as_deref(),
            Some(INPAINTING_PLATFORM_REASON | REFERENCE_IMAGE_UNVERIFIED_REASON)
        )
}

fn model_capabilities(
    model: &GenerationModel,
    metal_on_macos: bool,
    inpainting_backend: bool,
) -> Vec<GenerationCapability> {
    let row =
        |id, status, reason: Option<&str>, device_reason: Option<&str>| GenerationCapability {
            id,
            status,
            reason: reason.map(str::to_owned),
            device_reason: device_reason.map(str::to_owned),
        };
    let unsupported = |id, reason: &str| row(id, CapabilityStatus::Unsupported, Some(reason), None);
    let supported = |id, reason: Option<&str>, device_reason: Option<&str>| {
        row(id, CapabilityStatus::Supported, reason, device_reason)
    };
    if model.readiness == GenerationReadiness::Unavailable && !device_restriction(model) {
        let reason = model
            .message
            .as_deref()
            .unwrap_or("This setup's files or configuration cannot be used for generation.");
        let mut rows: Vec<_> = [
            CapabilityKind::TextToImage,
            CapabilityKind::ImageToImage,
            CapabilityKind::ReferenceEditing,
            CapabilityKind::Inpainting,
            CapabilityKind::Lora,
        ]
        .into_iter()
        .map(|id| unsupported(id, reason))
        .collect();
        if model.architecture == "qwen-image-2-1" && !model.reference_image {
            rows.push(unsupported(CapabilityKind::TransparentOutput, reason));
        }
        return rows;
    }
    let layout_unknown = !model.layout_known
        && matches!(
            model.architecture.as_str(),
            "stable-diffusion-1.5" | "stable-diffusion-xl"
        );
    let unknown = |id| {
        row(
            id,
            CapabilityStatus::Unknown,
            Some("The checkpoint layout is identified once its file is present on this device."),
            None,
        )
    };
    let inpainting_device = (!inpainting_backend).then_some(INPAINTING_PLATFORM_REASON);
    let text = if model.reference_image {
        unsupported(
            CapabilityKind::TextToImage,
            "This setup requires a reference image.",
        )
    } else if layout_unknown {
        unknown(CapabilityKind::TextToImage)
    } else if model.inpainting_only {
        unsupported(
            CapabilityKind::TextToImage,
            "This checkpoint requires a source image and painted mask.",
        )
    } else {
        supported(CapabilityKind::TextToImage, None, None)
    };
    let identity = model_stack_identity(model);
    let image_stack_supported = image_to_image_stack_supported(&model.architecture, identity);
    let image = if model.reference_image {
        unsupported(
            CapabilityKind::ImageToImage,
            "This setup uses reference editing instead of image-to-image.",
        )
    } else if !image_stack_supported {
        unsupported(
            CapabilityKind::ImageToImage,
            "Image-to-image is not supported for this model stack.",
        )
    } else if layout_unknown {
        unknown(CapabilityKind::ImageToImage)
    } else if model.inpainting_only {
        unsupported(
            CapabilityKind::ImageToImage,
            "This checkpoint requires inpainting with a painted mask.",
        )
    } else {
        let device_reason = if requires_verified_editing_stack(&model.architecture) {
            (!inpainting_backend)
                .then_some("Image-to-image requires an Apple silicon Mac with Metal.")
        } else {
            (!metal_on_macos).then_some("Image-to-image requires macOS with Metal.")
        };
        supported(CapabilityKind::ImageToImage, None, device_reason)
    };
    let reference = if model.reference_image && model.architecture == "qwen-image-2-1" {
        supported(
            CapabilityKind::ReferenceEditing,
            None,
            (!inpainting_backend)
                .then_some("Reference editing requires an Apple silicon Mac with Metal."),
        )
    } else {
        unsupported(
            CapabilityKind::ReferenceEditing,
            "This setup does not support reference-image editing.",
        )
    };
    let identity_verified = identity.is_some_and(|(sha256, components)| {
        inpainting_model_identity_supported(&model.architecture, sha256, components)
    });
    let inpainting = if model.reference_image
        || !image_stack_supported
        || model.architecture == "qwen-image-2-1"
    {
        unsupported(
            CapabilityKind::Inpainting,
            "Inpainting is not supported for this model family or reference-edit setup.",
        )
    } else if layout_unknown {
        unknown(CapabilityKind::Inpainting)
    } else if !identity_verified {
        unsupported(
            CapabilityKind::Inpainting,
            "This setup does not have the verified checkpoint or complete component identities required for inpainting.",
        )
    } else {
        supported(
            CapabilityKind::Inpainting,
            Some("Requires a source image and painted mask."),
            inpainting_device,
        )
    };
    let lora = if model.reference_image
        || !matches!(
            model.architecture.as_str(),
            "stable-diffusion-1.5" | "stable-diffusion-xl" | "flux.1" | "moss-image"
        ) {
        unsupported(
            CapabilityKind::Lora,
            "LoRA adapters are not supported for this model family or reference-edit setup.",
        )
    } else if model.id.starts_with("custom:") && model.default_loras.is_empty() {
        unsupported(
            CapabilityKind::Lora,
            "This saved setup has no adapter. Edit the setup to add one.",
        )
    } else {
        let workflow = if model.inpainting_only {
            &inpainting
        } else {
            &text
        };
        GenerationCapability {
            id: CapabilityKind::Lora,
            status: workflow.status,
            reason: if workflow.status == CapabilityStatus::Supported {
                Some(
                    "Unknown adapter compatibility is shown as a note; known mismatches are blocked."
                        .to_owned(),
                )
            } else {
                workflow.reason.clone()
            },
            device_reason: workflow.device_reason.clone(),
        }
    };
    let transparent =
        (model.architecture == "qwen-image-2-1" && !model.reference_image).then(|| {
            GenerationCapability {
                id: CapabilityKind::TransparentOutput,
                status: text.status,
                reason: Some("Ask for a transparent background in the prompt.".to_owned()),
                device_reason: None,
            }
        });
    let mut rows = vec![text, image, reference, inpainting, lora];
    rows.extend(transparent);
    rows
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GenerationModel {
    /// `setup:<recipe-id>` or `file:<sha256>`.
    pub(crate) id: String,
    pub(crate) kind: GenerationModelKind,
    pub(crate) display_name: String,
    architecture: String,
    pub(crate) settings: SettingsSource,
    /// Display name of the setup or family whose settings apply.
    pub(crate) settings_name: String,
    /// Checksum of the file a ready model generates with.
    model_sha256: Option<String>,
    /// Complete file identities for binding adapter confirmations.
    components: Vec<SpecComponent>,
    /// Combined size of every file the setup loads, for advisory fit estimates.
    weight_bytes: Option<u64>,
    readiness: GenerationReadiness,
    message: Option<String>,
    options: Option<GenerationOptions>,
    image_to_image_support: ImageToImageSupport,
    inpainting_support: ImageToImageSupport,
    inpainting_only: bool,
    reference_image: bool,
    /// LoRAs a setup applies by default; Create starts with them (DMS-020).
    pub(crate) default_loras: Vec<RecipeLora>,
    /// Example prompts a setup suggests.
    pub(crate) sample_prompts: Vec<RecipeSamplePrompt>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    capabilities: Vec<GenerationCapability>,
    /// Model checksum and components the setup pins before any download.
    #[serde(skip)]
    pinned_identity: Option<(String, Vec<SpecComponent>)>,
    /// Whether the checkpoint layout (standard or inpainting-only) is known.
    #[serde(skip)]
    layout_known: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GenerationRuntime {
    available: bool,
    message: Option<String>,
    recovery: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GenerationOptionsResponse {
    api_version: &'static str,
    runtime: GenerationRuntime,
    models: Vec<GenerationModel>,
    loras: Vec<GenerationLora>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct GenerationLora {
    pub(crate) sha256: String,
    pub(crate) display_name: String,
    pub(crate) family: Option<String>,
    pub(crate) size_bytes: u64,
    pub(crate) available: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GenerationJobResponse {
    api_version: &'static str,
    job: GenerationJob,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GenerationJobsResponse {
    api_version: &'static str,
    jobs: Vec<GenerationJob>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GenerationInput {
    pub(crate) model_id: String,
    pub(crate) prompt: String,
    pub(crate) negative_prompt: String,
    pub(crate) settings: GenerationSettings,
    /// `None` picks a random seed; the job records the seed actually used.
    pub(crate) seed: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) loras: Option<Vec<LoraSelection>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) image_to_image: Option<ImageToImageSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) reference_image: Option<ReferenceImageSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) inpainting: Option<InpaintingSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) lora_confirmation: Option<LoraConfirmation>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) lora_rerun: Option<LoraRerun>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GenerationSourceImageResponse {
    pub(super) sha256: String,
    name: String,
    width: u32,
    height: u32,
    size_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GenerationMaskResponse {
    sha256: String,
    width: u32,
    height: u32,
    size_bytes: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SourceImageDimensions {
    width: u32,
    height: u32,
}

fn validate_image_to_image_spec(image: &ImageToImageSpec) -> Result<(), String> {
    if image.source_sha256.len() != 64
        || !image
            .source_sha256
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit())
    {
        return Err("The source image identity is invalid. Select the image again.".to_owned());
    }
    if !image.strength.is_finite() || !(0.05..=1.0).contains(&image.strength) {
        return Err("Denoising strength must be from 0.05 to 1.00.".to_owned());
    }
    Ok(())
}

fn invalid_source_image() -> String {
    "Choose an opaque PNG, JPEG, or BMP no larger than 64 MiB and 16 megapixels.".to_owned()
}

fn source_pixel_count(width: u32, height: u32) -> Option<usize> {
    u64::from(width)
        .checked_mul(u64::from(height))
        .filter(|count| *count > 0 && *count <= MAX_SOURCE_IMAGE_PIXELS)
        .and_then(|count| usize::try_from(count).ok())
}

fn validate_source_png_bytes(bytes: &[u8]) -> Result<SourceImageDimensions, String> {
    if bytes.is_empty() || bytes.len() > MAX_SOURCE_IMAGE_BYTES {
        return Err(invalid_source_image());
    }
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND);
    let mut reader = decoder.read_info().map_err(|_| invalid_source_image())?;
    let (width, height) = (reader.info().width, reader.info().height);
    let pixel_count = source_pixel_count(width, height).ok_or_else(invalid_source_image)?;
    let decoded = reader
        .output_buffer_size()
        .ok_or_else(invalid_source_image)?;
    if decoded
        > pixel_count
            .checked_mul(8)
            .ok_or_else(invalid_source_image)?
    {
        return Err(invalid_source_image());
    }
    let mut pixels = vec![0; decoded];
    let frame = reader
        .next_frame(&mut pixels)
        .map_err(|_| invalid_source_image())?;
    let pixels = &pixels[..frame.buffer_size()];
    let (channels, alpha) = match frame.color_type {
        png::ColorType::Rgb => (3, false),
        png::ColorType::Rgba => (4, true),
        png::ColorType::Grayscale => (1, false),
        png::ColorType::GrayscaleAlpha => (2, true),
        _ => return Err(invalid_source_image()),
    };
    let sample_bytes = match frame.bit_depth {
        png::BitDepth::Eight => 1,
        png::BitDepth::Sixteen => 2,
        _ => return Err(invalid_source_image()),
    };
    let stride = channels * sample_bytes;
    if pixels.len()
        != pixel_count
            .checked_mul(stride)
            .ok_or_else(invalid_source_image)?
        || (alpha
            && pixels.chunks_exact(stride).any(|pixel| {
                pixel[(channels - 1) * sample_bytes..]
                    .iter()
                    .any(|byte| *byte != 255)
            }))
    {
        return Err(invalid_source_image());
    }
    Ok(SourceImageDimensions {
        width: frame.width,
        height: frame.height,
    })
}

#[derive(Default)]
struct BoundedSourcePng(Vec<u8>);

impl Write for BoundedSourcePng {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() > MAX_SOURCE_IMAGE_BYTES.saturating_sub(self.0.len()) {
            return Err(io::Error::other("normalized source exceeds 64 MiB"));
        }
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn validate_jpeg_stream(bytes: &[u8]) -> Result<(), String> {
    // A second decoder rejects missing end markers that image's JPEG decoder tolerates.
    let mut decoder = jpeg_decoder::Decoder::new(Cursor::new(bytes));
    decoder.set_max_decoding_buffer_size((MAX_SOURCE_IMAGE_PIXELS * 4) as usize);
    decoder.read_info().map_err(|_| invalid_source_image())?;
    let info = decoder.info().ok_or_else(invalid_source_image)?;
    source_pixel_count(u32::from(info.width), u32::from(info.height))
        .ok_or_else(invalid_source_image)?;
    decoder.decode().map_err(|_| invalid_source_image())?;
    Ok(())
}

fn normalize_source_image(bytes: Vec<u8>) -> Result<(Vec<u8>, SourceImageDimensions), String> {
    if bytes.is_empty() || bytes.len() > MAX_SOURCE_IMAGE_BYTES {
        return Err(invalid_source_image());
    }
    let format = image::guess_format(&bytes).map_err(|_| invalid_source_image())?;
    if format == image::ImageFormat::Png {
        let dimensions = validate_source_png_bytes(&bytes)?;
        return Ok((bytes, dimensions));
    }
    if !matches!(format, image::ImageFormat::Jpeg | image::ImageFormat::Bmp) {
        return Err(invalid_source_image());
    }
    if format == image::ImageFormat::Jpeg {
        validate_jpeg_stream(&bytes)?;
    }

    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_SOURCE_IMAGE_PIXELS as u32);
    limits.max_image_height = Some(MAX_SOURCE_IMAGE_PIXELS as u32);
    limits.max_alloc = Some(MAX_SOURCE_IMAGE_PIXELS * 8);
    let mut reader = image::ImageReader::with_format(Cursor::new(&bytes), format);
    reader.limits(limits.clone());
    let mut decoder = reader.into_decoder().map_err(|_| invalid_source_image())?;
    let (width, height) = decoder.dimensions();
    let pixel_count = source_pixel_count(width, height).ok_or_else(invalid_source_image)?;
    let decoded_size = decoder.total_bytes();
    if decoded_size
        > pixel_count
            .checked_mul(4)
            .ok_or_else(invalid_source_image)? as u64
    {
        return Err(invalid_source_image());
    }
    limits
        .reserve(decoded_size)
        .map_err(|_| invalid_source_image())?;
    decoder
        .set_limits(limits)
        .map_err(|_| invalid_source_image())?;
    let orientation = decoder.orientation().map_err(|_| invalid_source_image())?;
    let mut image =
        image::DynamicImage::from_decoder(decoder).map_err(|_| invalid_source_image())?;
    drop(bytes);
    if image.color().has_alpha() && image.pixels().any(|(_, _, pixel)| pixel[3] != 255) {
        return Err("Transparent images are not supported. Choose an opaque image.".to_owned());
    }
    image.apply_orientation(orientation);
    let rgb = image.into_rgb8();
    let dimensions = SourceImageDimensions {
        width: rgb.width(),
        height: rgb.height(),
    };
    let mut encoded = BoundedSourcePng::default();
    {
        let mut encoder = png::Encoder::new(&mut encoded, dimensions.width, dimensions.height);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder
            .write_header()
            .map_err(|error| format!("Cannot convert the selected source image to PNG: {error}"))?;
        {
            let mut stream = writer.stream_writer().map_err(|error| {
                format!("Cannot convert the selected source image to PNG: {error}")
            })?;
            stream.write_all(rgb.as_raw()).map_err(|error| {
                format!("Cannot convert the selected source image to PNG: {error}")
            })?;
            stream.finish().map_err(|error| {
                format!("Cannot convert the selected source image to PNG: {error}")
            })?;
        }
        writer
            .finish()
            .map_err(|error| format!("Cannot convert the selected source image to PNG: {error}"))?;
    }
    Ok((encoded.0, dimensions))
}

pub(crate) fn source_image_path(paths: &GenerationPaths, sha256: &str) -> Result<PathBuf, String> {
    if sha256.len() != 64 || !sha256.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("The source image identity is invalid.".to_owned());
    }
    Ok(paths.source_images_dir.join(format!("{sha256}.png")))
}

pub(crate) fn validate_retained_source_image(
    paths: &GenerationPaths,
    sha256: &str,
) -> Result<(), String> {
    read_retained_source_image(paths, sha256)
        .map(|_| ())
        .map_err(|_| "The retained source image is missing or changed. Select it again.".to_owned())
}

fn read_retained_source_image(paths: &GenerationPaths, sha256: &str) -> Result<Vec<u8>, String> {
    let path = source_image_path(paths, sha256)?;
    let unavailable = || "The retained source image is no longer available.".to_owned();
    let mut bytes = Vec::new();
    fs::File::open(&path)
        .map_err(|_| unavailable())?
        .take((MAX_SOURCE_IMAGE_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| unavailable())?;
    if bytes.len() > MAX_SOURCE_IMAGE_BYTES
        || !bytes_sha256(&bytes).eq_ignore_ascii_case(sha256)
        || validate_source_png_bytes(&bytes).is_err()
    {
        return Err("The retained source image is missing, changed, or invalid.".to_owned());
    }
    Ok(bytes)
}

fn mask_image_path(paths: &GenerationPaths, sha256: &str) -> Result<PathBuf, String> {
    if sha256.len() != 64 || !sha256.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("The mask identity is invalid.".to_owned());
    }
    Ok(paths.mask_images_dir.join(format!("{sha256}.png")))
}

fn validate_mask_png_bytes(bytes: &[u8]) -> Result<SourceImageDimensions, String> {
    mask_png_shape(bytes).map(|(dimensions, _)| dimensions)
}

/// The dimensions of a valid mask PNG and the bounds of its painted pixels.
fn mask_png_shape(bytes: &[u8]) -> Result<(SourceImageDimensions, PaintedBounds), String> {
    let invalid = || "The mask must be an opaque, nonempty black-and-white PNG.".to_owned();
    if bytes.is_empty() || bytes.len() > MAX_SOURCE_IMAGE_BYTES {
        return Err(invalid());
    }
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND);
    let mut reader = decoder.read_info().map_err(|_| invalid())?;
    let pixel_count =
        source_pixel_count(reader.info().width, reader.info().height).ok_or_else(invalid)?;
    let size = reader.output_buffer_size().ok_or_else(invalid)?;
    if size > pixel_count.checked_mul(4).ok_or_else(invalid)? {
        return Err(invalid());
    }
    let mut decoded = vec![0; size];
    let frame = reader.next_frame(&mut decoded).map_err(|_| invalid())?;
    if frame.bit_depth != png::BitDepth::Eight {
        return Err(invalid());
    }
    let (channels, grayscale, alpha) = match frame.color_type {
        png::ColorType::Rgb => (3, false, false),
        png::ColorType::Rgba => (4, false, true),
        png::ColorType::Grayscale => (1, true, false),
        png::ColorType::GrayscaleAlpha => (2, true, true),
        _ => return Err(invalid()),
    };
    let pixels = &decoded[..frame.buffer_size()];
    if pixels.len() != pixel_count.checked_mul(channels).ok_or_else(invalid)? {
        return Err(invalid());
    }
    let mut values = Vec::with_capacity(pixel_count);
    for pixel in pixels.chunks_exact(channels) {
        let value = pixel[0];
        if !matches!(value, 0 | 255)
            || (!grayscale && (pixel[1] != value || pixel[2] != value))
            || (alpha && pixel[channels - 1] != 255)
        {
            return Err(invalid());
        }
        values.push(value);
    }
    let painted = PaintedBounds::of_mask(&values, frame.width, frame.height).ok_or_else(invalid)?;
    Ok((
        SourceImageDimensions {
            width: frame.width,
            height: frame.height,
        },
        painted,
    ))
}

fn read_retained_mask(paths: &GenerationPaths, sha256: &str) -> Result<Vec<u8>, String> {
    let path = mask_image_path(paths, sha256)?;
    let unavailable = || "The retained mask is missing, changed, or invalid.".to_owned();
    let mut bytes = Vec::new();
    fs::File::open(path)
        .map_err(|_| unavailable())?
        .take((MAX_SOURCE_IMAGE_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| unavailable())?;
    if bytes.len() > MAX_SOURCE_IMAGE_BYTES
        || !bytes_sha256(&bytes).eq_ignore_ascii_case(sha256)
        || validate_mask_png_bytes(&bytes).is_err()
    {
        return Err(unavailable());
    }
    Ok(bytes)
}

/// The source size and painted area of a retained mask, used to place an
/// around-mask context area.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct MaskGeometry {
    pub(crate) source_width: u32,
    pub(crate) source_height: u32,
    pub(crate) painted: PaintedBounds,
}

pub(crate) fn validate_retained_mask(
    paths: &GenerationPaths,
    mask_sha256: &str,
    source_sha256: &str,
) -> Result<MaskGeometry, String> {
    let mask = read_retained_mask(paths, mask_sha256)?;
    let source = read_retained_source_image(paths, source_sha256)?;
    let (dimensions, painted) = mask_png_shape(&mask)?;
    if dimensions != validate_source_png_bytes(&source)? {
        return Err("The mask dimensions no longer match the source image.".to_owned());
    }
    Ok(MaskGeometry {
        source_width: dimensions.width,
        source_height: dimensions.height,
        painted,
    })
}

/// Places the context area of an around-mask request for `ready`'s native
/// size and sets the request's generation size to match. Whole-image requests
/// are unchanged.
pub(crate) fn apply_around_mask_region(
    input: &mut GenerationInput,
    ready: &ReadyModel,
    geometry: Option<MaskGeometry>,
) -> Result<(), String> {
    let Some(mask) = input.inpainting.as_mut() else {
        return Ok(());
    };
    if mask.area != InpaintArea::AroundMask {
        mask.region = None;
        return Ok(());
    }
    let geometry = geometry
        .ok_or_else(|| "The mask must be checked before inpainting around it.".to_owned())?;
    let options = &ready.options;
    let bound = |value: f64| value.clamp(0.0, f64::from(u32::MAX)) as u32;
    let context = around_mask_context(
        geometry.source_width,
        geometry.source_height,
        geometry.painted,
        GenerationSizeRules {
            native_width: options.defaults.width,
            native_height: options.defaults.height,
            multiple: options.dimension_multiple,
            min_width: bound(options.width.minimum.ceil()),
            max_width: bound(options.width.maximum.floor()),
            min_height: bound(options.height.minimum.ceil()),
            max_height: bound(options.height.maximum.floor()),
        },
    )
    .ok_or_else(|| "The painted area can't be placed in this source image.".to_owned())?;
    mask.region = Some(context.region);
    input.settings.width = context.width;
    input.settings.height = context.height;
    Ok(())
}

pub(super) fn store_generation_mask(
    paths: &GenerationPaths,
    source_sha256: &str,
    bytes: &[u8],
) -> Result<GenerationMaskResponse, String> {
    let dimensions = validate_mask_png_bytes(bytes)?;
    let source = read_retained_source_image(paths, source_sha256)?;
    if dimensions != validate_source_png_bytes(&source)? {
        return Err("The mask dimensions must match the source image.".to_owned());
    }
    let sha256 = bytes_sha256(bytes);
    let destination = mask_image_path(paths, &sha256)?;
    if destination.exists() {
        read_retained_mask(paths, &sha256)?;
    } else {
        let temporary = paths.mask_images_dir.join(format!(
            ".mask-{}-{}.partial",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|duration| duration.as_nanos())
                .unwrap_or_default()
        ));
        let result = (|| {
            let mut file = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temporary)
                .map_err(|error| format!("Cannot stage the painted mask: {error}"))?;
            file.write_all(bytes)
                .and_then(|()| file.sync_all())
                .map_err(|error| format!("Cannot stage the painted mask: {error}"))?;
            drop(file);
            fs::rename(&temporary, &destination)
                .map_err(|error| format!("Cannot retain the painted mask: {error}"))
        })();
        if result.is_err() && temporary.exists() {
            fs::remove_file(&temporary)
                .map_err(|error| format!("Cannot clean up the staged mask: {error}"))?;
        }
        result?;
    }
    Ok(GenerationMaskResponse {
        sha256,
        width: dimensions.width,
        height: dimensions.height,
        size_bytes: bytes.len() as u64,
    })
}

pub(crate) fn retain_mcp_source_image(
    generation: &GenerationState,
    bytes: Vec<u8>,
    name: String,
) -> Result<GenerationSourceImageResponse, String> {
    let source = store_source_image_bytes(&generation.paths, bytes, name)?;
    generation
        .selected_source_images
        .lock()
        .map_err(|_| "Source image selection state is unavailable.".to_owned())?
        .insert(source.sha256.clone());
    Ok(source)
}

pub(crate) fn retain_mcp_mask(
    generation: &GenerationState,
    source_sha256: &str,
    bytes: &[u8],
) -> Result<GenerationMaskResponse, String> {
    store_generation_mask(&generation.paths, source_sha256, bytes)
}

fn store_selected_mask(
    paths: &GenerationPaths,
    selected_masks: &Mutex<HashSet<String>>,
    source_sha256: &str,
    bytes: &[u8],
) -> Result<GenerationMaskResponse, String> {
    let mut selected = selected_masks
        .lock()
        .map_err(|_| "Mask selection state is unavailable.".to_owned())?;
    let mask = store_generation_mask(paths, source_sha256, bytes)?;
    selected.insert(mask.sha256.clone());
    Ok(mask)
}

fn read_selected_mask(
    paths: &GenerationPaths,
    selected_masks: &Mutex<HashSet<String>>,
    sha256: &str,
) -> Result<Vec<u8>, String> {
    let mut selected = selected_masks
        .lock()
        .map_err(|_| "Mask selection state is unavailable.".to_owned())?;
    let bytes = read_retained_mask(paths, sha256)?;
    selected.insert(sha256.to_owned());
    Ok(bytes)
}

#[tauri::command]
pub async fn pick_generation_source_image(
    app: AppHandle,
    generation: State<'_, GenerationState>,
) -> Result<Option<GenerationSourceImageResponse>, String> {
    use tauri_plugin_dialog::DialogExt;
    let paths = generation.paths.clone();
    let selected = tauri::async_runtime::spawn_blocking(move || {
        let picked = app
            .dialog()
            .file()
            .set_title("Choose a source image")
            .add_filter("PNG, JPEG, and BMP images", &["png", "jpg", "jpeg", "bmp"])
            .blocking_pick_file();
        let Some(picked) = picked else {
            return Ok(None);
        };
        let path = picked
            .into_path()
            .map_err(|error| format!("Cannot use the selected source image: {error}"))?;
        store_source_image(&paths, &path).map(Some)
    })
    .await
    .map_err(|error| format!("Source image picker task failed: {error}"))??;
    if let Some(source) = &selected {
        generation
            .selected_source_images
            .lock()
            .map_err(|_| "Source image selection state is unavailable.".to_owned())?
            .insert(source.sha256.clone());
    }
    Ok(selected)
}

/// Retains a downloaded or saved image as a selected source image.
fn select_source_image_bytes(
    generation: &GenerationState,
    bytes: Vec<u8>,
    name: String,
) -> Result<GenerationSourceImageResponse, String> {
    let mut selected = generation
        .selected_source_images
        .lock()
        .map_err(|_| "Source image selection state is unavailable.".to_owned())?;
    let source = store_source_image_bytes(&generation.paths, bytes, name)?;
    selected.insert(source.sha256.clone());
    Ok(source)
}

#[tauri::command]
pub async fn use_gallery_image_as_source(
    name: String,
    generation: State<'_, GenerationState>,
) -> Result<GenerationSourceImageResponse, String> {
    let outputs_dir = generation.paths.outputs_dir.clone();
    let image_name = name.clone();
    let bytes = tauri::async_runtime::spawn_blocking(move || {
        let path = dmstudio_data::gallery::output_path(&outputs_dir, &image_name)
            .map_err(|error| error.to_string())?;
        fs::read(path).map_err(|error| format!("Cannot read the saved image: {error}"))
    })
    .await
    .map_err(|error| format!("Saved image read task failed: {error}"))??;
    select_source_image_bytes(&generation, bytes, name)
}

#[tauri::command]
pub async fn use_civitai_example_as_source(
    url: String,
    generation: State<'_, GenerationState>,
) -> Result<GenerationSourceImageResponse, String> {
    let name = url
        .rsplit('/')
        .next()
        .filter(|name| !name.is_empty() && name.chars().count() <= 255)
        .unwrap_or("CivitAI example")
        .to_owned();
    let bytes = tauri::async_runtime::spawn_blocking(move || {
        dmstudio_data::CivitaiClient::new()
            .and_then(|client| client.download_example_image(&url))
            .map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| format!("CivitAI example download task failed: {error}"))??;
    select_source_image_bytes(&generation, bytes, name)
}

#[tauri::command]
pub async fn get_generation_source_image(
    sha256: String,
    generation: State<'_, GenerationState>,
) -> Result<tauri::ipc::Response, String> {
    let paths = generation.paths.clone();
    let expected_sha256 = sha256.clone();
    let bytes = tauri::async_runtime::spawn_blocking(move || {
        read_retained_source_image(&paths, &expected_sha256)
    })
    .await
    .map_err(|error| format!("Source image preview task failed: {error}"))??;
    generation
        .selected_source_images
        .lock()
        .map_err(|_| "Source image selection state is unavailable.".to_owned())?
        .insert(sha256);
    Ok(tauri::ipc::Response::new(bytes))
}

#[tauri::command]
pub async fn save_generation_mask(
    request: tauri::ipc::Request<'_>,
    generation: State<'_, GenerationState>,
) -> Result<GenerationMaskResponse, String> {
    let source_sha256 = request
        .headers()
        .get("x-source-sha256")
        .and_then(|value| value.to_str().ok())
        .ok_or_else(|| "The mask's source image identity is missing.".to_owned())?
        .to_owned();
    let bytes = match request.body() {
        tauri::ipc::InvokeBody::Raw(bytes) if bytes.len() <= MAX_SOURCE_IMAGE_BYTES => {
            bytes.clone()
        }
        _ => return Err("The mask must be sent as a bounded PNG image.".to_owned()),
    };
    let paths = generation.paths.clone();
    let selected_masks = Arc::clone(&generation.selected_masks);
    let mask = tauri::async_runtime::spawn_blocking(move || {
        store_selected_mask(&paths, &selected_masks, &source_sha256, &bytes)
    })
    .await
    .map_err(|error| format!("Mask save task failed: {error}"))??;
    Ok(mask)
}

#[tauri::command]
pub async fn get_generation_mask(
    sha256: String,
    generation: State<'_, GenerationState>,
) -> Result<tauri::ipc::Response, String> {
    let paths = generation.paths.clone();
    let expected = sha256.clone();
    let selected_masks = Arc::clone(&generation.selected_masks);
    let bytes = tauri::async_runtime::spawn_blocking(move || {
        read_selected_mask(&paths, &selected_masks, &expected)
    })
    .await
    .map_err(|error| format!("Mask preview task failed: {error}"))??;
    Ok(tauri::ipc::Response::new(bytes))
}

#[tauri::command]
pub fn release_generation_mask(
    sha256: String,
    generation: State<'_, GenerationState>,
) -> Result<(), String> {
    let path = mask_image_path(&generation.paths, &sha256)?;
    let mut selected = generation
        .selected_masks
        .lock()
        .map_err(|_| "Mask selection state is unavailable.".to_owned())?;
    selected.remove(&sha256);
    if mask_is_referenced(&generation.paths.outputs_dir, &sha256)?
        || generation.queue.list().iter().any(|job| {
            job.status != dmstudio_worker::queue::GenerationJobStatus::Completed
                && job
                    .spec
                    .inpainting
                    .as_ref()
                    .is_some_and(|mask| mask.mask_sha256.eq_ignore_ascii_case(&sha256))
        })
    {
        return Ok(());
    }
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!("Cannot remove the unreferenced mask: {error}")),
    }
}

#[tauri::command]
pub fn release_generation_source_image(
    sha256: String,
    generation: State<'_, GenerationState>,
) -> Result<(), String> {
    let path = source_image_path(&generation.paths, &sha256)?;
    let mut selected = generation
        .selected_source_images
        .lock()
        .map_err(|_| "Source image selection state is unavailable.".to_owned())?;
    selected.remove(&sha256);
    if source_is_referenced(&generation.paths.outputs_dir, &sha256)?
        || generation.queue.list().iter().any(|job| {
            job.status != dmstudio_worker::queue::GenerationJobStatus::Completed
                && (job
                    .spec
                    .image_to_image
                    .as_ref()
                    .is_some_and(|image| image.source_sha256.eq_ignore_ascii_case(&sha256))
                    || job
                        .spec
                        .reference_image
                        .as_ref()
                        .is_some_and(|image| image.source_sha256.eq_ignore_ascii_case(&sha256)))
        })
    {
        return Ok(());
    }
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!(
            "Cannot remove the unreferenced source image: {error}"
        )),
    }
}

#[derive(Clone, Copy)]
enum RetainedImageKind {
    Source,
    Mask,
}

fn retained_image_is_referenced(
    outputs_dir: &Path,
    sha256: &str,
    kind: RetainedImageKind,
) -> Result<bool, String> {
    for entry in fs::read_dir(outputs_dir).map_err(|error| error.to_string())? {
        let entry = entry.map_err(|error| error.to_string())?;
        if !entry.file_type().is_ok_and(|file_type| file_type.is_file())
            || !entry
                .path()
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("png"))
        {
            continue;
        }
        let (_, metadata_state) = gallery::read_png_metadata(&entry.path())
            .map_err(|error| format!("Cannot inspect output metadata: {error}"))?;
        let metadata = match metadata_state {
            gallery::MetadataState::Recorded { metadata } => metadata,
            gallery::MetadataState::Missing => continue,
            gallery::MetadataState::Unsupported { .. }
            | gallery::MetadataState::Malformed
            | gallery::MetadataState::Unreadable => return Ok(true),
        };
        let referenced = match kind {
            RetainedImageKind::Source => {
                metadata
                    .image_to_image
                    .as_ref()
                    .is_some_and(|image| image.source_sha256.eq_ignore_ascii_case(sha256))
                    || metadata
                        .reference_image
                        .as_ref()
                        .is_some_and(|image| image.source_sha256.eq_ignore_ascii_case(sha256))
            }
            RetainedImageKind::Mask => metadata
                .inpainting
                .as_ref()
                .is_some_and(|mask| mask.mask_sha256.eq_ignore_ascii_case(sha256)),
        };
        if referenced {
            return Ok(true);
        }
    }
    Ok(false)
}

fn source_is_referenced(outputs_dir: &Path, sha256: &str) -> Result<bool, String> {
    retained_image_is_referenced(outputs_dir, sha256, RetainedImageKind::Source)
}

fn mask_is_referenced(outputs_dir: &Path, sha256: &str) -> Result<bool, String> {
    retained_image_is_referenced(outputs_dir, sha256, RetainedImageKind::Mask)
}

fn prune_orphaned_source_images(
    paths: &GenerationPaths,
    protected_hashes: &HashSet<String>,
) -> Result<(), String> {
    prune_orphaned_images(
        &paths.source_images_dir,
        &paths.outputs_dir,
        protected_hashes,
        RetainedImageKind::Source,
    )
}

fn prune_orphaned_masks(
    paths: &GenerationPaths,
    protected_hashes: &HashSet<String>,
) -> Result<(), String> {
    prune_orphaned_images(
        &paths.mask_images_dir,
        &paths.outputs_dir,
        protected_hashes,
        RetainedImageKind::Mask,
    )
}

fn prune_orphaned_images(
    directory: &Path,
    outputs_dir: &Path,
    protected_hashes: &HashSet<String>,
    kind: RetainedImageKind,
) -> Result<(), String> {
    for entry in fs::read_dir(directory)
        .map_err(|error| format!("Cannot inspect retained generation inputs: {error}"))?
    {
        let entry =
            entry.map_err(|error| format!("Cannot inspect retained generation inputs: {error}"))?;
        if !entry.file_type().is_ok_and(|file_type| file_type.is_file())
            || !entry
                .path()
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("png"))
        {
            continue;
        }
        let source_path = entry.path();
        let Some(sha256) = source_path.file_stem().and_then(|stem| stem.to_str()) else {
            continue;
        };
        if sha256.len() != 64 || !sha256.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            continue;
        }
        if protected_hashes
            .iter()
            .any(|protected| protected.eq_ignore_ascii_case(sha256))
            || retained_image_is_referenced(outputs_dir, sha256, kind)?
        {
            continue;
        }
        fs::remove_file(entry.path())
            .map_err(|error| format!("Cannot remove an unreferenced generation input: {error}"))?;
    }
    Ok(())
}

pub(crate) fn prune_generation_source_images(generation: &GenerationState) -> Result<(), String> {
    let mut protected = generation
        .selected_source_images
        .lock()
        .map_err(|_| "Source image selection state is unavailable.".to_owned())?
        .clone();
    protected.extend(
        generation
            .queue
            .list()
            .into_iter()
            .filter(|job| job.status != dmstudio_worker::queue::GenerationJobStatus::Completed)
            .filter_map(|job| {
                job.spec
                    .image_to_image
                    .map(|image| image.source_sha256)
                    .or_else(|| job.spec.reference_image.map(|image| image.source_sha256))
            }),
    );
    prune_orphaned_source_images(&generation.paths, &protected)?;
    let selected_masks = generation
        .selected_masks
        .lock()
        .map_err(|_| "Mask selection state is unavailable.".to_owned())?;
    let mut protected_masks = selected_masks.clone();
    protected_masks.extend(
        generation
            .queue
            .list()
            .into_iter()
            .filter(|job| job.status != dmstudio_worker::queue::GenerationJobStatus::Completed)
            .filter_map(|job| job.spec.inpainting.map(|mask| mask.mask_sha256)),
    );
    let result = prune_orphaned_masks(&generation.paths, &protected_masks);
    drop(selected_masks);
    result
}

pub(super) fn store_source_image(
    paths: &GenerationPaths,
    source_path: &Path,
) -> Result<GenerationSourceImageResponse, String> {
    let source_file = fs::symlink_metadata(source_path)
        .map_err(|_| "The selected source image could not be opened.".to_owned())?;
    if !source_file.file_type().is_file() || source_file.len() > MAX_SOURCE_IMAGE_BYTES as u64 {
        return Err(invalid_source_image());
    }
    let file = fs::File::open(source_path)
        .map_err(|_| "The selected source image could not be opened.".to_owned())?;
    let mut bytes = Vec::new();
    file.take((MAX_SOURCE_IMAGE_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| "The selected source image could not be read.".to_owned())?;
    let name = source_path
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| name.chars().count() <= 255)
        .unwrap_or("Selected image")
        .to_owned();
    store_source_image_bytes(paths, bytes, name)
}

/// Validates, normalizes and retains source image bytes under their checksum.
pub(super) fn store_source_image_bytes(
    paths: &GenerationPaths,
    bytes: Vec<u8>,
    name: String,
) -> Result<GenerationSourceImageResponse, String> {
    if bytes.len() > MAX_SOURCE_IMAGE_BYTES {
        return Err(invalid_source_image());
    }
    let (bytes, dimensions) = normalize_source_image(bytes)?;
    let temporary = paths.source_images_dir.join(format!(
        ".source-{}-{}.partial",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or_default()
    ));
    let result = (|| {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
            .map_err(|error| format!("Cannot stage the selected source image: {error}"))?;
        file.write_all(&bytes)
            .and_then(|()| file.sync_all())
            .map_err(|error| format!("Cannot stage the selected source image: {error}"))?;
        drop(file);
        let sha256 = file_sha256(&temporary)
            .map_err(|error| format!("Cannot identify the selected source image: {error}"))?;
        let destination = source_image_path(paths, &sha256)?;
        if destination.exists() {
            let unchanged =
                file_sha256(&destination).is_ok_and(|actual| actual.eq_ignore_ascii_case(&sha256));
            if !unchanged {
                return Err(
                    "A retained source image is damaged; remove it from Gallery and select it again."
                        .to_owned(),
                );
            }
            fs::remove_file(&temporary)
                .map_err(|error| format!("Cannot clean up the staged source image: {error}"))?;
        } else {
            fs::rename(&temporary, &destination)
                .map_err(|error| format!("Cannot retain the selected source image: {error}"))?;
        }
        Ok(GenerationSourceImageResponse {
            sha256,
            name,
            width: dimensions.width,
            height: dimensions.height,
            size_bytes: bytes.len() as u64,
        })
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct LoraSelection {
    pub(crate) sha256: String,
    pub(crate) weight: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct LoraConfirmation {
    pub(crate) model_sha256: String,
    pub(crate) components: Vec<SpecComponent>,
    pub(crate) loras: Vec<LoraSelection>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum LoraRerunSource {
    Gallery { id: String, sha256: String },
    History { id: String },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct LoraRerun {
    pub(crate) source: LoraRerunSource,
    pub(crate) recorded_loras: Vec<LoraSelection>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) confirmation: Option<LoraConfirmation>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GenerationImageKind {
    Output,
    Preview,
}

/// A ready model resolved to its files and settings.
#[derive(Clone)]
pub(crate) struct ReadyModel {
    display_name: String,
    pub(crate) architecture: String,
    pub(crate) settings: SettingsSource,
    pub(crate) options: GenerationOptions,
    /// The checkpoint, or the diffusion model of a multi-file setup.
    pub(crate) model_sha256: String,
    /// Every file of a multi-file setup; empty for a single checkpoint.
    pub(crate) components: Vec<SpecComponent>,
    /// A dedicated inpainting checkpoint that can only generate with a mask.
    pub(crate) inpainting_only: bool,
    pub(crate) reference_image: bool,
}

fn setup_id(recipe_id: &str) -> String {
    format!("setup:{recipe_id}")
}

fn file_id(sha256: &str) -> String {
    format!("file:{sha256}")
}

fn setup_readiness(
    recipe: &Recipe,
    catalog: &DetectionCatalog,
    registry: &Registry,
    store: &ComponentStore,
) -> Result<(GenerationModel, Option<ReadyModel>), String> {
    let inventory = present_local_components(registry, store)?;
    setup_readiness_with_inventory(recipe, catalog, registry, store, &inventory)
}

fn setup_readiness_with_inventory(
    recipe: &Recipe,
    catalog: &DetectionCatalog,
    registry: &Registry,
    store: &ComponentStore,
    inventory: &[LocalComponent],
) -> Result<(GenerationModel, Option<ReadyModel>), String> {
    let settings = SettingsSource {
        kind: SettingsKind::Setup,
        id: recipe.id.clone(),
        revision: recipe.revision,
    };
    let mut model = GenerationModel {
        id: setup_id(&recipe.id),
        kind: GenerationModelKind::Setup,
        display_name: recipe.display_name.clone(),
        architecture: recipe.architecture.as_str().to_owned(),
        settings: settings.clone(),
        settings_name: recipe.display_name.clone(),
        model_sha256: None,
        components: Vec::new(),
        weight_bytes: None,
        readiness: GenerationReadiness::Unavailable,
        message: None,
        options: None,
        image_to_image_support: ImageToImageSupport {
            supported: false,
            reason: Some(IMAGE_TO_IMAGE_UNVERIFIED_REASON.to_owned()),
        },
        inpainting_support: ImageToImageSupport {
            supported: false,
            reason: Some(INPAINTING_UNVERIFIED_REASON.to_owned()),
        },
        inpainting_only: false,
        reference_image: recipe.reference_image,
        default_loras: recipe_loras(recipe),
        sample_prompts: recipe_sample_prompts(recipe),
        capabilities: Vec::new(),
        pinned_identity: recipe_pinned_identity(recipe),
        layout_known: true,
    };
    model.inpainting_only = model
        .pinned_identity
        .as_ref()
        .is_some_and(|(sha256, components)| {
            components.is_empty() && pinned_inpainting_only(sha256)
        });
    let family = catalog
        .families
        .iter()
        .find(|family| family.architecture == recipe.architecture);
    let presets = family
        .map(|family| family.presets.as_slice())
        .unwrap_or_default();
    let options = match generation_options(recipe, presets) {
        Ok(options) => options,
        Err(error) => {
            model.message = Some(error.to_string());
            return Ok((model, None));
        }
    };
    model.options = Some(options.clone());
    let plan = plan_catalog_dependencies(recipe, inventory);
    model.weight_bytes = plan_weight_bytes(&plan);
    // A setup's LoRAs apply to its model rather than load into a slot; each
    // must be the exact pinned file, stored and present (DMS-020).
    let (loras, model_components): (Vec<_>, Vec<_>) = plan
        .components
        .iter()
        .partition(|planned| planned.role == DependencyRole::Lora);
    let loras_present = loras.iter().all(|planned| {
        planned.status == dmstudio_resolver::DependencyStatus::Cached
            && planned
                .local_sha256
                .as_deref()
                .is_some_and(|sha| model_file(store, registry, sha).is_some())
    });
    if let [checkpoint] = model_components.as_slice() {
        if checkpoint.role == DependencyRole::Checkpoint {
            let present = checkpoint.local_sha256.as_deref().and_then(|sha| {
                model_file(store, registry, sha).map(|path| (sha.to_owned(), path))
            });
            return Ok(match (plan.status, present) {
                (DependencyPlanStatus::Complete, Some((model_sha256, path))) if loras_present => {
                    let Some(SourceReference::HuggingFace { file, .. }) = &checkpoint.source else {
                        model.message = Some(
                            "This setup's checkpoint has no format-bearing source filename."
                                .to_owned(),
                        );
                        return Ok((model, None));
                    };
                    let inspected =
                        super::detect_model_file_named(&path, file, catalog).and_then(|outcome| {
                            if let FileUsability::Ready { architecture, .. } =
                                catalog.usability(&outcome)
                            {
                                if architecture == recipe.architecture {
                                    return Ok(false);
                                }
                            }
                            dmstudio_resolver::inpainting_checkpoint_usability(
                                &outcome,
                                &catalog.families,
                            )
                            .filter(|checkpoint| {
                                checkpoint.inpainting_only
                                    && checkpoint.architecture == recipe.architecture
                            })
                            .map(|_| true)
                            .ok_or_else(|| {
                                "The checkpoint layout is not supported by this setup.".to_owned()
                            })
                        });
                    model.inpainting_only = match inspected {
                        Ok(inpainting_only) => inpainting_only,
                        Err(reason) => {
                            model.message =
                                Some(format!("This setup's checkpoint is unavailable: {reason}"));
                            return Ok((model, None));
                        }
                    };
                    (model.readiness, model.message) = checkpoint_readiness(
                        model.inpainting_only,
                        current_inpainting_backend_supported(),
                    );
                    model.model_sha256 = Some(model_sha256.clone());
                    let ready = ReadyModel {
                        display_name: recipe.display_name.clone(),
                        architecture: recipe.architecture.as_str().to_owned(),
                        settings,
                        options,
                        model_sha256,
                        components: Vec::new(),
                        inpainting_only: model.inpainting_only,
                        reference_image: model.reference_image,
                    };
                    (model, Some(ready))
                }
                _ => {
                    model.readiness = GenerationReadiness::NeedsFiles;
                    model.message = Some(
                        "Download this setup's files in Models before creating images.".to_owned(),
                    );
                    (model, None)
                }
            });
        }
    }

    // A multi-file setup must declare every file its family card requires,
    // and every planned component must be a present, checksum-matched file.
    let unsupported = match family.map(|family| missing_required_components(family, recipe)) {
        Some(Ok(missing)) if missing.is_empty() => None,
        Some(Ok(_)) => Some("This setup is missing files its model family needs.".to_owned()),
        Some(Err(reason)) => Some(reason),
        None => Some("This setup's model family isn't supported in this version.".to_owned()),
    };
    if let Some(reason) = unsupported {
        model.message = Some(format!("{reason} It can't generate in this version."));
        return Ok((model, None));
    }
    let mut components = Vec::new();
    let mut missing = Vec::new();
    for planned in model_components {
        let Some(slot) = recipe
            .dependencies
            .iter()
            .find(|requirement| requirement.id == planned.requirement_id)
            .and_then(component_slot)
        else {
            model.message = Some("This setup's files can't generate in this version.".to_owned());
            return Ok((model, None));
        };
        match planned
            .local_sha256
            .as_deref()
            .filter(|_| planned.status == dmstudio_resolver::DependencyStatus::Cached)
            .filter(|sha| model_file(store, registry, sha).is_some())
        {
            Some(sha256) => components.push(SpecComponent {
                slot,
                sha256: sha256.to_owned(),
            }),
            None => missing.push(slot),
        }
    }
    components.sort_by_key(|component| component.slot);
    let diffusion_model = components
        .iter()
        .find(|component| component.slot == ComponentSlot::DiffusionModel)
        .map(|component| component.sha256.clone());
    match diffusion_model {
        Some(model_sha256)
            if missing.is_empty()
                && loras_present
                && plan.status == DependencyPlanStatus::Complete =>
        {
            if model.reference_image && !current_inpainting_backend_supported() {
                model.message = Some(REFERENCE_IMAGE_UNVERIFIED_REASON.to_owned());
                return Ok((model, None));
            }
            model.readiness = GenerationReadiness::Ready;
            model.model_sha256 = Some(model_sha256.clone());
            model.components = components.clone();
            let ready = ReadyModel {
                display_name: recipe.display_name.clone(),
                architecture: recipe.architecture.as_str().to_owned(),
                settings,
                options,
                model_sha256,
                components,
                inpainting_only: false,
                reference_image: model.reference_image,
            };
            Ok((model, Some(ready)))
        }
        _ => {
            missing.sort();
            let mut labels: Vec<_> = missing.iter().map(|slot| slot.label()).collect();
            if !loras_present {
                labels.push("LoRA");
            }
            model.readiness = GenerationReadiness::NeedsFiles;
            model.message = Some(format!(
                "Download this setup's files in Models before creating images. Missing: {}.",
                labels.join(", ")
            ));
            Ok((model, None))
        }
    }
}

/// The worker-protocol slot a multi-file setup's requirement loads into.
fn component_slot(requirement: &ComponentRequirement) -> Option<ComponentSlot> {
    match requirement.slot()? {
        ModelSlot::Checkpoint => None,
        ModelSlot::DiffusionModel => Some(ComponentSlot::DiffusionModel),
        ModelSlot::ClipL => Some(ComponentSlot::ClipL),
        ModelSlot::T5Xxl => Some(ComponentSlot::T5xxl),
        ModelSlot::Vae => Some(ComponentSlot::Vae),
        ModelSlot::Llm => Some(ComponentSlot::Llm),
        ModelSlot::LlmVision => Some(ComponentSlot::LlmVision),
        ModelSlot::Tokenizer => Some(ComponentSlot::Tokenizer),
    }
}

/// Recognized files that are ready with their family's settings card, one per
/// checksum, excluding files a ready setup already uses.
fn file_models(
    catalog: &DetectionCatalog,
    registry: &Registry,
    store: &ComponentStore,
    excluded: &HashSet<String>,
) -> Result<Vec<(GenerationModel, ReadyModel)>, String> {
    let mut seen = excluded.clone();
    let mut models = Vec::new();
    for imported in registry
        .list_local_imports()
        .map_err(|error| error.to_string())?
    {
        let Some(sha256) = imported.sha256.clone() else {
            continue;
        };
        if seen.contains(&sha256) {
            continue;
        }
        let file = inspect_import_file(imported, store, catalog)?;
        if !file.available {
            continue;
        }
        let (architecture, family_id, family_revision, inpainting_only) = match &file.usability {
            FileUsability::Ready {
                architecture,
                family_id,
                family_revision,
            } => (
                architecture.clone(),
                family_id.clone(),
                *family_revision,
                false,
            ),
            FileUsability::VariantNotSupported { .. } => {
                let Some(checkpoint) = file.inpainting_checkpoint.clone() else {
                    continue;
                };
                (
                    checkpoint.architecture,
                    checkpoint.family_id,
                    checkpoint.family_revision,
                    checkpoint.inpainting_only,
                )
            }
            _ => continue,
        };
        let Some(family) = catalog
            .families
            .iter()
            .find(|family| family.id == family_id && family.revision == family_revision)
        else {
            continue;
        };
        let Ok(options) = family_generation_options(family) else {
            continue;
        };
        seen.insert(sha256.clone());
        let settings = SettingsSource {
            kind: SettingsKind::Family,
            id: family.id.clone(),
            revision: family.revision,
        };
        let display_name = file.imported.display_name.clone();
        let (readiness, message) =
            checkpoint_readiness(inpainting_only, current_inpainting_backend_supported());
        models.push((
            GenerationModel {
                id: file_id(&sha256),
                kind: GenerationModelKind::File,
                display_name: display_name.clone(),
                architecture: architecture.as_str().to_owned(),
                settings: settings.clone(),
                settings_name: family.display_name.clone(),
                model_sha256: Some(sha256.clone()),
                components: Vec::new(),
                weight_bytes: Some(file.imported.size_bytes),
                readiness,
                message,
                options: Some(options.clone()),
                image_to_image_support: ImageToImageSupport {
                    supported: false,
                    reason: Some(IMAGE_TO_IMAGE_UNVERIFIED_REASON.to_owned()),
                },
                inpainting_support: ImageToImageSupport {
                    supported: false,
                    reason: Some(INPAINTING_UNVERIFIED_REASON.to_owned()),
                },
                inpainting_only,
                reference_image: false,
                default_loras: Vec::new(),
                sample_prompts: Vec::new(),
                capabilities: Vec::new(),
                pinned_identity: None,
                layout_known: true,
            },
            ReadyModel {
                display_name,
                architecture: architecture.as_str().to_owned(),
                settings,
                options,
                model_sha256: sha256,
                components: Vec::new(),
                inpainting_only,
                reference_image: false,
            },
        ));
    }
    models.sort_by_key(|(model, _)| model.display_name.to_lowercase());
    Ok(models)
}

/// Every bundled setup, followed by recognized files ready with family settings.
fn base_generation_models(
    registry: &Registry,
    store: &ComponentStore,
    inventory: &[LocalComponent],
) -> Result<Vec<(GenerationModel, Option<ReadyModel>)>, String> {
    let catalog = DetectionCatalog::bundled()?;
    let mut models = Vec::new();
    for bundled in bundled_recipes()? {
        models.push(setup_readiness_with_inventory(
            &bundled.recipe,
            &catalog,
            registry,
            store,
            inventory,
        )?);
    }
    let used_by_setups = models
        .iter()
        .filter_map(|(_, ready)| ready.as_ref().map(|ready| ready.model_sha256.clone()))
        .collect::<HashSet<_>>();
    models.extend(
        file_models(&catalog, registry, store, &used_by_setups)?
            .into_iter()
            .map(|(model, ready)| (model, Some(ready))),
    );
    Ok(models)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupFileChoice {
    slot: ModelSlot,
    sha256: String,
    display_name: String,
    available: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupTemplate {
    model_id: String,
    display_name: String,
    inpainting_only: bool,
    configuration: CustomSetup,
    options: GenerationOptions,
    files: Vec<SetupFileChoice>,
    loras: Vec<RecipeLora>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupEditorResponse {
    api_version: &'static str,
    setups: Vec<SavedSetup<CustomSetup>>,
    templates: Vec<SetupTemplate>,
}

fn requirement_identity(requirement: &ComponentRequirement) -> Option<String> {
    match &requirement.source {
        Some(SourceReference::HuggingFace {
            sha256: Some(hash), ..
        }) => Some(hash.to_ascii_lowercase()),
        _ => None,
    }
}

fn recipe_stack(recipe: &Recipe) -> Result<Vec<(ModelSlot, String)>, String> {
    recipe
        .dependencies
        .iter()
        .filter(|item| item.role != DependencyRole::Lora)
        .map(|item| {
            Ok((
                item.slot()
                    .ok_or("This setup has an unsupported component role.")?,
                requirement_identity(item).ok_or("This setup has an unpinned component.")?,
            ))
        })
        .collect()
}

fn same_stack(left: &[(ModelSlot, String)], right: &[(ModelSlot, String)]) -> bool {
    left.len() == right.len() && left.iter().all(|item| right.contains(item))
}

fn present_setup_files(
    inventory: &[LocalComponent],
    hashes: impl IntoIterator<Item = String>,
) -> std::collections::BTreeSet<String> {
    let present = inventory
        .iter()
        .map(|component| component.sha256.to_ascii_lowercase())
        .collect::<HashSet<_>>();
    hashes
        .into_iter()
        .filter_map(|hash| {
            present
                .contains(&hash.to_ascii_lowercase())
                .then(|| hash.to_ascii_lowercase())
        })
        .collect()
}

fn trusted_setup_loras(stack: &[(ModelSlot, String)]) -> Result<Vec<RecipeLora>, String> {
    let mut loras = Vec::new();
    for bundled in bundled_recipes()? {
        if same_stack(stack, &recipe_stack(&bundled.recipe)?) {
            for lora in recipe_loras(&bundled.recipe) {
                if !loras
                    .iter()
                    .any(|entry: &RecipeLora| entry.sha256 == lora.sha256)
                {
                    loras.push(lora);
                }
            }
        }
    }
    Ok(loras)
}

fn setup_profile(
    configuration: &CustomSetup,
    registry: &Registry,
    store: &ComponentStore,
) -> Result<(GenerationModel, Vec<(ModelSlot, String)>), String> {
    let catalog = DetectionCatalog::bundled()?;
    let profile = &configuration.profile;
    match profile.kind {
        SetupProfileKind::Recipe => {
            let bundled = bundled_recipes()?.into_iter().find(|item| {
                item.recipe.id == profile.id && item.recipe.revision == profile.revision
            }).ok_or("The original bundled setup revision is unavailable. Choose a current base setup.")?;
            let stack = recipe_stack(&bundled.recipe)?;
            let (model, _) = setup_readiness(&bundled.recipe, &catalog, registry, store)?;
            Ok((model, stack))
        }
        SetupProfileKind::Family => {
            let family = catalog.families.iter().find(|item| {
                item.id == profile.id && item.revision == profile.revision
            }).ok_or("The original family settings revision is unavailable. Choose a current base setup.")?;
            let options = family_generation_options(family).map_err(|error| error.to_string())?;
            let checkpoint = configuration
                .files
                .iter()
                .find(|file| file.slot == ModelSlot::Checkpoint);
            let hash = checkpoint
                .map(|file| file.sha256.clone())
                .unwrap_or_default();
            let mut inpainting_only = false;
            let layout_known = model_file(store, registry, &hash).is_some();
            if let Some(path) = model_file(store, registry, &hash) {
                // Use the registered format-bearing name, never a user-supplied filename.
                let record = registry
                    .list_local_imports()
                    .map_err(|error| error.to_string())?
                    .into_iter()
                    .find(|file| file.sha256.as_deref() == Some(&hash))
                    .ok_or("Import this checkpoint before adding it to a custom setup.")?;
                let outcome =
                    super::detect_model_file_named(&path, &record.display_name, &catalog)?;
                match catalog.usability(&outcome) {
                    FileUsability::Ready { architecture, .. }
                        if architecture == family.architecture => {}
                    _ => {
                        let recognized = dmstudio_resolver::inpainting_checkpoint_usability(
                            &outcome,
                            &catalog.families,
                        )
                        .filter(|item| item.architecture == family.architecture)
                        .ok_or("The checkpoint is not verified for this family and variant.")?;
                        inpainting_only = recognized.inpainting_only;
                    }
                }
            }
            Ok((
                GenerationModel {
                    id: String::new(),
                    kind: GenerationModelKind::Setup,
                    display_name: configuration.name.clone(),
                    architecture: family.architecture.as_str().to_owned(),
                    settings: SettingsSource {
                        kind: SettingsKind::Family,
                        id: family.id.clone(),
                        revision: family.revision,
                    },
                    settings_name: family.display_name.clone(),
                    model_sha256: None,
                    components: Vec::new(),
                    weight_bytes: None,
                    readiness: GenerationReadiness::NeedsFiles,
                    message: None,
                    options: Some(options),
                    image_to_image_support: ImageToImageSupport {
                        supported: false,
                        reason: Some(IMAGE_TO_IMAGE_UNVERIFIED_REASON.to_owned()),
                    },
                    inpainting_support: ImageToImageSupport {
                        supported: false,
                        reason: Some(INPAINTING_UNVERIFIED_REASON.to_owned()),
                    },
                    inpainting_only,
                    reference_image: false,
                    default_loras: Vec::new(),
                    sample_prompts: Vec::new(),
                    capabilities: Vec::new(),
                    pinned_identity: None,
                    layout_known,
                },
                vec![(ModelSlot::Checkpoint, hash)],
            ))
        }
    }
}

fn custom_setup_readiness_with_inventory(
    saved: &SavedSetup<CustomSetup>,
    registry: &Registry,
    store: &ComponentStore,
    inventory: &[LocalComponent],
) -> Result<(GenerationModel, Option<ReadyModel>), String> {
    let configuration = &saved.configuration;
    let (mut model, required) = setup_profile(configuration, registry, store)?;
    let mut options = model
        .options
        .clone()
        .ok_or("This base has no verified generation settings.")?;
    configuration.validate(&options)?;
    let present = present_setup_files(
        inventory,
        configuration
            .files
            .iter()
            .map(|file| file.sha256.clone())
            .chain(configuration.loras.iter().map(|lora| lora.sha256.clone())),
    );
    let mut problems = setup_stack_problems(&configuration.files, &required, &present);
    let trusted_loras = trusted_setup_loras(&required)?;
    for lora in &configuration.loras {
        if !trusted_loras.iter().any(|item| item.sha256 == lora.sha256) {
            problems.push(
                "A selected LoRA has no verified compatibility with this exact stack.".to_owned(),
            );
        } else if !present.contains(&lora.sha256.to_ascii_lowercase()) {
            problems.push("A selected LoRA is missing or has an unexpected size.".to_owned());
        }
    }
    options.defaults = configuration.defaults.clone();
    model.id = format!("custom:{}:{}", saved.id, saved.revision);
    model.kind = GenerationModelKind::Setup;
    model.display_name = configuration.name.clone();
    model.settings = SettingsSource {
        kind: SettingsKind::Setup,
        id: format!("custom:{}", saved.id),
        revision: saved.revision,
    };
    model.settings_name = configuration.name.clone();
    model.options = Some(options.clone());
    model.default_loras = configuration
        .loras
        .iter()
        .map(|lora| RecipeLora {
            sha256: lora.sha256.clone(),
            display_name: trusted_loras
                .iter()
                .find(|item| item.sha256 == lora.sha256)
                .map(|item| item.display_name.clone())
                .unwrap_or_else(|| "Unverified LoRA".to_owned()),
            weight: lora.weight,
        })
        .collect();
    model.sample_prompts = configuration
        .prompts
        .iter()
        .map(|prompt| RecipeSamplePrompt {
            prompt: prompt.prompt.clone(),
            negative_prompt: Some(prompt.negative_prompt.clone()),
        })
        .collect();
    model.weight_bytes = None;
    model.model_sha256 = None;
    model.components.clear();
    model.pinned_identity = custom_pinned_identity(configuration);
    if !problems.is_empty() {
        model.readiness = GenerationReadiness::NeedsFiles;
        model.message = Some(problems.join(" "));
        return Ok((model, None));
    }
    if model.reference_image && !current_inpainting_backend_supported() {
        model.readiness = GenerationReadiness::Unavailable;
        model.message = Some(REFERENCE_IMAGE_UNVERIFIED_REASON.to_owned());
        return Ok((model, None));
    }
    let base = configuration
        .files
        .iter()
        .find(|file| matches!(file.slot, ModelSlot::Checkpoint | ModelSlot::DiffusionModel))
        .ok_or("This setup needs checkpoint or diffusion weights.")?;
    let components = configuration
        .files
        .iter()
        .filter(|file| file.slot != ModelSlot::Checkpoint)
        .map(|file| {
            let slot = match file.slot {
                ModelSlot::DiffusionModel => ComponentSlot::DiffusionModel,
                ModelSlot::ClipL => ComponentSlot::ClipL,
                ModelSlot::T5Xxl => ComponentSlot::T5xxl,
                ModelSlot::Vae => ComponentSlot::Vae,
                ModelSlot::Llm => ComponentSlot::Llm,
                ModelSlot::LlmVision => ComponentSlot::LlmVision,
                ModelSlot::Tokenizer => ComponentSlot::Tokenizer,
                ModelSlot::Checkpoint => {
                    return Err("A checkpoint cannot be a companion component.")
                }
            };
            Ok(SpecComponent {
                slot,
                sha256: file.sha256.clone(),
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    model.readiness = GenerationReadiness::Ready;
    model.message = None;
    model.model_sha256 = Some(base.sha256.clone());
    model.components = components.clone();
    let ready = ReadyModel {
        display_name: model.display_name.clone(),
        architecture: model.architecture.clone(),
        settings: model.settings.clone(),
        options,
        model_sha256: base.sha256.clone(),
        components,
        inpainting_only: model.inpainting_only,
        reference_image: model.reference_image,
    };
    Ok((model, Some(ready)))
}

/// The model checksum and components a saved setup pins, before download.
fn custom_pinned_identity(configuration: &CustomSetup) -> Option<(String, Vec<SpecComponent>)> {
    let base = configuration
        .files
        .iter()
        .find(|file| matches!(file.slot, ModelSlot::Checkpoint | ModelSlot::DiffusionModel))?;
    let mut components = configuration
        .files
        .iter()
        .filter(|file| file.slot != ModelSlot::Checkpoint)
        .map(|file| {
            let slot = match file.slot {
                ModelSlot::DiffusionModel => ComponentSlot::DiffusionModel,
                ModelSlot::ClipL => ComponentSlot::ClipL,
                ModelSlot::T5Xxl => ComponentSlot::T5xxl,
                ModelSlot::Vae => ComponentSlot::Vae,
                ModelSlot::Llm => ComponentSlot::Llm,
                ModelSlot::LlmVision => ComponentSlot::LlmVision,
                ModelSlot::Tokenizer => ComponentSlot::Tokenizer,
                ModelSlot::Checkpoint => return None,
            };
            Some(SpecComponent {
                slot,
                sha256: file.sha256.clone(),
            })
        })
        .collect::<Option<Vec<_>>>()?;
    components.sort_by_key(|component| component.slot);
    Some((base.sha256.clone(), components))
}

pub(crate) fn generation_models(
    registry: &Registry,
    store: &ComponentStore,
) -> Result<Vec<(GenerationModel, Option<ReadyModel>)>, String> {
    let inventory = present_local_components(registry, store)?;
    let mut models = base_generation_models(registry, store, &inventory)?;
    for saved in registry
        .list_setups::<CustomSetup>()
        .map_err(|error| error.to_string())?
    {
        match custom_setup_readiness_with_inventory(&saved, registry, store, &inventory) {
            Ok(model) => models.push(model),
            Err(error) => {
                // Keep invalid configurations visible and editable instead of losing the library.
                let mut model = models
                    .first()
                    .map(|(model, _)| model.clone())
                    .ok_or("No bundled generation profiles are available.")?;
                model.id = format!("custom:{}:{}", saved.id, saved.revision);
                model.kind = GenerationModelKind::Setup;
                model.display_name = saved.configuration.name.clone();
                model.readiness = GenerationReadiness::Unavailable;
                model.message = Some(error);
                model.options = None;
                model.model_sha256 = None;
                model.components.clear();
                model.default_loras.clear();
                model.sample_prompts.clear();
                models.push((model, None));
            }
        }
    }
    Ok(models)
}

fn setup_editor(
    registry: &Registry,
    store: &ComponentStore,
) -> Result<SetupEditorResponse, String> {
    let inventory = present_local_components(registry, store)?;
    let mut templates = Vec::new();
    for (model, _) in base_generation_models(registry, store, &inventory)? {
        let Some(options) = &model.options else {
            continue;
        };
        let (profile, required, file_names) = if model.kind == GenerationModelKind::Setup {
            let bundled = super::bundled_recipe(&model.settings.id)?;
            let recipe = &bundled.recipe;
            let names = recipe
                .dependencies
                .iter()
                .filter_map(|requirement| {
                    Some((
                        requirement_identity(requirement)?,
                        match &requirement.source {
                            Some(SourceReference::HuggingFace { file, .. }) => file.clone(),
                            _ => return None,
                        },
                    ))
                })
                .collect::<HashMap<_, _>>();
            (
                SetupProfile {
                    kind: SetupProfileKind::Recipe,
                    id: recipe.id.clone(),
                    revision: recipe.revision,
                },
                recipe_stack(recipe)?,
                names,
            )
        } else {
            let Some(hash) = &model.model_sha256 else {
                continue;
            };
            (
                SetupProfile {
                    kind: SetupProfileKind::Family,
                    id: model.settings.id.clone(),
                    revision: model.settings.revision,
                },
                vec![(ModelSlot::Checkpoint, hash.clone())],
                HashMap::from([(hash.clone(), model.display_name.clone())]),
            )
        };
        let trusted_loras = trusted_setup_loras(&required)?;
        let present = present_setup_files(
            &inventory,
            required
                .iter()
                .map(|(_, hash)| hash.clone())
                .chain(trusted_loras.iter().map(|item| item.sha256.clone())),
        );
        templates.push(SetupTemplate {
            model_id: model.id.clone(),
            display_name: model.display_name.clone(),
            inpainting_only: model.inpainting_only,
            configuration: CustomSetup {
                name: format!("{} copy", model.display_name),
                subtitle: String::new(),
                description: String::new(),
                profile,
                files: required
                    .iter()
                    .map(|(slot, sha256)| SetupFile {
                        slot: *slot,
                        sha256: sha256.clone(),
                    })
                    .collect(),
                loras: model
                    .default_loras
                    .iter()
                    .map(|item| SetupLora {
                        sha256: item.sha256.clone(),
                        weight: item.weight,
                    })
                    .collect(),
                defaults: options.defaults.clone(),
                prompts: model
                    .sample_prompts
                    .iter()
                    .enumerate()
                    .map(|(index, item)| SetupPrompt {
                        name: format!("Example {}", index + 1),
                        prompt: item.prompt.clone(),
                        negative_prompt: item.negative_prompt.clone().unwrap_or_default(),
                    })
                    .collect(),
            },
            options: options.clone(),
            files: required
                .into_iter()
                .map(|(slot, sha256)| SetupFileChoice {
                    slot,
                    display_name: file_names
                        .get(&sha256)
                        .cloned()
                        .unwrap_or_else(|| sha256.clone()),
                    available: present.contains(&sha256),
                    sha256,
                })
                .collect(),
            loras: trusted_loras
                .into_iter()
                .filter(|item| present.contains(&item.sha256))
                .collect(),
        });
    }
    Ok(SetupEditorResponse {
        api_version: API_VERSION,
        setups: registry.list_setups().map_err(|error| error.to_string())?,
        templates,
    })
}

#[tauri::command]
pub async fn get_setup_editor(
    storage: State<'_, StorageState>,
) -> Result<SetupEditorResponse, String> {
    let registry = storage.registry.clone();
    let store = storage.component_store.clone();
    tauri::async_runtime::spawn_blocking(move || setup_editor(&registry, &store))
        .await
        .map_err(|error| format!("Cannot inspect setup files: {error}"))?
}

#[tauri::command]
pub fn save_custom_setup(
    configuration: CustomSetup,
    id: Option<String>,
    revision: Option<u64>,
    storage: State<'_, StorageState>,
) -> Result<SavedSetup<CustomSetup>, String> {
    let existing = match (&id, revision) {
        (Some(id), Some(revision)) => Some((id.as_str(), revision)),
        (None, None) => None,
        _ => return Err("An edit needs both the setup ID and revision.".to_owned()),
    };
    let (model, _) = setup_profile(&configuration, &storage.registry, &storage.component_store)?;
    configuration.validate(
        model
            .options
            .as_ref()
            .ok_or("No generation settings are available.")?,
    )?;
    storage
        .registry
        .save_setup(existing, configuration)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn delete_custom_setup(
    id: String,
    revision: u64,
    storage: State<'_, StorageState>,
) -> Result<(), String> {
    storage
        .registry
        .delete_setup(&id, revision)
        .map_err(|error| error.to_string())
}

/// Each ready model's id and name with the files the worker loads for it.
pub(crate) fn ready_model_files(
    registry: &Registry,
    store: &ComponentStore,
) -> Result<Vec<(String, String, JobFiles)>, String> {
    Ok(generation_models(registry, store)?
        .into_iter()
        .filter_map(|(model, ready)| {
            let ready = ready?;
            let (model_path, components) = if ready.components.is_empty() {
                (
                    Some(model_file(store, registry, &ready.model_sha256)?),
                    Vec::new(),
                )
            } else {
                let components = ready
                    .components
                    .iter()
                    .map(|component| {
                        model_file(store, registry, &component.sha256).map(|path| ModelComponent {
                            slot: component.slot,
                            path: path.to_string_lossy().into_owned(),
                        })
                    })
                    .collect::<Option<Vec<_>>>()?;
                (None, components)
            };
            Some((model.id, model.display_name, (model_path, components)))
        })
        .collect())
}

pub(crate) fn generation_loras(
    registry: &Registry,
    store: &ComponentStore,
) -> Result<Vec<GenerationLora>, String> {
    let mut seen = HashSet::new();
    let mut loras = Vec::new();
    for imported in registry
        .list_local_imports()
        .map_err(|error| error.to_string())?
    {
        let Some(detection) = stored_lora_detection(&imported) else {
            continue;
        };
        let Some(sha256) = imported.sha256.as_ref() else {
            continue;
        };
        if !seen.insert(sha256.to_ascii_lowercase()) {
            continue;
        }
        loras.push(GenerationLora {
            sha256: sha256.clone(),
            display_name: imported.display_name.clone(),
            family: detection.family.map(|family| family.as_str().to_owned()),
            size_bytes: imported.size_bytes,
            available: model_file(store, registry, sha256).is_some(),
        });
    }
    Ok(loras)
}

/// Combined size of a plan's files, or `None` when any size is unknown.
fn plan_weight_bytes(plan: &dmstudio_resolver::DependencyPlan) -> Option<u64> {
    plan.components.iter().try_fold(0u64, |total, component| {
        component
            .size_bytes
            .and_then(|size| total.checked_add(size))
    })
}

fn runtime_status(worker: &WorkerSupervisor) -> GenerationRuntime {
    if worker.is_configured() {
        GenerationRuntime {
            available: true,
            message: None,
            recovery: None,
        }
    } else {
        GenerationRuntime {
            available: false,
            message: Some("The image engine isn't installed on this device yet.".to_owned()),
            recovery: Some(
                "Build the local inference worker and native bridge (see the developer setup guide), then restart DM Studio."
                    .to_owned(),
            ),
        }
    }
}

#[tauri::command]
pub async fn get_generation_options(
    storage: State<'_, StorageState>,
    worker: State<'_, WorkerSupervisor>,
) -> Result<GenerationOptionsResponse, String> {
    let registry = storage.registry.clone();
    let store = storage.component_store.clone();
    let worker = worker.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let metal_on_macos = cfg!(target_os = "macos")
            && matches!(Backend::for_current_platform(), Ok(Backend::Metal));
        let inpainting_backend = current_inpainting_backend_supported();
        let runtime = runtime_status(&worker);
        let mut models = generation_models(&registry, &store)?
            .into_iter()
            .map(|(model, _)| model)
            .collect::<Vec<_>>();
        for model in &mut models {
            model.image_to_image_support = image_to_image_support(model, metal_on_macos);
            let supported = inpainting_backend
                && model.readiness == GenerationReadiness::Ready
                && model.model_sha256.as_deref().is_some_and(|sha256| {
                    inpainting_model_identity_supported(
                        &model.architecture,
                        sha256,
                        &model.components,
                    )
                });
            model.inpainting_support = ImageToImageSupport {
                supported,
                reason: (!supported).then(|| INPAINTING_UNVERIFIED_REASON.to_owned()),
            };
            model.capabilities = model_capabilities(model, metal_on_macos, inpainting_backend);
        }
        Ok(GenerationOptionsResponse {
            api_version: API_VERSION,
            runtime,
            models,
            loras: generation_loras(&registry, &store)?,
        })
    })
    .await
    .map_err(|error| format!("Cannot inspect generation setups: {error}"))?
}

fn sampler(category: AllowedCategory) -> Result<Sampler, String> {
    match category {
        AllowedCategory::Euler => Ok(Sampler::Euler),
        AllowedCategory::EulerA => Ok(Sampler::EulerA),
        AllowedCategory::Heun => Ok(Sampler::Heun),
        AllowedCategory::Dpmpp2m => Ok(Sampler::Dpmpp2m),
        _ => Err("This sampler isn't available for this model.".to_owned()),
    }
}

fn scheduler(category: AllowedCategory) -> Result<Scheduler, String> {
    match category {
        AllowedCategory::Normal => Ok(Scheduler::Discrete),
        AllowedCategory::Karras => Ok(Scheduler::Karras),
        AllowedCategory::Exponential => Ok(Scheduler::Exponential),
        AllowedCategory::SgmUniform => Ok(Scheduler::SgmUniform),
        AllowedCategory::Flux => Ok(Scheduler::Flux),
        _ => Err("This scheduler isn't available for this model.".to_owned()),
    }
}

fn random_seed() -> u64 {
    let mut hasher = RandomState::new().build_hasher();
    hasher.write_u128(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or_default(),
    );
    hasher.finish() & MAX_SEED
}

pub(crate) fn generation_spec(
    input: GenerationInput,
    ready: &ReadyModel,
    seed: u64,
) -> Result<GenerationSpec, String> {
    let prompt = input.prompt.trim();
    if prompt.is_empty() {
        return Err("Describe the image you want to create.".to_owned());
    }
    if prompt.chars().count() > MAX_PROMPT_CHARS
        || input.negative_prompt.chars().count() > MAX_PROMPT_CHARS
    {
        return Err(format!(
            "Prompts can be at most {MAX_PROMPT_CHARS} characters."
        ));
    }
    if seed > MAX_SEED {
        return Err(format!("Seed must be from 0 to {MAX_SEED}."));
    }
    if ready.reference_image || input.reference_image.is_some() {
        let image = input
            .reference_image
            .as_ref()
            .ok_or_else(|| "Choose a reference image for this edit setup.".to_owned())?;
        if image.source_sha256.len() != 64
            || !image
                .source_sha256
                .bytes()
                .all(|byte| byte.is_ascii_hexdigit())
        {
            return Err("The reference image identity is invalid. Select it again.".to_owned());
        }
        if !ready.reference_image
            || ready.architecture != "qwen-image-2-1"
            || !ready
                .components
                .iter()
                .any(|component| component.slot == ComponentSlot::LlmVision)
            || !current_inpainting_backend_supported()
        {
            return Err(REFERENCE_IMAGE_UNVERIFIED_REASON.to_owned());
        }
        if input.image_to_image.is_some()
            || input.inpainting.is_some()
            || input.loras.as_ref().is_some_and(|loras| !loras.is_empty())
        {
            return Err("Reference editing cannot be combined with image-to-image, inpainting, or LoRA adapters.".to_owned());
        }
    }
    if let Some(mask) = &input.inpainting {
        if input.image_to_image.is_none() {
            return Err("Choose a source image before painting a mask.".to_owned());
        }
        if mask.mask_sha256.len() != 64
            || !mask
                .mask_sha256
                .bytes()
                .all(|byte| byte.is_ascii_hexdigit())
            || mask.feather > MAX_INPAINT_FEATHER
        {
            return Err("The mask identity or feather setting is invalid.".to_owned());
        }
        match (mask.area, mask.region) {
            (InpaintArea::WholeImage, None) => {}
            (InpaintArea::AroundMask, Some(region)) if region.is_within_source() => {}
            _ => return Err("The inpainting area is invalid. Save the mask again.".to_owned()),
        }
        if !current_inpainting_backend_supported()
            || !inpainting_model_identity_supported(
                &ready.architecture,
                &ready.model_sha256,
                &ready.components,
            )
        {
            return Err(INPAINTING_UNVERIFIED_REASON.to_owned());
        }
    } else if ready.inpainting_only {
        return Err("This checkpoint can only generate with a painted mask.".to_owned());
    }
    if let Some(image) = &input.image_to_image {
        validate_image_to_image_spec(image)?;
        if !cfg!(target_os = "macos")
            || !matches!(Backend::for_current_platform(), Ok(Backend::Metal))
            || !image_to_image_platform_supported(&ready.architecture, std::env::consts::ARCH)
            || !image_to_image_stack_supported(
                &ready.architecture,
                Some((&ready.model_sha256, &ready.components)),
            )
        {
            return Err(IMAGE_TO_IMAGE_UNVERIFIED_REASON.to_owned());
        }
    }
    validate_generation_settings(&ready.options, &input.settings)
        .map_err(|error| error.to_string())?;
    let settings = input.settings;
    Ok(GenerationSpec {
        settings: ready.settings.clone(),
        model_display_name: ready.display_name.clone(),
        architecture: ready.architecture.clone(),
        model_sha256: ready.model_sha256.clone(),
        components: ready.components.clone(),
        loras: None,
        image_to_image: input.image_to_image,
        reference_image: input.reference_image,
        inpainting: input.inpainting,
        prompt: prompt.to_owned(),
        negative_prompt: input.negative_prompt.trim().to_owned(),
        width: settings.width,
        height: settings.height,
        steps: settings.steps,
        cfg_scale: settings.cfg_scale as f32,
        sampler: sampler(settings.sampler)?,
        scheduler: scheduler(settings.scheduler)?,
        flow_shift: settings.flow_shift.map(|value| value as f32),
        sigmas: settings
            .sigmas
            .map(|values| values.into_iter().map(|value| value as f32).collect()),
        seed: seed as i64,
    })
}

fn resolve_lora_selections(
    input: &GenerationInput,
    ready: &ReadyModel,
    inventory: &[GenerationLora],
) -> Result<Option<Vec<SpecLora>>, String> {
    let Some(selections) = &input.loras else {
        return Ok(None);
    };
    if !selections.is_empty()
        && matches!(
            ready.architecture.as_str(),
            "krea-2" | "qwen-image" | "qwen-image-2-1"
        )
    {
        return Err("LoRA adapters are not yet supported for this model family.".to_owned());
    }
    if selections.len() > MAX_LORAS {
        return Err("Select at most eight LoRA adapters.".to_owned());
    }
    let mut seen = HashSet::new();
    let mut result = Vec::with_capacity(selections.len());
    for selection in selections {
        if selection.sha256.len() != 64
            || !selection
                .sha256
                .bytes()
                .all(|byte| byte.is_ascii_hexdigit())
            || !seen.insert(selection.sha256.to_ascii_lowercase())
        {
            return Err("Each LoRA requires a unique, valid checksum.".to_owned());
        }
        if !selection.weight.is_finite() || !(-2.0..=2.0).contains(&selection.weight) {
            return Err("LoRA weights must be finite values from -2 to 2.".to_owned());
        }
        let adapter = inventory
            .iter()
            .find(|adapter| adapter.sha256.eq_ignore_ascii_case(&selection.sha256))
            .filter(|adapter| adapter.available)
            .ok_or_else(|| {
                format!(
                    "LoRA {} is missing or changed. Import it again or remove it from this request.",
                    &selection.sha256[..12]
                )
            })?;
        match adapter.family.as_deref() {
            Some(family) if family != ready.architecture => {
                return Err(format!(
                    "{} appears to use a different model family and cannot be selected.",
                    adapter.display_name
                ));
            }
            _ => {}
        }
        result.push(SpecLora {
            display_name: adapter.display_name.clone(),
            sha256: adapter.sha256.clone(),
            weight: selection.weight,
        });
    }
    Ok(Some(result))
}

fn validate_lora_rerun(
    input: &GenerationInput,
    ready: &ReadyModel,
    recorded: Option<&[LoraSelection]>,
) -> Result<(), String> {
    let Some(rerun) = &input.lora_rerun else {
        return Ok(());
    };
    let recorded = recorded.ok_or_else(|| {
        "The original LoRA selection is no longer available. Open the source again.".to_owned()
    })?;
    if recorded != rerun.recorded_loras {
        return Err(
            "The original LoRA selection changed. Open the source again before generating."
                .to_owned(),
        );
    }
    let selections = input.loras.as_ref().ok_or_else(|| {
        "The recorded LoRA selection must be reviewed before generating.".to_owned()
    })?;
    if selections != recorded {
        let expected = LoraConfirmation {
            model_sha256: ready.model_sha256.clone(),
            components: ready.components.clone(),
            loras: selections.clone(),
        };
        if rerun.confirmation.as_ref() != Some(&expected) {
            return Err(
                "Confirm changes to recorded LoRAs for the current model and selection.".to_owned(),
            );
        }
    }
    Ok(())
}

pub(super) fn rerun_recorded_loras(
    rerun: &LoraRerun,
    outputs_dir: &Path,
    queue: &GenerationQueue,
) -> Result<Vec<LoraSelection>, String> {
    let from_info = |loras: Vec<LoraInfo>| {
        loras
            .into_iter()
            .map(|lora| LoraSelection {
                sha256: lora.sha256,
                weight: lora.weight,
            })
            .collect()
    };
    match &rerun.source {
        LoraRerunSource::Gallery { id, sha256 } => {
            let path = gallery::output_path(outputs_dir, id).map_err(|error| error.to_string())?;
            let current = file_sha256(&path).map_err(|error| error.to_string())?;
            if !current.eq_ignore_ascii_case(sha256) {
                return Err("The source image changed. Open it again before generating.".to_owned());
            }
            let (_, state) =
                gallery::read_png_metadata(&path).map_err(|error| error.to_string())?;
            let gallery::MetadataState::Recorded { metadata } = state else {
                return Err("The source image's recorded settings are unavailable.".to_owned());
            };
            if file_sha256(&path).map_err(|error| error.to_string())? != current {
                return Err("The source image changed. Open it again before generating.".to_owned());
            }
            metadata
                .loras
                .map(from_info)
                .ok_or_else(|| "The source image no longer records LoRA selections.".to_owned())
        }
        LoraRerunSource::History { id } => {
            let job = queue
                .get(id)
                .ok_or_else(|| "The source job is no longer in this session.".to_owned())?;
            job.spec
                .loras
                .map(|loras| {
                    loras
                        .into_iter()
                        .map(|lora| LoraSelection {
                            sha256: lora.sha256,
                            weight: lora.weight,
                        })
                        .collect()
                })
                .ok_or_else(|| "The source job does not record LoRA selections.".to_owned())
        }
    }
}

#[tauri::command]
pub async fn enqueue_generation(
    input: GenerationInput,
    app: AppHandle,
) -> Result<GenerationJobResponse, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let storage = app.state::<StorageState>();
        let generation = app.state::<GenerationState>();
        let worker = app.state::<WorkerSupervisor>();
        if let Some(image) = &input.image_to_image {
            validate_retained_source_image(&generation.paths, &image.source_sha256)?;
        }
        let recorded = input
            .lora_rerun
            .as_ref()
            .map(|rerun| {
                rerun_recorded_loras(rerun, &generation.paths.outputs_dir, &generation.queue)
            })
            .transpose()?;
        Ok(GenerationJobResponse {
            api_version: API_VERSION,
            job: enqueue_masked_job(
                input,
                &generation.paths,
                &storage.registry,
                &storage.component_store,
                &worker,
                &generation.queue,
                recorded.as_deref(),
            )?,
        })
    })
    .await
    .map_err(|error| format!("Cannot prepare this generation: {error}"))?
}

/// Checks a request's retained mask, then queues it; around-mask requests get
/// their context area from the mask's painted pixels.
pub(crate) fn enqueue_masked_job(
    input: GenerationInput,
    paths: &GenerationPaths,
    registry: &Registry,
    store: &ComponentStore,
    worker: &WorkerSupervisor,
    queue: &GenerationQueue,
    recorded: Option<&[LoraSelection]>,
) -> Result<GenerationJob, String> {
    if let Some(image) = &input.reference_image {
        validate_retained_source_image(paths, &image.source_sha256)?;
    }
    let geometry = match &input.inpainting {
        Some(mask) => {
            let source = input
                .image_to_image
                .as_ref()
                .ok_or_else(|| "Choose a source image before painting a mask.".to_owned())?;
            Some(validate_retained_mask(
                paths,
                &mask.mask_sha256,
                &source.source_sha256,
            )?)
        }
        None => None,
    };
    enqueue_job_with_recorded_loras(input, registry, store, worker, queue, recorded, geometry)
}

/// Validates a Create request against the model's current readiness and settings
/// and queues it.
#[cfg(test)]
pub(crate) fn enqueue_job(
    input: GenerationInput,
    registry: &Registry,
    store: &ComponentStore,
    worker: &WorkerSupervisor,
    queue: &GenerationQueue,
) -> Result<GenerationJob, String> {
    enqueue_job_with_recorded_loras(input, registry, store, worker, queue, None, None)
}

fn enqueue_job_with_recorded_loras(
    mut input: GenerationInput,
    registry: &Registry,
    store: &ComponentStore,
    worker: &WorkerSupervisor,
    queue: &GenerationQueue,
    recorded: Option<&[LoraSelection]>,
    geometry: Option<MaskGeometry>,
) -> Result<GenerationJob, String> {
    let runtime = runtime_status(worker);
    if !runtime.available {
        return Err(format!(
            "{} {}",
            runtime.message.unwrap_or_default(),
            runtime.recovery.unwrap_or_default()
        ));
    }
    let (model, ready) = generation_models(registry, store)?
        .into_iter()
        .find(|(model, _)| model.id == input.model_id)
        .ok_or_else(|| {
            "This model is no longer available. Refresh Create and choose a model.".to_owned()
        })?;
    let ready = ready.ok_or_else(|| {
        model
            .message
            .clone()
            .unwrap_or_else(|| "This model isn't ready to generate.".to_owned())
    })?;
    if input.model_id.starts_with("custom:") {
        let stack = if ready.components.is_empty() {
            vec![(ModelSlot::Checkpoint, ready.model_sha256.clone())]
        } else {
            ready
                .components
                .iter()
                .map(|component| {
                    Ok((
                        match component.slot {
                            ComponentSlot::DiffusionModel => ModelSlot::DiffusionModel,
                            ComponentSlot::ClipL => ModelSlot::ClipL,
                            ComponentSlot::T5xxl => ModelSlot::T5Xxl,
                            ComponentSlot::Vae => ModelSlot::Vae,
                            ComponentSlot::Llm => ModelSlot::Llm,
                            ComponentSlot::LlmVision => ModelSlot::LlmVision,
                            ComponentSlot::Tokenizer => ModelSlot::Tokenizer,
                        },
                        component.sha256.clone(),
                    ))
                })
                .collect::<Result<Vec<_>, String>>()?
        };
        let trusted = trusted_setup_loras(&stack)?;
        let selections = input.loras.get_or_insert_with(|| {
            model
                .default_loras
                .iter()
                .map(|item| LoraSelection {
                    sha256: item.sha256.clone(),
                    weight: item.weight,
                })
                .collect()
        });
        if selections
            .iter()
            .any(|selection| !trusted.iter().any(|item| item.sha256 == selection.sha256))
        {
            return Err("This LoRA is not verified for the custom setup's exact file stack. Edit the setup or choose a verified adapter.".to_owned());
        }
    }
    let seed = input.seed.unwrap_or_else(random_seed);
    apply_around_mask_region(&mut input, &ready, geometry)?;
    validate_lora_rerun(&input, &ready, recorded)?;
    let loras = resolve_lora_selections(&input, &ready, &generation_loras(registry, store)?)?;
    let mut spec = generation_spec(input, &ready, seed)?;
    spec.loras = if spec.reference_image.is_some() {
        None
    } else {
        loras
    };
    Ok(queue.enqueue(spec))
}

#[tauri::command]
pub fn list_generation_jobs(generation: State<'_, GenerationState>) -> GenerationJobsResponse {
    GenerationJobsResponse {
        api_version: API_VERSION,
        jobs: generation.queue.list(),
    }
}

#[tauri::command]
pub fn cancel_generation(
    id: String,
    generation: State<'_, GenerationState>,
) -> Result<GenerationJobResponse, String> {
    generation
        .queue
        .cancel(&id)
        .map(|job| GenerationJobResponse {
            api_version: API_VERSION,
            job,
        })
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn retry_generation(
    id: String,
    generation: State<'_, GenerationState>,
) -> Result<GenerationJobResponse, String> {
    generation
        .queue
        .retry(&id)
        .map(|job| GenerationJobResponse {
            api_version: API_VERSION,
            job,
        })
        .map_err(|error| error.to_string())
}

/// Returns PNG bytes for a known job's saved output or latest preview.
#[tauri::command]
pub fn get_generation_image(
    id: String,
    kind: GenerationImageKind,
    generation: State<'_, GenerationState>,
) -> Result<tauri::ipc::Response, String> {
    let job = generation
        .queue
        .get(&id)
        .ok_or_else(|| format!("generation job {id} was not found"))?;
    let bytes = match kind {
        GenerationImageKind::Output => {
            let path = job
                .output_path
                .ok_or_else(|| "This job has no saved image.".to_owned())?;
            fs::read(path).map_err(|error| format!("Cannot read the saved image: {error}"))?
        }
        GenerationImageKind::Preview => {
            let ppm = fs::read(generation.paths.preview(&job.id))
                .map_err(|_| "No preview is available for this job.".to_owned())?;
            let image = parse_ppm(&ppm)?;
            let mut bytes = Vec::new();
            if image.has_alpha {
                gallery::write_png_rgba(&mut bytes, image.width, image.height, &image.pixels, None)
            } else {
                gallery::write_png(&mut bytes, image.width, image.height, &image.pixels, None)
            }
            .map_err(|error| error.to_string())?;
            bytes
        }
    };
    Ok(tauri::ipc::Response::new(bytes))
}

#[derive(Debug, PartialEq, Eq)]
struct RgbImage {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
    has_alpha: bool,
}

/// Parses the worker's RGB PPM or RGBA PAM output.
fn parse_ppm(bytes: &[u8]) -> Result<RgbImage, String> {
    let invalid = || "The image engine wrote an invalid image.".to_owned();
    if bytes.starts_with(b"P7\n") {
        let terminator = b"\nENDHDR\n";
        let end = bytes
            .windows(terminator.len())
            .take(512)
            .position(|window| window == terminator)
            .ok_or_else(invalid)?;
        let header = std::str::from_utf8(&bytes[..end]).map_err(|_| invalid())?;
        let mut lines = header.lines();
        if lines.next() != Some("P7") {
            return Err(invalid());
        }
        let width: u32 = lines
            .next()
            .and_then(|line| line.strip_prefix("WIDTH "))
            .and_then(|value| value.parse().ok())
            .ok_or_else(invalid)?;
        let height: u32 = lines
            .next()
            .and_then(|line| line.strip_prefix("HEIGHT "))
            .and_then(|value| value.parse().ok())
            .ok_or_else(invalid)?;
        if lines.next() != Some("DEPTH 4")
            || lines.next() != Some("MAXVAL 255")
            || lines.next() != Some("TUPLTYPE RGB_ALPHA")
            || lines.next().is_some()
        {
            return Err(invalid());
        }
        let expected = (width as usize)
            .checked_mul(height as usize)
            .and_then(|pixels| pixels.checked_mul(4))
            .ok_or_else(invalid)?;
        let pixels = &bytes[end + terminator.len()..];
        if width == 0 || height == 0 || pixels.len() != expected {
            return Err(invalid());
        }
        return Ok(RgbImage {
            width,
            height,
            pixels: pixels.to_vec(),
            has_alpha: true,
        });
    }
    let mut fields = Vec::new();
    let mut position = 0;
    while fields.len() < 4 {
        while bytes.get(position).is_some_and(u8::is_ascii_whitespace) {
            position += 1;
        }
        let start = position;
        while bytes
            .get(position)
            .is_some_and(|byte| !byte.is_ascii_whitespace())
        {
            position += 1;
        }
        if start == position {
            return Err(invalid());
        }
        fields.push(std::str::from_utf8(&bytes[start..position]).map_err(|_| invalid())?);
    }
    if fields[0] != "P6"
        || fields[3] != "255"
        || !bytes.get(position).is_some_and(u8::is_ascii_whitespace)
    {
        return Err(invalid());
    }
    let width: u32 = fields[1].parse().map_err(|_| invalid())?;
    let height: u32 = fields[2].parse().map_err(|_| invalid())?;
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|pixels| pixels.checked_mul(3))
        .ok_or_else(invalid)?;
    let pixels = &bytes[position + 1..];
    if width == 0 || height == 0 || pixels.len() != expected {
        return Err(invalid());
    }
    Ok(RgbImage {
        width,
        height,
        pixels: pixels.to_vec(),
        has_alpha: false,
    })
}

/// Converts a worker image to a PNG with embedded metadata, publishing it atomically.
fn ppm_file_to_png(
    source: &Path,
    destination: &Path,
    metadata: Option<&GenerationMetadata>,
) -> Result<(), String> {
    let image = parse_ppm(&fs::read(source).map_err(|error| error.to_string())?)?;
    if image.has_alpha {
        gallery::save_png_rgba(
            destination,
            image.width,
            image.height,
            &image.pixels,
            metadata,
        )
    } else {
        gallery::save_png(
            destination,
            image.width,
            image.height,
            &image.pixels,
            metadata,
        )
    }
}

/// Ready models built from bundled data, for tests in sibling modules.
#[cfg(test)]
pub(crate) mod tests_support {
    use super::*;
    #[cfg(target_os = "macos")]
    pub(crate) fn read_preview(
        paths: &GenerationPaths,
        job_id: &str,
    ) -> dmstudio_resolver::RgbImage {
        let image = parse_ppm(&fs::read(paths.preview(job_id)).expect("read emitted preview"))
            .expect("decode emitted preview");
        dmstudio_resolver::RgbImage {
            width: image.width,
            height: image.height,
            pixels: image.pixels,
        }
    }

    fn ready_model(
        id: String,
        kind: GenerationModelKind,
        settings: SettingsSource,
        settings_name: String,
        options: GenerationOptions,
        sha256: &str,
    ) -> (GenerationModel, Option<ReadyModel>) {
        (
            GenerationModel {
                id,
                kind,
                display_name: settings_name.clone(),
                architecture: "stable-diffusion-1.5".to_owned(),
                settings: settings.clone(),
                settings_name: settings_name.clone(),
                model_sha256: Some(sha256.to_owned()),
                components: Vec::new(),
                weight_bytes: None,
                readiness: GenerationReadiness::Ready,
                message: None,
                options: Some(options.clone()),
                image_to_image_support: ImageToImageSupport {
                    supported: false,
                    reason: Some(IMAGE_TO_IMAGE_UNVERIFIED_REASON.to_owned()),
                },
                inpainting_support: ImageToImageSupport {
                    supported: false,
                    reason: Some(INPAINTING_UNVERIFIED_REASON.to_owned()),
                },
                inpainting_only: false,
                reference_image: false,
                default_loras: Vec::new(),
                sample_prompts: Vec::new(),
                capabilities: Vec::new(),
                pinned_identity: None,
                layout_known: true,
            },
            Some(ReadyModel {
                display_name: settings_name,
                architecture: "stable-diffusion-1.5".to_owned(),
                settings,
                options,
                model_sha256: sha256.to_owned(),
                components: Vec::new(),
                inpainting_only: false,
                reference_image: false,
            }),
        )
    }

    /// The bundled SD 1.5 setup, ready with a file of the given checksum.
    pub(crate) fn ready_setup_models(sha256: &str) -> Vec<(GenerationModel, Option<ReadyModel>)> {
        let recipe = bundled_recipes().unwrap().remove(0).recipe;
        let catalog = DetectionCatalog::bundled().unwrap();
        let options = generation_options(&recipe, &catalog.families[0].presets).unwrap();
        vec![ready_model(
            setup_id(&recipe.id),
            GenerationModelKind::Setup,
            SettingsSource {
                kind: SettingsKind::Setup,
                id: recipe.id.clone(),
                revision: recipe.revision,
            },
            recipe.display_name.clone(),
            options,
            sha256,
        )]
    }

    /// A recognized file with the given checksum using the SD 1.5 family card.
    pub(crate) fn ready_family_file_models(
        sha256: &str,
    ) -> Vec<(GenerationModel, Option<ReadyModel>)> {
        let catalog = DetectionCatalog::bundled().unwrap();
        let family = catalog
            .families
            .iter()
            .find(|family| family.id == "stable-diffusion-1-5")
            .unwrap();
        vec![ready_model(
            file_id(sha256),
            GenerationModelKind::File,
            SettingsSource {
                kind: SettingsKind::Family,
                id: family.id.clone(),
                revision: family.revision,
            },
            family.display_name.clone(),
            family_generation_options(family).unwrap(),
            sha256,
        )]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ppm(width: u32, height: u32, pixels: &[u8]) -> Vec<u8> {
        let mut bytes = format!("P6\n{width} {height}\n255\n").into_bytes();
        bytes.extend_from_slice(pixels);
        bytes
    }

    fn source_test_paths(name: &str) -> (PathBuf, GenerationPaths) {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../../tmp/dms063-source-format-tests")
            .join(format!(
                "{name}-{}-{}",
                std::process::id(),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
        let paths = GenerationPaths::create(&root.join("data"), &root.join("cache")).unwrap();
        (root, paths)
    }

    fn source_bmp(
        width: u32,
        height: u32,
        pixels: &[u8],
        color: image::ExtendedColorType,
    ) -> Vec<u8> {
        let mut bytes = Vec::new();
        image::codecs::bmp::BmpEncoder::new(&mut bytes)
            .encode(pixels, width, height, color)
            .unwrap();
        bytes
    }

    fn source_jpeg(width: u32, height: u32, pixels: &[u8]) -> Vec<u8> {
        let mut bytes = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 100)
            .encode(pixels, width, height, image::ExtendedColorType::Rgb8)
            .unwrap();
        bytes
    }

    fn jpeg_with_orientation(jpeg: &[u8], orientation: u8) -> Vec<u8> {
        let mut bytes = vec![
            0xff,
            0xd8,
            0xff,
            0xe1,
            0x00,
            0x22,
            b'E',
            b'x',
            b'i',
            b'f',
            0,
            0,
            b'I',
            b'I',
            0x2a,
            0,
            8,
            0,
            0,
            0,
            1,
            0,
            0x12,
            0x01,
            3,
            0,
            1,
            0,
            0,
            0,
            orientation,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
        ];
        bytes.extend_from_slice(&jpeg[2..]);
        bytes
    }

    fn jpeg_with_icc(jpeg: &[u8]) -> Vec<u8> {
        let profile = b"ICC_PROFILE\0\x01\x01example profile";
        let mut bytes = vec![0xff, 0xd8, 0xff, 0xe2];
        bytes.extend_from_slice(&((profile.len() + 2) as u16).to_be_bytes());
        bytes.extend_from_slice(profile);
        bytes.extend_from_slice(&jpeg[2..]);
        bytes
    }

    fn decoded_retained_png(paths: &GenerationPaths, sha256: &str) -> (u32, u32, Vec<u8>) {
        let bytes = read_retained_source_image(paths, sha256).unwrap();
        let mut reader = png::Decoder::new(Cursor::new(bytes)).read_info().unwrap();
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        let frame = reader.next_frame(&mut pixels).unwrap();
        assert_eq!(frame.color_type, png::ColorType::Rgb);
        pixels.truncate(frame.buffer_size());
        (frame.width, frame.height, pixels)
    }

    #[test]
    fn parses_worker_ppm_and_rejects_malformed_images() {
        let image = parse_ppm(&ppm(2, 1, &[1, 2, 3, 4, 5, 6])).unwrap();
        assert_eq!((image.width, image.height), (2, 1));
        assert_eq!(image.pixels, [1, 2, 3, 4, 5, 6]);
        for invalid in [
            ppm(2, 1, &[1, 2, 3]),
            ppm(0, 1, &[]),
            b"P5\n1 1\n255\n\x00".to_vec(),
            b"P6\n1 1\n65535\n\x00\x00\x00\x00\x00\x00".to_vec(),
            b"P6\n1".to_vec(),
            b"P6\n99999999999 1\n255\n".to_vec(),
        ] {
            assert!(parse_ppm(&invalid).is_err());
        }
    }

    #[test]
    fn records_extended_component_roles_and_identities() {
        let components = [
            (ComponentSlot::Llm, "encoder"),
            (ComponentSlot::LlmVision, "vision"),
            (ComponentSlot::Tokenizer, "tokenizer"),
        ]
        .map(|(slot, sha256)| SpecComponent {
            slot,
            sha256: sha256.to_owned(),
        });
        let metadata = metadata_components("", &components);
        assert_eq!(
            metadata
                .iter()
                .map(|component| (component.role.as_str(), component.sha256.as_str()))
                .collect::<Vec<_>>(),
            [
                ("text-encoder-llm", "encoder"),
                ("vision-encoder-llm", "vision"),
                ("tokenizer", "tokenizer"),
            ]
        );
    }

    #[test]
    fn setup_requirements_map_extended_roles_to_worker_slots() {
        for (role, expected) in [
            (
                dmstudio_resolver::DependencyRole::TextEncoderLlm,
                ComponentSlot::Llm,
            ),
            (
                dmstudio_resolver::DependencyRole::VisionEncoderLlm,
                ComponentSlot::LlmVision,
            ),
            (
                dmstudio_resolver::DependencyRole::Tokenizer,
                ComponentSlot::Tokenizer,
            ),
        ] {
            let requirement = dmstudio_resolver::ComponentRequirement {
                id: "component".to_owned(),
                role,
                text_encoder: None,
                source: None,
                size_bytes: None,
                default_weight: None,
            };
            assert_eq!(component_slot(&requirement), Some(expected));
        }
    }

    #[test]
    fn saves_worker_alpha_output_without_dropping_transparency() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../../tmp/dms085-alpha-tests")
            .join(format!("png-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let source = root.join("job.ppm");
        let destination = root.join("job.png");
        let pixels = [255, 0, 0, 0, 0, 0, 255, 128];
        let mut bytes =
            b"P7\nWIDTH 2\nHEIGHT 1\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n".to_vec();
        bytes.extend_from_slice(&pixels);
        fs::write(&source, &bytes).unwrap();
        ppm_file_to_png(&source, &destination, None).unwrap();

        let mut reader = png::Decoder::new(std::io::BufReader::new(
            fs::File::open(&destination).unwrap(),
        ))
        .read_info()
        .unwrap();
        let mut decoded = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut decoded).unwrap();
        assert_eq!(info.color_type, png::ColorType::Rgba);
        assert_eq!(&decoded[..info.buffer_size()], &pixels);

        bytes.pop();
        fs::write(&source, &bytes).unwrap();
        assert!(ppm_file_to_png(&source, &root.join("invalid.png"), None).is_err());
        for invalid in [
            b"P7\nWIDTH 0\nHEIGHT 1\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n".as_slice(),
            b"P7\nWIDTH 1\nHEIGHT 1\nDEPTH 3\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n\x00\x00\x00",
            b"P7\nWIDTH 1\nHEIGHT 1\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB\nENDHDR\n\x00\x00\x00\x00",
            b"P7\nWIDTH 1\nHEIGHT 1\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n\x00\x00\x00\x00\x00",
        ] {
            assert!(parse_ppm(invalid).is_err());
        }
    }

    #[test]
    fn converts_worker_output_to_a_decodable_png_and_removes_partials() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../../tmp/dms026-desktop-tests")
            .join(format!("png-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let source = root.join("job.ppm");
        let destination = root.join("job.png");
        let pixels: Vec<u8> = (0..4 * 3 * 3).map(|value| value as u8).collect();
        fs::write(&source, ppm(4, 3, &pixels)).unwrap();
        ppm_file_to_png(&source, &destination, None).unwrap();

        let decoder = png::Decoder::new(std::io::BufReader::new(
            fs::File::open(&destination).unwrap(),
        ));
        let mut reader = decoder.read_info().unwrap();
        let mut decoded = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut decoded).unwrap();
        assert_eq!((info.width, info.height), (4, 3));
        assert_eq!(&decoded[..info.buffer_size()], pixels.as_slice());
        assert!(!destination.with_extension("png.partial").exists());

        fs::write(&source, b"not an image").unwrap();
        assert!(ppm_file_to_png(&source, &root.join("bad.png"), None).is_err());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    #[cfg(target_os = "macos")]
    #[ignore = "requires a DMS-062 worker output, model, and native bridge"]
    fn profiles_metadata_bearing_png_save() {
        let source = PathBuf::from(std::env::var_os("DMS062_PPM").expect("set DMS062_PPM"))
            .canonicalize()
            .expect("resolve the worker PPM");
        let tmp = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../../tmp")
            .canonicalize()
            .expect("resolve repository-local tmp");
        assert!(
            source.starts_with(&tmp),
            "DMS062_PPM must be under repository-local tmp"
        );
        let model = PathBuf::from(std::env::var_os("DMS_SD_MODEL").expect("set DMS_SD_MODEL"));
        let bridge = PathBuf::from(std::env::var_os("DMS_SD_BRIDGE").expect("set DMS_SD_BRIDGE"));
        let mut ready = ready_sd15();
        ready.model_sha256 = file_sha256(&model).expect("hash model");
        let mut request = input("a red paper kite in a blue sky");
        request.negative_prompt = "blurry, low quality".to_owned();
        request.settings.steps = 30;
        request.settings.cfg_scale = 8.0;
        request.settings.sampler = AllowedCategory::Dpmpp2m;
        request.settings.scheduler = AllowedCategory::Karras;
        let job = completed_job(generation_spec(request, &ready, 111_237_196).unwrap());
        let runtime = RuntimeIdentity::new(Backend::Metal, Some(bridge)).info();
        let metadata = output_metadata(&job, runtime, SystemTime::now());
        let image =
            parse_ppm(&fs::read(&source).expect("read worker PPM")).expect("valid worker PPM");
        assert_eq!((image.width, image.height), (512, 512));

        let run_id = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let output_dir = source
            .parent()
            .expect("worker output has a parent")
            .join(format!("png-save-{run_id}-{}", std::process::id()));
        fs::create_dir(&output_dir).expect("create a fresh PNG evidence directory");
        let mut save_ms = Vec::new();
        for index in 0..5 {
            let destination = output_dir.join(format!("save-{index}.png"));
            let started = std::time::Instant::now();
            ppm_file_to_png(&source, &destination, Some(&metadata))
                .expect("save PNG with metadata");
            let elapsed_ms = started.elapsed().as_secs_f64() * 1_000.0;
            assert_eq!(
                gallery::read_png_metadata(&destination).unwrap().1,
                gallery::MetadataState::Recorded {
                    metadata: Box::new(metadata.clone())
                }
            );
            println!("DMS062 save={index} png_save_ms={elapsed_ms:.3}");
            save_ms.push(elapsed_ms);
        }
        let summary = serde_json::json!({
            "schema": "dmstudio.dms062.png-save-profile.v1",
            "boundary": "read PPM, parse RGB, encode metadata-bearing PNG, and atomically publish",
            "source": source.file_name().expect("source filename").to_string_lossy(),
            "model_sha256": ready.model_sha256,
            "png_save_ms": save_ms,
        });
        fs::write(
            output_dir.join("png-save-profile.json"),
            serde_json::to_string_pretty(&summary).expect("serialize PNG measurements"),
        )
        .expect("write PNG measurements");
        println!("DMS062 png_evidence={}", output_dir.display());
    }

    #[test]
    fn maps_recipe_categories_to_runtime_sampling_names() {
        assert_eq!(sampler(AllowedCategory::EulerA), Ok(Sampler::EulerA));
        assert_eq!(sampler(AllowedCategory::Dpmpp2m), Ok(Sampler::Dpmpp2m));
        assert!(sampler(AllowedCategory::Karras).is_err());
        assert_eq!(scheduler(AllowedCategory::Normal), Ok(Scheduler::Discrete));
        assert_eq!(
            scheduler(AllowedCategory::SgmUniform),
            Ok(Scheduler::SgmUniform)
        );
        assert!(scheduler(AllowedCategory::Euler).is_err());
    }

    #[test]
    fn reports_combined_setup_file_size_for_fit_estimates() {
        let recipe = bundled_recipes().unwrap().remove(0).recipe;
        let mut plan = plan_catalog_dependencies(&recipe, &[]);
        assert_eq!(plan_weight_bytes(&plan), Some(4_265_146_304));
        plan.components[0].size_bytes = None;
        assert_eq!(plan_weight_bytes(&plan), None);
    }

    fn ready_sd15() -> ReadyModel {
        let recipe = bundled_recipes().unwrap().remove(0).recipe;
        let catalog = DetectionCatalog::bundled().unwrap();
        ReadyModel {
            display_name: recipe.display_name.clone(),
            architecture: recipe.architecture.as_str().to_owned(),
            settings: SettingsSource {
                kind: SettingsKind::Setup,
                id: recipe.id.clone(),
                revision: recipe.revision,
            },
            options: generation_options(&recipe, &catalog.families[0].presets).unwrap(),
            model_sha256: "a".repeat(64),
            inpainting_only: false,
            reference_image: false,
            components: Vec::new(),
        }
    }

    fn input(prompt: &str) -> GenerationInput {
        GenerationInput {
            model_id: "setup:stable-diffusion-1-5".to_owned(),
            prompt: prompt.to_owned(),
            negative_prompt: "  blurry ".to_owned(),
            settings: ready_sd15().options.defaults,
            seed: None,
            loras: None,
            image_to_image: None,
            inpainting: None,
            lora_confirmation: None,
            reference_image: None,
            lora_rerun: None,
        }
    }

    #[test]
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    fn reference_edits_require_the_correct_setup_source_and_vision_without_other_edits() {
        let mut ready = ready_sd15();
        ready.architecture = "qwen-image-2-1".to_owned();
        ready.reference_image = true;
        ready.components.push(SpecComponent {
            slot: ComponentSlot::LlmVision,
            sha256: "a".repeat(64),
        });
        let mut request = input("change the kite to blue");
        assert!(generation_spec(request.clone(), &ready, 42).is_err());
        request.reference_image = Some(ReferenceImageSpec {
            source_sha256: "b".repeat(64),
        });
        assert!(generation_spec(request.clone(), &ready, 42).is_ok());
        request.image_to_image = Some(ImageToImageSpec {
            source_sha256: "b".repeat(64),
            strength: 0.75,
        });
        assert!(generation_spec(request.clone(), &ready, 42).is_err());
        request.image_to_image = None;
        request.loras = Some(vec![LoraSelection {
            sha256: "c".repeat(64),
            weight: 1.0,
        }]);
        assert!(generation_spec(request.clone(), &ready, 42).is_err());
        request.loras = None;
        ready.components.clear();
        assert!(generation_spec(request.clone(), &ready, 42).is_err());
        ready.reference_image = false;
        assert!(generation_spec(request, &ready, 42).is_err());
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn image_to_image_accepts_standard_family_checkpoints_and_lora_selections() {
        let mut ready = ready_sd15();
        ready.model_sha256 = "d".repeat(64);
        let mut request = input("kite");
        request.image_to_image = Some(ImageToImageSpec {
            source_sha256: "f".repeat(64),
            strength: 0.75,
        });
        assert!(generation_spec(request.clone(), &ready, 9)
            .unwrap()
            .image_to_image
            .is_some());

        let mut unsupported = ready.clone();
        unsupported.architecture = "unsupported-family".to_owned();
        assert!(generation_spec(request.clone(), &unsupported, 9).is_err());
        let mut flux = ready.clone();
        flux.architecture = "flux.1".to_owned();
        flux.components.push(SpecComponent {
            slot: ComponentSlot::Vae,
            sha256: "c".repeat(64),
        });
        assert!(generation_spec(request.clone(), &flux, 9).is_ok());

        request.loras = Some(vec![LoraSelection {
            sha256: "b".repeat(64),
            weight: 1.0,
        }]);
        assert!(generation_spec(request, &ready, 9).is_ok());
    }

    #[test]
    fn image_to_image_ui_support_is_family_gated_including_default_loras() {
        let mut model = tests_support::ready_setup_models("d").remove(0).0;
        model.model_sha256 = Some("e".repeat(64));
        assert!(image_to_image_support(&model, true).supported);

        model.architecture = "flux.1".to_owned();
        model.components.push(SpecComponent {
            slot: ComponentSlot::Vae,
            sha256: "f".repeat(64),
        });
        assert!(image_to_image_support(&model, true).supported);

        model.architecture = "stable-diffusion-xl".to_owned();
        assert!(image_to_image_support(&model, true).supported);
        model.architecture = "stable-diffusion-1.5".to_owned();
        assert!(!image_to_image_support(&model, false).supported);
        model.default_loras.push(RecipeLora {
            sha256: "a".repeat(64),
            display_name: "default.safetensors".to_owned(),
            weight: 1.0,
        });
        assert!(image_to_image_support(&model, true).supported);
    }

    #[test]
    fn source_png_validation_accepts_opaque_rgb_and_rejects_transparency_and_oversize() {
        fn png(color: png::ColorType, data: &[u8]) -> Vec<u8> {
            let mut bytes = Vec::new();
            {
                let mut encoder = png::Encoder::new(&mut bytes, 1, 1);
                encoder.set_color(color);
                encoder.set_depth(png::BitDepth::Eight);
                encoder
                    .write_header()
                    .unwrap()
                    .write_image_data(data)
                    .unwrap();
            }
            bytes
        }

        let rgb = validate_source_png_bytes(&png(png::ColorType::Rgb, &[1, 2, 3])).unwrap();
        assert_eq!((rgb.width, rgb.height), (1, 1));
        assert!(validate_source_png_bytes(&png(png::ColorType::Rgba, &[1, 2, 3, 255])).is_ok());
        assert!(validate_source_png_bytes(&png(png::ColorType::Rgba, &[1, 2, 3, 254])).is_err());
        assert!(validate_source_png_bytes(&vec![0; MAX_SOURCE_IMAGE_BYTES + 1]).is_err());
    }

    #[test]
    fn source_png_validation_rejects_partially_transparent_16_bit_alpha() {
        let png_with_alpha = |color: png::ColorType, samples: &[u8]| {
            let mut bytes = Vec::new();
            {
                let mut encoder = png::Encoder::new(&mut bytes, 1, 1);
                encoder.set_color(color);
                encoder.set_depth(png::BitDepth::Sixteen);
                encoder
                    .write_header()
                    .unwrap()
                    .write_image_data(samples)
                    .unwrap();
            }
            bytes
        };
        for (color, opaque, transparent) in [
            (
                png::ColorType::Rgba,
                &[0x11, 0x11, 0x22, 0x22, 0x33, 0x33, 0xff, 0xff][..],
                &[0x11, 0x11, 0x22, 0x22, 0x33, 0x33, 0xff, 0xfe][..],
            ),
            (
                png::ColorType::GrayscaleAlpha,
                &[0x11, 0x11, 0xff, 0xff][..],
                &[0x11, 0x11, 0xff, 0xfe][..],
            ),
        ] {
            assert!(validate_source_png_bytes(&png_with_alpha(color, opaque)).is_ok());
            assert!(validate_source_png_bytes(&png_with_alpha(color, transparent)).is_err());
        }
    }

    #[test]
    fn jpeg_orientation_and_bmp_pixels_are_retained_as_content_addressed_rgb_pngs() {
        let (root, paths) = source_test_paths("normalized");
        let pixels = [
            255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 0, 255, 0, 255, 0, 255, 255,
        ];
        let jpeg = source_jpeg(3, 2, &pixels);
        let decoded_jpeg = image::load_from_memory_with_format(&jpeg, image::ImageFormat::Jpeg)
            .unwrap()
            .into_rgb8();
        let expected = image::imageops::rotate90(&decoded_jpeg);
        let oriented = jpeg_with_orientation(&jpeg_with_icc(&jpeg), 6);
        let mut original_decoder =
            image::codecs::jpeg::JpegDecoder::new(Cursor::new(&oriented)).unwrap();
        assert!(original_decoder.icc_profile().unwrap().is_some());
        let jpeg_path = root.join("rotated.JPG");
        fs::write(&jpeg_path, &oriented).unwrap();
        let jpeg_source = store_source_image(&paths, &jpeg_path).unwrap();
        assert_eq!((jpeg_source.width, jpeg_source.height), (2, 3));
        assert_eq!(jpeg_source.name, "rotated.JPG");
        assert_eq!(
            decoded_retained_png(&paths, &jpeg_source.sha256),
            (2, 3, expected.into_raw())
        );
        assert_ne!(jpeg_source.sha256, file_sha256(&jpeg_path).unwrap());
        assert_eq!(fs::read(&jpeg_path).unwrap(), oriented);
        assert_eq!(
            store_source_image(&paths, &jpeg_path).unwrap().sha256,
            jpeg_source.sha256
        );
        let downloaded =
            store_source_image_bytes(&paths, oriented.clone(), "example.jpeg".to_owned()).unwrap();
        assert_eq!(downloaded.sha256, jpeg_source.sha256);
        assert_eq!(downloaded.name, "example.jpeg");
        assert!(
            store_source_image_bytes(&paths, b"RIFF0000WEBP".to_vec(), "x".to_owned()).is_err()
        );
        let retained = read_retained_source_image(&paths, &jpeg_source.sha256).unwrap();
        let retained = png::Decoder::new(Cursor::new(retained))
            .read_info()
            .unwrap();
        assert!(retained.info().exif_metadata.is_none());
        assert!(retained.info().icc_profile.is_none());
        assert!(retained.info().uncompressed_latin1_text.is_empty());
        assert!(retained.info().compressed_latin1_text.is_empty());
        assert!(retained.info().utf8_text.is_empty());

        let mirrored = jpeg_with_orientation(&jpeg, 2);
        fs::write(&jpeg_path, mirrored).unwrap();
        let mirrored_source = store_source_image(&paths, &jpeg_path).unwrap();
        assert_eq!(
            decoded_retained_png(&paths, &mirrored_source.sha256),
            (
                3,
                2,
                image::imageops::flip_horizontal(&decoded_jpeg).into_raw()
            )
        );

        let bmp = source_bmp(3, 2, &pixels, image::ExtendedColorType::Rgb8);
        let bmp_path = root.join("source.bmp");
        fs::write(&bmp_path, &bmp).unwrap();
        let bmp_source = store_source_image(&paths, &bmp_path).unwrap();
        assert_eq!(
            decoded_retained_png(&paths, &bmp_source.sha256),
            (3, 2, pixels.to_vec())
        );
        assert_eq!(fs::read(&bmp_path).unwrap(), bmp);
        assert_eq!(
            bmp_source.size_bytes,
            fs::metadata(source_image_path(&paths, &bmp_source.sha256).unwrap())
                .unwrap()
                .len()
        );
        assert!(validate_retained_source_image(&paths, &bmp_source.sha256).is_ok());

        let mislabeled = root.join("bitmap-with-jpeg-extension.jpg");
        fs::write(&mislabeled, &bmp).unwrap();
        assert_eq!(
            store_source_image(&paths, &mislabeled).unwrap().sha256,
            bmp_source.sha256
        );

        let mut top_down = bmp.clone();
        let pixel_offset = u32::from_le_bytes(top_down[10..14].try_into().unwrap()) as usize;
        top_down[22..26].copy_from_slice(&(-2_i32).to_le_bytes());
        let (first, second) = top_down[pixel_offset..pixel_offset + 24].split_at_mut(12);
        first.swap_with_slice(second);
        let top_down_path = root.join("top-down.bmp");
        fs::write(&top_down_path, top_down).unwrap();
        assert_eq!(
            store_source_image(&paths, &top_down_path).unwrap().sha256,
            bmp_source.sha256
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn normalizes_grayscale_jpeg_and_bmp_as_rgb_png() {
        let (root, paths) = source_test_paths("grayscale");
        let pixels = [0, 40, 100, 160, 220, 255];
        let mut jpeg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 100)
            .encode(&pixels, 3, 2, image::ExtendedColorType::L8)
            .unwrap();
        let decoded_jpeg = image::load_from_memory_with_format(&jpeg, image::ImageFormat::Jpeg)
            .unwrap()
            .into_luma8();
        let jpeg_path = root.join("grayscale.jpeg");
        fs::write(&jpeg_path, jpeg).unwrap();
        let jpeg_source = store_source_image(&paths, &jpeg_path).unwrap();
        let expected = decoded_jpeg
            .into_raw()
            .into_iter()
            .flat_map(|value| [value; 3])
            .collect::<Vec<_>>();
        assert_eq!(
            decoded_retained_png(&paths, &jpeg_source.sha256),
            (3, 2, expected)
        );

        let bmp = source_bmp(3, 2, &pixels, image::ExtendedColorType::L8);
        let bmp_path = root.join("grayscale.bmp");
        fs::write(&bmp_path, bmp).unwrap();
        let bmp_source = store_source_image(&paths, &bmp_path).unwrap();
        let expected = pixels.into_iter().flat_map(|value| [value; 3]).collect();
        assert_eq!(
            decoded_retained_png(&paths, &bmp_source.sha256),
            (3, 2, expected)
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn bounded_normalized_png_writer_rejects_bytes_above_the_limit() {
        let mut writer = BoundedSourcePng(vec![0; MAX_SOURCE_IMAGE_BYTES - 3]);
        writer.write_all(&[1, 2, 3]).unwrap();
        assert_eq!(writer.0.len(), MAX_SOURCE_IMAGE_BYTES);
        assert!(writer.write_all(&[4]).is_err());
        assert_eq!(writer.0.len(), MAX_SOURCE_IMAGE_BYTES);
    }

    #[test]
    #[ignore = "requires DMS_SOURCE_FIXTURES from the DMS-063 manual runbook"]
    fn manual_reference_fixtures_use_the_source_selection_path() {
        let fixtures = PathBuf::from(
            std::env::var_os("DMS_SOURCE_FIXTURES").expect("set DMS_SOURCE_FIXTURES"),
        );
        let (root, paths) = source_test_paths("manual-fixtures");
        let jpg = store_source_image(&paths, &fixtures.join("source.jpg")).unwrap();
        let jpeg = store_source_image(&paths, &fixtures.join("source.jpeg")).unwrap();
        let bmp = store_source_image(&paths, &fixtures.join("source.bmp")).unwrap();
        let rotated = store_source_image(&paths, &fixtures.join("rotated-exif.jpg")).unwrap();
        assert_eq!(jpg.sha256, jpeg.sha256);
        for source in [&jpg, &jpeg, &bmp, &rotated] {
            assert_eq!((source.width, source.height), (512, 512));
            assert!(validate_retained_source_image(&paths, &source.sha256).is_ok());
        }
        let (_, _, pixels) = decoded_retained_png(&paths, &jpg.sha256);
        let image = image::RgbImage::from_raw(512, 512, pixels).unwrap();
        assert_eq!(
            decoded_retained_png(&paths, &rotated.sha256).2,
            image::imageops::rotate90(&image).into_raw()
        );
        for name in [
            "transparent.png",
            "truncated.jpg",
            "over-64MiB.jpg",
            "over-pixels.bmp",
        ] {
            assert!(
                store_source_image(&paths, &fixtures.join(name)).is_err(),
                "accepted invalid fixture {name}"
            );
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn rejects_transparent_malformed_unsupported_and_oversized_source_images() {
        let (root, paths) = source_test_paths("invalid");
        let path = root.join("selected.bmp");
        let opaque = source_bmp(1, 1, &[10, 20, 30, 255], image::ExtendedColorType::Rgba8);
        fs::write(&path, opaque).unwrap();
        let accepted = store_source_image(&paths, &path).unwrap();
        assert_eq!(
            decoded_retained_png(&paths, &accepted.sha256).2,
            [10, 20, 30]
        );

        let transparent = source_bmp(1, 1, &[10, 20, 30, 254], image::ExtendedColorType::Rgba8);
        let jpeg = source_jpeg(3, 2, &[10; 18]);
        let bmp = source_bmp(3, 2, &[10; 18], image::ExtendedColorType::Rgb8);
        for invalid in [
            transparent,
            b"GIF89a\x01\0\x01\0".to_vec(),
            b"BMnot a bitmap".to_vec(),
            b"\xff\xd8not a jpeg".to_vec(),
            jpeg[..jpeg.len() / 2].to_vec(),
            bmp[..bmp.len() - 3].to_vec(),
            Vec::new(),
        ] {
            fs::write(&path, invalid).unwrap();
            assert!(store_source_image(&paths, &path).is_err());
        }

        let mut oversized = source_bmp(1, 1, &[1, 2, 3], image::ExtendedColorType::Rgb8);
        oversized[18..22].copy_from_slice(&4097_i32.to_le_bytes());
        oversized[22..26].copy_from_slice(&4096_i32.to_le_bytes());
        fs::write(&path, oversized).unwrap();
        assert!(store_source_image(&paths, &path).is_err());
        assert_eq!(MAX_SOURCE_IMAGE_BYTES, 64 * 1024 * 1024);
        fs::OpenOptions::new()
            .write(true)
            .truncate(true)
            .open(&path)
            .unwrap()
            .set_len(MAX_SOURCE_IMAGE_BYTES as u64 + 1)
            .unwrap();
        assert!(store_source_image(&paths, &path).is_err());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn rejects_jpeg_truncated_near_the_end_of_the_scan() {
        let pixels = (0..16 * 16 * 3)
            .map(|index| (index * 37 % 256) as u8)
            .collect::<Vec<_>>();
        let jpeg = source_jpeg(16, 16, &pixels);
        for missing in 1..=16 {
            let truncated = jpeg[..jpeg.len() - missing].to_vec();
            assert!(
                normalize_source_image(truncated).is_err(),
                "accepted a JPEG with {missing} missing trailing bytes"
            );
        }
        let mut fake_eoi_in_metadata = vec![0xff, 0xd8, 0xff, 0xe1, 0, 4, 0xff, 0xd9];
        fake_eoi_in_metadata.extend_from_slice(&jpeg[2..jpeg.len() - 2]);
        assert!(normalize_source_image(fake_eoi_in_metadata).is_err());
    }

    #[test]
    fn accepts_the_16_megapixel_limit_for_a_bmp_larger_than_16_mib() {
        let (root, paths) = source_test_paths("pixel-limit");
        let path = root.join("large.bmp");
        let width = 4096_u32;
        let height = 4096_u32;
        let data_len = (width * height * 3) as usize;
        let mut bmp = source_bmp(1, 1, &[0, 0, 0], image::ExtendedColorType::Rgb8);
        bmp.resize(54 + data_len, 0);
        let length = bmp.len() as u32;
        bmp[2..6].copy_from_slice(&length.to_le_bytes());
        bmp[18..22].copy_from_slice(&(width as i32).to_le_bytes());
        bmp[22..26].copy_from_slice(&(height as i32).to_le_bytes());
        bmp[34..38].copy_from_slice(&(data_len as u32).to_le_bytes());
        assert!(bmp.len() > 16 * 1024 * 1024);
        fs::write(&path, &bmp).unwrap();
        let source = store_source_image(&paths, &path).unwrap();
        assert_eq!((source.width, source.height), (width, height));
        assert!(validate_retained_source_image(&paths, &source.sha256).is_ok());

        bmp[18..22].copy_from_slice(&4097_i32.to_le_bytes());
        fs::write(&path, &bmp[..54]).unwrap();
        assert!(store_source_image(&paths, &path).is_err());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn accepts_png_at_the_64_mib_limit_without_changing_its_identity() {
        let (root, paths) = source_test_paths("byte-limit");
        let path = root.join("large.png");
        let mut bytes = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut bytes, 1, 1);
            encoder.set_color(png::ColorType::Rgb);
            encoder.set_depth(png::BitDepth::Eight);
            encoder
                .write_header()
                .unwrap()
                .write_image_data(&[1, 2, 3])
                .unwrap();
        }
        fs::write(&path, bytes).unwrap();
        fs::OpenOptions::new()
            .write(true)
            .open(&path)
            .unwrap()
            .set_len(64 * 1024 * 1024)
            .unwrap();
        let expected_sha = file_sha256(&path).unwrap();
        let source = store_source_image(&paths, &path).unwrap();
        assert_eq!(source.size_bytes, 64 * 1024 * 1024);
        assert_eq!(source.sha256, expected_sha);
        assert_eq!(
            fs::metadata(source_image_path(&paths, &expected_sha).unwrap())
                .unwrap()
                .len(),
            source.size_bytes
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn source_png_staging_is_content_addressed_and_deduplicated() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../../tmp/dms063-desktop-tests")
            .join(format!(
                "source-stage-{}-{}",
                std::process::id(),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
        let paths = GenerationPaths::create(&root.join("data"), &root.join("cache")).unwrap();
        let source = root.join("source.png");
        let mut bytes = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut bytes, 1, 1);
            encoder.set_color(png::ColorType::Rgb);
            encoder.set_depth(png::BitDepth::Eight);
            encoder
                .write_header()
                .unwrap()
                .write_image_data(&[1, 2, 3])
                .unwrap();
        }
        fs::write(&source, &bytes).unwrap();

        let first = store_source_image(&paths, &source).unwrap();
        let retained = source_image_path(&paths, &first.sha256).unwrap();
        assert_eq!(fs::read(&retained).unwrap(), bytes);
        assert_eq!(first.size_bytes, bytes.len() as u64);

        let second = store_source_image(&paths, &source).unwrap();
        assert_eq!(second.sha256, first.sha256);
        assert_eq!(
            read_retained_source_image(&paths, &first.sha256).unwrap(),
            bytes
        );
        assert!(validate_retained_source_image(&paths, &first.sha256).is_ok());
        assert_eq!(
            fs::read_dir(&paths.source_images_dir).unwrap().count(),
            1,
            "duplicate selection must not leave a staged temporary file"
        );
        fs::write(&retained, b"changed PNG").unwrap();
        assert!(read_retained_source_image(&paths, &first.sha256).is_err());
        assert!(validate_retained_source_image(&paths, &first.sha256).is_err());
        let invalid_sha256 = file_sha256(&retained).unwrap();
        let invalid_path = source_image_path(&paths, &invalid_sha256).unwrap();
        fs::copy(&retained, &invalid_path).unwrap();
        assert!(
            read_retained_source_image(&paths, &invalid_sha256).is_err(),
            "a matching hash must not bypass PNG validation"
        );
        fs::write(&retained, vec![0; MAX_SOURCE_IMAGE_BYTES + 1]).unwrap();
        assert!(read_retained_source_image(&paths, &first.sha256).is_err());
        fs::remove_file(&retained).unwrap();
        assert!(read_retained_source_image(&paths, &first.sha256)
            .unwrap_err()
            .contains("no longer available"));
        assert!(validate_retained_source_image(&paths, &first.sha256).is_err());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn masks_are_binary_nonempty_content_addressed_and_match_the_source() {
        let (root, paths) = source_test_paths("mask-validation");
        let png = |width, height, pixels: &[u8]| {
            let mut bytes = Vec::new();
            {
                let mut encoder = png::Encoder::new(&mut bytes, width, height);
                encoder.set_color(png::ColorType::Rgb);
                encoder.set_depth(png::BitDepth::Eight);
                encoder
                    .write_header()
                    .unwrap()
                    .write_image_data(pixels)
                    .unwrap();
            }
            bytes
        };
        let source_path = root.join("source.png");
        fs::write(&source_path, png(2, 1, &[1, 2, 3, 4, 5, 6])).unwrap();
        let source = store_source_image(&paths, &source_path).unwrap();
        let bytes = png(2, 1, &[0, 0, 0, 255, 255, 255]);
        let mask = store_generation_mask(&paths, &source.sha256, &bytes).unwrap();
        assert_eq!(mask.sha256, bytes_sha256(&bytes));
        assert_eq!(read_retained_mask(&paths, &mask.sha256).unwrap(), bytes);
        assert!(validate_retained_mask(&paths, &mask.sha256, &source.sha256).is_ok());
        assert!(store_generation_mask(&paths, &source.sha256, &png(1, 1, &[255; 3])).is_err());
        assert!(store_generation_mask(&paths, &source.sha256, &png(2, 1, &[0; 6])).is_err());
        assert!(store_generation_mask(&paths, &source.sha256, &png(2, 1, &[128; 6])).is_err());
        assert!(store_generation_mask(&paths, &source.sha256, b"not a PNG").is_err());
        fs::write(mask_image_path(&paths, &mask.sha256).unwrap(), b"changed").unwrap();
        assert!(validate_retained_mask(&paths, &mask.sha256, &source.sha256).is_err());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn saving_and_previewing_a_mask_are_serialized_with_pruning() {
        let (root, paths) = source_test_paths("mask-selection-lock");
        let encode = |pixels: &[u8]| {
            let mut bytes = Vec::new();
            {
                let mut encoder = png::Encoder::new(&mut bytes, 2, 1);
                encoder.set_color(png::ColorType::Rgb);
                encoder.set_depth(png::BitDepth::Eight);
                encoder
                    .write_header()
                    .unwrap()
                    .write_image_data(pixels)
                    .unwrap();
            }
            bytes
        };
        let source_path = root.join("source.png");
        fs::write(&source_path, encode(&[1, 2, 3, 4, 5, 6])).unwrap();
        let source = store_source_image(&paths, &source_path).unwrap();
        let bytes = encode(&[0, 0, 0, 255, 255, 255]);
        let selected = Arc::new(Mutex::new(HashSet::new()));
        let guard = selected.lock().unwrap();
        let (started_tx, started_rx) = std::sync::mpsc::channel();
        let (done_tx, done_rx) = std::sync::mpsc::channel();
        let thread_paths = paths.clone();
        let thread_selected = Arc::clone(&selected);
        let thread_bytes = bytes.clone();
        let thread = std::thread::spawn(move || {
            started_tx.send(()).unwrap();
            let result = store_selected_mask(
                &thread_paths,
                &thread_selected,
                &source.sha256,
                &thread_bytes,
            );
            done_tx.send(result).unwrap();
        });
        started_rx.recv().unwrap();
        assert!(done_rx
            .recv_timeout(std::time::Duration::from_millis(50))
            .is_err());
        prune_orphaned_masks(&paths, &guard).unwrap();
        drop(guard);
        let mask = done_rx.recv().unwrap().unwrap();
        thread.join().unwrap();
        let guard = selected.lock().unwrap();
        prune_orphaned_masks(&paths, &guard).unwrap();
        assert!(mask_image_path(&paths, &mask.sha256).unwrap().exists());
        drop(guard);
        assert_eq!(
            read_selected_mask(&paths, &selected, &mask.sha256).unwrap(),
            bytes
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn mask_pruning_preserves_recorded_and_protected_masks() {
        let (root, paths) = source_test_paths("mask-retention");
        let sha256 = "b".repeat(64);
        let path = mask_image_path(&paths, &sha256).unwrap();
        fs::write(&path, b"mask").unwrap();
        let protected = [sha256.clone()].into_iter().collect();
        prune_orphaned_masks(&paths, &protected).unwrap();
        assert!(path.exists());

        let mut spec = generation_spec(input("kite"), &ready_sd15(), 42).unwrap();
        spec.image_to_image = Some(ImageToImageSpec {
            source_sha256: "a".repeat(64),
            strength: 0.75,
        });
        spec.inpainting = Some(InpaintingSpec {
            mask_sha256: sha256,
            feather: 8,
            placement: FeatherPlacement::Inside,
            area: dmstudio_worker::inpaint::InpaintArea::WholeImage,
            region: None,
            content: MaskedContent::Original,
        });
        let metadata = output_metadata(
            &completed_job(spec),
            RuntimeIdentity::new(Backend::Metal, None).info(),
            SystemTime::now(),
        );
        let saved = paths.outputs_dir.join("masked.png");
        gallery::save_png(&saved, 1, 1, &[1, 2, 3], Some(&metadata)).unwrap();
        prune_orphaned_masks(&paths, &HashSet::new()).unwrap();
        assert!(path.exists());
        fs::remove_file(saved).unwrap();
        prune_orphaned_masks(&paths, &HashSet::new()).unwrap();
        assert!(!path.exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn source_image_pruning_preserves_protected_combined_and_unreadable_output_sources() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../../tmp/dms063-desktop-tests")
            .join(format!(
                "source-prune-{}-{}",
                std::process::id(),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
        let paths = GenerationPaths::create(&root.join("data"), &root.join("cache")).unwrap();
        let sha256 = "a".repeat(64);
        let source = paths.source_images_dir.join(format!("{sha256}.png"));
        fs::write(&source, b"source").unwrap();

        let protected = [sha256.clone()].into_iter().collect();
        prune_orphaned_source_images(&paths, &protected).unwrap();
        assert!(source.exists());

        let mut spec = generation_spec(input("kite"), &ready_sd15(), 42).unwrap();
        spec.image_to_image = Some(ImageToImageSpec {
            source_sha256: sha256.clone(),
            strength: 0.65,
        });
        spec.loras = Some(vec![SpecLora {
            display_name: "Style".to_owned(),
            sha256: "b".repeat(64),
            weight: 1.0,
        }]);
        let metadata = output_metadata(
            &completed_job(spec),
            RuntimeIdentity::new(Backend::Metal, None).info(),
            SystemTime::now(),
        );
        let combined_output = paths.outputs_dir.join("combined.png");
        gallery::save_png(&combined_output, 1, 1, &[1, 2, 3], Some(&metadata)).unwrap();
        prune_orphaned_source_images(&paths, &HashSet::new()).unwrap();
        assert!(source.exists(), "combined output must retain its source");
        fs::remove_file(combined_output).unwrap();

        let unreadable_output = paths.outputs_dir.join("unreadable.png");
        fs::write(&unreadable_output, b"not a PNG").unwrap();
        prune_orphaned_source_images(&paths, &HashSet::new()).unwrap();
        assert!(
            source.exists(),
            "unknown output metadata must retain sources"
        );

        fs::remove_file(unreadable_output).unwrap();
        prune_orphaned_source_images(&paths, &HashSet::new()).unwrap();
        assert!(!source.exists(), "unreferenced source can be pruned");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn reference_edit_output_retains_its_source_until_the_output_is_removed() {
        let (root, paths) = source_test_paths("reference-retention");
        let hash = "a".repeat(64);
        let source = paths.source_images_dir.join(format!("{hash}.png"));
        fs::write(&source, b"source").unwrap();
        let mut spec = generation_spec(input("edit"), &ready_sd15(), 42).unwrap();
        spec.reference_image = Some(ReferenceImageSpec {
            source_sha256: hash.clone(),
        });
        let mut metadata = output_metadata(
            &completed_job(spec),
            RuntimeIdentity::new(Backend::Metal, None).info(),
            SystemTime::now(),
        );
        assert_eq!(metadata.version, gallery::REFERENCE_IMAGE_METADATA_VERSION);
        assert_eq!(
            metadata.reference_image.as_ref().unwrap().source_sha256,
            hash
        );
        let output = paths.outputs_dir.join("reference.png");
        metadata.model.architecture = "qwen-image-2-1".to_owned();
        gallery::save_png(&output, 1, 1, &[1, 2, 3], Some(&metadata)).unwrap();
        prune_orphaned_source_images(&paths, &HashSet::new()).unwrap();
        assert!(source.exists());
        fs::remove_file(output).unwrap();
        prune_orphaned_source_images(&paths, &HashSet::new()).unwrap();
        assert!(!source.exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn unverified_new_family_loras_cannot_be_enabled_by_confirmation() {
        let selection = LoraSelection {
            sha256: "b".repeat(64),
            weight: 1.0,
        };
        let mut request = input("kite");
        request.loras = Some(vec![selection]);
        for architecture in ["krea-2", "qwen-image", "qwen-image-2-1"] {
            let mut ready = ready_sd15();
            ready.architecture = architecture.to_owned();
            let error = resolve_lora_selections(&request, &ready, &[]).unwrap_err();
            assert!(
                error.contains("LoRA") && error.contains("not yet supported"),
                "{error}"
            );
            request.loras = Some(Vec::new());
            assert!(resolve_lora_selections(&request, &ready, &[]).is_ok());
            request.loras = Some(vec![LoraSelection {
                sha256: "b".repeat(64),
                weight: 1.0,
            }]);
        }
    }

    #[test]
    fn moss_lora_selection_allows_unknown_family_and_rejects_missing_or_mismatched_adapters() {
        let mut ready = ready_sd15();
        ready.architecture = "moss-image".to_owned();
        let adapter = GenerationLora {
            sha256: "b".repeat(64),
            display_name: "MOSS adapter".to_owned(),
            family: None,
            size_bytes: 10,
            available: true,
        };
        let selection = LoraSelection {
            sha256: adapter.sha256.clone(),
            weight: 1.0,
        };
        let mut request = input("an astronaut");
        request.loras = Some(vec![selection.clone()]);
        let resolved =
            resolve_lora_selections(&request, &ready, std::slice::from_ref(&adapter)).unwrap();
        let selected = resolved.unwrap();
        assert_eq!(selected.len(), 1);
        assert_eq!(selected[0].sha256, selection.sha256);
        assert_eq!(selected[0].weight, selection.weight);

        let missing = GenerationLora {
            available: false,
            ..adapter.clone()
        };
        assert!(resolve_lora_selections(&request, &ready, &[missing])
            .unwrap_err()
            .contains("missing or changed"));
        let mismatch = GenerationLora {
            family: Some("stable-diffusion-xl".to_owned()),
            ..adapter
        };
        assert!(resolve_lora_selections(&request, &ready, &[mismatch])
            .unwrap_err()
            .contains("different model family"));
    }

    #[test]
    fn unknown_family_adapters_need_no_confirmation_but_mismatches_and_duplicates_fail() {
        let ready = ready_sd15();
        let unknown = GenerationLora {
            sha256: "b".repeat(64),
            display_name: "Unknown adapter".to_owned(),
            family: None,
            size_bytes: 10,
            available: true,
        };
        let selection = LoraSelection {
            sha256: unknown.sha256.clone(),
            weight: 1.0,
        };
        let mut request = input("kite");
        request.loras = Some(vec![selection.clone()]);
        assert!(request.lora_confirmation.is_none());
        assert!(resolve_lora_selections(&request, &ready, std::slice::from_ref(&unknown)).is_ok());
        // A stale confirmation from an older client is ignored, not rejected.
        request.lora_confirmation = Some(LoraConfirmation {
            model_sha256: "c".repeat(64),
            components: Vec::new(),
            loras: Vec::new(),
        });
        assert!(resolve_lora_selections(&request, &ready, std::slice::from_ref(&unknown)).is_ok());
        let mismatched = GenerationLora {
            family: Some("stable-diffusion-xl".to_owned()),
            ..unknown.clone()
        };
        assert!(resolve_lora_selections(&request, &ready, &[mismatched]).is_err());
        request.loras = Some(vec![selection.clone(), selection]);
        assert!(resolve_lora_selections(&request, &ready, &[unknown]).is_err());
    }

    #[test]
    fn adapter_selection_enforces_count_and_weight_boundaries() {
        let ready = ready_sd15();
        let adapters = (0..9)
            .map(|index| GenerationLora {
                sha256: format!("{index:064x}"),
                display_name: format!("Adapter {index}"),
                family: Some(ready.architecture.clone()),
                size_bytes: 10,
                available: true,
            })
            .collect::<Vec<_>>();
        let mut request = input("kite");
        request.loras = Some(
            adapters[..8]
                .iter()
                .enumerate()
                .map(|(index, adapter)| LoraSelection {
                    sha256: adapter.sha256.clone(),
                    weight: if index == 0 { -2.0 } else { 2.0 },
                })
                .collect(),
        );
        assert_eq!(
            resolve_lora_selections(&request, &ready, &adapters)
                .unwrap()
                .unwrap()
                .len(),
            8
        );
        request.loras.as_mut().unwrap().push(LoraSelection {
            sha256: adapters[8].sha256.clone(),
            weight: 1.0,
        });
        assert!(resolve_lora_selections(&request, &ready, &adapters)
            .unwrap_err()
            .contains("at most eight"));
        request.loras.as_mut().unwrap().pop();
        for weight in [f32::NAN, f32::INFINITY, -2.01, 2.01] {
            request.loras.as_mut().unwrap()[0].weight = weight;
            assert!(resolve_lora_selections(&request, &ready, &adapters)
                .unwrap_err()
                .contains("weights"));
        }
    }

    #[test]
    fn rerun_adapter_changes_require_a_current_identity_bound_confirmation() {
        let ready = ready_sd15();
        let recorded = vec![LoraSelection {
            sha256: "b".repeat(64),
            weight: 1.0,
        }];
        let mut request = input("kite");
        request.loras = Some(recorded.clone());
        request.lora_rerun = Some(LoraRerun {
            source: LoraRerunSource::History {
                id: "original".to_owned(),
            },
            recorded_loras: recorded.clone(),
            confirmation: None,
        });
        assert!(validate_lora_rerun(&request, &ready, Some(&recorded)).is_ok());
        request.loras = Some(Vec::new());
        assert!(validate_lora_rerun(&request, &ready, Some(&recorded)).is_err());
        request.lora_rerun.as_mut().unwrap().confirmation = Some(LoraConfirmation {
            model_sha256: ready.model_sha256.clone(),
            components: ready.components.clone(),
            loras: Vec::new(),
        });
        assert!(validate_lora_rerun(&request, &ready, Some(&recorded)).is_ok());
        let mut changed = ready_sd15();
        changed.model_sha256 = "c".repeat(64);
        assert!(validate_lora_rerun(&request, &changed, Some(&recorded)).is_err());
        changed.model_sha256 = ready.model_sha256.clone();
        changed.components.push(SpecComponent {
            slot: ComponentSlot::Vae,
            sha256: "d".repeat(64),
        });
        assert!(validate_lora_rerun(&request, &changed, Some(&recorded)).is_err());
        assert!(validate_lora_rerun(&request, &ready, Some(&[])).is_err());
        assert!(validate_lora_rerun(&request, &ready, None).is_err());
        request.loras = None;
        assert!(validate_lora_rerun(&request, &ready, Some(&recorded)).is_err());
    }

    #[test]
    fn output_records_adapters_and_distinguishes_an_explicit_empty_selection() {
        let runtime = || RuntimeIdentity::new(Backend::Metal, None).info();
        let mut spec = generation_spec(input("kite"), &ready_sd15(), 42).unwrap();
        assert!(
            output_metadata(&completed_job(spec.clone()), runtime(), SystemTime::now())
                .loras
                .is_none()
        );
        spec.loras = Some(vec![SpecLora {
            display_name: "Style".to_owned(),
            sha256: "b".repeat(64),
            weight: -0.5,
        }]);
        let metadata = output_metadata(&completed_job(spec.clone()), runtime(), SystemTime::now());
        assert_eq!(metadata.version, gallery::LORA_METADATA_VERSION);
        assert_eq!(metadata.loras.unwrap()[0].weight, -0.5);
        spec.loras = Some(Vec::new());
        let metadata = output_metadata(&completed_job(spec), runtime(), SystemTime::now());
        assert_eq!(metadata.version, gallery::LORA_METADATA_VERSION);
        assert_eq!(metadata.loras, Some(Vec::new()));
    }

    #[test]
    #[cfg(unix)]
    fn unchanged_model_verification_hashes_once_and_checks_each_expected_identity() {
        let (directory, _) = source_test_paths("unchanged-model-verification");
        let path = directory.join("model.safetensors");
        fs::write(&path, b"model").unwrap();
        let expected = file_sha256(&path).unwrap();
        let mut cache = ModelVerification::default();
        let calls = std::cell::Cell::new(0);
        let hash = |path: &Path| {
            calls.set(calls.get() + 1);
            file_sha256(path)
        };
        cache.verify_with(&path, &expected, hash).unwrap();
        cache.verify_with(&path, &expected, hash).unwrap();
        assert_eq!(calls.get(), 1, "unchanged checkpoints must not be reread");
        assert!(cache.verify_with(&path, &"f".repeat(64), hash).is_err());
        assert_eq!(calls.get(), 2);
        fs::remove_file(&path).unwrap();
        assert!(cache.verify_with(&path, &expected, hash).is_err());
    }

    #[test]
    fn replacing_a_model_with_the_same_size_and_modified_time_invalidates_verification() {
        let (directory, _) = source_test_paths("replaced-model-verification");
        let path = directory.join("model.safetensors");
        fs::write(&path, b"first").unwrap();
        let modified = fs::metadata(&path).unwrap().modified().unwrap();
        let expected = file_sha256(&path).unwrap();
        let mut cache = ModelVerification::default();
        cache.verify_with(&path, &expected, file_sha256).unwrap();

        let replacement = directory.join("replacement.safetensors");
        fs::write(&replacement, b"other").unwrap();
        fs::OpenOptions::new()
            .write(true)
            .open(&replacement)
            .unwrap()
            .set_times(fs::FileTimes::new().set_modified(modified))
            .unwrap();
        fs::remove_file(&path).unwrap();
        fs::rename(&replacement, &path).unwrap();
        assert!(cache.verify_with(&path, &expected, file_sha256).is_err());
        let updated = file_sha256(&path).unwrap();
        cache.verify_with(&path, &updated, file_sha256).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn persisted_model_verification_survives_restart_until_the_file_changes() {
        let (directory, _) = source_test_paths("persisted-model-verification");
        let registry = Registry::open(directory.join("registry.sqlite3")).unwrap();
        let path = directory.join("model.safetensors");
        fs::write(&path, b"weights").unwrap();
        let expected = file_sha256(&path).unwrap();
        let hashed = std::cell::Cell::new(0);
        let mut notice = || hashed.set(hashed.get() + 1);
        ModelVerification::new(registry.clone())
            .verify_file(&path, &expected, file_sha256, &mut notice)
            .unwrap();

        // A fresh verifier models an app restart.
        let mut restarted = ModelVerification::new(registry.clone());
        restarted
            .verify_file(&path, &expected, file_sha256, &mut notice)
            .unwrap();
        assert_eq!((restarted.hash_reads, hashed.get()), (0, 1));
        assert!(restarted
            .verify_file(&path, &"f".repeat(64), file_sha256, &mut notice)
            .is_err());

        fs::write(&path, b"changed").unwrap();
        let mut restarted = ModelVerification::new(registry.clone());
        assert!(restarted
            .verify_file(&path, &expected, file_sha256, &mut notice)
            .is_err());
        assert_eq!(restarted.hash_reads, 1);
        assert_eq!(
            registry
                .verified_file(
                    &path,
                    &ModelFileStamp::read(&path)
                        .unwrap()
                        .persisted_key()
                        .unwrap()
                )
                .unwrap(),
            None
        );
    }

    #[test]
    fn a_model_changed_during_verification_is_not_cached() {
        let (directory, _) = source_test_paths("changed-during-model-verification");
        let path = directory.join("model.safetensors");
        fs::write(&path, b"first").unwrap();
        let expected = file_sha256(&path).unwrap();
        let mut cache = ModelVerification::default();
        let error = cache
            .verify_with(&path, &expected, |path| {
                let digest = file_sha256(path)?;
                fs::write(path, b"changed contents")?;
                Ok(digest)
            })
            .unwrap_err();
        assert!(error.contains("during verification"));
        assert!(cache.entries.is_empty());
        assert!(cache.verify_with(&path, &expected, file_sha256).is_err());
        assert!(cache.entries.is_empty());
    }

    #[test]
    #[cfg(unix)]
    fn in_place_edits_with_restored_modified_time_still_require_verification() {
        let (directory, _) = source_test_paths("in-place-model-verification");
        let path = directory.join("model.safetensors");
        fs::write(&path, b"first").unwrap();
        let modified = fs::metadata(&path).unwrap().modified().unwrap();
        let expected = file_sha256(&path).unwrap();
        let mut cache = ModelVerification::default();
        cache.verify_with(&path, &expected, file_sha256).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(10));
        fs::write(&path, b"other").unwrap();
        fs::File::open(&path)
            .unwrap()
            .set_times(fs::FileTimes::new().set_modified(modified))
            .unwrap();
        assert!(cache.verify_with(&path, &expected, file_sha256).is_err());
        assert_eq!(cache.hash_reads, 2);
    }

    #[test]
    #[cfg(target_os = "macos")]
    #[ignore = "requires a native Metal worker, an SDXL DMS_SD_MODEL, and optionally DMS_SOURCE_IMAGE"]
    fn desktop_jobs_reuse_verified_checkpoint_and_native_context() {
        use crate::app_path_parity::{bridge_library, read_saved_png, worker_executable};
        use dmstudio_data::AppDataPaths;
        use dmstudio_worker::supervisor::WorkerConfig;
        use std::time::{Duration, Instant};

        let model = PathBuf::from(std::env::var_os("DMS_SD_MODEL").expect("set DMS_SD_MODEL"))
            .canonicalize()
            .unwrap();
        let expected =
            std::env::var("DMS_SD_MODEL_SHA256").unwrap_or_else(|_| file_sha256(&model).unwrap());
        let (directory, paths) = source_test_paths("desktop-checkpoint-reuse");
        let app_paths =
            AppDataPaths::create(directory.join("data"), directory.join("cache")).unwrap();
        let registry = Registry::open(app_paths.registry_path()).unwrap();
        let component_store = ComponentStore::open(&app_paths, registry.clone()).unwrap();
        let managed = component_store.stored_component_path(&expected).unwrap();
        fs::create_dir_all(managed.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(&model, &managed).unwrap();

        let log = directory.join("worker.stderr.log");
        let bridge = bridge_library();
        let supervisor = WorkerSupervisor::new(WorkerConfig {
            executable: PathBuf::from("/bin/sh"),
            // Preserve the normal supervisor path while retaining worker diagnostics.
            arguments: vec![
                "-c".into(),
                "exec \"$1\" --backend metal 2>>\"$2\"".into(),
                "worker-diagnostics".into(),
                worker_executable().into_os_string(),
                log.clone().into_os_string(),
            ],
            environment: Vec::new(),
            bridge_library: Some(bridge.clone()),
            backend: Backend::Metal,
            startup_timeout: Duration::from_secs(30),
            request_timeout: Duration::from_secs(600),
            idle_ttl: Duration::from_secs(600),
        });
        let executor = DesktopExecutor {
            supervisor: supervisor.clone(),
            component_store,
            registry,
            paths: paths.clone(),
            runtime: Arc::new(RuntimeIdentity::new(Backend::Metal, Some(bridge))),
            model_verification: Mutex::new(ModelVerification::default()),
        };
        let mut spec =
            generation_spec(input("a red paper kite in a blue sky"), &ready_sd15(), 42).unwrap();
        spec.model_display_name = "checkpoint reuse test".to_owned();
        spec.architecture = "stable-diffusion-xl".to_owned();
        spec.settings = SettingsSource {
            kind: SettingsKind::Family,
            id: "stable-diffusion-xl".to_owned(),
            revision: 2,
        };
        spec.model_sha256 = expected;
        spec.width = 768;
        spec.height = 512;
        spec.steps = 20;
        spec.loras = Some(Vec::new());
        if let Some(source) = std::env::var_os("DMS_SOURCE_IMAGE") {
            let source = PathBuf::from(source);
            let sha256 = file_sha256(&source).unwrap();
            fs::copy(
                &source,
                paths.source_images_dir.join(format!("{sha256}.png")),
            )
            .unwrap();
            spec.image_to_image = Some(ImageToImageSpec {
                source_sha256: sha256,
                strength: 0.75,
            });
        }

        let mut images = Vec::new();
        for run in 1..=2 {
            let mut job = completed_job(spec.clone());
            job.id = format!("checkpoint-reuse-{run}");
            let started = Instant::now();
            let mut first_step = None;
            let mut stages = Vec::new();
            let output = executor
                .execute(&job, &AtomicBool::new(false), &mut |update| {
                    if let GenerationUpdate::Stage(stage) = update {
                        stages.push((stage, started.elapsed().as_millis()));
                    }
                    if matches!(update, GenerationUpdate::Progress { step: 1.., .. })
                        && first_step.is_none()
                    {
                        first_step = Some(started.elapsed());
                    }
                })
                .unwrap();
            let mut names: Vec<_> = stages.iter().map(|(stage, _)| *stage).collect();
            // The desktop and worker both report the stage they expect next.
            names.dedup();
            assert_eq!(
                names,
                if run == 1 {
                    vec![
                        GenerationStage::CheckingModel,
                        GenerationStage::LoadingModel,
                        GenerationStage::Preparing,
                    ]
                } else {
                    vec![GenerationStage::Preparing]
                }
            );
            println!("DMS080_APP run={run} stages_ms={stages:?}");
            let hashes = executor.model_verification.lock().unwrap().hash_reads;
            assert_eq!(
                hashes, 1,
                "the second desktop job must not hash the checkpoint again"
            );
            assert_eq!(supervisor.resident_models().models.len(), 1);
            println!(
                "DMS080_APP run={run} first_step_ms={} total_ms={} checkpoint_hashes={hashes}",
                first_step.unwrap().as_millis(),
                started.elapsed().as_millis(),
            );
            images.push(read_saved_png(Path::new(&output)).pixels);
        }
        supervisor.unload_all().unwrap();
        let diagnostics = fs::read_to_string(log).unwrap();
        assert_eq!(diagnostics.matches("DMS052_FLASH_ATTN").count(), 1);
        assert_eq!(
            diagnostics
                .matches("DMS080_RESIDENCY context_reused=false")
                .count(),
            1
        );
        assert_eq!(
            diagnostics
                .matches("DMS080_RESIDENCY context_reused=true")
                .count(),
            1
        );
        assert_eq!(images[0], images[1]);
        println!("DMS080_APP evidence={}", directory.display());
    }

    #[test]
    fn combined_output_records_source_and_adapters_in_a_separate_version() {
        let mut spec = generation_spec(input("kite"), &ready_sd15(), 42).unwrap();
        spec.image_to_image = Some(ImageToImageSpec {
            source_sha256: "f".repeat(64),
            strength: 0.65,
        });
        for loras in [
            vec![SpecLora {
                display_name: "Style".to_owned(),
                sha256: "b".repeat(64),
                weight: -0.5,
            }],
            Vec::new(),
        ] {
            spec.loras = Some(loras.clone());
            let metadata = output_metadata(
                &completed_job(spec.clone()),
                RuntimeIdentity::new(Backend::Metal, None).info(),
                SystemTime::now(),
            );
            assert_eq!(
                metadata.version,
                gallery::IMAGE_TO_IMAGE_LORA_METADATA_VERSION
            );
            assert_eq!(metadata.loras.as_ref().unwrap().len(), loras.len());
            assert_eq!(metadata.image_to_image.unwrap().strength, 0.65);
        }
    }

    #[test]
    fn masked_outputs_record_adapters_and_explicit_empty_selections_without_losing_geometry() {
        let mut spec = generation_spec(input("kite"), &ready_sd15(), 42).unwrap();
        spec.image_to_image = Some(ImageToImageSpec {
            source_sha256: "f".repeat(64),
            strength: 0.65,
        });
        for area in [InpaintArea::WholeImage, InpaintArea::AroundMask] {
            let region = (area == InpaintArea::AroundMask).then_some(
                dmstudio_worker::inpaint::InpaintRegion {
                    x: 100,
                    y: 200,
                    width: 512,
                    height: 512,
                    source_width: 1024,
                    source_height: 1024,
                },
            );
            for content in [MaskedContent::Original, MaskedContent::Surroundings] {
                spec.inpainting = Some(InpaintingSpec {
                    mask_sha256: "c".repeat(64),
                    feather: 12,
                    placement: FeatherPlacement::AcrossBoundary,
                    area,
                    region,
                    content,
                });
                for loras in [
                    vec![SpecLora {
                        display_name: "Style".to_owned(),
                        sha256: "b".repeat(64),
                        weight: -0.5,
                    }],
                    Vec::new(),
                ] {
                    spec.loras = Some(loras.clone());
                    let metadata = output_metadata(
                        &completed_job(spec.clone()),
                        RuntimeIdentity::new(Backend::Metal, None).info(),
                        SystemTime::now(),
                    );
                    assert_eq!(metadata.version, gallery::INPAINTING_LORA_METADATA_VERSION);
                    assert_eq!(metadata.loras.as_ref().unwrap().len(), loras.len());
                    assert_eq!(
                        metadata.image_to_image.unwrap().source_sha256,
                        "f".repeat(64)
                    );
                    let mask = metadata.inpainting.unwrap();
                    assert_eq!(mask.mask_sha256, "c".repeat(64));
                    assert_eq!(mask.feather, 12);
                    assert_eq!(
                        mask.area == gallery::InpaintArea::AroundMask,
                        area == InpaintArea::AroundMask
                    );
                    assert_eq!(
                        mask.content == gallery::MaskedContent::Surroundings,
                        content == MaskedContent::Surroundings
                    );
                    assert_eq!(mask.context_box.is_some(), region.is_some());
                }
            }
        }
    }

    #[test]
    fn output_content_rating_includes_components_and_adapters() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../../tmp/dms020-ratings-tests")
            .join(format!(
                "{}-{}",
                std::process::id(),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
        fs::create_dir_all(&root).unwrap();
        let registry = Registry::open(root.join("registry.sqlite3")).unwrap();
        let mut spec = generation_spec(input("kite"), &ready_sd15(), 42).unwrap();
        spec.components = vec![SpecComponent {
            slot: ComponentSlot::Vae,
            sha256: "c".repeat(64),
        }];
        spec.loras = Some(vec![SpecLora {
            display_name: "Style".to_owned(),
            sha256: "b".repeat(64),
            weight: 1.0,
        }]);
        assert_eq!(
            job_content_rating(&registry, &spec).unwrap(),
            gallery::ContentRating::Unknown
        );
        registry
            .record_mature_civitai_model(&"b".repeat(64))
            .unwrap();
        assert!(matches!(
            job_content_rating(&registry, &spec).unwrap(),
            gallery::ContentRating::PotentialNsfw { .. }
        ));
        spec.loras = None;
        assert_eq!(
            job_content_rating(&registry, &spec).unwrap(),
            gallery::ContentRating::Unknown
        );
        registry
            .record_mature_civitai_model(&"c".repeat(64))
            .unwrap();
        assert!(matches!(
            job_content_rating(&registry, &spec).unwrap(),
            gallery::ContentRating::PotentialNsfw { .. }
        ));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn rerun_sources_reject_changed_images_and_missing_history() {
        struct Noop;
        impl GenerationExecutor for Noop {
            fn execute(
                &self,
                _: &GenerationJob,
                _: &AtomicBool,
                _: &mut dyn FnMut(GenerationUpdate),
            ) -> Result<String, WorkerError> {
                Err(WorkerError::Configuration("not used".to_owned()))
            }
        }

        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../../tmp/dms020-rerun-tests")
            .join(format!(
                "{}-{}",
                std::process::id(),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
        fs::create_dir_all(&root).unwrap();
        let mut spec = generation_spec(input("kite"), &ready_sd15(), 42).unwrap();
        spec.loras = Some(vec![SpecLora {
            display_name: "Style".to_owned(),
            sha256: "b".repeat(64),
            weight: 0.5,
        }]);
        let metadata = output_metadata(
            &completed_job(spec.clone()),
            RuntimeIdentity::new(Backend::Metal, None).info(),
            SystemTime::now(),
        );
        let image = root.join("source.png");
        gallery::save_png(&image, 1, 1, &[10, 20, 30], Some(&metadata)).unwrap();
        let queue = GenerationQueue::new(Noop, |_| {});
        let mut rerun = LoraRerun {
            source: LoraRerunSource::Gallery {
                id: "source.png".to_owned(),
                sha256: file_sha256(&image).unwrap(),
            },
            recorded_loras: vec![LoraSelection {
                sha256: "b".repeat(64),
                weight: 0.5,
            }],
            confirmation: None,
        };
        assert_eq!(
            rerun_recorded_loras(&rerun, &root, &queue).unwrap(),
            rerun.recorded_loras
        );
        gallery::save_png(&image, 1, 1, &[11, 20, 30], Some(&metadata)).unwrap();
        assert!(rerun_recorded_loras(&rerun, &root, &queue)
            .unwrap_err()
            .contains("source image changed"));

        rerun.source = LoraRerunSource::History {
            id: "missing".to_owned(),
        };
        assert!(rerun_recorded_loras(&rerun, &root, &queue)
            .unwrap_err()
            .contains("no longer in this session"));
        rerun.source = LoraRerunSource::History {
            id: queue.enqueue(spec).id,
        };
        assert_eq!(
            rerun_recorded_loras(&rerun, &root, &queue).unwrap(),
            rerun.recorded_loras
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn builds_a_job_spec_from_recipe_defaults_and_validated_overrides() {
        let ready = ready_sd15();
        let spec = generation_spec(input("  a red kite  "), &ready, 42).unwrap();
        assert_eq!(spec.prompt, "a red kite");
        assert_eq!(spec.negative_prompt, "blurry");
        assert_eq!((spec.width, spec.height, spec.steps), (512, 512, 20));
        assert_eq!(spec.cfg_scale, 7.0);
        assert_eq!(
            (spec.sampler, spec.scheduler),
            (Sampler::EulerA, Scheduler::Discrete)
        );
        assert_eq!(spec.seed, 42);
        assert_eq!(
            spec.settings,
            SettingsSource {
                kind: SettingsKind::Setup,
                id: "stable-diffusion-1-5".to_owned(),
                revision: 3,
            }
        );
        assert_eq!(spec.model_sha256, "a".repeat(64));
        assert!(spec.components.is_empty());

        let mut custom = input("kite");
        custom.settings.width = 768;
        custom.settings.sampler = AllowedCategory::Heun;
        custom.settings.scheduler = AllowedCategory::Karras;
        let spec = generation_spec(custom, &ready, MAX_SEED).unwrap();
        assert_eq!(
            (spec.width, spec.sampler, spec.scheduler),
            (768, Sampler::Heun, Scheduler::Karras)
        );
    }

    fn capability(rows: &[GenerationCapability], id: CapabilityKind) -> &GenerationCapability {
        rows.iter().find(|row| row.id == id).unwrap()
    }

    #[test]
    fn capabilities_are_pinned_by_the_setup_and_device_limits_are_separate() {
        let (mut model, _) = tests_support::ready_setup_models(&"a".repeat(64)).remove(0);
        model.architecture = "stable-diffusion-xl".to_owned();
        model.inpainting_only = true;
        let rows = model_capabilities(&model, true, true);
        assert_eq!(
            capability(&rows, CapabilityKind::TextToImage).status,
            CapabilityStatus::Unsupported
        );
        assert_eq!(
            capability(&rows, CapabilityKind::ImageToImage).status,
            CapabilityStatus::Unsupported
        );
        for id in [CapabilityKind::Inpainting, CapabilityKind::Lora] {
            let row = capability(&rows, id);
            assert_eq!(row.status, CapabilityStatus::Supported);
            assert!(row.device_reason.is_none());
        }
        // A device that cannot inpaint keeps the setup's capabilities and only
        // adds a device note.
        let rows = model_capabilities(&model, false, false);
        for id in [CapabilityKind::Inpainting, CapabilityKind::Lora] {
            let row = capability(&rows, id);
            assert_eq!(row.status, CapabilityStatus::Supported);
            assert!(row
                .device_reason
                .as_deref()
                .unwrap()
                .contains("Apple silicon"));
        }
        model.readiness = GenerationReadiness::Unavailable;
        model.message = Some(INPAINTING_PLATFORM_REASON.to_owned());
        let rows = model_capabilities(&model, false, false);
        assert_eq!(
            capability(&rows, CapabilityKind::Inpainting).status,
            CapabilityStatus::Supported
        );
    }

    #[test]
    fn editing_capabilities_follow_verified_stacks_before_download() {
        for (id, inpainting) in [
            ("moss-image-base", true),
            ("moss-image-sft", true),
            ("krea-2-turbo", true),
            ("qwen-image-2-1-turbo", false),
        ] {
            let bundled = super::super::bundled_recipe(id).unwrap();
            let (mut model, _) = tests_support::ready_setup_models("unused").remove(0);
            model.architecture = bundled.recipe.architecture.as_str().to_owned();
            model.readiness = GenerationReadiness::NeedsFiles;
            model.model_sha256 = None;
            model.components.clear();
            model.pinned_identity = recipe_pinned_identity(&bundled.recipe);
            let rows = model_capabilities(&model, false, false);
            let image = capability(&rows, CapabilityKind::ImageToImage);
            assert_eq!(image.status, CapabilityStatus::Supported);
            assert!(image.device_reason.is_some());
            let mask = capability(&rows, CapabilityKind::Inpainting);
            assert_eq!(mask.status == CapabilityStatus::Supported, inpainting);
            assert_eq!(mask.device_reason.is_some(), inpainting);
            let (sha, components) = model.pinned_identity.take().unwrap();
            model.readiness = GenerationReadiness::Ready;
            model.model_sha256 = Some(sha);
            model.components = components;
            assert_eq!(
                image_to_image_support(&model, true).supported,
                std::env::consts::ARCH == "aarch64"
            );
            model
                .components
                .iter_mut()
                .find(|component| component.slot == ComponentSlot::Vae)
                .unwrap()
                .sha256 = "a".repeat(64);
            let rows = model_capabilities(&model, true, true);
            for id in [CapabilityKind::ImageToImage, CapabilityKind::Inpainting] {
                assert_eq!(capability(&rows, id).status, CapabilityStatus::Unsupported);
            }
            assert!(!image_to_image_support(&model, true).supported);
        }
    }

    #[test]
    fn capabilities_do_not_change_when_files_are_missing() {
        let (mut ready, _) = tests_support::ready_setup_models(&"a".repeat(64)).remove(0);
        ready.pinned_identity = Some(("a".repeat(64), Vec::new()));
        let before_download = GenerationModel {
            readiness: GenerationReadiness::NeedsFiles,
            model_sha256: None,
            ..ready.clone()
        };
        let statuses = |model: &GenerationModel| {
            model_capabilities(model, true, true)
                .into_iter()
                .map(|row| (row.id, row.status))
                .collect::<Vec<_>>()
        };
        assert_eq!(statuses(&before_download), statuses(&ready));
        assert!(statuses(&before_download)
            .iter()
            .all(|(_, status)| *status == CapabilityStatus::Supported
                || *status == CapabilityStatus::Unsupported));
        assert_eq!(
            capability(
                &model_capabilities(&before_download, true, true),
                CapabilityKind::Inpainting
            )
            .status,
            CapabilityStatus::Supported
        );
        let mut moss = before_download.clone();
        moss.architecture = "moss-image".to_owned();
        let rows = model_capabilities(&moss, true, true);
        assert_eq!(
            capability(&rows, CapabilityKind::TextToImage).status,
            CapabilityStatus::Supported
        );
        for id in [CapabilityKind::ImageToImage, CapabilityKind::Inpainting] {
            assert_eq!(capability(&rows, id).status, CapabilityStatus::Unsupported);
        }
        let mut edit = before_download.clone();
        edit.architecture = "qwen-image-2-1".to_owned();
        edit.reference_image = true;
        let rows = model_capabilities(&edit, true, true);
        assert_eq!(
            capability(&rows, CapabilityKind::ReferenceEditing).status,
            CapabilityStatus::Supported
        );
        assert_eq!(
            capability(&rows, CapabilityKind::Lora).status,
            CapabilityStatus::Unsupported
        );
        assert!(!rows
            .iter()
            .any(|row| row.id == CapabilityKind::TransparentOutput));
        // Only an unpinned local file whose layout cannot be inspected is unknown.
        let mut unpinned = before_download;
        unpinned.layout_known = false;
        assert_eq!(
            capability(
                &model_capabilities(&unpinned, true, true),
                CapabilityKind::TextToImage
            )
            .status,
            CapabilityStatus::Unknown
        );
    }

    #[test]
    fn bundled_setups_report_capabilities_before_download() {
        let catalog = DetectionCatalog::bundled().unwrap();
        let (registry_root, _) = source_test_paths("capabilities-before-download");
        let app_paths = dmstudio_data::AppDataPaths::create(
            registry_root.join("data"),
            registry_root.join("cache"),
        )
        .unwrap();
        let registry = Registry::open(app_paths.registry_path()).unwrap();
        let store = ComponentStore::open(&app_paths, registry.clone()).unwrap();
        for bundled in bundled_recipes().unwrap() {
            let (model, _) =
                setup_readiness_with_inventory(&bundled.recipe, &catalog, &registry, &store, &[])
                    .unwrap();
            let rows = model_capabilities(&model, true, true);
            assert!(
                rows.iter()
                    .all(|row| row.status != CapabilityStatus::Unknown),
                "{} has unknown capabilities before download",
                bundled.recipe.id
            );
            let status = |id| capability(&rows, id).status;
            match bundled.recipe.id.as_str() {
                "stable-diffusion-xl-inpainting" => {
                    assert_eq!(
                        status(CapabilityKind::TextToImage),
                        CapabilityStatus::Unsupported
                    );
                    assert_eq!(
                        status(CapabilityKind::Inpainting),
                        CapabilityStatus::Supported
                    );
                }
                "stable-diffusion-xl" | "stable-diffusion-1-5" | "flux-1-schnell" => {
                    assert_eq!(
                        status(CapabilityKind::TextToImage),
                        CapabilityStatus::Supported
                    );
                    assert_eq!(
                        status(CapabilityKind::Inpainting),
                        CapabilityStatus::Supported
                    );
                }
                _ => {}
            }
        }
        fs::remove_dir_all(registry_root).ok();
    }

    #[test]
    fn capabilities_preserve_invalid_layouts_and_custom_setup_restrictions() {
        let (mut model, _) = tests_support::ready_setup_models(&"a".repeat(64)).remove(0);
        model.readiness = GenerationReadiness::Unavailable;
        model.message = Some("This setup's checkpoint layout is not supported.".to_owned());
        let rows = model_capabilities(&model, true, true);
        assert!(rows
            .iter()
            .all(|row| row.status == CapabilityStatus::Unsupported));
        assert!(rows[0]
            .reason
            .as_deref()
            .unwrap()
            .contains("layout is not supported"));
        model.readiness = GenerationReadiness::Ready;
        model.message = None;
        model.id = "custom:portrait:1".to_owned();
        let rows = model_capabilities(&model, true, true);
        let lora = capability(&rows, CapabilityKind::Lora);
        assert_eq!(lora.status, CapabilityStatus::Unsupported);
        assert!(lora.reason.as_deref().unwrap().contains("no adapter"));
        model.architecture = "qwen-image-2-1".to_owned();
        let rows = model_capabilities(&model, true, true);
        assert_eq!(
            capability(&rows, CapabilityKind::TransparentOutput).status,
            CapabilityStatus::Supported
        );
        let serialized = serde_json::to_value(&rows).unwrap();
        assert_eq!(serialized[0]["id"], "text-to-image");
        assert_eq!(serialized[0]["status"], "supported");
        assert!(serialized[0].get("deviceReason").is_none());
    }

    #[test]
    fn inpainting_platform_requires_apple_silicon_macos_and_metal() {
        assert!(inpainting_platform_supported("macos", "aarch64", "metal"));
        assert!(!inpainting_platform_supported("macos", "x86_64", "metal"));
        assert!(!inpainting_platform_supported("macos", "aarch64", "cuda"));
        assert!(!inpainting_platform_supported(
            "windows", "aarch64", "metal"
        ));
        assert_eq!(
            checkpoint_readiness(true, false),
            (
                GenerationReadiness::Unavailable,
                Some(INPAINTING_PLATFORM_REASON.to_owned())
            )
        );
        assert_eq!(
            checkpoint_readiness(true, true),
            (
                GenerationReadiness::Ready,
                Some("This checkpoint requires a painted mask.".to_owned())
            )
        );
        assert_eq!(
            checkpoint_readiness(false, false),
            (GenerationReadiness::Ready, None)
        );
    }

    #[test]
    fn inpainting_support_accepts_ready_families_and_requires_complete_component_slots() {
        assert!(inpainting_model_identity_supported(
            "stable-diffusion-1.5",
            dmstudio_resolver::VALIDATED_SD15_STANDARD_SHA256,
            &[],
        ));
        assert!(inpainting_model_identity_supported(
            "stable-diffusion-1.5",
            &"a".repeat(64),
            &[],
        ));
        assert!(inpainting_model_identity_supported(
            "stable-diffusion-xl",
            &"a".repeat(64),
            &[]
        ));
        assert!(!inpainting_model_identity_supported(
            "other",
            &"a".repeat(64),
            &[]
        ));
        assert!(!inpainting_model_identity_supported(
            "stable-diffusion-1.5",
            "invalid",
            &[]
        ));
        let components = vec![
            SpecComponent {
                slot: ComponentSlot::DiffusionModel,
                sha256: VALIDATED_FLUX_DIFFUSION_SHA256.to_owned(),
            },
            SpecComponent {
                slot: ComponentSlot::ClipL,
                sha256: VALIDATED_FLUX_CLIP_SHA256.to_owned(),
            },
            SpecComponent {
                slot: ComponentSlot::T5xxl,
                sha256: VALIDATED_FLUX_T5_SHA256.to_owned(),
            },
            SpecComponent {
                slot: ComponentSlot::Vae,
                sha256: VALIDATED_FLUX_VAE_SHA256.to_owned(),
            },
        ];
        assert!(inpainting_model_identity_supported(
            "flux.1",
            VALIDATED_FLUX_DIFFUSION_SHA256,
            &components,
        ));
        let mut changed = components.clone();
        changed[2].sha256 = "b".repeat(64);
        assert!(inpainting_model_identity_supported(
            "flux.1",
            VALIDATED_FLUX_DIFFUSION_SHA256,
            &changed,
        ));
        changed.pop();
        assert!(!inpainting_model_identity_supported(
            "flux.1",
            VALIDATED_FLUX_DIFFUSION_SHA256,
            &changed
        ));
        changed = components.clone();
        changed[0].sha256 = "b".repeat(64);
        assert!(!inpainting_model_identity_supported(
            "flux.1",
            VALIDATED_FLUX_DIFFUSION_SHA256,
            &changed
        ));
        changed = components.clone();
        changed.push(components[0].clone());
        assert!(!inpainting_model_identity_supported(
            "flux.1",
            VALIDATED_FLUX_DIFFUSION_SHA256,
            &changed,
        ));
    }

    #[test]
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    fn inpainting_requests_require_a_source_and_supported_model_with_or_without_loras() {
        let mut ready = ready_sd15();
        ready.model_sha256 = dmstudio_resolver::VALIDATED_SD15_STANDARD_SHA256.to_owned();
        let mut request = input("replace the sky");
        request.inpainting = Some(InpaintingSpec {
            mask_sha256: "b".repeat(64),
            feather: 8,
            placement: dmstudio_worker::protocol::FeatherPlacement::Inside,
            area: dmstudio_worker::inpaint::InpaintArea::WholeImage,
            region: None,
            content: MaskedContent::Original,
        });
        assert!(generation_spec(request.clone(), &ready, 1).is_err());
        request.image_to_image = Some(ImageToImageSpec {
            source_sha256: "c".repeat(64),
            strength: 0.75,
        });
        assert!(generation_spec(request.clone(), &ready, 1)
            .unwrap()
            .inpainting
            .is_some());
        let mut unplaced = request.clone();
        unplaced.inpainting.as_mut().unwrap().area = InpaintArea::AroundMask;
        assert!(generation_spec(unplaced, &ready, 1).is_err());
        request.loras = Some(vec![LoraSelection {
            sha256: "d".repeat(64),
            weight: 1.0,
        }]);
        assert!(generation_spec(request.clone(), &ready, 1).is_ok());
        request.loras = None;
        ready.model_sha256 = "a".repeat(64);
        assert!(generation_spec(request.clone(), &ready, 1).is_ok());
        ready.model_sha256 = "e".repeat(64);
        ready.inpainting_only = true;
        assert!(generation_spec(request.clone(), &ready, 1).is_ok());
        request.inpainting = None;
        assert!(generation_spec(request, &ready, 1).is_err());
    }

    #[test]
    fn around_mask_requests_get_a_context_area_and_the_native_generation_size() {
        let ready = ready_sd15();
        let geometry = MaskGeometry {
            source_width: 1080,
            source_height: 1920,
            painted: PaintedBounds {
                x: 718,
                y: 192,
                width: 135,
                height: 132,
            },
        };
        let mut request = input("a parrot eye");
        request.settings.width = 768;
        request.inpainting = Some(InpaintingSpec {
            mask_sha256: "b".repeat(64),
            feather: 25,
            placement: FeatherPlacement::Inside,
            area: InpaintArea::AroundMask,
            region: None,
            content: MaskedContent::Original,
        });
        assert!(apply_around_mask_region(&mut request.clone(), &ready, None).is_err());
        let mut around = request.clone();
        apply_around_mask_region(&mut around, &ready, Some(geometry)).unwrap();
        assert_eq!((around.settings.width, around.settings.height), (512, 512));
        let mut invalid_dimensions = request.clone();
        invalid_dimensions.settings.width = 0;
        invalid_dimensions.settings.height = u32::MAX;
        assert!(
            validate_generation_settings(&ready.options, &invalid_dimensions.settings).is_err()
        );
        apply_around_mask_region(&mut invalid_dimensions, &ready, Some(geometry)).unwrap();
        assert!(validate_generation_settings(&ready.options, &invalid_dimensions.settings).is_ok());
        assert_eq!(
            around.inpainting.as_ref().unwrap().region,
            Some(dmstudio_worker::inpaint::InpaintRegion {
                x: 583,
                y: 56,
                width: 405,
                height: 405,
                source_width: 1080,
                source_height: 1920,
            })
        );

        let mut whole = request.clone();
        whole.inpainting.as_mut().unwrap().area = InpaintArea::WholeImage;
        whole.inpainting.as_mut().unwrap().region = around.inpainting.as_ref().unwrap().region;
        apply_around_mask_region(&mut whole, &ready, Some(geometry)).unwrap();
        assert_eq!(whole.settings.width, 768);
        assert_eq!(whole.inpainting.as_ref().unwrap().region, None);

        let mut spec = generation_spec(input("kite"), &ready, 42).unwrap();
        spec.image_to_image = Some(ImageToImageSpec {
            source_sha256: "a".repeat(64),
            strength: 1.0,
        });
        spec.width = 512;
        spec.height = 512;
        spec.inpainting = around.inpainting.clone();
        let metadata = output_metadata(
            &completed_job(spec.clone()),
            RuntimeIdentity::new(Backend::Metal, None).info(),
            SystemTime::now(),
        );
        assert_eq!(metadata.version, gallery::AROUND_MASK_METADATA_VERSION);
        assert_eq!((metadata.width, metadata.height), (1080, 1920));
        let info = metadata.inpainting.as_ref().unwrap();
        assert_eq!(info.area, gallery::InpaintArea::AroundMask);
        assert_eq!(
            info.context_box,
            Some(gallery::ContextBox {
                x: 583,
                y: 56,
                width: 405,
                height: 405,
            })
        );
        assert_eq!(
            (info.generation_width, info.generation_height),
            (Some(512), Some(512))
        );
        assert!(gallery::save_png(
            &std::env::temp_dir().join(format!("dms-around-{}.png", std::process::id())),
            1,
            1,
            &[1, 2, 3],
            Some(&metadata),
        )
        .is_ok());

        spec.inpainting = whole.inpainting;
        let metadata = output_metadata(
            &completed_job(spec.clone()),
            RuntimeIdentity::new(Backend::Metal, None).info(),
            SystemTime::now(),
        );
        assert_eq!(metadata.version, gallery::INPAINTING_METADATA_VERSION);
        assert_eq!((metadata.width, metadata.height), (512, 512));

        spec.inpainting.as_mut().unwrap().content = MaskedContent::Surroundings;
        let metadata = output_metadata(
            &completed_job(spec),
            RuntimeIdentity::new(Backend::Metal, None).info(),
            SystemTime::now(),
        );
        assert_eq!(metadata.version, gallery::MASKED_CONTENT_METADATA_VERSION);
        assert_eq!(
            metadata.inpainting.as_ref().unwrap().content,
            gallery::MaskedContent::Surroundings
        );
        assert!(gallery::save_png(
            &std::env::temp_dir().join(format!("dms-filled-{}.png", std::process::id())),
            1,
            1,
            &[1, 2, 3],
            Some(&metadata),
        )
        .is_ok());
    }

    #[test]
    fn rejects_empty_prompts_oversized_inputs_bad_seeds_and_out_of_range_settings() {
        let ready = ready_sd15();
        assert!(generation_spec(input("   "), &ready, 1).is_err());
        assert!(generation_spec(input(&"x".repeat(MAX_PROMPT_CHARS + 1)), &ready, 1).is_err());
        assert!(generation_spec(input("kite"), &ready, MAX_SEED + 1).is_err());
        let mut too_wide = input("kite");
        too_wide.settings.width = 2048;
        assert!(generation_spec(too_wide, &ready, 1).is_err());
    }

    fn storage(name: &str) -> (PathBuf, Registry, ComponentStore) {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../../tmp/dms043-desktop-tests")
            .join(format!("{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let paths =
            dmstudio_data::AppDataPaths::create(root.join("data"), root.join("cache")).unwrap();
        let registry = Registry::open(paths.registry_path()).unwrap();
        let store = ComponentStore::open(&paths, registry.clone()).unwrap();
        (root, registry, store)
    }

    fn import_checkpoint(registry: &Registry, root: &Path, name: &str, header: &[u8]) -> String {
        let mut bytes = (header.len() as u64).to_le_bytes().to_vec();
        bytes.extend_from_slice(header);
        bytes.extend_from_slice(name.as_bytes());
        let path = root.join(name);
        fs::write(&path, &bytes).unwrap();
        let catalog = DetectionCatalog::bundled().unwrap();
        let outcome = super::super::detect_local_model_file(&path, &catalog).unwrap();
        let (status, architecture, role, confident, format) =
            super::super::local_detection_fields(&outcome);
        let sha256 = dmstudio_worker::supervisor::file_sha256(&path).unwrap();
        registry
            .register_local_import(&dmstudio_data::LocalImportRecord {
                display_name: name.to_owned(),
                architecture,
                status: status.to_owned(),
                source_path: path.to_str().unwrap().to_owned(),
                sha256: Some(sha256.clone()),
                format,
                size_bytes: bytes.len() as u64,
                detection_json: serde_json::to_string(&outcome).unwrap(),
                relative_path: None,
                role,
                confident,
            })
            .unwrap();
        sha256
    }

    const REALISTIC_VISION: &[u8] = include_bytes!(
        "../../../../crates/dmstudio-resolver/tests/fixtures/held-out/realistic-vision.header.json"
    );
    const SDXL_BASE: &[u8] = include_bytes!(
        "../../../../crates/dmstudio-resolver/tests/fixtures/held-out/sdxl-base.header.json"
    );

    #[test]
    fn setup_metadata_is_backward_compatible_bounded_and_persisted() {
        let (root, registry, store) = storage("setup-metadata");
        let hash = import_checkpoint(&registry, &root, "portrait.safetensors", REALISTIC_VISION);
        let template = setup_editor(&registry, &store)
            .unwrap()
            .templates
            .into_iter()
            .find(|template| template.model_id == file_id(&hash))
            .unwrap();
        let mut json = serde_json::to_value(&template.configuration).unwrap();
        json.as_object_mut().unwrap().remove("subtitle");
        json.as_object_mut().unwrap().remove("description");
        let mut configuration: CustomSetup = serde_json::from_value(json).unwrap();
        assert!(configuration.subtitle.is_empty());
        assert!(configuration.description.is_empty());
        configuration.subtitle = "Natural daylight portraits".to_owned();
        configuration.description = "A reusable portrait setup.".to_owned();
        configuration.validate(&template.options).unwrap();
        let saved = registry.save_setup(None, configuration.clone()).unwrap();
        let restored = registry
            .list_setups::<CustomSetup>()
            .unwrap()
            .into_iter()
            .find(|item| item.id == saved.id)
            .unwrap();
        assert_eq!(restored.configuration, configuration);
        configuration.subtitle = "x".repeat(161);
        assert!(configuration
            .validate(&template.options)
            .unwrap_err()
            .contains("subtitle"));
        configuration.subtitle.clear();
        configuration.description = "x".repeat(2001);
        assert!(configuration
            .validate(&template.options)
            .unwrap_err()
            .contains("description"));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn custom_setup_defaults_and_file_snapshots_are_independent_of_later_edits_and_deletion() {
        let (root, registry, store) = storage("custom-setup-snapshot");
        let hash = import_checkpoint(&registry, &root, "portrait.safetensors", REALISTIC_VISION);
        let editor = setup_editor(&registry, &store).unwrap();
        let mut configuration = editor
            .templates
            .into_iter()
            .find(|template| template.model_id == file_id(&hash))
            .unwrap()
            .configuration;
        configuration.name = "Portraits".to_owned();
        configuration.defaults.steps = 25;
        configuration.prompts = vec![SetupPrompt {
            name: "Quick portrait".to_owned(),
            prompt: "portrait in daylight".to_owned(),
            negative_prompt: "blur".to_owned(),
        }];
        let saved = registry.save_setup(None, configuration.clone()).unwrap();
        let inventory = present_local_components(&registry, &store).unwrap();
        let (model, ready) =
            custom_setup_readiness_with_inventory(&saved, &registry, &store, &inventory).unwrap();
        assert_eq!(model.readiness, GenerationReadiness::Ready);
        let ready = ready.unwrap();
        let request = GenerationInput {
            model_id: model.id.clone(),
            settings: configuration.defaults.clone(),
            ..input("portrait in daylight")
        };
        let spec = generation_spec(request, &ready, 42).unwrap();
        assert_eq!(spec.steps, 25);
        assert_eq!(spec.model_sha256, hash);
        configuration.defaults.steps = 30;
        configuration.name = "Edited".to_owned();
        let updated = registry
            .save_setup(Some((&saved.id, saved.revision)), configuration)
            .unwrap();
        assert!(!generation_models(&registry, &store)
            .unwrap()
            .iter()
            .any(|(item, _)| item.id == model.id));
        registry.delete_setup(&saved.id, updated.revision).unwrap();
        assert_eq!(spec.steps, 25);
        assert_eq!(spec.settings.revision, 1);
        assert_eq!(spec.model_display_name, "Portraits");
        assert!(model_file(&store, &registry, &hash).is_some());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn custom_setup_readiness_uses_size_but_generation_verifies_the_checksum() {
        let (root, registry, store) = storage("custom-setup-safety");
        let hash = import_checkpoint(&registry, &root, "portrait.safetensors", REALISTIC_VISION);
        let mut configuration = setup_editor(&registry, &store)
            .unwrap()
            .templates
            .into_iter()
            .find(|template| template.model_id == file_id(&hash))
            .unwrap()
            .configuration;
        configuration.loras.push(SetupLora {
            sha256: "b".repeat(64),
            weight: 1.0,
        });
        let mut saved = registry.save_setup(None, configuration).unwrap();
        let inventory = present_local_components(&registry, &store).unwrap();
        let (model, ready) =
            custom_setup_readiness_with_inventory(&saved, &registry, &store, &inventory).unwrap();
        assert!(ready.is_none());
        assert!(model.message.unwrap().contains("no verified compatibility"));
        saved.configuration.loras.clear();
        assert!(
            custom_setup_readiness_with_inventory(&saved, &registry, &store, &inventory)
                .unwrap()
                .1
                .is_some()
        );
        let path = root.join("portrait.safetensors");
        let mut bytes = fs::read(&path).unwrap();
        *bytes.last_mut().unwrap() ^= 1;
        fs::write(&path, bytes).unwrap();
        let (model, ready) =
            custom_setup_readiness_with_inventory(&saved, &registry, &store, &inventory).unwrap();
        assert_eq!(model.readiness, GenerationReadiness::Ready);
        assert!(ready.is_some());
        assert!(
            setup_editor(&registry, &store)
                .unwrap()
                .templates
                .iter()
                .find(|template| template.model_id == file_id(&hash))
                .unwrap()
                .files[0]
                .available
        );
        assert!(ModelVerification::new(registry.clone())
            .verify_with(&path, &hash, file_sha256)
            .is_err());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn recognized_files_are_ready_with_family_defaults_once_per_checksum() {
        let (root, registry, store) = storage("file-models");
        let fine_tune =
            import_checkpoint(&registry, &root, "Realistic.safetensors", REALISTIC_VISION);
        let duplicate = root.join("copy");
        fs::create_dir_all(&duplicate).unwrap();
        fs::copy(
            root.join("Realistic.safetensors"),
            duplicate.join("Realistic.safetensors"),
        )
        .unwrap();
        import_checkpoint(
            &registry,
            &duplicate,
            "Realistic.safetensors",
            REALISTIC_VISION,
        );
        let sdxl = import_checkpoint(&registry, &root, "sdxl.safetensors", SDXL_BASE);
        let other = import_checkpoint(&registry, &root, "another.safetensors", REALISTIC_VISION);
        let catalog = DetectionCatalog::bundled().unwrap();

        let models = file_models(&catalog, &registry, &store, &HashSet::new()).unwrap();
        let ids = models
            .iter()
            .map(|(model, _)| model.id.clone())
            .collect::<Vec<_>>();
        assert_eq!(ids, [file_id(&other), file_id(&fine_tune), file_id(&sdxl)]);
        let (sdxl_model, sdxl_ready) = &models[2];
        assert_eq!(sdxl_model.architecture, "stable-diffusion-xl");
        assert_eq!(sdxl_model.settings_name, "Stable Diffusion XL");
        assert_eq!(
            sdxl_ready.settings,
            SettingsSource {
                kind: SettingsKind::Family,
                id: "stable-diffusion-xl".to_owned(),
                revision: 2,
            }
        );
        let sdxl_options = sdxl_model.options.as_ref().unwrap();
        assert_eq!(
            (sdxl_options.defaults.width, sdxl_options.defaults.height),
            (1024, 1024)
        );
        assert_eq!(sdxl_options.presets.len(), 4);
        let (model, ready) = &models[1];
        assert_eq!(model.kind, GenerationModelKind::File);
        assert_eq!(model.readiness, GenerationReadiness::Ready);
        assert_eq!(model.settings_name, "Stable Diffusion 1.5");
        assert_eq!(model.architecture, "stable-diffusion-1.5");
        assert_eq!(model.options.as_ref().unwrap().defaults.width, 512);
        let expected = SettingsSource {
            kind: SettingsKind::Family,
            id: "stable-diffusion-1-5".to_owned(),
            revision: 1,
        };
        assert_eq!(ready.settings, expected);

        let spec = generation_spec(
            GenerationInput {
                model_id: model.id.clone(),
                prompt: "a lighthouse".to_owned(),
                negative_prompt: String::new(),
                settings: ready.options.defaults.clone(),
                seed: None,
                loras: None,
                image_to_image: None,
                inpainting: None,
                lora_confirmation: None,
                reference_image: None,
                lora_rerun: None,
            },
            ready,
            7,
        )
        .unwrap();
        assert_eq!(spec.settings, expected);
        assert_eq!(spec.model_sha256, fine_tune);
        assert_eq!(spec.model_display_name, "Realistic.safetensors");
        let json = serde_json::to_value(&spec).unwrap();
        assert_eq!(
            json["settings"],
            serde_json::json!({"kind": "family", "id": "stable-diffusion-1-5", "revision": 1})
        );

        // Files already used by a ready setup are listed only as that setup.
        let excluded = HashSet::from([fine_tune.clone()]);
        let models = file_models(&catalog, &registry, &store, &excluded).unwrap();
        assert_eq!(models.len(), 2);

        // A changed file is neither offered nor loaded.
        fs::write(root.join("another.safetensors"), b"changed").unwrap();
        let models = file_models(&catalog, &registry, &store, &excluded).unwrap();
        assert_eq!(
            models
                .iter()
                .map(|(model, _)| model.id.clone())
                .collect::<Vec<_>>(),
            [file_id(&sdxl)]
        );
        assert!(model_file(&store, &registry, &other).is_none());
        assert!(model_file(&store, &registry, &fine_tune).is_some());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn create_lists_setups_before_ready_files() {
        let (root, registry, store) = storage("all-models");
        let fine_tune = import_checkpoint(&registry, &root, "tune.safetensors", REALISTIC_VISION);
        let models = generation_models(&registry, &store).unwrap();
        let summary = models
            .iter()
            .map(|(model, ready)| (model.id.clone(), model.readiness, ready.is_some()))
            .collect::<Vec<_>>();
        assert_eq!(
            summary,
            [
                (
                    "setup:stable-diffusion-1-5".to_owned(),
                    GenerationReadiness::NeedsFiles,
                    false
                ),
                (
                    "setup:stable-diffusion-xl".to_owned(),
                    GenerationReadiness::NeedsFiles,
                    false
                ),
                (
                    "setup:flux-1-schnell".to_owned(),
                    GenerationReadiness::NeedsFiles,
                    false
                ),
                (
                    "setup:stable-diffusion-1-5-stickers".to_owned(),
                    GenerationReadiness::NeedsFiles,
                    false
                ),
                (
                    "setup:stable-diffusion-xl-pixel-art".to_owned(),
                    GenerationReadiness::NeedsFiles,
                    false
                ),
                (
                    "setup:stable-diffusion-xl-inpainting".to_owned(),
                    GenerationReadiness::NeedsFiles,
                    false
                ),
                (
                    "setup:moss-image-base".to_owned(),
                    GenerationReadiness::NeedsFiles,
                    false
                ),
                (
                    "setup:moss-image-sft".to_owned(),
                    GenerationReadiness::NeedsFiles,
                    false
                ),
                (
                    "setup:krea-2-raw".to_owned(),
                    GenerationReadiness::NeedsFiles,
                    false
                ),
                (
                    "setup:krea-2-turbo".to_owned(),
                    GenerationReadiness::NeedsFiles,
                    false
                ),
                (
                    "setup:qwen-image".to_owned(),
                    GenerationReadiness::NeedsFiles,
                    false
                ),
                (
                    "setup:qwen-image-2-1".to_owned(),
                    GenerationReadiness::NeedsFiles,
                    false
                ),
                (
                    "setup:qwen-image-2-1-turbo".to_owned(),
                    GenerationReadiness::NeedsFiles,
                    false
                ),
                (
                    "setup:qwen-image-2-1-edit".to_owned(),
                    GenerationReadiness::NeedsFiles,
                    false
                ),
                (
                    "setup:qwen-image-2-1-turbo-edit".to_owned(),
                    GenerationReadiness::NeedsFiles,
                    false
                ),
                (file_id(&fine_tune), GenerationReadiness::Ready, true),
            ]
        );
        let json = serde_json::to_value(&models.last().unwrap().0).unwrap();
        assert_eq!(json["kind"], "file");
        assert_eq!(json["modelSha256"], fine_tune);
        assert_eq!(json["settings"]["kind"], "family");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_dedicated_setup_requires_a_mask_and_rejects_other_variants() {
        for channels in [9, 8] {
            let (root, registry, store) = storage(&format!("inpainting-setup-{channels}"));
            let bundled = bundled_recipes()
                .unwrap()
                .into_iter()
                .find(|bundled| bundled.recipe.id == "stable-diffusion-xl-inpainting")
                .unwrap();
            let catalog = DetectionCatalog::bundled().unwrap();
            assert_eq!(
                bundled.recipe.status,
                dmstudio_resolver::RecipeStatus::Experimental
            );
            assert_eq!(bundled.recipe.license_hint.as_deref(), Some("openrail++"));
            let (missing, ready) =
                setup_readiness(&bundled.recipe, &catalog, &registry, &store).unwrap();
            assert_eq!(missing.readiness, GenerationReadiness::NeedsFiles);
            assert!(ready.is_none());
            assert_eq!(missing.weight_bytes, Some(6_938_069_944));
            let defaults = missing.options.unwrap().defaults;
            assert_eq!(
                (
                    defaults.width,
                    defaults.height,
                    defaults.steps,
                    defaults.cfg_scale
                ),
                (832, 1216, 20, 7.0)
            );
            assert_eq!(
                (defaults.sampler, defaults.scheduler),
                (AllowedCategory::EulerA, AllowedCategory::Normal)
            );
            let mut header: serde_json::Value = serde_json::from_slice(SDXL_BASE).unwrap();
            header["model.diffusion_model.input_blocks.0.0.weight"]["shape"][1] =
                serde_json::json!(channels);
            let header = serde_json::to_vec(&header).unwrap();
            let hash = import_checkpoint(&registry, &root, "inpaint.safetensors", &header);
            let stored = store
                .import_local_copy(&root.join("inpaint.safetensors"))
                .unwrap();
            let yaml = bundled
                .yaml
                .replace(
                    "fe1b97fe6544814eb6fc8ce53f04ad8d339ec6946b58b0afd566fcc47813fa8a",
                    &hash,
                )
                .replace(
                    "size_bytes: 6938069944",
                    &format!("size_bytes: {}", stored.size_bytes),
                );
            let recipe = dmstudio_resolver::parse_recipe(&yaml).unwrap();
            let revision = registry
                .register_recipe_revision(&recipe.id, recipe.revision, &yaml, "bundled")
                .unwrap();
            super::super::record_setup_component(
                &store,
                &revision,
                &recipe.dependencies[0],
                &stored,
            )
            .unwrap();
            let (model, ready) = setup_readiness(&recipe, &catalog, &registry, &store).unwrap();
            if channels == 8 {
                assert_eq!(model.readiness, GenerationReadiness::Unavailable);
                assert!(ready.is_none());
                assert!(model.message.unwrap().contains("layout is not supported"));
            } else {
                assert!(model.inpainting_only);
                if current_inpainting_backend_supported() {
                    let ready = ready.unwrap();
                    assert!(ready.inpainting_only);
                    assert!(!image_to_image_support(&model, true).supported);
                    assert!(generation_spec(
                        GenerationInput {
                            model_id: model.id,
                            prompt: "a black dress".to_owned(),
                            negative_prompt: String::new(),
                            settings: ready.options.defaults.clone(),
                            seed: Some(42),
                            loras: None,
                            image_to_image: None,
                            inpainting: None,
                            lora_confirmation: None,
                            reference_image: None,
                            lora_rerun: None,
                        },
                        &ready,
                        42,
                    )
                    .unwrap_err()
                    .contains("mask"));
                } else {
                    assert_eq!(model.readiness, GenerationReadiness::Unavailable);
                }
                let path = model_file(&store, &registry, &hash).unwrap();
                fs::write(path, b"broken checkpoint header").unwrap();
                let (model, ready) = setup_readiness(&recipe, &catalog, &registry, &store).unwrap();
                assert_eq!(model.readiness, GenerationReadiness::NeedsFiles);
                assert!(ready.is_none());
                assert!(model.message.unwrap().contains("Download this setup"));
            }
            fs::remove_dir_all(root).unwrap();
        }
    }

    #[test]
    fn the_sdxl_setup_is_ready_with_sdxl_presets_once_its_pinned_file_is_present() {
        let (root, registry, store) = storage("sdxl-setup");
        let bundled = bundled_recipes()
            .unwrap()
            .into_iter()
            .find(|bundled| bundled.recipe.id == "stable-diffusion-xl")
            .unwrap();
        assert_eq!(
            bundled.recipe.status,
            dmstudio_resolver::RecipeStatus::Experimental
        );
        assert_eq!(bundled.recipe.license_hint.as_deref(), Some("openrail++"));
        let catalog = DetectionCatalog::bundled().unwrap();

        let (model, ready) = setup_readiness(&bundled.recipe, &catalog, &registry, &store).unwrap();
        assert_eq!(model.readiness, GenerationReadiness::NeedsFiles);
        assert!(ready.is_none());
        assert_eq!(model.weight_bytes, Some(6_938_078_334));
        let options = model.options.unwrap();
        assert_eq!(
            (
                options.defaults.width,
                options.defaults.height,
                options.defaults.steps,
                options.defaults.cfg_scale,
                options.defaults.sampler,
                options.defaults.scheduler
            ),
            (
                1024,
                1024,
                20,
                7.0,
                AllowedCategory::EulerA,
                AllowedCategory::Normal
            )
        );
        assert_eq!(
            options
                .presets
                .iter()
                .map(|preset| (preset.width, preset.height))
                .collect::<Vec<_>>(),
            [(1024, 1024), (832, 1216), (1216, 832), (768, 768)]
        );

        // A stand-in file takes the place of the 6.9 GB pinned checkpoint.
        let original = root.join("sd_xl_base_1.0.safetensors");
        import_checkpoint(&registry, &root, "sd_xl_base_1.0.safetensors", SDXL_BASE);
        let stored = store.import_local_copy(&original).unwrap();
        let pinned = "31e35c80fc4829d14f90153f4c74cd59c90b779f6afe05a74cd6120b893f7e5b";
        let recipe =
            dmstudio_resolver::parse_recipe(&bundled.yaml.replace(pinned, &stored.sha256).replace(
                "size_bytes: 6938078334",
                &format!("size_bytes: {}", stored.size_bytes),
            ))
            .unwrap();
        let revision = registry
            .register_recipe_revision(&recipe.id, recipe.revision, bundled.yaml, "bundled")
            .unwrap();
        super::super::record_setup_component(&store, &revision, &recipe.dependencies[0], &stored)
            .unwrap();

        let (model, ready) = setup_readiness(&recipe, &catalog, &registry, &store).unwrap();
        assert_eq!(model.readiness, GenerationReadiness::Ready);
        let ready = ready.unwrap();
        assert_eq!(ready.architecture, "stable-diffusion-xl");
        assert_eq!(ready.model_sha256, stored.sha256);
        let mut portrait = ready.options.defaults.clone();
        (portrait.width, portrait.height) = (832, 1216);
        let spec = generation_spec(
            GenerationInput {
                model_id: model.id.clone(),
                prompt: "a lighthouse".to_owned(),
                negative_prompt: String::new(),
                settings: portrait.clone(),
                seed: Some(1),
                loras: None,
                image_to_image: None,
                inpainting: None,
                lora_confirmation: None,
                reference_image: None,
                lora_rerun: None,
            },
            &ready,
            1,
        )
        .unwrap();
        assert_eq!(
            (spec.settings.id.as_str(), spec.settings.revision),
            ("stable-diffusion-xl", 1)
        );
        for (width, height) in [(1600, 1024), (448, 1024), (1000, 1024)] {
            let mut invalid = portrait.clone();
            (invalid.width, invalid.height) = (width, height);
            assert!(
                validate_generation_settings(&ready.options, &invalid).is_err(),
                "{width}x{height}"
            );
        }
        fs::remove_dir_all(root).unwrap();
    }

    const FLUX_PINS: [(&str, &str, u64); 4] = [
        (
            "flux-schnell-diffusion-model",
            "098c424cfa97526d9227da984563ad1509298f7573458ed210cd5ba0220ab635",
            12_801_721_248,
        ),
        (
            "flux-clip-l",
            "660c6f5b1abae9dc498ac2d21e1347d2abdb0cf6c0c0c8576cd796491d9a6cdd",
            246_144_152,
        ),
        (
            "flux-t5-xxl",
            "6e480b09fae049a72d2a8c5fbccb8d3e92febeb233bbe9dfe7256958a9167635",
            9_787_841_024,
        ),
        (
            "flux-vae",
            "afc8e28272cd15db3919bacdb6918ce9c1ed22e96cb12c4d5ed0fba823529e38",
            335_304_388,
        ),
    ];

    /// The bundled FLUX.1 schnell recipe with stand-in files in place of its
    /// 23 GB of pinned components, keyed by requirement id.
    fn flux_stand_ins(
        root: &Path,
        store: &ComponentStore,
    ) -> (Recipe, Vec<(String, dmstudio_data::StoredComponent)>) {
        let bundled = bundled_recipes()
            .unwrap()
            .into_iter()
            .find(|bundled| bundled.recipe.id == "flux-1-schnell")
            .unwrap();
        let mut yaml = bundled.yaml.to_owned();
        let mut stored = Vec::new();
        for (id, sha256, size) in FLUX_PINS {
            let original = root.join(format!("{id}.bin"));
            fs::write(&original, format!("{id} stand-in")).unwrap();
            let component = store.import_local_copy(&original).unwrap();
            yaml = yaml.replace(sha256, &component.sha256).replace(
                &format!("size_bytes: {size}"),
                &format!("size_bytes: {}", component.size_bytes),
            );
            stored.push((id.to_owned(), component));
        }
        (dmstudio_resolver::parse_recipe(&yaml).unwrap(), stored)
    }

    fn record_flux_component(
        registry: &Registry,
        store: &ComponentStore,
        recipe: &Recipe,
        id: &str,
        stored: &dmstudio_data::StoredComponent,
    ) {
        let revision = registry
            .register_recipe_revision(&recipe.id, recipe.revision, "flux stand-in", "bundled")
            .unwrap();
        let requirement = recipe
            .dependencies
            .iter()
            .find(|requirement| requirement.id == id)
            .unwrap();
        super::super::record_setup_component(store, &revision, requirement, stored).unwrap();
    }

    #[test]
    fn a_lora_setup_is_ready_only_once_its_pinned_adapter_is_present() {
        let (root, registry, store) = storage("lora-setup");
        let bundled = bundled_recipes()
            .unwrap()
            .into_iter()
            .find(|bundled| bundled.recipe.id == "stable-diffusion-1-5-stickers")
            .unwrap();
        let catalog = DetectionCatalog::bundled().unwrap();
        let (model, ready) = setup_readiness(&bundled.recipe, &catalog, &registry, &store).unwrap();
        assert_eq!(model.readiness, GenerationReadiness::NeedsFiles);
        assert!(ready.is_none());
        let json = serde_json::to_value(&model).unwrap();
        assert_eq!(
            json["defaultLoras"],
            serde_json::json!([{
                "sha256": "62e9399054a33d791c84c646d3033d8e8d41494bedae12c30d7ba1f782f21ce6",
                "displayName": "StickersRedmond15Version-Stickers-Sticker.safetensors",
                "weight": 1.0
            }])
        );
        assert!(json["samplePrompts"][0]["prompt"]
            .as_str()
            .unwrap()
            .starts_with("Stickers, Sticker"));

        // Stand-ins replace the pinned checkpoint and adapter.
        let checkpoint = root.join("v1-5-pruned-emaonly.safetensors");
        import_checkpoint(
            &registry,
            &root,
            "v1-5-pruned-emaonly.safetensors",
            REALISTIC_VISION,
        );
        let stored = store.import_local_copy(&checkpoint).unwrap();
        let adapter = root.join("stickers.safetensors");
        fs::write(&adapter, b"adapter stand-in").unwrap();
        let adapter_sha = dmstudio_worker::supervisor::file_sha256(&adapter).unwrap();
        let yaml = bundled
            .yaml
            .replace(
                "6ce0161689b3853acaa03779ec93eafe75a02f4ced659bee03f50797806fa2fa",
                &stored.sha256,
            )
            .replace(
                "62e9399054a33d791c84c646d3033d8e8d41494bedae12c30d7ba1f782f21ce6",
                &adapter_sha,
            );
        let recipe = dmstudio_resolver::parse_recipe(&yaml).unwrap();
        let revision = registry
            .register_recipe_revision(&recipe.id, recipe.revision, bundled.yaml, "bundled")
            .unwrap();
        super::super::record_setup_component(&store, &revision, &recipe.dependencies[0], &stored)
            .unwrap();
        let (model, ready) = setup_readiness(&recipe, &catalog, &registry, &store).unwrap();
        assert_eq!(model.readiness, GenerationReadiness::NeedsFiles);
        assert!(ready.is_none());
        assert!(model
            .message
            .unwrap()
            .contains("Download this setup's files"));

        let register_adapter = || {
            registry
                .register_local_import(&dmstudio_data::LocalImportRecord {
                    display_name: "stickers.safetensors".to_owned(),
                    architecture: Some("stable-diffusion-1.5".to_owned()),
                    status: "detected".to_owned(),
                    source_path: adapter.to_str().unwrap().to_owned(),
                    sha256: Some(adapter_sha.clone()),
                    format: Some("safetensors".to_owned()),
                    size_bytes: fs::metadata(&adapter).unwrap().len(),
                    detection_json: "{}".to_owned(),
                    relative_path: None,
                    role: Some("lora".to_owned()),
                    confident: false,
                })
                .unwrap();
        };
        register_adapter();
        let (model, ready) = setup_readiness(&recipe, &catalog, &registry, &store).unwrap();
        assert_eq!(
            model.readiness,
            GenerationReadiness::Ready,
            "{:?}",
            model.message
        );
        let ready = ready.unwrap();
        assert_eq!(ready.model_sha256, stored.sha256);
        assert!(ready.components.is_empty());

        fs::remove_file(&adapter).unwrap();
        let (model, _) = setup_readiness(&recipe, &catalog, &registry, &store).unwrap();
        assert_eq!(model.readiness, GenerationReadiness::NeedsFiles);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn original_qwen_setup_declares_its_verified_component_stack() {
        let (root, registry, store) = storage("qwen-setup");
        let catalog = DetectionCatalog::bundled().unwrap();
        let bundled = bundled_recipes()
            .unwrap()
            .into_iter()
            .find(|bundled| bundled.recipe.id == "qwen-image")
            .expect("original Qwen setup is bundled");
        let (model, ready) = setup_readiness(&bundled.recipe, &catalog, &registry, &store).unwrap();
        assert_eq!(model.readiness, GenerationReadiness::NeedsFiles);
        assert!(ready.is_none());
        assert_eq!(
            bundled
                .recipe
                .dependencies
                .iter()
                .map(|requirement| requirement.slot().unwrap())
                .collect::<Vec<_>>(),
            [ModelSlot::DiffusionModel, ModelSlot::Llm, ModelSlot::Vae]
        );
        assert!(bundled
            .recipe
            .dependencies
            .iter()
            .all(|requirement| matches!(
                &requirement.source,
                Some(SourceReference::HuggingFace {
                    revision: Some(_),
                    sha256: Some(_),
                    ..
                })
            )));
        let defaults = model.options.unwrap().defaults;
        assert_eq!((defaults.steps, defaults.cfg_scale), (20, 2.5));
        assert_eq!(defaults.flow_shift, Some(3.0));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn qwen_21_setup_declares_its_verified_component_stack_and_flux_schedule() {
        let (root, registry, store) = storage("qwen-21-setup");
        let catalog = DetectionCatalog::bundled().unwrap();
        let bundled = bundled_recipes()
            .unwrap()
            .into_iter()
            .find(|bundled| bundled.recipe.id == "qwen-image-2-1")
            .expect("Qwen 2.1 setup is bundled");
        let (model, ready) = setup_readiness(&bundled.recipe, &catalog, &registry, &store).unwrap();
        assert_eq!(model.readiness, GenerationReadiness::NeedsFiles);
        assert!(ready.is_none());
        assert_eq!(
            bundled
                .recipe
                .dependencies
                .iter()
                .map(|requirement| requirement.slot().unwrap())
                .collect::<Vec<_>>(),
            [ModelSlot::DiffusionModel, ModelSlot::Llm, ModelSlot::Vae]
        );
        assert!(bundled
            .recipe
            .license_hint
            .as_deref()
            .unwrap()
            .contains("non-commercial research"));
        let defaults = model.options.unwrap().defaults;
        assert_eq!((defaults.steps, defaults.cfg_scale), (20, 6.0));
        assert_eq!(defaults.scheduler, dmstudio_resolver::AllowedCategory::Flux);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn qwen_21_turbo_setup_uses_its_fixed_eight_step_schedule() {
        let (root, registry, store) = storage("qwen-21-turbo-setup");
        let catalog = DetectionCatalog::bundled().unwrap();
        let bundled = bundled_recipes()
            .unwrap()
            .into_iter()
            .find(|bundled| bundled.recipe.id == "qwen-image-2-1-turbo")
            .expect("Qwen 2.1 Turbo setup is bundled");
        let (model, ready) = setup_readiness(&bundled.recipe, &catalog, &registry, &store).unwrap();
        assert_eq!(model.readiness, GenerationReadiness::NeedsFiles);
        assert!(ready.is_none());
        let defaults = model.options.unwrap().defaults;
        assert_eq!((defaults.steps, defaults.cfg_scale), (8, 1.0));
        assert_eq!(
            defaults.sigmas.unwrap(),
            [1.0, 0.978453, 0.95418, 0.926626, 0.89508, 0.845148, 0.704534, 0.414568, 0.0]
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn krea_setups_declare_their_pinned_stacks_and_variant_defaults() {
        let (root, registry, store) = storage("krea-setups");
        let catalog = DetectionCatalog::bundled().unwrap();
        let bundled = bundled_recipes().unwrap();
        for (id, steps, cfg) in [("krea-2-raw", 52, 3.5), ("krea-2-turbo", 8, 1.0)] {
            let recipe = &bundled
                .iter()
                .find(|bundled| bundled.recipe.id == id)
                .unwrap()
                .recipe;
            let (model, ready) = setup_readiness(recipe, &catalog, &registry, &store).unwrap();
            assert_eq!(model.readiness, GenerationReadiness::NeedsFiles);
            assert!(ready.is_none());
            assert_eq!(
                recipe
                    .dependencies
                    .iter()
                    .map(|requirement| requirement.slot().unwrap())
                    .collect::<Vec<_>>(),
                [ModelSlot::DiffusionModel, ModelSlot::Llm, ModelSlot::Vae]
            );
            let license = recipe.license_hint.as_deref().unwrap();
            assert!(license.contains("use and deployment restrictions"));
            assert!(!license.contains("save an authorized token"));
            assert!(recipe.gated_access.is_some());
            let defaults = model.options.unwrap().defaults;
            assert_eq!((defaults.steps, defaults.cfg_scale), (steps, cfg));
            assert_eq!(defaults.flow_shift, Some(1.15));
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn moss_setups_declare_the_verified_component_stack() {
        let (root, registry, store) = storage("moss-setups");
        let catalog = DetectionCatalog::bundled().unwrap();
        let bundled = bundled_recipes().unwrap();
        for id in ["moss-image-base", "moss-image-sft"] {
            let recipe = &bundled
                .iter()
                .find(|bundled| bundled.recipe.id == id)
                .expect("MOSS setup is bundled")
                .recipe;
            let (model, ready) = setup_readiness(recipe, &catalog, &registry, &store).unwrap();
            assert_eq!(model.readiness, GenerationReadiness::NeedsFiles);
            assert!(ready.is_none());
            assert_eq!(
                recipe
                    .dependencies
                    .iter()
                    .map(|requirement| requirement.slot().unwrap())
                    .collect::<Vec<_>>(),
                [
                    ModelSlot::DiffusionModel,
                    ModelSlot::Llm,
                    ModelSlot::Vae,
                    ModelSlot::Tokenizer
                ]
            );
            assert!(recipe.dependencies.iter().all(|requirement| matches!(
                &requirement.source,
                Some(SourceReference::HuggingFace {
                    revision: Some(_),
                    sha256: Some(_),
                    ..
                })
            )));
            let defaults = model.options.unwrap().defaults;
            assert_eq!((defaults.steps, defaults.cfg_scale), (20, 3.0));
            assert_eq!(defaults.flow_shift, Some(5.0));
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn the_flux_setup_reuses_exact_pinned_imports_without_setup_associations() {
        let (root, registry, store) = storage("flux-setup");
        let catalog = DetectionCatalog::bundled().unwrap();
        let bundled = bundled_recipes()
            .unwrap()
            .into_iter()
            .find(|bundled| bundled.recipe.id == "flux-1-schnell")
            .unwrap();
        assert_eq!(
            bundled.recipe.status,
            dmstudio_resolver::RecipeStatus::Experimental
        );
        assert_eq!(bundled.recipe.license_hint.as_deref(), Some("apache-2.0"));
        let (model, ready) = setup_readiness(&bundled.recipe, &catalog, &registry, &store).unwrap();
        assert_eq!(model.readiness, GenerationReadiness::NeedsFiles);
        assert!(ready.is_none());
        assert_eq!(model.weight_bytes, Some(23_171_010_812));
        let options = model.options.unwrap();
        assert_eq!(
            (
                options.defaults.width,
                options.defaults.height,
                options.defaults.steps,
                options.defaults.cfg_scale,
                options.defaults.sampler,
                options.defaults.scheduler
            ),
            (
                1024,
                1024,
                4,
                1.0,
                AllowedCategory::Euler,
                AllowedCategory::Normal
            )
        );
        assert_eq!(
            (options.cfg_scale.minimum, options.cfg_scale.maximum),
            (1.0, 1.0)
        );
        assert_eq!(
            options
                .presets
                .iter()
                .map(|preset| (preset.width, preset.height))
                .collect::<Vec<_>>(),
            [(1024, 1024), (832, 1216), (1216, 832), (768, 768)]
        );

        let (recipe, stored) = flux_stand_ins(&root, &store);
        for (id, component) in &stored {
            if id != "flux-t5-xxl" {
                record_flux_component(&registry, &store, &recipe, id, component);
            }
        }
        let (model, ready) = setup_readiness(&recipe, &catalog, &registry, &store).unwrap();
        assert_eq!(
            model.readiness,
            GenerationReadiness::Ready,
            "{:?}",
            model.message
        );
        let ready = ready.unwrap();
        let sha = |id: &str| {
            stored
                .iter()
                .find(|(stored_id, _)| stored_id == id)
                .unwrap()
                .1
                .sha256
                .clone()
        };
        assert_eq!(ready.architecture, "flux.1");
        assert_eq!(ready.model_sha256, sha("flux-schnell-diffusion-model"));
        assert_eq!(
            ready
                .components
                .iter()
                .map(|component| (component.slot, component.sha256.clone()))
                .collect::<Vec<_>>(),
            [
                (
                    ComponentSlot::DiffusionModel,
                    sha("flux-schnell-diffusion-model")
                ),
                (ComponentSlot::ClipL, sha("flux-clip-l")),
                (ComponentSlot::T5xxl, sha("flux-t5-xxl")),
                (ComponentSlot::Vae, sha("flux-vae")),
            ]
        );
        let spec = generation_spec(
            GenerationInput {
                model_id: model.id.clone(),
                prompt: "a lighthouse".to_owned(),
                negative_prompt: String::new(),
                settings: ready.options.defaults.clone(),
                seed: Some(1),
                loras: None,
                image_to_image: None,
                inpainting: None,
                lora_confirmation: None,
                reference_image: None,
                lora_rerun: None,
            },
            &ready,
            1,
        )
        .unwrap();
        assert_eq!(spec.components, ready.components);
        assert_eq!((spec.steps, spec.cfg_scale), (4, 1.0));
        let mut guided = ready.options.defaults.clone();
        guided.cfg_scale = 3.5;
        assert!(validate_generation_settings(&ready.options, &guided).is_err());

        let files = job_files(&store, &registry, &spec).unwrap();
        assert_eq!(files.0, None);
        assert_eq!(files.1.len(), 4);
        assert_eq!(files.1[2].slot, ComponentSlot::T5xxl);
        assert!(Path::new(&files.1[2].path).is_file());

        fs::remove_file(store.stored_component_path(&sha("flux-vae")).unwrap()).unwrap();
        let (model, _) = setup_readiness(&recipe, &catalog, &registry, &store).unwrap();
        assert_eq!(model.readiness, GenerationReadiness::NeedsFiles);
        assert!(model.message.unwrap().contains("VAE"));
        let error = job_files(&store, &registry, &spec).unwrap_err();
        assert!(error.contains("VAE") && error.contains("Models"), "{error}");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn multi_file_setups_missing_a_file_their_family_requires_cannot_generate() {
        let (root, registry, store) = storage("flux-incomplete");
        let catalog = DetectionCatalog::bundled().unwrap();
        let (mut recipe, stored) = flux_stand_ins(&root, &store);
        for (id, component) in &stored {
            record_flux_component(&registry, &store, &recipe, id, component);
        }
        recipe
            .dependencies
            .retain(|requirement| requirement.id != "flux-vae");
        let (model, ready) = setup_readiness(&recipe, &catalog, &registry, &store).unwrap();
        assert_eq!(model.readiness, GenerationReadiness::Unavailable);
        assert!(ready.is_none());
        assert!(model
            .message
            .unwrap()
            .contains("missing files its model family needs"));

        // A family without required components supports no multi-file setup.
        let (mut sdxl_bundle, _) = flux_stand_ins(&root, &store);
        sdxl_bundle.architecture = dmstudio_resolver::Architecture::StableDiffusionXl;
        let (model, ready) = setup_readiness(&sdxl_bundle, &catalog, &registry, &store).unwrap();
        assert_eq!(model.readiness, GenerationReadiness::Unavailable);
        assert!(ready.is_none());
        assert!(model.message.unwrap().contains("no multi-file setups"));
        fs::remove_dir_all(root).unwrap();
    }

    fn flux_spec() -> GenerationSpec {
        let mut spec = generation_spec(input("kite"), &ready_sd15(), 9).unwrap();
        spec.architecture = "flux.1".to_owned();
        spec.model_sha256 = "d".repeat(64);
        spec.components = [
            (ComponentSlot::DiffusionModel, "d"),
            (ComponentSlot::ClipL, "c"),
            (ComponentSlot::T5xxl, "e"),
            (ComponentSlot::Vae, "f"),
        ]
        .into_iter()
        .map(|(slot, digit)| SpecComponent {
            slot,
            sha256: digit.repeat(64),
        })
        .collect();
        spec
    }

    #[test]
    fn multi_file_jobs_send_components_instead_of_a_model_path() {
        let job = completed_job(flux_spec());
        let components = vec![ModelComponent {
            slot: ComponentSlot::DiffusionModel,
            path: "/m/flux.gguf".to_owned(),
        }];
        let request = generation_request(
            &job,
            (None, components.clone()),
            Path::new("/w/o.ppm"),
            Path::new("/w/p.ppm"),
        );
        assert!(request.model_path.is_empty());
        assert_eq!(request.components, components);
    }

    #[test]
    fn multi_file_outputs_record_every_component_by_role() {
        let job = completed_job(flux_spec());
        let runtime = RuntimeIdentity::new(Backend::Metal, None).info();
        let metadata = output_metadata(&job, runtime, UNIX_EPOCH);
        assert_eq!(
            metadata
                .model
                .components
                .iter()
                .map(|component| (component.role.as_str(), &component.sha256[..1]))
                .collect::<Vec<_>>(),
            [
                ("diffusion-model", "d"),
                ("text-encoder-clip-l", "c"),
                ("text-encoder-t5-xxl", "e"),
                ("vae", "f"),
            ]
        );
        assert_eq!(metadata.checkpoint_sha256(), None);
        let expected = "d".repeat(64);
        assert_eq!(metadata.model_sha256(), Some(expected.as_str()));
    }

    #[test]
    fn random_seeds_fit_in_thirty_two_bits() {
        assert!((0..100).map(|_| random_seed()).all(|seed| seed <= MAX_SEED));
    }

    #[test]
    fn generation_requests_use_job_settings_and_omit_empty_negative_prompts() {
        let mut ready = ready_sd15();
        ready.options.flow_shift = Some(dmstudio_resolver::NumericBounds {
            minimum: 1.0,
            maximum: 10.0,
        });
        ready.options.defaults.flow_shift = Some(3.0);
        ready.options.defaults.sigmas = Some(vec![1.0, 0.875, 0.5, 0.0]);
        let mut request_input = input("kite");
        request_input.settings.steps = 3;
        request_input.settings.flow_shift = Some(3.0);
        request_input.settings.sigmas = Some(vec![1.0, 0.875, 0.5, 0.0]);
        let spec = generation_spec(request_input, &ready, 9).unwrap();
        let job = GenerationJob {
            id: "gen-test-1".to_owned(),
            spec,
            update_sequence: 0,
            status: dmstudio_worker::queue::GenerationJobStatus::Running,
            step: 0,
            total_steps: 3,
            stage: None,
            preview_step: None,
            cancel_requested: false,
            output_path: None,
            failure: None,
            retry_of: None,
        };
        let request = generation_request(
            &job,
            (Some(PathBuf::from("/m.safetensors")), Vec::new()),
            Path::new("/w/o.ppm"),
            Path::new("/w/p.ppm"),
        );
        assert_eq!(request.seed, 9);
        assert_eq!(request.sampling.negative_prompt.as_deref(), Some("blurry"));
        assert_eq!(request.sampling.cfg_scale, Some(7.0));
        assert_eq!(request.sampling.flow_shift, Some(3.0));
        assert_eq!(request.sampling.sigmas, Some(vec![1.0, 0.875, 0.5, 0.0]));
        assert_eq!(request.preview_path.as_deref(), Some("/w/p.ppm"));
        assert!(request.fit_query.workload.is_none());
        assert_eq!(request.model_path, "/m.safetensors");
        assert!(request.components.is_empty());
        let metadata = output_metadata(
            &job,
            RuntimeIdentity::new(Backend::Metal, None).info(),
            UNIX_EPOCH,
        );
        assert_eq!(metadata.flow_shift, Some(3.0));
        assert_eq!(metadata.sigmas, Some(vec![1.0, 0.875, 0.5, 0.0]));

        let mut no_negative = job.clone();
        no_negative.spec.negative_prompt.clear();
        let request = generation_request(
            &no_negative,
            (Some(PathBuf::from("/m")), Vec::new()),
            Path::new("/o"),
            Path::new("/p"),
        );
        assert_eq!(request.sampling.negative_prompt, None);
    }

    #[test]
    fn resident_match_requires_same_files_without_cpu_offload() {
        let ready = ready_sd15();
        let job = completed_job(generation_spec(input("kite"), &ready, 9).unwrap());
        let component = |slot, path: &str| ModelComponent {
            slot,
            path: path.to_owned(),
        };
        let request = generation_request(
            &job,
            (
                None,
                vec![
                    component(ComponentSlot::DiffusionModel, "/unet"),
                    component(ComponentSlot::Vae, "/vae"),
                ],
            ),
            Path::new("/o"),
            Path::new("/p"),
        );
        let resident = ResidentModel {
            model_path: String::new(),
            components: vec![
                component(ComponentSlot::Vae, "/vae"),
                component(ComponentSlot::DiffusionModel, "/unet"),
            ],
            offload_to_cpu: false,
        };
        assert!(resident_matches(&resident, &request));
        assert!(!resident_matches(
            &ResidentModel {
                offload_to_cpu: true,
                ..resident.clone()
            },
            &request
        ));
        assert!(!resident_matches(
            &ResidentModel {
                components: vec![component(ComponentSlot::Vae, "/vae")],
                ..resident
            },
            &request
        ));
    }

    fn completed_job(spec: GenerationSpec) -> GenerationJob {
        GenerationJob {
            id: "gen-test-7".to_owned(),
            spec,
            update_sequence: 0,
            status: dmstudio_worker::queue::GenerationJobStatus::Running,
            step: 20,
            total_steps: 20,
            stage: None,
            preview_step: None,
            cancel_requested: false,
            output_path: None,
            failure: None,
            retry_of: None,
        }
    }

    #[test]
    fn job_sampling_names_match_the_job_ipc_contract() {
        for sampler in [
            Sampler::Euler,
            Sampler::EulerA,
            Sampler::Heun,
            Sampler::Dpmpp2m,
        ] {
            assert_eq!(
                serde_json::to_value(sampler).unwrap(),
                job_sampler_name(sampler)
            );
        }
        for scheduler in [
            Scheduler::Discrete,
            Scheduler::Karras,
            Scheduler::Exponential,
            Scheduler::SgmUniform,
        ] {
            assert_eq!(
                serde_json::to_value(scheduler).unwrap(),
                job_scheduler_name(scheduler)
            );
        }
    }

    #[test]
    fn saved_outputs_embed_the_job_settings_model_and_runtime() {
        let mut custom = input("a red kite");
        custom.settings.sampler = AllowedCategory::Heun;
        custom.settings.scheduler = AllowedCategory::Karras;
        let job = completed_job(generation_spec(custom, &ready_sd15(), 9).unwrap());
        let runtime = RuntimeInfo {
            name: RUNTIME_NAME.to_owned(),
            version: PINNED_RUNTIME_VERSION.to_owned(),
            backend: "metal".to_owned(),
            bridge_sha256: Some("b".repeat(64)),
        };
        let created = UNIX_EPOCH + std::time::Duration::from_millis(1_793_456_000_123);
        let metadata = output_metadata(&job, runtime.clone(), created);
        assert_eq!(metadata.schema, "dmstudio.generation");
        assert_eq!(metadata.version, 1);
        assert_eq!(metadata.app.name, "DM Studio");
        assert_eq!(metadata.app.version, env!("CARGO_PKG_VERSION"));
        assert_eq!(metadata.created_at_unix_ms, 1_793_456_000_123);
        assert_eq!(metadata.job_id, "gen-test-7");
        assert_eq!(metadata.model.display_name, "Stable Diffusion 1.5");
        assert_eq!(metadata.model.architecture, "stable-diffusion-1.5");
        let expected_sha = "a".repeat(64);
        assert_eq!(metadata.checkpoint_sha256(), Some(expected_sha.as_str()));
        assert_eq!(
            (
                metadata.settings.kind.as_str(),
                metadata.settings.id.as_str(),
                metadata.settings.revision
            ),
            ("setup", "stable-diffusion-1-5", 3)
        );
        assert_eq!(metadata.prompt, "a red kite");
        assert_eq!(metadata.negative_prompt, "blurry");
        assert_eq!(
            (metadata.width, metadata.height, metadata.steps),
            (512, 512, 20)
        );
        assert_eq!(metadata.cfg_scale, 7.0);
        assert_eq!(
            (metadata.sampler.as_str(), metadata.scheduler.as_str()),
            ("heun", "karras")
        );
        assert_eq!(metadata.seed, 9);
        assert_eq!(metadata.runtime, runtime);

        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../../tmp/dms027-desktop-tests")
            .join(format!("save-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let source = root.join("job.ppm");
        fs::write(&source, ppm(2, 1, &[1, 2, 3, 4, 5, 6])).unwrap();
        let saved = root.join("job.png");
        ppm_file_to_png(&source, &saved, Some(&metadata)).unwrap();
        assert_eq!(
            gallery::read_png_metadata(&saved).unwrap().1,
            gallery::MetadataState::Recorded {
                metadata: Box::new(metadata)
            }
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn verified_bundled_settings_name_the_runtime_this_build_pins() {
        let catalog = DetectionCatalog::bundled().unwrap();
        let verified = bundled_recipes()
            .unwrap()
            .into_iter()
            .map(|bundled| {
                (
                    bundled.recipe.generation.status,
                    bundled.recipe.runtime_compatibility,
                )
            })
            .chain(catalog.families.iter().map(|family| {
                (
                    family.generation.status,
                    family.runtime_compatibility.clone(),
                )
            }))
            .filter(|(status, _)| *status == dmstudio_resolver::GenerationStatus::Verified)
            .collect::<Vec<_>>();
        assert!(!verified.is_empty());
        for (_, compatibility) in verified {
            assert_eq!(compatibility.versions, [PINNED_RUNTIME_VERSION]);
        }
    }

    #[test]
    fn runtime_identity_hashes_the_bridge_and_notices_rebuilds() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../../tmp/dms027-desktop-tests")
            .join(format!("bridge-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let bridge = root.join("bridge.dylib");
        fs::write(&bridge, b"first").unwrap();
        let identity = RuntimeIdentity::new(Backend::Metal, Some(bridge.clone()));
        let first = identity.info();
        assert_eq!(first.name, "stable-diffusion.cpp");
        assert_eq!(first.version, PINNED_RUNTIME_VERSION);
        assert_eq!(first.backend, "metal");
        assert_eq!(
            first.bridge_sha256.as_deref(),
            Some(file_sha256(&bridge).unwrap().as_str())
        );
        fs::write(&bridge, b"second build").unwrap();
        assert_ne!(identity.info().bridge_sha256, first.bridge_sha256);
        fs::remove_file(&bridge).unwrap();
        assert_eq!(identity.info().bridge_sha256, None);
        assert_eq!(
            RuntimeIdentity::new(Backend::Cuda, None).info().backend,
            "cuda"
        );
        fs::remove_dir_all(root).unwrap();
    }
}
