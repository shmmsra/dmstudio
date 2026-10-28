use dmstudio_resolver::{
    detect_gguf_header, detect_safetensors_header, detect_tensor_signatures, parse_recipe,
    DetectionOutcome, FileFormat, Recipe, ResolverResponse, TensorSignature,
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

fn recipes() -> Vec<Recipe> {
    ["sd15.yaml", "sdxl.yaml", "flux1.yaml"]
        .into_iter()
        .map(|name| {
            let contents = fs::read_to_string(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("tests/fixtures/recipes")
                    .join(name),
            )
            .expect("recipe fixture should be readable");
            parse_recipe(&contents).expect("recipe fixture should validate")
        })
        .collect()
}

fn gguf_header(tensors: &[(&str, &[u64], u32)]) -> Vec<u8> {
    let mut bytes = b"GGUF".to_vec();
    bytes.extend_from_slice(&3_u32.to_le_bytes());
    bytes.extend_from_slice(&(tensors.len() as u64).to_le_bytes());
    bytes.extend_from_slice(&0_u64.to_le_bytes());
    for (name, dimensions, tensor_type) in tensors {
        bytes.extend_from_slice(&(name.len() as u64).to_le_bytes());
        bytes.extend_from_slice(name.as_bytes());
        bytes.extend_from_slice(&(dimensions.len() as u32).to_le_bytes());
        for dimension in dimensions.iter().rev() {
            bytes.extend_from_slice(&dimension.to_le_bytes());
        }
        bytes.extend_from_slice(&tensor_type.to_le_bytes());
        bytes.extend_from_slice(&0_u64.to_le_bytes());
    }
    bytes
}

fn gguf_metadata_header(
    metadata: &[(&str, u32, &[u8])],
    tensors: &[(&str, &[u64], u32)],
) -> Vec<u8> {
    let mut bytes = b"GGUF".to_vec();
    bytes.extend_from_slice(&3_u32.to_le_bytes());
    bytes.extend_from_slice(&(tensors.len() as u64).to_le_bytes());
    bytes.extend_from_slice(&(metadata.len() as u64).to_le_bytes());
    for (key, value_type, value) in metadata {
        bytes.extend_from_slice(&(key.len() as u64).to_le_bytes());
        bytes.extend_from_slice(key.as_bytes());
        bytes.extend_from_slice(&value_type.to_le_bytes());
        bytes.extend_from_slice(value);
    }
    for (name, dimensions, tensor_type) in tensors {
        bytes.extend_from_slice(&(name.len() as u64).to_le_bytes());
        bytes.extend_from_slice(name.as_bytes());
        bytes.extend_from_slice(&(dimensions.len() as u32).to_le_bytes());
        for dimension in dimensions.iter().rev() {
            bytes.extend_from_slice(&dimension.to_le_bytes());
        }
        bytes.extend_from_slice(&tensor_type.to_le_bytes());
        bytes.extend_from_slice(&0_u64.to_le_bytes());
    }
    bytes
}

#[test]
fn detects_supported_architectures_from_tensor_signatures_not_filenames() {
    let recipes = recipes();
    for (fixture_name, architecture) in [
        ("sd15.header.json", "stable-diffusion-1.5"),
        ("sdxl.header.json", "stable-diffusion-xl"),
        ("sdxl-real.header.json", "stable-diffusion-xl"),
        ("flux1.header.json", "flux.1"),
    ] {
        let input = safetensors_header(&fixture(fixture_name));
        for file_name in [fixture_name, "misleading-renamed-file.data"] {
            let outcome = detect_safetensors_header(file_name, &input, &recipes);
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
    let recipes = recipes();
    let partial = safetensors_header(&fixture("partial.header.json"));
    assert!(matches!(
        detect_safetensors_header("anything.safetensors", &partial, &recipes),
        DetectionOutcome::Ambiguous(_)
    ));

    let conflicting = safetensors_header(&fixture("ambiguous.header.json"));
    assert!(matches!(
        detect_safetensors_header("anything.safetensors", &conflicting, &recipes),
        DetectionOutcome::Ambiguous(_)
    ));
}

#[test]
fn rejects_malformed_headers_and_unsupported_checkpoint_suffixes() {
    let recipes = recipes();
    let malformed = safetensors_header(&fixture("malformed.header.json"));
    assert!(matches!(
        detect_safetensors_header("broken.safetensors", &malformed, &recipes),
        DetectionOutcome::Unsupported(_)
    ));

    let invalid_tensor = safetensors_header(br#"{"tensor":{"dtype":"F16","data_offsets":[0,1]}}"#);
    assert!(matches!(
        detect_safetensors_header("invalid-tensor.safetensors", &invalid_tensor, &recipes),
        DetectionOutcome::Unsupported(_)
    ));

    for name in ["legacy.ckpt", "legacy.pt", "legacy.bin"] {
        let outcome = detect_safetensors_header(name, b"not a safetensors header", &recipes);
        let DetectionOutcome::Unsupported(reason) = outcome else {
            panic!("unsupported checkpoint suffix must be rejected: {outcome:?}");
        };
        assert_eq!(reason.code, "unsupported_checkpoint_format");
    }

    let normalized_pickle = detect_tensor_signatures(
        "legacy.bin",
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
        &recipes,
    );
    assert!(matches!(
        normalized_pickle,
        DetectionOutcome::Unsupported(_)
    ));
}

#[test]
fn serializes_a_versioned_language_neutral_detection_response() {
    let recipes = recipes();
    let input = safetensors_header(&fixture("sdxl-real.header.json"));
    let DetectionOutcome::Detected(detection) =
        detect_safetensors_header("renamed.data", &input, &recipes)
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
fn reports_unknown_architecture_when_no_recipe_rule_matches() {
    let outcome = detect_tensor_signatures(
        "quantized.gguf",
        FileFormat::Gguf,
        &[TensorSignature {
            name: "unrecognized.weight".to_owned(),
            dtype: "Q4_K_M".to_owned(),
            shape: vec![3072, 64],
        }],
        &recipes(),
    );
    let DetectionOutcome::Unsupported(reason) = outcome else {
        panic!("unsupported signatures should not match a recipe");
    };
    assert_eq!(reason.code, "unknown_architecture");
}

#[test]
fn reports_component_role_and_precision_when_metadata_supports_it() {
    let recipes = recipes();
    let input = safetensors_header(&fixture("sd15.header.json"));
    let DetectionOutcome::Detected(detection) =
        detect_safetensors_header("model.safetensors", &input, &recipes)
    else {
        panic!("expected a detection");
    };

    assert_eq!(detection.component_role.as_str(), "diffusion-model");
    assert_eq!(detection.precision.as_deref(), Some("float16"));
    assert_eq!(detection.quantization, None);
}

#[test]
fn detects_gguf_metadata_without_reading_tensor_payloads() {
    let recipes = recipes();
    let input = gguf_header(&[
        (
            "model.diffusion_model.layer.attn2.to_k.weight",
            &[320, 2048],
            12,
        ),
        (
            "model.diffusion_model.layer.attn2.to_v.weight",
            &[320, 2048],
            12,
        ),
    ]);

    let DetectionOutcome::Detected(detection) =
        detect_gguf_header("renamed.gguf", &input, &recipes)
    else {
        panic!("expected GGUF detection");
    };

    assert_eq!(detection.architecture.as_str(), "stable-diffusion-xl");
    assert_eq!(detection.format, FileFormat::Gguf);
    assert_eq!(detection.quantization.as_deref(), Some("Q4_K"));
    assert_eq!(detection.precision, None);
    assert_eq!(
        detection
            .evidence
            .iter()
            .filter(|evidence| evidence.rule_id.starts_with("sdxl-"))
            .count(),
        2
    );
    assert!(detection.evidence.iter().any(|evidence| {
        evidence.rule_id == "gguf.tensor-type.v1" && evidence.observed_dtype == "Q4_K"
    }));
    assert!(detection
        .evidence
        .iter()
        .any(|evidence| evidence.rule_id == "component-role-name.v1"));
}

#[test]
fn skips_supported_gguf_scalar_and_array_metadata_types() {
    let recipes = recipes();
    let mut architecture = Vec::new();
    let architecture_name = b"stable-diffusion-xl";
    architecture.extend_from_slice(&(architecture_name.len() as u64).to_le_bytes());
    architecture.extend_from_slice(architecture_name);
    let mut labels = Vec::new();
    labels.extend_from_slice(&4_u32.to_le_bytes());
    labels.extend_from_slice(&2_u64.to_le_bytes());
    labels.extend_from_slice(&4_u32.to_le_bytes());
    labels.extend_from_slice(&3_u32.to_le_bytes());
    let input = gguf_metadata_header(
        &[
            ("general.architecture", 8, &architecture),
            ("test.scalar", 4, &42_u32.to_le_bytes()),
            ("test.array", 9, &labels),
        ],
        &[
            (
                "model.diffusion_model.layer.attn2.to_k.weight",
                &[320, 2048],
                1,
            ),
            (
                "model.diffusion_model.layer.attn2.to_v.weight",
                &[320, 2048],
                1,
            ),
        ],
    );

    assert!(matches!(
        detect_gguf_header("model.gguf", &input, &recipes),
        DetectionOutcome::Detected(_)
    ));
}

#[test]
fn rejects_malformed_and_oversized_gguf_metadata_safely() {
    let recipes = recipes();
    let mut impossible_tensor_count = b"GGUF".to_vec();
    impossible_tensor_count.extend_from_slice(&3_u32.to_le_bytes());
    impossible_tensor_count.extend_from_slice(&u64::MAX.to_le_bytes());
    impossible_tensor_count.extend_from_slice(&0_u64.to_le_bytes());
    let mut unsupported_version = b"GGUF".to_vec();
    unsupported_version.extend_from_slice(&1_u32.to_le_bytes());
    unsupported_version.extend_from_slice(&0_u64.to_le_bytes());
    unsupported_version.extend_from_slice(&0_u64.to_le_bytes());
    let mut impossible_metadata_count = b"GGUF".to_vec();
    impossible_metadata_count.extend_from_slice(&3_u32.to_le_bytes());
    impossible_metadata_count.extend_from_slice(&0_u64.to_le_bytes());
    impossible_metadata_count.extend_from_slice(&u64::MAX.to_le_bytes());

    for input in [
        b"not gguf".to_vec(),
        impossible_tensor_count,
        unsupported_version,
        impossible_metadata_count,
    ] {
        assert!(matches!(
            detect_gguf_header("model.gguf", &input, &recipes),
            DetectionOutcome::Unsupported(_)
        ));
    }
}

#[test]
fn rejects_oversized_safetensors_header_and_pickle_before_parsing() {
    let recipes = recipes();
    let oversized_len = (16_u64 * 1024 * 1024 + 1).to_le_bytes();
    assert!(matches!(
        detect_safetensors_header("model.safetensors", &oversized_len, &recipes),
        DetectionOutcome::Unsupported(_)
    ));
    assert!(matches!(
        detect_gguf_header("model.pt", b"not gguf", &recipes),
        DetectionOutcome::Unsupported(_)
    ));
    assert!(matches!(
        detect_gguf_header("model.bin", b"not gguf", &recipes),
        DetectionOutcome::Unsupported(_)
    ));
}

#[test]
fn abstains_on_single_rule_matches_and_unknown_component_roles() {
    let full_recipe = recipes().remove(0);
    let mut single_rule_recipe = full_recipe.clone();
    single_rule_recipe.detection.minimum_matches = 1;
    single_rule_recipe.detection.rules.truncate(1);
    let input = [TensorSignature {
        name: "unclassified.attn2.to_k.weight".to_owned(),
        dtype: "F16".to_owned(),
        shape: vec![320, 768],
    }];

    assert!(matches!(
        detect_tensor_signatures(
            "renamed.data",
            FileFormat::SafeTensors,
            &input,
            &[single_rule_recipe]
        ),
        DetectionOutcome::Ambiguous(_)
    ));

    let input = [
        TensorSignature {
            name: "unclassified.a.attn2.to_k.weight".to_owned(),
            dtype: "F16".to_owned(),
            shape: vec![320, 768],
        },
        TensorSignature {
            name: "unclassified.b.attn2.to_v.weight".to_owned(),
            dtype: "F16".to_owned(),
            shape: vec![320, 768],
        },
    ];
    let DetectionOutcome::Detected(detection) = detect_tensor_signatures(
        "renamed.data",
        FileFormat::SafeTensors,
        &input,
        &[full_recipe],
    ) else {
        panic!("two matching rules should identify the architecture");
    };
    assert_eq!(detection.confidence.as_str(), "high");
    assert_eq!(detection.component_role.as_str(), "unknown");
}

#[test]
fn rejects_malformed_safetensors_offsets_and_excessive_tensor_counts() {
    let recipes = recipes();
    let malformed_offsets =
        safetensors_header(br#"{"tensor":{"dtype":"F16","shape":[320,768],"data_offsets":[2,1]}}"#);
    assert!(matches!(
        detect_safetensors_header("model.safetensors", &malformed_offsets, &recipes),
        DetectionOutcome::Unsupported(_)
    ));

    let mut excessive = serde_json::Map::new();
    for index in 0..100_001 {
        excessive.insert(
            format!("tensor_{index}"),
            serde_json::json!({"dtype":"F16","shape":[1],"data_offsets":[0,2]}),
        );
    }
    let encoded = serde_json::to_vec(&excessive).unwrap();
    let input = safetensors_header(&encoded);
    assert!(matches!(
        detect_safetensors_header("model.safetensors", &input, &recipes),
        DetectionOutcome::Unsupported(_)
    ));
}

#[test]
fn rejects_duplicate_tensor_names_and_malformed_safetensors_metadata() {
    let recipes = recipes();
    let duplicate = safetensors_header(
        br#"{"model.diffusion_model.a.attn2.to_k.weight":{"dtype":"F16","shape":[320,768],"data_offsets":[0,1]},"model.diffusion_model.a.attn2.to_k.weight":{"dtype":"F16","shape":[320,768],"data_offsets":[0,1]}}"#,
    );
    let malformed_metadata = safetensors_header(br#"{"__metadata__":{"format":42}}"#);

    for input in [duplicate, malformed_metadata] {
        assert!(matches!(
            detect_safetensors_header("model.safetensors", &input, &recipes),
            DetectionOutcome::Unsupported(_)
        ));
    }
}

#[test]
fn recognizes_exact_flux_bundle_namespace_without_accepting_near_collisions() {
    let recipes = recipes();
    let original: serde_json::Value =
        serde_json::from_slice(&fixture("flux1.header.json")).unwrap();
    let mut wrapped = serde_json::Map::new();
    for (name, tensor) in original.as_object().unwrap() {
        wrapped.insert(format!("model.diffusion_model.{name}"), tensor.clone());
    }
    let json = serde_json::to_vec(&wrapped).unwrap();
    let DetectionOutcome::Detected(result) =
        detect_safetensors_header("renamed.data", &safetensors_header(&json), &recipes)
    else {
        panic!("prefixed FLUX bundle should match");
    };
    assert_eq!(result.architecture.as_str(), "flux.1");

    for namespace in ["unrecognized.", "not_model.diffusion_model."] {
        let renamed = wrapped
            .iter()
            .map(|(name, tensor)| {
                (
                    name.replace("model.diffusion_model.", namespace),
                    tensor.clone(),
                )
            })
            .collect::<serde_json::Map<_, _>>();
        let json = serde_json::to_vec(&renamed).unwrap();
        assert!(matches!(
            detect_safetensors_header("flux1.safetensors", &safetensors_header(&json), &recipes),
            DetectionOutcome::Unsupported(_)
        ));
    }
    for tensor in wrapped.values_mut() {
        tensor["shape"] = serde_json::json!([1, 1]);
    }
    let json = serde_json::to_vec(&wrapped).unwrap();
    assert!(matches!(
        detect_safetensors_header("flux1.safetensors", &safetensors_header(&json), &recipes),
        DetectionOutcome::Unsupported(_)
    ));
}

#[test]
fn reports_current_fixture_corpus_metrics_without_claiming_held_out_coverage() {
    let recipes = recipes();
    let supported = [
        ("sd15.header.json", "stable-diffusion-1.5"),
        ("sdxl.header.json", "stable-diffusion-xl"),
        ("sdxl-real.header.json", "stable-diffusion-xl"),
        ("flux1.header.json", "flux.1"),
    ];
    let ambiguous = ["partial.header.json", "ambiguous.header.json"];
    let unsupported = [
        (
            "bad.safetensors",
            safetensors_header(&fixture("malformed.header.json")),
        ),
        (
            "bad-tensor.safetensors",
            safetensors_header(br#"{"tensor":{"dtype":"F16","data_offsets":[0,1]}}"#),
        ),
        ("legacy.ckpt", b"not a safetensors header".to_vec()),
        ("legacy.pt", b"not a safetensors header".to_vec()),
        ("legacy.bin", b"not a safetensors header".to_vec()),
    ];
    let mut correct = 0;
    let mut detected = 0;
    let mut abstentions = 0;
    for (fixture_name, expected) in supported {
        let input = safetensors_header(&fixture(fixture_name));
        match detect_safetensors_header(fixture_name, &input, &recipes) {
            DetectionOutcome::Detected(result) => {
                detected += 1;
                if result.architecture.as_str() == expected {
                    correct += 1;
                }
            }
            DetectionOutcome::Ambiguous(_) | DetectionOutcome::Unsupported(_) => abstentions += 1,
        }
    }
    for fixture_name in ambiguous {
        let input = safetensors_header(&fixture(fixture_name));
        assert!(matches!(
            detect_safetensors_header(fixture_name, &input, &recipes),
            DetectionOutcome::Ambiguous(_)
        ));
        abstentions += 1;
    }
    for (file_name, input) in unsupported {
        assert!(matches!(
            detect_safetensors_header(file_name, &input, &recipes),
            DetectionOutcome::Unsupported(_)
        ));
        abstentions += 1;
    }

    let expected_supported = supported.len();
    let precision = correct as f64 / detected.max(1) as f64;
    let recall = correct as f64 / expected_supported as f64;
    let abstention_rate = abstentions as f64 / (expected_supported + abstentions) as f64;
    eprintln!(
        "Current fixture metrics (not held out): precision={precision:.3}, recall={recall:.3}, abstention={abstention_rate:.3}"
    );
    assert_eq!(correct, expected_supported);
    assert_eq!(detected, expected_supported);
    assert_eq!(abstentions, 7);
    assert_eq!(precision, 1.0);
    assert_eq!(recall, 1.0);
    assert!((abstention_rate - 7.0 / 11.0).abs() < f64::EPSILON);
}
