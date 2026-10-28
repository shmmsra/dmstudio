use dmstudio_worker::backend::Backend;
use dmstudio_worker::supervisor::{GenerationRequest, WorkerConfig, WorkerSupervisor};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

#[test]
#[ignore = "requires a locally built native bridge and licensed SD 1.5 model"]
fn generates_an_image_through_the_supervisor_and_native_worker() {
    let bridge = PathBuf::from(std::env::var_os("DMS_SD_BRIDGE").expect("set DMS_SD_BRIDGE"));
    let model = PathBuf::from(std::env::var_os("DMS_SD_MODEL").expect("set DMS_SD_MODEL"));
    let artifacts = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tmp/dms024-native-smoke");
    std::fs::create_dir_all(&artifacts).expect("create repository-local test artifacts");
    let output = artifacts.join(format!("image-{}.ppm", std::process::id()));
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
