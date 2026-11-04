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

Debug desktop builds (`npm run tauri dev`) load the bridge from
`target/native/bin/` automatically. Set `DMS_SD_BRIDGE` to use a different
bridge library, for example a retained measured build under `tmp/`. Native
test harnesses still require `DMS_SD_BRIDGE` explicitly. Rebuilding the
bridge changes its digest, so the optional measured fit profile stops matching
unless the build is byte-identical; advisory estimates are unaffected.

The worker requires both `dms_sd_generate_ex` and the DMS-052
`dms_sd_create_with_flash_attention` export. Rebuild an older bridge with
`make native`; an incompatible bridge reports a runtime error with rebuild
guidance. The original `dms_sd_create` and `dms_sd_create_ex` signatures remain
available and default to flash attention on.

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
