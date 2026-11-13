# DMS-010 Hardware-Fit Evidence

**Status:** DMS-010 closed on its scoped macOS baseline (2026-10-29). Windows
CUDA fit activation was split into DMS-035; Windows remains `Unknown` in the
product.

**Date:** 2026-10-28 (closure recorded 2026-10-29)

## Scope and implementation checkpoint

DMS-010 introduces platform-neutral memory snapshots, exact-match fit
classification, visible hardware reporting, and measured-profile-gated
CPU-offload behavior. The desktop core loads a versioned, validated JSON
registry; hardware/model-specific numbers are data, not classifier branches.
The fit classifier is not a substitute for native measurements.

The reference UI check now binds one SD 1.5 checkpoint, native bridge build,
Metal backend, policy, prompt, steps, and 512x512 resolution. Unspecified
quantization does not match arbitrary files because checkpoint SHA-256 must
match exactly. Other hardware/workloads abstain. The panel forecasts that
reference only; no local model is selected or verified by the panel.
Hardware reporting identifies Apple Silicon as unified memory
and display the Metal working-set limit; it does not call unified memory VRAM.
Windows NVIDIA reporting uses `nvidia-smi`; unavailable data is surfaced as a
warning.

## Initial system-wide-only native run

- **Host:** macOS 26.6.2, Apple M3 Max, 48 GB unified memory, Metal.
- **Runtime/recipe:** pinned stable-diffusion.cpp bridge; SD 1.5, 512x512,
  20 steps, batch one. Five sequential samples each in standard and CPU
  parameter-offload modes; seeds varied by sample.
- **Sampler:** sampled system-wide available memory every 20 ms while each
  generation ran. The recorded delta is the difference between available
  memory at start and its minimum during generation. It is not process RSS or
  GPU allocation, and can include unrelated system activity, allocator/cache
  behavior, and changes in other applications.
- **Artifacts:** generated PPMs and rerun logs belong under ignored
  `tmp/dms010-memory-profile/`.

Exploratory per-run system-wide deltas:

| Mode | Sample deltas (bytes) | Maximum observed delta |
|---|---|---:|
| Standard | 7,999,619,072; 0; 0; 0; 164,675,584 | 7,999,619,072 |
| CPU parameter offload | 2,123,464,704; 366,444,544; 1,230,372,864; 1,355,939,840; 1,339,375,616 | 2,123,464,704 |

The large first standard-mode delta followed by near-zero samples, and the
variable offload deltas, show that the sampler is not measuring a stable,
isolated inference peak. The native log reports 2,784.45 MB of standard model
parameters in GPU memory, a 127.68 MB UNet compute buffer, and a 1,664.06 MB
VAE compute buffer; in offload mode it reports 2,784.45 MB of model parameters
in RAM while retaining GPU compute buffers. Offload teardown reports 2,719.24
MB of parameter-backend buffers in RAM. These separate runtime values do not
establish total peak requirements or a safe threshold.

## Worker-attributed macOS footprint rerun

- **Host:** macOS 26.6.2, Apple M3 Max, 48 GB unified memory, Metal.
- **Method:** Rebuilt the native bridge with a macOS-only wrapper around
  `proc_pid_rusage(RUSAGE_INFO_V4)`, using the SDK-defined `rusage_info_v4`
  structure. Each execution mode used one worker process for five sequential
  SD 1.5 512x512, 20-step generations. The worker reported current physical
  footprint and `ri_lifetime_max_phys_footprint` after each generation. The
  lifetime maximum is cumulative across worker startup/model load and all five
  trials; it is not an individual-run peak.
- **Artifacts:** `tmp/dms010-memory-profile/run.log` and the separate
  `standard-worker-stderr.log` / `cpu-offload-worker-stderr.log` files, all
  ignored by git.

| Mode | Worker lifetime max physical footprint (bytes) | Current footprint after final sample (bytes) | Max system-wide available-memory drop (bytes) |
|---|---:|---:|---:|
| Standard | 5,182,771,736 | 3,111,734,176 | 9,521,545,216 |
| CPU parameter offload | 6,687,020,456 | 3,252,653,056 | 4,005,904,384 |

The worker-attributed values are materially more useful than global memory
deltas, but remain one exploratory run on one Mac. The physical-footprint
metric does not separate CPU and Metal allocations, and the lifetime maximum
includes model load and all five sequential trials. System-wide deltas still
vary independently and are retained only as context. These measurements do
not establish repeatability, a safe fit threshold, or an offload advantage.

## Fresh-worker calibration and verification series

On 2026-10-28, the repeatability harness completed 36 SD 1.5 generations on the
same native M3 Max/48 GB Metal host. Each series/mode used three fresh worker
processes, each generating one cold and two resident images at 512x512,
20 steps, batch one. "Cold" means a fresh worker and model context, not a cold
OS file cache. Calibration used seeds 42 through 50; verification used 142
through 150. Modes and series ran sequentially, not randomized. These are
repeatability checks, not a controlled performance benchmark or held-out
hardware-fit evaluation.

The model SHA-256 was
`6ce0161689b3853acaa03779ec93eafe75a02f4ced659bee03f50797806fa2fa`;
the native runtime was pinned to
`e41fbcf455e0fbb45e08bd535b00d6cba865e921`. Provenance also records OS/hardware,
bridge and worker hashes, source commit and uncommitted patch, and settings.
Artifact storage:
`tmp/dms010-repeatability/1793202057-68844/`, with console output at
`tmp/dms010-repeatability-run.log`. The ignored hardware report can contain
device-identifying information; do not publish it without review.

| Series | Mode | Attempted jobs | Completed | Reported OOMs | Other failures | Worker lifetime maximum range (bytes) |
|---|---|---:|---:|---:|---:|---:|
| Calibration | Standard | 9 | 9 | 0 | 0 | 4,791,570,608–5,112,058,248 |
| Calibration | CPU parameter offload | 9 | 9 | 0 | 0 | 6,678,566,312–6,684,972,408 |
| Verification | Standard | 9 | 9 | 0 | 0 | 5,032,825,176–5,263,413,832 |
| Verification | CPU parameter offload | 9 | 9 | 0 | 0 | 6,683,645,328–6,689,887,704 |

Each row contains three cold and six resident jobs. The lifetime maximum
was established during the cold job and did not rise during its two resident
jobs in any worker. This does **not** make that cumulative maximum a measured
resident-generation peak. Current footprint is recorded separately after each
job; system availability is a contextual pre-job snapshot. The test validates
complete, nonuniform PPM payloads, response identity/version, and nonzero,
monotonic footprint values. Startup and job reads have 10-second and
180-second deadlines respectively; workers are killed and reaped on scope
exit, including failure paths.

`jobs.csv` is an event ledger: each job writes an `attempted` row and then one
terminal outcome row. Count unique `(series, mode, worker, job)` attempt keys,
not all CSV rows. An interrupted attempt without a terminal row must remain
visible and is not a successful generation. `failures.txt` records startup or
job errors; the harness fails rather than dropping failed trials. A job error
stops that worker's remaining planned jobs, but does not erase its attempt.

### Initial profile activation review (before exact-workload follow-up)

These results alone did not authorize a production profile:

- The current fit query lacks checkpoint digest, runtime/backend revision, and
  other workload settings. Recipe plus unspecified quantization cannot safely
  bind evidence from this exact checkpoint to arbitrary SD 1.5 inputs.
- Process physical footprint does not independently establish a Metal/GPU
  requirement for the classifier's GPU working-set check.
- CPU parameter offload used more total process footprint here. These
  measurements do not justify `Fits with offload` or an offload advantage on
  unified memory.
- All 36 jobs had fit class `Unknown`. Their reported OOM counts are disclosed
  above, but none belongs to the §13 `Fits` / `Fits with offload` denominator.
  That gate is **not evaluated**, not "0% passed".

The next activation step must bind profiles and supervisor retry tokens to a
validated workload identity and define a defensible unified-memory budget
from the available metrics. Then freeze candidate requirements before a
separate rated-job evaluation. Do not tune a profile on verification results
and reuse those same jobs as its evaluation. At this checkpoint, native Windows hardware/offload
verification remained outstanding; Windows CI is a compilation/test result,
not native GPU-memory evidence.

## Exact-workload follow-up

The owner approved closing the identity/budget/evaluation gaps before the
Windows handoff. The classifier contains no M3 Max-specific code or constants.
`crates/dmstudio-resolver/profiles/measured-v1.json` contains the disclosed
hardware/workload-specific evidence and budget, loaded with schema/identity/
duplicate/budget validation. New hardware needs its own evidence entry; there
is no family-wide extrapolation.

The first entry requires hardware key `macos:apple:apple m3 max`, exactly
51,539,607,552 bytes of system memory, the checkpoint digest above, and native
bridge digest
`ba39c0e0e1baef8f542e55d886f5654306fc79c36c4b001789d3ca19f37db522`.
The backend is Metal and execution policy is
`sdcpp-worker-v1-batch1-defaults-batched-cfg-off-auto-fit`, binding batch one,
standard automatic-fit defaults, and disabled batched CFG. Steps are 20 and
the exact prompt is `a red paper kite in a blue sky`. The bridge digest binds
native runtime/defaults; policy version must change when Rust request semantics
change. Seeds can vary; other settings cannot borrow this profile.

### Frozen conservative shared-memory budget

Calibration standard maximum was **5,112,058,248 bytes**. Before the new
evaluation, freeze the rule:

1. Multiply calibration maximum by 1.25.
2. Add 1 GiB.
3. Round up to whole GiB: **7 GiB (7,516,192,768 bytes)**.

This is explicit policy headroom, **not measured GPU allocation**. Check the
entire budget against current available system memory and independently
against Metal's recommended working-set limit. Do not sum those capacities or
double-count CPU/GPU usage. In the shared-budget representation, zero
GPU/system fields are sentinels, never displayed as measured zero allocations.
No offload entry is activated: offloading parameters had a larger process
footprint on this unified-memory baseline.

### Separate rated evaluation

The new ignored test freezes/archives candidate JSON before any rated job,
then executes 12 fresh workers × five standard-mode jobs: **12 cold and
48 resident**. Pre-job classification uses live Metal/sysinfo readings and
actual model/bridge digests; only `Fits` jobs enter the attempted ledger.
Any unrated planned job, startup failure, or missing outcome fails the
evaluation rather than becoming a success. Seeds are 1000–1059, distinct
from calibration and verification. Every attempted job is flushed to disk
before sending; terminal outcomes preserve OOM separately from other errors.
Images must be complete and nonuniform, and footprint series valid/monotonic.
Model/bridge digests are checked again after the evaluation. The source patch
and starting worker hash are provenance; the exact native bridge/workload are
the profile identity.

The earlier 36 `Unknown` jobs are never included in the rated denominator.
Do not tune the budget on this evaluation then reuse its results as a fresh
evaluation. Observed 0/60, if achieved, is not a statistical guarantee that
the true failure rate is below 2%.

### Recorded rated result (2026-10-28)

The separate native evaluation passed **60/60 attempted `Fits` jobs** across
12 workers (12 cold, 48 resident), with **zero reported OOMs and zero other
failures**. Every attempt has one completed outcome; all images and footprint
series passed. Model/bridge digests were unchanged after evaluation.
Maximum worker lifetime physical footprint was **5,143,007,648 bytes**, below
the frozen **7,516,192,768-byte** budget. Pre-job system availability ranged
from 18,772,590,592 to 26,961,690,624 bytes; this was not a near-exhaustion or
controlled memory-pressure study.

Artifacts: `tmp/dms010-rated-evaluation/1793205357-77277/`, console
`tmp/dms010-rated-evaluation-run.log`. The frozen JSON SHA-256 is
`affa2b675550ace18264cea45064ee171c67441edf0804352daa11d52f49c884`.
The registry's requirements/identities are unchanged from that snapshot;
only evidence text was updated with the completed outcome.

The observed eligible OOM rate is **0/60 = 0%**, below the strict 2% gate for
this exact hardware/workload and standard `Fits` class. These jobs share
workers/model/source/hardware and are not independent population samples;
the result does not establish a statistically guaranteed true rate below 2%.
There is no `Fits with offload` denominator or Windows claim. The earlier
36 `Unknown` jobs remain excluded.

The narrow standard reference profile is now enabled as data. The owner
supplied passing output for both final native desktop checks: the measured
bridge showed Fits, the exact workload, and the labeled 7 GiB shared budget.
The absent bridge showed Unknown, the explicit file-verification error, no
budget, and generation-unavailable guidance. Both retained unified-memory
labels and current hardware readings. The scoped macOS baseline is complete;
Windows native verification was pending at that checkpoint and is recorded below.

## DMS-026 bridge rebuild re-measurement (2026-10-30)

DMS-026 added `dms_sd_generate_ex` (negative prompt, CFG, sampler, scheduler,
previews) to the native bridge, changing its digest, and bumped the execution
policy to
`sdcpp-worker-v2-batch1-runtime-defaults-no-preview-batched-cfg-off-auto-fit`
(a measured workload now also requires no sampling overrides and no preview).
The owner chose to re-measure within DMS-026 rather than leave the reference
check `Unknown`. The procedure, hardware, checkpoint, prompt, seeds, and
budget rule were unchanged; the worker still sends no sampling overrides for
the reference workload. The native smoke test confirmed that explicit SD 1.5
defaults (CFG 7, `euler_a`, `discrete`) reproduce the implicit-default image
byte for byte.

**Calibration/verification** (fresh bridge built in `tmp/dms026-build-mac`,
SHA-256 `29422be8f84ba4340c2ff0ebbdcefc0c7918de7b8bca2e488ef4c2f8ad52a43f`):
36/36 jobs completed, zero OOMs or other failures
(`tmp/dms010-repeatability/1793375115-31519/`, console
`tmp/dms026-repeatability-run.log`).

| Series | Mode | Jobs | Worker lifetime maximum range (bytes) |
|---|---|---:|---:|
| Calibration | Standard | 9 | 5,059,580,296–5,210,673,664 |
| Calibration | CPU parameter offload | 9 | 6,686,102,928–6,925,063,832 |
| Verification | Standard | 9 | 5,030,220,072–5,207,872,024 |
| Verification | CPU parameter offload | 9 | 6,623,794,600–6,861,117,008 |

The calibration standard maximum rose from 5,112,058,248 to 5,210,673,664
bytes. Applying the unchanged rule (×1.25 + 1 GiB, rounded up to whole GiB)
gives **8 GiB (8,589,934,592 bytes)**, up from 7 GiB; the rule was not tuned.
No offload entry is activated.

**Frozen candidate and rated evaluation**: The candidate was frozen in
`measured-v1.json` before the first rated job (snapshot SHA-256
`9a33a0ce9b9cc044fb8150e329004e4c5938f45628cde86009bf09c5e044ac9f`). The
separate evaluation passed **60/60 `Fits` jobs** across 12 fresh workers
(12 cold, 48 resident), seeds 1000–1059, with zero reported OOMs and zero other
failures; inputs were unchanged afterwards. Maximum worker lifetime footprint
was **5,295,772,232 bytes**, below the 8 GiB budget. Pre-job available system
memory ranged from 29,776,674,816 to 35,762,438,144 bytes; this was not a
memory-pressure study. Artifacts:
`tmp/dms010-rated-evaluation/1793376287-40200/`, console
`tmp/dms026-rated-evaluation-run.log`. After the run only the profile's
evidence text was updated; requirements and identity match the frozen
snapshot. As before, 0/60 is an observed rate for this exact workload, not a
statistical guarantee. Earlier DMS-010 evidence remains valid for the previous
bridge only.

## Native Windows handoff validation (2026-10-28)

Agent validation ran directly on Windows with NVIDIA RTX A1000 Laptop GPU,
4,294,967,296 bytes discrete VRAM, driver 610.60, and
68,374,552,576 bytes OS-reported system RAM. `nvidia-smi` reported 3,965 MiB
free before the native test; this snapshot is not a measured inference peak.
Rust was pinned 1.93.1; installed Node was 24.18.0 rather than pinned 24.16.0.
No pins, lockfiles, product code, or profile data were changed.

- Full `make check` passed: 67 product Rust tests and ten UI tests, plus all
  formatting, lint, type, and build checks. The Windows build has one ignored
  native test; the three macOS-only measurement/evaluation tests do not run.
- Rebuilt the current CUDA bridge with the existing MSVC/CMake configuration
  and built the native Tauri debug/no-bundle desktop successfully.
- Separately enabled the native supervisor smoke: SD 1.5, 512x512, 20 steps,
  exact reference prompt, seed 42. Checkpoint hash matched the macOS reference;
  actual CUDA bridge SHA-256 was
  `07d897e76d1886147529f8d743431c6e6880e7b584cdcb9dd104c8a1e4aa63bb`.
  The test passed with progress and a complete nonuniform image at
  `tmp/dms024-native-smoke/image-34600.ppm`. Test wall time was 177.30 seconds,
  including identity checks; this is not isolated generation timing.
- Inspected the real native WebView's rendered text and called the actual
  `get_hardware_fit` IPC handler through local-only WebView debugging.
  Configured bridge: core available, NVIDIA model, discrete VRAM, separate
  system-used/available/total RAM, `Unknown`, no peak/budget, and no hardware
  warnings. The displayed Metal reference explicitly does not match the
  configured CUDA build; no Mac budget is reused.
- Missing-bridge control: `Unknown`, explicit file-verification error, no
  peak/budget, and generation-unavailable recovery guidance. Models/Generate/
  Settings navigation passed after waiting for React rendering. Test app and
  its local debug endpoint were stopped afterward.

Evidence: `tmp/dms010-windows-validation/20261028-224749/` contains full gate,
smoke/build logs, before/after GPU snapshots, hashes, native hardware JSON,
rendered text, and screenshots. The generated `image-34600.ppm` is also copied
there with a lossless `image-34600.png` preview; the original remains in
`tmp/dms024-native-smoke/`. Raw local evidence must be reviewed before
sharing. Windows owner review is still pending. No CUDA profile is registered;
the smoke remains unrated and contributes nothing to the Windows §13
denominator. No real OOM or low-memory exhaustion was forced.

### Commit coverage and unrun native checks

This Windows run tested original cumulative HEAD `1e9313e` (rewritten
equivalent `3426f3d`), not separate checkouts of each historical commit. The
foundation fit/offload and fake-worker recovery regressions from `f37e1d0`
are retained in the passing current suite.
`964fd44` made the standard/offload memory sampler macOS-only; its footprint
parser is tested on Windows, but its five-standard/five-offload native trial
was not run here. The subsequent platform-import fixes (`6a19f3f`, `39cb7ef`)
are included in the Windows build; this does not verify their Linux behavior.
The exact-workload regression tests from `3426f3d` passed, but its native
36-job repeatability and 60-job Metal evaluation are macOS-only and were not
rerun on Windows. The Windows native generation evidence is one standard-mode
supervisor smoke, not a native CUDA CPU-offload/repeatability study.

## Native Windows CUDA calibration and verification (2026-10-28)

The owner requested expanding DMS-010 beyond the Windows smoke to measure
CUDA standard and explicit CPU-parameter-offload execution. The Windows-only
`windows_fit` integration harness uses the existing worker/protocol and native
bridge without changing production execution or the Mac profile. Its native
GPU-counter check and 36-generation study are ignored by default; ordinary
Windows CI tests PID filtering, invalid measurements, and complete/nonuniform
image validation without requiring GPU counters.

### Measurement method and scope

The study targets the same RTX A1000 Laptop GPU, 4 GiB VRAM, driver 610.60,
WDDM, and 68,374,552,576-byte OS-reported RAM identity as the Windows handoff.
Checkpoint and CUDA bridge hashes are unchanged from that handoff. The
workload remains SD 1.5, 512x512, 20 steps, batch one, the exact reference
prompt, and the pinned execution policy.

For each calibration/verification series and execution mode, three fresh
workers run one cold plus two resident jobs. Calibration seeds are 2000-2008;
verification seeds are 2100-2108. Each mode uses the same seeds within its
series. Series and modes are sequential, not randomized. This is a memory
repeatability study, not a performance benchmark or a rated fit evaluation.

NVIDIA reports per-process GPU memory as `N/A` under this device's WDDM
driver, so `nvidia-smi` is retained as hardware/provenance context, not a
worker memory measurement. The harness instead queries Windows PDH
`GPU Process Memory` counters, matching the worker's exact PID prefix and
summing its adapter instances: dedicated usage, shared usage, and total
committed. Samples target 20 ms intervals; traces include actual timestamps.
These are sampled WDDM accounting values, not CUDA allocator high-water
marks. Missing PID instances before CUDA initialization are explicitly
recorded as absent, and cannot satisfy measurement validation.

`GetProcessMemoryInfo` records worker working set/private commit and the
OS-reported lifetime peak working set/commit. Lifetime peaks include loading
and earlier jobs; resident rows do not claim independent per-job RAM peaks.
The GPU and RAM numbers are not disjoint allocation pools and must not be
added as though they were. Pinned/mapped host buffers can affect both sets
of accounting.

### Recorded study

The final-harness study completed **36/36 `Unknown` jobs** over 12 workers, with
zero reported OOMs or other failures, progress, and complete nonuniform PPMs.
Every attempt has exactly one terminal record. Input digests were unchanged.
Evidence: `tmp/dms010-windows-study/1793210052-25604/`; console:
`tmp/dms010-windows-study/final-run.log`. Test-reported duration was 572.15 seconds,
including setup/provenance, not isolated inference timing.

| Series | Mode | Completed jobs (cold/resident) | Max sampled dedicated bytes | Max sampled shared bytes | Max sampled GPU commit bytes | Lifetime peak working-set bytes | Lifetime peak private-commit bytes |
|---|---|---:|---:|---:|---:|---:|---:|
| Calibration | Standard auto-fit | 9 (3/6) | 2,615,193,600 | 2,933,915,648 | 5,549,109,248 | 4,189,401,088 | 6,463,074,304 |
| Calibration | Explicit CPU offload | 9 (3/6) | 2,615,193,600 | 2,933,915,648 | 5,549,109,248 | 4,219,183,104 | 6,462,779,392 |
| Verification | Standard auto-fit | 9 (3/6) | 2,615,193,600 | 2,933,915,648 | 5,549,109,248 | 4,219,273,216 | 6,460,870,656 |
| Verification | Explicit CPU offload | 9 (3/6) | 2,615,193,600 | 2,933,915,648 | 5,549,109,248 | 4,218,892,288 | 6,461,493,248 |

Largest actual sample gap was 59 ms. Maxima across columns can occur at
different times; their sum is not a measured simultaneous peak.

An earlier harness run also completed 36/36 `Unknown` jobs, with zero
reported OOMs/other failures, under
`tmp/dms010-windows-study/1793209390-19188/` (552.08 seconds). The sampler was
then hardened to take a final completion-boundary sample and keep the live
counter test out of headless CI; the complete study was rerun on the final
harness. The table above describes only that final 36-job run; the earlier
run is not pooled into any denominator. Native counter checks and the final
`make check` passed (70 product Rust tests and ten UI tests on Windows).
The final gate log is `tmp/dms010-windows-study/make-check-final.log`.
A concurrent gate attempt failed to replace the running worker executable
on Windows; it was rerun successfully after the study workers stopped.

### Profile activation decision

**No CUDA candidate is frozen or registered.** Standard mode enables the
pinned runtime's auto-fit policy; it is not an all-GPU/no-offload control.
Its logs explicitly select `diffusion=cpu,te=cpu,vae=cpu` and report
2,784.45 MB of parameters in RAM on `CUDA_Host`, staging component weights
to CUDA for computation. Explicit CPU offload uses the same parameter
placement and has identical observed GPU maxima. It establishes no
additional memory-saving fallback over standard auto-fit on this workload.

The approximately 2.44 GiB dedicated maximum alone is not a defensible
VRAM requirement: WDDM also reports approximately 2.73 GiB shared and
5.17 GiB total committed, above physical VRAM. Shared/committed accounting
does not identify which usage is intended pinned/mapped host storage versus
device allocation residency/spillover. This is **not proof of OOM or that
the workload cannot run**; all images succeeded. Conversely, success and
dedicated residency alone do not prove an allocation requirement below
4 GiB. Treating total commit as entirely VRAM would also conflate host and
device storage.

Before a Windows profile can be activated, obtain attribution that separates
CUDA device allocation demand from pinned/mapped host memory and WDDM
paging, and bind or constrain the auto-fit's actual placement sufficiently
to make the budget reproducible. Freeze independently justified GPU/RAM
requirements from calibration, then run a separate eligible-job evaluation.
Do not tune on verification or recycle these jobs as that evaluation.

Under the approved conditional-profile plan, the proposed 60-job evaluation
is **blocked, not passed or silently skipped**: no defensible frozen
candidate exists. Windows `Fits` and `Fits with offload` denominators are
both zero. No production registry, reference-selection, native bridge, or
OOM-retry behavior was changed. The Mac's separate 0/60 result is unchanged.

### Disclosed fit matrix and acceptance evidence

| Configuration | Evidence and current fit claim |
|---|---|
| Exact M3 Max/48 GiB Metal reference in `measured-v1.json` | Standard `Fits` when the frozen 7 GiB shared budget meets current system/Metal limits; separate 0/60 observed OOMs. Owner desktop checks passed. |
| Same Mac reference below the shared budget or missing a required reading | `Unknown`, not a validated offload fallback; boundary/uncertainty regressions cover this. |
| Mac explicit CPU offload | Measured higher worker footprint; no profile or `Fits with offload` claim. |
| RTX A1000/4 GiB CUDA exact study workload, standard auto-fit | Native smoke and 36-job study evidence; `Unknown`, no GPU/RAM budget or rated denominator. Standard auto-fit already places parameters on CPU RAM. |
| Same Windows workload, explicit CPU offload | Native study passed; no additional observed GPU saving and no validated retry profile. |
| Other checkpoints, prompts/settings, resolutions, quantizations, bridge builds, or hardware capacities | No extrapolation: unmatched queries remain `Unknown`. SDXL, FLUX, other GPUs/Macs, and Linux have no DMS-010 fit claim. |

Hardware reporting and unified/discrete separation are implemented and
native-checked on both baselines. All four fit-state/classifier branches and
profile-gated supervisor retry are regression-tested; synthetic offload
fixtures are not production profiles. The expanded Windows measurement/
profile and rated-job acceptance work remains incomplete for the reasons
above. Windows owner review remains pending. Do not mark the expanded ticket
done merely because the unrated calibration/verification generated images.

## Windows CUDA allocation-attribution follow-up (2026-10-28 to 2026-10-29)

The owner approved an opt-in test-only CUPTI tracer and fresh measurements
to investigate the remaining Windows activation blocker. The production
bridge, its ABI, execution settings, and measured-profile JSON are unchanged.
Native CMake adds tracer/self-check targets only with
`DMS_BUILD_CUDA_MEMORY_TRACE=ON`; ordinary builds do not need CUPTI.
The installed CUDA 12.6 / CUPTI 2024.3.1 SDK is used without installing tools.

The tracer records successful public runtime/driver allocation and free
callbacks, distinguishing requested device, pinned-host, and managed bytes.
Nested runtime/driver callbacks are deduplicated. CUDA VMM physical backing
is counted once at `cuMemCreate`; closing its handle does not release its
bytes while a mapping remains. Address-space reservations and mappings do
not add another allocation. Strict Rust accounting rejects PID/schema/
sequence mismatches, unsupported operations, unmatched frees, duplicate
live pointers, and partial/aliased/overlapping VMM mappings.

The synthetic native self-check exercises both runtime and direct driver
allocation, pinned host allocation, and VMM create/map/release/unmap. Its
known peaks are 23,068,672 requested device bytes (20 MiB plus 2 MiB VMM
granularity) and 8,388,608 pinned host bytes, with zero live bytes after
cleanup. The public-API trace is synchronous and flushed per record; it
does not rely on asynchronous activity buffers or unsafe CUDA teardown
from a DLL exit handler.

An initial inference attempt using `CUDA_INJECTION64_PATH` produced valid
images but no allocation traces, even though executable injection passed
the synthetic self-check. Those measurements were explicitly rejected and
the run stopped; its partial attempt/outcome ledger remains at
`tmp/dms010-windows-study/1793211436-39552/`, console
`tmp/dms010-windows-study/cuda-attributed-run-20261028.log`. It is not a
passing study, and its jobs are not pooled with later results.
The revised test-only DLL initializes CUPTI explicitly before loading and
forwarding the existing bridge ABI to the original DLL. Provenance records
the original bridge and tracing-proxy hashes separately. Instrumentation
may perturb allocations and timings; this is not an uninstrumented rated
evaluation.

Intermediate bring-up failures are retained, not counted as successful
validation: `1793211681-37816/` contains 12 failed first-job attempts when the
proxy's CUPTI dependency was absent from the child DLL search path.
`proxy-smoke-30868/` generated an image but failed clean shutdown because
CUPTI retained callbacks across proxy unload. `1793212061-34288/` was stopped
after live reads were rejected by the CRT writer's file-sharing mode.
The fixes prepend the tracer directory only to the child's `PATH`, unsubscribe
before unloading the proxy, and open the trace with reader sharing.
The native proxy smoke now checks a live trace before shutdown and a
`finished` unsubscribe boundary afterward, with a successful child exit.
Final synthetic/proxy native checks passed in
`tmp/dms010-windows-study/cuda-proxy-native-checks-final.log`;
smoke evidence is `tmp/dms010-windows-study/proxy-smoke-820/`.

### Final attributed study

The final harness completed **36/36 `Unknown` jobs** over 12 fresh workers
(12 cold, 24 resident), zero reported OOMs/other failures, with unchanged
model, production bridge, and tracer hashes. All 12 workers shut down cleanly,
with completed unsubscribe boundaries and zero remaining tracked device/
pinned-host/managed allocations. Each job has valid WDDM/RAM and public
allocation evidence. Duration was 579.34 seconds including hashing/setup,
not an inference benchmark.

The final Windows `make check` passed 74 product Rust tests and ten UI tests;
five native checks are ignored by default. Log:
`tmp/dms010-windows-study/cuda-attribution-make-check-final.log`.

Evidence: `tmp/dms010-windows-study/1793212249-34472/`; console:
`tmp/dms010-windows-study/cuda-proxy-study-shared-trace-final.log`.
The evidence audit independently checked all 36 attempt/completion pairs,
36 complete nonuniform PPMs, and 12 balanced final worker traces.
`attribution-summary.json` aggregates the ledger; four PNG previews show
standard/offload cold and resident outputs. This is a new attributed study,
not a revision or pooling of the previous WDDM-only results.

| Series | Mode | Jobs | Max requested device bytes | Max requested pinned-host bytes | Max sampled dedicated bytes | Lifetime peak private-commit bytes |
|---|---|---:|---:|---:|---:|---:|
| Calibration | Standard auto-fit | 9 | 2,524,586,240 | 2,851,326,080 | 2,634,067,968 | 6,492,897,280 |
| Calibration | Explicit CPU offload | 9 | 2,524,586,240 | 2,851,326,080 | 2,634,067,968 | 6,492,491,776 |
| Verification | Standard auto-fit | 9 | 2,524,586,240 | 2,851,326,080 | 2,634,067,968 | 6,494,711,808 |
| Verification | Explicit CPU offload | 9 | 2,524,586,240 | 2,851,326,080 | 2,634,067,968 | 6,491,885,568 |

No managed allocation was observed. All four series/mode combinations had
sampled shared maxima 2,933,915,648 bytes and GPU commit maxima
5,567,983,616 bytes. The largest actual PDH sample gap was 87 ms.
Standard auto-fit again selected `diffusion=cpu,te=cpu,vae=cpu`; explicit
offload offered no additional memory reduction. Requested allocation maxima
and sampled WDDM maxima are different metrics, not additive pools.

### Candidate-review handoff, not activation

Public API attribution now separates requested device storage from the
large pinned-host buffers. It does not expose every driver allocation or
prove absence of paging. A possible conservative candidate for review,
using **only standard calibration** (not tuning on verification), is:

- GPU policy budget: round up
  `max(requested device, sampled dedicated) * 1.25 + 512 MiB` to 256 MiB,
  yielding **3.75 GiB (4,026,531,840 bytes)**.
- System policy budget: round up
  `lifetime peak private commit * 1.25 + 1 GiB` to whole GiB,
  yielding **9 GiB (9,663,676,416 bytes)**.

These are proposed policy margins, not measured allocation peaks or a
statistical safety guarantee. The host allocation is already represented
in process commit and is not added again. The GPU margin exceeds the
observed requested-vs-dedicated difference, but hidden overhead and
instrumentation effects still require independent evaluation. There is
no supported offload tier to register.

**At the attribution checkpoint, no candidate had been frozen or activated.**
The next step required owner approval of the budget and an implementation/
evaluation plan: bind the exact Windows hardware/workload/original-bridge
identity, freeze the candidate, then attempt a separate 60-job standard
evaluation without the tracing proxy. Check current fit before each job,
record all outcomes/ineligible jobs, verify actual placement and budgets,
and activate only after passing. These 36 `Unknown` jobs remain excluded.
At that checkpoint Windows rated denominators were zero; owner evidence
review was pending.
The earlier broad counter-attribution blocker is narrowed to candidate
review and independent validation, not declared a passing fit/OOM gate.

Public API requested-byte high-water marks are not physical residency and
exclude hidden CUDA driver/context/module allocations. Managed memory, if
observed, cannot silently be treated as dedicated VRAM. Pinned-host, process
RAM, and WDDM shared/committed accounting overlap and must not be summed
as independent pools. Worker peaks remain cumulative, not independent
resident-generation measurements. Attribution alone does not approve a
profile: a reviewed frozen budget and exact placement policy must precede
a separate rated evaluation.

## Frozen Windows candidate evaluation (2026-10-29)

The owner approved freezing the proposed 3.75 GiB GPU / 9 GiB system budgets
and attempting 12 cold plus 48 resident slots using the original bridge,
new seeds 3000-3059, no CUPTI/proxy, live pre-job fit checks, and no production
activation. The candidate was frozen before the first evaluation job at
`tmp/dms010-windows-candidate/frozen-v1.json`, SHA-256
`cd9701b62cf30b4ab2c1355ebe7d21ad27eb4c8d564a6021488cf27774639289`.
It binds the exact checkpoint, original bridge, hardware/system capacity,
and reference workload. Budget values and calibration evidence were not
changed after observing verification or evaluation outcomes.

**The evaluation did not pass.** All 60 planned slots were considered:
12 cold slots were candidate `Fits`, attempted, and completed; 48 resident
slots were explicitly `Unknown`/ineligible and not generated. There were
zero reported OOMs or other generation/measurement/shutdown failures.
Candidate-only observed OOMs are **0/12**, not 0/60; ineligible slots are
neither OOMs nor successes. The required complete 60-job denominator was
not met and `observedGatePassed` is false. The native test correctly exited
nonzero rather than presenting an incomplete denominator as a pass.

Evidence: `tmp/dms010-windows-rated/1793247929-36784/`; console:
`tmp/dms010-windows-rated/frozen-candidate-run.log`. Duration was 338.27
seconds including hashing/setup, not a benchmark. Candidate/model/bridge
digests were unchanged. The retained ledger has 60 distinct job IDs:
12 attempted/completed pairs and 48 explicit ineligible records. An
independent audit verified every slot and all 12 complete nonuniform PPMs.
Two cold-job PNG previews and `audit.json` are in the same directory.

| Metric | Recorded value |
|---|---:|
| Cold pre-job free GPU memory | 4,157,603,840 bytes (3,965 MiB) |
| Resident pre-job free GPU memory | 3,929,014,272 bytes (3,747 MiB) |
| Unchanged candidate GPU budget | 4,026,531,840 bytes (3,840 MiB) |
| Resident available system-memory range | 36,166,725,632-36,280,078,336 bytes |
| Unchanged candidate system budget | 9,663,676,416 bytes |
| Maximum sampled dedicated bytes among attempted jobs | 2,487,070,720 |
| Maximum worker lifetime private-commit bytes among attempted jobs | 6,192,586,752 |

All attempted cold jobs stayed within both frozen budgets and logs confirmed
the expected CPU parameter placement. Resident RAM snapshots were sufficient;
raw free VRAM was 97 MiB below the full GPU budget. This is consistent with
resident worker retention, not evidence that a resident generation would OOM.
Earlier attributed traces showed retained device allocations after completion,
but their exact amounts are not added to this evaluation's availability.

The evaluator deliberately uses unmodified raw live snapshots through the
existing classifier. Adding back worker-owned memory, changing the budget
to incremental headroom, replacing resident slots with fresh workers, or
lowering the frozen budget would change the approved gate; none was done.
Regular regressions cover strict admission and incomplete-denominator rejection.

The remaining prerequisite is a reviewed distinction between prospective
full-workload admission and safe resident continuation, with defensible
ownership/headroom accounting if that behavior is implemented. Production
changes were explicitly outside this evaluation's approval. After that
decision, freeze the relevant policy/candidate before another independent
evaluation; do not recycle these cold jobs. No production profile is enabled,
and the product still reports Windows `Unknown`.
The final ordinary `make check` passed 76 product Rust tests and ten UI
tests (six native checks ignored), logged at
`tmp/dms010-windows-rated/make-check-final.log`. A green ordinary gate
does not override the separately enabled candidate evaluation's failure.

## Closure and Windows split (2026-10-29)

The owner closed DMS-010 on the completed, release-blocking macOS baseline
(ADR-004): exact-reference 7 GiB shared budget, 0/60 observed rated OOMs, and
passing owner desktop checks. Windows RTX A1000 remains a non-blocking target.
Its resident-admission policy, fresh complete evaluation, owner review, and
any profile/UI activation moved to DMS-035 at lower priority. The Windows
measurements, CUPTI tooling, rejected candidate result, and evidence above
remain the starting point; the failed 0/12 candidate result is not a pass and
must not be recycled. Until DMS-035 passes, Windows fit stays `Unknown`
without a budget, and no CUDA fit or offload profile is registered.

## Remaining limitations

The earlier exploratory runs alone do not authorize a profile. They measure macOS
worker process footprint, not isolated GPU memory or individual resident
generation peaks, and were collected on only one device. The native OOM
classifier and recovery path have not been exercised with a real OOM.
Windows native reporting, abstention, CUDA smoke, and standard/CPU-offload
study evidence are recorded above, but no validated CUDA fit/offload profile
or passing complete rated Windows evaluation exists. Real native OOM exhaustion has not
been forced; retry/recovery is covered with isolated fake-worker tests.
Future profile registration still requires reviewed evidence for the exact
hardware/workload; §13 denominators remain separate per hardware and fit class.
Only one GPU/total-memory identity was evaluated; core-count variants, OS/driver
revisions, prompts, other checkpoints, and concurrent workloads are not a
validated population. Available-memory snapshots can become stale, and
reclaimable/cache pressure can affect actual outcomes. Keep model/bridge files
immutable between hash verification and execution; concurrent mutation is not
an adversarial guarantee.

The desktop verifies the configured bridge's actual hash before rating the
reference; mismatch/unavailability produces `Unknown` with visible reasons.
Actual workload-bound generation additionally hashes the checkpoint and bridge,
checks settings, and discards a resident worker if identity changes. The native
supervisor smoke covers that path separately from the rated direct-protocol
evaluation; that native Metal smoke passed with actual checkpoint/bridge
verification and a complete nonuniform image. The full gate passed 67 product
Rust tests and ten UI tests (four native tests ignored by default), and the
native bridge and Tauri debug/no-bundle builds passed.
No selected/imported model or general generation UI is implied.

## Initial owner desktop check

On 2026-10-28, the owner confirmed the Models-panel reference check displayed
`Unknown`, no measured peak, and the no-exact-profile explanation. The panel
identified Apple M3 Max, labeled memory as unified/shared, and displayed the
Metal working-set limit and system-wide memory values. The reported snapshot
was 37.4 GiB working-set limit, 21.9 GiB system memory in use, 26.1 GiB
available, and 48.0 GiB total, with the per-app attribution warning. This is a
transient UI snapshot, not fit or peak-memory evidence.

## Rerun

The worker-attributed native sampling rerun passed on 2026-10-28 and its output
is retained at `tmp/dms010-memory-profile/run.log`. Follow
[DMS-010 hardware fit and offload](../manual-testing.md#dms-010-hardware-fit-and-offload)
for the native sampling and desktop UI commands. The test verifies five
nonzero, monotonic lifetime-peak samples per mode and rejects current footprint
values above the reported lifetime maximum. The persisted results remain
exploratory; the exact-workload policy and separate rated evaluation supersede
their earlier activation block, without changing their `Unknown` denominator.
