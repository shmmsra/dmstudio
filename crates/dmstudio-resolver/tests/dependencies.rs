use dmstudio_resolver::{
    parse_recipe, plan_catalog_dependencies, plan_dependencies, Architecture, ComponentRequirement,
    ComponentRole, DependencyPlanStatus, DependencyRole, DependencyStatus, Detection,
    DetectionOutcome, FileFormat, LocalCompatibility, LocalComponent, Recipe, SourceReference,
};

fn recipe() -> Recipe {
    let mut recipe = parse_recipe(include_str!("fixtures/recipes/sd15.yaml")).unwrap();
    recipe.dependencies = vec![
        ComponentRequirement {
            id: "vae".to_owned(),
            role: DependencyRole::Vae,
            text_encoder: None,
            source: Some(source("vae.safetensors", "b")),
            size_bytes: Some(200),
            default_weight: None,
        },
        ComponentRequirement {
            id: "diffusion".to_owned(),
            role: DependencyRole::DiffusionModel,
            text_encoder: None,
            source: Some(source("model.safetensors", "a")),
            size_bytes: Some(100),
            default_weight: None,
        },
    ];
    recipe
}

fn source(file: &str, digest_prefix: &str) -> SourceReference {
    SourceReference::HuggingFace {
        repo_id: "owner/model".to_owned(),
        file: file.to_owned(),
        revision: Some("0123456789abcdef0123456789abcdef01234567".to_owned()),
        sha256: Some(format!("{digest_prefix}{}", "0".repeat(63))),
    }
}

fn detected(architecture: Architecture) -> DetectionOutcome {
    DetectionOutcome::Detected(Detection {
        architecture,
        component_role: ComponentRole::DiffusionModel,
        format: FileFormat::SafeTensors,
        precision: Some("float16".to_owned()),
        quantization: None,
        confidence: dmstudio_resolver::Confidence::High,
        evidence: Vec::new(),
        warnings: Vec::new(),
    })
}

fn local(role: DependencyRole, source: SourceReference, sha256: &str) -> LocalComponent {
    LocalComponent {
        sha256: sha256.to_owned(),
        role,
        size_bytes: Some(100),
        source: Some(source),
        compatibility: LocalCompatibility::Verified,
    }
}

#[test]
fn creates_a_deterministic_plan_and_marks_exact_local_components_cached() {
    let recipe = recipe();
    let diffusion_sha = "a".to_owned() + &"0".repeat(63);
    let vae_sha = "b".to_owned() + &"0".repeat(63);
    let local = [
        local(
            DependencyRole::DiffusionModel,
            source("model.safetensors", "a"),
            &diffusion_sha,
        ),
        local(
            DependencyRole::Vae,
            source("vae.safetensors", "b"),
            &vae_sha,
        ),
    ];

    let first = plan_dependencies(&recipe, &detected(Architecture::StableDiffusion15), &local);
    let second = plan_dependencies(&recipe, &detected(Architecture::StableDiffusion15), &local);

    assert_eq!(first, second);
    assert_eq!(first.status, DependencyPlanStatus::Complete);
    assert_eq!(
        first
            .components
            .iter()
            .map(|component| component.requirement_id.as_str())
            .collect::<Vec<_>>(),
        ["diffusion", "vae"]
    );
    assert!(first
        .components
        .iter()
        .all(|component| component.status == DependencyStatus::Cached));
}

#[test]
fn reports_missing_components_as_downloadable_and_preserves_known_sizes() {
    let recipe = recipe();
    let diffusion_sha = "a".to_owned() + &"0".repeat(63);
    let plan = plan_dependencies(
        &recipe,
        &detected(Architecture::StableDiffusion15),
        &[local(
            DependencyRole::DiffusionModel,
            source("model.safetensors", "a"),
            &diffusion_sha,
        )],
    );

    assert_eq!(plan.status, DependencyPlanStatus::ReadyToDownload);
    let vae = plan
        .components
        .iter()
        .find(|component| component.requirement_id == "vae")
        .unwrap();
    assert_eq!(vae.status, DependencyStatus::Downloadable);
    assert_eq!(vae.size_bytes, Some(200));
    assert!(vae.source.is_some());
}

#[test]
fn leaves_ambiguous_detection_and_unverified_compatibility_unresolved() {
    let mut recipe = recipe();
    let unpinned_source = SourceReference::HuggingFace {
        repo_id: "owner/model".to_owned(),
        file: "model.safetensors".to_owned(),
        revision: Some("0123456789abcdef0123456789abcdef01234567".to_owned()),
        sha256: None,
    };
    recipe
        .dependencies
        .iter_mut()
        .find(|dependency| dependency.id == "diffusion")
        .unwrap()
        .source = Some(unpinned_source.clone());
    let ambiguous = DetectionOutcome::Ambiguous(dmstudio_resolver::Ambiguity {
        reason: "conflicting architecture signatures".to_owned(),
        candidates: vec![Architecture::StableDiffusion15],
        evidence: Vec::new(),
    });
    let plan = plan_dependencies(&recipe, &ambiguous, &[]);
    assert_eq!(plan.status, DependencyPlanStatus::NeedsResolution);
    assert!(plan.components.is_empty());
    assert!(!plan.unresolved.is_empty());

    let uncertain = LocalComponent {
        sha256: "a".to_owned() + &"0".repeat(63),
        role: DependencyRole::DiffusionModel,
        size_bytes: Some(100),
        source: Some(unpinned_source),
        compatibility: LocalCompatibility::Uncertain,
    };
    let plan = plan_dependencies(
        &recipe,
        &detected(Architecture::StableDiffusion15),
        &[uncertain],
    );
    assert_eq!(plan.status, DependencyPlanStatus::NeedsResolution);
    assert_eq!(plan.components[0].status, DependencyStatus::Uncertain);
    assert!(plan.unresolved[0].contains("compatibility is not verified"));
}

#[test]
fn reuses_exact_pinned_imports_even_when_their_local_role_is_unknown() {
    let recipe = recipe();
    let diffusion_sha = "a".to_owned() + &"0".repeat(63);
    let vae_sha = "b".to_owned() + &"0".repeat(63);
    let local = [
        LocalComponent {
            sha256: diffusion_sha.clone(),
            role: DependencyRole::Unknown,
            size_bytes: Some(100),
            source: None,
            compatibility: LocalCompatibility::Uncertain,
        },
        local(
            DependencyRole::Vae,
            source("vae.safetensors", "b"),
            &vae_sha,
        ),
    ];

    let plan = plan_catalog_dependencies(&recipe, &local);

    assert_eq!(plan.status, DependencyPlanStatus::Complete);
    let diffusion = plan
        .components
        .iter()
        .find(|component| component.requirement_id == "diffusion")
        .unwrap();
    assert_eq!(diffusion.status, DependencyStatus::Cached);
    assert_eq!(
        diffusion.local_sha256.as_deref(),
        Some(diffusion_sha.as_str())
    );
}

#[test]
fn reports_multiple_local_matches_as_ambiguous_instead_of_choosing_one() {
    let recipe = recipe();
    let source = SourceReference::HuggingFace {
        repo_id: "owner/model".to_owned(),
        file: "model.safetensors".to_owned(),
        revision: Some("0123456789abcdef0123456789abcdef01234567".to_owned()),
        sha256: None,
    };
    let mut recipe = recipe;
    recipe
        .dependencies
        .iter_mut()
        .find(|dependency| dependency.id == "diffusion")
        .unwrap()
        .source = Some(source.clone());
    let local = [
        local(
            DependencyRole::DiffusionModel,
            source.clone(),
            &("a".to_owned() + &"0".repeat(63)),
        ),
        local(
            DependencyRole::DiffusionModel,
            source,
            &("c".to_owned() + &"0".repeat(63)),
        ),
    ];

    let plan = plan_dependencies(&recipe, &detected(Architecture::StableDiffusion15), &local);

    assert_eq!(plan.components[0].status, DependencyStatus::Ambiguous);
    assert_eq!(plan.status, DependencyPlanStatus::NeedsResolution);
}

#[test]
fn does_not_resolve_a_recipe_for_a_different_detected_architecture() {
    let recipe = recipe();
    let plan = plan_dependencies(&recipe, &detected(Architecture::Flux1), &[]);

    assert_eq!(plan.status, DependencyPlanStatus::NeedsResolution);
    assert!(plan.components.is_empty());
    assert!(plan.unresolved[0].contains("does not match"));
}

fn bundled_sd15() -> Recipe {
    parse_recipe(include_str!("../../../recipes/stable-diffusion-1-5.yaml")).unwrap()
}

#[test]
fn bundled_sd15_recipe_pins_a_single_checkpoint_with_digest_and_size() {
    let recipe = bundled_sd15();

    assert_eq!(recipe.dependencies.len(), 1);
    let checkpoint = &recipe.dependencies[0];
    assert_eq!(checkpoint.role, DependencyRole::Checkpoint);
    assert_eq!(checkpoint.size_bytes, Some(4_265_146_304));
    let Some(SourceReference::HuggingFace {
        revision, sha256, ..
    }) = &checkpoint.source
    else {
        panic!("bundled checkpoint must declare a Hugging Face source");
    };
    assert_eq!(revision.as_ref().map(String::len), Some(40));
    assert_eq!(sha256.as_ref().map(String::len), Some(64));
    assert!(recipe.license_hint.is_some());
}

#[test]
fn catalog_plans_download_missing_bundles_and_report_verified_cache_as_complete() {
    let recipe = bundled_sd15();
    let missing = plan_catalog_dependencies(&recipe, &[]);
    assert_eq!(missing, plan_catalog_dependencies(&recipe, &[]));
    assert_eq!(missing.status, DependencyPlanStatus::ReadyToDownload);
    assert_eq!(missing.components[0].status, DependencyStatus::Downloadable);
    assert_eq!(missing.components[0].size_bytes, Some(4_265_146_304));

    let source = recipe.dependencies[0].source.clone().unwrap();
    let SourceReference::HuggingFace { sha256, .. } = &source;
    let cached = plan_catalog_dependencies(
        &recipe,
        &[local(
            DependencyRole::Checkpoint,
            source.clone(),
            sha256.as_deref().unwrap(),
        )],
    );
    assert_eq!(cached.status, DependencyPlanStatus::Complete);
    assert_eq!(cached.components[0].status, DependencyStatus::Cached);
}

#[test]
fn catalog_plans_never_reuse_a_same_role_file_with_a_different_digest() {
    let recipe = bundled_sd15();
    let source = recipe.dependencies[0].source.clone().unwrap();
    let plan = plan_catalog_dependencies(
        &recipe,
        &[local(DependencyRole::Checkpoint, source, &"f".repeat(64))],
    );

    assert_eq!(plan.status, DependencyPlanStatus::ReadyToDownload);
    assert_eq!(plan.components[0].status, DependencyStatus::Downloadable);
}

#[test]
fn catalog_plans_mark_partially_cached_bundles_ready_and_empty_recipes_unresolved() {
    let recipe = recipe();
    let diffusion_sha = "a".to_owned() + &"0".repeat(63);
    let partial = plan_catalog_dependencies(
        &recipe,
        &[local(
            DependencyRole::DiffusionModel,
            source("model.safetensors", "a"),
            &diffusion_sha,
        )],
    );
    assert_eq!(partial.status, DependencyPlanStatus::ReadyToDownload);
    assert_eq!(
        partial
            .components
            .iter()
            .map(|component| component.status.clone())
            .collect::<Vec<_>>(),
        [DependencyStatus::Cached, DependencyStatus::Downloadable]
    );

    let empty = parse_recipe(include_str!("fixtures/recipes/sd15.yaml")).unwrap();
    let plan = plan_catalog_dependencies(&empty, &[]);
    assert_eq!(plan.status, DependencyPlanStatus::NeedsResolution);
    assert!(plan.unresolved[0].contains("no required components"));
}

#[test]
fn an_exact_digest_lora_counts_as_cached_even_though_adapter_compatibility_is_unverified() {
    let mut recipe = recipe();
    recipe.dependencies.push(ComponentRequirement {
        id: "style-lora".to_owned(),
        role: DependencyRole::Lora,
        text_encoder: None,
        source: Some(source("style.safetensors", "d")),
        size_bytes: Some(50),
        default_weight: Some(1.0),
    });
    let lora_sha = "d".to_owned() + &"0".repeat(63);
    let uncertain = |sha256: &str| LocalComponent {
        sha256: sha256.to_owned(),
        role: DependencyRole::Lora,
        size_bytes: Some(50),
        source: None,
        compatibility: LocalCompatibility::Uncertain,
    };

    let plan = plan_catalog_dependencies(&recipe, &[uncertain(&lora_sha)]);
    let lora = plan
        .components
        .iter()
        .find(|component| component.requirement_id == "style-lora")
        .unwrap();
    assert_eq!(lora.status, DependencyStatus::Cached);
    assert_eq!(lora.local_sha256.as_deref(), Some(lora_sha.as_str()));
    assert_eq!(plan.status, DependencyPlanStatus::ReadyToDownload);

    let other = plan_catalog_dependencies(&recipe, &[uncertain(&"e".repeat(64))]);
    let lora = other
        .components
        .iter()
        .find(|component| component.requirement_id == "style-lora")
        .unwrap();
    assert_eq!(lora.status, DependencyStatus::Downloadable);
}
