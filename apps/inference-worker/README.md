# DM Studio inference worker

This product worker is a separate process. It communicates with the Rust
supervisor using the versioned, length-prefixed JSON protocol documented in
[`docs/architecture/dms-024-worker-protocol.md`](../../docs/architecture/dms-024-worker-protocol.md)
and loads the pinned stable-diffusion.cpp bridge dynamically.

## Build the local macOS Metal worker

Keep all source, native build outputs, and generated files under ignored
repository `tmp/`. The source checkout must match the pin enforced by CMake.
This builds the worker for local development; it does not produce a signed or
distributable artifact.

```bash
mkdir -p tmp
cmake -S apps/inference-worker/native -B "$PWD/tmp/dms026-build-mac" \
  -DSDCPP_SOURCE_DIR="$PWD/tmp/dms021-sdcpp" -DSD_METAL=ON \
  -DSD_WEBP=OFF -DSD_WEBM=OFF -DCMAKE_BUILD_TYPE=Release
cmake --build "$PWD/tmp/dms026-build-mac" --target dmstudio-sdcpp-bridge --parallel
cargo build -p dmstudio-inference-worker --locked
```

Set `DMS_SD_BRIDGE` to the bridge library in `tmp/dms026-build-mac/bin/` when
launching the worker or the desktop app. The worker requires the
`dms_sd_generate_ex` export added in DMS-026; bridges built before DMS-026 fail
to load with a missing-symbol error and must be rebuilt. The supervisor sets this variable from its configured
local bridge path. Windows CUDA build and native SD 1.5 supervisor smoke
verification passed on the supported RTX A1000 device on 2026-10-28, with owner
desktop verification also passed. See the verification record in
[`docs/manual-testing.md`](../../docs/manual-testing.md#dms-024-worker-protocol-supervisor-and-native-smoke-test).
Linux inference is not supported by this ticket.
