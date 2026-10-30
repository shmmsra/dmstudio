use dmstudio_worker::protocol::{
    read_frame, write_frame, Sampler, SamplingOptions, Scheduler, WorkerCommand, WorkerEvent,
    WorkerEventKind, WorkerRequest, MAX_FRAME_BYTES, PROTOCOL_VERSION,
};
use std::io::Cursor;

#[test]
fn round_trips_versioned_worker_messages() {
    let request = WorkerRequest {
        protocol_version: PROTOCOL_VERSION.to_owned(),
        request_id: 7,
        command: WorkerCommand::Generate {
            job_id: "job-1".to_owned(),
            model_path: "/models/sd15.safetensors".to_owned(),
            output_path: "/output/image.ppm".to_owned(),
            prompt: "a red kite".to_owned(),
            width: 512,
            height: 512,
            steps: 20,
            seed: 42,
            offload_to_cpu: false,
            sampling: SamplingOptions::default(),
            preview_path: None,
        },
    };
    let mut bytes = Vec::new();
    write_frame(&mut bytes, &request).unwrap();
    let decoded: WorkerRequest = read_frame(&mut Cursor::new(bytes)).unwrap();
    assert_eq!(decoded, request);

    let event = WorkerEvent {
        protocol_version: PROTOCOL_VERSION.to_owned(),
        request_id: 7,
        event: WorkerEventKind::Progress {
            job_id: "job-1".to_owned(),
            step: 4,
            total_steps: 20,
        },
    };
    let mut bytes = Vec::new();
    write_frame(&mut bytes, &event).unwrap();
    let decoded: WorkerEvent = read_frame(&mut Cursor::new(bytes)).unwrap();
    assert_eq!(decoded, event);
}

#[test]
fn rejects_frames_larger_than_the_protocol_limit() {
    let oversized = vec![b'x'; MAX_FRAME_BYTES + 1];
    let mut input = Vec::with_capacity(4 + oversized.len());
    input.extend_from_slice(&(oversized.len() as u32).to_le_bytes());
    input.extend_from_slice(&oversized);
    assert!(read_frame::<_, WorkerRequest>(&mut Cursor::new(input)).is_err());
}

#[test]
fn rejects_truncated_frames_and_invalid_json() {
    assert!(read_frame::<_, WorkerRequest>(&mut Cursor::new([2, 0, 0])).is_err());
    let invalid = [1, 0, 0, 0, b'{'];
    assert!(read_frame::<_, WorkerRequest>(&mut Cursor::new(invalid)).is_err());
}

#[test]
fn accepts_older_generation_requests_without_the_optional_offload_field() {
    let json = br#"{
        "protocol_version":"1.0",
        "request_id":1,
        "command":{
            "type":"generate",
            "job_id":"job-1",
            "model_path":"/models/sd15.safetensors",
            "output_path":"/output/image.ppm",
            "prompt":"a red kite",
            "width":512,
            "height":512,
            "steps":20,
            "seed":42
        }
    }"#;
    let request: WorkerRequest = serde_json::from_slice(json).unwrap();

    assert!(matches!(
        request.command,
        WorkerCommand::Generate {
            offload_to_cpu: false,
            ref sampling,
            preview_path: None,
            ..
        } if sampling.is_default()
    ));
}

#[test]
fn round_trips_sampling_overrides_and_preview_requests_as_flat_fields() {
    let request = WorkerRequest {
        protocol_version: PROTOCOL_VERSION.to_owned(),
        request_id: 3,
        command: WorkerCommand::Generate {
            job_id: "job-2".to_owned(),
            model_path: "/models/sd15.safetensors".to_owned(),
            output_path: "/output/image.ppm".to_owned(),
            prompt: "a red kite".to_owned(),
            width: 512,
            height: 768,
            steps: 25,
            seed: 7,
            offload_to_cpu: false,
            sampling: SamplingOptions {
                negative_prompt: Some("blurry".to_owned()),
                cfg_scale: Some(6.5),
                sampler: Some(Sampler::Dpmpp2m),
                scheduler: Some(Scheduler::Karras),
            },
            preview_path: Some("/output/image.preview.ppm".to_owned()),
        },
    };
    let json = serde_json::to_value(&request).unwrap();
    let command = &json["command"];
    assert_eq!(command["negative_prompt"], "blurry");
    assert_eq!(command["cfg_scale"], 6.5);
    assert_eq!(command["sampler"], "dpmpp2m");
    assert_eq!(command["scheduler"], "karras");
    assert_eq!(command["preview_path"], "/output/image.preview.ppm");

    let mut bytes = Vec::new();
    write_frame(&mut bytes, &request).unwrap();
    let decoded: WorkerRequest = read_frame(&mut Cursor::new(bytes)).unwrap();
    assert_eq!(decoded, request);
}

#[test]
fn omits_default_sampling_fields_so_reference_requests_stay_unchanged() {
    let request = WorkerCommand::Generate {
        job_id: "job-1".to_owned(),
        model_path: "/m".to_owned(),
        output_path: "/o".to_owned(),
        prompt: "p".to_owned(),
        width: 512,
        height: 512,
        steps: 20,
        seed: 1,
        offload_to_cpu: false,
        sampling: SamplingOptions::default(),
        preview_path: None,
    };
    let json = serde_json::to_value(&request).unwrap();
    for field in [
        "negative_prompt",
        "cfg_scale",
        "sampler",
        "scheduler",
        "preview_path",
    ] {
        assert!(json.get(field).is_none(), "{field} should be omitted");
    }
}

#[test]
fn rejects_unknown_sampler_names() {
    let json = br#"{"protocol_version":"1.0","request_id":1,"command":{"type":"generate",
        "job_id":"j","model_path":"/m","output_path":"/o","prompt":"p","width":512,
        "height":512,"steps":20,"seed":1,"sampler":"lms"}}"#;
    assert!(serde_json::from_slice::<WorkerRequest>(json).is_err());
}

#[test]
fn maps_samplers_and_schedulers_to_pinned_runtime_names() {
    assert_eq!(Sampler::Euler.runtime_name(), "euler");
    assert_eq!(Sampler::EulerA.runtime_name(), "euler_a");
    assert_eq!(Sampler::Heun.runtime_name(), "heun");
    assert_eq!(Sampler::Dpmpp2m.runtime_name(), "dpm++2m");
    assert_eq!(Scheduler::Discrete.runtime_name(), "discrete");
    assert_eq!(Scheduler::Karras.runtime_name(), "karras");
    assert_eq!(Scheduler::Exponential.runtime_name(), "exponential");
    assert_eq!(Scheduler::SgmUniform.runtime_name(), "sgm_uniform");
}

#[test]
fn round_trips_preview_events() {
    let event = WorkerEvent {
        protocol_version: PROTOCOL_VERSION.to_owned(),
        request_id: 2,
        event: WorkerEventKind::Preview {
            job_id: "job-1".to_owned(),
            step: 3,
            total_steps: 20,
        },
    };
    let json = serde_json::to_value(&event).unwrap();
    assert_eq!(json["event"]["type"], "preview");
    let mut bytes = Vec::new();
    write_frame(&mut bytes, &event).unwrap();
    let decoded: WorkerEvent = read_frame(&mut Cursor::new(bytes)).unwrap();
    assert_eq!(decoded, event);
}
