# DMS-062 — SD 1.5 generation-speed investigation

**Status**: The owner verified the original investigation and confirmed the
batched-CFG fix "seems fine" on native macOS (2026-11-04). DMS-062 acceptance
is complete. Follow-up profiling confirmed a remaining speed gap but did not
identify its individual GPU-kernel causes; further profiling is paused and
would be separate follow-up work.

## Result and limitations

Before the batched-CFG fix, on the measured M3 Max, five warm DM Studio
worker requests had a median of
**21.514 s**, compared with **9.337 s** for the ComfyUI backend/API workflow
included with Stability Matrix. These are deliberately **not** claimed to be
identical UI-to-UI timings: the DM Studio worker measurement excludes desktop
IPC, React, and PNG saving, while the ComfyUI measurement includes API/client
and PNG save-node time but excludes the Stability Matrix and ComfyUI frontends.
The owner's earlier approximate 22 s versus 12 s was a UI observation with
different timing boundaries.

The measured warm DM Studio sampling stage was 19.310 s median versus 9.040 s
for ComfyUI's sampler node. Decode was 2.200 s versus 0.187 s. These stage
boundaries and implementations differ, but they localize the observed gap to
the native inference paths rather than establishing UI or PNG saving as its
cause. The measurements do **not** identify a specific slow kernel or establish
why either inference path differs.

ComfyUI normally batched the conditional and unconditional CFG branches. A
same-backend diagnostic forced them into separate calls; its sampler median
increased from 9.021 to 9.701 s, about 0.680 s. This does not quantify the
effect of batching in stable-diffusion.cpp and cannot explain the entire
cross-engine sampling gap. These measurements used DM Studio with batched CFG
off, because the pinned runtime's Metal group-normalization path produced
blank images with it on; see [DMS-021](dms-021-native-worker-spike.md#blank-output-investigation-on-the-current-mac).

## Batched-CFG fix

A DMS-052-era experiment patched that kernel but never recorded its timing.
Re-measured here, it is the largest single gain found.

**The bug** ([upstream #2149](https://github.com/leejet/stable-diffusion.cpp/issues/2149)):
the Metal `GROUP_NORM` kernel dispatched one threadgroup per group and ignored
the batch dimension. With batched CFG, the prompt and negative-prompt branches
share one batch of two, so the second item was never normalized and the image
came out white.

**The fix**: [`patches/ggml/0001-metal-group-norm-batch.patch`](../../patches/ggml/0001-metal-group-norm-batch.patch)
dispatches one threadgroup per (group, batch item) and offsets each into its
own item. `make native` applies it to a copy of ggml in `target/native/ggml-src` (refreshed only when the pin or a patch changes), so the submodule stays clean.
The bridge enables batched CFG on Metal only; CUDA stays off until verified on
Windows. The execution policy now names this (`batched-cfg-metal`).

**Build pitfall**: ggml embeds Metal kernels with `.incbin`. Neither CMake nor
sccache tracks that file, so a cached build silently kept the unpatched kernel
and still produced white images. `make native` now configures
`-DGGML_CCACHE=OFF` and rebuilds the embed objects on every Metal build.

**Measured** (same machine, model, seed 111237196, 512×512, DPM++ 2M Karras,
CFG 8, flash attention on, one load then generations):

| Build | Batched CFG | Steps | Sampling | Total |
|---|---|---:|---:|---:|
| DMS-052 experiment, run 1 / 2 | off | 30 | 20.95 / 19.63 s | 23.70 / 21.88 s |
| DMS-052 experiment, run 1 / 2 | on | 30 | 15.00 / 13.53 s | 17.64 / 15.73 s |
| Production bridge (cold, includes load) | off | 20 | — | 26.60 s |
| Production bridge (cold, includes load) | on | 20 | — | 17.43 s |

About 6 s less sampling at 30 steps. On the production build, batched and
unbatched images were **byte-identical** for the same seed, both with a
negative prompt and with none. The ignored native smoke tests (generation,
sampling overrides with previews, flash-attention determinism, failed-load
recovery) pass with the patched bridge; `native_source_has_the_metal_group_norm_batch_patch`
fails if the patch is missing.

The remaining gap to ComfyUI is still mainly sampling and decode in the native
Metal paths; kernel-level profiling is the next step if more speed is needed.

## Post-fix comparison: the remaining gap

On 2026-11-03, after the Metal fix, the owner reported approximately
**17–18 s in DM Studio versus 10–11 s in Stability Matrix**, and observed
that each DM Studio sampling step appeared slower. These are desktop UI
observations, not identical instrumented timing boundaries.

A separate warm comparison used the same checkpoint hash, fixed prompt,
negative prompt, seed, 512×512 size, 30 steps, CFG 8, DPM++ 2M / Karras,
and previews described below. DM Studio used the patched Metal bridge with
batched CFG and flash attention enabled. ComfyUI used its MPS backend and
normal batched CFG. The worker and ComfyUI processes each had a cold request
and a warm-up, followed by five and three measured warm requests,
respectively. The rows below are aligned for readability, not paired trials.

| Warm run | Worker request | Worker sampling | Worker decode | ComfyUI API | ComfyUI sampler | ComfyUI decode |
|---|---:|---:|---:|---:|---:|---:|
| 1 | 15.839 s | 13.600 s | 2.230 s | 9.527 s | 9.230 s | 0.190 s |
| 2 | 15.865 s | 13.650 s | 2.210 s | 9.412 s | 9.203 s | 0.195 s |
| 3 | 16.272 s | 13.900 s | 2.360 s | 9.523 s | 9.213 s | 0.197 s |
| 4 | 15.847 s | 13.630 s | 2.210 s | — | — | — |
| 5 | 15.843 s | 13.620 s | 2.210 s | — | — | — |
| Median | **15.847 s** | **13.630 s** | **2.210 s** | **9.523 s** | **9.213 s** | **0.195 s** |

The cold requests were 17.300 s for the worker and 10.467 s for the
ComfyUI API; neither is a disk-cache-cold measurement. Worker stage times
come from native logs rounded to 0.01 s. ComfyUI node times include node and
event overhead. The worker request includes worker-protocol IPC, but excludes
the desktop UI, desktop IPC, and PNG saving; the ComfyUI API total **includes
the save node**, but excludes both graphical frontends. The two totals are
therefore not UI-to-UI comparisons. The differences between the stage
medians are about 4.42 s for sampling and 2.02 s for decode; these are not
independently controlled causal effects.

The post-fix worker evidence records original source commit `1ff75e2`
(rewritten equivalent `1127266`), runtime
`e41fbcf455e0fbb45e08bd535b00d6cba865e921`, bridge SHA-256
`57f6270e769989720da05e56208898a41ec3352aca82659b348adddf7eb0ea9b`,
and worker SHA-256
`cd62c8afaed8086ac78989496561b75367a1d3d0bd49b60deb8de7d68ba456db`.
The original pre-fix hashes and results below are a separate measurement.
The runs were sequential on one battery-powered device, not a randomized
performance study; background activity and power or thermal changes can
affect the result.

Local evidence for this comparison is in the ignored
`tmp/dms062-performance/1793688091392917000-73637/worker-profile.json`,
`tmp/dms062-batched/postpatch-worker-profile.log`,
`tmp/dms062-batched/postpatch-comfy-profile.log`, and
`tmp/dms062-batched/postpatch-findings.json`. The last file records the
workload and controls; the ComfyUI timing log does not independently record
all workflow settings. In particular,
`tmp/dms062-batched/comfy-output/comfy-profile-normal.json` is a later
**10-step operator probe**, not the 30-step timing series; do not use it as
the raw post-fix comparison. These files are local, untracked, and may not
be present in a different checkout.

## Metal System Trace comparison

The owner recorded two DM Studio captures and one Stability Matrix/ComfyUI
capture using Instruments 26.6 on the same M3 Max. The owner was asked to
use the same workload as above; the trace files do not themselves establish
the checkpoint, seed, settings, or warm state. Each row is one instrumented
run, not a repeated or simultaneous comparison. The table filters GPU
compute intervals by the relevant process and reports the first-to-last
interval window, the union of its recorded intervals, and the remaining
gaps within that window. The analysis used `xcrun xctrace export` on the
`metal-gpu-intervals` and related command-buffer and encoder tables,
resolving XML references before filtering by process. Earlier
agent-initiated trace attempts failed to finalize and are excluded; their
incomplete multi-gigabyte capture directories were removed.

| Capture | Process | Compute window | Recorded compute intervals | Gaps inside window |
|---|---|---:|---:|---:|
| DM Studio run 1 | `dmstudio-inference-worker` | 15.676 s | 15.520 s | 0.157 s |
| Stability Matrix run 1 | ComfyUI `python3.12` | 9.438 s | 9.185 s | 0.253 s |
| DM Studio run 2 | `dmstudio-inference-worker` | 15.628 s | 15.471 s | 0.157 s |

The gap is present inside the recorded GPU compute intervals, rather than
being explained by long gaps between them. An interval can still include
stalls, memory waits, and other dependencies: this is **not** a measurement
of GPU-core utilization, arithmetic throughput, memory bandwidth, or all
CPU/UI overhead. Instrumentation may also change timing.

Both DM Studio captures show 30 repeated pairs of encoder groups, consistent
with—but not explicitly labelled as—the requested 30 sampling steps. In run
1 those 60 groups total 13.365 s; the two groups in each pair have median
durations of approximately 54 ms and 391 ms. In run 2 they total 13.322 s,
with medians of 53.69 ms and 390.20 ms. The two final groups total 2.155 s
and 2.148 s respectively, consistent with the earlier logged VAE decode but
not labelled as VAE work in the trace.

Run 1 recorded 62 DM Studio command buffers with 62 encoders, versus 1,619
ComfyUI command buffers with 2,130 encoders. A command buffer or encoder can
contain many GPU dispatches; these counts do not rank kernels or imply that
the application with fewer buffers does less GPU work. A separate sample of
the standalone native benchmark found its main thread waiting in Metal's
`waitUntilCompleted` in 4,244 of 4,276 samples. That is a CPU call-stack
observation, not a GPU utilization measurement.

### Shader timeline limitation

Shader Timeline was disabled in the original DM Studio and ComfyUI captures.
The owner enabled it for DM Studio run 2. Instruments then reported:

> GPU Service reported error: Selected counter profile is not supported on target device

The exported shader-timeline, GPU-shader-interval, and shader-sample tables
contain zero rows across all processes. The warning is consistent with the
missing samples, but does not establish that every Instruments or Metal
profiling mode is unsupported. No individual shader timing or
convolution-versus-attention attribution can be obtained from these
exports. The shader list contains compiled or registered names, including
`kernel_im2col_f16`, `kernel_mul_mm_f32_f32`, `kernel_group_norm_f32`, and
flash-attention variants; it does not establish their execution time or
even that every listed variant ran.

A subsequent public Metal API query returned the `timestamp` counter set,
supported stage-boundary sampling, and no dispatch-boundary sampling on the
current device. This is separate from Instruments' private counter profiles
and does not prove which of those profiles the device or OS supports. No
Metal command-buffer errors were recorded in the second trace.

The original trace bundles are the owner's local
`dm-studio--run-1.trace`, `stability-matrix--run-1.trace`, and
`dm-studio--run-2.trace` files; they are not checked into the repository.
The trace indexes, selected XML exports, and a compact analysis are under
ignored `tmp/dms062-metal-trace/`. They may contain local paths and process
details and are not portable to another machine unless deliberately retained.

## Observed implementation differences and controls

- The inspected native UNet graph used predominantly FP32 intermediate
  outputs: 1,246 of 1,384 logged encoded-node outputs were FP32, even
  though the checkpoint weights were FP16. Some convolution patch buffers
  and attention casts were FP16. The inspected ComfyUI UNet convolution,
  linear, normalization, and attention operations used FP16 outputs on
  MPS. These are observations of particular graphs, not proof of the time
  attributable to precision or of uniform precision throughout either app.
- The native convolution graph materialized an `im2col` patch buffer and
  used matrix multiplication and output rearrangement; ComfyUI dispatched
  `aten.conv2d` on MPS. An observed UNet had 98 convolution operations in
  each graph. Graph/operator counts are not GPU dispatch counts or timings.
  ComfyUI's compiled shader list includes MPS convolution and Winograd
  variants, but that list alone does not establish which ran.
- ComfyUI's separately observed default VAE was BF16 on MPS despite
  `--force-fp16`. A separate FP16-VAE control measured about 180 ms decode
  versus 187 ms with default BF16. That precision switch alone did not
  explain the roughly 2 s cross-engine decode difference.
- A separate native benchmark using a longer prompt measured 13.53 s warm
  sampling with projection previews and 13.48 s without them. Its preview
  callback did not write files, unlike the worker. This one-run-per-mode
  control is not statistically conclusive and does not measure preview
  file, worker IPC, or UI overhead.
- Forcing the existing ggml direct-convolution mode was substantially
  worse: its first sampling and decode measurements were 127.83 s and
  13.72 s. Further repetitions were stopped. This is not a suitable
  performance switch based on that observation.

These differences are leads, not a proven ranking of bottlenecks. Python in
the ComfyUI stack orchestrates native PyTorch/MPS GPU work; using C++ on the
host does not by itself guarantee faster Metal kernels.

The local ignored `tmp/dms062-batched/` directory retains
`native-op-graph.log`, `comfy-unet-ops.json`, `conv-off-121914.log`,
`conv-on-121947.log`, `previews-off.log`, `native-cpu-profile.log`, and
`native-cpu.sample.txt` for these observations and controls.

## Debug versus release builds

Debug/release differences can affect host-side work, previews, IPC, image
conversion, saving, and UI responsiveness. They are worth measuring, but
the evidence does not establish them as the cause of the remaining gap.

- Both owner DM Studio traces identify the desktop and worker executables
  under `target/debug/`. `make native` invokes `cargo build` without
  `--release`, so its worker normally uses Cargo's dev profile; the
  checked-in workspace only overrides `sha2` to `opt-level = 3`. The
  environment used for the historical Rust builds was not retained, so
  profile overrides cannot be ruled out.
- The **native inference bridge is a separate build**: `make native`
  configures CMake with `CMAKE_BUILD_TYPE=Release`. The recorded post-fix
  worker profile used the bridge hash above, which matches the local bridge
  inspected afterward. Its CMake cache specifies `-O3 -DNDEBUG`; generated
  flags and compilation records show those flags for the bridge,
  stable-diffusion.cpp, and the ggml Metal host implementation. This is not
  an unoptimized C++ debug build.
- Metal shader source is compiled separately by the Metal runtime. The
  host C/C++ `-O3` flag is not evidence that every shader is optimally
  compiled or that its arithmetic runs in FP16.
- The traces record the debug worker path, but run 2's library-load export
  did not identify a bridge path. The app normally selects the development
  bridge above; `DMS_SD_BRIDGE` can override it, so the exact library used
  in the owner trace is not independently established by that trace alone.
- A separate standalone C++ benchmark, without the Rust worker, recorded
  13.56 s of warm sampling and spent most of its sampled main-thread time
  waiting for Metal. Its prompt and preview handling differ from the matched
  worker measurement, so this is supporting evidence, **not** a controlled
  debug-versus-release A/B test.

No release-worker A/B measurement was run. A release build could reduce
some host or desktop overhead; the existing results make a Rust debug build
unlikely to be the sole explanation, but do not rule out or quantify its
contribution.

## Handoff and next useful measurements

The branch at this handoff is `dms-062-batched-cfg`; the Metal fix and
clean-submodule build integration were committed as `6aca2bb` and `1127266`.
Owner verification of the fix remains pending. No new optimization is
proposed or implemented by the follow-up profiling.

1. If testing build-mode effects, compare warm debug and release **workers**
   on the same model, bridge hash, settings, preview policy, and machine
   conditions. Use a warm-up and repeated, preferably interleaved runs;
   record sampling, decode, worker wall time, output hashes, and the
   executable/bridge hashes separately. The existing ignored worker profile
   can be run with Cargo's normal test profile and with
   `cargo test --release`; the latter also changes the test harness profile,
   so use the same supervisor/harness with separately selected workers if
   isolating only the worker is important. A release desktop and PNG-save
   comparison is a separate UI/end-to-end question.
2. To identify kernel families, investigate a targeted
   [Xcode Metal GPU capture and replay](https://developer.apple.com/documentation/xcode/capturing-a-metal-workload-in-xcode).
   It has not been tried here and may encounter the same counter limitation.
   The pinned ggml `GGML_METAL_CAPTURE_COMPUTE` path writes to `/tmp` by
   default; the repository requires local test evidence under its ignored
   `tmp/`, so do not use that path unchanged. GPU captures can be large and
   can contain model data; check space and handle them as local evidence.
3. If a candidate optimization emerges, compare convolution, attention,
   activation precision, and VAE work separately instead of assuming one
   cause. Preserve the existing fixed-seed, nonblank, preview, and parity
   checks; keep CUDA behavior unchanged unless separately verified.

## Device, provenance, and workload

The values in this section and the pre-fix timing series below describe the
original baseline; the post-fix worker hashes and results are recorded above.

| Item | Recorded value |
|---|---|
| Device | Apple M3 Max, 48 GiB unified memory; macOS 26.6.2 build 25G83 |
| Power | Battery power; 73% at the guarded worker repeat, 69% at the initial ComfyUI comparison, approximately 61% during the VAE control, and 50% to 41% during the later reproduction check |
| DM Studio | Workspace version 0.1.0; original source HEAD `5d29ef90f5b81f856ef6c404088d7e025f5957b3` (rewritten equivalent `c1f8cc7e15ab1d7a993c0b36ff732c6692883289`) with test-only changes; Rust 1.93.1 |
| Native runtime | stable-diffusion.cpp `e41fbcf455e0fbb45e08bd535b00d6cba865e921`, Metal; release-built native bridge and debug worker |
| Bridge SHA-256 | `50a7cbf4236a8dc819d88b28a101a2dfa2dde5b9e0301cddbe154bba1c42b93c` |
| Worker SHA-256 | `31803df127d52fa72b636ca046fa2ff4c6a5e09256b82a7cc85b46862f420629` |
| Comparison | Stability Matrix 2.16.5's ComfyUI 0.42.1, commit `63be2f9b82ad0dac88a7ceaa28a9cf3154125a18`; Python 3.12.14, PyTorch 2.14.1, MPS |
| Model | The same `nsfw_v10.safetensors` bytes in both applications; SHA-256 `addc3ac90824def0cb18f18ea965c422d17d69e9c6b08686064077ee3d276a35` |
| Request | `a red paper kite in a blue sky`; negative `blurry, low quality`; seed 111237196; 512×512; 30 steps; CFG 8; DPM++ 2M, Karras; batch one |
| Previews | DM Studio projection callback each step; ComfyUI `--preview-method auto`, which selects latent-to-RGB for this SD 1.5 model |

The ComfyUI process was launched separately with the existing package and
`--use-pytorch-cross-attention --force-fp16 --disable-xformers`, matching the
observed user-server flags. Only a temporary identity-latent node was enabled
for the baseline. Its changing token invalidated the sampler cache without
changing the latent or seed. The existing user server was not modified; its
queue monitor observed no running or pending jobs during the measurements.
This is not proof that the rest of the machine had no background activity.
`caffeinate -i` was used during the guarded worker and ComfyUI runs.

The checkpoint contains FP16 weights. DM Studio reported FP16 weights for the
text encoder, diffusion model, and VAE, with components on Metal. ComfyUI
reported an FP16 diffusion model on MPS, an FP16 text encoder on CPU, and a
BF16 VAE on MPS despite `--force-fp16`. These are weight/device and reported
VAE settings, not proof that every intermediate operation has the same
precision. The two attention implementations, preview encodings and delivery,
samplers, model loading, caching, and kernel schedules also differ.

## Timing boundaries and results

The worker clock begins immediately before sending a generation request to an
already-started worker and stops on its matching completion event. The first
request creates the model context; later requests reuse it. Sampling, text,
VAE, and nested tensor-load times come from native runtime log messages rounded
to 0.01 s. The ignored test verifies flash attention is requested `on`, rejects
a logged auto-probe, checks warm reuse, and rejects stage totals or elapsed
clocks that are inconsistent with the worker request. Flash kernels were
loaded in the cold native log; this does not prove that every attention
operation used them, since the runtime can fall back for unsupported shapes.

The ComfyUI clock begins before POSTing a workflow and stops at its matching
WebSocket execution-complete event. Node durations are intervals between
successive `executing` events, including node and event overhead; the sampler
node also includes its preview callbacks. Cold starts refer to a fresh worker
or fresh ComfyUI process/model context, **not** a cleared filesystem cache,
GPU shader cache, OS boot, or frontend launch. One warm-up is excluded from
the five warm samples.

| Run | Worker request ms | Worker text / sampling / decode ms | ComfyUI API ms | ComfyUI sampler / decode / save ms |
|---|---:|---|---:|---|
| Cold | 23,017 | 240 / 20,060 / 2,530 | 10,629.53 | 9,487.03 / 287.79 / 125.58 |
| Warm-up | 21,475 | 0 / 19,260 / 2,200 | 9,173.68 | 8,972.58 / 186.41 / 12.86 |
| Warm 1 | 21,514 | 0 / 19,310 / 2,200 | 9,341.55 | 9,040.00 / 186.69 / 112.73 |
| Warm 2 | 21,465 | 0 / 19,260 / 2,200 | 9,225.70 | 9,024.94 / 185.24 / 13.83 |
| Warm 3 | 21,522 | 0 / 19,320 / 2,200 | 9,336.65 | 9,034.97 / 186.34 / 113.52 |
| Warm 4 | 21,502 | 0 / 19,290 / 2,210 | 9,280.67 | 9,071.92 / 192.76 / 14.18 |
| Warm 5 | 21,517 | 0 / 19,310 / 2,200 | 9,591.35 | 9,279.11 / 199.30 / 110.63 |
| Warm median | 21,514 | 0 / 19,310 / 2,200 | 9,336.65 | 9,040.00 / 186.69 / 110.63 |

The cold worker request exceeded the warm median by 1.503 s, but that
difference is not a direct measurement of model load alone. Its log reported
three tensor loads of 0.200, 0.610, and 0.210 s, nested inside the reported
text, sampling, and decode stages; do not add them to those stages. The
ComfyUI cold checkpoint-loader node took 653.25 ms, with 35.87 and 30.22 ms
for the two text-encoding nodes; further lazy device loads occurred inside
subsequent nodes. Warm ComfyUI runs reused the loader and both text nodes.

For a separate context-creation proxy, three direct bridge creations after the
worker run took 865, 47, and 47 ms. In a later paired direct-bridge check, a
fresh context took 934 ms; generating with that **same** context logged lazy
tensor loads of 210, 620, and 210 ms. The disjoint context and logged
tensor-load components therefore total 1,974 ms. The direct generation took
22,921 ms and produced the same fixed-seed PPM bytes as the worker; two
subsequent context creations took 45 and 46 ms. This paired test excludes
dynamic-library and worker startup and any unlogged preparation, reused warm
system caches, and does not claim a complete disk-cold model-load total.
Its named lazy-load intervals are already included in the generation stages,
so do not add them to generation wall time.

An integrated repeat at 55% battery recorded a 22,567 ms cold worker request
and five warm requests with a 21,484 ms median (21,470–21,555 ms). Its paired
direct context took 887 ms and logged the same 210, 620, and 210 ms tensor
loads: 1,927 ms of measured load components. The direct generation took
22,644 ms and matched the worker's fixed-seed output. This repeat is a
separate series, not an additional sample in the primary table above.

On 2026-11-03, the owner repeated the worker profile: the cold request took
23,630 ms and the warm median was 21,456 ms (21,413–21,520 ms). The paired
direct context took 896 ms and logged 210, 1,420, and 210 ms tensor loads,
for 2,736 ms of measured load components. The agent ran the PNG-save test
using this run's worker output; its five debug-build saves took
409.52–418.01 ms, median 413.78 ms. The owner also generated twice in the
desktop app, reported approximately 22 s per generation, and confirmed both
images were matching, nonblank, and had previews. The UI timing boundary,
power conditions, and other workload were not recorded for this repeat; it
is not part of the primary controlled comparison.

Separately, five calls to the desktop core's actual
metadata-bearing PPM-to-PNG save path took 369.49–375.49 ms, median 371.12 ms.
This used a debug test build, excludes metadata construction, UI and IPC,
and must not be treated as production-release or directly comparable
ComfyUI save latency.

The first exploratory worker series contained one impossible 1,483,900 ms
runtime sampling value within a 22,028 ms monotonic request. Its cause was not
established. It is excluded from the comparison; the guarded series above was
repeated with sleep prevention and explicit bounds and clock checks. The
separate PNG timing used a valid generated image from the earlier series.

## Controlled diagnostic comparisons

The ComfyUI batching experiment used the same loaded checkpoint, seed, prompt,
sampler, previews, and default BF16 VAE. A temporary model wrapper logged
batch size 2 for the normal CFG call. For the split case, a temporary
`sampler_calc_cond_batch_function` ran each conditioning branch separately;
the wrapper logged batch size 1. Each condition had one warm-up and five
measured warm runs, in normal-then-split order.

| ComfyUI diagnostic | Sampler median ms | Range ms | API median ms |
|---|---:|---:|---:|
| Observed normal CFG batching | 9,021.47 | 9,009.60–9,106.15 | 9,285.21 |
| Split CFG branches | 9,701.15 | 9,665.13–9,754.29 | 10,006.04 |

The wrapper is a diagnostic of PyTorch/ComfyUI, not a patched
stable-diffusion.cpp runtime. Each mode reproduced its own fixed-seed image,
but their pixels were not identical. The unrandomized order and a single
device limit the inference. A later sequential reproduction check showed
substantial drift: the observed and split sampler medians were 9.486 and
12.100 s, and the five split samples rose from 10.964 to 13.028 s. The cause
was not measured. Neither comparison establishes a robust causal effect or
general expected speedup.

An additional fresh ComfyUI process with `--fp16-vae` reported an FP16 VAE
on MPS and a warm decode median of 180.28 ms (178.99–182.18 ms), compared
with 186.69 ms (185.24–199.30 ms) for its default BF16 VAE. All seven
FP16-control requests delivered 30 binary preview frames, generated
nonblank fixed-seed outputs, and reused cached checkpoint/text nodes after
the cold request. This control does not make all other operations or the two
VAE implementations equivalent; the measured difference is too small to
attribute the cross-engine decode gap to the reported BF16/FP16 choice alone.

Within each main series, fixed-seed outputs were byte-identical across worker
runs and pixel-identical across ComfyUI runs; both were nonblank and one
output from each was visually inspected. Cross-engine pixels were not
identical. This is not a substitute for the existing calibrated parity suite
or a general quality guarantee.

Local evidence is retained under ignored `tmp/dms062-performance/`,
`tmp/dms062-comfy/`, `tmp/dms062-comfy-fp16/`, and
`tmp/dms062-doc-validation/`. Test evidence may contain the neutral prompt
and local model or output paths; review it before sharing. Production
diagnostics retain their existing privacy rules.

## Reproduce the worker and PNG measurements

On the current native macOS device, install the project's documented build
prerequisites and use a local licensed SD 1.5 checkpoint. The exact numerical
comparison above requires the recorded checkpoint hash. Keep other generation
jobs idle and do not let the machine sleep.

```bash
# Repository root. Replace the model path with an absolute local path.
export DMS_SD_MODEL="/absolute/path/to/nsfw_v10.safetensors"
make native
export DMS_SD_BRIDGE="$PWD/target/native/bin/libdmstudio-sdcpp-bridge.dylib"
shasum -a 256 "$DMS_SD_MODEL" "$DMS_SD_BRIDGE"
caffeinate -i cargo test -p dmstudio-inference-worker --test native_smoke \
  profiles_cold_and_warm_native_worker_generation --locked -- \
  --ignored --nocapture --test-threads=1
```

The test prints `DMS062 evidence=<directory>`, one cold result, a warm-up,
five warm results, and a separate direct-bridge generation with
`context_creation_ms` and `model_load_components_ms`. It writes the JSON and
logs in that new ignored directory. To measure PNG saving, substitute that
printed directory in this command:

```bash
export DMS062_PPM="/absolute/path/to/printed-evidence-directory/warm-1.ppm"
cargo test -p dmstudio --lib profiles_metadata_bearing_png_save --locked -- \
  --ignored --nocapture --test-threads=1
```

This tests the worker and desktop core, not the native desktop's Tauri/React
path. See the [owner walkthrough](../manual-testing.md#dms-062-generation-speed-investigation).

## Reproduce the ComfyUI API comparison

Use the installed ComfyUI package and its existing Python environment, not a
new environment or an edited package. The following creates a fresh isolated
server, checkpoint symlink, identity node, and outputs entirely under
repository-local `tmp/`; it does not stop or change an existing user server.
Choose an unused localhost port if 18188 is occupied. These commands target
the ComfyUI version recorded above; its API or CLI may change in later
versions.

In the first terminal, from the repository root:

```bash
# Replace both paths; DMS_SD_MODEL must be an absolute path.
export COMFYUI_ROOT="/absolute/path/to/Packages/ComfyUI"
export DMS_SD_MODEL="/absolute/path/to/nsfw_v10.safetensors"
mkdir -p tmp
export DMS062_ROOT="$(mktemp -d "$PWD/tmp/dms062-comfy.XXXXXX")"
mkdir -p "$DMS062_ROOT/base/custom_nodes/dms062_benchmark" \
  "$DMS062_ROOT/base/models/checkpoints" "$DMS062_ROOT/base/temp" \
  "$DMS062_ROOT/base/input" "$DMS062_ROOT/base/previews" \
  "$DMS062_ROOT/base/user" "$DMS062_ROOT/base/cache" "$DMS062_ROOT/output"
ln -s "$DMS_SD_MODEL" "$DMS062_ROOT/base/models/checkpoints/dms062.safetensors"
cat > "$DMS062_ROOT/base/custom_nodes/dms062_benchmark/__init__.py" <<'PY'
import comfy.samplers


class Dms062LatentIdentity:
    @classmethod
    def INPUT_TYPES(cls):
        return {"required": {
            "samples": ("LATENT",), "run_token": ("STRING", {"default": ""})
        }}

    RETURN_TYPES = ("LATENT",)
    FUNCTION = "identity"
    CATEGORY = "dms062"

    def identity(self, samples, run_token):
        if not isinstance(run_token, str):
            raise TypeError("run token must be a string")
        return (samples,)


class Dms062CfgProbe:
    @classmethod
    def INPUT_TYPES(cls):
        return {"required": {
            "model": ("MODEL",), "mode": (["observed", "split"],)
        }}

    RETURN_TYPES = ("MODEL",)
    FUNCTION = "configure"
    CATEGORY = "dms062"

    def configure(self, model, mode):
        wrapped = model.clone()
        calls = 0

        def observe(unet, arguments):
            nonlocal calls
            calls += 1
            if calls <= 4:
                print(
                    f"DMS062_CFG mode={mode} input_batch={arguments['input'].shape[0]} "
                    f"conditions={arguments['cond_or_uncond']}",
                    flush=True,
                )
            return unet(arguments["input"], arguments["timestep"], **arguments["c"])

        wrapped.set_model_unet_function_wrapper(observe)
        if mode == "split":
            def calculate_separately(arguments):
                result = []
                for condition in arguments["conds"]:
                    result.extend(comfy.samplers.calc_cond_batch(
                        arguments["model"], [condition], arguments["input"],
                        arguments["sigma"], arguments["model_options"]
                    ))
                return result

            wrapped.set_model_sampler_calc_cond_batch_function(calculate_separately)
        return (wrapped,)


NODE_CLASS_MAPPINGS = {
    "Dms062LatentIdentity": Dms062LatentIdentity,
    "Dms062CfgProbe": Dms062CfgProbe,
}
PY
printf 'Use this evidence directory in the second terminal: %s\n' "$DMS062_ROOT"
caffeinate -i env PYTHONDONTWRITEBYTECODE=1 \
  TMPDIR="$DMS062_ROOT/base/temp" XDG_CACHE_HOME="$DMS062_ROOT/base/cache" \
  "$COMFYUI_ROOT/venv/bin/python" -u "$COMFYUI_ROOT/main.py" \
  --listen 127.0.0.1 --port 18188 --base-directory "$DMS062_ROOT/base" \
  --output-directory "$DMS062_ROOT/output" \
  --temp-directory "$DMS062_ROOT/base/temp" --input-directory "$DMS062_ROOT/base/input" \
  --previews-directory "$DMS062_ROOT/base/previews" --user-directory "$DMS062_ROOT/base/user" \
  --database-url 'sqlite:///:memory:' --preview-method auto --use-pytorch-cross-attention \
  --force-fp16 --disable-xformers --disable-all-custom-nodes \
  --whitelist-custom-nodes dms062_benchmark --offline --disable-assets
```

Wait until it reports the server is ready. In a second terminal, set
`COMFYUI_ROOT` and `DMS_SD_MODEL` to the same absolute paths and set
`DMS062_ROOT` to the printed fresh directory. The following uses the package's
already-installed `aiohttp` and Pillow. It validates cache behavior, preview
frames, clock agreement, image dimensions/content, and fixed-seed repetition.

```bash
export COMFYUI_ROOT="/absolute/path/to/Packages/ComfyUI"
export DMS_SD_MODEL="/absolute/path/to/nsfw_v10.safetensors"
export DMS062_ROOT="/absolute/path/printed/by/the/first/terminal"
curl -fsS http://127.0.0.1:18188/system_stats
cat > "$DMS062_ROOT/profile.py" <<'PY'
import asyncio
import hashlib
import json
import os
import statistics
import time
import uuid
from pathlib import Path

import aiohttp
from PIL import Image, ImageStat

base = "http://127.0.0.1:18188"
root = Path(os.environ["DMS062_ROOT"])
model = Path(os.environ["DMS_SD_MODEL"])
output = (root / "output").resolve()
mode = os.environ.get("DMS062_CFG_MODE", "normal")
warm_only = os.environ.get("DMS062_WARM_ONLY", "0")
if mode not in ("normal", "observed", "split") or warm_only not in ("0", "1"):
    raise ValueError("invalid DMS062_CFG_MODE or DMS062_WARM_ONLY")
result_path = root / f"comfy-profile-{mode}.json"
if result_path.exists():
    raise RuntimeError(f"refusing to overwrite {result_path}")
phases = ("cold", "warmup", "warm-1", "warm-2", "warm-3", "warm-4", "warm-5")
if warm_only == "1":
    phases = phases[1:]

def digest(path):
    result = hashlib.sha256()
    with path.open("rb") as source:
        for chunk in iter(lambda: source.read(16 * 1024 * 1024), b""):
            result.update(chunk)
    return result.hexdigest()

def workflow(phase):
    graph = {
        "1": {"class_type": "CheckpointLoaderSimple",
              "inputs": {"ckpt_name": "dms062.safetensors"}},
        "2": {"class_type": "CLIPTextEncode",
              "inputs": {"text": "a red paper kite in a blue sky", "clip": ["1", 1]}},
        "3": {"class_type": "CLIPTextEncode",
              "inputs": {"text": "blurry, low quality", "clip": ["1", 1]}},
        "4": {"class_type": "EmptyLatentImage",
              "inputs": {"width": 512, "height": 512, "batch_size": 1}},
        "8": {"class_type": "Dms062LatentIdentity",
              "inputs": {"samples": ["4", 0], "run_token": f"{mode}-{phase}"}},
        "5": {"class_type": "KSampler",
              "inputs": {"model": ["1", 0], "positive": ["2", 0], "negative": ["3", 0],
                         "latent_image": ["8", 0], "seed": 111237196, "steps": 30,
                         "cfg": 8.0, "sampler_name": "dpmpp_2m",
                         "scheduler": "karras", "denoise": 1.0}},
        "6": {"class_type": "VAEDecode", "inputs": {"samples": ["5", 0], "vae": ["1", 2]}},
        "7": {"class_type": "SaveImage",
              "inputs": {"images": ["6", 0], "filename_prefix": f"dms062-{mode}-{phase}"}},
    }
    if mode != "normal":
        graph["9"] = {"class_type": "Dms062CfgProbe",
                      "inputs": {"model": ["1", 0], "mode": mode}}
        graph["5"]["inputs"]["model"] = ["9", 0]
    return graph

async def get_json(session, url):
    async with session.get(url) as response:
        response.raise_for_status()
        return await response.json()

async def main():
    model_hash = digest(model)
    client = str(uuid.uuid4())
    records = []
    timeout = aiohttp.ClientTimeout(total=600)
    async with aiohttp.ClientSession(timeout=timeout) as session:
        system = await get_json(session, f"{base}/system_stats")
        node = await get_json(session, f"{base}/object_info/Dms062LatentIdentity")
        if "Dms062LatentIdentity" not in node:
            raise RuntimeError("identity node is not available")
        if mode != "normal":
            node = await get_json(session, f"{base}/object_info/Dms062CfgProbe")
            if "Dms062CfgProbe" not in node:
                raise RuntimeError("CFG probe node is not available")
        async with session.ws_connect(f"{base}/ws?clientId={client}") as ws:
            for phase in phases:
                monotonic_start, calendar_start = time.perf_counter_ns(), time.time_ns()
                async with session.post(
                    f"{base}/prompt", json={"prompt": workflow(phase), "client_id": client}
                ) as response:
                    response.raise_for_status()
                    prompt_id = (await response.json())["prompt_id"]
                active, node_start, timings, previews = None, None, {}, 0
                while True:
                    message = await asyncio.wait_for(ws.receive(), timeout=300)
                    if message.type == aiohttp.WSMsgType.BINARY:
                        previews += 1
                        continue
                    if message.type != aiohttp.WSMsgType.TEXT:
                        raise RuntimeError(f"WebSocket closed during {phase}")
                    event = json.loads(message.data)
                    data = event.get("data", {})
                    if data.get("prompt_id") != prompt_id:
                        continue
                    if event["type"] in ("execution_error", "execution_interrupted"):
                        raise RuntimeError(f"{phase} failed: {event}")
                    if event["type"] != "executing":
                        continue
                    now = time.perf_counter_ns()
                    if active is not None:
                        if active in timings:
                            raise RuntimeError(f"node {active} executed twice")
                        timings[active] = (now - node_start) / 1_000_000
                    active = data["node"]
                    if active is None:
                        elapsed = (now - monotonic_start) / 1_000_000
                        calendar = (time.time_ns() - calendar_start) / 1_000_000
                        break
                    node_start = now
                if abs(elapsed - calendar) > 1_000 or previews == 0:
                    raise RuntimeError(f"{phase}: interrupted clock or missing previews")
                if not all(name in timings for name in ("8", "5", "6", "7")):
                    raise RuntimeError(f"{phase}: required nodes did not execute")
                if any((name in timings) != (phase == "cold") for name in ("1", "2", "3")):
                    raise RuntimeError(f"{phase}: checkpoint/text load or reuse was not as expected")
                history = await get_json(session, f"{base}/history/{prompt_id}")
                item = history[prompt_id]
                if item["status"]["status_str"] != "success":
                    raise RuntimeError(f"{phase}: execution did not succeed")
                cached = []
                for kind, details in item["status"]["messages"]:
                    if kind == "execution_cached":
                        cached = details["nodes"]
                if "5" in cached:
                    raise RuntimeError(f"{phase}: sampler output was cached")
                images = item["outputs"]["7"]["images"]
                if len(images) != 1:
                    raise RuntimeError(f"{phase}: expected exactly one output")
                path = (output / images[0]["subfolder"] / images[0]["filename"]).resolve()
                if output not in path.parents:
                    raise RuntimeError(f"{phase}: output escaped the evidence directory")
                with Image.open(path) as source:
                    image = source.convert("RGB")
                    stats = ImageStat.Stat(image.convert("L"))
                    if image.size != (512, 512) or stats.mean[0] <= 8 or stats.stddev[0] <= 8:
                        raise RuntimeError(f"{phase}: blank or invalid image")
                    pixels = hashlib.sha256(image.tobytes()).hexdigest()
                record = {"phase": phase, "api_ms": elapsed, "node_ms": timings,
                          "cached_nodes": cached, "preview_frames": previews,
                          "pixel_sha256": pixels}
                records.append(record)
                print(json.dumps(record), flush=True)
    if digest(model) != model_hash:
        raise RuntimeError("model changed during the comparison")
    if len({record["pixel_sha256"] for record in records}) != 1:
        raise RuntimeError("fixed-seed outputs changed across runs")
    warm = records[1:] if warm_only == "1" else records[2:]
    for label, values in (
        ("API", [r["api_ms"] for r in warm]),
        ("sampler", [r["node_ms"]["5"] for r in warm]),
        ("decode", [r["node_ms"]["6"] for r in warm]),
        ("save", [r["node_ms"]["7"] for r in warm]),
    ):
        print(f"{label} median/range ms: {statistics.median(values):.2f} "
              f"/ {min(values):.2f}–{max(values):.2f}")
    result = {"model_sha256": model_hash, "system": system, "cfg_mode": mode, "runs": records}
    with result_path.open("x") as destination:
        destination.write(json.dumps(result, indent=2) + "\n")

asyncio.run(main())
PY
"$COMFYUI_ROOT/venv/bin/python" "$DMS062_ROOT/profile.py"
```

To repeat the CFG control, keep this server running after the baseline so
the checkpoint and text remain cached. Each command runs one warm-up and five
warm generations. The server console reports the first four CFG input batches:
expect batch 2 for `observed` and batch 1 for `split`.

```bash
DMS062_CFG_MODE=observed DMS062_WARM_ONLY=1 \
  "$COMFYUI_ROOT/venv/bin/python" "$DMS062_ROOT/profile.py"
DMS062_CFG_MODE=split DMS062_WARM_ONLY=1 \
  "$COMFYUI_ROOT/venv/bin/python" "$DMS062_ROOT/profile.py"
```

For the VAE control, stop this server, create a fresh evidence directory as
above, and start a fresh server with the same options plus `--fp16-vae`.
Run the baseline client again and check the server's reported VAE dtype.
The installed ComfyUI warns that FP16 VAE can yield black images; the client
rejects blank outputs. Neither diagnostic is enabled in the baseline run.

Stop only the isolated server with Ctrl-C when finished. Retain its console
log with the JSON, model hash, power conditions, and any competing activity.
If a run fails a cache, clock, preview, or image check, investigate and repeat
instead of averaging it in.
