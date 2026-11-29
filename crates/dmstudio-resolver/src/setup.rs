use crate::{validate_generation_settings, GenerationOptions, GenerationSettings, ModelSlot};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SetupProfile {
    pub kind: SetupProfileKind,
    pub id: String,
    pub revision: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SetupProfileKind {
    Recipe,
    Family,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SetupFile {
    pub slot: ModelSlot,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SetupLora {
    pub sha256: String,
    pub weight: f32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SetupPrompt {
    pub name: String,
    pub prompt: String,
    pub negative_prompt: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CustomSetup {
    pub name: String,
    #[serde(default)]
    pub subtitle: String,
    #[serde(default)]
    pub description: String,
    pub profile: SetupProfile,
    pub files: Vec<SetupFile>,
    pub loras: Vec<SetupLora>,
    pub defaults: GenerationSettings,
    pub prompts: Vec<SetupPrompt>,
}

impl CustomSetup {
    pub fn validate(&self, options: &GenerationOptions) -> Result<(), String> {
        if self.name.trim().is_empty() || self.name.chars().count() > 100 {
            return Err("Give the setup a name of 1 to 100 characters.".to_owned());
        }
        if self.subtitle.chars().count() > 160 {
            return Err("Keep the setup subtitle within 160 characters.".to_owned());
        }
        if self.description.chars().count() > 2000 {
            return Err("Keep the setup description within 2,000 characters.".to_owned());
        }
        if self.files.len() > 5 || self.loras.len() > crate::recipe::MAX_RECIPE_LORAS {
            return Err("A setup supports at most five model files and eight LoRAs.".to_owned());
        }
        let mut slots = BTreeSet::new();
        for file in &self.files {
            if !valid_sha256(&file.sha256) || !slots.insert(file.slot) {
                return Err("Each file needs a valid checksum and a unique role.".to_owned());
            }
        }
        let mut adapters = BTreeSet::new();
        for lora in &self.loras {
            if !valid_sha256(&lora.sha256)
                || !adapters.insert(lora.sha256.to_ascii_lowercase())
                || !lora.weight.is_finite()
                || !(-2.0..=2.0).contains(&lora.weight)
            {
                return Err("LoRAs must be unique files with weights from -2 to 2.".to_owned());
            }
        }
        if self.prompts.len() > 16
            || self.prompts.iter().any(|prompt| {
                prompt.name.trim().is_empty()
                    || prompt.name.chars().count() > 100
                    || prompt.prompt.trim().is_empty()
                    || prompt.prompt.chars().count() > 2000
                    || prompt.negative_prompt.chars().count() > 2000
            })
        {
            return Err("Save up to 16 named test prompts, with up to 2,000 characters per prompt or negative prompt.".to_owned());
        }
        validate_generation_settings(options, &self.defaults).map_err(|error| error.to_string())
    }
}

fn valid_sha256(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// Expected hashes come from the trusted profile, not from user configuration.
/// Recognized standalone checkpoints supply their freshly verified identity.
pub fn setup_stack_problems(
    files: &[SetupFile],
    required: &[(ModelSlot, String)],
    available: &BTreeSet<String>,
) -> Vec<String> {
    let mut problems = Vec::new();
    for (slot, expected) in required {
        match files.iter().find(|file| file.slot == *slot) {
            None => problems.push(format!("Choose a {} file.", slot.as_str())),
            Some(file) if !file.sha256.eq_ignore_ascii_case(expected) => {
                problems.push(format!(
                    "The {} file is not verified for this stack. Choose a compatible file or another base setup.",
                    slot.as_str()
                ));
            }
            Some(file) if !available.contains(&file.sha256.to_ascii_lowercase()) => {
                problems.push(format!("The {} file is missing or changed.", slot.as_str()));
            }
            _ => {}
        }
    }
    for file in files {
        if !required.iter().any(|(slot, _)| *slot == file.slot) {
            problems.push(format!(
                "This stack does not use a {} file.",
                file.slot.as_str()
            ));
        }
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matching_family_labels_do_not_make_a_swapped_component_compatible() {
        let expected = vec![(ModelSlot::Vae, "a".repeat(64))];
        let available = BTreeSet::from(["a".repeat(64), "b".repeat(64)]);
        let mut files = vec![SetupFile {
            slot: ModelSlot::Vae,
            sha256: "b".repeat(64),
        }];
        assert!(setup_stack_problems(&files, &expected, &available)[0].contains("not verified"));
        files[0].sha256 = "a".repeat(64);
        assert!(setup_stack_problems(&files, &expected, &available).is_empty());
        assert!(setup_stack_problems(&files, &expected, &BTreeSet::new())[0].contains("missing"));
        assert!(setup_stack_problems(&[], &expected, &available)[0].contains("Choose"));
    }
}
