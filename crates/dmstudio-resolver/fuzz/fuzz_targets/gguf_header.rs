#![no_main]

use dmstudio_resolver::detect_gguf_header;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = detect_gguf_header("fuzz.gguf", data, &[]);
    if data.len() <= 16 * 1024 * 1024 - 256 {
        if let Ok(payload) = std::str::from_utf8(data) {
            let mut header = b"GGUF".to_vec();
            header.extend_from_slice(&3_u32.to_le_bytes());
            header.extend_from_slice(&2_u64.to_le_bytes());
            header.extend_from_slice(&1_u64.to_le_bytes());
            append_string(&mut header, "fuzz.payload");
            header.extend_from_slice(&8_u32.to_le_bytes());
            append_string(&mut header, payload);
            for name in [
                "model.diffusion_model.layer.attn2.to_k.weight",
                "model.diffusion_model.layer.attn2.to_v.weight",
            ] {
                append_string(&mut header, name);
                header.extend_from_slice(&2_u32.to_le_bytes());
                header.extend_from_slice(&320_u64.to_le_bytes());
                header.extend_from_slice(&2048_u64.to_le_bytes());
                header.extend_from_slice(&12_u32.to_le_bytes());
                header.extend_from_slice(&0_u64.to_le_bytes());
            }
            let _ = detect_gguf_header("fuzz.gguf", &header, &[]);
        }
    }
});

fn append_string(buffer: &mut Vec<u8>, value: &str) {
    buffer.extend_from_slice(&(value.len() as u64).to_le_bytes());
    buffer.extend_from_slice(value.as_bytes());
}
