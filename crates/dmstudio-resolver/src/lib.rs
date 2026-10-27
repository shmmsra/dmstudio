use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

mod recipe;

pub use recipe::{
    parse_recipe, AllowedCategory, CategoricalParameter, Deprecation, DetectionPredicate,
    DetectionRule, DetectionSpec, GenerationDefaults, GenerationProfile, GenerationStatus,
    NumericParameter, NumericRange, ParameterConstraints, Provenance, Recipe, RecipeError,
    RecipeStatus, Runtime, RuntimeCompatibility, RuntimeFlag, SourceReference, ValidationEvidence,
    VersionRange,
};

pub const RESOLVER_API_VERSION: &str = "1.0";
const MAX_HEADER_BYTES: usize = 16 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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

#[derive(Debug, Default)]
struct CandidateEvidence {
    evidence: Vec<Evidence>,
}

#[derive(Debug, Deserialize)]
struct TensorInfo {
    dtype: String,
    shape: Vec<u64>,
}

pub fn detect_safetensors_header(file_name: &str, header: &[u8]) -> DetectionOutcome {
    if is_pickle_checkpoint_name(file_name) {
        return unsupported(
            "pickle_checkpoint",
            "pickle-based .ckpt/.pt checkpoints are unsupported; they are never deserialized.",
        );
    }

    let Some(header_len_bytes) = header.get(..8) else {
        return unsupported(
            "invalid_header",
            "SafeTensors header is shorter than its length prefix.",
        );
    };
    let header_len = u64::from_le_bytes(header_len_bytes.try_into().expect("length is checked"));
    let Ok(header_len) = usize::try_from(header_len) else {
        return unsupported(
            "header_too_large",
            "SafeTensors header length is not representable.",
        );
    };
    if header_len > MAX_HEADER_BYTES {
        return unsupported(
            "header_too_large",
            "SafeTensors header exceeds the 16 MiB limit.",
        );
    }
    let Some(json_bytes) = header.get(8..8usize.saturating_add(header_len)) else {
        return unsupported(
            "truncated_header",
            "SafeTensors header bytes are truncated.",
        );
    };
    let Ok(root) = serde_json::from_slice::<BTreeMap<String, serde_json::Value>>(json_bytes) else {
        return unsupported(
            "invalid_header",
            "SafeTensors header is not a valid JSON object.",
        );
    };

    let mut tensors = Vec::new();
    for (name, value) in root {
        if name == "__metadata__" {
            continue;
        }
        let Ok(info) = serde_json::from_value::<TensorInfo>(value) else {
            return unsupported(
                "invalid_tensor_metadata",
                "SafeTensors header contains a malformed tensor entry.",
            );
        };
        tensors.push(TensorSignature {
            name,
            dtype: info.dtype,
            shape: info.shape,
        });
    }

    detect_tensor_signatures(file_name, FileFormat::SafeTensors, &tensors)
}

pub fn detect_tensor_signatures(
    file_name: &str,
    format: FileFormat,
    tensors: &[TensorSignature],
) -> DetectionOutcome {
    if is_pickle_checkpoint_name(file_name) {
        return unsupported(
            "pickle_checkpoint",
            "pickle-based .ckpt/.pt checkpoints are unsupported; they are never deserialized.",
        );
    }
    if format != FileFormat::SafeTensors {
        return unsupported(
            "unsupported_format",
            "The prototype currently detects SafeTensors headers only; GGUF detection is specified but not implemented.",
        );
    }
    if tensors.is_empty() {
        return unsupported(
            "no_tensors",
            "SafeTensors header contains no usable tensor entries.",
        );
    }

    detect_from_tensors(tensors)
}

fn is_pickle_checkpoint_name(file_name: &str) -> bool {
    matches!(
        file_name
            .rsplit('.')
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str(),
        "ckpt" | "pt"
    )
}

fn detect_from_tensors(tensors: &[TensorSignature]) -> DetectionOutcome {
    let mut candidates = BTreeMap::<&'static str, CandidateEvidence>::new();
    for tensor in tensors {
        let name = &tensor.name;
        if matches!(
            name.as_str(),
            "img_in.weight"
                | "double_blocks.0.img_attn.qkv.weight"
                | "single_blocks.0.linear1.weight"
        ) {
            candidates
                .entry("flux.1")
                .or_default()
                .evidence
                .push(Evidence {
                    rule_id: "flux1.tensor-name.v1".to_owned(),
                    tensor_name: name.clone(),
                    observed_shape: tensor.shape.clone(),
                    interpretation: "Distinctive FLUX.1 transformer tensor name.".to_owned(),
                });
        }

        if name.ends_with(".attn2.to_k.weight") || name.ends_with(".attn2.to_v.weight") {
            let architecture = match tensor.shape.get(1) {
                Some(768) => Some(("stable-diffusion-1.5", "sd15.cross-attention.v1")),
                Some(2048) => Some(("stable-diffusion-xl", "sdxl.cross-attention.v1")),
                _ => None,
            };
            if let Some((architecture, rule_id)) = architecture {
                candidates
                    .entry(architecture)
                    .or_default()
                    .evidence
                    .push(Evidence {
                        rule_id: rule_id.to_owned(),
                        tensor_name: name.clone(),
                        observed_shape: tensor.shape.clone(),
                        interpretation: format!(
                        "Cross-attention key/value width identifies the {architecture} candidate."
                    ),
                    });
            }
        }
    }

    let candidates = candidates.into_iter().collect::<Vec<_>>();
    let Some((architecture_name, candidate)) = candidates.first() else {
        return unsupported(
            "unknown_architecture",
            "No supported architecture signature was present in the SafeTensors header.",
        );
    };

    if candidates.len() > 1 || candidate.evidence.len() < 2 {
        let evidence = candidates
            .iter()
            .flat_map(|(_, candidate)| candidate.evidence.clone())
            .collect::<Vec<_>>();
        return DetectionOutcome::Ambiguous(Ambiguity {
            reason: if candidates.len() > 1 {
                "Conflicting architecture signatures were found.".to_owned()
            } else {
                "Only one architecture-signature tensor was found; abstaining.".to_owned()
            },
            candidates: candidates
                .iter()
                .filter_map(|(name, _)| architecture_from_name(name))
                .collect(),
            evidence,
        });
    }

    let Some(architecture) = architecture_from_name(architecture_name) else {
        return unsupported(
            "unknown_architecture",
            "Signature maps to no supported architecture.",
        );
    };
    let component_role = if candidate
        .evidence
        .iter()
        .any(|evidence| component_role(&evidence.tensor_name) == ComponentRole::DiffusionModel)
    {
        ComponentRole::DiffusionModel
    } else {
        tensors
            .iter()
            .map(|tensor| component_role(&tensor.name))
            .find(|role| *role != ComponentRole::Unknown)
            .unwrap_or(ComponentRole::Unknown)
    };
    let dtypes = tensors
        .iter()
        .map(|tensor| tensor.dtype.as_str())
        .collect::<BTreeSet<_>>();
    let precision = precision_for_dtypes(&dtypes);

    DetectionOutcome::Detected(Detection {
        architecture,
        component_role,
        format: FileFormat::SafeTensors,
        precision,
        quantization: None,
        confidence: Confidence::High,
        evidence: candidate.evidence.clone(),
        warnings: vec![
            "Prototype signatures are synthetic-fixture validated; real checkpoint coverage is not established.".to_owned(),
        ],
    })
}

fn architecture_from_name(name: &str) -> Option<Architecture> {
    match name {
        "stable-diffusion-1.5" => Some(Architecture::StableDiffusion15),
        "stable-diffusion-xl" => Some(Architecture::StableDiffusionXl),
        "flux.1" => Some(Architecture::Flux1),
        _ => None,
    }
}

fn component_role(name: &str) -> ComponentRole {
    if name.starts_with("lora_") || name.contains(".lora_") {
        ComponentRole::Lora
    } else if name.starts_with("conditioner.embedders.")
        || name.starts_with("text_encoder.")
        || name.starts_with("text_encoders.")
    {
        ComponentRole::TextEncoder
    } else if name.starts_with("first_stage_model.") || name.starts_with("vae.") {
        ComponentRole::Vae
    } else {
        ComponentRole::DiffusionModel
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

fn unsupported(code: &str, reason: &str) -> DetectionOutcome {
    DetectionOutcome::Unsupported(UnsupportedReason {
        code: code.to_owned(),
        reason: reason.to_owned(),
    })
}
