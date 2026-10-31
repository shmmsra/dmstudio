use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

mod dependency;
pub mod estimate;
pub mod fit;
mod generation;
mod header;
mod recipe;

pub use dependency::{
    plan_catalog_dependencies, plan_dependencies, DependencyPlan, DependencyPlanStatus,
    DependencyStatus, LocalCompatibility, LocalComponent, PlannedComponent,
};
pub use estimate::{estimate_memory, EstimateQuery, EstimateStatus, FitEstimate};
pub use fit::{
    estimate_fit, parse_measured_profiles, FitProfile, FitQuery, FitResult, FitStatus, GpuMemory,
    GpuMemoryKind, HardwareSnapshot, MemoryRequirement, ValidatedOffloadProfile, WorkloadIdentity,
};
pub use generation::{
    generation_options, validate_generation_settings, GenerationOptions, GenerationSettings,
    GenerationSettingsError, NumericBounds, ResolutionPreset, DIMENSION_MULTIPLE,
};
use header::{parse_gguf_header, parse_safetensors_header};
pub use recipe::{
    parse_recipe, AllowedCategory, CategoricalParameter, ComponentRequirement, DependencyRole,
    Deprecation, DetectionPredicate, DetectionRule, DetectionSpec, GenerationDefaults,
    GenerationProfile, GenerationStatus, NumericParameter, NumericRange, ParameterConstraints,
    Provenance, Recipe, RecipeError, RecipeStatus, Runtime, RuntimeCompatibility, RuntimeFlag,
    SourceReference, ValidationEvidence, VersionRange,
};

pub const RESOLVER_API_VERSION: &str = "1.0";

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Architecture {
    #[serde(rename = "stable-diffusion-1.5")]
    StableDiffusion15,
    #[serde(rename = "stable-diffusion-xl")]
    StableDiffusionXl,
    #[serde(rename = "flux.1")]
    Flux1,
}

impl Architecture {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::StableDiffusion15 => "stable-diffusion-1.5",
            Self::StableDiffusionXl => "stable-diffusion-xl",
            Self::Flux1 => "flux.1",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ComponentRole {
    DiffusionModel,
    TextEncoder,
    Vae,
    Lora,
    Unknown,
}

impl ComponentRole {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::DiffusionModel => "diffusion-model",
            Self::TextEncoder => "text-encoder",
            Self::Vae => "vae",
            Self::Lora => "lora",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FileFormat {
    SafeTensors,
    Gguf,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Confidence {
    High,
    Medium,
    Low,
}

impl Confidence {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::High => "high",
            Self::Medium => "medium",
            Self::Low => "low",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Evidence {
    pub rule_id: String,
    pub tensor_name: String,
    pub observed_dtype: String,
    pub observed_shape: Vec<u64>,
    pub interpretation: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TensorSignature {
    pub name: String,
    pub dtype: String,
    pub shape: Vec<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Detection {
    pub architecture: Architecture,
    pub component_role: ComponentRole,
    pub format: FileFormat,
    pub precision: Option<String>,
    pub quantization: Option<String>,
    pub confidence: Confidence,
    pub evidence: Vec<Evidence>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ambiguity {
    pub reason: String,
    pub candidates: Vec<Architecture>,
    pub evidence: Vec<Evidence>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnsupportedReason {
    pub code: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", content = "details", rename_all = "snake_case")]
pub enum DetectionOutcome {
    Detected(Detection),
    Ambiguous(Ambiguity),
    Unsupported(UnsupportedReason),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolverResponse {
    pub api_version: String,
    #[serde(flatten)]
    pub outcome: DetectionOutcome,
}

impl ResolverResponse {
    pub fn new(outcome: DetectionOutcome) -> Self {
        Self {
            api_version: RESOLVER_API_VERSION.to_owned(),
            outcome,
        }
    }
}

pub fn detect_safetensors_header(
    file_name: &str,
    header: &[u8],
    recipes: &[Recipe],
) -> DetectionOutcome {
    if is_unsupported_checkpoint_name(file_name) {
        return unsupported(
            "unsupported_checkpoint_format",
            ".ckpt, .pt, and .bin checkpoints are unsupported and are never deserialized.",
        );
    }
    let tensors = match parse_safetensors_header(header) {
        Ok(tensors) => tensors,
        Err(error) => return unsupported(error.code, error.reason),
    };
    detect_tensor_signatures(file_name, FileFormat::SafeTensors, &tensors, recipes)
}

pub fn detect_gguf_header(file_name: &str, header: &[u8], recipes: &[Recipe]) -> DetectionOutcome {
    if is_unsupported_checkpoint_name(file_name) {
        return unsupported(
            "unsupported_checkpoint_format",
            ".ckpt, .pt, and .bin checkpoints are unsupported and are never deserialized.",
        );
    }
    let tensors = match parse_gguf_header(header) {
        Ok(tensors) => tensors,
        Err(error) => return unsupported(error.code, error.reason),
    };
    detect_tensor_signatures(file_name, FileFormat::Gguf, &tensors, recipes)
}

pub fn detect_tensor_signatures(
    file_name: &str,
    format: FileFormat,
    tensors: &[TensorSignature],
    recipes: &[Recipe],
) -> DetectionOutcome {
    if is_unsupported_checkpoint_name(file_name) {
        return unsupported(
            "unsupported_checkpoint_format",
            ".ckpt, .pt, and .bin checkpoints are unsupported and are never deserialized.",
        );
    }
    if tensors.is_empty() {
        return unsupported(
            "no_tensors",
            "Model header contains no usable tensor entries.",
        );
    }

    detect_from_recipes(format, tensors, recipes)
}

fn is_unsupported_checkpoint_name(file_name: &str) -> bool {
    matches!(
        file_name
            .rsplit('.')
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str(),
        "bin" | "ckpt" | "pt"
    )
}

struct RecipeMatch<'a> {
    recipe: &'a Recipe,
    matched_rules: usize,
    matched_tensors: usize,
    evidence: Vec<Evidence>,
}

fn detect_from_recipes(
    format: FileFormat,
    tensors: &[TensorSignature],
    recipes: &[Recipe],
) -> DetectionOutcome {
    let mut matches = Vec::new();
    for recipe in recipes {
        if recipe.detection.minimum_matches == 0
            || recipe.detection.minimum_matches > recipe.detection.rules.len()
            || recipe
                .detection
                .rules
                .iter()
                .any(|rule| rule.all.is_empty())
        {
            return unsupported(
                "invalid_recipe",
                "Recipe detection rules are incomplete or have an invalid minimum match count.",
            );
        }
        let evidence = recipe
            .detection
            .rules
            .iter()
            .filter_map(|rule| {
                let tensor = tensors.iter().find(|tensor| {
                    rule.all
                        .iter()
                        .all(|predicate| predicate_matches(predicate, tensor))
                })?;
                Some(Evidence {
                    rule_id: rule.id.clone(),
                    tensor_name: tensor.name.clone(),
                    observed_dtype: tensor.dtype.clone(),
                    observed_shape: tensor.shape.clone(),
                    interpretation: format!(
                        "Matched recipe '{}' detection rule '{}'.",
                        recipe.id, rule.id
                    ),
                })
            })
            .collect::<Vec<_>>();
        if !evidence.is_empty() {
            let matched_tensors = evidence
                .iter()
                .map(|record| record.tensor_name.as_str())
                .collect::<BTreeSet<_>>()
                .len();
            matches.push(RecipeMatch {
                recipe,
                matched_rules: evidence.len(),
                matched_tensors,
                evidence,
            });
        }
    }

    let mut candidates = BTreeMap::<&str, Architecture>::new();
    for candidate in &matches {
        candidates
            .entry(candidate.recipe.architecture.as_str())
            .or_insert_with(|| candidate.recipe.architecture.clone());
    }
    let all_evidence = matches
        .iter()
        .flat_map(|candidate| candidate.evidence.iter().cloned())
        .collect::<Vec<_>>();

    if candidates.len() > 1 {
        return DetectionOutcome::Ambiguous(Ambiguity {
            reason: "Conflicting recipe architecture signatures were found.".to_owned(),
            candidates: candidates.into_values().collect(),
            evidence: all_evidence,
        });
    }
    let Some((architecture_name, architecture)) = candidates.into_iter().next() else {
        return unsupported(
            "unknown_architecture",
            "No configured recipe detection rule matched the model header.",
        );
    };

    let matching_recipes = matches
        .iter()
        .filter(|candidate| candidate.recipe.architecture.as_str() == architecture_name)
        .collect::<Vec<_>>();
    let Some(best_match) = matching_recipes
        .iter()
        .filter(|candidate| {
            candidate.matched_rules >= candidate.recipe.detection.minimum_matches
                && candidate.matched_tensors >= 2
        })
        .max_by_key(|candidate| (candidate.matched_rules, candidate.matched_tensors))
    else {
        return DetectionOutcome::Ambiguous(Ambiguity {
            reason: "Recipe evidence was incomplete or did not include two independent tensors."
                .to_owned(),
            candidates: vec![architecture],
            evidence: all_evidence,
        });
    };
    let mut evidence = best_match.evidence.clone();
    let (component_role, role_evidence) = component_role(tensors);
    evidence.extend(role_evidence);
    let dtypes = tensors
        .iter()
        .map(|tensor| tensor.dtype.as_str())
        .collect::<BTreeSet<_>>();
    let precision = precision_for_dtypes(&dtypes);
    let quantization = quantization_for_dtypes(&dtypes, &format);
    if let Some(quantization) = &quantization {
        if let Some(tensor) = tensors.iter().find(|tensor| tensor.dtype == *quantization) {
            evidence.push(Evidence {
                rule_id: "gguf.tensor-type.v1".to_owned(),
                tensor_name: tensor.name.clone(),
                observed_dtype: tensor.dtype.clone(),
                observed_shape: tensor.shape.clone(),
                interpretation: format!(
                    "GGUF tensor metadata declares the uniform quantization type {quantization}."
                ),
            });
        }
    }
    let confidence = Confidence::High;

    DetectionOutcome::Detected(Detection {
        architecture: best_match.recipe.architecture.clone(),
        component_role,
        format,
        precision,
        quantization,
        confidence,
        evidence,
        warnings: Vec::new(),
    })
}

fn predicate_matches(predicate: &DetectionPredicate, tensor: &TensorSignature) -> bool {
    match predicate {
        DetectionPredicate::TensorNameExact { value } => tensor.name == *value,
        DetectionPredicate::TensorNamePrefix { value } => tensor.name.starts_with(value),
        DetectionPredicate::TensorNameSuffix { value } => tensor.name.ends_with(value),
        DetectionPredicate::ShapeDimensionEquals { axis, value } => {
            tensor.shape.get(*axis) == Some(value)
        }
    }
}

fn component_role(tensors: &[TensorSignature]) -> (ComponentRole, Vec<Evidence>) {
    let role_signals = tensors
        .iter()
        .filter_map(|tensor| component_role_for_name(&tensor.name).map(|role| (role, tensor)))
        .collect::<Vec<_>>();
    let roles = role_signals
        .iter()
        .map(|(role, _)| role.clone())
        .collect::<BTreeSet<_>>();
    let evidence = role_signals
        .iter()
        .map(|(role, tensor)| Evidence {
            rule_id: "component-role-name.v1".to_owned(),
            tensor_name: tensor.name.clone(),
            observed_dtype: tensor.dtype.clone(),
            observed_shape: tensor.shape.clone(),
            interpretation: format!(
                "Recognized tensor-name convention suggests the {} component role.",
                role.as_str()
            ),
        })
        .collect();
    if roles.len() == 1 {
        (
            roles.into_iter().next().unwrap_or(ComponentRole::Unknown),
            evidence,
        )
    } else {
        (ComponentRole::Unknown, evidence)
    }
}

fn component_role_for_name(name: &str) -> Option<ComponentRole> {
    if name.starts_with("lora_") || name.contains(".lora_") {
        Some(ComponentRole::Lora)
    } else if name.starts_with("conditioner.embedders.")
        || name.starts_with("text_encoder.")
        || name.starts_with("text_encoders.")
    {
        Some(ComponentRole::TextEncoder)
    } else if name.starts_with("first_stage_model.") || name.starts_with("vae.") {
        Some(ComponentRole::Vae)
    } else if name.starts_with("model.diffusion_model.")
        || name.starts_with("diffusion_model.")
        || name.starts_with("unet.")
        || name.starts_with("down_blocks.")
        || name.starts_with("double_blocks.")
        || name.starts_with("single_blocks.")
        || name == "img_in.weight"
    {
        Some(ComponentRole::DiffusionModel)
    } else {
        None
    }
}

fn precision_for_dtypes(dtypes: &BTreeSet<&str>) -> Option<String> {
    let values = dtypes
        .iter()
        .map(|dtype| match *dtype {
            "F16" => Some("float16"),
            "BF16" => Some("bfloat16"),
            "F32" => Some("float32"),
            _ => None,
        })
        .collect::<Option<BTreeSet<_>>>()?;
    if values.len() == 1 {
        values.into_iter().next().map(str::to_owned)
    } else {
        Some("mixed".to_owned())
    }
}

fn quantization_for_dtypes(dtypes: &BTreeSet<&str>, format: &FileFormat) -> Option<String> {
    if *format != FileFormat::Gguf || dtypes.len() != 1 {
        return None;
    }
    let dtype = dtypes.iter().next()?;
    if dtype.starts_with("Q")
        || dtype.starts_with("IQ")
        || dtype.starts_with("TQ")
        || matches!(*dtype, "MXFP4" | "NVFP4")
    {
        Some((*dtype).to_owned())
    } else {
        None
    }
}

fn unsupported(code: &str, reason: &str) -> DetectionOutcome {
    DetectionOutcome::Unsupported(UnsupportedReason {
        code: code.to_owned(),
        reason: reason.to_owned(),
    })
}
