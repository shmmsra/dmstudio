# DMS-074 — Windows Vulkan feasibility

**Status**: Research complete (2026-11-05). Recommendation: proceed only to a
separate, owner-approved integration and packaging evaluation (proposed as
DMS-075 if approved). This does not approve Vulkan as a product backend or make
a vendor-neutral support claim.

## Executive POV

The pinned stable-diffusion.cpp/ggml Vulkan backend is viable for the tested
SD 1.5 workload without custom shaders: it generated nonblank images on both
the native NVIDIA RTX A1000 and Intel Iris Xe. On the RTX A1000, the warmed
Vulkan FFI run took 10.294 s versus 8.615 s for CUDA; matched warm outputs were
visually close (31.66 dB PSNR, 0.99016 global SSIM). The first Vulkan generation
was substantially slower because of one-time shader/pipeline work. These are
small, sequential feasibility samples, not a performance guarantee.

This is a **go** for a bounded, approval-gated integration evaluation, not for
shipping or claiming general Vulkan support. Only one NVIDIA device, one Intel
iGPU, one model, and one Windows installation were tested. AMD is unavailable.
The product still builds Windows CUDA and macOS Metal. The test explicitly
selected Vulkan and logged Vulkan compute with CPU-resident model parameters;
it did not establish that every individual operator avoids CPU fallback.
Packaging, device selection UX, broader model coverage, and a complete
redistribution-license inventory remain integration work.

## Scope and test setup

| Item | Value |
|---|---|
| Runtime | stable-diffusion.cpp `e41fbcf455e0fbb45e08bd535b00d6cba865e921`; ggml pin `a5915eb0` |
| OS / CPU / memory | Windows 11 Enterprise x64, build 26200; Intel Core i7-12800H; 68,374,552,576 bytes reported physical memory |
| NVIDIA | RTX A1000 Laptop GPU, 4,096 MiB reported by `nvidia-smi`, driver 610.60, Vulkan API 1.4.341, CUDA 12.6, compute capability 8.6 |
| Intel | Iris Xe Graphics, Intel driver 101.7088, Vulkan API 1.4.323 |
| AMD | No AMD Vulkan device was available; not tested |
| Build | Release, Ninja, MSVC 19.44.35222; `GGML_NATIVE=OFF`, AVX2 enabled; Vulkan build `SD_VULKAN=ON`, `SD_CUDA=OFF`; CUDA comparison `SD_CUDA=ON`, `SD_VULKAN=OFF`, CUDA architecture 86 |
| Vulkan SDK | LunarG Vulkan SDK 1.4.363.0; build-time only |
| Model | SD 1.5 `v1-5-pruned-emaonly.safetensors`; SHA-256 `6ce0161689b3853acaa03779ec93eafe75a02f4ced659bee03f50797806fa2fa`; CreativeML OpenRAIL-M; not redistributed |
| Workload | Same model, prompt, 512x512 dimensions, 20 steps, seed 42, and DMS-021 supervisor harness for Vulkan and CUDA |

All generation ran on the native Windows device. No VM, container, emulator, or
remote GPU was used.

## Upstream and product-path review

The pinned ggml Vulkan backend contains upstream GLSL compute shaders and
operator dispatch for common inference operations, including matrix
multiplication, flash attention, group/RMS normalization, RoPE, convolutions,
row gathering, and quantized dequantization. The build generated the pinned
shader suite with `glslc`; no custom shader was written. Operator availability
does not establish coverage for every shape, model architecture, or checkpoint.
Only SD 1.5 was exercised here; SDXL, FLUX.1, ControlNet, and inpainting are not
validated by this spike.

The backend checks device and compiler capabilities for optional paths such as
FP16 storage/operations, integer dot products, cooperative matrices, and
bfloat16. The NVIDIA device exposes the tested cooperative-matrix and
integer-dot-product extensions; the Intel device exposes FP16 and integer-dot
support but did not report cooperative matrices. These optional features and
their speed depend on the driver, hardware, and shader compiler; Vulkan API
version alone is not a compatibility guarantee. The tested SD 1.5 checkpoint
reported F32 weights. Vulkan flash attention and direct convolution were
automatically enabled in the NVIDIA run.

Vulkan device numbering is local enumeration (`Vulkan0` was Intel and
`Vulkan1` NVIDIA on this machine), not a portable device identity. A product
integration should present a stable hardware identity and selected device,
rather than relying on a saved numeric index.

The product worker currently exposes only Metal and CUDA, and Windows
`make native` remains CUDA. No worker, build, packaging, ADR, or Help changes
were made. The spike uses the existing disposable DMS-021 CLI/FFI harness.

## Build, runtime, and licensing implications

The native Vulkan build required the Vulkan SDK headers/import library,
SPIR-V-Headers, `glslc`, and `glslangValidator`. The installed SDK was
1.4.363.0; its downloaded installer was 303,082,720 bytes. The Vulkan CLI and
bridge binaries were about 79.6 MB and 78.7 MB respectively. The matched CUDA
CLI and bridge were about 242.0 MB and 241.2 MB. These are unstripped spike
artifacts, not product bundle or installed-size measurements.

The Vulkan executable imports `vulkan-1.dll`. A packaged product therefore
needs the Windows Vulkan loader and a vendor driver/ICD; the SDK itself is not a
runtime prerequisite and was not bundled. The device and driver must implement
the required Vulkan features. The SDK license registry describes a collection
of independently licensed open-source components, predominantly MIT or Apache
2.0; it is not one blanket redistribution license. stable-diffusion.cpp and
ggml are MIT-licensed. A release must inventory the exact shipped components
and notices, verify loader/driver deployment assumptions, and measure the
actual product bundle before claiming a packaging win.

## NVIDIA comparison

| Backend / path | CLI generation wall, run 1 / 2 | FFI context load | FFI generation wall, run 1 / 2 | Sampled peak device memory |
|---|---:|---:|---:|---:|
| Vulkan1 / RTX A1000 | 38.389 / 12.888 s | 1.582 s | 36.359 / 10.294 s | 2,334 MiB (CLI and FFI) |
| CUDA0 / RTX A1000 | 13.729 / 11.482 s | 0.285 s | 10.565 / 8.615 s | 2,367 MiB CLI; 2,489 MiB FFI |

The Vulkan CLI's first run sampled for 25.80 s and decoded for 7.45 s; its second
sampled for 10.57 s and decoded for 1.02 s. CUDA CLI sampling was 9.43 / 9.51 s
and decode was 0.83 s per run. Vulkan's first FFI generation also paid
first-use shader/pipeline cost. The next FFI generation was the only warm sample
per path, so the 10.294 s versus 8.615 s result is a single-run comparison, not
a median. CLI warm runs were 12.888 s versus 11.482 s.

The FFI model-load measurements were taken after the model file had already
been read by the CLI tests; disk-cold load was not measured. Runs were
sequential, without resetting OS or driver caches or controlling background
activity. Do not interpret these numbers as a rigorous benchmark.

The matched second CLI outputs (and corresponding FFI PPM outputs) passed the
harness's dimensions/nonuniform-content checks. Visual review showed the same
red-and-white kite subject. Pixel comparison reported MAE 1.707, PSNR 31.66 dB,
global SSIM 0.99016, 44% exact channel values, and maximum channel difference
200. The images are close but not byte-identical; these metrics cover one seed
and are not a general quality guarantee.

One-second `nvidia-smi` sampling observed Vulkan GPU activity up to 100% and
peaks of 2,334 MiB; CUDA also reached 100% and sampled 2,367–2,489 MiB. These
are device-wide samples, not process-isolated VRAM measurements. Vulkan auto-fit
explicitly selected Vulkan1 for DiT, conditioner, and VAE computation while
placing model parameters in CPU RAM because the available GPU budget was about
2.8 GiB. Debug logs showed compute buffers staged on Vulkan1. This is GPU
compute with host-resident weights, not fully GPU-resident inference.

The Vulkan build has CUDA disabled, so CUDA fallback is not possible in that
binary. The CLI logs explicitly name Vulkan1 compute and CPU parameter
placement. The CPU backend is also initialized for host-side work. Per-operator
CPU fallback was not conclusively traced; the high-level logs do not establish
that unsupported operators can never run on CPU. Product integration must add
clear diagnostics and define an explicit fallback policy rather than making a
zero-CPU-fallback claim from these tests.

## Intel evidence

The FFI harness explicitly selected `vulkan0` (Intel Iris Xe) and completed one
512x512, 20-step SD 1.5 generation. Context load took 3.277 s and generation
took 90.489 s. The output passed dimensions/nonuniform-content checks, and
progress callbacks reported sampling steps 1–20. The preview was visually
nonblank. This verifies one Intel iGPU/driver combination only; it is not an
Intel-wide support or performance claim and was not compared against Intel
CUDA.

No AMD hardware was available. AMD evidence remains pending; do not make an
AMD or general vendor-neutral support claim. The project owner must identify a
native AMD device and test owner before any such claim.

## Reliability and limitations

- Both NVIDIA CLI and FFI paths generated two images and passed the controlled
  worker-kill probe (`crash probe: parent survived`).
- Vulkan CLI cancellation after 7,000 ms and FFI cancellation after 3,000 ms
  returned supervisor exit code 1 with an explicit worker failure; the
  supervisor remained alive.
- FFI progress callbacks were observed during model loading, sampling, and VAE
  decode. The CLI also emitted per-step progress.
- The Intel FFI run generated successfully with progress reporting and a
  controlled crash probe.
- A blank-output guard is not a prompt-adherence or release-quality test.
  Windows app integration, more seeds, additional model families, larger
  resolutions, low-memory fit, concurrent GPU activity, driver upgrades, and
  AMD are untested.

## Recommendation and proposed exit criteria

**Go** to a separate approval-gated integration and packaging evaluation
(proposed as DMS-075 if approved), constrained to upstream Vulkan and an
owner-approved support matrix. Keep current Windows CUDA and macOS Metal
behavior unchanged. Do not advertise broad Vulkan, Intel, AMD, or model-family
support from this spike.

Proposed measurable gates for DMS-075 (not yet owner-approved):

1. The owner approves exact Windows GPU/driver and model combinations under
   DMS-020; each combination has a named native test owner. AMD stays excluded
   until a native AMD run passes.
2. Production diagnostics report the selected backend, stable device identity,
   driver/API, parameter placement, and any CPU compute fallback. No silent
   CUDA substitution; CPU compute fallback must be either ruled out for the
   approved matrix or explicitly surfaced and approved.
3. For each approved combination, run at least five fixed-seed generations
   through the production worker. All must pass dimensions and nonuniform
   content checks, and reviewed outputs must meet an owner-approved quality
   threshold. Repeatable warm latency and memory measurements must be recorded.
4. On the NVIDIA baseline, collect five warm matched Vulkan/CUDA runs. A
   provisional target is Vulkan median generation no slower than 1.25x CUDA;
   this threshold requires owner approval and does not apply to other vendors.
5. Exercise progress, cancellation, worker-crash recovery, low-memory fit, and
   package installation on each approved target. Verify the Vulkan loader and
   driver/ICD requirements, complete the per-component license inventory, and
   record actual package size before any release decision.
6. Only after support is approved, update ADR-029, offline Help, build/release
   documentation, and the product support matrix. Keep the existing CUDA and
   Metal paths intact.

See the [native Windows runbook](../manual-testing.md#dms-074-windows-vulkan-feasibility-spike).
Retained build and run evidence is in ignored `tmp\dms074`,
`tmp\dms074-cuda`, and `tmp\dms074-vulkan` directories. The SD 1.5 checkpoint
is in `tmp\dms021-sd15.safetensors`; it is not a product asset.
