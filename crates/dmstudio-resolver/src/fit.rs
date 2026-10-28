use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FitStatus {
    Fits,
    FitsWithOffload,
    WontFit,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GpuMemoryKind {
    Unified,
    DiscreteVram,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GpuMemory {
    pub vendor: Option<String>,
    pub model: Option<String>,
    pub kind: GpuMemoryKind,
    pub total_bytes: Option<u64>,
    pub available_bytes: Option<u64>,
    pub working_set_limit_bytes: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HardwareSnapshot {
    pub hardware_key: Option<String>,
    pub system_total_bytes: Option<u64>,
    pub system_used_bytes: Option<u64>,
    pub system_available_bytes: Option<u64>,
    pub gpu: Option<GpuMemory>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryRequirement {
    pub gpu_bytes: u64,
    pub system_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FitQuery {
    pub recipe_id: String,
    pub quantization: Option<String>,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FitProfile {
    pub hardware_key: String,
    pub recipe_id: String,
    pub quantization: Option<String>,
    pub width: u32,
    pub height: u32,
    pub standard: MemoryRequirement,
    pub offload: Option<MemoryRequirement>,
    pub evidence: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FitResult {
    pub status: FitStatus,
    pub peak_memory: Option<MemoryRequirement>,
    pub evidence: Vec<String>,
    pub limitations: Vec<String>,
    #[serde(skip)]
    validated_offload_profile: Option<ValidatedOffloadProfile>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedOffloadProfile {
    hardware_key: String,
    query: FitQuery,
    start_with_offload: bool,
}

impl ValidatedOffloadProfile {
    pub fn start_with_offload(&self) -> bool {
        self.start_with_offload
    }

    pub fn matches(&self, hardware_key: Option<&str>, query: &FitQuery) -> bool {
        hardware_key == Some(self.hardware_key.as_str()) && query == &self.query
    }
}

impl FitResult {
    pub fn validated_offload_profile(&self) -> Option<ValidatedOffloadProfile> {
        self.validated_offload_profile.clone()
    }
}

pub fn estimate_fit(
    query: &FitQuery,
    hardware: &HardwareSnapshot,
    profiles: &[FitProfile],
) -> FitResult {
    let Some(hardware_key) = hardware.hardware_key.as_deref() else {
        return unknown("The detected hardware identity is unavailable.");
    };
    let matching = profiles
        .iter()
        .filter(|profile| {
            profile.hardware_key == hardware_key
                && profile.recipe_id == query.recipe_id
                && profile.quantization == query.quantization
                && profile.width == query.width
                && profile.height == query.height
        })
        .collect::<Vec<_>>();
    if matching.len() != 1 {
        return unknown(if matching.is_empty() {
            "No exact measured profile exists for this hardware, recipe, quantization, and resolution."
        } else {
            "More than one measured profile matches this configuration."
        });
    }

    let profile = matching[0];
    if profile.width == 0
        || profile.height == 0
        || profile.standard.gpu_bytes == 0
        || profile.standard.system_bytes == 0
        || profile
            .offload
            .is_some_and(|memory| memory.gpu_bytes == 0 || memory.system_bytes == 0)
        || profile.evidence.is_empty()
    {
        return unknown("The matching measured profile is incomplete.");
    }

    match fits(&profile.standard, hardware) {
        Some(true) => FitResult {
            status: FitStatus::Fits,
            peak_memory: Some(profile.standard),
            evidence: profile.evidence.clone(),
            limitations: vec![
                "Fit is based on this exact measured configuration and the current available-memory snapshot.".to_owned(),
            ],
            validated_offload_profile: profile
                .offload
                .filter(|offload| fits(offload, hardware) == Some(true))
                .map(|_| validated_offload_profile(profile, query, false)),
        },
        Some(false) => match profile.offload {
            Some(offload) => match fits(&offload, hardware) {
                Some(true) => FitResult {
                    status: FitStatus::FitsWithOffload,
                    peak_memory: Some(offload),
                    evidence: profile.evidence.clone(),
                    limitations: vec![
                        "Offload is reported only because this exact profile was measured."
                            .to_owned(),
                        "Fit is based on the current available-memory snapshot.".to_owned(),
                    ],
                    validated_offload_profile: Some(validated_offload_profile(
                        profile, query, true,
                    )),
                },
                Some(false) => FitResult {
                    status: FitStatus::WontFit,
                    peak_memory: Some(profile.standard),
                    evidence: profile.evidence.clone(),
                    limitations: vec![
                        "The measured standard and offload peaks exceed currently available memory."
                            .to_owned(),
                        "Available memory can change when other applications start or stop."
                            .to_owned(),
                    ],
                    validated_offload_profile: None,
                },
                None => unknown("Current memory availability is incomplete or uncertain."),
            },
            None => unknown("No measured offload profile exists for this configuration."),
        },
        None => unknown("Current memory availability is incomplete or uncertain."),
    }
}

fn validated_offload_profile(
    profile: &FitProfile,
    query: &FitQuery,
    start_with_offload: bool,
) -> ValidatedOffloadProfile {
    ValidatedOffloadProfile {
        hardware_key: profile.hardware_key.clone(),
        query: query.clone(),
        start_with_offload,
    }
}

fn fits(requirement: &MemoryRequirement, hardware: &HardwareSnapshot) -> Option<bool> {
    let gpu = hardware.gpu.as_ref()?;
    let system_available = hardware.system_available_bytes?;
    let system_fits = requirement.system_bytes <= system_available;
    let gpu_available = match gpu.kind {
        GpuMemoryKind::Unified => {
            let working_set_limit = gpu.working_set_limit_bytes?;
            system_available.min(working_set_limit)
        }
        GpuMemoryKind::DiscreteVram => gpu.available_bytes?,
    };
    Some(system_fits && requirement.gpu_bytes <= gpu_available)
}

fn unknown(limitation: &str) -> FitResult {
    FitResult {
        status: FitStatus::Unknown,
        peak_memory: None,
        evidence: Vec::new(),
        limitations: vec![limitation.to_owned()],
        validated_offload_profile: None,
    }
}
