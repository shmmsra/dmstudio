//! Native DMS-085 setup, queue, Gallery and re-run validation.

use super::app_path_parity::{
    bridge_library, read_saved_png, repository, test_artifacts, worker_executable, JOB_TIMEOUT,
};
use super::gallery::{rerun_check, rerun_check_with_inputs, RerunStatus};
use super::generation::{
    enqueue_job, enqueue_masked_job, generation_loras, generation_models, rerun_recorded_loras,
    store_generation_mask, store_source_image, GenerationInput, GenerationPaths, GenerationState,
    LoraConfirmation, LoraRerun, LoraRerunSource, LoraSelection, RuntimeIdentity,
};
use super::lora_app_path::{assert_nonblank, difference, resource_guard};
use super::{
    bundled_recipe, download_planned_components, import_local_model_file, plan_for,
    present_local_components, validate_dependency_approval, DetectionCatalog, DownloadGate,
    DownloadSession,
};
use dmstudio_data::gallery::{self, MetadataState};
use dmstudio_data::{AppDataPaths, ComponentStore, DownloadCancellation, Registry};
use dmstudio_resolver::DependencyStatus;
use dmstudio_worker::backend::Backend;
use dmstudio_worker::inpaint::InpaintArea;
use dmstudio_worker::protocol::{FeatherPlacement, MaskedContent};
use dmstudio_worker::queue::{
    GenerationJobStatus, ImageToImageSpec, InpaintingSpec, ReferenceImageSpec,
};
use dmstudio_worker::supervisor::{bytes_sha256, file_sha256, WorkerConfig, WorkerSupervisor};
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[test]
#[ignore = "requires native MOSS reference files and a live tokenizer download"]
fn moss_setup_downloads_only_the_missing_pinned_tokenizer() {
    let reference =
        PathBuf::from(std::env::var_os("DMS_MOSS_REFERENCE").expect("set DMS_MOSS_REFERENCE"));
    let run_id = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let artifacts = repository().join(format!("tmp/dms085-moss-download-{run_id}"));
    let paths = AppDataPaths::create(artifacts.join("data"), artifacts.join("cache")).unwrap();
    let registry = Registry::open(paths.registry_path()).unwrap();
    let store = ComponentStore::open(&paths, registry.clone()).unwrap();
    let catalog = DetectionCatalog::bundled().unwrap();
    for file in [
        "moss-base-q4.gguf",
        "qwen35-9b-q4.gguf",
        "flux2-vae.safetensors",
    ] {
        import_local_model_file(&reference.join(file), false, &registry, &store, &catalog)
            .unwrap_or_else(|error| panic!("{file}: {error}"));
    }
    verify_moss_tokenizer_download(&registry, &store);
    println!("MOSS download artifacts: {}", artifacts.display());
}

#[test]
#[ignore = "requires native original Qwen-Image components and the pinned bridge"]
fn original_qwen_setup_imports_generates_and_reruns_through_the_app() {
    qwen_setup_app_path(
        "DMS_QWEN_REFERENCE",
        "qwen-image",
        [
            "qwen-image-q4.gguf",
            "qwen25vl-7b-q4.gguf",
            "qwen-image-vae.safetensors",
        ],
        Some(3.0),
        20,
        false,
    );
}

#[test]
#[ignore = "requires native Qwen-Image 2.1 components and the pinned bridge"]
fn qwen_21_setup_imports_generates_and_reruns_through_the_app() {
    qwen_setup_app_path(
        "DMS_QWEN21_REFERENCE",
        "qwen-image-2-1",
        [
            "qwen21-q4.gguf",
            "qwen3vl-8b-q4.gguf",
            "qwen21-vae.safetensors",
        ],
        None,
        20,
        true,
    );
}

#[test]
#[ignore = "requires native Qwen-Image 2.1 Turbo components and the pinned bridge"]
fn qwen_21_turbo_setup_imports_generates_and_reruns_through_the_app() {
    qwen_setup_app_path(
        "DMS_QWEN21_REFERENCE",
        "qwen-image-2-1-turbo",
        [
            "qwen21-turbo-q4.gguf",
            "qwen3vl-8b-q4.gguf",
            "qwen21-vae.safetensors",
        ],
        None,
        8,
        true,
    );
}

#[test]
#[ignore = "requires Qwen-Image 2.1 Base and Turbo components, a source image, and the pinned bridge"]
fn qwen_21_reference_edits_generate_and_rerun_through_the_app() {
    let reference =
        PathBuf::from(std::env::var_os("DMS_QWEN21_REFERENCE").expect("set DMS_QWEN21_REFERENCE"));
    let source = PathBuf::from(
        std::env::var_os("DMS_QWEN21_EDIT_SOURCE").expect("set DMS_QWEN21_EDIT_SOURCE"),
    );
    let run_id = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let artifacts = repository().join(format!("tmp/dms085-qwen-edit-app-{run_id}"));
    let paths = AppDataPaths::create(artifacts.join("data"), artifacts.join("cache")).unwrap();
    let registry = Registry::open(paths.registry_path()).unwrap();
    let store = ComponentStore::open(&paths, registry.clone()).unwrap();
    let catalog = DetectionCatalog::bundled().unwrap();
    for file in [
        "qwen21-q4.gguf",
        "qwen21-turbo-q4.gguf",
        "qwen3vl-8b-q4.gguf",
        "qwen3vl-8b-mmproj-f16.gguf",
        "qwen21-vae.safetensors",
    ] {
        import_local_model_file(&reference.join(file), false, &registry, &store, &catalog)
            .unwrap_or_else(|error| panic!("{file}: {error}"));
    }
    let backend = Backend::for_current_platform().unwrap();
    assert_eq!(backend, Backend::Metal);
    let bridge = bridge_library();
    let worker = WorkerSupervisor::new(WorkerConfig {
        executable: worker_executable(),
        arguments: Vec::new(),
        environment: Vec::new(),
        bridge_library: Some(bridge.clone()),
        backend,
        startup_timeout: Duration::from_secs(10),
        request_timeout: Duration::from_secs(60 * 60),
        idle_ttl: Duration::from_secs(10 * 60),
    });
    let generation = GenerationState::new(
        worker.clone(),
        store.clone(),
        registry.clone(),
        GenerationPaths::create(paths.data_dir(), paths.cache_dir()).unwrap(),
        RuntimeIdentity::new(backend, Some(bridge)),
        |_| {},
    );
    let source_sha256 = file_sha256(&source).unwrap();
    fs::copy(
        &source,
        generation
            .paths
            .source_images_dir
            .join(format!("{source_sha256}.png")),
    )
    .unwrap();
    let prompt = "Change the red kite to a blue kite, preserving the landscape and composition.";
    for recipe_id in ["qwen-image-2-1-edit", "qwen-image-2-1-turbo-edit"] {
        let models = generation_models(&registry, &store).unwrap();
        let setup_id = format!("setup:{recipe_id}");
        let (model, ready) = models
            .iter()
            .find(|(model, _)| model.id == setup_id)
            .unwrap();
        let ready = ready
            .as_ref()
            .unwrap_or_else(|| panic!("{recipe_id} is not ready: {model:?}"));
        assert!(ready.reference_image);
        assert_eq!(ready.components.len(), 4);
        let job = enqueue_masked_job(
            GenerationInput {
                model_id: setup_id.clone(),
                prompt: prompt.to_owned(),
                negative_prompt: String::new(),
                settings: ready.options.defaults.clone(),
                seed: Some(42),
                loras: None,
                image_to_image: None,
                inpainting: None,
                lora_confirmation: None,
                reference_image: Some(ReferenceImageSpec {
                    source_sha256: source_sha256.clone(),
                }),
                lora_rerun: None,
            },
            &generation.paths,
            &registry,
            &store,
            &worker,
            &generation.queue,
            None,
        )
        .unwrap();
        let started = Instant::now();
        let job = loop {
            let job = generation.queue.get(&job.id).unwrap();
            if job.status.is_finished() {
                break job;
            }
            assert!(
                started.elapsed() < JOB_TIMEOUT,
                "{recipe_id} generation timed out"
            );
            std::thread::sleep(Duration::from_millis(250));
        };
        assert_eq!(
            job.status,
            GenerationJobStatus::Completed,
            "{:?}",
            job.failure
        );
        let output = PathBuf::from(job.output_path.unwrap());
        let MetadataState::Recorded { metadata } = gallery::read_png_metadata(&output).unwrap().1
        else {
            panic!("saved PNG has no metadata");
        };
        assert_eq!(metadata.version, gallery::REFERENCE_IMAGE_METADATA_VERSION);
        assert_eq!(
            metadata.reference_image.as_ref().unwrap().source_sha256,
            source_sha256
        );
        assert!(
            metadata.image_to_image.is_none()
                && metadata.inpainting.is_none()
                && metadata.loras.is_none()
        );
        assert_eq!(metadata.model.components.len(), 4);
        let (status, differences, rerun) = rerun_check_with_inputs(
            &metadata,
            &models,
            &generation.runtime.info(),
            &generation.paths,
        );
        assert_eq!(status, RerunStatus::Ready, "{differences:?}");
        let rerun = rerun.unwrap();
        assert_eq!(rerun.model_id, setup_id);
        assert_eq!(
            rerun.reference_image.as_ref().unwrap().source_sha256,
            source_sha256
        );
        if recipe_id == "qwen-image-2-1-turbo-edit" {
            let repeated = enqueue_masked_job(
                rerun,
                &generation.paths,
                &registry,
                &store,
                &worker,
                &generation.queue,
                None,
            )
            .unwrap();
            let started = Instant::now();
            let repeated = loop {
                let job = generation.queue.get(&repeated.id).unwrap();
                if job.status.is_finished() {
                    break job;
                }
                assert!(
                    started.elapsed() < JOB_TIMEOUT,
                    "reference re-run timed out"
                );
                std::thread::sleep(Duration::from_millis(250));
            };
            assert_eq!(
                repeated.status,
                GenerationJobStatus::Completed,
                "{:?}",
                repeated.failure
            );
            let MetadataState::Recorded {
                metadata: repeated_metadata,
            } = gallery::read_png_metadata(&PathBuf::from(repeated.output_path.unwrap()))
                .unwrap()
                .1
            else {
                panic!("re-run has no metadata");
            };
            assert_eq!(
                repeated_metadata.reference_image.unwrap().source_sha256,
                source_sha256
            );
            fs::remove_file(
                generation
                    .paths
                    .source_images_dir
                    .join(format!("{source_sha256}.png")),
            )
            .unwrap();
            let (status, _, request) = rerun_check_with_inputs(
                &metadata,
                &models,
                &generation.runtime.info(),
                &generation.paths,
            );
            assert_eq!(status, RerunStatus::Blocked);
            assert!(request.is_none());
        }
        println!(
            "{recipe_id} source: {} output: {}",
            source.display(),
            output.display()
        );
    }
    println!("Qwen edit app-path artifacts: {}", artifacts.display());
}

#[test]
#[ignore = "requires native Krea 2 Raw components and the pinned bridge"]
fn krea_raw_setup_imports_generates_and_reruns_through_the_app() {
    qwen_setup_app_path(
        "DMS_KREA_REFERENCE",
        "krea-2-raw",
        [
            "krea-raw-q4.gguf",
            "qwen3vl-4b-q4.gguf",
            "wan21-vae.safetensors",
        ],
        Some(1.15),
        52,
        false,
    );
}

#[test]
#[ignore = "requires native Krea 2 Turbo components and the pinned bridge"]
fn krea_turbo_setup_imports_generates_and_reruns_through_the_app() {
    qwen_setup_app_path(
        "DMS_KREA_REFERENCE",
        "krea-2-turbo",
        [
            "krea-turbo-q4.gguf",
            "qwen3vl-4b-q4.gguf",
            "wan21-vae.safetensors",
        ],
        Some(1.15),
        8,
        false,
    );
}

fn qwen_setup_app_path(
    reference_env: &str,
    recipe_id: &str,
    files: [&str; 3],
    flow_shift: Option<f32>,
    steps: u32,
    rgba: bool,
) {
    let reference = PathBuf::from(std::env::var_os(reference_env).expect(reference_env));
    let run_id = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let artifacts = repository().join(format!("tmp/dms085-qwen-app-{run_id}"));
    let paths = AppDataPaths::create(artifacts.join("data"), artifacts.join("cache")).unwrap();
    let registry = Registry::open(paths.registry_path()).unwrap();
    let store = ComponentStore::open(&paths, registry.clone()).unwrap();
    let catalog = DetectionCatalog::bundled().unwrap();
    for file in files {
        import_local_model_file(&reference.join(file), false, &registry, &store, &catalog)
            .unwrap_or_else(|error| panic!("{file}: {error}"));
    }
    let backend = Backend::for_current_platform().unwrap();
    let bridge = bridge_library();
    let runtime = RuntimeIdentity::new(backend, Some(bridge.clone()));
    let worker = WorkerSupervisor::new(WorkerConfig {
        executable: worker_executable(),
        arguments: Vec::new(),
        environment: Vec::new(),
        bridge_library: Some(bridge),
        backend,
        startup_timeout: Duration::from_secs(10),
        request_timeout: Duration::from_secs(60 * 60),
        idle_ttl: Duration::from_secs(10 * 60),
    });
    let generation = GenerationState::new(
        worker.clone(),
        store.clone(),
        registry.clone(),
        GenerationPaths::create(paths.data_dir(), paths.cache_dir()).unwrap(),
        runtime,
        |_| {},
    );
    let models = generation_models(&registry, &store).unwrap();
    let setup_id = format!("setup:{recipe_id}");
    let (model, ready) = models
        .iter()
        .find(|(model, _)| model.id == setup_id)
        .expect("bundled setup must be listed");
    let ready = ready
        .as_ref()
        .unwrap_or_else(|| panic!("{recipe_id} setup should be ready: {model:?}"));
    assert_eq!(ready.components.len(), 3);
    let settings = ready.options.defaults.clone();
    let prompt = if recipe_id.starts_with("krea-2-") {
        "A cat holding a sign that says Krea 2, detailed photograph"
    } else if rgba {
        "This is an RGBA image with transparency. A red paper kite flying over a blue lake. The image has an alpha channel and the background is transparent."
    } else {
        "A red paper kite flying over a blue lake, detailed photograph"
    };
    let job = enqueue_job(
        GenerationInput {
            model_id: setup_id.clone(),
            prompt: prompt.to_owned(),
            negative_prompt: String::new(),
            settings: settings.clone(),
            seed: Some(42),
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
    .unwrap();
    let started = Instant::now();
    let job = loop {
        let job = generation.queue.get(&job.id).unwrap();
        if job.status.is_finished() {
            break job;
        }
        assert!(
            started.elapsed() < JOB_TIMEOUT,
            "{recipe_id} generation timed out"
        );
        std::thread::sleep(Duration::from_millis(250));
    };
    assert_eq!(
        job.status,
        GenerationJobStatus::Completed,
        "{:?}",
        job.failure
    );
    let output = PathBuf::from(job.output_path.unwrap());
    let MetadataState::Recorded { metadata } = gallery::read_png_metadata(&output).unwrap().1
    else {
        panic!("saved PNG has no metadata");
    };
    assert_eq!(metadata.settings.id, recipe_id);
    assert_eq!(metadata.prompt, prompt);
    assert_eq!((metadata.steps, metadata.flow_shift), (steps, flow_shift));
    assert_eq!(
        metadata.sigmas,
        settings
            .sigmas
            .as_ref()
            .map(|sigmas| sigmas.iter().map(|sigma| *sigma as f32).collect())
    );
    assert_eq!(metadata.model.components.len(), 3);
    for component in &ready.components {
        assert!(metadata
            .model
            .components
            .iter()
            .any(|entry| entry.sha256 == component.sha256));
    }
    let (status, differences, rerun) = rerun_check(&metadata, &models, &generation.runtime.info());
    assert_eq!(status, RerunStatus::Ready, "{differences:?}");
    let rerun = rerun.unwrap();
    assert_eq!(rerun.model_id, setup_id);
    let mut expected = settings;
    expected.flow_shift = metadata.flow_shift.map(f64::from);
    expected.sigmas = metadata
        .sigmas
        .as_ref()
        .map(|sigmas| sigmas.iter().map(|sigma| f64::from(*sigma)).collect());
    assert_eq!(rerun.settings, expected);
    dmstudio_resolver::validate_generation_settings(&ready.options, &rerun.settings).unwrap();
    assert_eq!(rerun.seed, Some(42));
    let decoder = png::Decoder::new(std::io::BufReader::new(fs::File::open(&output).unwrap()));
    let mut reader = decoder.read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut pixels).unwrap();
    assert_eq!((info.width, info.height), (512, 512));
    assert_eq!(
        info.color_type,
        if rgba {
            png::ColorType::Rgba
        } else {
            png::ColorType::Rgb
        }
    );
    assert!(pixels.windows(2).any(|pair| pair[0] != pair[1]));
    if rgba {
        assert!(pixels.chunks_exact(4).any(|pixel| pixel[3] < 255));
    }
    assert_eq!(
        gallery::list_outputs(&generation.paths.outputs_dir)
            .unwrap()
            .len(),
        1
    );
    println!("{recipe_id} app-path artifacts: {}", artifacts.display());
}

fn verify_moss_tokenizer_download(registry: &Registry, store: &ComponentStore) {
    let bundled = bundled_recipe("moss-image-base").unwrap();
    let inventory = present_local_components(registry, store).unwrap();
    let plan = plan_for(&bundled.recipe, None, &inventory);
    assert_eq!(
        plan.components
            .iter()
            .filter(|component| component.status == DependencyStatus::Downloadable)
            .map(|component| component.requirement_id.as_str())
            .collect::<Vec<_>>(),
        ["moss-tokenizer"]
    );
    assert!(validate_dependency_approval(&plan, &plan, false).is_err());
    validate_dependency_approval(&plan, &plan, true).unwrap();
    let gate = DownloadGate::default();
    let _permit = gate.acquire().unwrap();
    let session = DownloadSession {
        gate: &gate,
        store,
        credential: None,
    };
    let downloaded = download_planned_components(
        bundled.yaml,
        &bundled.recipe,
        &plan,
        registry,
        &session,
        "moss-download-test",
        Arc::new(DownloadCancellation::default()),
        |_| {},
    )
    .unwrap();
    assert_eq!(downloaded.len(), 1);
    assert_eq!(
        downloaded[0].sha256,
        "06b9509352d2af50381ab2247e083b80d32d5c0aba91c272ca9ff729b6a0e523"
    );
    let plan = plan_for(
        &bundled.recipe,
        None,
        &present_local_components(registry, store).unwrap(),
    );
    assert!(plan
        .components
        .iter()
        .all(|component| component.status == DependencyStatus::Cached));
    let models = generation_models(registry, store).unwrap();
    assert!(models
        .iter()
        .any(|(model, ready)| model.id == "setup:moss-image-base" && ready.is_some()));
}

#[test]
#[ignore = "requires native MOSS Base and SFT components and the pinned bridge"]
fn moss_setups_import_generate_and_rerun_through_the_app() {
    moss_setup_app_path(false);
}

#[test]
#[ignore = "requires native MOSS Base and SFT components, a 512x512 source PNG, and the pinned bridge"]
fn moss_setups_edit_and_rerun_through_the_app() {
    moss_setup_app_path(true);
}

fn moss_setup_app_path(edit: bool) {
    family_setup_app_path(
        "DMS_MOSS_REFERENCE",
        &["moss-image-base", "moss-image-sft"],
        &[
            "moss-base-q4.gguf",
            "moss-sft-q4.gguf",
            "qwen35-9b-q4.gguf",
            "flux2-vae.safetensors",
            "tokenizer.json",
        ],
        (20, Some(5.0)),
        if edit { &[false, true] } else { &[] },
    );
}

#[test]
#[ignore = "requires native Krea 2 Turbo components, a 512x512 source PNG, and the pinned bridge"]
fn krea_turbo_edits_and_reruns_through_the_app() {
    family_setup_app_path(
        "DMS_KREA_REFERENCE",
        &["krea-2-turbo"],
        &[
            "krea-turbo-q4.gguf",
            "qwen3vl-4b-q4.gguf",
            "wan21-vae.safetensors",
        ],
        (8, Some(1.15)),
        &[false, true],
    );
}

#[test]
#[ignore = "requires native Qwen 2.1 Turbo components, a 512x512 source PNG, and the pinned bridge"]
fn qwen_21_turbo_image_to_image_reruns_through_the_app() {
    family_setup_app_path(
        "DMS_QWEN21_REFERENCE",
        &["qwen-image-2-1-turbo"],
        &[
            "qwen21-turbo-q4.gguf",
            "qwen3vl-8b-q4.gguf",
            "qwen21-vae.safetensors",
        ],
        (8, None),
        &[false],
    );
}

fn family_setup_app_path(
    reference_env: &str,
    recipes: &[&str],
    files: &[&str],
    sampling: (u32, Option<f32>),
    edit_modes: &[bool],
) {
    let edit = !edit_modes.is_empty();
    let reference = PathBuf::from(
        std::env::var_os(reference_env).unwrap_or_else(|| panic!("set {reference_env}")),
    );
    let run_id = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let artifacts = repository().join(format!("tmp/dms085-{}-app-{run_id}", recipes[0]));
    let paths = AppDataPaths::create(artifacts.join("data"), artifacts.join("cache")).unwrap();
    let registry = Registry::open(paths.registry_path()).unwrap();
    let store = ComponentStore::open(&paths, registry.clone()).unwrap();
    let catalog = DetectionCatalog::bundled().unwrap();

    for file in files {
        import_local_model_file(&reference.join(file), false, &registry, &store, &catalog)
            .unwrap_or_else(|error| panic!("{file}: {error}"));
    }

    let backend = Backend::for_current_platform().unwrap();
    let bridge = bridge_library();
    let runtime = RuntimeIdentity::new(backend, Some(bridge.clone()));
    let worker = WorkerSupervisor::new(WorkerConfig {
        executable: worker_executable(),
        arguments: Vec::new(),
        environment: Vec::new(),
        bridge_library: Some(bridge),
        backend,
        startup_timeout: Duration::from_secs(10),
        request_timeout: Duration::from_secs(60 * 60),
        idle_ttl: Duration::from_secs(10 * 60),
    });
    let generation = GenerationState::new(
        worker.clone(),
        store.clone(),
        registry.clone(),
        GenerationPaths::create(paths.data_dir(), paths.cache_dir()).unwrap(),
        runtime,
        |_| {},
    );

    let source = edit.then(|| {
        let source_path =
            PathBuf::from(std::env::var_os("DMS_085_SOURCE").expect("set DMS_085_SOURCE"));
        let source = read_saved_png(&source_path);
        assert_eq!((source.width, source.height), (512, 512));
        let sha = store_source_image(&generation.paths, &source_path)
            .unwrap()
            .sha256;
        let mask_pixels: Vec<u8> = (0..512 * 512)
            .map(|i| if i % 512 < 256 { 255 } else { 0 })
            .collect();
        let mut mask = Vec::new();
        let mut encoder = png::Encoder::new(&mut mask, 512, 512);
        encoder.set_color(png::ColorType::Grayscale);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&mask_pixels)
            .unwrap();
        store_generation_mask(&generation.paths, &sha, &mask).unwrap();
        (sha, source, mask_pixels, bytes_sha256(&mask))
    });
    let modes = if edit { edit_modes } else { &[false] };
    for (&recipe_id, &masked) in recipes
        .iter()
        .flat_map(|recipe_id| modes.iter().map(move |masked| (recipe_id, masked)))
    {
        let models = generation_models(&registry, &store).unwrap();
        let setup_id = format!("setup:{recipe_id}");
        let (model, ready) = models
            .iter()
            .find(|(model, _)| model.id == setup_id)
            .expect("bundled setup must be listed");
        let ready = ready.as_ref().unwrap_or_else(|| {
            panic!("{setup_id} should reuse the imported component stack: {model:?}")
        });
        assert_eq!(
            ready.components.len(),
            if recipe_id.starts_with("moss") { 4 } else { 3 }
        );
        let settings = ready.options.defaults.clone();
        let prompt = if edit {
            "A blue paper kite flying over a blue lake, detailed photograph"
        } else {
            "A small red paper kite flying over a blue lake, detailed photograph"
        };
        let image_input = source.as_ref().map(|(sha, ..)| ImageToImageSpec {
            source_sha256: sha.clone(),
            strength: 0.75,
        });
        let mask_input = source
            .as_ref()
            .filter(|_| masked)
            .map(|(_, _, _, sha)| InpaintingSpec {
                mask_sha256: sha.clone(),
                feather: 0,
                placement: FeatherPlacement::Inside,
                area: InpaintArea::WholeImage,
                region: None,
                content: MaskedContent::Original,
            });
        let job = enqueue_masked_job(
            GenerationInput {
                model_id: setup_id.clone(),
                prompt: prompt.to_owned(),
                negative_prompt: String::new(),
                settings: settings.clone(),
                seed: Some(42),
                loras: None,
                image_to_image: image_input.clone(),
                inpainting: mask_input.clone(),
                lora_confirmation: None,
                reference_image: None,
                lora_rerun: None,
            },
            &generation.paths,
            &registry,
            &store,
            &worker,
            &generation.queue,
            None,
        )
        .unwrap();
        let started = Instant::now();
        let job = loop {
            let job = generation.queue.get(&job.id).unwrap();
            if job.status.is_finished() {
                break job;
            }
            assert!(started.elapsed() < JOB_TIMEOUT, "{recipe_id} timed out");
            std::thread::sleep(Duration::from_millis(250));
        };
        assert_eq!(
            job.status,
            GenerationJobStatus::Completed,
            "{:?}",
            job.failure
        );
        let output = PathBuf::from(job.output_path.unwrap());
        let MetadataState::Recorded { metadata } = gallery::read_png_metadata(&output).unwrap().1
        else {
            panic!("saved PNG has no metadata");
        };
        assert_eq!(metadata.settings.id, recipe_id);
        assert_eq!(metadata.prompt, prompt);
        assert_eq!((metadata.steps, metadata.flow_shift), sampling);
        assert_eq!(metadata.model.components.len(), ready.components.len());
        for component in &ready.components {
            assert!(metadata
                .model
                .components
                .iter()
                .any(|entry| entry.sha256 == component.sha256));
        }
        let (status, differences, rerun) = rerun_check_with_inputs(
            &metadata,
            &models,
            &generation.runtime.info(),
            &generation.paths,
        );
        assert_eq!(status, RerunStatus::Ready, "{differences:?}");
        let rerun = rerun.unwrap();
        assert_eq!(rerun.model_id, setup_id);
        assert_eq!(
            rerun.settings,
            dmstudio_resolver::GenerationSettings {
                flow_shift: settings.flow_shift.map(|value| f64::from(value as f32)),
                sigmas: settings.sigmas.map(|values| {
                    values
                        .into_iter()
                        .map(|value| f64::from(value as f32))
                        .collect()
                }),
                ..settings
            }
        );
        assert_eq!(rerun.seed, Some(42));
        assert_eq!(rerun.image_to_image, image_input);
        assert_eq!(rerun.inpainting, mask_input);
        if recipe_id == "qwen-image-2-1-turbo" {
            let decoder =
                png::Decoder::new(std::io::BufReader::new(fs::File::open(output).unwrap()));
            let mut reader = decoder.read_info().unwrap();
            let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
            let info = reader.next_frame(&mut pixels).unwrap();
            assert_eq!(
                (info.width, info.height, info.color_type),
                (512, 512, png::ColorType::Rgba)
            );
            assert!(pixels.chunks_exact(4).any(|pixel| pixel != &pixels[..4]));
            continue;
        }
        let image = read_saved_png(&output);
        assert_eq!((image.width, image.height), (512, 512));
        assert!(image.pixels.windows(2).any(|pair| pair[0] != pair[1]));
        if let Some((_, source, mask, _)) = source.as_ref().filter(|_| masked) {
            assert!(image
                .pixels
                .chunks_exact(3)
                .zip(source.pixels.chunks_exact(3))
                .zip(mask)
                .all(|((output, original), &mask)| mask != 0 || output == original));
        }
    }
    assert_eq!(
        gallery::list_outputs(&generation.paths.outputs_dir)
            .unwrap()
            .len(),
        recipes.len() * modes.len()
    );
    assert!(fs::metadata(&artifacts).unwrap().is_dir());
    println!("{} app-path artifacts: {}", recipes[0], artifacts.display());
}

#[test]
#[ignore = "requires native MOSS Base components, the MOSS anime LoRA, and the pinned bridge"]
fn moss_base_lora_generates_and_reruns_through_the_app() {
    moss_lora_app_path("moss-image-base", "moss-base-q4.gguf");
}

#[test]
#[ignore = "requires native MOSS SFT components, the MOSS anime LoRA, and the pinned bridge"]
fn moss_sft_lora_generates_and_reruns_through_the_app() {
    moss_lora_app_path("moss-image-sft", "moss-sft-q4.gguf");
}

fn moss_lora_app_path(recipe_id: &str, diffusion: &str) {
    resource_guard();
    let reference =
        PathBuf::from(std::env::var_os("DMS_MOSS_REFERENCE").expect("set DMS_MOSS_REFERENCE"));
    let artifacts = test_artifacts(&format!("dms085-{recipe_id}-lora-app"));
    let paths = AppDataPaths::create(artifacts.join("data"), artifacts.join("cache")).unwrap();
    let registry = Registry::open(paths.registry_path()).unwrap();
    let store = ComponentStore::open(&paths, registry.clone()).unwrap();
    let catalog = DetectionCatalog::bundled().unwrap();
    for file in [
        diffusion,
        "qwen35-9b-q4.gguf",
        "flux2-vae.safetensors",
        "tokenizer.json",
        "moss-anime-comfy.safetensors",
    ] {
        import_local_model_file(&reference.join(file), false, &registry, &store, &catalog)
            .unwrap_or_else(|error| panic!("{file}: {error}"));
    }
    let adapter = generation_loras(&registry, &store)
        .unwrap()
        .into_iter()
        .find(|adapter| adapter.display_name == "moss-anime-comfy.safetensors")
        .expect("the imported LoRA is listed");
    assert_eq!(
        adapter.sha256,
        "6661f88183757c7be9044578d3907335d6abe83a736995bd502b78db2c5b83cf"
    );
    assert!(adapter.available && adapter.family.is_none());
    let selection = vec![LoraSelection {
        sha256: adapter.sha256,
        weight: 1.0,
    }];

    let backend = Backend::for_current_platform().unwrap();
    assert_eq!(backend, Backend::Metal);
    let bridge = bridge_library();
    let worker = WorkerSupervisor::new(WorkerConfig {
        executable: worker_executable(),
        arguments: Vec::new(),
        environment: Vec::new(),
        bridge_library: Some(bridge.clone()),
        backend,
        startup_timeout: Duration::from_secs(10),
        request_timeout: Duration::from_secs(60 * 60),
        idle_ttl: Duration::from_secs(10 * 60),
    });
    let generation = GenerationState::new(
        worker.clone(),
        store.clone(),
        registry.clone(),
        GenerationPaths::create(paths.data_dir(), paths.cache_dir()).unwrap(),
        RuntimeIdentity::new(backend, Some(bridge)),
        |_| {},
    );
    let models = generation_models(&registry, &store).unwrap();
    let setup_id = format!("setup:{recipe_id}");
    let (model, ready) = models
        .iter()
        .find(|(model, _)| model.id == setup_id)
        .expect("bundled setup must be listed");
    let ready = ready
        .as_ref()
        .unwrap_or_else(|| panic!("{setup_id} should be ready: {model:?}"));
    assert_eq!(ready.components.len(), 4);
    let confirmation = LoraConfirmation {
        model_sha256: ready.model_sha256.clone(),
        components: ready.components.clone(),
        loras: selection.clone(),
    };
    let prompt = "moss_seinen_style, an anime illustration of an astronaut standing on a hill beneath a starry sky";
    let input = |loras: Option<Vec<LoraSelection>>| GenerationInput {
        model_id: setup_id.clone(),
        prompt: prompt.to_owned(),
        negative_prompt: String::new(),
        settings: ready.options.defaults.clone(),
        seed: Some(42),
        lora_confirmation: loras.as_ref().map(|_| confirmation.clone()),
        loras,
        image_to_image: None,
        inpainting: None,
        reference_image: None,
        lora_rerun: None,
    };
    let run = |label: &str, input: GenerationInput, recorded: Option<&[LoraSelection]>| {
        resource_guard();
        println!("{recipe_id} starting {label}");
        let job = enqueue_masked_job(
            input,
            &generation.paths,
            &registry,
            &store,
            &worker,
            &generation.queue,
            recorded,
        )
        .unwrap();
        let started = Instant::now();
        let job = loop {
            let job = generation.queue.get(&job.id).unwrap();
            if job.status.is_finished() {
                break job;
            }
            assert!(
                started.elapsed() < JOB_TIMEOUT,
                "{recipe_id} {label} timed out"
            );
            std::thread::sleep(Duration::from_millis(250));
        };
        assert_eq!(
            job.status,
            GenerationJobStatus::Completed,
            "{recipe_id} {label}: {:?}",
            job.failure
        );
        let output = PathBuf::from(job.output_path.unwrap());
        assert_nonblank(&read_saved_png(&output), 512, 512);
        let (_, state) = gallery::read_png_metadata(&output).unwrap();
        let indexed = registry
            .list_gallery_index(&generation.paths.outputs_dir)
            .unwrap()
            .into_iter()
            .find(|entry| Some(entry.name.as_str()) == output.file_name().and_then(|n| n.to_str()))
            .expect("generated image is indexed in Gallery");
        assert_eq!(indexed.metadata, state);
        let MetadataState::Recorded { metadata } = state else {
            panic!("{recipe_id} {label} has no recorded settings");
        };
        println!("{recipe_id} {label} output: {}", output.display());
        (output, metadata)
    };

    let (baseline_path, baseline_metadata) = run("baseline", input(None), None);
    let (baseline_repeat_path, _) = run("baseline-repeat", input(None), None);
    let (lora_path, metadata) = run("lora", input(Some(selection.clone())), None);
    assert_eq!(baseline_metadata.version, gallery::METADATA_VERSION);
    assert_eq!(metadata.version, gallery::LORA_METADATA_VERSION);
    assert_eq!(metadata.settings.id, recipe_id);
    assert_eq!(metadata.prompt, prompt);
    assert_eq!(metadata.model.components.len(), 4);
    let saved_loras = metadata.loras.as_ref().unwrap();
    assert_eq!(saved_loras.len(), 1);
    assert_eq!(saved_loras[0].sha256, selection[0].sha256);
    assert_eq!(saved_loras[0].weight, selection[0].weight);
    let baseline = read_saved_png(&baseline_path);
    let variation = difference(&baseline, &read_saved_png(&baseline_repeat_path));
    let effect = difference(&baseline, &read_saved_png(&lora_path));
    println!("{recipe_id} baseline_variation={variation:.3} lora_effect={effect:.3}");
    assert!(
        effect >= 1.0 && effect >= 3.0 * variation,
        "{recipe_id}: LoRA effect is not distinguishable from baseline variation"
    );

    let (status, differences, rerun) = rerun_check_with_inputs(
        &metadata,
        &models,
        &generation.runtime.info(),
        &generation.paths,
    );
    assert_eq!(status, RerunStatus::Ready, "{differences:?}");
    let mut rerun = rerun.expect("Gallery prepares a re-run");
    assert_eq!(rerun.model_id, setup_id);
    assert_eq!(rerun.loras, Some(selection.clone()));
    assert_eq!(rerun.seed, Some(42));
    let source = LoraRerun {
        source: LoraRerunSource::Gallery {
            id: lora_path.file_name().unwrap().to_str().unwrap().to_owned(),
            sha256: file_sha256(&lora_path).unwrap(),
        },
        recorded_loras: selection.clone(),
        confirmation: None,
    };
    let recorded =
        rerun_recorded_loras(&source, &generation.paths.outputs_dir, &generation.queue).unwrap();
    assert_eq!(recorded, selection);
    rerun.lora_confirmation = Some(confirmation);
    rerun.lora_rerun = Some(source);
    let (rerun_path, rerun_metadata) = run("gallery-rerun", rerun, Some(&recorded));
    assert_eq!(rerun_metadata.loras, metadata.loras);
    let rerun_difference = difference(&read_saved_png(&lora_path), &read_saved_png(&rerun_path));
    println!("{recipe_id} rerun_difference={rerun_difference:.3}");
    assert!(
        rerun_difference <= (3.0 * variation).max(1.0),
        "{recipe_id}: Gallery re-run did not reproduce the adapter output"
    );
    println!("MOSS LoRA app-path artifacts: {}", artifacts.display());
}
