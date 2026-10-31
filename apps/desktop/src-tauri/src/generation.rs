//! Tauri adapter for text-to-image generation: readiness, the job queue, and
//! output/preview images. Queue semantics live in `dmstudio_worker::queue`.

use super::{bundled_recipes, local_components, StorageState, API_VERSION};
use dmstudio_data::{ComponentStore, Registry};
use dmstudio_resolver::{
    generation_options, plan_catalog_dependencies, validate_generation_settings, AllowedCategory,
    DependencyPlanStatus, DependencyRole, GenerationOptions, GenerationSettings, Recipe,
};
use dmstudio_worker::protocol::{Sampler, SamplingOptions, Scheduler};
use dmstudio_worker::queue::{GenerationExecutor, GenerationJob, GenerationQueue, GenerationSpec};
use dmstudio_worker::supervisor::{
    GenerationRequest, GenerationUpdate, WorkerError, WorkerSupervisor,
};
use serde::{Deserialize, Serialize};
use std::collections::hash_map::RandomState;
use std::fs;
use std::hash::{BuildHasher, Hasher};
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use tauri::{AppHandle, Emitter, State};

pub const GENERATION_QUEUE_EVENT: &str = "generation-queue-changed";
const MAX_PROMPT_CHARS: usize = 2_000;
/// Seeds are limited to 32 bits so they round-trip exactly through JavaScript.
const MAX_SEED: u64 = u32::MAX as u64;

#[derive(Debug, Clone)]
pub struct GenerationPaths {
    /// Worker-owned PPM outputs and previews; cleared at launch.
    pub work_dir: PathBuf,
    /// Saved PNG outputs.
    pub outputs_dir: PathBuf,
}

impl GenerationPaths {
    pub fn create(data_dir: &Path, cache_dir: &Path) -> std::io::Result<Self> {
        let paths = Self {
            work_dir: cache_dir.join("generation"),
            outputs_dir: data_dir.join("outputs"),
        };
        if paths.work_dir.exists() {
            fs::remove_dir_all(&paths.work_dir)?;
        }
        fs::create_dir_all(&paths.work_dir)?;
        fs::create_dir_all(&paths.outputs_dir)?;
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

pub struct GenerationState {
    pub queue: GenerationQueue,
    pub paths: GenerationPaths,
}

impl GenerationState {
    pub fn new(
        app: AppHandle,
        supervisor: WorkerSupervisor,
        component_store: ComponentStore,
        registry: Registry,
        paths: GenerationPaths,
    ) -> Self {
        let executor = DesktopExecutor {
            supervisor,
            component_store,
            registry,
            paths: paths.clone(),
        };
        let queue = GenerationQueue::new(executor, move |job: &GenerationJob| {
            let _ = app.emit(GENERATION_QUEUE_EVENT, job);
        });
        Self { queue, paths }
    }
}

struct DesktopExecutor {
    supervisor: WorkerSupervisor,
    component_store: ComponentStore,
    registry: Registry,
    paths: GenerationPaths,
}

impl GenerationExecutor for DesktopExecutor {
    fn execute(
        &self,
        job: &GenerationJob,
        cancelled: &AtomicBool,
        on_update: &mut dyn FnMut(GenerationUpdate),
    ) -> Result<String, WorkerError> {
        // Resolve under the shared inventory lock so a concurrent removal cannot be
        // observed half-done. The lock is not held while generating: download
        // cleanup needs it exclusively, and a loaded model stays usable if its
        // file is removed later.
        let model_path = {
            let _inventory = self
                .component_store
                .inventory_lock()
                .map_err(|error| WorkerError::Configuration(error.to_string()))?;
            model_file(
                &self.component_store,
                &self.registry,
                &job.spec.model_sha256,
            )
        }
        .ok_or_else(|| {
            WorkerError::Configuration(
                "The model file is no longer on this device. Download it again from Models."
                    .to_owned(),
            )
        })?;
        let raw_output = self.paths.raw_output(&job.id);
        let preview = self.paths.preview(&job.id);
        let request = generation_request(job, &model_path, &raw_output, &preview);
        let result = self
            .supervisor
            .generate_with_updates(&request, cancelled, on_update)
            .and_then(|_| {
                let saved = self.paths.saved_output(&job.id);
                ppm_file_to_png(&raw_output, &saved)
                    .map_err(|error| {
                        WorkerError::Io(format!("cannot save the generated image: {error}"))
                    })
                    .map(|()| saved.to_string_lossy().into_owned())
            });
        let _ = fs::remove_file(&raw_output);
        let _ = fs::remove_file(&preview);
        result
    }
}

fn generation_request(
    job: &GenerationJob,
    model_path: &Path,
    raw_output: &Path,
    preview: &Path,
) -> GenerationRequest {
    let spec = &job.spec;
    GenerationRequest {
        job_id: job.id.clone(),
        model_path: model_path.to_string_lossy().into_owned(),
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
        },
        preview_path: Some(preview.to_string_lossy().into_owned()),
        hardware_key: None,
        fit_query: dmstudio_resolver::FitQuery {
            recipe_id: spec.recipe_id.clone(),
            quantization: None,
            width: spec.width,
            height: spec.height,
            workload: None,
        },
        offload_retry_profile: None,
    }
}

/// Finds a present, registered model file by checksum: a managed copy first,
/// then an import kept in its original location.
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
        .filter_map(|import| store.local_import_path(&import).ok())
        .find(|path| path.is_file())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GenerationReadiness {
    Ready,
    NeedsFiles,
    Unavailable,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GenerationModel {
    recipe_id: String,
    recipe_revision: u64,
    display_name: String,
    architecture: String,
    /// Combined size of every file the setup loads, for advisory fit estimates.
    weight_bytes: Option<u64>,
    readiness: GenerationReadiness,
    message: Option<String>,
    options: Option<GenerationOptions>,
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

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GenerationInput {
    recipe_id: String,
    prompt: String,
    negative_prompt: String,
    settings: GenerationSettings,
    /// `None` picks a random seed; the job records the seed actually used.
    seed: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GenerationImageKind {
    Output,
    Preview,
}

/// A ready recipe resolved to its single checkpoint file.
struct ReadyModel {
    recipe: Recipe,
    model_sha256: String,
}

fn model_readiness(
    recipe: &Recipe,
    storage: &StorageState,
) -> Result<(GenerationModel, Option<ReadyModel>), String> {
    let mut model = GenerationModel {
        recipe_id: recipe.id.clone(),
        recipe_revision: recipe.revision,
        display_name: recipe.display_name.clone(),
        architecture: recipe.architecture.as_str().to_owned(),
        weight_bytes: None,
        readiness: GenerationReadiness::Unavailable,
        message: None,
        options: None,
    };
    let options = match generation_options(recipe) {
        Ok(options) => options,
        Err(error) => {
            model.message = Some(error.to_string());
            return Ok((model, None));
        }
    };
    model.options = Some(options);
    let records = storage
        .registry
        .list_components()
        .map_err(|error| error.to_string())?;
    let plan = plan_catalog_dependencies(recipe, &local_components(records)?);
    model.weight_bytes = plan_weight_bytes(&plan);
    let checkpoint = match plan.components.as_slice() {
        [component] if component.role == DependencyRole::Checkpoint => component,
        _ => {
            model.message =
                Some("Setups with several model files can't generate in this version.".to_owned());
            return Ok((model, None));
        }
    };
    let present = checkpoint.local_sha256.as_deref().and_then(|sha| {
        model_file(&storage.component_store, &storage.registry, sha).map(|_| sha.to_owned())
    });
    match (plan.status, present) {
        (DependencyPlanStatus::Complete, Some(model_sha256)) => {
            model.readiness = GenerationReadiness::Ready;
            Ok((
                model,
                Some(ReadyModel {
                    recipe: recipe.clone(),
                    model_sha256,
                }),
            ))
        }
        _ => {
            model.readiness = GenerationReadiness::NeedsFiles;
            model.message =
                Some("Download this setup's files in Models before creating images.".to_owned());
            Ok((model, None))
        }
    }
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
pub fn get_generation_options(
    storage: State<'_, StorageState>,
    worker: State<'_, WorkerSupervisor>,
) -> Result<GenerationOptionsResponse, String> {
    let mut models = Vec::new();
    for bundled in bundled_recipes()? {
        models.push(model_readiness(&bundled.recipe, &storage)?.0);
    }
    Ok(GenerationOptionsResponse {
        api_version: API_VERSION,
        runtime: runtime_status(&worker),
        models,
    })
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

fn generation_spec(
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
    validate_generation_settings(&ready.recipe, &input.settings)
        .map_err(|error| error.to_string())?;
    let settings = input.settings;
    Ok(GenerationSpec {
        recipe_id: ready.recipe.id.clone(),
        recipe_revision: ready.recipe.revision,
        model_display_name: ready.recipe.display_name.clone(),
        model_sha256: ready.model_sha256.clone(),
        prompt: prompt.to_owned(),
        negative_prompt: input.negative_prompt.trim().to_owned(),
        width: settings.width,
        height: settings.height,
        steps: settings.steps,
        cfg_scale: settings.cfg_scale as f32,
        sampler: sampler(settings.sampler)?,
        scheduler: scheduler(settings.scheduler)?,
        seed: seed as i64,
    })
}

#[tauri::command]
pub fn enqueue_generation(
    input: GenerationInput,
    storage: State<'_, StorageState>,
    worker: State<'_, WorkerSupervisor>,
    generation: State<'_, GenerationState>,
) -> Result<GenerationJobResponse, String> {
    let runtime = runtime_status(&worker);
    if !runtime.available {
        return Err(format!(
            "{} {}",
            runtime.message.unwrap_or_default(),
            runtime.recovery.unwrap_or_default()
        ));
    }
    let recipe = bundled_recipes()?
        .into_iter()
        .find(|bundled| bundled.recipe.id == input.recipe_id)
        .ok_or_else(|| format!("Unknown model setup: {}", input.recipe_id))?
        .recipe;
    let (model, ready) = model_readiness(&recipe, &storage)?;
    let ready = ready.ok_or_else(|| {
        model
            .message
            .unwrap_or_else(|| "This model isn't ready to generate.".to_owned())
    })?;
    let seed = input.seed.unwrap_or_else(random_seed);
    let spec = generation_spec(input, &ready, seed)?;
    Ok(GenerationJobResponse {
        api_version: API_VERSION,
        job: generation.queue.enqueue(spec),
    })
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
            encode_png(&image).map_err(|error| error.to_string())?
        }
    };
    Ok(tauri::ipc::Response::new(bytes))
}

#[derive(Debug, PartialEq, Eq)]
struct RgbImage {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

/// Parses the worker's binary PPM (P6, maxval 255) output.
fn parse_ppm(bytes: &[u8]) -> Result<RgbImage, String> {
    let invalid = || "The image engine wrote an invalid image.".to_owned();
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
    })
}

fn encode_png(image: &RgbImage) -> Result<Vec<u8>, png::EncodingError> {
    let mut bytes = Vec::new();
    write_png(image, &mut bytes)?;
    Ok(bytes)
}

fn write_png(image: &RgbImage, writer: impl std::io::Write) -> Result<(), png::EncodingError> {
    let mut encoder = png::Encoder::new(writer, image.width, image.height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(&image.pixels)?;
    writer.finish()
}

/// Converts a worker PPM to a PNG, publishing it atomically.
fn ppm_file_to_png(source: &Path, destination: &Path) -> Result<(), String> {
    let image = parse_ppm(&fs::read(source).map_err(|error| error.to_string())?)?;
    let partial = destination.with_extension("png.partial");
    let file = fs::File::create(&partial).map_err(|error| error.to_string())?;
    write_png(&image, BufWriter::new(file)).map_err(|error| error.to_string())?;
    fs::rename(&partial, destination).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ppm(width: u32, height: u32, pixels: &[u8]) -> Vec<u8> {
        let mut bytes = format!("P6\n{width} {height}\n255\n").into_bytes();
        bytes.extend_from_slice(pixels);
        bytes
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
    fn converts_worker_output_to_a_decodable_png_and_removes_partials() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../../tmp/dms026-desktop-tests")
            .join(format!("png-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let source = root.join("job.ppm");
        let destination = root.join("job.png");
        let pixels: Vec<u8> = (0..4 * 3 * 3).map(|value| value as u8).collect();
        fs::write(&source, ppm(4, 3, &pixels)).unwrap();
        ppm_file_to_png(&source, &destination).unwrap();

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
        assert!(ppm_file_to_png(&source, &root.join("bad.png")).is_err());
        fs::remove_dir_all(root).unwrap();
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
        ReadyModel {
            recipe,
            model_sha256: "a".repeat(64),
        }
    }

    fn input(prompt: &str) -> GenerationInput {
        GenerationInput {
            recipe_id: "stable-diffusion-1-5".to_owned(),
            prompt: prompt.to_owned(),
            negative_prompt: "  blurry ".to_owned(),
            settings: generation_options(&ready_sd15().recipe).unwrap().defaults,
            seed: None,
        }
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
        assert_eq!(spec.recipe_revision, 2);
        assert_eq!(spec.model_sha256, "a".repeat(64));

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

    #[test]
    fn random_seeds_fit_in_thirty_two_bits() {
        assert!((0..100).map(|_| random_seed()).all(|seed| seed <= MAX_SEED));
    }

    #[test]
    fn generation_requests_use_job_settings_and_omit_empty_negative_prompts() {
        let ready = ready_sd15();
        let spec = generation_spec(input("kite"), &ready, 9).unwrap();
        let job = GenerationJob {
            id: "gen-test-1".to_owned(),
            spec,
            status: dmstudio_worker::queue::GenerationJobStatus::Running,
            step: 0,
            total_steps: 20,
            preview_step: None,
            cancel_requested: false,
            output_path: None,
            failure: None,
            retry_of: None,
        };
        let request = generation_request(
            &job,
            Path::new("/m.safetensors"),
            Path::new("/w/o.ppm"),
            Path::new("/w/p.ppm"),
        );
        assert_eq!(request.seed, 9);
        assert_eq!(request.sampling.negative_prompt.as_deref(), Some("blurry"));
        assert_eq!(request.sampling.cfg_scale, Some(7.0));
        assert_eq!(request.preview_path.as_deref(), Some("/w/p.ppm"));
        assert!(request.fit_query.workload.is_none());

        let mut no_negative = job.clone();
        no_negative.spec.negative_prompt.clear();
        let request = generation_request(
            &no_negative,
            Path::new("/m"),
            Path::new("/o"),
            Path::new("/p"),
        );
        assert_eq!(request.sampling.negative_prompt, None);
    }
}
