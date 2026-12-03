//! Native DMS-020 evidence through the desktop queue, worker, and Gallery.

use super::app_path_parity::{
    bridge_library, read_saved_png, test_artifacts, worker_executable, JOB_TIMEOUT,
};
use super::generation::{
    enqueue_job, generation_models, store_source_image, validate_retained_source_image,
    GenerationInput, GenerationPaths, GenerationState, LoraConfirmation, LoraSelection, ReadyModel,
    RuntimeIdentity,
};
use super::{
    bundled_recipes, civitai_download_spec, detect_import_file, detect_lora_header,
    register_downloaded_file, DetectionCatalog,
};
use dmstudio_data::gallery::{self, MetadataState};
use dmstudio_data::{
    AppDataPaths, CivitaiClient, CivitaiModelKind, ComponentStore, LocalImportRecord, Registry,
};
use dmstudio_resolver::{
    DependencyRole, GenerationSettings, LoraDetectionOutcome, RgbImage, SourceReference,
};
use dmstudio_worker::backend::Backend;
use dmstudio_worker::protocol::{SamplingOptions, WorkerLora};
use dmstudio_worker::queue::{GenerationJob, GenerationJobStatus, ImageToImageSpec};
use dmstudio_worker::supervisor::{
    file_sha256, GenerationRequest, WorkerConfig, WorkerError, WorkerSupervisor,
};
use std::fs;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

struct Harness {
    registry: Registry,
    store: ComponentStore,
    worker: WorkerSupervisor,
    generation: GenerationState,
    ready: ReadyModel,
    model_id: String,
    artifacts: PathBuf,
}

fn resource_guard_with_extra_disk(extra_bytes: u64) {
    let output = Command::new("df").args(["-Pk", "."]).output().unwrap();
    assert!(output.status.success(), "cannot check free disk space");
    let text = String::from_utf8(output.stdout).unwrap();
    let free_kib: u64 = text
        .lines()
        .nth(1)
        .and_then(|line| line.split_whitespace().nth(3))
        .expect("free disk space")
        .parse()
        .unwrap();
    assert!(
        free_kib.saturating_mul(1024) >= 5 * 1024 * 1024 * 1024 + extra_bytes,
        "the operation would leave less than 5 GiB free"
    );

    let output = Command::new("memory_pressure").output().unwrap();
    assert!(output.status.success(), "cannot check free memory");
    let text = String::from_utf8(output.stdout).unwrap();
    let free: u32 = text
        .lines()
        .find(|line| line.contains("System-wide memory free percentage"))
        .and_then(|line| line.split_whitespace().last())
        .and_then(|value| value.trim_end_matches('%').parse().ok())
        .expect("system-wide free memory percentage");
    assert!(free >= 15, "less than 15% system memory is free");
}

pub(super) fn resource_guard() {
    resource_guard_with_extra_disk(0);
}

pub(super) fn record_linked(
    registry: &Registry,
    catalog: &DetectionCatalog,
    path: &Path,
) -> String {
    let path = path.canonicalize().expect("resolve linked input");
    let file_name = path.file_name().unwrap().to_str().unwrap();
    let detection = detect_import_file(&path, file_name, catalog).expect("inspect input header");
    let (status, architecture, role, confident, format) = detection.fields();
    let sha256 = file_sha256(&path).expect("hash linked input");
    registry
        .register_local_import(&LocalImportRecord {
            display_name: file_name.to_owned(),
            architecture,
            status: status.to_owned(),
            source_path: path.to_str().unwrap().to_owned(),
            sha256: Some(sha256.clone()),
            format,
            size_bytes: fs::metadata(&path).unwrap().len(),
            detection_json: detection.json().unwrap(),
            relative_path: None,
            role,
            confident,
        })
        .unwrap();
    sha256
}

impl Harness {
    fn new(name: &str, recipe_id: &str, input_dir: &Path) -> Self {
        resource_guard();
        let artifacts = test_artifacts(name);
        assert!(!artifacts.exists(), "choose a fresh DMS_TEST_RUN_ID");
        let paths = AppDataPaths::create(artifacts.join("app-data"), artifacts.join("app-cache"))
            .expect("create isolated app data");
        let registry = Registry::open(paths.registry_path()).unwrap();
        let store = ComponentStore::open(&paths, registry.clone()).unwrap();
        let catalog = DetectionCatalog::bundled().unwrap();
        let bundled = bundled_recipes()
            .unwrap()
            .into_iter()
            .find(|entry| entry.recipe.id == recipe_id)
            .expect("bundled setup");
        let revision = registry
            .register_recipe_revision(recipe_id, bundled.recipe.revision, bundled.yaml, "bundled")
            .unwrap();
        for requirement in &bundled.recipe.dependencies {
            let Some(SourceReference::HuggingFace {
                file,
                sha256: Some(expected),
                ..
            }) = &requirement.source
            else {
                panic!("setup component has no pinned source");
            };
            let source = if input_dir.is_file() {
                input_dir.to_path_buf()
            } else {
                input_dir.join(file.rsplit('/').next().unwrap())
            };
            let actual = record_linked(&registry, &catalog, &source);
            assert_eq!(
                &actual,
                expected,
                "{} does not match the setup",
                source.display()
            );
            // A setup's adapter is registered like any local LoRA.
            if requirement.role == DependencyRole::Lora {
                continue;
            }
            registry
                .associate_recipe_component(
                    &revision,
                    &actual,
                    requirement.role.as_str(),
                    "verified",
                )
                .unwrap();
        }
        let model_id = format!("setup:{recipe_id}");
        let ready = generation_models(&registry, &store)
            .unwrap()
            .into_iter()
            .find(|(model, _)| model.id == model_id)
            .expect("setup is listed")
            .1
            .expect("setup is ready");
        let executable = worker_executable();
        let bridge = bridge_library();
        assert!(
            executable.is_file() && bridge.is_file(),
            "run `make native` first"
        );
        let backend = Backend::for_current_platform().unwrap();
        let runtime = RuntimeIdentity::new(backend, Some(bridge.clone()));
        let worker = WorkerSupervisor::new(WorkerConfig {
            executable,
            arguments: Vec::new(),
            environment: Vec::new(),
            bridge_library: Some(bridge),
            backend,
            startup_timeout: Duration::from_secs(10),
            request_timeout: Duration::from_secs(60 * 60),
            idle_ttl: Duration::from_secs(20 * 60),
        });
        let generation = GenerationState::new(
            worker.clone(),
            store.clone(),
            registry.clone(),
            GenerationPaths::create(paths.data_dir(), paths.cache_dir()).unwrap(),
            runtime,
            |_| {},
        );
        Self {
            registry,
            store,
            worker,
            generation,
            ready,
            model_id,
            artifacts,
        }
    }

    fn input(
        &self,
        prompt: &str,
        settings: GenerationSettings,
        loras: Option<Vec<LoraSelection>>,
    ) -> GenerationInput {
        GenerationInput {
            model_id: self.model_id.clone(),
            prompt: prompt.to_owned(),
            negative_prompt: String::new(),
            settings,
            seed: Some(42),
            lora_confirmation: loras.as_ref().map(|selections| LoraConfirmation {
                model_sha256: self.ready.model_sha256.clone(),
                components: self.ready.components.clone(),
                loras: selections.clone(),
            }),
            loras,
            image_to_image: None,
            inpainting: None,
            reference_image: None,
            lora_rerun: None,
        }
    }

    fn enqueue(&self, input: GenerationInput) -> GenerationJob {
        resource_guard();
        enqueue_job(
            input,
            &self.registry,
            &self.store,
            &self.worker,
            &self.generation.queue,
        )
        .expect("Create accepts the request")
    }

    fn wait(&self, id: &str) -> (GenerationJob, Duration, Option<u64>) {
        let start = Instant::now();
        let mut last_sample = None;
        let mut peak = None;
        loop {
            let job = self.generation.queue.get(id).expect("job stays listed");
            if job.status.is_finished() {
                return (job, start.elapsed(), peak);
            }
            assert!(start.elapsed() < JOB_TIMEOUT, "{id} timed out");
            if last_sample.is_none_or(|last: Instant| last.elapsed() >= Duration::from_secs(5)) {
                if let Some(pid) = worker_pid() {
                    if let Some(value) = footprint_bytes(pid) {
                        peak = Some(peak.unwrap_or(0).max(value));
                    }
                }
                last_sample = Some(Instant::now());
            }
            std::thread::sleep(Duration::from_millis(250));
        }
    }

    fn image(
        &self,
        label: &str,
        prompt: &str,
        settings: &GenerationSettings,
        loras: Option<Vec<LoraSelection>>,
    ) -> RgbImage {
        self.image_with_input(label, self.input(prompt, settings.clone(), loras))
    }

    fn image_with_input(&self, label: &str, input: GenerationInput) -> RgbImage {
        let prompt = input.prompt.clone();
        let width = input.settings.width;
        let height = input.settings.height;
        let loras = input.loras.clone();
        let image_to_image = input.image_to_image.clone();
        let job = self.enqueue(input);
        let (job, elapsed, peak) = self.wait(&job.id);
        assert_eq!(
            job.status,
            GenerationJobStatus::Completed,
            "{label}: {job:?}"
        );
        let path = PathBuf::from(job.output_path.as_ref().expect("saved PNG"));
        let image = read_saved_png(&path);
        assert_nonblank(&image, width, height);
        let (_, state) = gallery::read_png_metadata(&path).unwrap();
        let MetadataState::Recorded { metadata } = &state else {
            panic!("{label}: metadata was not recorded");
        };
        assert_eq!(metadata.prompt, prompt);
        assert_eq!(metadata.seed, 42);
        let version = match (&loras, &image_to_image) {
            (None, None) => gallery::METADATA_VERSION,
            (Some(_), None) => gallery::LORA_METADATA_VERSION,
            (None, Some(_)) => gallery::IMAGE_TO_IMAGE_METADATA_VERSION,
            (Some(_), Some(_)) => gallery::IMAGE_TO_IMAGE_LORA_METADATA_VERSION,
        };
        assert_eq!(metadata.version, version);
        let recorded = metadata.loras.as_ref().map(|items| {
            items
                .iter()
                .map(|item| LoraSelection {
                    sha256: item.sha256.clone(),
                    weight: item.weight,
                })
                .collect::<Vec<_>>()
        });
        assert_eq!(recorded, loras);
        assert_eq!(
            metadata
                .image_to_image
                .as_ref()
                .map(|image| ImageToImageSpec {
                    source_sha256: image.source_sha256.clone(),
                    strength: image.strength,
                }),
            image_to_image
        );
        let index = self
            .registry
            .list_gallery_index(&self.generation.paths.outputs_dir)
            .expect("list indexed outputs");
        let indexed = index
            .iter()
            .find(|entry| Some(entry.name.as_str()) == path.file_name().and_then(|n| n.to_str()))
            .expect("generated image is indexed");
        assert_eq!(indexed.metadata, state);
        println!(
            "DMS020 {label} elapsed_ms={} sampled_peak_footprint_bytes={peak:?} image={}",
            elapsed.as_millis(),
            path.display()
        );
        image
    }
}

fn worker_pid() -> Option<u32> {
    let output = Command::new("ps")
        .args(["-A", "-o", "pid=", "-o", "ppid=", "-o", "comm="])
        .output()
        .ok()?;
    let text = String::from_utf8(output.stdout).ok()?;
    text.lines().find_map(|line| {
        let mut fields = line.split_whitespace();
        let pid = fields.next()?.parse().ok()?;
        let parent: u32 = fields.next()?.parse().ok()?;
        let command = fields.next()?;
        (parent == std::process::id() && command.ends_with("dmstudio-inference-worker"))
            .then_some(pid)
    })
}

fn footprint_bytes(pid: u32) -> Option<u64> {
    let output = Command::new("footprint")
        .args(["-f", "bytes", "-p", &pid.to_string()])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8(output.stdout).ok()?;
    text.split_once("Footprint: ")?
        .1
        .split_whitespace()
        .next()?
        .parse()
        .ok()
}

pub(super) fn assert_nonblank(image: &RgbImage, width: u32, height: u32) {
    assert_eq!((image.width, image.height), (width, height));
    let luma = image
        .pixels
        .chunks_exact(3)
        .map(|pixel| {
            0.299 * f64::from(pixel[0]) + 0.587 * f64::from(pixel[1]) + 0.114 * f64::from(pixel[2])
        })
        .collect::<Vec<_>>();
    let mean = luma.iter().sum::<f64>() / luma.len() as f64;
    let variance = luma.iter().map(|value| (value - mean).powi(2)).sum::<f64>() / luma.len() as f64;
    assert!(
        mean > 8.0 && variance.sqrt() > 8.0,
        "blank image: mean={mean}, sd={}",
        variance.sqrt()
    );
}

pub(super) fn difference(first: &RgbImage, second: &RgbImage) -> f64 {
    assert_eq!((first.width, first.height), (second.width, second.height));
    first
        .pixels
        .iter()
        .zip(&second.pixels)
        .map(|(a, b)| f64::from(a.abs_diff(*b)))
        .sum::<f64>()
        / first.pixels.len() as f64
}

fn adapter_subset(
    source: &Path,
    destination: &Path,
    prefix: &str,
    rename: Option<(&str, &str)>,
    incompatible: bool,
) {
    let mut input = fs::File::open(source).unwrap();
    let mut length = [0; 8];
    input.read_exact(&mut length).unwrap();
    let header_len = u64::from_le_bytes(length);
    assert!(header_len <= 16 * 1024 * 1024);
    let mut header = vec![0; header_len as usize];
    input.read_exact(&mut header).unwrap();
    let parsed: serde_json::Value = serde_json::from_slice(&header).unwrap();
    let mut tensors = parsed
        .as_object()
        .unwrap()
        .iter()
        .filter(|(name, _)| name.starts_with(prefix))
        .map(|(name, tensor)| {
            let offsets = tensor["data_offsets"].as_array().unwrap();
            let start = offsets[0].as_u64().unwrap();
            let end = offsets[1].as_u64().unwrap();
            let name = rename
                .map(|(old, new)| name.replacen(old, new, 1))
                .unwrap_or_else(|| name.clone());
            (name, tensor.clone(), start, end)
        })
        .collect::<Vec<_>>();
    assert!(!tensors.is_empty(), "fixture did not match {prefix}");
    tensors.sort_by_key(|(_, _, start, _)| *start);
    let mut output_header = serde_json::Map::new();
    let mut offset = 0u64;
    for (name, tensor, start, end) in &mut tensors {
        let size = *end - *start;
        tensor["data_offsets"] = serde_json::json!([offset, offset + size]);
        if incompatible && name.ends_with(".lora_down.weight") {
            assert_eq!(tensor["shape"], serde_json::json!([128, 768]));
            tensor["shape"] = serde_json::json!([128, 384, 2]);
        }
        offset += size;
        output_header.insert(name.clone(), tensor.clone());
    }
    let mut json = serde_json::to_vec(&output_header).unwrap();
    json.resize((json.len() + 7) & !7, b' ');
    let mut output = fs::File::create(destination).unwrap();
    output
        .write_all(&(json.len() as u64).to_le_bytes())
        .unwrap();
    output.write_all(&json).unwrap();
    for (_, _, start, end) in tensors {
        input.seek(SeekFrom::Start(8 + header_len + start)).unwrap();
        let count =
            std::io::copy(&mut Read::by_ref(&mut input).take(end - start), &mut output).unwrap();
        assert_eq!(count, end - start);
    }
    output.sync_all().unwrap();
}

fn flip_last_byte(path: &Path) {
    let mut file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
        .unwrap();
    file.seek(SeekFrom::End(-1)).unwrap();
    let mut byte = [0];
    file.read_exact(&mut byte).unwrap();
    file.seek(SeekFrom::End(-1)).unwrap();
    file.write_all(&[byte[0] ^ 1]).unwrap();
    file.sync_all().unwrap();
}

fn wait_for_step(harness: &Harness, id: &str) -> u32 {
    let start = Instant::now();
    loop {
        let job = harness.generation.queue.get(id).unwrap();
        assert!(
            !job.status.is_finished(),
            "job finished before cancellation: {job:?}"
        );
        if job.status == GenerationJobStatus::Running && job.step > 0 {
            return worker_pid().expect("running generation has a worker");
        }
        assert!(start.elapsed() < JOB_TIMEOUT, "generation did not start");
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn exact_pair(name: &str, recipe: &str, directory: &Path, prompt: &str, size: u32) {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let adapter = root.join(format!(
        "tmp/dms020-lora-feasibility-20261106/models/{name}.safetensors"
    ));
    let harness = Harness::new(&format!("dms020-{name}-app-path"), recipe, directory);
    let sha256 = record_linked(
        &harness.registry,
        &DetectionCatalog::bundled().unwrap(),
        &adapter,
    );
    let mut settings = harness.ready.options.defaults.clone();
    settings.width = size;
    settings.height = size;
    let first = harness.image(&format!("{name}-baseline1"), prompt, &settings, None);
    let second = harness.image(&format!("{name}-baseline2"), prompt, &settings, None);
    let changed = harness.image(
        &format!("{name}-lora"),
        prompt,
        &settings,
        Some(vec![LoraSelection {
            sha256,
            weight: 1.0,
        }]),
    );
    let variation = difference(&first, &second);
    let effect = difference(&first, &changed);
    println!("DMS020 {name} baseline_variation={variation:.3} lora_effect={effect:.3}");
    assert!(effect >= 1.0 && effect >= 3.0 * variation);
}

fn image_and_lora_pair(name: &str, recipe: &str, model: &Path, prompt: &str, size: u32) {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let adapter = root.join(format!(
        "tmp/dms020-lora-feasibility-20261106/models/{name}.safetensors"
    ));
    let harness = Harness::new(&format!("dms063-lora-{name}-app-path"), recipe, model);
    let adapter_sha = record_linked(
        &harness.registry,
        &DetectionCatalog::bundled().unwrap(),
        &adapter,
    );
    let source = root.join("recipes/parity/stable-diffusion-1-5/defaults-portrait.png");
    let source_sha = file_sha256(&source).expect("hash source PNG");
    let retained = harness
        .generation
        .paths
        .source_images_dir
        .join(format!("{source_sha}.png"));
    fs::copy(&source, retained).expect("retain source PNG");

    let mut settings = harness.ready.options.defaults.clone();
    settings.width = size;
    settings.height = size;
    let selected = vec![LoraSelection {
        sha256: adapter_sha,
        weight: 1.0,
    }];
    let input = |strength: Option<f32>, loras: Option<Vec<LoraSelection>>| {
        let mut input = harness.input(prompt, settings.clone(), loras);
        input.image_to_image = strength.map(|strength| ImageToImageSpec {
            source_sha256: source_sha.clone(),
            strength,
        });
        input
    };

    let baseline = harness.image_with_input("image-baseline", input(Some(0.25), None));
    let repeat = harness.image_with_input("image-baseline-repeat", input(Some(0.25), None));
    let combined = harness.image_with_input(
        "image-lora-low-strength",
        input(Some(0.25), Some(selected.clone())),
    );
    let high_strength = harness.image_with_input(
        "image-lora-high-strength",
        input(Some(0.75), Some(selected.clone())),
    );
    let text_lora = harness.image_with_input("text-lora", input(None, Some(selected)));
    let variation = difference(&baseline, &repeat);
    let adapter_effect = difference(&baseline, &combined);
    let strength_effect = difference(&combined, &high_strength);
    let source_effect = difference(&combined, &text_lora);
    let high_vs_text = difference(&high_strength, &text_lora);
    println!(
        "DMS063 {name} baseline_variation={variation:.3} adapter_effect={adapter_effect:.3} strength_effect={strength_effect:.3} source_effect={source_effect:.3} high_strength_vs_text={high_vs_text:.3}"
    );
    for (label, effect) in [
        ("adapter", adapter_effect),
        ("strength", strength_effect),
        ("source", source_effect),
    ] {
        assert!(
            effect >= 1.0 && effect >= 3.0 * variation,
            "{name}: {label} effect {effect:.3} is not distinguishable from baseline variation {variation:.3}"
        );
    }

    if name == "sd15" {
        let empty = harness.image_with_input("image-empty-loras", input(Some(0.25), Some(vec![])));
        let empty_difference = difference(&baseline, &empty);
        assert!(
            empty_difference <= (3.0 * variation).max(1.0),
            "explicitly removing adapters changed the image-only output: {empty_difference:.3}"
        );
    }
}

#[test]
#[ignore = "requires `make native`, the pinned SD 1.5 checkpoint, and a supported GPU backend"]
fn normalized_jpeg_and_bmp_generate_and_rerun_through_the_app() {
    let model = PathBuf::from(std::env::var_os("DMS_SD_MODEL").expect("set DMS_SD_MODEL"));
    let harness = Harness::new(
        "dms063-source-formats-app-path",
        "stable-diffusion-1-5",
        &model,
    );
    let source = read_saved_png(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../../recipes/parity/stable-diffusion-1-5/defaults-portrait.png"),
    );
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 90)
        .encode(
            &source.pixels,
            source.width,
            source.height,
            image::ExtendedColorType::Rgb8,
        )
        .unwrap();
    let mut bmp = Vec::new();
    image::codecs::bmp::BmpEncoder::new(&mut bmp)
        .encode(
            &source.pixels,
            source.width,
            source.height,
            image::ExtendedColorType::Rgb8,
        )
        .unwrap();
    let prompt = "a portrait in a quiet garden, natural photograph";
    let mut settings = harness.ready.options.defaults.clone();
    settings.width = 512;
    settings.height = 512;
    let text = harness.image("source-formats-text", prompt, &settings, None);

    for (name, original) in [("source.jpg", jpeg), ("source.bmp", bmp)] {
        let path = harness.artifacts.join(name);
        fs::write(&path, &original).unwrap();
        let staged = store_source_image(&harness.generation.paths, &path).unwrap();
        let retained = harness
            .generation
            .paths
            .source_images_dir
            .join(format!("{}.png", staged.sha256));
        assert_ne!(staged.sha256, file_sha256(&path).unwrap());
        assert_eq!(fs::read(&path).unwrap(), original);
        assert_eq!(file_sha256(&retained).unwrap(), staged.sha256);
        validate_retained_source_image(&harness.generation.paths, &staged.sha256).unwrap();

        let image = ImageToImageSpec {
            source_sha256: staged.sha256.clone(),
            strength: 0.25,
        };
        let mut input = harness.input(prompt, settings.clone(), None);
        input.image_to_image = Some(image.clone());
        let first = harness.image_with_input(name, input);
        let index = harness
            .registry
            .list_gallery_index(&harness.generation.paths.outputs_dir)
            .unwrap();
        let metadata = index
            .iter()
            .find_map(|entry| match &entry.metadata {
                MetadataState::Recorded { metadata }
                    if metadata
                        .image_to_image
                        .as_ref()
                        .is_some_and(|source| source.source_sha256 == staged.sha256) =>
                {
                    Some(metadata)
                }
                _ => None,
            })
            .expect("Gallery indexes the normalized source identity");
        let models = generation_models(&harness.registry, &harness.store).unwrap();
        let (status, differences, rerun) =
            super::gallery::rerun_check(metadata, &models, &harness.generation.runtime.info());
        assert_eq!(
            status,
            super::gallery::RerunStatus::Ready,
            "{differences:?}"
        );
        let rerun = rerun.expect("Gallery prepares a re-run");
        assert_eq!(rerun.image_to_image, Some(image));
        let repeated = harness.image_with_input(&format!("{name}-rerun"), rerun);
        let source_effect = difference(&first, &text);
        let rerun_difference = difference(&first, &repeated);
        println!(
            "DMS063 {name} source_effect={source_effect:.3} rerun_difference={rerun_difference:.3}"
        );
        assert!(source_effect >= 1.0, "{name} did not influence the output");
        assert!(rerun_difference <= 1.0, "{name} re-run changed the output");
    }
}

#[test]
#[ignore = "requires `make native`, DMS_SD_MODEL, and the DMS-020 SD 1.5 adapter"]
fn sd15_image_and_lora_change_images_through_the_app() {
    let model = PathBuf::from(std::env::var_os("DMS_SD_MODEL").expect("set DMS_SD_MODEL"));
    image_and_lora_pair(
        "sd15",
        "stable-diffusion-1-5",
        &model,
        "sms landscape, evening sky over a quiet city, cinematic diary illustration",
        512,
    );
}

#[test]
#[ignore = "requires `make native`, DMS_SDXL_MODEL, and the DMS-020 SDXL adapter"]
fn sdxl_image_and_lora_change_images_through_the_app() {
    let model = PathBuf::from(std::env::var_os("DMS_SDXL_MODEL").expect("set DMS_SDXL_MODEL"));
    image_and_lora_pair(
        "sdxl",
        "stable-diffusion-xl",
        &model,
        "A ceramic teapot on a wooden table beside a sunlit window, natural photograph",
        768,
    );
}

#[test]
#[ignore = "requires `make native`, DMS_FLUX_DIR, and the DMS-020 FLUX adapter"]
fn flux_image_and_lora_change_images_through_the_app() {
    let model = PathBuf::from(std::env::var_os("DMS_FLUX_DIR").expect("set DMS_FLUX_DIR"));
    image_and_lora_pair(
        "flux",
        "flux-1-schnell",
        &model,
        "3dgen, intricate mechanical gear assembly on a metal plate, isolated on a white background",
        768,
    );
}

#[test]
#[ignore = "requires `make native`, the pinned SD 1.5 setup, and its DMS-020 adapter"]
fn sd15_pair_changes_images_through_the_app() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
    exact_pair(
        "sd15",
        "stable-diffusion-1-5",
        &root.join("tmp/dms021-sd15.safetensors"),
        "sms landscape, evening sky over a quiet city, cinematic diary illustration",
        512,
    );
}

#[test]
#[ignore = "requires `make native`, the pinned SDXL setup, and its DMS-020 adapter"]
fn sdxl_pair_changes_images_through_the_app() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
    exact_pair(
        "sdxl",
        "stable-diffusion-xl",
        &root.join("tmp/dms039"),
        "A ceramic teapot on a wooden table beside a sunlit window, natural photograph",
        768,
    );
}

#[test]
#[ignore = "requires `make native`, the pinned FLUX setup, and its DMS-020 adapter"]
fn flux_pair_changes_images_through_the_app() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
    exact_pair(
        "flux",
        "flux-1-schnell",
        &root.join("tmp/dms040"),
        "3dgen, intricate mechanical gear assembly on a metal plate, isolated on a white background",
        768,
    );
}

#[test]
#[ignore = "requires `make native`, the pinned SD 1.5 setup, and its DMS-020 adapter"]
fn text_encoder_failures_cancellation_and_retry_through_the_app() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let source = root.join("tmp/dms020-lora-feasibility-20261106/models/sd15.safetensors");
    let model = root.join("tmp/dms021-sd15.safetensors");
    let harness = Harness::new("dms020-recovery", "stable-diffusion-1-5", &model);
    resource_guard_with_extra_disk(fs::metadata(&source).unwrap().len());
    let text_path = harness.artifacts.join("text-only.safetensors");
    let single_path = harness.artifacts.join("single-pair.safetensors");
    let missing_path = harness.artifacts.join("missing-pair.safetensors");
    let no_match_path = harness.artifacts.join("no-match.safetensors");
    let incompatible_path = harness.artifacts.join("incompatible.safetensors");
    let single_prefix = "lora_te_text_model_encoder_layers_0_mlp_fc1";
    adapter_subset(&source, &text_path, "lora_te_", None, false);
    adapter_subset(&source, &single_path, single_prefix, None, false);
    adapter_subset(
        &source,
        &no_match_path,
        single_prefix,
        Some((
            "lora_te_text_model_encoder_layers_0_",
            "lora_te_text_model_encoder_layers_999_",
        )),
        false,
    );
    adapter_subset(&source, &incompatible_path, single_prefix, None, true);
    let catalog = DetectionCatalog::bundled().unwrap();
    let text_hash = record_linked(&harness.registry, &catalog, &text_path);
    let single_hash = record_linked(&harness.registry, &catalog, &single_path);
    let no_match_hash = record_linked(&harness.registry, &catalog, &no_match_path);
    let incompatible_hash = record_linked(&harness.registry, &catalog, &incompatible_path);
    let original_hash = record_linked(&harness.registry, &catalog, &source);
    let selected = |sha256: &str| {
        Some(vec![LoraSelection {
            sha256: sha256.to_owned(),
            weight: 1.0,
        }])
    };
    let prompt = "sms landscape, evening sky over a quiet city, cinematic diary illustration";
    let settings = harness.ready.options.defaults.clone();

    let base = harness.image("text-only-base", prompt, &settings, None);
    let repeat = harness.image("text-only-base-repeat", prompt, &settings, None);
    let text = harness.image("text-only-lora", prompt, &settings, selected(&text_hash));
    let variation = difference(&base, &repeat);
    let effect = difference(&base, &text);
    println!("DMS020 text-only baseline_variation={variation:.3} lora_effect={effect:.3}");
    assert!(effect >= 1.0 && effect >= 3.0 * variation);

    for (label, hash) in [
        ("no-match", &no_match_hash),
        ("incompatible", &incompatible_hash),
    ] {
        let job = harness.enqueue(harness.input(prompt, settings.clone(), selected(hash)));
        let (finished, elapsed, _) = harness.wait(&job.id);
        assert_eq!(
            finished.status,
            GenerationJobStatus::Failed,
            "{label}: {finished:?}"
        );
        assert_eq!(
            finished
                .failure
                .as_ref()
                .map(|failure| failure.code.as_str()),
            Some("lora_failed"),
            "{label}: {:?}",
            finished.failure
        );
        assert!(finished.output_path.is_none());
        println!(
            "DMS020 {label} failed_as_expected elapsed_ms={}",
            elapsed.as_millis()
        );
    }

    let corrupt = harness.artifacts.join("corrupt.safetensors");
    fs::write(&corrupt, b"not a SafeTensors adapter").unwrap();
    let request = GenerationRequest {
        job_id: "corrupt".to_owned(),
        model_path: model.to_string_lossy().into_owned(),
        output_path: harness
            .artifacts
            .join("corrupt.ppm")
            .to_string_lossy()
            .into_owned(),
        prompt: prompt.to_owned(),
        width: settings.width,
        height: settings.height,
        steps: settings.steps,
        seed: 42,
        sampling: SamplingOptions::default(),
        preview_path: None,
        hardware_key: None,
        fit_query: dmstudio_resolver::FitQuery {
            recipe_id: "stable-diffusion-1-5".to_owned(),
            quantization: None,
            width: settings.width,
            height: settings.height,
            workload: None,
        },
        offload_retry_profile: None,
        components: Vec::new(),
    };
    let error = harness
        .worker
        .generate_with_loras_and_updates(
            &request,
            &[WorkerLora {
                path: corrupt.to_string_lossy().into_owned(),
                sha256: file_sha256(&corrupt).unwrap(),
                weight: 1.0,
            }],
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap_err();
    assert!(
        matches!(error, WorkerError::JobFailed { ref code, .. } if code == "lora_failed"),
        "{error}"
    );
    assert!(!Path::new(&request.output_path).exists());
    println!("DMS020 corrupt failed_as_expected");

    let active = harness.enqueue(harness.input(prompt, settings.clone(), selected(&original_hash)));
    let pid = wait_for_step(&harness, &active.id);
    let missing = harness.enqueue(harness.input(prompt, settings.clone(), selected(&single_hash)));
    let changed = harness.enqueue(harness.input(prompt, settings.clone(), selected(&text_hash)));
    assert_eq!(missing.status, GenerationJobStatus::Queued);
    assert_eq!(changed.status, GenerationJobStatus::Queued);
    fs::rename(&single_path, &missing_path).unwrap();
    flip_last_byte(&text_path);
    harness.generation.queue.cancel(&active.id).unwrap();
    let (cancelled, _, _) = harness.wait(&active.id);
    assert_eq!(cancelled.status, GenerationJobStatus::Cancelled);
    let (missing_result, _, _) = harness.wait(&missing.id);
    let (changed_result, _, _) = harness.wait(&changed.id);
    assert_eq!(missing_result.status, GenerationJobStatus::Failed);
    assert!(missing_result
        .failure
        .as_ref()
        .unwrap()
        .details
        .contains("missing or changed"));
    assert_eq!(changed_result.status, GenerationJobStatus::Failed);
    assert_eq!(changed_result.failure.as_ref().unwrap().code, "lora_failed");
    assert!(missing_result.output_path.is_none() && changed_result.output_path.is_none());
    println!("DMS020 cancelled_worker={pid} missing_and_changed_failed_as_expected");

    fs::rename(&missing_path, &single_path).unwrap();
    flip_last_byte(&text_path);
    for original in [&missing, &changed, &active] {
        resource_guard();
        let retry = harness.generation.queue.retry(&original.id).unwrap();
        assert_eq!(retry.retry_of.as_deref(), Some(original.id.as_str()));
        assert_eq!(retry.spec.loras, original.spec.loras);
        let (completed, elapsed, _) = harness.wait(&retry.id);
        assert_eq!(
            completed.status,
            GenerationJobStatus::Completed,
            "{completed:?}"
        );
        let path = PathBuf::from(completed.output_path.unwrap());
        let image = read_saved_png(&path);
        assert_nonblank(&image, settings.width, settings.height);
        let (_, metadata) = gallery::read_png_metadata(&path).unwrap();
        assert!(
            matches!(metadata, MetadataState::Recorded { metadata } if metadata.loras.is_some())
        );
        println!(
            "DMS020 retry_of={} elapsed_ms={}",
            original.id,
            elapsed.as_millis()
        );
    }
    let after = harness.image("post-recovery-base", prompt, &settings, None);
    assert!(difference(&base, &after) <= 1.0);
}

#[test]
#[ignore = "downloads seven public CivitAI LoRAs and runs native SD 1.5 generations"]
fn civitai_downloads_and_eight_adapter_resident_sequence() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let harness = Harness::new(
        "dms020-civitai-stack",
        "stable-diffusion-1-5",
        &root.join("tmp/dms021-sd15.safetensors"),
    );
    let catalog = DetectionCatalog::bundled().unwrap();
    let original = record_linked(
        &harness.registry,
        &catalog,
        &root.join("tmp/dms020-lora-feasibility-20261106/models/sd15.safetensors"),
    );
    let client = CivitaiClient::new().unwrap();
    let search = client.search_loras("Detail Tweaker", false).unwrap();
    assert!(search
        .iter()
        .any(|model| model.id == 58390 && model.kind == CivitaiModelKind::Lora));
    let candidates = [
        (58390, 62833, 44319),
        (16014, 28907, 23894),
        (82098, 87153, 59655),
        (8730, 44566, 33579),
        (13941, 16576, 14333),
        (11177, 28609, 23644),
        (43820, 121559, 87407),
    ];
    let mut hashes = vec![original];
    let mut total_bytes = 0u64;
    for (model_id, version_id, file_id) in candidates {
        resource_guard();
        let model = client.get_model(model_id, None, false).unwrap();
        assert_eq!(model.kind, CivitaiModelKind::Lora);
        assert!(!model.nsfw);
        let file = model
            .versions
            .iter()
            .find(|version| version.id == version_id)
            .unwrap()
            .files
            .iter()
            .find(|file| file.id == file_id)
            .unwrap();
        assert!(file.blocked_reason.is_none(), "{:?}", file.blocked_reason);
        let sha256 = file.sha256.as_ref().expect("pinned CivitAI SHA-256");
        let size = file.size_bytes.expect("published file size");
        resource_guard_with_extra_disk(size);
        total_bytes += size;
        assert!(
            total_bytes <= 2 * 1024 * 1024 * 1024,
            "download budget exceeded"
        );
        let inspected = detect_lora_header(&file.name, |start, length| {
            client
                .read_file_range(version_id, file_id, start, length, None)
                .map_err(|error| error.to_string())
        })
        .expect("inspect CivitAI header");
        assert!(matches!(inspected, LoraDetectionOutcome::Detected(_)));
        let spec = civitai_download_spec(&model, version_id, file_id, &file.name, sha256).unwrap();
        let component = harness
            .store
            .download(&spec, |_| {})
            .expect("verified download");
        assert_eq!(&component.sha256, sha256);
        let imported = register_downloaded_file(
            &harness.registry,
            &harness.store,
            &component,
            &file.name,
            &catalog,
        )
        .expect("register managed adapter");
        assert_eq!(imported.role.as_deref(), Some("lora"));
        assert!(imported.relative_path.is_some());
        harness
            .registry
            .record_civitai_model_ratings(&model)
            .unwrap();
        println!(
            "DMS020 civitai model={model_id} version={version_id} file={file_id} sha256={sha256} bytes={} permissions={}",
            component.size_bytes,
            model.permissions_summary()
        );
        hashes.push(sha256.clone());
    }
    let unique = hashes.iter().collect::<std::collections::BTreeSet<_>>();
    assert_eq!(unique.len(), 8, "eight adapter files must be distinct");

    let prompt = "sms landscape, evening sky over a quiet city, cinematic diary illustration";
    let settings = harness.ready.options.defaults.clone();
    let selected = |index: usize, weight| LoraSelection {
        sha256: hashes[index].clone(),
        weight,
    };
    let first = harness.image("resident-base-before", prompt, &settings, None);
    let pid = worker_pid().expect("resident worker is running");
    let a = harness.image(
        "resident-a",
        prompt,
        &settings,
        Some(vec![selected(0, 1.0)]),
    );
    assert_eq!(worker_pid(), Some(pid));
    let b = harness.image(
        "resident-b",
        prompt,
        &settings,
        Some(vec![selected(1, 1.0)]),
    );
    assert_eq!(worker_pid(), Some(pid));
    let combined = harness.image(
        "resident-a-plus-b",
        prompt,
        &settings,
        Some(vec![selected(0, 1.0), selected(1, 0.25)]),
    );
    assert_eq!(worker_pid(), Some(pid));
    let a_repeat = harness.image(
        "resident-a-repeat",
        prompt,
        &settings,
        Some(vec![selected(0, 1.0)]),
    );
    assert_eq!(worker_pid(), Some(pid));
    let last = harness.image("resident-base-after", prompt, &settings, None);
    assert_eq!(worker_pid(), Some(pid));
    let base_variation = difference(&first, &last);
    let a_variation = difference(&a, &a_repeat);
    println!(
        "DMS020 resident pid={pid} base_variation={base_variation:.3} a_variation={a_variation:.3} b_effect={:.3} combined_effect={:.3}",
        difference(&first, &b),
        difference(&first, &combined)
    );
    assert!(base_variation <= 1.0 && a_variation <= 1.0);
    assert!(difference(&first, &b) >= 1.0);
    let zero = harness.image(
        "resident-zero",
        prompt,
        &settings,
        Some(vec![selected(0, 0.0)]),
    );
    assert!(difference(&first, &zero) <= 1.0);

    let weights = [0.0, 0.2, 0.4, -0.25, 0.1, 0.5, -0.1, 0.3];
    let stack = weights
        .iter()
        .enumerate()
        .map(|(index, weight)| selected(index, *weight))
        .collect::<Vec<_>>();
    let stack_zero = harness.image("eight-zero", prompt, &settings, Some(stack.clone()));
    let stack_repeat = harness.image("eight-zero-repeat", prompt, &settings, Some(stack.clone()));
    let mut changed = stack.clone();
    changed[0].weight = 1.0;
    let stack_one = harness.image("eight-one", prompt, &settings, Some(changed));
    let variation = difference(&stack_zero, &stack_repeat);
    let effect = difference(&stack_zero, &stack_one);
    println!("DMS020 eight variance={variation:.3} changed_weight_effect={effect:.3}");
    assert!(effect >= 1.0 && effect >= 3.0 * variation);
    let mut ninth = stack;
    ninth.push(LoraSelection {
        sha256: "f".repeat(64),
        weight: 1.0,
    });
    let input = harness.input(prompt, settings, Some(ninth));
    assert!(enqueue_job(
        input,
        &harness.registry,
        &harness.store,
        &harness.worker,
        &harness.generation.queue,
    )
    .unwrap_err()
    .contains("at most eight"));
}

/// Generates a setup's first sample prompt with and without its default
/// LoRAs at a fixed seed; `directory` holds the setup's pinned files.
fn bundled_lora_setup(name: &str, recipe: &str, directory: &Path, size: u32) {
    let harness = Harness::new(&format!("dms020-{name}-setup"), recipe, directory);
    let (model, _) = generation_models(&harness.registry, &harness.store)
        .unwrap()
        .into_iter()
        .find(|(model, _)| model.id == harness.model_id)
        .unwrap();
    let sample = model
        .sample_prompts
        .first()
        .expect("setup suggests a prompt");
    let loras: Vec<_> = model
        .default_loras
        .iter()
        .map(|lora| LoraSelection {
            sha256: lora.sha256.clone(),
            weight: lora.weight,
        })
        .collect();
    assert!(!loras.is_empty(), "setup applies a LoRA");
    let mut settings = harness.ready.options.defaults.clone();
    settings.width = size;
    settings.height = size;
    let baseline = harness.image(&format!("{name}-baseline"), &sample.prompt, &settings, None);
    let styled = harness.image(
        &format!("{name}-setup"),
        &sample.prompt,
        &settings,
        Some(loras),
    );
    let effect = difference(&baseline, &styled);
    println!("DMS020 {name} setup_lora_effect={effect:.3}");
    assert!(effect >= 5.0);
}

#[test]
#[ignore = "requires `make native` and the pinned SD 1.5 Stickers setup files in tmp/dms020-lora-setups/sd15-stickers"]
fn sd15_stickers_setup_applies_its_lora_through_the_app() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
    bundled_lora_setup(
        "sd15-stickers",
        "stable-diffusion-1-5-stickers",
        &root.join("tmp/dms020-lora-setups/sd15-stickers"),
        512,
    );
}

#[test]
#[ignore = "requires `make native` and the pinned SDXL Pixel Art setup files in tmp/dms020-lora-setups/sdxl-pixel-art"]
fn sdxl_pixel_art_setup_applies_its_lora_through_the_app() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
    bundled_lora_setup(
        "sdxl-pixel-art",
        "stable-diffusion-xl-pixel-art",
        &root.join("tmp/dms020-lora-setups/sdxl-pixel-art"),
        1024,
    );
}
