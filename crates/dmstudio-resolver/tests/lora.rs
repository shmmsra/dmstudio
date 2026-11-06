use dmstudio_resolver::{
    assess_lora_compatibility, detect_lora_safetensors_header, Architecture, LoraCompatibility,
    LoraDetectionOutcome,
};
use serde_json::{json, Map, Value};

fn header(tensors: &[(&str, &[u64])], metadata: &[(&str, &str)]) -> Vec<u8> {
    let mut entries = Map::new();
    if !metadata.is_empty() {
        entries.insert(
            "__metadata__".to_owned(),
            Value::Object(
                metadata
                    .iter()
                    .map(|(key, value)| ((*key).to_owned(), json!(value)))
                    .collect(),
            ),
        );
    }
    for (name, shape) in tensors {
        entries.insert(
            (*name).to_owned(),
            json!({"dtype":"F16", "shape":shape, "data_offsets":[0,0]}),
        );
    }
    let json = serde_json::to_vec(&entries).unwrap();
    let mut framed = (json.len() as u64).to_le_bytes().to_vec();
    framed.extend(json);
    framed
}

fn detected(bytes: &[u8]) -> dmstudio_resolver::LoraDetection {
    let outcome = detect_lora_safetensors_header("adapter.safetensors", bytes);
    match outcome {
        LoraDetectionOutcome::Detected(detection) => detection,
        other => panic!("expected an adapter, got {other:?}"),
    }
}

#[test]
fn recognizes_adapter_pairs_and_conservative_family_signatures() {
    for (down, up, shape, expected) in [
        (
            "lora_unet_input_blocks_1_1_attn2_to_k.lora_down.weight",
            "lora_unet_input_blocks_1_1_attn2_to_k.lora_up.weight",
            &[8, 768][..],
            Architecture::StableDiffusion15,
        ),
        (
            "lora_unet_input_blocks_4_1_attn2_to_k.lora_down.weight",
            "lora_unet_input_blocks_4_1_attn2_to_k.lora_up.weight",
            &[8, 2048][..],
            Architecture::StableDiffusionXl,
        ),
        (
            "lora_unet_double_blocks_0_img_attn_qkv.lora_down.weight",
            "lora_unet_double_blocks_0_img_attn_qkv.lora_up.weight",
            &[8, 3072][..],
            Architecture::Flux1,
        ),
    ] {
        let value = detected(&header(&[(down, shape), (up, &[320, 8])], &[]));
        assert_eq!(value.family, Some(expected.clone()));
        assert!(!value.evidence.is_empty());
        assert_eq!(
            assess_lora_compatibility(value.family.as_ref(), &expected),
            LoraCompatibility::FamilyMatch
        );
    }
}

#[test]
fn unknown_conflicting_or_variant_metadata_does_not_assert_a_family() {
    let text_encoder_only = header(
        &[
            ("lora_te_layer.lora_down.weight", &[8, 768]),
            ("lora_te_layer.lora_up.weight", &[768, 8]),
        ],
        &[("modelspec.architecture", "stable-diffusion-v1/lora")],
    );
    assert_eq!(detected(&text_encoder_only).family, None);

    let conflicting = header(
        &[
            ("lora_unet_a_attn2_to_k.lora_down.weight", &[8, 768]),
            ("lora_unet_a_attn2_to_k.lora_up.weight", &[320, 8]),
            ("lora_unet_b_attn2_to_k.lora_down.weight", &[8, 2048]),
            ("lora_unet_b_attn2_to_k.lora_up.weight", &[320, 8]),
        ],
        &[],
    );
    assert_eq!(detected(&conflicting).family, None);

    let conflicting_variant = header(
        &[
            ("lora_unet_a_attn2_to_k.lora_down.weight", &[8, 2048]),
            ("lora_unet_a_attn2_to_k.lora_up.weight", &[320, 8]),
        ],
        &[
            ("ss_base_model_version", "sdxl_base_v0-9"),
            ("modelspec.architecture", "stable-diffusion-xl-v1-base/lora"),
        ],
    );
    assert_eq!(detected(&conflicting_variant).family, None);
    assert_eq!(
        assess_lora_compatibility(None, &Architecture::StableDiffusionXl),
        LoraCompatibility::Unknown
    );
    assert_eq!(
        assess_lora_compatibility(
            Some(&Architecture::StableDiffusion15),
            &Architecture::StableDiffusionXl
        ),
        LoraCompatibility::Mismatch
    );
}

#[test]
fn rejects_truncated_headers_unsafe_names_and_non_adapter_files() {
    let complete = header(
        &[
            ("lora_unet_a.lora_down.weight", &[8, 768]),
            ("lora_unet_a.lora_up.weight", &[320, 8]),
        ],
        &[],
    );
    assert!(matches!(
        detect_lora_safetensors_header("adapter.safetensors", &complete[..10]),
        LoraDetectionOutcome::Unsupported(_)
    ));
    assert!(matches!(
        detect_lora_safetensors_header("adapter.gguf", &complete),
        LoraDetectionOutcome::Unsupported(_)
    ));
    assert!(matches!(
        detect_lora_safetensors_header(
            "model.safetensors",
            &header(&[("model.weight", &[8, 8])], &[])
        ),
        LoraDetectionOutcome::NotLora
    ));
    assert!(matches!(
        detect_lora_safetensors_header(
            "incomplete.safetensors",
            &header(&[("lora_unet_a.lora_down.weight", &[8, 8])], &[])
        ),
        LoraDetectionOutcome::NotLora
    ));
}
