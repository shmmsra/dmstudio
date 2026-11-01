# DMS-006/DMS-009 header-only fixture corpora

The original small regression fixtures below remain unchanged.
[`held-out/README.md`](held-out/README.md) documents the additional 23 complete
model-derived tensor headers, their provenance, development/evaluation splits,
initial failure, and bounded post-fix D1/D2 results.

Most files here are small, synthetic SafeTensors header records authored for
resolver tests. They contain tensor names, dimensions, and dtypes only; they are
not checkpoint payloads or copied model weights. The synthetic names and
dimensions are representative of public architecture conventions and verify
the prototype's rules, not general real-world coverage. This original synthetic
metadata has no separate model license.

`sdxl-real.header.json` is a two-tensor metadata excerpt from the header of
`segmind/SSD-1B` at revision
`60987f37e94cd59c36b1cba832b9f97b57395a10`, file
`SSD-1B.safetensors`. The Hugging Face model metadata labels it
`StableDiffusionXLPipeline` and declares `apache-2.0`. Only tensor names,
dimensions, dtype, and synthetic offsets are retained; no weight bytes or
complete source header are included. The file is a real SDXL-derived model, not
the canonical SDXL base checkpoint.

The corpus includes synthetic canonical SD 1.5, SDXL, and FLUX.1 signatures,
one real SDXL-derived signature, a partial signature, contradictory signatures,
and malformed JSON. Tests exercise renamed inputs and `.ckpt`, `.pt`, and `.bin`
rejection without deserialization. GGUF parser tests use synthetic in-memory
headers and add no model-derived fixture, except the DMS-040 file below. Add provenance and license/permission
details for any future third-party checkpoint-derived fixture before including it.

`flux1-schnell-q8.header.hex` (DMS-040) hex-encodes the unmodified first 53,912
bytes of `leejet/FLUX.1-schnell-gguf` at revision
`c7f665ddaf9f197ff493f41fc211f5480f5f19ac`, file `flux1-schnell-q8_0.gguf`
(SHA-256 `098c424c…ab635`, the bundled FLUX.1 schnell setup's pinned diffusion
model): the GGUF magic, version, counts, and every tensor-info entry (names,
shapes, types, offsets), with no alignment padding or weights. The repository
declares `apache-2.0`.
