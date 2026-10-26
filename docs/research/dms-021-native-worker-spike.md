# DMS-021 — Native worker spike

**Status**: Metal blank-output workaround verified locally and accepted by the owner.
The owner reported blank white
images from both worker paths. Pixel inspection confirmed that all RGB samples in the
four manual outputs and the earlier "verified" FFI outputs are 255. File format,
dimensions, and exit status were checked previously, but image content was not; the
earlier successful-generation claim is withdrawn. With batched CFG explicitly disabled,
both worker paths now generate nonblank images on Metal, with pixel checks and visual
inspection. The worker-kill probe passed.
Windows/Linux manual verification and an MLX assessment remain outstanding.
DMS-021 stays open.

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

- Build and run the harness on Windows and Linux with CPU or Vulkan, as required by
  DMS-021, through human manual verification on those devices. Agents test only on the
  current native device, without containers or VMs. The reproducible steps are in
  [`../../spikes/dms-021/README.md`](../../spikes/dms-021/README.md).
- Decide whether a meaningful MLX comparison is required after establishing the
  performance threshold for “acceptable.”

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
