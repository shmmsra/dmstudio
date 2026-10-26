# DM Studio — Manual Testing Runbook

> Canonical runbook for manual verification before commit. Automated tests and manual checks prove correctness; the project test framework is not configured until a stack is selected.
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

## Bootstrap sanity check

**Test command(s)**:
```bash
make check
```

**Setup**: Fresh clone; dependencies installed; `make setup-hooks` has been run once.

**What to observe**: Full output of the check pipeline.

**Pass criteria**:
- Exit code 0
- Staged and unstaged whitespace checks pass
- No product tests, type checker, or linter are configured yet

**Fail indicators**:
- Exit code non-zero
- Whitespace errors in staged or unstaged changes
- Pre-commit hook missing or not executable (`.git/hooks/pre-commit` should exist after `make setup-hooks`)

## DMS-021 native worker feasibility spike

**Test command(s)**:

On the current Mac, use the [already-built quick start](../spikes/dms-021/README.md#quick-start-on-the-current-mac-already-built), including its copy-paste generation, output inspection, and cancellation commands. For fresh builds and human verification on other devices, follow the platform-specific build and launch commands in that README. On each manually tested platform, run both `--mode cli` and `--mode ffi` with `--exercise-crash`; run each with `--repeats 2` to compare reload versus resident-context behavior. Also run the FFI mode with `--cancel-after-ms 3000` and the CLI mode with `--cancel-after-ms 7000` to exercise cancellation during generation.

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
`tmp\` directory. CUDA outputs were agent-verified; owner review is still pending.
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

---

*Add new sections below this line as features land. Group by feature area (e.g. CLI, API, UI, integrations).*
