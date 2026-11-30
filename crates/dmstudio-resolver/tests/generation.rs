use dmstudio_resolver::{
    generation_options, parse_model_family, parse_recipe, validate_generation_settings,
    AllowedCategory, GenerationOptions, GenerationSettings, NumericParameter, NumericRange, Recipe,
    ResolutionPreset, DIMENSION_MULTIPLE,
};

const BUNDLED_SD15: &str = include_str!("../../../recipes/stable-diffusion-1-5.yaml");
const SD15_FAMILY: &str = include_str!("../../../recipes/families/stable-diffusion-1-5.yaml");

fn bundled() -> Recipe {
    parse_recipe(BUNDLED_SD15).expect("bundled recipe is valid")
}

fn presets() -> Vec<ResolutionPreset> {
    parse_model_family(SD15_FAMILY)
        .expect("bundled family card is valid")
        .presets
}

fn options(recipe: &Recipe) -> GenerationOptions {
    generation_options(recipe, &presets()).unwrap()
}

type Change = fn(&mut GenerationSettings);

fn defaults() -> GenerationSettings {
    GenerationSettings {
        width: 512,
        height: 512,
        steps: 20,
        cfg_scale: 7.0,
        sampler: AllowedCategory::EulerA,
        scheduler: AllowedCategory::Normal,
        flow_shift: None,
        sigmas: None,
    }
}

#[test]
fn bundled_sd15_exposes_verified_runtime_defaults_and_bounded_options() {
    let recipe = bundled();
    assert_eq!(recipe.revision, 3);
    let options = options(&recipe);
    assert_eq!(options.defaults, defaults());
    assert_eq!(options.dimension_multiple, DIMENSION_MULTIPLE);
    assert_eq!(
        options.presets,
        [
            ResolutionPreset {
                label: "Square".to_owned(),
                width: 512,
                height: 512
            },
            ResolutionPreset {
                label: "Portrait".to_owned(),
                width: 512,
                height: 768
            },
            ResolutionPreset {
                label: "Landscape".to_owned(),
                width: 768,
                height: 512
            },
        ]
    );
    assert_eq!(
        options.samplers,
        [
            AllowedCategory::EulerA,
            AllowedCategory::Euler,
            AllowedCategory::Heun,
            AllowedCategory::Dpmpp2m
        ]
    );
    assert_eq!((options.steps.minimum, options.steps.maximum), (1.0, 100.0));
    assert_eq!(
        (options.cfg_scale.minimum, options.cfg_scale.maximum),
        (1.0, 20.0)
    );
}

#[test]
fn accepts_in_range_overrides_and_rejects_out_of_bounds_settings() {
    let recipe = bundled();
    let mut custom = defaults();
    custom.width = 768;
    custom.steps = 30;
    custom.cfg_scale = 5.5;
    custom.sampler = AllowedCategory::Dpmpp2m;
    custom.scheduler = AllowedCategory::Karras;
    let options = options(&recipe);
    validate_generation_settings(&options, &custom).unwrap();

    let cases: [(&str, Change); 9] = [
        ("unaligned width", |s| s.width = 500),
        ("too tall", |s| s.height = 1088),
        ("too small", |s| s.width = 192),
        ("zero steps", |s| s.steps = 0),
        ("too many steps", |s| s.steps = 101),
        ("low cfg", |s| s.cfg_scale = 0.5),
        ("nan cfg", |s| s.cfg_scale = f64::NAN),
        ("scheduler as sampler", |s| {
            s.sampler = AllowedCategory::Karras
        }),
        ("sampler as scheduler", |s| {
            s.scheduler = AllowedCategory::Euler
        }),
    ];
    for (name, change) in cases {
        let mut settings = defaults();
        change(&mut settings);
        assert!(
            validate_generation_settings(&options, &settings).is_err(),
            "{name} must be rejected"
        );
    }
}

#[test]
fn recipes_without_verified_complete_defaults_offer_no_generation_options() {
    let experimental = BUNDLED_SD15.replace("status: stable", "status: experimental");
    let unknown = experimental
        .replace("status: verified", "status: unknown")
        .replace(
            "  defaults:\n    sampler: euler_a\n    scheduler: normal\n    steps: 20\n    cfg_scale: 7\n    width: 512\n    height: 512\n    flow_shift: null",
            "  defaults: null",
        );
    let error = generation_options(&parse_recipe(&unknown).unwrap(), &presets()).unwrap_err();
    assert!(error
        .to_string()
        .contains("no verified generation defaults"));

    let missing_sampler = experimental.replace("    sampler: euler_a\n", "    sampler: null\n");
    assert!(generation_options(&parse_recipe(&missing_sampler).unwrap(), &presets()).is_err());
}

#[test]
fn adds_the_default_size_when_no_preset_matches_it_and_drops_out_of_range_presets() {
    let custom = BUNDLED_SD15.replace(
        "    width: 512\n    height: 512\n    flow_shift",
        "    width: 640\n    height: 640\n    flow_shift",
    );
    let options = options(&parse_recipe(&custom).unwrap());
    assert_eq!(options.presets[0].label, "Default");
    assert_eq!(
        (options.presets[0].width, options.presets[0].height),
        (640, 640)
    );
    assert_eq!(options.presets.len(), 4);
}

#[test]
fn presets_outside_the_declared_bounds_are_not_offered() {
    let mut extra = presets();
    extra.push(ResolutionPreset {
        label: "Too large".to_owned(),
        width: 2048,
        height: 2048,
    });
    let options = generation_options(&bundled(), &extra).unwrap();
    assert_eq!(options.presets, presets());
}

#[test]
fn flow_shift_and_custom_sigmas_are_carried_and_validated() {
    let mut recipe = bundled();
    recipe.parameters.numeric.insert(
        NumericParameter::FlowShift,
        NumericRange {
            minimum: Some(1.0),
            maximum: Some(10.0),
        },
    );
    let defaults = recipe.generation.defaults.as_mut().unwrap();
    defaults.flow_shift = Some(5.0);
    defaults.sigmas = Some(
        (0..=20)
            .map(|index| 1.0 - f64::from(index) / 20.0)
            .collect(),
    );
    let options = options(&recipe);
    assert_eq!(options.defaults.flow_shift, Some(5.0));
    assert_eq!(options.defaults.sigmas.as_ref().unwrap().len(), 21);
    assert_eq!(
        (
            options.flow_shift.unwrap().minimum,
            options.flow_shift.unwrap().maximum
        ),
        (1.0, 10.0)
    );
    validate_generation_settings(&options, &options.defaults).unwrap();

    let mut missing_required_flow_shift = options.defaults.clone();
    missing_required_flow_shift.flow_shift = None;
    assert!(validate_generation_settings(&options, &missing_required_flow_shift).is_err());

    let mut invalid_schedule = options.defaults.clone();
    invalid_schedule.sigmas = Some(vec![1.0, 0.5, 0.0]);
    assert!(validate_generation_settings(&options, &invalid_schedule).is_err());

    let mut different_schedule = options.defaults.clone();
    different_schedule.sigmas.as_mut().unwrap()[1] = 0.96;
    assert!(validate_generation_settings(&options, &different_schedule).is_err());

    let mut gallery_round_trip = options.defaults.clone();
    gallery_round_trip.sigmas = Some(
        gallery_round_trip
            .sigmas
            .unwrap()
            .into_iter()
            .map(|sigma| f64::from(sigma as f32))
            .collect(),
    );
    validate_generation_settings(&options, &gallery_round_trip).unwrap();
}

#[test]
fn recipe_rejects_malformed_sigma_defaults() {
    let invalid = BUNDLED_SD15.replace(
        "    flow_shift: null",
        "    flow_shift: null\n    sigmas: [1.0, 0.5, 0.0]",
    );
    assert!(parse_recipe(&invalid).is_err());
}
