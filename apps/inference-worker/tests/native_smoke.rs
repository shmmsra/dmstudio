use dmstudio_worker::backend::Backend;
use dmstudio_worker::protocol::SamplingOptions;
#[cfg(target_os = "macos")]
use dmstudio_worker::protocol::{
    read_frame, write_frame, WorkerCommand, WorkerEventKind, WorkerRequest, PROTOCOL_VERSION,
};
use dmstudio_worker::supervisor::{GenerationRequest, WorkerConfig, WorkerSupervisor};
#[cfg(target_os = "macos")]
use std::io::{BufReader, BufWriter, Write};
#[cfg(target_os = "macos")]
use std::path::Path;
use std::path::PathBuf;
#[cfg(target_os = "macos")]
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::AtomicBool;
#[cfg(target_os = "macos")]
use std::sync::atomic::{AtomicU64, Ordering};
#[cfg(target_os = "macos")]
use std::sync::{mpsc, Arc};
#[cfg(target_os = "macos")]
use std::thread;
use std::time::Duration;
#[cfg(target_os = "macos")]
use std::time::{Instant, SystemTime, UNIX_EPOCH};

#[test]
fn validates_complete_nonuniform_reference_images() {
    let mut image = b"P6\n512 512\n255\n".to_vec();
    image.resize(image.len() + 512 * 512 * 3, 0);
    assert!(!valid_reference_image(&image));
    *image.last_mut().unwrap() = 1;
    assert!(valid_reference_image(&image));
    image.pop();
    assert!(!valid_reference_image(&image));
    assert!(!valid_reference_image(b"P6\n512 512\n255\n"));
}

fn valid_reference_image(image: &[u8]) -> bool {
    let Some(pixels) = image.strip_prefix(b"P6\n512 512\n255\n") else {
        return false;
    };
    pixels.len() == 512 * 512 * 3 && pixels.chunks_exact(3).any(|pixel| pixel != &pixels[..3])
}

fn meaningful_reference_image(image: &[u8]) -> bool {
    if !valid_reference_image(image) {
        return false;
    }
    let pixels = &image[b"P6\n512 512\n255\n".len()..];
    let luma = pixels
        .chunks_exact(3)
        .map(|pixel| {
            0.299 * f64::from(pixel[0]) + 0.587 * f64::from(pixel[1]) + 0.114 * f64::from(pixel[2])
        })
        .collect::<Vec<_>>();
    let mean = luma.iter().sum::<f64>() / luma.len() as f64;
    let variance = luma.iter().map(|value| (value - mean).powi(2)).sum::<f64>() / luma.len() as f64;
    mean > 8.0 && variance.sqrt() > 8.0
}

#[derive(Debug)]
struct Dms062RuntimeStages {
    text_encoding_ms: u64,
    sampling_ms: u64,
    vae_decode_ms: u64,
    tensor_load_ms: Vec<u64>,
}

fn parse_dms062_runtime_stages(log: &str) -> Result<Dms062RuntimeStages, String> {
    fn elapsed_ms(line: &str, marker: &str) -> Result<Option<u64>, String> {
        let Some((_, value)) = line.split_once(marker) else {
            return Ok(None);
        };
        if value.contains(marker) {
            return Err(format!("duplicate timing marker: {marker}"));
        }
        let seconds = value
            .split_whitespace()
            .next()
            .and_then(|value| value.strip_suffix('s'))
            .ok_or_else(|| format!("missing seconds for {marker}"))?
            .parse::<f64>()
            .map_err(|error| format!("invalid timing for {marker}: {error}"))?;
        let milliseconds = seconds * 1_000.0;
        if !milliseconds.is_finite() || !(0.0..u64::MAX as f64).contains(&milliseconds) {
            return Err(format!("out-of-range timing for {marker}"));
        }
        Ok(Some(milliseconds.round() as u64))
    }

    fn set_once(slot: &mut Option<u64>, value: u64, stage: &str) -> Result<(), String> {
        if slot.replace(value).is_some() {
            return Err(format!("duplicate {stage} timing"));
        }
        Ok(())
    }

    let mut text_encoding_ms = None;
    let mut sampling_ms = None;
    let mut vae_decode_ms = None;
    let mut tensor_load_ms = Vec::new();
    for line in log.lines() {
        if let Some(value) = elapsed_ms(line, "get_learned_condition completed, taking ")? {
            set_once(&mut text_encoding_ms, value, "text encoding")?;
        }
        if let Some(value) = elapsed_ms(line, "sampling completed, taking ")? {
            set_once(&mut sampling_ms, value, "sampling")?;
        }
        if let Some(value) = elapsed_ms(line, "decode_first_stage completed, taking ")? {
            set_once(&mut vae_decode_ms, value, "VAE decode")?;
        }
        if let Some(value) = elapsed_ms(line, "loading tensors completed, taking ")? {
            tensor_load_ms.push(value);
        }
    }
    Ok(Dms062RuntimeStages {
        text_encoding_ms: text_encoding_ms.ok_or("missing text encoding timing")?,
        sampling_ms: sampling_ms.ok_or("missing sampling timing")?,
        vae_decode_ms: vae_decode_ms.ok_or("missing VAE decode timing")?,
        tensor_load_ms,
    })
}

fn validate_dms062_attention(log: &str, cold: bool) -> Result<(), String> {
    if log.to_ascii_lowercase().contains("flash attention auto") {
        return Err("runtime ran the flash-attention auto-probe".to_owned());
    }
    let markers = log
        .lines()
        .map(str::trim)
        .filter(|line| line.starts_with("DMS052_FLASH_ATTN "))
        .collect::<Vec<_>>();
    if cold && markers == ["DMS052_FLASH_ATTN mode=on"] {
        return Ok(());
    }
    if !cold && markers.is_empty() {
        return Ok(());
    }
    Err(format!(
        "unexpected flash-attention markers for {} run: {markers:?}",
        if cold { "cold" } else { "warm" }
    ))
}

fn validate_dms062_timing_bounds(
    stages: &Dms062RuntimeStages,
    worker_wall_ms: u128,
) -> Result<(), String> {
    let allowed_ms = worker_wall_ms.saturating_add(50);
    let stage_total = u128::from(stages.text_encoding_ms)
        + u128::from(stages.sampling_ms)
        + u128::from(stages.vae_decode_ms);
    if worker_wall_ms == 0 || stage_total > allowed_ms {
        return Err(format!(
            "runtime stages total {stage_total} ms but the worker request took {worker_wall_ms} ms"
        ));
    }
    if stages
        .tensor_load_ms
        .iter()
        .any(|value| u128::from(*value) > allowed_ms)
    {
        return Err("a nested tensor-load timing exceeded the worker request".to_owned());
    }
    Ok(())
}

fn validate_dms062_clock_consistency(monotonic_ms: u128, calendar_ms: u128) -> Result<(), String> {
    if monotonic_ms == 0 || monotonic_ms.abs_diff(calendar_ms) > 1_000 {
        return Err(format!(
            "monotonic duration {monotonic_ms} ms disagrees with calendar duration {calendar_ms} ms"
        ));
    }
    Ok(())
}

fn dms062_model_load_components_ms(
    context_ms: u128,
    generation_ms: u128,
    tensor_load_ms: &[u64],
) -> Result<u128, String> {
    if context_ms == 0 || generation_ms == 0 || tensor_load_ms.is_empty() {
        return Err("missing cold model-load measurements".to_owned());
    }
    let tensor_total = tensor_load_ms.iter().map(|value| u128::from(*value)).sum();
    if tensor_total > generation_ms.saturating_add(50) {
        return Err("nested tensor-load total exceeded the generation time".to_owned());
    }
    context_ms
        .checked_add(tensor_total)
        .ok_or_else(|| "cold model-load component total overflowed".to_owned())
}

#[test]
fn profiling_extracts_runtime_stages_and_nested_tensor_loads() {
    let log = concat!(
        "loading tensors completed, taking 0.21s (read: 0.04s) --- model_loader.cpp:1405\n",
        "get_learned_condition completed, taking 0.23s --- image.cpp:580\n",
        "loading tensors completed, taking 0.61s (read: 0.46s) --- model_loader.cpp:1405\n",
        "sampling completed, taking 20.31s --- image.cpp:953\n",
        "generating 1 latent images completed, taking 20.31s --- image.cpp:967\n",
        "loading tensors completed, taking 0.21s (read: 0.02s) --- model_loader.cpp:1405\n",
        "decode_first_stage completed, taking 2.67s --- image.cpp:675\n",
    );
    let stages = parse_dms062_runtime_stages(log).expect("parse one generation");
    assert_eq!(stages.text_encoding_ms, 230);
    assert_eq!(stages.sampling_ms, 20_310);
    assert_eq!(stages.vae_decode_ms, 2_670);
    assert_eq!(stages.tensor_load_ms, [210, 610, 210]);
}

#[test]
fn profiling_rejects_runtime_timings_that_exceed_worker_wall_time() {
    let mut stages = Dms062RuntimeStages {
        text_encoding_ms: 10,
        sampling_ms: 19_200,
        vae_decode_ms: 2_200,
        tensor_load_ms: vec![600],
    };
    assert!(validate_dms062_timing_bounds(&stages, 22_028).is_ok());
    stages.sampling_ms = 1_483_900;
    assert!(validate_dms062_timing_bounds(&stages, 22_028).is_err());
    stages.sampling_ms = 20_000;
    stages.vae_decode_ms = 2_100;
    assert!(validate_dms062_timing_bounds(&stages, 22_028).is_err());
    stages.sampling_ms = 19_200;
    stages.vae_decode_ms = 2_200;
    stages.tensor_load_ms = vec![22_100];
    assert!(validate_dms062_timing_bounds(&stages, 22_028).is_err());
}

#[test]
fn profiling_rejects_interrupted_or_clock_shifted_measurements() {
    assert!(validate_dms062_clock_consistency(22_028, 22_050).is_ok());
    assert!(validate_dms062_clock_consistency(22_028, 1_506_028).is_err());
    assert!(validate_dms062_clock_consistency(22_028, 20_000).is_err());
}

#[test]
fn profiling_sums_only_bounded_cold_load_components() {
    assert_eq!(
        dms062_model_load_components_ms(865, 23_000, &[200, 610, 210]),
        Ok(1_885)
    );
    assert!(dms062_model_load_components_ms(865, 23_000, &[]).is_err());
    assert!(dms062_model_load_components_ms(0, 23_000, &[200]).is_err());
    assert!(dms062_model_load_components_ms(865, 1_000, &[600, 500]).is_err());
    assert!(dms062_model_load_components_ms(u128::MAX, 1_000, &[1]).is_err());
}

#[test]
fn profiling_rejects_missing_ambiguous_or_invalid_stage_timings() {
    let good = concat!(
        "get_learned_condition completed, taking 0.00s --- image.cpp:580\n",
        "sampling completed, taking 1.25s --- image.cpp:953\n",
        "decode_first_stage completed, taking 0.50s --- image.cpp:675\n",
    );
    assert!(parse_dms062_runtime_stages(good).is_ok());
    for invalid in [
        good.replace("sampling completed", "sampling unavailable"),
        format!("{good}sampling completed, taking 1.00s --- image.cpp:953\n"),
        good.replace("1.25s", "NaNs"),
        good.replace("1.25s", "-1.0s"),
        good.replace("1.25s", "1.25ms"),
        format!("{good}loading tensors completed, taking invalids\n"),
    ] {
        assert!(
            parse_dms062_runtime_stages(&invalid).is_err(),
            "accepted invalid timing log: {invalid}"
        );
    }
}

#[test]
fn profiling_requires_flash_attention_and_proves_worker_reuse() {
    assert!(validate_dms062_attention("DMS052_FLASH_ATTN mode=on\n", true).is_ok());
    assert!(validate_dms062_attention("ordinary warm generation\n", false).is_ok());
    for log in [
        "",
        "DMS052_FLASH_ATTN mode=off\n",
        "DMS052_FLASH_ATTN mode=on\nflash attention auto: MTL0 -> on\n",
        "DMS052_FLASH_ATTN mode=on\nDMS052_FLASH_ATTN mode=on\n",
    ] {
        assert!(
            validate_dms062_attention(log, true).is_err(),
            "accepted invalid cold attention evidence: {log}"
        );
    }
    assert!(validate_dms062_attention("DMS052_FLASH_ATTN mode=on\n", false).is_err());
    assert!(validate_dms062_attention("flash attention auto: MTL0 -> on\n", false).is_err());
}

#[test]
fn rejects_blank_and_nearly_blank_reference_images() {
    let mut image = b"P6\n512 512\n255\n".to_vec();
    image.resize(image.len() + 512 * 512 * 3, 0);
    assert!(!meaningful_reference_image(&image));
    *image.last_mut().unwrap() = 255;
    assert!(!meaningful_reference_image(&image));
    for (index, pixel) in image[b"P6\n512 512\n255\n".len()..]
        .chunks_exact_mut(3)
        .enumerate()
    {
        pixel.fill(if index % 2 == 0 { 0 } else { 128 });
    }
    assert!(meaningful_reference_image(&image));
}

#[test]
#[cfg(any(target_os = "macos", target_os = "windows"))]
fn rejects_invalid_attention_mode_before_the_worker_handshake() {
    let backend = Backend::for_current_platform().unwrap();
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_dmstudio-inference-worker"))
        .args(["--backend", backend.as_str()])
        .env("DMS_FLASH_ATTN", "auto")
        .stdin(std::process::Stdio::null())
        .output()
        .expect("run the worker");
    assert!(!output.status.success());
    assert!(
        output.stdout.is_empty(),
        "invalid configuration must not report worker readiness"
    );
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("DMS_FLASH_ATTN"),
        "invalid configuration needs an actionable diagnostic"
    );
}

#[test]
#[cfg(any(target_os = "macos", target_os = "windows"))]
fn worker_ready_advertises_large_source_support() {
    use dmstudio_worker::protocol::{
        read_frame, WorkerEvent, WorkerEventKind, IMAGE_TO_IMAGE_CAPABILITY,
        IMAGE_TO_IMAGE_LARGE_SOURCE_CAPABILITY, IMAGE_TO_IMAGE_LORA_CAPABILITY,
        INPAINTING_LORA_CAPABILITY,
    };

    let backend = Backend::for_current_platform().unwrap();
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_dmstudio-inference-worker"))
        .args(["--backend", backend.as_str()])
        .env("DMS_FLASH_ATTN", "on")
        .stdin(std::process::Stdio::null())
        .output()
        .expect("run the worker");
    let ready: WorkerEvent = read_frame(&mut std::io::Cursor::new(output.stdout)).unwrap();
    let WorkerEventKind::Ready { capabilities, .. } = ready.event else {
        panic!("worker did not advertise readiness");
    };
    for capability in [
        IMAGE_TO_IMAGE_CAPABILITY,
        IMAGE_TO_IMAGE_LORA_CAPABILITY,
        IMAGE_TO_IMAGE_LARGE_SOURCE_CAPABILITY,
        INPAINTING_LORA_CAPABILITY,
    ] {
        assert!(capabilities.iter().any(|entry| entry == capability));
    }
}

#[test]
#[cfg(any(target_os = "macos", target_os = "windows"))]
fn worker_rejects_malformed_masked_adapter_commands_before_loading_a_model() {
    use dmstudio_worker::protocol::{
        read_frame, write_frame, FeatherPlacement, MaskedContent, WorkerCommand, WorkerEvent,
        WorkerEventKind, WorkerImageInput, WorkerLora, WorkerMaskInput, WorkerRequest,
        PROTOCOL_VERSION,
    };
    use std::process::Stdio;

    let backend = Backend::for_current_platform().unwrap();
    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_dmstudio-inference-worker"))
        .args(["--backend", backend.as_str()])
        .env("DMS_FLASH_ATTN", "on")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let mut output = child.stdout.take().unwrap();
    let ready: WorkerEvent = read_frame(&mut output).unwrap();
    assert!(matches!(ready.event, WorkerEventKind::Ready { .. }));
    let generation = WorkerCommand::Generate {
        job_id: "invalid-masked-lora".to_owned(),
        model_path: "/models/not-needed.safetensors".to_owned(),
        output_path: "/output/not-created.ppm".to_owned(),
        prompt: "test".to_owned(),
        width: 64,
        height: 64,
        steps: 1,
        seed: 1,
        offload_to_cpu: false,
        sampling: SamplingOptions::default(),
        preview_path: None,
        components: Vec::new(),
    };
    let image = WorkerImageInput {
        path: format!("/sources/{}.png", "a".repeat(64)),
        sha256: "a".repeat(64),
        strength: 0.5,
    };
    let mask = WorkerMaskInput {
        path: format!("/masks/{}.png", "b".repeat(64)),
        sha256: "b".repeat(64),
        feather: 8,
        placement: FeatherPlacement::Inside,
        region: None,
        content: MaskedContent::Original,
    };
    let lora = WorkerLora {
        path: "/models/adapter.safetensors".to_owned(),
        sha256: "c".repeat(64),
        weight: 1.0,
    };
    for (index, (image, mask, loras)) in [
        (image.clone(), mask.clone(), vec![]),
        (
            WorkerImageInput {
                strength: 0.01,
                ..image.clone()
            },
            mask.clone(),
            vec![lora.clone()],
        ),
        (
            image.clone(),
            WorkerMaskInput {
                sha256: "invalid".to_owned(),
                ..mask.clone()
            },
            vec![lora.clone()],
        ),
        (
            image.clone(),
            mask.clone(),
            vec![lora.clone(), lora.clone()],
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let request = WorkerRequest {
            protocol_version: PROTOCOL_VERSION.to_owned(),
            request_id: index as u64 + 1,
            command: WorkerCommand::GenerateWithMaskAndLoras {
                generation: Box::new(generation.clone()),
                image,
                mask,
                loras,
            },
        };
        write_frame(&mut input, &request).unwrap();
        let event: WorkerEvent = read_frame(&mut output).unwrap();
        assert_eq!(event.request_id, request.request_id);
        assert!(
            matches!(event.event, WorkerEventKind::Failed { code, .. } if code == "invalid_request"),
            "malformed combined input must fail before model loading"
        );
    }
    drop(input);
    child.wait().unwrap();
}

#[test]
#[cfg(any(target_os = "macos", target_os = "windows"))]
fn reports_an_older_bridge_as_a_runtime_error_with_rebuild_guidance() {
    use dmstudio_worker::protocol::{ComponentSlot, ModelComponent};
    use dmstudio_worker::queue::GenerationFailure;
    use dmstudio_worker::supervisor::WorkerError;

    let run_id = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let artifacts_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../../tmp/dms052-legacy-bridge/{run_id}-{}",
        std::process::id()
    ));
    let cases = [
        ("missing-sampling", "", "lacks sampling-specific progress"),
        (
            "unsupported-sampling",
            "#[no_mangle]\npub extern \"C\" fn dms_sd_sampling_progress_v1() -> i32 { 0 }\n",
            "unsupported sampling-progress capability",
        ),
        (
            "missing-lora",
            "#[no_mangle]\npub extern \"C\" fn dms_sd_sampling_progress_v1() -> i32 { 1 }\n",
            "native inference bridge is outdated",
        ),
        (
            "missing-extended-components",
            "#[no_mangle]\npub extern \"C\" fn dms_sd_sampling_progress_v1() -> i32 { 1 }\n",
            "lacks extended model component support",
        ),
        (
            "missing-sampling-schedule",
            "#[no_mangle]\npub extern \"C\" fn dms_sd_sampling_progress_v1() -> i32 { 1 }\n",
            "lacks custom sampling schedules",
        ),
        (
            "unsupported-sampling-schedule",
            "#[no_mangle]\npub extern \"C\" fn dms_sd_sampling_progress_v1() -> i32 { 1 }\n#[no_mangle]\npub extern \"C\" fn dms_sd_sampling_schedule_v1() -> i32 { 0 }\n",
            "unsupported custom sampling schedule capability",
        ),
        (
            "unsupported-extended-components",
            "#[no_mangle]\npub extern \"C\" fn dms_sd_sampling_progress_v1() -> i32 { 1 }\n#[no_mangle]\npub extern \"C\" fn dms_sd_extended_components_v1() -> i32 { 0 }\n",
            "unsupported extended model component capability",
        ),
    ];
    for (name, marker, expected) in cases {
        let artifacts = artifacts_root.join(name);
        std::fs::create_dir_all(&artifacts).expect("create repository-local test artifacts");
        let source = artifacts.join("legacy.rs");
        std::fs::write(
            &source,
            format!("{marker}#[no_mangle]\npub extern \"C\" fn dms_sd_create_ex() {{}}\n"),
        )
        .unwrap();
        let bridge = artifacts.join(format!(
            "{}legacy{}",
            std::env::consts::DLL_PREFIX,
            std::env::consts::DLL_SUFFIX
        ));
        let compilation = std::process::Command::new("rustc")
            .args(["--crate-type", "cdylib", "--edition", "2021"])
            .arg(&source)
            .arg("-o")
            .arg(&bridge)
            .env("TMPDIR", &artifacts)
            .env("TEMP", &artifacts)
            .output()
            .expect("compile a legacy bridge fixture");
        assert!(
            compilation.status.success(),
            "could not compile fixture: {}",
            String::from_utf8_lossy(&compilation.stderr)
        );
        let model = artifacts.join("model.safetensors");
        std::fs::write(&model, b"fixture").unwrap();
        let supervisor = WorkerSupervisor::new(WorkerConfig {
            executable: PathBuf::from(env!("CARGO_BIN_EXE_dmstudio-inference-worker")),
            arguments: Vec::new(),
            environment: vec![("DMS_FLASH_ATTN".into(), "on".into())],
            bridge_library: Some(bridge),
            backend: Backend::for_current_platform().unwrap(),
            startup_timeout: Duration::from_secs(10),
            request_timeout: Duration::from_secs(10),
            idle_ttl: Duration::from_secs(30),
        });
        let error = supervisor
            .generate(
                &GenerationRequest {
                    job_id: "legacy-bridge".to_owned(),
                    model_path: if name.ends_with("extended-components") {
                        String::new()
                    } else {
                        model.to_string_lossy().into_owned()
                    },
                    output_path: artifacts.join("output.ppm").to_string_lossy().into_owned(),
                    prompt: "test".to_owned(),
                    width: 64,
                    height: 64,
                    steps: 1,
                    seed: 1,
                    sampling: if name.contains("sampling-schedule") {
                        SamplingOptions {
                            flow_shift: Some(5.0),
                            sigmas: Some(vec![1.0, 0.0]),
                            ..SamplingOptions::default()
                        }
                    } else {
                        SamplingOptions::default()
                    },
                    preview_path: None,
                    hardware_key: None,
                    fit_query: dmstudio_resolver::FitQuery {
                        recipe_id: "test".to_owned(),
                        quantization: None,
                        width: 64,
                        height: 64,
                        workload: None,
                    },
                    offload_retry_profile: None,
                    components: if name.ends_with("extended-components") {
                        vec![
                            ModelComponent {
                                slot: ComponentSlot::DiffusionModel,
                                path: model.to_string_lossy().into_owned(),
                            },
                            ModelComponent {
                                slot: ComponentSlot::Llm,
                                path: model.to_string_lossy().into_owned(),
                            },
                        ]
                    } else {
                        Vec::new()
                    },
                },
                &AtomicBool::new(false),
                |_, _| {},
            )
            .expect_err("an incompatible bridge must not generate");
        assert!(
            matches!(&error, WorkerError::Protocol(message) if message.contains(expected)),
            "unexpected error for {name}: {error}"
        );
        let failure = GenerationFailure::from_worker_error(&error).unwrap();
        assert_eq!(failure.code, "runtime_error");
        assert!(failure.recovery.contains("rebuild or reinstall"));
    }
}

#[test]
#[cfg(target_os = "macos")]
#[ignore = "requires `make native-source`"]
fn native_source_has_the_metal_group_norm_batch_patch() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let patch = root.join("patches/ggml/0001-metal-group-norm-batch.patch");
    let output = std::process::Command::new("git")
        .arg("-C")
        .arg(&root)
        .args([
            "apply",
            "--reverse",
            "--check",
            "--directory=target/native/ggml-src",
        ])
        .arg(&patch)
        .output()
        .expect("git runs");
    assert!(
        output.status.success(),
        "batched CFG on Metal needs the GROUP_NORM patch; run `make native`: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
#[ignore = "requires `make native-source`"]
fn native_source_has_required_lora_verification_patch() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let patch = root.join("patches/stable-diffusion.cpp/0001-required-loras.patch");
    let output = std::process::Command::new("git")
        .arg("-C")
        .arg(&root)
        .args([
            "apply",
            "--reverse",
            "--check",
            "--directory=target/native/sdcpp-src",
        ])
        .arg(&patch)
        .output()
        .expect("git runs");
    assert!(
        output.status.success(),
        "LoRA generation requires the fail-closed runtime patch; run `make native`: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
#[ignore = "requires a locally built native bridge"]
fn native_bridge_exposes_distinct_lora_entry_points() {
    let path = std::env::var_os("DMS_SD_BRIDGE").expect("set DMS_SD_BRIDGE");
    let library = unsafe { libloading::Library::new(path) }.expect("load native bridge");
    unsafe {
        library
            .get::<*const ()>(b"dms_sd_create_with_loras\0")
            .expect("LoRA-aware create export");
        library
            .get::<*const ()>(b"dms_sd_generate_with_loras\0")
            .expect("LoRA-aware generation export");
        library
            .get::<*const ()>(b"dms_sd_generate_with_image_and_loras\0")
            .expect("combined source-image and LoRA generation export");
        let sampling = library
            .get::<unsafe extern "C" fn() -> i32>(b"dms_sd_sampling_progress_v1\0")
            .expect("sampling-only progress capability");
        assert_eq!(sampling(), 1);
    }
}

#[test]
#[ignore = "requires a locally built native bridge"]
fn native_bridge_preserves_legacy_exports_and_rejects_invalid_attention_modes() {
    use std::ffi::{c_char, c_void, CStr};

    type Create = unsafe extern "C" fn(
        *const c_char,
        *const c_char,
        i32,
        i32,
        *mut c_char,
        usize,
    ) -> *mut c_void;
    type CreateEx = unsafe extern "C" fn(
        *const c_void,
        usize,
        *const c_char,
        i32,
        i32,
        *mut c_char,
        usize,
    ) -> *mut c_void;
    type CreateWithAttention = unsafe extern "C" fn(
        *const c_void,
        usize,
        *const c_char,
        i32,
        i32,
        *const c_char,
        *mut c_char,
        usize,
    ) -> *mut c_void;

    let path = std::env::var_os("DMS_SD_BRIDGE").expect("set DMS_SD_BRIDGE");
    let library = unsafe { libloading::Library::new(path) }.expect("load native bridge");
    let create: Create = *unsafe { library.get(b"dms_sd_create\0") }.expect("legacy create");
    let create_ex: CreateEx =
        *unsafe { library.get(b"dms_sd_create_ex\0") }.expect("legacy multi-file create");
    let create_with_attention: CreateWithAttention =
        *unsafe { library.get(b"dms_sd_create_with_flash_attention\0") }
            .expect("attention-aware create");
    let mut error = vec![0 as c_char; 256];
    let message = |error: &[c_char]| {
        unsafe { CStr::from_ptr(error.as_ptr()) }
            .to_string_lossy()
            .into_owned()
    };

    let context = unsafe {
        create(
            std::ptr::null(),
            c"metal".as_ptr(),
            0,
            0,
            error.as_mut_ptr(),
            error.len(),
        )
    };
    assert!(context.is_null());
    assert_eq!(message(&error), "model path is required");

    let context = unsafe {
        create_ex(
            std::ptr::null(),
            0,
            c"metal".as_ptr(),
            0,
            0,
            error.as_mut_ptr(),
            error.len(),
        )
    };
    assert!(context.is_null());
    assert_eq!(message(&error), "at least one model file is required");

    for mode in [c"on", c"off"] {
        let context = unsafe {
            create_with_attention(
                std::ptr::null(),
                0,
                c"metal".as_ptr(),
                0,
                0,
                mode.as_ptr(),
                error.as_mut_ptr(),
                error.len(),
            )
        };
        assert!(context.is_null());
        assert_eq!(message(&error), "at least one model file is required");
    }
    let context = unsafe {
        create_with_attention(
            std::ptr::null(),
            0,
            c"metal".as_ptr(),
            0,
            0,
            c"auto".as_ptr(),
            error.as_mut_ptr(),
            error.len(),
        )
    };
    assert!(context.is_null());
    assert_eq!(message(&error), "flash attention must be on or off");
}

#[cfg(target_os = "macos")]
struct MeasuredWorker {
    child: Child,
    input: BufWriter<ChildStdin>,
    events: mpsc::Receiver<Result<dmstudio_worker::protocol::WorkerEvent, String>>,
}

#[cfg(target_os = "macos")]
impl Drop for MeasuredWorker {
    fn drop(&mut self) {
        if self.child.try_wait().ok().flatten().is_none() {
            if let Err(error) = self.child.kill() {
                eprintln!("measurement worker cleanup failed: {error}");
            }
        }
        if let Err(error) = self.child.wait() {
            eprintln!("measurement worker reap failed: {error}");
        }
    }
}

#[cfg(target_os = "macos")]
impl MeasuredWorker {
    fn start(bridge: &std::path::Path, stderr: &std::path::Path) -> Result<Self, String> {
        Self::start_configured(bridge, stderr, |_| {})
    }

    fn start_configured(
        bridge: &std::path::Path,
        stderr: &std::path::Path,
        configure: impl FnOnce(&mut Command),
    ) -> Result<Self, String> {
        let mut command = Command::new(env!("CARGO_BIN_EXE_dmstudio-inference-worker"));
        command
            .args(["--backend", "metal"])
            .env("DMS_SD_BRIDGE", bridge)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(std::fs::File::create(stderr).map_err(|error| error.to_string())?);
        configure(&mut command);
        let mut child = command.spawn().map_err(|error| error.to_string())?;
        let input = BufWriter::new(child.stdin.take().expect("piped stdin"));
        let mut output = BufReader::new(child.stdout.take().expect("piped stdout"));
        let (sender, events) = mpsc::channel();
        thread::spawn(move || loop {
            let event = read_frame(&mut output).map_err(|error| error.to_string());
            let failed = event.is_err();
            if sender.send(event).is_err() || failed {
                break;
            }
        });
        let worker = Self {
            child,
            input,
            events,
        };
        let ready = worker.receive(Instant::now() + Duration::from_secs(10))?;
        if ready.request_id != 0
            || ready.protocol_version != PROTOCOL_VERSION
            || !matches!(ready.event, WorkerEventKind::Ready { backend, .. } if backend == "metal")
        {
            return Err("invalid measurement worker handshake".to_owned());
        }
        Ok(worker)
    }

    fn receive(&self, deadline: Instant) -> Result<dmstudio_worker::protocol::WorkerEvent, String> {
        self.events
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .map_err(|error| format!("worker timeout or closed event stream: {error}"))?
    }

    fn generate(&mut self, request: &WorkerRequest) -> Result<(), String> {
        self.generate_with_timeout(request, Duration::from_secs(180))
    }

    fn generate_with_timeout(
        &mut self,
        request: &WorkerRequest,
        timeout: Duration,
    ) -> Result<(), String> {
        write_frame(&mut self.input, request).map_err(|error| error.to_string())?;
        let deadline = Instant::now() + timeout;
        loop {
            let event = self.receive(deadline)?;
            if event.request_id != request.request_id || event.protocol_version != PROTOCOL_VERSION
            {
                return Err("invalid generation response identity/version".to_owned());
            }
            let generation = match &request.command {
                WorkerCommand::GenerateWithLoras { generation, .. } => generation.as_ref(),
                command => command,
            };
            let WorkerCommand::Generate {
                job_id,
                output_path,
                preview_path,
                ..
            } = generation
            else {
                return Err("measurement request must be a generation".to_owned());
            };
            match event.event {
                WorkerEventKind::Progress { job_id: actual, .. } if actual == *job_id => {}
                WorkerEventKind::Stage { job_id: actual, .. } if actual == *job_id => {}
                WorkerEventKind::Resident { .. } => {}
                WorkerEventKind::Preview { job_id: actual, .. }
                    if actual == *job_id && preview_path.is_some() => {}
                WorkerEventKind::Completed {
                    job_id: actual,
                    output_path: actual_output,
                } if actual == *job_id && actual_output == *output_path => return Ok(()),
                WorkerEventKind::Failed {
                    job_id: actual,
                    code,
                    message,
                } if actual == *job_id => {
                    return Err(format!("{code}: {message}"));
                }
                other => return Err(format!("unexpected generation event: {other:?}")),
            }
        }
    }
}

#[cfg(target_os = "macos")]
fn command_text(program: &str, arguments: &[&std::ffi::OsStr]) -> String {
    let output = Command::new(program)
        .args(arguments)
        .output()
        .expect("run provenance command");
    assert!(
        output.status.success(),
        "{program} failed: {:?}",
        output.stderr
    );
    String::from_utf8(output.stdout).expect("provenance command prints UTF-8")
}

#[cfg(target_os = "macos")]
fn dms062_measure_context_creation(
    bridge: &std::path::Path,
    model: &std::path::Path,
    first_context: impl FnOnce(*mut std::ffi::c_void, &libloading::Library),
) -> Vec<u128> {
    use std::ffi::{c_char, c_void, CStr, CString};
    use std::os::unix::ffi::OsStrExt;

    #[repr(C)]
    struct ModelFile {
        slot: *const c_char,
        path: *const c_char,
    }

    type Create = unsafe extern "C" fn(
        *const ModelFile,
        usize,
        *const c_char,
        i32,
        i32,
        *const c_char,
        *mut c_char,
        usize,
    ) -> *mut c_void;
    type Destroy = unsafe extern "C" fn(*mut c_void);

    let library = unsafe { libloading::Library::new(bridge) }.expect("load native bridge");
    let create: Create = *unsafe { library.get(b"dms_sd_create_with_flash_attention\0") }
        .expect("load attention-aware bridge entry point");
    let destroy: Destroy =
        *unsafe { library.get(b"dms_sd_destroy\0") }.expect("load bridge destroy entry point");
    let model_path =
        CString::new(model.as_os_str().as_bytes()).expect("model path contains no NUL");
    let file = ModelFile {
        slot: c"model".as_ptr(),
        path: model_path.as_ptr(),
    };
    let mut measurements = Vec::new();
    let mut first_context = Some(first_context);
    for _ in 0..3 {
        let mut error = vec![0 as c_char; 2_048];
        let calendar_started = SystemTime::now();
        let started = Instant::now();
        let context = unsafe {
            create(
                &file,
                1,
                c"metal".as_ptr(),
                0,
                0,
                c"on".as_ptr(),
                error.as_mut_ptr(),
                error.len(),
            )
        };
        let elapsed_ms = started.elapsed().as_millis();
        let calendar_ms = SystemTime::now()
            .duration_since(calendar_started)
            .expect("context-creation calendar clock moved backwards")
            .as_millis();
        validate_dms062_clock_consistency(elapsed_ms, calendar_ms)
            .expect("context-creation clocks disagree");
        if context.is_null() {
            let message = unsafe { CStr::from_ptr(error.as_ptr()) }.to_string_lossy();
            panic!("native context creation failed: {message}");
        }
        if let Some(first_context) = first_context.take() {
            first_context(context, &library);
        }
        unsafe { destroy(context) };
        measurements.push(elapsed_ms);
    }
    measurements
}

#[test]
#[cfg(target_os = "macos")]
#[ignore = "internal DMS-062 direct-bridge helper, invoked by the worker profile"]
fn profiles_one_direct_bridge_cold_generation() {
    use std::ffi::{c_char, c_void, CStr, CString};
    use std::os::unix::ffi::OsStrExt;

    #[repr(C)]
    struct NativeGenerationParams {
        prompt: *const c_char,
        negative_prompt: *const c_char,
        output_path: *const c_char,
        preview_path: *const c_char,
        sample_method: *const c_char,
        scheduler: *const c_char,
        width: i32,
        height: i32,
        steps: i32,
        cfg_scale: f32,
        seed: i64,
    }

    type Callback = unsafe extern "C" fn(i32, i32, *mut c_void);
    type Generate = unsafe extern "C" fn(
        *mut c_void,
        *const NativeGenerationParams,
        Option<Callback>,
        Option<Callback>,
        *mut c_void,
        *mut c_char,
        usize,
    ) -> i32;

    unsafe extern "C" fn observe_callback(_: i32, _: i32, _: *mut c_void) {}

    let bridge = PathBuf::from(std::env::var_os("DMS_SD_BRIDGE").expect("set DMS_SD_BRIDGE"));
    let model = PathBuf::from(std::env::var_os("DMS_SD_MODEL").expect("set DMS_SD_MODEL"));
    let artifacts =
        PathBuf::from(std::env::var_os("DMS062_DIRECT_DIR").expect("set DMS062_DIRECT_DIR"))
            .canonicalize()
            .expect("resolve direct bridge evidence directory");
    let tmp = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tmp")
        .canonicalize()
        .expect("resolve repository-local tmp");
    assert!(
        artifacts.starts_with(tmp),
        "direct bridge evidence must be under tmp"
    );
    let log = artifacts.join("native.stderr.log");
    let output = artifacts.join("cold.ppm");
    let preview = artifacts.join("cold.preview.ppm");
    assert!(
        !output.exists() && !preview.exists(),
        "direct bridge evidence must be a fresh directory"
    );
    let output_path = CString::new(output.as_os_str().as_bytes()).expect("output path has no NUL");
    let preview_path =
        CString::new(preview.as_os_str().as_bytes()).expect("preview path has no NUL");
    let request = NativeGenerationParams {
        prompt: c"a red paper kite in a blue sky".as_ptr(),
        negative_prompt: c"blurry, low quality".as_ptr(),
        output_path: output_path.as_ptr(),
        preview_path: preview_path.as_ptr(),
        sample_method: c"dpm++2m".as_ptr(),
        scheduler: c"karras".as_ptr(),
        width: 512,
        height: 512,
        steps: 30,
        cfg_scale: 8.0,
        seed: 111_237_196,
    };
    let mut generation = None;
    let context_creation_ms =
        dms062_measure_context_creation(&bridge, &model, |context, library| {
            let generate: Generate =
                *unsafe { library.get(b"dms_sd_generate_ex\0") }.expect("load bridge generation");
            let start_bytes = std::fs::metadata(&log)
                .expect("stat direct bridge log")
                .len();
            let mut error = vec![0 as c_char; 2_048];
            let calendar_started = SystemTime::now();
            let started = Instant::now();
            let status = unsafe {
                generate(
                    context,
                    &request,
                    Some(observe_callback),
                    Some(observe_callback),
                    std::ptr::null_mut(),
                    error.as_mut_ptr(),
                    error.len(),
                )
            };
            let elapsed_ms = started.elapsed().as_millis();
            let calendar_ms = SystemTime::now()
                .duration_since(calendar_started)
                .expect("direct-generation calendar clock moved backwards")
                .as_millis();
            validate_dms062_clock_consistency(elapsed_ms, calendar_ms)
                .expect("direct-generation clocks disagree");
            let message = unsafe { CStr::from_ptr(error.as_ptr()) }.to_string_lossy();
            assert_eq!(status, 0, "direct bridge generation failed: {message}");
            let end_bytes = std::fs::metadata(&log)
                .expect("stat direct bridge log")
                .len();
            generation = Some((elapsed_ms, calendar_ms, start_bytes, end_bytes));
        });
    let (generation_ms, calendar_ms, start_bytes, end_bytes) =
        generation.expect("measure the first direct context");
    assert!(
        meaningful_reference_image(&std::fs::read(&output).expect("read direct bridge output")),
        "direct bridge output is blank or invalid"
    );
    assert!(preview.is_file(), "direct bridge did not write a preview");
    let summary = serde_json::json!({
        "context_creation_ms": context_creation_ms,
        "generation_ms": generation_ms,
        "calendar_elapsed_ms": calendar_ms,
        "generation_log_start_bytes": start_bytes,
        "generation_log_end_bytes": end_bytes,
    });
    std::fs::write(
        artifacts.join("direct-bridge-profile.json"),
        serde_json::to_string_pretty(&summary).expect("serialize direct bridge measurements"),
    )
    .expect("write direct bridge measurements");
}

#[test]
#[cfg(target_os = "macos")]
#[ignore = "requires a native Metal bridge and SD 1.5 model; runs eight generations"]
fn profiles_cold_and_warm_native_worker_generation() {
    use dmstudio_worker::protocol::{Sampler, Scheduler};
    use dmstudio_worker::supervisor::file_sha256;

    const PROMPT: &str = "a red paper kite in a blue sky";
    const NEGATIVE_PROMPT: &str = "blurry, low quality";
    const SEED: i64 = 111_237_196;

    let bridge = PathBuf::from(std::env::var_os("DMS_SD_BRIDGE").expect("set DMS_SD_BRIDGE"))
        .canonicalize()
        .expect("resolve native bridge");
    let model = PathBuf::from(std::env::var_os("DMS_SD_MODEL").expect("set DMS_SD_MODEL"))
        .canonicalize()
        .expect("resolve SD 1.5 checkpoint");
    let executable = std::path::Path::new(env!("CARGO_BIN_EXE_dmstudio-inference-worker"));
    let model_hash = file_sha256(&model).expect("hash model");
    let bridge_hash = file_sha256(&bridge).expect("hash bridge");
    let worker_hash = file_sha256(executable).expect("hash worker");
    let run_id = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tmp/dms062-performance");
    std::fs::create_dir_all(&root).expect("create repository-local evidence root");
    let artifacts = root.join(format!("{run_id}-{}", std::process::id()));
    std::fs::create_dir(&artifacts).expect("create a fresh evidence directory");
    let stderr = artifacts.join("worker.stderr.log");
    println!("DMS062 evidence={}", artifacts.display());

    let mut worker = MeasuredWorker::start_configured(&bridge, &stderr, |command| {
        command.env_remove("DMS_FLASH_ATTN");
    })
    .expect("start a fresh native worker");
    let mut previous_log_len = 0;
    let mut reference_hash = None;
    let mut records = Vec::new();
    for (index, label) in [
        "cold", "warmup", "warm-1", "warm-2", "warm-3", "warm-4", "warm-5",
    ]
    .into_iter()
    .enumerate()
    {
        let output = artifacts.join(format!("{label}.ppm"));
        let preview = artifacts.join(format!("{label}.preview.ppm"));
        let request = WorkerRequest {
            protocol_version: PROTOCOL_VERSION.to_owned(),
            request_id: index as u64 + 1,
            command: WorkerCommand::Generate {
                job_id: format!("dms062-{label}"),
                model_path: model.to_string_lossy().into_owned(),
                output_path: output.to_string_lossy().into_owned(),
                prompt: PROMPT.to_owned(),
                width: 512,
                height: 512,
                steps: 30,
                seed: SEED,
                offload_to_cpu: false,
                sampling: SamplingOptions {
                    negative_prompt: Some(NEGATIVE_PROMPT.to_owned()),
                    cfg_scale: Some(8.0),
                    sampler: Some(Sampler::Dpmpp2m),
                    scheduler: Some(Scheduler::Karras),
                    ..SamplingOptions::default()
                },
                preview_path: Some(preview.to_string_lossy().into_owned()),
                components: Vec::new(),
            },
        };
        let calendar_started = SystemTime::now();
        let started = Instant::now();
        worker
            .generate_with_timeout(&request, Duration::from_secs(10 * 60))
            .unwrap_or_else(|error| panic!("{label} generation failed: {error}"));
        let wall_ms = started.elapsed().as_millis();
        let calendar_ms = SystemTime::now()
            .duration_since(calendar_started)
            .expect("calendar clock moved backwards during generation")
            .as_millis();
        validate_dms062_clock_consistency(wall_ms, calendar_ms)
            .unwrap_or_else(|error| panic!("{label} measurement was interrupted: {error}"));
        let log = std::fs::read(&stderr).expect("read native worker log");
        assert!(log.len() >= previous_log_len, "worker log was truncated");
        let current_log =
            std::str::from_utf8(&log[previous_log_len..]).expect("worker log is UTF-8");
        validate_dms062_attention(current_log, index == 0)
            .expect("verify attention and worker reuse");
        let stages = parse_dms062_runtime_stages(current_log).expect("parse runtime stage timings");
        validate_dms062_timing_bounds(&stages, wall_ms)
            .unwrap_or_else(|error| panic!("{label} has invalid runtime timings: {error}"));
        let image = std::fs::read(&output).expect("read generated image");
        assert!(
            meaningful_reference_image(&image),
            "{label} produced a blank or invalid image"
        );
        assert!(preview.is_file(), "{label} did not write a preview");
        let output_hash = file_sha256(&output).expect("hash generated image");
        if let Some(expected) = &reference_hash {
            assert_eq!(
                &output_hash, expected,
                "{label} changed the fixed-seed worker output"
            );
        } else {
            reference_hash = Some(output_hash.clone());
        }
        println!(
            "DMS062 {label} wall_ms={wall_ms} text_ms={} sampling_ms={} decode_ms={} tensor_load_ms={:?}",
            stages.text_encoding_ms, stages.sampling_ms, stages.vae_decode_ms, stages.tensor_load_ms
        );
        records.push(serde_json::json!({
            "phase": label,
            "worker_request_ms": wall_ms,
            "calendar_elapsed_ms": calendar_ms,
            "text_encoding_ms": stages.text_encoding_ms,
            "sampling_ms": stages.sampling_ms,
            "vae_decode_ms": stages.vae_decode_ms,
            "nested_tensor_load_ms": stages.tensor_load_ms,
            "output_sha256": output_hash,
            "log_start_bytes": previous_log_len,
            "log_end_bytes": log.len(),
        }));
        previous_log_len = log.len();
    }
    drop(worker);

    let direct = artifacts.join("direct-bridge");
    std::fs::create_dir(&direct).expect("create direct bridge evidence directory");
    let direct_stderr = direct.join("native.stderr.log");
    let direct_stdout = direct.join("native.stdout.log");
    let mut direct_child = Command::new(std::env::current_exe().expect("resolve test executable"))
        .args([
            "profiles_one_direct_bridge_cold_generation",
            "--exact",
            "--ignored",
            "--nocapture",
            "--test-threads=1",
        ])
        .env("DMS_SD_BRIDGE", &bridge)
        .env("DMS_SD_MODEL", &model)
        .env("DMS062_DIRECT_DIR", &direct)
        .env_remove("DMS_FLASH_ATTN")
        .stdout(std::fs::File::create(&direct_stdout).expect("create direct stdout log"))
        .stderr(std::fs::File::create(&direct_stderr).expect("create direct stderr log"))
        .spawn()
        .expect("start direct bridge measurement");
    let deadline = Instant::now() + Duration::from_secs(10 * 60);
    let status = loop {
        if let Some(status) = direct_child
            .try_wait()
            .expect("check direct bridge measurement")
        {
            break status;
        }
        if Instant::now() >= deadline {
            direct_child
                .kill()
                .expect("stop timed-out direct bridge measurement");
            direct_child
                .wait()
                .expect("reap timed-out direct bridge measurement");
            panic!("direct bridge measurement timed out");
        }
        thread::sleep(Duration::from_millis(100));
    };
    assert!(
        status.success(),
        "direct bridge measurement failed; inspect {} and {}",
        direct_stdout.display(),
        direct_stderr.display()
    );
    let direct_summary: serde_json::Value = serde_json::from_slice(
        &std::fs::read(direct.join("direct-bridge-profile.json"))
            .expect("read direct bridge measurements"),
    )
    .expect("parse direct bridge measurements");
    let direct_log = std::fs::read(&direct_stderr).expect("read direct bridge log");
    let start = usize::try_from(
        direct_summary["generation_log_start_bytes"]
            .as_u64()
            .expect("direct generation log start"),
    )
    .expect("direct generation log start fits usize");
    let end = usize::try_from(
        direct_summary["generation_log_end_bytes"]
            .as_u64()
            .expect("direct generation log end"),
    )
    .expect("direct generation log end fits usize");
    assert!(
        start <= end && end <= direct_log.len(),
        "invalid direct log bounds"
    );
    let context_log =
        std::str::from_utf8(&direct_log[..start]).expect("direct context log is UTF-8");
    let generation_log =
        std::str::from_utf8(&direct_log[start..end]).expect("direct generation log is UTF-8");
    validate_dms062_attention(context_log, true).expect("verify direct context attention");
    validate_dms062_attention(generation_log, false).expect("verify direct generation attention");
    let direct_stages =
        parse_dms062_runtime_stages(generation_log).expect("parse direct generation stages");
    let generation_ms = u128::from(
        direct_summary["generation_ms"]
            .as_u64()
            .expect("direct generation duration"),
    );
    validate_dms062_timing_bounds(&direct_stages, generation_ms)
        .expect("validate direct generation stages");
    let context_creation_ms = direct_summary["context_creation_ms"]
        .as_array()
        .expect("direct context timings")
        .iter()
        .map(|value| u128::from(value.as_u64().expect("direct context timing")))
        .collect::<Vec<_>>();
    assert_eq!(
        context_creation_ms.len(),
        3,
        "expected three direct contexts"
    );
    let model_load_components_ms = dms062_model_load_components_ms(
        context_creation_ms[0],
        generation_ms,
        &direct_stages.tensor_load_ms,
    )
    .expect("validate direct cold model-load components");
    assert_eq!(
        file_sha256(&direct.join("cold.ppm")).expect("hash direct bridge output"),
        reference_hash.expect("worker reference hash"),
        "direct bridge changed the fixed-seed worker output"
    );
    assert_eq!(file_sha256(&model).expect("rehash model"), model_hash);
    assert_eq!(file_sha256(&bridge).expect("rehash bridge"), bridge_hash);
    assert_eq!(file_sha256(executable).expect("rehash worker"), worker_hash);
    let summary = serde_json::json!({
        "schema": "dmstudio.dms062.worker-profile.v1",
        "app_version": env!("CARGO_PKG_VERSION"),
        "source_commit": command_text("git", &["rev-parse".as_ref(), "HEAD".as_ref()]).trim(),
        "os": command_text("sw_vers", &[]).trim(),
        "cpu": command_text("sysctl", &["-n".as_ref(), "machdep.cpu.brand_string".as_ref()]).trim(),
        "memory_bytes": command_text("sysctl", &["-n".as_ref(), "hw.memsize".as_ref()]).trim(),
        "runtime_version": dmstudio_worker::PINNED_RUNTIME_VERSION,
        "backend": "metal",
        "model_sha256": model_hash,
        "bridge_sha256": bridge_hash,
        "worker_sha256": worker_hash,
        "flash_attention": "on",
        "preview": "projection",
        "prompt": PROMPT,
        "negative_prompt": NEGATIVE_PROMPT,
        "width": 512,
        "height": 512,
        "steps": 30,
        "cfg_scale": 8.0,
        "sampler": "dpmpp2m",
        "scheduler": "karras",
        "seed": SEED,
        "context_creation_ms": context_creation_ms,
        "direct_generation_ms": generation_ms,
        "direct_nested_tensor_load_ms": direct_stages.tensor_load_ms,
        "direct_model_load_components_ms": model_load_components_ms,
        "runs": records,
    });
    std::fs::write(
        artifacts.join("worker-profile.json"),
        serde_json::to_string_pretty(&summary).expect("serialize worker measurements"),
    )
    .expect("write worker measurements");
    println!("DMS062 context_creation_ms={context_creation_ms:?}");
    println!(
        "DMS062 direct_generation_ms={generation_ms} model_load_components_ms={model_load_components_ms}"
    );
}

#[test]
#[cfg(target_os = "macos")]
#[ignore = "requires a native Metal bridge and licensed SD 1.5 model"]
fn flash_attention_is_deterministic_across_loads_and_can_be_disabled() {
    let bridge = PathBuf::from(std::env::var_os("DMS_SD_BRIDGE").expect("set DMS_SD_BRIDGE"))
        .canonicalize()
        .expect("resolve native bridge");
    let model = PathBuf::from(std::env::var_os("DMS_SD_MODEL").expect("set DMS_SD_MODEL"))
        .canonicalize()
        .expect("resolve SD 1.5 model");
    let run_id = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let artifacts = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../../tmp/dms052-native-attention/{run_id}-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&artifacts).expect("create repository-local test artifacts");
    let mut enabled_images = Vec::new();

    for (label, override_mode) in [
        ("default-1", None),
        ("default-2", None),
        ("off", Some("off")),
    ] {
        let stderr = artifacts.join(format!("{label}.stderr.log"));
        let output = artifacts.join(format!("{label}.ppm"));
        let mut worker = MeasuredWorker::start_configured(&bridge, &stderr, |command| {
            if let Some(mode) = override_mode {
                command.env("DMS_FLASH_ATTN", mode);
            } else {
                command.env_remove("DMS_FLASH_ATTN");
            }
        })
        .expect("start a fresh native worker");
        let request = WorkerRequest {
            protocol_version: PROTOCOL_VERSION.to_owned(),
            request_id: 1,
            command: WorkerCommand::Generate {
                job_id: format!("dms052-{label}"),
                model_path: model.to_string_lossy().into_owned(),
                output_path: output.to_string_lossy().into_owned(),
                prompt: "a red paper kite in a blue sky".to_owned(),
                width: 512,
                height: 512,
                steps: 30,
                seed: 42,
                offload_to_cpu: false,
                sampling: SamplingOptions::default(),
                preview_path: None,
                components: Vec::new(),
            },
        };
        let started = Instant::now();
        worker
            .generate_with_timeout(&request, Duration::from_secs(10 * 60))
            .expect("native generation succeeds");
        let elapsed = started.elapsed();
        drop(worker);
        let image = std::fs::read(&output).expect("read generated image");
        assert!(
            meaningful_reference_image(&image),
            "{label} produced a blank or nearly blank image"
        );
        let log = std::fs::read_to_string(&stderr).expect("read worker stderr");
        assert!(
            !log.contains("flash attention auto"),
            "{label} unexpectedly ran the load-time flash-attention probe"
        );
        let expected = override_mode.unwrap_or("on");
        assert!(
            log.contains(&format!("DMS052_FLASH_ATTN mode={expected}")),
            "{label} did not report the expected attention mode"
        );
        println!(
            "DMS052 case={label} seconds={:.2} evidence={}",
            elapsed.as_secs_f64(),
            artifacts.display()
        );
        if override_mode.is_none() {
            enabled_images.push(image);
        }
    }
    assert_eq!(
        enabled_images[0], enabled_images[1],
        "fresh model loads with the same seed must produce identical images"
    );
}

#[cfg(target_os = "macos")]
fn ppm_mean_absolute_difference(first: &[u8], second: &[u8]) -> f64 {
    let pixels = |image: &[u8]| {
        let start = image
            .windows(5)
            .position(|window| window == b"\n255\n")
            .expect("complete PPM header")
            + 5;
        image[start..].to_vec()
    };
    let (first, second) = (pixels(first), pixels(second));
    assert_eq!(first.len(), second.len(), "images have different sizes");
    first
        .iter()
        .zip(&second)
        .map(|(a, b)| f64::from(a.abs_diff(*b)))
        .sum::<f64>()
        / first.len() as f64
}

#[cfg(target_os = "macos")]
fn write_adapter_subset(source: &std::path::Path, destination: &std::path::Path, prefix: &str) {
    use std::io::Read;
    let bytes = std::fs::read(source).expect("read adapter");
    let header_len = u64::from_le_bytes(bytes[..8].try_into().unwrap()) as usize;
    let header: serde_json::Map<String, serde_json::Value> =
        serde_json::from_slice(&bytes[8..8 + header_len]).expect("parse adapter header");
    let data = &bytes[8 + header_len..];
    let mut output_header = serde_json::Map::new();
    let mut payload = Vec::new();
    for (name, tensor) in header.iter().filter(|(name, _)| name.starts_with(prefix)) {
        let offsets = tensor["data_offsets"].as_array().unwrap();
        let (start, end) = (
            offsets[0].as_u64().unwrap() as usize,
            offsets[1].as_u64().unwrap() as usize,
        );
        let mut tensor = tensor.clone();
        tensor["data_offsets"] = serde_json::json!([payload.len(), payload.len() + end - start]);
        data[start..end].as_ref().read_to_end(&mut payload).unwrap();
        output_header.insert(name.clone(), tensor);
    }
    assert!(!output_header.is_empty(), "no tensors match {prefix}");
    let mut json = serde_json::to_vec(&output_header).unwrap();
    json.resize((json.len() + 7) & !7, b' ');
    let mut output = (json.len() as u64).to_le_bytes().to_vec();
    output.extend_from_slice(&json);
    output.extend_from_slice(&payload);
    std::fs::write(destination, output).expect("write adapter subset");
}

/// DMS-080: one runtime-LoRA context serves every adapter selection and
/// weight change, including the first adapter after a job without one. Covers DMS-020 criterion 3 (none, A, B, A+B, none in one worker)
/// and compares resident outputs with fresh workers.
#[test]
#[cfg(target_os = "macos")]
#[ignore = "requires a native Metal bridge, DMS_SD_MODEL, and the DMS-020 SD 1.5 adapter"]
fn adapter_changes_reuse_one_resident_context_with_fresh_context_parity() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let bridge = PathBuf::from(std::env::var_os("DMS_SD_BRIDGE").expect("set DMS_SD_BRIDGE"))
        .canonicalize()
        .expect("resolve native bridge");
    let model = PathBuf::from(std::env::var_os("DMS_SD_MODEL").expect("set DMS_SD_MODEL"))
        .canonicalize()
        .expect("resolve SD 1.5 model");
    let fixtures = root.join("tmp/dms020-lora-feasibility-20261106/models");
    let run_id = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let artifacts = root.join(format!(
        "tmp/dms080-lora-residency/{run_id}-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&artifacts).expect("create repository-local test artifacts");
    // A distinct second adapter: the UNet-only half of the DMS-020 adapter.
    let unet_only = artifacts.join("sd15-unet-only.safetensors");
    write_adapter_subset(&fixtures.join("sd15.safetensors"), &unet_only, "lora_unet_");
    let adapter = |path: PathBuf, weight: f32| dmstudio_worker::protocol::WorkerLora {
        sha256: dmstudio_worker::supervisor::file_sha256(&path).expect("hash adapter"),
        path: path.to_string_lossy().into_owned(),
        weight,
    };
    let a = |weight| adapter(fixtures.join("sd15.safetensors"), weight);
    let b = |weight| adapter(unet_only.clone(), weight);
    let mut request_id = 0;
    let mut run = |worker: &mut MeasuredWorker, label: &str, loras: Vec<_>| {
        request_id += 1;
        let output = artifacts.join(format!("{label}.ppm"));
        let generation = WorkerCommand::Generate {
            job_id: format!("dms080-{label}"),
            model_path: model.to_string_lossy().into_owned(),
            output_path: output.to_string_lossy().into_owned(),
            prompt: "a red paper kite in a blue sky".to_owned(),
            width: 512,
            height: 512,
            steps: 20,
            seed: 42,
            offload_to_cpu: false,
            sampling: SamplingOptions::default(),
            preview_path: None,
            components: Vec::new(),
        };
        let command = if loras.is_empty() {
            generation
        } else {
            WorkerCommand::GenerateWithLoras {
                generation: Box::new(generation),
                loras,
            }
        };
        let started = Instant::now();
        worker
            .generate_with_timeout(
                &WorkerRequest {
                    protocol_version: PROTOCOL_VERSION.to_owned(),
                    request_id,
                    command,
                },
                Duration::from_secs(10 * 60),
            )
            .unwrap_or_else(|error| panic!("{label} failed: {error}"));
        println!(
            "DMS080 case={label} seconds={:.2}",
            started.elapsed().as_secs_f64()
        );
        let image = std::fs::read(&output).expect("read generated image");
        assert!(meaningful_reference_image(&image), "{label} is blank");
        image
    };

    let resident_log = artifacts.join("resident.stderr.log");
    let mut resident = MeasuredWorker::start(&bridge, &resident_log).expect("start worker");
    let none_first = run(&mut resident, "none-1", Vec::new());
    let a_full = run(&mut resident, "a-1.0", vec![a(1.0)]);
    let a_half = run(&mut resident, "a-0.5", vec![a(0.5)]);
    let b_full = run(&mut resident, "b-1.0", vec![b(1.0)]);
    let a_and_b = run(&mut resident, "a-1.0+b-0.5", vec![a(1.0), b(0.5)]);
    let a_repeat = run(&mut resident, "a-1.0-repeat", vec![a(1.0)]);
    let none_last = run(&mut resident, "none-2", Vec::new());
    drop(resident);

    let mut fresh_lora = MeasuredWorker::start(&bridge, &artifacts.join("fresh-a.stderr.log"))
        .expect("start fresh LoRA worker");
    let fresh_a_half = run(&mut fresh_lora, "fresh-a-0.5", vec![a(0.5)]);
    drop(fresh_lora);
    let mut fresh_plain = MeasuredWorker::start(&bridge, &artifacts.join("fresh-none.stderr.log"))
        .expect("start fresh plain worker");
    let fresh_none = run(&mut fresh_plain, "fresh-none", Vec::new());
    drop(fresh_plain);

    let log = std::fs::read_to_string(&resident_log).expect("read resident stderr");
    let contexts = log.matches("DMS052_FLASH_ATTN").count();
    let bound = 1.0;
    let differences = [
        (
            "none-2 vs none-1",
            ppm_mean_absolute_difference(&none_first, &none_last),
        ),
        (
            "none-1 vs fresh-none",
            ppm_mean_absolute_difference(&none_first, &fresh_none),
        ),
        (
            "a-1.0 repeat",
            ppm_mean_absolute_difference(&a_full, &a_repeat),
        ),
        (
            "a-0.5 vs fresh",
            ppm_mean_absolute_difference(&a_half, &fresh_a_half),
        ),
    ];
    let effects = [
        (
            "a-1.0 vs none",
            ppm_mean_absolute_difference(&none_first, &a_full),
        ),
        (
            "a-0.5 vs a-1.0",
            ppm_mean_absolute_difference(&a_half, &a_full),
        ),
        (
            "a+b vs a-1.0",
            ppm_mean_absolute_difference(&a_and_b, &a_full),
        ),
        (
            "b-1.0 vs a-1.0",
            ppm_mean_absolute_difference(&b_full, &a_full),
        ),
    ];
    println!(
        "DMS080 contexts={contexts} parity={differences:?} effects={effects:?} evidence={}",
        artifacts.display()
    );
    assert_eq!(
        contexts, 1,
        "one runtime-LoRA context serves every job, with or without adapters"
    );
    for (label, difference) in differences {
        assert!(difference <= bound, "{label} differs by {difference:.3}");
    }
    for (label, effect) in effects {
        assert!(
            effect >= bound,
            "{label} shows no adapter effect ({effect:.3})"
        );
    }
}

/// DMS-080: two models alternate in one worker without reloading either,
/// and resident outputs match fresh workers.
#[test]
#[cfg(target_os = "macos")]
#[ignore = "requires a native Metal bridge, DMS_SD_MODEL, DMS_SDXL_MODEL, and 12 GiB free memory"]
fn alternating_models_reuse_two_resident_contexts_with_fresh_context_parity() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let resolve = |name: &str| {
        PathBuf::from(std::env::var_os(name).unwrap_or_else(|| panic!("set {name}")))
            .canonicalize()
            .unwrap_or_else(|error| panic!("resolve {name}: {error}"))
    };
    let (bridge, sd15, sdxl) = (
        resolve("DMS_SD_BRIDGE"),
        resolve("DMS_SD_MODEL"),
        resolve("DMS_SDXL_MODEL"),
    );
    let run_id = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let artifacts = root.join(format!(
        "tmp/dms080-model-residency/{run_id}-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&artifacts).expect("create repository-local test artifacts");
    let mut request_id = 0;
    let mut run = |worker: &mut MeasuredWorker, label: &str, model: &PathBuf| {
        request_id += 1;
        let output = artifacts.join(format!("{label}.ppm"));
        let started = Instant::now();
        worker
            .generate_with_timeout(
                &WorkerRequest {
                    protocol_version: PROTOCOL_VERSION.to_owned(),
                    request_id,
                    command: WorkerCommand::Generate {
                        job_id: format!("dms080-{label}"),
                        model_path: model.to_string_lossy().into_owned(),
                        output_path: output.to_string_lossy().into_owned(),
                        prompt: "a red paper kite in a blue sky".to_owned(),
                        width: 512,
                        height: 512,
                        steps: 12,
                        seed: 42,
                        offload_to_cpu: false,
                        sampling: SamplingOptions::default(),
                        preview_path: None,
                        components: Vec::new(),
                    },
                },
                Duration::from_secs(10 * 60),
            )
            .unwrap_or_else(|error| panic!("{label} failed: {error}"));
        println!(
            "DMS080 case={label} seconds={:.2}",
            started.elapsed().as_secs_f64()
        );
        let image = std::fs::read(&output).expect("read generated image");
        assert!(meaningful_reference_image(&image), "{label} is blank");
        image
    };

    let resident_log = artifacts.join("resident.stderr.log");
    let mut resident = MeasuredWorker::start(&bridge, &resident_log).expect("start worker");
    let sd15_first = run(&mut resident, "sd15-1", &sd15);
    let sdxl_first = run(&mut resident, "sdxl-1", &sdxl);
    let sd15_second = run(&mut resident, "sd15-2", &sd15);
    let sdxl_second = run(&mut resident, "sdxl-2", &sdxl);
    drop(resident);
    let mut fresh = MeasuredWorker::start(&bridge, &artifacts.join("fresh-sdxl.stderr.log"))
        .expect("start fresh worker");
    let sdxl_fresh = run(&mut fresh, "sdxl-fresh", &sdxl);
    drop(fresh);

    let log = std::fs::read_to_string(&resident_log).expect("read resident stderr");
    let contexts = log.matches("DMS052_FLASH_ATTN").count();
    let gates = log
        .lines()
        .filter(|line| line.starts_with("DMS080_RESIDENCY available_bytes="))
        .collect::<Vec<_>>();
    println!(
        "DMS080 contexts={contexts} gates={gates:?} evidence={}",
        artifacts.display()
    );
    assert!(
        gates
            .iter()
            .all(|line| line.ends_with("keep_extra_contexts=true")),
        "free memory fell below the residency gate; this run cannot prove reuse"
    );
    assert_eq!(contexts, 2, "each model is loaded once and then reused");
    assert_eq!(
        log.matches("DMS080_RESIDENCY context_reused=false").count(),
        2
    );
    assert_eq!(
        log.matches("DMS080_RESIDENCY context_reused=true").count(),
        2
    );
    assert!(log.contains("DMS080_RESIDENCY resident_contexts=2"));
    for (label, first, second) in [
        ("sd15 repeat", &sd15_first, &sd15_second),
        ("sdxl repeat", &sdxl_first, &sdxl_second),
        ("sdxl vs fresh", &sdxl_first, &sdxl_fresh),
    ] {
        let difference = ppm_mean_absolute_difference(first, second);
        assert!(difference <= 1.0, "{label} differs by {difference:.3}");
    }
}

#[test]
#[cfg(target_os = "macos")]
#[ignore = "requires a native Metal bridge and licensed SD 1.5 model; runs 36 generations"]
fn records_repeatable_cold_and_resident_memory_evidence() {
    let bridge = PathBuf::from(std::env::var_os("DMS_SD_BRIDGE").expect("set DMS_SD_BRIDGE"))
        .canonicalize()
        .expect("resolve native bridge");
    let model = PathBuf::from(std::env::var_os("DMS_SD_MODEL").expect("set DMS_SD_MODEL"))
        .canonicalize()
        .expect("resolve SD 1.5 model");
    let run_id = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let artifacts = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../../tmp/dms010-repeatability/{run_id}-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&artifacts).expect("create evidence directory");
    let worker_path = std::path::Path::new(env!("CARGO_BIN_EXE_dmstudio-inference-worker"));
    let provenance = format!(
        "source_commit={}os={}hardware={}model={}\nmodel_sha256={}bridge={}\nbridge_sha256={}worker_sha256={}backend=metal\nrecipe=stable-diffusion-1-5\nquantization=unspecified\nwidth=512\nheight=512\nsteps=20\nbatch=1\nprompt=a red paper kite in a blue sky\nruntime_commit=e41fbcf455e0fbb45e08bd535b00d6cba865e921\nmeasurement=process lifetime physical footprint; NOT per-job or GPU-only peak\nfit_class=unknown; no production profile registered\n",
        command_text("git", &["rev-parse".as_ref(), "HEAD".as_ref()]),
        command_text("sw_vers", &[]),
        command_text("system_profiler", &["SPHardwareDataType".as_ref(), "SPDisplaysDataType".as_ref()]),
        model.display(),
        command_text("shasum", &["-a".as_ref(), "256".as_ref(), model.as_os_str()]),
        bridge.display(),
        command_text("shasum", &["-a".as_ref(), "256".as_ref(), bridge.as_os_str()]),
        command_text("shasum", &["-a".as_ref(), "256".as_ref(), worker_path.as_os_str()]),
    );
    std::fs::write(artifacts.join("provenance.txt"), provenance).expect("write provenance");
    std::fs::write(
        artifacts.join("source.patch"),
        command_text("git", &["diff".as_ref(), "HEAD".as_ref()]),
    )
    .expect("persist exact uncommitted measurement changes");
    let mut records =
        std::fs::File::create(artifacts.join("jobs.csv")).expect("create job records");
    writeln!(records, "series,mode,worker,job,phase,seed,fit_class,outcome,elapsed_ms,available_system_before_bytes,current_phys_footprint_bytes,lifetime_max_phys_footprint_bytes").unwrap();
    records.sync_all().unwrap();
    println!("DMS010 evidence={}", artifacts.display());
    let mut failures = Vec::new();
    for (series_index, series) in ["calibration", "verification"].into_iter().enumerate() {
        for (mode, offload) in [("standard", false), ("cpu-offload", true)] {
            for worker_index in 0..3 {
                let stderr = artifacts.join(format!("{series}-{mode}-{worker_index}.stderr.log"));
                let mut worker = match MeasuredWorker::start(&bridge, &stderr) {
                    Ok(worker) => worker,
                    Err(error) => {
                        failures.push(format!("{series}/{mode}/{worker_index} startup: {error}"));
                        continue;
                    }
                };
                let mut previous_peak = 0;
                for job_index in 0..3 {
                    let phase = if job_index == 0 { "cold" } else { "resident" };
                    let seed = 42 + (series_index * 100 + worker_index * 3 + job_index) as i64;
                    let output =
                        artifacts.join(format!("{series}-{mode}-{worker_index}-{job_index}.ppm"));
                    let mut system = sysinfo::System::new();
                    system.refresh_memory();
                    let started = Instant::now();
                    let request = WorkerRequest {
                        protocol_version: PROTOCOL_VERSION.to_owned(),
                        request_id: job_index as u64 + 1,
                        command: WorkerCommand::Generate {
                            job_id: format!("{series}-{mode}-{worker_index}-{job_index}"),
                            model_path: model.to_string_lossy().into_owned(),
                            output_path: output.to_string_lossy().into_owned(),
                            prompt: "a red paper kite in a blue sky".to_owned(),
                            width: 512,
                            height: 512,
                            steps: 20,
                            seed,
                            offload_to_cpu: offload,
                            sampling: SamplingOptions::default(),
                            preview_path: None,
                            components: Vec::new(),
                        },
                    };
                    // Persist the attempt before sending so interruptions cannot erase its denominator.
                    writeln!(records, "{series},{mode},{worker_index},{job_index},{phase},{seed},unknown,attempted,0,{},,", system.available_memory()).unwrap();
                    records.sync_all().unwrap();
                    let result = worker.generate(&request).and_then(|()| {
                        let image = std::fs::read(&output).map_err(|error| error.to_string())?;
                        if !valid_reference_image(&image) {
                            return Err("invalid or uniform reference image".to_owned());
                        }
                        Ok(())
                    });
                    let log = std::fs::read_to_string(&stderr).expect("read native worker log");
                    let samples: Vec<_> = log
                        .lines()
                        .filter_map(parse_process_footprint_sample)
                        .collect();
                    let footprint = samples.last().copied();
                    let footprint_valid =
                        valid_footprint_series(&samples, job_index + 1, previous_peak);
                    let outcome = match &result {
                        Err(error) if error.starts_with("out_of_memory:") => "out_of_memory",
                        Err(_) => "failed",
                        Ok(()) if !footprint_valid => "invalid_measurement",
                        Ok(()) => "completed",
                    };
                    let (current, peak) = footprint
                        .map(|(current, peak)| (current.to_string(), peak.to_string()))
                        .unwrap_or_default();
                    writeln!(records, "{series},{mode},{worker_index},{job_index},{phase},{seed},unknown,{outcome},{},{},{current},{peak}", started.elapsed().as_millis(), system.available_memory()).unwrap();
                    records.sync_all().unwrap();
                    println!("DMS010 {series} {mode} worker={worker_index} phase={phase} outcome={outcome} lifetime_peak_bytes={peak}");
                    if outcome != "completed" {
                        failures.push(format!("{series}/{mode}/{worker_index}/{job_index}: {result:?}; footprint_valid={footprint_valid}"));
                        break;
                    }
                    previous_peak = footprint.expect("validated footprint").1;
                }
            }
        }
    }
    std::fs::write(artifacts.join("failures.txt"), failures.join("\n")).expect("persist failures");
    assert!(
        failures.is_empty(),
        "native evidence has failures: {failures:?}; see {}",
        artifacts.display()
    );
}

fn valid_footprint_series(samples: &[(u64, u64)], expected: usize, previous_peak: u64) -> bool {
    samples.len() == expected
        && !samples.is_empty()
        && samples
            .iter()
            .all(|(current, peak)| *current > 0 && current <= peak)
        && samples.windows(2).all(|pair| pair[0].1 <= pair[1].1)
        && samples
            .last()
            .is_some_and(|(_, peak)| *peak >= previous_peak)
}

#[test]
fn rejects_incomplete_or_inconsistent_footprint_series() {
    assert!(valid_footprint_series(&[(10, 20), (12, 21)], 2, 20));
    assert!(!valid_footprint_series(&[], 0, 0));
    assert!(!valid_footprint_series(&[(10, 20)], 2, 0));
    assert!(!valid_footprint_series(&[(0, 20)], 1, 0));
    assert!(!valid_footprint_series(&[(21, 20)], 1, 0));
    assert!(!valid_footprint_series(&[(10, 20), (10, 19)], 2, 0));
    assert!(!valid_footprint_series(&[(10, 20)], 1, 21));
}

#[test]
#[cfg(target_os = "macos")]
#[ignore = "native Metal exact-workload evaluation; 60 generations after profile freeze"]
fn evaluates_frozen_fit_profile_on_sixty_native_jobs() {
    use dmstudio_resolver::{
        estimate_fit, parse_measured_profiles, FitQuery, FitStatus, GpuMemory, GpuMemoryKind,
        HardwareSnapshot,
    };
    use dmstudio_worker::supervisor::{file_sha256, EXECUTION_POLICY};
    let frozen = include_str!("../../../crates/dmstudio-resolver/profiles/measured-v1.json");
    let profiles = parse_measured_profiles(frozen).expect("validate frozen profile registry");
    assert_eq!(profiles.len(), 1, "evaluate profiles separately");
    let profile = &profiles[0];
    let identity = profile.workload.as_ref().unwrap();
    assert_eq!(identity.execution_policy, EXECUTION_POLICY);
    assert_eq!(identity.backend, "metal");
    let bridge = PathBuf::from(std::env::var_os("DMS_SD_BRIDGE").expect("set DMS_SD_BRIDGE"))
        .canonicalize()
        .unwrap();
    let model = PathBuf::from(std::env::var_os("DMS_SD_MODEL").expect("set DMS_SD_MODEL"))
        .canonicalize()
        .unwrap();
    assert_eq!(
        file_sha256(&bridge).unwrap(),
        identity.bridge_sha256,
        "bridge must match measured build"
    );
    assert_eq!(
        file_sha256(&model).unwrap(),
        identity.model_sha256,
        "checkpoint must match measured workload"
    );
    let device = metal::Device::system_default().expect("native Metal device");
    assert!(
        device.has_unified_memory(),
        "shared-budget profile requires unified memory"
    );
    let query = FitQuery {
        recipe_id: profile.recipe_id.clone(),
        quantization: profile.quantization.clone(),
        width: profile.width,
        height: profile.height,
        workload: Some(identity.clone()),
    };
    let run_id = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let artifacts = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../../tmp/dms010-rated-evaluation/{run_id}-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&artifacts).unwrap();
    std::fs::write(artifacts.join("frozen-profile.json"), frozen).unwrap();
    std::fs::write(
        artifacts.join("source.patch"),
        command_text("git", &["diff".as_ref(), "HEAD".as_ref()]),
    )
    .unwrap();
    std::fs::write(artifacts.join("provenance.txt"), format!(
        "commit={}os={}hardware={}worker={}model_sha256={}\nbridge_sha256={}\nfit_class=fits\nprofile_frozen_before_first_job=true\n",
        command_text("git", &["rev-parse".as_ref(), "HEAD".as_ref()]),
        command_text("sw_vers", &[]),
        command_text("system_profiler", &["SPHardwareDataType".as_ref(), "SPDisplaysDataType".as_ref()]),
        file_sha256(std::path::Path::new(env!("CARGO_BIN_EXE_dmstudio-inference-worker"))).unwrap(),
        identity.model_sha256, identity.bridge_sha256)).unwrap();
    let mut records = std::fs::File::create(artifacts.join("jobs.jsonl")).unwrap();
    let mut failures = Vec::new();
    let mut attempts = 0u32;
    let mut completed = 0u32;
    let mut ooms = 0u32;
    let mut maximum_peak = 0u64;
    println!("DMS010 rated_evidence={}", artifacts.display());
    for worker_index in 0..12 {
        let stderr = artifacts.join(format!("worker-{worker_index}.stderr.log"));
        let mut worker = match MeasuredWorker::start(&bridge, &stderr) {
            Ok(worker) => worker,
            Err(error) => {
                failures.push(format!("worker {worker_index} startup: {error}"));
                continue;
            }
        };
        let mut previous_peak = 0;
        for job_index in 0..5 {
            let mut system = sysinfo::System::new();
            system.refresh_memory();
            let hardware = HardwareSnapshot {
                hardware_key: Some(format!(
                    "macos:apple:{}",
                    device.name().trim().to_ascii_lowercase()
                )),
                system_total_bytes: Some(system.total_memory()),
                system_used_bytes: Some(system.used_memory()),
                system_available_bytes: Some(system.available_memory()),
                gpu: Some(GpuMemory {
                    vendor: Some("Apple".to_owned()),
                    model: Some(device.name().to_owned()),
                    kind: GpuMemoryKind::Unified,
                    total_bytes: None,
                    available_bytes: None,
                    working_set_limit_bytes: Some(device.recommended_max_working_set_size()),
                }),
            };
            let fit = estimate_fit(&query, &hardware, &profiles);
            if fit.status != FitStatus::Fits {
                failures.push(format!(
                    "worker {worker_index} job {job_index} not rated Fits: {:?}",
                    fit.limitations
                ));
                break;
            }
            let seed = 1000 + worker_index * 5 + job_index;
            let output = artifacts.join(format!("image-{worker_index}-{job_index}.ppm"));
            let job_id = format!("rated-{worker_index}-{job_index}");
            let phase = if job_index == 0 { "cold" } else { "resident" };
            let attempt = serde_json::json!({"jobId": job_id, "phase":phase, "fitClass":"fits",
                "event":"attempted", "seed":seed, "hardware":hardware, "query":query});
            writeln!(records, "{attempt}").unwrap();
            records.sync_all().unwrap();
            attempts += 1;
            let started = Instant::now();
            let result = worker
                .generate(&WorkerRequest {
                    protocol_version: PROTOCOL_VERSION.to_owned(),
                    request_id: job_index as u64 + 1,
                    command: WorkerCommand::Generate {
                        job_id: job_id.clone(),
                        model_path: model.to_string_lossy().into_owned(),
                        output_path: output.to_string_lossy().into_owned(),
                        prompt: identity.prompt.clone(),
                        width: query.width,
                        height: query.height,
                        steps: identity.steps,
                        seed: seed.into(),
                        offload_to_cpu: false,
                        sampling: SamplingOptions::default(),
                        preview_path: None,
                        components: Vec::new(),
                    },
                })
                .and_then(|()| {
                    let image = std::fs::read(&output).map_err(|error| error.to_string())?;
                    if valid_reference_image(&image) {
                        Ok(())
                    } else {
                        Err("invalid generated image".to_owned())
                    }
                });
            let log = std::fs::read_to_string(&stderr).unwrap();
            let samples: Vec<_> = log
                .lines()
                .filter_map(parse_process_footprint_sample)
                .collect();
            let valid = valid_footprint_series(&samples, job_index as usize + 1, previous_peak);
            let outcome = match &result {
                Err(error) if error.starts_with("out_of_memory:") => {
                    ooms += 1;
                    "out_of_memory"
                }
                Err(_) => "failed",
                Ok(()) if !valid => "invalid_measurement",
                Ok(()) => {
                    completed += 1;
                    "completed"
                }
            };
            let terminal = serde_json::json!({"jobId":job_id, "phase":phase, "fitClass":"fits",
                "event":outcome,"elapsedMs":started.elapsed().as_millis(),
                "footprint":samples.last(), "error":result.as_ref().err()});
            writeln!(records, "{terminal}").unwrap();
            records.sync_all().unwrap();
            println!("DMS010 rated worker={worker_index} job={job_index} phase={phase} outcome={outcome}");
            if outcome != "completed" {
                failures.push(format!("{job_id}: {result:?}, valid_footprint={valid}"));
                break;
            }
            previous_peak = samples.last().unwrap().1;
            maximum_peak = maximum_peak.max(previous_peak);
        }
    }
    let unchanged = file_sha256(&model).unwrap() == identity.model_sha256
        && file_sha256(&bridge).unwrap() == identity.bridge_sha256;
    let summary = serde_json::json!({"attempts":attempts,"completed":completed,"ooms":ooms,
        "otherFailures":failures,"maximumLifetimeFootprintBytes":maximum_peak,"inputsUnchanged":unchanged,
        "observedGatePassed":attempts == 60 && completed == 60 && ooms * 100 < attempts * 2,
        "scope":"exact workload, hardware and available-memory snapshots; observed rate, not statistical guarantee"});
    std::fs::write(
        artifacts.join("summary.json"),
        serde_json::to_string_pretty(&summary).unwrap(),
    )
    .unwrap();
    println!("DMS010 rated_summary={summary}");
    assert!(unchanged, "inputs changed during evaluation");
    assert_eq!(attempts, 60, "all sixty planned jobs must be attempted");
    assert!(
        failures.is_empty(),
        "non-OOM failures also fail this native evaluation: {failures:?}"
    );
    assert_eq!(completed, 60);
    assert!(
        ooms * 100 < attempts * 2,
        "observed OOM rate must be strictly below 2%"
    );
    assert!(
        maximum_peak <= profile.standard.shared_budget_bytes.unwrap(),
        "frozen budget exceeded"
    );
}

#[test]
#[ignore = "requires a locally built native bridge and licensed SD 1.5 model"]
fn applies_sampling_overrides_and_streams_previews_through_the_native_worker() {
    use dmstudio_worker::protocol::{GenerationStage, Sampler, Scheduler, WorkerImageInput};
    use dmstudio_worker::supervisor::GenerationUpdate;
    let bridge = PathBuf::from(std::env::var_os("DMS_SD_BRIDGE").expect("set DMS_SD_BRIDGE"));
    let model = PathBuf::from(std::env::var_os("DMS_SD_MODEL").expect("set DMS_SD_MODEL"));
    let artifacts = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tmp/dms026-native-smoke");
    std::fs::create_dir_all(&artifacts).expect("create repository-local test artifacts");
    let supervisor = WorkerSupervisor::new(WorkerConfig {
        executable: PathBuf::from(env!("CARGO_BIN_EXE_dmstudio-inference-worker")),
        arguments: Vec::new(),
        environment: Vec::new(),
        bridge_library: Some(bridge),
        backend: Backend::for_current_platform().expect("supported native backend"),
        startup_timeout: Duration::from_secs(10),
        request_timeout: Duration::from_secs(30 * 60),
        idle_ttl: Duration::from_secs(10 * 60),
    });
    let generate =
        |name: &str, sampling: SamplingOptions, preview: bool, image: Option<&WorkerImageInput>| {
            let output = artifacts.join(format!("{name}-{}.ppm", std::process::id()));
            let preview_path = artifacts.join(format!("{name}-{}.preview.ppm", std::process::id()));
            let mut updates = Vec::new();
            let request = GenerationRequest {
                job_id: format!("{name}-{}", std::process::id()),
                model_path: model.to_string_lossy().into_owned(),
                output_path: output.to_string_lossy().into_owned(),
                prompt: "a red paper kite in a blue sky".to_owned(),
                width: 512,
                height: 512,
                steps: 12,
                seed: 7,
                sampling,
                preview_path: preview.then(|| preview_path.to_string_lossy().into_owned()),
                hardware_key: None,
                fit_query: dmstudio_resolver::FitQuery {
                    recipe_id: "stable-diffusion-1-5".to_owned(),
                    quantization: None,
                    width: 512,
                    height: 512,
                    workload: None,
                },
                offload_retry_profile: None,
                components: Vec::new(),
            };
            let result = if let Some(image) = image {
                supervisor.generate_with_image(&request, image, &AtomicBool::new(false), |update| {
                    updates.push(update)
                })
            } else {
                supervisor.generate_with_updates(&request, &AtomicBool::new(false), |update| {
                    updates.push(update)
                })
            };
            result.expect("native generation succeeds");
            let image = std::fs::read(&output).unwrap();
            assert!(
                valid_reference_image(&image),
                "{name} produced a valid image"
            );
            (image, updates, preview_path)
        };
    let (defaults, default_updates, _) =
        generate("defaults", SamplingOptions::default(), false, None);
    assert!(default_updates.contains(&GenerationUpdate::Stage(GenerationStage::LoadingModel)));
    assert!(default_updates.contains(&GenerationUpdate::Stage(GenerationStage::Preparing)));
    let assert_sampling_progress = |updates: &[GenerationUpdate], expected_total| {
        let progress = updates
            .iter()
            .filter_map(|update| match update {
                GenerationUpdate::Progress { step, total_steps } => Some((*step, *total_steps)),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(progress.first(), Some(&(0, expected_total)), "{progress:?}");
        assert_eq!(
            progress.last(),
            Some(&(expected_total, expected_total)),
            "{progress:?}"
        );
        assert!(
            progress
                .iter()
                .all(|(step, total)| *total == expected_total && *step <= *total)
                && progress.windows(2).all(|pair| pair[0].0 <= pair[1].0),
            "only monotonic sampling progress is reported: {progress:?}"
        );
    };
    assert_sampling_progress(&default_updates, 12);
    let (explicit_defaults, _, _) = generate(
        "explicit-defaults",
        SamplingOptions {
            negative_prompt: None,
            cfg_scale: Some(7.0),
            sampler: Some(Sampler::EulerA),
            scheduler: Some(Scheduler::Discrete),
            ..SamplingOptions::default()
        },
        false,
        None,
    );
    assert_eq!(
        defaults, explicit_defaults,
        "explicit SD 1.5 defaults reproduce the runtime defaults"
    );
    let (overridden, updates, preview_path) = generate(
        "overrides",
        SamplingOptions {
            negative_prompt: Some("clouds".to_owned()),
            cfg_scale: Some(4.0),
            sampler: Some(Sampler::Dpmpp2m),
            scheduler: Some(Scheduler::Karras),
            ..SamplingOptions::default()
        },
        true,
        None,
    );
    assert_ne!(defaults, overridden, "overrides change the generated image");
    assert_sampling_progress(&updates, 12);
    assert!(
        updates
            .iter()
            .any(|update| matches!(update, GenerationUpdate::Preview { .. })),
        "previews were streamed: {updates:?}"
    );
    let preview = std::fs::read(preview_path).expect("latest preview remains on disk");
    assert!(
        preview.starts_with(b"P6\n64 64\n255\n"),
        "SD 1.5 latent preview is 64x64"
    );
    let source = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../recipes/parity/stable-diffusion-1-5/defaults-portrait.png");
    let sha256 = dmstudio_worker::supervisor::file_sha256(&source).unwrap();
    let retained = artifacts.join(format!("{sha256}.png"));
    std::fs::copy(source, &retained).expect("retain source PNG");
    let image = WorkerImageInput {
        path: retained.to_string_lossy().into_owned(),
        sha256,
        strength: 0.5,
    };
    let (_, image_updates, _) = generate(
        "source-half",
        SamplingOptions::default(),
        false,
        Some(&image),
    );
    assert_sampling_progress(&image_updates, 7);
    assert!(
        image_updates
            .iter()
            .all(|update| !matches!(update, GenerationUpdate::Preview { .. })),
        "preview callbacks do not leak between jobs"
    );
}

#[test]
#[ignore = "requires an older native bridge and licensed SD 1.5 model"]
fn rejects_a_bridge_without_sampling_specific_progress() {
    use dmstudio_worker::supervisor::WorkerError;
    let bridge =
        PathBuf::from(std::env::var_os("DMS_OLD_SD_BRIDGE").expect("set DMS_OLD_SD_BRIDGE"));
    let model = PathBuf::from(std::env::var_os("DMS_SD_MODEL").expect("set DMS_SD_MODEL"));
    let artifacts = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tmp/dms026-native-smoke");
    std::fs::create_dir_all(&artifacts).expect("create repository-local test artifacts");
    let supervisor = WorkerSupervisor::new(WorkerConfig {
        executable: PathBuf::from(env!("CARGO_BIN_EXE_dmstudio-inference-worker")),
        arguments: Vec::new(),
        environment: Vec::new(),
        bridge_library: Some(bridge),
        backend: Backend::for_current_platform().expect("supported native backend"),
        startup_timeout: Duration::from_secs(10),
        request_timeout: Duration::from_secs(30 * 60),
        idle_ttl: Duration::from_secs(10 * 60),
    });
    let result = supervisor.generate(
        &GenerationRequest {
            job_id: format!("old-bridge-{}", std::process::id()),
            model_path: model.to_string_lossy().into_owned(),
            output_path: artifacts
                .join(format!("old-bridge-{}.ppm", std::process::id()))
                .to_string_lossy()
                .into_owned(),
            prompt: "a red paper kite in a blue sky".to_owned(),
            width: 512,
            height: 512,
            steps: 4,
            seed: 7,
            sampling: SamplingOptions::default(),
            preview_path: None,
            hardware_key: None,
            fit_query: dmstudio_resolver::FitQuery {
                recipe_id: "stable-diffusion-1-5".to_owned(),
                quantization: None,
                width: 512,
                height: 512,
                workload: None,
            },
            offload_retry_profile: None,
            components: Vec::new(),
        },
        &AtomicBool::new(false),
        |_, _| {},
    );
    assert!(
        matches!(&result, Err(WorkerError::Protocol(message)) if message.contains("sampling") && message.contains("make native")),
        "an outdated bridge must fail with rebuild guidance: {result:?}"
    );
}

#[test]
#[cfg(target_os = "macos")]
#[ignore = "requires a native bridge and verified MOSS Base, Qwen3.5, FLUX.2 VAE and tokenizer"]
fn generates_moss_through_extended_component_worker() {
    run_moss_worker(
        "moss-base-q4.gguf",
        8,
        SamplingOptions {
            cfg_scale: Some(3.0),
            flow_shift: Some(5.0),
            sigmas: Some(vec![
                1.0, 0.978453, 0.95418, 0.926626, 0.89508, 0.845148, 0.704534, 0.414568, 0.0,
            ]),
            ..SamplingOptions::default()
        },
        None,
        None,
    );
}

#[test]
#[cfg(target_os = "macos")]
#[ignore = "requires a native bridge and verified MOSS Base, Qwen3.5, FLUX.2 VAE and tokenizer"]
fn generates_moss_base_with_reference_sampling() {
    use dmstudio_worker::protocol::{Sampler, Scheduler};
    run_moss_worker(
        "moss-base-q4.gguf",
        20,
        SamplingOptions {
            cfg_scale: Some(3.0),
            sampler: Some(Sampler::Euler),
            scheduler: Some(Scheduler::Discrete),
            flow_shift: Some(5.0),
            ..SamplingOptions::default()
        },
        None,
        None,
    );
}

#[test]
#[cfg(target_os = "macos")]
#[ignore = "requires a native bridge and verified MOSS SFT, Qwen3.5, FLUX.2 VAE and tokenizer"]
fn generates_moss_sft_with_reference_sampling() {
    use dmstudio_worker::protocol::{Sampler, Scheduler};
    run_moss_worker(
        "moss-sft-q4.gguf",
        20,
        SamplingOptions {
            cfg_scale: Some(3.0),
            sampler: Some(Sampler::Euler),
            scheduler: Some(Scheduler::Discrete),
            flow_shift: Some(5.0),
            ..SamplingOptions::default()
        },
        None,
        None,
    );
}

#[test]
#[cfg(target_os = "macos")]
#[ignore = "requires a native bridge, verified MOSS Base components and an opaque 512x512 source PNG"]
fn investigates_moss_image_to_image_through_the_worker() {
    use dmstudio_worker::protocol::{Sampler, Scheduler};
    let source = PathBuf::from(std::env::var_os("DMS_085_SOURCE").expect("set DMS_085_SOURCE"));
    for diffusion in ["moss-base-q4.gguf", "moss-sft-q4.gguf"] {
        run_moss_worker(
            diffusion,
            20,
            SamplingOptions {
                cfg_scale: Some(3.0),
                sampler: Some(Sampler::Euler),
                scheduler: Some(Scheduler::Discrete),
                flow_shift: Some(5.0),
                ..SamplingOptions::default()
            },
            Some(&source),
            None,
        );
    }
}

#[test]
#[cfg(target_os = "macos")]
#[ignore = "requires the native bridge and verified Krea 2 Turbo components"]
fn investigates_krea_turbo_editing_through_the_worker() {
    use dmstudio_worker::protocol::{ComponentSlot, Sampler, Scheduler};
    let root =
        PathBuf::from(std::env::var_os("DMS_KREA_REFERENCE").expect("set DMS_KREA_REFERENCE"));
    let source = PathBuf::from(std::env::var_os("DMS_085_SOURCE").expect("set DMS_085_SOURCE"));
    run_family_worker(
        &root,
        "krea-2-turbo",
        &[
            (ComponentSlot::DiffusionModel, "krea-turbo-q4.gguf"),
            (ComponentSlot::Llm, "qwen3vl-4b-q4.gguf"),
            (ComponentSlot::Vae, "wan21-vae.safetensors"),
        ],
        8,
        SamplingOptions {
            cfg_scale: Some(1.0),
            sampler: Some(Sampler::Euler),
            scheduler: Some(Scheduler::Discrete),
            flow_shift: Some(1.15),
            ..SamplingOptions::default()
        },
        Some(&source),
        None,
    );
}

#[test]
#[cfg(target_os = "macos")]
#[ignore = "requires the native bridge and verified Qwen-Image 2.1 Turbo components"]
fn investigates_qwen_21_turbo_editing_through_the_worker() {
    use dmstudio_worker::protocol::{ComponentSlot, Sampler, Scheduler};
    let root =
        PathBuf::from(std::env::var_os("DMS_QWEN21_REFERENCE").expect("set DMS_QWEN21_REFERENCE"));
    let source = PathBuf::from(std::env::var_os("DMS_085_SOURCE").expect("set DMS_085_SOURCE"));
    run_family_worker(
        &root,
        "qwen-image-2-1-turbo",
        &[
            (ComponentSlot::DiffusionModel, "qwen21-turbo-q4.gguf"),
            (ComponentSlot::Llm, "qwen3vl-8b-q4.gguf"),
            (ComponentSlot::Vae, "qwen21-vae.safetensors"),
        ],
        8,
        SamplingOptions {
            cfg_scale: Some(1.0),
            sampler: Some(Sampler::Euler),
            scheduler: Some(Scheduler::Flux),
            sigmas: Some(vec![
                1.0, 0.978453, 0.95418, 0.926626, 0.89508, 0.845148, 0.704534, 0.414568, 0.0,
            ]),
            ..SamplingOptions::default()
        },
        Some(&source),
        None,
    );
}

#[test]
#[cfg(target_os = "macos")]
#[ignore = "requires a native bridge, verified MOSS SFT components and the MOSS anime LoRA"]
fn investigates_moss_sft_lora_through_the_worker() {
    use dmstudio_worker::protocol::{Sampler, Scheduler};
    let root =
        PathBuf::from(std::env::var_os("DMS_MOSS_REFERENCE").expect("set DMS_MOSS_REFERENCE"));
    run_moss_worker(
        "moss-sft-q4.gguf",
        20,
        SamplingOptions {
            cfg_scale: Some(3.0),
            sampler: Some(Sampler::Euler),
            scheduler: Some(Scheduler::Discrete),
            flow_shift: Some(5.0),
            ..SamplingOptions::default()
        },
        None,
        Some(&root.join("moss-anime-comfy.safetensors")),
    );
}

#[cfg(target_os = "macos")]
fn run_moss_worker(
    diffusion: &str,
    steps: u32,
    sampling: SamplingOptions,
    source: Option<&Path>,
    lora: Option<&Path>,
) {
    use dmstudio_worker::protocol::ComponentSlot;
    let root =
        PathBuf::from(std::env::var_os("DMS_MOSS_REFERENCE").expect("set DMS_MOSS_REFERENCE"));
    let recipe = if diffusion == "moss-sft-q4.gguf" {
        "moss-image-sft"
    } else {
        "moss-image-base"
    };
    run_family_worker(
        &root,
        recipe,
        &[
            (ComponentSlot::DiffusionModel, diffusion),
            (ComponentSlot::Llm, "qwen35-9b-q4.gguf"),
            (ComponentSlot::Vae, "flux2-vae.safetensors"),
            (ComponentSlot::Tokenizer, "tokenizer.json"),
        ],
        steps,
        sampling,
        source,
        lora,
    );
}

#[cfg(target_os = "macos")]
fn run_family_worker(
    root: &Path,
    recipe: &str,
    files: &[(dmstudio_worker::protocol::ComponentSlot, &str)],
    steps: u32,
    sampling: SamplingOptions,
    source: Option<&Path>,
    lora: Option<&Path>,
) {
    use dmstudio_worker::protocol::{
        FeatherPlacement, MaskedContent, ModelComponent, WorkerImageInput, WorkerLora,
        WorkerMaskInput,
    };
    use dmstudio_worker::supervisor::GenerationUpdate;

    let bridge = PathBuf::from(std::env::var_os("DMS_SD_BRIDGE").expect("set DMS_SD_BRIDGE"));
    let run_id = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let artifacts =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("../../tmp/dms085-worker-{run_id}"));
    std::fs::create_dir(&artifacts).expect("create fresh native output directory");
    let output = artifacts.join("output.ppm");
    let components = files
        .iter()
        .map(|(slot, name)| ModelComponent {
            slot: *slot,
            path: root.join(name).to_string_lossy().into_owned(),
        })
        .collect();
    let supervisor = WorkerSupervisor::new(WorkerConfig {
        executable: PathBuf::from(env!("CARGO_BIN_EXE_dmstudio-inference-worker")),
        arguments: Vec::new(),
        environment: Vec::new(),
        bridge_library: Some(bridge),
        backend: Backend::for_current_platform().unwrap(),
        startup_timeout: Duration::from_secs(10),
        request_timeout: Duration::from_secs(30 * 60),
        idle_ttl: Duration::from_secs(10 * 60),
    });
    let mut progress = Vec::new();
    let request = GenerationRequest {
        job_id: format!("{recipe}-native-smoke"),
        model_path: String::new(),
        output_path: output.to_string_lossy().into_owned(),
        prompt: if source.is_some() {
            "A blue paper kite flying over a blue lake, detailed photograph"
        } else if lora.is_some() {
            "An anime illustration of an astronaut standing on a hill beneath a starry sky."
        } else {
            "A small red paper kite flying over a blue lake, detailed photograph"
        }
        .into(),
        width: 512,
        height: 512,
        steps,
        seed: 42,
        sampling,
        preview_path: None,
        hardware_key: None,
        fit_query: dmstudio_resolver::FitQuery {
            recipe_id: recipe.into(),
            quantization: None,
            width: 512,
            height: 512,
            workload: None,
        },
        offload_retry_profile: None,
        components,
    };
    if let Some(source) = source {
        let sha256 = dmstudio_worker::supervisor::file_sha256(source).unwrap();
        let retained = artifacts.join(format!("{sha256}.png"));
        std::fs::copy(source, &retained).unwrap();
        let input = WorkerImageInput {
            path: retained.to_string_lossy().into_owned(),
            sha256,
            strength: 0.75,
        };
        supervisor
            .generate_with_image(&request, &input, &AtomicBool::new(false), |update| {
                if let GenerationUpdate::Progress { step, total_steps } = update {
                    progress.push((step, total_steps));
                }
            })
            .unwrap_or_else(|error| panic!("{recipe}: image-to-image failed: {error}"));
        let decoder = png::Decoder::new(std::io::BufReader::new(
            std::fs::File::open(source).unwrap(),
        ));
        let mut reader = decoder.read_info().unwrap();
        let mut source_pixels = vec![0; reader.output_buffer_size().unwrap()];
        let frame = reader.next_frame(&mut source_pixels).unwrap();
        assert_eq!(
            (frame.width, frame.height, frame.color_type),
            (512, 512, png::ColorType::Rgb)
        );
        let write_png = |name, color, pixels: &[u8]| {
            let mut bytes = Vec::new();
            let mut encoder = png::Encoder::new(&mut bytes, 512, 512);
            encoder.set_color(color);
            encoder
                .write_header()
                .unwrap()
                .write_image_data(pixels)
                .unwrap();
            let sha256 = dmstudio_worker::supervisor::bytes_sha256(&bytes);
            let folder = artifacts.join(name);
            std::fs::create_dir(&folder).unwrap();
            let path = folder.join(format!("{sha256}.png"));
            std::fs::write(&path, bytes).unwrap();
            (path.to_string_lossy().into_owned(), sha256)
        };
        let mut alternate = source_pixels.clone();
        for pixel in alternate.chunks_exact_mut(3) {
            for channel in pixel {
                *channel = 255 - *channel;
            }
        }
        let (path, sha256) = write_png("alternate", png::ColorType::Rgb, &alternate);
        let mut probe = request.clone();
        probe.output_path = artifacts
            .join("alternate.ppm")
            .to_string_lossy()
            .into_owned();
        supervisor
            .generate_with_image(
                &probe,
                &WorkerImageInput {
                    path,
                    sha256,
                    strength: input.strength,
                },
                &AtomicBool::new(false),
                |_| {},
            )
            .expect("the worker can use a different initial image with the same settings");
        let mean_delta = |left: &[u8], right: &[u8]| {
            assert_eq!(left.len(), right.len());
            left.iter()
                .zip(right)
                .map(|(&a, &b)| f64::from(a.abs_diff(b)))
                .sum::<f64>()
                / left.len() as f64
        };
        let pixels = |path: &Path| {
            let image = std::fs::read(path).unwrap();
            if let Some(rgba) = image.strip_prefix(
                b"P7\nWIDTH 512\nHEIGHT 512\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n",
            ) {
                assert_eq!(rgba.len(), 512 * 512 * 4);
                return rgba
                    .chunks_exact(4)
                    .flat_map(|pixel| pixel[..3].iter().copied())
                    .collect();
            }
            assert!(valid_reference_image(&image));
            image[b"P6\n512 512\n255\n".len()..].to_vec()
        };
        let unmasked = pixels(&output);
        let source_effect = mean_delta(&unmasked, &pixels(Path::new(&probe.output_path)));
        assert!(
            source_effect > 5.0,
            "{recipe}: source effect {source_effect:.2}"
        );
        println!("{recipe}: source effect {source_effect:.2}");
        if recipe == "qwen-image-2-1-turbo" {
            assert!(!progress.is_empty());
            println!("{recipe} worker artifacts: {}", artifacts.display());
            return;
        }

        let mask_pixels: Vec<u8> = (0..512 * 512)
            .map(|i| if i % 512 < 256 { 255 } else { 0 })
            .collect();
        let (path, sha256) = write_png("mask", png::ColorType::Grayscale, &mask_pixels);
        probe.output_path = artifacts.join("masked.ppm").to_string_lossy().into_owned();
        supervisor
            .generate_with_mask(
                &probe,
                &input,
                &WorkerMaskInput {
                    path,
                    sha256,
                    feather: 0,
                    placement: FeatherPlacement::Inside,
                    region: None,
                    content: MaskedContent::Original,
                },
                &AtomicBool::new(false),
                |_| {},
            )
            .unwrap_or_else(|error| panic!("{recipe}: inpainting failed: {error}"));
        let masked = pixels(Path::new(&probe.output_path));
        let mut edit_sum = 0u64;
        for (index, &mask) in mask_pixels.iter().enumerate() {
            let offset = index * 3;
            if mask == 0 {
                assert_eq!(
                    masked[offset..offset + 3],
                    source_pixels[offset..offset + 3]
                );
            } else {
                for i in offset..offset + 3 {
                    edit_sum += u64::from(masked[i].abs_diff(source_pixels[i]));
                }
            }
        }
        let edit_effect = edit_sum as f64 / (256.0 * 512.0 * 3.0);
        assert!(
            edit_effect > 5.0,
            "{recipe}: masked edit effect {edit_effect:.2}"
        );
        println!("{recipe}: masked edit effect {edit_effect:.2}");
    } else if let Some(lora) = lora {
        let baseline = artifacts.join("baseline.ppm");
        let mut baseline_request = request.clone();
        baseline_request.job_id = "moss-native-baseline".into();
        baseline_request.output_path = baseline.to_string_lossy().into_owned();
        supervisor
            .generate(&baseline_request, &AtomicBool::new(false), |_, _| {})
            .expect("native MOSS baseline generation succeeds");
        let selection = WorkerLora {
            path: lora.to_string_lossy().into_owned(),
            sha256: dmstudio_worker::supervisor::file_sha256(lora).unwrap(),
            weight: 1.0,
        };
        supervisor
            .generate_with_loras_and_updates(
                &request,
                &[selection],
                &AtomicBool::new(false),
                |update| {
                    if let GenerationUpdate::Progress { step, total_steps } = update {
                        progress.push((step, total_steps));
                    }
                },
            )
            .expect("native MOSS generation with LoRA through worker succeeds");
        assert_ne!(
            std::fs::read(baseline).unwrap(),
            std::fs::read(&output).unwrap(),
            "the selected LoRA must change the generated output"
        );
    } else {
        supervisor
            .generate(&request, &AtomicBool::new(false), |step, total| {
                progress.push((step, total))
            })
            .expect("native MOSS generation through worker succeeds");
    }
    if source.is_none() {
        assert!(valid_reference_image(&std::fs::read(&output).unwrap()));
    }
    assert!(!progress.is_empty());
    assert!(progress
        .iter()
        .all(|(step, total)| *step <= *total && *total <= steps));
    let resident = supervisor.resident_models();
    assert_eq!(resident.models.len(), 1);
    for (slot, _) in files {
        assert!(resident.models[0]
            .components
            .iter()
            .any(|component| component.slot == *slot));
    }
    println!("{recipe} worker artifacts: {}", artifacts.display());
}

#[test]
#[cfg(target_os = "macos")]
#[ignore = "requires Qwen 2.1 Turbo, its vision encoder, a native bridge and a source PNG"]
fn qwen_21_turbo_edits_a_reference_through_the_worker() {
    use dmstudio_worker::protocol::{
        ComponentSlot, ModelComponent, Sampler, Scheduler, WorkerReferenceImage,
    };
    use dmstudio_worker::supervisor::GenerationUpdate;
    let root =
        PathBuf::from(std::env::var_os("DMS_QWEN21_REFERENCE").expect("set DMS_QWEN21_REFERENCE"));
    let bridge = PathBuf::from(std::env::var_os("DMS_SD_BRIDGE").expect("set DMS_SD_BRIDGE"));
    let source = PathBuf::from(std::env::var_os("DMS_085_SOURCE").expect("set DMS_085_SOURCE"));
    let run_id = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let artifacts = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join(format!("../../tmp/dms085-qwen21-edit-worker-{run_id}"));
    std::fs::create_dir(&artifacts).unwrap();
    let hash = dmstudio_worker::supervisor::file_sha256(&source).unwrap();
    let retained = artifacts.join(format!("{hash}.png"));
    std::fs::copy(source, &retained).unwrap();
    let output = artifacts.join("output.pam");
    let components = [
        (ComponentSlot::DiffusionModel, "qwen21-turbo-q4.gguf"),
        (ComponentSlot::Llm, "qwen3vl-8b-q4.gguf"),
        (ComponentSlot::LlmVision, "qwen3vl-8b-mmproj-f16.gguf"),
        (ComponentSlot::Vae, "qwen21-vae.safetensors"),
    ]
    .into_iter()
    .map(|(slot, name)| ModelComponent {
        slot,
        path: root.join(name).to_string_lossy().into_owned(),
    })
    .collect();
    let supervisor = WorkerSupervisor::new(WorkerConfig {
        executable: PathBuf::from(env!("CARGO_BIN_EXE_dmstudio-inference-worker")),
        arguments: Vec::new(),
        environment: Vec::new(),
        bridge_library: Some(bridge),
        backend: Backend::for_current_platform().unwrap(),
        startup_timeout: Duration::from_secs(10),
        request_timeout: Duration::from_secs(30 * 60),
        idle_ttl: Duration::from_secs(10 * 60),
    });
    let mut progress = Vec::new();
    supervisor
        .generate_with_reference(
            &GenerationRequest {
                job_id: "qwen21-reference".into(),
                model_path: String::new(),
                output_path: output.to_string_lossy().into_owned(),
                prompt:
                    "Change the red kite to a blue kite, preserving the landscape and composition."
                        .into(),
                width: 512,
                height: 512,
                steps: 8,
                seed: 42,
                sampling: SamplingOptions {
                    cfg_scale: Some(1.0),
                    sampler: Some(Sampler::Euler),
                    scheduler: Some(Scheduler::Flux),
                    sigmas: Some(vec![
                        1.0, 0.978453, 0.95418, 0.926626, 0.89508, 0.845148, 0.704534, 0.414568,
                        0.0,
                    ]),
                    ..SamplingOptions::default()
                },
                preview_path: None,
                hardware_key: None,
                fit_query: dmstudio_resolver::FitQuery {
                    recipe_id: "qwen-image-2-1-turbo".into(),
                    quantization: None,
                    width: 512,
                    height: 512,
                    workload: None,
                },
                offload_retry_profile: None,
                components,
            },
            &WorkerReferenceImage {
                path: retained.to_string_lossy().into_owned(),
                sha256: hash,
            },
            &AtomicBool::new(false),
            |update| {
                if let GenerationUpdate::Progress { step, total_steps } = update {
                    progress.push((step, total_steps));
                }
            },
        )
        .expect("reference edit succeeds through the native worker");
    let encoded = std::fs::read(output).unwrap();
    assert!(encoded.starts_with(b"P7\nWIDTH 512\nHEIGHT 512\nDEPTH 4\n"));
    assert!(!progress.is_empty());
    println!("Qwen reference worker artifacts: {}", artifacts.display());
}

#[test]
#[cfg(target_os = "macos")]
#[ignore = "requires a native bridge and verified Qwen-Image 2.1 components"]
fn generates_qwen_image_21_through_extended_component_worker() {
    use dmstudio_worker::protocol::{ComponentSlot, ModelComponent, Sampler, Scheduler};

    let root =
        PathBuf::from(std::env::var_os("DMS_QWEN21_REFERENCE").expect("set DMS_QWEN21_REFERENCE"));
    let bridge = PathBuf::from(std::env::var_os("DMS_SD_BRIDGE").expect("set DMS_SD_BRIDGE"));
    let run_id = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let artifacts = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join(format!("../../tmp/dms085-qwen21-worker-{run_id}"));
    std::fs::create_dir(&artifacts).expect("create fresh native output directory");
    let output = artifacts.join("output.pam");
    let components = [
        (ComponentSlot::DiffusionModel, "qwen21-q4.gguf"),
        (ComponentSlot::Llm, "qwen3vl-8b-q4.gguf"),
        (ComponentSlot::Vae, "qwen21-vae.safetensors"),
    ]
    .into_iter()
    .map(|(slot, name)| ModelComponent {
        slot,
        path: root.join(name).to_string_lossy().into_owned(),
    })
    .collect();
    let supervisor = WorkerSupervisor::new(WorkerConfig {
        executable: PathBuf::from(env!("CARGO_BIN_EXE_dmstudio-inference-worker")),
        arguments: Vec::new(),
        environment: Vec::new(),
        bridge_library: Some(bridge),
        backend: Backend::for_current_platform().unwrap(),
        startup_timeout: Duration::from_secs(10),
        request_timeout: Duration::from_secs(30 * 60),
        idle_ttl: Duration::from_secs(10 * 60),
    });
    let mut progress = Vec::new();
    supervisor
        .generate(
            &GenerationRequest {
                job_id: "qwen-image-21-native-smoke".into(),
                model_path: String::new(),
                output_path: output.to_string_lossy().into_owned(),
                prompt: "This is an RGBA image with transparency. A red paper kite flying over a blue lake. The image has an alpha channel and the background is transparent.".into(),
                width: 512,
                height: 512,
                steps: 20,
                seed: 42,
                sampling: SamplingOptions {
                    cfg_scale: Some(6.0),
                    sampler: Some(Sampler::Euler),
                    scheduler: Some(Scheduler::Flux),
                    ..SamplingOptions::default()
                },
                preview_path: None,
                hardware_key: None,
                fit_query: dmstudio_resolver::FitQuery {
                    recipe_id: "qwen-image-2-1".into(),
                    quantization: None,
                    width: 512,
                    height: 512,
                    workload: None,
                },
                offload_retry_profile: None,
                components,
            },
            &AtomicBool::new(false),
            |step, total| progress.push((step, total)),
        )
        .expect("native Qwen-Image 2.1 generation through worker succeeds");
    let encoded = std::fs::read(output).unwrap();
    let rgba = encoded
        .strip_prefix(
            b"P7\nWIDTH 512\nHEIGHT 512\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n",
        )
        .expect("decode worker RGBA PAM header");
    assert_eq!(rgba.len(), 512 * 512 * 4);
    assert!(!progress.is_empty());
    assert!(progress
        .iter()
        .all(|(step, total)| *step <= 20 && *total == 20));
    let resident = supervisor.resident_models();
    assert_eq!(resident.models.len(), 1);
    assert!(resident.models[0]
        .components
        .iter()
        .any(|component| component.slot == ComponentSlot::Llm));
}

#[test]
#[cfg(target_os = "macos")]
#[ignore = "requires a native bridge and verified original Qwen-Image components"]
fn generates_original_qwen_image_through_extended_component_worker() {
    use dmstudio_worker::protocol::{ComponentSlot, ModelComponent, Sampler};

    let root =
        PathBuf::from(std::env::var_os("DMS_QWEN_REFERENCE").expect("set DMS_QWEN_REFERENCE"));
    let bridge = PathBuf::from(std::env::var_os("DMS_SD_BRIDGE").expect("set DMS_SD_BRIDGE"));
    let run_id = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let artifacts = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join(format!("../../tmp/dms085-qwen-worker-{run_id}"));
    std::fs::create_dir(&artifacts).expect("create fresh native output directory");
    let output = artifacts.join("output.ppm");
    let components = [
        (ComponentSlot::DiffusionModel, "qwen-image-q4.gguf"),
        (ComponentSlot::Llm, "qwen25vl-7b-q4.gguf"),
        (ComponentSlot::Vae, "qwen-image-vae.safetensors"),
    ]
    .into_iter()
    .map(|(slot, name)| ModelComponent {
        slot,
        path: root.join(name).to_string_lossy().into_owned(),
    })
    .collect();
    let supervisor = WorkerSupervisor::new(WorkerConfig {
        executable: PathBuf::from(env!("CARGO_BIN_EXE_dmstudio-inference-worker")),
        arguments: Vec::new(),
        environment: Vec::new(),
        bridge_library: Some(bridge),
        backend: Backend::for_current_platform().unwrap(),
        startup_timeout: Duration::from_secs(10),
        request_timeout: Duration::from_secs(30 * 60),
        idle_ttl: Duration::from_secs(10 * 60),
    });
    let mut progress = Vec::new();
    supervisor
        .generate(
            &GenerationRequest {
                job_id: "qwen-image-native-smoke".into(),
                model_path: String::new(),
                output_path: output.to_string_lossy().into_owned(),
                prompt: "A red paper kite flying over a blue lake, detailed photograph".into(),
                width: 512,
                height: 512,
                steps: 20,
                seed: 42,
                sampling: SamplingOptions {
                    cfg_scale: Some(2.5),
                    sampler: Some(Sampler::Euler),
                    flow_shift: Some(3.0),
                    ..SamplingOptions::default()
                },
                preview_path: None,
                hardware_key: None,
                fit_query: dmstudio_resolver::FitQuery {
                    recipe_id: "qwen-image".into(),
                    quantization: None,
                    width: 512,
                    height: 512,
                    workload: None,
                },
                offload_retry_profile: None,
                components,
            },
            &AtomicBool::new(false),
            |step, total| progress.push((step, total)),
        )
        .expect("native original Qwen-Image generation through worker succeeds");
    assert!(valid_reference_image(&std::fs::read(output).unwrap()));
    assert!(!progress.is_empty());
    assert!(progress
        .iter()
        .all(|(step, total)| *step <= 20 && *total == 20));
    let resident = supervisor.resident_models();
    assert_eq!(resident.models.len(), 1);
    assert!(resident.models[0]
        .components
        .iter()
        .any(|component| component.slot == ComponentSlot::Llm));
}

#[test]
#[cfg(target_os = "macos")]
#[ignore = "requires a native bridge and verified Krea 2 Turbo components"]
fn generates_krea_2_turbo_through_extended_component_worker() {
    krea_2_smoke("krea-turbo-q4.gguf", 20, SamplingOptions::default());
}

#[test]
#[cfg(target_os = "macos")]
#[ignore = "requires a native bridge and verified Krea 2 Turbo components"]
fn generates_krea_2_turbo_at_eight_steps_without_cfg() {
    use dmstudio_worker::protocol::{Sampler, Scheduler};
    krea_2_smoke(
        "krea-turbo-q4.gguf",
        8,
        SamplingOptions {
            cfg_scale: Some(1.0),
            sampler: Some(Sampler::Euler),
            scheduler: Some(Scheduler::Discrete),
            flow_shift: Some(1.15),
            ..SamplingOptions::default()
        },
    );
}

#[test]
#[cfg(target_os = "macos")]
#[ignore = "requires a native bridge and verified Krea 2 Raw components"]
fn generates_krea_2_raw_at_reference_step_and_guidance_settings() {
    use dmstudio_worker::protocol::{Sampler, Scheduler};
    krea_2_smoke(
        "krea-raw-q4.gguf",
        52,
        SamplingOptions {
            cfg_scale: Some(3.5),
            sampler: Some(Sampler::Euler),
            scheduler: Some(Scheduler::Discrete),
            flow_shift: Some(1.15),
            ..SamplingOptions::default()
        },
    );
}

#[cfg(target_os = "macos")]
fn krea_2_smoke(diffusion_file: &str, steps: u32, sampling: SamplingOptions) {
    use dmstudio_worker::protocol::{ComponentSlot, ModelComponent};

    let recipe_id = if diffusion_file == "krea-raw-q4.gguf" {
        "krea-2-raw"
    } else {
        "krea-2-turbo"
    };
    let root =
        PathBuf::from(std::env::var_os("DMS_KREA_REFERENCE").expect("set DMS_KREA_REFERENCE"));
    let bridge = PathBuf::from(std::env::var_os("DMS_SD_BRIDGE").expect("set DMS_SD_BRIDGE"));
    let run_id = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let artifacts = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join(format!("../../tmp/dms085-krea-worker-{run_id}"));
    std::fs::create_dir(&artifacts).expect("create fresh native output directory");
    let output = artifacts.join("output.ppm");
    let components = [
        (ComponentSlot::DiffusionModel, diffusion_file),
        (ComponentSlot::Llm, "qwen3vl-4b-q4.gguf"),
        (ComponentSlot::Vae, "wan21-vae.safetensors"),
    ]
    .into_iter()
    .map(|(slot, name)| ModelComponent {
        slot,
        path: root.join(name).to_string_lossy().into_owned(),
    })
    .collect();
    let supervisor = WorkerSupervisor::new(WorkerConfig {
        executable: PathBuf::from(env!("CARGO_BIN_EXE_dmstudio-inference-worker")),
        arguments: Vec::new(),
        environment: Vec::new(),
        bridge_library: Some(bridge),
        backend: Backend::for_current_platform().unwrap(),
        startup_timeout: Duration::from_secs(10),
        request_timeout: Duration::from_secs(30 * 60),
        idle_ttl: Duration::from_secs(10 * 60),
    });
    let mut progress = Vec::new();
    supervisor
        .generate(
            &GenerationRequest {
                job_id: format!("{recipe_id}-native-smoke"),
                model_path: String::new(),
                output_path: output.to_string_lossy().into_owned(),
                prompt: "A lovely cat holding a sign that says Krea 2".into(),
                width: 512,
                height: 512,
                steps,
                seed: 42,
                sampling,
                preview_path: None,
                hardware_key: None,
                fit_query: dmstudio_resolver::FitQuery {
                    recipe_id: recipe_id.into(),
                    quantization: None,
                    width: 512,
                    height: 512,
                    workload: None,
                },
                offload_retry_profile: None,
                components,
            },
            &AtomicBool::new(false),
            |step, total| progress.push((step, total)),
        )
        .expect("native Krea 2 generation through worker succeeds");
    assert!(valid_reference_image(&std::fs::read(output).unwrap()));
    assert!(!progress.is_empty());
    assert!(progress
        .iter()
        .all(|(step, total)| *step <= steps && *total == steps));
    let resident = supervisor.resident_models();
    assert_eq!(resident.models.len(), 1);
    assert!(resident.models[0]
        .components
        .iter()
        .any(|component| component.slot == ComponentSlot::Llm));
}

#[test]
#[ignore = "requires a locally built native bridge and licensed SD 1.5 model"]
fn generates_an_image_through_the_supervisor_and_native_worker() {
    let bridge = PathBuf::from(std::env::var_os("DMS_SD_BRIDGE").expect("set DMS_SD_BRIDGE"));
    let model = PathBuf::from(std::env::var_os("DMS_SD_MODEL").expect("set DMS_SD_MODEL"));
    let artifacts = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tmp/dms024-native-smoke");
    std::fs::create_dir_all(&artifacts).expect("create repository-local test artifacts");
    let output = artifacts.join(format!("image-{}.ppm", std::process::id()));
    let workload = dmstudio_resolver::WorkloadIdentity {
        model_sha256: dmstudio_worker::supervisor::file_sha256(&model).unwrap(),
        bridge_sha256: dmstudio_worker::supervisor::file_sha256(&bridge).unwrap(),
        execution_policy: dmstudio_worker::supervisor::EXECUTION_POLICY.to_owned(),
        backend: Backend::for_current_platform().unwrap().as_str().to_owned(),
        steps: 20,
        prompt: "a red paper kite in a blue sky".to_owned(),
    };
    let supervisor = WorkerSupervisor::new(WorkerConfig {
        executable: PathBuf::from(env!("CARGO_BIN_EXE_dmstudio-inference-worker")),
        arguments: Vec::new(),
        environment: Vec::new(),
        bridge_library: Some(bridge),
        backend: Backend::for_current_platform().expect("supported native backend"),
        startup_timeout: Duration::from_secs(10),
        request_timeout: Duration::from_secs(30 * 60),
        idle_ttl: Duration::from_secs(10 * 60),
    });
    let progress = std::sync::Mutex::new(Vec::new());
    supervisor
        .generate(
            &GenerationRequest {
                job_id: format!("native-smoke-{}", std::process::id()),
                model_path: model.to_string_lossy().into_owned(),
                output_path: output.to_string_lossy().into_owned(),
                prompt: "a red paper kite in a blue sky".to_owned(),
                width: 512,
                height: 512,
                steps: 20,
                seed: 42,
                sampling: SamplingOptions::default(),
                preview_path: None,
                hardware_key: None,
                fit_query: dmstudio_resolver::FitQuery {
                    recipe_id: "stable-diffusion-1-5".to_owned(),
                    quantization: None,
                    width: 512,
                    height: 512,
                    workload: Some(workload),
                },
                offload_retry_profile: None,
                components: Vec::new(),
            },
            &AtomicBool::new(false),
            |step, total| progress.lock().unwrap().push((step, total)),
        )
        .expect("native worker generation succeeds");
    let image = std::fs::read(output).unwrap();
    assert!(image.starts_with(b"P6\n512 512\n255\n"));
    let payload_start = image
        .windows(5)
        .position(|window| window == b"\n255\n")
        .map(|index| index + 5)
        .expect("generated PPM has a complete header");
    let pixels = &image[payload_start..];
    assert_eq!(pixels.len(), 512 * 512 * 3);
    assert!(pixels.chunks_exact(3).any(|pixel| pixel != &pixels[..3]));
    assert!(
        !progress.lock().unwrap().is_empty(),
        "native worker streams generation progress"
    );
}

#[test]
#[ignore = "requires a locally built native bridge and licensed SD 1.5 model"]
fn a_model_that_fails_to_load_is_reported_and_does_not_affect_the_next_model() {
    use dmstudio_worker::supervisor::WorkerError;
    use std::io::Read;

    let bridge = PathBuf::from(std::env::var_os("DMS_SD_BRIDGE").expect("set DMS_SD_BRIDGE"));
    let model = PathBuf::from(std::env::var_os("DMS_SD_MODEL").expect("set DMS_SD_MODEL"));
    let artifacts = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tmp/dms043-native-load");
    std::fs::create_dir_all(&artifacts).expect("create repository-local test artifacts");
    // A recognizable SD 1.5 header with its weights cut off.
    let damaged = artifacts.join("damaged-sd15.safetensors");
    let mut prefix = Vec::new();
    std::fs::File::open(&model)
        .unwrap()
        .take(8 * 1024 * 1024)
        .read_to_end(&mut prefix)
        .unwrap();
    std::fs::write(&damaged, prefix).unwrap();
    let supervisor = WorkerSupervisor::new(WorkerConfig {
        executable: PathBuf::from(env!("CARGO_BIN_EXE_dmstudio-inference-worker")),
        arguments: Vec::new(),
        environment: Vec::new(),
        bridge_library: Some(bridge),
        backend: Backend::for_current_platform().expect("supported native backend"),
        startup_timeout: Duration::from_secs(10),
        request_timeout: Duration::from_secs(30 * 60),
        idle_ttl: Duration::from_secs(10 * 60),
    });
    let request = |job: &str, path: &PathBuf| GenerationRequest {
        job_id: format!("{job}-{}", std::process::id()),
        model_path: path.to_string_lossy().into_owned(),
        output_path: artifacts
            .join(format!("{job}.ppm"))
            .to_string_lossy()
            .into_owned(),
        prompt: "a red paper kite in a blue sky".to_owned(),
        width: 256,
        height: 256,
        steps: 4,
        seed: 42,
        sampling: SamplingOptions::default(),
        preview_path: None,
        hardware_key: None,
        fit_query: dmstudio_resolver::FitQuery {
            recipe_id: "stable-diffusion-1-5".to_owned(),
            quantization: None,
            width: 256,
            height: 256,
            workload: None,
        },
        offload_retry_profile: None,
        components: Vec::new(),
    };
    let error = supervisor
        .generate(
            &request("damaged", &damaged),
            &AtomicBool::new(false),
            |_, _| {},
        )
        .expect_err("a truncated checkpoint cannot load");
    assert!(
        matches!(&error, WorkerError::JobFailed { code, .. } if code == "model_load_failed"),
        "unexpected error: {error}"
    );
    supervisor
        .generate(
            &request("healthy", &model),
            &AtomicBool::new(false),
            |_, _| {},
        )
        .expect("the same worker generates with a healthy model afterwards");
    let image = std::fs::read(artifacts.join("healthy.ppm")).unwrap();
    assert!(image.starts_with(b"P6\n256 256\n255\n"));
}

#[test]
#[ignore = "requires a locally built native bridge and licensed SD 1.5 model"]
#[cfg(target_os = "macos")]
fn records_native_memory_profiles_for_standard_and_cpu_offload_runs() {
    let bridge = PathBuf::from(std::env::var_os("DMS_SD_BRIDGE").expect("set DMS_SD_BRIDGE"));
    let model = PathBuf::from(std::env::var_os("DMS_SD_MODEL").expect("set DMS_SD_MODEL"));
    let artifacts =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tmp/dms010-memory-profile");
    std::fs::create_dir_all(&artifacts).expect("create repository-local test artifacts");
    let backend = Backend::for_current_platform().expect("supported native backend");
    let mut system = sysinfo::System::new();
    system.refresh_memory();
    println!(
        "DMS010 hardware={} backend={} total_system_bytes={}",
        std::env::consts::OS,
        backend.as_str(),
        system.total_memory()
    );

    for (mode, offload_to_cpu) in [("standard", false), ("cpu-offload", true)] {
        let stderr_path = artifacts.join(format!("{mode}-worker-stderr.log"));
        let mut child = Command::new(env!("CARGO_BIN_EXE_dmstudio-inference-worker"))
            .args(["--backend", backend.as_str()])
            .env("DMS_SD_BRIDGE", &bridge)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(std::fs::File::create(&stderr_path).expect("create worker stderr log"))
            .spawn()
            .expect("start the native worker");
        let mut input = BufWriter::new(child.stdin.take().expect("capture worker stdin"));
        let mut output = BufReader::new(child.stdout.take().expect("capture worker stdout"));
        let ready: dmstudio_worker::protocol::WorkerEvent =
            read_frame(&mut output).expect("read worker readiness");
        assert!(matches!(ready.event, WorkerEventKind::Ready { .. }));
        let mut samples = Vec::new();

        for sample in 0..5 {
            let output_path = artifacts.join(format!("{mode}-{}-{sample}.ppm", std::process::id()));
            let (total_bytes, available_before_bytes, minimum_available_bytes) =
                sample_system_memory(|| {
                    let request_id = sample + 1;
                    write_frame(
                        &mut input,
                        &WorkerRequest {
                            protocol_version: PROTOCOL_VERSION.to_owned(),
                            request_id,
                            command: WorkerCommand::Generate {
                                job_id: format!("dms010-{mode}-{sample}"),
                                model_path: model.to_string_lossy().into_owned(),
                                output_path: output_path.to_string_lossy().into_owned(),
                                prompt: "a red paper kite in a blue sky".to_owned(),
                                width: 512,
                                height: 512,
                                steps: 20,
                                seed: 42 + i64::try_from(sample).expect("sample index fits in i64"),
                                offload_to_cpu,
                                sampling: SamplingOptions::default(),
                                preview_path: None,
                                components: Vec::new(),
                            },
                        },
                    )
                    .expect("send measured generation request");
                    loop {
                        let event: dmstudio_worker::protocol::WorkerEvent =
                            read_frame(&mut output).expect("read generation event");
                        assert_eq!(event.request_id, request_id);
                        match event.event {
                            WorkerEventKind::Progress { .. } => {}
                            WorkerEventKind::Completed { .. } => break,
                            WorkerEventKind::Failed { code, message, .. } => {
                                panic!("native {mode} run failed ({code}): {message}")
                            }
                            _ => panic!("worker sent an unexpected event during generation"),
                        }
                    }
                });
            let image = std::fs::read(&output_path).expect("read generated image");
            assert!(image.starts_with(b"P6\n512 512\n255\n"));
            let peak_incremental_system_bytes =
                available_before_bytes.saturating_sub(minimum_available_bytes);
            samples.push(peak_incremental_system_bytes);
            println!(
                "DMS010 sample mode={mode} index={} total_system_bytes={total_bytes} available_before_bytes={available_before_bytes} minimum_available_bytes={minimum_available_bytes} peak_incremental_system_bytes={peak_incremental_system_bytes}",
                sample + 1
            );
        }

        write_frame(
            &mut input,
            &WorkerRequest {
                protocol_version: PROTOCOL_VERSION.to_owned(),
                request_id: 6,
                command: WorkerCommand::Shutdown,
            },
        )
        .expect("send worker shutdown");
        let stopped: dmstudio_worker::protocol::WorkerEvent =
            read_frame(&mut output).expect("read worker shutdown event");
        assert!(matches!(stopped.event, WorkerEventKind::Stopped));
        assert!(child.wait().expect("wait for worker exit").success());
        let stderr = std::fs::read_to_string(&stderr_path).expect("read worker stderr log");
        let footprint_samples: Vec<_> = stderr
            .lines()
            .filter_map(parse_process_footprint_sample)
            .collect();
        assert_eq!(
            footprint_samples.len(),
            5,
            "worker should report a native footprint sample after each generation; see {}",
            stderr_path.display()
        );
        assert!(
            footprint_samples
                .iter()
                .all(|(current, peak)| *current > 0 && *peak > 0),
            "worker physical-footprint samples should be nonzero"
        );
        assert!(
            footprint_samples
                .iter()
                .all(|(current, peak)| current <= peak),
            "current worker physical footprint must not exceed its lifetime maximum"
        );
        assert!(
            footprint_samples
                .windows(2)
                .all(|pair| pair[0].1 <= pair[1].1),
            "worker lifetime maximum must not decrease between samples"
        );
        let maximum_worker_lifetime_peak_bytes = footprint_samples
            .iter()
            .map(|(_, lifetime_peak)| *lifetime_peak)
            .max()
            .expect("five worker footprint samples were recorded");
        println!(
            "DMS010 summary mode={mode} trials={} maximum_observed_incremental_system_bytes={} worker_lifetime_max_phys_footprint_bytes={maximum_worker_lifetime_peak_bytes}",
            samples.len(),
            samples.iter().copied().max().unwrap_or_default()
        );
    }
}

fn parse_process_footprint_sample(line: &str) -> Option<(u64, u64)> {
    let fields = line.strip_prefix("DMS010_PROCESS_MEMORY ")?;
    let mut current = None;
    let mut lifetime_peak = None;
    for field in fields.split_whitespace() {
        let (key, value) = field.split_once('=')?;
        match key {
            "current_phys_footprint_bytes" => current = value.parse().ok(),
            "lifetime_max_phys_footprint_bytes" => lifetime_peak = value.parse().ok(),
            _ => {}
        }
    }
    Some((current?, lifetime_peak?))
}

#[test]
fn parses_native_process_footprint_samples() {
    assert_eq!(
        parse_process_footprint_sample(
            "DMS010_PROCESS_MEMORY current_phys_footprint_bytes=123 lifetime_max_phys_footprint_bytes=456"
        ),
        Some((123, 456))
    );
    assert_eq!(
        parse_process_footprint_sample("DMS010_PROCESS_MEMORY unavailable error_code=1"),
        None
    );
}

#[cfg(target_os = "macos")]
fn sample_system_memory(operation: impl FnOnce()) -> (u64, u64, u64) {
    let sampling = Arc::new(AtomicBool::new(true));
    let minimum_available = Arc::new(AtomicU64::new(u64::MAX));
    let (ready_sender, ready_receiver) = mpsc::sync_channel(1);
    let sampling_thread = {
        let sampling = Arc::clone(&sampling);
        let minimum_available = Arc::clone(&minimum_available);
        thread::spawn(move || {
            let mut system = sysinfo::System::new();
            system.refresh_memory();
            let total = system.total_memory();
            let available = system.available_memory();
            minimum_available.store(available, Ordering::Relaxed);
            ready_sender
                .send((total, available))
                .expect("send initial memory sample");
            while sampling.load(Ordering::Relaxed) {
                system.refresh_memory();
                minimum_available.fetch_min(system.available_memory(), Ordering::Relaxed);
                thread::sleep(Duration::from_millis(20));
            }
            system.refresh_memory();
            minimum_available.fetch_min(system.available_memory(), Ordering::Relaxed);
        })
    };
    let (total, available_before) = ready_receiver
        .recv()
        .expect("receive initial memory sample");
    operation();
    sampling.store(false, Ordering::Relaxed);
    sampling_thread.join().expect("join memory sampler");
    (
        total,
        available_before,
        minimum_available.load(Ordering::Relaxed),
    )
}
