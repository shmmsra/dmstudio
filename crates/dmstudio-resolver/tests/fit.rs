use dmstudio_resolver::fit::{
    estimate_fit, FitProfile, FitQuery, FitStatus, GpuMemory, GpuMemoryKind, HardwareSnapshot,
    MemoryRequirement,
};

fn query() -> FitQuery {
    FitQuery {
        recipe_id: "sd15".to_owned(),
        quantization: Some("f16".to_owned()),
        width: 512,
        height: 512,
        workload: None,
    }
}

fn hardware(
    kind: GpuMemoryKind,
    key: &str,
    available_gpu_bytes: Option<u64>,
    working_set_limit_bytes: Option<u64>,
    available_system_bytes: Option<u64>,
) -> HardwareSnapshot {
    HardwareSnapshot {
        hardware_key: Some(key.to_owned()),
        system_total_bytes: Some(64_000),
        system_used_bytes: Some(40_000),
        system_available_bytes: available_system_bytes,
        gpu: Some(GpuMemory {
            vendor: Some("test-vendor".to_owned()),
            model: Some("test-gpu".to_owned()),
            kind,
            total_bytes: Some(32_000),
            available_bytes: available_gpu_bytes,
            working_set_limit_bytes,
        }),
    }
}

fn profile() -> FitProfile {
    FitProfile {
        hardware_key: "test-device".to_owned(),
        recipe_id: "sd15".to_owned(),
        quantization: Some("f16".to_owned()),
        width: 512,
        height: 512,
        standard: MemoryRequirement {
            gpu_bytes: 8_000,
            system_bytes: 12_000,
            shared_budget_bytes: None,
        },
        offload: Some(MemoryRequirement {
            gpu_bytes: 4_000,
            system_bytes: 20_000,
            shared_budget_bytes: None,
        }),
        evidence: vec!["native run series".to_owned()],
        workload: None,
        system_total_bytes: None,
    }
}

#[test]
fn loads_versioned_profiles_and_matches_only_the_exact_workload_and_capacity() {
    let json = include_str!("../profiles/measured-v1.json");
    let profiles = dmstudio_resolver::parse_measured_profiles(json).unwrap();
    let profile = &profiles[0];
    let mut query = FitQuery {
        recipe_id: profile.recipe_id.clone(),
        quantization: profile.quantization.clone(),
        width: profile.width,
        height: profile.height,
        workload: profile.workload.clone(),
    };
    let mut host = hardware(
        GpuMemoryKind::Unified,
        &profile.hardware_key,
        None,
        Some(40 * 1024u64.pow(3)),
        Some(24 * 1024u64.pow(3)),
    );
    host.system_total_bytes = profile.system_total_bytes;
    let result = estimate_fit(&query, &host, &profiles);
    assert_eq!(result.status, FitStatus::Fits);
    assert_eq!(
        result.peak_memory.unwrap().shared_budget_bytes,
        Some(8 * 1024u64.pow(3))
    );
    assert!(result.validated_offload_profile().is_none());
    for field in ["model", "bridge", "policy", "backend", "steps", "prompt"] {
        let mut changed = query.clone();
        let identity = changed.workload.as_mut().unwrap();
        match field {
            "model" => identity.model_sha256 = "0".repeat(64),
            "bridge" => identity.bridge_sha256 = "0".repeat(64),
            "policy" => identity.execution_policy.push_str("-different"),
            "backend" => identity.backend = "cuda".to_owned(),
            "steps" => identity.steps += 1,
            "prompt" => identity.prompt.push_str(" changed"),
            _ => unreachable!(),
        }
        assert_eq!(
            estimate_fit(&changed, &host, &profiles).status,
            FitStatus::Unknown,
            "{field}"
        );
    }
    query.workload = None;
    assert_eq!(
        estimate_fit(&query, &host, &profiles).status,
        FitStatus::Unknown
    );
    host.system_total_bytes = Some(16 * 1024u64.pow(3));
    query.workload = profile.workload.clone();
    assert_eq!(
        estimate_fit(&query, &host, &profiles).status,
        FitStatus::Unknown
    );
}

#[test]
fn validates_profile_schema_identity_budgets_and_duplicate_entries() {
    let json = include_str!("../profiles/measured-v1.json");
    let original: serde_json::Value = serde_json::from_str(json).unwrap();
    for path in [
        "schema",
        "identity",
        "budget",
        "digest",
        "evidence",
        "duplicate",
        "unknown-field",
        "mixed-budget",
        "zero-steps",
        "missing-capacity",
        "blank-evidence",
    ] {
        let mut value = original.clone();
        match path {
            "schema" => value["schemaVersion"] = 2.into(),
            "identity" => value["profiles"][0]["workload"] = serde_json::Value::Null,
            "budget" => value["profiles"][0]["standard"]["sharedBudgetBytes"] = 0.into(),
            "digest" => value["profiles"][0]["workload"]["modelSha256"] = "invalid".into(),
            "evidence" => value["profiles"][0]["evidence"] = serde_json::json!([]),
            "unknown-field" => value["profiles"][0]["unknown"] = true.into(),
            "mixed-budget" => value["profiles"][0]["standard"]["gpuBytes"] = 1.into(),
            "zero-steps" => value["profiles"][0]["workload"]["steps"] = 0.into(),
            "missing-capacity" => {
                value["profiles"][0]["systemTotalBytes"] = serde_json::Value::Null
            }
            "blank-evidence" => value["profiles"][0]["evidence"] = serde_json::json!([" "]),
            "duplicate" => {
                let duplicate = value["profiles"][0].clone();
                value["profiles"].as_array_mut().unwrap().push(duplicate);
            }
            _ => unreachable!(),
        }
        assert!(
            dmstudio_resolver::parse_measured_profiles(&value.to_string()).is_err(),
            "{path}"
        );
    }
}

#[test]
fn shared_budget_checks_one_pool_and_abstains_without_a_validated_offload() {
    let profiles =
        dmstudio_resolver::parse_measured_profiles(include_str!("../profiles/measured-v1.json"))
            .unwrap();
    let profile = &profiles[0];
    let query = FitQuery {
        recipe_id: profile.recipe_id.clone(),
        quantization: profile.quantization.clone(),
        width: profile.width,
        height: profile.height,
        workload: profile.workload.clone(),
    };
    let budget = profile.standard.shared_budget_bytes.unwrap();
    let mut host = hardware(
        GpuMemoryKind::Unified,
        &profile.hardware_key,
        None,
        Some(budget),
        Some(budget),
    );
    host.system_total_bytes = profile.system_total_bytes;
    assert_eq!(
        estimate_fit(&query, &host, &profiles).status,
        FitStatus::Fits
    );
    host.system_available_bytes = Some(budget - 1);
    assert_eq!(
        estimate_fit(&query, &host, &profiles).status,
        FitStatus::Unknown
    );
    host.system_available_bytes = Some(budget);
    host.gpu.as_mut().unwrap().working_set_limit_bytes = Some(budget - 1);
    assert_eq!(
        estimate_fit(&query, &host, &profiles).status,
        FitStatus::Unknown
    );
    host.gpu.as_mut().unwrap().working_set_limit_bytes = None;
    assert_eq!(
        estimate_fit(&query, &host, &profiles).status,
        FitStatus::Unknown
    );
}

#[test]
fn fits_only_when_the_exact_measured_profile_fits_available_memory() {
    let result = estimate_fit(
        &query(),
        &hardware(
            GpuMemoryKind::DiscreteVram,
            "test-device",
            Some(10_000),
            None,
            Some(16_000),
        ),
        &[profile()],
    );

    assert_eq!(result.status, FitStatus::Fits);
    assert_eq!(result.peak_memory, Some(profile().standard));
    assert_eq!(result.evidence, ["native run series"]);
}

#[test]
fn provides_a_retry_token_only_when_the_measured_offload_profile_fits() {
    let result = estimate_fit(
        &query(),
        &hardware(
            GpuMemoryKind::DiscreteVram,
            "test-device",
            Some(10_000),
            None,
            Some(24_000),
        ),
        &[profile()],
    );

    assert_eq!(result.status, FitStatus::Fits);
    let offload = result
        .validated_offload_profile()
        .expect("measured offload profile fits");
    assert!(!offload.start_with_offload());
}

#[test]
fn uses_only_a_measured_offload_profile_when_standard_memory_does_not_fit() {
    let result = estimate_fit(
        &query(),
        &hardware(
            GpuMemoryKind::DiscreteVram,
            "test-device",
            Some(5_000),
            None,
            Some(24_000),
        ),
        &[profile()],
    );

    assert_eq!(result.status, FitStatus::FitsWithOffload);
    assert_eq!(result.peak_memory, profile().offload);
    assert!(result.validated_offload_profile().is_some());
}

#[test]
fn reports_wont_fit_when_no_measured_profile_fits_current_capacity() {
    let result = estimate_fit(
        &query(),
        &hardware(
            GpuMemoryKind::DiscreteVram,
            "test-device",
            Some(3_000),
            None,
            Some(10_000),
        ),
        &[profile()],
    );

    assert_eq!(result.status, FitStatus::WontFit);
    assert_eq!(result.peak_memory, Some(profile().standard));
    assert!(!result.limitations.is_empty());
}

#[test]
fn treats_unified_memory_as_one_pool_and_enforces_the_gpu_working_set_limit() {
    let result = estimate_fit(
        &query(),
        &hardware(
            GpuMemoryKind::Unified,
            "test-device",
            None,
            Some(7_000),
            Some(24_000),
        ),
        &[profile()],
    );

    assert_eq!(result.status, FitStatus::FitsWithOffload);
}

#[test]
fn returns_unknown_for_unmeasured_hardware_recipe_quantization_or_resolution() {
    let mut other_resolution = query();
    other_resolution.width = 768;
    let mut other_quantization = query();
    other_quantization.quantization = Some("q4_k_m".to_owned());
    let other_recipe = FitQuery {
        recipe_id: "sdxl".to_owned(),
        ..query()
    };
    let exact_device = || {
        hardware(
            GpuMemoryKind::DiscreteVram,
            "test-device",
            Some(32_000),
            None,
            Some(64_000),
        )
    };
    let other_hardware = hardware(
        GpuMemoryKind::DiscreteVram,
        "different-device",
        Some(32_000),
        None,
        Some(64_000),
    );

    for (request, device) in [
        (other_recipe, exact_device()),
        (other_resolution, exact_device()),
        (other_quantization, exact_device()),
        (query(), other_hardware.clone()),
    ] {
        let result = estimate_fit(&request, &device, &[profile()]);
        assert_eq!(result.status, FitStatus::Unknown);
        assert!(result.peak_memory.is_none());
        assert!(result.validated_offload_profile().is_none());
    }

    let mut other_hardware = other_hardware;
    other_hardware.hardware_key = None;
    let result = estimate_fit(&query(), &other_hardware, &[profile()]);
    assert_eq!(result.status, FitStatus::Unknown);
}

#[test]
fn returns_unknown_when_current_memory_data_is_unavailable() {
    let result = estimate_fit(
        &query(),
        &hardware(
            GpuMemoryKind::DiscreteVram,
            "test-device",
            None,
            None,
            Some(64_000),
        ),
        &[profile()],
    );

    assert_eq!(result.status, FitStatus::Unknown);
}

#[test]
fn remains_unknown_when_standard_fit_fails_without_a_measured_offload_profile() {
    let mut profile = profile();
    profile.offload = None;
    let result = estimate_fit(
        &query(),
        &hardware(
            GpuMemoryKind::DiscreteVram,
            "test-device",
            Some(3_000),
            None,
            Some(10_000),
        ),
        &[profile],
    );

    assert_eq!(result.status, FitStatus::Unknown);
    assert!(result.validated_offload_profile().is_none());
}

#[test]
fn deserialized_fit_results_cannot_forge_an_offload_token() {
    let result: dmstudio_resolver::fit::FitResult = serde_json::from_str(
        r#"{"status":"fits_with_offload","peakMemory":null,"evidence":["untrusted"],"limitations":[]}"#,
    )
    .unwrap();

    assert!(result.validated_offload_profile().is_none());
}
