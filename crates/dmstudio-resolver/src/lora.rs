use crate::header::parse_safetensors_header_with_metadata;
use crate::{Architecture, Evidence, TensorSignature, UnsupportedReason};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// A family signal is a candidate, not proof that the adapter works with a
/// particular model or all of its variants.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoraDetection {
    pub family: Option<Architecture>,
    pub evidence: Vec<Evidence>,
    pub metadata_hints: BTreeMap<String, String>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", content = "details", rename_all = "snake_case")]
pub enum LoraDetectionOutcome {
    Detected(LoraDetection),
    NotLora,
    Unsupported(UnsupportedReason),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LoraCompatibility {
    FamilyMatch,
    Mismatch,
    Unknown,
}

pub fn assess_lora_compatibility(
    adapter_family: Option<&Architecture>,
    base_family: &Architecture,
) -> LoraCompatibility {
    match adapter_family {
        Some(family) if family == base_family => LoraCompatibility::FamilyMatch,
        Some(_) => LoraCompatibility::Mismatch,
        None => LoraCompatibility::Unknown,
    }
}

/// Detects adapters separately from checkpoint detection, which must retain its
/// existing outcomes. Only bounded SafeTensors headers are read.
pub fn detect_lora_safetensors_header(file_name: &str, header: &[u8]) -> LoraDetectionOutcome {
    if !file_name
        .rsplit('.')
        .next()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("safetensors"))
        || !file_name.contains('.')
    {
        return LoraDetectionOutcome::Unsupported(UnsupportedReason {
            code: "unsupported_lora_format".to_owned(),
            reason: "Only SafeTensors LoRA adapters are supported.".to_owned(),
        });
    }
    let (tensors, metadata) = match parse_safetensors_header_with_metadata(header) {
        Ok(parsed) => parsed,
        Err(error) => {
            return LoraDetectionOutcome::Unsupported(UnsupportedReason {
                code: error.code.to_owned(),
                reason: error.reason.to_owned(),
            })
        }
    };
    let by_name = tensors
        .iter()
        .map(|tensor| (tensor.name.as_str(), tensor))
        .collect::<BTreeMap<_, _>>();
    let mut families = BTreeSet::new();
    let mut evidence = Vec::new();
    let mut pairs = 0;
    for down in &tensors {
        let Some((prefix, up_suffix)) = down
            .name
            .strip_suffix(".lora_down.weight")
            .map(|prefix| (prefix, ".lora_up.weight"))
            .or_else(|| {
                down.name
                    .strip_suffix(".lora_A.weight")
                    .map(|prefix| (prefix, ".lora_B.weight"))
            })
        else {
            continue;
        };
        let Some(up) = by_name.get(format!("{prefix}{up_suffix}").as_str()) else {
            continue;
        };
        if down.shape.len() < 2
            || up.shape.len() < 2
            || down.shape[0] == 0
            || up.shape[1] != down.shape[0]
        {
            continue;
        }
        pairs += 1;
        if let Some(family) = structural_family(down) {
            families.insert(family.clone());
            if !evidence
                .iter()
                .any(|item: &Evidence| item.interpretation.contains(family.as_str()))
            {
                evidence.push(Evidence {
                    rule_id: "lora-family-signature.v1".to_owned(),
                    tensor_name: down.name.clone(),
                    observed_dtype: down.dtype.clone(),
                    observed_shape: down.shape.clone(),
                    interpretation: format!(
                        "A paired adapter tensor suggests {}, not a verified model match.",
                        family.as_str()
                    ),
                });
            }
        }
    }
    if pairs == 0 {
        return LoraDetectionOutcome::NotLora;
    }

    let metadata_hints = ["ss_base_model_version", "modelspec.architecture"]
        .into_iter()
        .filter_map(|key| {
            metadata
                .get(key)
                .filter(|value| !value.is_empty() && value.len() <= 256)
                .map(|value| (key.to_owned(), value.clone()))
        })
        .collect::<BTreeMap<_, _>>();
    let hints = metadata_hints
        .values()
        .filter_map(|value| classify_hint(value))
        .collect::<Vec<_>>();
    let conflicting_hint_families = hints
        .iter()
        .any(|(family, _)| !families.is_empty() && !families.contains(family));
    let xxl_variants = hints
        .iter()
        .filter_map(|(family, variant)| {
            (family == &Architecture::StableDiffusionXl)
                .then_some(*variant)
                .flatten()
        })
        .collect::<BTreeSet<_>>();
    let family = if families.len() == 1 && !conflicting_hint_families && xxl_variants.len() <= 1 {
        families.into_iter().next()
    } else {
        None
    };
    let mut warnings = vec![
        "Family signals and creator metadata do not verify compatibility with a specific model."
            .to_owned(),
    ];
    if family.is_none() {
        warnings
            .push("The adapter's base family is unknown or has conflicting evidence.".to_owned());
    }
    LoraDetectionOutcome::Detected(LoraDetection {
        family,
        evidence,
        metadata_hints,
        warnings,
    })
}

fn structural_family(tensor: &TensorSignature) -> Option<Architecture> {
    let name = tensor.name.as_str();
    if name.starts_with("lora_unet_double_blocks_") || name.starts_with("lora_unet_single_blocks_")
    {
        return Some(Architecture::Flux1);
    }
    if name.starts_with("lora_unet_")
        && (name.contains("attn2_to_k") || name.contains("attn2_to_v"))
    {
        return match tensor.shape.get(1) {
            Some(768) => Some(Architecture::StableDiffusion15),
            Some(2048) => Some(Architecture::StableDiffusionXl),
            _ => None,
        };
    }
    None
}

fn classify_hint(value: &str) -> Option<(Architecture, Option<&'static str>)> {
    let value = value.to_ascii_lowercase();
    if value.contains("sdxl") || value.contains("stable-diffusion-xl") {
        let variant = if value.contains("v0-9") || value.contains("v0.9") {
            Some("0.9")
        } else if value.contains("v1") || value.contains("1.0") {
            Some("1")
        } else {
            None
        };
        Some((Architecture::StableDiffusionXl, variant))
    } else if value.contains("flux1") || value.contains("flux-1") {
        Some((Architecture::Flux1, None))
    } else if value.contains("sd_v1") || value.contains("stable-diffusion-v1") {
        Some((Architecture::StableDiffusion15, None))
    } else {
        None
    }
}
