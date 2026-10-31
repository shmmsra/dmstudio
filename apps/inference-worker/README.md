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
`make native`. This is a local development build, not a signed or distributable
artifact.

Debug desktop builds (`npm run tauri dev`) load the bridge from
`target/native/bin/` automatically. Set `DMS_SD_BRIDGE` to use a different
bridge library, for example a retained measured build under `tmp/`. Native
test harnesses still require `DMS_SD_BRIDGE` explicitly. Rebuilding the
bridge changes its digest, so the optional measured fit profile stops matching
unless the build is byte-identical; advisory estimates are unaffected.

The worker requires the
`dms_sd_generate_ex` export added in DMS-026; bridges built before DMS-026 fail
to load with a missing-symbol error and must be rebuilt. The supervisor sets this variable from its configured
local bridge path. Windows CUDA build and native SD 1.5 supervisor smoke
verification passed on the supported RTX A1000 device on 2026-10-28, with owner
desktop verification also passed. See the verification record in
[`docs/manual-testing.md`](../../docs/manual-testing.md#dms-024-worker-protocol-supervisor-and-native-smoke-test).
Linux inference is not supported by this ticket.
