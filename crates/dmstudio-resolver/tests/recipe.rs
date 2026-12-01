use dmstudio_resolver::{
    parse_recipe, Architecture, DependencyRole, ModelSlot, RecipeStatus, TextEncoderKind,
};

#[test]
fn parses_experimental_recipes_for_the_initial_candidate_architectures() {
    for (name, architecture) in [
        ("sd15.yaml", Architecture::StableDiffusion15),
        ("sdxl.yaml", Architecture::StableDiffusionXl),
        ("flux1.yaml", Architecture::Flux1),
    ] {
        let contents = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/recipes")
                .join(name),
        )
        .expect("recipe fixture should be readable");
        let recipe = parse_recipe(&contents).expect("recipe fixture should validate");
        assert_eq!(recipe.architecture, architecture);
        assert_eq!(recipe.status, RecipeStatus::Experimental);
    }
}

#[test]
fn next_generation_architectures_and_extended_worker_slots_are_representable() {
    let template = include_str!("fixtures/recipes/flux1.yaml");
    let dependencies = "dependencies:\n  - id: diffusion\n    role: diffusion-model\n    source: null\n    size_bytes: null\n  - id: llm\n    role: text-encoder-llm\n    source: null\n    size_bytes: null\n  - id: vision\n    role: vision-encoder-llm\n    source: null\n    size_bytes: null\n  - id: tokenizer\n    role: tokenizer\n    source: null\n    size_bytes: null\n  - id: vae\n    role: vae\n    source: null\n    size_bytes: null\n";
    for (name, architecture) in [
        ("moss-image", Architecture::MossImage),
        ("krea-2", Architecture::Krea2),
        ("qwen-image", Architecture::QwenImage),
        ("qwen-image-2-1", Architecture::QwenImage21),
    ] {
        let yaml = template
            .replace("architecture: flux.1", &format!("architecture: {name}"))
            .replace("dependencies: []\n", dependencies);
        let recipe = parse_recipe(&yaml).expect("extended recipe contract should validate");
        assert_eq!(recipe.architecture, architecture);
        assert_eq!(recipe.architecture.as_str(), name);
        assert_eq!(
            recipe
                .dependencies
                .iter()
                .map(|dependency| dependency.slot().unwrap())
                .collect::<Vec<_>>(),
            [
                ModelSlot::DiffusionModel,
                ModelSlot::Llm,
                ModelSlot::LlmVision,
                ModelSlot::Tokenizer,
                ModelSlot::Vae
            ]
        );
    }
}

#[test]
fn reference_edit_recipes_require_qwen_21_and_a_vision_encoder() {
    let template = include_str!("../../../recipes/qwen-image-2-1.yaml");
    let vision =
        "  - id: vision\n    role: vision-encoder-llm\n    source: null\n    size_bytes: null\n";
    let edit = template
        .replace(
            "status: experimental",
            "status: experimental\nreference_image: true",
        )
        .replace("provenance:\n", &format!("{vision}provenance:\n"));
    let recipe = parse_recipe(&edit).unwrap();
    assert!(recipe.reference_image);
    assert!(!parse_recipe(template).unwrap().reference_image);
    assert!(parse_recipe(&edit.replace(vision, "")).is_err());
    assert!(parse_recipe(
        &edit.replace("architecture: qwen-image-2-1", "architecture: qwen-image")
    )
    .is_err());
}

#[test]
fn qwen_reference_setups_reuse_text_generation_components_and_add_vision() {
    for (text, edit) in [
        (
            include_str!("../../../recipes/qwen-image-2-1.yaml"),
            include_str!("../../../recipes/qwen-image-2-1-edit.yaml"),
        ),
        (
            include_str!("../../../recipes/qwen-image-2-1-turbo.yaml"),
            include_str!("../../../recipes/qwen-image-2-1-turbo-edit.yaml"),
        ),
    ] {
        let text = parse_recipe(text).unwrap();
        let edit = parse_recipe(edit).unwrap();
        assert!(edit.reference_image);
        assert_eq!(edit.dependencies.len(), text.dependencies.len() + 1);
        for component in &text.dependencies {
            assert!(edit.dependencies.contains(component));
        }
        assert!(edit.dependencies.iter().any(|component| {
            component.slot() == Some(ModelSlot::LlmVision)
                && component.size_bytes == Some(1_159_029_824)
        }));
    }
}

#[test]
fn rejects_unknown_schema_versions_and_mutable_or_invalid_revisions() {
    let template = include_str!("fixtures/recipes/sdxl.yaml");
    for invalid in [
        template.replace("schema_version: 2", "schema_version: 3"),
        template.replace("revision: 1", "revision: 0"),
    ] {
        assert!(parse_recipe(&invalid).is_err());
    }
}

#[test]
fn rejects_unlisted_sources_detection_rules_and_runtime_flags() {
    let template = include_str!("fixtures/recipes/sdxl.yaml");
    for invalid in [
        template.replace(
            "sources: []",
            "sources:\n  - url: https://example.com/model.safetensors",
        ),
        template.replace("kind: tensor_name_suffix", "kind: regex"),
        template.replace("runtime_flags: []", "runtime_flags:\n  - --run-shell"),
        template.replace(
            "runtime_flags: []",
            "runtime_flags:\n  - --vae-tiling\n  - --vae-tiling",
        ),
        template.replace(
            "status: experimental",
            "status: experimental\nexec: run-anything",
        ),
        template.replace(
            "status: experimental",
            "status: experimental\nstatus: stable",
        ),
    ] {
        assert!(parse_recipe(&invalid).is_err());
    }
}

#[test]
fn accepts_only_declared_hugging_face_source_references() {
    let template = include_str!("fixtures/recipes/sdxl.yaml");
    let source = "sources:\n  - kind: hugging_face\n    repo_id: owner/model\n    file: subdir/model.safetensors\n    revision: null\n    sha256: null";
    assert!(parse_recipe(&template.replace("sources: []", source)).is_ok());
    assert!(parse_recipe(&template.replace(
        "sources: []",
        &source.replace("subdir/model.safetensors", "../model.safetensors")
    ))
    .is_err());
}

#[test]
fn validates_component_requirement_ids_and_source_pins() {
    let template = include_str!("fixtures/recipes/sdxl.yaml");
    let requirement = "dependencies:\n  - id: main-model\n    role: diffusion-model\n    source:\n      kind: hugging_face\n      repo_id: owner/model\n      file: model.safetensors\n      revision: 0123456789abcdef0123456789abcdef01234567\n      sha256: null\n    size_bytes: 4096";
    assert!(parse_recipe(&template.replace("dependencies: []", requirement)).is_ok());

    for invalid in [
        requirement.replace("id: main-model", "id: invalid_id"),
        requirement.replace("role: diffusion-model", "role: unknown"),
        requirement.replace("size_bytes: 4096", "size_bytes: 0"),
        requirement.replace(
            "revision: 0123456789abcdef0123456789abcdef01234567",
            "revision: floating-branch",
        ),
        format!("{requirement}\n  - id: main-model\n    role: vae\n    source: null\n    size_bytes: null"),
    ] {
        assert!(parse_recipe(&template.replace("dependencies: []", &invalid)).is_err());
    }
}

#[test]
fn rejects_out_of_range_parameters_and_inverted_resolver_compatibility() {
    let template = include_str!("fixtures/recipes/sdxl.yaml");
    for invalid in [
        template.replace(
            "numeric: {}",
            "numeric:\n    steps:\n      minimum: 0\n      maximum: 150",
        ),
        template
            .replace("min: 0.1.0", "min: 9.0.0")
            .replace("max: 0.1.0", "max: 1.0.0"),
    ] {
        assert!(parse_recipe(&invalid).is_err());
    }
}

#[test]
fn stable_recipes_require_complete_validation_evidence() {
    let experimental = include_str!("fixtures/recipes/sdxl.yaml");
    let stable = experimental.replace("status: experimental", "status: stable");
    assert!(parse_recipe(&stable).is_err());

    let validated = stable
        .replace(
            "numeric: {}\n  categorical: {}",
            "numeric:\n    steps:\n      minimum: 1\n      maximum: 30\n    cfg_scale:\n      minimum: 1.0\n      maximum: 10.0\n    width:\n      minimum: 512\n      maximum: 1024\n    height:\n      minimum: 512\n      maximum: 1024\n  categorical:\n    sampler: [euler]\n    scheduler: [normal]",
        )
        .replace(
            "generation:\n  status: unknown\n  defaults: null",
            "generation:\n  status: verified\n  defaults:\n    sampler: euler\n    scheduler: normal\n    steps: 20\n    cfg_scale: 7.0\n    width: 1024\n    height: 1024\n    flow_shift: null",
        )
        .replace(
            "validation: null",
            "validation:\n  schema: true\n  detection: true\n  dependencies: true\n  runtime_compatibility: true\n  reference_generation: true",
        );
    assert!(parse_recipe(&validated).is_err());
    let runtime_validated = validated.replace(
        "versions: []",
        "versions: [e41fbcf455e0fbb45e08bd535b00d6cba865e921]",
    );
    assert!(parse_recipe(&runtime_validated).is_ok());
}

fn flux_dependencies() -> String {
    let pinned = |id: &str, role: &str, extra: &str, file: &str| {
        format!("  - id: {id}\n    role: {role}\n{extra}    source:\n      kind: hugging_face\n      repo_id: owner/model\n      file: {file}\n      revision: 0123456789abcdef0123456789abcdef01234567\n      sha256: null\n    size_bytes: 4096\n")
    };
    format!(
        "dependencies:\n{}{}{}{}",
        pinned("flux-diffusion-model", "diffusion-model", "", "flux.gguf"),
        pinned(
            "clip-l",
            "text-encoder",
            "    text_encoder: clip-l\n",
            "clip_l.safetensors"
        ),
        pinned(
            "t5-xxl",
            "text-encoder",
            "    text_encoder: t5-xxl\n",
            "t5xxl.safetensors"
        ),
        pinned("flux-vae", "vae", "", "ae.safetensors"),
    )
}

#[test]
fn multi_file_recipes_name_each_text_encoder_and_map_every_file_to_a_slot() {
    let template = include_str!("fixtures/recipes/flux1.yaml");
    let recipe =
        parse_recipe(&template.replace("dependencies: []\n", &flux_dependencies())).unwrap();
    let slots = recipe
        .dependencies
        .iter()
        .map(|dependency| dependency.slot().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(
        slots,
        [
            ModelSlot::DiffusionModel,
            ModelSlot::ClipL,
            ModelSlot::T5Xxl,
            ModelSlot::Vae
        ]
    );
    let encoders = recipe
        .dependencies
        .iter()
        .filter_map(|dependency| dependency.text_encoder)
        .collect::<Vec<_>>();
    assert_eq!(encoders, [TextEncoderKind::ClipL, TextEncoderKind::T5Xxl]);

    // Which files a family needs is family-card data, so a partial bundle
    // still parses; the family check reports what is missing.
    let without_vae = flux_dependencies();
    let start = without_vae.find("  - id: flux-vae\n").unwrap();
    assert!(parse_recipe(&template.replace("dependencies: []\n", &without_vae[..start])).is_ok());

    let text_encoder_only = flux_dependencies();
    let start = text_encoder_only.find("  - id: clip-l\n").unwrap();
    let end = text_encoder_only.find("  - id: t5-xxl\n").unwrap();
    let encoders_only = format!("dependencies:\n{}", &text_encoder_only[start..end]);
    let vae_and_encoder = format!(
        "{encoders_only}{}",
        &text_encoder_only[text_encoder_only.find("  - id: flux-vae\n").unwrap()..]
    );
    assert!(
        parse_recipe(&template.replace("dependencies: []\n", &vae_and_encoder)).is_err(),
        "a multi-file recipe without a diffusion model must be rejected"
    );
}

#[test]
fn text_encoder_kinds_are_required_for_text_encoders_and_unique_per_slot() {
    let template = include_str!("fixtures/recipes/flux1.yaml");
    let complete = flux_dependencies();
    for invalid in [
        complete.replace("    text_encoder: clip-l\n", ""),
        complete.replace("    text_encoder: clip-l\n", "    text_encoder: t5-xxl\n"),
        complete.replace("    text_encoder: clip-l\n", "    text_encoder: clip-g\n"),
        complete.replace(
            "    role: vae\n",
            "    role: vae\n    text_encoder: clip-l\n",
        ),
        complete.replace("role: vae", "role: diffusion-model"),
        complete.replace("role: vae", "role: checkpoint"),
    ] {
        assert!(parse_recipe(&template.replace("dependencies: []\n", &invalid)).is_err());
    }
}

fn checkpoint_with_lora(lora_extra: &str) -> String {
    format!(
        "dependencies:\n  - id: checkpoint\n    role: checkpoint\n    source:\n      kind: hugging_face\n      repo_id: owner/model\n      file: model.safetensors\n      revision: 0123456789abcdef0123456789abcdef01234567\n      sha256: null\n    size_bytes: 4096\n  - id: style-lora\n    role: lora\n{lora_extra}    source:\n      kind: hugging_face\n      repo_id: owner/style\n      file: style.safetensors\n      revision: 0123456789abcdef0123456789abcdef01234567\n      sha256: {}\n    size_bytes: 2048\n",
        "a".repeat(64)
    )
}

#[test]
fn lora_dependencies_need_pinned_safetensors_sources_and_bounded_default_weights() {
    let template = include_str!("fixtures/recipes/sdxl.yaml");
    let valid = checkpoint_with_lora("    default_weight: 0.8\n");
    let recipe = parse_recipe(&template.replace("dependencies: []\n", &valid)).unwrap();
    let lora = &recipe.dependencies[1];
    assert_eq!(lora.role, DependencyRole::Lora);
    assert_eq!(lora.role.as_str(), "lora");
    assert_eq!(lora.default_weight, Some(0.8));
    assert_eq!(lora.slot(), None, "a LoRA applies to a model, not a slot");
    assert_eq!(recipe.dependencies[0].default_weight, None);

    for invalid in [
        checkpoint_with_lora(""),
        checkpoint_with_lora("    default_weight: 2.5\n"),
        checkpoint_with_lora("    default_weight: -2.1\n"),
        checkpoint_with_lora("    default_weight: .nan\n"),
        valid.replace(&format!("sha256: {}", "a".repeat(64)), "sha256: null"),
        valid.replace(
            "file: style.safetensors\n      revision: 0123456789abcdef0123456789abcdef01234567",
            "file: style.safetensors\n      revision: null",
        ),
        valid.replace("style.safetensors", "style.ckpt"),
        valid.replace(
            "    size_bytes: 4096\n",
            "    size_bytes: 4096\n    default_weight: 1.0\n",
        ),
    ] {
        assert!(
            parse_recipe(&template.replace("dependencies: []\n", &invalid)).is_err(),
            "{invalid}"
        );
    }

    let only_lora = valid[valid.find("  - id: style-lora").unwrap()..].to_owned();
    assert!(
        parse_recipe(
            &template.replace("dependencies: []\n", &format!("dependencies:\n{only_lora}"))
        )
        .is_err(),
        "a LoRA needs a model to apply to"
    );
    let nine = (0..9)
        .map(|index| {
            only_lora
                .replace("style-lora", &format!("style-lora-{index}"))
                .replace("default_weight: 0.8", "default_weight: 0.5")
        })
        .collect::<String>();
    let base = &valid[..valid.find("  - id: style-lora").unwrap()];
    assert!(
        parse_recipe(&template.replace("dependencies: []\n", &format!("{base}{nine}"))).is_err(),
        "at most eight LoRAs"
    );
}

#[test]
fn sample_prompts_are_optional_bounded_and_non_empty() {
    let template = include_str!("fixtures/recipes/sdxl.yaml");
    assert!(parse_recipe(template).unwrap().sample_prompts.is_empty());

    let prompts = "sample_prompts:\n  - prompt: pixel art, a fox\n    negative_prompt: blurry\n  - prompt: pixel art, a tower\n";
    let recipe = parse_recipe(&format!("{template}{prompts}")).unwrap();
    assert_eq!(recipe.sample_prompts.len(), 2);
    assert_eq!(recipe.sample_prompts[0].prompt, "pixel art, a fox");
    assert_eq!(
        recipe.sample_prompts[0].negative_prompt.as_deref(),
        Some("blurry")
    );
    assert_eq!(recipe.sample_prompts[1].negative_prompt, None);

    let five = (0..5)
        .map(|index| format!("  - prompt: prompt {index}\n"))
        .collect::<String>();
    for invalid in [
        "sample_prompts:\n  - prompt: \"  \"\n".to_owned(),
        "sample_prompts:\n  - prompt: ok\n    negative_prompt: \"\"\n".to_owned(),
        format!("sample_prompts:\n  - prompt: {}\n", "x".repeat(2_001)),
        format!("sample_prompts:\n{five}"),
        "sample_prompts:\n  - prompt: ok\n    seed: 1\n".to_owned(),
    ] {
        assert!(
            parse_recipe(&format!("{template}{invalid}")).is_err(),
            "{invalid}"
        );
    }
}

#[test]
fn gated_access_is_optional_and_names_a_pinned_official_hugging_face_file() {
    let template = include_str!("fixtures/recipes/sdxl.yaml");
    assert!(parse_recipe(template).unwrap().gated_access.is_none());

    let revision = "a".repeat(40);
    let block = |license: &str, repo: &str, revision: &str, file: &str| {
        format!(
            "gated_access:\n  license_name: {license}\n  repo_id: {repo}\n  revision: {revision}\n  file: {file}\n"
        )
    };
    let recipe = parse_recipe(&format!(
        "{template}{}",
        block(
            "Example Community License",
            "example/Official-Model",
            &revision,
            "weights.safetensors"
        )
    ))
    .unwrap();
    let access = recipe.gated_access.unwrap();
    assert_eq!(access.license_name, "Example Community License");
    assert_eq!(access.repo_id, "example/Official-Model");
    assert_eq!(access.revision, revision);
    assert_eq!(access.file, "weights.safetensors");

    for invalid in [
        block(
            "\"  \"",
            "example/Official-Model",
            &revision,
            "weights.safetensors",
        ),
        block(
            &"x".repeat(201),
            "example/Official-Model",
            &revision,
            "weights.safetensors",
        ),
        block("License", "example", &revision, "weights.safetensors"),
        block(
            "License",
            "example/../model",
            &revision,
            "weights.safetensors",
        ),
        block(
            "License",
            "example/Official-Model",
            "main",
            "weights.safetensors",
        ),
        block("License", "example/Official-Model", &revision, "../weights"),
        format!(
            "{}  url: https://example.com\n",
            block(
                "License",
                "example/Official-Model",
                &revision,
                "weights.safetensors"
            )
        ),
        "gated_access:\n  license_name: License\n  repo_id: example/Official-Model\n".to_owned(),
    ] {
        assert!(
            parse_recipe(&format!("{template}{invalid}")).is_err(),
            "{invalid}"
        );
    }
}
