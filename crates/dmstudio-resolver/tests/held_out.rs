use dmstudio_resolver::{
    detect_gguf_header, detect_safetensors_header, parse_recipe, DetectionOutcome, Recipe,
};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

#[derive(Deserialize)]
struct Corpus {
    schema_version: u32,
    detector_commit: String,
    selection_sha256: String,
    held_out_selection_sha256: String,
    method: String,
    cases: Vec<Case>,
}

#[derive(Deserialize)]
struct Case {
    id: String,
    gate: String,
    evaluation_split: String,
    expected: Option<String>,
    repo: String,
    revision: String,
    source_file: String,
    format: String,
    license: String,
    label_basis: String,
    source_url: String,
    card_url: String,
    fixture: String,
    fixture_sha256: String,
    source_header_sha256: String,
    source_header_bytes: usize,
    tensor_count: usize,
}

#[derive(Default)]
struct Metrics {
    total: usize,
    supported: usize,
    detected: usize,
    correct: usize,
    abstained: usize,
    false_positives: usize,
}

impl Metrics {
    fn record(&mut self, expected: Option<&str>, outcome: &DetectionOutcome) {
        self.total += 1;
        self.supported += usize::from(expected.is_some());
        match outcome {
            DetectionOutcome::Detected(result) => {
                self.detected += 1;
                if expected == Some(result.architecture.as_str()) {
                    self.correct += 1;
                } else {
                    self.false_positives += 1;
                }
            }
            DetectionOutcome::Ambiguous(_) | DetectionOutcome::Unsupported(_) => {
                self.abstained += 1;
            }
        }
    }

    fn report(&self, label: &str) {
        eprintln!(
            "{label}: correct={}/{}, detected={}, abstained={}/{}, false_positives={}; precision={}, recall={}, coverage={}",
            self.correct,
            self.supported,
            self.detected,
            self.abstained,
            self.total,
            self.false_positives,
            ratio(self.correct, self.detected),
            ratio(self.correct, self.supported),
            ratio(self.detected, self.total),
        );
    }
}

fn ratio(numerator: usize, denominator: usize) -> String {
    if denominator == 0 {
        "N/A".to_owned()
    } else {
        format!(
            "{numerator}/{denominator} ({:.3})",
            numerator as f64 / denominator as f64
        )
    }
}

fn directory() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/held-out")
}

fn corpus() -> Corpus {
    serde_json::from_slice(&fs::read(directory().join("manifest.json")).unwrap()).unwrap()
}

fn recipes() -> Vec<Recipe> {
    [
        include_str!("fixtures/recipes/sd15.yaml"),
        include_str!("fixtures/recipes/sdxl.yaml"),
        include_str!("fixtures/recipes/flux1.yaml"),
    ]
    .map(|yaml| parse_recipe(yaml).expect("recipe should validate"))
    .to_vec()
}

fn input(case: &Case) -> Vec<u8> {
    let bytes = fs::read(directory().join(&case.fixture)).expect("fixture should be readable");
    match case.format.as_str() {
        "safetensors" => {
            let mut framed = (bytes.len() as u64).to_le_bytes().to_vec();
            framed.extend_from_slice(&bytes);
            framed
        }
        "gguf" => {
            let hex = std::str::from_utf8(&bytes).unwrap().trim();
            assert_eq!(hex.len() % 2, 0);
            (0..hex.len())
                .step_by(2)
                .map(|offset| u8::from_str_radix(&hex[offset..offset + 2], 16).unwrap())
                .collect()
        }
        other => panic!("unrecognized fixture format {other}"),
    }
}

#[test]
fn records_provenance_for_every_preselected_model_header() {
    let corpus = corpus();
    assert_eq!(corpus.schema_version, 1);
    assert_eq!(corpus.selection_sha256.len(), 64);
    assert_eq!(corpus.held_out_selection_sha256.len(), 64);
    assert!(!corpus.detector_commit.is_empty());
    assert!(!corpus.method.is_empty());
    let mut ids = BTreeSet::new();
    let mut sources = BTreeSet::new();
    for case in &corpus.cases {
        assert!(ids.insert(&case.id), "duplicate fixture id");
        assert!(sources.insert((&case.repo, &case.revision, &case.source_file)));
        assert_eq!(case.revision.len(), 40);
        assert!(case.revision.bytes().all(|byte| byte.is_ascii_hexdigit()));
        assert!(!case.license.is_empty());
        assert!(!case.label_basis.is_empty());
        let prefix = format!(
            "https://huggingface.co/{}/blob/{}/",
            case.repo, case.revision
        );
        assert_eq!(case.source_url, format!("{prefix}{}", case.source_file));
        assert_eq!(case.card_url, format!("{prefix}README.md"));
        assert_eq!(case.fixture_sha256.len(), 64);
        assert_eq!(case.source_header_sha256.len(), 64);
        assert!((1..=16 * 1024 * 1024).contains(&case.source_header_bytes));
        assert!(case.tensor_count > 0);
        assert_eq!(Path::new(&case.fixture).components().count(), 1);
        assert!(directory().join(&case.fixture).is_file());
        assert!(matches!(case.gate.as_str(), "D1" | "D2" | "negative"));
        assert!(matches!(
            case.evaluation_split.as_str(),
            "development" | "held-out"
        ));
        assert_eq!(case.expected.is_none(), case.gate == "negative");
    }
}

#[test]
fn evaluates_preselected_canonical_variant_and_negative_cases() {
    let corpus = corpus();
    let recipes = recipes();
    let mut overall = Metrics::default();
    let mut unique = Metrics::default();
    let mut held_out = Metrics::default();
    let mut seen_headers = BTreeMap::new();
    let mut failures = Vec::new();
    let mut groups = BTreeMap::<String, Metrics>::new();
    let mut gates = BTreeMap::<String, Metrics>::new();
    let mut held_out_families = BTreeMap::<String, BTreeSet<String>>::new();
    for case in &corpus.cases {
        let input = input(case);
        let outcome = match case.format.as_str() {
            "safetensors" => detect_safetensors_header("renamed.data", &input, &recipes),
            "gguf" => detect_gguf_header("renamed.data", &input, &recipes),
            _ => unreachable!(),
        };
        let expected = case.expected.as_deref();
        let summary = match &outcome {
            DetectionOutcome::Detected(result) => {
                format!("detected {}", result.architecture.as_str())
            }
            DetectionOutcome::Ambiguous(_) => "ambiguous".to_owned(),
            DetectionOutcome::Unsupported(reason) => format!("unsupported {}", reason.code),
        };
        eprintln!("{} expected={expected:?}: {summary}", case.id);
        overall.record(expected, &outcome);
        let correct = match &outcome {
            DetectionOutcome::Detected(result) => expected == Some(result.architecture.as_str()),
            _ => expected.is_none(),
        };
        if !correct {
            failures.push(case.id.clone());
        }
        if let Some(previous) = seen_headers.insert(input, expected) {
            assert_eq!(
                previous, expected,
                "identical headers have conflicting labels"
            );
            eprintln!(
                "{}: duplicate header; excluded from gate denominators",
                case.id
            );
            continue;
        }
        unique.record(expected, &outcome);
        if case.evaluation_split == "held-out" {
            held_out.record(expected, &outcome);
            gates
                .entry(case.gate.clone())
                .or_default()
                .record(expected, &outcome);
            if let Some(architecture) = expected {
                held_out_families
                    .entry(case.gate.clone())
                    .or_default()
                    .insert(architecture.to_owned());
            }
        }
        let group = format!(
            "{} {} source=huggingface architecture={} format={}",
            case.evaluation_split,
            case.gate,
            expected.unwrap_or("out-of-scope"),
            case.format,
        );
        groups.entry(group).or_default().record(expected, &outcome);
    }
    overall.report("Overall (artifact-level, correlated samples; not population accuracy)");
    unique.report("Unique headers (still correlated; not population accuracy)");
    held_out.report("Held-out round two (unique artifact headers, correlated model families)");
    for (group, metrics) in &groups {
        metrics.report(group);
    }
    for (gate, minimum) in [("D1", 98), ("D2", 95)] {
        let metrics = gates.get(gate).expect("gate must have evaluation samples");
        metrics.report(gate);
        assert!(metrics.supported > 0);
        assert_eq!(
            held_out_families[gate].len(),
            3,
            "each gate must cover all three candidate families"
        );
        assert!(
            metrics.correct * 100 >= metrics.supported * minimum,
            "{gate} threshold failed"
        );
    }
    let negatives = gates
        .get("negative")
        .expect("must include negative controls");
    assert!(negatives.total > 0);
    assert_eq!(negatives.abstained, negatives.total);
    assert_eq!(
        overall.false_positives, 0,
        "confident false positives are forbidden"
    );
    assert!(failures.is_empty(), "unexpected outcomes: {failures:?}");
}
