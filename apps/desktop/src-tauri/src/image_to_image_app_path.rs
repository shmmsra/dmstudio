//! DMS-063: image-to-image generation through the desktop app's own path.
//! Requires the exact SD 1.5 checkpoint validated for macOS/Metal.

use super::app_path_parity::{
    bridge_library, read_saved_png, repository, test_artifacts, worker_executable, JOB_TIMEOUT,
};
use super::generation::{
    enqueue_job, generation_models, GenerationInput, GenerationPaths, GenerationState,
    RuntimeIdentity, VALIDATED_IMAGE_TO_IMAGE_MODEL_SHA256,
};
use super::{bundled_recipes, record_setup_component};
use dmstudio_data::gallery::{self, MetadataState};
use dmstudio_data::{AppDataPaths, ComponentStore, Registry};
use dmstudio_resolver::{ssim, DependencyRole, RgbImage, SourceReference};
use dmstudio_worker::backend::Backend;
use dmstudio_worker::queue::{GenerationJobStatus, ImageToImageSpec};
use dmstudio_worker::supervisor::{file_sha256, WorkerConfig, WorkerSupervisor};
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

fn luma_statistics(image: &RgbImage) -> (f64, f64) {
    let luma = image
        .pixels
        .chunks_exact(3)
        .map(|pixel| {
            0.299 * f64::from(pixel[0]) + 0.587 * f64::from(pixel[1]) + 0.114 * f64::from(pixel[2])
        })
        .collect::<Vec<_>>();
    let mean = luma.iter().sum::<f64>() / luma.len() as f64;
    let variance = luma.iter().map(|value| (value - mean).powi(2)).sum::<f64>() / luma.len() as f64;
    (mean, variance.sqrt())
}

#[test]
#[ignore = "requires `make native`, the validated SD 1.5 checkpoint, and macOS/Metal"]
fn opaque_png_generates_with_image_strength_through_the_app() {
    let model = PathBuf::from(std::env::var_os("DMS_SD_MODEL").expect("set DMS_SD_MODEL"));
    assert_eq!(
        file_sha256(&model).expect("hash DMS_SD_MODEL"),
        VALIDATED_IMAGE_TO_IMAGE_MODEL_SHA256
    );
    let executable = worker_executable();
    let bridge = bridge_library();
    assert!(
        executable.is_file() && bridge.is_file(),
        "run `make native` first (worker {}, bridge {})",
        executable.display(),
        bridge.display()
    );

    let artifacts = test_artifacts("dms063-app-path");
    if artifacts.exists() {
        fs::remove_dir_all(&artifacts).expect("clear previous run");
    }
    let paths = AppDataPaths::create(artifacts.join("app-data"), artifacts.join("app-cache"))
        .expect("create fresh app data");
    let registry = Registry::open(paths.registry_path()).unwrap();
    let store = ComponentStore::open(&paths, registry.clone()).unwrap();

    let bundled = bundled_recipes()
        .unwrap()
        .into_iter()
        .find(|bundled| bundled.recipe.id == "stable-diffusion-1-5")
        .expect("bundled SD 1.5 setup");
    let revision = registry
        .register_recipe_revision(
            &bundled.recipe.id,
            bundled.recipe.revision,
            bundled.yaml,
            "bundled",
        )
        .unwrap();
    let requirement = bundled
        .recipe
        .dependencies
        .iter()
        .find(|requirement| requirement.role == DependencyRole::Checkpoint)
        .expect("SD 1.5 checkpoint requirement");
    assert!(matches!(
        &requirement.source,
        Some(SourceReference::HuggingFace {
            sha256: Some(sha256),
            ..
        }) if sha256 == VALIDATED_IMAGE_TO_IMAGE_MODEL_SHA256
    ));
    let stored = store.import_local_copy(&model).expect("store checkpoint");
    record_setup_component(&store, &revision, requirement, &stored).unwrap();

    let backend = Backend::for_current_platform().expect("supported native backend");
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
    let generation_paths =
        GenerationPaths::create(paths.data_dir(), paths.cache_dir()).expect("generation paths");
    let generation = GenerationState::new(
        worker.clone(),
        store.clone(),
        registry.clone(),
        generation_paths.clone(),
        RuntimeIdentity::new(backend, Some(bridge)),
        |_| {},
    );
    let model_id = format!("setup:{}", bundled.recipe.id);
    let ready = generation_models(&registry, &store)
        .unwrap()
        .into_iter()
        .find(|(model, _)| model.id == model_id)
        .and_then(|(_, ready)| ready)
        .expect("SD 1.5 setup is ready");

    let source_path =
        repository().join("recipes/parity/stable-diffusion-1-5/defaults-portrait.png");
    let source_image = read_saved_png(&source_path);
    let source_sha256 = file_sha256(&source_path).expect("hash source PNG");
    let retained_source = generation_paths
        .source_images_dir
        .join(format!("{source_sha256}.png"));
    fs::copy(&source_path, retained_source).expect("retain source PNG");

    let mut outputs = Vec::new();
    for strength in [Some(0.25), Some(0.75), None] {
        let job = enqueue_job(
            GenerationInput {
                model_id: model_id.clone(),
                prompt: "A red paper kite flying over snowy mountains at sunset".to_owned(),
                negative_prompt: String::new(),
                settings: ready.options.defaults.clone(),
                seed: Some(43),
                loras: None,
                image_to_image: strength.map(|strength| ImageToImageSpec {
                    source_sha256: source_sha256.clone(),
                    strength,
                }),
                inpainting: None,
                lora_confirmation: None,
                reference_image: None,
                lora_rerun: None,
            },
            &registry,
            &store,
            &worker,
            &generation.queue,
        )
        .expect("Create accepts the generation request");
        let started = Instant::now();
        let job = loop {
            let job = generation.queue.get(&job.id).expect("job stays listed");
            if job.status.is_finished() {
                break job;
            }
            assert!(started.elapsed() < JOB_TIMEOUT, "generation job timed out");
            std::thread::sleep(Duration::from_millis(250));
        };
        assert_eq!(
            job.status,
            GenerationJobStatus::Completed,
            "{:?}",
            job.failure
        );

        let output = generation_paths.outputs_dir.join(format!("{}.png", job.id));
        let generated = read_saved_png(&output);
        assert_eq!(
            (generated.width, generated.height),
            (source_image.width, source_image.height)
        );
        let (mean, standard_deviation) = luma_statistics(&generated);
        assert!(mean > 8.0 && standard_deviation > 8.0, "blank output");
        if let Some(strength) = strength {
            let (_, state) = gallery::read_png_metadata(&output).expect("read output metadata");
            let MetadataState::Recorded { metadata } = state else {
                panic!("image-to-image output metadata is missing");
            };
            let image = metadata
                .image_to_image
                .expect("output records source identity and strength");
            assert_eq!(image.source_sha256, source_sha256);
            assert_eq!(image.strength, strength);
        }
        outputs.push(generated);
    }

    let low_strength_ssim = ssim(&outputs[0], &source_image).expect("compare with source");
    let high_strength_ssim = ssim(&outputs[1], &source_image).expect("compare with source");
    println!(
        "DMS063 source_ssim strength_0.25={low_strength_ssim:.6} strength_0.75={high_strength_ssim:.6}"
    );
    assert!(
        low_strength_ssim >= high_strength_ssim + 0.05,
        "lower strength must retain at least 0.05 more source-image SSIM"
    );
    assert!(
        ssim(&outputs[0], &outputs[1]).expect("compare strength outputs") < 0.9999,
        "changing strength must change the generated output"
    );
    assert!(
        ssim(&outputs[0], &outputs[2]).expect("compare source and text outputs") < 0.9999,
        "providing a source image must change the generated output"
    );
}
