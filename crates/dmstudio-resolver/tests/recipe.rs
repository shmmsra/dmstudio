use dmstudio_resolver::{parse_recipe, Architecture, RecipeStatus};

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
