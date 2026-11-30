use dmstudio_worker::protocol::{
    read_frame, write_frame, GenerationStage, ResidentModel, WorkerCommand, WorkerEvent,
    WorkerEventKind, WorkerRequest, EXTENDED_COMPONENTS_CAPABILITY, IMAGE_TO_IMAGE_CAPABILITY,
    IMAGE_TO_IMAGE_LARGE_SOURCE_CAPABILITY, IMAGE_TO_IMAGE_LORA_CAPABILITY, INPAINTING_CAPABILITY,
    INPAINTING_FILL_CAPABILITY, INPAINTING_LORA_CAPABILITY, INPAINTING_REGION_CAPABILITY,
    LORA_CAPABILITY, PROTOCOL_VERSION, REFERENCE_IMAGE_CAPABILITY, RESIDENCY_CAPABILITY,
    SAMPLING_SCHEDULE_CAPABILITY,
};
use std::io::{self, Write};
use std::thread;
use std::time::Duration;

fn main() {
    let mode = std::env::var("DMS_FAKE_WORKER_MODE").unwrap_or_else(|_| "normal".to_owned());
    #[cfg(target_os = "windows")]
    if mode == "require-no-console" {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetConsoleWindow() -> *mut std::ffi::c_void;
        }

        // SAFETY: GetConsoleWindow takes no arguments and returns a borrowed handle.
        if !unsafe { GetConsoleWindow() }.is_null() {
            eprintln!("fake worker has a console window");
            std::process::exit(1);
        }
    }
    let marker = std::env::var_os("DMS_FAKE_WORKER_MARKER");
    let had_marker = marker
        .as_ref()
        .is_some_and(|path| std::path::Path::new(path).exists());
    if let Some(marker) = marker {
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(marker)
        {
            let _ = writeln!(file, "started");
        }
    }

    let mut stdout = io::BufWriter::new(io::stdout().lock());
    let backend = if mode == "backend-mismatch" {
        "unsupported".to_owned()
    } else {
        std::env::args()
            .skip_while(|arg| arg != "--backend")
            .nth(1)
            .unwrap_or_else(|| "metal".to_owned())
    };
    let version = if mode == "wrong-version" {
        "9.0"
    } else {
        PROTOCOL_VERSION
    };
    let ready = WorkerEvent {
        protocol_version: version.to_owned(),
        request_id: 0,
        event: WorkerEventKind::Ready {
            backend,
            capabilities: if mode == "legacy-no-lora" {
                Vec::new()
            } else if mode == "legacy-no-image" {
                vec![LORA_CAPABILITY.to_owned()]
            } else if mode == "legacy-no-combined" {
                vec![
                    LORA_CAPABILITY.to_owned(),
                    IMAGE_TO_IMAGE_CAPABILITY.to_owned(),
                ]
            } else if mode == "legacy-no-large" {
                vec![
                    LORA_CAPABILITY.to_owned(),
                    IMAGE_TO_IMAGE_CAPABILITY.to_owned(),
                    IMAGE_TO_IMAGE_LORA_CAPABILITY.to_owned(),
                ]
            } else if mode == "legacy-no-mask" {
                vec![
                    LORA_CAPABILITY.to_owned(),
                    IMAGE_TO_IMAGE_CAPABILITY.to_owned(),
                    IMAGE_TO_IMAGE_LORA_CAPABILITY.to_owned(),
                    IMAGE_TO_IMAGE_LARGE_SOURCE_CAPABILITY.to_owned(),
                ]
            } else if mode == "legacy-no-region" {
                vec![
                    LORA_CAPABILITY.to_owned(),
                    IMAGE_TO_IMAGE_CAPABILITY.to_owned(),
                    IMAGE_TO_IMAGE_LORA_CAPABILITY.to_owned(),
                    IMAGE_TO_IMAGE_LARGE_SOURCE_CAPABILITY.to_owned(),
                    INPAINTING_CAPABILITY.to_owned(),
                ]
            } else if mode == "legacy-no-fill" {
                vec![
                    LORA_CAPABILITY.to_owned(),
                    IMAGE_TO_IMAGE_CAPABILITY.to_owned(),
                    IMAGE_TO_IMAGE_LORA_CAPABILITY.to_owned(),
                    IMAGE_TO_IMAGE_LARGE_SOURCE_CAPABILITY.to_owned(),
                    INPAINTING_CAPABILITY.to_owned(),
                    INPAINTING_REGION_CAPABILITY.to_owned(),
                ]
            } else if mode == "legacy-no-mask-lora" {
                vec![
                    LORA_CAPABILITY.to_owned(),
                    IMAGE_TO_IMAGE_CAPABILITY.to_owned(),
                    IMAGE_TO_IMAGE_LORA_CAPABILITY.to_owned(),
                    IMAGE_TO_IMAGE_LARGE_SOURCE_CAPABILITY.to_owned(),
                    INPAINTING_CAPABILITY.to_owned(),
                    INPAINTING_REGION_CAPABILITY.to_owned(),
                    INPAINTING_FILL_CAPABILITY.to_owned(),
                ]
            } else if mode == "mask-lora-no-region" {
                vec![
                    LORA_CAPABILITY.to_owned(),
                    IMAGE_TO_IMAGE_CAPABILITY.to_owned(),
                    IMAGE_TO_IMAGE_LARGE_SOURCE_CAPABILITY.to_owned(),
                    INPAINTING_CAPABILITY.to_owned(),
                    INPAINTING_LORA_CAPABILITY.to_owned(),
                    INPAINTING_FILL_CAPABILITY.to_owned(),
                ]
            } else if mode == "mask-lora-no-fill" {
                vec![
                    LORA_CAPABILITY.to_owned(),
                    IMAGE_TO_IMAGE_CAPABILITY.to_owned(),
                    IMAGE_TO_IMAGE_LARGE_SOURCE_CAPABILITY.to_owned(),
                    INPAINTING_CAPABILITY.to_owned(),
                    INPAINTING_LORA_CAPABILITY.to_owned(),
                    INPAINTING_REGION_CAPABILITY.to_owned(),
                ]
            } else {
                vec![
                    EXTENDED_COMPONENTS_CAPABILITY.to_owned(),
                    SAMPLING_SCHEDULE_CAPABILITY.to_owned(),
                    LORA_CAPABILITY.to_owned(),
                    IMAGE_TO_IMAGE_CAPABILITY.to_owned(),
                    REFERENCE_IMAGE_CAPABILITY.to_owned(),
                    IMAGE_TO_IMAGE_LORA_CAPABILITY.to_owned(),
                    IMAGE_TO_IMAGE_LARGE_SOURCE_CAPABILITY.to_owned(),
                    INPAINTING_CAPABILITY.to_owned(),
                    INPAINTING_LORA_CAPABILITY.to_owned(),
                    INPAINTING_REGION_CAPABILITY.to_owned(),
                    INPAINTING_FILL_CAPABILITY.to_owned(),
                    RESIDENCY_CAPABILITY.to_owned(),
                ]
            },
        },
    };
    if write_frame(&mut stdout, &ready).is_err() {
        std::process::exit(1);
    }
    if mode == "crash" || (mode == "crash-once" && !had_marker) {
        eprintln!("fake worker crash diagnostic");
        let _ = io::stderr().flush();
        std::process::exit(86);
    }

    // Mirrors the real worker's most-recent-first residency bookkeeping.
    let mut resident_limit = std::env::args()
        .skip_while(|arg| arg != "--max-resident")
        .nth(1)
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(2);
    let mut resident: Vec<ResidentModel> = Vec::new();
    let resident_event = |request_id: u64, models: &[ResidentModel]| WorkerEvent {
        protocol_version: PROTOCOL_VERSION.to_owned(),
        request_id,
        event: WorkerEventKind::Resident {
            models: models.to_vec(),
        },
    };

    loop {
        let request = match read_frame::<_, WorkerRequest>(&mut io::stdin().lock()) {
            Ok(request) => request,
            Err(_) => std::process::exit(0),
        };
        if request.protocol_version != PROTOCOL_VERSION {
            std::process::exit(88);
        }
        if let Some(log) = std::env::var_os("DMS_FAKE_WORKER_REQUEST_LOG") {
            if let Ok(mut file) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(log)
            {
                let _ = writeln!(
                    file,
                    "{}",
                    serde_json::to_string(&request.command).unwrap_or_default()
                );
            }
        }
        let mut command = request.command;
        let command = loop {
            match command {
                WorkerCommand::GenerateWithLoras { generation, .. }
                | WorkerCommand::GenerateWithImage { generation, .. }
                | WorkerCommand::GenerateWithReference { generation, .. }
                | WorkerCommand::GenerateWithImageAndLoras { generation, .. }
                | WorkerCommand::GenerateWithMask { generation, .. }
                | WorkerCommand::GenerateWithMaskAndLoras { generation, .. } => {
                    command = *generation
                }
                command => break command,
            }
        };
        match command {
            WorkerCommand::Generate {
                job_id,
                model_path,
                components,
                output_path,
                offload_to_cpu,
                steps,
                preview_path,
                ..
            } => {
                if mode == "hang" {
                    loop {
                        thread::park();
                    }
                }
                if mode == "malformed" {
                    let _ = stdout.write_all(&[0xff, 0xff, 0xff, 0xff]);
                    let _ = stdout.flush();
                    std::process::exit(87);
                }
                if mode == "failed-once" && !had_marker {
                    let failed = WorkerEvent {
                        protocol_version: PROTOCOL_VERSION.to_owned(),
                        request_id: request.request_id,
                        event: WorkerEventKind::Failed {
                            job_id,
                            code: "inference_failed".to_owned(),
                            message: "simulated allocation failure".to_owned(),
                        },
                    };
                    let _ = write_frame(&mut stdout, &failed);
                    continue;
                }
                if mode == "oom-once" && !offload_to_cpu {
                    let failed = WorkerEvent {
                        protocol_version: PROTOCOL_VERSION.to_owned(),
                        request_id: request.request_id,
                        event: WorkerEventKind::Failed {
                            job_id,
                            code: "out_of_memory".to_owned(),
                            message: "simulated allocation failure".to_owned(),
                        },
                    };
                    let _ = write_frame(&mut stdout, &failed);
                    continue;
                }
                if matches!(
                    mode.as_str(),
                    "crash-mid-job-once" | "crash-mid-job-stderr-tail-once"
                ) && !had_marker
                {
                    let progress = WorkerEvent {
                        protocol_version: PROTOCOL_VERSION.to_owned(),
                        request_id: request.request_id,
                        event: WorkerEventKind::Progress {
                            job_id: job_id.clone(),
                            step: 1,
                            total_steps: steps,
                        },
                    };
                    let _ = write_frame(&mut stdout, &progress);
                    if mode == "crash-mid-job-stderr-tail-once" {
                        let _ = io::stderr().write_all(&vec![b'x'; 64 * 1024]);
                        let _ = io::stderr().write_all(b"fake worker crashed mid-generation");
                    } else {
                        eprintln!("fake worker crashed mid-generation");
                    }
                    let _ = io::stderr().flush();
                    std::process::exit(86);
                }
                if mode == "unrequested-preview" {
                    let preview = WorkerEvent {
                        protocol_version: PROTOCOL_VERSION.to_owned(),
                        request_id: request.request_id,
                        event: WorkerEventKind::Preview {
                            job_id: job_id.clone(),
                            step: 1,
                            total_steps: 2,
                        },
                    };
                    let _ = write_frame(&mut stdout, &preview);
                }
                let loaded = ResidentModel {
                    model_path,
                    components,
                    offload_to_cpu,
                };
                let stages = if resident.contains(&loaded) {
                    vec![GenerationStage::Preparing]
                } else {
                    vec![GenerationStage::LoadingModel, GenerationStage::Preparing]
                };
                for stage in stages {
                    let event = WorkerEvent {
                        protocol_version: PROTOCOL_VERSION.to_owned(),
                        request_id: request.request_id,
                        event: WorkerEventKind::Stage {
                            job_id: job_id.clone(),
                            stage,
                        },
                    };
                    let _ = write_frame(&mut stdout, &event);
                }
                // "slow" streams one step per 40 ms so callers can cancel mid-run.
                let (reported_steps, delay) = if mode == "slow" {
                    (steps.max(1), Duration::from_millis(40))
                } else {
                    (1, Duration::ZERO)
                };
                for step in 1..=reported_steps {
                    thread::sleep(delay);
                    let progress = WorkerEvent {
                        protocol_version: PROTOCOL_VERSION.to_owned(),
                        request_id: request.request_id,
                        event: WorkerEventKind::Progress {
                            job_id: job_id.clone(),
                            step,
                            total_steps: if mode == "slow" { steps } else { 2 },
                        },
                    };
                    let _ = write_frame(&mut stdout, &progress);
                    if let Some(path) = &preview_path {
                        if std::fs::write(path, b"P6\n1 1\n255\n\x10\x20\x30").is_ok() {
                            let preview = WorkerEvent {
                                protocol_version: PROTOCOL_VERSION.to_owned(),
                                request_id: request.request_id,
                                event: WorkerEventKind::Preview {
                                    job_id: job_id.clone(),
                                    step,
                                    total_steps: if mode == "slow" { steps } else { 2 },
                                },
                            };
                            let _ = write_frame(&mut stdout, &preview);
                        }
                    }
                }
                // Best effort: tests may use output paths that cannot be created.
                let _ = std::fs::write(&output_path, b"P6\n1 1\n255\n\x40\x50\x60");
                resident.retain(|model| model != &loaded);
                resident.insert(0, loaded);
                resident.truncate(resident_limit);
                let _ = write_frame(&mut stdout, &resident_event(request.request_id, &resident));
                let complete = WorkerEvent {
                    protocol_version: PROTOCOL_VERSION.to_owned(),
                    request_id: request.request_id,
                    event: WorkerEventKind::Completed {
                        job_id,
                        output_path,
                    },
                };
                let _ = write_frame(&mut stdout, &complete);
            }
            WorkerCommand::UnloadModel { model } => {
                resident.retain(|loaded| loaded != &model);
                let _ = write_frame(&mut stdout, &resident_event(request.request_id, &resident));
            }
            WorkerCommand::SetResidentLimit { max_models } => {
                resident_limit = max_models as usize;
                resident.truncate(resident_limit);
                let _ = write_frame(&mut stdout, &resident_event(request.request_id, &resident));
            }
            WorkerCommand::Shutdown => std::process::exit(0),
            WorkerCommand::GenerateWithLoras { .. } => std::process::exit(89),
            WorkerCommand::GenerateWithImage { .. } => std::process::exit(90),
            WorkerCommand::GenerateWithImageAndLoras { .. } => std::process::exit(91),
            WorkerCommand::GenerateWithMask { .. } => std::process::exit(92),
            WorkerCommand::GenerateWithMaskAndLoras { .. } => std::process::exit(93),
            WorkerCommand::GenerateWithReference { .. } => std::process::exit(93),
        }
    }
}
