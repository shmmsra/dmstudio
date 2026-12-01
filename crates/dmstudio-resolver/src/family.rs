//! Model-family settings cards (DMS-043): one set of generation defaults,
//! ranges, and presets per architecture, applied to any complete single-file
//! checkpoint the resolver identifies confidently as that family.

use crate::generation::{options_from, DIMENSION_MULTIPLE};
use crate::recipe::{
    invalid, is_slug, is_unique, validate_detection, validate_generation, validate_parameters,
    validate_provenance, validate_rules, validate_runtime_compatibility, DetectionRule,
    DetectionSpec, GenerationProfile, GenerationStatus, NumericParameter, ParameterConstraints,
    Provenance, RecipeError, RuntimeCompatibility,
};
use crate::{
    Architecture, ComponentRequirement, ComponentRole, Confidence, DetectionOutcome,
    GenerationOptions, GenerationSettingsError, ModelSlot, Recipe, ResolutionPreset,
};
use serde::{Deserialize, Serialize};

const FAMILY_SCHEMA_VERSION: u32 = 1;
pub const VALIDATED_SD15_STANDARD_SHA256: &str =
    "6ce0161689b3853acaa03779ec93eafe75a02f4ced659bee03f50797806fa2fa";
pub const VALIDATED_SDXL_STANDARD_SHA256: &str =
    "31e35c80fc4829d14f90153f4c74cd59c90b779f6afe05a74cd6120b893f7e5b";

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelFamily {
    pub schema_version: u32,
    pub id: String,
    pub revision: u64,
    pub display_name: String,
    pub architecture: Architecture,
    pub runtime_compatibility: RuntimeCompatibility,
    pub provenance: Provenance,
    pub detection: DetectionSpec,
    pub parameters: ParameterConstraints,
    pub generation: GenerationProfile,
    pub presets: Vec<ResolutionPreset>,
    /// Rules every ready checkpoint of this family must match, such as the
    /// text-to-image UNet input width that excludes inpainting variants.
    #[serde(default)]
    pub checkpoint_requirements: Vec<DetectionRule>,
    /// Files a multi-file model of this family must provide, by runtime slot
    /// (DMS-040). Empty when the family has no multi-file setups.
    #[serde(default)]
    pub required_components: Vec<ModelSlot>,
}

/// The detection rules of one recipe or family card.
#[derive(Debug, Clone, Copy)]
pub struct DetectionProfile<'a> {
    pub id: &'a str,
    pub architecture: &'a Architecture,
    pub detection: &'a DetectionSpec,
    /// Evaluated for the detected architecture and recorded as evidence.
    pub checkpoint_requirements: &'a [DetectionRule],
}

impl ModelFamily {
    pub fn detection_profile(&self) -> DetectionProfile<'_> {
        DetectionProfile {
            id: &self.id,
            architecture: &self.architecture,
            detection: &self.detection,
            checkpoint_requirements: &self.checkpoint_requirements,
        }
    }
}

pub fn parse_model_family(yaml: &str) -> Result<ModelFamily, RecipeError> {
    let family: ModelFamily = yaml_serde::from_str(yaml)
        .map_err(|error| RecipeError(format!("invalid model family YAML: {error}")))?;
    validate_family(&family)?;
    Ok(family)
}

fn validate_family(family: &ModelFamily) -> Result<(), RecipeError> {
    if family.schema_version != FAMILY_SCHEMA_VERSION {
        return invalid("unsupported model family schema version");
    }
    if !is_slug(&family.id) || family.display_name.trim().is_empty() {
        return invalid("model family id or display name is invalid");
    }
    if family.revision == 0 {
        return invalid("model family revision must be a positive immutable revision");
    }
    validate_runtime_compatibility(&family.runtime_compatibility)?;
    validate_provenance(&family.provenance)?;
    validate_detection(&family.detection)?;
    validate_rules(&family.checkpoint_requirements)?;
    if !is_unique(
        family
            .detection
            .rules
            .iter()
            .chain(&family.checkpoint_requirements)
            .map(|rule| rule.id.as_str()),
    ) {
        return invalid("checkpoint requirement ids must differ from detection rule ids");
    }
    if !is_unique(family.required_components.iter().map(|slot| slot.as_str())) {
        return invalid("required component slots must be unique");
    }
    if !family.required_components.is_empty()
        && (family.required_components.contains(&ModelSlot::Checkpoint)
            || !family
                .required_components
                .contains(&ModelSlot::DiffusionModel))
    {
        return invalid("required components must include a diffusion model and no checkpoint");
    }
    validate_parameters(&family.parameters)?;
    validate_generation(&family.generation, &family.parameters)?;
    if family.generation.status == GenerationStatus::Verified
        && family.runtime_compatibility.versions.is_empty()
    {
        return invalid("verified family defaults require an exact runtime version");
    }
    if !is_unique(family.presets.iter().map(|preset| preset.label.as_str())) {
        return invalid("model family preset labels must be unique");
    }
    let within = |parameter, value: u32| {
        family
            .parameters
            .numeric
            .get(&parameter)
            .is_none_or(|range| {
                range
                    .minimum
                    .is_none_or(|minimum| f64::from(value) >= minimum)
                    && range
                        .maximum
                        .is_none_or(|maximum| f64::from(value) <= maximum)
            })
    };
    for preset in &family.presets {
        if preset.label.trim().is_empty()
            || preset.width == 0
            || preset.height == 0
            || !preset.width.is_multiple_of(DIMENSION_MULTIPLE)
            || !preset.height.is_multiple_of(DIMENSION_MULTIPLE)
            || !within(NumericParameter::Width, preset.width)
            || !within(NumericParameter::Height, preset.height)
        {
            return invalid(
                "model family presets need a label and in-range sizes in multiples of 64",
            );
        }
    }
    Ok(())
}

/// The slots a multi-file recipe still has to declare to be complete for its
/// family. Errors when the family has no multi-file setups or the recipe
/// declares a slot the family does not use. Qwen 2.1 reference recipes add
/// their required vision encoder to the family's text-to-image stack.
pub fn missing_required_components(
    family: &ModelFamily,
    recipe: &Recipe,
) -> Result<Vec<ModelSlot>, String> {
    if family.required_components.is_empty() {
        return Err(format!(
            "{} has no multi-file setups in this version.",
            family.display_name
        ));
    }
    let declared = recipe
        .dependencies
        .iter()
        .filter_map(ComponentRequirement::slot)
        .collect::<Vec<_>>();
    if let Some(extra) = declared.iter().find(|slot| {
        !(family.required_components.contains(slot)
            || recipe.reference_image
                && recipe.architecture == Architecture::QwenImage21
                && family.architecture == Architecture::QwenImage21
                && **slot == ModelSlot::LlmVision)
    }) {
        return Err(format!(
            "{} setups don't use a {} file in this version.",
            family.display_name,
            extra.as_str()
        ));
    }
    Ok(family
        .required_components
        .iter()
        .copied()
        .filter(|slot| !declared.contains(slot))
        .collect())
}

/// Returns the family's generation options, or an error when its defaults are
/// not verified.
pub fn family_generation_options(
    family: &ModelFamily,
) -> Result<GenerationOptions, GenerationSettingsError> {
    options_from(
        &family.display_name,
        &family.parameters,
        &family.generation,
        &family.presets,
    )
}

/// Whether a detected file can generate on its own with its family's defaults.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "status",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum FileUsability {
    /// A confident, complete single-file checkpoint whose family has verified defaults.
    Ready {
        architecture: Architecture,
        family_id: String,
        family_revision: u64,
    },
    /// Not a model type DM Studio recognizes, or a file it cannot read safely.
    Unrecognized { code: String, reason: String },
    /// Detection could not identify the file confidently.
    Ambiguous { reason: String },
    /// A recognized part of a model (for example a VAE) that cannot generate alone.
    Incomplete {
        architecture: Architecture,
        role: ComponentRole,
    },
    /// A recognized checkpoint whose family has no verified defaults yet.
    FamilyNotSupported { architecture: Architecture },
    /// A checkpoint of a supported family that fails one of its requirements,
    /// for example an inpainting or instruct-edit variant.
    VariantNotSupported {
        architecture: Architecture,
        requirement_id: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InpaintingCheckpoint {
    pub architecture: Architecture,
    pub family_id: String,
    pub family_revision: u64,
    pub inpainting_only: bool,
}

/// True when an SD 1.5 or SDXL detection records a 9-channel UNet input: the
/// dedicated inpainting layout (latent, mask, and masked-image latent).
/// Instruct-edit checkpoints use 8 channels and are not included.
pub fn is_dedicated_inpainting_checkpoint(outcome: &DetectionOutcome) -> bool {
    let DetectionOutcome::Detected(detection) = outcome else {
        return false;
    };
    matches!(
        detection.architecture,
        Architecture::StableDiffusion15 | Architecture::StableDiffusionXl
    ) && detection.evidence.iter().any(|evidence| {
        evidence.rule_id == "unet-input-channels-v1" && evidence.observed_shape.get(1) == Some(&9)
    })
}

/// Standard checkpoint readiness, extended to dedicated 9-channel inpainting
/// checkpoints of the same families. Those are usable only with a mask.
pub fn inpainting_checkpoint_usability(
    outcome: &DetectionOutcome,
    families: &[ModelFamily],
) -> Option<InpaintingCheckpoint> {
    match file_usability(outcome, families) {
        FileUsability::Ready {
            architecture,
            family_id,
            family_revision,
        } if matches!(
            architecture,
            Architecture::StableDiffusion15 | Architecture::StableDiffusionXl
        ) =>
        {
            Some(InpaintingCheckpoint {
                architecture,
                family_id,
                family_revision,
                inpainting_only: false,
            })
        }
        FileUsability::VariantNotSupported { architecture, .. }
            if is_dedicated_inpainting_checkpoint(outcome) =>
        {
            let family = families.iter().find(|family| {
                family.architecture == architecture && family_generation_options(family).is_ok()
            })?;
            Some(InpaintingCheckpoint {
                architecture,
                family_id: family.id.clone(),
                family_revision: family.revision,
                inpainting_only: true,
            })
        }
        _ => None,
    }
}

/// The single rule deciding whether a file is ready to generate. My models,
/// pre-download compatibility checks, and the generation screen all use it.
pub fn file_usability(outcome: &DetectionOutcome, families: &[ModelFamily]) -> FileUsability {
    let detection = match outcome {
        DetectionOutcome::Detected(detection) => detection,
        DetectionOutcome::Ambiguous(ambiguity) => {
            return FileUsability::Ambiguous {
                reason: ambiguity.reason.clone(),
            }
        }
        DetectionOutcome::Unsupported(reason) => {
            return FileUsability::Unrecognized {
                code: reason.code.clone(),
                reason: reason.reason.clone(),
            }
        }
    };
    if detection.confidence != Confidence::High {
        return FileUsability::Ambiguous {
            reason: "The model type was not identified with high confidence.".to_owned(),
        };
    }
    if detection.component_role != ComponentRole::Checkpoint {
        return FileUsability::Incomplete {
            architecture: detection.architecture.clone(),
            role: detection.component_role.clone(),
        };
    }
    let Some(family) = families.iter().find(|family| {
        family.architecture == detection.architecture && family_generation_options(family).is_ok()
    }) else {
        return FileUsability::FamilyNotSupported {
            architecture: detection.architecture.clone(),
        };
    };
    if let Some(unmet) = family.checkpoint_requirements.iter().find(|requirement| {
        !detection
            .evidence
            .iter()
            .any(|evidence| evidence.rule_id == requirement.id)
    }) {
        return FileUsability::VariantNotSupported {
            architecture: detection.architecture.clone(),
            requirement_id: unmet.id.clone(),
        };
    }
    FileUsability::Ready {
        architecture: detection.architecture.clone(),
        family_id: family.id.clone(),
        family_revision: family.revision,
    }
}
