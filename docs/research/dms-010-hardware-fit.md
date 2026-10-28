# DMS-010 Hardware-Fit Evidence

**Status:** Scoped macOS baseline complete; Windows agent validation passed, owner review pending

**Date:** 2026-10-28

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
and reuse those same jobs as its evaluation. Native Windows hardware/offload
verification remains outstanding; Windows CI is a compilation/test result,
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
Windows native verification remains pending separately.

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

This Windows run tested cumulative HEAD `1e9313e`, not separate checkouts of
each historical commit. The foundation fit/offload and fake-worker recovery
regressions from `5aa75ba` are retained in the passing current suite.
`158be8e` made the standard/offload memory sampler macOS-only; its footprint
parser is tested on Windows, but its five-standard/five-offload native trial
was not run here. The subsequent platform-import fixes (`3b2eeb2`, `2b2e8a7`)
are included in the Windows build; this does not verify their Linux behavior.
The exact-workload regression tests from `1e9313e` passed, but its native
36-job repeatability and 60-job Metal evaluation are macOS-only and were not
rerun on Windows. The Windows native generation evidence is one standard-mode
supervisor smoke, not a native CUDA CPU-offload/repeatability study.

## Remaining limitations

The earlier exploratory runs alone do not authorize a profile. They measure macOS
worker process footprint, not isolated GPU memory or individual resident
generation peaks, and were collected on only one device. The native OOM
classifier and recovery path have not been exercised with a real OOM.
Windows native reporting, abstention, and CUDA smoke evidence is recorded
above, but no measured CUDA fit/offload profile or rated Windows evaluation
exists. Real native OOM exhaustion has not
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
