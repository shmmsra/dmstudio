use dmstudio_worker::protocol::{
    read_frame, write_frame, WorkerCommand, WorkerEvent, WorkerEventKind, WorkerRequest,
    MAX_FRAME_BYTES, PROTOCOL_VERSION,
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
            ..
        }
    ));
}
