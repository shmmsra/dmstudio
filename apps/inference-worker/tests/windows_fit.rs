#![cfg(target_os = "windows")]

#[path = "support/windows_memory.rs"]
mod windows_memory;

use dmstudio_worker::protocol::{
    read_frame, write_frame, WorkerCommand, WorkerEvent, WorkerEventKind, WorkerRequest,
    PROTOCOL_VERSION,
};
use dmstudio_worker::supervisor::{file_sha256, EXECUTION_POLICY};
use std::io::{BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use windows_memory::MemorySampler;

struct NativeWorker {
    child: Child,
    input: BufWriter<ChildStdin>,
    events: mpsc::Receiver<Result<WorkerEvent, String>>,
}

impl Drop for NativeWorker {
    fn drop(&mut self) {
        match self.child.try_wait() {
            Ok(Some(_)) => {}
            Ok(None) | Err(_) => {
                if let Err(error) = self.child.kill() {
                    eprintln!("CUDA measurement worker cleanup failed: {error}");
                }
            }
        }
        if let Err(error) = self.child.wait() {
            eprintln!("CUDA measurement worker reap failed: {error}");
        }
    }
}

impl NativeWorker {
    fn start(bridge: &Path, log: &Path) -> Result<Self, String> {
        let mut child = Command::new(env!("CARGO_BIN_EXE_dmstudio-inference-worker"))
            .args(["--backend", "cuda"])
            .env("DMS_SD_BRIDGE", bridge)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(std::fs::File::create(log).map_err(|error| error.to_string())?)
            .spawn()
            .map_err(|error| error.to_string())?;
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
            || !matches!(ready.event, WorkerEventKind::Ready { backend } if backend == "cuda")
        {
            return Err("invalid CUDA measurement worker handshake".to_owned());
        }
        Ok(worker)
    }

    fn receive(&self, deadline: Instant) -> Result<WorkerEvent, String> {
        self.events
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .map_err(|error| format!("worker timeout or closed stream: {error}"))?
    }

    fn generate(
        &mut self,
        model: &Path,
        output: &Path,
        seed: i64,
        offload: bool,
    ) -> Result<(), String> {
        let job_id = format!("cuda-{seed}");
        write_frame(
            &mut self.input,
            &WorkerRequest {
                protocol_version: PROTOCOL_VERSION.to_owned(),
                request_id: seed as u64,
                command: WorkerCommand::Generate {
                    job_id: job_id.clone(),
                    model_path: model.to_string_lossy().into_owned(),
                    output_path: output.to_string_lossy().into_owned(),
                    prompt: "a red paper kite in a blue sky".to_owned(),
                    width: 512,
                    height: 512,
                    steps: 20,
                    seed,
                    offload_to_cpu: offload,
                },
            },
        )
        .map_err(|error| error.to_string())?;
        let deadline = Instant::now() + Duration::from_secs(30 * 60);
        let mut progress = false;
        loop {
            let event = self.receive(deadline)?;
            if event.request_id != seed as u64 || event.protocol_version != PROTOCOL_VERSION {
                return Err("generation response identity/version mismatch".to_owned());
            }
            match event.event {
                WorkerEventKind::Progress { job_id: actual, .. } if actual == job_id => {
                    progress = true;
                }
                WorkerEventKind::Completed {
                    job_id: actual,
                    output_path,
                } if actual == job_id && output_path == output.to_string_lossy() => {
                    let image = std::fs::read(output).map_err(|error| error.to_string())?;
                    return if progress && valid_image(&image) {
                        Ok(())
                    } else {
                        Err("missing progress or invalid/nonuniform image".to_owned())
                    };
                }
                WorkerEventKind::Failed {
                    job_id: actual,
                    code,
                    message,
                } if actual == job_id => {
                    return Err(format!("{code}: {message}"));
                }
                _ => return Err("unexpected native worker event".to_owned()),
            }
        }
    }
}

fn valid_image(image: &[u8]) -> bool {
    image
        .strip_prefix(b"P6\n512 512\n255\n")
        .is_some_and(|pixels| {
            pixels.len() == 512 * 512 * 3
                && pixels.chunks_exact(3).any(|pixel| pixel != &pixels[..3])
        })
}

fn command(program: &str, args: &[&str]) -> Result<String, String> {
    let output = Command::new(program)
        .args(args)
        .output()
        .map_err(|error| error.to_string())?;
    if !output.status.success() {
        return Err(format!(
            "{program}: {}",
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    String::from_utf8(output.stdout).map_err(|error| error.to_string())
}

fn record(file: &mut std::fs::File, value: serde_json::Value) {
    writeln!(file, "{value}").expect("write measurement ledger");
    file.sync_all().expect("flush measurement ledger");
}

#[test]
#[ignore = "native Windows CUDA standard/offload study; 36 generations and PID-attributed WDDM sampling"]
fn records_windows_cuda_calibration_and_verification() {
    let bridge = PathBuf::from(std::env::var_os("DMS_SD_BRIDGE").expect("set DMS_SD_BRIDGE"))
        .canonicalize()
        .unwrap();
    let model = PathBuf::from(std::env::var_os("DMS_SD_MODEL").expect("set DMS_SD_MODEL"))
        .canonicalize()
        .unwrap();
    let model_hash = file_sha256(&model).unwrap();
    let bridge_hash = file_sha256(&bridge).unwrap();
    let run = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let artifacts = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../../tmp/dms010-windows-study/{run}-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&artifacts).unwrap();
    let mut system = sysinfo::System::new();
    system.refresh_memory();
    let gpu = command(
        "nvidia-smi",
        &[
            "--query-gpu=name,uuid,memory.total,memory.free,driver_version,driver_model.current",
            "--format=csv",
        ],
    )
    .unwrap();
    let provenance = serde_json::json!({
        "sourceCommit": command("git", &["rev-parse", "HEAD"]).unwrap().trim(),
        "os": sysinfo::System::long_os_version(),
        "gpu": gpu, "systemTotalBytes": system.total_memory(),
        "modelSha256": model_hash, "bridgeSha256": bridge_hash,
        "workerSha256": file_sha256(Path::new(env!("CARGO_BIN_EXE_dmstudio-inference-worker"))).unwrap(),
        "backend": "cuda", "executionPolicy": EXECUTION_POLICY,
        "recipeId": "stable-diffusion-1-5", "quantization": null,
        "width": 512, "height": 512, "steps": 20, "batch": 1,
        "prompt": "a red paper kite in a blue sky",
        "fitClass": "unknown", "samplingIntervalTargetMs": 20,
        "measurement": "PID-attributed WDDM dedicated/shared/total committed sampled maxima; Windows worker lifetime peak working set and private commit. Not CUDA allocation peaks or per-resident-job RAM peaks."
    });
    std::fs::write(
        artifacts.join("provenance.json"),
        serde_json::to_string_pretty(&provenance).unwrap(),
    )
    .unwrap();
    std::fs::write(
        artifacts.join("source.patch"),
        command("git", &["diff", "HEAD"]).unwrap(),
    )
    .unwrap();
    // New untracked harness files are not included in git diff.
    std::fs::write(
        artifacts.join("windows_fit.rs"),
        include_str!("windows_fit.rs"),
    )
    .unwrap();
    std::fs::write(
        artifacts.join("windows_memory.rs"),
        include_str!("support/windows_memory.rs"),
    )
    .unwrap();
    let mut ledger = std::fs::File::create(artifacts.join("jobs.jsonl")).unwrap();
    let mut failures = Vec::new();
    let mut attempts = 0;
    let mut completed = 0;
    println!("DMS010 windows_evidence={}", artifacts.display());
    for (series_index, series) in ["calibration", "verification"].into_iter().enumerate() {
        for (mode, offload) in [("standard", false), ("cpu-offload", true)] {
            for worker_index in 0..3 {
                let prefix = format!("{series}-{mode}-{worker_index}");
                let mut worker = match NativeWorker::start(
                    &bridge,
                    &artifacts.join(format!("{prefix}.stderr.log")),
                ) {
                    Ok(worker) => worker,
                    Err(error) => {
                        record(
                            &mut ledger,
                            serde_json::json!({"event": "startup_failed", "worker": prefix, "error": error}),
                        );
                        failures.push(format!("{prefix}: {error}"));
                        continue;
                    }
                };
                for job_index in 0..3 {
                    let job = format!("{prefix}-{job_index}");
                    let phase = if job_index == 0 { "cold" } else { "resident" };
                    let seed = 2000 + (series_index * 100 + worker_index * 3 + job_index) as i64;
                    system.refresh_memory();
                    record(
                        &mut ledger,
                        serde_json::json!({
                            "event": "attempted", "jobId": job, "series": series, "mode": mode,
                            "phase": phase, "seed": seed, "fitClass": "unknown", "pid": worker.child.id(),
                            "availableSystemBeforeBytes": system.available_memory()
                        }),
                    );
                    attempts += 1;
                    let started = Instant::now();
                    let measurement = MemorySampler::start(
                        worker.child.id(),
                        artifacts.join(format!("{job}.memory.jsonl")),
                    );
                    let (result, memory) = match measurement {
                        Ok(sampler) => {
                            let result = worker.generate(
                                &model,
                                &artifacts.join(format!("{job}.ppm")),
                                seed,
                                offload,
                            );
                            (
                                result,
                                sampler.finish().and_then(|memory| {
                                    memory.validate()?;
                                    Ok(memory)
                                }),
                            )
                        }
                        Err(error) => (
                            Err("measurement setup failed before generation".to_owned()),
                            Err(error),
                        ),
                    };
                    let outcome = match (&result, &memory) {
                        (Err(error), _) if error.starts_with("out_of_memory:") => "out_of_memory",
                        (Err(_), _) => "failed",
                        (Ok(()), Err(_)) => "invalid_measurement",
                        (Ok(()), Ok(_)) => "completed",
                    };
                    record(
                        &mut ledger,
                        serde_json::json!({
                            "event": outcome, "jobId": job, "series": series, "mode": mode,
                            "phase": phase, "seed": seed, "fitClass": "unknown",
                            "elapsedMs": started.elapsed().as_millis(),
                            "memory": memory.as_ref().map(|value| value.json()).ok(),
                            "generationError": result.as_ref().err(),
                            "measurementError": memory.as_ref().err()
                        }),
                    );
                    println!(
                        "DMS010 windows {job} phase={phase} outcome={outcome} memory={memory:?}"
                    );
                    if outcome != "completed" {
                        failures.push(format!(
                            "{job}: generation={result:?}, measurement={memory:?}"
                        ));
                        break;
                    }
                    completed += 1;
                }
            }
        }
    }
    let unchanged =
        file_sha256(&model).unwrap() == model_hash && file_sha256(&bridge).unwrap() == bridge_hash;
    let summary = serde_json::json!({
        "planned": 36, "attempts": attempts, "completed": completed,
        "failures": failures, "inputsUnchanged": unchanged,
        "fitClass": "unknown", "ratedDenominator": 0,
        "passed": attempts == 36 && completed == 36 && failures.is_empty() && unchanged
    });
    std::fs::write(
        artifacts.join("summary.json"),
        serde_json::to_string_pretty(&summary).unwrap(),
    )
    .unwrap();
    println!("DMS010 windows_summary={summary}");
    assert!(unchanged, "model or bridge changed during the study");
    assert!(
        failures.is_empty(),
        "native Windows study failed: {failures:?}"
    );
    assert_eq!(attempts, 36, "do not omit unattempted planned jobs");
    assert_eq!(completed, 36);
}

#[test]
fn validates_complete_nonuniform_windows_study_images() {
    let mut image = b"P6\n512 512\n255\n".to_vec();
    image.resize(image.len() + 512 * 512 * 3, 0);
    assert!(!valid_image(&image));
    *image.last_mut().unwrap() = 1;
    assert!(valid_image(&image));
    image.pop();
    assert!(!valid_image(&image));
}
