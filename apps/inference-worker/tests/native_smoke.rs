use dmstudio_worker::backend::Backend;
#[cfg(target_os = "macos")]
use dmstudio_worker::protocol::{
    read_frame, write_frame, WorkerCommand, WorkerEventKind, WorkerRequest, PROTOCOL_VERSION,
};
use dmstudio_worker::supervisor::{GenerationRequest, WorkerConfig, WorkerSupervisor};
#[cfg(target_os = "macos")]
use std::io::{BufReader, BufWriter};
use std::path::PathBuf;
#[cfg(target_os = "macos")]
use std::process::{Command, Stdio};
use std::sync::atomic::AtomicBool;
#[cfg(target_os = "macos")]
use std::sync::atomic::{AtomicU64, Ordering};
#[cfg(target_os = "macos")]
use std::sync::{mpsc, Arc};
#[cfg(target_os = "macos")]
use std::thread;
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
                hardware_key: None,
                fit_query: dmstudio_resolver::FitQuery {
                    recipe_id: "stable-diffusion-1-5".to_owned(),
                    quantization: None,
                    width: 512,
                    height: 512,
                },
                offload_retry_profile: None,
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
