use crate::Architecture;
use semver::Version;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;

const RECIPE_SCHEMA_VERSION: u32 = 2;
const VALID_RESOLVER_VERSION: &str = env!("CARGO_PKG_VERSION");
pub(crate) const RESOLVER_INCOMPATIBLE: &str = "recipe is incompatible with this resolver version";
/// The most LoRA adapters one generation may apply (DMS-020).
pub const MAX_RECIPE_LORAS: usize = 8;
/// The adapter weight range Create accepts (DMS-020).
pub const LORA_WEIGHT_RANGE: (f32, f32) = (-2.0, 2.0);
const MAX_SAMPLE_PROMPTS: usize = 4;
const MAX_SAMPLE_PROMPT_CHARS: usize = 2_000;
const MAX_LICENSE_NAME_CHARS: usize = 200;

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recipe {
    pub schema_version: u32,
    pub id: String,
    pub revision: u64,
    pub display_name: String,
    pub status: RecipeStatus,
    pub architecture: Architecture,
    /// The setup requires a strengthless reference image for each generation.
    #[serde(default)]
    pub reference_image: bool,
    pub resolver_compatibility: VersionRange,
    pub runtime_compatibility: RuntimeCompatibility,
    pub sources: Vec<SourceReference>,
    pub dependencies: Vec<ComponentRequirement>,
    pub provenance: Provenance,
    pub license_hint: Option<String>,
    pub deprecation: Option<Deprecation>,
    pub detection: DetectionSpec,
    pub parameters: ParameterConstraints,
    pub generation: GenerationProfile,
    pub runtime_flags: Vec<RuntimeFlag>,
    pub validation: Option<ValidationEvidence>,
    /// Example prompts that show what the setup is for; optional.
    #[serde(default)]
    pub sample_prompts: Vec<SamplePrompt>,
    /// The official gated model whose license must be accepted before
    /// downloading this setup; optional.
    #[serde(default)]
    pub gated_access: Option<GatedAccess>,
}

/// A license-gated official Hugging Face file. Access to it is checked before
/// a setup download; the setup's own files may come from another source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GatedAccess {
    pub license_name: String,
    pub repo_id: String,
    pub revision: String,
    pub file: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SamplePrompt {
    pub prompt: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub negative_prompt: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RecipeStatus {
    Experimental,
    Stable,
    Deprecated,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VersionRange {
    pub min: String,
    pub max: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RuntimeCompatibility {
    pub runtime: Runtime,
    pub versions: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Runtime {
    StableDiffusionCpp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum SourceReference {
    HuggingFace {
        repo_id: String,
        file: String,
        #[serde(default)]
        revision: Option<String>,
        sha256: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ComponentRequirement {
    pub id: String,
    pub role: DependencyRole,
    /// Which runtime text encoder a `text-encoder` dependency is; required for
    /// that role and absent for others (DMS-040).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_encoder: Option<TextEncoderKind>,
    pub source: Option<SourceReference>,
    pub size_bytes: Option<u64>,
    /// The weight Create starts a `lora` dependency at; required for that
    /// role and absent for others (DMS-020).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_weight: Option<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DependencyRole {
    Checkpoint,
    DiffusionModel,
    TextEncoder,
    Vae,
    TextEncoderLlm,
    VisionEncoderLlm,
    Tokenizer,
    /// Local inventory entries without a classified role; never valid in a recipe.
    Unknown,
    /// A SafeTensors LoRA adapter applied to the setup's model at generation.
    Lora,
}

impl DependencyRole {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Checkpoint => "checkpoint",
            Self::DiffusionModel => "diffusion-model",
            Self::TextEncoder => "text-encoder",
            Self::Vae => "vae",
            Self::TextEncoderLlm => "text-encoder-llm",
            Self::VisionEncoderLlm => "vision-encoder-llm",
            Self::Tokenizer => "tokenizer",
            Self::Unknown => "unknown",
            Self::Lora => "lora",
        }
    }
}

impl ComponentRequirement {
    /// The runtime slot this file loads into; `None` for a LoRA, which applies
    /// to the loaded model, and for a text encoder without a kind, which
    /// validation rejects.
    pub fn slot(&self) -> Option<ModelSlot> {
        match (self.role, self.text_encoder) {
            (DependencyRole::Checkpoint, None) => Some(ModelSlot::Checkpoint),
            (DependencyRole::DiffusionModel, None) => Some(ModelSlot::DiffusionModel),
            (DependencyRole::Vae, None) => Some(ModelSlot::Vae),
            (DependencyRole::TextEncoder, Some(TextEncoderKind::ClipL)) => Some(ModelSlot::ClipL),
            (DependencyRole::TextEncoder, Some(TextEncoderKind::T5Xxl)) => Some(ModelSlot::T5Xxl),
            (DependencyRole::TextEncoderLlm, None) => Some(ModelSlot::Llm),
            (DependencyRole::VisionEncoderLlm, None) => Some(ModelSlot::LlmVision),
            (DependencyRole::Tokenizer, None) => Some(ModelSlot::Tokenizer),
            _ => None,
        }
    }
}

/// Where the runtime loads a model file. A new kind of file (for example
/// another text encoder) is a new slot here, in the worker protocol, and in
/// the native bridge's slot table (ADR-025).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ModelSlot {
    Checkpoint,
    DiffusionModel,
    ClipL,
    T5Xxl,
    Vae,
    Llm,
    LlmVision,
    Tokenizer,
}

impl ModelSlot {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Checkpoint => "checkpoint",
            Self::DiffusionModel => "diffusion-model",
            Self::ClipL => "clip-l",
            Self::T5Xxl => "t5-xxl",
            Self::Vae => "vae",
            Self::Llm => "llm",
            Self::LlmVision => "llm-vision",
            Self::Tokenizer => "tokenizer",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TextEncoderKind {
    ClipL,
    T5Xxl,
}

impl TextEncoderKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ClipL => "clip-l",
            Self::T5Xxl => "t5-xxl",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Provenance {
    pub basis: String,
    pub references: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Deprecation {
    pub reason: String,
    pub replacement: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DetectionSpec {
    pub minimum_matches: usize,
    pub rules: Vec<DetectionRule>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DetectionRule {
    pub id: String,
    pub all: Vec<DetectionPredicate>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum DetectionPredicate {
    TensorNameExact { value: String },
    TensorNamePrefix { value: String },
    TensorNameSuffix { value: String },
    ShapeDimensionEquals { axis: usize, value: u64 },
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ParameterConstraints {
    pub numeric: BTreeMap<NumericParameter, NumericRange>,
    pub categorical: BTreeMap<CategoricalParameter, Vec<AllowedCategory>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NumericParameter {
    Steps,
    CfgScale,
    Width,
    Height,
    FlowShift,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NumericRange {
    pub minimum: Option<f64>,
    pub maximum: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CategoricalParameter {
    Sampler,
    Scheduler,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AllowedCategory {
    Euler,
    EulerA,
    Heun,
    Dpmpp2m,
    Normal,
    Karras,
    Exponential,
    SgmUniform,
    Flux,
}

impl AllowedCategory {
    pub(crate) fn matches_parameter(self, parameter: CategoricalParameter) -> bool {
        match parameter {
            CategoricalParameter::Sampler => matches!(
                self,
                Self::Euler | Self::EulerA | Self::Heun | Self::Dpmpp2m
            ),
            CategoricalParameter::Scheduler => {
                matches!(
                    self,
                    Self::Normal | Self::Karras | Self::Exponential | Self::SgmUniform | Self::Flux
                )
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GenerationProfile {
    pub status: GenerationStatus,
    pub defaults: Option<GenerationDefaults>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GenerationStatus {
    Unknown,
    Verified,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GenerationDefaults {
    pub sampler: Option<AllowedCategory>,
    pub scheduler: Option<AllowedCategory>,
    pub steps: Option<u32>,
    pub cfg_scale: Option<f64>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub flow_shift: Option<f64>,
    #[serde(default)]
    pub sigmas: Option<Vec<f64>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
pub enum RuntimeFlag {
    #[serde(rename = "--diffusion-fa")]
    DiffusionFlashAttention,
    #[serde(rename = "--offload-to-cpu")]
    OffloadToCpu,
    #[serde(rename = "--vae-tiling")]
    VaeTiling,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ValidationEvidence {
    pub schema: bool,
    pub detection: bool,
    pub dependencies: bool,
    pub runtime_compatibility: bool,
    pub reference_generation: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecipeError(pub(crate) String);

impl fmt::Display for RecipeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for RecipeError {}

pub fn parse_recipe(yaml: &str) -> Result<Recipe, RecipeError> {
    let recipe: Recipe = yaml_serde::from_str(yaml)
        .map_err(|error| RecipeError(format!("invalid recipe YAML: {error}")))?;
    validate(&recipe)?;
    Ok(recipe)
}

fn validate(recipe: &Recipe) -> Result<(), RecipeError> {
    if recipe.schema_version != RECIPE_SCHEMA_VERSION {
        return invalid("unsupported recipe schema version");
    }
    if !is_slug(&recipe.id) || recipe.display_name.trim().is_empty() {
        return invalid("recipe id or display name is invalid");
    }
    if recipe.revision == 0 {
        return invalid("recipe revision must be a positive immutable revision");
    }
    validate_version_range(&recipe.resolver_compatibility)?;
    let current_version = Version::parse(VALID_RESOLVER_VERSION)
        .expect("Cargo package version must be valid semantic versioning");
    let minimum = Version::parse(&recipe.resolver_compatibility.min)
        .map_err(|_| RecipeError("resolver minimum version is invalid".into()))?;
    let maximum = recipe
        .resolver_compatibility
        .max
        .as_deref()
        .map(Version::parse)
        .transpose()
        .map_err(|_| RecipeError("resolver maximum version is invalid".into()))?;
    if current_version < minimum || maximum.is_some_and(|max| current_version > max) {
        return invalid(RESOLVER_INCOMPATIBLE);
    }

    validate_runtime_compatibility(&recipe.runtime_compatibility)?;
    validate_sources(&recipe.sources)?;
    validate_dependencies(&recipe.dependencies)?;
    validate_composition(&recipe.dependencies)?;
    if recipe.reference_image
        && (recipe.architecture != Architecture::QwenImage21
            || !recipe
                .dependencies
                .iter()
                .any(|dependency| dependency.role == DependencyRole::VisionEncoderLlm)
            || recipe
                .dependencies
                .iter()
                .any(|dependency| dependency.role == DependencyRole::Lora))
    {
        return invalid(
            "reference-image setups require Qwen-Image 2.1 and a vision encoder, without LoRAs",
        );
    }
    validate_sample_prompts(&recipe.sample_prompts)?;
    if let Some(access) = &recipe.gated_access {
        validate_gated_access(access)?;
    }
    validate_provenance(&recipe.provenance)?;
    if recipe
        .license_hint
        .as_deref()
        .is_some_and(|license| license.trim().is_empty())
    {
        return invalid("license hint must not be empty");
    }
    if recipe.status == RecipeStatus::Deprecated {
        let Some(deprecation) = &recipe.deprecation else {
            return invalid("deprecated recipes require a deprecation reason");
        };
        if deprecation.reason.trim().is_empty()
            || deprecation
                .replacement
                .as_deref()
                .is_some_and(|replacement| !is_slug(replacement))
        {
            return invalid("deprecation details are invalid");
        }
    } else if recipe.deprecation.is_some() {
        return invalid("only deprecated recipes may include deprecation details");
    }

    validate_detection(&recipe.detection)?;
    validate_parameters(&recipe.parameters)?;
    validate_generation(&recipe.generation, &recipe.parameters)?;
    if !is_unique(recipe.runtime_flags.iter().map(|flag| match flag {
        RuntimeFlag::DiffusionFlashAttention => "--diffusion-fa",
        RuntimeFlag::OffloadToCpu => "--offload-to-cpu",
        RuntimeFlag::VaeTiling => "--vae-tiling",
    })) {
        return invalid("runtime flags must be unique");
    }

    if recipe.status == RecipeStatus::Stable {
        let Some(validation) = &recipe.validation else {
            return invalid("stable recipes require complete validation evidence");
        };
        if recipe.runtime_compatibility.versions.is_empty()
            || !validation.schema
            || !validation.detection
            || !validation.dependencies
            || !validation.runtime_compatibility
            || !validation.reference_generation
            || recipe.generation.status != GenerationStatus::Verified
        {
            return invalid(
                "stable recipes require passing validation and verified generation defaults",
            );
        }
    }

    Ok(())
}

pub(crate) fn validate_runtime_compatibility(
    compatibility: &RuntimeCompatibility,
) -> Result<(), RecipeError> {
    if compatibility.versions.iter().any(|version| {
        version.is_empty()
            || !version.bytes().all(|byte| {
                byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-' | b'+')
            })
    }) {
        return invalid("runtime compatibility contains an invalid version identifier");
    }
    if !is_unique(compatibility.versions.iter().map(String::as_str)) {
        return invalid("runtime compatibility versions must be unique");
    }
    Ok(())
}

pub(crate) fn validate_provenance(provenance: &Provenance) -> Result<(), RecipeError> {
    if provenance.basis.trim().is_empty()
        || provenance
            .references
            .iter()
            .any(|reference| reference.trim().is_empty())
    {
        return invalid("recipe provenance must contain non-empty evidence");
    }
    Ok(())
}

fn validate_version_range(range: &VersionRange) -> Result<(), RecipeError> {
    let minimum = Version::parse(&range.min)
        .map_err(|_| RecipeError("resolver minimum version is invalid".into()))?;
    if let Some(maximum) = &range.max {
        let maximum = Version::parse(maximum)
            .map_err(|_| RecipeError("resolver maximum version is invalid".into()))?;
        if minimum > maximum {
            return invalid("resolver compatibility range is inverted");
        }
    }
    Ok(())
}

fn validate_sources(sources: &[SourceReference]) -> Result<(), RecipeError> {
    for source in sources {
        match source {
            SourceReference::HuggingFace {
                repo_id,
                file,
                revision,
                sha256,
            } => {
                let mut repo_parts = repo_id.split('/');
                let owner = repo_parts.next();
                let repository = repo_parts.next();
                let valid_repo_part = |part: Option<&str>| {
                    part.is_some_and(|part| {
                        !part.is_empty()
                            && part != "."
                            && part != ".."
                            && part.bytes().all(|byte| {
                                byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-')
                            })
                    })
                };
                if !valid_repo_part(owner)
                    || !valid_repo_part(repository)
                    || repo_parts.next().is_some()
                    || file.starts_with('/')
                    || file.contains('\\')
                    || file.contains(':')
                    || file
                        .split('/')
                        .any(|part| part.is_empty() || part == "." || part == "..")
                    || !file.is_ascii()
                    || file
                        .bytes()
                        .any(|byte| byte.is_ascii_control() || matches!(byte, b'?' | b'#'))
                {
                    return invalid("Hugging Face source reference is invalid");
                }
                if sha256.as_deref().is_some_and(|digest| {
                    digest.len() != 64 || !digest.bytes().all(|byte| byte.is_ascii_hexdigit())
                }) {
                    return invalid("source SHA-256 digest must contain 64 hexadecimal characters");
                }
                if revision.as_deref().is_some_and(|revision| {
                    revision.len() != 40 || !revision.bytes().all(|byte| byte.is_ascii_hexdigit())
                }) {
                    return invalid(
                        "Hugging Face source revision must be a 40-character commit hash",
                    );
                }
            }
        }
    }
    Ok(())
}

fn validate_dependencies(dependencies: &[ComponentRequirement]) -> Result<(), RecipeError> {
    if !is_unique(dependencies.iter().map(|dependency| dependency.id.as_str())) {
        return invalid("component requirement ids must be unique");
    }
    for dependency in dependencies {
        if !is_slug(&dependency.id) {
            return invalid("component requirement id is invalid");
        }
        if dependency.role == DependencyRole::Unknown {
            return invalid("unknown is a local inventory role, not a recipe dependency");
        }
        if dependency.size_bytes == Some(0) {
            return invalid("component requirement size must be positive when known");
        }
        if let Some(source) = &dependency.source {
            validate_sources(std::slice::from_ref(source))?;
        }
        if (dependency.role == DependencyRole::TextEncoder) != dependency.text_encoder.is_some() {
            return invalid(
                "text-encoder dependencies, and only they, must name their text encoder",
            );
        }
        if (dependency.role == DependencyRole::Lora) != dependency.default_weight.is_some() {
            return invalid("LoRA dependencies, and only they, must declare a default weight");
        }
        if dependency.role == DependencyRole::Lora {
            validate_lora_dependency(dependency)?;
        }
    }
    Ok(())
}

fn validate_lora_dependency(dependency: &ComponentRequirement) -> Result<(), RecipeError> {
    let (minimum, maximum) = LORA_WEIGHT_RANGE;
    if dependency
        .default_weight
        .is_none_or(|weight| !weight.is_finite() || !(minimum..=maximum).contains(&weight))
    {
        return invalid("LoRA default weights must be between -2 and 2");
    }
    let pinned_safetensors = matches!(
        &dependency.source,
        Some(SourceReference::HuggingFace {
            file,
            revision: Some(_),
            sha256: Some(_),
            ..
        }) if file.to_ascii_lowercase().ends_with(".safetensors")
    );
    if !pinned_safetensors {
        return invalid("LoRA dependencies must pin a SafeTensors file by revision and SHA-256");
    }
    Ok(())
}

fn validate_gated_access(access: &GatedAccess) -> Result<(), RecipeError> {
    let name = access.license_name.trim();
    if name.is_empty() || access.license_name.chars().count() > MAX_LICENSE_NAME_CHARS {
        return invalid("gated access license name must be non-empty and at most 200 characters");
    }
    validate_sources(&[SourceReference::HuggingFace {
        repo_id: access.repo_id.clone(),
        file: access.file.clone(),
        revision: Some(access.revision.clone()),
        sha256: None,
    }])
    .map_err(|_| RecipeError("gated access must name a pinned Hugging Face file".into()))
}

fn validate_sample_prompts(prompts: &[SamplePrompt]) -> Result<(), RecipeError> {
    if prompts.len() > MAX_SAMPLE_PROMPTS {
        return invalid("a recipe may declare at most four sample prompts");
    }
    let usable =
        |text: &str| !text.trim().is_empty() && text.chars().count() <= MAX_SAMPLE_PROMPT_CHARS;
    if prompts.iter().any(|sample| {
        !usable(&sample.prompt)
            || sample
                .negative_prompt
                .as_deref()
                .is_some_and(|text| !usable(text))
    }) {
        return invalid("sample prompts must be non-empty and at most 2000 characters");
    }
    Ok(())
}

/// A bundle is either one full checkpoint or a diffusion model with at most
/// one file per runtime slot. Which slots a family needs is family-card data
/// (`required_components`), not code.
fn validate_composition(dependencies: &[ComponentRequirement]) -> Result<(), RecipeError> {
    let loras = dependencies
        .iter()
        .filter(|dependency| dependency.role == DependencyRole::Lora)
        .count();
    if loras > MAX_RECIPE_LORAS {
        return invalid("a recipe may declare at most eight LoRA dependencies");
    }
    if loras > 0 && loras == dependencies.len() {
        return invalid("LoRA dependencies need a model to apply to");
    }
    let slots = dependencies
        .iter()
        .filter_map(ComponentRequirement::slot)
        .collect::<Vec<_>>();
    if !is_unique(slots.iter().map(|slot| slot.as_str())) {
        return invalid("a recipe may declare at most one component per runtime slot");
    }
    if slots.contains(&ModelSlot::Checkpoint) && slots.len() > 1 {
        return invalid("a full checkpoint cannot be combined with other components");
    }
    if slots.len() > 1 && !slots.contains(&ModelSlot::DiffusionModel) {
        return invalid("a multi-file recipe must include a diffusion model");
    }
    Ok(())
}

pub(crate) fn validate_detection(detection: &DetectionSpec) -> Result<(), RecipeError> {
    if detection.minimum_matches == 0 || detection.minimum_matches > detection.rules.len() {
        return invalid("detection minimum_matches must be covered by declared rules");
    }
    validate_rules(&detection.rules)
}

/// Checks rule ids and predicates; rule ids must be unique within `rules`.
pub(crate) fn validate_rules(rules: &[DetectionRule]) -> Result<(), RecipeError> {
    if !is_unique(rules.iter().map(|rule| rule.id.as_str())) {
        return invalid("detection rule ids must be unique");
    }
    for rule in rules {
        if !is_slug(&rule.id) || rule.all.is_empty() {
            return invalid("detection rules require a valid id and at least one predicate");
        }
        for predicate in &rule.all {
            match predicate {
                DetectionPredicate::TensorNameExact { value }
                | DetectionPredicate::TensorNamePrefix { value }
                | DetectionPredicate::TensorNameSuffix { value }
                    if value.trim().is_empty() =>
                {
                    return invalid("tensor-name detection values must not be empty");
                }
                DetectionPredicate::ShapeDimensionEquals { axis, .. } if *axis > 7 => {
                    return invalid("tensor shape axis exceeds the schema limit");
                }
                _ => {}
            }
        }
    }
    Ok(())
}

pub(crate) fn validate_parameters(parameters: &ParameterConstraints) -> Result<(), RecipeError> {
    for (parameter, range) in &parameters.numeric {
        if range.minimum.is_none() && range.maximum.is_none()
            || range.minimum.is_some_and(|value| !value.is_finite())
            || range.maximum.is_some_and(|value| !value.is_finite())
            || matches!((range.minimum, range.maximum), (Some(min), Some(max)) if min > max)
        {
            return invalid("numeric parameter ranges must be finite and ordered");
        }
        let valid = match parameter {
            NumericParameter::Steps => bounded(range, 1.0, 150.0),
            NumericParameter::CfgScale => bounded(range, 0.0, 100.0),
            NumericParameter::Width | NumericParameter::Height => bounded(range, 64.0, 8192.0),
            NumericParameter::FlowShift => bounded(range, 0.0, 100.0),
        };
        if !valid {
            return invalid("numeric parameter range exceeds its schema limits");
        }
    }
    for (parameter, values) in &parameters.categorical {
        if values.is_empty() {
            return invalid("categorical parameter allowlists must not be empty");
        }
        if values
            .iter()
            .any(|value| !value.matches_parameter(*parameter))
        {
            return invalid("categorical value is not valid for its parameter");
        }
    }
    Ok(())
}

fn bounded(range: &NumericRange, allowed_minimum: f64, allowed_maximum: f64) -> bool {
    range
        .minimum
        .is_none_or(|minimum| minimum >= allowed_minimum)
        && range
            .maximum
            .is_none_or(|maximum| maximum <= allowed_maximum)
}

pub(crate) fn validate_generation(
    generation: &GenerationProfile,
    parameters: &ParameterConstraints,
) -> Result<(), RecipeError> {
    if generation.status == GenerationStatus::Unknown {
        if generation.defaults.is_some() {
            return invalid("unknown generation profiles cannot provide usable defaults");
        }
        return Ok(());
    }
    let Some(defaults) = &generation.defaults else {
        return invalid("verified generation profiles require defaults");
    };
    if defaults.sampler.is_none()
        && defaults.scheduler.is_none()
        && defaults.steps.is_none()
        && defaults.cfg_scale.is_none()
        && defaults.width.is_none()
        && defaults.height.is_none()
        && defaults.flow_shift.is_none()
        && defaults.sigmas.is_none()
    {
        return invalid("verified generation profiles require at least one usable default");
    }

    for (parameter, value) in [
        (NumericParameter::Steps, defaults.steps.map(f64::from)),
        (NumericParameter::CfgScale, defaults.cfg_scale),
        (NumericParameter::Width, defaults.width.map(f64::from)),
        (NumericParameter::Height, defaults.height.map(f64::from)),
        (NumericParameter::FlowShift, defaults.flow_shift),
    ] {
        if let Some(value) = value {
            let Some(range) = parameters.numeric.get(&parameter) else {
                return invalid("generation default is not in the parameter allowlist");
            };
            if range.minimum.is_some_and(|minimum| value < minimum)
                || range.maximum.is_some_and(|maximum| value > maximum)
            {
                return invalid("generation default is outside its declared parameter range");
            }
        }
    }
    for (parameter, value) in [
        (CategoricalParameter::Sampler, defaults.sampler),
        (CategoricalParameter::Scheduler, defaults.scheduler),
    ] {
        if let Some(value) = value {
            let Some(allowed) = parameters.categorical.get(&parameter) else {
                return invalid("generation default is not in the parameter allowlist");
            };
            if !value.matches_parameter(parameter) || !allowed.contains(&value) {
                return invalid("generation default is not in the categorical allowlist");
            }
        }
    }
    if let Some(sigmas) = &defaults.sigmas {
        let expected_len = defaults
            .steps
            .and_then(|steps| usize::try_from(steps).ok())
            .and_then(|steps| steps.checked_add(1));
        if sigmas.len() < 2
            || sigmas.len() > 10_001
            || expected_len != Some(sigmas.len())
            || sigmas
                .iter()
                .any(|sigma| !sigma.is_finite() || !(0.0..=1.0).contains(sigma))
            || sigmas.windows(2).any(|pair| pair[0] <= pair[1])
        {
            return invalid("generation sigma schedule is invalid");
        }
    }
    Ok(())
}

pub(crate) fn is_slug(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        && !value.starts_with('-')
        && !value.ends_with('-')
}

pub(crate) fn is_unique<'a>(mut values: impl Iterator<Item = &'a str>) -> bool {
    let mut seen = std::collections::BTreeSet::new();
    values.all(|value| seen.insert(value))
}

pub(crate) fn invalid<T>(message: &str) -> Result<T, RecipeError> {
    Err(RecipeError(message.to_owned()))
}
