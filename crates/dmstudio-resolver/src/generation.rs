//! Recipe- or family-bounded text-to-image settings: verified defaults, allowed
//! ranges, and resolution presets for the generation screen.

use crate::recipe::{
    AllowedCategory, CategoricalParameter, GenerationProfile, GenerationStatus, NumericParameter,
    ParameterConstraints, Recipe,
};
use serde::{Deserialize, Serialize};
use std::fmt;

/// Latent dimensions must align with the model's downsampling factor.
pub const DIMENSION_MULTIPLE: u32 = 64;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GenerationSettings {
    pub width: u32,
    pub height: u32,
    pub steps: u32,
    pub cfg_scale: f64,
    pub sampler: AllowedCategory,
    pub scheduler: AllowedCategory,
    #[serde(default)]
    pub flow_shift: Option<f64>,
    #[serde(default)]
    pub sigmas: Option<Vec<f64>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NumericBounds {
    pub minimum: f64,
    pub maximum: f64,
}

impl NumericBounds {
    fn contains(self, value: f64) -> bool {
        value.is_finite() && value >= self.minimum && value <= self.maximum
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ResolutionPreset {
    pub label: String,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GenerationOptions {
    pub defaults: GenerationSettings,
    pub presets: Vec<ResolutionPreset>,
    pub steps: NumericBounds,
    pub cfg_scale: NumericBounds,
    pub width: NumericBounds,
    pub height: NumericBounds,
    pub flow_shift: Option<NumericBounds>,
    pub dimension_multiple: u32,
    pub samplers: Vec<AllowedCategory>,
    pub schedulers: Vec<AllowedCategory>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GenerationSettingsError(String);

impl fmt::Display for GenerationSettingsError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for GenerationSettingsError {}

fn invalid<T>(message: impl Into<String>) -> Result<T, GenerationSettingsError> {
    Err(GenerationSettingsError(message.into()))
}

/// Returns the recipe's generation options with the given resolution presets,
/// or an error when the recipe does not declare complete verified defaults and
/// bounds. Presets outside the recipe's bounds are dropped.
pub fn generation_options(
    recipe: &Recipe,
    presets: &[ResolutionPreset],
) -> Result<GenerationOptions, GenerationSettingsError> {
    options_from(
        &recipe.display_name,
        &recipe.parameters,
        &recipe.generation,
        presets,
    )
}

pub(crate) fn options_from(
    display_name: &str,
    parameters: &ParameterConstraints,
    generation: &GenerationProfile,
    presets: &[ResolutionPreset],
) -> Result<GenerationOptions, GenerationSettingsError> {
    let unavailable = || {
        GenerationSettingsError(format!(
            "{display_name} has no verified generation defaults yet."
        ))
    };
    if generation.status != GenerationStatus::Verified {
        return Err(unavailable());
    }
    let defaults = generation.defaults.as_ref().ok_or_else(unavailable)?;
    let bounds = |parameter| {
        parameters
            .numeric
            .get(&parameter)
            .and_then(|range| {
                Some(NumericBounds {
                    minimum: range.minimum?,
                    maximum: range.maximum?,
                })
            })
            .ok_or_else(unavailable)
    };
    let allowed = |parameter| {
        parameters
            .categorical
            .get(&parameter)
            .cloned()
            .ok_or_else(unavailable)
    };
    let options = GenerationOptions {
        defaults: GenerationSettings {
            width: defaults.width.ok_or_else(unavailable)?,
            height: defaults.height.ok_or_else(unavailable)?,
            steps: defaults.steps.ok_or_else(unavailable)?,
            cfg_scale: defaults.cfg_scale.ok_or_else(unavailable)?,
            sampler: defaults.sampler.ok_or_else(unavailable)?,
            scheduler: defaults.scheduler.ok_or_else(unavailable)?,
            flow_shift: defaults.flow_shift,
            sigmas: defaults.sigmas.clone(),
        },
        presets: Vec::new(),
        steps: bounds(NumericParameter::Steps)?,
        cfg_scale: bounds(NumericParameter::CfgScale)?,
        width: bounds(NumericParameter::Width)?,
        height: bounds(NumericParameter::Height)?,
        flow_shift: defaults
            .flow_shift
            .map(|_| bounds(NumericParameter::FlowShift))
            .transpose()?,
        dimension_multiple: DIMENSION_MULTIPLE,
        samplers: allowed(CategoricalParameter::Sampler)?,
        schedulers: allowed(CategoricalParameter::Scheduler)?,
    };
    validate_generation_settings(&options, &options.defaults)?;
    let mut presets = presets
        .iter()
        .filter(|preset| dimensions_valid(&options, preset.width, preset.height))
        .cloned()
        .collect::<Vec<_>>();
    if !presets.iter().any(|preset| {
        preset.width == options.defaults.width && preset.height == options.defaults.height
    }) {
        presets.insert(
            0,
            ResolutionPreset {
                label: "Default".to_owned(),
                width: options.defaults.width,
                height: options.defaults.height,
            },
        );
    }
    Ok(GenerationOptions { presets, ..options })
}

/// Checks user-chosen settings against previously resolved generation options.
pub fn validate_generation_settings(
    options: &GenerationOptions,
    settings: &GenerationSettings,
) -> Result<(), GenerationSettingsError> {
    if !dimensions_valid(options, settings.width, settings.height) {
        return invalid(format!(
            "Image size must be {}–{} × {}–{} pixels in multiples of {}.",
            options.width.minimum,
            options.width.maximum,
            options.height.minimum,
            options.height.maximum,
            options.dimension_multiple
        ));
    }
    if !options.steps.contains(f64::from(settings.steps)) {
        return invalid(format!(
            "Steps must be from {} to {}.",
            options.steps.minimum, options.steps.maximum
        ));
    }
    if !options.cfg_scale.contains(settings.cfg_scale) {
        return invalid(format!(
            "Guidance (CFG) must be from {} to {}.",
            options.cfg_scale.minimum, options.cfg_scale.maximum
        ));
    }
    if !options.samplers.contains(&settings.sampler) {
        return invalid("This sampler isn't available for this model.");
    }
    if !options.schedulers.contains(&settings.scheduler) {
        return invalid("This scheduler isn't available for this model.");
    }
    if options.defaults.flow_shift.is_some() && settings.flow_shift.is_none() {
        return invalid("This model requires its configured flow shift.");
    }
    if let Some(flow_shift) = settings.flow_shift {
        if flow_shift <= 0.0
            || !options
                .flow_shift
                .is_some_and(|bounds| bounds.contains(flow_shift))
        {
            return invalid("Flow shift is outside this model's supported range.");
        }
    }
    if let Some(expected) = &options.defaults.sigmas {
        let matches_runtime_schedule = settings.sigmas.as_ref().is_some_and(|actual| {
            actual.len() == expected.len()
                && actual
                    .iter()
                    .zip(expected)
                    .all(|(actual, expected)| *actual as f32 == *expected as f32)
        });
        if !matches_runtime_schedule {
            return invalid("This model requires its exact configured sigma schedule.");
        }
    }
    if let Some(sigmas) = &settings.sigmas {
        let expected_len = usize::try_from(settings.steps)
            .ok()
            .and_then(|steps| steps.checked_add(1));
        if sigmas.len() < 2
            || sigmas.len() > 10_001
            || expected_len != Some(sigmas.len())
            || sigmas
                .iter()
                .any(|sigma| !sigma.is_finite() || !(0.0..=1.0).contains(sigma))
            || sigmas.windows(2).any(|pair| pair[0] <= pair[1])
        {
            return invalid(
                "Sigma values must be finite, descend strictly within [0, 1], and contain one more value than steps.",
            );
        }
    }
    Ok(())
}

fn dimensions_valid(options: &GenerationOptions, width: u32, height: u32) -> bool {
    width.is_multiple_of(options.dimension_multiple)
        && height.is_multiple_of(options.dimension_multiple)
        && options.width.contains(f64::from(width))
        && options.height.contains(f64::from(height))
}
