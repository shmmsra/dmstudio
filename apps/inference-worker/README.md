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
cmake -S apps/inference-worker/native -B "$PWD/tmp/dms024-build-mac" \
  -DSDCPP_SOURCE_DIR="$PWD/tmp/dms021-sdcpp" -DSD_METAL=ON \
  -DSD_WEBP=OFF -DSD_WEBM=OFF -DCMAKE_BUILD_TYPE=Release
cmake --build "$PWD/tmp/dms024-build-mac" --target dmstudio-sdcpp-bridge --parallel
cargo build -p dmstudio-inference-worker --locked
```

Set `DMS_SD_BRIDGE` to the bridge library in `tmp/dms024-build-mac/bin/` when
launching the worker. The supervisor sets this variable from its configured
local bridge path. Windows CUDA runtime verification remains a human-run check
on the supported Windows device; Linux inference is not supported by this
ticket.
