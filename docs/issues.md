# DM Studio — Feature & Issue Tracker

> **Single source of truth for all planned, in-progress, and recently completed work.**
>
> Use this instead of GitHub Issues or JIRA. It lives in the repo so AI agents can read it without
> any external system access, and every status change is committed alongside the code that caused it.

---

## How to use this file

**Human**: Add new issues at the bottom of the Open section. Set priority, write acceptance criteria. No need to assign — just set status to `IN PROGRESS` when a session starts on it.

**AI Agent**: Before starting a session, scan this file for the highest-priority `OPEN` issue that matches the session goal. Update the status to `IN PROGRESS` (with the session date) when you begin. Mark `DONE` and move to "Recently closed" when complete. Add any new issues you discover (bugs, missing tests, follow-up work) during the session.

---

## Status legend

| Status | Meaning |
|--------|---------|
| `OPEN` | Ready to work on, not yet started |
| `IN PROGRESS` | Actively being worked on — note session date |
| `BLOCKED` | Cannot proceed — reason and blocker recorded |
| `DONE` | Complete and committed — note commit hash |
| `REJECTED` | Will not implement — reason recorded |

## Priority legend

| Priority | Meaning |
|----------|---------|
| **P0** | Blocking — nothing else should be worked on until resolved |
| **P1** | High — next logical thing to do in the current phase |
| **P2** | Medium — important but not urgent; can wait one session |
| **P3** | Low — nice to have; do it when there's slack |

---

## Ticket ID convention

Tickets use the prefix `DMS-NNN`, numbered sequentially (e.g. `DMS-001`, `DMS-002`). When closing, reference the ticket ID in the commit message: `feat(scope): dms-042 add retry logic`.

---

## Open Issues

> **Proposed order, not a schedule.** These candidates translate the draft product vision (v0.4) into dependency-aware work. The first-release product boundary is owner-approved in DMS-001; other decisions remain open unless explicitly recorded. Phase numbers are canonical across this tracker, `docs/requirements.md`, and §10 of the vision: Phase 0 Bootstrap; Phase 1 Decisions and feasibility; Phase 2 Resolver, hardware, and UI foundation; Phase 3 Curated image workflow; Phase 4 Catalog expansion; Phase 5 Video; Phase 6 Local integrations; Phase 7 Resolver ecosystem and expansion.
>
> **Vision review:** Keep the first release narrow (image workflow; platform-agnostic design with a macOS M3 Max/48 GB primary test baseline and a non-blocking Windows RTX A1000/4 GB target per [ADR-004](decisions/0004-initial-platform-and-hardware-matrix.md)) and make unsupported/ambiguous models abstain. Reconcile the resolver success thresholds (>90% in §13 versus ≥95% in §10), and treat the low-memory goal as recipe-specific, not a blanket guarantee. DMS-005 selected Rust + Tauri v2 and the isolated stable-diffusion.cpp worker (ADR-005).

### Phase 1 — Decisions and feasibility

#### DMS-023 · P2 · OPEN · Project governance
**Confirm the project name, licence, support policy, and security reporting**

**Acceptance criteria**:
- [ ] Check "dmstudio" availability (domain, GitHub org, package names, basic trademark search) and record the decision (vision §12, Q9).
- [ ] Confirm the project licence; `LICENSE` is currently MIT from the bootstrap, and any change requires an ADR (vision §12, Q8).
- [ ] Name a primary maintainer and backup for each release-critical area (release engineering, runtime upgrades, recipe review, security, each supported OS/GPU combination), or state plainly that support is best-effort (vision §5.6).
- [ ] Add `SECURITY.md` with a reporting channel and expected response, and document the issue-triage policy and runtime support window.

**Dependencies**: DMS-001 and DMS-003. Must be complete before DMS-030 packaging and the DMS-015 release.

#### DMS-021 · P1 · DONE · Feasibility spike (f2b1a85; retained evidence)
**Validate a native stable-diffusion.cpp worker spike**

**Acceptance criteria**:
- [x] On macOS Apple Silicon (Metal), run stable-diffusion.cpp in a separate worker process driven by a minimal parent process, and generate one image for one candidate architecture. (Original blank-output claim withdrawn; disabling batched CFG fixes the pinned runtime's Metal defect. Both worker paths now produce pixel-checked, visually inspected nonblank SD 1.5 output on the DMS-003 baseline; owner accepted corrected results.)
- [x] Build and run the spike on Windows (a CPU or Vulkan backend is enough) to surface platform-specific assumptions early. (Windows CPU and RTX A1000 CUDA CLI/FFI generation, crash probes, and cancellation passed native-device verification; the owner confirmed Windows verification. CUDA memory/placement evidence is in the research report.)
- [ ] **DEFERRED by owner (2026-10-27)**: Build and run the spike on Linux with CPU or Vulkan. Not an active DMS-021 closure blocker; resume when a native Linux test device/owner is available. No Linux support claim follows, and agents must not launch containers, VMs, or remote environments for verification.
- [x] Demonstrate that a worker crash or OOM is reported to the parent without terminating it. (Controlled SIGKILL probe; no real OOM induced.)
- [x] Compare driving the sd.cpp CLI/server against linking it as a library via FFI inside the worker (vision §12, Q1): progress callbacks, resident models, cancellation, build/packaging cost. (CLI and FFI results recorded in `docs/research/dms-021-native-worker-spike.md`.)
- [x] Assess whether an MLX path is needed for acceptable Apple Silicon performance compared with sd.cpp Metal (vision §12, Q6). (Assessment: MLX feasibility demonstrated, but necessity is not established; keep experimental rather than requiring it for the initial stack. Owner delegated the performance expectation and directed moving on. Provisional target and unverified benchmark follow-up recorded below; no speedup or target-attainment claim.)
- [x] Record findings, measurements, and hardware as input to DMS-005. (See `docs/research/dms-021-native-worker-spike.md`.)

**Dependencies**: DMS-003. Spike code is disposable and stays out of product source unless DMS-005 adopts it under the DMS-022 test gate.

**Windows manual test evidence and owner review (2026-10-26)**:

- **Environment**: Native Windows 11 Enterprise x64, Intel Core i7-12800H, NVIDIA RTX A1000 Laptop GPU (4 GB), driver 610.60, CUDA 12.6.68. Both CPU and CUDA builds use the pinned runtime and verified SD 1.5 checkpoint from the [research report](research/dms-021-native-worker-spike.md#windows-cpu-and-rtx-a1000-cuda-verification-2026-10-26).
- **Paths compared**: CLI launches `sd-cli.exe` in a subprocess and reloads the model per image; FFI loads `dms-sdcpp-bridge.dll` inside the isolated worker and reuses its model context. Neither selects the product integration yet.
- **Executed by the agent**: Both paths generated two 512x512 images with 20 steps, seed 42, prompt "a red paper kite in a blue sky", and batched CFG off. All outputs passed dimension/nonuniform-content checks; all four CUDA outputs were visually inspected by the agent. Both paths passed worker-kill and cancellation checks; all 11 harness tests passed. No real OOM was induced.
- **CUDA measurements**: CLI 12.303 s / 11.265 s per image; FFI 11.124 s / 9.172 s. Sampled device-wide peak VRAM was 2,367 MiB / 2,489 MiB respectively. CLI logs confirm CUDA computation with host-resident weights; the FFI path showed GPU activity but did not independently log parameter placement. These are feasibility observations, not a controlled benchmark or fully GPU-resident support claim.
- **Test command(s)**: Follow [Windows RTX A1000 CUDA output review and rerun](manual-testing.md#windows-rtx-a1000-cuda-output-review-and-rerun) for exact PowerShell commands, including generation, crash probes, cancellation, and GPU observation. Run from this worktree's repository root, not the main checkout.
- **Artifacts to review**: Open `tmp\dms021-windows-cuda-cli.png`, `tmp\dms021-windows-cuda-cli-2.png`, `tmp\dms021-windows-cuda-ffi-preview.png`, and `tmp\dms021-windows-cuda-ffi-2-preview.png`. Original FFI images are PPMs; previews are PNG conversions. CUDA stdout/stderr logs, `*-gpu.csv` samples, and `dms021-windows-cuda-results.json` remain in this worktree's ignored `tmp\`.
- **Pass criteria / what to observe**: Visible nonblank image content; two `image-content validation passed` messages and `worker completed` per generation command; `crash probe: parent survived`; explicit cancellation/failure with nonzero exit; CUDA device activity during inference. Host-resident weights are acceptable when documented.
- **Fail indicators**: Blank/corrupt output, missing CUDA device or DLL, OOM, unreported CPU computation, supervisor crash, or cancellation reported as success.
- **Owner confirmation**: The owner reported Windows verification, accepted the MLX images, deferred Linux verification, and delegated defining the performance expectation before moving on.

**Rust MLX trial (2026-10-27)**: Native Rust/C++ MLX bindings, not Python/Swift
inference; pinned candidate generated two visually inspected SDXL images at
512x512/20 steps in 10.620 s / 9.226 s. Peak process footprint was about 21.6 GB.
The same-weight sd.cpp comparison failed model detection, so these numbers cannot
rank engines or establish that MLX is required. Candidate maturity and product
integration remain unproven. See the [research assessment](research/dms-021-native-worker-spike.md#native-rust-mlx-trial-2026-10-27)
and [local image review/rerun steps](manual-testing.md#rust-mlx-sdxl-local-trial).

**Owner MLX acceptance (2026-10-27)**: Both generated images look fine.

**Closure assessment (2026-10-27)**: Bounded feasibility work is complete.
MLX is not established as necessary and remains an experimental option, not a
required product dependency. No additional inference language or product backend
was approved. Linux verification remains deferred, not passed.

**Provisional performance expectation** (agent-defined under owner delegation):
On the M3 Max/48 GB baseline, SDXL base at 1024x1024, 20 steps, batch 1,
resident model, completed denoising/VAE decode within 30 seconds. Measure the
median of five sequential generations after one warm-up, synchronize GPU work,
exclude model load/PNG saving, and report first-generation and model-load latency
separately. Require nonblank, visually usable output without OOM or silent backend
fallback. This is an interactive-use engineering goal, not a measured guarantee,
release gate, or claim about other models/devices.

**Carry-forward to DMS-005**: The 1024x1024 target is unverified. Resolve the
same-weight sd.cpp SDXL format-detection limitation and compare equivalent workloads
if MLX adoption is considered or the baseline misses the target. Do not block stack
evaluation on further upstream repairs. Closure recorded in `f2b1a85`; this
completed-ticket detail is retained as the DMS-005 evidence handoff.

#### DMS-005 · P1 · DONE (2026-10-27) · Engineering foundation
**Select the implementation stack, desktop shell, and worker integration**

**Acceptance criteria**:
- [x] Compare viable languages, desktop shells, and UI/core integration approaches against the approved product boundary and platform matrix; evaluate Tauri alongside reasonable alternatives without presuming it is selected.
- [x] Select options that build for macOS, Windows, and Linux; isolate platform-specific components behind interfaces (NFR-8, ADR-002). Linux runtime support remains unclaimed pending native-device validation.
- [x] Decide the Rust core, Tauri v2 shell, worker protocol, stable-diffusion.cpp C API integration, and MLX status using DMS-002 and DMS-021 evidence.
- [x] Decide per-platform/backend worker artifacts are pinned and fetched during first-run setup, with signature/digest verification and local retention (NFR-2).
- [x] Record the rationale and alternatives in ADR-005; update the architecture and tech-stack sections of `docs/agents/OVERVIEW.md` and the product vision.

**Dependencies**: DMS-001, DMS-002, DMS-003, and DMS-021.

**Workflow state**: Decision and documentation are complete; this documentation
commit closes the ticket.

**Decision (owner-approved 2026-10-27)**: Rust application core/resolver; Tauri
v2 shell with a TypeScript web frontend (specific UI library deferred to DMS-022);
an isolated persistent Rust worker calling the pinned stable-diffusion.cpp C API
through a C ABI adapter; versioned length-prefixed JSON over stdio; platform and
backend-specific signed artifacts downloaded during first-run setup and retained offline.
Initial tested backend targets remain macOS Metal and Windows CUDA. Linux is a
build target only until native runtime validation. MLX remains experimental and
is not required. See [ADR-005](decisions/0005-rust-tauri-inference-worker.md)
and the [architecture/flow diagrams](architecture/dms-005-stack-architecture.drawio.xml).

**DMS-021 input (2026-10-27)**: Corrected macOS Metal and Windows CPU/CUDA
worker results are owner-confirmed. Rust MLX can generate SDXL on the tested Mac,
but its low-adoption pipeline/binding fork remains experimental and no matched
performance advantage was established. Evaluate Rust/C++ routes first, per owner
direction. DMS-021 feasibility assessment is complete; DMS-005 selected the
product stack in ADR-005. Use DMS-021's provisional 30-second resident
SDXL 1024x1024/20-step goal, explicitly unverified at that resolution. Retain the
matched-comparison limitation; require performance evidence before claiming MLX
is necessary or adopting it on performance grounds.

### Phase 2 — Resolver, hardware, and UI foundation

#### DMS-024 · P1 · DONE (2026-10-28) · Worker runtime
**Implement the worker supervisor and protocol**

**Acceptance criteria**:
- [x] Implement the worker protocol selected in DMS-005 (versioned, framed messages) with contract tests.
- [x] Spawn the worker build matching the selected backend behind a platform-neutral supervisor; refuse unsupported backends with an actionable error. Native Metal build/smoke passed on macOS; native CUDA build/smoke passed on the Windows RTX A1000 baseline.
- [x] Keep a model resident between jobs, unload it after a configurable idle TTL, and serialize jobs per worker.
- [x] Stream progress events and support cancellation by terminating the isolated worker process.
- [x] On crash, OOM, or hang: mark the job failed, capture stderr/diagnostics, restart on the next job, and keep the core and UI running (NFR-3). Automatic OOM retry remains disabled until DMS-010 provides validated profiles.
- [x] Add automated tests with a fake worker for crash, hang, timeout, and malformed messages.

**Implementation note**: Local worker source and native bridge are in
`apps/inference-worker/`; supervisor and protocol live in
`crates/dmstudio-worker/`. The versioned wire contract is
[`architecture/dms-024-worker-protocol.md`](architecture/dms-024-worker-protocol.md).
Signed artifact publishing, first-run downloads, and verification are deferred
to DMS-030 by owner-approved scope. Owner native app verification passed on
2026-10-28 on both macOS and Windows. Implementation landed in `4395bda`.

**Windows validation (2026-10-28)**: Pinned runtime commit and SD 1.5 checkpoint
hash matched. Product CUDA bridge/worker and native debug desktop builds passed;
12 protocol/supervisor tests, six UI tests, and three desktop-core tests passed.
The native supervisor smoke test generated a non-uniform 512x512 image with
progress in 11.28 seconds. GPU telemetry reached 100% utilization and sampled
2,367 MiB memory use. The owner confirmed missing-bridge guidance, recovery
after restoring the bridge, tab switching, and window functionality. Logs are
retained locally under `tmp/dms024-validation/`; image and PNG preview are under
`tmp/dms024-native-smoke/`. Validation used Node 24.18.0 rather than pinned
24.16.0; the project pin is unchanged. This is bounded SD 1.5 evidence, not
general model support or a performance benchmark.

**Dependencies**: DMS-005, DMS-021, and DMS-022.

#### DMS-009 · P1 · DONE (2026-10-28; a5ab8dd) · Model detection
**Implement content-based detection with safe abstention**

**Acceptance criteria**:
- [x] Read SafeTensors headers and GGUF metadata without loading model weights.
- [x] Treat model files as untrusted input: bound header sizes and allocations, reject malformed input safely, and exercise both parsers with stable-Rust deterministic randomized/mutation, truncation, and resource-limit tests. Owner approved this replacement for nightly-only fuzzing on 2026-10-28; no sanitizer/coverage-guidance equivalence is claimed.
- [x] Never deserialize checkpoint suffixes (`.ckpt`, `.pt`, `.bin`); reject them before parsing.
- [x] Identify the supported architecture from recipe rules and report recognized component roles, GGUF quantization types, evidence, and confidence; unknown role/quantization remains unknown.
- [x] Return unknown or ambiguous for unsupported, conflicting, incomplete, or insufficient-evidence matches; never silently select a recipe from a filename alone.
- [x] Meet the numerical D1/D2 held-out artifact-corpus gates from vision §9, reporting precision, recall, and abstention separately; no confident false positives in regression fixtures. Round-two D1 3/3, D2 4/4, negative abstention 3/3; small correlated samples, not population accuracy.
- [x] Run the existing versioned fixture corpus as a regression test for recipe changes.

**Validation checkpoint (2026-10-28)**: Added 23 complete model-derived metadata
headers with pinned provenance and licenses. The first evaluation exposed an
FP8 FLUX namespace gap; all 13 first-round artifacts became development data
after the recipe fix. A new ten-artifact post-fix evaluation passed D1 3/3,
D2 4/4, supported precision/recall 7/7, and negative abstention 3/3, with zero
confident false positives. Exact duplicate headers do not inflate gate
denominators; source/model correlations and narrow GGUF coverage are disclosed.
Also corrected native GGUF dimension order and replaced the nightly-only harness
with stable-only parser-hardening tests under explicit owner approval.

The owner supplied passing Windows output for the documented resolver commands
and full `make check` on 2026-10-28. Native macOS revalidation of `a5ab8dd`
also passed on 2026-10-28: all 20 targeted tests, 8,192 deterministic parser
cases, and the full project gate (41 product Rust tests and six UI tests).
The owner accepted the result and directed recording completion. Logs remain in
`tmp/dms009-macos-revalidation/`. These corpus percentages are not statistically
established catalog-wide accuracy; the macOS rerun reproduces the existing
evaluation, not a fresh held-out experiment.
See the [resolver baseline](research/dms-006-resolver-baseline.md).

**Dependencies**: DMS-007.

#### DMS-010 · P1 · IN PROGRESS (2026-10-28) · Hardware fit
**Measure conservative memory-fit estimates for supported image recipes**

**Acceptance criteria**:
- [x] Detect the GPU model/vendor, available VRAM or unified memory, and system RAM (FR-17) behind a platform-neutral interface; clearly distinguish unavailable or uncertain hardware data.
- [x] Model Apple Silicon unified memory (including the GPU working-set limit and memory used by other apps) separately from discrete VRAM; never present one as the other.
- [ ] Measure peak memory by supported recipe, quantization, and resolution on a disclosed initial test matrix.
- [x] Show Fits / Fits with offload / Won’t fit / Unknown, with the estimate and its evidence/limits available to the user.
- [x] Add validated offload profiles only where measured and expose them to DMS-024's OOM retry; do not imply that every low-memory configuration (e.g., 16 GB Macs, 4–8 GB GPUs) can run every supported recipe.
- [ ] Exercise the §13 OOM target for jobs labeled Fits/Fits with offload, and document results and unsupported combinations.

**Dependencies**: DMS-024 and at least one supported recipe from DMS-007. This can progress alongside DMS-009.

**Implementation checkpoint (2026-10-28)**: Added platform-specific hardware
snapshots, an exact-profile fit classifier, a minimal Models-panel reference
check, and profile-gated CPU-offload handling. A macOS-only sampler now records
`rusage_info_v4` worker physical-footprint lifetime maxima for five sequential
SD 1.5 generations per mode on the M3 Max: 5,182,771,736 bytes standard and
6,687,020,456 bytes with CPU parameter offload. These are exploratory process
high-water marks, not per-generation or GPU-only peaks, and do not establish
safe requirements. At that initial checkpoint the profile registry remained empty. No §13
OOM-rate claim, validated production offload profile, or Windows native
verification is made. The owner confirmed the Models-panel Unknown/hardware
display on the native M3 Max desktop. See the
[research record](research/dms-010-hardware-fit.md) and
[manual runbook](manual-testing.md#dms-010-hardware-fit-and-offload).

**Repeatability checkpoint (2026-10-28)**: Completed 36/36 native macOS jobs
in separate calibration and verification series over 12 fresh workers, with
zero reported OOMs or other failures. Jobs are labeled `Unknown`; they do not
count toward §13. Persisted provenance and attempt/outcome records are under
`tmp/dms010-repeatability/1793202057-68844/`. Owner evidence review passed. Profile
activation was blocked on binding evidence to the exact checkpoint,
runtime/backend, and workload settings and defining an appropriate
unified-memory/GPU requirement.

**Exact-workload follow-up**: Generic code now matches checkpoint/native-build
SHA-256, backend/policy, prompt, steps, dimensions, quantization, GPU identity,
and total RAM against validated schema-v1 JSON data. Actual generation hashes
files and rejects setting/identity mismatches; changing measured identity
restarts the resident worker. The frozen standard budget is 7 GiB, calibration
maximum × 1.25 + 1 GiB rounded up; this is policy headroom, not measured GPU
allocation. CPU offload remains unregistered because it used more process
footprint on this Mac. The UI discloses an exact-reference forecast, not an
imported model's readiness; other devices/workloads/builds remain `Unknown`.
The separate frozen-candidate evaluation passed 60/60 attempted `Fits` jobs
(12 cold, 48 resident), zero reported OOMs/other failures, with maximum
5,143,007,648-byte footprint below the unchanged 7 GiB budget. This is an
observed rate, not a population guarantee; previous `Unknown` jobs are excluded.
The owner supplied passing final macOS desktop output: measured bridge
reported Fits with the 7 GiB shared budget and exact workload; missing bridge
reported Unknown with a verification error, no budget, and unavailable-worker
guidance. The scoped macOS baseline is complete.

**Windows validation (2026-10-28)**: Agent-run native validation passed on the
RTX A1000 Laptop GPU: full `make check` (67 product Rust tests, ten UI tests;
one native test ignored by default on Windows), rebuilt CUDA bridge, native
debug/no-bundle desktop build, and the separately enabled SD 1.5 512x512,
20-step supervisor smoke with progress and a complete nonuniform image.
The smoke test took 177.30 seconds including identity verification; this is
not an inference benchmark. Actual native Models-panel text and IPC responses
confirmed 4 GiB discrete VRAM, separate system RAM, `Unknown`, and no memory
requirement. The missing-bridge control showed the verification error and
generation-unavailable guidance without a budget; navigation also passed.
Evidence and screenshots remain under
`tmp/dms010-windows-validation/20261028-224749/`. Node was 24.18.0 rather than
pinned 24.16.0; the pin is unchanged. No CUDA fit/offload profile or Windows
§13 denominator is claimed. Owner review remains pending; no global completion
claim.

**Expanded Windows measurement scope (2026-10-28)**: The owner requested CUDA
standard/CPU-offload measurements rather than scoped Mac-only closure.
The native study completed 36/36 `Unknown` jobs (12 cold, 24 resident across
12 workers), zero reported OOMs/other failures, and valid images and
PID-attributed memory traces. Evidence:
`tmp/dms010-windows-study/1793210052-25604/`. Standard mode's runtime auto-fit
already selects CPU parameter placement; explicit offload had identical GPU
maxima, so no additional offload advantage is established.
WDDM sampled maxima were 2,615,193,600 bytes dedicated, 2,933,915,648 shared,
and 5,549,109,248 committed. They cannot be treated as isolated CUDA device
allocation peaks or summed with RAM as independent pools. Host/device/paging
attribution is insufficient to freeze a defensible CUDA fit budget.
No CUDA profile or rated evaluation was enabled; both Windows fit-class
denominators remain zero. The open measurement/OOM criteria reflect this
expanded Windows scope, not failure of the separately completed Mac 0/60 gate.
Completed checkboxes describe implemented reporting, four-state handling,
and safe offload gating, not a production offload profile or owner acceptance.
The research record contains the explicit validated/unvalidated matrix and
activation prerequisites. Owner review remains pending; DMS-010 stays open.

**CUDA allocation-attribution follow-up (2026-10-28)**: Owner-approved opt-in
CUPTI tracing and native live-read/clean-shutdown checks now accompany the
WDDM sampler. A fresh 36/36-job study passed with no reported OOMs/other
failures, valid images, unchanged inputs, and 12 balanced final worker
traces. Both standard and offload peaked at 2,524,586,240 requested device
bytes and 2,851,326,080 pinned-host bytes; no managed memory or extra offload
advantage was observed. Evidence and four PNG previews:
`tmp/dms010-windows-study/1793212249-34472/`. Intermediate failures are
preserved separately, not pooled. Public API attribution excludes hidden
driver/context/module overhead and is not a paging measurement.
A calibration-only 3.75 GiB GPU / 9 GiB system budget is proposed for review,
not frozen or registered. The next approval is for freezing an exact
candidate and a separate uninstrumented 60-job evaluation before activation.
Windows remains Unknown; rated denominators remain zero. The open criteria
and owner-review requirements are not closed by the attributed study.

**Frozen candidate evaluation (2026-10-29)**: Owner-approved 3.75 GiB GPU /
9 GiB system candidate was frozen before a new uninstrumented 60-slot run.
It **did not pass**: 12 cold `Fits` jobs completed, zero reported OOMs/other
failures, while all 48 resident slots were ineligible. Raw resident free VRAM
was 3,747 MiB, below the unchanged 3,840 MiB full budget; system RAM remained
sufficient. Candidate/model/bridge identities were unchanged, images/counters/
placement/shutdown checks passed for attempted jobs, and all 60 planned slots
are recorded. Evidence: `tmp/dms010-windows-rated/1793247929-36784/`.
The observed candidate rate is 0/12, not 0/60, and the complete denominator
requirement failed. No budget lowering or worker-memory add-back was used.
A reviewed resident-admission/headroom policy and another independently frozen
evaluation remain necessary. No production activation; DMS-010 stays open.

### Phase 3 — Curated image workflow

#### DMS-025 · P1 · OPEN · Local data
**Implement the model registry, app data layout, and credential storage**

**Acceptance criteria**:
- [ ] Define the logical model registry (SQLite per vision §7 unless DMS-005 decided otherwise): models, components, content hashes, sources, recipe revisions, detection evidence, and status.
- [ ] Define the per-OS app data/cache layout and versioned schema migrations.
- [ ] Persist user settings.
- [ ] Store catalog credentials (Hugging Face token, later CivitAI key) in the OS credential store, never in plain-text config or logs.
- [ ] Add automated tests for migrations, concurrent access, and recovery from a missing or corrupted database.

**Dependencies**: DMS-022.

#### DMS-011 · P1 · OPEN · Model storage
**Implement reliable downloads and a deduplicated component store**

**Acceptance criteria**:
- [ ] Download declared model/component files with progress, resumability where the source supports it, and integrity verification when checksums are available.
- [ ] Store files content-addressably, register them in the DMS-025 registry, and deduplicate shared components without corrupting active downloads.
- [ ] Handle interruption, insufficient disk space, missing checksums, and source errors with actionable messages.
- [ ] Preserve source, checksum/provenance, and license metadata without claiming independent license verification.
- [ ] Add automated tests for interrupted/resumed downloads, deduplication, and failed integrity checks.

**Dependencies**: DMS-007 and DMS-025.

#### DMS-012 · P1 · OPEN · Dependency resolution
**Plan and fetch required model components from recipes**

**Acceptance criteria**:
- [ ] Given a detected model and local store, produce a deterministic dependency plan with required/missing components, sources, sizes where known, and unresolved items.
- [ ] Reuse compatible local components and identify uncertain compatibility instead of silently treating it as verified.
- [ ] Require user confirmation before downloading the plan; report gated, unavailable, or unsupported sources explicitly.
- [ ] Download/register the resolved bundle through DMS-011 and preserve recipe revision/provenance.
- [ ] Test complete, partial, ambiguous, and already-cached bundles.

**Dependencies**: DMS-009 and DMS-011.

#### DMS-013 · P1 · OPEN · Model ingestion
**Support local import and Hugging Face discovery**

**Acceptance criteria**:
- [ ] Import local files/folders without moving originals, with an optional copy or link into the store (FR-6); register detected models and unsupported/ambiguous files with their status.
- [ ] Search and display Hugging Face results with source, file, license metadata, and detection/fit status where known; show licenses prominently and flag non-commercial terms.
- [ ] Authenticate gated Hugging Face downloads using credentials stored via DMS-025.
- [ ] Use the same resolver and dependency-plan path for catalog and local models.
- [ ] Handle missing metadata, unavailable range requests, gated downloads, and upstream API failures with explicit explanations.
- [ ] Keep catalog claims scoped to tested architectures/files and document source-specific coverage.

**Dependencies**: DMS-009, DMS-012, and DMS-025. Use DMS-010 fit results when available; otherwise report fit as unknown rather than blocking ingestion.

#### DMS-026 · P1 · OPEN · Generation UI
**Build the text-to-image screen and job queue**

**Acceptance criteria**:
- [ ] Generate text-to-image with recipe defaults and resolution presets (FR-11).
- [ ] Expose advanced overrides: seed, steps, CFG, sampler, negative prompt; LoRA only if DMS-001 put it in scope (FR-13).
- [ ] Provide a job queue with live step progress, cancellation, and previews where the runtime supports them (FR-14).
- [ ] Surface worker errors from DMS-024 as actionable, recoverable messages.
- [ ] Add automated tests for job state transitions and a manual test for cancellation and worker crash mid-generation.

**Dependencies**: DMS-008, DMS-012, and DMS-024.

#### DMS-027 · P1 · OPEN · Gallery
**Save outputs with reproducibility metadata and support re-runs**

**Acceptance criteria**:
- [ ] Embed generation metadata in outputs (PNG text chunks): prompt, parameters, seed, model/component hashes, recipe revision, and runtime version.
- [ ] Browse outputs in a gallery and "re-run with these settings" (FR-15).
- [ ] When a referenced model or recipe is missing or changed, explain the difference instead of silently substituting.
- [ ] Add automated tests for metadata round-trip and re-run behavior.

**Dependencies**: DMS-026.

#### DMS-028 · P1 · OPEN · Output parity
**Validate recipes against fixed-seed reference outputs**

**Acceptance criteria**:
- [ ] Produce fixed-seed reference outputs (ComfyUI or upstream) for each initial stable recipe, with documented provenance.
- [ ] Define and document the comparison method and perceptual-similarity threshold (NFR-4).
- [ ] Automate the comparison where hardware is available; record hardware, runtime, and recipe versions.
- [ ] Prevent a recipe from being marked stable unless it passes.

**Dependencies**: DMS-007 and DMS-024.

#### DMS-029 · P1 · OPEN · Recipe trust
**Implement the minimum recipe-index trust and rollback for the first release**

**Acceptance criteria**:
- [ ] Verify the signature and hashes of a versioned recipe index, and pin each app release to a known-good revision.
- [ ] Keep the last verified local snapshot; reject updates that fail signature, schema, or compatibility checks with an explanation; support rollback.
- [ ] Allow local recipe import only with an explicit untrusted-content warning.
- [ ] Alternatively, bundle recipes with the app and gate remote updates until this is complete; record which option the release uses.
- [ ] Add tests for tampered, stale, incompatible, and rolled-back indexes.

**Dependencies**: DMS-007. DMS-019 owns the broader public ecosystem process.

#### DMS-030 · P1 · OPEN · Distribution
**Package, sign, and update the desktop app**

**Acceptance criteria**:
- [ ] Produce signed installers/packages for each platform advertised as supported (NFR-5): Developer ID signing and notarization for macOS first; Windows and Linux signing when those platforms are advertised.
- [ ] Meet the NFR-2 installer-size target or record the deviation; if DMS-005 chose first-run backend download, download and verify the GPU backend for the detected vendor.
- [ ] Define the app update and runtime/backend upgrade path, including pinning and rollback.
- [ ] Build releases reproducibly in CI; manually test install, upgrade, and uninstall on each advertised combination.

**Dependencies**: DMS-005, DMS-023, and DMS-024.

#### DMS-014 · P1 · OPEN · First image workflow
**Deliver the first end-to-end desktop image-generation path**

**Acceptance criteria**:
- [ ] A new user on the supported matrix can import or discover a supported image model, understand fit/dependencies, obtain required files, and generate an image entirely through the desktop app.
- [ ] Fixed-seed reference validation (DMS-028) passes through the full app path for each initial stable recipe.
- [ ] `docs/manual-testing.md` covers the full workflow, including failure and cancellation paths.

**Dependencies**: DMS-010, DMS-013, DMS-027, and DMS-028.

#### DMS-015 · P1 · OPEN · First release readiness
**Harden and document the supported image release**

**Acceptance criteria**:
- [ ] Publish the exact tested OS/GPU/backend/recipe matrix, known limitations, support boundary (per DMS-023), and manual test results.
- [ ] Verify offline generation after models are downloaded and no telemetry is sent by default.
- [ ] Verify worker crash/OOM recovery and the documented fit/OOM gate on the release matrix.
- [ ] Demonstrate the target install-to-first-image time (<5 minutes excluding model download) with release installers on disclosed supported hardware.
- [ ] Release only DMS-030 signed artifacts for platforms actually tested; do not advertise untested combinations.
- [ ] Confirm DMS-029 recipe trust is complete, or that remote recipe updates are gated.
- [ ] Update `STATUS.md`, `CHANGELOG.md`, `requirements.md`, `manual-testing.md`, `README.md`, and `dev-setup.md` as applicable.

**Dependencies**: DMS-014, DMS-023, DMS-029, and DMS-030.

### Phase 4 — Catalog expansion

#### DMS-016 · P2 · OPEN · Catalog expansion
**Add CivitAI with safe content and access handling**

**Acceptance criteria**:
- [ ] Integrate the public API with source-specific errors and explicit handling for gated/authenticated content; store API keys via DMS-025.
- [ ] Enable the NSFW filter by default and provide clear user-visible controls consistent with the vision.
- [ ] Measure detection and coverage separately for CivitAI results and supported file types.
- [ ] Document API terms, credentials handling, limitations, and supported content behavior.

**Dependencies**: DMS-015.

### Phase 5 — Video

#### DMS-017 · P2 · OPEN · Video generation
**Add a measured, low-memory video workflow**

**Acceptance criteria**:
- [ ] Select and validate initial video recipes only after image-resolution and fit gates pass.
- [ ] Constrain frames, FPS, and resolution to recipe-valid values and present validated offload settings.
- [ ] Support long-job progress, cancellation, output metadata, and recovery from worker failure.
- [ ] Demonstrate the vision’s 3–5 second clip target on low-memory supported hardware (vision §10) with documented settings, or revise the claim based on evidence.

**Dependencies**: DMS-015 and passing fit/resolution release gates. **Epic**: split into recipe, fit, and UI tickets before starting.

### Phase 6 — Local integrations

#### DMS-018 · P2 · OPEN · Local API
**Expose a secure local HTTP API and headless mode**

**Acceptance criteria**:
- [ ] Specify and test the OpenAI-compatible `POST /v1/images/generations` endpoint plus native model, job, and download endpoints (FR-23, FR-24).
- [ ] Support headless mode (server only, no UI; FR-26).
- [ ] Use secure defaults: bind to loopback, validate the Host header against DNS rebinding, no permissive CORS, and require a token for any non-loopback binding; document the threat model.
- [ ] Keep the service usable headlessly without making API work a dependency of the first desktop release.
- [ ] Document and test integration with an independent client.

**Dependencies**: DMS-015.

#### DMS-031 · P2 · OPEN · MCP
**Add an MCP server for supported operations**

**Acceptance criteria**:
- [ ] Expose `generate_image`, `list_models`, and `job_status` (and `generate_video` once Phase 5 ships) with bounded, documented inputs (FR-25).
- [ ] Return image content and file paths, with useful job and error responses.
- [ ] Demonstrate "chat → image" from LM Studio via MCP.

**Dependencies**: DMS-018.

#### DMS-032 · P2 · OPEN · Prompt enhancement
**Support optional prompt enhancement through an external LLM endpoint**

**Acceptance criteria**:
- [ ] Let the user configure any OpenAI-compatible endpoint (e.g., LM Studio at `localhost:1234/v1`); disabled by default.
- [ ] Make clear when prompts are sent to a non-local endpoint.
- [ ] Degrade gracefully when the endpoint is unavailable or slow.
- [ ] Demonstrate "chat → image" from the built-in UI.

**Dependencies**: DMS-015. A bundled llama.cpp worker and VRAM-aware multi-worker scheduling (FR-21b, FR-22) need a separate follow-up ticket if justified.

#### DMS-033 · P3 · OPEN · LM Studio interoperability
**Opt-in import from the LM Studio model directory**

**Acceptance criteria**:
- [ ] Let the user opt in to scanning LM Studio's model directory, using only documented locations or a user-selected path.
- [ ] Register supported files through the shared resolver path without moving them; report unsupported files as such.
- [ ] Do not depend on undocumented LM Studio behavior.

**Dependencies**: DMS-013 and DMS-015.

### Phase 7 — Resolver ecosystem and expansion

#### DMS-019 · P3 · OPEN · Resolver ecosystem
**Publish and govern the independent resolver and recipe ecosystem**

**Acceptance criteria**:
- [ ] Publish the resolver library and language-neutral specification with compatibility and versioning guarantees.
- [ ] Establish signed-index release, verification, pinning, rollback, review, deprecation, and vulnerability-reporting processes.
- [ ] Provide contribution guidance and CI for schema, fixture, dependency, runtime-compatibility, and reference-generation validation.
- [ ] Demonstrate one independent integration or external recipe contribution without requiring a desktop-app release.
- [ ] Track adoption, recipe review latency, and stale/deprecated recipe rate.

**Dependencies**: DMS-006, DMS-007, DMS-029, and DMS-015. The contract and resolver implementation are Phase 1/2 work; this ticket covers public release and ecosystem governance. **Epic**: split before starting.

#### DMS-020 · P3 · OPEN · Editing and platform expansion
**Evaluate post-launch modalities and additional hardware platforms**

**Acceptance criteria**:
- [ ] Use user evidence and maintainer/test-owner capacity to prioritize image-to-image, editing, LoRA, image-to-video, or additional OS/GPU combinations (e.g., Windows/Linux with NVIDIA, AMD, or Intel) not covered by the first release.
- [ ] For each selected capability, define a tested model/runtime/hardware matrix and measurable exit criteria before implementation.
- [ ] Do not advertise platform parity or general model compatibility without corresponding test evidence and an identified test owner.

**Dependencies**: DMS-015 and a scope decision based on observed use and maintenance capacity.

**DMS-001 scope decision (2026-10-25)**: LoRA application is explicitly deferred here, not part of the first release.

---

*Add new tickets to their phase section using the next sequential ID (next: DMS-035). Keep tickets ordered by dependencies within each phase; IDs reflect creation order, not sequence.*

---

## Recently closed

| Date | Ticket | Title | Commit |
|------|--------|-------|--------|
| 2026-10-28 | DMS-009 · DONE | Bounded SafeTensors/GGUF detection, recipe matching, stable parser hardening, and bounded artifact-corpus gates; owner Windows verification and native macOS revalidation passed. No catalog-wide accuracy claim. | a5ab8dd |
| 2026-10-28 | DMS-024 · DONE | Implemented the isolated worker protocol/supervisor and native bridge; macOS Metal and Windows CUDA smoke tests and owner desktop verification passed. Signed artifact distribution remains DMS-030. | 4395bda |
| 2026-10-27 | DMS-008 · DONE | Added versioned Tauri health/capability IPC, typed frontend validation, recoverable connection errors, and Models/Generate/Settings navigation. Automated tests, full `make check`, and owner native startup/navigation/disconnect-reconnect smoke test passed; worker supervision remains DMS-024. | 52e23e6 |
| 2026-10-27 | DMS-007 · DONE | Defined strict YAML recipe schema v1 with resolver/runtime compatibility, immutable revisions, data-only allowlists, validation rules, and experimental fixtures for the initial architecture candidates; owner manual verification passed. Unknown support settings remain unspecified. | e1ae673 |
| 2026-10-27 | DMS-034 · DONE | Grouped desktop source under `apps/desktop/`, retained prefixed resolver names, isolated `spikes/native-worker/`, and documented future placement rules in ADR-008. Root commands preserved; product gate, 11 spike tests, and owner desktop smoke passed. Native inference runtime was not rebuilt/rerun; other-platform verification is not claimed. | ccad399 |
| 2026-10-27 | DMS-006 · DONE | Defined the standalone resolver contract and detection baseline; added a conservative SafeTensors prototype, provenance-noted fixtures, and documented source/range probes and limitations. | d5cdaaf |
| 2026-10-27 | DMS-021 · DONE | Native worker feasibility and Rust MLX trial; owner-accepted outputs, Linux deferred, unverified performance target carried to DMS-005. | f2b1a85 |
| 2026-10-26 | DMS-004 · DONE | Reconciled the resolver gate at ≥95% eligible supported-bundle resolution; defined held-out detection metrics and gates, unknown/ambiguous abstention, and hardware-specific OOM limits. | 2704c35 |
| 2026-10-26 | DMS-003 · DONE | Confirm initial platform and hardware test matrix: macOS M3 Max/48 GB as the release-blocking baseline; Windows RTX A1000/4 GB as a non-blocking target; Intel Macs and Linux excluded; other Apple Silicon best-effort. [ADR-004](decisions/0004-initial-platform-and-hardware-matrix.md). | fdde16e |
| 2026-10-27 | DMS-005 · DONE | Selected Rust core, Tauri v2 shell, and isolated stable-diffusion.cpp worker; recorded ADR-005 and architecture diagrams. | 74ecc51 |
| 2026-10-27 | DMS-022 · DONE | Pinned Rust, frontend, and native C++ toolchains; scaffolded Tauri/React app; added product checks and macOS/Windows/Linux CI. Owner passed native macOS smoke. ADR-006/007. | 1284943 |
| 2026-10-26 | DMS-002 · DONE | Evaluated zig-ai; owner chose independent implementation with zig-ai as inspiration/reference. [Research](research/dms-002-zig-ai-evaluation.md); [ADR-003](decisions/0003-independent-implementation-zig-ai-reference.md). DMS-005 later selected the product stack. | bec949d |
| 2026-10-25 | DMS-001 · DONE | Confirm first-release product boundary: SD 1.5, SDXL, FLUX.1 candidates; LoRA application deferred. Approved boundary: vision §5.5. | 4c6bdc1 |
| 2026-10-25 | — | ai-sdlc-bootstrap scaffold | 2b81343 |

*When a ticket is closed: move it to this table, set the commit hash, and remove it from the Open section. Keep the last ~20 closures here; archive older ones to `docs/CHANGELOG.md`.*
