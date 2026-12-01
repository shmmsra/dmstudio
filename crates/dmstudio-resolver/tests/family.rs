use dmstudio_resolver::{
    detect_gguf_header_with, detect_safetensors_header_with, detect_tensor_signatures,
    detect_tensor_signatures_with, family_generation_options, file_usability, generation_options,
    inpainting_checkpoint_usability, is_dedicated_inpainting_checkpoint,
    missing_required_components, parse_model_family, parse_recipe, Architecture, ComponentRole,
    DetectionOutcome, DetectionProfile, FileFormat, FileUsability, ModelFamily, ModelSlot,
    TensorSignature,
};
use serde::Deserialize;
use std::fs;
use std::path::{Path, PathBuf};

const SD15_FAMILY: &str = include_str!("../../../recipes/families/stable-diffusion-1-5.yaml");
const SDXL_FAMILY: &str = include_str!("../../../recipes/families/stable-diffusion-xl.yaml");
const FLUX_FAMILY: &str = include_str!("../../../recipes/families/flux-1.yaml");
const SD15_RECIPE: &str = include_str!("../../../recipes/stable-diffusion-1-5.yaml");
const SDXL_RECIPE: &str = include_str!("../../../recipes/stable-diffusion-xl.yaml");
const FLUX_SCHNELL_RECIPE: &str = include_str!("../../../recipes/flux-1-schnell.yaml");

#[test]
fn qwen_reference_recipes_require_the_normal_stack_plus_vision() {
    let family = parse_model_family(include_str!(
        "../../../recipes/families/qwen-image-2-1.yaml"
    ))
    .unwrap();
    for yaml in [
        include_str!("../../../recipes/qwen-image-2-1-edit.yaml"),
        include_str!("../../../recipes/qwen-image-2-1-turbo-edit.yaml"),
    ] {
        let recipe = parse_recipe(yaml).unwrap();
        assert_eq!(missing_required_components(&family, &recipe), Ok(vec![]));
        let mut without_vae = recipe.clone();
        without_vae
            .dependencies
            .retain(|component| component.slot() != Some(ModelSlot::Vae));
        assert_eq!(
            missing_required_components(&family, &without_vae),
            Ok(vec![ModelSlot::Vae])
        );
        let mut unmarked = recipe.clone();
        unmarked.reference_image = false;
        assert!(missing_required_components(&family, &unmarked).is_err());
    }
}

fn families() -> Vec<ModelFamily> {
    [SD15_FAMILY, SDXL_FAMILY, FLUX_FAMILY]
        .map(|yaml| parse_model_family(yaml).expect("bundled family card is valid"))
        .to_vec()
}

fn profiles(families: &[ModelFamily]) -> Vec<DetectionProfile<'_>> {
    families
        .iter()
        .map(ModelFamily::detection_profile)
        .collect()
}

#[derive(Deserialize)]
struct Corpus {
    cases: Vec<Case>,
}

#[derive(Deserialize)]
struct Case {
    id: String,
    expected: Option<String>,
    format: String,
    fixture: String,
}

fn held_out_directory() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/held-out")
}

fn corpus() -> Vec<Case> {
    let manifest = fs::read(held_out_directory().join("manifest.json")).unwrap();
    serde_json::from_slice::<Corpus>(&manifest).unwrap().cases
}

fn detect_case(case: &Case, families: &[ModelFamily]) -> DetectionOutcome {
    let bytes = fs::read(held_out_directory().join(&case.fixture)).unwrap();
    let file_name = format!("{}.{}", case.id, case.format);
    match case.format.as_str() {
        "safetensors" => {
            let mut framed = (bytes.len() as u64).to_le_bytes().to_vec();
            framed.extend_from_slice(&bytes);
            detect_safetensors_header_with(&file_name, &framed, &profiles(families))
        }
        "gguf" => {
            let hex = std::str::from_utf8(&bytes).unwrap().trim();
            let decoded = (0..hex.len())
                .step_by(2)
                .map(|offset| u8::from_str_radix(&hex[offset..offset + 2], 16).unwrap())
                .collect::<Vec<_>>();
            detect_gguf_header_with(&file_name, &decoded, &profiles(families))
        }
        other => panic!("unrecognized fixture format {other}"),
    }
}

fn case(id: &str) -> Case {
    corpus()
        .into_iter()
        .find(|case| case.id == id)
        .unwrap_or_else(|| panic!("missing held-out case {id}"))
}

#[test]
fn bundled_family_cards_cover_each_architecture_once() {
    let families = families();
    let architectures = families
        .iter()
        .map(|family| family.architecture.clone())
        .collect::<Vec<_>>();
    assert_eq!(
        architectures,
        [
            Architecture::StableDiffusion15,
            Architecture::StableDiffusionXl,
            Architecture::Flux1
        ]
    );
    let sd15 = family_generation_options(&families[0]).unwrap();
    assert_eq!((sd15.defaults.width, sd15.defaults.steps), (512, 20));
    assert_eq!(sd15.presets.len(), 3);
    let sdxl = family_generation_options(&families[1]).unwrap();
    assert_eq!(
        (
            sdxl.defaults.width,
            sdxl.defaults.height,
            sdxl.defaults.steps,
            sdxl.defaults.cfg_scale
        ),
        (1024, 1024, 20, 7.0)
    );
    assert_eq!(
        sdxl.presets
            .iter()
            .map(|preset| (preset.label.as_str(), preset.width, preset.height))
            .collect::<Vec<_>>(),
        [
            ("Square", 1024, 1024),
            ("Portrait", 832, 1216),
            ("Landscape", 1216, 832),
            ("Draft (lower quality)", 768, 768)
        ]
    );
    assert_eq!((sdxl.width.minimum, sdxl.width.maximum), (512.0, 1536.0));
    let error = family_generation_options(&families[2]).unwrap_err();
    assert!(error
        .to_string()
        .contains("no verified generation defaults"));
}

#[test]
fn each_bundled_setup_and_its_family_card_share_one_set_of_settings() {
    for (family, recipe) in [(SD15_FAMILY, SD15_RECIPE), (SDXL_FAMILY, SDXL_RECIPE)] {
        let family = parse_model_family(family).unwrap();
        let recipe = parse_recipe(recipe).unwrap();
        assert_eq!(family.architecture, recipe.architecture, "{}", recipe.id);
        assert_eq!(family.runtime_compatibility, recipe.runtime_compatibility);
        assert_eq!(family.detection, recipe.detection, "{}", recipe.id);
        assert_eq!(family.parameters, recipe.parameters, "{}", recipe.id);
        assert_eq!(family.generation, recipe.generation, "{}", recipe.id);
        assert_eq!(
            generation_options(&recipe, &family.presets).unwrap(),
            family_generation_options(&family).unwrap(),
            "{}",
            recipe.id
        );
    }
}

#[test]
fn the_flux_schnell_setup_detects_its_pinned_diffusion_model_and_uses_the_family_presets() {
    let recipe = parse_recipe(FLUX_SCHNELL_RECIPE).unwrap();
    let family = parse_model_family(FLUX_FAMILY).unwrap();
    assert_eq!(family.revision, 2);
    assert_eq!(recipe.architecture, family.architecture);
    assert_eq!(recipe.runtime_compatibility.versions.len(), 1);
    // Unmodified header bytes of the pinned file, through its last tensor-info entry.
    let hex = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/flux1-schnell-q8.header.hex"),
    )
    .unwrap();
    let hex = hex.trim();
    let header = (0..hex.len())
        .step_by(2)
        .map(|offset| u8::from_str_radix(&hex[offset..offset + 2], 16).unwrap())
        .collect::<Vec<_>>();
    let DetectionOutcome::Detected(detection) = detect_gguf_header_with(
        "flux1-schnell-q8_0.gguf",
        &header,
        &[recipe.detection_profile()],
    ) else {
        panic!("the pinned FLUX.1 schnell GGUF is not detected by its recipe");
    };
    assert_eq!(detection.architecture, Architecture::Flux1);
    assert_eq!(detection.component_role, ComponentRole::DiffusionModel);
    assert_eq!(detection.format, FileFormat::Gguf);

    // The family card says which files a FLUX.1 setup needs.
    assert_eq!(
        family.required_components,
        [
            ModelSlot::DiffusionModel,
            ModelSlot::ClipL,
            ModelSlot::T5Xxl,
            ModelSlot::Vae
        ]
    );
    assert_eq!(
        missing_required_components(&family, &recipe),
        Ok(Vec::new())
    );
    let mut without_vae = recipe.clone();
    without_vae
        .dependencies
        .retain(|dependency| dependency.slot() != Some(ModelSlot::Vae));
    assert_eq!(
        missing_required_components(&family, &without_vae),
        Ok(vec![ModelSlot::Vae])
    );
    let sdxl = parse_model_family(SDXL_FAMILY).unwrap();
    assert!(sdxl.required_components.is_empty());
    assert!(missing_required_components(&sdxl, &recipe).is_err());

    // The family card stays detection-only, but supplies the setup's presets.
    assert!(family_generation_options(&family).is_err());
    let options = generation_options(&recipe, &family.presets).unwrap();
    assert_eq!(
        options
            .presets
            .iter()
            .map(|preset| (preset.label.as_str(), preset.width, preset.height))
            .collect::<Vec<_>>(),
        [
            ("Square", 1024, 1024),
            ("Portrait", 832, 1216),
            ("Landscape", 1216, 832),
            ("Draft (lower quality)", 768, 768)
        ]
    );
    assert_eq!(
        (
            options.defaults.steps,
            options.defaults.cfg_scale,
            options.cfg_scale.minimum,
            options.cfg_scale.maximum
        ),
        (4, 1.0, 1.0, 1.0)
    );
}

#[test]
fn required_components_need_a_diffusion_model_unique_slots_and_no_checkpoint() {
    let with = |slots: &str| {
        FLUX_FAMILY.replace(
            "required_components: [diffusion-model, clip-l, t5-xxl, vae]",
            &format!("required_components: [{slots}]"),
        )
    };
    assert!(parse_model_family(&with("diffusion-model, vae")).is_ok());
    for invalid in [
        with("clip-l, vae"),
        with("diffusion-model, vae, vae"),
        with("checkpoint, diffusion-model"),
        with("diffusion-model, clip-g"),
    ] {
        assert!(parse_model_family(&invalid).is_err(), "{invalid}");
    }
}

#[test]
fn rejects_invalid_family_cards() {
    let cases = [
        (
            "schema",
            SD15_FAMILY.replace("schema_version: 1", "schema_version: 2"),
        ),
        (
            "revision",
            SD15_FAMILY.replace("revision: 1", "revision: 0"),
        ),
        (
            "id",
            SD15_FAMILY.replace("id: stable-diffusion-1-5", "id: SD 1.5"),
        ),
        (
            "unknown field",
            SD15_FAMILY.replace("presets:\n", "extra: true\npresets:\n"),
        ),
        (
            "verified without runtime",
            SD15_FAMILY.replace(
                "  versions:\n    - e41fbcf455e0fbb45e08bd535b00d6cba865e921",
                "  versions: []",
            ),
        ),
        (
            "unaligned preset",
            SD15_FAMILY.replace(
                "    width: 768\n    height: 512",
                "    width: 770\n    height: 512",
            ),
        ),
        (
            "out-of-range preset",
            SD15_FAMILY.replace(
                "    width: 768\n    height: 512",
                "    width: 2048\n    height: 512",
            ),
        ),
        (
            "duplicate preset label",
            SD15_FAMILY.replace("label: Landscape", "label: Square"),
        ),
        (
            "default outside range",
            SD15_FAMILY.replace("    steps: 20\n", "    steps: 200\n"),
        ),
        (
            "unknown with defaults",
            SD15_FAMILY.replace("status: verified", "status: unknown"),
        ),
        (
            "requirement id reuses a detection rule id",
            SD15_FAMILY.replace(
                "id: sd15-text-to-image-unet-input-v1",
                "id: sd15-cross-attention-key-v1",
            ),
        ),
        (
            "empty requirement",
            SD15_FAMILY.replace(
                "  - id: sd15-text-to-image-unet-input-v1\n    all:\n",
                "  - id: sd15-text-to-image-unet-input-v1\n    all: []\n    old:\n",
            ),
        ),
    ];
    for (name, yaml) in cases {
        assert!(
            parse_model_family(&yaml).is_err(),
            "{name} must be rejected"
        );
    }
}

#[test]
fn family_detection_rules_reproduce_the_evaluated_held_out_labels() {
    let families = families();
    for case in corpus() {
        match (detect_case(&case, &families), case.expected.as_deref()) {
            (DetectionOutcome::Detected(detection), Some(expected)) => {
                assert_eq!(detection.architecture.as_str(), expected, "{}", case.id)
            }
            (DetectionOutcome::Detected(detection), None) => panic!(
                "{} is a negative case but was detected as {}",
                case.id,
                detection.architecture.as_str()
            ),
            (_, Some(expected)) => panic!("{} should be detected as {expected}", case.id),
            (_, None) => {}
        }
    }
}

#[test]
fn complete_single_file_checkpoints_are_recognized_as_checkpoints() {
    let families = families();
    for id in [
        "sd15-base",
        "sd15-full",
        "realistic-vision",
        "sdxl-base",
        "realvis-xl",
        "sdxl-lightning",
    ] {
        let DetectionOutcome::Detected(detection) = detect_case(&case(id), &families) else {
            panic!("{id} should be detected");
        };
        assert_eq!(detection.component_role, ComponentRole::Checkpoint, "{id}");
        let role_evidence = detection
            .evidence
            .iter()
            .filter(|evidence| evidence.rule_id == "component-role-name.v1")
            .count();
        assert_eq!(role_evidence, 3, "{id} records one example per component");
    }
    for id in [
        "dreamshaper8",
        "dreamshaper-xl",
        "segmind-vega",
        "sdxl-unet-f32",
    ] {
        let DetectionOutcome::Detected(detection) = detect_case(&case(id), &families) else {
            panic!("{id} should be detected");
        };
        assert_eq!(
            detection.component_role,
            ComponentRole::DiffusionModel,
            "{id}"
        );
    }
}

#[test]
fn only_complete_text_to_image_checkpoints_are_ready_with_family_defaults() {
    let families = families();
    let usability = |id: &str| file_usability(&detect_case(&case(id), &families), &families);
    for id in ["sd15-base", "sd15-full", "realistic-vision"] {
        assert_eq!(
            usability(id),
            FileUsability::Ready {
                architecture: Architecture::StableDiffusion15,
                family_id: "stable-diffusion-1-5".to_owned(),
                family_revision: 1,
            },
            "{id}"
        );
    }
    for id in ["sdxl-base", "realvis-xl", "sdxl-lightning"] {
        assert_eq!(
            usability(id),
            FileUsability::Ready {
                architecture: Architecture::StableDiffusionXl,
                family_id: "stable-diffusion-xl".to_owned(),
                family_revision: 2,
            },
            "{id}"
        );
    }
    assert_eq!(
        usability("flux-fp8"),
        FileUsability::FamilyNotSupported {
            architecture: Architecture::Flux1
        }
    );
    assert_eq!(
        usability("dreamshaper8"),
        FileUsability::Incomplete {
            architecture: Architecture::StableDiffusion15,
            role: ComponentRole::DiffusionModel,
        }
    );
    assert!(matches!(
        usability("sd21-base"),
        FileUsability::Unrecognized { code, .. } if code == "unknown_architecture"
    ));
    for id in [
        "sd15-vae",
        "sd15-text-encoder",
        "sdxl-refiner",
        "sdxl-lora",
        "lightning-lora",
    ] {
        assert!(
            !matches!(usability(id), FileUsability::Ready { .. }),
            "{id} must not be ready"
        );
    }
    // Without a family card, a recognized checkpoint has no usable defaults.
    assert_eq!(
        file_usability(&detect_case(&case("sd15-base"), &families), &families[1..]),
        FileUsability::FamilyNotSupported {
            architecture: Architecture::StableDiffusion15
        }
    );
}

fn tensor(name: &str, shape: &[u64]) -> TensorSignature {
    TensorSignature {
        name: name.to_owned(),
        dtype: "F16".to_owned(),
        shape: shape.to_vec(),
    }
}

#[test]
fn partial_bundles_lora_and_ambiguous_files_are_not_ready() {
    let families = families();
    let profiles = profiles(&families);
    let detect = |tensors: &[TensorSignature]| {
        detect_tensor_signatures_with(
            "model.safetensors",
            FileFormat::SafeTensors,
            tensors,
            &profiles,
        )
    };

    let complete = complete_sd15_checkpoint(4);
    let unet_and_vae = complete
        .iter()
        .filter(|tensor| !tensor.name.starts_with("cond_stage_model."))
        .cloned()
        .collect::<Vec<_>>();
    assert_eq!(
        file_usability(&detect(&unet_and_vae), &families),
        FileUsability::Incomplete {
            architecture: Architecture::StableDiffusion15,
            role: ComponentRole::Unknown,
        }
    );
    assert!(matches!(
        file_usability(&detect(&complete), &families),
        FileUsability::Ready { .. }
    ));

    let mut with_lora = complete.clone();
    with_lora.push(tensor(
        "lora_unet_down_blocks_0.lora_down.weight",
        &[4, 320],
    ));
    assert!(matches!(
        file_usability(&detect(&with_lora), &families),
        FileUsability::Incomplete {
            role: ComponentRole::Unknown,
            ..
        }
    ));

    let mut conflicting = complete;
    conflicting.push(tensor("x.attn2.to_k.weight", &[640, 2048]));
    conflicting.push(tensor("y.attn2.to_v.weight", &[640, 2048]));
    assert!(matches!(
        file_usability(&detect(&conflicting), &families),
        FileUsability::Ambiguous { .. }
    ));
}

#[test]
fn usability_serializes_with_a_status_tag_for_the_desktop() {
    let ready = FileUsability::Ready {
        architecture: Architecture::StableDiffusion15,
        family_id: "stable-diffusion-1-5".to_owned(),
        family_revision: 1,
    };
    assert_eq!(
        serde_json::to_value(ready).unwrap(),
        serde_json::json!({
            "status": "ready",
            "architecture": "stable-diffusion-1.5",
            "familyId": "stable-diffusion-1-5",
            "familyRevision": 1
        })
    );
    assert_eq!(
        serde_json::to_value(FileUsability::Incomplete {
            architecture: Architecture::StableDiffusionXl,
            role: ComponentRole::Vae,
        })
        .unwrap(),
        serde_json::json!({
            "status": "incomplete",
            "architecture": "stable-diffusion-xl",
            "role": "vae"
        })
    );
}

fn complete_sd15_checkpoint(input_channels: u64) -> Vec<TensorSignature> {
    vec![
        tensor(
            "model.diffusion_model.input_blocks.0.0.weight",
            &[320, input_channels, 3, 3],
        ),
        tensor(
            "model.diffusion_model.input_blocks.1.1.transformer_blocks.0.attn2.to_k.weight",
            &[320, 768],
        ),
        tensor(
            "model.diffusion_model.input_blocks.1.1.transformer_blocks.0.attn2.to_v.weight",
            &[320, 768],
        ),
        tensor("first_stage_model.decoder.conv_in.weight", &[512, 4, 3, 3]),
        tensor(
            "cond_stage_model.transformer.text_model.embeddings.token_embedding.weight",
            &[49408, 768],
        ),
    ]
}

fn complete_sdxl_checkpoint(input_channels: u64) -> Vec<TensorSignature> {
    vec![
        tensor(
            "model.diffusion_model.input_blocks.0.0.weight",
            &[320, input_channels, 3, 3],
        ),
        tensor(
            "model.diffusion_model.input_blocks.4.1.transformer_blocks.0.attn2.to_k.weight",
            &[640, 2048],
        ),
        tensor(
            "model.diffusion_model.input_blocks.4.1.transformer_blocks.0.attn2.to_v.weight",
            &[640, 2048],
        ),
        tensor("first_stage_model.decoder.conv_in.weight", &[512, 4, 3, 3]),
        tensor(
            "conditioner.embedders.0.transformer.text_model.embeddings.token_embedding.weight",
            &[49408, 768],
        ),
    ]
}

#[test]
fn inpainting_and_instruct_edit_variants_are_recognized_but_not_ready() {
    let families = families();
    let profiles = profiles(&families);
    let usability = |input_channels| {
        let outcome = detect_tensor_signatures_with(
            "variant.safetensors",
            FileFormat::SafeTensors,
            &complete_sd15_checkpoint(input_channels),
            &profiles,
        );
        let DetectionOutcome::Detected(detection) = &outcome else {
            panic!("variant should be detected");
        };
        assert_eq!(detection.component_role, ComponentRole::Checkpoint);
        file_usability(&outcome, &families)
    };
    assert!(matches!(usability(4), FileUsability::Ready { .. }));
    for input_channels in [8, 9] {
        assert_eq!(
            usability(input_channels),
            FileUsability::VariantNotSupported {
                architecture: Architecture::StableDiffusion15,
                requirement_id: "sd15-text-to-image-unet-input-v1".to_owned(),
            },
            "{input_channels}-channel UNet"
        );
    }

    let sdxl_usability = |input_channels| {
        file_usability(
            &detect_tensor_signatures_with(
                "variant.safetensors",
                FileFormat::SafeTensors,
                &complete_sdxl_checkpoint(input_channels),
                &profiles,
            ),
            &families,
        )
    };
    assert!(matches!(
        sdxl_usability(4),
        FileUsability::Ready {
            architecture: Architecture::StableDiffusionXl,
            ..
        }
    ));
    assert_eq!(
        sdxl_usability(9),
        FileUsability::VariantNotSupported {
            architecture: Architecture::StableDiffusionXl,
            requirement_id: "sdxl-text-to-image-unet-input-v1".to_owned(),
        },
        "9-channel SDXL inpainting UNet"
    );
    // Recipe-only detection records no family requirement evidence, so the
    // family rule is applied only when its card took part in detection.
    let outcome = detect_tensor_signatures(
        "base.safetensors",
        FileFormat::SafeTensors,
        &complete_sd15_checkpoint(4),
        &[parse_recipe(SD15_RECIPE).unwrap()],
    );
    assert!(matches!(
        file_usability(&outcome, &families),
        FileUsability::VariantNotSupported { .. }
    ));
}

#[test]
fn inpainting_readiness_accepts_standard_and_nine_channel_checkpoints_but_not_instruct_edit() {
    let families = families();
    let profiles = profiles(&families);
    let detect = |channels| {
        detect_tensor_signatures_with(
            "checkpoint.safetensors",
            FileFormat::SafeTensors,
            &complete_sd15_checkpoint(channels),
            &profiles,
        )
    };
    let detect_sdxl = |channels| {
        detect_tensor_signatures_with(
            "community.safetensors",
            FileFormat::SafeTensors,
            &complete_sdxl_checkpoint(channels),
            &profiles,
        )
    };
    let standard = inpainting_checkpoint_usability(&detect(4), &families).unwrap();
    assert!(!standard.inpainting_only);
    assert_eq!(standard.architecture, Architecture::StableDiffusion15);
    let sdxl = inpainting_checkpoint_usability(&detect_sdxl(4), &families).unwrap();
    assert!(!sdxl.inpainting_only);

    // Any 9-channel inpainting UNet stays blocked for text-to-image but is
    // usable with a painted mask.
    let dedicated = detect(9);
    assert!(matches!(
        file_usability(&dedicated, &families),
        FileUsability::VariantNotSupported { .. }
    ));
    let dedicated = inpainting_checkpoint_usability(&dedicated, &families).unwrap();
    assert!(dedicated.inpainting_only);
    assert_eq!(dedicated.architecture, Architecture::StableDiffusion15);
    assert_eq!(dedicated.family_id, standard.family_id);
    let sdxl_dedicated = inpainting_checkpoint_usability(&detect_sdxl(9), &families).unwrap();
    assert!(sdxl_dedicated.inpainting_only);
    assert_eq!(sdxl_dedicated.architecture, Architecture::StableDiffusionXl);
    assert_eq!(sdxl_dedicated.family_id, sdxl.family_id);

    // Instruct-edit (8-channel) and other shapes stay unsupported.
    assert!(inpainting_checkpoint_usability(&detect(8), &families).is_none());
    assert!(inpainting_checkpoint_usability(&detect_sdxl(8), &families).is_none());
    assert!(is_dedicated_inpainting_checkpoint(&detect(9)));
    assert!(!is_dedicated_inpainting_checkpoint(&detect(8)));
    assert!(!is_dedicated_inpainting_checkpoint(&detect(4)));
}
