//! DMS-028 output parity: fixed-seed reference manifests, SSIM scoring, and the
//! rule that a recipe may be stable only with a passing parity record (ADR-022).

use crate::recipe::is_slug;
use crate::{
    AllowedCategory, CategoricalParameter, DependencyRole, Recipe, SourceReference,
    DIMENSION_MULTIPLE,
};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

const PARITY_SCHEMA_VERSION: u32 = 1;
const WINDOW: usize = 11;
const SIGMA: f64 = 1.5;
const C1: f64 = (0.01 * 255.0) * (0.01 * 255.0);
const C2: f64 = (0.03 * 255.0) * (0.03 * 255.0);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RgbImage {
    pub width: u32,
    pub height: u32,
    /// Row-major 8-bit RGB triplets.
    pub pixels: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ParityManifest {
    pub schema_version: u32,
    pub recipe_id: String,
    pub checkpoint_sha256: String,
    pub cases: Vec<ParityCase>,
    #[serde(default)]
    pub reference: Option<ReferenceProvenance>,
    #[serde(default)]
    pub acceptance: Option<ParityAcceptance>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ParityCase {
    pub id: String,
    pub prompt: String,
    pub negative_prompt: Option<String>,
    pub seed: u32,
    pub width: u32,
    pub height: u32,
    pub steps: u32,
    pub cfg_scale: f64,
    pub sampler: AllowedCategory,
    pub scheduler: AllowedCategory,
    #[serde(default)]
    pub image: Option<String>,
    #[serde(default)]
    pub image_sha256: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReferenceProvenance {
    pub tool: String,
    pub version: String,
    pub commit: Option<String>,
    pub torch: String,
    pub device: String,
    pub precision: String,
    pub noise: String,
    pub platform: String,
    pub generated_on: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ParityMetric {
    /// Mean SSIM of BT.601 luma, 11x11 Gaussian window (sigma 1.5), K1 0.01, K2 0.03.
    Ssim,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ParityAcceptance {
    pub metric: ParityMetric,
    pub threshold: f64,
    pub recipe_revision: u64,
    pub runtime_version: String,
    pub backend: String,
    pub bridge_sha256: String,
    pub evaluated_on: String,
    pub scores: BTreeMap<String, f64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParityError(String);

impl fmt::Display for ParityError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for ParityError {}

fn invalid<T>(message: impl Into<String>) -> Result<T, ParityError> {
    Err(ParityError(message.into()))
}

fn is_sha256(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn is_file_name(value: &str) -> bool {
    !value.is_empty()
        && value != "."
        && value != ".."
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
}

pub fn parse_parity_manifest(json: &str) -> Result<ParityManifest, ParityError> {
    let manifest: ParityManifest = serde_json::from_str(json)
        .map_err(|error| ParityError(format!("invalid parity manifest: {error}")))?;
    validate(&manifest)?;
    Ok(manifest)
}

fn validate(manifest: &ParityManifest) -> Result<(), ParityError> {
    if manifest.schema_version != PARITY_SCHEMA_VERSION {
        return invalid("unsupported parity manifest schema version");
    }
    if !is_slug(&manifest.recipe_id) {
        return invalid("parity recipe id must be a slug");
    }
    if !is_sha256(&manifest.checkpoint_sha256) {
        return invalid("checkpoint SHA-256 must contain 64 hexadecimal characters");
    }
    if manifest.cases.is_empty() {
        return invalid("a parity manifest needs at least one case");
    }
    let mut ids = BTreeSet::new();
    for case in &manifest.cases {
        if !is_slug(&case.id) || !ids.insert(case.id.as_str()) {
            return invalid(format!("case id '{}' must be a unique slug", case.id));
        }
        if case.prompt.trim().is_empty() {
            return invalid(format!("case '{}' needs a prompt", case.id));
        }
        if !case
            .sampler
            .matches_parameter(CategoricalParameter::Sampler)
            || !case
                .scheduler
                .matches_parameter(CategoricalParameter::Scheduler)
        {
            return invalid(format!(
                "case '{}' has an invalid sampler or scheduler",
                case.id
            ));
        }
        let dimension =
            |value: u32| (64..=8192).contains(&value) && value.is_multiple_of(DIMENSION_MULTIPLE);
        let in_range = dimension(case.width)
            && dimension(case.height)
            && (1..=150).contains(&case.steps)
            && (0.0..=100.0).contains(&case.cfg_scale);
        if !in_range {
            return invalid(format!("case '{}' has out-of-range settings", case.id));
        }
        if case
            .image
            .as_deref()
            .is_some_and(|image| !is_file_name(image))
            || case
                .image_sha256
                .as_deref()
                .is_some_and(|digest| !is_sha256(digest))
        {
            return invalid(format!("case '{}' has an invalid reference image", case.id));
        }
        if manifest.reference.is_some() && (case.image.is_none() || case.image_sha256.is_none()) {
            return invalid(format!("case '{}' has no reference image", case.id));
        }
    }
    if let Some(acceptance) = &manifest.acceptance {
        if manifest.reference.is_none() {
            return invalid("an acceptance record requires reference provenance");
        }
        if !(acceptance.threshold > 0.0 && acceptance.threshold <= 1.0) {
            return invalid("parity threshold must be in (0, 1]");
        }
        if !is_sha256(&acceptance.bridge_sha256) || acceptance.runtime_version.trim().is_empty() {
            return invalid("acceptance record has invalid runtime evidence");
        }
        if acceptance
            .scores
            .keys()
            .map(String::as_str)
            .collect::<BTreeSet<_>>()
            != ids
        {
            return invalid("acceptance scores must cover exactly the manifest cases");
        }
        if acceptance
            .scores
            .values()
            .any(|score| !score.is_finite() || !(-1.0..=1.0).contains(score))
        {
            return invalid("SSIM scores must be in [-1, 1]");
        }
    }
    Ok(())
}

fn recipe_checkpoint_sha256(recipe: &Recipe) -> Option<&str> {
    recipe
        .dependencies
        .iter()
        .find(|dependency| dependency.role == DependencyRole::Checkpoint)
        .and_then(|dependency| match &dependency.source {
            Some(SourceReference::HuggingFace { sha256, .. }) => sha256.as_deref(),
            None => None,
        })
}

/// A stable recipe needs a passing parity record for its exact revision,
/// runtime version, checkpoint, and generation defaults.
pub fn check_stable_parity(recipe: &Recipe, manifest: &ParityManifest) -> Result<(), ParityError> {
    if manifest.recipe_id != recipe.id {
        return invalid("parity manifest is for a different recipe");
    }
    let Some(acceptance) = &manifest.acceptance else {
        return invalid("no parity acceptance record");
    };
    if acceptance.recipe_revision != recipe.revision {
        return invalid(format!(
            "parity was recorded for revision {}, not {}",
            acceptance.recipe_revision, recipe.revision
        ));
    }
    if !recipe
        .runtime_compatibility
        .versions
        .contains(&acceptance.runtime_version)
    {
        return invalid("parity runtime version is not one of the recipe's runtime versions");
    }
    if recipe_checkpoint_sha256(recipe) != Some(manifest.checkpoint_sha256.as_str()) {
        return invalid("parity checkpoint differs from the recipe's pinned checkpoint");
    }
    let Some(defaults) = &recipe.generation.defaults else {
        return invalid("recipe has no generation defaults to validate");
    };
    let covers_defaults = manifest.cases.iter().any(|case| {
        defaults.sampler == Some(case.sampler)
            && defaults.scheduler == Some(case.scheduler)
            && defaults.steps == Some(case.steps)
            && defaults.cfg_scale == Some(case.cfg_scale)
            && defaults.width == Some(case.width)
            && defaults.height == Some(case.height)
    });
    if !covers_defaults {
        return invalid("no parity case uses the recipe's generation defaults");
    }
    if let Some((case, score)) = acceptance
        .scores
        .iter()
        .find(|(_, score)| **score < acceptance.threshold)
    {
        return invalid(format!(
            "case '{case}' scored {score:.4}, below the {:.4} threshold",
            acceptance.threshold
        ));
    }
    Ok(())
}

fn luma(image: &RgbImage) -> Vec<f64> {
    image
        .pixels
        .chunks_exact(3)
        .map(|pixel| {
            0.299 * f64::from(pixel[0]) + 0.587 * f64::from(pixel[1]) + 0.114 * f64::from(pixel[2])
        })
        .collect()
}

fn gaussian_kernel() -> [f64; WINDOW] {
    let mut kernel = [0.0; WINDOW];
    let center = (WINDOW / 2) as f64;
    for (index, weight) in kernel.iter_mut().enumerate() {
        let offset = index as f64 - center;
        *weight = (-(offset * offset) / (2.0 * SIGMA * SIGMA)).exp();
    }
    let total: f64 = kernel.iter().sum();
    kernel.map(|weight| weight / total)
}

/// Separable Gaussian filter over the fully covered ("valid") region.
fn filter(values: &[f64], width: usize, height: usize, kernel: &[f64; WINDOW]) -> Vec<f64> {
    let out_width = width - WINDOW + 1;
    let out_height = height - WINDOW + 1;
    let mut horizontal = vec![0.0; out_width * height];
    for y in 0..height {
        let row = &values[y * width..(y + 1) * width];
        for x in 0..out_width {
            horizontal[y * out_width + x] = kernel
                .iter()
                .zip(&row[x..x + WINDOW])
                .map(|(weight, value)| weight * value)
                .sum();
        }
    }
    let mut result = vec![0.0; out_width * out_height];
    for y in 0..out_height {
        for x in 0..out_width {
            result[y * out_width + x] = kernel
                .iter()
                .enumerate()
                .map(|(offset, weight)| weight * horizontal[(y + offset) * out_width + x])
                .sum();
        }
    }
    result
}

/// Mean structural similarity (Wang et al. 2004) of two equally sized RGB images.
pub fn ssim(reference: &RgbImage, candidate: &RgbImage) -> Result<f64, ParityError> {
    if reference.width != candidate.width || reference.height != candidate.height {
        return invalid("images have different dimensions");
    }
    let (width, height) = (reference.width as usize, reference.height as usize);
    if width < WINDOW || height < WINDOW {
        return invalid("images are smaller than the SSIM window");
    }
    let expected = width * height * 3;
    if reference.pixels.len() != expected || candidate.pixels.len() != expected {
        return invalid("image pixel data does not match its dimensions");
    }
    let kernel = gaussian_kernel();
    let x = luma(reference);
    let y = luma(candidate);
    let products = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a * b).collect::<Vec<_>>();
    let mean_x = filter(&x, width, height, &kernel);
    let mean_y = filter(&y, width, height, &kernel);
    let mean_xx = filter(&products(&x, &x), width, height, &kernel);
    let mean_yy = filter(&products(&y, &y), width, height, &kernel);
    let mean_xy = filter(&products(&x, &y), width, height, &kernel);
    let total: f64 = (0..mean_x.len())
        .map(|index| {
            let (mx, my) = (mean_x[index], mean_y[index]);
            let variance_x = mean_xx[index] - mx * mx;
            let variance_y = mean_yy[index] - my * my;
            let covariance = mean_xy[index] - mx * my;
            ((2.0 * mx * my + C1) * (2.0 * covariance + C2))
                / ((mx * mx + my * my + C1) * (variance_x + variance_y + C2))
        })
        .sum();
    Ok(total / mean_x.len() as f64)
}
