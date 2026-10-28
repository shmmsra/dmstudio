use dmstudio_worker::protocol::{
    read_frame, write_frame, WorkerCommand, WorkerEvent, WorkerEventKind, WorkerRequest,
    PROTOCOL_VERSION,
};
use std::io::{self, Write};
use std::thread;
use std::time::Duration;

fn main() {
    let mode = std::env::var("DMS_FAKE_WORKER_MODE").unwrap_or_else(|_| "normal".to_owned());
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
        event: WorkerEventKind::Ready { backend },
    };
    if write_frame(&mut stdout, &ready).is_err() {
        std::process::exit(1);
    }
    if mode == "crash" || (mode == "crash-once" && !had_marker) {
        eprintln!("fake worker crash diagnostic");
        let _ = io::stderr().flush();
        thread::sleep(Duration::from_millis(100));
        std::process::exit(86);
    }

    loop {
        let request = match read_frame::<_, WorkerRequest>(&mut io::stdin().lock()) {
            Ok(request) => request,
            Err(_) => std::process::exit(0),
        };
        if request.protocol_version != PROTOCOL_VERSION {
            std::process::exit(88);
        }
        match request.command {
            WorkerCommand::Generate {
                job_id,
                output_path,
                offload_to_cpu,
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
                let progress = WorkerEvent {
                    protocol_version: PROTOCOL_VERSION.to_owned(),
                    request_id: request.request_id,
                    event: WorkerEventKind::Progress {
                        job_id: job_id.clone(),
                        step: 1,
                        total_steps: 2,
                    },
                };
                let _ = write_frame(&mut stdout, &progress);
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
            WorkerCommand::Shutdown => std::process::exit(0),
        }
    }
}
