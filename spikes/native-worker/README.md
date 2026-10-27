# DMS-021 native worker spike

Disposable feasibility harness; this is not product source and does not select the
application stack. It uses a Rust supervisor and worker processes to compare the
stable-diffusion.cpp CLI with a Rust worker that loads a narrow C ABI bridge to
stable-diffusion.cpp.

The descriptive `spikes/native-worker/` directory retains the DMS-021 package,
binary, and artifact names. It is excluded from the product Cargo workspace and
has its own lockfile; run its tests separately from `make check`.

The runtime is pinned to stable-diffusion.cpp commit
`e41fbcf455e0fbb45e08bd535b00d6cba865e921`. The Rust build script rejects a
different checkout when `SDCPP_SOURCE_DIR` is set.

## Quick start on the current Mac (already built)

**Blank-output fix**: Both workers explicitly disable batched CFG to avoid the pinned
runtime's Metal group-normalization defect
([upstream #2149](https://github.com/leejet/stable-diffusion.cpp/issues/2149)).
This keeps inference on Metal; there is no CPU fallback. The same batching setting is
used on every backend for a consistent spike comparison. Both workers now decode every
output, check its dimensions, and reject uniform-color images before reporting success.
This catches the all-white regression, but does not replace visual quality inspection.
Rebuild both the Rust workers and native bridge when using an older build. See the
[investigation](../../docs/research/dms-021-native-worker-spike.md#blank-output-investigation-on-the-current-mac).

This is a command-line spike, not a desktop UI. The following paths are the existing
artifacts from this session on the current Mac, retained in the repository's
git-ignored `tmp/` directory. If they are missing, follow the source/build/model setup
below. Older diagnostic logs retain the original paths printed at execution time.

Run in Terminal:

```sh
cd /Volumes/Data/Work/github/shmmsra/dmstudio
export DMS_SD_CLI="$PWD/tmp"/dms021-build-mac/bin/sd-cli
export DMS_SD_BRIDGE="$PWD/tmp"/dms021-build-mac/bin/libdms-sdcpp-bridge.dylib

"$PWD/tmp"/dms021-cargo-target/release/dms-021 \
  --mode cli --backend metal --model "$PWD/tmp"/dms021-sd15.safetensors \
  --output "$PWD/tmp"/dms021-manual-cli.png --prompt "a red paper kite in a blue sky" \
  --width 512 --height 512 --steps 20 --seed 42 --repeats 2 --exercise-crash

"$PWD/tmp"/dms021-cargo-target/release/dms-021 \
  --mode ffi --backend metal --model "$PWD/tmp"/dms021-sd15.safetensors \
  --output "$PWD/tmp"/dms021-manual-ffi.ppm --prompt "a red paper kite in a blue sky" \
  --width 512 --height 512 --steps 20 --seed 42 --repeats 2 --exercise-crash
```

Each command should report `crash probe: parent survived`, then `worker completed`
after generation, with `image-content validation passed` for each output. The parent
buffers worker output until the worker exits, so a pause
without progress text is expected. Check the four 512x512 outputs:

```sh
file "$PWD/tmp"/dms021-manual-cli.png "$PWD/tmp"/dms021-manual-cli-2.png \
  "$PWD/tmp"/dms021-manual-ffi.ppm "$PWD/tmp"/dms021-manual-ffi-2.ppm
open "$PWD/tmp"/dms021-manual-cli.png
```

Inspect image content as well as dimensions: blank or uniform white output fails the
generation check.

In the same Terminal, exercise cancellation separately:

```sh
"$PWD/tmp"/dms021-cargo-target/release/dms-021 \
  --mode ffi --backend metal --model "$PWD/tmp"/dms021-sd15.safetensors \
  --output "$PWD/tmp"/dms021-manual-cancel-ffi.ppm --prompt "a red paper kite in a blue sky" \
  --width 512 --height 512 --steps 20 --seed 42 --cancel-after-ms 3000

"$PWD/tmp"/dms021-cargo-target/release/dms-021 \
  --mode cli --backend metal --model "$PWD/tmp"/dms021-sd15.safetensors \
  --output "$PWD/tmp"/dms021-manual-cancel-cli.png --prompt "a red paper kite in a blue sky" \
  --width 512 --height 512 --steps 20 --seed 42 --cancel-after-ms 7000
```

Cancellation should report a failed/cancelled worker and return a nonzero exit code,
not crash the supervisor. Model-load speed can affect whether the timer fires during
loading or generation.

**Agent testing policy**: Run only on the current device's native OS. Do not launch
Docker, containers, VMs, emulators, or remote test environments. The Windows/Linux
instructions below are for human manual verification on those devices; missing results
remain pending.

## Prerequisites

- Rust stable toolchain, CMake 3.20+, Git with submodule support, and a C/C++17 compiler.
- Xcode command-line tools on macOS; Visual Studio C++ tools on Windows.
- The SD 1.5 inference checkpoint and its model license. The documented test artifact is
  `v1-5-pruned-emaonly.safetensors` from the
  [Comfy-Org SD 1.5 archive](https://huggingface.co/Comfy-Org/stable-diffusion-v1-5-archive).
  Its CreativeML OpenRAIL-M terms apply. Do not redistribute it with the spike.

## Fetch and build the pinned runtime

Run from the repository root. Keep source, build output, model checkpoints, generated
images, and logs inside the git-ignored `tmp/` directory, not OS temporary storage.
Native build caches embed absolute paths: reconfigure in a fresh build directory after
moving a checkout, rather than reusing an old CMake cache.
This also applies after the DMS-034 source move from `spikes/dms-021/` to
`spikes/native-worker/`. Retain existing `tmp/dms021-*` evidence; for a native
rebuild, choose a fresh build directory such as `tmp/dms021-build-mac-layout-v2`
and point `DMS_SD_CLI` and `DMS_SD_BRIDGE` at its artifacts.

```sh
mkdir -p tmp
git clone --no-checkout --filter=blob:none https://github.com/leejet/stable-diffusion.cpp.git "$PWD/tmp"/dms021-sdcpp
git -C "$PWD/tmp"/dms021-sdcpp fetch --depth 1 origin e41fbcf455e0fbb45e08bd535b00d6cba865e921
git -C "$PWD/tmp"/dms021-sdcpp checkout --detach e41fbcf455e0fbb45e08bd535b00d6cba865e921
git -C "$PWD/tmp"/dms021-sdcpp submodule update --init --recursive --depth 1
```

macOS Apple Silicon Metal:

```sh
cmake -S spikes/native-worker -B "$PWD/tmp"/dms021-build-mac \
  -DSDCPP_SOURCE_DIR="$PWD/tmp"/dms021-sdcpp -DSD_METAL=ON \
  -DSD_WEBP=OFF -DSD_WEBM=OFF -DCMAKE_BUILD_TYPE=Release
cmake --build "$PWD/tmp"/dms021-build-mac --target sd-cli dms-sdcpp-bridge --parallel
CARGO_TARGET_DIR="$PWD/tmp"/dms021-cargo-target SDCPP_SOURCE_DIR="$PWD/tmp"/dms021-sdcpp cargo build \
  --manifest-path spikes/native-worker/Cargo.toml --release --bins
```

Windows and Linux CPU smoke builds use `-DSD_METAL=OFF` and `--backend cpu`. A
successful cross-compile is not a run; capture a generation on each OS separately.

Linux, from the repository root:

```sh
cmake -S spikes/native-worker -B "$PWD/tmp"/dms021-build-linux \
  -DSDCPP_SOURCE_DIR="$PWD/tmp"/dms021-sdcpp -DSD_METAL=OFF \
  -DSD_WEBP=OFF -DSD_WEBM=OFF -DCMAKE_BUILD_TYPE=Release
cmake --build "$PWD/tmp"/dms021-build-linux --target sd-cli dms-sdcpp-bridge --parallel
CARGO_TARGET_DIR="$PWD/tmp"/dms021-cargo-target SDCPP_SOURCE_DIR="$PWD/tmp"/dms021-sdcpp \
  cargo build --manifest-path spikes/native-worker/Cargo.toml --release --bins
export DMS_SD_CLI="$PWD/tmp"/dms021-build-linux/bin/sd-cli
export DMS_SD_BRIDGE="$PWD/tmp"/dms021-build-linux/bin/libdms-sdcpp-bridge.so
```

Windows, from a Visual Studio Developer PowerShell at the repository root:

```powershell
$artifacts = Join-Path (Get-Location).Path "tmp"
New-Item -ItemType Directory -Force $artifacts | Out-Null
git clone --no-checkout --filter=blob:none https://github.com/leejet/stable-diffusion.cpp.git "$artifacts\dms021-sdcpp"
git -C "$artifacts\dms021-sdcpp" fetch --depth 1 origin e41fbcf455e0fbb45e08bd535b00d6cba865e921
git -C "$artifacts\dms021-sdcpp" checkout --detach e41fbcf455e0fbb45e08bd535b00d6cba865e921
git -C "$artifacts\dms021-sdcpp" submodule update --init --recursive --depth 1
cmake -S spikes/native-worker -B "$artifacts\dms021-build-windows" `
  "-DSDCPP_SOURCE_DIR=$artifacts\dms021-sdcpp" -DSD_METAL=OFF `
  -DSD_WEBP=OFF -DSD_WEBM=OFF -DCMAKE_BUILD_TYPE=Release
cmake --build "$artifacts\dms021-build-windows" --config Release `
  --target sd-cli dms-sdcpp-bridge --parallel
$env:CARGO_TARGET_DIR = "$artifacts\dms021-cargo-target"
$env:SDCPP_SOURCE_DIR = "$artifacts\dms021-sdcpp"
cargo build --manifest-path spikes/native-worker/Cargo.toml --release --bins
$env:DMS_SD_CLI = "$artifacts\dms021-build-windows\bin\Release\sd-cli.exe"
$env:DMS_SD_BRIDGE = "$artifacts\dms021-build-windows\bin\Release\dms-sdcpp-bridge.dll"
curl.exe -L --fail --retry 3 `
  -o "$artifacts\dms021-sd15.safetensors" `
  https://huggingface.co/Comfy-Org/stable-diffusion-v1-5-archive/resolve/main/v1-5-pruned-emaonly.safetensors
Get-FileHash -Algorithm SHA256 "$artifacts\dms021-sd15.safetensors"
& "$env:CARGO_TARGET_DIR\release\dms-021.exe" `
  --mode cli --backend cpu --model "$artifacts\dms021-sd15.safetensors" `
  --output "$artifacts\dms021-cli.png" --prompt "a red paper kite in a blue sky" `
  --width 512 --height 512 --steps 20 --seed 42 --repeats 2 --exercise-crash
& "$env:CARGO_TARGET_DIR\release\dms-021.exe" `
  --mode ffi --backend cpu --model "$artifacts\dms021-sd15.safetensors" `
  --output "$artifacts\dms021-ffi.ppm" --prompt "a red paper kite in a blue sky" `
  --width 512 --height 512 --steps 20 --seed 42 --repeats 2 --exercise-crash
```

Run the harness unit tests with:

```sh
CARGO_TARGET_DIR="$PWD/tmp"/dms021-cargo-target cargo test \
  --manifest-path spikes/native-worker/Cargo.toml --all-targets --locked
```

## Prepare the test model

Download the checkpoint only after reviewing and accepting its license. The file is about
4.27 GB; verify it before use:

```sh
curl -L --fail --retry 3 \
  -o "$PWD/tmp"/dms021-sd15.safetensors \
  https://huggingface.co/Comfy-Org/stable-diffusion-v1-5-archive/resolve/main/v1-5-pruned-emaonly.safetensors
shasum -a 256 "$PWD/tmp"/dms021-sd15.safetensors
```

Expected SHA-256:
`6ce0161689b3853acaa03779ec93eafe75a02f4ced659bee03f50797806fa2fa`.

## Run the comparisons

Set the paths to the built CLI and FFI bridge (extensions vary by OS):

```sh
export DMS_SD_CLI="$PWD/tmp"/dms021-build-mac/bin/sd-cli
export DMS_SD_BRIDGE="$PWD/tmp"/dms021-build-mac/bin/libdms-sdcpp-bridge.dylib
```

CLI worker (model reloads for each repeat):

```sh
CARGO_TARGET_DIR="$PWD/tmp"/dms021-cargo-target SDCPP_SOURCE_DIR="$PWD/tmp"/dms021-sdcpp "$PWD/tmp"/dms021-cargo-target/release/dms-021 \
  --mode cli --backend metal --model "$PWD/tmp"/dms021-sd15.safetensors \
  --output "$PWD/tmp"/dms021-cli.png --prompt "a red paper kite in a blue sky" \
  --width 512 --height 512 --steps 20 --seed 42 --repeats 2 --exercise-crash
```

FFI worker (one model context is reused across repeats):

```sh
CARGO_TARGET_DIR="$PWD/tmp"/dms021-cargo-target SDCPP_SOURCE_DIR="$PWD/tmp"/dms021-sdcpp "$PWD/tmp"/dms021-cargo-target/release/dms-021 \
  --mode ffi --backend metal --model "$PWD/tmp"/dms021-sd15.safetensors \
  --output "$PWD/tmp"/dms021-ffi.ppm --prompt "a red paper kite in a blue sky" \
  --width 512 --height 512 --steps 20 --seed 42 --repeats 2 --exercise-crash
```

The sample commands use `--backend metal` for the macOS baseline. Replace it with
`--backend cpu` on Windows and Linux. After setting each platform's `DMS_SD_CLI` and
`DMS_SD_BRIDGE`, run the same parent command shown above with `--mode cli` and
`--mode ffi`; use `.png` for CLI output and `.ppm` for FFI output. Run the binary from
the repository root so all relative paths resolve as documented.

The crash probe kills a waiting worker process and requires the parent to report the
abnormal exit and continue. It deliberately does not induce a real OOM. The CLI mode
reports process termination as cancellation; the FFI mode calls `sd_cancel_generation`
after `--cancel-after-ms N` or on Ctrl-C. Use a sufficiently long run to observe this.

When invoking upstream `sd-cli` directly rather than through the CLI worker, pass
`--batched-cfg off` explicitly; the worker supplies this flag for you. The FFI bridge
sets the equivalent `sd_ctx_params_t.batched_cfg = false`.

Record cold-load time, per-image and total wall time, peak memory if available, output
dimensions, backend logs, cancellation behavior, and build/packaging artifacts. For a fair
comparison, use the same model, dimensions, steps, seed, and machine. Report whether the
Metal run is acceptable on the DMS-003 baseline and whether the evidence warrants a separate
MLX evaluation; this spike does not establish support beyond the tested hardware.

## Optional Rust MLX SDXL experiment

A separate, pinned Rust MLX example now generates SDXL images on the current
M3 Max Mac without Python/Swift inference. Its upstream checkout, local example,
weights, builds, images, and logs are retained under ignored `tmp/dms021-*`;
the example is not part of this Cargo package or the supervisor/worker protocol.
The local rerun requires those retained artifacts, not just a fresh clone.

For exact image-review, GPU-smoke, rebuild, and generation commands, follow
[`docs/manual-testing.md`](../../docs/manual-testing.md#rust-mlx-sdxl-local-trial).
The [research assessment](../../docs/research/dms-021-native-worker-spike.md#native-rust-mlx-trial-2026-10-27)
records pins, toolchain prerequisites, model license, timings, memory, and maturity
caveats. The same-weight sd.cpp SDXL comparison failed model detection, so there
is no valid speedup claim or product adoption decision.
