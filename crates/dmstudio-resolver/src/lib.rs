use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

mod dependency;
pub mod estimate;
mod family;
pub mod fit;
mod generation;
mod header;
mod lora;
mod parity;
mod recipe;
mod recipe_lock;
mod setup;

pub use setup::{
    setup_stack_problems, CustomSetup, SetupFile, SetupLora, SetupProfile, SetupProfileKind,
    SetupPrompt,
};

pub use dependency::{
    plan_catalog_dependencies, plan_dependencies, DependencyPlan, DependencyPlanStatus,
    DependencyStatus, LocalCompatibility, LocalComponent, PlannedComponent,
};
pub use estimate::{estimate_memory, EstimateQuery, EstimateStatus, FitEstimate};
pub use family::{
    family_generation_options, file_usability, inpainting_checkpoint_usability,
    is_dedicated_inpainting_checkpoint, missing_required_components, parse_model_family,
    DetectionProfile, FileUsability, InpaintingCheckpoint, ModelFamily,
    VALIDATED_SD15_STANDARD_SHA256, VALIDATED_SDXL_STANDARD_SHA256,
};
pub use fit::{
    estimate_fit, parse_measured_profiles, FitProfile, FitQuery, FitResult, FitStatus, GpuMemory,
    GpuMemoryKind, HardwareSnapshot, MemoryRequirement, ValidatedOffloadProfile, WorkloadIdentity,
};
pub use generation::{
    generation_options, validate_generation_settings, GenerationOptions, GenerationSettings,
    GenerationSettingsError, NumericBounds, ResolutionPreset, DIMENSION_MULTIPLE,
};
use header::{parse_gguf_header, parse_safetensors_header};
pub use lora::{
    assess_lora_compatibility, detect_lora_safetensors_header, LoraCompatibility, LoraDetection,
    LoraDetectionOutcome,
};
pub use parity::{
    check_stable_parity, parse_parity_manifest, ssim, ParityAcceptance, ParityCase, ParityError,
    ParityManifest, ParityMetric, ReferenceProvenance, RgbImage,
};
pub use recipe::{
    parse_recipe, AllowedCategory, CategoricalParameter, ComponentRequirement, DependencyRole,
    Deprecation, DetectionPredicate, DetectionRule, DetectionSpec, GatedAccess, GenerationDefaults,
    GenerationProfile, GenerationStatus, ModelSlot, NumericParameter, NumericRange,
    ParameterConstraints, Provenance, Recipe, RecipeError, RecipeStatus, Runtime,
    RuntimeCompatibility, RuntimeFlag, SamplePrompt, SourceReference, TextEncoderKind,
    ValidationEvidence, VersionRange, LORA_WEIGHT_RANGE, MAX_RECIPE_LORAS,
};
pub use recipe_lock::{
    check_bundled_data, parse_recipe_lock, BundledData, BundledKind, RecipeLock, RecipeLockEntry,
    RecipeLockError,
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
    #[serde(rename = "moss-image")]
    MossImage,
    #[serde(rename = "krea-2")]
    Krea2,
    #[serde(rename = "qwen-image")]
    QwenImage,
    #[serde(rename = "qwen-image-2-1")]
    QwenImage21,
}

impl Architecture {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::StableDiffusion15 => "stable-diffusion-1.5",
            Self::StableDiffusionXl => "stable-diffusion-xl",
            Self::Flux1 => "flux.1",
            Self::MossImage => "moss-image",
            Self::Krea2 => "krea-2",
            Self::QwenImage => "qwen-image",
            Self::QwenImage21 => "qwen-image-2-1",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ComponentRole {
    /// A complete single-file checkpoint: diffusion model, text encoder, and VAE.
    Checkpoint,
    DiffusionModel,
    TextEncoder,
    Vae,
    Lora,
    Unknown,
}

impl ComponentRole {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Checkpoint => "checkpoint",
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

impl Recipe {
    pub fn detection_profile(&self) -> DetectionProfile<'_> {
        DetectionProfile {
            id: &self.id,
            architecture: &self.architecture,
            detection: &self.detection,
            checkpoint_requirements: &[],
        }
    }
}

fn recipe_profiles(recipes: &[Recipe]) -> Vec<DetectionProfile<'_>> {
    recipes.iter().map(Recipe::detection_profile).collect()
}

const UNSAFE_CHECKPOINT_REASON: &str =
    ".ckpt, .pt, and .bin checkpoints are unsupported and are never deserialized.";

pub fn detect_safetensors_header(
    file_name: &str,
    header: &[u8],
    recipes: &[Recipe],
) -> DetectionOutcome {
    detect_safetensors_header_with(file_name, header, &recipe_profiles(recipes))
}

/// Like [`detect_safetensors_header`], using recipe and/or family detection rules.
pub fn detect_safetensors_header_with(
    file_name: &str,
    header: &[u8],
    profiles: &[DetectionProfile<'_>],
) -> DetectionOutcome {
    if is_unsupported_checkpoint_name(file_name) {
        return unsupported("unsupported_checkpoint_format", UNSAFE_CHECKPOINT_REASON);
    }
    let tensors = match parse_safetensors_header(header) {
        Ok(tensors) => tensors,
        Err(error) => return unsupported(error.code, error.reason),
    };
    detect_tensor_signatures_with(file_name, FileFormat::SafeTensors, &tensors, profiles)
}

pub fn detect_gguf_header(file_name: &str, header: &[u8], recipes: &[Recipe]) -> DetectionOutcome {
    detect_gguf_header_with(file_name, header, &recipe_profiles(recipes))
}

/// Like [`detect_gguf_header`], using recipe and/or family detection rules.
pub fn detect_gguf_header_with(
    file_name: &str,
    header: &[u8],
    profiles: &[DetectionProfile<'_>],
) -> DetectionOutcome {
    if is_unsupported_checkpoint_name(file_name) {
        return unsupported("unsupported_checkpoint_format", UNSAFE_CHECKPOINT_REASON);
    }
    let tensors = match parse_gguf_header(header) {
        Ok(tensors) => tensors,
        Err(error) => return unsupported(error.code, error.reason),
    };
    detect_tensor_signatures_with(file_name, FileFormat::Gguf, &tensors, profiles)
}

pub fn detect_tensor_signatures(
    file_name: &str,
    format: FileFormat,
    tensors: &[TensorSignature],
    recipes: &[Recipe],
) -> DetectionOutcome {
    detect_tensor_signatures_with(file_name, format, tensors, &recipe_profiles(recipes))
}

/// Like [`detect_tensor_signatures`], using recipe and/or family detection rules.
pub fn detect_tensor_signatures_with(
    file_name: &str,
    format: FileFormat,
    tensors: &[TensorSignature],
    profiles: &[DetectionProfile<'_>],
) -> DetectionOutcome {
    if is_unsupported_checkpoint_name(file_name) {
        return unsupported("unsupported_checkpoint_format", UNSAFE_CHECKPOINT_REASON);
    }
    if tensors.is_empty() {
        return unsupported(
            "no_tensors",
            "Model header contains no usable tensor entries.",
        );
    }

    detect_from_profiles(format, tensors, profiles)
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

struct ProfileMatch<'a> {
    profile: &'a DetectionProfile<'a>,
    matched_rules: usize,
    matched_tensors: usize,
    evidence: Vec<Evidence>,
}

fn detect_from_profiles(
    format: FileFormat,
    tensors: &[TensorSignature],
    profiles: &[DetectionProfile<'_>],
) -> DetectionOutcome {
    let mut matches = Vec::new();
    for profile in profiles {
        if profile.detection.minimum_matches == 0
            || profile.detection.minimum_matches > profile.detection.rules.len()
            || profile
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
        let evidence = profile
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
                        "Matched '{}' detection rule '{}'.",
                        profile.id, rule.id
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
            matches.push(ProfileMatch {
                profile,
                matched_rules: evidence.len(),
                matched_tensors,
                evidence,
            });
        }
    }

    let complete_qwen = matches
        .iter()
        .filter(|candidate| {
            matches!(
                candidate.profile.architecture,
                Architecture::QwenImage | Architecture::QwenImage21
            ) && candidate.matched_rules >= candidate.profile.detection.minimum_matches
                && candidate.matched_tensors >= 2
        })
        .collect::<Vec<_>>();
    for candidate in &complete_qwen {
        let expected_shape = match candidate.profile.architecture {
            Architecture::QwenImage => [3072, 64],
            Architecture::QwenImage21 => [4096, 64],
            _ => unreachable!(),
        };
        let input_tensors = tensors
            .iter()
            .filter(|tensor| {
                matches!(
                    tensor.name.as_str(),
                    "img_in.weight" | "model.diffusion_model.img_in.weight"
                )
            })
            .collect::<Vec<_>>();
        if input_tensors.len() != 1 || input_tensors[0].shape != expected_shape {
            return unsupported(
                "unsupported_qwen_variant",
                "The Qwen image input shape is missing, conflicting, or belongs to an unsupported variant.",
            );
        }
        if *candidate.profile.architecture == Architecture::QwenImage
            && tensors.iter().any(|tensor| {
                tensor
                    .name
                    .ends_with("time_text_embed.addition_t_embedding.weight")
            })
        {
            return unsupported(
                "unsupported_qwen_variant",
                "Qwen-Image Layered is not supported by this family.",
            );
        }
    }
    if !complete_qwen.is_empty() {
        matches.retain(|candidate| {
            *candidate.profile.architecture != Architecture::Flux1
                || !candidate.evidence.iter().all(|evidence| {
                    matches!(
                        evidence.tensor_name.as_str(),
                        "img_in.weight" | "model.diffusion_model.img_in.weight"
                    )
                })
        });
    }

    let mut candidates = BTreeMap::<&str, Architecture>::new();
    for candidate in &matches {
        candidates
            .entry(candidate.profile.architecture.as_str())
            .or_insert_with(|| candidate.profile.architecture.clone());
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

    let matching_profiles = matches
        .iter()
        .filter(|candidate| candidate.profile.architecture.as_str() == architecture_name)
        .collect::<Vec<_>>();
    let Some(best_match) = matching_profiles
        .iter()
        .filter(|candidate| {
            candidate.matched_rules >= candidate.profile.detection.minimum_matches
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
    let (mut component_role, mut role_evidence) = component_role(tensors);
    if matches!(architecture, Architecture::MossImage | Architecture::Krea2) {
        if role_evidence.is_empty() {
            component_role = ComponentRole::DiffusionModel;
            if let Some(record) = best_match.evidence.first() {
                role_evidence.push(Evidence {
                    rule_id: "component-role-family-diffusion-v1".to_owned(),
                    tensor_name: record.tensor_name.clone(),
                    observed_dtype: record.observed_dtype.clone(),
                    observed_shape: record.observed_shape.clone(),
                    interpretation:
                        "The matched family-specific tensors identify a diffusion model."
                            .to_owned(),
                });
            }
        } else if !tensors.iter().any(|tensor| {
            component_role_for_name(&tensor.name) == Some(ComponentRole::DiffusionModel)
        }) {
            component_role = ComponentRole::Unknown;
        }
    }
    evidence.extend(role_evidence);
    for profile in profiles
        .iter()
        .filter(|profile| profile.architecture.as_str() == architecture_name)
    {
        for requirement in profile.checkpoint_requirements {
            if let Some(tensor) = tensors.iter().find(|tensor| {
                requirement
                    .all
                    .iter()
                    .all(|predicate| predicate_matches(predicate, tensor))
            }) {
                evidence.push(Evidence {
                    rule_id: requirement.id.clone(),
                    tensor_name: tensor.name.clone(),
                    observed_dtype: tensor.dtype.clone(),
                    observed_shape: tensor.shape.clone(),
                    interpretation: format!(
                        "Meets '{}' checkpoint requirement '{}'.",
                        profile.id, requirement.id
                    ),
                });
            }
        }
    }
    if matches!(
        architecture,
        Architecture::StableDiffusion15 | Architecture::StableDiffusionXl
    ) {
        if let Some(tensor) = tensors
            .iter()
            .find(|tensor| tensor.name == "model.diffusion_model.input_blocks.0.0.weight")
        {
            evidence.push(Evidence {
                rule_id: "unet-input-channels-v1".to_owned(),
                tensor_name: tensor.name.clone(),
                observed_dtype: tensor.dtype.clone(),
                observed_shape: tensor.shape.clone(),
                interpretation: "Recorded the checkpoint's UNet input shape.".to_owned(),
            });
        }
    }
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
        architecture: best_match.profile.architecture.clone(),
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
    let mut first_signal = BTreeMap::<ComponentRole, &TensorSignature>::new();
    for tensor in tensors {
        if let Some(role) = component_role_for_name(&tensor.name) {
            first_signal.entry(role).or_insert(tensor);
        }
    }
    let evidence = first_signal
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
    let roles = first_signal.into_keys().collect::<Vec<_>>();
    let role = match roles.as_slice() {
        [role] => role.clone(),
        [ComponentRole::DiffusionModel, ComponentRole::TextEncoder, ComponentRole::Vae] => {
            ComponentRole::Checkpoint
        }
        _ => ComponentRole::Unknown,
    };
    (role, evidence)
}

fn component_role_for_name(name: &str) -> Option<ComponentRole> {
    if name.starts_with("lora_") || name.contains(".lora_") {
        Some(ComponentRole::Lora)
    } else if name.starts_with("conditioner.embedders.")
        || name.starts_with("cond_stage_model.")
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
