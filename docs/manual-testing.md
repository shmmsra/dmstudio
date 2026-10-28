# DM Studio — Manual Testing Runbook

> Canonical runbook for manual verification before commit. Automated tests and manual checks prove correctness; DMS-022 configures the Rust and frontend test runners.
>
> **When you add a new feature, CLI flag, UI element, or API route, add a section here in the same commit.**

---

## How to use this file

For every feature area, this file lists:

1. **The exact command(s)** to run
2. **The setup** (env vars, fixtures, preconditions)
3. **What to observe** (log lines, UI state, output fields)
4. **Pass criteria** (concrete, observable conditions)
5. **Fail indicators** (symptoms that mean the feature is broken or a regression has occurred)

The agent writes these for every new runtime-affecting change. The human runs them before commit approval.

Agents test only on the current device's native OS. Do not launch Docker, containers,
VMs, emulators, or remote environments for testing. Other platforms are human manual
verification only; leave their results pending until supplied.

Local model checkpoints, build outputs, generated images, and logs live in the
repository's git-ignored `tmp/` directory for later inspection. Do not commit them.

---

## Test template (copy this when adding a new section)

```markdown
### <feature name>

**Test command(s)**:
  <exact shell command(s) to run>

**Setup** (if any):
  <env vars, flags, or preconditions>

**What to observe**:
  <exact log lines, UI state, CLI output, or JSON fields to inspect>

**Pass criteria**:
  <concrete, observable — not "it should work" but "CLI prints X", "UI shows Y", "log contains Z">

**Fail indicators**:
  <symptoms that mean the feature is broken or another feature has regressed>
```

---

## Product foundation smoke test

**Test command(s)**:
```bash
npm run tauri dev
```

**Setup**: Follow [dev setup](dev-setup.md); install the native Tauri
prerequisites for the current OS and run `npm ci` from the repository root.

**What to observe**: A native desktop window opens with the title “DM Studio” and
shows the centered “Local image generation” welcome panel. Confirm the window
can be resized and closed normally.

**Pass criteria**: The app starts without a build/runtime error, displays the
expected title and welcome copy, and closes cleanly.

**Fail indicators**: The app does not launch, the window is blank, the title or
welcome content is missing, or the process crashes on close.

## DMS-008 desktop shell and core IPC

**Test command(s)**:
```bash
# Start the frontend without the Tauri core to exercise the unavailable-core UI.
npm run dev --workspace @dmstudio/desktop

# After stopping the frontend-only server, start the native app.
npm run tauri dev
```

**Setup**: Follow [dev setup](dev-setup.md), install dependencies with `npm ci`,
and open `http://127.0.0.1:1420` in a browser for the frontend-only check. No
worker binary or model weights are required.

**What to observe**: In the frontend-only browser, the core connection error
offers actionable guidance and a retry button without blocking navigation.
After launching the native app, the core status is available, the worker is
explicitly reported as unavailable with generation guidance, and the Models,
Generate, and Settings sections can each be selected. Core capability names
`core.health` and `core.capabilities` appear in the connection details. Close
and relaunch the native app and confirm it returns to the available-core state.

**Pass criteria**: Both commands start successfully; browser-only mode displays
a recoverable core error, while native mode displays the versioned core
response, accurate worker-unavailable state, and all three navigable
placeholders. Restarting the app restores the core status without losing the
ability to navigate.

**Fail indicators**: Blank or frozen UI, a retry action that leaves the app
stuck, a false claim that the worker is available, missing navigation, or an
incompatible contract response presented as a successful connection.

## DMS-024 worker protocol, supervisor, and native smoke test

**Test command(s)** (from the repository root):
```bash
cmake -S apps/inference-worker/native -B "$PWD/tmp/dms024-build-mac" \
  -DSDCPP_SOURCE_DIR="$PWD/tmp/dms021-sdcpp" -DSD_METAL=ON \
  -DSD_WEBP=OFF -DSD_WEBM=OFF -DCMAKE_BUILD_TYPE=Release
cmake --build "$PWD/tmp/dms024-build-mac" --target dmstudio-sdcpp-bridge --parallel
cargo build -p dmstudio-inference-worker --locked
cargo test -p dmstudio-worker --tests --locked
DMS_SD_BRIDGE="$PWD/tmp/dms024-build-mac/bin/libdmstudio-sdcpp-bridge.dylib" \
  DMS_SD_MODEL="$PWD/tmp/dms021-sd15.safetensors" \
  cargo test -p dmstudio-inference-worker --test native_smoke -- --ignored --nocapture
DMS_SD_BRIDGE="$PWD/tmp/dms024-build-mac/bin/libdmstudio-sdcpp-bridge.dylib" \
  npm run tauri dev
```

**Setup**: Follow [dev setup](dev-setup.md), build the pinned stable-diffusion.cpp
checkout as described in the [worker README](../apps/inference-worker/README.md),
and use the licensed SD 1.5 checkpoint from the DMS-021 spike instructions. All
native source/build/image artifacts stay under ignored `tmp/`. The macOS test
uses the Metal backend; the Windows CUDA check must be run on the documented
Windows device and is not inferred from a macOS build.

**What to observe**: Fake-worker tests exercise framed protocol validation,
backend mismatch, progress, crash/stderr diagnostics, timeout, cancellation,
failure recovery, malformed messages, and idle-TTL process termination. The
native smoke test generates a 512x512 PPM through the supervisor and checks
that progress arrives and image pixels are non-uniform. In the native app, the
worker status should report configured only when both the worker executable and
native bridge are present.

**Pass criteria**: All commands exit 0. The native smoke test reports one
passing generation test, the PPM has a valid header and 512x512 RGB payload, and
the image is non-uniform. The desktop opens normally and reports the worker
configured when both local artifacts are available; without either artifact it
reports unavailable with recovery guidance.

**Fail indicators**: A protocol frame contains native-runtime logs, an
unsupported backend silently falls back, missing or malformed worker responses
are reported as success, cancellation/timeouts leave a worker running, native
generation fails or produces blank output, or the desktop core exits when the
worker is unavailable.

**Verification state**: Product protocol/supervisor tests and one native macOS
Metal generation smoke test passed on 2026-10-27. The owner desktop smoke test
passed on 2026-10-28. Windows RTX A1000 validation also passed on 2026-10-28:
product CUDA bridge/worker and desktop builds, 12 worker tests, six UI tests,
three desktop-core tests, and the 512x512 SD 1.5 native smoke test (11.28 seconds).
The owner confirmed missing-bridge guidance, configured-state recovery, tab
switching, and window functionality. `Core: available` is the expected status;
a configured worker removes the unavailable banner rather than displaying a
configured-worker message. Evidence is retained under `tmp/dms024-validation/`
and `tmp/dms024-native-smoke/`. Windows used Node 24.18.0 rather than pinned
24.16.0; this does not change the pin. Signed artifact
publishing, first-run download, and verification are deferred to DMS-030.

## DMS-009 SafeTensors and GGUF detection

**Test command(s)** (from the repository root):
```bash
cargo test -p dmstudio-resolver --test detection --test parser_hardening --test held_out --locked -- --nocapture
make check
```

**Setup**: Use stable Rust 1.93.1 and the existing product dependencies as described
in [`dev-setup.md`](dev-setup.md). The checked-in metadata corpus is evaluated
offline; no model downloads, GPU, credentials, nightly Rust, or extra native
compiler setup are required.

**What to observe**: Regression tests report current fixture precision `1.000`,
recall `1.000`, and abstention `0.636`; the output explicitly labels these
hand-selected fixture metrics as not held out. The separate corpus evaluator
reports D1 `correct=3/3`, D2 `correct=4/4`, held-out abstention `3/10`, and zero
false positives, with per-architecture/format/source results. Stable parser
hardening reports 8,192 deterministic cases with seed `0x444d533030390001`,
using raw, wrapped, and mutated inputs, plus exhaustive seed truncations and
structured resource-limit checks.

**Pass criteria**: All commands exit 0; D1 correct classifications are at least
98% and D2 at least 95% of their supported cases, with zero confident false
positives and all negative controls abstaining. Mutation tests must not panic.
These are bounded corpus results, not estimates of catalog-wide accuracy.
Once evaluation samples influence a fix, they become regression/development
data and must not be presented as fresh held-out evidence.

**Fail indicators**: A parser panic, confident match from a
filename alone, a malformed header reported as detected, or an unexpected
architecture/evidence result in the fixture tests; a missed accuracy threshold,
confident false positive, or negative control that fails to abstain.

**Tooling change (owner-approved 2026-10-28)**: Stable-only randomized/mutation
tests replace the former nightly `cargo-fuzz` requirement. They are not
coverage-guided fuzzing and do not provide sanitizer coverage. Earlier recorded
60-second fuzz results remain historical evidence, not current Windows results.

## DMS-010 hardware fit and offload

**Test command(s)** (from the repository root, on native macOS):
```bash
set -o pipefail
mkdir -p tmp/dms010-memory-profile
DMS_SD_BRIDGE="$PWD/tmp/dms024-build-mac/bin/libdmstudio-sdcpp-bridge.dylib" \
  DMS_SD_MODEL="$PWD/tmp/dms021-sd15.safetensors" \
  cargo test -p dmstudio-inference-worker --test native_smoke \
    records_native_memory_profiles_for_standard_and_cpu_offload_runs \
    -- --ignored --nocapture 2>&1 | tee tmp/dms010-memory-profile/run.log
DMS_SD_BRIDGE="$PWD/tmp/dms024-build-mac/bin/libdmstudio-sdcpp-bridge.dylib" \
  npm run tauri dev
```
**Setup**: Follow [dev setup](dev-setup.md), build the pinned native bridge as
in the DMS-024 section above, and provide the licensed SD 1.5 model used for
the DMS-021 smoke test. The harness runs five sequential 512x512/20-step
generations in each mode in a dedicated worker process. On macOS, the worker
reports its current physical footprint and lifetime maximum using
`proc_pid_rusage(RUSAGE_INFO_V4)` and Apple's SDK-defined `rusage_info_v4`.
The separately sampled system-wide available-memory deltas are contextual
only. This exploratory run is not a controlled, repeated hardware-fit study.
Generated images, per-mode worker stderr logs, and the test log stay under
ignored `tmp/`.

**What to observe**: Each native mode must generate five valid 512x512 PPMs
without a worker/protocol failure. On macOS, the log must contain five
`DMS010_PROCESS_MEMORY` samples per mode with current and lifetime-peak
physical-footprint byte values, plus a per-mode worker lifetime maximum. The
global available-memory deltas remain separate and explicitly labeled.
In the desktop Models panel, inspect the SD 1.5 512x512 reference check and
GPU/system-memory fields. The current unregistered profile set must show
`Unknown`, no measured peak, and an explanation that no exact measured profile
exists. On Apple Silicon, GPU memory must be described as unified/shared and
must not be labeled VRAM; current system-wide availability and the Metal
working-set limit should be visible. Hardware warnings must remain visible
when any required reading is missing.

**Pass criteria**: Both native modes complete and produce valid images; the
worker emits five valid footprint samples per mode and the lifetime peak is
monotonic and at least as large as current footprint; the app starts, displays
the detected hardware without conflating unified memory and discrete VRAM, and
abstains as `Unknown` for the unmeasured configuration.
Do not register a production fit profile or claim the §13 OOM threshold from
these system-wide samples.

**Fail indicators**: A missing hardware reading is shown as a numeric estimate,
unified memory is labeled VRAM, an unmeasured configuration is marked as a fit
or `Won't fit`, standard/offload failures are confused with other worker errors,
an offload token is accepted for a different hardware/recipe/quantization/
resolution, the macOS worker-footprint API fails or is reported without a
metric label/unit, or either native mode fails to generate. The Windows
hardware UI still requires native Windows verification; macOS footprint
measurements make no Windows memory-usage claim.

**Verification state (2026-10-28)**: Automated fit/supervisor tests pass.
The macOS native sampling harness passed five standard and five offload
generations on the M3 Max and persisted `tmp/dms010-memory-profile/run.log`.
The worker lifetime maximum physical footprints were 5,182,771,736 bytes
(standard) and 6,687,020,456 bytes (CPU parameter offload). Those per-worker
high-water marks include model loading and all five sequential generations;
they are not per-generation peaks or GPU-only measurements. Sampled global
available-memory deltas remain context only. See the
[research record](research/dms-010-hardware-fit.md).
The owner confirmed the native Models-panel check on 2026-10-28: fit was
`Unknown`, no measured peak was shown, Apple M3 Max was labeled unified/shared
memory, and the working-set/system-memory snapshot and system-wide-use warning
were visible. Controlled attributable measurements, the §13 OOM target, and
Windows native verification remain pending.

## Product check gate

**Test command(s)**:
```bash
make check
```

**Setup**: Fresh clone; Rust toolchain from `rust-toolchain.toml` and Node.js from
`.nvmrc` installed; `npm ci` and `make setup-hooks` have been run.

**What to observe**: Full output of the check pipeline.

**Pass criteria**:
- Exit code 0
- Rust and frontend format, lint, test, type-check, and build checks pass
- The gate exits nonzero when any configured check fails yet

**Fail indicators**:
- Exit code non-zero
- Whitespace errors in staged or unstaged changes
- Pre-commit hook missing or not executable (`.git/hooks/pre-commit` should exist after `make setup-hooks`)

## DMS-034 repository layout and command forwarding

**Test command(s)** (from the repository root):
```bash
npm ci
make check
npm run tauri info
CARGO_TARGET_DIR="$PWD/tmp/dms021-cargo-target" cargo test \
  --manifest-path spikes/native-worker/Cargo.toml --all-targets --locked
npm run tauri dev
```

**Setup**: Follow [dev setup](dev-setup.md) for the current native device.
No inference runtime or model weights are required for these checks.
Do not run the frontend-only Vite server concurrently on port 1420.

**What to observe**: Installation uses the root npm lockfile; frontend commands
run in `apps/desktop/` and the production frontend output is
`apps/desktop/dist/`. Tauri discovers the desktop app and reports React/Vite,
`frontendDist: ../dist`, and port 1420. The product Rust workspace contains the
desktop shell and resolver, not the spike. The standalone spike runs 11 tests.
The native desktop opens the same welcome panel as the product foundation smoke
test above; resize it and close it normally, then stop development with Ctrl-C.

**Pass criteria**: Installation and all check commands exit 0. Tauri discovers
the relocated application from the unchanged root command. The window title is
"DM Studio", the "Local image generation" welcome panel appears, and resizing
and closing work without errors.

**Fail indicators**: Missing workspace/configuration/source errors, a spike
"believes it's in a workspace" error, incorrect frontend output location,
missing assets, or desktop startup/resize/close regressions.

**Native build-cache note**: These checks do not rebuild the native inference
runtime. For a later spike runtime rebuild, follow its
[README](../spikes/native-worker/README.md#fetch-and-build-the-pinned-runtime)
and choose a fresh ignored CMake build directory after the source move. Do not
delete or move retained `tmp/dms021-*` evidence.

**Verification state**: Native macOS clean installation, the product gate, all
11 spike tests, Cargo/Tauri discovery, a native debug desktop build, argument
forwarding, and frontend HTTP serving passed on 2026-10-27. The owner supplied
passing command output and confirmed the welcome panel, resizing, and clean
window close on the same date. Other-platform verification remains pending
until supplied; this migration adds no runtime support claim. The native
inference runtime was not rebuilt and image generation was not rerun.

## DMS-007 recipe schema and fixtures

**Test command(s)**:
```bash
cargo test -p dmstudio-resolver --test recipe --locked
cargo clippy -p dmstudio-resolver --all-targets --locked -- -D warnings
```

**Setup**: Install the pinned Rust toolchain from `rust-toolchain.toml`. No
model weights, source credentials, or desktop runtime are required.

**What to observe**: Each initial candidate recipe parses as `experimental`.
Unsupported schema versions, arbitrary source URLs, traversal paths, unknown
detection predicates, unlisted runtime flags, invalid parameter bounds,
duplicate flags, incompatible resolver ranges, and stable recipes without
complete validation or an exact runtime version must be rejected.

**Pass criteria**: Both commands exit 0. SD 1.5, SDXL, and FLUX.1 fixtures pass
without claiming runtime versions, external sources, or generation defaults;
invalid recipe cases fail validation. No recipe content is executed or fetched.

**Fail indicators**: A fixture is rejected, unsafe or unknown data is accepted,
an unverified default is exposed as usable, or either command fails.

## DMS-006 resolver baseline

The original SafeTensors-only baseline is superseded by the current
[DMS-009 detection and parser test plan](#dms-009-safetensors-and-gguf-detection).
No DMS-006-only commands remain necessary.

## DMS-021 native worker feasibility spike

**Test command(s)**:

On the current Mac, use the [already-built quick start](../spikes/native-worker/README.md#quick-start-on-the-current-mac-already-built), including its copy-paste generation, output inspection, and cancellation commands. For fresh builds and human verification on other devices, follow the platform-specific build and launch commands in that README. On each manually tested platform, run both `--mode cli` and `--mode ffi` with `--exercise-crash`; run each with `--repeats 2` to compare reload versus resident-context behavior. Also run the FFI mode with `--cancel-after-ms 3000` and the CLI mode with `--cancel-after-ms 7000` to exercise cancellation during generation.

**Setup**: Use the pinned stable-diffusion.cpp commit, the same SD 1.5 checkpoint, prompt, dimensions, steps, and seed for both paths. Review the checkpoint's CreativeML OpenRAIL-M license and verify its SHA-256 as documented in the spike README. Record OS/build toolchain, CPU/GPU/backend, memory, and exact build settings.

**What to observe**:
- Both worker modes load the model and write an image; the CLI path writes PNG and the FFI path writes PPM.
- `--exercise-crash` reports a killed worker while the parent remains alive and proceeds to the requested generation.
- FFI logs include progress callbacks and model-load time; repeated FFI generations reuse one worker context.
- Both modes print `image-content validation passed` for each image. The CLI worker passes `--batched-cfg off` and the FFI bridge uses the equivalent setting to avoid upstream Metal issue #2149; both still use the requested Metal backend.
- Cancellation returns a failed/cancelled job without terminating the parent.
- Record wall time and peak memory for the cold load and each generation where measurable.

**Pass criteria**:
- On macOS Apple Silicon with Metal, both paths generate a 512×512 image from the selected candidate model, the parent survives the crash probe, and the evidence is recorded.
- Open the generated images and confirm they contain visible, nonblank image content. Correct dimensions, a valid file format, and exit code 0 alone are not a pass. Older builds produced white output; rebuild both Rust workers and the native bridge before retesting the fix.
- Windows and Linux each build and run the same spike with CPU or Vulkan; a compile-only result does not count as a run.
- Failure, cancellation, and any platform-specific limitations are reported explicitly. Do not claim broader model or hardware support from this spike.

**Fail indicators**:
- The parent exits when a worker is killed or reports a failed worker as successful.
- Either integration path cannot produce a nonblank image on a required test target, cancellation cannot be observed, or build/link/runtime errors prevent a valid comparison.
- The tested model/hash, hardware/backend, or output measurements are missing or differ between comparisons without explanation.

### Windows RTX A1000 CUDA output review and rerun

**Setup**: Use this Windows worktree and the retained artifacts in its ignored
`tmp\` directory. CUDA outputs were agent-verified and the owner subsequently
confirmed Windows verification.
These commands assume the already-built CUDA runtime, Rust workers, and verified
checkpoint described in the research report.

**Test command(s)** (PowerShell at the repository root):

```powershell
Invoke-Item '.\tmp\dms021-windows-cuda-cli.png'
Invoke-Item '.\tmp\dms021-windows-cuda-cli-2.png'
Invoke-Item '.\tmp\dms021-windows-cuda-ffi-preview.png'
Invoke-Item '.\tmp\dms021-windows-cuda-ffi-2-preview.png'

$root = (Get-Location).Path
$env:DMS_SD_CLI = "$root\tmp\dms021-build-windows-cuda-msvc\bin\sd-cli.exe"
$env:DMS_SD_BRIDGE = "$root\tmp\dms021-build-windows-cuda-msvc\bin\dms-sdcpp-bridge.dll"
$env:PATH = "$env:CUDA_PATH\bin;$env:PATH"
$exe = "$root\tmp\dms021-cargo-target\release\dms-021.exe"
$model = "$root\tmp\dms021-sd15.safetensors"
& $exe --mode cli --backend cuda0 --model $model `
  --output "$root\tmp\dms021-owner-cuda-cli.png" `
  --prompt "a red paper kite in a blue sky" --width 512 --height 512 `
  --steps 20 --seed 42 --repeats 2 --exercise-crash
& $exe --mode ffi --backend cuda0 --model $model `
  --output "$root\tmp\dms021-owner-cuda-ffi.ppm" `
  --prompt "a red paper kite in a blue sky" --width 512 --height 512 `
  --steps 20 --seed 42 --repeats 2 --exercise-crash
& $exe --mode cli --backend cuda0 --model $model `
  --output "$root\tmp\dms021-owner-cuda-cancel-cli.png" `
  --prompt "a red paper kite in a blue sky" --width 512 --height 512 `
  --steps 20 --seed 42 --cancel-after-ms 7000
& $exe --mode ffi --backend cuda0 --model $model `
  --output "$root\tmp\dms021-owner-cuda-cancel-ffi.ppm" `
  --prompt "a red paper kite in a blue sky" --width 512 --height 512 `
  --steps 20 --seed 42 --cancel-after-ms 3000
```

**What to observe**: Open each retained image and confirm visible, nonblank content.
The FFI preview PNGs are conversions of the original PPMs. For reruns, generation
should return exit 0, print two `image-content validation passed` messages and
`crash probe: parent survived`; cancellation should return nonzero, with explicit
cancellation/failure messages. In another terminal, `nvidia-smi -l 1` should show
GPU activity during inference. Inspect CLI auto-fit logs for CUDA0 computation
and parameter placement; host-resident weights are allowed and must be recorded.

**Pass criteria**: Both CUDA paths generate visible 512x512 images, worker-kill
probes leave the supervisor alive, cancellation is reported as failure, and GPU
activity is observed. No fully GPU-resident or general 4 GB support claim follows.

**Fail indicators**: Blank images, DLL-load errors, missing CUDA device, OOM,
unreported CPU computation, or cancellation reported as success. GPU sampling is
device-wide and may miss short peaks; do not treat it as exact process VRAM usage.

### Rust MLX SDXL local trial

**Setup**: Current native M3 Max Mac only. This is an unintegrated, disposable
example, not a supervisor worker. Commands require the retained local
`tmp/dms021-mlx-gen` checkout (including its untracked `dms021_smoke.rs` example),
release binary, and hash-verified `tmp/dms021-sdxl-base` snapshot.
They do not work from a fresh repository clone alone. See the
[research report](research/dms-021-native-worker-spike.md#native-rust-mlx-trial-2026-10-27)
for pins, model license, file provenance, memory, and comparison limitations.
Do not use the failing combined comparison script as the image rerun command.

**Test command(s)** (from the repository root):

```sh
# Inspect retained output without rerunning inference.
open tmp/dms021-mlx-sdxl-1.png tmp/dms021-mlx-sdxl-2.png

# Explicit GPU evaluation, without loading model weights.
tmp/dms021-mlx-target/release/examples/dms021_smoke

# Generate twice on one loaded model; retain original evidence in tmp/.
/usr/bin/time -l tmp/dms021-mlx-target/release/examples/dms021_smoke \
  "$PWD/tmp/dms021-sdxl-base" "$PWD/tmp/dms021-mlx-owner-review"
open tmp/dms021-mlx-owner-review/dms021-mlx-sdxl-1.png \
  tmp/dms021-mlx-owner-review/dms021-mlx-sdxl-2.png
```

If the local example needs rebuilding, first confirm `xcrun metal --version`
works; the component prerequisite is in [dev setup](dev-setup.md). Then:

```sh
CARGO_HOME="$PWD/tmp/dms021-mlx-cargo-home" \
CARGO_TARGET_DIR="$PWD/tmp/dms021-mlx-target" \
MACOSX_DEPLOYMENT_TARGET=26.2 RUST_TEST_THREADS=1 \
cargo +stable build --release --locked \
  --manifest-path tmp/dms021-mlx-gen/Cargo.toml \
  -p mlx-gen-sdxl --example dms021_smoke
```

**What to observe**: `MLX GPU smoke passed: Device(gpu, 0)`, 20-step progress for
each generation, and two `image-content validation passed` messages. Open both
images; expect visible red/pink kite-like content against blue rather than
all-white, uniform-color, or noise-only images. The workload is fixed in the
local example: SDXL, 512x512, 20 steps, seed 42, guidance 7, Euler/discrete.
The original two outputs are identical for this seed. Record wall time and both
maximum RSS and peak memory footprint; do not report the lazy model-handle
construction time as fully evaluated cold load.

**Pass criteria**: GPU evaluation and generation exit 0, two visible nonblank
512x512 RGB outputs pass shape/content guards, and the owner accepts their
appearance as smoke-test output. This does not establish speed versus sd.cpp,
1024x1024 quality, cancellation/crash isolation, production stability, or other
hardware/model support.

**Fail indicators**: Missing compiler/model/local harness, GPU or allocation
errors, unexpected image shape, uniform or visually unusable output, or runtime
failure. The matched sd.cpp SDXL load attempts currently fail model detection;
do not treat that failure as a successful comparison or silently switch model,
backend, or inference language.

---

*Add new sections below this line as features land. Group by feature area (e.g. CLI, API, UI, integrations).*
