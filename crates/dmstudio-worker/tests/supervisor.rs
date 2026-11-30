use dmstudio_resolver::{
    estimate_fit, FitProfile, FitQuery, GpuMemory, GpuMemoryKind, HardwareSnapshot,
    MemoryRequirement,
};
use dmstudio_worker::backend::Backend;
use dmstudio_worker::inpaint::InpaintRegion;
use dmstudio_worker::protocol::{
    ComponentSlot, FeatherPlacement, GenerationStage, MaskedContent, ModelComponent, Sampler,
    SamplingOptions, WorkerImageInput, WorkerLora, WorkerMaskInput, WorkerReferenceImage,
};
use dmstudio_worker::queue::GenerationFailure;
use dmstudio_worker::supervisor::{
    GenerationRequest, GenerationUpdate, WorkerConfig, WorkerError, WorkerSupervisor,
};
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

static NEXT_MARKER: AtomicU64 = AtomicU64::new(0);

#[test]
fn reference_image_requires_worker_capability_and_is_sent_without_strength() {
    let hash = "c".repeat(64);
    let image = WorkerReferenceImage {
        path: format!("/sources/{hash}.png"),
        sha256: hash,
    };
    let log = test_marker();
    let mut legacy = config("legacy-no-lora", None);
    legacy.environment.push((
        OsString::from("DMS_FAKE_WORKER_REQUEST_LOG"),
        log.clone().into_os_string(),
    ));
    let error = WorkerSupervisor::new(legacy)
        .generate_with_reference(&request(), &image, &AtomicBool::new(false), |_| {})
        .unwrap_err();
    assert!(matches!(error, WorkerError::Protocol(message) if message.contains("reference-image")));
    assert!(!log.exists());

    let mut modern = config("normal", None);
    modern.environment.push((
        OsString::from("DMS_FAKE_WORKER_REQUEST_LOG"),
        log.clone().into_os_string(),
    ));
    WorkerSupervisor::new(modern)
        .generate_with_reference(&request(), &image, &AtomicBool::new(false), |_| {})
        .unwrap();
    let command: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(log).unwrap()).unwrap();
    assert_eq!(command["type"], "generate_with_reference");
    assert_eq!(command["image"]["sha256"], image.sha256);
    assert!(command["image"].get("strength").is_none());
}

fn test_marker() -> PathBuf {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tmp/dms024-worker-tests");
    std::fs::create_dir_all(&root).expect("create repository-local test artifacts");
    root.join(format!(
        "worker-{}-{}.marker",
        std::process::id(),
        NEXT_MARKER.fetch_add(1, Ordering::Relaxed)
    ))
}

fn config(mode: &str, marker: Option<PathBuf>) -> WorkerConfig {
    let mut environment = vec![
        (OsString::from("DMS_FAKE_WORKER_MODE"), OsString::from(mode)),
        (OsString::from("DMS_FLASH_ATTN"), OsString::from("on")),
    ];
    if let Some(marker) = marker {
        environment.push((
            OsString::from("DMS_FAKE_WORKER_MARKER"),
            marker.into_os_string(),
        ));
    }
    WorkerConfig {
        executable: PathBuf::from(env!("CARGO_BIN_EXE_dmstudio-worker-fake")),
        arguments: Vec::new(),
        environment,
        bridge_library: None,
        backend: Backend::for_current_platform().unwrap_or(Backend::Metal),
        startup_timeout: Duration::from_secs(10),
        request_timeout: Duration::from_millis(250),
        idle_ttl: Duration::from_secs(30),
    }
}

fn request() -> GenerationRequest {
    GenerationRequest {
        job_id: "job-test".to_owned(),
        model_path: "/models/test.safetensors".to_owned(),
        output_path: "/outputs/test.ppm".to_owned(),
        prompt: "test image".to_owned(),
        width: 64,
        height: 64,
        steps: 2,
        seed: 42,
        sampling: SamplingOptions::default(),
        preview_path: None,
        hardware_key: Some("test-device".to_owned()),
        fit_query: FitQuery {
            recipe_id: "sd15".to_owned(),
            quantization: Some("f16".to_owned()),
            width: 64,
            height: 64,
            workload: None,
        },
        offload_retry_profile: None,
        components: Vec::new(),
    }
}

fn component_request() -> GenerationRequest {
    let mut request = request();
    request.model_path.clear();
    request.components = vec![
        ModelComponent {
            slot: ComponentSlot::DiffusionModel,
            path: "/models/flux.gguf".to_owned(),
        },
        ModelComponent {
            slot: ComponentSlot::ClipL,
            path: "/models/clip_l.safetensors".to_owned(),
        },
        ModelComponent {
            slot: ComponentSlot::T5xxl,
            path: "/models/t5xxl.safetensors".to_owned(),
        },
        ModelComponent {
            slot: ComponentSlot::Vae,
            path: "/models/ae.safetensors".to_owned(),
        },
    ];
    request
}

#[test]
fn resident_models_are_reported_limited_unloaded_and_cleared() {
    let supervisor = WorkerSupervisor::new(config("normal", None));
    assert!(supervisor.resident_models().models.is_empty());
    let model = |path: &str| GenerationRequest {
        model_path: path.to_owned(),
        ..request()
    };
    for path in ["/models/a.safetensors", "/models/b.safetensors"] {
        supervisor
            .generate(&model(path), &AtomicBool::new(false), |_, _| {})
            .unwrap();
    }
    let loaded = |supervisor: &WorkerSupervisor| {
        supervisor
            .resident_models()
            .models
            .into_iter()
            .map(|model| model.model_path)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        loaded(&supervisor),
        ["/models/b.safetensors", "/models/a.safetensors"]
    );
    assert!(!supervisor.resident_models().busy);

    let first = supervisor.resident_models().models[0].clone();
    supervisor.unload_model(&first).unwrap();
    assert_eq!(loaded(&supervisor), ["/models/a.safetensors"]);

    supervisor
        .generate(
            &model("/models/b.safetensors"),
            &AtomicBool::new(false),
            |_, _| {},
        )
        .unwrap();
    supervisor.set_resident_limit(Some(1)).unwrap();
    assert_eq!(supervisor.resident_models().limit, Some(1));
    assert_eq!(loaded(&supervisor), ["/models/b.safetensors"]);
    assert!(supervisor.set_resident_limit(Some(4)).is_err());

    supervisor.unload_all().unwrap();
    assert!(supervisor.resident_models().models.is_empty());

    // A new worker starts with the stored limit.
    supervisor
        .generate(
            &model("/models/a.safetensors"),
            &AtomicBool::new(false),
            |_, _| {},
        )
        .unwrap();
    supervisor
        .generate(
            &model("/models/b.safetensors"),
            &AtomicBool::new(false),
            |_, _| {},
        )
        .unwrap();
    assert_eq!(loaded(&supervisor), ["/models/b.safetensors"]);
}

#[test]
fn residency_changes_wait_for_a_running_generation() {
    let mut configuration = config("slow", None);
    configuration.request_timeout = Duration::from_secs(10);
    let supervisor = WorkerSupervisor::new(configuration);
    let running = supervisor.clone();
    let (progress, started) = std::sync::mpsc::channel();
    let job = thread::spawn(move || {
        running.generate(
            &GenerationRequest {
                steps: 25,
                ..request()
            },
            &AtomicBool::new(false),
            move |_, _| {
                let _ = progress.send(());
            },
        )
    });
    started
        .recv_timeout(Duration::from_secs(5))
        .expect("job started");
    assert!(supervisor.resident_models().busy);
    assert_eq!(supervisor.unload_all(), Err(WorkerError::Busy));
    let model = dmstudio_worker::protocol::ResidentModel {
        model_path: "/models/test.safetensors".to_owned(),
        components: Vec::new(),
        offload_to_cpu: false,
    };
    assert_eq!(supervisor.unload_model(&model), Err(WorkerError::Busy));
    supervisor.set_resident_limit(Some(1)).unwrap();
    assert_eq!(supervisor.resident_models().limit, Some(1));
    job.join().unwrap().unwrap();
    assert_eq!(supervisor.resident_models().models, [model]);
    supervisor
        .generate(
            &GenerationRequest {
                model_path: "/models/next.safetensors".to_owned(),
                ..request()
            },
            &AtomicBool::new(false),
            |_, _| {},
        )
        .unwrap();
    assert_eq!(supervisor.resident_models().models.len(), 1);
    assert_eq!(
        supervisor.resident_models().models[0].model_path,
        "/models/next.safetensors"
    );
}

#[test]
fn lora_jobs_require_worker_capability_and_do_not_use_measured_profiles() {
    let adapter = WorkerLora {
        path: "/models/adapter.safetensors".to_owned(),
        sha256: "a".repeat(64),
        weight: 0.5,
    };
    let log = test_marker();
    let mut configuration = config("legacy-no-lora", None);
    configuration.environment.push((
        OsString::from("DMS_FAKE_WORKER_REQUEST_LOG"),
        log.clone().into_os_string(),
    ));
    let supervisor = WorkerSupervisor::new(configuration);
    let error = supervisor
        .generate_with_loras_and_updates(
            &request(),
            std::slice::from_ref(&adapter),
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap_err();
    assert!(matches!(error, WorkerError::Protocol(message) if message.contains("LoRA")));
    assert!(
        !log.exists(),
        "an old worker must never receive the request"
    );
    supervisor
        .generate(&request(), &AtomicBool::new(false), |_, _| {})
        .unwrap();

    let mut measured = request();
    measured.fit_query.workload = Some(dmstudio_resolver::WorkloadIdentity {
        model_sha256: "a".repeat(64),
        bridge_sha256: "b".repeat(64),
        execution_policy: "test".to_owned(),
        backend: "metal".to_owned(),
        steps: measured.steps,
        prompt: measured.prompt.clone(),
    });
    assert!(matches!(
        supervisor.generate_with_loras_and_updates(
            &measured,
            &[adapter],
            &AtomicBool::new(false),
            |_| {}
        ),
        Err(WorkerError::Configuration(message)) if message.contains("LoRA")
    ));
}

#[test]
fn image_jobs_require_worker_capability_and_send_the_source_identity() {
    let image = WorkerImageInput {
        path: format!("/images/{}.png", "a".repeat(64)),
        sha256: "a".repeat(64),
        strength: 0.5,
    };
    let log = test_marker();
    let mut configuration = config("legacy-no-image", None);
    configuration.environment.push((
        OsString::from("DMS_FAKE_WORKER_REQUEST_LOG"),
        log.clone().into_os_string(),
    ));
    let supervisor = WorkerSupervisor::new(configuration);
    let error = supervisor
        .generate_with_image(&request(), &image, &AtomicBool::new(false), |_| {})
        .unwrap_err();
    assert!(
        matches!(&error, WorkerError::Protocol(message) if message.contains("image-to-image")),
        "unexpected error: {error:?}"
    );
    assert!(
        !log.exists(),
        "an old worker must never receive the image request"
    );

    let log = test_marker();
    let mut configuration = config("normal", None);
    configuration.environment.push((
        OsString::from("DMS_FAKE_WORKER_REQUEST_LOG"),
        log.clone().into_os_string(),
    ));
    WorkerSupervisor::new(configuration)
        .generate_with_image(&request(), &image, &AtomicBool::new(false), |_| {})
        .unwrap();
    let logged = std::fs::read_to_string(log).unwrap();
    assert!(logged.contains("\"generate_with_image\""));
    assert!(logged.contains(&image.sha256));
    assert!(logged.contains("\"strength\":0.5"));

    let log = test_marker();
    let mut configuration = config("normal", None);
    configuration.environment.push((
        OsString::from("DMS_FAKE_WORKER_REQUEST_LOG"),
        log.clone().into_os_string(),
    ));
    WorkerSupervisor::new(configuration)
        .generate_with_image(
            &component_request(),
            &image,
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap();
    let logged: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(log).unwrap()).unwrap();
    assert_eq!(
        logged["generation"]["components"].as_array().unwrap().len(),
        4
    );
}

#[test]
fn inpainting_requires_its_own_capability_and_sends_only_mask_identity() {
    let image = WorkerImageInput {
        path: format!("/images/{}.png", "a".repeat(64)),
        sha256: "a".repeat(64),
        strength: 0.75,
    };
    let mask = WorkerMaskInput {
        path: format!("/masks/{}.png", "b".repeat(64)),
        sha256: "b".repeat(64),
        feather: 12,
        placement: FeatherPlacement::Inside,
        region: None,
        content: MaskedContent::Original,
    };
    let log = test_marker();
    let mut configuration = config("legacy-no-mask", None);
    configuration.environment.push((
        OsString::from("DMS_FAKE_WORKER_REQUEST_LOG"),
        log.clone().into_os_string(),
    ));
    let supervisor = WorkerSupervisor::new(configuration);
    let error = supervisor
        .generate_with_mask(&request(), &image, &mask, &AtomicBool::new(false), |_| {})
        .unwrap_err();
    assert!(
        matches!(&error, WorkerError::Protocol(message) if message.contains("inpainting")),
        "unexpected error: {error:?}"
    );
    assert!(!log.exists(), "an old worker must never receive the mask");

    let log = test_marker();
    let mut configuration = config("normal", None);
    configuration.environment.push((
        OsString::from("DMS_FAKE_WORKER_REQUEST_LOG"),
        log.clone().into_os_string(),
    ));
    WorkerSupervisor::new(configuration)
        .generate_with_mask(&request(), &image, &mask, &AtomicBool::new(false), |_| {})
        .unwrap();
    let logged = std::fs::read_to_string(log).unwrap();
    assert!(logged.contains("\"generate_with_mask\""));
    assert!(logged.contains(&mask.sha256));
    assert!(logged.contains("\"feather\":12"));
    assert!(logged.contains("\"placement\":\"inside\""));
    assert!(!logged.contains("\"region\""));

    let around = WorkerMaskInput {
        region: Some(InpaintRegion {
            x: 0,
            y: 0,
            width: 64,
            height: 64,
            source_width: 128,
            source_height: 128,
        }),
        ..mask.clone()
    };
    let log = test_marker();
    let mut configuration = config("legacy-no-region", None);
    configuration.environment.push((
        OsString::from("DMS_FAKE_WORKER_REQUEST_LOG"),
        log.clone().into_os_string(),
    ));
    let supervisor = WorkerSupervisor::new(configuration);
    let error = supervisor
        .generate_with_mask(&request(), &image, &around, &AtomicBool::new(false), |_| {})
        .unwrap_err();
    assert!(
        matches!(&error, WorkerError::Protocol(message) if message.contains("around the mask")),
        "unexpected error: {error:?}"
    );
    assert!(!log.exists(), "an old worker must never receive a region");
    supervisor
        .generate_with_mask(&request(), &image, &mask, &AtomicBool::new(false), |_| {})
        .expect("whole-image masks still work on workers without the region capability");

    let fill = WorkerMaskInput {
        content: MaskedContent::Surroundings,
        ..mask.clone()
    };
    let log = test_marker();
    let mut configuration = config("legacy-no-fill", None);
    configuration.environment.push((
        OsString::from("DMS_FAKE_WORKER_REQUEST_LOG"),
        log.clone().into_os_string(),
    ));
    let supervisor = WorkerSupervisor::new(configuration);
    let error = supervisor
        .generate_with_mask(&request(), &image, &fill, &AtomicBool::new(false), |_| {})
        .unwrap_err();
    assert!(
        matches!(&error, WorkerError::Protocol(message) if message.contains("fill")),
        "unexpected error: {error:?}"
    );
    assert!(
        !log.exists(),
        "an old worker must never receive a fill request"
    );
    supervisor
        .generate_with_mask(&request(), &image, &mask, &AtomicBool::new(false), |_| {})
        .expect("original-content masks still work on workers without the fill capability");

    let log = test_marker();
    let mut configuration = config("normal", None);
    configuration.environment.push((
        OsString::from("DMS_FAKE_WORKER_REQUEST_LOG"),
        log.clone().into_os_string(),
    ));
    WorkerSupervisor::new(configuration)
        .generate_with_mask(&request(), &image, &fill, &AtomicBool::new(false), |_| {})
        .unwrap();
    assert!(std::fs::read_to_string(log)
        .unwrap()
        .contains("\"content\":\"surroundings\""));
}

#[test]
fn masked_loras_require_a_distinct_capability_and_preserve_every_input() {
    let image = WorkerImageInput {
        path: format!("/images/{}.png", "a".repeat(64)),
        sha256: "a".repeat(64),
        strength: 0.65,
    };
    let mask = WorkerMaskInput {
        path: format!("/masks/{}.png", "b".repeat(64)),
        sha256: "b".repeat(64),
        feather: 12,
        placement: FeatherPlacement::AcrossBoundary,
        region: Some(InpaintRegion {
            x: 0,
            y: 0,
            width: 64,
            height: 64,
            source_width: 128,
            source_height: 128,
        }),
        content: MaskedContent::Surroundings,
    };
    let adapter = WorkerLora {
        path: "/models/adapter.safetensors".to_owned(),
        sha256: "c".repeat(64),
        weight: 0.5,
    };
    let log = test_marker();
    let mut configuration = config("legacy-no-mask-lora", None);
    configuration.environment.push((
        OsString::from("DMS_FAKE_WORKER_REQUEST_LOG"),
        log.clone().into_os_string(),
    ));
    let supervisor = WorkerSupervisor::new(configuration);
    let error = supervisor
        .generate_with_mask_and_loras(
            &request(),
            &image,
            &mask,
            std::slice::from_ref(&adapter),
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap_err();
    assert!(
        matches!(&error, WorkerError::Protocol(message) if message.contains("inpainting") && message.contains("LoRA")),
        "unexpected error: {error:?}"
    );
    assert!(!log.exists(), "an old worker must not receive the request");
    supervisor
        .generate_with_mask(&request(), &image, &mask, &AtomicBool::new(false), |_| {})
        .expect("mask-only jobs still work with the old worker");

    for (mode, expected) in [
        ("mask-lora-no-region", "around the mask"),
        ("mask-lora-no-fill", "fill"),
    ] {
        let error = WorkerSupervisor::new(config(mode, None))
            .generate_with_mask_and_loras(
                &request(),
                &image,
                &mask,
                std::slice::from_ref(&adapter),
                &AtomicBool::new(false),
                |_| {},
            )
            .unwrap_err();
        assert!(
            matches!(&error, WorkerError::Protocol(message) if message.contains(expected)),
            "unexpected error for {mode}: {error:?}"
        );
    }

    let log = test_marker();
    let mut configuration = config("normal", None);
    configuration.environment.push((
        OsString::from("DMS_FAKE_WORKER_REQUEST_LOG"),
        log.clone().into_os_string(),
    ));
    let supervisor = WorkerSupervisor::new(configuration);
    supervisor
        .generate_with_mask_and_loras(
            &component_request(),
            &image,
            &mask,
            std::slice::from_ref(&adapter),
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap();
    let logged: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(log).unwrap()).unwrap();
    assert_eq!(logged["type"], "generate_with_mask_and_loras");
    assert_eq!(logged["image"]["sha256"], image.sha256);
    assert_eq!(logged["image"]["strength"], 0.65);
    assert_eq!(logged["mask"]["sha256"], mask.sha256);
    assert_eq!(logged["mask"]["region"]["sourceWidth"], 128);
    assert_eq!(logged["mask"]["content"], "surroundings");
    assert_eq!(logged["loras"][0]["sha256"], adapter.sha256);
    assert_eq!(logged["loras"][0]["weight"], 0.5);
    assert_eq!(
        logged["generation"]["components"].as_array().unwrap().len(),
        4
    );

    for loras in [vec![], vec![adapter.clone(), adapter.clone()]] {
        assert!(matches!(
            supervisor.generate_with_mask_and_loras(
                &request(),
                &image,
                &mask,
                &loras,
                &AtomicBool::new(false),
                |_| {}
            ),
            Err(WorkerError::Configuration(_))
        ));
    }
    let mut measured = request();
    measured.fit_query.workload = Some(dmstudio_resolver::WorkloadIdentity {
        model_sha256: "a".repeat(64),
        bridge_sha256: "b".repeat(64),
        execution_policy: "test".to_owned(),
        backend: "metal".to_owned(),
        steps: measured.steps,
        prompt: measured.prompt.clone(),
    });
    assert!(matches!(
        supervisor.generate_with_mask_and_loras(
            &measured,
            &image,
            &mask,
            &[adapter],
            &AtomicBool::new(false),
            |_| {}
        ),
        Err(WorkerError::Configuration(message)) if message.contains("LoRA")
    ));
}

#[test]
fn large_sources_require_an_explicit_worker_capability_for_both_image_commands() {
    let root = test_marker();
    std::fs::create_dir(&root).unwrap();
    let sha256 = "d".repeat(64);
    let path = root.join(format!("{sha256}.png"));
    let file = std::fs::File::create(&path).unwrap();
    let image = WorkerImageInput {
        path: path.to_string_lossy().into_owned(),
        sha256,
        strength: 0.5,
    };
    let adapter = WorkerLora {
        path: "/models/adapter.safetensors".to_owned(),
        sha256: "a".repeat(64),
        weight: 0.5,
    };

    file.set_len(16 * 1024 * 1024).unwrap();
    WorkerSupervisor::new(config("legacy-no-large", None))
        .generate_with_image(&request(), &image, &AtomicBool::new(false), |_| {})
        .expect("legacy workers must keep accepting sources at their 16 MiB limit");

    file.set_len(16 * 1024 * 1024 + 1).unwrap();
    for with_loras in [false, true] {
        let log = test_marker();
        let mut configuration = config("legacy-no-large", None);
        configuration.environment.push((
            OsString::from("DMS_FAKE_WORKER_REQUEST_LOG"),
            log.clone().into_os_string(),
        ));
        let supervisor = WorkerSupervisor::new(configuration);
        let result = if with_loras {
            supervisor.generate_with_image_and_loras(
                &request(),
                &image,
                std::slice::from_ref(&adapter),
                &AtomicBool::new(false),
                |_| {},
            )
        } else {
            supervisor.generate_with_image(&request(), &image, &AtomicBool::new(false), |_| {})
        };
        let error = result.unwrap_err();
        assert!(matches!(
            error,
            WorkerError::JobFailed { ref code, .. } if code == "source_image_worker_too_old"
        ));
        let failure = GenerationFailure::from_worker_error(&error).unwrap();
        assert!(failure.message.contains("16 MiB"));
        assert!(failure.recovery.contains("rebuild or reinstall"));
        assert!(!log.exists(), "an old worker must not receive the request");
    }

    let modern = WorkerSupervisor::new(config("normal", None));
    modern
        .generate_with_image(&request(), &image, &AtomicBool::new(false), |_| {})
        .unwrap();
    modern
        .generate_with_image_and_loras(
            &request(),
            &image,
            &[adapter],
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap();
    drop(file);
    std::fs::remove_file(path).unwrap();
    std::fs::remove_dir(root).unwrap();
}

#[test]
fn legacy_size_check_reports_missing_or_invalid_sources_as_source_errors() {
    let root = test_marker();
    std::fs::create_dir(&root).unwrap();
    let sha256 = "e".repeat(64);
    let path = root.join(format!("{sha256}.png"));
    let image = WorkerImageInput {
        path: path.to_string_lossy().into_owned(),
        sha256,
        strength: 0.5,
    };
    for exists_as_directory in [false, true] {
        if exists_as_directory {
            std::fs::create_dir(&path).unwrap();
        }
        let error = WorkerSupervisor::new(config("legacy-no-large", None))
            .generate_with_image(&request(), &image, &AtomicBool::new(false), |_| {})
            .unwrap_err();
        assert!(
            matches!(
                error,
                WorkerError::JobFailed { ref code, .. } if code == "source_image_changed"
            ),
            "{error:?}"
        );
        let failure = GenerationFailure::from_worker_error(&error).unwrap();
        assert_eq!(failure.code, "source_image_changed");
        assert!(failure.recovery.contains("Choose the image again"));
    }
    std::fs::remove_dir(path).unwrap();
    std::fs::remove_dir(root).unwrap();
}

#[test]
fn combined_jobs_require_the_combined_capability_and_transmit_both_inputs() {
    let adapter = WorkerLora {
        path: "/models/adapter.safetensors".to_owned(),
        sha256: "a".repeat(64),
        weight: 0.5,
    };
    let root = test_marker();
    std::fs::create_dir(&root).unwrap();
    let source_path = root.join(format!("{}.png", "b".repeat(64)));
    std::fs::write(&source_path, b"source").unwrap();
    let image = WorkerImageInput {
        path: source_path.to_string_lossy().into_owned(),
        sha256: "b".repeat(64),
        strength: 0.65,
    };
    let log = test_marker();
    let mut configuration = config("legacy-no-combined", None);
    configuration.environment.push((
        OsString::from("DMS_FAKE_WORKER_REQUEST_LOG"),
        log.clone().into_os_string(),
    ));
    let supervisor = WorkerSupervisor::new(configuration);
    let error = supervisor
        .generate_with_image_and_loras(
            &request(),
            &image,
            std::slice::from_ref(&adapter),
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap_err();
    assert!(
        matches!(&error, WorkerError::Protocol(message) if message.contains("image-to-image") && message.contains("LoRA")),
        "unexpected error: {error:?}"
    );
    assert!(
        !log.exists(),
        "an old worker must never receive the request"
    );
    supervisor
        .generate_with_image(&request(), &image, &AtomicBool::new(false), |_| {})
        .unwrap();
    supervisor
        .generate_with_loras_and_updates(
            &request(),
            std::slice::from_ref(&adapter),
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap();

    let log = test_marker();
    let mut configuration = config("normal", None);
    configuration.environment.push((
        OsString::from("DMS_FAKE_WORKER_REQUEST_LOG"),
        log.clone().into_os_string(),
    ));
    WorkerSupervisor::new(configuration)
        .generate_with_image_and_loras(
            &component_request(),
            &image,
            std::slice::from_ref(&adapter),
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap();
    let logged: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(log).unwrap()).unwrap();
    assert_eq!(logged["type"], "generate_with_image_and_loras");
    assert_eq!(logged["image"]["sha256"], image.sha256);
    assert_eq!(logged["image"]["strength"], 0.65);
    assert_eq!(logged["loras"][0]["sha256"], adapter.sha256);
    assert_eq!(logged["loras"][0]["weight"], 0.5);
    assert_eq!(
        logged["generation"]["components"].as_array().unwrap().len(),
        4
    );

    let supervisor = WorkerSupervisor::new(config("normal", None));
    assert!(matches!(
        supervisor.generate_with_image_and_loras(
            &request(),
            &image,
            &[],
            &AtomicBool::new(false),
            |_| {}
        ),
        Err(WorkerError::Configuration(_))
    ));
    let mut measured = request();
    measured.fit_query.workload = Some(dmstudio_resolver::WorkloadIdentity {
        model_sha256: "a".repeat(64),
        bridge_sha256: "b".repeat(64),
        execution_policy: "test".to_owned(),
        backend: "metal".to_owned(),
        steps: measured.steps,
        prompt: measured.prompt.clone(),
    });
    assert!(matches!(
        supervisor.generate_with_image_and_loras(
            &measured,
            &image,
            &[adapter],
            &AtomicBool::new(false),
            |_| {}
        ),
        Err(WorkerError::Configuration(_))
    ));
    std::fs::remove_file(source_path).unwrap();
    std::fs::remove_dir(root).unwrap();
}

#[cfg(target_os = "windows")]
#[test]
fn starts_worker_without_a_console_window() {
    #[link(name = "kernel32")]
    extern "system" {
        fn FreeConsole() -> i32;
        fn GetConsoleCP() -> u32;
    }

    const STAGE_ENV: &str = "DMS_WORKER_CONSOLE_PROBE_PARENT";
    const MARKER: &str = "worker-console-probe-parent";
    if std::env::var_os(STAGE_ENV).is_none() {
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "starts_worker_without_a_console_window",
                "--nocapture",
            ])
            .env(STAGE_ENV, "1")
            .output()
            .expect("run worker console probe");
        assert!(
            String::from_utf8_lossy(&output.stdout).contains(MARKER) && output.status.success(),
            "worker console probe failed:\n{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }

    // SAFETY: This dedicated subprocess has piped standard I/O.
    let code_page = unsafe {
        FreeConsole();
        GetConsoleCP()
    };
    assert_eq!(code_page, 0, "detach the probe's console");
    println!("{MARKER}");
    let supervisor = WorkerSupervisor::new(config("require-no-console", None));
    supervisor
        .generate(&request(), &AtomicBool::new(false), |_, _| {})
        .expect("windowless worker should complete generation");
}

#[test]
fn forwards_role_specific_components_to_the_worker_without_a_model_path() {
    let log = test_marker();
    let mut configuration = config("normal", None);
    configuration.environment.push((
        OsString::from("DMS_FAKE_WORKER_REQUEST_LOG"),
        log.clone().into_os_string(),
    ));
    let supervisor = WorkerSupervisor::new(configuration);
    supervisor
        .generate(&component_request(), &AtomicBool::new(false), |_, _| {})
        .unwrap();
    let sent: serde_json::Value =
        serde_json::from_str(std::fs::read_to_string(&log).unwrap().trim()).unwrap();
    assert!(sent.get("model_path").is_none());
    assert_eq!(sent["components"][0]["slot"], "diffusion_model");
    assert_eq!(sent["components"][0]["path"], "/models/flux.gguf");
    assert_eq!(sent["components"][3]["slot"], "vae");
    assert_eq!(sent["components"].as_array().unwrap().len(), 4);
}

#[test]
fn extended_components_require_worker_capability_and_are_forwarded() {
    let mut generation = component_request();
    generation.components.extend([
        ModelComponent {
            slot: ComponentSlot::Llm,
            path: "/models/encoder.gguf".into(),
        },
        ModelComponent {
            slot: ComponentSlot::LlmVision,
            path: "/models/vision.gguf".into(),
        },
        ModelComponent {
            slot: ComponentSlot::Tokenizer,
            path: "/models/tokenizer.json".into(),
        },
    ]);

    let log = test_marker();
    let mut configuration = config("normal", None);
    configuration.environment.push((
        OsString::from("DMS_FAKE_WORKER_REQUEST_LOG"),
        log.clone().into_os_string(),
    ));
    WorkerSupervisor::new(configuration)
        .generate(&generation, &AtomicBool::new(false), |_, _| {})
        .unwrap();
    let sent: serde_json::Value =
        serde_json::from_str(std::fs::read_to_string(&log).unwrap().trim()).unwrap();
    let slots = sent["components"].as_array().unwrap();
    assert_eq!(slots[4]["slot"], "llm");
    assert_eq!(slots[5]["slot"], "llm_vision");
    assert_eq!(slots[6]["slot"], "tokenizer");

    let error = WorkerSupervisor::new(config("legacy-no-lora", None))
        .generate(&generation, &AtomicBool::new(false), |_, _| {})
        .unwrap_err();
    assert!(error
        .to_string()
        .contains("does not support extended model components"));
}

#[test]
fn custom_sampling_schedule_requires_worker_capability_and_is_forwarded() {
    let mut generation = request();
    generation.steps = 3;
    generation.sampling.flow_shift = Some(3.0);
    generation.sampling.sigmas = Some(vec![1.0, 0.875, 0.5, 0.0]);

    let log = test_marker();
    let mut configuration = config("normal", None);
    configuration.environment.push((
        OsString::from("DMS_FAKE_WORKER_REQUEST_LOG"),
        log.clone().into_os_string(),
    ));
    WorkerSupervisor::new(configuration)
        .generate(&generation, &AtomicBool::new(false), |_, _| {})
        .unwrap();
    let sent: serde_json::Value =
        serde_json::from_str(std::fs::read_to_string(&log).unwrap().trim()).unwrap();
    assert_eq!(sent["flow_shift"], 3.0);
    assert_eq!(sent["sigmas"], serde_json::json!([1.0, 0.875, 0.5, 0.0]));

    assert!(matches!(
        WorkerSupervisor::new(config("legacy-no-lora", None))
            .generate(&generation, &AtomicBool::new(false), |_, _| {}),
        Err(WorkerError::Protocol(message)) if message.contains("sampling schedules")
    ));
}

#[test]
fn rejects_requests_without_exactly_one_model_form_before_starting_a_worker() {
    let starts = test_marker();
    let supervisor = WorkerSupervisor::new(config("normal", Some(starts.clone())));
    let mut both = component_request();
    both.model_path = "/models/test.safetensors".to_owned();
    let mut neither = component_request();
    neither.components.clear();
    let mut missing_diffusion_model = component_request();
    missing_diffusion_model.components.remove(0);
    for invalid in [both, neither, missing_diffusion_model] {
        assert!(matches!(
            supervisor.generate(&invalid, &AtomicBool::new(false), |_, _| {}),
            Err(WorkerError::Configuration(_))
        ));
    }
    assert!(
        !starts.exists(),
        "no worker should start for an invalid request"
    );
}

#[test]
fn measured_workload_identities_apply_only_to_single_checkpoint_requests() {
    use dmstudio_worker::supervisor::EXECUTION_POLICY;
    let mut configuration = config("normal", None);
    configuration.bridge_library = Some(test_marker());
    let supervisor = WorkerSupervisor::new(configuration.clone());
    let mut measured = component_request();
    measured.fit_query.workload = Some(dmstudio_resolver::WorkloadIdentity {
        model_sha256: "0".repeat(64),
        bridge_sha256: "0".repeat(64),
        execution_policy: EXECUTION_POLICY.to_owned(),
        backend: configuration.backend.as_str().to_owned(),
        steps: measured.steps,
        prompt: measured.prompt.clone(),
    });
    assert!(matches!(
        supervisor.generate(&measured, &AtomicBool::new(false), |_, _| {}),
        Err(WorkerError::Configuration(message)) if message.contains("single checkpoint")
    ));
}

#[test]
fn streams_progress_and_completes_generation_requests() {
    let supervisor = WorkerSupervisor::new(config("normal", None));
    let progress = Arc::new(std::sync::Mutex::new(Vec::new()));
    let progress_sink = Arc::clone(&progress);
    let output = supervisor
        .generate(&request(), &AtomicBool::new(false), |step, total| {
            progress_sink.lock().unwrap().push((step, total));
        })
        .unwrap();
    assert_eq!(output, "/outputs/test.ppm");
    assert_eq!(*progress.lock().unwrap(), [(1, 2)]);
}

#[test]
fn verifies_actual_checkpoint_bridge_and_settings_before_using_measured_identity() {
    use dmstudio_worker::supervisor::{file_sha256, EXECUTION_POLICY};
    let model = test_marker();
    let bridge = test_marker();
    let starts = test_marker();
    std::fs::write(&model, b"model fixture").unwrap();
    std::fs::write(&bridge, b"abc").unwrap();
    assert_eq!(
        file_sha256(&bridge).unwrap(),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    let mut configuration = config("normal", Some(starts.clone()));
    configuration.bridge_library = Some(bridge.clone());
    let mut measured = request();
    measured.model_path = model.to_string_lossy().into_owned();
    measured.fit_query.workload = Some(dmstudio_resolver::WorkloadIdentity {
        model_sha256: file_sha256(&model).unwrap(),
        bridge_sha256: file_sha256(&bridge).unwrap(),
        execution_policy: EXECUTION_POLICY.to_owned(),
        backend: configuration.backend.as_str().to_owned(),
        steps: measured.steps,
        prompt: measured.prompt.clone(),
    });
    let supervisor = WorkerSupervisor::new(configuration);
    let mut unmeasured = measured.clone();
    unmeasured.fit_query.workload = None;
    supervisor
        .generate(&unmeasured, &AtomicBool::new(false), |_, _| {})
        .unwrap();
    assert_eq!(
        supervisor
            .generate(&measured, &AtomicBool::new(false), |_, _| {})
            .unwrap(),
        measured.output_path
    );
    supervisor
        .generate(&measured, &AtomicBool::new(false), |_, _| {})
        .unwrap();
    assert_eq!(std::fs::read_to_string(&starts).unwrap().lines().count(), 2,
        "verified identity must replace an unmeasured resident worker, then reuse the matching worker");
    for field in [
        "model", "bridge", "policy", "backend", "steps", "prompt", "width", "height", "sampling",
        "preview",
    ] {
        let mut invalid = measured.clone();
        let identity = invalid.fit_query.workload.as_mut().unwrap();
        match field {
            "model" => identity.model_sha256 = "0".repeat(64),
            "bridge" => identity.bridge_sha256 = "0".repeat(64),
            "policy" => identity.execution_policy.push_str("-changed"),
            "backend" => identity.backend = "wrong".to_owned(),
            "steps" => invalid.steps += 1,
            "prompt" => invalid.prompt.push('!'),
            "width" => invalid.width += 1,
            "height" => invalid.height += 1,
            "sampling" => invalid.sampling.negative_prompt = Some("blurry".to_owned()),
            "preview" => invalid.preview_path = Some("/outputs/test.preview.ppm".to_owned()),
            _ => unreachable!(),
        }
        std::fs::write(&model, b"changed model fixture").unwrap();
        let mut changed = measured.clone();
        changed.fit_query.workload.as_mut().unwrap().model_sha256 = file_sha256(&model).unwrap();
        supervisor
            .generate(&changed, &AtomicBool::new(false), |_, _| {})
            .unwrap();
        assert_eq!(
            std::fs::read_to_string(&starts).unwrap().lines().count(),
            3,
            "changed identity must discard the previous resident model and bridge"
        );
        assert!(
            matches!(
                supervisor.generate(&invalid, &AtomicBool::new(false), |_, _| {}),
                Err(WorkerError::Configuration(_))
            ),
            "{field} must fail"
        );
    }
    let mut unconfigured = config("normal", None);
    assert!(
        matches!(WorkerSupervisor::new(unconfigured.clone()).generate(&measured, &AtomicBool::new(false), |_, _| {}),
        Err(WorkerError::Configuration(message)) if message.contains("requires a native bridge"))
    );
    unconfigured.bridge_library = Some(bridge.clone());
    std::fs::remove_file(&model).unwrap();
    assert!(
        matches!(WorkerSupervisor::new(unconfigured).generate(&measured, &AtomicBool::new(false), |_, _| {}),
        Err(WorkerError::Configuration(message)) if message.contains("cannot verify model"))
    );
    std::fs::write(&model, b"model fixture").unwrap();
    std::fs::remove_file(&bridge).unwrap();
    assert!(
        matches!(supervisor.generate(&measured, &AtomicBool::new(false), |_, _| {}),
        Err(WorkerError::Configuration(message)) if message.contains("cannot verify bridge"))
    );
    std::fs::remove_file(&model).unwrap();
    std::fs::remove_file(starts).unwrap();
}

#[test]
fn execution_policy_identifies_enabled_flash_attention() {
    assert!(
        dmstudio_worker::supervisor::EXECUTION_POLICY.contains("flash-attn-on"),
        "the execution policy must distinguish the deterministic attention mode"
    );
}

#[test]
fn rejects_an_enabled_attention_reference_when_the_worker_override_is_off() {
    use dmstudio_worker::supervisor::{file_sha256, EXECUTION_POLICY};

    let model = test_marker();
    let bridge = test_marker();
    let starts = test_marker();
    std::fs::write(&model, b"model fixture").unwrap();
    std::fs::write(&bridge, b"bridge fixture").unwrap();
    let mut configuration = config("normal", Some(starts.clone()));
    configuration.bridge_library = Some(bridge.clone());
    configuration
        .environment
        .push((OsString::from("DMS_FLASH_ATTN"), OsString::from("off")));
    let mut measured = request();
    measured.model_path = model.to_string_lossy().into_owned();
    measured.fit_query.workload = Some(dmstudio_resolver::WorkloadIdentity {
        model_sha256: file_sha256(&model).unwrap(),
        bridge_sha256: file_sha256(&bridge).unwrap(),
        execution_policy: EXECUTION_POLICY.to_owned(),
        backend: configuration.backend.as_str().to_owned(),
        steps: measured.steps,
        prompt: measured.prompt.clone(),
    });

    let result = WorkerSupervisor::new(configuration).generate(
        &measured,
        &AtomicBool::new(false),
        |_, _| {},
    );
    assert!(
        matches!(result, Err(WorkerError::Configuration(message)) if message.contains("measured workload")),
        "a reference measured with flash attention on must not be used when it is off"
    );
    assert!(
        !starts.exists(),
        "a mismatched workload must not start a worker"
    );
    std::fs::remove_file(model).unwrap();
    std::fs::remove_file(bridge).unwrap();
}

#[test]
fn rejects_invalid_flash_attention_configuration_before_starting_a_worker() {
    let starts = test_marker();
    let mut configuration = config("normal", Some(starts.clone()));
    configuration
        .environment
        .push((OsString::from("DMS_FLASH_ATTN"), OsString::from("auto")));

    let result = WorkerSupervisor::new(configuration).generate(
        &request(),
        &AtomicBool::new(false),
        |_, _| {},
    );
    assert!(
        matches!(result, Err(WorkerError::Configuration(message)) if message.contains("DMS_FLASH_ATTN")),
        "invalid attention modes must be reported explicitly"
    );
    assert!(
        !starts.exists(),
        "invalid configuration must not start a worker"
    );
}

#[test]
fn last_explicit_attention_override_determines_the_worker_policy() {
    use dmstudio_worker::supervisor::{FlashAttentionMode, EXECUTION_POLICY};

    let mut configuration = config("normal", None);
    configuration
        .environment
        .push((OsString::from("DMS_FLASH_ATTN"), OsString::from("off")));
    assert_eq!(
        WorkerSupervisor::new(configuration.clone()).execution_policy(),
        Ok(FlashAttentionMode::Off.execution_policy())
    );
    configuration
        .environment
        .push((OsString::from("DMS_FLASH_ATTN"), OsString::from("on")));
    assert_eq!(
        WorkerSupervisor::new(configuration).execution_policy(),
        Ok(EXECUTION_POLICY)
    );
}

#[test]
fn reports_worker_crashes_with_stderr_diagnostics_and_restarts_on_next_job() {
    let marker = test_marker();
    let supervisor = WorkerSupervisor::new(config("crash-once", Some(marker.clone())));
    let error = supervisor
        .generate(&request(), &AtomicBool::new(false), |_, _| {})
        .unwrap_err();
    assert!(matches!(error, WorkerError::WorkerExited(_)), "{error}");
    assert!(error.to_string().contains("fake worker crash diagnostic"));
    assert_eq!(
        supervisor
            .generate(&request(), &AtomicBool::new(false), |_, _| {})
            .unwrap(),
        "/outputs/test.ppm"
    );
    std::fs::remove_file(marker).unwrap();
}

#[test]
fn preserves_the_unterminated_stderr_tail_after_an_immediate_mid_job_crash() {
    for _ in 0..20 {
        let marker = test_marker();
        let mut configuration = config("crash-mid-job-stderr-tail-once", Some(marker.clone()));
        configuration.request_timeout = Duration::from_secs(10);
        let supervisor = WorkerSupervisor::new(configuration);
        let mut progress = Vec::new();
        let error = supervisor
            .generate(&request(), &AtomicBool::new(false), |step, total| {
                progress.push((step, total));
            })
            .unwrap_err();
        assert!(matches!(error, WorkerError::WorkerExited(_)), "{error}");
        assert_eq!(progress, [(1, 2)]);
        assert!(
            error
                .to_string()
                .ends_with("fake worker crashed mid-generation"),
            "{error}"
        );
        assert!(
            error.to_string().len() < 33 * 1024,
            "stderr diagnostics must remain bounded"
        );
        assert_eq!(
            supervisor
                .generate(&request(), &AtomicBool::new(false), |_, _| {})
                .unwrap(),
            "/outputs/test.ppm"
        );
        std::fs::remove_file(marker).unwrap();
    }
}

#[test]
fn restarts_after_worker_job_failures() {
    let marker = test_marker();
    let supervisor = WorkerSupervisor::new(config("failed-once", Some(marker.clone())));
    assert!(matches!(
        supervisor.generate(&request(), &AtomicBool::new(false), |_, _| {}),
        Err(WorkerError::JobFailed { code, .. }) if code == "inference_failed"
    ));
    assert_eq!(
        supervisor
            .generate(&request(), &AtomicBool::new(false), |_, _| {})
            .unwrap(),
        "/outputs/test.ppm"
    );
    std::fs::remove_file(marker).unwrap();
}

#[test]
fn retries_explicit_out_of_memory_once_with_cpu_offload_when_profile_allows_it() {
    let marker = test_marker();
    let supervisor = WorkerSupervisor::new(config("oom-once", Some(marker.clone())));
    let mut request = request();
    request.offload_retry_profile = Some(validated_offload_profile(10_000));

    assert_eq!(
        supervisor
            .generate(&request, &AtomicBool::new(false), |_, _| {})
            .unwrap(),
        "/outputs/test.ppm"
    );
    assert_eq!(std::fs::read_to_string(&marker).unwrap().lines().count(), 2);
    std::fs::remove_file(marker).unwrap();
}

#[test]
fn starts_with_offload_when_only_the_measured_offload_profile_fits() {
    let marker = test_marker();
    let supervisor = WorkerSupervisor::new(config("oom-once", Some(marker.clone())));
    let mut request = request();
    request.offload_retry_profile = Some(validated_offload_profile(5_000));

    assert_eq!(
        supervisor
            .generate(&request, &AtomicBool::new(false), |_, _| {})
            .unwrap(),
        "/outputs/test.ppm"
    );
    assert_eq!(std::fs::read_to_string(&marker).unwrap().lines().count(), 1);
    std::fs::remove_file(marker).unwrap();
}

#[test]
fn rejects_a_validated_offload_profile_for_another_generation_configuration() {
    let supervisor = WorkerSupervisor::new(config("normal", None));
    let mut request = request();
    request.hardware_key = Some("different-device".to_owned());
    request.offload_retry_profile = Some(validated_offload_profile(10_000));

    assert!(matches!(
        supervisor.generate(&request, &AtomicBool::new(false), |_, _| {}),
        Err(WorkerError::Configuration(message))
            if message == "validated offload profile does not match the generation request"
    ));
}

fn validated_offload_profile(
    available_gpu_bytes: u64,
) -> dmstudio_resolver::ValidatedOffloadProfile {
    let query = FitQuery {
        recipe_id: "sd15".to_owned(),
        quantization: Some("f16".to_owned()),
        width: 64,
        height: 64,
        workload: None,
    };
    let hardware = HardwareSnapshot {
        hardware_key: Some("test-device".to_owned()),
        system_total_bytes: Some(64_000),
        system_used_bytes: Some(40_000),
        system_available_bytes: Some(24_000),
        gpu: Some(GpuMemory {
            vendor: Some("test-vendor".to_owned()),
            model: Some("test-gpu".to_owned()),
            kind: GpuMemoryKind::DiscreteVram,
            total_bytes: Some(32_000),
            available_bytes: Some(available_gpu_bytes),
            working_set_limit_bytes: None,
        }),
    };
    let fit = estimate_fit(
        &query,
        &hardware,
        &[FitProfile {
            hardware_key: "test-device".to_owned(),
            recipe_id: "sd15".to_owned(),
            quantization: Some("f16".to_owned()),
            width: 64,
            height: 64,
            standard: MemoryRequirement {
                gpu_bytes: 8_000,
                system_bytes: 12_000,
                shared_budget_bytes: None,
            },
            offload: Some(MemoryRequirement {
                gpu_bytes: 4_000,
                system_bytes: 20_000,
                shared_budget_bytes: None,
            }),
            evidence: vec!["synthetic supervisor test profile".to_owned()],
            workload: None,
            system_total_bytes: None,
        }],
    );
    fit.validated_offload_profile()
        .expect("fit has measured offload")
}

#[test]
fn does_not_retry_out_of_memory_without_a_validated_offload_profile() {
    let marker = test_marker();
    let supervisor = WorkerSupervisor::new(config("oom-once", Some(marker.clone())));

    assert!(matches!(
        supervisor.generate(&request(), &AtomicBool::new(false), |_, _| {}),
        Err(WorkerError::JobFailed { code, .. }) if code == "out_of_memory"
    ));
    assert_eq!(std::fs::read_to_string(&marker).unwrap().lines().count(), 1);
    std::fs::remove_file(marker).unwrap();
}

#[test]
fn kills_hung_workers_after_the_request_timeout() {
    let supervisor = WorkerSupervisor::new(config("hang", None));
    let error = supervisor
        .generate(&request(), &AtomicBool::new(false), |_, _| {})
        .unwrap_err();
    assert!(matches!(error, WorkerError::Timeout(_)), "{error}");
}

#[test]
fn reports_malformed_worker_messages_and_rejects_bad_handshakes() {
    let supervisor = WorkerSupervisor::new(config("malformed", None));
    assert!(matches!(
        supervisor.generate(&request(), &AtomicBool::new(false), |_, _| {}),
        Err(WorkerError::Protocol(_))
    ));

    let supervisor = WorkerSupervisor::new(config("wrong-version", None));
    assert!(matches!(
        supervisor.generate(&request(), &AtomicBool::new(false), |_, _| {}),
        Err(WorkerError::UnsupportedProtocol(_))
    ));

    let supervisor = WorkerSupervisor::new(config("backend-mismatch", None));
    assert!(matches!(
        supervisor.generate(&request(), &AtomicBool::new(false), |_, _| {}),
        Err(WorkerError::BackendMismatch { .. })
    ));
}

#[test]
fn cancellation_terminates_the_worker_and_reports_cancelled() {
    let supervisor = WorkerSupervisor::new(config("hang", None));
    let cancelled = Arc::new(AtomicBool::new(false));
    let signal = Arc::clone(&cancelled);
    let cancellation = thread::spawn(move || {
        thread::sleep(Duration::from_millis(100));
        signal.store(true, Ordering::Relaxed);
    });
    let error = supervisor
        .generate(&request(), &cancelled, |_, _| {})
        .unwrap_err();
    cancellation.join().unwrap();
    assert_eq!(error, WorkerError::Cancelled);
}

#[test]
fn unloads_idle_workers_and_starts_a_fresh_process_for_the_next_job() {
    let marker = test_marker();
    let mut config = config("normal", Some(marker.clone()));
    config.idle_ttl = Duration::from_millis(100);
    let supervisor = WorkerSupervisor::new(config);
    supervisor
        .generate(&request(), &AtomicBool::new(false), |_, _| {})
        .unwrap();
    thread::sleep(Duration::from_millis(250));
    supervisor
        .generate(&request(), &AtomicBool::new(false), |_, _| {})
        .unwrap();
    assert_eq!(std::fs::read_to_string(&marker).unwrap().lines().count(), 2);
    std::fs::remove_file(marker).unwrap();
}

#[test]
fn forwards_preview_updates_only_for_requests_that_ask_for_previews() {
    let supervisor = WorkerSupervisor::new(config("normal", None));
    let preview = test_marker().with_extension("preview.ppm");
    let mut with_preview = request();
    with_preview.preview_path = Some(preview.to_string_lossy().into_owned());
    with_preview.sampling = SamplingOptions {
        negative_prompt: Some("blurry".to_owned()),
        cfg_scale: Some(6.0),
        sampler: Some(Sampler::Euler),
        scheduler: None,
        ..SamplingOptions::default()
    };
    let mut updates = Vec::new();
    supervisor
        .generate_with_updates(&with_preview, &AtomicBool::new(false), |update| {
            updates.push(update)
        })
        .unwrap();
    assert_eq!(
        updates,
        [
            GenerationUpdate::Stage(GenerationStage::LoadingModel),
            GenerationUpdate::Stage(GenerationStage::Preparing),
            GenerationUpdate::Progress {
                step: 1,
                total_steps: 2
            },
            GenerationUpdate::Preview {
                step: 1,
                total_steps: 2
            }
        ]
    );
    assert!(
        preview.is_file(),
        "fake worker writes the requested preview"
    );
    std::fs::remove_file(preview).unwrap();

    let mut updates = Vec::new();
    supervisor
        .generate_with_updates(&request(), &AtomicBool::new(false), |update| {
            updates.push(update)
        })
        .unwrap();
    assert!(updates.iter().all(|update| matches!(
        update,
        GenerationUpdate::Progress { .. } | GenerationUpdate::Stage(_)
    )));
}

#[test]
fn reports_loading_only_when_the_model_is_not_already_resident() {
    let supervisor = WorkerSupervisor::new(config("normal", None));
    let stages = |supervisor: &WorkerSupervisor| {
        let mut stages = Vec::new();
        supervisor
            .generate_with_updates(&request(), &AtomicBool::new(false), |update| {
                if let GenerationUpdate::Stage(stage) = update {
                    stages.push(stage);
                }
            })
            .unwrap();
        stages
    };
    assert_eq!(
        stages(&supervisor),
        [GenerationStage::LoadingModel, GenerationStage::Preparing]
    );
    assert_eq!(stages(&supervisor), [GenerationStage::Preparing]);
}

#[test]
fn treats_unrequested_preview_events_as_protocol_errors() {
    let supervisor = WorkerSupervisor::new(config("unrequested-preview", None));
    assert!(matches!(
        supervisor.generate(&request(), &AtomicBool::new(false), |_, _| {}),
        Err(WorkerError::Protocol(_))
    ));
}

#[test]
fn rejects_invalid_guidance_scales_and_preview_paths_before_starting_a_worker() {
    let marker = test_marker();
    let supervisor = WorkerSupervisor::new(config("normal", Some(marker.clone())));
    for cfg in [f32::NAN, f32::INFINITY, -1.0, 100.5] {
        let mut invalid = request();
        invalid.sampling.cfg_scale = Some(cfg);
        assert!(matches!(
            supervisor.generate(&invalid, &AtomicBool::new(false), |_, _| {}),
            Err(WorkerError::Configuration(_))
        ));
    }
    for flow_shift in [f32::NAN, f32::INFINITY, 0.0, -1.0] {
        let mut invalid = request();
        invalid.sampling.flow_shift = Some(flow_shift);
        assert!(matches!(
            supervisor.generate(&invalid, &AtomicBool::new(false), |_, _| {}),
            Err(WorkerError::Configuration(_))
        ));
    }
    for (steps, sigmas) in [
        (3, vec![1.0, 0.9, 0.5]),
        (3, vec![1.0, 0.5, 0.5, 0.0]),
        (3, vec![1.0, f32::NAN, 0.5, 0.0]),
        (3, vec![1.0, 1.1, 0.5, 0.0]),
    ] {
        let mut invalid = request();
        invalid.steps = steps;
        invalid.sampling.sigmas = Some(sigmas);
        assert!(matches!(
            supervisor.generate(&invalid, &AtomicBool::new(false), |_, _| {}),
            Err(WorkerError::Configuration(_))
        ));
    }
    for path in ["", "/outputs/test.ppm"] {
        let mut invalid = request();
        invalid.preview_path = Some(path.to_owned());
        assert!(matches!(
            supervisor.generate(&invalid, &AtomicBool::new(false), |_, _| {}),
            Err(WorkerError::Configuration(_))
        ));
    }
    assert!(!marker.exists(), "invalid requests must not start a worker");
}
