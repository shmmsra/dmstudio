use dmstudio_resolver::{
    parse_recipe, plan_dependencies, Architecture, ComponentRequirement, ComponentRole,
    DependencyPlanStatus, DependencyRole, DependencyStatus, Detection, DetectionOutcome,
    FileFormat, LocalCompatibility, LocalComponent, Recipe, SourceReference,
};

fn recipe() -> Recipe {
    let mut recipe = parse_recipe(include_str!("fixtures/recipes/sd15.yaml")).unwrap();
    recipe.dependencies = vec![
        ComponentRequirement {
            id: "vae".to_owned(),
            role: DependencyRole::Vae,
            source: Some(source("vae.safetensors", "b")),
            size_bytes: Some(200),
        },
        ComponentRequirement {
            id: "diffusion".to_owned(),
            role: DependencyRole::DiffusionModel,
            source: Some(source("model.safetensors", "a")),
            size_bytes: Some(100),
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
    let recipe = recipe();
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
        source: Some(source("model.safetensors", "a")),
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
