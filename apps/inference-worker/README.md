# DM Studio inference worker

This product worker is a separate process. It communicates with the Rust
supervisor using the versioned, length-prefixed JSON protocol documented in
[`docs/architecture/dms-024-worker-protocol.md`](../../docs/architecture/dms-024-worker-protocol.md)
and loads the pinned stable-diffusion.cpp bridge dynamically.

## Build the local worker and bridge

The pinned stable-diffusion.cpp source is the git submodule at
`third_party/stable-diffusion.cpp`. Its recorded commit is the pin
([ADR-019](../../docs/decisions/0019-native-runtime-submodule-and-dev-build.md)).
From the repository root:

```bash
make native
```

This initialises the submodule (with only its `ggml` dependency), builds the
bridge into `target/native/bin/`, and builds the debug worker into
`target/debug/`. It uses Metal on macOS and CUDA on Windows; run it from an x64
Visual Studio developer prompt with the CUDA Toolkit and Ninja on `PATH`.
`make native-source` fetches the source only. CMake refuses to configure if the
checkout or its `ggml` differs from the recorded pins; it never fetches or
changes the checkout. `cargo clean` also removes `target/native/`; rerun
`make native`. This is a local development build; release bundles come from
`make bundle` (DMS-030, see [dev setup](../../docs/dev-setup.md#releases-dms-030)).

`make native-source` applies `patches/stable-diffusion.cpp/` and
`patches/ggml/` to separate generated copies; the pinned submodules stay
unmodified. The DMS-020 runtime patch makes selected LoRAs required and checks
for an applied compatible tensor pair. The DMS-082 patch separates sampling
progress from loading and decoding. CMake rejects a missing or stale patch;
rerun `make native-source` rather than editing the generated copy.

Debug desktop builds (`npm run tauri dev`) load the bridge from
`target/native/bin/` automatically. Set `DMS_SD_BRIDGE` to use a different
bridge library, for example a compatible retained measured build under `tmp/`.
Native test harnesses still require `DMS_SD_BRIDGE` explicitly. Rebuilding the
bridge changes its digest, so the optional measured fit profile stops matching
unless the build is byte-identical; advisory estimates are unaffected. A
retained bridge without the sampling-progress capability cannot be used with
the current worker even if it matches an older measured profile.

The worker requires `dms_sd_generate_ex`, the LoRA-aware create/generate
exports, and `dms_sd_sampling_progress_v1()` returning `1`. Rebuild an older
bridge with `make native`; an incompatible bridge reports a runtime error
with rebuild guidance. The original `dms_sd_create` and `dms_sd_create_ex`
signatures remain available and default to flash attention on.

LoRA requests additionally require `dms_sd_create_with_loras` and
`dms_sd_generate_with_loras`, and use the distinct `generate_with_loras`
protocol command after `lora_v1` capability negotiation. Selected adapter
hashes and SafeTensors headers are checked before dispatch. The worker forces
runtime application and reuses the resident model context when adapter
identities or weights change; failures are not silently ignored. See
[ADR-033](../../docs/decisions/0033-lora-integration.md) and
[ADR-039](../../docs/decisions/0039-resident-context-reuse.md).

Image-to-image jobs use `generate_with_image` after negotiating
`image_to_image_v1`. Jobs combining a source with one or more LoRAs require the
distinct `generate_with_image_and_loras` command, `image_to_image_lora_v1`
capability, and `dms_sd_generate_with_image_and_loras` bridge export. Older
workers or bridges fail explicitly rather than ignoring either input. Rebuild
the native bridge and worker with `make native` after updating. See
[ADR-035](../../docs/decisions/0035-lora-image-to-image.md).

The worker receives only opaque, content-addressed PNG sources, including PNGs
normalized from selected JPEG/BMP files by the desktop. It accepts at most
64 MiB and 16 Mi pixels, and advertises `image_to_image_large_source_v1`.
Older workers without this capability remain usable for retained PNGs up to
16 MiB; larger sources fail before dispatch with rebuild/reinstall guidance.
See [ADR-036](../../docs/decisions/0036-reference-image-formats.md).

Masked generation with selected LoRAs uses the separate
`generate_with_mask_and_loras` command and negotiates `inpainting_lora_v1`
alongside the image, mask and LoRA capabilities. The bridge must export
`dms_sd_generate_with_mask_and_loras_v1`; an older bridge fails with rebuild
guidance instead of dropping an input. An explicitly empty adapter selection
uses the existing mask-only command. Around-mask and surroundings-fill
capabilities remain independently required. See
[ADR-037](../../docs/decisions/0037-mask-based-inpainting.md).

The worker explicitly requests flash attention on instead of using the
runtime's load-time auto-probe; unsupported kernels can still fall back to
normal attention. For developer troubleshooting only, set
`DMS_FLASH_ATTN=off` before starting the desktop or worker. Unset or `on`
selects the default; other values are rejected. There is no Settings toggle.
The override can change fixed-seed pixels and is not recorded in PNG metadata.
Measured fit evidence is used only when both the bridge digest and execution
policy match; the previous reference is not treated as a new measurement.
See the [DMS-052 runbook](../../docs/manual-testing.md#dms-052-deterministic-flash-attention)
for native verification and current platform coverage.
