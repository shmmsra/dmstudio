use dmstudio_resolver::estimate::{
    estimate_memory, required_bytes, EstimateQuery, EstimateStatus, RUNTIME_OVERHEAD_BYTES,
};
use dmstudio_resolver::fit::{GpuMemory, GpuMemoryKind, HardwareSnapshot};

const GIB: u64 = 1024 * 1024 * 1024;

fn query(architecture: Option<&str>, weight_bytes: u64) -> EstimateQuery {
    EstimateQuery {
        architecture: architecture.map(str::to_owned),
        weight_bytes: Some(weight_bytes),
        width: None,
        height: None,
    }
}

fn unified(system_available: Option<u64>, working_set_limit: Option<u64>) -> HardwareSnapshot {
    HardwareSnapshot {
        hardware_key: Some("macos:apple:test".to_owned()),
        system_total_bytes: Some(48 * GIB),
        system_used_bytes: None,
        system_available_bytes: system_available,
        gpu: Some(GpuMemory {
            vendor: Some("Apple".to_owned()),
            model: Some("Test GPU".to_owned()),
            kind: GpuMemoryKind::Unified,
            total_bytes: None,
            available_bytes: None,
            working_set_limit_bytes: working_set_limit,
        }),
    }
}

fn discrete(vram_available: Option<u64>, system_available: Option<u64>) -> HardwareSnapshot {
    HardwareSnapshot {
        hardware_key: Some("windows:nvidia:test".to_owned()),
        system_total_bytes: Some(64 * GIB),
        system_used_bytes: None,
        system_available_bytes: system_available,
        gpu: Some(GpuMemory {
            vendor: Some("NVIDIA".to_owned()),
            model: Some("Test GPU".to_owned()),
            kind: GpuMemoryKind::DiscreteVram,
            total_bytes: Some(4 * GIB),
            available_bytes: vram_available,
            working_set_limit_bytes: None,
        }),
    }
}

#[test]
fn sd15_reference_requirement_is_slightly_above_the_measured_peak() {
    // 4,265,146,304-byte pinned checkpoint at 512x512; the measured worker peak
    // was 5,182,771,736 bytes. The estimate should be close but conservative.
    let required = required_bytes(Some("stable-diffusion-1.5"), 4_265_146_304, 512, 512).unwrap();
    assert!(required > 5_182_771_736);
    assert!(required < 6 * GIB);
}

#[test]
fn requirement_adds_weights_resolution_scaled_activation_and_runtime_overhead() {
    let small = required_bytes(Some("stable-diffusion-xl"), 0, 512, 512).unwrap();
    let large = required_bytes(Some("stable-diffusion-xl"), 0, 1024, 1024).unwrap();
    assert_eq!(
        large - RUNTIME_OVERHEAD_BYTES,
        4 * (small - RUNTIME_OVERHEAD_BYTES)
    );
    assert_eq!(
        required_bytes(Some("stable-diffusion-xl"), 7 * GIB, 1024, 1024).unwrap() - large,
        7 * GIB
    );
}

#[test]
fn unknown_architecture_uses_the_most_conservative_activation() {
    let flux = required_bytes(Some("flux.1"), GIB, 1024, 1024).unwrap();
    let sd15 = required_bytes(Some("stable-diffusion-1.5"), GIB, 1024, 1024).unwrap();
    assert!(required_bytes(None, GIB, 1024, 1024).unwrap() >= flux);
    assert!(required_bytes(Some("future-model"), GIB, 1024, 1024).unwrap() >= flux);
    assert!(flux > sd15);
}

#[test]
fn new_image_families_do_not_claim_fit_using_unmeasured_heuristics() {
    for architecture in ["moss-image", "krea-2", "qwen-image", "qwen-image-2-1"] {
        let estimate = estimate_memory(
            &query(Some(architecture), GIB),
            &unified(Some(40 * GIB), Some(40 * GIB)),
        );
        assert_eq!(estimate.status, EstimateStatus::Unknown, "{architecture}");
        assert_eq!(estimate.required_bytes, None);
        assert!(estimate
            .notes
            .iter()
            .any(|note| note.contains("not calibrated")));
    }
}

#[test]
fn uses_architecture_default_image_size_when_none_is_given() {
    let estimate = estimate_memory(
        &query(Some("stable-diffusion-1.5"), GIB),
        &unified(Some(32 * GIB), Some(36 * GIB)),
    );
    assert_eq!((estimate.width, estimate.height), (512, 512));
    let estimate = estimate_memory(
        &query(Some("stable-diffusion-xl"), GIB),
        &unified(Some(32 * GIB), Some(36 * GIB)),
    );
    assert_eq!((estimate.width, estimate.height), (1024, 1024));
    let estimate = estimate_memory(&query(None, GIB), &unified(Some(32 * GIB), Some(36 * GIB)));
    assert_eq!((estimate.width, estimate.height), (1024, 1024));
    assert!(estimate
        .notes
        .iter()
        .any(|note| note.contains("model type is unknown")));
}

#[test]
fn unified_memory_labels_follow_the_eighty_and_hundred_percent_thresholds() {
    let required = required_bytes(Some("stable-diffusion-1.5"), 4 * GIB, 512, 512).unwrap();
    let at = |capacity: u64| {
        estimate_memory(
            &query(Some("stable-diffusion-1.5"), 4 * GIB),
            &unified(Some(capacity), Some(64 * GIB)),
        )
        .status
    };
    assert_eq!(at(required * 5 / 4), EstimateStatus::LikelyFits);
    assert_eq!(at(required * 5 / 4 - 1), EstimateStatus::Tight);
    assert_eq!(at(required), EstimateStatus::Tight);
    assert_eq!(at(required - 1), EstimateStatus::LikelyTooLarge);
}

#[test]
fn unified_capacity_is_limited_by_the_metal_working_set() {
    let estimate = estimate_memory(
        &query(Some("stable-diffusion-xl"), 7 * GIB),
        &unified(Some(40 * GIB), Some(8 * GIB)),
    );
    assert_eq!(estimate.status, EstimateStatus::LikelyTooLarge);
    assert_eq!(estimate.available_bytes, Some(8 * GIB));
    assert_eq!(estimate.system_spill_bytes, None);
}

#[test]
fn discrete_gpu_fits_in_vram_or_spills_into_system_memory_as_tight() {
    let sd15 = query(Some("stable-diffusion-1.5"), 2 * GIB);
    let fits = estimate_memory(&sd15, &discrete(Some(8 * GIB), Some(32 * GIB)));
    assert_eq!(fits.status, EstimateStatus::LikelyFits);
    assert!(!fits.uses_system_memory);

    let spill = estimate_memory(&sd15, &discrete(Some(2 * GIB), Some(32 * GIB)));
    assert_eq!(spill.status, EstimateStatus::Tight);
    assert!(spill.uses_system_memory);
    assert_eq!(spill.available_bytes, Some(2 * GIB));
    assert_eq!(spill.system_spill_bytes, Some(32 * GIB));
    assert!(spill
        .notes
        .iter()
        .any(|note| note.contains("system memory")));

    let too_large = estimate_memory(
        &query(Some("flux.1"), 30 * GIB),
        &discrete(Some(3 * GIB), Some(8 * GIB)),
    );
    assert_eq!(too_large.status, EstimateStatus::LikelyTooLarge);
}

#[test]
fn abstains_when_memory_or_file_sizes_are_unknown() {
    let missing_size = EstimateQuery {
        weight_bytes: None,
        ..query(Some("stable-diffusion-1.5"), 0)
    };
    let estimate = estimate_memory(&missing_size, &unified(Some(32 * GIB), Some(36 * GIB)));
    assert_eq!(estimate.status, EstimateStatus::Unknown);
    assert!(estimate.required_bytes.is_none());

    for hardware in [
        unified(None, Some(36 * GIB)),
        unified(Some(32 * GIB), None),
        discrete(None, Some(32 * GIB)),
        discrete(Some(4 * GIB), None),
        HardwareSnapshot {
            gpu: None,
            ..unified(Some(32 * GIB), Some(36 * GIB))
        },
    ] {
        let estimate = estimate_memory(&query(Some("stable-diffusion-1.5"), GIB), &hardware);
        assert_eq!(estimate.status, EstimateStatus::Unknown);
        assert!(estimate.required_bytes.is_some());
    }
}

#[test]
fn rejects_invalid_image_sizes_and_does_not_overflow() {
    for (width, height) in [(0, 512), (512, 0), (16_385, 512)] {
        let estimate = estimate_memory(
            &EstimateQuery {
                width: Some(width),
                height: Some(height),
                ..query(Some("stable-diffusion-1.5"), GIB)
            },
            &unified(Some(32 * GIB), Some(36 * GIB)),
        );
        assert_eq!(estimate.status, EstimateStatus::Unknown);
        assert!(estimate.required_bytes.is_none());
    }
    let estimate = estimate_memory(
        &query(Some("flux.1"), u64::MAX),
        &discrete(Some(u64::MAX), Some(u64::MAX)),
    );
    assert_eq!(estimate.required_bytes, Some(u64::MAX));
    assert_eq!(estimate.status, EstimateStatus::Tight);
}

#[test]
fn every_estimate_is_labeled_as_advisory() {
    let estimate = estimate_memory(
        &query(Some("stable-diffusion-1.5"), GIB),
        &unified(Some(32 * GIB), Some(36 * GIB)),
    );
    assert!(estimate
        .notes
        .iter()
        .any(|note| note.starts_with("Estimate")));
}
