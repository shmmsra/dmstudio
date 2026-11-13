# DMS-021 — Native worker spike

**Status**: Metal blank-output workaround verified locally and accepted by the owner.
The owner reported blank white
images from both worker paths. Pixel inspection confirmed that all RGB samples in the
four manual outputs and the earlier "verified" FFI outputs are 255. File format,
dimensions, and exit status were checked previously, but image content was not; the
earlier successful-generation claim is withdrawn. With batched CFG explicitly disabled,
both worker paths now generate nonblank images on Metal, with pixel checks and visual
inspection. The worker-kill probe passed.
Windows CPU and RTX A1000 CUDA runs passed verification on their native device;
the owner subsequently confirmed Windows verification. A separate native Rust MLX
trial on the Mac now generates nonblank SDXL images. Its matched sd.cpp comparison
is blocked by model-format detection, so it does not establish a speed advantage
or whether MLX is necessary. The owner accepted both MLX images and deferred Linux
verification on 2026-10-27, then delegated the performance expectation and directed
moving on. DMS-021 feasibility is complete (`c047f71`); MLX remains
experimental with necessity unproven. Linux verification is deferred, not passed.

## Test setup

| Item | Value |
|---|---|
| Runtime | stable-diffusion.cpp `e41fbcf455e0fbb45e08bd535b00d6cba865e921` |
| Harness | Rust stable 1.93.1; C++ bridge built with CMake 4.1.1 and AppleClang 21.0.0.21000101 |
| OS / hardware | macOS 26.6.2; Apple M3 Max; 48 GB unified memory |
| Backend | Metal; Release build; `SD_WEBP=OFF`, `SD_WEBM=OFF` |
| Model | `Comfy-Org/stable-diffusion-v1-5-archive` `v1-5-pruned-emaonly.safetensors`; SHA-256 `6ce0161689b3853acaa03779ec93eafe75a02f4ced659bee03f50797806fa2fa` |
| Generation | 512×512, 20 steps, seed 42, same prompt and checkpoint for both paths |

The model archive identifies the CreativeML OpenRAIL-M license. It is a test artifact
only and is not included in the repository or spike package.

The clean-first build completed in 11.45 seconds on this machine with `sccache` available,
so this is not a cold-build estimate. The generated `sd-cli` was 44 MB and the shared
FFI bridge was 43 MB. Both include the linked native runtime; these are unstripped
single-platform artifacts, not proposed installer sizes.

## Original failed measurements (superseded)

The measurements below describe runs that produced blank output, not successful
inference. Do not use them to rank usable generation performance or accept Metal support.

| Path | Model loading | Generation wall times | Reuse behavior | Output |
|---|---:|---:|---|---|
| Rust worker → `sd-cli` subprocess | Included in each invocation | 13.867 s, 12.939 s | Reopens the model for each image | Two 512×512 PNGs |
| Rust worker → C ABI bridge → stable-diffusion.cpp | 0.181 s in the final warm-cache run; 3.329 s in the earlier run | 12.697 s, 11.174 s | Keeps one context for both images | Two 512×512 PPMs |

Total measured wall times in the fixed-seed run were 26.818 s for CLI and 24.904 s for
FFI, including parent, worker, and crash-probe overhead. The FFI path exposed per-step
progress callbacks and reported model-load time. The CLI emitted its own progress/log
output. Repeated FFI generation reused the loaded model context; the CLI path launched a
new `sd-cli` process for each repeat.

These are feasibility measurements, not a controlled performance ranking: the Metal
kernel cache and model file cache were warm, the FFI run followed CLI and cancellation
trials, and cache state was not reset. `/usr/bin/time -l` reported maximum resident set
size of 5,171,380,224 bytes for the CLI trial and 5,139,218,432 bytes for the FFI trial.
The values are process-run measurements, not a per-device VRAM guarantee.

Both worker modes completed the controlled crash probe: the parent killed a waiting
worker, reported its abnormal termination, and proceeded to run the requested inference.
The probe intentionally used SIGKILL and did not induce a real OOM.

Cancellation was also exercised. The FFI worker called `sd_cancel_generation` after
3 seconds; generation returned a failure result and the parent remained alive. The CLI
worker terminated `sd-cli` after 7 seconds while it was generating; the parent reported
the signal termination. This demonstrates cancellation/failure propagation, not a
product-ready cancellation protocol.

## Assessment for DMS-005

- The CLI path is the simpler integration and keeps model loading and native dependencies
  behind a process boundary, but it reloads the model between jobs and does not expose the
  same structured callback surface.
- FFI can reuse a resident model and expose native progress/cancellation callbacks, at the
  cost of a C ABI bridge, native build/link configuration, and platform-specific packaging.
- Both approaches initially wrote blank white images on the release-blocking macOS
  Metal baseline. After explicitly disabling batched CFG, both generated nonblank
  SD 1.5 images using Metal. Successful process execution and valid image dimensions
  alone do not validate generation. SDXL, FLUX.1, other hardware, and release-quality
  latency are not validated.
- The experiment does not decide whether MLX is needed. No acceptable latency threshold
  or equivalent Draw Things/MLX benchmark is currently defined; the measured Metal run
  alone cannot answer that question.
- Rust is used only for this throwaway harness. The product core runtime remains open for
  DMS-005.

## Blank-output investigation on the current Mac

The checkpoint SHA-256 matches the documented expected hash. The unmodified pinned
upstream `sd-cli`, invoked directly without the Rust supervisor, also produces white
images with `--backend metal`, so the failure is not specific to the Rust worker or
PPM bridge.

With the same 512x512, 20-step, seed-42 request on this Mac:

| Diagnostic | Output |
|---|---|
| All Metal (including eager loading, flash attention off, fusion off, f16 weights, shared buffers disabled, or graph optimization/concurrency disabled) | Uniform white |
| Metal with only VAE on CPU | Uniform white |
| Metal with only text encoder on CPU | Uniform white |
| All CPU | Nonblank PNG; 31,377 distinct RGB colors |
| Metal with diffusion on CPU (`metal,diffusion=cpu`) | Nonblank PNG; 31,452 distinct RGB colors; visually inspected |

The failure matches [upstream issue #2149](https://github.com/leejet/stable-diffusion.cpp/issues/2149):
Metal `GROUP_NORM` processes only the first item in the batch used for positive and
unconditional CFG branches. Inspection of the pinned GGML kernel confirms that it
bounds work by the first three dimensions, omitting the fourth batch dimension.
The upstream report's workaround, disabling batched CFG, also fixes this Mac's
all-Metal direct CLI trial.

Both spike worker paths now explicitly disable batching: CLI passes `--batched-cfg off`,
and the C ABI bridge sets `sd_ctx_params_t.batched_cfg = false`. The upstream pin stays
unchanged; no vendor patch or CPU fallback is applied. Batching is off on every backend
to hold the comparison configuration constant; other backends remain manually untested.
The upstream kernel defect itself is not patched by this spike.

The Rust workers share PNG/PPM decoding and validation: each output must match the
requested dimensions and contain more than one RGB color. Uniform white, black, or
other constant-color output, corrupt/missing files, and wrong dimensions fail the
worker and supervisor explicitly. This is a smoke-test guard, not a quality metric:
nonuniform garbage or poor prompt adherence still requires human visual inspection.

## Corrected full-Metal verification

Same checkpoint, prompt, dimensions, steps, seed, and machine; batched CFG off for
both paths. Each path generated two images and passed the crash probe.

| Path | Per-image wall time | Total wall time | Maximum RSS | Pixel inspection |
|---|---|---|---|---|
| CLI | 18.852 s, 52.924 s | 71.797 s | 5,070,307,328 bytes | 31,617 and 31,639 distinct RGB colors |
| FFI | 18.551 s, 15.160 s | 34.837 s | 4,983,291,904 bytes | 31,617 distinct RGB colors in each |

FFI model-load time was 0.245 s. Each image is 512x512 with sample range 0-255.
The first CLI and FFI outputs were visually inspected and show a red-and-white
kite-like subject rather than a blank frame. The second CLI run was much slower;
these sequential, warm-cache, uncontrolled runs are not a performance ranking.
FFI and CLI cancellation were rechecked at 3 s and 7 s respectively: both reported
worker failure with supervisor exit code 1, without a supervisor crash.

Six image-validation regression tests bring the spike total to 11 tests. A CLI
integration check using an exit-0 stand-in and a real earlier white PNG confirmed
that worker and supervisor now reject the image with exit code 1.

## Outstanding acceptance evidence

- Linux CPU/Vulkan verification is explicitly owner-deferred (2026-10-27), not
  an active closure blocker or a support claim. Windows verification was
  confirmed by the owner. If Linux verification resumes, agents test only on the
  current native device, without containers or VMs. The reproducible steps are in
  [`../../spikes/native-worker/README.md`](../../spikes/native-worker/README.md).
- The owner accepted both Rust MLX outputs and delegated a provisional performance
  goal, recorded below. Resolve the matched-comparison limitation before claiming
  that an additional backend is needed; follow up during DMS-005 if considering MLX.

## Windows CPU and RTX A1000 CUDA verification (2026-10-26)

These runs were executed by the agent on the native Windows device, without
containers, VMs, or remote test environments. The owner subsequently confirmed
Windows verification before requesting the MLX trial. The owner reviewed and
accepted the checkpoint license before download;
the checkpoint SHA-256 matches the test setup above.

| Item | Value |
|---|---|
| OS / CPU / memory | Windows 11 Enterprise x64, build 26200; Intel Core i7-12800H; 68,374,552,576 bytes reported physical memory |
| GPU / driver | NVIDIA RTX A1000 Laptop GPU, 4,096 MiB reported by nvidia-smi; driver 610.60; compute capability 8.6 |
| Toolchain | Rust 1.97.1; CMake 3.27.7; MSVC 19.44.35222; CUDA 12.6.68 |
| CUDA configuration | Release, Ninja, `SD_CUDA=ON`, `SD_METAL=OFF`, `SD_WEBP=OFF`, `SD_WEBM=OFF`, `CMAKE_CUDA_ARCHITECTURES=86` |
| Runtime / workload | Same pinned revision, SD 1.5 hash, prompt, 512x512 dimensions, 20 steps, seed 42, and batched CFG off as the Mac comparison |

Both CPU and CUDA builds produced the native CLI and FFI bridge; the same Rust
release workers drove each build. All 11 harness tests passed on Windows.

| Backend / path | Per-image wall times | Supervisor total |
|---|---|---|
| CPU / CLI | 204.128 s, 201.943 s | 406.109 s |
| CPU / FFI | 283.690 s, 282.157 s | 566.137 s |
| CUDA / CLI | 12.303 s, 11.265 s | 23.606 s |
| CUDA / FFI | 11.124 s, 9.172 s | 20.970 s |

Each trial generated two outputs and passed the controlled worker-kill probe.
All outputs passed the harness's dimensions/nonuniform-content guard. The agent
visually inspected the first CPU output from each path and all four CUDA outputs;
they show a red-and-white kite-like subject, not a blank frame. This is not a
prompt-adherence or release-quality assessment.

CUDA CLI logs explicitly place diffusion, text encoding, and VAE computation on
CUDA0 while auto-fit selects `diffusion=cpu,te=cpu,vae=cpu` parameter storage.
This is GPU computation with host-resident weights streamed as needed, not fully
GPU-resident inference or a CPU-compute fallback. The FFI bridge does not expose
the same placement logs; its CUDA request and GPU activity were verified, but its
exact parameter placement was not independently logged. GPU-wide nvidia-smi samples
approximately one second apart observed peaks of 2,367 MiB for CLI and 2,489 MiB
for FFI, with utilization reaching 100% in both. These are sampled device-wide
observations, not exact per-process peaks or a general 4 GB fit guarantee.

CLI cancellation at 7,000 ms returned supervisor exit 1 in 7.269 s on CUDA;
FFI requested cancellation at 3,000 ms and returned exit 1 in 3.715 s. Both
cancelled during generation and propagated failure without crashing the supervisor.
CPU cancellation also passed (7.237 s CLI, 17.323 s FFI). No real OOM was induced.
The runs were sequential and uncontrolled, with no cache reset; timings demonstrate
feasibility, not a rigorous performance ranking.

Artifacts remain in this worktree's ignored `tmp\` directory:

- CPU build: `dms021-build-windows\bin\Release`; CUDA build:
  `dms021-build-windows-cuda-msvc\bin`.
- CPU images: `dms021-windows-cli{,-2}.png`, `dms021-windows-ffi{,-2}.ppm`.
- CUDA images: `dms021-windows-cuda-cli{,-2}.png`,
  `dms021-windows-cuda-ffi{,-2}.ppm`; FFI PNG previews use `-preview.png`.
- CUDA evidence: `dms021-windows-cuda-*-stdout.log`, corresponding stderr logs
  and `*-gpu.csv` samples, plus `dms021-windows-cuda-results.json`.
- Reproduction helper: `dms021-run-cuda.ps1`; build log:
  `dms021-cuda-msvc-build.log`. This helper is a local test artifact, not product code.

An initial attempt to select MSVC 14.37 failed because that installed directory
contained no compiler/libraries. Explicitly selecting `cl` with the complete
MSVC 14.44 environment built successfully with CUDA 12.6; no unsupported-compiler
override or runtime-source patch was used.

## Native Rust MLX trial (2026-10-27)

The owner requested Rust or C++ options before introducing another implementation
language, raised concerns about candidate maturity, and approved an isolated pinned
build/GPU/image trial. This is feasibility evidence, not adoption of MLX or a
product runtime. Generation uses Rust and native MLX bindings, not Python or Swift
inference. A local Python HTTP/hash-verification helper downloaded the model only.
All testing ran on the current native Mac; no containers, VMs, or remote devices
were used.

### Candidate and build

| Item | Observed value |
|---|---|
| Pipeline | `SceneWorks/mlx-gen` at `45428fa9727c569f3f3723c7343c96b0944f9007` (Apache-2.0) |
| Bindings | `michaeltrefry/mlx-rs` at `38e1cc1730a11b1e40c2c8ecda01606763a12d51`; `pmetal-mlx-rs 0.25.8`, `pmetal-mlx-sys 0.2.4`, MLX 0.31.2 |
| Native environment | Same Apple M3 Max / 48 GB Mac; Xcode 26.6 build 17F113 |
| Compiler | Installed Rust/Cargo 1.93.1 via `+stable`; **not** the candidate's requested Rust 1.96.0 |
| Metal prerequisite | Apple Metal Toolchain 17F109, compiler 32023.883; `MACOSX_DEPLOYMENT_TARGET=26.2` |
| Build/test scope | Locked upstream dependencies; optimized SDXL example; 54 upstream library tests passed, 4 real-weight training tests ignored |

The initial build failed because the Metal compiler component was absent.
`xcrun --find metal` located a launcher but did not prove the compiler was installed.
Downloading Apple's Metal Toolchain installed the OS-managed component and retained
its export under `tmp/dms021-metal-toolchain/`; `xcrun metal --version` then worked
and the unchanged locked candidate built. This is an additional local development
prerequisite, not a new product dependency.

The only candidate-checkout addition is a disposable local Rust example,
`mlx-gen-sdxl/examples/dms021_smoke.rs`. No upstream implementation or dependency
patch was made. It evaluates a GPU matrix multiplication on `Device(gpu, 0)`,
loads SDXL, and generates twice on one model handle. Shape, exactly one returned
image, and nonuniform RGB content are required before saving each output.
The release executable links native Metal/Accelerate frameworks and does not
require a Python inference process.

The 54 upstream tests are separate from DM Studio's 11 worker-spike tests. They do
not include the ignored real-weight training tests or Python-golden end-to-end
parity tests. Public macOS CI and this native trial are positive evidence, not
proof of numerical parity or production reliability. At assessment, mlx-gen had
11 stars and 5 forks; the upstream `oxiglade/mlx-rs` binding project had 383 stars
and 72 forks. mlx-gen depends on a binding fork, so the latter's adoption must not
be presented as mlx-gen's own maturity.

### Model and generation

| Item | Value |
|---|---|
| Model | `stabilityai/stable-diffusion-xl-base-1.0`, revision `462165984030d82259a11f4367a4eed129e94a7b` |
| License | CreativeML Open RAIL++-M; retained as `tmp/dms021-sdxl-base/LICENSE.md`; not bundled with product code |
| Weights | Published fp16 U-Net and both text encoders; published f32 VAE because the candidate warns about fp16 VAE instability |
| Provenance | Selected file sizes and published LFS SHA-256 verified; retained in `tmp/dms021-sdxl-files.json`; no quantization or conversion |
| Workload | 512x512, 20 steps, seed 42, guidance 7, Euler/discrete, empty negative prompt, `"a red paper kite in a blue sky"` |
| Output | `tmp/dms021-mlx-sdxl-1.png`, `tmp/dms021-mlx-sdxl-2.png` |

The downloaded snapshot occupies about 6.6 GiB. The candidate's model loader
prefers fp16 variants for U-Net/text encoders and falls back to the f32 VAE.
This is SDXL, not the SD 1.5 checkpoint used for the earlier worker comparison;
those earlier timings cannot establish an MLX speedup.

| Observation | Result |
|---|---|
| Generation calls, first / second | 10.620 s / 9.226 s |
| Reported model-handle load call | 0.023 s; MLX is lazy, so this is **not** fully evaluated cold-load time |
| Whole process elapsed | 20.52 s |
| Maximum RSS (`/usr/bin/time -l`) | 4,764,041,216 bytes |
| Peak memory footprint (`/usr/bin/time -l`) | 21,563,775,912 bytes; zero swaps |
| Image pixels, both | 512x512, RGB range 0-255, 68,604 distinct colors |
| PNG SHA-256, both | `c82dadc67e53755ca9ef36005efba3825694844b24983a46e3481d522e6e8ec0` |

Both images were visually inspected: a red/pink kite-like paper object against
blue, with a white/red border, rather than a blank or noise-only frame. The repeated
seed produced byte-identical PNGs in these two calls; this is not a general
determinism guarantee. The owner confirmed both generated images look fine on
2026-10-27.

Generation timing includes the evaluated generation/decode call, but excludes PNG
saving; deferred loading/evaluation can be charged to the first call. These are
sequential, uncontrolled runs, not a cold/warm benchmark. Process RSS alone
understates the observed unified-memory footprint; neither metric is a dedicated
GPU-allocation measurement. The test resolution is below SDXL's usual 1024x1024
resolution and does not validate normal-resolution quality or fit.

### Matched sd.cpp comparison limitation

The pinned sd.cpp runtime was given the same physical SDXL component files,
prompt, size, steps, seed, guidance, Euler/discrete settings, and f32 VAE rule.
Directory loading required filename symlinks to the existing fp16 variant files;
no extra multi-gigabyte checkpoint was downloaded. With Metal and batched CFG off,
the directory loader logged `Version: SD 1.x` and rejected missing model metadata
before inference. Explicit `--diffusion-model`, `--clip_l`, `--clip_g`, and `--vae`
paths instead failed with `get sd version from file failed`.

The trial stopped rather than patching upstream, adding another inference stack,
or downloading a second full checkpoint on a disk with roughly 5.4 GiB free.
Logs are `tmp/dms021-sdcpp-sdxl-1.log` and
`tmp/dms021-sdcpp-sdxl-components-1.log`. This is a comparator-format limitation,
not evidence that sd.cpp cannot run SDXL generally. No successful sd.cpp SDXL
generation or speed ratio was obtained. Even a successful comparison would need
sampler/RNG and CFG-batching differences disclosed; identical seeds across engines
do not imply identical pixels.

### Assessment and reproduction boundary

There is now concrete confidence that this pinned Rust MLX pipeline can build and
generate real SDXL images on the specified Mac without Python/Swift inference.
Confidence in it as a product dependency remains limited: small adoption, a
binding fork, unrun parity tests, and untested cancellation/crash isolation,
packaging, other model families, and other hardware. The successful example is
not integrated with DM Studio's supervisor or worker protocol.

Keep the candidate experimental. No new product stack, supported backend, general
performance advantage, or target-attainment claim is selected here. The owner
accepted both images, delegated setting the expectation, and directed moving on.
Conclude this bounded feasibility spike with MLX experimental, not established as
necessary. Linux verification is owner-deferred, not passed.

The agent-defined provisional goal is SDXL base, 1024x1024, 20 steps, batch 1 on
the M3 Max/48 GB baseline: median resident-model generation/decode time at most
30 seconds over five sequential measured runs after one warm-up. Synchronize GPU
completion, exclude model load and PNG saving, and report first-generation and
model-load latency separately. Outputs must be nonblank and visually usable,
without OOM or silent fallback. This is a practical interactive-use goal, not a
benchmark-derived guarantee, formal release gate, or cross-device/model promise.
The existing 512x512 trials do not verify it.

Carry the unverified target and blocked same-weight comparison into DMS-005.
Obtain matched evidence if considering MLX adoption or if the selected baseline
misses the goal; do not make further upstream repair a prerequisite to stack
evaluation. No implementation language or product backend is selected by this
closure. DMS-021's feasibility assessment is complete, recorded in `c047f71`.

Exact local review/build/rerun commands are in
[`../manual-testing.md`](../manual-testing.md#rust-mlx-sdxl-local-trial).
Source, Cargo cache/target, weights, images, download manifests, and logs remain
under ignored `tmp/dms021-*`. The local harness/download helpers are intentionally
untracked: these rerun commands require the retained artifacts on this Mac, not
just a fresh repository clone. Trial findings are committed as documentation;
the local inference harness, weights, and generated artifacts are not committed.

## Retained local artifacts

The owner accepted the corrected macOS results and requested repository-local
artifact storage. The upstream checkout, model checkpoint, generated images, logs,
and Cargo output have moved to the git-ignored `tmp/` directory. The native build
was recreated as `tmp/dms021-build-mac` because CMake caches embed absolute paths;
the original build is retained under
`tmp/archive/dms021-build-mac-original-paths` for inspection, not reuse.
Historical logs retain their original execution paths.

Corrected images are `tmp/dms021-fixed-cli{,-2}.png` and
`tmp/dms021-fixed-ffi{,-2}.ppm`; the model is
`tmp/dms021-sd15.safetensors`. Current build/run commands use these repository-local
locations in the spike README.

## References

- [stable-diffusion.cpp pinned source](https://github.com/leejet/stable-diffusion.cpp/tree/e41fbcf455e0fbb45e08bd535b00d6cba865e921)
- [Upstream Metal batched-CFG/GROUP_NORM defect #2149](https://github.com/leejet/stable-diffusion.cpp/issues/2149)
- [SD 1.5 archive and model card](https://huggingface.co/Comfy-Org/stable-diffusion-v1-5-archive)
- [CreativeML OpenRAIL-M license](https://huggingface.co/spaces/CompVis/stable-diffusion-license)
- [Pinned Rust MLX pipeline](https://github.com/SceneWorks/mlx-gen/tree/45428fa9727c569f3f3723c7343c96b0944f9007)
- [Pinned MLX binding fork](https://github.com/michaeltrefry/mlx-rs/tree/38e1cc1730a11b1e40c2c8ecda01606763a12d51)
- [Pinned SDXL model snapshot and license](https://huggingface.co/stabilityai/stable-diffusion-xl-base-1.0/tree/462165984030d82259a11f4367a4eed129e94a7b)
