use dmstudio_worker::inpaint::InpaintRegion;
use dmstudio_worker::protocol::{
    read_frame, validate_image_to_image, validate_loras, validate_mask, validate_model_files,
    write_frame, ComponentSlot, FeatherPlacement, MaskedContent, ModelComponent, Sampler,
    SamplingOptions, Scheduler, WorkerCommand, WorkerEvent, WorkerEventKind, WorkerImageInput,
    WorkerLora, WorkerMaskInput, WorkerRequest, IMAGE_TO_IMAGE_CAPABILITY,
    IMAGE_TO_IMAGE_LORA_CAPABILITY, INPAINTING_CAPABILITY, INPAINTING_FILL_CAPABILITY,
    INPAINTING_LORA_CAPABILITY, INPAINTING_REGION_CAPABILITY, MAX_FRAME_BYTES, MAX_INPAINT_FEATHER,
    MAX_SOURCE_IMAGE_BYTES, PROTOCOL_VERSION,
};
use std::io::Cursor;

#[test]
fn reference_image_is_a_distinct_strengthless_content_addressed_request() {
    use dmstudio_worker::protocol::{validate_reference_image, WorkerReferenceImage};
    let hash = "c".repeat(64);
    let image = WorkerReferenceImage {
        path: format!("/app-data/generation-sources/{hash}.png"),
        sha256: hash,
    };
    assert!(validate_reference_image(&image).is_ok());
    assert!(validate_reference_image(&WorkerReferenceImage {
        path: "/tmp/other.png".into(),
        ..image.clone()
    })
    .is_err());
    let generation = WorkerCommand::Generate {
        job_id: "job-reference".into(),
        model_path: "/m".into(),
        output_path: "/o".into(),
        prompt: "change the kite to blue".into(),
        width: 512,
        height: 512,
        steps: 8,
        seed: 42,
        offload_to_cpu: false,
        sampling: SamplingOptions::default(),
        preview_path: None,
        components: Vec::new(),
    };
    let command = WorkerCommand::GenerateWithReference {
        generation: Box::new(generation),
        image,
    };
    let value = serde_json::to_value(&command).unwrap();
    assert_eq!(value["type"], "generate_with_reference");
    assert!(value["image"].get("strength").is_none());
    assert_eq!(
        serde_json::from_value::<WorkerCommand>(value).unwrap(),
        command
    );
}

fn adapter() -> WorkerLora {
    WorkerLora {
        path: "/models/adapter.safetensors".to_owned(),
        sha256: "a".repeat(64),
        weight: 1.0,
    }
}

#[test]
fn lora_requests_use_a_distinct_command_and_validate_identities_and_weights() {
    let generation = WorkerCommand::Generate {
        job_id: "job-lora".to_owned(),
        model_path: "/m".to_owned(),
        output_path: "/o".to_owned(),
        prompt: "test".to_owned(),
        width: 64,
        height: 64,
        steps: 1,
        seed: 1,
        offload_to_cpu: false,
        sampling: SamplingOptions::default(),
        preview_path: None,
        components: Vec::new(),
    };
    let command = WorkerCommand::GenerateWithLoras {
        generation: Box::new(generation),
        loras: vec![adapter()],
    };
    let value = serde_json::to_value(&command).unwrap();
    assert_eq!(value["type"], "generate_with_loras");
    assert_eq!(value["generation"]["type"], "generate");
    assert_eq!(
        serde_json::from_value::<WorkerCommand>(value).unwrap(),
        command
    );

    assert!(validate_loras(&[adapter()]).is_ok());
    assert!(validate_loras(&[WorkerLora {
        path: format!("/managed/sha256/aa/{}", "a".repeat(64)),
        ..adapter()
    }])
    .is_ok());
    for weight in [-2.0, 0.0, 2.0] {
        assert!(validate_loras(&[WorkerLora {
            weight,
            ..adapter()
        }])
        .is_ok());
    }
    for weight in [f32::NAN, f32::INFINITY, -2.01, 2.01] {
        assert!(validate_loras(&[WorkerLora {
            weight,
            ..adapter()
        }])
        .is_err());
    }
    assert!(validate_loras(&[adapter(), adapter()]).is_err());
    assert!(validate_loras(&[WorkerLora {
        path: "/models/adapter.gguf".to_owned(),
        ..adapter()
    }])
    .is_err());
    assert!(validate_loras(&[WorkerLora {
        sha256: "not-a-hash".to_owned(),
        ..adapter()
    }])
    .is_err());
    assert!(validate_loras(&[]).is_err());
    assert!(validate_loras(&vec![adapter(); 9]).is_err());
}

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
            components: Vec::new(),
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
fn image_to_image_command_binds_a_content_addressed_png_and_valid_strength() {
    let sha256 = "a".repeat(64);
    let image = WorkerImageInput {
        path: format!("/app-data/generation-sources/{sha256}.png"),
        sha256: sha256.clone(),
        strength: 0.75,
    };
    assert!(validate_image_to_image(&image).is_ok());
    assert_eq!(IMAGE_TO_IMAGE_CAPABILITY, "image_to_image_v1");
    assert_eq!(MAX_SOURCE_IMAGE_BYTES, 64 * 1024 * 1024);

    for strength in [f32::NAN, f32::INFINITY, 0.049, 1.01] {
        assert!(validate_image_to_image(&WorkerImageInput {
            strength,
            ..image.clone()
        })
        .is_err());
    }
    assert!(validate_image_to_image(&WorkerImageInput {
        sha256: "not-a-hash".to_owned(),
        ..image.clone()
    })
    .is_err());
    assert!(validate_image_to_image(&WorkerImageInput {
        path: "/tmp/source.png".to_owned(),
        ..image.clone()
    })
    .is_err());

    let generation = WorkerCommand::Generate {
        job_id: "job-img2img".to_owned(),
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
        components: Vec::new(),
    };
    let command = WorkerCommand::GenerateWithImage {
        generation: Box::new(generation),
        image: image.clone(),
    };
    let request = WorkerRequest {
        protocol_version: PROTOCOL_VERSION.to_owned(),
        request_id: 8,
        command,
    };
    let mut bytes = Vec::new();
    write_frame(&mut bytes, &request).unwrap();
    let decoded: WorkerRequest = read_frame(&mut Cursor::new(bytes)).unwrap();
    assert_eq!(decoded, request);
}

#[test]
fn inpainting_uses_a_distinct_command_and_validated_mask_snapshot() {
    let sha256 = "b".repeat(64);
    let mask = WorkerMaskInput {
        path: format!("/app-data/generation-masks/{sha256}.png"),
        sha256: sha256.clone(),
        feather: 12,
        placement: FeatherPlacement::AcrossBoundary,
        region: None,
        content: MaskedContent::Original,
    };
    assert_eq!(INPAINTING_CAPABILITY, "inpainting_v1");
    assert_eq!(INPAINTING_FILL_CAPABILITY, "inpainting_fill_v1");
    // Original content is the default and is omitted so older workers accept it.
    assert!(serde_json::to_value(&mask)
        .unwrap()
        .get("content")
        .is_none());
    let filled = WorkerMaskInput {
        content: MaskedContent::Surroundings,
        ..mask.clone()
    };
    let value = serde_json::to_value(&filled).unwrap();
    assert_eq!(value["content"], "surroundings");
    assert_eq!(
        serde_json::from_value::<WorkerMaskInput>(value).unwrap(),
        filled
    );
    assert!(validate_mask(&mask).is_ok());
    assert!(validate_mask(&WorkerMaskInput {
        feather: MAX_INPAINT_FEATHER + 1,
        ..mask.clone()
    })
    .is_err());
    assert!(validate_mask(&WorkerMaskInput {
        sha256: "not-a-hash".to_owned(),
        ..mask.clone()
    })
    .is_err());
    assert!(validate_mask(&WorkerMaskInput {
        path: "/tmp/mask.png".to_owned(),
        ..mask.clone()
    })
    .is_err());
    assert_eq!(INPAINTING_REGION_CAPABILITY, "inpainting_region_v1");
    let region = InpaintRegion {
        x: 10,
        y: 20,
        width: 100,
        height: 100,
        source_width: 110,
        source_height: 120,
    };
    let around = WorkerMaskInput {
        region: Some(region),
        ..mask.clone()
    };
    assert!(validate_mask(&around).is_ok());
    assert_eq!(
        serde_json::to_value(&around).unwrap()["region"]["sourceWidth"],
        110
    );
    assert!(serde_json::to_value(&mask).unwrap().get("region").is_none());
    assert!(validate_mask(&WorkerMaskInput {
        region: Some(InpaintRegion {
            width: 101,
            ..region
        }),
        ..mask.clone()
    })
    .is_err());
    let image = WorkerImageInput {
        path: format!("/app-data/generation-sources/{}.png", "a".repeat(64)),
        sha256: "a".repeat(64),
        strength: 0.75,
    };
    let generation = WorkerCommand::Generate {
        job_id: "job-inpaint".to_owned(),
        model_path: "/models/inpaint.safetensors".to_owned(),
        output_path: "/output/image.ppm".to_owned(),
        prompt: "a red kite".to_owned(),
        width: 512,
        height: 512,
        steps: 20,
        seed: 42,
        offload_to_cpu: false,
        sampling: SamplingOptions::default(),
        preview_path: None,
        components: Vec::new(),
    };
    let command = WorkerCommand::GenerateWithMask {
        generation: Box::new(generation),
        image,
        mask,
    };
    let value = serde_json::to_value(&command).unwrap();
    assert_eq!(value["type"], "generate_with_mask");
    assert_eq!(value["mask"]["placement"], "across_boundary");
    assert_eq!(value["mask"]["sha256"], sha256);
    assert_eq!(
        serde_json::from_value::<WorkerCommand>(value).unwrap(),
        command
    );
}

#[test]
fn combined_requests_use_a_distinct_command_for_the_source_and_adapters() {
    assert_eq!(IMAGE_TO_IMAGE_LORA_CAPABILITY, "image_to_image_lora_v1");
    let generation = WorkerCommand::Generate {
        job_id: "job-combined".to_owned(),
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
        components: Vec::new(),
    };
    let sha256 = "b".repeat(64);
    let image = WorkerImageInput {
        path: format!("/app-data/generation-sources/{sha256}.png"),
        sha256,
        strength: 0.65,
    };
    let encoded = serde_json::json!({
        "type": "generate_with_image_and_loras",
        "generation": generation,
        "image": image,
        "loras": [adapter()],
    });
    let decoded: WorkerCommand =
        serde_json::from_value(encoded.clone()).expect("combined command is supported");
    assert_eq!(serde_json::to_value(decoded).unwrap(), encoded);
}

#[test]
fn masked_adapter_requests_have_a_distinct_command_with_all_inputs() {
    assert_eq!(INPAINTING_LORA_CAPABILITY, "inpainting_lora_v1");
    let encoded = serde_json::json!({
        "type": "generate_with_mask_and_loras",
        "generation": {
            "type": "generate",
            "job_id": "job-masked-lora",
            "model_path": "/models/inpaint.safetensors",
            "output_path": "/output/image.ppm",
            "prompt": "a red kite",
            "width": 512,
            "height": 512,
            "steps": 20,
            "seed": 42,
            "offload_to_cpu": false
        },
        "image": {
            "path": format!("/sources/{}.png", "b".repeat(64)),
            "sha256": "b".repeat(64),
            "strength": 0.5
        },
        "mask": {
            "path": format!("/masks/{}.png", "c".repeat(64)),
            "sha256": "c".repeat(64),
            "feather": 12,
            "placement": "inside",
            "content": "surroundings"
        },
        "loras": [adapter()]
    });
    let decoded: WorkerCommand =
        serde_json::from_value(encoded.clone()).expect("masked LoRA command is supported");
    assert_eq!(serde_json::to_value(decoded).unwrap(), encoded);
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
            ref components,
            ..
        } if sampling.is_default() && components.is_empty()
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
                flow_shift: Some(3.0),
                sigmas: Some(vec![1.0, 0.875, 0.5, 0.0]),
            },
            preview_path: Some("/output/image.preview.ppm".to_owned()),
            components: Vec::new(),
        },
    };
    let json = serde_json::to_value(&request).unwrap();
    let command = &json["command"];
    assert_eq!(command["negative_prompt"], "blurry");
    assert_eq!(command["cfg_scale"], 6.5);
    assert_eq!(command["sampler"], "dpmpp2m");
    assert_eq!(command["scheduler"], "karras");
    assert_eq!(command["flow_shift"], 3.0);
    assert_eq!(command["sigmas"], serde_json::json!([1.0, 0.875, 0.5, 0.0]));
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
        components: Vec::new(),
    };
    let json = serde_json::to_value(&request).unwrap();
    for field in [
        "negative_prompt",
        "cfg_scale",
        "sampler",
        "scheduler",
        "flow_shift",
        "sigmas",
        "preview_path",
        "components",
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
    assert_eq!(Scheduler::Flux.runtime_name(), "flux");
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

fn flux_components() -> Vec<ModelComponent> {
    [
        (ComponentSlot::DiffusionModel, "/models/flux.gguf"),
        (ComponentSlot::ClipL, "/models/clip_l.safetensors"),
        (ComponentSlot::T5xxl, "/models/t5xxl.safetensors"),
        (ComponentSlot::Vae, "/models/ae.safetensors"),
    ]
    .into_iter()
    .map(|(slot, path)| ModelComponent {
        slot,
        path: path.to_owned(),
    })
    .collect()
}

#[test]
fn round_trips_multi_file_requests_with_role_specific_components_and_no_model_path() {
    let request = WorkerRequest {
        protocol_version: PROTOCOL_VERSION.to_owned(),
        request_id: 4,
        command: WorkerCommand::Generate {
            job_id: "job-3".to_owned(),
            model_path: String::new(),
            output_path: "/output/image.ppm".to_owned(),
            prompt: "a red kite".to_owned(),
            width: 1024,
            height: 1024,
            steps: 4,
            seed: 9,
            offload_to_cpu: false,
            sampling: SamplingOptions::default(),
            preview_path: None,
            components: flux_components(),
        },
    };
    let json = serde_json::to_value(&request).unwrap();
    let command = &json["command"];
    assert!(command.get("model_path").is_none());
    let slots = command["components"]
        .as_array()
        .unwrap()
        .iter()
        .map(|component| component["slot"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(slots, ["diffusion_model", "clip_l", "t5xxl", "vae"]);
    assert_eq!(
        command["components"][2]["path"],
        "/models/t5xxl.safetensors"
    );

    let mut bytes = Vec::new();
    write_frame(&mut bytes, &request).unwrap();
    let decoded: WorkerRequest = read_frame(&mut Cursor::new(bytes)).unwrap();
    assert_eq!(decoded, request);
}

#[test]
fn component_slot_wire_names_match_the_native_bridge_slot_names() {
    for slot in [
        ComponentSlot::DiffusionModel,
        ComponentSlot::ClipL,
        ComponentSlot::T5xxl,
        ComponentSlot::Vae,
        ComponentSlot::Llm,
        ComponentSlot::LlmVision,
        ComponentSlot::Tokenizer,
    ] {
        assert_eq!(serde_json::to_value(slot).unwrap(), slot.runtime_name());
    }
}

#[test]
fn rejects_unknown_component_slots() {
    let json = br#"{"protocol_version":"1.0","request_id":1,"command":{"type":"generate",
        "job_id":"j","output_path":"/o","prompt":"p","width":512,"height":512,"steps":4,
        "seed":1,"components":[{"slot":"clip_g","path":"/m"}]}}"#;
    assert!(serde_json::from_slice::<WorkerRequest>(json).is_err());
}

#[test]
fn model_files_are_either_one_checkpoint_or_a_complete_component_set() {
    assert!(validate_model_files("/models/sd15.safetensors", &[]).is_ok());
    assert!(validate_model_files("", &flux_components()).is_ok());

    assert!(validate_model_files("", &[]).is_err());
    assert!(validate_model_files("/models/sd15.safetensors", &flux_components()).is_err());

    let mut duplicate = flux_components();
    duplicate[1].slot = ComponentSlot::T5xxl;
    assert!(validate_model_files("", &duplicate).is_err());

    let mut empty_path = flux_components();
    empty_path[3].path.clear();
    assert!(validate_model_files("", &empty_path).is_err());

    let without_diffusion_model = flux_components()[1..].to_vec();
    assert!(validate_model_files("", &without_diffusion_model).is_err());

    let mut tokenizer_assignment = flux_components();
    tokenizer_assignment.push(ModelComponent {
        slot: ComponentSlot::Tokenizer,
        path: "main=/models/tokenizer.json,clip-l=/models/other.json".into(),
    });
    assert!(validate_model_files("", &tokenizer_assignment).is_err());
}
