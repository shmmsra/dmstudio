//! DMS-028 output parity: regenerates every fixed-seed reference case through the
//! native worker and scores it against the committed ComfyUI reference (ADR-022).

use dmstudio_resolver::{parse_parity_manifest, ssim, AllowedCategory, FitQuery, RgbImage};
use dmstudio_worker::backend::Backend;
use dmstudio_worker::protocol::{Sampler, SamplingOptions, Scheduler};
use dmstudio_worker::supervisor::{file_sha256, GenerationRequest, WorkerConfig, WorkerSupervisor};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

fn parse_ppm(bytes: &[u8]) -> Result<RgbImage, String> {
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
            return Err("truncated PPM header".to_owned());
        }
        fields.push(std::str::from_utf8(&bytes[start..position]).map_err(|e| e.to_string())?);
    }
    let number = |field: &str| field.parse::<u32>().map_err(|error| error.to_string());
    let (width, height) = (number(fields[1])?, number(fields[2])?);
    if fields[0] != "P6" || fields[3] != "255" {
        return Err("expected an 8-bit binary PPM".to_owned());
    }
    let pixels = bytes[position + 1..].to_vec();
    if pixels.len() != (width * height * 3) as usize {
        return Err("PPM pixel data does not match its dimensions".to_owned());
    }
    Ok(RgbImage {
        width,
        height,
        pixels,
    })
}

fn read_png(path: &Path) -> RgbImage {
    let decoder = png::Decoder::new(std::io::BufReader::new(
        std::fs::File::open(path).unwrap_or_else(|error| panic!("{}: {error}", path.display())),
    ));
    let mut reader = decoder.read_info().expect("read reference PNG header");
    let mut buffer = vec![0; reader.output_buffer_size().expect("bounded PNG")];
    let info = reader
        .next_frame(&mut buffer)
        .expect("decode reference PNG");
    assert_eq!(
        (info.color_type, info.bit_depth),
        (png::ColorType::Rgb, png::BitDepth::Eight),
        "references are 8-bit RGB PNGs"
    );
    buffer.truncate(info.buffer_size());
    RgbImage {
        width: info.width,
        height: info.height,
        pixels: buffer,
    }
}

#[test]
fn parses_binary_ppm_and_rejects_malformed_headers() {
    let mut ppm = b"P6\n2 1\n255\n".to_vec();
    ppm.extend_from_slice(&[1, 2, 3, 4, 5, 6]);
    assert_eq!(
        parse_ppm(&ppm).unwrap(),
        RgbImage {
            width: 2,
            height: 1,
            pixels: vec![1, 2, 3, 4, 5, 6]
        }
    );
    assert!(parse_ppm(&ppm[..ppm.len() - 1]).is_err());
    assert!(parse_ppm(b"P5\n1 1\n255\n\0").is_err());
    assert!(parse_ppm(b"P6\n1").is_err());
}

fn sampler(category: AllowedCategory) -> Sampler {
    match category {
        AllowedCategory::Euler => Sampler::Euler,
        AllowedCategory::EulerA => Sampler::EulerA,
        AllowedCategory::Heun => Sampler::Heun,
        AllowedCategory::Dpmpp2m => Sampler::Dpmpp2m,
        other => panic!("{other:?} is not a sampler"),
    }
}

fn scheduler(category: AllowedCategory) -> Scheduler {
    match category {
        AllowedCategory::Normal => Scheduler::Discrete,
        AllowedCategory::Karras => Scheduler::Karras,
        AllowedCategory::Exponential => Scheduler::Exponential,
        AllowedCategory::SgmUniform => Scheduler::SgmUniform,
        other => panic!("{other:?} is not a scheduler"),
    }
}

fn repository() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn test_artifacts() -> PathBuf {
    let root = repository().join("tmp");
    let Some(run_id) = std::env::var_os("DMS_TEST_RUN_ID") else {
        return root.join("dms028-parity");
    };
    let run_id = run_id.to_str().filter(|value| {
        !value.is_empty()
            && value
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    });
    let root =
        root.join(run_id.expect("DMS_TEST_RUN_ID must contain only letters, digits, - or _"));
    match std::fs::symlink_metadata(&root) {
        Ok(metadata) => assert!(
            metadata.file_type().is_dir(),
            "test run root must be a directory"
        ),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => panic!("cannot inspect test run root: {error}"),
    }
    let artifacts = root.join("dms028-parity");
    match std::fs::symlink_metadata(&artifacts) {
        Ok(_) => panic!("test artifacts already exist; choose a fresh DMS_TEST_RUN_ID"),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => panic!("cannot inspect test artifacts: {error}"),
    }
    artifacts
}

#[test]
#[ignore = "requires a locally built native bridge, ComfyUI references, and the licensed SD 1.5 model"]
fn generated_images_match_the_fixed_seed_references() {
    let bridge = PathBuf::from(std::env::var_os("DMS_SD_BRIDGE").expect("set DMS_SD_BRIDGE"));
    let model = PathBuf::from(std::env::var_os("DMS_SD_MODEL").expect("set DMS_SD_MODEL"));
    let references = std::env::var_os("DMS_PARITY_REFERENCES")
        .map(PathBuf::from)
        .unwrap_or_else(|| repository().join("recipes/parity/stable-diffusion-1-5"));
    let manifest = parse_parity_manifest(
        &std::fs::read_to_string(references.join("manifest.json")).expect("read parity manifest"),
    )
    .expect("valid parity manifest");
    assert!(
        manifest.reference.is_some(),
        "generate references with scripts/parity/generate_references.py first"
    );
    let threshold = std::env::var("DMS_PARITY_THRESHOLD")
        .ok()
        .map(|value| value.parse::<f64>().expect("numeric DMS_PARITY_THRESHOLD"))
        .or(manifest
            .acceptance
            .as_ref()
            .map(|acceptance| acceptance.threshold));
    let model_sha256 = file_sha256(&model).unwrap();
    assert_eq!(
        model_sha256, manifest.checkpoint_sha256,
        "DMS_SD_MODEL is not the manifest's pinned checkpoint"
    );
    let artifacts = test_artifacts();
    std::fs::create_dir_all(&artifacts).expect("create repository-local test artifacts");
    let backend = Backend::for_current_platform().expect("supported native backend");
    let bridge_sha256 = file_sha256(&bridge).unwrap();
    let supervisor = WorkerSupervisor::new(WorkerConfig {
        executable: PathBuf::from(env!("CARGO_BIN_EXE_dmstudio-inference-worker")),
        arguments: Vec::new(),
        environment: Vec::new(),
        bridge_library: Some(bridge),
        backend,
        startup_timeout: Duration::from_secs(10),
        request_timeout: Duration::from_secs(30 * 60),
        idle_ttl: Duration::from_secs(10 * 60),
    });
    let generate = |case: &dmstudio_resolver::ParityCase, seed: u32, name: &str| {
        let output = artifacts.join(format!("{name}.ppm"));
        supervisor
            .generate(
                &GenerationRequest {
                    job_id: format!("parity-{name}-{}", std::process::id()),
                    model_path: model.to_string_lossy().into_owned(),
                    output_path: output.to_string_lossy().into_owned(),
                    prompt: case.prompt.clone(),
                    width: case.width,
                    height: case.height,
                    steps: case.steps,
                    seed: i64::from(seed),
                    sampling: SamplingOptions {
                        negative_prompt: case.negative_prompt.clone(),
                        cfg_scale: Some(case.cfg_scale as f32),
                        sampler: Some(sampler(case.sampler)),
                        scheduler: Some(scheduler(case.scheduler)),
                        ..SamplingOptions::default()
                    },
                    preview_path: None,
                    hardware_key: None,
                    fit_query: FitQuery {
                        recipe_id: manifest.recipe_id.clone(),
                        quantization: None,
                        width: case.width,
                        height: case.height,
                        workload: None,
                    },
                    offload_retry_profile: None,
                    components: Vec::new(),
                },
                &AtomicBool::new(false),
                |_, _| {},
            )
            .unwrap_or_else(|error| panic!("{name} generation failed: {error}"));
        parse_ppm(&std::fs::read(&output).unwrap()).expect("worker writes a valid PPM")
    };

    let mut scores = BTreeMap::new();
    let mut controls = BTreeMap::new();
    for case in &manifest.cases {
        let reference = read_png(&references.join(case.image.as_ref().unwrap()));
        let started = Instant::now();
        let generated = generate(case, case.seed, &case.id);
        let score = ssim(&reference, &generated).expect("comparable images");
        println!(
            "DMS028 case={} ssim={score:.4} seconds={:.2}",
            case.id,
            started.elapsed().as_secs_f64()
        );
        let started = Instant::now();
        let other_seed = generate(
            case,
            case.seed.wrapping_add(1),
            &format!("{}-control", case.id),
        );
        let control = ssim(&reference, &other_seed).expect("comparable images");
        println!(
            "DMS028 control case={} seed+1 ssim={control:.4} seconds={:.2}",
            case.id,
            started.elapsed().as_secs_f64()
        );
        scores.insert(case.id.clone(), score);
        controls.insert(case.id.clone(), control);
    }
    let runtime = std::process::Command::new("git")
        .arg("-C")
        .arg(repository().join("third_party/stable-diffusion.cpp"))
        .args(["rev-parse", "HEAD"])
        .output()
        .ok()
        .filter(|output| output.status.success())
        .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned());
    let report = serde_json::json!({
        "references": references,
        "threshold": threshold,
        "runtime_version": runtime,
        "backend": backend.as_str(),
        "bridge_sha256": bridge_sha256,
        "scores": scores,
        "wrong_seed_controls": controls,
    });
    std::fs::write(
        artifacts.join("report.json"),
        serde_json::to_string_pretty(&report).unwrap() + "\n",
    )
    .unwrap();
    println!(
        "DMS028 report written to {}",
        artifacts.join("report.json").display()
    );

    let threshold = threshold.expect("no acceptance threshold; calibration report written");
    let discriminating = controls
        .iter()
        .filter(|(_, score)| **score >= threshold)
        .collect::<Vec<_>>();
    assert!(
        discriminating.is_empty(),
        "wrong seeds reached the {threshold} threshold: {discriminating:?}"
    );
    let failures = scores
        .iter()
        .filter(|(_, score)| **score < threshold)
        .collect::<Vec<_>>();
    assert!(failures.is_empty(), "below {threshold}: {failures:?}");
}
