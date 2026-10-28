use dmstudio_resolver::{
    detect_gguf_header, detect_safetensors_header, parse_recipe, DetectionOutcome, Recipe,
};

const RANDOM_CASES: usize = 8192;
const MAX_HEADER_BYTES: usize = 16 * 1024 * 1024;

struct Generator(u64);

impl Generator {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0
    }

    fn index(&mut self, length: usize) -> usize {
        (self.next() % length as u64) as usize
    }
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

fn safetensors(json: &[u8]) -> Vec<u8> {
    let mut bytes = (json.len() as u64).to_le_bytes().to_vec();
    bytes.extend_from_slice(json);
    bytes
}

fn string(bytes: &mut Vec<u8>, value: &str) {
    bytes.extend_from_slice(&(value.len() as u64).to_le_bytes());
    bytes.extend_from_slice(value.as_bytes());
}

fn gguf() -> Vec<u8> {
    let mut bytes = b"GGUF".to_vec();
    bytes.extend_from_slice(&3_u32.to_le_bytes());
    bytes.extend_from_slice(&2_u64.to_le_bytes());
    bytes.extend_from_slice(&0_u64.to_le_bytes());
    for name in [
        "model.diffusion_model.a.attn2.to_k.weight",
        "model.diffusion_model.a.attn2.to_v.weight",
    ] {
        string(&mut bytes, name);
        bytes.extend_from_slice(&2_u32.to_le_bytes());
        bytes.extend_from_slice(&768_u64.to_le_bytes());
        bytes.extend_from_slice(&320_u64.to_le_bytes());
        bytes.extend_from_slice(&1_u32.to_le_bytes());
        bytes.extend_from_slice(&0_u64.to_le_bytes());
    }
    bytes
}

#[test]
fn rejects_every_truncation_of_complete_headers() {
    let recipes = recipes();
    let safe = safetensors(include_bytes!("fixtures/sd15.header.json"));
    let gguf = gguf();
    assert!(matches!(
        detect_gguf_header("renamed.data", &gguf, &recipes),
        DetectionOutcome::Detected(_)
    ));
    for length in 0..safe.len() {
        assert!(
            matches!(
                detect_safetensors_header("renamed.data", &safe[..length], &recipes),
                DetectionOutcome::Unsupported(_)
            ),
            "accepted truncated SafeTensors prefix of {length} bytes"
        );
    }
    for length in 0..gguf.len() {
        assert!(
            matches!(
                detect_gguf_header("renamed.data", &gguf[..length], &recipes),
                DetectionOutcome::Unsupported(_)
            ),
            "accepted truncated GGUF prefix of {length} bytes"
        );
    }
}

#[test]
fn handles_seeded_random_bytes_and_structured_mutations_without_panicking() {
    let recipes = recipes();
    let seeds = [
        safetensors(include_bytes!("fixtures/sd15.header.json")),
        safetensors(include_bytes!("fixtures/flux1.header.json")),
        gguf(),
    ];
    let mut generator = Generator(0x444d_5330_3039_0001);
    for case in 0..RANDOM_CASES {
        let length = generator.index(1025);
        let random = (0..length)
            .map(|_| (generator.next() >> 32) as u8)
            .collect::<Vec<_>>();
        let mut mutated = seeds[case % seeds.len()].clone();
        for _ in 0..1 + generator.index(8) {
            let index = generator.index(mutated.len());
            mutated[index] ^= (generator.next() >> 32) as u8;
        }
        match case % 4 {
            0 => mutated.truncate(generator.index(mutated.len())),
            1 => {
                let index = generator.index(mutated.len());
                mutated.splice(index..index, random.iter().take(32).copied());
            }
            2 => mutated[..8].copy_from_slice(&generator.next().to_le_bytes()),
            _ => {}
        }
        for input in [&random, &safetensors(&random), &mutated] {
            for name in ["renamed.data", "model.CKPT", "model.PT", "model.BIN"] {
                let safe = detect_safetensors_header(name, input, &recipes);
                let gguf = detect_gguf_header(name, input, &recipes);
                if name != "renamed.data" {
                    for outcome in [safe, gguf] {
                        let DetectionOutcome::Unsupported(reason) = outcome else {
                            panic!("pickle suffix accepted at seeded case {case}");
                        };
                        assert_eq!(reason.code, "unsupported_checkpoint_format");
                    }
                } else {
                    assert_eq!(safe, detect_safetensors_header(name, input, &recipes));
                    assert_eq!(gguf, detect_gguf_header(name, input, &recipes));
                }
            }
        }
    }
    eprintln!(
        "Stable parser hardening: seed=0x444d533030390001, {RANDOM_CASES} cases, raw/wrapped/mutated inputs; no coverage guidance or sanitizers"
    );
}

#[test]
fn rejects_structured_lengths_counts_and_metadata_beyond_resource_limits() {
    let recipes = recipes();
    let too_large = (MAX_HEADER_BYTES as u64 + 1).to_le_bytes();
    let DetectionOutcome::Unsupported(reason) =
        detect_safetensors_header("model.data", &too_large, &recipes)
    else {
        panic!("oversized SafeTensors length accepted");
    };
    assert_eq!(reason.code, "header_too_large");
    let oversized_gguf = vec![0_u8; MAX_HEADER_BYTES + 1];
    let DetectionOutcome::Unsupported(reason) =
        detect_gguf_header("model.data", &oversized_gguf, &recipes)
    else {
        panic!("oversized GGUF header accepted");
    };
    assert_eq!(reason.code, "header_too_large");

    for (name, tensor) in [
        (
            "x".repeat(4097),
            serde_json::json!({"dtype":"F16","shape":[1],"data_offsets":[0,2]}),
        ),
        (
            "x".to_owned(),
            serde_json::json!({"dtype":"F16","shape":vec![1; 9],"data_offsets":[0,2]}),
        ),
        (
            "x".to_owned(),
            serde_json::json!({"dtype":"X".repeat(33),"shape":[1],"data_offsets":[0,2]}),
        ),
        (
            "x".to_owned(),
            serde_json::json!({"dtype":"F16","shape":[1],"data_offsets":[2,1]}),
        ),
    ] {
        let json = serde_json::to_vec(&serde_json::json!({name: tensor})).unwrap();
        assert!(matches!(
            detect_safetensors_header("model.data", &safetensors(&json), &recipes),
            DetectionOutcome::Unsupported(_)
        ));
    }
    for field in [8, 16, 24] {
        for value in [100_001_u64, u64::MAX] {
            let mut input = gguf();
            input[field..field + 8].copy_from_slice(&value.to_le_bytes());
            assert!(matches!(
                detect_gguf_header("model.data", &input, &recipes),
                DetectionOutcome::Unsupported(_)
            ));
        }
    }
}
