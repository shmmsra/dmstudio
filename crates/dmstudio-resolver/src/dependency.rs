use crate::{Architecture, ComponentRequirement, DependencyRole, DetectionOutcome, Recipe};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DependencyPlanStatus {
    Complete,
    ReadyToDownload,
    NeedsResolution,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DependencyStatus {
    Cached,
    Downloadable,
    Uncertain,
    Ambiguous,
    Unresolved,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LocalCompatibility {
    Verified,
    Uncertain,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalComponent {
    pub sha256: String,
    pub role: DependencyRole,
    pub size_bytes: Option<u64>,
    pub source: Option<crate::SourceReference>,
    pub compatibility: LocalCompatibility,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannedComponent {
    pub requirement_id: String,
    pub role: DependencyRole,
    pub status: DependencyStatus,
    pub source: Option<crate::SourceReference>,
    pub size_bytes: Option<u64>,
    pub local_sha256: Option<String>,
    pub explanation: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DependencyPlan {
    pub recipe_id: String,
    pub recipe_revision: u64,
    pub architecture: Architecture,
    pub status: DependencyPlanStatus,
    pub components: Vec<PlannedComponent>,
    pub unresolved: Vec<String>,
}

pub fn plan_dependencies(
    recipe: &Recipe,
    detection: &DetectionOutcome,
    local_components: &[LocalComponent],
) -> DependencyPlan {
    let mut unresolved = Vec::new();
    let architecture_matches = match detection {
        DetectionOutcome::Detected(detection) if detection.architecture == recipe.architecture => {
            true
        }
        DetectionOutcome::Detected(_) => {
            unresolved.push("Detected architecture does not match the recipe.".to_owned());
            false
        }
        DetectionOutcome::Ambiguous(ambiguity) => {
            unresolved.push(format!(
                "Model detection is ambiguous: {}",
                ambiguity.reason
            ));
            false
        }
        DetectionOutcome::Unsupported(reason) => {
            unresolved.push(format!("Model is unsupported: {}", reason.reason));
            false
        }
    };

    if !architecture_matches {
        return DependencyPlan {
            recipe_id: recipe.id.clone(),
            recipe_revision: recipe.revision,
            architecture: recipe.architecture.clone(),
            status: DependencyPlanStatus::NeedsResolution,
            components: Vec::new(),
            unresolved,
        };
    }
    plan_recipe_components(recipe, local_components, unresolved)
}

/// Plans the complete component bundle declared by a trusted catalog recipe
/// when no local model has been detected.
pub fn plan_catalog_dependencies(
    recipe: &Recipe,
    local_components: &[LocalComponent],
) -> DependencyPlan {
    plan_recipe_components(recipe, local_components, Vec::new())
}

fn plan_recipe_components(
    recipe: &Recipe,
    local_components: &[LocalComponent],
    mut unresolved: Vec<String>,
) -> DependencyPlan {
    if recipe.dependencies.is_empty() {
        unresolved.push("Recipe declares no required components.".to_owned());
    }

    let mut requirements = recipe.dependencies.iter().collect::<Vec<_>>();
    requirements.sort_by(|left, right| left.id.cmp(&right.id));
    let components = requirements
        .into_iter()
        .map(|requirement| plan_component(requirement, local_components))
        .collect::<Vec<_>>();

    unresolved.extend(
        components
            .iter()
            .filter(|component| {
                matches!(
                    component.status,
                    DependencyStatus::Uncertain
                        | DependencyStatus::Ambiguous
                        | DependencyStatus::Unresolved
                )
            })
            .map(|component| format!("{}: {}", component.requirement_id, component.explanation)),
    );

    let status = if !unresolved.is_empty() {
        DependencyPlanStatus::NeedsResolution
    } else if components
        .iter()
        .all(|component| component.status == DependencyStatus::Cached)
    {
        DependencyPlanStatus::Complete
    } else {
        DependencyPlanStatus::ReadyToDownload
    };

    DependencyPlan {
        recipe_id: recipe.id.clone(),
        recipe_revision: recipe.revision,
        architecture: recipe.architecture.clone(),
        status,
        components,
        unresolved,
    }
}

fn plan_component(
    requirement: &ComponentRequirement,
    local_components: &[LocalComponent],
) -> PlannedComponent {
    let mut candidates = local_components
        .iter()
        .filter(|component| component.role == requirement.role)
        .collect::<Vec<_>>();
    candidates.sort_by(|left, right| left.sha256.cmp(&right.sha256));

    let verified = candidates
        .iter()
        .filter(|component| {
            component.compatibility == LocalCompatibility::Verified
                && matches_requirement(requirement, component)
        })
        .collect::<Vec<_>>();
    if verified.len() == 1 {
        let component = verified[0];
        return planned(
            requirement,
            DependencyStatus::Cached,
            Some(component.sha256.clone()),
            "A locally stored component matches the declared requirement.",
        );
    }
    if verified.len() > 1 {
        return planned(
            requirement,
            DependencyStatus::Ambiguous,
            None,
            "Multiple local components match this requirement.",
        );
    }

    let uncertain = candidates
        .iter()
        .filter(|component| matches_requirement(requirement, component))
        .collect::<Vec<_>>();
    if uncertain.len() > 1 {
        return planned(
            requirement,
            DependencyStatus::Ambiguous,
            None,
            "Multiple local components have uncertain compatibility.",
        );
    }
    if let Some(component) = uncertain.first() {
        // An adapter's family fit is never verified, but a pinned digest proves
        // it is the exact file the recipe ships (DMS-020).
        if requirement.role == DependencyRole::Lora && requirement_pins_sha256(requirement) {
            return planned(
                requirement,
                DependencyStatus::Cached,
                Some(component.sha256.clone()),
                "A locally stored adapter has the declared digest.",
            );
        }
        return planned(
            requirement,
            DependencyStatus::Uncertain,
            Some(component.sha256.clone()),
            "A local component may match, but compatibility is not verified.",
        );
    }
    if let Some(source) = &requirement.source {
        return PlannedComponent {
            requirement_id: requirement.id.clone(),
            role: requirement.role,
            status: DependencyStatus::Downloadable,
            source: Some(source.clone()),
            size_bytes: requirement.size_bytes,
            local_sha256: None,
            explanation: "No compatible local component is available; a declared source can be fetched after confirmation.".to_owned(),
        };
    }
    planned(
        requirement,
        DependencyStatus::Unresolved,
        None,
        "No compatible local component or supported source is declared.",
    )
}

fn requirement_pins_sha256(requirement: &ComponentRequirement) -> bool {
    matches!(
        &requirement.source,
        Some(crate::SourceReference::HuggingFace {
            sha256: Some(_),
            ..
        })
    )
}

fn matches_requirement(requirement: &ComponentRequirement, component: &LocalComponent) -> bool {
    let Some(source) = &requirement.source else {
        return false;
    };
    match source {
        crate::SourceReference::HuggingFace {
            repo_id,
            file,
            revision,
            sha256,
        } => {
            if let Some(expected) = sha256 {
                return expected.eq_ignore_ascii_case(&component.sha256);
            }
            component.source.as_ref().is_some_and(|local_source| {
                matches!(
                    local_source,
                    crate::SourceReference::HuggingFace {
                        repo_id: local_repo,
                        file: local_file,
                        revision: local_revision,
                        sha256: local_sha,
                    } if repo_id == local_repo
                        && file == local_file
                        && (revision.is_none() || revision == local_revision)
                        && local_sha.is_none()
                )
            })
        }
    }
}

fn planned(
    requirement: &ComponentRequirement,
    status: DependencyStatus,
    local_sha256: Option<String>,
    explanation: &str,
) -> PlannedComponent {
    PlannedComponent {
        requirement_id: requirement.id.clone(),
        role: requirement.role,
        status,
        source: requirement.source.clone(),
        size_bytes: requirement.size_bytes,
        local_sha256,
        explanation: explanation.to_owned(),
    }
}
