use dmstudio_resolver::{
    check_stable_parity, parse_parity_manifest, parse_recipe, ssim, ParityManifest, Recipe,
    RecipeStatus, RgbImage,
};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

const BUNDLED_SD15: &str = include_str!("../../../recipes/stable-diffusion-1-5.yaml");
const CHECKPOINT: &str = "6ce0161689b3853acaa03779ec93eafe75a02f4ced659bee03f50797806fa2fa";
const RUNTIME: &str = "e41fbcf455e0fbb45e08bd535b00d6cba865e921";
const DIGEST: &str = "0000000000000000000000000000000000000000000000000000000000000000";

fn image(width: u32, height: u32, pixel: impl Fn(u32, u32) -> [u8; 3]) -> RgbImage {
    let mut pixels = Vec::with_capacity((width * height * 3) as usize);
    for y in 0..height {
        for x in 0..width {
            pixels.extend_from_slice(&pixel(x, y));
        }
    }
    RgbImage {
        width,
        height,
        pixels,
    }
}

fn pattern(x: u32, y: u32) -> [u8; 3] {
    let value = ((x * 37 + y * 11) ^ (x * y)) as u8;
    [value, value.wrapping_add(40), value.wrapping_mul(3)]
}

fn pseudo_random(seed: u32) -> impl Fn(u32, u32) -> [u8; 3] {
    move |x, y| {
        let mut state = seed ^ x.wrapping_mul(0x9E37_79B9) ^ y.wrapping_mul(0x85EB_CA6B);
        state ^= state >> 13;
        state = state.wrapping_mul(0xC2B2_AE35);
        state ^= state >> 16;
        [state as u8, (state >> 8) as u8, (state >> 16) as u8]
    }
}

#[test]
fn identical_images_have_perfect_similarity() {
    let a = image(64, 48, pattern);
    let score = ssim(&a, &a.clone()).unwrap();
    assert!((score - 1.0).abs() < 1e-12, "{score}");
}

#[test]
fn similarity_of_flat_images_matches_the_closed_form_luminance_term() {
    let dark = image(32, 32, |_, _| [100, 100, 100]);
    let light = image(32, 32, |_, _| [110, 110, 110]);
    let c1 = (0.01_f64 * 255.0).powi(2);
    let expected = (2.0 * 100.0 * 110.0 + c1) / (100.0_f64.powi(2) + 110.0_f64.powi(2) + c1);
    let score = ssim(&dark, &light).unwrap();
    assert!((score - expected).abs() < 1e-9, "{score} != {expected}");
}

#[test]
fn similarity_is_symmetric_and_falls_with_increasing_distortion() {
    let original = image(64, 64, pattern);
    let slight = image(64, 64, |x, y| {
        let [r, g, b] = pattern(x, y);
        let jitter = if (x + y) % 7 == 0 { 6 } else { 0 };
        [
            r.saturating_add(jitter),
            g.saturating_add(jitter),
            b.saturating_add(jitter),
        ]
    });
    let unrelated = image(64, 64, pseudo_random(17));
    let slight_score = ssim(&original, &slight).unwrap();
    let unrelated_score = ssim(&original, &unrelated).unwrap();
    assert_eq!(slight_score, ssim(&slight, &original).unwrap());
    assert!(slight_score < 1.0 && slight_score > 0.9, "{slight_score}");
    assert!(unrelated_score < 0.2, "{unrelated_score}");
}

#[test]
fn inverted_structure_scores_below_zero() {
    let original = image(64, 64, |x, _| if x % 8 < 4 { [20; 3] } else { [230; 3] });
    let inverted = image(64, 64, |x, _| if x % 8 < 4 { [230; 3] } else { [20; 3] });
    assert!(ssim(&original, &inverted).unwrap() < 0.0);
}

#[test]
fn rejects_mismatched_truncated_or_tiny_images() {
    let a = image(64, 64, pattern);
    assert!(ssim(&a, &image(64, 63, pattern)).is_err());
    let mut truncated = a.clone();
    truncated.pixels.pop();
    assert!(ssim(&a, &truncated).is_err());
    let tiny = image(10, 64, pattern);
    assert!(ssim(&tiny, &tiny.clone()).is_err());
}

fn manifest_json(acceptance: &str) -> String {
    format!(
        r#"{{
  "schema_version": 1,
  "recipe_id": "stable-diffusion-1-5",
  "checkpoint_sha256": "{CHECKPOINT}",
  "cases": [
    {{"id": "defaults", "prompt": "a kite", "negative_prompt": null, "seed": 42,
      "width": 512, "height": 512, "steps": 20, "cfg_scale": 7,
      "sampler": "euler_a", "scheduler": "normal",
      "image": "defaults.png", "image_sha256": "{DIGEST}"}},
    {{"id": "karras", "prompt": "a cabin", "negative_prompt": "blurry", "seed": 9,
      "width": 512, "height": 768, "steps": 25, "cfg_scale": 6,
      "sampler": "dpmpp2m", "scheduler": "karras",
      "image": "karras.png", "image_sha256": "{DIGEST}"}}
  ],
  "reference": {{"tool": "ComfyUI", "version": "0.42.5", "commit": null, "torch": "2.12.1",
    "device": "mps", "precision": "fp32", "noise": "cpu", "platform": "Darwin",
    "generated_on": "2026-10-31"}}{acceptance}
}}"#
    )
}

fn acceptance(revision: u64, runtime: &str, threshold: f64, scores: &str) -> String {
    format!(
        r#",
  "acceptance": {{"metric": "ssim", "threshold": {threshold}, "recipe_revision": {revision},
    "runtime_version": "{runtime}", "backend": "metal", "bridge_sha256": "{DIGEST}",
    "evaluated_on": "2026-10-31", "scores": {scores}}}"#
    )
}

fn passing() -> String {
    manifest_json(&acceptance(
        3,
        RUNTIME,
        0.8,
        r#"{"defaults": 0.93, "karras": 0.88}"#,
    ))
}

#[test]
fn parses_a_complete_manifest() {
    let manifest = parse_parity_manifest(&passing()).unwrap();
    assert_eq!(manifest.cases.len(), 2);
    assert_eq!(manifest.cases[1].negative_prompt.as_deref(), Some("blurry"));
    let acceptance = manifest.acceptance.unwrap();
    assert_eq!(acceptance.threshold, 0.8);
    assert_eq!(acceptance.scores["karras"], 0.88);
}

#[test]
fn a_manifest_without_references_or_acceptance_is_valid_case_input() {
    let json = passing();
    let mut value: serde_json::Value = serde_json::from_str(&json).unwrap();
    let object = value.as_object_mut().unwrap();
    object.remove("acceptance");
    object.remove("reference");
    for case in object["cases"].as_array_mut().unwrap() {
        let case = case.as_object_mut().unwrap();
        case.remove("image");
        case.remove("image_sha256");
    }
    parse_parity_manifest(&value.to_string()).unwrap();
}

#[test]
fn rejects_invalid_manifests() {
    let invalid = [
        passing().replace("\"schema_version\": 1", "\"schema_version\": 2"),
        passing().replace("\"seed\": 9", "\"seed\": 9, \"extra\": true"),
        passing().replace("\"id\": \"karras\"", "\"id\": \"defaults\""),
        passing().replace("\"id\": \"karras\"", "\"id\": \"Not A Slug\""),
        passing().replace("\"prompt\": \"a cabin\"", "\"prompt\": \" \""),
        passing().replace("\"sampler\": \"dpmpp2m\"", "\"sampler\": \"karras\""),
        passing().replace("\"scheduler\": \"karras\"", "\"scheduler\": \"euler\""),
        passing().replace(
            "\"width\": 512, \"height\": 768",
            "\"width\": 500, \"height\": 768",
        ),
        passing().replace("\"steps\": 25", "\"steps\": 0"),
        passing().replace("\"karras.png\"", "\"../karras.png\""),
        passing().replace(
            &format!("\"image_sha256\": \"{DIGEST}\"}}\n  ]"),
            "\"image_sha256\": \"abc\"}\n  ]",
        ),
        passing().replace(
            &format!("\"checkpoint_sha256\": \"{CHECKPOINT}\""),
            "\"checkpoint_sha256\": \"x\"",
        ),
        passing().replace("\"threshold\": 0.8", "\"threshold\": 0"),
        passing().replace("\"threshold\": 0.8", "\"threshold\": 1.5"),
        passing().replace("\"metric\": \"ssim\"", "\"metric\": \"lpips\""),
        passing().replace(r#""karras": 0.88"#, r#""other": 0.88"#),
        passing().replace(r#", "karras": 0.88"#, ""),
        passing().replace(r#""karras": 0.88"#, r#""karras": 1.2"#),
    ];
    for json in invalid {
        assert!(parse_parity_manifest(&json).is_err(), "accepted: {json}");
    }

    let mut value: serde_json::Value = serde_json::from_str(&manifest_json("")).unwrap();
    value["cases"] = serde_json::json!([]);
    assert!(
        parse_parity_manifest(&value.to_string()).is_err(),
        "a manifest needs at least one case"
    );

    let mut value: serde_json::Value = serde_json::from_str(&passing()).unwrap();
    value["cases"][0].as_object_mut().unwrap().remove("image");
    assert!(
        parse_parity_manifest(&value.to_string()).is_err(),
        "references must name every case image"
    );
    let mut value: serde_json::Value = serde_json::from_str(&passing()).unwrap();
    value.as_object_mut().unwrap().remove("reference");
    assert!(
        parse_parity_manifest(&value.to_string()).is_err(),
        "acceptance requires reference provenance"
    );
}

fn stable_sd15() -> Recipe {
    let recipe = parse_recipe(BUNDLED_SD15).expect("bundled recipe is valid");
    assert_eq!(recipe.status, RecipeStatus::Stable);
    assert_eq!(recipe.revision, 3);
    recipe
}

fn manifest(json: &str) -> ParityManifest {
    parse_parity_manifest(json).unwrap()
}

#[test]
fn a_stable_recipe_passes_with_a_matching_passing_record() {
    check_stable_parity(&stable_sd15(), &manifest(&passing())).unwrap();
}

#[test]
fn a_stable_recipe_is_refused_without_a_matching_passing_record() {
    let recipe = stable_sd15();
    let failing = [
        manifest_json(""),
        manifest_json(&acceptance(
            2,
            RUNTIME,
            0.8,
            r#"{"defaults": 0.93, "karras": 0.88}"#,
        )),
        manifest_json(&acceptance(
            3,
            &"a".repeat(40),
            0.8,
            r#"{"defaults": 0.93, "karras": 0.88}"#,
        )),
        manifest_json(&acceptance(
            3,
            RUNTIME,
            0.9,
            r#"{"defaults": 0.93, "karras": 0.88}"#,
        )),
        passing().replace(
            "\"recipe_id\": \"stable-diffusion-1-5\"",
            "\"recipe_id\": \"other\"",
        ),
        passing().replace(CHECKPOINT, &"b".repeat(64)),
        passing().replace("\"steps\": 20", "\"steps\": 30"),
    ];
    for json in failing {
        assert!(
            check_stable_parity(&recipe, &manifest(&json)).is_err(),
            "accepted: {json}"
        );
    }
}

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn hex_sha256(path: &Path) -> String {
    let bytes = std::fs::read(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[test]
fn committed_parity_manifests_are_valid_and_their_reference_images_match() {
    let parity = repository().join("recipes/parity");
    let mut checked = 0;
    for entry in std::fs::read_dir(&parity).unwrap() {
        let directory = entry.unwrap().path();
        let manifest = parse_parity_manifest(
            &std::fs::read_to_string(directory.join("manifest.json")).unwrap(),
        )
        .unwrap_or_else(|error| panic!("{}: {error}", directory.display()));
        assert_eq!(
            directory.file_name().unwrap().to_str(),
            Some(manifest.recipe_id.as_str())
        );
        if manifest.reference.is_some() {
            for case in &manifest.cases {
                let image = directory.join(case.image.as_ref().unwrap());
                assert_eq!(
                    Some(hex_sha256(&image)),
                    case.image_sha256,
                    "{} reference image changed",
                    image.display()
                );
            }
        }
        checked += 1;
    }
    assert!(checked > 0);
}

#[test]
fn every_bundled_stable_recipe_has_a_passing_parity_record() {
    for entry in std::fs::read_dir(repository().join("recipes")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|extension| extension.to_str()) != Some("yaml") {
            continue;
        }
        let recipe = parse_recipe(&std::fs::read_to_string(&path).unwrap()).unwrap();
        if recipe.status != RecipeStatus::Stable {
            continue;
        }
        let manifest_path = repository()
            .join("recipes/parity")
            .join(&recipe.id)
            .join("manifest.json");
        let manifest = std::fs::read_to_string(&manifest_path).unwrap_or_else(|error| {
            panic!(
                "{} is stable without {}: {error}",
                recipe.id,
                manifest_path.display()
            )
        });
        check_stable_parity(&recipe, &parse_parity_manifest(&manifest).unwrap())
            .unwrap_or_else(|error| panic!("{} cannot be stable: {error}", recipe.id));
    }
}
