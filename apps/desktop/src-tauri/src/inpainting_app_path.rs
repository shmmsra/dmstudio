//! DMS-064 native desktop-core, queue, worker, and Gallery path on macOS/Metal.

use super::app_path_parity::{
    bridge_library, read_saved_png, repository, test_artifacts, worker_executable, JOB_TIMEOUT,
};
use super::gallery::{rerun_check_with_inputs, RerunStatus};
use super::generation::{
    enqueue_job, enqueue_masked_job, generation_models, inpainting_model_identity_supported,
    store_generation_mask, store_source_image, validate_retained_mask, GenerationInput,
    GenerationPaths, GenerationState, RuntimeIdentity,
};
use super::{bundled_recipes, detect_local_model_file, local_detection_fields, DetectionCatalog};
use dmstudio_data::gallery::{self, MetadataState};
use dmstudio_data::{AppDataPaths, ComponentStore, LocalImportRecord, Registry};
use dmstudio_resolver::{RgbImage, SourceReference};
use dmstudio_worker::backend::Backend;
use dmstudio_worker::inpaint::InpaintArea;
use dmstudio_worker::protocol::{FeatherPlacement, MaskedContent};
use dmstudio_worker::queue::{
    GenerationJob, GenerationJobStatus, ImageToImageSpec, InpaintingSpec,
};
use dmstudio_worker::supervisor::{bytes_sha256, file_sha256, WorkerConfig, WorkerSupervisor};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const LEFT: (u32, u32, u32, u32) = (72, 132, 247, 257);
const RIGHT: (u32, u32, u32, u32) = (264, 132, 439, 257);
const FEATHER: u32 = 12;

fn register_in_place(registry: &Registry, catalog: &DetectionCatalog, path: &Path) -> String {
    let outcome = detect_local_model_file(path, catalog).expect("inspect model file");
    let (status, architecture, role, confident, format) = local_detection_fields(&outcome);
    let sha256 = file_sha256(path).expect("hash model file");
    registry
        .register_local_import(&LocalImportRecord {
            display_name: path.file_name().unwrap().to_string_lossy().into_owned(),
            architecture,
            status: status.to_owned(),
            source_path: path.to_str().unwrap().to_owned(),
            sha256: Some(sha256.clone()),
            format,
            size_bytes: fs::metadata(path).unwrap().len(),
            detection_json: serde_json::to_string(&outcome).unwrap(),
            relative_path: None,
            role,
            confident,
        })
        .unwrap();
    sha256
}

fn register_flux(registry: &Registry, directory: &Path, catalog: &DetectionCatalog) -> String {
    let bundled = bundled_recipes()
        .unwrap()
        .into_iter()
        .find(|bundled| bundled.recipe.id == "flux-1-schnell")
        .unwrap();
    let revision = registry
        .register_recipe_revision(
            &bundled.recipe.id,
            bundled.recipe.revision,
            bundled.yaml,
            "bundled",
        )
        .unwrap();
    for requirement in &bundled.recipe.dependencies {
        let Some(SourceReference::HuggingFace {
            file,
            sha256: Some(expected),
            ..
        }) = &requirement.source
        else {
            panic!("FLUX component must have a pinned identity");
        };
        let path = directory.join(file.rsplit('/').next().unwrap());
        let sha256 = register_in_place(registry, catalog, &path);
        assert_eq!(&sha256, expected, "{} changed", path.display());
        registry
            .associate_recipe_component(&revision, &sha256, requirement.role.as_str(), "verified")
            .unwrap();
    }
    "setup:flux-1-schnell".to_owned()
}

fn rgb_png(width: u32, height: u32, pixels: &[u8]) -> Vec<u8> {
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
}

fn padded_source(source: &RgbImage) -> Vec<u8> {
    assert_eq!((source.width, source.height), (512, 512));
    let mut pixels = Vec::with_capacity(640 * 512 * 3);
    for y in 0..512usize {
        for x in 0..640usize {
            let source_x = x.saturating_sub(64).min(511);
            let offset = (y * 512 + source_x) * 3;
            pixels.extend_from_slice(&source.pixels[offset..offset + 3]);
        }
    }
    rgb_png(640, 512, &pixels)
}

fn padded_mask(rectangle: (u32, u32, u32, u32)) -> Vec<u8> {
    let (left, top, right, bottom) = rectangle;
    let mut pixels = vec![0; 640 * 512 * 3];
    for y in top..=bottom {
        for x in left..=right {
            let offset = (y as usize * 640 + x as usize + 64) * 3;
            pixels[offset..offset + 3].fill(255);
        }
    }
    rgb_png(640, 512, &pixels)
}

fn in_rectangle(x: u32, y: u32, rectangle: (u32, u32, u32, u32), halo: u32) -> bool {
    let (left, top, right, bottom) = rectangle;
    x >= left.saturating_sub(halo)
        && x <= right.saturating_add(halo)
        && y >= top.saturating_sub(halo)
        && y <= bottom.saturating_add(halo)
}

fn mean_difference(left: &RgbImage, right: &RgbImage, rectangle: (u32, u32, u32, u32)) -> f64 {
    let mut total = 0u64;
    let mut count = 0u64;
    for y in rectangle.1..=rectangle.3 {
        for x in rectangle.0..=rectangle.2 {
            let index = (y as usize * 512 + x as usize) * 3;
            for channel in 0..3 {
                total +=
                    u64::from(left.pixels[index + channel].abs_diff(right.pixels[index + channel]));
                count += 1;
            }
        }
    }
    total as f64 / count as f64
}

fn assert_preserved(
    source: &RgbImage,
    output: &RgbImage,
    rectangle: (u32, u32, u32, u32),
    halo: u32,
) {
    assert_eq!((output.width, output.height), (512, 512));
    for y in 0..512 {
        for x in 0..512 {
            if !in_rectangle(x, y, rectangle, halo) {
                let index = (y as usize * 512 + x as usize) * 3;
                assert_eq!(
                    &output.pixels[index..index + 3],
                    &source.pixels[index..index + 3],
                    "unpainted pixel changed at ({x}, {y})"
                );
            }
        }
    }
}

fn wait(generation: &GenerationState, id: &str) -> GenerationJob {
    let started = Instant::now();
    loop {
        let job = generation.queue.get(id).expect("job stays listed");
        if job.status.is_finished() {
            return job;
        }
        assert!(started.elapsed() < JOB_TIMEOUT, "{id} timed out");
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn run_case(label: &str, variable: &str, flux: bool, queued_failure: bool) {
    let input_path =
        PathBuf::from(std::env::var_os(variable).expect("set the model path variable"));
    let artifacts = test_artifacts(&format!("dms064-{label}-app-path"));
    assert!(!artifacts.exists(), "choose a fresh DMS_TEST_RUN_ID");
    let paths = AppDataPaths::create(artifacts.join("app-data"), artifacts.join("app-cache"))
        .expect("create isolated app data");
    let registry = Registry::open(paths.registry_path()).unwrap();
    let store = ComponentStore::open(&paths, registry.clone()).unwrap();
    let catalog = DetectionCatalog::bundled().unwrap();
    // Content-addressed app storage has no extension; local imports retain the
    // creator's format-bearing filename for detection.
    let input_path = if label == "community" && input_path.extension().is_none() {
        let named_path = artifacts.join("community.safetensors");
        std::os::unix::fs::symlink(&input_path, &named_path).unwrap();
        named_path
    } else {
        input_path
    };
    let (setup_id, model_hash) = if label == "sdxl-inpainting" {
        let bundled = bundled_recipes()
            .unwrap()
            .into_iter()
            .find(|bundled| bundled.recipe.id == "stable-diffusion-xl-inpainting")
            .unwrap();
        let hash = register_in_place(&registry, &catalog, &input_path);
        let requirement = &bundled.recipe.dependencies[0];
        let Some(SourceReference::HuggingFace {
            sha256: Some(expected),
            ..
        }) = &requirement.source
        else {
            panic!("inpainting setup must pin its checkpoint");
        };
        assert_eq!(&hash, expected);
        let revision = registry
            .register_recipe_revision(
                &bundled.recipe.id,
                bundled.recipe.revision,
                bundled.yaml,
                "bundled",
            )
            .unwrap();
        registry
            .associate_recipe_component(&revision, &hash, requirement.role.as_str(), "verified")
            .unwrap();
        (
            Some("setup:stable-diffusion-xl-inpainting".to_owned()),
            None,
        )
    } else if flux {
        (Some(register_flux(&registry, &input_path, &catalog)), None)
    } else {
        (
            None,
            Some(register_in_place(&registry, &catalog, &input_path)),
        )
    };
    let models = generation_models(&registry, &store).unwrap();
    let (model, ready) = models
        .iter()
        .find(|(model, ready)| {
            setup_id.as_ref().is_some_and(|id| &model.id == id)
                || model_hash.as_ref().is_some_and(|hash| {
                    ready
                        .as_ref()
                        .is_some_and(|ready| &ready.model_sha256 == hash)
                })
        })
        .expect("Create lists the ready supported model");
    let ready = ready.as_ref().expect("model is ready");
    let model_id = model.id.clone();
    assert!(inpainting_model_identity_supported(
        &ready.architecture,
        &ready.model_sha256,
        &ready.components
    ));
    if label == "dedicated" || label == "sdxl-inpainting" {
        assert_eq!(serde_json::to_value(model).unwrap()["inpaintingOnly"], true);
        assert!(ready.inpainting_only);
    }

    let executable = worker_executable();
    let bridge = bridge_library();
    assert!(
        executable.is_file() && bridge.is_file(),
        "run make native first"
    );
    let backend = Backend::for_current_platform().unwrap();
    assert_eq!(backend, Backend::Metal);
    let worker = WorkerSupervisor::new(WorkerConfig {
        executable,
        arguments: Vec::new(),
        environment: Vec::new(),
        bridge_library: Some(bridge.clone()),
        backend,
        startup_timeout: Duration::from_secs(10),
        request_timeout: Duration::from_secs(60 * 60),
        idle_ttl: Duration::from_secs(10 * 60),
    });
    let generation_paths = GenerationPaths::create(paths.data_dir(), paths.cache_dir()).unwrap();
    let previews = Arc::new(Mutex::new(HashMap::<String, Vec<(u32, RgbImage)>>::new()));
    let observed_previews = Arc::clone(&previews);
    let preview_paths = generation_paths.clone();
    let generation = GenerationState::new(
        worker.clone(),
        store.clone(),
        registry.clone(),
        generation_paths.clone(),
        RuntimeIdentity::new(backend, Some(bridge)),
        move |job| {
            if job.status != GenerationJobStatus::Running {
                return;
            }
            let Some(step) = job.preview_step else {
                return;
            };
            let mut previews = observed_previews.lock().unwrap();
            let entries = previews.entry(job.id.clone()).or_default();
            if entries
                .last()
                .is_some_and(|(previous, _)| *previous == step)
            {
                return;
            }
            entries.push((
                step,
                super::generation::tests_support::read_preview(&preview_paths, &job.id),
            ));
        },
    );
    let source = read_saved_png(
        &repository().join("recipes/parity/stable-diffusion-1-5/defaults-portrait.png"),
    );
    let source_file = artifacts.join("padded-source.png");
    fs::write(&source_file, padded_source(&source)).unwrap();
    let source_sha256 = store_source_image(&generation_paths, &source_file)
        .unwrap()
        .sha256;
    let left = padded_mask(LEFT);
    let right = padded_mask(RIGHT);
    for bytes in [&left, &right] {
        store_generation_mask(&generation_paths, &source_sha256, bytes).unwrap();
    }
    assert!(store_generation_mask(&generation_paths, &source_sha256, b"not a PNG").is_err());
    assert!(store_generation_mask(
        &generation_paths,
        &source_sha256,
        &rgb_png(1, 1, &[255, 255, 255])
    )
    .is_err());
    assert!(store_generation_mask(
        &generation_paths,
        &source_sha256,
        &rgb_png(640, 512, &vec![0; 640 * 512 * 3])
    )
    .is_err());

    let mut settings = ready.options.defaults.clone();
    settings.width = 512;
    settings.height = 512;
    let input = |bytes: &[u8], placement| GenerationInput {
        model_id: model_id.clone(),
        prompt: "An elderly man wearing dark sunglasses, black and white photographic portrait"
            .to_owned(),
        negative_prompt: String::new(),
        settings: settings.clone(),
        seed: Some(42),
        loras: None,
        image_to_image: Some(ImageToImageSpec {
            source_sha256: source_sha256.clone(),
            strength: 0.75,
        }),
        inpainting: Some(InpaintingSpec {
            mask_sha256: bytes_sha256(bytes),
            feather: FEATHER,
            placement,
            area: InpaintArea::WholeImage,
            region: None,
            content: MaskedContent::Original,
        }),
        lora_confirmation: None,
        lora_rerun: None,
    };
    let enqueue =
        |request| enqueue_job(request, &registry, &store, &worker, &generation.queue).unwrap();
    let left_request = input(&left, FeatherPlacement::Inside);
    if ready.inpainting_only {
        for keep_source in [false, true] {
            let mut unmasked = left_request.clone();
            unmasked.inpainting = None;
            if !keep_source {
                unmasked.image_to_image = None;
            }
            assert!(
                enqueue_job(unmasked, &registry, &store, &worker, &generation.queue,)
                    .unwrap_err()
                    .contains("mask")
            );
        }
    }
    let left_job = enqueue(left_request.clone());
    if queued_failure {
        let right_request = input(&right, FeatherPlacement::AcrossBoundary);
        let right_hash = bytes_sha256(&right);
        let retained = generation_paths
            .mask_images_dir
            .join(format!("{right_hash}.png"));
        let changed = enqueue(right_request);
        assert_eq!(
            generation.queue.get(&changed.id).unwrap().status,
            GenerationJobStatus::Queued
        );
        fs::write(&retained, b"changed while queued").unwrap();
        let finished = wait(&generation, &left_job.id);
        assert_eq!(
            finished.status,
            GenerationJobStatus::Completed,
            "{:?}",
            finished.failure
        );
        let failed = wait(&generation, &changed.id);
        assert_eq!(failed.status, GenerationJobStatus::Failed);
        assert_eq!(failed.failure.unwrap().code, "mask_image_changed");
        fs::write(&retained, &right).unwrap();
    }
    let left_finished = wait(&generation, &left_job.id);
    assert_eq!(
        left_finished.status,
        GenerationJobStatus::Completed,
        "{:?}",
        left_finished.failure
    );
    let left_path = PathBuf::from(left_finished.output_path.as_ref().unwrap());
    let left_output = read_saved_png(&left_path);
    assert_preserved(&source, &left_output, LEFT, 0);
    let assert_previews = |job: &GenerationJob, rectangle, halo| {
        let previews = previews.lock().unwrap();
        let entries = previews
            .get(&job.id)
            .expect("masked generation must deliver step previews");
        assert!(!entries.is_empty());
        for (step, preview) in entries {
            assert!(*step > 0);
            assert_preserved(&source, preview, rectangle, halo);
        }
        println!(
            "{label}: {} composited previews for {}",
            entries.len(),
            job.id
        );
    };
    assert_previews(&left_finished, LEFT, 0);

    let right_request = input(&right, FeatherPlacement::AcrossBoundary);
    let right_job = enqueue(right_request.clone());
    let right_finished = wait(&generation, &right_job.id);
    assert_eq!(
        right_finished.status,
        GenerationJobStatus::Completed,
        "{:?}",
        right_finished.failure
    );
    let right_path = PathBuf::from(right_finished.output_path.as_ref().unwrap());
    let right_output = read_saved_png(&right_path);
    assert_preserved(&source, &right_output, RIGHT, FEATHER);
    assert_previews(&right_finished, RIGHT, FEATHER);
    let left_change = mean_difference(&left_output, &source, LEFT);
    let right_change = mean_difference(&right_output, &source, RIGHT);
    let moved_left = mean_difference(&left_output, &right_output, LEFT);
    let moved_right = mean_difference(&left_output, &right_output, RIGHT);
    println!("{label}: inside={left_change:.3}/{right_change:.3}, moved={moved_left:.3}/{moved_right:.3}");
    assert!(left_change >= 5.0 && right_change >= 5.0);
    assert!(moved_left >= 5.0 && moved_right >= 5.0);

    let MetadataState::Recorded { metadata } = gallery::read_png_metadata(&right_path).unwrap().1
    else {
        panic!("masked output has no supported metadata");
    };
    assert_eq!(metadata.version, 5);
    assert_eq!(metadata.settings.id, ready.settings.id);
    assert_eq!(metadata.settings.revision, ready.settings.revision);
    assert_eq!(
        metadata.image_to_image.as_ref().unwrap().source_sha256,
        source_sha256
    );
    assert_eq!(
        metadata.inpainting.as_ref().unwrap().mask_sha256,
        bytes_sha256(&right)
    );
    let (status, differences, rerun) = rerun_check_with_inputs(
        &metadata,
        &models,
        &generation.runtime.info(),
        &generation_paths,
    );
    assert_ne!(status, RerunStatus::Blocked, "{differences:?}");
    let rerun = rerun.expect("rerun keeps its mask");
    assert_eq!(rerun.image_to_image, right_request.image_to_image);
    assert_eq!(rerun.inpainting, right_request.inpainting);
    if queued_failure {
        let repeated = enqueue(rerun);
        let completed = wait(&generation, &repeated.id);
        assert_eq!(
            completed.status,
            GenerationJobStatus::Completed,
            "{:?}",
            completed.failure
        );
        let repeated = read_saved_png(&PathBuf::from(completed.output_path.unwrap()));
        assert_preserved(&source, &repeated, RIGHT, FEATHER);
    }
    let retained = generation_paths
        .mask_images_dir
        .join(format!("{}.png", bytes_sha256(&right)));
    fs::write(&retained, b"changed after saving").unwrap();
    assert!(
        validate_retained_mask(&generation_paths, &bytes_sha256(&right), &source_sha256).is_err()
    );
    let (status, _, rerun) = rerun_check_with_inputs(
        &metadata,
        &models,
        &generation.runtime.info(),
        &generation_paths,
    );
    assert_eq!(status, RerunStatus::Blocked);
    assert!(rerun.is_none());
    fs::write(&retained, &right).unwrap();

    // Around mask: only a context area is generated, then pasted back into the
    // full 640 × 512 source.
    let full_source = read_saved_png(&source_file);
    let mut around_request = input(&left, FeatherPlacement::Inside);
    around_request.settings.width = 64;
    around_request.settings.height = 64;
    if let Some(mask) = around_request.inpainting.as_mut() {
        mask.area = InpaintArea::AroundMask;
    }
    let around_job = enqueue_masked_job(
        around_request,
        &generation_paths,
        &registry,
        &store,
        &worker,
        &generation.queue,
        None,
    )
    .unwrap();
    let region = around_job.spec.inpainting.as_ref().unwrap().region.unwrap();
    println!(
        "{label}: around-mask region {region:?} at {}x{}",
        around_job.spec.width, around_job.spec.height
    );
    let native = f64::from(ready.options.defaults.width * ready.options.defaults.height);
    let ratio = f64::from(around_job.spec.width * around_job.spec.height) / native;
    assert!(
        (0.8..=1.25).contains(&ratio),
        "around-mask jobs use about the model's native pixel count"
    );
    let around_finished = wait(&generation, &around_job.id);
    assert_eq!(
        around_finished.status,
        GenerationJobStatus::Completed,
        "{:?}",
        around_finished.failure
    );
    let around_path = PathBuf::from(around_finished.output_path.as_ref().unwrap());
    let around_output = read_saved_png(&around_path);
    assert_eq!((around_output.width, around_output.height), (640, 512));
    let padded_left = (LEFT.0 + 64, LEFT.1, LEFT.2 + 64, LEFT.3);
    let (mut changed, mut count) = (0u64, 0u64);
    for y in 0..512u32 {
        for x in 0..640u32 {
            let index = (y as usize * 640 + x as usize) * 3;
            let (before, after) = (
                &full_source.pixels[index..index + 3],
                &around_output.pixels[index..index + 3],
            );
            if in_rectangle(x, y, padded_left, 0) {
                changed += before
                    .iter()
                    .zip(after)
                    .map(|(a, b)| u64::from(a.abs_diff(*b)))
                    .sum::<u64>();
                count += 3;
            } else {
                assert_eq!(
                    before, after,
                    "around-mask changed an unpainted pixel at ({x}, {y})"
                );
            }
        }
    }
    let around_change = changed as f64 / count as f64;
    println!("{label}: around-mask inside change {around_change:.3}");
    assert!(around_change >= 5.0);
    assert!(
        previews
            .lock()
            .unwrap()
            .get(&around_finished.id)
            .is_some_and(|entries| !entries.is_empty()),
        "around-mask generation must deliver step previews"
    );
    let MetadataState::Recorded { metadata } = gallery::read_png_metadata(&around_path).unwrap().1
    else {
        panic!("around-mask output has no supported metadata");
    };
    assert_eq!(metadata.version, 6);
    assert_eq!((metadata.width, metadata.height), (640, 512));
    let (status, differences, rerun) = rerun_check_with_inputs(
        &metadata,
        &models,
        &generation.runtime.info(),
        &generation_paths,
    );
    assert_eq!(status, RerunStatus::Ready, "{differences:?}");
    let rerun = rerun.unwrap();
    assert_eq!(rerun.inpainting, around_job.spec.inpainting);
    assert_eq!(
        (rerun.settings.width, rerun.settings.height),
        (around_job.spec.width, around_job.spec.height)
    );

    // Fill from surroundings: the painted pixels are replaced by a fill before
    // denoising, so object removal does not start from the object.
    let mut fill_request = input(&left, FeatherPlacement::Inside);
    fill_request.settings.width = 64;
    fill_request.settings.height = 64;
    fill_request.image_to_image.as_mut().unwrap().strength = 1.0;
    if let Some(mask) = fill_request.inpainting.as_mut() {
        mask.area = InpaintArea::AroundMask;
        mask.content = MaskedContent::Surroundings;
    }
    let fill_job = enqueue_masked_job(
        fill_request,
        &generation_paths,
        &registry,
        &store,
        &worker,
        &generation.queue,
        None,
    )
    .unwrap();
    let fill_finished = wait(&generation, &fill_job.id);
    assert_eq!(
        fill_finished.status,
        GenerationJobStatus::Completed,
        "{:?}",
        fill_finished.failure
    );
    let fill_path = PathBuf::from(fill_finished.output_path.as_ref().unwrap());
    let fill_output = read_saved_png(&fill_path);
    assert_eq!((fill_output.width, fill_output.height), (640, 512));
    let (mut fill_changed, mut fill_count) = (0u64, 0u64);
    for y in 0..512u32 {
        for x in 0..640u32 {
            let index = (y as usize * 640 + x as usize) * 3;
            let (before, after) = (
                &full_source.pixels[index..index + 3],
                &fill_output.pixels[index..index + 3],
            );
            if in_rectangle(x, y, padded_left, 0) {
                fill_changed += before
                    .iter()
                    .zip(after)
                    .map(|(a, b)| u64::from(a.abs_diff(*b)))
                    .sum::<u64>();
                fill_count += 3;
            } else {
                assert_eq!(
                    before, after,
                    "surroundings fill changed an unpainted pixel at ({x}, {y})"
                );
            }
        }
    }
    let fill_change = fill_changed as f64 / fill_count as f64;
    println!("{label}: surroundings-fill inside change {fill_change:.3}");
    assert!(fill_change >= 5.0);
    let MetadataState::Recorded { metadata } = gallery::read_png_metadata(&fill_path).unwrap().1
    else {
        panic!("surroundings-fill output has no supported metadata");
    };
    assert_eq!(metadata.version, 7);
    assert_eq!(
        metadata.inpainting.as_ref().unwrap().content,
        gallery::MaskedContent::Surroundings
    );
    let (status, differences, rerun) = rerun_check_with_inputs(
        &metadata,
        &models,
        &generation.runtime.info(),
        &generation_paths,
    );
    assert_eq!(status, RerunStatus::Ready, "{differences:?}");
    assert_eq!(rerun.unwrap().inpainting, fill_job.spec.inpainting);
}

#[test]
#[ignore = "requires make native and the validated macOS/Metal SD 1.5 checkpoint"]
fn sd15_masked_generation_and_queued_input_changes() {
    run_case("sd15", "DMS_SD_MODEL", false, true);
}

#[test]
#[ignore = "requires make native and the validated macOS/Metal SDXL checkpoint"]
fn sdxl_masked_generation() {
    run_case("sdxl", "DMS_SDXL_MODEL", false, false);
}

#[test]
#[ignore = "requires make native and the validated macOS/Metal FLUX component set"]
fn flux_masked_generation() {
    run_case("flux", "DMS_FLUX_DIR", true, false);
}

#[test]
#[ignore = "requires make native and the validated macOS/Metal inpainting checkpoint"]
fn dedicated_checkpoint_masked_generation() {
    run_case("dedicated", "DMS_INPAINT_MODEL", false, false);
}

#[test]
#[ignore = "requires make native and the pinned macOS/Metal SDXL inpainting checkpoint"]
fn sdxl_inpainting_setup_masked_generation() {
    run_case("sdxl-inpainting", "DMS_SDXL_INPAINT_MODEL", false, false);
}

#[test]
#[ignore = "requires make native and a ready standard macOS/Metal community checkpoint"]
fn community_checkpoint_masked_generation() {
    run_case("community", "DMS_COMMUNITY_MODEL", false, false);
}
