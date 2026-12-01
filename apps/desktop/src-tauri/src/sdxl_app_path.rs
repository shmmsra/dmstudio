//! DMS-039: the experimental SDXL setup through the desktop app's own path.
//! Shares the DMS-014 app-path helpers; kept in its own module so the DMS-014
//! parity run (`app_path_parity`) does not also require the SDXL checkpoint.

use super::app_path_parity::{
    bridge_library, read_saved_png, repository, test_artifacts, worker_executable, JOB_TIMEOUT,
};
use super::generation::{
    enqueue_job, generation_models, GenerationInput, GenerationPaths, GenerationState,
    RuntimeIdentity,
};
use super::{bundled_recipes, record_setup_component};
use dmstudio_data::gallery::{self, MetadataState};
use dmstudio_data::{AppDataPaths, ComponentStore, Registry};
use dmstudio_resolver::{ssim, DependencyRole, GenerationSettings, RgbImage, SourceReference};
use dmstudio_worker::backend::Backend;
use dmstudio_worker::queue::{GenerationJobStatus, ImageToImageSpec};
use dmstudio_worker::supervisor::{WorkerConfig, WorkerSupervisor};
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// Mean and standard deviation of 8-bit luma, to reject blank or NaN-black images.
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

/// From empty app data, the pinned SDXL base checkpoint is recorded as a
/// completed setup download would record it. Create's request validation, the
/// job queue, the worker, PNG saving with metadata, and the gallery listing
/// then run the recipe defaults and both non-square presets, a cancellation
/// mid-run, and a short job afterwards to show the worker recovers.
#[test]
#[ignore = "requires `make native`, the 6.9 GB SDXL base checkpoint, and a supported GPU backend"]
fn the_sdxl_setup_generates_at_its_presets_through_the_app() {
    use dmstudio_worker::queue::GenerationJob;
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};

    let model = PathBuf::from(std::env::var_os("DMS_SDXL_MODEL").expect("set DMS_SDXL_MODEL"));
    let executable = worker_executable();
    let bridge = bridge_library();
    assert!(
        executable.is_file() && bridge.is_file(),
        "run `make native` first (worker {}, bridge {})",
        executable.display(),
        bridge.display()
    );
    let artifacts = test_artifacts("dms039-app-path");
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
        .find(|bundled| bundled.recipe.id == "stable-diffusion-xl")
        .expect("bundled SDXL setup");
    let recipe = &bundled.recipe;
    let setup_id = format!("setup:{}", recipe.id);
    let ready_setup = |registry: &Registry, store: &ComponentStore| {
        generation_models(registry, store)
            .unwrap()
            .into_iter()
            .find(|(model, _)| model.id == setup_id)
            .unwrap_or_else(|| panic!("Create does not list {setup_id}"))
    };
    assert!(ready_setup(&registry, &store).1.is_none());

    let requirement = &recipe.dependencies[0];
    assert_eq!(requirement.role, DependencyRole::Checkpoint);
    let Some(SourceReference::HuggingFace {
        sha256: Some(pinned),
        ..
    }) = &requirement.source
    else {
        panic!("SDXL checkpoint has no pinned checksum");
    };
    let revision = registry
        .register_recipe_revision(&recipe.id, recipe.revision, bundled.yaml, "bundled")
        .unwrap();
    let stored = store.import_local_copy(&model).expect("store checkpoint");
    assert_eq!(
        &stored.sha256, pinned,
        "DMS_SDXL_MODEL is not the pinned checkpoint"
    );
    record_setup_component(&store, &revision, requirement, &stored).unwrap();
    let ready = ready_setup(&registry, &store)
        .1
        .expect("SDXL setup is ready to generate");
    assert_eq!(
        ready
            .options
            .presets
            .iter()
            .map(|preset| (preset.width, preset.height))
            .collect::<Vec<_>>(),
        [(1024, 1024), (832, 1216), (1216, 832), (768, 768)]
    );

    let backend = Backend::for_current_platform().expect("supported native backend");
    let runtime = RuntimeIdentity::new(backend, Some(bridge.clone()));
    let runtime_info = runtime.info();
    let worker = WorkerSupervisor::new(WorkerConfig {
        executable,
        arguments: Vec::new(),
        environment: Vec::new(),
        bridge_library: Some(bridge),
        backend,
        startup_timeout: Duration::from_secs(10),
        request_timeout: Duration::from_secs(60 * 60),
        idle_ttl: Duration::from_secs(10 * 60),
    });
    let previews: Arc<Mutex<HashMap<String, u32>>> = Arc::default();
    let observed = Arc::clone(&previews);
    let generation = GenerationState::new(
        worker.clone(),
        store.clone(),
        registry.clone(),
        GenerationPaths::create(paths.data_dir(), paths.cache_dir()).unwrap(),
        runtime,
        move |job: &GenerationJob| {
            if let Some(step) = job.preview_step {
                observed.lock().unwrap().insert(job.id.clone(), step);
            }
        },
    );
    let enqueue = |prompt: &str, settings: GenerationSettings, seed: u64| {
        enqueue_job(
            GenerationInput {
                model_id: setup_id.clone(),
                prompt: prompt.to_owned(),
                negative_prompt: "blurry, low quality".to_owned(),
                settings,
                seed: Some(seed),
                loras: None,
                image_to_image: None,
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
        .unwrap_or_else(|error| panic!("Create rejected {prompt:?}: {error}"))
        .id
    };
    let wait = |job_id: &str| {
        let started = Instant::now();
        loop {
            let job = generation.queue.get(job_id).expect("job stays listed");
            if job.status.is_finished() {
                return (job, started.elapsed());
            }
            assert!(started.elapsed() < JOB_TIMEOUT, "{job_id} timed out");
            std::thread::sleep(Duration::from_millis(250));
        }
    };

    let mut oversized = ready.options.defaults.clone();
    oversized.width = 1600;
    assert!(enqueue_job(
        GenerationInput {
            model_id: setup_id.clone(),
            prompt: "too wide".to_owned(),
            negative_prompt: String::new(),
            settings: oversized,
            seed: Some(1),
            loras: None,
            image_to_image: None,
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
    .is_err());

    let cases = [
        (
            "square",
            "a lighthouse on a cliff at sunset, detailed photograph",
            1024,
            1024,
        ),
        (
            "portrait",
            "portrait of an astronaut in a sunflower field, film photo",
            832,
            1216,
        ),
        (
            "landscape",
            "a misty mountain valley with a river, wide landscape",
            1216,
            832,
        ),
        (
            "draft",
            "a red fox in a snowy forest, wildlife photograph",
            768,
            768,
        ),
    ];
    let mut report = Vec::new();
    for (index, (label, prompt, width, height)) in cases.into_iter().enumerate() {
        let mut settings = ready.options.defaults.clone();
        (settings.width, settings.height) = (width, height);
        let job_id = enqueue(prompt, settings, 39 + index as u64);
        let (job, elapsed) = wait(&job_id);
        assert_eq!(
            job.status,
            GenerationJobStatus::Completed,
            "{label}: {:?}",
            job.failure
        );
        let saved = PathBuf::from(job.output_path.expect("completed job has an output"));
        let image = read_saved_png(&saved);
        assert_eq!((image.width, image.height), (width, height), "{label}");
        let (mean, deviation) = luma_statistics(&image);
        assert!(
            mean > 8.0 && deviation > 8.0,
            "{label}: blank or black image (mean {mean:.1}, deviation {deviation:.1})"
        );
        let MetadataState::Recorded { metadata } = gallery::read_png_metadata(&saved).unwrap().1
        else {
            panic!("{label}: saved image has no DM Studio metadata");
        };
        assert_eq!(metadata.checkpoint_sha256(), Some(pinned.as_str()));
        assert_eq!(
            (
                metadata.settings.kind.as_str(),
                metadata.settings.id.as_str(),
                metadata.settings.revision
            ),
            ("setup", recipe.id.as_str(), recipe.revision)
        );
        assert_eq!((metadata.width, metadata.height), (width, height));
        assert_eq!(metadata.runtime, runtime_info);
        let preview_step = previews.lock().unwrap().get(&job_id).copied();
        println!(
            "DMS039 case={label} size={width}x{height} seconds={:.1} preview_step={preview_step:?} luma_mean={mean:.1} luma_sd={deviation:.1}",
            elapsed.as_secs_f64()
        );
        report.push(serde_json::json!({
            "case": label,
            "width": width,
            "height": height,
            "seconds": elapsed.as_secs_f64(),
            "previewStep": preview_step,
            "lumaMean": mean,
            "lumaDeviation": deviation,
            "output": saved.file_name().unwrap().to_string_lossy(),
        }));
    }
    assert!(
        !previews.lock().unwrap().is_empty(),
        "no previews were streamed at SDXL sizes"
    );

    // Cancel a running job after a few steps; the next job still completes.
    let cancelled_id = enqueue("a red bicycle", ready.options.defaults.clone(), 7);
    let started = Instant::now();
    loop {
        let job = generation.queue.get(&cancelled_id).unwrap();
        if job.status == GenerationJobStatus::Running && job.step >= 2 {
            break;
        }
        assert!(
            !job.status.is_finished(),
            "finished before it could be cancelled"
        );
        assert!(started.elapsed() < JOB_TIMEOUT, "cancel case never started");
        std::thread::sleep(Duration::from_millis(100));
    }
    generation.queue.cancel(&cancelled_id).unwrap();
    let (cancelled, _) = wait(&cancelled_id);
    assert_eq!(cancelled.status, GenerationJobStatus::Cancelled);
    assert!(cancelled.output_path.is_none());
    let mut quick = ready.options.defaults.clone();
    quick.steps = 4;
    let (after, _) = wait(&enqueue("a blue bicycle", quick, 8));
    assert_eq!(
        after.status,
        GenerationJobStatus::Completed,
        "{:?}",
        after.failure
    );

    let (image_count, image_report) = if cfg!(target_os = "macos") && backend == Backend::Metal {
        let source_path =
            repository().join("recipes/parity/stable-diffusion-1-5/defaults-portrait.png");
        let source_image = read_saved_png(&source_path);
        let source_sha256 =
            dmstudio_worker::supervisor::file_sha256(&source_path).expect("hash source PNG");
        fs::copy(
            &source_path,
            generation
                .paths
                .source_images_dir
                .join(format!("{source_sha256}.png")),
        )
        .expect("retain source PNG");
        let mut image_settings = ready.options.defaults.clone();
        (image_settings.width, image_settings.height) = (512, 512);
        let prompt = "A red paper kite flying over snowy mountains at sunset";
        let mut image_outputs = Vec::new();
        for strength in [Some(0.25), Some(0.75), None] {
            let job = enqueue_job(
                GenerationInput {
                    model_id: setup_id.clone(),
                    prompt: prompt.to_owned(),
                    negative_prompt: String::new(),
                    settings: image_settings.clone(),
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
            .expect("Create accepts image-to-image request");
            let (job, elapsed) = wait(&job.id);
            assert_eq!(
                job.status,
                GenerationJobStatus::Completed,
                "image-to-image strength {strength:?}: {:?}",
                job.failure
            );
            let saved = PathBuf::from(job.output_path.expect("completed job has an output"));
            let generated = read_saved_png(&saved);
            assert_eq!((generated.width, generated.height), (512, 512));
            let (mean, deviation) = luma_statistics(&generated);
            assert!(
                mean > 8.0 && deviation > 8.0,
                "image-to-image output is blank (mean {mean:.1}, deviation {deviation:.1})"
            );
            if let Some(strength) = strength {
                let (_, state) = gallery::read_png_metadata(&saved).expect("read output metadata");
                let MetadataState::Recorded { metadata } = state else {
                    panic!("image-to-image output metadata is missing");
                };
                let image = metadata
                    .image_to_image
                    .expect("output records source identity and strength");
                assert_eq!(image.source_sha256, source_sha256);
                assert_eq!(image.strength, strength);
            }
            println!(
                "DMS039 image_to_image strength={strength:?} seconds={:.1}",
                elapsed.as_secs_f64()
            );
            image_outputs.push(generated);
        }
        let low_strength_ssim =
            ssim(&image_outputs[0], &source_image).expect("compare with source");
        let high_strength_ssim =
            ssim(&image_outputs[1], &source_image).expect("compare with source");
        println!(
        "DMS039 source_ssim strength_0.25={low_strength_ssim:.6} strength_0.75={high_strength_ssim:.6}"
    );
        assert!(
            low_strength_ssim > high_strength_ssim,
            "lower strength should preserve more of the source"
        );
        assert!(
            ssim(&image_outputs[0], &image_outputs[1]).expect("compare strength outputs") < 0.9999,
            "changing strength must change the generated output"
        );
        assert!(
            ssim(&image_outputs[0], &image_outputs[2]).expect("compare source and text outputs")
                < 0.9999,
            "providing a source image must change the generated output"
        );
        (
            image_outputs.len(),
            serde_json::json!({
                "status": "passed",
                "sourceSsimAtStrength025": low_strength_ssim,
                "sourceSsimAtStrength075": high_strength_ssim,
            }),
        )
    } else {
        let error = enqueue_job(
            GenerationInput {
                model_id: setup_id.clone(),
                prompt: "a red paper kite".to_owned(),
                negative_prompt: String::new(),
                settings: ready.options.defaults.clone(),
                seed: Some(43),
                loras: None,
                image_to_image: Some(ImageToImageSpec {
                    source_sha256: "a".repeat(64),
                    strength: 0.25,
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
        .unwrap_err();
        assert!(error.contains("macOS with Metal"), "{error}");
        println!("DMS039 image_to_image skipped: {error}");
        (
            0,
            serde_json::json!({
                "status": "skipped",
                "reason": error,
                "unsupportedRequestRejected": true,
            }),
        )
    };

    let listed = gallery::list_outputs(&generation.paths.outputs_dir).unwrap();
    assert_eq!(
        listed.len(),
        cases.len() + 1 + image_count,
        "Gallery lists every saved image"
    );
    fs::write(
        artifacts.join("report.json"),
        serde_json::to_string_pretty(&serde_json::json!({
            "runtime": runtime_info,
            "recipe": {"id": recipe.id, "revision": recipe.revision},
            "imageToImage": image_report,
            "cases": report,
        }))
        .unwrap()
            + "\n",
    )
    .unwrap();
    drop(generation);
    fs::rename(paths.data_dir().join("outputs"), artifacts.join("outputs")).unwrap();
    fs::remove_dir_all(paths.data_dir()).unwrap();
    fs::remove_dir_all(paths.cache_dir()).unwrap();
    println!(
        "DMS039 report written to {}",
        artifacts.join("report.json").display()
    );
}
