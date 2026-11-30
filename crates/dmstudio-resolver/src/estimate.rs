//! Advisory memory estimates for any model (ADR-018).
//!
//! Unlike the exact measured profiles in [`crate::fit`], these estimates are
//! derived from file sizes, architecture, and image size. They are guidance
//! only and must never block a download or a generation.

use crate::fit::{GpuMemoryKind, HardwareSnapshot};
use serde::{Deserialize, Serialize};

const GIB: u64 = 1024 * 1024 * 1024;
const MEGAPIXEL: u64 = 1024 * 1024;
const MAX_DIMENSION: u32 = 16_384;

/// Fixed allowance for the worker process, runtime context, and backend buffers.
pub const RUNTIME_OVERHEAD_BYTES: u64 = 3 * GIB / 4;

struct ArchitectureProfile {
    activation_bytes_per_megapixel: u64,
    default_size: u32,
}

fn architecture_profile(architecture: Option<&str>) -> Option<ArchitectureProfile> {
    let (activation, default_size) = match architecture? {
        "stable-diffusion-1.5" => (3 * GIB / 2, 512),
        "stable-diffusion-xl" => (5 * GIB / 2, 1024),
        "flux.1" => (3 * GIB, 1024),
        _ => return None,
    };
    Some(ArchitectureProfile {
        activation_bytes_per_megapixel: activation,
        default_size,
    })
}

/// Unknown model types use the most demanding supported activation rate.
const UNKNOWN_PROFILE: ArchitectureProfile = ArchitectureProfile {
    activation_bytes_per_megapixel: 3 * GIB,
    default_size: 1024,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EstimateQuery {
    pub architecture: Option<String>,
    /// Combined size of every weight file loaded for one generation.
    pub weight_bytes: Option<u64>,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EstimateStatus {
    LikelyFits,
    Tight,
    LikelyTooLarge,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FitEstimate {
    pub status: EstimateStatus,
    pub required_bytes: Option<u64>,
    /// Unified memory usable by the GPU, or free discrete VRAM.
    pub available_bytes: Option<u64>,
    /// Free system memory that a discrete GPU can spill weights into.
    pub system_spill_bytes: Option<u64>,
    pub uses_system_memory: bool,
    pub width: u32,
    pub height: u32,
    pub notes: Vec<String>,
}

/// Estimated peak memory for one generation, or `None` for an invalid size.
pub fn required_bytes(
    architecture: Option<&str>,
    weight_bytes: u64,
    width: u32,
    height: u32,
) -> Option<u64> {
    if width == 0 || height == 0 || width > MAX_DIMENSION || height > MAX_DIMENSION {
        return None;
    }
    let profile = architecture_profile(architecture).unwrap_or(UNKNOWN_PROFILE);
    let pixels = u128::from(width) * u128::from(height);
    let activation = (u128::from(profile.activation_bytes_per_megapixel) * pixels)
        .div_ceil(u128::from(MEGAPIXEL));
    let total = u128::from(weight_bytes) + activation + u128::from(RUNTIME_OVERHEAD_BYTES);
    Some(u64::try_from(total).unwrap_or(u64::MAX))
}

pub fn estimate_memory(query: &EstimateQuery, hardware: &HardwareSnapshot) -> FitEstimate {
    let architecture = query.architecture.as_deref();
    let profile = architecture_profile(architecture);
    let default_size = profile
        .as_ref()
        .map_or(UNKNOWN_PROFILE.default_size, |profile| profile.default_size);
    let width = query.width.unwrap_or(default_size);
    let height = query.height.unwrap_or(default_size);
    let mut notes = vec![
        "Estimate based on file sizes, image size, and typical runtime overhead; actual memory use varies."
            .to_owned(),
    ];
    if profile.is_none() {
        notes.push(
            "The model type is unknown, so the estimate assumes the most demanding supported type."
                .to_owned(),
        );
    }
    let mut estimate = FitEstimate {
        status: EstimateStatus::Unknown,
        required_bytes: None,
        available_bytes: None,
        system_spill_bytes: None,
        uses_system_memory: false,
        width,
        height,
        notes,
    };

    if matches!(
        architecture,
        Some("moss-image" | "krea-2" | "qwen-image" | "qwen-image-2-1")
    ) {
        estimate.notes.clear();
        estimate.notes.push(
            "Memory estimates are not calibrated for this model family; fit is unknown.".to_owned(),
        );
        return estimate;
    }

    let Some(weight_bytes) = query.weight_bytes else {
        estimate
            .notes
            .push("File sizes are unknown, so memory can't be estimated.".to_owned());
        return estimate;
    };
    let Some(required) = required_bytes(architecture, weight_bytes, width, height) else {
        estimate
            .notes
            .push("The image size is invalid, so memory can't be estimated.".to_owned());
        return estimate;
    };
    estimate.required_bytes = Some(required);

    let Some(gpu) = hardware.gpu.as_ref() else {
        estimate
            .notes
            .push("GPU memory could not be detected.".to_owned());
        return estimate;
    };
    let Some(system_available) = hardware.system_available_bytes else {
        estimate
            .notes
            .push("Available system memory could not be detected.".to_owned());
        return estimate;
    };
    let primary = match gpu.kind {
        GpuMemoryKind::Unified => gpu
            .working_set_limit_bytes
            .map(|limit| system_available.min(limit)),
        GpuMemoryKind::DiscreteVram => gpu.available_bytes,
    };
    let Some(primary) = primary else {
        estimate
            .notes
            .push("Available GPU memory could not be detected.".to_owned());
        return estimate;
    };
    estimate.available_bytes = Some(primary);
    if gpu.kind == GpuMemoryKind::DiscreteVram {
        estimate.system_spill_bytes = Some(system_available);
    }

    let comfortably_within = |capacity: u64| u128::from(required) * 5 <= u128::from(capacity) * 4;
    estimate.status = if comfortably_within(primary) {
        EstimateStatus::LikelyFits
    } else if required <= primary {
        estimate.notes.push(
            "Memory is tight; closing other apps or choosing a smaller image size may help."
                .to_owned(),
        );
        EstimateStatus::Tight
    } else if gpu.kind == GpuMemoryKind::DiscreteVram
        && u128::from(required) <= u128::from(primary) + u128::from(system_available)
    {
        estimate.uses_system_memory = true;
        estimate
            .notes
            .push("Part of the model would run from system memory, which is slower.".to_owned());
        EstimateStatus::Tight
    } else {
        EstimateStatus::LikelyTooLarge
    };
    estimate
}
