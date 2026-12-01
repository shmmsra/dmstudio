//! DMS-014: fixed-seed parity (ADR-022) through the desktop app's own path.
//!
//! Starting from empty app data, each bundled stable setup's checkpoint is
//! recorded as a completed setup download would record it; Create readiness,
//! request validation, the job queue, the worker, PNG saving with embedded
//! metadata, and the gallery listing then run exactly as in the app. Only the
//! Tauri IPC layer and the React UI are bypassed.

use super::generation::{
    enqueue_job, generation_models, GenerationInput, GenerationPaths, GenerationState,
    RuntimeIdentity,
};
use super::{bundled_recipes, native_development_dir, record_setup_component};
use dmstudio_data::gallery::{self, MetadataState};
use dmstudio_data::{AppDataPaths, ComponentStore, Registry};
use dmstudio_resolver::{
    parse_parity_manifest, ssim, DependencyRole, GenerationSettings, ParityManifest, RecipeStatus,
    RgbImage, SourceReference,
};
use dmstudio_worker::backend::Backend;
use dmstudio_worker::queue::{GenerationJobStatus, SettingsKind};
use dmstudio_worker::supervisor::{file_sha256, WorkerConfig, WorkerSupervisor};
use dmstudio_worker::PINNED_RUNTIME_VERSION;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub(super) const JOB_TIMEOUT: Duration = Duration::from_secs(30 * 60);

pub(super) fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(3)
        .expect("desktop crate lives at apps/desktop/src-tauri")
        .to_path_buf()
}

pub(super) fn test_artifacts(name: &str) -> PathBuf {
    let root = repository().join("tmp");
    let Some(run_id) = std::env::var_os("DMS_TEST_RUN_ID") else {
        return root.join(name);
    };
    let run_id = run_id.to_str().filter(|value| {
        !value.is_empty()
            && value
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    });
    let root =
        root.join(run_id.expect("DMS_TEST_RUN_ID must contain only letters, digits, - or _"));
    match fs::symlink_metadata(&root) {
        Ok(metadata) => assert!(
            metadata.file_type().is_dir(),
            "test run root must be a directory"
        ),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => panic!("cannot inspect test run root: {error}"),
    }
    let artifacts = root.join(name);
    match fs::symlink_metadata(&artifacts) {
        Ok(_) => panic!("test artifacts already exist; choose a fresh DMS_TEST_RUN_ID"),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => panic!("cannot inspect test artifacts: {error}"),
    }
    artifacts
}

pub(super) fn read_saved_png(path: &Path) -> RgbImage {
    let decoder = png::Decoder::new(std::io::BufReader::new(
        fs::File::open(path).unwrap_or_else(|error| panic!("{}: {error}", path.display())),
    ));
    let mut reader = decoder.read_info().expect("read PNG header");
    let mut buffer = vec![0; reader.output_buffer_size().expect("bounded PNG")];
    let info = reader.next_frame(&mut buffer).expect("decode PNG");
    assert_eq!(
        (info.color_type, info.bit_depth),
        (png::ColorType::Rgb, png::BitDepth::Eight),
        "{} is not an 8-bit RGB PNG",
        path.display()
    );
    buffer.truncate(info.buffer_size());
    RgbImage {
        width: info.width,
        height: info.height,
        pixels: buffer,
    }
}

pub(super) fn worker_executable() -> PathBuf {
    std::env::var_os("DMS_WORKER").map_or_else(
        || {
            repository().join("target/debug").join(if cfg!(windows) {
                "dmstudio-inference-worker.exe"
            } else {
                "dmstudio-inference-worker"
            })
        },
        PathBuf::from,
    )
}

pub(super) fn bridge_library() -> PathBuf {
    std::env::var_os("DMS_SD_BRIDGE").map_or_else(
        || {
            native_development_dir().join(if cfg!(target_os = "macos") {
                "libdmstudio-sdcpp-bridge.dylib"
            } else if cfg!(windows) {
                "dmstudio-sdcpp-bridge.dll"
            } else {
                "libdmstudio-sdcpp-bridge.so"
            })
        },
        PathBuf::from,
    )
}

#[test]
#[ignore = "requires `make native`, the licensed SD 1.5 checkpoint, and a supported GPU backend"]
fn stable_setups_match_their_parity_references_through_the_app() {
    let model = PathBuf::from(std::env::var_os("DMS_SD_MODEL").expect("set DMS_SD_MODEL"));
    let model_sha256 = file_sha256(&model).expect("hash DMS_SD_MODEL");
    let executable = worker_executable();
    let bridge = bridge_library();
    assert!(
        executable.is_file() && bridge.is_file(),
        "run `make native` first (worker {}, bridge {})",
        executable.display(),
        bridge.display()
    );

    let artifacts = test_artifacts("dms014-app-path");
    if artifacts.exists() {
        fs::remove_dir_all(&artifacts).expect("clear previous run");
    }
    let paths = AppDataPaths::create(artifacts.join("app-data"), artifacts.join("app-cache"))
        .expect("create fresh app data");
    let registry = Registry::open(paths.registry_path()).unwrap();
    let store = ComponentStore::open(&paths, registry.clone()).unwrap();

    let stable = bundled_recipes()
        .unwrap()
        .into_iter()
        .filter(|bundled| bundled.recipe.status == RecipeStatus::Stable)
        .collect::<Vec<_>>();
    assert!(!stable.is_empty(), "no bundled stable setups to validate");

    let mut cases: Vec<(String, ParityManifest)> = Vec::new();
    for bundled in &stable {
        let recipe = &bundled.recipe;
        let setup_id = format!("setup:{}", recipe.id);
        let manifest_dir = repository().join("recipes/parity").join(&recipe.id);
        let manifest = parse_parity_manifest(
            &fs::read_to_string(manifest_dir.join("manifest.json")).expect("read manifest"),
        )
        .expect("valid parity manifest");
        assert_eq!(
            manifest.checkpoint_sha256, model_sha256,
            "{}: DMS_SD_MODEL is not this setup's pinned checkpoint; \
             this test currently supports one stable checkpoint",
            recipe.id
        );

        let ready_setup = |registry: &Registry, store: &ComponentStore| {
            generation_models(registry, store)
                .unwrap()
                .into_iter()
                .find(|(model, _)| model.id == setup_id)
                .unwrap_or_else(|| panic!("Create does not list {setup_id}"))
                .1
        };
        assert!(
            ready_setup(&registry, &store).is_none(),
            "{setup_id} is ready before its files were obtained"
        );

        // What a completed setup download records (DMS-012/DMS-038).
        let revision = registry
            .register_recipe_revision(&recipe.id, recipe.revision, bundled.yaml, "bundled")
            .unwrap();
        let requirement = recipe
            .dependencies
            .iter()
            .find(|requirement| requirement.role == DependencyRole::Checkpoint)
            .expect("single-checkpoint setup");
        let Some(SourceReference::HuggingFace {
            sha256: Some(pinned),
            ..
        }) = &requirement.source
        else {
            panic!("{}: checkpoint has no pinned checksum", recipe.id);
        };
        assert_eq!(*pinned, model_sha256);
        let stored = store.import_local_copy(&model).expect("store checkpoint");
        assert_eq!(stored.sha256, model_sha256);
        record_setup_component(&store, &revision, requirement, &stored).unwrap();

        let ready = ready_setup(&registry, &store).expect("setup is ready to generate");
        assert_eq!(ready.model_sha256, model_sha256);
        assert_eq!(
            (ready.settings.kind, ready.settings.revision),
            (SettingsKind::Setup, recipe.revision)
        );
        cases.push((setup_id, manifest));
    }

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
    let generation = GenerationState::new(
        worker.clone(),
        store.clone(),
        registry.clone(),
        GenerationPaths::create(paths.data_dir(), paths.cache_dir()).unwrap(),
        runtime,
        |_| {},
    );

    // Queue every case up front, as a user submitting several prompts would.
    let mut queued = Vec::new();
    for (setup_id, manifest) in &cases {
        for case in &manifest.cases {
            let job = enqueue_job(
                GenerationInput {
                    model_id: setup_id.clone(),
                    prompt: case.prompt.clone(),
                    negative_prompt: case.negative_prompt.clone().unwrap_or_default(),
                    settings: GenerationSettings {
                        width: case.width,
                        height: case.height,
                        steps: case.steps,
                        cfg_scale: case.cfg_scale,
                        sampler: case.sampler,
                        scheduler: case.scheduler,
                        flow_shift: None,
                        sigmas: None,
                    },
                    seed: Some(u64::from(case.seed)),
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
            .unwrap_or_else(|error| panic!("{}: Create rejected the case: {error}", case.id));
            queued.push((manifest, case, job.id));
        }
    }

    let mut scores = BTreeMap::new();
    let mut failures = Vec::new();
    for (manifest, case, job_id) in &queued {
        let started = Instant::now();
        let job = loop {
            let job = generation.queue.get(job_id).expect("job stays listed");
            if job.status.is_finished() {
                break job;
            }
            assert!(started.elapsed() < JOB_TIMEOUT, "{} timed out", case.id);
            std::thread::sleep(Duration::from_millis(250));
        };
        assert_eq!(
            job.status,
            GenerationJobStatus::Completed,
            "{}: {:?}",
            case.id,
            job.failure
        );
        let saved = PathBuf::from(job.output_path.expect("completed job has an output"));
        assert_eq!(
            saved,
            generation.paths.outputs_dir.join(format!("{job_id}.png"))
        );

        let MetadataState::Recorded { metadata } = gallery::read_png_metadata(&saved).unwrap().1
        else {
            panic!("{}: saved image has no DM Studio metadata", case.id);
        };
        let recipe = &stable
            .iter()
            .find(|bundled| bundled.recipe.id == manifest.recipe_id)
            .unwrap()
            .recipe;
        assert_eq!(metadata.checkpoint_sha256(), Some(model_sha256.as_str()));
        assert_eq!(
            (
                metadata.settings.kind.as_str(),
                metadata.settings.id.as_str(),
                metadata.settings.revision
            ),
            ("setup", recipe.id.as_str(), recipe.revision)
        );
        assert_eq!(metadata.prompt, case.prompt);
        assert_eq!(
            metadata.negative_prompt,
            case.negative_prompt.clone().unwrap_or_default()
        );
        assert_eq!(metadata.seed, i64::from(case.seed));
        assert_eq!(
            (metadata.width, metadata.height, metadata.steps),
            (case.width, case.height, case.steps)
        );
        assert_eq!(f64::from(metadata.cfg_scale), case.cfg_scale);
        assert_eq!(metadata.runtime.version, PINNED_RUNTIME_VERSION);
        assert_eq!(metadata.runtime, runtime_info);

        let references = repository()
            .join("recipes/parity")
            .join(&manifest.recipe_id);
        let reference = read_saved_png(&references.join(case.image.as_ref().unwrap()));
        let score = ssim(&reference, &read_saved_png(&saved)).expect("comparable images");
        let threshold = manifest
            .acceptance
            .as_ref()
            .expect("stable setups have an acceptance record")
            .threshold;
        println!(
            "DMS014 recipe={} case={} ssim={score:.4}",
            manifest.recipe_id, case.id
        );
        if score < threshold {
            failures.push(format!("{} {score:.4} < {threshold}", case.id));
        }
        scores.insert(format!("{}/{}", manifest.recipe_id, case.id), score);
    }

    let listed = gallery::list_outputs(&generation.paths.outputs_dir).unwrap();
    assert_eq!(
        listed.len(),
        queued.len(),
        "Gallery lists every saved image"
    );

    let report = serde_json::json!({
        "runtime": runtime_info,
        "recipes": cases
            .iter()
            .map(|(id, manifest)| (id.clone(), manifest.acceptance.as_ref().map(|a| a.threshold)))
            .collect::<BTreeMap<_, _>>(),
        "scores": scores,
    });
    fs::write(
        artifacts.join("report.json"),
        serde_json::to_string_pretty(&report).unwrap() + "\n",
    )
    .unwrap();
    // Keep the saved images and report; drop the multi-gigabyte stored checkpoint.
    drop(generation);
    fs::rename(paths.data_dir().join("outputs"), artifacts.join("outputs")).unwrap();
    fs::remove_dir_all(paths.data_dir()).unwrap();
    fs::remove_dir_all(paths.cache_dir()).unwrap();
    println!(
        "DMS014 report written to {}",
        artifacts.join("report.json").display()
    );
    assert!(failures.is_empty(), "below threshold: {failures:?}");
}
