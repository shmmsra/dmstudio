use dmstudio_resolver::{
    detect_safetensors_header, detect_tensor_signatures, DetectionOutcome, FileFormat,
    ResolverResponse, TensorSignature,
};
use std::fs;
use std::path::Path;

fn fixture(name: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    fs::read(path).expect("fixture should be readable")
}

fn safetensors_header(json: &[u8]) -> Vec<u8> {
    let mut bytes = (json.len() as u64).to_le_bytes().to_vec();
    bytes.extend_from_slice(json);
    bytes
}

#[test]
fn detects_supported_architectures_from_tensor_signatures_not_filenames() {
    for (fixture_name, architecture) in [
        ("sd15.header.json", "stable-diffusion-1.5"),
        ("sdxl.header.json", "stable-diffusion-xl"),
        ("sdxl-real.header.json", "stable-diffusion-xl"),
        ("flux1.header.json", "flux.1"),
    ] {
        let input = safetensors_header(&fixture(fixture_name));
        for file_name in [fixture_name, "misleading-renamed-file.bin"] {
            let outcome = detect_safetensors_header(file_name, &input);
            let DetectionOutcome::Detected(detection) = outcome else {
                panic!("expected a detection for {fixture_name}: {outcome:?}");
            };
            assert_eq!(detection.architecture.as_str(), architecture);
            assert_eq!(detection.format, FileFormat::SafeTensors);
            assert!(!detection.evidence.is_empty());
            assert_eq!(detection.confidence.as_str(), "high");
        }
    }
}

#[test]
fn abstains_on_partial_or_conflicting_architecture_evidence() {
    let partial = safetensors_header(&fixture("partial.header.json"));
    assert!(matches!(
        detect_safetensors_header("anything.safetensors", &partial),
        DetectionOutcome::Ambiguous(_)
    ));

    let conflicting = safetensors_header(&fixture("ambiguous.header.json"));
    assert!(matches!(
        detect_safetensors_header("anything.safetensors", &conflicting),
        DetectionOutcome::Ambiguous(_)
    ));
}

#[test]
fn rejects_malformed_headers_and_pickle_based_checkpoints_without_loading_them() {
    let malformed = safetensors_header(&fixture("malformed.header.json"));
    assert!(matches!(
        detect_safetensors_header("broken.safetensors", &malformed),
        DetectionOutcome::Unsupported(_)
    ));

    let invalid_tensor = safetensors_header(br#"{"tensor":{"dtype":"F16","data_offsets":[0,1]}}"#);
    assert!(matches!(
        detect_safetensors_header("invalid-tensor.safetensors", &invalid_tensor),
        DetectionOutcome::Unsupported(_)
    ));

    for name in ["legacy.ckpt", "legacy.pt"] {
        let outcome = detect_safetensors_header(name, b"not a safetensors header");
        let DetectionOutcome::Unsupported(reason) = outcome else {
            panic!("pickle-based inputs must be rejected: {outcome:?}");
        };
        assert!(reason.reason.contains("pickle"));
    }

    let normalized_pickle = detect_tensor_signatures(
        "legacy.pt",
        FileFormat::SafeTensors,
        &[
            TensorSignature {
                name: "model.diffusion_model.a.attn2.to_k.weight".to_owned(),
                dtype: "F16".to_owned(),
                shape: vec![320, 768],
            },
            TensorSignature {
                name: "model.diffusion_model.b.attn2.to_v.weight".to_owned(),
                dtype: "F16".to_owned(),
                shape: vec![320, 768],
            },
        ],
    );
    assert!(matches!(
        normalized_pickle,
        DetectionOutcome::Unsupported(_)
    ));
}

#[test]
fn serializes_a_versioned_language_neutral_detection_response() {
    let input = safetensors_header(&fixture("sdxl-real.header.json"));
    let DetectionOutcome::Detected(detection) = detect_safetensors_header("renamed.data", &input)
    else {
        panic!("expected a detection");
    };
    let response =
        serde_json::to_value(ResolverResponse::new(DetectionOutcome::Detected(detection)))
            .expect("response should serialize");

    assert_eq!(dmstudio_resolver::RESOLVER_API_VERSION, "1.0");
    assert_eq!(response["api_version"], "1.0");
    assert_eq!(response["status"], "detected");
    assert_eq!(response["details"]["architecture"], "stable-diffusion-xl");
    assert_eq!(response["details"]["format"], "safetensors");
    assert!(response["details"]["evidence"].is_array());
}

#[test]
fn reports_unsupported_formats_instead_of_guessing() {
    let outcome = detect_tensor_signatures(
        "quantized.gguf",
        FileFormat::Gguf,
        &[TensorSignature {
            name: "img_in.weight".to_owned(),
            dtype: "Q4_K_M".to_owned(),
            shape: vec![3072, 64],
        }],
    );
    let DetectionOutcome::Unsupported(reason) = outcome else {
        panic!("GGUF is not implemented by this prototype");
    };
    assert_eq!(reason.code, "unsupported_format");
    assert!(reason.reason.contains("not implemented"));
}

#[test]
fn reports_component_role_and_precision_when_metadata_supports_it() {
    let input = safetensors_header(&fixture("sd15.header.json"));
    let DetectionOutcome::Detected(detection) =
        detect_safetensors_header("model.safetensors", &input)
    else {
        panic!("expected a detection");
    };

    assert_eq!(detection.component_role.as_str(), "diffusion-model");
    assert_eq!(detection.precision.as_deref(), Some("float16"));
    assert_eq!(detection.quantization, None);
}
