//! Recipe-bounded text-to-image settings: verified defaults, allowed ranges,
//! and resolution presets for the generation screen.

use crate::recipe::{
    AllowedCategory, CategoricalParameter, GenerationStatus, NumericParameter, Recipe,
};
use crate::Architecture;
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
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

/// Returns the recipe's generation options, or an error when the recipe does
/// not declare complete verified defaults and bounds.
pub fn generation_options(recipe: &Recipe) -> Result<GenerationOptions, GenerationSettingsError> {
    let unavailable = || {
        GenerationSettingsError(format!(
            "{} has no verified generation defaults yet.",
            recipe.display_name
        ))
    };
    if recipe.generation.status != GenerationStatus::Verified {
        return Err(unavailable());
    }
    let defaults = recipe
        .generation
        .defaults
        .as_ref()
        .ok_or_else(unavailable)?;
    let bounds = |parameter| {
        recipe
            .parameters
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
        recipe
            .parameters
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
        },
        presets: Vec::new(),
        steps: bounds(NumericParameter::Steps)?,
        cfg_scale: bounds(NumericParameter::CfgScale)?,
        width: bounds(NumericParameter::Width)?,
        height: bounds(NumericParameter::Height)?,
        dimension_multiple: DIMENSION_MULTIPLE,
        samplers: allowed(CategoricalParameter::Sampler)?,
        schedulers: allowed(CategoricalParameter::Scheduler)?,
    };
    validate_against(&options, &options.defaults)?;
    let presets = architecture_presets(&recipe.architecture)
        .iter()
        .filter(|(_, width, height)| dimensions_valid(&options, *width, *height))
        .map(|(label, width, height)| ResolutionPreset {
            label: (*label).to_owned(),
            width: *width,
            height: *height,
        })
        .collect::<Vec<_>>();
    let mut presets = presets;
    if !presets.iter().any(|preset| {
        preset.width == options.defaults.width && preset.height == options.defaults.height
    }) {
        presets.insert(
            0,
            ResolutionPreset {
                label: "Recipe default".to_owned(),
                width: options.defaults.width,
                height: options.defaults.height,
            },
        );
    }
    Ok(GenerationOptions { presets, ..options })
}

/// Checks user-chosen settings against the recipe's declared bounds.
pub fn validate_generation_settings(
    recipe: &Recipe,
    settings: &GenerationSettings,
) -> Result<(), GenerationSettingsError> {
    validate_against(&generation_options(recipe)?, settings)
}

fn validate_against(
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
    Ok(())
}

fn dimensions_valid(options: &GenerationOptions, width: u32, height: u32) -> bool {
    width.is_multiple_of(options.dimension_multiple)
        && height.is_multiple_of(options.dimension_multiple)
        && options.width.contains(f64::from(width))
        && options.height.contains(f64::from(height))
}

fn architecture_presets(architecture: &Architecture) -> &'static [(&'static str, u32, u32)] {
    match architecture {
        Architecture::StableDiffusion15 => &[
            ("Square", 512, 512),
            ("Portrait", 512, 768),
            ("Landscape", 768, 512),
        ],
        Architecture::StableDiffusionXl | Architecture::Flux1 => &[
            ("Square", 1024, 1024),
            ("Portrait", 832, 1216),
            ("Landscape", 1216, 832),
        ],
    }
}
