//! DMS-040: the experimental multi-file FLUX.1 schnell setup through the
//! desktop app's own path. Kept in its own module so other native app-path
//! runs do not also require the 23 GB of FLUX.1 files.

use super::app_path_parity::{
    bridge_library, read_saved_png, repository, test_artifacts, worker_executable, JOB_TIMEOUT,
};
use super::generation::{
    enqueue_job, generation_models, GenerationInput, GenerationPaths, GenerationState,
    RuntimeIdentity,
};
use super::{bundled_recipes, detect_local_model_file, local_detection_fields, DetectionCatalog};
use dmstudio_data::gallery::{self, MetadataState};
use dmstudio_data::{AppDataPaths, ComponentStore, LocalImportRecord, Registry};
use dmstudio_resolver::{ssim, GenerationSettings, RgbImage, SourceReference};
use dmstudio_worker::backend::Backend;
use dmstudio_worker::queue::{GenerationJobStatus, ImageToImageSpec};
use dmstudio_worker::supervisor::{file_sha256, WorkerConfig, WorkerSupervisor};
use std::fs;
use std::path::{Path, PathBuf};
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

/// Records a downloaded file in place (no copy) as a local import, so its
/// component row exists for the setup to claim by role.
fn record_in_place(registry: &Registry, catalog: &DetectionCatalog, path: &Path) -> String {
    let outcome = detect_local_model_file(path, catalog).expect("inspect component header");
    let (status, architecture, role, confident, format) = local_detection_fields(&outcome);
    let sha256 = file_sha256(path).expect("hash component");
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

/// From empty app data, the four pinned FLUX.1 schnell files are recorded as a
/// completed setup download would record them. Create's request validation,
/// the job queue, the worker loading role-specific components, PNG saving with
/// metadata, and the gallery listing then run every preset, a missing
/// component, a cancellation mid-run, and a following job.
#[test]
#[ignore = "requires `make native`, the 23 GB of FLUX.1 schnell files in DMS_FLUX_DIR, and a supported GPU backend"]
fn the_flux_setup_generates_at_its_presets_through_the_app() {
    use dmstudio_worker::queue::GenerationJob;
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};

    let directory = PathBuf::from(std::env::var_os("DMS_FLUX_DIR").expect("set DMS_FLUX_DIR"));
    let executable = worker_executable();
    let bridge = bridge_library();
    assert!(
        executable.is_file() && bridge.is_file(),
        "run `make native` first (worker {}, bridge {})",
        executable.display(),
        bridge.display()
    );
    let artifacts = test_artifacts("dms040-app-path");
    if artifacts.exists() {
        fs::remove_dir_all(&artifacts).expect("clear previous run");
    }
    let paths = AppDataPaths::create(artifacts.join("app-data"), artifacts.join("app-cache"))
        .expect("create fresh app data");
    let registry = Registry::open(paths.registry_path()).unwrap();
    let store = ComponentStore::open(&paths, registry.clone()).unwrap();
    let catalog = DetectionCatalog::bundled().unwrap();

    let bundled = bundled_recipes()
        .unwrap()
        .into_iter()
        .find(|bundled| bundled.recipe.id == "flux-1-schnell")
        .expect("bundled FLUX.1 schnell setup");
    let recipe = &bundled.recipe;
    let setup_id = format!("setup:{}", recipe.id);
    let setup = |registry: &Registry, store: &ComponentStore| {
        generation_models(registry, store)
            .unwrap()
            .into_iter()
            .find(|(model, _)| model.id == setup_id)
            .unwrap_or_else(|| panic!("Create does not list {setup_id}"))
    };
    assert!(setup(&registry, &store).1.is_none());

    let revision = registry
        .register_recipe_revision(&recipe.id, recipe.revision, bundled.yaml, "bundled")
        .unwrap();
    let mut files = HashMap::new();
    for requirement in &recipe.dependencies {
        let Some(SourceReference::HuggingFace {
            file,
            sha256: Some(pinned),
            ..
        }) = &requirement.source
        else {
            panic!("{} has no pinned checksum", requirement.id);
        };
        let source = directory.join(file.rsplit('/').next().unwrap());
        let path = if requirement.id == "flux-vae" {
            let isolated = artifacts.join("isolated-inputs");
            fs::create_dir_all(&isolated).expect("create isolated test inputs");
            let copy = isolated.join(source.file_name().unwrap());
            fs::copy(&source, &copy).expect("copy VAE for the missing-component test");
            copy
        } else {
            source
        };
        let sha256 = record_in_place(&registry, &catalog, &path);
        assert_eq!(&sha256, pinned, "{} is not the pinned file", path.display());
        if requirement.id == "flux-schnell-diffusion-model" {
            let (model, ready) = setup(&registry, &store);
            assert!(ready.is_none());
            let message = serde_json::to_value(&model).unwrap()["message"].clone();
            println!("DMS040 partial-setup message: {message}");
        }
        registry
            .associate_recipe_component(&revision, &sha256, requirement.role.as_str(), "verified")
            .unwrap();
        files.insert(requirement.id.clone(), (path, sha256));
    }
    let ready = setup(&registry, &store)
        .1
        .expect("FLUX.1 schnell setup is ready to generate");
    assert_eq!(ready.components.len(), 4);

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
    let input = |prompt: &str, settings: GenerationSettings, seed: u64| GenerationInput {
        model_id: setup_id.clone(),
        prompt: prompt.to_owned(),
        negative_prompt: String::new(),
        settings,
        seed: Some(seed),
        loras: None,
        image_to_image: None,
        inpainting: None,
        lora_confirmation: None,
        reference_image: None,
        lora_rerun: None,
    };
    let enqueue = |prompt: &str, settings: GenerationSettings, seed: u64| {
        enqueue_job(
            input(prompt, settings, seed),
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

    let mut guided = ready.options.defaults.clone();
    guided.cfg_scale = 3.5;
    assert!(enqueue_job(
        input("guided", guided, 1),
        &registry,
        &store,
        &worker,
        &generation.queue
    )
    .is_err());

    // A missing component makes the setup unready and names it.
    let (vae, _) = &files["flux-vae"];
    let hidden = vae.with_extension("hidden");
    fs::rename(vae, &hidden).unwrap();
    let error = enqueue_job(
        input("no vae", ready.options.defaults.clone(), 1),
        &registry,
        &store,
        &worker,
        &generation.queue,
    )
    .unwrap_err();
    fs::rename(&hidden, vae).unwrap();
    assert!(error.contains("VAE"), "{error}");
    println!("DMS040 missing-component error: {error}");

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
    let diffusion_sha = &files["flux-schnell-diffusion-model"].1;
    let mut report = Vec::new();
    for (index, (label, prompt, width, height)) in cases.into_iter().enumerate() {
        let mut settings = ready.options.defaults.clone();
        (settings.width, settings.height) = (width, height);
        let job_id = enqueue(prompt, settings, 40 + index as u64);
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
        assert_eq!(metadata.model_sha256(), Some(diffusion_sha.as_str()));
        assert_eq!(metadata.model.components.len(), 4);
        assert_eq!(metadata.model.architecture, "flux.1");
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
            "DMS040 case={label} size={width}x{height} seconds={:.1} preview_step={preview_step:?} luma_mean={mean:.1} luma_sd={deviation:.1}",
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
    let streamed_previews = !previews.lock().unwrap().is_empty();
    println!("DMS040 previews streamed: {streamed_previews}");

    // Cancel a running job after its first step; the next job still completes.
    let mut long = ready.options.defaults.clone();
    long.steps = 8;
    let cancelled_id = enqueue("a red bicycle", long, 7);
    let started = Instant::now();
    loop {
        let job = generation.queue.get(&cancelled_id).unwrap();
        if job.status == GenerationJobStatus::Running && job.step >= 1 {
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
    let (after, after_elapsed) = wait(&enqueue(
        "a blue bicycle",
        ready.options.defaults.clone(),
        8,
    ));
    assert_eq!(
        after.status,
        GenerationJobStatus::Completed,
        "{:?}",
        after.failure
    );
    println!(
        "DMS040 after-cancel seconds={:.1}",
        after_elapsed.as_secs_f64()
    );

    let (image_count, image_report) = if cfg!(target_os = "macos") && backend == Backend::Metal {
        let source_path =
            repository().join("recipes/parity/stable-diffusion-1-5/defaults-portrait.png");
        let source_image = read_saved_png(&source_path);
        let source_sha256 = file_sha256(&source_path).expect("hash source PNG");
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
        let mut image_outputs = Vec::new();
        for strength in [Some(0.25), Some(0.75), None] {
            let mut request = input(
                "A red paper kite flying over snowy mountains at sunset",
                image_settings.clone(),
                43,
            );
            request.image_to_image = strength.map(|strength| ImageToImageSpec {
                source_sha256: source_sha256.clone(),
                strength,
            });
            let job_id = enqueue_job(request, &registry, &store, &worker, &generation.queue)
                .expect("Create accepts image-to-image request")
                .id;
            let (job, elapsed) = wait(&job_id);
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
                "DMS040 image_to_image strength={strength:?} seconds={:.1}",
                elapsed.as_secs_f64()
            );
            image_outputs.push(generated);
        }
        let low_strength_ssim =
            ssim(&image_outputs[0], &source_image).expect("compare with source");
        let high_strength_ssim =
            ssim(&image_outputs[1], &source_image).expect("compare with source");
        println!(
        "DMS040 source_ssim strength_0.25={low_strength_ssim:.6} strength_0.75={high_strength_ssim:.6}"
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
        let mut request = input("a red paper kite", ready.options.defaults.clone(), 43);
        request.image_to_image = Some(ImageToImageSpec {
            source_sha256: "a".repeat(64),
            strength: 0.25,
        });
        let error =
            enqueue_job(request, &registry, &store, &worker, &generation.queue).unwrap_err();
        assert!(error.contains("macOS with Metal"), "{error}");
        println!("DMS040 image_to_image skipped: {error}");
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
            "previewsStreamed": streamed_previews,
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
        "DMS040 report written to {}",
        artifacts.join("report.json").display()
    );
}
