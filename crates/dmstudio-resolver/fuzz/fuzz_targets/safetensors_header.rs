#![no_main]

use dmstudio_resolver::detect_safetensors_header;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = detect_safetensors_header("fuzz.safetensors", data, &[]);
    if data.len() <= 16 * 1024 * 1024 {
        let mut header = (data.len() as u64).to_le_bytes().to_vec();
        header.extend_from_slice(data);
        let _ = detect_safetensors_header("fuzz.safetensors", &header, &[]);
    }
});
