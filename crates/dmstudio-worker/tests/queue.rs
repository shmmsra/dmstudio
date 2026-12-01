use dmstudio_resolver::FitQuery;
use dmstudio_worker::backend::Backend;
use dmstudio_worker::inpaint::{InpaintArea, InpaintRegion};
use dmstudio_worker::protocol::{
    FeatherPlacement, GenerationStage, MaskedContent, Sampler, SamplingOptions, Scheduler,
};
use dmstudio_worker::queue::{
    GenerationExecutor, GenerationFailure, GenerationJob, GenerationJobStatus, GenerationQueue,
    GenerationSpec, ImageToImageSpec, InpaintingSpec, QueueError, SettingsKind, SettingsSource,
    SpecLora,
};
use dmstudio_worker::supervisor::{
    GenerationRequest, GenerationUpdate, WorkerConfig, WorkerError, WorkerSupervisor,
};
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

static NEXT_ARTIFACT: AtomicU64 = AtomicU64::new(0);
const WAIT: Duration = Duration::from_secs(10);

fn artifact(extension: &str) -> PathBuf {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tmp/dms026-queue-tests");
    std::fs::create_dir_all(&root).expect("create repository-local test artifacts");
    root.join(format!(
        "queue-{}-{}.{extension}",
        std::process::id(),
        NEXT_ARTIFACT.fetch_add(1, Ordering::Relaxed)
    ))
}

fn spec(prompt: &str) -> GenerationSpec {
    GenerationSpec {
        settings: SettingsSource {
            kind: SettingsKind::Family,
            id: "stable-diffusion-1-5".to_owned(),
            revision: 1,
        },
        model_display_name: "Stable Diffusion 1.5".to_owned(),
        architecture: "stable-diffusion-1.5".to_owned(),
        model_sha256: "0".repeat(64),
        components: Vec::new(),
        loras: None,
        image_to_image: None,
        reference_image: None,
        inpainting: None,
        prompt: prompt.to_owned(),
        negative_prompt: String::new(),
        width: 64,
        height: 64,
        steps: 4,
        cfg_scale: 7.0,
        sampler: Sampler::EulerA,
        scheduler: Scheduler::Discrete,
        flow_shift: None,
        sigmas: None,
        seed: 42,
    }
}

#[test]
fn queued_jobs_snapshot_mask_identity_and_feather_settings() {
    let (executor, _) = scripted(|_, _, _| Ok("saved.png".to_owned()));
    let queue = GenerationQueue::new(executor, |_| {});
    let mut request = spec("edit");
    request.image_to_image = Some(ImageToImageSpec {
        source_sha256: "b".repeat(64),
        strength: 0.65,
    });
    request.loras = Some(vec![SpecLora {
        display_name: "adapter".to_owned(),
        sha256: "c".repeat(64),
        weight: 0.5,
    }]);
    request.inpainting = Some(InpaintingSpec {
        mask_sha256: "a".repeat(64),
        feather: 12,
        placement: FeatherPlacement::AcrossBoundary,
        area: InpaintArea::WholeImage,
        region: None,
        content: MaskedContent::Surroundings,
    });
    let job = queue.enqueue(request.clone());
    request.inpainting.as_mut().unwrap().feather = 30;
    request.image_to_image.as_mut().unwrap().strength = 0.95;
    request.loras.as_mut().unwrap()[0].weight = 1.0;
    let snapshot = queue.get(&job.id).unwrap();
    assert_eq!(snapshot.spec.inpainting.unwrap().feather, 12);
    assert_eq!(snapshot.spec.image_to_image.unwrap().strength, 0.65);
    assert_eq!(snapshot.spec.loras.unwrap()[0].weight, 0.5);
    assert_eq!(
        serde_json::to_value(&job).unwrap()["spec"]["inpainting"]["placement"],
        "across_boundary"
    );
    assert_eq!(
        serde_json::to_value(queue.get(&job.id).unwrap()).unwrap()["spec"]["inpainting"]["content"],
        "surroundings"
    );
}

#[test]
fn queued_reference_edit_snapshots_source_without_strength() {
    let (executor, _) = scripted(|_, _, _| Ok("saved.png".to_owned()));
    let queue = GenerationQueue::new(executor, |_| {});
    let mut request = spec("edit");
    request.reference_image = Some(dmstudio_worker::queue::ReferenceImageSpec {
        source_sha256: "b".repeat(64),
    });
    let job = queue.enqueue(request);
    let snapshot = queue.get(&job.id).unwrap();
    assert_eq!(
        snapshot.spec.reference_image.unwrap().source_sha256,
        "b".repeat(64)
    );
    let value = serde_json::to_value(job).unwrap();
    assert_eq!(
        value["spec"]["referenceImage"]["sourceSha256"],
        "b".repeat(64)
    );
    assert!(value["spec"]["referenceImage"].get("strength").is_none());
}

/// Collects every observed snapshot and lets tests wait for a job state.
struct Observed {
    receiver: Receiver<GenerationJob>,
    seen: Vec<GenerationJob>,
}

impl Observed {
    fn new() -> (Self, impl Fn(&GenerationJob) + Send + Sync + 'static) {
        let (sender, receiver) = mpsc::channel();
        let sender = Mutex::new(sender);
        (
            Self {
                receiver,
                seen: Vec::new(),
            },
            move |job: &GenerationJob| {
                let _ = sender.lock().unwrap().send(job.clone());
            },
        )
    }

    fn wait_for(&mut self, id: &str, predicate: impl Fn(&GenerationJob) -> bool) -> GenerationJob {
        loop {
            let job = self
                .receiver
                .recv_timeout(WAIT)
                .expect("expected job update before timeout");
            self.seen.push(job.clone());
            if job.id == id && predicate(&job) {
                return job;
            }
        }
    }

    fn statuses(&self, id: &str) -> Vec<GenerationJobStatus> {
        let mut statuses: Vec<_> = self
            .seen
            .iter()
            .filter(|job| job.id == id)
            .map(|job| job.status)
            .collect();
        statuses.dedup();
        statuses
    }
}

/// Runs each job through a scripted closure while checking there is never
/// more than one job executing.
type Script = Box<
    dyn Fn(
            &GenerationJob,
            &AtomicBool,
            &mut dyn FnMut(GenerationUpdate),
        ) -> Result<String, WorkerError>
        + Send
        + Sync,
>;

struct ScriptedExecutor {
    running: Arc<AtomicUsize>,
    order: Arc<Mutex<Vec<String>>>,
    script: Script,
}

impl GenerationExecutor for ScriptedExecutor {
    fn execute(
        &self,
        job: &GenerationJob,
        cancelled: &AtomicBool,
        on_update: &mut dyn FnMut(GenerationUpdate),
    ) -> Result<String, WorkerError> {
        assert_eq!(
            self.running.fetch_add(1, Ordering::SeqCst),
            0,
            "only one job may run"
        );
        self.order.lock().unwrap().push(job.spec.prompt.clone());
        let result = (self.script)(job, cancelled, on_update);
        self.running.fetch_sub(1, Ordering::SeqCst);
        result
    }
}

fn scripted(
    script: impl Fn(
            &GenerationJob,
            &AtomicBool,
            &mut dyn FnMut(GenerationUpdate),
        ) -> Result<String, WorkerError>
        + Send
        + Sync
        + 'static,
) -> (ScriptedExecutor, Arc<Mutex<Vec<String>>>) {
    let order = Arc::new(Mutex::new(Vec::new()));
    (
        ScriptedExecutor {
            running: Arc::new(AtomicUsize::new(0)),
            order: Arc::clone(&order),
            script: Box::new(script),
        },
        order,
    )
}

/// Executes jobs through the real supervisor and the fake worker process.
struct SupervisorExecutor {
    supervisor: WorkerSupervisor,
}

impl SupervisorExecutor {
    fn new(mode: &str, marker: Option<PathBuf>) -> Self {
        let mut environment = vec![(OsString::from("DMS_FAKE_WORKER_MODE"), OsString::from(mode))];
        if let Some(marker) = marker {
            environment.push((OsString::from("DMS_FAKE_WORKER_MARKER"), marker.into()));
        }
        Self {
            supervisor: WorkerSupervisor::new(WorkerConfig {
                executable: PathBuf::from(env!("CARGO_BIN_EXE_dmstudio-worker-fake")),
                arguments: Vec::new(),
                environment,
                bridge_library: None,
                backend: Backend::for_current_platform().unwrap_or(Backend::Metal),
                startup_timeout: Duration::from_secs(10),
                request_timeout: Duration::from_secs(10),
                idle_ttl: Duration::from_secs(30),
            }),
        }
    }
}

impl GenerationExecutor for SupervisorExecutor {
    fn execute(
        &self,
        job: &GenerationJob,
        cancelled: &AtomicBool,
        on_update: &mut dyn FnMut(GenerationUpdate),
    ) -> Result<String, WorkerError> {
        let output = artifact("ppm");
        let request = GenerationRequest {
            job_id: job.id.clone(),
            model_path: "/models/test.safetensors".to_owned(),
            output_path: output.to_string_lossy().into_owned(),
            prompt: job.spec.prompt.clone(),
            width: job.spec.width,
            height: job.spec.height,
            steps: job.spec.steps,
            seed: job.spec.seed,
            sampling: SamplingOptions {
                negative_prompt: Some(job.spec.negative_prompt.clone()),
                cfg_scale: Some(job.spec.cfg_scale),
                sampler: Some(job.spec.sampler),
                scheduler: Some(job.spec.scheduler),
                ..SamplingOptions::default()
            },
            preview_path: Some(artifact("preview.ppm").to_string_lossy().into_owned()),
            hardware_key: None,
            fit_query: FitQuery {
                recipe_id: job.spec.settings.id.clone(),
                quantization: None,
                width: job.spec.width,
                height: job.spec.height,
                workload: None,
            },
            offload_retry_profile: None,
            components: Vec::new(),
        };
        self.supervisor
            .generate_with_updates(&request, cancelled, on_update)
    }
}

#[test]
fn runs_queued_jobs_one_at_a_time_in_submission_order() {
    let (executor, order) = scripted(|job, _, on_update| {
        for step in 1..=job.spec.steps {
            on_update(GenerationUpdate::Progress {
                step,
                total_steps: job.spec.steps,
            });
        }
        thread::sleep(Duration::from_millis(20));
        Ok(format!("/outputs/{}.png", job.id))
    });
    let (mut observed, observer) = Observed::new();
    let queue = GenerationQueue::new(executor, observer);
    let jobs: Vec<_> = ["first", "second", "third"]
        .into_iter()
        .map(|prompt| queue.enqueue(spec(prompt)))
        .collect();
    assert!(jobs
        .iter()
        .all(|job| job.status == GenerationJobStatus::Queued));
    assert_ne!(jobs[0].id, jobs[1].id);

    let last = observed.wait_for(&jobs[2].id, |job| {
        job.status == GenerationJobStatus::Completed
    });
    assert_eq!(*order.lock().unwrap(), ["first", "second", "third"]);
    assert_eq!(last.step, 4);
    assert_eq!(
        last.output_path.as_deref(),
        Some(format!("/outputs/{}.png", last.id).as_str())
    );
    for job in &jobs {
        assert_eq!(
            observed.statuses(&job.id),
            [
                GenerationJobStatus::Queued,
                GenerationJobStatus::Running,
                GenerationJobStatus::Completed
            ]
        );
    }
    let progress: Vec<_> = observed
        .seen
        .iter()
        .filter(|job| job.id == jobs[0].id && job.status == GenerationJobStatus::Running)
        .map(|job| job.step)
        .collect();
    assert_eq!(progress, [0, 1, 2, 3, 4]);
}

#[test]
fn observes_queued_before_running_when_the_queued_callback_is_delayed() {
    let (queued_entered, queued_waiting) = mpsc::channel();
    let (release_queued, queued_release) = mpsc::channel();
    let queued_release = Mutex::new(queued_release);
    let (updates, observed) = mpsc::channel();
    let (started, runner_started) = mpsc::channel();
    let (executor, _) = scripted(move |_, _, _| {
        started.send(()).unwrap();
        Ok("/outputs/done.png".to_owned())
    });
    let queue = Arc::new(GenerationQueue::new(executor, move |job| {
        if job.status == GenerationJobStatus::Queued {
            queued_entered.send(()).unwrap();
            queued_release
                .lock()
                .unwrap()
                .recv_timeout(WAIT)
                .expect("queued callback was released");
        }
        updates.send(job.clone()).unwrap();
    }));

    let enqueue_queue = Arc::clone(&queue);
    let enqueue = thread::spawn(move || enqueue_queue.enqueue(spec("racing")));
    queued_waiting
        .recv_timeout(WAIT)
        .expect("queued callback started");
    let started_while_observer_waited = runner_started.recv_timeout(WAIT);
    release_queued.send(()).unwrap();
    let submitted = enqueue.join().unwrap();
    assert!(
        started_while_observer_waited.is_ok(),
        "a delayed observer must not prevent the runner from starting"
    );

    let snapshots: Vec<_> = (0..3)
        .map(|_| observed.recv_timeout(WAIT).expect("job snapshot"))
        .collect();
    assert!(snapshots.iter().all(|job| job.id == submitted.id));
    assert_eq!(
        snapshots.iter().map(|job| job.status).collect::<Vec<_>>(),
        [
            GenerationJobStatus::Queued,
            GenerationJobStatus::Running,
            GenerationJobStatus::Completed,
        ]
    );
}

#[test]
fn snapshots_carry_a_strictly_increasing_per_job_update_sequence() {
    let (executor, _) = scripted(|_, _, on_update| {
        on_update(GenerationUpdate::Progress {
            step: 1,
            total_steps: 4,
        });
        on_update(GenerationUpdate::Preview {
            step: 1,
            total_steps: 4,
        });
        Ok("/outputs/done.png".to_owned())
    });
    let (mut observed, observer) = Observed::new();
    let queue = GenerationQueue::new(executor, observer);
    let submitted = queue.enqueue(spec("sequenced"));
    assert_eq!(
        serde_json::to_value(&submitted).unwrap()["updateSequence"],
        0
    );
    observed.wait_for(&submitted.id, |job| job.status.is_finished());
    let sequences: Vec<_> = observed
        .seen
        .iter()
        .filter(|job| job.id == submitted.id)
        .map(|job| {
            serde_json::to_value(job).unwrap()["updateSequence"]
                .as_u64()
                .expect("snapshot has an update sequence")
        })
        .collect();
    assert_eq!(sequences, [0, 1, 2, 3, 4]);
    assert_eq!(
        serde_json::to_value(queue.get(&submitted.id).unwrap()).unwrap()["updateSequence"],
        4
    );
}

#[test]
fn stages_are_published_until_sampling_reports_progress() {
    let (executor, _) = scripted(|_, _, on_update| {
        on_update(GenerationUpdate::Stage(GenerationStage::CheckingModel));
        on_update(GenerationUpdate::Stage(GenerationStage::LoadingModel));
        on_update(GenerationUpdate::Progress {
            step: 1,
            total_steps: 4,
        });
        Ok("/outputs/done.png".to_owned())
    });
    let (mut observed, observer) = Observed::new();
    let queue = GenerationQueue::new(executor, observer);
    let submitted = queue.enqueue(spec("staged"));
    observed.wait_for(&submitted.id, |job| job.status.is_finished());
    let stages: Vec<_> = observed
        .seen
        .iter()
        .filter(|job| job.id == submitted.id)
        .map(|job| serde_json::to_value(job).unwrap()["stage"].clone())
        .collect();
    assert_eq!(
        stages,
        [
            serde_json::Value::Null,
            serde_json::Value::Null,
            "checking_model".into(),
            "loading_model".into(),
            serde_json::Value::Null,
            serde_json::Value::Null,
        ]
    );
}

#[test]
fn observes_progress_before_a_concurrent_cancellation_request() {
    let (progress_entered, progress_waiting) = mpsc::channel();
    let (release_progress, progress_release) = mpsc::channel();
    let progress_release = Mutex::new(progress_release);
    let (release_executor, executor_release) = mpsc::channel();
    let executor_release = Mutex::new(executor_release);
    let (updates, observed) = mpsc::channel();
    let (executor, _) = scripted(move |_, cancelled, on_update| {
        on_update(GenerationUpdate::Progress {
            step: 1,
            total_steps: 4,
        });
        executor_release
            .lock()
            .unwrap()
            .recv_timeout(WAIT)
            .expect("executor was released");
        if cancelled.load(Ordering::SeqCst) {
            Err(WorkerError::Cancelled)
        } else {
            Ok("/outputs/done.png".to_owned())
        }
    });
    let queue = Arc::new(GenerationQueue::new(executor, move |job| {
        if job.status == GenerationJobStatus::Running && job.step == 1 && !job.cancel_requested {
            progress_entered.send(()).unwrap();
            progress_release
                .lock()
                .unwrap()
                .recv_timeout(WAIT)
                .expect("progress callback was released");
        }
        updates.send(job.clone()).unwrap();
    }));
    let submitted = queue.enqueue(spec("cancel-progress"));
    progress_waiting
        .recv_timeout(WAIT)
        .expect("progress callback started");

    let cancel_queue = Arc::clone(&queue);
    let id = submitted.id.clone();
    let (cancelled, cancel_result) = mpsc::channel();
    let cancel = thread::spawn(move || cancelled.send(cancel_queue.cancel(&id)).unwrap());
    let requested = cancel_result.recv_timeout(WAIT);
    release_progress.send(()).unwrap();
    release_executor.send(()).unwrap();
    cancel.join().unwrap();
    assert!(
        requested.is_ok(),
        "a delayed observer must not prevent cancellation"
    );
    assert!(requested.unwrap().unwrap().cancel_requested);

    let snapshots: Vec<_> = (0..5)
        .map(|_| observed.recv_timeout(WAIT).expect("job snapshot"))
        .collect();
    assert_eq!(
        snapshots
            .iter()
            .map(|job| job.update_sequence)
            .collect::<Vec<_>>(),
        [0, 1, 2, 3, 4]
    );
    assert_eq!(
        snapshots
            .iter()
            .filter(|job| job.status == GenerationJobStatus::Running && job.step == 1)
            .map(|job| job.cancel_requested)
            .collect::<Vec<_>>(),
        [false, true]
    );
    assert_eq!(
        snapshots.last().unwrap().status,
        GenerationJobStatus::Cancelled
    );
}

#[test]
fn observes_queued_cancellation_and_retry_in_order_with_a_delayed_observer() {
    let (release_first, first_release) = mpsc::channel();
    let first_release = Mutex::new(first_release);
    let (first_started, first_running) = mpsc::channel();
    let (queued_entered, queued_waiting) = mpsc::channel();
    let (release_queued, queued_release) = mpsc::channel();
    let queued_release = Mutex::new(queued_release);
    let (updates, observed) = mpsc::channel();
    let (executor, _) = scripted(move |job, _, _| {
        if job.spec.prompt == "first" {
            first_started.send(()).unwrap();
            first_release
                .lock()
                .unwrap()
                .recv_timeout(WAIT)
                .expect("first job was released");
        }
        Ok("/outputs/done.png".to_owned())
    });
    let queue = Arc::new(GenerationQueue::new(executor, move |job| {
        if job.spec.prompt == "second"
            && job.retry_of.is_none()
            && job.status == GenerationJobStatus::Queued
        {
            queued_entered.send(()).unwrap();
            queued_release
                .lock()
                .unwrap()
                .recv_timeout(WAIT)
                .expect("queued callback was released");
        }
        updates.send(job.clone()).unwrap();
    }));
    queue.enqueue(spec("first"));
    first_running.recv_timeout(WAIT).expect("first job started");

    let enqueue_queue = Arc::clone(&queue);
    let enqueue = thread::spawn(move || enqueue_queue.enqueue(spec("second")));
    queued_waiting
        .recv_timeout(WAIT)
        .expect("second queued callback started");
    let second = queue
        .list()
        .into_iter()
        .find(|job| job.spec.prompt == "second")
        .unwrap();
    let cancel_queue = Arc::clone(&queue);
    let id = second.id.clone();
    let (cancelled, cancel_result) = mpsc::channel();
    let cancel = thread::spawn(move || cancelled.send(cancel_queue.cancel(&id)).unwrap());
    let requested = cancel_result.recv_timeout(WAIT);
    release_queued.send(()).unwrap();
    enqueue.join().unwrap();
    cancel.join().unwrap();
    assert!(
        requested.is_ok(),
        "a delayed observer must not prevent queued cancellation"
    );
    assert_eq!(
        requested.unwrap().unwrap().status,
        GenerationJobStatus::Cancelled
    );

    let mut second_updates = Vec::new();
    while second_updates.len() < 2 {
        let snapshot = observed.recv_timeout(WAIT).expect("job snapshot");
        if snapshot.id == second.id {
            second_updates.push((snapshot.status, snapshot.update_sequence));
        }
    }
    let retried = queue.retry(&second.id).unwrap();
    assert_eq!(retried.retry_of.as_deref(), Some(second.id.as_str()));
    release_first.send(()).unwrap();
    let mut retry_updates = Vec::new();
    loop {
        let snapshot = observed.recv_timeout(WAIT).expect("retry snapshot");
        if snapshot.id == retried.id {
            retry_updates.push((snapshot.status, snapshot.update_sequence));
            if snapshot.status.is_finished() {
                break;
            }
        }
    }
    assert_eq!(
        second_updates,
        [
            (GenerationJobStatus::Queued, 0),
            (GenerationJobStatus::Cancelled, 1),
        ]
    );
    assert_eq!(
        retry_updates,
        [
            (GenerationJobStatus::Queued, 0),
            (GenerationJobStatus::Running, 1),
            (GenerationJobStatus::Completed, 2),
        ]
    );
}

#[test]
fn cancelling_a_queued_job_skips_it_without_running() {
    let gate = Arc::new(AtomicBool::new(false));
    let release = Arc::clone(&gate);
    let (executor, order) = scripted(move |_, _, _| {
        while !gate.load(Ordering::SeqCst) {
            thread::sleep(Duration::from_millis(5));
        }
        Ok("/outputs/done.png".to_owned())
    });
    let (mut observed, observer) = Observed::new();
    let queue = GenerationQueue::new(executor, observer);
    let first = queue.enqueue(spec("first"));
    let second = queue.enqueue(spec("second"));
    let third = queue.enqueue(spec("third"));
    observed.wait_for(&first.id, |job| job.status == GenerationJobStatus::Running);

    let cancelled = queue.cancel(&second.id).unwrap();
    assert_eq!(cancelled.status, GenerationJobStatus::Cancelled);
    release.store(true, Ordering::SeqCst);
    observed.wait_for(&third.id, |job| {
        job.status == GenerationJobStatus::Completed
    });
    assert_eq!(*order.lock().unwrap(), ["first", "third"]);
    assert_eq!(
        observed.statuses(&second.id),
        [GenerationJobStatus::Queued, GenerationJobStatus::Cancelled]
    );
    assert_eq!(
        queue.cancel(&second.id),
        Err(QueueError::NotCancellable(second.id.clone()))
    );
}

#[test]
fn cancelling_the_running_job_stops_the_worker_and_continues_with_the_next_job() {
    let queue_executor = SupervisorExecutor::new("slow", None);
    let (mut observed, observer) = Observed::new();
    let queue = GenerationQueue::new(queue_executor, observer);
    let mut long = spec("long");
    long.steps = 200;
    let running = queue.enqueue(long);
    let next = queue.enqueue(spec("next"));
    observed.wait_for(&running.id, |job| job.step >= 2);

    let requested = queue.cancel(&running.id).unwrap();
    assert_eq!(requested.status, GenerationJobStatus::Running);
    assert!(requested.cancel_requested);
    let cancelled = observed.wait_for(&running.id, |job| job.status.is_finished());
    assert_eq!(cancelled.status, GenerationJobStatus::Cancelled);
    assert!(cancelled.failure.is_none());
    assert!(cancelled.step < 200);

    let completed = observed.wait_for(&next.id, |job| job.status.is_finished());
    assert_eq!(completed.status, GenerationJobStatus::Completed);
    assert_eq!(completed.step, completed.total_steps);
}

#[test]
fn a_worker_crash_mid_generation_fails_the_job_and_retry_recovers_with_the_same_settings() {
    let marker = artifact("marker");
    let (mut observed, observer) = Observed::new();
    let queue = GenerationQueue::new(
        SupervisorExecutor::new("crash-mid-job-once", Some(marker.clone())),
        observer,
    );
    let mut original = spec("crash");
    original.seed = 1234;
    let crashed = queue.enqueue(original.clone());
    let failed = observed.wait_for(&crashed.id, |job| job.status.is_finished());
    assert_eq!(failed.status, GenerationJobStatus::Failed);
    assert_eq!(failed.step, 1, "progress before the crash is preserved");
    let failure = failed.failure.unwrap();
    assert_eq!(failure.code, "worker_crashed");
    assert!(failure.recovery.contains("Retry"));
    assert!(
        failure.details.contains("crashed mid-generation"),
        "crash details must include the worker's final stderr: {}",
        failure.details
    );

    let retried = queue.retry(&crashed.id).unwrap();
    assert_eq!(retried.retry_of.as_deref(), Some(crashed.id.as_str()));
    assert_eq!(retried.spec, original);
    let recovered = observed.wait_for(&retried.id, |job| job.status.is_finished());
    assert_eq!(recovered.status, GenerationJobStatus::Completed);
    assert!(recovered.preview_step.is_some());
    assert_eq!(
        std::fs::read_to_string(&marker).unwrap().lines().count(),
        2,
        "retry starts a fresh worker"
    );
    std::fs::remove_file(marker).unwrap();
}

#[test]
fn only_finished_unsuccessful_jobs_can_be_retried() {
    let (executor, _) = scripted(|_, _, _| Ok("/outputs/done.png".to_owned()));
    let (mut observed, observer) = Observed::new();
    let queue = GenerationQueue::new(executor, observer);
    let job = queue.enqueue(spec("done"));
    observed.wait_for(&job.id, |job| job.status == GenerationJobStatus::Completed);
    assert_eq!(
        queue.retry(&job.id),
        Err(QueueError::NotRetryable(job.id.clone()))
    );
    assert_eq!(
        queue.retry("missing"),
        Err(QueueError::UnknownJob("missing".to_owned()))
    );
    assert_eq!(
        queue.cancel("missing"),
        Err(QueueError::UnknownJob("missing".to_owned()))
    );
    assert_eq!(
        queue.get(&job.id).unwrap().status,
        GenerationJobStatus::Completed
    );
    assert_eq!(queue.list().len(), 1);
}

#[test]
fn records_preview_steps_as_they_arrive() {
    let (executor, _) = scripted(|_, _, on_update| {
        on_update(GenerationUpdate::Progress {
            step: 1,
            total_steps: 2,
        });
        on_update(GenerationUpdate::Preview {
            step: 1,
            total_steps: 2,
        });
        Ok("/outputs/preview.png".to_owned())
    });
    let (mut observed, observer) = Observed::new();
    let queue = GenerationQueue::new(executor, observer);
    let job = queue.enqueue(spec("preview"));
    observed.wait_for(&job.id, |job| job.preview_step == Some(1));
    observed.wait_for(&job.id, |job| job.status == GenerationJobStatus::Completed);
}

#[test]
fn explains_worker_errors_with_actionable_recovery() {
    let cases = [
        (
            WorkerError::Configuration("worker executable was not found".to_owned()),
            "runtime_unavailable",
        ),
        (
            WorkerError::WorkerExited(" with status 9".to_owned()),
            "worker_crashed",
        ),
        (
            WorkerError::JobFailed {
                code: "out_of_memory".to_owned(),
                message: "inference ran out of memory".to_owned(),
            },
            "out_of_memory",
        ),
        (
            WorkerError::JobFailed {
                code: "inference_failed".to_owned(),
                message: "generate_image failed".to_owned(),
            },
            "generation_failed",
        ),
        (
            WorkerError::JobFailed {
                code: "model_load_failed".to_owned(),
                message: "new_sd_ctx failed".to_owned(),
            },
            "model_load_failed",
        ),
        (WorkerError::Timeout(String::new()), "timed_out"),
        (
            WorkerError::Protocol("bad frame".to_owned()),
            "runtime_error",
        ),
        (
            WorkerError::UnsupportedProtocol("9.0".to_owned()),
            "runtime_error",
        ),
        (
            WorkerError::BackendMismatch {
                expected: "metal".to_owned(),
                actual: "cuda".to_owned(),
            },
            "runtime_error",
        ),
        (WorkerError::Io("broken pipe".to_owned()), "runtime_error"),
    ];
    for (error, code) in cases {
        let failure = GenerationFailure::from_worker_error(&error).unwrap();
        assert_eq!(failure.code, code);
        assert!(!failure.message.is_empty() && !failure.recovery.is_empty());
        assert_eq!(failure.details, error.to_string());
    }
    let oom = GenerationFailure::from_worker_error(&WorkerError::JobFailed {
        code: "out_of_memory".to_owned(),
        message: String::new(),
    })
    .unwrap();
    assert!(oom.recovery.contains("smaller image size"));
    let load = GenerationFailure::from_worker_error(&WorkerError::JobFailed {
        code: "model_load_failed".to_owned(),
        message: String::new(),
    })
    .unwrap();
    assert!(load.message.contains("couldn't load this model file"));
    assert!(load.recovery.contains("another model"));
    assert_eq!(
        GenerationFailure::from_worker_error(&WorkerError::Cancelled),
        None
    );
}

#[test]
fn inpainting_specs_default_to_whole_image_and_carry_an_around_mask_region() {
    let legacy: InpaintingSpec = serde_json::from_value(serde_json::json!({
        "maskSha256": "a".repeat(64),
        "feather": 8,
        "placement": "inside",
    }))
    .unwrap();
    assert_eq!(legacy.area, InpaintArea::WholeImage);
    assert_eq!(legacy.region, None);
    assert!(serde_json::to_value(&legacy)
        .unwrap()
        .get("region")
        .is_none());

    let region = InpaintRegion {
        x: 583,
        y: 56,
        width: 405,
        height: 405,
        source_width: 1080,
        source_height: 1920,
    };
    let around = InpaintingSpec {
        area: InpaintArea::AroundMask,
        region: Some(region),
        ..legacy
    };
    let json = serde_json::to_value(&around).unwrap();
    assert_eq!(json["area"], "around_mask");
    assert_eq!(json["region"]["sourceHeight"], 1920);
    assert_eq!(
        serde_json::from_value::<InpaintingSpec>(json).unwrap(),
        around
    );
}
