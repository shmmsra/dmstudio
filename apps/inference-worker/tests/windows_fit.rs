#![cfg(target_os = "windows")]

#[path = "support/cuda_memory.rs"]
mod cuda_memory;
#[path = "support/windows_memory.rs"]
mod windows_memory;

use dmstudio_resolver::{
    estimate_fit, parse_measured_profiles, FitProfile, FitQuery, FitStatus, GpuMemory,
    GpuMemoryKind, HardwareSnapshot,
};
use dmstudio_worker::protocol::{
    read_frame, write_frame, SamplingOptions, WorkerCommand, WorkerEvent, WorkerEventKind,
    WorkerRequest, PROTOCOL_VERSION,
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
    fn start(bridge: &Path, log: &Path, tracer: Option<(&Path, &Path)>) -> Result<Self, String> {
        let mut command = Command::new(env!("CARGO_BIN_EXE_dmstudio-inference-worker"));
        command
            .args(["--backend", "cuda"])
            .env("DMS_SD_BRIDGE", bridge)
            .env_remove("CUDA_INJECTION64_PATH")
            .env_remove("DMS_CUDA_MEMORY_TRACE");
        if let Some((library, output)) = tracer {
            let mut paths = vec![library
                .parent()
                .ok_or("tracer has no parent directory")?
                .to_owned()];
            if let Some(path) = std::env::var_os("PATH") {
                paths.extend(std::env::split_paths(&path));
            }
            command
                .env("DMS_SD_BRIDGE", library)
                .env("DMS_CUDA_TRACE_BRIDGE", bridge)
                .env("DMS_CUDA_MEMORY_TRACE", output)
                .env(
                    "PATH",
                    std::env::join_paths(paths).map_err(|error| error.to_string())?,
                );
        }
        let mut child = command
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
            || !matches!(ready.event, WorkerEventKind::Ready { backend, .. } if backend == "cuda")
        {
            return Err("invalid CUDA measurement worker handshake".to_owned());
        }
        Ok(worker)
    }

    fn shutdown(&mut self) -> Result<(), String> {
        write_frame(
            &mut self.input,
            &WorkerRequest {
                protocol_version: PROTOCOL_VERSION.to_owned(),
                request_id: u64::MAX,
                command: WorkerCommand::Shutdown,
            },
        )
        .map_err(|error| error.to_string())?;
        let deadline = Instant::now() + Duration::from_secs(30);
        let stopped = self.receive(deadline)?;
        if stopped.request_id != u64::MAX
            || stopped.protocol_version != PROTOCOL_VERSION
            || !matches!(stopped.event, WorkerEventKind::Stopped)
        {
            return Err("invalid measurement worker shutdown".to_owned());
        }
        loop {
            if let Some(status) = self.child.try_wait().map_err(|error| error.to_string())? {
                return if status.success() {
                    Ok(())
                } else {
                    Err(format!("measurement worker exit: {status}"))
                };
            }
            if Instant::now() >= deadline {
                return Err("measurement worker shutdown timed out".to_owned());
            }
            thread::sleep(Duration::from_millis(10));
        }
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
                    sampling: SamplingOptions::default(),
                    preview_path: None,
                    components: Vec::new(),
                },
            },
        )
        .map_err(|error| error.to_string())?;
        let deadline = Instant::now() + Duration::from_secs(30 * 60);
        let mut progress = false;
        let mut resident = false;
        loop {
            let event = self.receive(deadline)?;
            if event.request_id != seed as u64 || event.protocol_version != PROTOCOL_VERSION {
                return Err("generation response identity/version mismatch".to_owned());
            }
            match event.event {
                WorkerEventKind::Stage { job_id: actual, .. } if actual == job_id => {}
                WorkerEventKind::Progress { job_id: actual, .. } if actual == job_id => {
                    progress = true;
                }
                WorkerEventKind::Resident { models } => {
                    if !models.iter().any(|entry| {
                        entry.model_path == model.to_string_lossy()
                            && entry.offload_to_cpu == offload
                    }) {
                        return Err("worker omitted the generated model from residency".to_owned());
                    }
                    resident = true;
                }
                WorkerEventKind::Completed {
                    job_id: actual,
                    output_path,
                } if actual == job_id && output_path == output.to_string_lossy() => {
                    let image = std::fs::read(output).map_err(|error| error.to_string())?;
                    return if progress && resident && valid_image(&image) {
                        Ok(())
                    } else {
                        Err("missing progress/residency or invalid/nonuniform image".to_owned())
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

fn windows_snapshot(output: &str, total: u64, available: u64) -> Result<HardwareSnapshot, String> {
    let lines: Vec<_> = output
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    if lines.len() != 1 || total == 0 || available > total {
        return Err("ambiguous GPU or invalid system-memory snapshot".to_owned());
    }
    let fields: Vec<_> = lines[0].split(',').map(str::trim).collect();
    if fields.len() != 3 || fields[0].is_empty() {
        return Err("incomplete NVIDIA memory snapshot".to_owned());
    }
    let mib = |field: &str| {
        field
            .parse::<u64>()
            .map_err(|error| error.to_string())?
            .checked_mul(1024 * 1024)
            .ok_or_else(|| "NVIDIA memory overflow".to_owned())
    };
    let gpu_total = mib(fields[1])?;
    let gpu_available = mib(fields[2])?;
    if gpu_total == 0 || gpu_available > gpu_total {
        return Err("invalid NVIDIA memory capacity".to_owned());
    }
    Ok(HardwareSnapshot {
        hardware_key: Some(format!("windows:nvidia:{}", fields[0].to_ascii_lowercase())),
        system_total_bytes: Some(total),
        system_available_bytes: Some(available),
        system_used_bytes: Some(total - available),
        gpu: Some(GpuMemory {
            vendor: Some("NVIDIA".to_owned()),
            model: Some(fields[0].to_owned()),
            kind: GpuMemoryKind::DiscreteVram,
            total_bytes: Some(gpu_total),
            available_bytes: Some(gpu_available),
            working_set_limit_bytes: None,
        }),
    })
}

fn candidate_query(profile: &FitProfile) -> Result<FitQuery, String> {
    let identity = profile
        .workload
        .as_ref()
        .ok_or("candidate workload missing")?;
    if profile.hardware_key != "windows:nvidia:nvidia rtx a1000 laptop gpu"
        || profile.system_total_bytes != Some(68_374_552_576)
        || profile.recipe_id != "stable-diffusion-1-5"
        || profile.quantization.is_some()
        || profile.width != 512
        || profile.height != 512
        || profile.standard.gpu_bytes != 4_026_531_840
        || profile.standard.system_bytes != 9_663_676_416
        || profile.standard.shared_budget_bytes.is_some()
        || profile.offload.is_some()
        || identity.backend != "cuda"
        || identity.execution_policy != EXECUTION_POLICY
        || identity.steps != 20
        || identity.prompt != "a red paper kite in a blue sky"
    {
        return Err("candidate differs from approved frozen Windows workload/budgets".to_owned());
    }
    Ok(FitQuery {
        recipe_id: profile.recipe_id.clone(),
        quantization: profile.quantization.clone(),
        width: profile.width,
        height: profile.height,
        workload: Some(identity.clone()),
    })
}

fn full_rated_denominator(attempts: u32, completed: u32, ineligible: u32) -> bool {
    attempts == 60 && completed == 60 && ineligible == 0
}

#[test]
#[ignore = "native uninstrumented Windows frozen-candidate evaluation; 60 planned cold/resident jobs"]
fn evaluates_frozen_windows_candidate_on_sixty_jobs() {
    assert!(
        std::env::var_os("DMS_CUDA_MEMORY_TRACER").is_none(),
        "unset DMS_CUDA_MEMORY_TRACER"
    );
    let candidate = PathBuf::from(
        std::env::var_os("DMS_CUDA_FIT_CANDIDATE").expect("set DMS_CUDA_FIT_CANDIDATE"),
    )
    .canonicalize()
    .unwrap();
    let frozen = std::fs::read_to_string(&candidate).unwrap();
    let candidate_hash = file_sha256(&candidate).unwrap();
    let profiles = parse_measured_profiles(&frozen).unwrap();
    assert_eq!(profiles.len(), 1, "evaluate one frozen candidate");
    let profile = &profiles[0];
    let query = candidate_query(profile).unwrap();
    let identity = profile.workload.as_ref().unwrap();
    let bridge = PathBuf::from(std::env::var_os("DMS_SD_BRIDGE").expect("set DMS_SD_BRIDGE"))
        .canonicalize()
        .unwrap();
    let model = PathBuf::from(std::env::var_os("DMS_SD_MODEL").expect("set DMS_SD_MODEL"))
        .canonicalize()
        .unwrap();
    assert_eq!(file_sha256(&bridge).unwrap(), identity.bridge_sha256);
    assert_eq!(file_sha256(&model).unwrap(), identity.model_sha256);
    let run = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let artifacts = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../../tmp/dms010-windows-rated/{run}-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&artifacts).unwrap();
    std::fs::write(artifacts.join("frozen-profile.json"), &frozen).unwrap();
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
    std::fs::write(
        artifacts.join("source.patch"),
        command("git", &["diff", "HEAD"]).unwrap(),
    )
    .unwrap();
    std::fs::write(artifacts.join("provenance.json"), serde_json::to_string_pretty(&serde_json::json!({
        "sourceCommit": command("git", &["rev-parse","HEAD"]).unwrap().trim(),
        "candidateSha256": candidate_hash, "candidateFrozenBeforeFirstJob": true,
        "modelSha256": identity.model_sha256, "bridgeSha256": identity.bridge_sha256,
        "workerSha256": file_sha256(Path::new(env!("CARGO_BIN_EXE_dmstudio-inference-worker"))).unwrap(),
        "os": sysinfo::System::long_os_version(),
        "gpu": command("nvidia-smi", &["--query-gpu=name,memory.total,memory.free,driver_version,driver_model.current","--format=csv"]).unwrap(),
        "instrumentation": "WDDM/process counters only; original bridge, no CUPTI/proxy",
        "classification": "isolated frozen candidate, not the production registry; raw live memory, no worker-owned allocation add-back"
    })).unwrap()).unwrap();
    println!("DMS010 windows_rated_evidence={}", artifacts.display());
    let mut ledger = std::fs::File::create(artifacts.join("jobs.jsonl")).unwrap();
    let mut system = sysinfo::System::new();
    let (mut attempts, mut completed, mut ineligible, mut ooms) = (0u32, 0u32, 0u32, 0u32);
    let (mut maximum_dedicated, mut maximum_commit) = (0u64, 0u64);
    let mut failures = Vec::new();
    for worker_index in 0..12 {
        let log = artifacts.join(format!("worker-{worker_index}.stderr.log"));
        let mut worker = match NativeWorker::start(&bridge, &log, None) {
            Ok(worker) => Some(worker),
            Err(error) => {
                failures.push(format!("worker {worker_index} startup: {error}"));
                None
            }
        };
        let mut healthy = worker.is_some();
        let mut worker_attempts = 0;
        for job_index in 0..5 {
            let job = format!("rated-{worker_index}-{job_index}");
            let phase = if job_index == 0 { "cold" } else { "resident" };
            let seed = 3000 + worker_index * 5 + job_index;
            system.refresh_memory();
            let snapshot = command(
                "nvidia-smi",
                &[
                    "--query-gpu=name,memory.total,memory.free",
                    "--format=csv,noheader,nounits",
                ],
            )
            .and_then(|gpu| {
                windows_snapshot(&gpu, system.total_memory(), system.available_memory())
            });
            let fit = snapshot
                .as_ref()
                .map(|hardware| estimate_fit(&query, hardware, &profiles));
            if !healthy || !matches!(&fit, Ok(fit) if fit.status == FitStatus::Fits) {
                ineligible += 1;
                record(
                    &mut ledger,
                    serde_json::json!({
                        "event": "ineligible", "jobId": job, "phase": phase, "seed": seed,
                        "fit": fit.as_ref().ok(), "hardware": snapshot.as_ref().ok(),
                        "snapshotError": snapshot.as_ref().err(), "workerHealthy": healthy
                    }),
                );
                println!("DMS010 windows_rated {job} phase={phase} outcome=ineligible fit={fit:?}");
                continue;
            }
            let worker = worker.as_mut().unwrap();
            record(
                &mut ledger,
                serde_json::json!({
                    "event": "attempted", "jobId": job, "phase": phase, "seed": seed, "fitClass": "fits",
                    "hardware": snapshot.as_ref().unwrap(), "fit": fit.as_ref().unwrap(), "pid": worker.child.id()
                }),
            );
            attempts += 1;
            worker_attempts += 1;
            let started = Instant::now();
            let (result, memory) = match MemorySampler::start(
                worker.child.id(),
                artifacts.join(format!("{job}.memory.jsonl")),
            ) {
                Ok(sampler) => {
                    let result =
                        worker.generate(&model, &artifacts.join(format!("{job}.ppm")), seed, false);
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
            let within_budget = memory.as_ref().is_ok_and(|memory| {
                memory.dedicated_bytes <= profile.standard.gpu_bytes
                    && memory.peak_private_commit_bytes <= profile.standard.system_bytes
            });
            let outcome = match (&result, &memory) {
                (Err(error), _) if error.starts_with("out_of_memory:") => {
                    ooms += 1;
                    "out_of_memory"
                }
                (Err(_), _) => "failed",
                (Ok(()), Err(_)) => "invalid_measurement",
                (Ok(()), Ok(_)) if !within_budget => "budget_exceeded",
                (Ok(()), Ok(_)) => {
                    completed += 1;
                    "completed"
                }
            };
            if let Ok(memory) = &memory {
                maximum_dedicated = maximum_dedicated.max(memory.dedicated_bytes);
                maximum_commit = maximum_commit.max(memory.peak_private_commit_bytes);
            }
            record(
                &mut ledger,
                serde_json::json!({
                    "event": outcome, "jobId": job, "phase": phase, "seed": seed, "fitClass": "fits",
                    "elapsedMs": started.elapsed().as_millis(), "withinFrozenBudgets": within_budget,
                    "memory": memory.as_ref().ok().map(|memory| memory.json()),
                    "generationError": result.as_ref().err(), "measurementError": memory.as_ref().err()
                }),
            );
            println!("DMS010 windows_rated {job} phase={phase} outcome={outcome}");
            if outcome != "completed" {
                healthy = false;
                failures.push(format!(
                    "{job}: outcome={outcome}, generation={result:?}, memory={memory:?}"
                ));
            }
        }
        if let Some(worker) = worker.as_mut() {
            if let Err(error) = worker.shutdown() {
                failures.push(format!("worker {worker_index} shutdown: {error}"));
            }
        }
        if worker_attempts > 0 {
            let stderr = std::fs::read_to_string(log).unwrap();
            if !stderr.contains("diffusion=cpu,te=cpu,vae=cpu") || !stderr.contains("on CUDA_Host")
            {
                failures.push(format!(
                    "worker {worker_index}: expected CPU parameter placement missing"
                ));
            }
        }
    }
    let unchanged = file_sha256(&candidate).unwrap() == candidate_hash
        && file_sha256(&model).unwrap() == identity.model_sha256
        && file_sha256(&bridge).unwrap() == identity.bridge_sha256;
    let passed = full_rated_denominator(attempts, completed, ineligible)
        && failures.is_empty()
        && unchanged
        && ooms * 100 < attempts * 2;
    let summary = serde_json::json!({
        "planned": 60, "considered": attempts + ineligible, "attempts": attempts,
        "completed": completed, "ineligible": ineligible, "ooms": ooms, "otherFailures": failures,
        "ratedDenominator": attempts, "candidateOnly": true, "inputsUnchanged": unchanged,
        "maximumSampledDedicatedBytes": maximum_dedicated, "maximumLifetimePrivateCommitBytes": maximum_commit,
        "gpuBudgetBytes": profile.standard.gpu_bytes, "systemBudgetBytes": profile.standard.system_bytes,
        "observedGatePassed": passed,
        "scope": "raw live candidate Fits only; not production activation or a statistical guarantee; ineligible jobs are not OOMs or successes"
    });
    std::fs::write(
        artifacts.join("summary.json"),
        serde_json::to_string_pretty(&summary).unwrap(),
    )
    .unwrap();
    println!("DMS010 windows_rated_summary={summary}");
    assert!(passed, "frozen Windows evaluation did not pass: {summary}");
}

#[test]
fn rejects_invalid_gpu_snapshots_and_excludes_ineligible_jobs_from_a_full_gate() {
    assert!(windows_snapshot("", 100, 50).is_err());
    assert!(windows_snapshot("GPU, 4096, N/A", 100, 50).is_err());
    assert!(windows_snapshot("GPU, 4096, 4097", 100, 50).is_err());
    assert!(windows_snapshot("GPU, 4096, 3000\nGPU2, 4096, 3000", 100, 50).is_err());
    assert!(windows_snapshot("GPU, 4096, 3000", 100, 101).is_err());
    assert!(!full_rated_denominator(12, 12, 48));
    assert!(!full_rated_denominator(60, 59, 0));
    assert!(full_rated_denominator(60, 60, 0));
}

#[test]
fn resident_snapshots_do_not_add_worker_owned_memory_back_to_available_vram() {
    use dmstudio_resolver::{MemoryRequirement, WorkloadIdentity};
    let profile = FitProfile {
        hardware_key: "windows:nvidia:nvidia rtx a1000 laptop gpu".to_owned(),
        system_total_bytes: Some(68_374_552_576),
        recipe_id: "stable-diffusion-1-5".to_owned(),
        quantization: None,
        width: 512,
        height: 512,
        offload: None,
        standard: MemoryRequirement {
            gpu_bytes: 4_026_531_840,
            system_bytes: 9_663_676_416,
            shared_budget_bytes: None,
        },
        workload: Some(WorkloadIdentity {
            model_sha256: "a".repeat(64),
            bridge_sha256: "b".repeat(64),
            execution_policy: EXECUTION_POLICY.to_owned(),
            backend: "cuda".to_owned(),
            steps: 20,
            prompt: "a red paper kite in a blue sky".to_owned(),
        }),
        evidence: vec!["synthetic admission-boundary fixture, not a production profile".to_owned()],
    };
    let query = candidate_query(&profile).unwrap();
    let hardware = windows_snapshot(
        "NVIDIA RTX A1000 Laptop GPU, 4096, 3965",
        68_374_552_576,
        40_000_000_000,
    )
    .unwrap();
    assert_eq!(
        estimate_fit(&query, &hardware, std::slice::from_ref(&profile)).status,
        FitStatus::Fits
    );
    let resident = windows_snapshot(
        "NVIDIA RTX A1000 Laptop GPU, 4096, 3723",
        68_374_552_576,
        35_000_000_000,
    )
    .unwrap();
    assert_eq!(
        estimate_fit(&query, &resident, std::slice::from_ref(&profile)).status,
        FitStatus::Unknown
    );
    let mut wrong_budget = profile;
    wrong_budget.standard.gpu_bytes -= 1;
    assert!(candidate_query(&wrong_budget).is_err());
}

#[test]
#[ignore = "native Windows CUDA standard/offload study; 36 generations and PID-attributed WDDM sampling"]
fn records_windows_cuda_calibration_and_verification() {
    let tracer = std::env::var_os("DMS_CUDA_MEMORY_TRACER").map(|path| {
        PathBuf::from(path)
            .canonicalize()
            .expect("CUDA tracer path")
    });
    let tracer_hash = tracer.as_deref().map(|path| file_sha256(path).unwrap());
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
        "cudaTracerSha256": tracer_hash,
        "executionAdapter": if tracer.is_some() { "test-only CUPTI proxy delegating unchanged calls to the original bridge; instrumentation can perturb measurements" } else { "original bridge" },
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
    std::fs::write(
        artifacts.join("cuda_memory.rs"),
        include_str!("support/cuda_memory.rs"),
    )
    .unwrap();
    std::fs::write(
        artifacts.join("cuda_memory_trace.cpp"),
        include_str!("../native/tests/cuda_memory_trace.cpp"),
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
                let allocation_trace = artifacts.join(format!("{prefix}.allocations.jsonl"));
                let mut worker = match NativeWorker::start(
                    &bridge,
                    &artifacts.join(format!("{prefix}.stderr.log")),
                    tracer
                        .as_deref()
                        .map(|library| (library, allocation_trace.as_path())),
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
                    let allocations = tracer
                        .as_ref()
                        .map(|_| cuda_memory::read_trace(&allocation_trace, worker.child.id()))
                        .transpose();
                    let outcome = match (&result, &memory, &allocations) {
                        (Err(error), _, _) if error.starts_with("out_of_memory:") => {
                            "out_of_memory"
                        }
                        (Err(_), _, _) => "failed",
                        (Ok(()), Err(_), _) | (Ok(()), _, Err(_)) => "invalid_measurement",
                        (Ok(()), Ok(_), Ok(_)) => "completed",
                    };
                    record(
                        &mut ledger,
                        serde_json::json!({
                            "event": outcome, "jobId": job, "series": series, "mode": mode,
                            "phase": phase, "seed": seed, "fitClass": "unknown",
                            "elapsedMs": started.elapsed().as_millis(),
                            "memory": memory.as_ref().map(|value| value.json()).ok(),
                            "cudaAllocations": allocations.as_ref().ok().and_then(|value| value.as_ref()).map(|value| value.json()),
                            "allocationError": allocations.as_ref().err(),
                            "generationError": result.as_ref().err(),
                            "measurementError": memory.as_ref().err()
                        }),
                    );
                    println!(
                        "DMS010 windows {job} phase={phase} outcome={outcome} memory={memory:?}"
                    );
                    if outcome != "completed" {
                        failures.push(format!(
                            "{job}: generation={result:?}, measurement={memory:?}, allocations={allocations:?}"
                        ));
                        break;
                    }
                    completed += 1;
                }
                if let Err(error) = worker.shutdown() {
                    failures.push(format!("{prefix}: {error}"));
                }
                if tracer.is_some() {
                    let allocation_result =
                        cuda_memory::read_trace(&allocation_trace, worker.child.id());
                    match allocation_result {
                        Ok(summary) => {
                            if !summary.finished {
                                failures.push(format!(
                                    "{prefix}: missing tracing unsubscribe boundary"
                                ));
                            }
                            std::fs::write(
                                artifacts.join(format!("{prefix}.allocations.summary.json")),
                                serde_json::to_string_pretty(&summary.json()).unwrap(),
                            )
                            .unwrap();
                        }
                        Err(error) => {
                            failures.push(format!("{prefix}: final allocation trace: {error}"))
                        }
                    }
                    let stderr =
                        std::fs::read_to_string(artifacts.join(format!("{prefix}.stderr.log")))
                            .unwrap();
                    if !stderr.contains("params backend buffers")
                        || !stderr.contains("on CUDA_Host")
                        || (!offload && !stderr.contains("diffusion=cpu,te=cpu,vae=cpu"))
                    {
                        failures.push(format!(
                            "{prefix}: expected CPU parameter placement not confirmed"
                        ));
                    }
                }
            }
        }
    }
    let unchanged =
        file_sha256(&model).unwrap() == model_hash && file_sha256(&bridge).unwrap() == bridge_hash;
    let tracer_unchanged = tracer.as_deref().map(|path| file_sha256(path).unwrap()) == tracer_hash;
    let summary = serde_json::json!({
        "planned": 36, "attempts": attempts, "completed": completed,
        "failures": failures, "inputsUnchanged": unchanged,
        "fitClass": "unknown", "ratedDenominator": 0,
        "allocationTracingRequested": tracer.is_some(),
        "tracerUnchanged": tracer_unchanged,
        "passed": attempts == 36 && completed == 36 && failures.is_empty() && unchanged && tracer_unchanged
    });
    std::fs::write(
        artifacts.join("summary.json"),
        serde_json::to_string_pretty(&summary).unwrap(),
    )
    .unwrap();
    println!("DMS010 windows_summary={summary}");
    assert!(unchanged, "model or bridge changed during the study");
    assert!(tracer_unchanged, "tracer changed during the study");
    assert!(
        failures.is_empty(),
        "native Windows study failed: {failures:?}"
    );
    assert_eq!(attempts, 36, "do not omit unattempted planned jobs");
    assert_eq!(completed, 36);
}

#[test]
#[ignore = "requires the native tracing proxy, CUDA bridge, and licensed checkpoint"]
fn verifies_native_cuda_bridge_trace() {
    let tracer = PathBuf::from(
        std::env::var_os("DMS_CUDA_MEMORY_TRACER").expect("set DMS_CUDA_MEMORY_TRACER"),
    )
    .canonicalize()
    .unwrap();
    let bridge = PathBuf::from(std::env::var_os("DMS_SD_BRIDGE").expect("set DMS_SD_BRIDGE"))
        .canonicalize()
        .unwrap();
    let model = PathBuf::from(std::env::var_os("DMS_SD_MODEL").expect("set DMS_SD_MODEL"))
        .canonicalize()
        .unwrap();
    let directory = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../../tmp/dms010-windows-study/proxy-smoke-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&directory).unwrap();
    let trace = directory.join("allocations.jsonl");
    let mut worker = NativeWorker::start(
        &bridge,
        &directory.join("worker.stderr.log"),
        Some((&tracer, &trace)),
    )
    .unwrap();
    worker
        .generate(&model, &directory.join("image.ppm"), 1900, false)
        .unwrap();
    let active = cuda_memory::read_trace(&trace, worker.child.id()).unwrap();
    assert!(!active.finished, "trace ended before context cleanup");
    assert!(active.allocations > 0, "generation must record allocations");
    worker.shutdown().unwrap();
    let summary = cuda_memory::read_trace(&trace, worker.child.id()).unwrap();
    assert!(summary.finished, "missing tracing unsubscribe boundary");
    println!(
        "DMS010 CUDA proxy smoke evidence={} summary={}",
        directory.display(),
        summary.json()
    );
}

#[test]
#[ignore = "requires the native tracing proxy and an older CUDA bridge"]
fn rejects_an_incompatible_bridge_through_the_cuda_trace_proxy() {
    let tracer = PathBuf::from(
        std::env::var_os("DMS_CUDA_MEMORY_TRACER").expect("set DMS_CUDA_MEMORY_TRACER"),
    )
    .canonicalize()
    .unwrap();
    let bridge =
        PathBuf::from(std::env::var_os("DMS_OLD_SD_BRIDGE").expect("set DMS_OLD_SD_BRIDGE"))
            .canonicalize()
            .unwrap();
    let model = PathBuf::from(std::env::var_os("DMS_SD_MODEL").expect("set DMS_SD_MODEL"))
        .canonicalize()
        .unwrap();
    let directory = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../../tmp/dms010-windows-study/proxy-incompatible-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&directory).unwrap();
    let trace = directory.join("allocations.jsonl");
    let output = directory.join("image.ppm");
    let mut worker = NativeWorker::start(
        &bridge,
        &directory.join("worker.stderr.log"),
        Some((&tracer, &trace)),
    )
    .unwrap();
    let error = worker.generate(&model, &output, 1901, false).unwrap_err();
    assert!(
        error.contains("bridge_incompatible:")
            && error.contains("unsupported sampling-progress capability"),
        "{error}"
    );
    assert!(!output.exists(), "an incompatible bridge must not generate");
    worker.shutdown().unwrap();
    let rows = std::fs::read_to_string(&trace).unwrap();
    let events = rows
        .lines()
        .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
        .collect::<Vec<_>>();
    assert!(
        events.iter().any(|event| event["event"] == "finished"),
        "tracing must unsubscribe before unloading the proxy"
    );
}

#[test]
#[ignore = "requires the opt-in native CUPTI tracer and CUDA allocation self-check executable"]
fn verifies_native_cuda_allocation_trace_accounting() {
    let tracer = PathBuf::from(
        std::env::var_os("DMS_CUDA_MEMORY_TRACER").expect("set DMS_CUDA_MEMORY_TRACER"),
    )
    .canonicalize()
    .unwrap();
    let executable = tracer
        .parent()
        .unwrap()
        .join("dmstudio-cuda-memory-self-check.exe");
    let directory =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tmp/dms010-windows-study");
    std::fs::create_dir_all(&directory).unwrap();
    let trace = directory.join(format!("cuda-self-check-{}.jsonl", std::process::id()));
    let child = Command::new(executable)
        .env("CUDA_INJECTION64_PATH", &tracer)
        .env("DMS_CUDA_MEMORY_TRACE", &trace)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let pid = child.id();
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "self-check failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let summary = cuda_memory::read_trace(&trace, pid).unwrap();
    assert!(summary.device_peak > 20 * 1024 * 1024, "{summary:?}");
    assert_eq!(summary.host_peak, 8 * 1024 * 1024);
    assert_eq!(summary.vmm_allocations, 1);
    assert_eq!(summary.managed_peak, 0);
    assert_eq!((summary.device_live, summary.host_live), (0, 0));
    println!(
        "DMS010 CUDA self-check trace={} summary={}",
        trace.display(),
        summary.json()
    );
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
