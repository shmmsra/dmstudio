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

| Status        | Meaning                                      |
| ------------- | -------------------------------------------- |
| `OPEN`        | Ready to work on, not yet started            |
| `IN PROGRESS` | Actively being worked on — note session date |
| `BLOCKED`     | Cannot proceed — reason and blocker recorded |
| `DONE`        | Complete and committed — note commit hash    |
| `REJECTED`    | Will not implement — reason recorded         |

## Priority legend

| Priority | Meaning                                                    |
| -------- | ---------------------------------------------------------- |
| **P0**   | Blocking — nothing else should be worked on until resolved |
| **P1**   | High — next logical thing to do in the current phase       |
| **P2**   | Medium — important but not urgent; can wait one session    |
| **P3**   | Low — nice to have; do it when there's slack               |

---

## Ticket ID convention

Tickets use the prefix `DMS-NNN`, numbered sequentially (e.g. `DMS-001`, `DMS-002`). When closing, reference the ticket ID in the commit message: `feat(scope): dms-042 add retry logic`.

---

## Open Issues

> **Proposed order, not a schedule.** These candidates translate the draft product vision (v0.4) into dependency-aware work. The first-release product boundary is owner-approved in DMS-001; other decisions remain open unless explicitly recorded. Phase numbers are canonical across this tracker, `docs/requirements.md`, and §10 of the vision: Phase 0 Bootstrap; Phase 1 Decisions and feasibility; Phase 2 Resolver, hardware, and UI foundation; Phase 3 Curated image workflow; Phase 4 Catalog expansion; Phase 5 Video; Phase 6 Local integrations; Phase 7 Resolver ecosystem and expansion.
>
> **Vision review:** Keep the first release narrow (image workflow; platform-agnostic design with a macOS M3 Max/48 GB primary test baseline and a non-blocking Windows RTX A1000/4 GB target per [ADR-004](decisions/0004-initial-platform-and-hardware-matrix.md)) and make unsupported/ambiguous models abstain. Reconcile the resolver success thresholds (>90% in §13 versus ≥95% in §10), and treat the low-memory goal as recipe-specific, not a blanket guarantee. DMS-005 selected Rust + Tauri v2 and the isolated stable-diffusion.cpp worker (ADR-005).

### Phase 1 — Decisions and feasibility

#### DMS-023 · P2 · DONE (2026-11-04; 32165e7) · Project governance

**Confirm the project name, licence, support policy, and security reporting**

**Acceptance criteria**:

- [x] Check "dmstudio" availability (domain, GitHub org, package names, basic trademark search) and record the decision (vision §12, Q9). `dmstudio.com` is registered and the `DMStudio` GitHub organization exists; the exact npm package lookup was not found. The crates.io lookup was blocked, and public trademark searches were inconclusive, not legal clearance. Keep the current "DM Studio" name for now; no domain or organization is being claimed or acquired.
- [x] Confirm the project licence; `LICENSE` remains MIT from the bootstrap (vision §12, Q8). Superseded by DMS-093: PolyForm Shield 1.0.0 (ADR-044), then by DMS-094: PolyForm Strict 1.0.0 (ADR-045).
- [x] Name a primary maintainer and backup for each release-critical area (release engineering, runtime upgrades, recipe review, security, each supported OS/GPU combination), or state plainly that support is best-effort (vision §5.6). Shivam Mishra remains the project owner and current test owner; no backups are named, so support is best-effort. The existing macOS-primary and non-blocking Windows test matrix remains unchanged; Linux and Intel Macs are outside the initial support boundary.
- [x] Add `SECURITY.md` with a reporting channel and expected response, and document the issue-triage policy and runtime support window. GitHub private vulnerability reporting is the designated channel when enabled for the hosted repository; do not disclose vulnerability details publicly. Acknowledgment and remediation are best-effort with no response-time or runtime-support SLA; support targets the latest release with its pinned runtime. Feature and bug prioritization remains in this in-repository tracker.

**Owner context (2026-11-04)**: No standalone public launch or custom domain is
planned now; the project may be open source and use GitHub Pages. The current
name and MIT license remain unchanged; no brand filing or namespace acquisition
is planned. Keep governance and support commitments minimal.

**Dependencies**: DMS-001 and DMS-003. Must be complete before DMS-030 packaging and the DMS-015 release.

#### DMS-094 · P1 · DONE (2026-12-22; a9c11d8) · PolyForm Strict license before publication

**Restrict DM Studio to noncommercial experimentation and personal use**

**Acceptance criteria**:

- [x] Replace PolyForm Shield with PolyForm Strict 1.0.0 and a copyright line in `LICENSE`; use `LicenseRef-PolyForm-Strict-1.0.0` in the Cargo workspace and update the README and repository map ([ADR-045](decisions/0045-polyform-strict-license.md)).
- [x] Rewrite the unpublished `main` history so no commit carries Shield, preserving authors, committers, timestamps, messages and all other content; update Markdown citations of earlier commits to the rewritten IDs. Per-commit verification confirmed only these edits.
- [x] State in the README that outside contributions are not accepted and remove the roadmap section.
- [x] `make check` passes on the rewritten history.
- [ ] Owner recreates the hosted repository and pushes the rewritten `main` before making it public.

**Owner context (2026-12-22)**: The owner wants DM Studio used only for
experimentation and personal, noncommercial use. The repository was still
private and unshared.

**Dependencies**: Supersedes DMS-093 (ADR-044).

#### DMS-093 · P1 · DONE (2026-12-21; 843aa16) · PolyForm Shield license before publication

**Relicense DM Studio so the public repository cannot be used for competing products**

**Acceptance criteria**:

- [x] Replace MIT with PolyForm Shield 1.0.0 and its required copyright notice in `LICENSE`; use `PolyForm-Shield-1.0.0` in the Cargo workspace and update the README and repository map ([ADR-044](decisions/0044-polyform-shield-license.md)).
- [x] Rewrite the unpublished `main` history so no commit carries MIT, preserving authors, committers, timestamps, messages and all other content; update Markdown citations of earlier commits to the rewritten IDs. Per-commit verification confirmed only these edits.
- [x] Delete the unpublished `v0.1.0` tag and `dms-062-batched-cfg` branch.
- [x] `make check` passes on the rewritten history.
- [ ] Owner recreates the hosted repository and pushes the rewritten `main` before making it public, rather than force-pushing over the old history.

**Owner context (2026-12-21)**: The repository was always private and never
shared. The owner wants to publish it in this repository, with full history,
while preventing use by competitors.

**Dependencies**: Supersedes the DMS-023 licence decision.

#### DMS-021 · P1 · DONE · Feasibility spike (c047f71; retained evidence)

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
evaluation on further upstream repairs. Closure recorded in `c047f71`; this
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
2026-10-28 on both macOS and Windows. Implementation landed in `0918674`.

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

#### DMS-009 · P1 · DONE (2026-10-28; e929323) · Model detection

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
and full `make check` on 2026-10-28. Native macOS revalidation of `e929323`
also passed on 2026-10-28: all 20 targeted tests, 8,192 deterministic parser
cases, and the full project gate (41 product Rust tests and six UI tests).
The owner accepted the result and directed recording completion. Logs remain in
`tmp/dms009-macos-revalidation/`. These corpus percentages are not statistically
established catalog-wide accuracy; the macOS rerun reproduces the existing
evaluation, not a fresh held-out experiment.
See the [resolver baseline](research/dms-006-resolver-baseline.md).

**Dependencies**: DMS-007.

#### DMS-035 · P3 · OPEN · Windows CUDA hardware fit (optional measured evidence)

**Activate measured fit guidance for the Windows RTX A1000/4 GB target**

**Re-scoped by DMS-042 (2026-10-31)**: Windows now gets advisory size-based
estimates ([ADR-018](decisions/0018-advisory-fit-estimates.md)). This ticket
only adds optional measured evidence; it is no longer needed for release or
for showing fit on Windows. Lowered from P2 to P3.

Split from DMS-010 on 2026-10-29 by owner decision. DMS-010 closed on the
release-blocking macOS baseline; Windows is a non-blocking target (ADR-004)
and remains `Unknown` in the product until this ticket passes.

**Starting point**: Windows hardware reporting, abstention, CUDA smoke, WDDM
sampling, opt-in CUPTI allocation tracing, and a 36/36-job attributed study
are committed (`1c86431`). Standard auto-fit already places parameters on CPU
RAM; explicit offload showed no extra GPU-memory benefit. The frozen 3.75 GiB
GPU / 9 GiB system candidate **failed** its 60-slot evaluation: 12 cold jobs
completed with zero OOMs, but 48 resident slots were ineligible because the
resident worker's own memory left 3,747 MiB free, below the 3,840 MiB full
budget. Evidence: `tmp/dms010-windows-rated/1793247929-36784/`;
details in the [DMS-010 research record](research/dms-010-hardware-fit.md).

**Acceptance criteria**:

- [ ] Design, review, and implement admission that distinguishes a cold full-workload start from continuing in a verified same-workload resident worker, shared by the real generation path and evaluator. Do not add back historical peaks or unverified memory; abstain when attribution is uncertain.
- [ ] Test restart/PID changes, model/bridge/settings changes, missing telemetry, and competing memory use.
- [ ] Freeze the revised policy/candidate and pass a fresh 60-job evaluation (12 cold, 48 resident) with new seeds; do not reuse the failed 0/12 result or earlier `Unknown` jobs.
- [ ] After owner review, register the exact Windows profile, select the matching Windows reference in the desktop, and verify configured and missing-bridge behavior natively.
- [ ] Do not enable a CUDA offload tier unless it shows a measured benefit.

**Dependencies**: DMS-010 (closed) and DMS-024.

#### DMS-036 · P1 · DONE (2026-10-29) · UI/UX audit and design foundation

**Establish a polished, approachable desktop experience before adding more feature screens**

Owner-requested on 2026-10-29. The current UI feels developer-oriented and
does not meet the intended product experience. Pick this ticket next, before
DMS-013, DMS-026, and DMS-027 build more UI on the existing shell.

**Acceptance criteria**:

- [x] Audit the current native app's navigation, visual hierarchy, terminology, model setup/download flow, and empty/loading/progress/error states; record concrete usability findings with screenshots and prioritized recommendations.
- [x] Compare LM Studio, Zig-AI, StabilityMatrix, Draw Things, DiffusionBee, and ComfyUI front ends. The audit distinguishes owner-supplied screenshots from first-party documentation/marketing sources and notes unavailable release versions.
- [x] Brainstorm design directions with the owner, using the DMS-001 user and image-workflow boundary. Owner selected a hybrid creative-first direction with progressive disclosure; the qualitative goals are simple, elegant, intuitive, and classy.
- [x] Propose information architecture and representative wireframes for discovery/model management, generation, gallery, and settings, including a new user's path to a first image. Owner selected the hybrid creative-first direction on 2026-10-29; see [ADR-014](decisions/0014-creative-first-desktop-experience.md) and the [DMS-036 proposal](research/dms-036-ui-audit.md). Follow-up UI passes add explicit model list/detail navigation and keep recipe-matched fit evidence with its model; owner passed native review of this flow and accepted the remaining states.
- [x] Define a reusable design foundation covering typography, color/theme tokens and dark mode, spacing, layout, controls, iconography, and interaction/state patterns. The approved pass uses existing React/CSS, system themes, original icons, visible focus, and deliberate compact navigation. The audit records token/pattern guidance and bounded contrast/layout evidence.
- [x] Apply the approved foundation to the existing shell and implemented screens, preserving working model review, explicit download confirmation, progress/verification, persistence, hardware-fit uncertainty, and recoverable errors. Implementation and regression coverage are in place; the owner accepted it in native review.
- [x] Provide screen/state guidance for DMS-013, DMS-026, and DMS-027 so those tickets use the same design foundation. Future screens remain design concepts here, not claims of implemented functionality.
- [x] Add appropriate UI regression coverage and update the native manual-testing runbook; obtain owner verification of the redesigned experience before closing. 21 UI regression tests cover the flow; the owner passed every DMS-036 runbook observation natively on 2026-10-29.

**Out of scope**: Implementing model ingestion, generation/queue, or gallery
features owned by later tickets; expanding the first-release product boundary;
copying competitor branding or assets. This ticket does not preselect a visual
style, navigation structure, or UI library.

**Dependencies**: DMS-008 and DMS-012 (both complete). Complete before the
feature UI work in DMS-013, DMS-026, and DMS-027.

#### DMS-047 · P1 · DONE (2026-10-31; ca03daa) · Worker crash diagnostics

**Preserve worker stderr before reporting a crash**

Linux CI failed the queue crash/retry test because stdout EOF can reach the
supervisor before its detached stderr collector finishes. The supervisor
snapshots diagnostics too early, losing the final crash message.

**Acceptance criteria**:

- [x] Finish worker cleanup and synchronize stderr collection before constructing failure diagnostics; retain a bounded diagnostic buffer and bounded collection wait. (32 KiB tail; one-second wait with explicit collection errors.)
- [x] Cover immediate crashes, unterminated stderr tails, delayed collection, and diagnostic-read failures without sleeps that mask the race. (Four collector tests and an immediate-crash/retry integration test; the gated regression failed before implementation.)
- [x] Preserve crash classification, progress, retry/restart, cancellation, and timeout behavior; do not weaken assertions or add CI retries. (Supervisor and queue regression tests pass, including broken-pipe crash classification.)
- [x] Complete owner native verification. Agent-run regression tests and `make check` pass on native macOS (212 Rust / 71 UI); 50 repetitions of crash tests passed. The owner confirmed the native verification command passed.
- [x] Confirm Linux CI. The owner reported that all CI checks passed for original commit `77c4dda` (rewritten equivalent `ca03daa`), including the Linux, macOS, and Windows CI matrix. This is not a claim of native Windows-device verification.

**Closure**: Implemented in `ca03daa`; the owner confirmed
[native verification](manual-testing.md#dms-047-worker-crash-diagnostics)
and all CI checks passed.

**Dependencies**: DMS-024 and DMS-026 (complete). No UI, protocol, dependency,
or runtime-backend changes.

#### DMS-046 · P2 · DONE (2026-11-01) · UI enhancements and Settings polish

**Reclaim content space, follow native window conventions, and make Settings useful**

Owner-requested on 2026-10-31. The left navigation already identifies each
page, so repeated page titles and introductory copy waste space. Improve the
desktop shell and review Settings for a more professional, useful layout.
This is a follow-up to the completed DMS-036 UI/UX foundation, not a reopening
of that ticket.

**Acceptance criteria**:

- [x] Remove redundant page/tab headers, titles, and introductory copy across Models, Create, Gallery, and Settings (for example "Models", "A good image starts with the right model.", and "Local image studio"). Preserve functional subsection labels, controls, and accessible page identification. (Each page keeps one visually hidden `<h1>`.)
- [x] Align "DM Studio" in the title bar according to each OS's native conventions: centered on macOS, with platform-appropriate title placement and window controls on Windows and Linux. (macOS 26 left-aligns native titles, so macOS uses an overlay title bar with an app-drawn centered, draggable title; Windows/Linux keep native decorations. See [ADR-024](decisions/0024-native-window-chrome-and-theme-choice.md).)
- [x] Replace the current "M." app icon with the existing tilted "D" from the top-left of the app window. Use it for the app and Dock/taskbar icons across supported platforms, with suitable icon sizes. (All sizes regenerated from `icons/icon.svg` with `npx tauri icon`; listed in `bundle.icon`.)
- [x] Open the app maximized by default using platform-appropriate window behavior, and establish a documented minimum window size that keeps navigation, content, and primary actions usable without clipping or overlap. Choose the dimensions during layout review and verify all tabs at that size. (Maximized start; 1200×800 restore size; 960×640 minimum. All tabs checked at the minimum in a browser with simulated IPC; native check pending.)
- [x] Make Settings → Appearance actionable with Light, Dark, and System theme choices; apply changes throughout the app, persist the choice across launches, and follow OS theme changes when System is selected. (Uses the existing `UserSettings.colorScheme`; also sets the native window theme.)
- [x] Review the overall Settings UI for professional grouping, hierarchy, spacing, and useful content. Remove or consolidate empty/redundant sections, keep advanced diagnostics secondary, and preserve existing settings, catalog credential controls, and device information. (Appearance → Connected catalogs → Device profile → collapsed Advanced diagnostics; filler copy removed.)

**Verification**: Add relevant UI/window-configuration regression coverage and
native manual steps for title placement, app/Dock icon, startup/maximized
behavior, minimum size, and theme selection/persistence. Verify macOS first;
record other native OS results as pending until supplied.

**Verification state**: `make check` passed on macOS with 244 Rust and 83 UI
tests (6 new UI tests and 4 window-configuration tests). The owner approved
the native macOS result on 2026-11-01 using the
[DMS-046 runbook](manual-testing.md#dms-046-window-chrome-icon-and-appearance),
after a follow-up that removed the empty band below the Models/Gallery panel.
In `npm run tauri dev` the Dock shows the executable name `dmstudio`; the
packaged app is named "DM Studio". Windows and Linux are pending.

**Out of scope**: Implementing storage accounting (DMS-045), adding unrelated
settings, or changing model/download/generation behavior.

**Dependencies**: DMS-036 (complete). Coordinate Settings layout with DMS-045;
disk-space functionality remains in that ticket.

#### DMS-042 · P1 · DONE (2026-10-31) · Advisory fit estimates

**Replace measured-only fit with size-based estimates; make measured profiles optional**

Owner direction (2026-10-31): exact measured profiles (DMS-010) cover one
model on one machine, cost about 40 minutes to refresh after each bridge
rebuild, and give little value to other users. Like LM Studio, show an
estimate for every model instead, keep measured profiles as optional extra
evidence, and stop treating the measured OOM rate as a release gate.

**Acceptance criteria**:

- [x] Estimate memory need from model file size(s), architecture, image size, and runtime overhead, and compare it with current available memory (unified or discrete VRAM plus RAM); show a plain-language result such as "Likely fits", "Tight", or "Likely too large", labeled as an estimate. (`dmstudio_resolver::estimate`; Likely fits ≤80% of capacity, Tight ≤100% or discrete VRAM+RAM overflow, otherwise Likely too large; Can't estimate when inputs are missing.)
- [x] Show the estimate in model details, search results where file sizes are known, and Create; never block download or generation on it. (Setup, local-file, and per-file Hugging Face details; Create at the chosen size. The Hub search API returns no sizes today, so search results usually show none.)
- [x] Keep measured profiles as optional evidence that can refine or confirm an estimate; a bridge rebuild that changes the digest no longer requires re-measurement. (Shown as "Measured on this device (optional)" only when an exact profile applies.)
- [x] Record the decision in an ADR amending ADR-010, and update the product vision (Phase 2 exit criteria and the §13 hardware-fit/OOM gate), DMS-015, DMS-035, and related docs to remove the measured OOM-rate release gate. ([ADR-018](decisions/0018-advisory-fit-estimates.md).)
- [x] Add resolver, desktop-core, and UI tests for estimate thresholds and labels. (10 resolver, 3 desktop-core, 4 UI tests.)

**Closure (2026-10-31)**: Implemented per the owner-approved plan; `make check`
passed (170 Rust / 52 UI). The owner ran the native manual test and approved
it ("mostly fine", "lgtm for now"). The owner asked why some Hub files were not
selectable; they were already-stored duplicates (checksum match), non-model
files, or blocked formats, which is unchanged existing behavior.

**Dependencies**: DMS-010. The owner kept DMS-035 as optional evidence (now P3), not superseded.

#### DMS-037 · P3 · OPEN · Debug browser bridge for agent end-to-end testing

**Let a normal browser drive the real Rust core during development**

Owner-requested on 2026-10-30; deliberately low priority. Opening the Vite dev
server (`http://127.0.0.1:1420`) in a browser shows "The desktop core could not
be reached" because Tauri IPC is injected only into the native WKWebView.
Chromium-based agent tooling (Chrome DevTools MCP, Playwright) therefore cannot
exercise the real core; WebKit's inspector in `npm run tauri dev` is the only
current option for the native window.

**Decision (2026-10-30)**: Add a debug-only HTTP/WebSocket bridge alongside
Tauri IPC rather than migrating all IPC to HTTP. A full migration would place a
localhost server in release builds that can delete files, store credentials,
and start downloads, which requires DNS-rebinding/CSRF/origin hardening, CORS
and CSP changes, and a superseding ADR for ADR-005, while native actions (open
browser, reveal file, future dialogs/windowing) still need Tauri. A production
local API remains DMS-018's scope.

**Acceptance criteria**:

- [ ] Write an ADR recording the debug bridge, its threat model, and why release builds keep Tauri IPC only.
- [ ] Extract the 23 Tauri command bodies into plain Rust functions shared by thin Tauri and HTTP adapters, with no behavior change to the native path.
- [ ] Serve commands over HTTP and fan out both progress event streams over WebSocket, only in debug builds and only when explicitly enabled by an environment variable; never compile the server into release builds.
- [ ] Bind to `127.0.0.1` only, require a random per-launch token, validate Host/Origin headers, and reject cross-origin requests other than the Vite dev origin.
- [ ] Make `apps/desktop/src/core.ts` select Tauri IPC when present and the bridge only in Vite dev mode; components remain unchanged.
- [ ] Add tests for routing parity, token/host/origin rejection, event delivery, and release-build exclusion.
- [ ] Document startup and agent usage (Chrome DevTools MCP/Playwright) in `docs/dev-setup.md` and `docs/manual-testing.md`, including that system-browser opening and file reveal still act natively and WKWebView-specific rendering needs the native window.

**Out of scope**: Replacing Tauri IPC in release builds; a public or
OpenAI-compatible local API (DMS-018); headless mode.

**Dependencies**: DMS-008 (complete). Estimated medium change (~600–900 lines)
plus an HTTP server dependency in the desktop crate.

#### DMS-041 · P2 · DONE · Native runtime dev build outside tmp/

**Give the pinned stable-diffusion.cpp source and native bridge a stable dev location**

Since the DMS-021 spike, the pinned runtime checkout (`tmp/dms021-sdcpp`) and
the bridge build (`tmp/dms026-build-mac`) live in the scratch `tmp/` folder,
and development builds only find the bridge through `DMS_SD_BRIDGE`. Cleaning
`tmp/` breaks generation, and plain `npm run tauri dev` reports the engine as
missing. The bridge is general-purpose (any runtime-supported model), not
model-specific; only the DMS-010 fit profile binds a particular bridge digest.

**Implementation (2026-10-31; owner-approved plan, [ADR-019](decisions/0019-native-runtime-submodule-and-dev-build.md))**:
The owner chose a shallow git submodule at `third_party/stable-diffusion.cpp`
over a custom fetch script. The submodule commit is the only pin. `make
native-source` initialises it with only `ggml`. `make native` also builds the
bridge into `target/native/bin/` (Metal on macOS; CUDA/Ninja on Windows from
a VS x64 developer prompt) and the debug worker. CMake verifies, without
fetching, that the checkout and its `ggml` match the recorded pins. Debug
desktop builds use `target/native/bin/` unless `DMS_SD_BRIDGE` overrides.
The first rebuilt macOS bridge (`032e184a…`) differs from the measured DMS-026
bridge (`29422be8…`), so the optional measured section is hidden with it.
The owner passed the native macOS test on 2026-10-31: a plain `npm run tauri
dev` generated an image, and an absent `DMS_SD_BRIDGE` override showed the
missing-engine state. Agent-driven Windows CUDA build, native smoke, and
desktop checks also passed on the RTX A1000; see the
[recorded result](manual-testing.md#dms-041-native-runtime-submodule-and-development-bridge).

**Acceptance criteria**:

- [x] Fetch the pinned runtime source into a dedicated location outside `tmp/` and verify the pinned commit (a git submodule at `third_party/stable-diffusion.cpp` replaces the suggested script, by owner choice).
- [x] Add a make target that builds the bridge and worker into a fixed git-ignored build directory (`target/native/`) on macOS (Metal) and Windows (CUDA). Agent-driven native Windows verification passed on the RTX A1000.
- [x] Debug builds find the bridge there without `DMS_SD_BRIDGE`; the variable still overrides; release lookup stays with packaging (DMS-030).
- [x] Record that rebuilding the bridge changes its digest, so the optional measured reference profile stops matching unless the build is byte-identical. Advisory estimates are unaffected and re-measurement is optional (ADR-018).
- [x] Update `.gitignore` (no change needed: the submodule is tracked and `target/` is already ignored), the worker README, `dev-setup.md`, CI (not affected: CI does not fetch submodules or build native code), and the manual-testing commands.

**Dependencies**: DMS-024. Related: DMS-030.

#### DMS-068 · P2 · DONE (2026-11-05; 7c32b8c) · Disk-backed catalog keys

**Replace OS keychain storage with local app-data storage**

**Owner request (2026-11-04)**: Repeated keychain credential prompts disrupt
catalog usage. Store API keys in SQLite under the existing
`com.dmstudio.desktop` app-data directory instead. The owner approved storing
them in the existing registry and asking users to re-enter saved keys after
upgrade; existing Keychain entries are not read or deleted.

**Acceptance criteria**:

- [x] Store Hugging Face and CivitAI keys durably in the existing SQLite registry under the platform-resolved per-user app-data directory, without requiring the OS credential service. Schema v10 adds the credential table transactionally.
- [x] Preserve independent provider entries and existing Saved / Replace / Cancel / Remove behavior. Never return saved key values to the frontend, log them, or send them to unrelated hosts.
- [x] Explain honestly in Settings that keys are stored locally on disk, not protected by Keychain. Restrict the app-data directory to the current user on Unix; Windows uses the per-user ACLs of Tauri's app-data location. Surface storage errors without silently discarding saved keys.
- [x] Use the owner-approved re-entry transition: do not read, import, or delete existing Keychain entries; users must enter their keys again after upgrade.
- [x] Record ADR-030 superseding ADR-011 and reconcile affected credential guidance, including repository conventions. API keys still grant account access even though the owner accepts disk storage.
- [x] Cover both providers, persistence across registry reopen, replacement/removal, failed writes, and the approved transition with automated tests and native manual steps. Update offline Help.

**Implementation**: Plan approved 2026-11-05. See
[ADR-030](decisions/0030-local-catalog-credentials.md) and the
[DMS-068 manual test](manual-testing.md#dms-068-local-catalog-credentials).
Owner native macOS verification passed 2026-11-05.

**Dependencies**: DMS-025 and DMS-055 (complete).

---

#### DMS-087 · P2 · OPEN · Navigation and shell consistency

**Add back and forward navigation and refine the app shell**

Owner request (2026-11-17): add back and forward controls, probably at the
left side of the top bar; align the macOS traffic lights vertically; reduce
Models, Gallery, and Help side margins to match Create; and remove the
unnecessary "Local workspace" caption. Navigation is currently a single
`activeSection` state in [App.tsx](../apps/desktop/src/App.tsx), so there is
no history. The macOS overlay top bar is 28px tall, and the affected tabs
currently have wider side padding than Create.

**Acceptance criteria**:

- [ ] Define what counts as a history entry: at least changes to the main sidebar section; decide and document whether in-section views (for example a model detail, a Gallery image, or a Help chapter) are included. Transient UI such as dialogs, menus, and form edits is excluded.
- [ ] Add accessible Back and Forward icon buttons at the left of the top bar, after the macOS traffic lights and clear of the window-drag region. Buttons are disabled when unavailable, have labels and tooltips, and match existing shell styling. Define the placement on Windows, which has no overlay title bar.
- [ ] Support standard shortcuts (macOS `Cmd+[` / `Cmd+]`; Windows `Alt+Left` / `Alt+Right`) and mouse back and forward buttons, without stealing those keys from focused text inputs.
- [ ] Navigating back or forward does not lose in-progress Create inputs or interrupt running generations or downloads. A new navigation after going back clears the forward entries. History is per-session only and is not persisted.
- [ ] Choose a macOS top bar height, a native traffic light position (for example Tauri `trafficLightPosition`), or both, so the traffic lights are vertically centered when visible in default, maximized, and full-screen window states. Update the `--title-bar-height` dependents (skip link, sidebar, and full-height workspaces) and any affected Rust config tests.
- [ ] Preserve native window decorations on Windows and other platforms without the overlay title bar.
- [ ] Models, Gallery, and Help use the same horizontal content padding as Create, including the existing responsive breakpoints. Settings follows the same rule unless the plan records a reason not to. No content clipping, horizontal scrolling, or loss of the Help reading width is introduced.
- [ ] Remove the static "Local workspace" caption and its unused styling without changing workspace functionality.
- [ ] Add or update UI tests for history, button states, shortcuts, and affected layouts. Update offline Help and the manual runbook, including native macOS and Windows checks and macOS screenshots comparing the tabs.

**Dependencies**: DMS-036 (shell design foundation, complete).

### Phase 3 — Curated image workflow

#### DMS-012 · P1 · DONE · Dependency resolution

**Plan and fetch required model components from recipes**

Resolver schema v2, deterministic planning, registry provenance, explicit
confirmation IPC, and a bundled pinned SD 1.5 recipe with a Models-panel
review/confirm/progress flow are implemented. The real native download awaits
owner manual verification.

**Manual finding (2026-10-29)**: The transfer completed, but unoptimized
development-build SHA-256 verification kept the UI at “Downloading…”.
The fix adds verification/saving stages and optimizes the hash crate in dev.
The retained full-size file verified and registered in an isolated native test
store in 9.77 seconds without network access; browser flow checks use simulated
IPC. The owner confirmed the native flow completes and the verified checkpoint
persists across launches.

**Acceptance criteria**:

- [x] Given a detected model and local store, produce a deterministic dependency plan with required/missing components, sources, sizes where known, and unresolved items.
- [x] Reuse compatible local components and identify uncertain compatibility instead of silently treating it as verified.
- [x] Require user confirmation before downloading the plan; report gated, unavailable, or unsupported sources explicitly.
- [x] Download/register the resolved bundle through DMS-011 and preserve recipe revision/provenance.
- [x] Test complete, partial, ambiguous, and already-cached bundles.

**Dependencies**: DMS-009 and DMS-011.

#### DMS-013 · P1 · DONE (2026-10-30) · Model ingestion

**Support local import and Hugging Face discovery**

Local import, Hugging Face search/detail inspection, and safe file download
are implemented through the shared resolver and dependency planner. `make
check` passes. Native owner verification remains required before closure.

Owner-approved UX follow-up: one provider-neutral search entry point with source
badges (currently Hugging Face), adjacent selectable results/model details,
single-pane narrow navigation, and a secondary local-import disclosure.
Model-search inputs disable autocomplete/autocorrect/capitalization/spellcheck.
CivitAI integration remains DMS-016, not an implied connected source.
Further owner-approved refinement puts token management in Settings, uses compact
multi-select file rows and sequential confirmed batch downloads, and exposes a
validated **View on Hugging Face** system-browser link. Failed batches keep only
failed/unattempted files selected for retry.

Owner review (2026-10-30): other flows were "mostly fine"; local import was
not tested because no local models were available. Completed downloads lacked
visibility, locations, and downloaded markers. Owner approved fixing those
defects in DMS-013 rather than deferring them to DMS-038. The implementation now
exposes a persistent file list, actual paths and file-manager reveal, local
availability markers, and verified reuse on repeat backend requests.
Download detection retains original filenames; legacy extensionless-store
misclassifications are corrected during local-list inspection. Native
acceptance of the fix and import workflow is still pending.

The owner subsequently approved surfacing partial downloads and safe file
removal in DMS-013. Active and retained partials now show bytes/path, with
confirmed cancellation/deletion. Managed deletion reviews affected entries and
setups and invalidates their associations; removing an original registration
never deletes its source bytes. Recipe-downloaded components are indexed into
the same file list. Cooperative cancellation may wait for a blocking network
operation; the UI does not claim deletion until cleanup is observed.

**Acceptance criteria**:

- [x] Import local files/folders without moving originals, with an optional copy or link into the store (FR-6); register detected models and unsupported/ambiguous files with their status.
- [x] Search and display Hugging Face results with source, file, license metadata, and detection/fit status where known; show licenses prominently and flag non-commercial terms.
- [x] Authenticate gated Hugging Face downloads using credentials stored via DMS-025.
- [x] Use the same resolver and dependency-plan path for catalog and local models.
- [x] Handle missing metadata, unavailable range requests, gated downloads, and upstream API failures with explicit explanations.
- [x] Keep catalog claims scoped to tested architectures/files and document source-specific coverage in the [DMS-013 manual test](manual-testing.md#dms-013-local-import-and-hugging-face-discovery).
- [x] Keep search primary, local import secondary, and selected model files adjacent to results (or a dedicated detail view with Back navigation in narrow windows).
- [x] Manage catalog access in Settings; use compact multi-select download rows, explicit batch confirmation/progress/retry, and links to the source platform.
- [x] Keep downloaded/imported files visible outside the import disclosure with actual locations and file-manager reveal; exclude present checksum-matched files from selection after completion/restart, reuse verified stored bytes on repeat requests, and let missing files be downloaded again.
- [x] Show active and retained partial downloads, support confirmed Cancel and delete / Delete partial download, and safely delete managed files with affected-setup review while preserving original files on unregister; cover restart recovery and stale-review/in-use errors.
- [x] Owner closure decision recorded in the [DMS-013 manual test](manual-testing.md#dms-013-local-import-and-hugging-face-discovery): closed 2026-10-30 as acceptable for now, with UI dissatisfaction and untested local import noted.

**Dependencies**: DMS-009, DMS-012, DMS-025, and DMS-036. Use DMS-010 fit results when available; otherwise report fit as unknown rather than blocking ingestion.

#### DMS-038 · P1 · DONE (2026-10-30) · Model library and download manager

**Decouple downloads from discovery into a unified My models library**

Owner-approved direction (2026-10-29): confirming a download immediately adds a
library entry and returns control to search. Bundled recipes, downloads, and
local imports appear together in **My models**; "Downloaded" stays distinct from
"Ready to generate".

**Acceptance criteria**:

- [x] Backend-owned download queue: one active transfer, queued jobs, persisted job records (registry schema bump), and progress events.
- [x] Integrate DMS-013 transfer cancellation/partial cleanup into persisted queued jobs; retry skips already-verified files.
- [x] Jobs interrupted by an app restart show as interrupted with Retry (no automatic resume); already-queued work remains eligible to start at launch.
- [x] **My models** merges bundled recipes, download jobs, and registered imports, with per-entry progress, Cancel, Retry, and errors.
- [x] Search, inspection, and new download requests stay usable while transfers run.
- [x] Owner UI revision (2026-10-30): one list/detail Models layout where setups, files, and search results open in the same right-hand pane; aligned, grouped My models rows without duplicate completed jobs; plain-language usability status for every file; close button on wide layouts and Back only when narrow; generation runtime details moved to Settings → Advanced diagnostics.
- [x] Native **Import files…** / **Import folder…** pickers (Rust-side `tauri-plugin-dialog`) that ask keep-in-place vs copy after selection; drag-and-drop uses the same prompt.
- [x] Pre-download compatibility: an explicit **Check compatibility** action reads only file headers at the pinned revision, runs resolver detection, and labels Hub files compatible, unsupported (with reason), or unknown before download ([ADR-016](decisions/0016-download-queue-and-header-checks.md)).
- [x] Rust and UI regression coverage; update the manual-testing runbook.
- [x] Owner native verification: on 2026-10-30 the owner reported the [DMS-038 manual tests](manual-testing.md#dms-038-persistent-download-queue-and-my-models) "seems fine" after reviewing the revised UI natively.

Owner closure of DMS-013 (2026-10-30) noted the model-library UI is acceptable
only for now; include a revised library/download UI in this ticket.

**Out of scope**: parallel transfers, automatic resume after restart, CivitAI (DMS-016), and treating downloaded files as generation-ready.

**Dependencies**: DMS-013.

#### DMS-077 · P1 · DONE (2026-11-06) · Download progress, cancellation, and speed

**Keep Downloads rows stable and remove cancelled transfers**

The owner reported two download rows repeatedly swapping places and a cancelled
job remaining visible. Progress events prepended the updated row, while polling
restored registry order; delayed snapshots and command responses could also
overwrite newer events.

**Acceptance criteria**:

- [x] Update jobs in place across progress events, polling, and enqueue responses without moving existing rows.
- [x] Preserve intervening per-job updates when a stale listing or cancel/retry response arrives, without dropping other jobs from the listing.
- [x] Hide cancelled jobs, including persisted cancelled records, only after cancellation finishes. Keep Cancelling visible during cleanup and retain Retry for failed or interrupted jobs.
- [x] Cover ordering, stale snapshots, cancel/retry/enqueue races, and the offline cancellation guidance with focused UI regressions; update Help and the manual runbook.
- [x] Obtain owner re-verification of stable progress, cancellation/removal, and retry in the native desktop app after the additional polling-race fix. The owner confirmed the recheck passed on 2026-11-06.
- [ ] **Not pursued at the owner's direction**: Investigate low download throughput using representative sustained measurements. This is not a closure blocker and no speed fix is claimed.

**Throughput observation**: A six-second sample of the active partial file grew
at about 0.09 MiB/s. An unauthenticated direct CivitAI range request downloaded
256 KiB at about 0.10 MiB/s overall, including connection/first-byte latency.
These small samples do not isolate source throttling, network conditions, or
client overhead. The owner suspects CivitAI may be slow and chose to close the
ticket without further investigation. Whether the slowdown affects a particular
API key or other users is unknown. No transfer-speed fix or backend change is
claimed.

**Scope of this change**: Owner-approved UI reconciliation and cancellation
visibility only. Preserve the single-active-transfer policy, persisted job
records, partial-data cleanup, and existing retry behavior. Any throughput
changes require a separate investigation and approval. The UI fix was
committed in `2296b75`.

**Related**: DMS-038 (download manager) and DMS-016 (CivitAI discovery).

#### DMS-088 · P1 · IN PROGRESS (2026-11-30) · Multi-file downloads fail between files

**Restore sequential setup downloads without repeated Retry**

The owner reported that multi-file setup downloads fail after each completed
file despite a working connection. The screenshot shows the next file at its
full byte count with `Download cancelled before saving.` The setup loop reuses
one cancellation control; committing the first file permanently left that
control in its non-cancellable saving state. Subsequent files transferred and
verified but could not enter saving. A fresh control on Retry explains the
one-file-at-a-time progress. This is not specific to MOSS or DMS-085.

**Owner-approved plan (2026-11-30)**: Fix the transfer lifecycle in
`crates/dmstudio-data/src/download.rs`, add focused regressions, and update this
tracker, status, changelog and manual runbook. Preserve existing queue ordering,
explicit retries, authentication, checksum verification, partial recovery and
non-cancellable publication. No dependency, schema, UI or runtime change.
Offline Help already describes the intended download behavior and needs no
change; existing requirements are unchanged.

**Acceptance criteria**:

- [x] Multiple files sharing a setup job's cancellation control can finish without intervening Retry, including a cached first file.
- [x] A fully received retained file is verified and saved without another network transfer.
- [x] Cancelling a later file removes its partial data, preserves completed components, and is not silently cleared by a subsequent transfer.
- [x] Cancellation and another transfer remain rejected while publication is in progress.
- [x] Pass `make check` with the regression tests.
- [x] Owner verifies a multi-file setup download in the native app.
- [ ] Owner verifies later-file cancellation in the native app before commit approval.

**Implementation**: A scoped transfer guard marks a commit finished only when
the download call exits. The next file can reopen that finished phase; a live
commit or actual cancellation cannot be reset. Small local HTTP fixtures
reproduced both the false cancellation and blocked cancellation of a later
file before the fix. Focused downloader tests and `make check` pass. The owner
reported the native multi-file Retry walkthrough passed on 2026-11-30;
later-file cancellation was not separately confirmed. That native check and
commit approval remain pending. DMS-085 changes are preserved.

**Related**: DMS-012 (setup dependencies), DMS-038 (download manager),
DMS-077 (cancellation behavior), and DMS-085 (reported MOSS setup).

#### DMS-090 · P2 · IN PROGRESS (2026-11-30) · Cancel failed and interrupted downloads

**Let users dismiss downloads that cannot be retried**

After the Krea encoder filename correction, the existing job correctly rejected
its stale approved plan, but My models offered only Retry. Cancellation was
available only for queued or active jobs, leaving failed jobs stuck in the list.

**Owner-approved plan (2026-11-30)**: Add Cancel beside Retry in
`ModelSetup.tsx`; extend inactive cancellation in the registry and desktop
command; add data/UI regressions and update offline Help/tests, status,
changelog and the manual runbook. Preserve completed files, retained partials,
active cancellation cleanup, token storage and recipe-plan validation.

**Acceptance criteria**:

- [x] Failed and interrupted download rows offer Cancel alongside Retry.
- [x] Cancelling an inactive job persists cancelled status and clears its stale error without discarding its payload or transfer progress.
- [x] Cancelled jobs disappear from Downloads; completed files and retained partials are untouched.
- [x] Inactive cancellation rejects running and completed jobs; active transfers still use their existing cancellation control.
- [x] Focused data/UI regressions reproduce the bug before implementation and pass afterward.
- [x] Pass `make check`.
- [ ] Owner verifies the native cancellation walkthrough before commit approval.

**Related**: DMS-038 (download manager), DMS-085 (stale Krea source plan),
and DMS-088 (sequential downloads).

#### DMS-092 · P2 · IN PROGRESS (2026-12-02) · Accurate, cached setup capabilities

**Report current eligibility without repeating unchanged capability scans**

SDXL Inpainting 0.1's capability explanation obscured its dedicated-checkpoint
support and platform restriction. Missing files could also override unsupported
workflows, and the details panel did not refresh after setup/library mutations.

**Owner-approved scope**: Backend-owned statuses including image-engine
readiness; in-memory shared capability snapshots, deduplicated requests and
revision-safe invalidation; focused regressions, offline Help, runbook and
ADR-043. No new inference support, recipe/default changes or disk cache.

**Owner-approved refinement (2026-12-06)**: Setup lists must not wait for
capability requests. Load the shared snapshot only when opening a setup detail;
do not invalidate it on window focus. Setup display checks registered-file
presence and expected size without hashing model weights; generation-time
checksum validation remains authoritative.

**Acceptance criteria**:

- [x] Dedicated 9-channel checkpoints remain inpainting-only with precise platform explanations.
- [x] Capabilities are fixed by the setup's pinned files and known before download (2026-12-06 amendment): Supported/Not supported, with device restrictions as notes; unknown remains only for absent unpinned custom checkpoints.
- [x] File and image-engine readiness is shown separately and never changes capability rows.
- [x] Bundled and custom setups reuse the shared snapshot on unchanged revisits.
- [x] Saved setup lists do not wait for capabilities; capability loading starts only when a setup detail is opened.
- [x] File/setup mutations, Check again and Refresh invalidate it; window focus alone does not. Old responses cannot overwrite current data.
- [x] Setup display uses file presence and expected size; checksum verification remains in the generation path.
- [x] Failed refreshes show an explicit error and retry rather than stale success.
- [x] Bundled and custom setup Create actions and sample prompts stay visible but disabled with an explanation until cached readiness is ready.
- [x] Focused backend, IPC contract, cache and Models integration regressions pass.
- [x] Full `make check` passes on the current native Windows device (498 frontend tests; `NO_PROXY=127.0.0.1,localhost`).
- [ ] Owner confirms the [native walkthrough](manual-testing.md#dms-092-setup-capabilities-and-cache) before diff/commit approval; Mac-specific checks remain pending until reported.

#### DMS-091 · P2 · DONE (2026-11-30) · Separate Setups tab, library sorting and page-only bookmarks

**Make files and setups easier to scan**

My models mixed model files with setups, offered no ordering control, and
showed bookmark stars on setups although bookmarks are intended for model pages.

**Owner-approved plan (2026-11-30)**: Tabs become My models · Setups · Find a
model · Bookmarks. My models keeps Downloads and Files with Import files…,
Import folder…, Sort by and Refresh in its toolbar. Setups lists bundled and
custom setups with New setup, Sort by and Refresh. Remove setup bookmark stars
while keeping previously saved setup bookmarks removable in Bookmarks. Update
tests, offline Help, status, changelog and the manual runbook. No commits.

**Approved layout follow-up (2026-11-30)**: Keep the Models subtabs, each tab's
controls and introductory text fixed while the result list scrolls. Pin section
labels over their rows; preserve independent detail scrolling and deep-link
selection visibility. No backend changes or Help changes are needed.

**Acceptance criteria**:

- [x] Setups has its own tab; links from Create, Loaded models and the setup editor open it.
- [x] Files sort newest/oldest added, name, largest/smallest and source; setups sort custom first, name, size and ready first. Choices persist until the app quits.
- [x] Import controls appear only in My models; New setup moves to the Setups toolbar.
- [x] Setup rows and setup details have no bookmark star; earlier setup bookmarks remain listed and removable.
- [x] Focused sort/UI regressions and frontend checks pass.
- [x] Setup file links select My models and reveal the highlighted file/model row.
- [x] Models subtab headers remain fixed while lists and details scroll independently.
- [x] Rerun `make check`; bypass the local system proxy with `NO_PROXY=127.0.0.1,localhost` for localhost test servers.
- [x] Owner closure (2026-11-30): the owner verified the Models tabs, sorting, deep links, fixed headers and scrollbar spacing natively and approved the commit ("lgtm").

**Related**: DMS-069 (bookmarks), DMS-078 (model-page library), DMS-086
(setups).

#### DMS-026 · P1 · DONE (2026-10-30) · Generation UI

**Build the text-to-image screen and job queue**

Owner-approved plan (2026-10-30): bundled SD 1.5 recipe revision 2 declares
the pinned runtime's defaults as verified (still experimental pending
DMS-028); additive protocol fields and a new `dms_sd_generate_ex` bridge entry
add negative prompt, CFG, sampler, scheduler, and latent-projection previews;
the macOS reference fit profile was re-measured and re-evaluated with the
rebuilt bridge under the unchanged DMS-010 procedure
([ADR-017](decisions/0017-generation-queue-and-previews.md)). LoRA stays in
DMS-020. Jobs are in memory for the session; saved PNGs persist; the gallery
and embedded metadata remain DMS-027.

**Acceptance criteria**:

- [x] Generate text-to-image with recipe defaults and resolution presets (FR-11).
- [x] Expose advanced overrides: seed, steps, CFG, sampler, negative prompt; LoRA only if DMS-001 put it in scope (FR-13). Scheduler is also exposed; LoRA was outside DMS-026 and was later implemented by DMS-020.
- [x] Provide a job queue with live step progress, cancellation, and previews where the runtime supports them (FR-14).
- [x] Surface worker errors from DMS-024 as actionable, recoverable messages.
- [x] Add automated tests for job state transitions and a manual test for cancellation and worker crash mid-generation ([DMS-026 manual test](manual-testing.md#dms-026-text-to-image-generation-and-job-queue)).
- [x] Owner closure (2026-10-30): the owner generated images natively with the `dms026` bridge and approved the commit ("lgtm, commit"). Cancellation, worker-crash, missing-runtime, and reference-fit checks were not separately reported.

**Dependencies**: DMS-008, DMS-012, DMS-024, and DMS-036.

#### DMS-027 · P1 · DONE (2026-10-31) · Gallery

**Save outputs with reproducibility metadata and support re-runs**

Owner-approved plan (2026-10-31): saved PNGs are the gallery's source of truth
(no registry migration); a versioned `dmstudio` iTXt JSON chunk plus a
write-only Automatic1111-style `parameters` chunk; re-run opens Create
pre-filled (owner decision); the gallery includes confirmed permanent deletion
(owner decision) ([ADR-021](decisions/0021-generation-metadata-and-gallery.md)).

**Acceptance criteria**:

- [x] Embed generation metadata in outputs (PNG text chunks): prompt, parameters, seed, model/component hashes, recipe revision, and runtime version. (Settings source and revision cover setups and family cards; runtime version is the pinned commit plus backend and bridge digest.)
- [x] Browse outputs in a gallery and "re-run with these settings" (FR-15). Re-run pre-fills Create, including the seed; the user selects Generate.
- [x] When a referenced model or recipe is missing or changed, explain the difference instead of silently substituting. (The original checksum-only blocking policy is amended by [ADR-028](decisions/0028-gallery-rerun-fallback.md): an unavailable exact model can use a warned replacement.)
- [x] Add automated tests for metadata round-trip and re-run behavior.
- [x] Owner addition: confirmed permanent deletion and Show in Finder from the selected image.
- [x] Owner native verification of the [DMS-027 manual test](manual-testing.md#dms-027-gallery-embedded-metadata-and-re-run). The owner reviewed it natively on 2026-10-31, requested a details-pane layout change (no title, floating close, image sized to fit without scrolling), and approved the result ("lgtm"); step-by-step runbook results were not reported.

**Dependencies**: DMS-026.

Use the approved DMS-036 design foundation and gallery screen/state guidance.

#### DMS-048 · P2 · DONE · Gallery re-run availability

**Refresh a selected image's re-run status when its model readiness changes**

**Status**: Complete 2026-11-01 (`e97884d`).

**Observed on native Windows (2026-11-01)**: Select a recorded image while its
imported model is ready, leave the details selected, remove the model in Models,
and return to Gallery. The backend reports the image blocked, but the selected
details still enable re-run. Clicking it opens Create, which warns that the
model is no longer ready and queues nothing. Close and reopen the details to
see the blocked state. Then leave those details selected, re-import the exact
file, and return: the backend reports ready, but the details remain blocked.
Closing and reopening refreshed them. Before the fix, Gallery stayed mounted
across navigation and the check depended only on the image name and whether
metadata was recorded. The re-import was performed through IPC, not the native
picker.
Evidence and screenshots are in
`tmp\windows-validation-20261101\desktop-20261101-104502\`.

**Implementation and verification**: Gallery now invalidates the old check when
inactive, re-checks on return, and ignores obsolete responses without
remounting the selected details. The regression tests failed before the fix;
`make check` passed on native Windows with 233 Rust and 77 UI tests (12
ignored). An isolated native run passed both transitions without reselecting
and confirmed the re-run pre-fills Create without queueing; its re-import used
IPC. The owner confirmed the native Windows manual test passed on 2026-11-01;
the fix was committed as `e97884d`. Evidence is in
`tmp\windows-validation-20261101\desktop-dms048-20261101-112440\`.

**Acceptance criteria**:

- [x] Re-check the selected image on return to Gallery after model availability
      changes; show the current blocked/ready state without requiring the user to
      close and reopen details.
- [x] Do not leave an outdated enabled re-run actionable while a fresh check is
      pending, and do not let an older asynchronous response replace a newer result.
- [x] Add regression tests for removal and re-import while details remain
      selected, including an out-of-order check response.
- [x] Verify both transitions in the native desktop runbook and retain the
      then-current checksum-only matching and explicit errors. (Agent native check
      passed; owner confirmed the native Windows runbook passed. ADR-028 later
      amended the replacement policy.)

**Dependencies**: DMS-027 and DMS-043.

#### DMS-028 · P1 · DONE (2026-10-31; 1d81d41) · Output parity

**Validate recipes against fixed-seed reference outputs**

**Acceptance criteria**:

- [x] Produce fixed-seed reference outputs (ComfyUI or upstream) for each initial stable recipe, with documented provenance. (Six SD 1.5 cases from ComfyUI 0.42.5, MPS fp32, in `recipes/parity/stable-diffusion-1-5/` with provenance and image digests; the app now uses torch-CPU-compatible noise so seeds match.)
- [x] Define and document the comparison method and perceptual-similarity threshold (NFR-4). (Mean luma SSIM, 11×11 Gaussian window; threshold 0.90 calibrated from matched pairs at 0.958–0.999 and wrong-seed controls at 0.23–0.83; [ADR-022](decisions/0022-output-parity-validation.md).)
- [x] Automate the comparison where hardware is available; record hardware, runtime, and recipe versions. (Ignored native test `apps/inference-worker/tests/parity.rs`; acceptance record holds recipe revision, runtime commit, backend, and bridge digest. macOS Metal and agent-driven Windows CUDA passed; Windows owner visual verification remains pending.)
- [x] Prevent a recipe from being marked stable unless it passes. (`check_stable_parity`; a `make check` test applies it to every bundled stable recipe. SD 1.5 recipe revision 3 is stable.)
- [x] Owner native verification ([manual test](manual-testing.md#dms-028-output-parity-against-comfyui-references)). The owner ran both test commands (identical scores) and confirmed the app checks on 2026-10-31.

**Dependencies**: DMS-007 and DMS-024.

#### DMS-029 · P1 · DONE (2026-11-01; 49a5a40) · Recipe trust

**Implement the minimum recipe-index trust and rollback for the first release**

The owner chose the bundled option on 2026-11-01
([ADR-023](decisions/0023-bundled-recipes-and-recipe-lock.md)). The first three
criteria describe the signed-index option and move to DMS-019.

**Acceptance criteria**:

- [ ] ~~Verify the signature and hashes of a versioned recipe index, and pin each app release to a known-good revision.~~ Signed index deferred to DMS-019. Hashes and release pinning are covered by the recipe lock below.
- [ ] ~~Keep the last verified local snapshot; reject updates that fail signature, schema, or compatibility checks with an explanation; support rollback.~~ Deferred to DMS-019; the release has no remote updates.
- [ ] ~~Allow local recipe import only with an explicit untrusted-content warning.~~ Deferred to DMS-019; the release has no recipe import.
- [x] Alternatively, bundle recipes with the app and gate remote updates until this is complete; record which option the release uses. (Bundled option, recorded in ADR-023. Recipes and family cards are compiled in; `recipes/index.lock.json` pins every released revision and SHA-256.)
- [x] Add tests for tampered, stale, incompatible, and rolled-back indexes. (`crates/dmstudio-resolver/tests/recipe_lock.rs` also covers unbundled entries and strict lock parsing. A `make check` desktop test checks the embedded data against the lock and the pinned runtime, and another requires every recipe file to be embedded.)
- [x] Owner verification ([manual test](manual-testing.md#dms-029-bundled-recipe-lock)). The owner confirmed it passed on 2026-11-01.

**Dependencies**: DMS-007. DMS-019 owns the broader public ecosystem process, including the signed index.

#### DMS-030 · P1 · IN PROGRESS (2026-12-27) · Distribution

**Package, release, and update the desktop app**

Scope revised by the owner on 2026-11-04 ([ADR-029](decisions/0029-bundled-runtime-and-unsigned-github-releases.md)):
unsigned GitHub Releases with a bundled runtime. DM Studio is source-available
under PolyForm Strict 1.0.0 ([ADR-045](decisions/0045-polyform-strict-license.md)). Signing,
notarization, an in-app updater, Vulkan, Linux, and Intel Macs are out of scope.

**Acceptance criteria**:

- [x] A root `VERSION` file drives every manifest version; `make version-sync` updates them and `make check` fails on drift. (`scripts/version.mjs`, tested by `scripts/version.test.mjs`.)
- [x] Merging a `VERSION` change into `main` creates the `vX.Y.Z` tag and starts the release workflow, which builds macOS arm64 (Metal) and Windows x64 (CUDA) bundles and publishes them to GitHub Releases. (`.github/workflows/tag-on-version-bump.yml`, `release.yml`, `make bundle`.)
- [x] Bundles are self-contained: release worker, native bridge, and licenses on both platforms, plus the CUDA runtime, cuBLAS, and cuBLASLt with NVIDIA's EULA on Windows; no first-run download. (`scripts/stage-runtime.mjs`, tested by `scripts/stage-runtime.test.mjs`. The macOS bundle was built and inspected natively; it links only system libraries.)
- [x] Release publication requires both expected ZIPs. Each must contain the unchanged tagged project license and the required native runtime notices; the Windows ZIP must also include the NVIDIA EULA.
- [x] An app-version bump does not invalidate bundled recipes. The resolver no longer compares their declared `resolver_compatibility` with the app version; DMS-019 restores the check for remote and imported recipes.
- [x] One-line install/update scripts install the latest release (or `DMSTUDIO_VERSION` for rollback) and keep app data. (`scripts/install.sh`, `scripts/install.ps1`.)
- [x] Record the NFR-2 size deviation and the NFR-5 signing deferral (ADR-029).
- [ ] The first release workflow run succeeds on GitHub, including the Windows CUDA build.
- [ ] Owner verification of install, update, generation, and uninstall on macOS and Windows ([manual test](manual-testing.md#dms-030-release-install-and-update)).

**Dependencies**: DMS-005, DMS-023, and DMS-024.

**Resumed (2026-12-27)**: The GitHub repository is public, removing the
2026-11-06 blocker to anonymous downloads. The first hosted release and owner
verification are still pending.

**v0.1.1 attempt (2026-12-27)**: Tagging and dispatch worked, but no release
was published because the Windows build failed. `windows-latest` now uses
Visual Studio 2026 (MSVC 14.52), and CUDA 12.6's `cudafe++` crashed with an
access violation during CMake's CUDA compiler check. The Windows release job
now runs on `windows-2022` (Visual Studio 2022 17.14); v0.1.2 retries the
release. The unused `v0.1.1` tag remains.

**v0.1.2 attempt (2026-12-27)**: The Windows CUDA build succeeded on
`windows-2022`, and the macOS ZIP built. Nothing was published because
Windows staging failed: the sub-package CUDA install has no `EULA.txt`. The
workflow now extracts `EULA.txt` from NVIDIA's CUDA installer for the same
version before building, so a missing EULA fails in minutes. Cold release
builds took about 2h15m (macOS) and 1h40m (Windows), so the job timeout is
now 300 minutes. v0.1.3 retries the release; the unused `v0.1.2` tag remains.

**Related follow-ups**: DMS-071 covers changing local storage after installation;
DMS-074's completed Windows Vulkan feasibility study is recorded in its
[research report](research/dms-074-windows-vulkan.md). Neither changes the
approved DMS-030 release scope.

#### DMS-014 · P1 · DONE (2026-11-01; 6c50a4d) · First image workflow

**Deliver the first end-to-end desktop image-generation path**

**Acceptance criteria**:

- [x] A new user on the supported matrix can import or discover a supported image model, understand fit/dependencies, obtain required files, and generate an image entirely through the desktop app. (Every step exists and the app path is covered by the test below. On 2026-11-01 the owner chose to close on the automated result; the [new-user walkthrough](manual-testing.md#dms-014-first-image-workflow-end-to-end) was not run.)
- [x] Fixed-seed reference validation (DMS-028) passes through the full app path for each initial stable recipe. (Ignored native test `app_path_parity` drives Create's request validation (`enqueue_job`), the job queue, the worker, PNG saving with metadata, and the gallery listing from empty app data. On macOS Metal all six SD 1.5 cases passed, with the same scores as the worker-only DMS-028 run (0.9583–0.9992). Windows CUDA pending.)
- [x] `docs/manual-testing.md` covers the full workflow, including failure and cancellation paths.

**Dependencies**: DMS-010, DMS-013, DMS-027, and DMS-028.

#### DMS-049 · P2 · OPEN · Imported setup files

**Let an imported copy of a setup's pinned file satisfy the setup**

Found during DMS-014 (2026-10-31): setup readiness counts only files recorded
by a setup download. Importing the exact pinned SD 1.5 checkpoint (matching
checksum) leaves the setup at "needs files" and offers the file in Create
with the SD 1.5 family settings instead, so a user who already has the file
may download 4 GiB again to use the stable setup.

**Acceptance criteria**:

- [ ] A registered import (kept in place or copied) whose checksum matches a setup's pinned file counts toward that setup's dependency plan, and Create offers it once, as the setup.
- [ ] Removing or changing the import makes the setup need files again; downloads and other setups are unaffected.
- [ ] Add desktop-core and UI tests and a manual test.

**Dependencies**: DMS-012 and DMS-043.

#### DMS-043 · P1 · DONE (2026-10-31) · Generate with recognized files via family defaults

**Let any confidently recognized, complete model file generate without a hand-written setup**

Owner direction (2026-10-31): move toward the LM Studio experience without its
"downloads but cannot run" failure mode. Bundled setups combine a pinned file
list with settings; the settings apply to a whole model family (for example,
every SD 1.5 fine-tune). Keep one settings card per family and apply it to any
file the resolver identifies confidently as that family.

**Acceptance criteria**:

- [x] Define per-family generation defaults, ranges, and presets (SD 1.5 and SDXL first) as data, reusing the recipe parameter/default schema and its verified-defaults rules. (SD 1.5 verified; SDXL card is detection only until DMS-039 verifies defaults natively — owner decision 2026-10-31.)
- [x] A downloaded or imported file appears in Create only when detection is confident, the file is a complete single-file checkpoint, and the family has defaults; otherwise My models states the specific reason (unrecognized, ambiguous, incomplete, or family not yet supported). (Also: SD 1.5 inpainting/instruct-edit variants are "variant not supported yet" — owner decision.)
- [x] Keep pre-download Check compatibility consistent with the same rules, so a file labeled compatible becomes ready to generate after download.
- [x] Generation records the actual file checksum and family-defaults revision with each job, for DMS-027 metadata.
- [x] Load or runtime failures for a recognized file are shown as actionable errors and do not affect other models.
- [x] Add resolver, desktop-core, and UI tests plus a manual test with at least one community SD 1.5 fine-tune; document coverage limits. (Owner downloaded Realistic Vision 5.1 fp16 natively; it was ready in My models and Create. Owner approved closure; a step-by-step runbook result was not reported.)

**Implementation (2026-10-31)**: [ADR-020](decisions/0020-model-family-settings-cards.md);
see the [DMS-043 manual test](manual-testing.md#dms-043-recognized-files-with-family-defaults).
Owner review follow-up: a file's detail no longer offers an unrelated
same-family setup; only a setup's own file links to it.

#### DMS-044 · P2 · OPEN · Show setup and family settings

**Let users see what settings a setup or family card applies and where they came from**

Owner request (2026-10-31): setups (recipes) and family settings cards are
bundled data the user cannot see, so it is unclear what "Uses the Stable
Diffusion 1.5 default settings" means or why a setup and a file behave alike.

**Acceptance criteria**:

- [ ] Setup details, ready-file details, and Create show a read-only settings view: default size, steps, guidance, sampler, scheduler, allowed ranges, presets, and the setup or family name and revision.
- [ ] Explain plainly whether settings come from a setup or a family card, what "verified" means (completed natively with the pinned runtime; not output-quality parity), and the provenance summary and references.
- [ ] For setups, also show the pinned files (source, revision, checksum, size) and license hint; for family cards, the checkpoint requirements in plain language.
- [ ] No editing of bundled data; per-image changes stay in Create → Advanced. Any user-editable or imported settings need a separate decision covering trust (DMS-029) and verified-defaults rules.
- [ ] Add UI tests and a manual test; keep IPC read-only and versioned.

**Dependencies**: DMS-043. Related: DMS-029, DMS-036.

#### DMS-045 · P2 · OPEN · Disk space visibility

**Show free disk space before downloads and in Settings**

Owner request (2026-10-31): disk space is checked only when a transfer starts
(the store reports "Insufficient disk space"), so users discover a shortfall
after queueing. Model files are 2–13 GB.

**Acceptance criteria**:

- [ ] Download confirmation (Hub files and setup plans) shows the selected download size, free space on the storage volume, and space already reserved by queued and active downloads; warn when the total would not fit or would leave less than a small margin.
- [ ] Settings → Storage shows the storage location, free space on its volume, and DM Studio's own usage (managed model files, partial downloads, generated images).
- [ ] When free space is low, show a small app-level indicator (for example bottom-left) that opens Settings → Storage; show nothing when space is ample.
- [ ] Keep disk space out of Check compatibility; it is device state, not model compatibility. Warnings are advisory except the existing start-of-transfer check, which still fails a download that cannot fit.
- [ ] Space readings are taken by the Rust core for the actual storage volume; unavailable readings are shown as unknown, never as zero.
- [ ] Add core and UI tests plus a manual test.

**Dependencies**: DMS-038. Related: DMS-042 (advisory presentation), DMS-030 (storage location on install).

**Related follow-up**: DMS-071 owns changing the storage location and migrating
existing data; this ticket owns visibility and space warnings.

**Dependencies**: DMS-026 and DMS-038. Related: DMS-039, DMS-040, DMS-042.

#### DMS-039 · P1 · DONE (2026-11-01; 7f83fc6) · SDXL bundled setup

**Add an experimental single-checkpoint SDXL setup that can generate**

The DMS-026 generation path supports bundled single-checkpoint setups; only
SD 1.5 exists. SDXL base is distributed as a single checkpoint, so it should
need a recipe and native validation rather than new pipeline code.

Owner decision (2026-11-01): also make the SDXL family card generation-ready
(revision 2), so recognized community SDXL checkpoints generate with the same
verified defaults, as DMS-043 did for SD 1.5.

**Acceptance criteria**:

- [x] Add a bundled SDXL recipe pinned to a Hugging Face revision, SHA-256, and size, with license hint, detection rules validated against the real file, parameter ranges, and SDXL resolution presets (1024×1024, 832×1216, 1216×832). (Owner added a 768×768 "Draft (lower quality)" preset after review. `recipes/stable-diffusion-xl.yaml` revision 1: `stabilityai/stable-diffusion-xl-base-1.0` @ `4621659…`, `sd_xl_base_1.0.safetensors`, `31e35c80…7e5b`, 6,938,078,334 bytes, `openrail++`; 512–1536 px. Presets come from SDXL family card revision 2, which also requires a 4-channel UNet input to exclude inpainting variants.)
- [x] Declare `verified` defaults only for settings that completed natively on the macOS baseline with the pinned runtime; record the evidence in the recipe provenance. Keep the recipe experimental until DMS-028. (1024×1024, 20 steps, CFG 7, `euler_a`/`normal`, plus both non-square presets, completed natively on Metal with the file's built-in VAE; 66–72 s per image; peak worker footprint about 7.6 GiB.)
- [x] Download, plan, and generate it through the existing Models and Create flows; confirm previews, cancellation, and errors work at SDXL sizes. (Ignored native test `sdxl_app_path` drives Create's request validation, the queue, the worker, PNG saving with metadata, and the gallery from empty app data: three presets, previews, an oversized-request rejection, cancellation mid-run, and a following job. The desktop walkthrough is in the [manual test](manual-testing.md#dms-039-sdxl-setup-and-family-defaults).)
- [x] ~~Report fit as Unknown unless an SDXL profile is separately measured and evaluated under the DMS-010 procedure.~~ Superseded by ADR-018 (DMS-042): fit is an advisory estimate that already covers SDXL; no measured profile was added.
- [x] Add recipe/resolver tests and a native smoke test; update the manual-testing runbook and recipe-format documentation.

Owner review also centered the Create result image horizontally (CSS only).

**Coverage limits**: Windows CUDA not run. Distilled SDXL checkpoints (Turbo,
Lightning) and fine-tunes expecting other settings (for example Pony's
clip-skip) start from these defaults and may give poor images. The refiner,
separate VAEs, and SDXL inpainting are not supported.

**Dependencies**: DMS-026. DMS-028 for stable status.

#### DMS-040 · P1 · DONE (2026-11-01; 3f04dec) · FLUX.1 multi-file setup

**Generate with recipes whose model is split across several files**

FLUX.1 needs a diffusion model, text encoders (CLIP-L and T5-XXL), and a VAE.
DMS-026 readiness, the worker protocol, and the native bridge accept only one
checkpoint path, so multi-file setups need pipeline changes as well as a
recipe.

**Acceptance criteria**:

- [x] Extend the worker protocol (additively), bridge, and supervisor to pass role-specific component paths (diffusion model, text encoders, VAE) to the runtime; keep single-checkpoint requests unchanged. (Optional `components` list with `diffusion_model`, `clip_l`, `t5xxl`, `vae` slots, protocol still `1.0`; `dms_sd_create_ex`; recipes name each text encoder with `text_encoder: clip-l | t5-xxl`. See [ADR-025](decisions/0025-multi-file-model-components.md).)
- [x] Resolve every planned component to a present, checksum-matched file before queuing; explain which component is missing otherwise. (Create says, for example, "Missing: T5-XXL text encoder."; the job runner and worker name a vanished file by role.)
- [x] Add a bundled experimental FLUX.1 recipe (variant chosen with the owner, considering license terms and memory), pinned components, verified defaults (including flow shift where applicable), and presets. (Owner chose FLUX.1 schnell Q8_0 GGUF: `recipes/flux-1-schnell.yaml` revision 1, four Apache-2.0 ungated files, about 23.2 GB. Defaults 1024×1024, 4 steps, guidance fixed at 1, `euler`/`normal`, the runtime's FLUX.1 flow shift. FLUX.1 family card revision 2 adds Square/Portrait/Landscape/Draft presets and stays detection-only.)
- [x] Generate natively on the macOS baseline with progress, previews where the runtime supports them, cancellation, and actionable errors; record memory observations without claiming fit. (Ignored native test `flux_app_path` passed on Metal at all four presets with previews, a missing-component error, cancellation, and recovery; 51–96 s per image plus about 40 s first load; peak worker footprint about 23 GiB.)
- [x] Add protocol, supervisor, resolver, desktop-core, and UI tests plus native smoke and manual tests; record the design in an ADR if the protocol or bridge contract changes.

Create disables the negative prompt and shows guidance as fixed for models
whose guidance range is a single value of 1 (FLUX.1 schnell).

The owner tested FLUX.1 schnell in the desktop app on 2026-11-01 and approved
it, noting it is slow (about as slow as SDXL or slower); filed DMS-051.

**Coverage limits**: Windows CUDA not run. FLUX.1
dev, distilled guidance, a flow-shift override, LoRA, and generating with a
recognized FLUX.1 file on its own (it needs companion files) are not
supported.

**Dependencies**: DMS-026. DMS-028 for stable status.

#### DMS-050 · P2 · OPEN · FLUX.1 files with companion files

**Generate with a recognized FLUX.1 diffusion model using companion files**

Found during DMS-040 (2026-11-01): the FLUX.1 schnell setup generates, but a
FLUX.1 diffusion model found in Hub or imported (for example a FLUX.1 dev or
fine-tuned GGUF) stays "incomplete" because it needs CLIP-L, T5-XXL, and a VAE.
The FLUX.1 family card is detection-only.

**Acceptance criteria**:

- [ ] Decide (with the owner) how companion files are chosen for a recognized diffusion model, for example reusing the FLUX.1 schnell setup's pinned encoders and VAE when present, and how licensing differences (FLUX.1 dev is non-commercial and gated) are shown.
- [ ] Decide whether FLUX.1 dev's distilled guidance becomes a setting; it needs protocol, bridge, and UI support.
- [ ] Ready files generate through the ADR-025 component path with verified family defaults; add resolver, desktop-core, UI, native, and manual tests.

**Dependencies**: DMS-040. Related: DMS-049.

#### DMS-051 · P2 · OPEN · FLUX.1 generation speed

**Make FLUX.1 schnell images faster on the macOS baseline**

Owner feedback (2026-11-01, DMS-040 review): FLUX.1 schnell feels slower than
SDXL. Measured on the M3 Max: 75–90 s per 1024 × 1024 image (4 steps) and about
45 s at 768 × 768, against 61–72 s for SDXL at 20 steps, plus about 40 s to
load 23 GB for the first job or after the worker's 10-minute idle unload. The
FLUX transformer (about 12B parameters) costs far more per step than the SDXL
UNet (2.6B), and T5-XXL encodes each new prompt.

**Acceptance criteria**:

- [ ] Profile one FLUX.1 schnell image with the pinned runtime and report text encoding, per-step sampling, and VAE decode times, on an otherwise idle GPU.
- [ ] Measure diffusion flash attention, and Q8_0 against at least one smaller quantization (for example Q4_K), for speed, memory, and visible quality; adopt an option only if images stay correct, with owner approval of any quality trade-off.
- [ ] Decide whether a large model should stay loaded longer than the idle timeout, weighing memory held against reload time.
- [ ] Record results; update the recipe (new revision and lock entry) or runtime flags only for changes that are verified natively.

**Dependencies**: DMS-040.

#### DMS-052 · P1 · DONE (2026-11-02; 43920a1) · Generation speed

**Make flash attention deterministic on Metal**

Found during DMS-016 review (2026-11-02): an SD 1.5 512×512, 30-step image
(`nsfw_v10.safetensors`, CFG 8, DPM++ 2M Karras) took about 75 s in DM Studio
and about 15 s in StabilityMatrix on the M3 Max. The pinned runtime auto-probes
flash attention once per model load, timing a tiny graph
(`flash attention auto: MTL0 -> on|off`, probe 1.6–1.8 ms either way). Noise
flips the decision. With "off", SD 1.5 attention runs on f32 matmul kernels:
2.35 s/it instead of 0.645 s/it, about 72 s instead of about 20 s of sampling.
Roughly a third of loads were slow, with the bare runtime as well as the
worker. Thread count and previews were ruled out. The two modes also produce
different pixels for the same seed, so re-runs are not reproducible. Forcing
`flash_attn_mode = "on"` gave 6 of 6 runs at 19.8–20.5 s with byte-identical
output and no probe. SDXL at 1024² gains less (62 s vs 69 s). Batched CFG
would close more of the remaining gap to ComfyUI but still produces blank
images on Metal (DMS-021 GROUP_NORM bug), so it stays off. The benchmark
harnesses and logs are in `tmp/dms016-perf/` (git-ignored).

**Background**: attention compares every image patch with every other patch
and the prompt; SD 1.5 at 512² has 4,096 patches, so normal attention builds a
4,096 × 4,096 score table in memory each step. Flash attention computes the same
result in tiles kept in on-chip memory: faster, less memory, and only rounding
differences. It was not already on because the bridge never set
`flash_attn_mode`. It inherited the runtime's default ("auto": probe at load).
DMS-021/DMS-010 deliberately used runtime defaults, and the noisy probe went
unnoticed because most loads choose "on". The DMS-021 FFI timings (18.6 s,
then 15.2 s) and CLI timings (18.9 s, then 52.9 s) hint at it.

**Risks and safeguards**:

- Unsupported hardware: the runtime checks support before each attention call
  and falls back to normal attention, so forcing "on" cannot fail on a device
  without flash-attention kernels.
- Speed: on supported targets (Apple Silicon Metal; RTX A1000 CUDA, where the
  runtime already always selects it), "on" is faster. Some older or non-NVIDIA
  GPUs (for example Vulkan) can be slower. Those are outside the support matrix.
- Numerics: f16 tile computation changes pixels slightly and could, in rare
  cases, overflow to black or NaN images. Rerun the parity tests and check for
  blank or uniform outputs.

**Owner decision (2026-11-02): no Settings toggle.** Users gain nothing by
turning it off on supported hardware and cannot judge when to. A toggle would
also change the pixels for a seed, need recording and enforcing on re-run, and
double the parity and fit matrix. If a model misbehaves with flash attention,
add a data-driven per-family flag in its family settings card instead of a
global switch. Revisit a user-visible option only for hardware where flash
attention can be slower (for example Linux/Vulkan or older GPUs), and prefer an
automatic per-device choice there.

**Implementation (2026-11-02)**: The bridge's additive attention-aware entry
point requests `on` by default while preserving the original C ABI signatures.
The worker accepts the developer-only `DMS_FLASH_ATTN=off` override, rejects
invalid values, and reports an outdated bridge with rebuild guidance. The
supervisor freezes the effective mode and uses a distinct execution policy for
each mode when matching measured fit evidence. Existing measured profiles are
not re-labeled as new measurements. The mode can change fixed-seed pixels and
is not recorded in PNG metadata (DMS-053 remains separate). The native Metal
checks passed on the M3 Max. On 2026-11-02 the owner re-ran the `nsfw_v10`
SD 1.5 comparison in the app: faster than before (about 22 s), but still slower
than StabilityMatrix (about 12 s); the remaining gap is DMS-062. The owner
approved closure on macOS; Windows CUDA remains pending. The [runbook](manual-testing.md#dms-052-deterministic-flash-attention)
records SSIM, timings, image checks, and the initial test-timeout retry.

**Acceptance criteria**:

- [x] The bridge requests flash attention on; no load-time probe is selected (native regression exercises the path).
- [x] A developer-only `DMS_FLASH_ATTN=off` override exists for troubleshooting; there is no Settings UI.
- [x] The execution policy names the change; measured references remain advisory.
- [x] Native Metal parity and app-path tests for SD 1.5, SDXL, and FLUX.1 pass with no blank or NaN outputs, and repeated loads with the same seed give identical images; Windows CUDA pending. (Agent Metal checks passed: two SD 1.5 fresh loads were byte-identical; saved 8-bit images were nonblank and SDXL/FLUX.1 presets were visually inspected. Intermediate NaNs were not directly inspected. Owner approved closure on macOS 2026-11-02.)

**Dependencies**: none. Related: DMS-051, DMS-053.

#### DMS-053 · P2 · OPEN · Generation metadata

**Record generation time and its breakdown in image metadata**

Owner request (2026-11-02): add generation time, with any available breakdown,
to the image metadata.

**Implementation notes** (owner-reviewed plan, not yet implemented):

1. Bridge: record per-generation stage times from the pinned runtime's own
   `… completed, taking Xs` log lines: text encoding (`get_learned_condition`),
   lazy weight loading (`loading tensors`), sampling, and VAE decode
   (`decode_first_stage`). Add the wall-clock total. Expose them through a new
   additive C ABI function (for example `dms_sd_last_timings(context, *out)`);
   existing functions stay unchanged. Stages the runtime does not report are
   null, never guessed. A runtime upgrade must keep a native test proving the
   lines are still parsed.
2. Worker: time model-context creation. The `Completed` event gains an optional
   `timings` object (additive; protocol stays `1.0`; older workers omit it).
3. Supervisor, queue, and app: carry timings on the job. The app adds queue
   wait and PNG-saving time.
4. Metadata: add optional `timings` to the `dmstudio` iTXt JSON (`totalMs`,
   `queuedMs`, `modelLoadMs`, `textEncodingMs`, `samplingMs`, `vaeDecodeMs`,
   `savingMs`). Record the attention mode in the runtime details (for example
   `flashAttention: "on"`, per DMS-052). Older images without these fields still
   parse. The A1111 `parameters` text stays unchanged.
5. UI: Gallery details show the total (for example "Generation time 23.6 s")
   with the breakdown. Add types and guards in `core.ts`, plus tests.
6. Docs: ADR, `STATUS.md`, `CHANGELOG.md`, `requirements.md`, and
   `manual-testing.md`.

**Acceptance criteria**:

- [ ] Report model load, text encoding, sampling, and VAE decode times from the worker, plus queue wait and saving time from the app; unreported stages are omitted, never guessed.
- [ ] Store them as optional `timings` in the `dmstudio` PNG metadata, with the attention mode in the runtime details; older images still parse.
- [ ] Show the total and breakdown in Gallery details.

**Dependencies**: DMS-052 (same native bridge change set). Related: DMS-051.

#### DMS-061 · P2 · DONE (2026-11-02) · Generation queue event ordering

**Keep generation status notifications in causal order**

The first DMS-052 `make check` failed
`runs_queued_jobs_one_at_a_time_in_submission_order`: one job's observer saw
`Running`, then `Queued`, then `Completed`. Previously the queue inserted the
job under a lock but woke the runner before publishing the queued snapshot,
allowing the runner's notification to arrive first. The test uses an independent
scripted executor and the queue code predates DMS-052. Twenty-five isolated
repetitions and the full gate retry passed; they do not prove the race is
fixed. Evidence is retained in `tmp/dms052-validation-20261102a/` as
`make-check.log`, `queue-race-repetitions.log`, and `make-check-retry.log`.

**Implementation (2026-11-02)**: Snapshots are dispatched in state-change
order outside the queue lock. Per-job update sequences also prevent older IPC
responses or events from replacing newer state in Create, which subscribes
before listing the queue. Malformed events and subscription failures are
surfaced. The macOS `make check` passed with 306 Rust and 132 UI tests, with 16
integration tests ignored; 50 repetitions of three forced queue interleavings
passed. The final combined gate after the owner-requested follow-ups passed
with 313 Rust and 143 UI tests, with 16 ignored. The UI regressions use
simulated IPC. The owner confirmed the combined native macOS walkthrough,
including the queue ordering and both usability follow-ups, passed on
2026-11-02. Windows/Linux verification has not been run. See the
[manual runbook](manual-testing.md#dms-061-generation-queue-event-ordering).

**Acceptance criteria**:

- [x] Add a deterministic concurrent regression for a queued snapshot racing
      with the runner's first notification.
- [x] Preserve causal status/progress notifications for enqueue,
      cancellation, retry, and completion without breaking queue responsiveness.
- [x] Verify the desktop does not regress to a stale queued state after a job
      is running (automated regressions pass; owner native macOS walkthrough
      confirmed on 2026-11-02).
- [x] Owner follow-up: open available setup Required files in My models and
      offer a clearly warned first-ready Gallery replacement, preserving compatible
      settings and using replacement defaults otherwise.
- [x] Owner native verification of both follow-ups passed on 2026-11-02; see the
      [combined walkthrough](manual-testing.md#dms-061-required-files-and-gallery-fallback).

**Dependencies**: none.

#### DMS-062 · P2 · DONE (2026-11-04; documentation commit pending) · Generation speed

**Investigate the remaining SD 1.5 speed gap versus StabilityMatrix**

Owner report (2026-11-02, after DMS-052): using the `nsfw_v10` SD 1.5
model and the same prompt and generation parameters, StabilityMatrix took
approximately 12 seconds and DM Studio approximately 22 seconds. DM Studio
improved after deterministic flash attention, but remains about 10 seconds
slower in this comparison. These are reported elapsed times, not yet a
controlled benchmark: matching prompt and parameters alone does not establish
equivalent model bytes, runtime versions, precision, sampler implementation,
backend settings, warm/cold state, or timing boundaries.

**Goal**: Establish a reproducible, apples-to-apples native macOS comparison
and identify the source of the remaining difference, with DM Studio flash
attention confirmed on and no runtime auto-probe. Profile before proposing or
implementing an optimization.

**Investigation (owner-verified 2026-11-03; review pending)**: On the native
M3 Max, five warm worker requests had a 21.514 s median; the comparable
ComfyUI backend/API workflow had a 9.337 s median, with different UI/save
boundaries and documented precision, caching, and backend differences. Most
of the measured inference difference was in sampling, with a smaller decode
difference. One unrandomized same-backend CFG-splitting control differed by
about 0.680 s in ComfyUI sampling; a later reproduction drifted substantially.
Neither establishes a causal effect or a stable-diffusion.cpp batching speedup.
The [research report](research/dms-062-generation-speed.md) contains raw
samples, provenance, image/attention checks, limitations, and reproduction.
The owner repeated the worker measurement and confirmed two matching,
nonblank desktop generations with previews; the agent verified PNG saving
using that run's output.

**Batched-CFG fix (owner-approved 2026-11-03; owner-verified 2026-11-04)**:
a DMS-052-era patch to the Metal `GROUP_NORM` kernel (upstream #2149) had
fixed the white-image bug but was never measured. It cuts about 6 s of
sampling at 30 steps (about 20 s to 14 s). `make native` now applies
`patches/ggml/0001-metal-group-norm-batch.patch` to a ggml copy under
`target/native/` (the submodule stays clean), and the bridge enables
batched CFG on Metal only (CUDA unverified). Same-seed batched and unbatched
images are byte-identical. A cached build silently kept the old embedded
kernel, so `make native` disables sccache for ggml and rebuilds embedded Metal
kernels on every build.

**Post-fix profiling (2026-11-03; paused for later)**: Warm worker medians
were 15.847 s total, 13.630 s sampling, and 2.210 s decode; separate
ComfyUI API medians were 9.523 s, 9.213 s, and 0.195 s. These have
different UI/save boundaries and sample counts. The owner's Metal traces
show the gap within GPU compute intervals, not long gaps between them;
Shader Timeline reported an unsupported counter profile and yielded no
per-shader samples. The worker/desktop were debug binaries, but the
measured native C++ bridge was built with Release `-O3`; no controlled
debug/release worker A/B has been run. The
[research report](research/dms-062-generation-speed.md#post-fix-comparison-the-remaining-gap)
records the traces, graph differences, rejected controls, and next
measurements. The remaining kernel-level cause is not established.

**Acceptance criteria**:

- [x] Record the device/OS, app and runtime versions, model checksum, seed,
      prompt, and generation parameters used in the comparison.
- [x] Compare equivalent model files and settings on native macOS Metal, and
      state any unavoidable differences between the applications.
- [x] Separate cold model-load time from warm generation time; report DM Studio
      sampling time and measurable text-encoding, decode, and save overhead.
      Define the timing boundary used for both applications. The paired
      direct-bridge measurement separately records context creation and the
      runtime's logged lazy tensor loads; it excludes unlogged preparation and
      is not a complete disk-cold model-load total.
- [x] Confirm DM Studio used flash attention `on` and did not run the runtime
      auto-probe during measured runs.
- [x] Document repeated-run results and variability, identify measured sources
      of the remaining difference where possible, and recommend a follow-up only
      when supported by evidence.
- [x] Complete the owner native macOS walkthrough and verify the PNG-save
      measurement using the resulting worker output.
- [x] If a follow-up changes generation behavior or output quality, verify
      fixed-seed reproducibility and image quality on native Metal. Batched CFG:
      byte-identical to unbatched for the same seed; native smoke tests pass.
- [x] Owner verified the batched-CFG build on native macOS; confirmed it
      seems fine. See the [manual verification record](manual-testing.md#dms-062-batched-cfg-fix-owner-verified-2026-11-04).

**Scope and constraints**: Investigation and measurement first; do not assume
the gap is caused by flash attention or another particular setting. Do not add
a Settings toggle or change DMS-052's default attention policy in this ticket.
Do not implement an optimization without a separately approved plan (the
batched-CFG fix was approved on 2026-11-03).

**Related**: DMS-052 (deterministic flash attention), DMS-053 (generation
timing metadata), DMS-051 (FLUX.1 performance).

**Dependencies**: none.

#### DMS-080 · P2 · IN PROGRESS · Inference performance and model residency

**Measure speed options and avoid redundant model loads**

Follow-up to DMS-062. The owner asked for further inference-performance work
after reviewing earlier speed-up notes. Phase A (benchmarks) and Phase B
(LoRA context reuse and two-context residency) were approved on 2026-11-14.
For residency, the owner chose a two-context LRU gated on available memory
over deferring it.

**Phase A result**: On the M3 Max, weight quantization gave no Metal speedup
and lost quality. UCache helped SD 1.5 only when it skipped steps. Spectrum
was about twice as fast but visibly degraded images. TAESD/TAESDXL cut decode
by about 4–6× at a small quality cost. See the
[research report](research/dms-080-inference-performance.md).

**Phase B result**: Adding, changing, or removing LoRAs reuses one
runtime-LoRA context per model instead of reloading it, and Metal keeps up to two models
resident. Returning to a resident model skips its load (SD 1.5 14.3 s to
10.4 s, SDXL 19.1 s to 12.7 s at 512 px and 12 steps). Outputs match fresh
workers exactly. See [ADR-039](decisions/0039-resident-context-reuse.md).

**Windows validation before the fixes (2026-11-15)**: On the Windows 11
RTX A1000 4 GiB device, `make native` and a later `make check` passed.
Earlier gate runs failed once in a Create test and once in the residency race
tracked below. Direct CUDA SD 1.5 checks reused the context across LoRA
additions, weight changes, stacks, and removal; repeated and fresh-worker
images were byte-identical. SDXL model switches, CPU-offload changes, and
unload/reload also completed with matching SD 1.5 output. A multi-file FLUX
context was reused after reordering components, and its repeated and
after-unload images were byte-identical; the measured 512-pixel jobs took
38.3 s cold and 10.5 s warm. These are individual timings, not a benchmark.
The SD 1.5 desktop-core parity test passed all six cases (SSIM 0.9584–0.9988,
threshold 0.90). The SDXL desktop-core test completed four presets,
previews, cancellation, and recovery but could not finish its macOS-only
image-to-image section. See DMS-081–083 for the discovered regressions and
test gaps. The native desktop UI walkthrough had not yet been run. Windows
intentionally retains full verification rather than the Unix checksum cache.
Evidence is under `tmp\dms080-windows-validation-20261115-015750-40360\`,
`tmp\dms080-win-app-parity-20261115-021908-31948\`, and
`tmp\dms080-win-sdxl-20261115-022335-33140\`.

**Windows validation after the fixes**: SD 1.5 desktop-core parity again
passed all six cases (SSIM 0.9584–0.9988). SDXL and FLUX completed their four
text-to-image presets, preview, cancellation, and recovery checks; each
rejected an unsupported Windows image-to-image request and recorded the
comparison as skipped. These tests bypass Tauri IPC and React. Native
sampling, preview and bridge-compatibility checks passed; the formerly
intermittent supervisor test passed 50 consecutive runs, and the two Create
selection regressions passed a 30-repeat run. The owner confirmed the native
Windows UI walkthrough passed. `make check` passed with 499 Rust and 396 UI
tests (22 Rust tests ignored). Evidence is under
`tmp\dms080-fixes-20261115-030514-19248\` and
`tmp\dms080-windows-validation-20261115-015750-40360\`.

**Acceptance criteria**:

- [x] Benchmark quantization, UCache, Spectrum, TAESD decode, and flash
      attention on SD 1.5 and SDXL with fixed seeds, recording timing and
      image quality.
- [x] Reuse the resident context when only the LoRA selection or weights
      change, including the first LoRA after a job without one, with
      byte-identical output versus a fresh worker.
- [x] Keep up to two contexts resident on Metal with an available-memory
      gate, and evict and retry once when a load runs out of memory.
- [x] Add ignored native tests for adapter reuse and model alternation.
- [ ] Owner native macOS walkthrough of LoRA changes and model switches. See
      the [manual test](manual-testing.md#dms-080-resident-context-reuse-native-macos).
- [ ] Phase C (fast decode, UCache, upstream pin bump) needs a separately
      approved plan.

**Scope and constraints**: No change to default image output, attention
policy, precision, or the supervisor's offload rules. CUDA keeps one context.

**Related**: DMS-062, DMS-052, DMS-020 (LoRAs), ADR-033.

**Dependencies**: DMS-062.

#### DMS-081 · P2 · DONE (2026-11-16; e07e398) · Resident controls can report a false busy state

After generation has completed, the supervisor's idle reaper can hold the
same state mutex used to infer whether generation is active. On Windows,
`resident_models_are_reported_limited_unloaded_and_cleared` failed 5 of 30
isolated repetitions: an idle snapshot reported `busy`, or `unload_all`
returned `Busy`. Settings can therefore temporarily show a generating
notice or reject an unload while no job is running.

**Acceptance criteria**:

- [x] Idle residency snapshots and unload actions do not mistake idle-reaper
      lock contention for a running generation.
- [x] Unload actions still reject a genuinely running generation; add
      deterministic regression coverage for both states.
- [x] Confirm residency controls in the native Windows UI.

**Related**: DMS-080. Evidence:
`tmp\dms080-windows-validation-20261115-015750-40360\supervisor-repeat-failures.log`.

#### DMS-082 · P2 · DONE (2026-11-16; e07e398) · Native progress can mislabel preparation as finishing

The native CUDA callback emits model-tensor and decode progress as well as
sampling progress. In a 12-step SD 1.5 job, it reported `686/686` before
sampling `1/12` and `2/140` after `12/12`. The queue forwards these totals
to Create. Replaying the events through its label function returned
**Finishing image** before sampling and **Step 2 of 140** afterward. At that
point, the native UI itself had not been inspected.

**Acceptance criteria**:

- [x] Preparation, sampling, and finishing labels and progress reflect the
      actual generation phase, including native callbacks with non-sampling
      totals.
- [x] Add regression coverage for native multi-phase progress without
      losing real sampling or completion updates.
- [x] Confirm labels and incompatible-bridge guidance in the native Windows UI.

**Related**: DMS-080. Evidence:
`tmp\dms080-windows-validation-20261115-015750-40360\cuda-run-03\resident.events.jsonl`
and `native-status-label-result.json` in the same validation directory.

#### DMS-083 · P2 · DONE (2026-11-16; e07e398) · Restore native validation test coverage

Before these fixes, the ignored native sampling smoke test failed because it
expected every update to be progress, while the worker also emits DMS-080
stage updates. On Windows, `sdxl_app_path` completed text-to-image checks
but failed when it attempted unsupported image-to-image; the FLUX test had
the same unconditional section. These were test coverage gaps, not evidence
that Windows image-to-image is supported. The optional Windows CUDA study
also rejected stage and residency events, and its test-only tracing proxy
predated the LoRA and sampling-progress bridge ABI.

**Acceptance criteria**:

- [x] Update the native sampling smoke test for stage events while retaining
      its sampling-override and preview checks.
- [x] Run SDXL and FLUX desktop-core tests to completion on Windows for
      supported workflows, without dropping macOS/Metal image-to-image
      coverage or claiming unsupported Windows behavior.
- [x] Restore the optional CUDA tracing proxy and study's event handling;
      verify tracing and rejection of an incompatible underlying bridge.
- [x] Update the Windows validation runbook to match the executable tests.

**Related**: DMS-080. Evidence:
`tmp\dms080-windows-validation-20261115-015750-40360\native-sampling-smoke.log`
and `sdxl-app-path.log` in the same directory; post-fix tracing evidence:
`tmp\dms010-windows-study\proxy-smoke-9160\` and
`tmp\dms080-windows-validation-20261115-015750-40360\fix-green-trace-old-bridge.log`.
The 36-generation allocation study was not rerun.

#### DMS-084 · P2 · DONE (2026-11-16; e07e398) · Create can overwrite an early model selection

The model options can render before the default-selection effect runs. A
selection made immediately can then be replaced by the stale default; an
automated Create test intermittently observed the default instead of the
requested model. Initial selection now runs before the options can be
interacted with.

**Acceptance criteria**:

- [x] An immediate choice remains selected, with the existing settings
      preservation and compatibility validation intact.
- [x] Add a regression that selects the model as soon as its option appears.
- [x] Confirm model selection in the native Windows UI.

**Related**: DMS-080. The initial failure is retained in
`tmp\dms080-windows-validation-20261115-015750-40360\make-check.log`.

#### DMS-085 · P2 · OPEN · First-class MOSS-Image, Krea 2, and Qwen-Image families

**Make these image-generation families work through the normal DM Studio
workflow**

**Owner direction (2026-11-15)**: Plan first-class MOSS-Image, Krea 2, and
Qwen-Image support alongside the existing image families. Include both original
Qwen-Image and Qwen-Image 2.1. Match compatible installed companions and offer
downloads for missing files, with confirmation before downloading. This is a
planning decision, not approval to implement or a change to the historical
first-release boundary.

**Gated license links (2026-11-30)**: Owner-approved. Recipes may declare
an optional `gated_access` block (license name and pinned official Hugging
Face file). It replaces the hard-coded Krea access check; Krea Raw and Turbo
declare it. Setup details link to the official page and to Settings. Plan
preview, confirmation and queued execution all read the recipe's block.
Mocked resolver, backend and UI tests and `make check` pass; the native
walkthrough is pending.

**Encoder download correction (2026-11-30)**: The owner reported
`krea-qwen3vl-llm: Download source is unavailable (HTTP 404).`
Both Krea recipes mistakenly used `Qwen3-VL-4B-Instruct-Q4_K_M.gguf`.
The pinned Hugging Face tree names it `Qwen3VL-4B-Instruct-Q4_K_M.gguf`
and confirms the existing size and SHA-256. The owner-approved correction
changes only that path and the unreleased lock hashes, with a regression for
both variants. A failed job's approved source remains stale; queue a new
reviewed setup plan after restart to reuse completed components. Native
download verification is pending; access and retry policies are unchanged.

**Stored recipe revision recovery (2026-11-30)**: Cancelling and queueing a
fresh Krea job failed with `Recipe revisions are immutable; the stored content
differs.` The previous edits reused revision 1 despite download execution having
stored its earlier content. The owner-approved fix advances all seven changed
DMS-085 recipes to revision 2 and refreshes lock hashes. A desktop regression
reproduces the conflict and verifies the new definitions register without
overwriting old revision history. Completed files and their checksum identities
are unchanged. Restart, cancel the failed job and confirm a new plan; do not
reset SQLite or weaken immutability/retry checks. Native owner recovery
verification and commit approval remain pending.

**Owner-approved refinement (2026-11-30)**: The owner reported successful
access verification enabling downloads, but acceptance instructions and a
duplicate License-table CTA remained. Remove that CTA, retain concise
use/deployment and companion-license disclosures, add spacing before the
download confirmation, and put the two blocked-access buttons in a wrapping
row. Preserve provider failure details without appending duplicate guidance.
Regression tests cover one blocked-state CTA, refresh removing access actions,
and download review remaining required. `make check` passes. Native review of the refinement
remains pending.

**Owner direction (2026-11-30)**: Validate text-to-image for the new families
first, then add image-to-image, inpainting and LoRA. Every feature must be
supported for every model unless the model itself cannot support it; app
limitations are not acceptable reasons to leave a feature gated.

**MOSS and Krea Turbo editing (2026-12-09)**: The exact bundled MOSS Base,
MOSS SFT and Krea 2 Turbo stacks now use the shared source and mask paths on Apple silicon with
Metal. In native same-seed comparisons, changing only the source changed both
outputs for each setup; a zero-feather half-mask preserved every unpainted pixel and changed
the painted half. The app reports the capabilities before download. Prompt
accuracy and the owner walkthrough remain open. Qwen-Image 2.1 Turbo also
supports strength-based image-to-image: changing the source changed the
output by 32.36 mean RGB levels. Its inpainting probe failed because the
bridge mask compositor accepts RGB but the model produces RGBA. This is an
app/runtime gap, not evidence that the model cannot inpaint. Krea Raw and the
other Qwen text setups are not enabled for strength-based editing. Krea and
Qwen LoRAs remain open. See
the [native runbook](manual-testing.md#dms-085-moss-and-krea-turbo-editing).
These checks prove input influence and mask preservation, not edit quality. A
same-seed Krea Turbo comparison with a feather-8 rectangular mask found that 20
steps, CFG 3 and shift 5 (MOSS-like values, which Create keeps when switching
setups) badly distorted the painted area; Turbo defaults gave recognizable
edits but still visible seams at the mask edge.

**MOSS LoRAs (2026-12-01)**: The approved slice enables compatible LoRAs for
Base and SFT text-to-image while retaining unknown-compatibility confirmation
(made a non-blocking note on 2026-12-06 by the ADR-033 amendment),
known mismatch rejection, checksum verification, worker negotiation and
required-adapter application. On the M3 Max, the anime adapter identified
below was imported in place with each pinned component stack. Both variants
produced recognizable astronaut images through the desktop-core queue; the
Gallery index and source-bound re-runs retained the LoRA selection and weight.
Two same-seed baselines matched exactly, as did each LoRA output and re-run.
Mean absolute RGB changes from baseline were 44.088 for Base and 40.817 for
SFT. Artifacts are under
`tmp/moss-lora-20261201-231854/`. This is one adapter and one device, not
general compatibility or independent parity evidence; the Tauri UI and
owner walkthrough remain pending. Krea and Qwen LoRAs remain gated.

**Qwen 2.1 reference editing (2026-11-30)**: The owner reports trying a few
families successfully for text-to-image; this is not a complete family
walkthrough. The approved next slice adds separate Base and Turbo edit
recipes, reusing the text stacks plus a pinned Qwen3-VL vision encoder.
Create requires a strengthless source, and the queue, Gallery and MCP preserve
the reference independently of strength-based image-to-image. Version 9 PNG
metadata and the index sentinel prevent older readers silently dropping it.
On the M3 Max, both setups generated a visibly blue kite from the same red-kite
source through the desktop-core queue, with saved metadata and compatible
re-run checks. This is bounded evidence, not parity or a quality guarantee.
The owner confirmed the reference-edit walkthrough passed on 2026-12-01.
Other families' editing, inpainting, LoRA, fit and parity remain open; DMS-085
is not complete.

**Delete setup files (2026-12-01)**: For reclaiming disk space, the owner
asked for a delete-all counterpart to setup downloads and chose to keep shared
files by default with an opt-in checkbox. Required files now offers Delete setup
files with a reviewed confirmation; deletion reuses the per-file removal check
and is blocked during downloads. Original-location imports are only unlisted.
Two regressions (with and without shared files) failed before implementation.
The owner confirmed the setup/file deletion walkthrough passed on 2026-12-01.

**Models action prefill correction (2026-11-30)**: The owner encountered stale
Flow shift and Scheduler values after Create with this model selected Qwen.
That explicit action now replaces the whole generation-settings object with
the target's defaults, including fixed sigma schedules, on every invocation
even for the same model. Prompt, negative prompt, seed and source inputs remain
subject to compatibility checks. Ordinary dropdown parameter preservation and
Gallery/history checks are unchanged. A reset-button workaround was rejected.
Three new regressions failed before the fix; `make check` now passes with
443 frontend tests. The owner confirmed the walkthrough passed on 2026-12-01.

**Implementation update (2026-11-29)**: The owner approved this plan and
reference testing under the Qwen Research and Krea 2 Community licenses.
Alpha-preserving output, Gallery PNG thumbnails, extended worker-component
negotiation, and sampling-schedule transport are implemented. Dependency
planning reuses imported local bytes when their SHA-256 exactly matches the
trusted recipe pin, without requiring the import's role classification; unknown
roles remain unusable for unpinned matches. Parseable unclassified model files
with a possible pinned size are hashed on import or when an older kept-in-place
import is revisited. Missing and size-changed files are excluded from setup
plans; generation verifies the bytes before loading. Tokenizer JSON import and
setup downloads require a bounded asset pinned by revision and checksum, and
validate its JSON model object; folder scans do not index arbitrary JSON.
Resolver and desktop regressions cover the exact-match path. MOSS and Krea
cards recognize the reference Base/SFT and Raw/Turbo GGUF headers. Detection-only
Qwen cards recognize the tested original and 2.1 GGUF headers, without changing
the existing FLUX card; Layered and MAGE inputs remain unsupported.
Experimental MOSS Base/SFT, Krea Raw/Turbo, original Qwen, Qwen 2.1 and
Qwen 2.1 Turbo setups pin their companions and have passed in-place imports,
generation, Gallery metadata and re-run checks through the native desktop-core
path. Krea setup downloads require authenticated access to the corresponding
official gated model. Imported local files remain subject to their applicable
license and access terms.
For these new families, the advisory estimate reports unknown rather than
claiming fit from a heuristic calibrated on older architectures.
Unverified LoRAs are blocked for these new families. SQLite schema 19 preserves
existing setup associations while adding LLM, vision-encoder and tokenizer
roles, which are required to register downloaded new-family components.

On the native M3 Max/48 GiB macOS baseline, the pinned runtime CLI generated
512x512 smoke images for MOSS Base and SFT using 20 steps, CFG 3, seed 42 and
CPU offload. Wall times were 68.54 s and 62.80 s; reported peak process
footprints were 11,839,333,352 and 11,844,248,552 bytes, respectively.
Both produced nonuniform images recognizable as the requested red kite over
a lake. A Base 1024x1024 run with the same settings took 409.85 s and reported
a 11,979,695,152-byte peak footprint; other checks and downloads were active,
so this is not a controlled benchmark. These isolated CLI runs are not
app-path, output-parity, or fit evidence. The verified files used were:

| Component                                                                 | Source revision                            | SHA-256                                                            |
| ------------------------------------------------------------------------- | ------------------------------------------ | ------------------------------------------------------------------ |
| [Base Q4_K](https://huggingface.co/leejet/MOSS-Image-Base-GGUF)           | `1180b9fbb288fa0fed80d43521f48e93ffdfd99a` | `bf696d92122756ddcc6518d8ef9ffd648fa1de0931571432e0c43837d7f1371b` |
| [SFT Q4_K](https://huggingface.co/leejet/MOSS-Image-SFT-GGUF)             | `2df0cb525ccf55467c6f8a9ee52fa8310db23b34` | `902dbb0364d8b313cd91792b3cfe7c87b987386f0c5414986f3f1027b82b2225` |
| [Qwen3.5 9B Q4_K_M](https://huggingface.co/unsloth/Qwen3.5-9B-GGUF)       | `3885219b6810b007914f3a7950a8d1b469d598a5` | `03b74727a860a56338e042c4420bb3f04b2fec5734175f4cb9fa853daf52b7e8` |
| [FLUX.2 VAE](https://huggingface.co/Comfy-Org/MOSS-Image)                 | `2929efe3cdd506c0a430bcfca70a9a8d805cc095` | `868fe7b343cc8f3a19dbcfcafbc3d5f888802be3f89bd81b65b3621a066ce8f3` |
| [Qwen3.5 tokenizer](https://huggingface.co/OpenMOSS-Team/MOSS-Image-Base) | `85975793d8b3d432f1b6e27f352abaa4c2a4c0d3` | `06b9509352d2af50381ab2247e083b80d32d5c0aba91c272ca9ff729b6a0e523` |

The 512x512 Base stack also produced a recognizable output through the
supervisor, worker, and extended native bridge with sampling progress and a
resident tokenizer component. This is not the desktop app path or a parity
comparison; the worker's RNG and memory policy differ from the CLI run.
This smoke also exercises flow-shift and custom-sigma transport through the
worker and native bridge; those values are ABI coverage, not MOSS defaults.
The bundled MOSS settings (512x512, 20 Euler/discrete steps, CFG 3, flow
shift 5, seed 42) subsequently ran both variants through in-place import,
desktop readiness and queue, native generation, PNG metadata, Gallery listing
and re-run reconstruction on macOS. Both outputs depict the requested red
kite. The retained outputs are under
`tmp/dms085-moss-app-1795974502767783000/`; the app-path test bypasses
Tauri IPC and React, and does not establish parity or fit evidence. A separate
live setup download check imported the three large Base
components in place, required confirmation, downloaded and verified only the
pinned tokenizer, and resolved the resulting setup as ready. It bypassed the
Tauri/React and download-job queue paths and did not download the other
components. The oversized Qwen3.5 GGUF tokenizer metadata exceeds the bounded
header parser; an exact trusted checksum can identify it as a component
without classifying or accepting the oversized header as a standalone model.
The [Qwen-Image 2.1 Q4_K](https://huggingface.co/leejet/Qwen-Image-2.1-GGUF)
diffusion file at revision `0bca76da6edd8a18211e9717454615c1bbaaf6ed`
also matches SHA-256
`29f9c83c249ff0292fb2943fceddfa2319b446601866c82a4f8be062abea72c2`;
its companions now have verified hashes: the [Qwen3-VL 8B GGUF](https://huggingface.co/Qwen/Qwen3-VL-8B-Instruct-GGUF)
at revision `f982a07559d4a2f6c8744d840bf6fccab30eea96` is
`67d1659bfe71b89d50b45a4ad1a9e5b997e5bb16ce5da66a6a6167abd569e9e2`;
its `mmproj-Qwen3VL-8B-Instruct-F16.gguf` companion is
`ca524100ebf825c9a870db1c580d03879e0da0ab2541697e2458e64891cf9d38`
and 1,159,029,824 bytes;
the [Qwen-Image 2.1 VAE](https://huggingface.co/Comfy-Org/Qwen-Image-2.1)
at revision `aacf31a6d48e707f352ecba714cee0680da3479b` is
`bb21f7473051e1ac368515dd3f2e15cd44d7a11748ee8823e1ddca3e4876b7c9`.
The pinned CLI generated a 512x512 RGBA image with 20 Euler steps, CFG 6,
seed 42, and CPU offload in 139.27 s; the output SHA-256 is
`bab0cdc149a0dc4697a243f67aad35f404625eeb2d9460519275b19bcba7c5b8`.
The reported peak process footprint was 13,356,165,224 bytes. This is CLI
smoke evidence only, not desktop app-path, output-parity, or fit evidence.
The same verified Qwen-Image 2.1 stack also passed an ignored native smoke
through the supervisor, inference worker, and extended native bridge. The
512x512 request used Euler, the `flux` scheduler, CFG 6, 20 steps, and seed 42;
it completed in 140.08 s with sampling progress and a resident LLM component.
The worker emitted four-channel RGBA PAM data. This does not verify the
desktop app's conversion to a stored PNG, app-path parity, or hardware fit.
The original [Qwen-Image Q4_K_M](https://huggingface.co/QuantStack/Qwen-Image-GGUF)
diffusion file at revision `257f261fa92593bed760aa6fa3f7921a49fea00f`
matches SHA-256
`645473886d7dbb0103f84c563c798f7b0867293d919752d4d6be6a432b0bc988`.
Its [Qwen2.5-VL 7B Q4_K_M text encoder](https://huggingface.co/mradermacher/Qwen2.5-VL-7B-Instruct-GGUF)
at revision `cfa2baa09946b211c107e6e104948987a64dd2c1`, file
`Qwen2.5-VL-7B-Instruct.Q4_K_M.gguf`, has verified SHA-256
`0f00a930ba3108b6861ddadf74d8ebbd82e257c63eba728e62c3e8970f5eed94`.
Its native generation evidence is recorded below.
The [community Krea Raw Q4_K_M](https://huggingface.co/realrebelai/KREA-2_GGUFs)
file at revision `9721c3ec932c43dff6dbb5793a816d9ad105277f` matches
SHA-256 `f52b99ec56380db4ea05614a2299b9420e04b1214fcfb5151059cc569bdf5b9e`;
the pinned CLI generated a 512x512 RGB image in 183.76 s with a reported peak
process footprint of 17,309,414,192 bytes. Its output SHA-256 is
`f7f9b6119bb160f13778ab79cc00487c49b4087cbf6c394ebd0a27a18a296351`.
This is CLI smoke evidence only; subsequent desktop-core evidence is recorded
below, and parity and fit evidence remain outstanding. The Krea 2 Turbo Q4_K_M
diffusion file at revision `9721c3ec932c43dff6dbb5793a816d9ad105277f`,
`TURBO/Krea-2-Turbo-Q4_K_M.gguf`, is 7,216,993,376 bytes and matches SHA-256
`273a98be1afe317bc7228403b6434647eaf866cebe6aff1980c401b950473807`.
Hugging Face LFS tree metadata matches the local Krea companions: the
[Qwen3-VL 4B Q4_K_M encoder](https://huggingface.co/Qwen/Qwen3-VL-4B-Instruct-GGUF)
at revision `1cd86afb9a95c410a6038ab3b40d8b578c892266`, file
`Qwen3VL-4B-Instruct-Q4_K_M.gguf`, is 2,497,281,664 bytes with SHA-256
`66358cb18bb6b3b1b6675aa412c7a88ef01d228f481184d13668e5201c730a0a`; the
[Wan 2.1 VAE](https://huggingface.co/Comfy-Org/Wan_2.1_ComfyUI_repackaged)
at revision `d6258323e18f14c60d37899da97ca555f3118259`,
`split_files/vae/wan_2.1_vae.safetensors`, is 253,815,318 bytes with SHA-256
`2fc39d31359a4b0a64f55876d8ff7fa8d780956ae2cb13463b0223e15148976b`.
The original [Qwen-Image VAE](https://huggingface.co/Comfy-Org/Qwen-Image/tree/1f12b17be14c89b026c51a91d67c32f84bb047bc/split_files/vae)
also matches its LFS object at revision
`1f12b17be14c89b026c51a91d67c32f84bb047bc`, file
`split_files/vae/qwen_image_vae.safetensors`, 253,806,246 bytes,
SHA-256 `a70580f0213e67967ee9c95f05bb400e8fb08307e017a924bf3441223e023d1f`.
The original Qwen stack passed a 512x512 supervisor/worker/native smoke using
Euler, CFG 2.5, flow shift 3, 20 steps, and seed 42. It completed in 189.58 s,
produced valid nonuniform PPM output with SHA-256
`94c980d839cedbda2dbfeb28f0232aa42f9e73f7dbd3e57690b426e604929f42`, reported
sampling progress, and retained its LLM component. Krea 2 Turbo also passed a 512x512
supervisor/worker/native smoke with runtime-default sampling, 20 steps, and seed 42. It completed in 179.82 s, produced valid nonuniform PPM output with SHA-256
`cf6a6305464cb72689d443ff727e92b20ba1e08da78bb48bf1efcb3ef8a066fd`, reported
sampling progress, and retained its LLM component. This likewise does not
verify the desktop app path, parity, or fit. Reference artifacts are retained
under `tmp/dms085-reference/`.

The original Qwen, Qwen 2.1 and 2.1 Turbo experimental setups also passed
native desktop-core imports, readiness, queued generation, PNG metadata,
Gallery inventory and re-run reconstruction at 512x512 and seed 42. The 2.1
outputs retained non-opaque alpha; Turbo retained the fixed eight-step sigma
schedule through the Gallery's f32 metadata. Turbo's output showed a red kite
against transparency rather than the requested lake, so this is not parity or
comprehensive prompt-quality evidence. These tests bypass Tauri IPC and React.
Outputs are retained under `tmp/dms085-qwen-app-1795975558749556000/`,
`tmp/dms085-qwen-app-1795975837029380000/` and
`tmp/dms085-qwen-app-1795976437718608000/`. Fit, full downloads and owner UI
walkthroughs remain pending; MCP coverage is recorded below.

The official Krea Turbo example uses eight steps and disables CFG using its
own `0.0` convention. In the pinned stable-diffusion.cpp runtime, CFG `1.0`
instead selects the positive-conditioned result without classifier-free
guidance. On the native worker path, eight Euler/discrete steps, CFG 1, flow
shift 1.15, 512x512 and seed 42 completed in 54.90 s and produced a recognizable
cat holding the requested “Krea 2” sign; the PPM SHA-256 is
`cea60bf982d147f62ad8e34be2916724714ba891f671b49ee707c1f5b6b53559`.
A trial with CFG 0 instead produced an unrelated landscape, so the upstream
`0.0` value must not be copied directly into this runtime's CFG field. These
are bounded worker smokes, not desktop app-path or output-parity evidence.
Krea Raw also produced the requested cat and sign at 512x512 using the
upstream example's 52 steps and CFG 3.5 with Euler/discrete, flow shift 1.15,
and seed 42. The worker run took 442.77 s and the output PPM SHA-256 is
`9f7fbe5f130f601782ea83ed2f2488e366e9fd99e5ac2f876319f53dfa157bc4`.
The Krea Raw model card describes it as primarily a base for fine-tuning, not
its recommended inference release. Both Krea setups also passed native
desktop-core imports, readiness, queued generation, PNG metadata, Gallery
inventory and re-run reconstruction with the reference defaults and seed 42;
each image visibly shows the requested cat holding the "Krea 2" sign.
Outputs are retained under `tmp/dms085-qwen-app-1795976858397786000/` and
`tmp/dms085-qwen-app-1795977384439698000/`. These tests bypass Tauri IPC and
React and do not establish parity, fit or authorized live access validation.

The pinned runtime does not include upstream Krea Kohya LoRA name-conversion
fix `b43ce4badd8130e743be3096024f4fac5b05719e`, which protects the
`text_fusion`, `layerwise_blocks`, and `refiner_blocks` tokens during
underscore conversion. Krea LoRAs remain unverified and must not be enabled
on the strength of text-to-image smoke tests.

A MOSS Base image-to-image investigation passed through the native worker with
a retained 512x512 RGB source, strength 0.6, Euler/discrete, 20 steps, CFG 3,
flow shift 5 and seed 42. The output retained the lake and kite, but the
requested blue kite remained predominantly red, so this did not establish
semantic validation. The source and result are under
`tmp/dms085-worker-1795977467584081000/`. At strength 0.75, a pinned CLI run
produced a predominantly blue kite, but the corresponding worker output still
had a predominantly red kite. Those results are under
`tmp/dms085-moss-img2img-075/` and `tmp/dms085-worker-1795978212690265000/`;
the default CLI used a different RNG. Repeating the CLI run with CPU RNG, as
used by the worker, produced pixel-identical RGB output to the worker. That
bounded runtime/worker comparison is not the independent stable-recipe parity
gate or evidence that the requested edit succeeded. The CPU-RNG output is under
`tmp/dms085-moss-img2img-075-cpu-rng/`. See the newer controlled comparisons
above for evidence of source and mask influence.
Qwen 2.1's documented editing
path uses a reference image and separate GGUF vision weights, whereas the
current image-to-image bridge supplies an initial image; it cannot be enabled
by treating these two runtime inputs as interchangeable.
Using the pinned runtime CLI, Qwen 2.1 Turbo and its Qwen3-VL vision encoder
with the same source, an eight-step reference-image edit changed the red kite
to blue while retaining a lake scene. This confirms the separate native
reference-image path on the tested stack. After the owner chose separate edit
setups, the worker and native bridge gained a separately negotiated,
strengthless reference-image command. The Turbo reference edit also passed
through this worker path and visibly changed the kite to blue. The CLI and
worker artifacts are under `tmp/dms085-qwen21-reference-edit/` and
`tmp/dms085-qwen21-edit-worker-1796016297300643000/`. Desktop setup, queue,
Create, Gallery and MCP integration remain outstanding; editing is not yet a
DM Studio workflow.

A representative Apache-2.0 MOSS SFT anime LoRA from
`axiomofmind/Moss-image-anime-lora` revision
`38fa56fa567b70412828ac67c050a4c2c1a5c40a`, file
`MOSS-Image-Anime-LoRA-ComfyUI.safetensors`, SHA-256
`6661f88183757c7be9044578d3907335d6abe83a736995bd502b78db2c5b83cf`,
was exercised at weight 1 on the pinned CLI and the native worker at 512x512,
20 Euler/discrete steps, CFG 3, flow shift 5 and seed 42. The CLI reported all
504 LoRA tensors applied; both outputs showed an anime-style astronaut. A
subsequent worker run with and without the adapter produced different outputs
for the same prompt and seed.
The images were similar, but not pixel-identical. Artifacts are under
`tmp/dms085-moss-sft-lora-cli/`, `tmp/dms085-worker-1795978641936619000/` and
`tmp/dms085-worker-1795978807433865000/`.
This initial worker investigation was not desktop-path, all-adapter, or
independent parity evidence; the later desktop-core validation is noted above.

An isolated native Tauri app with a disposable registry and synthetic MCP token
checked MOSS, Krea and Qwen dependency plans; without official Krea access, both
Krea plans required resolution. Qwen 2.1 Turbo's saved Gallery request was
re-run through MCP and the actual generation queue: the saved PNG retained
non-opaque alpha, and Gallery details preserved the model, prompt, parameters,
fixed sigma schedule, dimensions and seed. In a separate isolated registry,
MCP confirmed a MOSS Base plan with three imported, cached components and only
the 19,989,325-byte tokenizer missing. The real download job completed,
registered the pinned tokenizer, and the setup became ready. These checks do
not cover the Settings UI, all model downloads, or authorized Krea access.

**Proposed initial variants and component sets**:

| Model variants to verify     | Companions indicated by the pinned runtime                                                                       |
| ---------------------------- | ---------------------------------------------------------------------------------------------------------------- |
| MOSS-Image Base and SFT      | Qwen3.5 9B text encoder, FLUX.2 VAE, external tokenizer JSON                                                     |
| Krea 2 Raw and Turbo         | Qwen3-VL 4B text encoder, Wan 2.1 VAE                                                                            |
| Original Qwen-Image          | Qwen2.5-VL 7B text encoder, Qwen-Image VAE                                                                       |
| Qwen-Image 2.1 and 2.1 Turbo | Qwen3-VL 8B text encoder, distinct Qwen-Image 2.1 VAE; GGUF reference-image editing also requires vision weights |

These are candidates to validate, not claims that all variants, precisions,
hardware combinations, or existing editing features already work. The runtime
is pinned to `e41fbcf455e0fbb45e08bd535b00d6cba865e921`, which includes all
three families. Its MOSS INT8 ConvRot path documents CPU fallback; a newer
runtime may improve Metal acceleration, but a pin upgrade is not an established
prerequisite. INT8 ConvRot requires the runtime's patched GGML build, which
must also be verified. The smoke results above are not comprehensive evidence
of compatibility, output quality, memory use, or speed.

**Approved implementation plan**:

1. Establish reference configurations for each proposed variant using the
   pinned runtime guides and actual artifacts. Record exact model revisions,
   component hashes, source access, licenses, recommended defaults, native
   outputs, memory, and timing. Keep the existing pin unless evidence requires
   a change; if upgrading, review DM Studio's patches and rerun existing-model
   parity and regression tests. Investigate the later upstream Krea LoRA fix.
2. Extend the trusted family/recipe and resolver contracts for the distinct
   architectures and variants. Add curated, pinned setups and generation
   defaults; detect compatible imported and catalog files by validated
   identity/metadata, not filenames alone. Match installed companions, request
   a choice for ambiguous matches, and present missing compatible downloads
   for approval. Persist exact associations, reuse verified local bytes, and
   report unsupported, incompatible, or unavailable components explicitly.
   Handle the MOSS tokenizer as a validated, checksummed non-weight asset without
   opening arbitrary paths or weakening recipe trust.
3. Carry the required text-encoder, VAE, tokenizer, and, where needed, vision
   components through model readiness, worker protocol, native bridge, and
   model-residency identity. Negotiate capabilities and fail explicitly with
   older workers rather than silently ignoring required fields. Preserve the
   active-generation/idle distinction and sampling-only progress bridge check
   from DMS-081 and DMS-082. Propagate variant-specific sampler, scheduler,
   flow shift, dimensions, and steps; Qwen-Image 2.1 needs the `flux` scheduler,
   and its Turbo variant needs the fixed eight-step sigma schedule rather than
   ordinary `normal` scheduling.
4. Integrate discovery, model details/setup, Create, queue, Gallery and
   reproducible re-runs, fit estimates, offline Help, and MCP using the same
   product paths as existing models. Retain the native test coverage and early
   Create selection fixes from DMS-083 and DMS-084. Preserve Qwen-Image 2.1
   RGBA transparency from the native output through previews and stored PNGs;
   if that cannot be supported, block the affected output explicitly instead of
   dropping alpha.
5. Investigate and verify existing LoRA, image-to-image, and inpainting
   workflows per family/variant. Enable each only where the runtime and a
   complete native app path work; otherwise explain and gate it, and obtain an
   owner decision before accepting any reduced first-class scope. Do not infer
   support from another family or from the runtime's text-to-image support.
6. Add focused automated coverage, native app-path tests, measured fit guidance,
   and an owner walkthrough. Document actual supported models and limitations;
   apply the existing stable-recipe parity gate rather than treating integration
   alone as proof of stable support.

**Planned files**:

- Add `recipes/families/{moss-image,krea-2,qwen-image,qwen-image-2-1}.yaml`
  and curated variant recipes
  `recipes/{moss-image-base,moss-image-sft,krea-2-raw,krea-2-turbo,qwen-image,qwen-image-2-1,qwen-image-2-1-turbo}.yaml`;
  update `recipes/index.lock.json` for trusted, pinned setups and defaults.
- Update `crates/dmstudio-resolver/src/{lib,family,header,recipe,dependency,generation,estimate,fit,lora,recipe_lock}.rs`
  and the corresponding existing resolver tests in
  `crates/dmstudio-resolver/tests/{detection,family,recipe,dependencies,generation,estimate,fit,lora,recipe_lock,parser_hardening,parity}.rs`
  for classification, validated component matching, scheduling, trust,
  compatibility, estimates, and regressions.
- Update `crates/dmstudio-data/src/{lib,download,gallery,gallery_index}.rs` for
  asset identity and reproducibility; update
  `crates/dmstudio-worker/src/{protocol,backend,supervisor,queue}.rs`,
  `apps/inference-worker/src/main.rs`, and
  `apps/inference-worker/native/src/sd_cpp_bridge.{h,cpp}` for the negotiated
  runtime inputs, sampling, output channels, and residency. Extend
  `apps/inference-worker/tests/{native_smoke,parity}.rs`.
- Update `apps/desktop/src-tauri/src/{lib,generation,gallery,mcp,loaded_models}.rs`
  and add `apps/desktop/src-tauri/src/model_families_app_path.rs` for app-path
  coverage. Update
  `apps/desktop/src/{App,ModelSetup,ModelDetails,Create,Gallery,ImageDetailDialog,Help}.tsx`,
  `apps/desktop/src/{core,modelLabels}.ts`,
  `apps/desktop/src/{App,Create,Gallery,ImageDetailDialog,Help,modelLabels}.test.tsx`,
  and `apps/desktop/src/core.test.ts` for normal UI, IPC, and re-run behavior.
- Add `docs/decisions/0042-next-generation-image-families.md` and update
  `docs/{recipe-format,resolver-contract,manual-testing,requirements,issues,CHANGELOG}.md`,
  `docs/architecture/dms-024-worker-protocol.md`,
  `docs/agents/STATUS.md`, and `README.md` for the decision, interfaces,
  actual support boundary, and verification. If a runtime upgrade is justified,
  also update the `third_party/stable-diffusion.cpp` submodule pin and any
  affected local patches; seek approval for material changes to this plan.

**Acceptance criteria**:

- [ ] Each proposed variant is recognized correctly in representative local
      and catalog imports, has a pinned usable setup, and has variant-specific
      native text-to-image output on the release-blocking macOS M3 Max/48 GB
      baseline. Record the exact tested artifacts and settings; do not imply
      blanket support for every derivative or quantization.
- [ ] Compatible installed components are reused by verified identity; missing
      components are offered for confirmed download. Ambiguous choices,
      incompatible files, missing tokenizer/vision assets, gated access, and
      checksum failures are actionable and never silently substituted.
- [ ] New protocol fields, required component roles, dimensions, scheduling,
      flow shift, Turbo sigmas, and model-residency keys survive the complete
      request path; old workers fail closed when they cannot honor them.
- [ ] Preserve the DMS-081–084 regression fixes for resident controls,
      sampling-only progress, native coverage, and early Create selection.
- [ ] Create, queue, Gallery, and MCP use the resolved setup; saved PNGs retain
      alpha, model/component identities, and generation settings. Re-runs
      reproduce those settings and handle changed or unavailable assets
      explicitly.
- [ ] Existing LoRA, image-to-image, and inpainting capability is tested and
      presented accurately for each supported family/variant, including
      representative native LoRA, source-image, and mask paths. Unsupported
      combinations are blocked with an explanation, not silently degraded.
- [ ] Advisory fit estimates and guidance reflect measured configurations and
      do not promise unmeasured hardware fit. Offline Help, license/access
      information, setup instructions, and manual tests describe actual results.
- [ ] Before offering downloads, show each selected model's relevant license
      and access restrictions, including Qwen-Image 2.1's research-only terms
      and Krea's applicable terms; honor authenticated source access.
- [ ] Focused resolver, protocol, bridge, UI, Gallery/re-run, security, and
      existing SD 1.5/SDXL/FLUX.1 regression coverage passes. Complete the owner
      native macOS walkthrough and applicable output-parity gate before marking
      support stable; `make check` must pass before any commit. Windows RTX
      A1000/4 GB remains non-blocking and pending until tested natively.

**Licensing and access**: MOSS-Image Base/SFT and original Qwen-Image model
cards declare Apache 2.0. Qwen-Image 2.1 and Turbo use the
[Qwen Research License](https://huggingface.co/Qwen/Qwen-Image-2.1/blob/main/LICENSE),
restricted to non-commercial research/evaluation. Official Krea 2 Raw/Turbo
repositories are gated and use the Krea 2 Community License; ungated
conversions do not remove inherited obligations. Review the license and access
requirements of every selected component and source, including applicable
Krea deployment requirements, before offering it. Do not bypass gating or
represent DM Studio's MIT license as covering model weights.

**Out of scope**: Prompt enhancement, separate specialized edit/layered models,
multi-reference editing, video, training, and bundled chat. These exclusions do
not waive investigation of the existing single-source editing and inpainting
workflows above. No containers, VMs, emulators, or remote testing.

**References**: Pinned runtime guides
[MOSS-Image](../third_party/stable-diffusion.cpp/docs/moss_image.md),
[Krea 2](../third_party/stable-diffusion.cpp/docs/krea2.md),
[Qwen-Image](../third_party/stable-diffusion.cpp/docs/qwen_image.md), and
[Qwen-Image 2.1](../third_party/stable-diffusion.cpp/docs/qwen_image_2.1.md);
model cards for [MOSS](https://huggingface.co/OpenMOSS-Team/MOSS-Image-Base),
[Krea](https://huggingface.co/krea/Krea-2-Raw),
[Qwen-Image](https://huggingface.co/Qwen/Qwen-Image), and
[Qwen-Image 2.1](https://huggingface.co/Qwen/Qwen-Image-2.1).

**Related**: DMS-040, DMS-049, DMS-050, DMS-080, DMS-081–084; ADR-020,
ADR-023, ADR-025, ADR-028, ADR-033, ADR-034, and ADR-037.

**Dependencies**: Existing multi-file setup and worker infrastructure
(DMS-040); implementation plan approval (obtained). DMS-049 and DMS-050 are related
follow-ups, not automatically closed by this work.

#### DMS-086 · P2 · DONE (2026-11-29; implementation 4f6adae) · Reusable, customizable generation setups

**Make named setups, not individual model files, the primary generation choice**

**Owner direction (2026-11-16)**: A setup contains a stack of one or more
model files, optional LoRAs, generation defaults, and quick-test prompts.
Users should be able to clone and customize setups, and create new ones,
without learning how to match encoders, VAEs, or other companion files.
Keep the experience simple, elegant, classy, intuitive, and consistent with
the rest of DM Studio. This ticket records product requirements, not approval
of an implementation plan or a claim that the behavior exists.

**Implementation update (2026-11-18)**: The owner approved the file-level plan
and ADR direction in this session. [ADR-040](decisions/0040-reusable-generation-setups.md)
records separate SQLite custom configurations, optimistic revisions, exact-stack
compatibility, explicit saves, shared-file clones and existing immutable
generation snapshots. Create's Manage setups adds file/default/LoRA editing and
named prompt trials. Catalog search now has OR multi-select category filters;
CivitAI cannot supply separate diffusion/text-encoder categories, while Hugging
Face uses bounded metadata/header classification and can omit unknown matches.
No category is compatibility proof. Native walkthrough and per-family curated
quality/performance evidence remain pending; acceptance boxes below are not
blanket completion claims. No new-family implementation or automatic closure
of DMS-044/049/050/066/085 is implied.

**Owner review refinement (2026-11-29)**: Setup management now belongs in
Models' Setups previews, with New setup in the section header and no editor
entry point in Create. Custom subtitles/descriptions persist alongside
defaults and prompts; previews show saved metadata, defaults and positive/
negative prompts without redundant Setup title badges. File types uses a
compact dropdown with Clear and explicit dismiss behavior; provider coverage
is available through a hover/focus/click info icon. The second approved UX
revision aligns tab padding with Create, gives bundled cards individual purpose
summaries and labeled descriptions, puts Manage in the preview header, and moves
clickable prompts/Create before required files with reduced whitespace.
The editor uses one right-side Save CTA; confirmed Clone/Delete actions live on
setup rows, with Delete limited to custom configurations. Bundled copies inherit
editable purpose metadata without changing recipe trust locks or runtime behavior.
Related regressions/docs are updated; no full test/check rerun was performed at
this step, per owner direction. Native review is still pending.

**Further approved review (2026-11-29)**: Preview descriptions now appear directly
without a redundant heading. Removed Use saved defaults from Create, keeping
restoration of custom saved generation settings and LoRA weights in the
existing Advanced reset. [ADR-041](decisions/0041-app-wide-toasts.md) replaces
transient action-success blocks with app-wide bottom-center toasts: manual
Close, six-second unpaused lifetime, hover/focus pause, three-message bound,
and cross-tab/dialog visibility. Blocking errors, readiness and compatibility
warnings remain inline. Formatting/type consistency passes; regressions/docs
are updated without a full gate/test rerun, per owner direction. Native review
and DMS-086's remaining curation criteria stay pending.

**Pre-commit review (2026-11-29)**: The redundant catalog info dismiss link was
removed; Escape, pointer exit and focus exit still close the overlay. The owner
said "lgtm for now" and requested a commit, without reporting detailed native
walkthrough results. The pre-commit `make check` passed with 513 Rust tests
(49 ignored) and 418 UI tests. Remaining walkthrough and curation acceptance
criteria are not assumed complete.

**Owner closure (2026-11-29)**: After being informed of the existing bundled choices
for SD 1.5, SDXL and FLUX.1 and the outstanding evidence, the owner said
"thats fine for now, then lets close the ticket". Close on the implemented
scope and existing evidence. The complete native walkthrough was not reported,
and broader comparative per-family quality/performance curation was not
completed; neither is claimed as passed. Existing bundled recipes were reused,
not newly curated as part of this ticket. DMS-085 and the remaining related
tickets stay open.

**Original acceptance criteria** (unchecked items are not claimed fully
verified; the owner accepted closure as described above):

- [x] Replace the LoRA-only search filter with an accessible OR multi-select
      for Checkpoint, Diffusion model, Text encoder, VAE, and LoRA. Apply
      provider-supported categories to both Hugging Face and CivitAI; do not
      broaden unsupported-only CivitAI selections. Keep Hugging Face
      classification bounded and discovery separate from compatibility.
      Provider limitations are documented in offline Help and the manual
      runbook, with provider regression tests.
- [ ] Create centers on selecting a named, reusable setup. Remember its
      component choices so users do not reselect individual files for every
      generation. Cover complete single-file checkpoints and multi-file
      families through the same concept; reconcile existing direct-file
      generation without losing access to compatible downloaded models.
- [ ] Users can create, name, rename, clone, edit, and delete custom setups.
      Manage them from Models' Setups previews. Persist their subtitles,
      descriptions, file associations, defaults, and test prompts across app
      restarts. Cloning bundled or custom setups creates an independent
      editable configuration, reusing model bytes rather than copying them.
      Clone/Delete row actions require confirmation; the editor keeps only
      its Save CTA, and previews explain purpose before required files.
      Keep curated bundled definitions intact; deleting a setup does not
      delete shared model files.
- [ ] Provide a compact, role-aware file stack with easy add, replace/swap,
      and remove actions. Represent checkpoint/diffusion weights, encoders,
      VAE, and any family-required tokenizer or vision assets as applicable,
      without requiring redundant external files for bundled checkpoints.
      Required roles cannot be omitted from a runnable setup.
- [ ] File pickers offer only compatible downloaded/imported local files for
      the selected role and the entire current stack. Use verified component
      identity/metadata and family/variant/runtime constraints, not filename
      guesses or family labels alone. Unknown or ambiguous compatibility is
      not selectable as compatible; explain empty choices and unresolved
      requirements in plain language. Revalidate dependent choices after
      every change, especially a base-model swap, and block generation until
      conflicts are resolved. Never silently substitute files.
- [ ] Include zero or more supported LoRAs with add/swap/remove controls and
      editable weights, applying the same compatibility rules to the complete
      combination. Save all supported setup-level generation defaults and
      other model parameters with family-specific bounds and capability
      checks. Per-generation experiments do not silently overwrite saved
      defaults; distinguish saving setup changes from trying overrides.
- [ ] Users can add, edit, remove, and quickly run named setup test prompts.
      Trials use the selected setup and its settings through the normal
      generation/queue path, without repeatedly assembling components.
- [ ] Every supported model family includes one or two curated, bundled
      state-of-the-art setup choices balancing output quality against
      performance, memory, and download size. Record selection rationale,
      exact pinned artifacts, licenses/access requirements, tested defaults,
      and native quality/performance evidence; avoid unmeasured "best" or fit
      claims. Apply this requirement to existing families and future family
      support, including DMS-085.
- [ ] Clearly show Ready, missing-file, and incompatible/unsupported states.
      Reuse verified shared local files, including exact imported matches;
      offer missing downloads with explicit confirmation and relevant size
      and access information. Revalidate removed/changed files before running.
- [ ] Preserve the exact resolved components, LoRA weights, and effective
      settings with each queued job and saved image. Editing a setup must not
      mutate an already queued job or historical re-run; retain existing
      explicit warnings/confirmation for unavailable re-run components.
- [ ] Use existing navigation, visual language, controls, and interaction
      patterns; keep common actions obvious and technical details secondary,
      not a node graph or mandatory technical form. Provide keyboard-accessible
      file actions rather than gesture-only swapping. Review wide/narrow
      layouts and light/dark themes in the owner walkthrough.
- [x] Before implementation, obtain approval for a file-level plan and ADR
      covering setup persistence/identity, bundled-versus-custom provenance,
      compatibility enforcement, existing recipe trust, and migration from
      current Create/file/settings behavior. Reconcile overlapping tickets
      explicitly rather than silently superseding their requirements.
- [ ] Add focused resolver, persistence, UI, and job/re-run regressions plus a
      native owner walkthrough covering cloning, new setups, swaps, invalid
      combinations, LoRA stacks, defaults, test prompts, restart persistence,
      and missing files. Update `apps/desktop/src/Help.tsx`, its tests, the
      manual runbook, and affected setup/recipe documentation with actual
      supported behavior.

**Related**: DMS-036 (UX foundation), DMS-044 (settings visibility),
DMS-049 (imported setup files), DMS-050 (companion selection), DMS-066
(Create parameter preservation), DMS-085 (new families), and DMS-019
(recipe ecosystem/trust); ADR-020, ADR-023, ADR-025, ADR-028, and ADR-033.
This does not authorize arbitrary recipe execution, remote recipe import,
unsupported component combinations, training, or a node-based workflow editor.

**Dependencies**: Existing recipe, multi-file resolver, and LoRA foundations
(DMS-012, DMS-040, DMS-020); approved implementation plan and ADR.
New family support and this UX work must coordinate, not form a circular
dependency.

#### DMS-015 · P1 · DEFERRED · First release readiness

**Harden and document the supported image release**

**Acceptance criteria**:

- [ ] Publish the exact tested OS/GPU/backend/recipe matrix, known limitations, support boundary (per DMS-023), and manual test results.
- [ ] Verify offline generation after models are downloaded and no telemetry is sent by default.
- [ ] Verify worker crash/OOM recovery on the release matrix and that advisory fit estimates are shown, labeled, and never block actions (ADR-018; the measured OOM-rate gate was removed by DMS-042).
- [ ] Demonstrate the target install-to-first-image time (<5 minutes excluding model download) with release installers on disclosed supported hardware.
- [ ] Release only DMS-030 artifacts for platforms actually tested; do not advertise untested combinations.
- [ ] Confirm DMS-029 recipe trust is complete, or that remote recipe updates are gated.
- [ ] Update `STATUS.md`, `CHANGELOG.md`, `requirements.md`, `manual-testing.md`, `README.md`, and `dev-setup.md` as applicable.

**Dependencies**: DMS-014, DMS-023, DMS-029, and DMS-030.

**Deferral (2026-11-06)**: The owner deferred this ticket as non-blocking. It
becomes valuable only when the repository is made public and builds are
published, which also gates the deferred DMS-030 release work. Resume both
together.

#### DMS-066 · P2 · OPEN · Preserve Create parameters

**Keep edited parameters when switching models inside Create**

**Acceptance criteria**:

- [x] Changing the model in Create does not reset the prompt, negative prompt, seed, size, steps, guidance, sampler, or scheduler to defaults.
- [ ] Explicit Models-tab "Create with this..." actions apply the selected model/setup defaults, including repeated actions for the same model. Distinguish an intentional launch action from merely revisiting Create.
- [ ] Initialize an empty Create form with usable settings, but do not reset existing edits on queue updates, model-list refreshes, or tab navigation.
- [x] Preserve edits across families without silently submitting invalid settings when the next model has different ranges, fixed guidance, unsupported samplers, or no negative-prompt support. Explain required corrections rather than silently defaulting unrelated fields.
- [ ] Keep Gallery re-run prefill, seed preservation, warned replacement behavior, and final backend validation intact.
- [ ] Add regression coverage for same-family switches, incompatible-family switches, repeated Models actions, re-runs, and refreshes; update misleading default-settings copy, offline Help, and manual steps.

**Progress (2026-11-05)**: The Create model selector now preserves parameters
and blocks unsupported settings with explicit corrections instead of silently
defaulting. Initialization still uses defaults. `App.tsx` passes only a
preferred model ID, so repeated intentional Models-tab launch actions still
need a distinct action identity rather than relying on an ID change.

**Implementation planning surfaces**: `apps/desktop/src/Create.tsx`,
`Create.test.tsx`, `App.tsx`, `App.test.tsx`, and shared request types if needed.

**Dependencies**: DMS-026, DMS-043, and DMS-061 (complete).

#### DMS-067 · P2 · DONE (2026-11-06; `a141551`) · Gallery filtering, sorting, and SQLite inventory

**2026-11-11 responsiveness correction (focused owner checks passed)**:
Owner reported slow tab switching and approved bounded native thumbnails,
viewport-triggered reads, a three-request queue, independent loading/error
states, and owned/revoked blob URLs instead of full-PNG base64 card reads.
The implementation removes the unbounded cross-view image cache; full
originals remain available for details/View larger. No image bytes enter
SQLite, no disk cache or dependency was added, and filtering/rating/re-run/
Sync folder behavior is retained. Owner confirmed improved native performance
but reported repeated loaders on back-scrolling. Thumbnails now remain within
two viewport heights above and below the visible area, adjusting on resize;
release beyond the buffer and on tab hiding is unchanged. The observer is
rooted in the Gallery scrolling pane to avoid ancestor clipping defeating
the buffer; pane resizing also updates its height.
The owner approved the corrected buffered back-scrolling on native macOS.
The original ticket's acceptance is not retracted; other follow-up runbook
checks and other platforms were not separately confirmed.

**Browse saved outputs with clear filters and sorting without routine folder scans**

The owner-approved revision replaces collapsed NSFW groups with an Include
NSFW checkbox, multi-model selection, explicit sort direction, and a SQLite
filename/metadata inventory. Image pixels stay on disk and PNG metadata stays
embedded. See [ADR-032](decisions/0032-sqlite-gallery-index.md).

**Acceptance criteria**:

- [x] Include NSFW uses existing effective ratings, including explicit overrides and source evidence. Initially follow the inverse of the Gallery blur preference; explicit choices remain independent. Never classify images or label unrated images safe.
- [x] Accessible model dropdown allows multiple selections and Clear all; no selections means all. Include Unknown model for unavailable metadata.
- [x] Sort by creation date, model, or NSFW status with a visible direction button. Apply filtering/sorting before pagination, with matching/total counts and Reset filters.
- [x] Live mark/unmark updates results while preserving selected details, zoom, re-run, deletion, refresh, and empty/all-NSFW states.
- [x] SQLite schema v14 stores filenames and typed metadata only, never image bytes. Keep all PNG metadata intact and continue embedding it in new outputs.
- [x] Import existing outputs once; routine listings and restarts use the index. Journal app-managed saves/deletions and recover only named files. Sync folder explicitly reconciles external changes transactionally.
- [x] Add regression coverage and update offline Help and the manual runbook.
- [x] Owner approved native Gallery behavior and the final toolbar correction on macOS (2026-11-06); detailed step-by-step results were not reported. Windows/Linux verification remains pending.

**Implementation surfaces**: Gallery/core/App/Help frontend code and tests;
Tauri gallery/generation adapters; `crates/dmstudio-data/src/gallery_index.rs`
and schema migration. Reuse `galleryContentRating` in `core.ts`.

**Dependencies**: DMS-027 and DMS-056 (complete). Coordinate with DMS-065's
shared viewer; local filtering does not depend on remote CivitAI preview support.

#### DMS-070 · P2 · OPEN · Persistent generation history

**Keep generation history across app sessions in the local database**

Owner request (2026-11-05): Create history should survive app restarts, not just
navigation or + New Session. DMS-027 already provides a persistent file-backed
Gallery; this ticket adds durable job/session history rather than duplicating it.

**Acceptance criteria**:

- [ ] Persist generation records in the existing local SQLite database, including stable job/session identity, timestamps, requested parameters, model/component and runtime provenance, terminal status, and output references. Keep prompts and private history out of diagnostics and external services.
- [ ] Restore history in Create across app restarts and distinguish completed, failed, cancelled, and interrupted jobs. Never present a previously running job as still active or automatically resume generation after restart; define queued-job recovery in the approved plan.
- [ ] Selecting a historical item restores its preview and compatible parameters through the existing re-run/preparation checks, with explicit missing-model, changed-setting, or unavailable-output notices. Generation remains an explicit user action.
- [ ] Reconcile database records with existing PNG metadata and Gallery deletion without rewriting image bytes or inventing unavailable past job/session information. Define legacy-output import, session grouping, retention, and history-only versus output deletion in the approved plan.
- [ ] Use transactional migrations and preserve queue event ordering; handle interrupted writes and database errors explicitly. + New Session must not erase prior history or cancel active jobs.
- [ ] Add persistence/reopen, migration, interrupted-job, deletion, missing-output, and stale-event regression tests plus a native restart walkthrough. Update offline Help, the manual runbook, and the persistence ADR as needed.

**Dependencies**: DMS-025, DMS-026, DMS-027, and DMS-061.
**Related**: DMS-053 (generation timing metadata), DMS-065 (Create history UX),
DMS-066 (parameter preservation), and DMS-071 (storage relocation).

#### DMS-071 · P2 · OPEN · Configurable local storage

**Change the local storage location safely from Settings**

Owner request (2026-11-05): allow changing where local data is stored. DMS-045
covers displaying storage usage/free space, not relocation.

**Acceptance criteria**:

- [ ] Provide a native folder picker in Settings, show the current and proposed locations, and persist the selected location across launches. Before implementation, approve which data moves: managed models, partial downloads, outputs, SQLite/preferences/history, caches, logs, and any DMS-068 disk-backed credentials.
- [ ] Validate destination access, available space, existing contents, and unsafe overlapping paths before changes. Preview the relocation scope and required space and require explicit confirmation.
- [ ] Migrate existing in-scope data with integrity checks and consistent registry/output references. Keep imported original files outside managed storage untouched; do not redownload existing verified model bytes.
- [ ] Coordinate active downloads, generation, and database access before switching roots. Define pause/restart requirements and use a recoverable migration journal or equivalent so cancellation, insufficient space, failed writes, or app interruption do not lose data or leave a half-switched root.
- [ ] Retain recoverable source data until the move is verified; make cleanup explicit. An unavailable external drive or inaccessible selected root must produce actionable recovery guidance, never silently initialize a different empty library.
- [ ] Add tests for persisted-root discovery, successful relocation, cross-volume moves, partial failure/recovery, imported files, and reference integrity. Update offline Help, the manual runbook, and the storage ADR; verify natively on the current device and leave other OS checks pending until supplied.

**Dependencies**: DMS-025, DMS-011, DMS-027, and DMS-038.
**Related**: DMS-045 (space visibility), DMS-068 (credential storage), and
DMS-069/DMS-070 (new local database records). Relocation must support the schema
available when implemented; these new features are not prerequisites.

### Phase 4 — Catalog expansion

#### DMS-089 · P2 · OPEN · Find a model family filtering and search quality

**Let people find models by family and improve discovery search**

The owner asked how to search Find a model for a specific family, such as
MOSS-Image, Krea 2 or Qwen-Image. The only filter today is File types
(model/component role). Typing a family name matches names only: results can
include other families and miss correctly built models. The owner wants this
tracked separately and expects broader search improvements. No design is
approved yet.

**Acceptance criteria**:

- [ ] Survey current discovery limits: query handling, ranking, filters and provider metadata (CivitAI base model, Hugging Face tags/configuration evidence).
- [ ] Propose a family filter tied to the bundled family cards, including how unknown or unrecognized families are shown, and other agreed search improvements; obtain owner approval of a file-level plan.
- [ ] Family filtering uses provider metadata or bounded inspection as evidence; names alone never prove family or compatibility, and unsupported provider filtering is explained rather than silently ignored.
- [ ] Update offline Help, requirements and the manual runbook; pass `make check` and an owner native walkthrough.

**Related**: DMS-016 (catalog discovery), DMS-085 (new families).

#### DMS-016 · P2 · DONE (2026-11-02; ab1f612) · Catalog expansion

**Add CivitAI with safe content and access handling**

Owner-approved plan (2026-11-01;
[ADR-026](decisions/0026-civitai-catalog-integration.md)): one search box
queries Hugging Face and CivitAI, with results interleaved in one list with
source badges. CivitAI is limited to checkpoints. Models CivitAI flags
`nsfw` are hidden by default (Settings toggle), and no preview images are
shown. Downloads are pinned by version, file ID, and SHA-256, and are
re-verified when they run. The API key is sent only to `civitai.com` over
HTTPS. Registry schema v7. The owner chose to proceed before DMS-015 because
STATUS recommended DMS-016 next. Implementation and `make check` pass. Owner
native verification on 2026-11-02: "mostly seems fine". The owner reported slow SD 1.5
generation (about 75 s vs about 15 s in StabilityMatrix) for a CivitAI checkpoint. The
investigation traced it to the runtime's flash-attention probe, not to CivitAI; it is
filed as DMS-052. The requested generation-time metadata is DMS-053.

**Acceptance criteria**:

- [x] Integrate the public API with source-specific errors and explicit handling for gated/authenticated content; keys originally used DMS-025's OS store and now use local SQLite per DMS-068/ADR-030.
- [x] Enable the NSFW filter by default and provide clear user-visible controls consistent with the vision.
- [x] Measure detection and coverage separately for CivitAI results and supported file types (unauthenticated corpus in the [DMS-016 manual test](manual-testing.md#dms-016-civitai-search-and-downloads); signed-in coverage pending a key).
- [x] Document API terms, credentials handling, limitations, and supported content behavior (ADR-026).
- [x] Owner native verification of the [DMS-016 manual test](manual-testing.md#dms-016-civitai-search-and-downloads) (2026-11-02, "mostly seems fine"). Windows pending.

**Out of scope at DMS-016 closure**: LoRA, VAE, and other CivitAI resource
types (LoRA was added by DMS-020); preview images; OAuth; pickle and `.sft`
files; CivitAI sources in recipes or dependency plans. DMS-086/ADR-040 later
adds VAE catalog discovery without changing the no-standalone-generation or
explicit download-safety requirements.

**Dependencies**: DMS-015 (owner waived for this implementation, 2026-11-01).

#### DMS-065 · P2 · DONE · Model showcases and shared image viewer

**Show CivitAI example images and use one elegant image-detail dialog**

**Owner request (2026-11-04)**: Add a model-image gallery/carousel above Files
in the model description page. Clicking a showcase image opens an overlay with
the image on the left, an information pane on the right, and a re-run CTA.
Add a top-left zoom action to Create and Gallery image previews using the same
dialog design.

**Approved implementation policy (2026-11-04)**: Fetch examples lazily from
the selected CivitAI model-version endpoint after verifying model/version
ownership. Limit the response to 24 images, validate the HTTPS
`image.civitai.com` host, and never send a referrer to image requests. A
positive per-image `nsfwLevel` uses the existing thumbnail-blur setting;
missing ratings remain Unknown, and intentionally opening an image reveals it
with its rating. The owner-approved follow-up supersedes strict remote re-run
blocking: prefer an exact AutoV2-to-local-SHA ready model, otherwise the first
ready local model with a substitution warning. Map compatible parameters
individually; leave missing text blank and default missing/unsupported controls
with explicit notices. Missing/unsupported seeds use random; original source
metadata remains unchanged. Unsupported resources including LoRAs are not
applied. Retain source parameters and editable text when no model is ready,
with Generate disabled; remap when one becomes ready. An explicit model switch
preserves current parameters and requires unsupported values to be corrected. The
handoff never downloads or starts generation. The shared viewer also locks
background scrolling while preserving independent metadata scrolling.

**Acceptance criteria**:

- [x] Confirm CivitAI's selected-version example endpoint and representative metadata. Expose bounded, validated image entries through the Rust-to-TypeScript contract; do not scrape Stability Matrix or infer examples from description HTML.
- [x] Display the selected version's examples directly above Files in a continuous horizontally scrollable strip without previous/next buttons, with keyboard navigation, loading/error/empty states, failed-image handling, and stale model/version response protection; keep Files usable without examples.
- [x] Open one reusable overlay from a showcase image or top-left zoom actions in Create and Gallery. Contain portrait and landscape images without cropping; use an image-first viewport-bounded layout with a separately scrollable information/action pane, responsive narrow-screen stacking, an accessible X close control, and light/dark theme tokens.
- [x] Provide accessible labeling, focus containment/restoration, Escape/close behavior, keyboard navigation, and restored background scroll locking while keeping inline previews and Gallery actions usable.
- [x] Show only supplied prompt, negative prompt, seed, model/version, sampling, dimensions, resources, rating, and provenance. Distinguish remote metadata from DM Studio generation records and do not promise pixel-identical reproduction.
- [x] Keep images viewable when optional metadata is unusable, with explicit warnings. Normalize valid numeric strings and preserve out-of-range source seeds losslessly; explain any random seed used for local preparation.
- [x] Prefill Create for review with exact-model-first/first-ready fallback, independent parameter mapping/defaults, no-ready retention, and preservation on explicit model selection. Explain missing metadata/models, substitutions, ignored resources (including LoRAs), and incompatible settings. Do not generate or download automatically.
- [x] Keep Create within the window with independent left session history, central bounded preview, and right controls scrolling; pin Generate to the controls footer. Contain tall previews and preserve View larger.
- [x] Keep only Square/Portrait/Landscape presets with synchronized custom Width/Height fields honoring model bounds/multiples. Collapse preparation notes/warnings with a count while keeping blocking errors visible.
- [x] Respect model-level discovery and image-level thumbnail protections independently. Validate remote image URLs and preserve no-referrer/no-catalog-token behavior.
- [x] Add Rust fixture/contract coverage and UI regressions for showcase, Create, Gallery, metadata, eligibility, image ratings, and dialog accessibility. Update Help and this manual runbook.
- [x] Owner confirmed the [native DMS-065 manual walkthrough](manual-testing.md#dms-065-civitai-examples-and-shared-image-viewer) and model-switch follow-up passed on 2026-11-05.

**Investigation (2026-11-04)**: Public model responses did not consistently
include version images, while the selected-version endpoint returned examples
and their metadata. Examples therefore load on demand for the chosen version.
An image rating is source evidence, not a safety assessment.
The owner's follow-up example, OmnigenXL version 228559, returns ten images
whose seeds exceed the local u32 range (including 369558361399480); these
must remain viewable without enabling an unsupported local seed. Its valid
rating 16 exposed an incorrect initial rating bound: the Rust/TypeScript
contract now accepts public rating bits through 31 and still rejects the
Blocked bit 32.

**Implementation planning surfaces**: `crates/dmstudio-data/src/civitai.rs`,
`apps/desktop/src-tauri/src/lib.rs`, `apps/desktop/src/core.ts`,
`ModelDetails.tsx`, `ModelSetup.tsx` and catalog tests where fixtures change,
`Create.tsx`, `Create.test.tsx`, `Gallery.tsx`, `Gallery.test.tsx`,
`App.tsx`, `App.test.tsx`, `styles.css`, and shared viewer/metadata components
with colocated tests under `apps/desktop/src/`. ADR-026 now records the
showcase and remote re-run policies.

**Dependencies**: DMS-016, DMS-027, DMS-056, and DMS-058 (complete).
Coordinate Create handoff semantics with DMS-066.

**Latest UI revision validation**: Owner requested focused testing rather than
unrelated full-suite runs. Create/Help: 56 tests passed; TypeScript and
changed-frontend lint/format passed. Real-component Chromium checks at
1600×1000 and 960×640 verified no whole-page overflow, independent pane
scrolling, pinned Generate, contained tall previews, and View larger.
The follow-up restricts View larger to completed outputs and pins

- New Session above history to reset the form without losing prior jobs.
  History selection also restores parameters with re-run availability checks
  and explicit fallbacks; Gallery/CivitAI handoffs show their source image
  as a visual reference rather than leaving an unrelated output visible.
  The owner confirmed the native DMS-065 walkthrough and the final model-switch
  correction on 2026-11-05; Windows/Linux verification remains pending.

#### DMS-069 · P2 · DONE (2026-11-05) · Model bookmarks

**Bookmark models with a persistent local star control**

Owner request (2026-11-05): save model bookmarks in the local database. The
owner approved a star instead of a heart and the existing app-data SQLite
registry. The approved identity, matching, and maturity policy is recorded in
[ADR-031](decisions/0031-local-model-bookmarks.md).

**Acceptance criteria**:

- [x] Add an accessible star toggle to model list/detail surfaces and a Bookmarks view, with consistent state in catalog discovery and My models.
- [x] Persist model-page and setup bookmarks in the existing local SQLite registry, not browser-only storage or a provider account. Hugging Face repositories and CivitAI models encompass all revisions/versions; recipe IDs identify setups. Individual files have no star.
- [x] Automatically bookmark pages after successful downloads and backfill verified existing downloads. Show Downloaded while known files remain available; allow unstar without deleting files and preserve that choice until another download completes.
- [x] Bookmark without downloading or signing in; retain last-saved metadata for offline browsing without asserting current availability.
- [x] Unbookmark without deleting files. Hide mature CivitAI bookmarks and details when the setting is off; do not imply compatibility.
- [x] Surface save/load and catalog-evidence refresh failures explicitly and keep list/detail state synchronized without duplicate bookmark rows.
- [x] Add migration, reopen/offline, identity, toggle, stale-observation, and content-visibility regression tests. Update offline Help and the manual runbook.
- [x] Complete the applicable [native macOS owner walkthrough](manual-testing.md#dms-069-local-model-bookmarks) steps; Windows/Linux verification remains pending.

**Implementation**: Schema v11 adds local bookmark records and relevant
catalog/checksum evidence; v12 orders observations before remote requests.
Schema v13 converts legacy file bookmarks to unambiguous source pages and
tracks processed download events. Header star/close controls share explicit
icon dimensions; repeated Last saved row labels were removed. Bookmarks are
ordered newest first by their bookmark time.
Observation-write failures leave otherwise usable catalog results available
with a warning. A newly mature model is hidden immediately for the current
session even if its updated rating could not be persisted; visibility-read
failures also hide affected cached details and report the error. The native
macOS `make check` passed; the applicable owner native walkthrough steps
passed. Windows/Linux verification remains pending.

**Dependencies**: DMS-025, DMS-038, and DMS-016.
**Related**: DMS-072 (bookmark filtering) and DMS-073 (discovery sub-tabs).

#### DMS-072 · P2 · OPEN · Model search and ranking

**Improve model discovery with filters, sorting, and semantic search**

Owner request (2026-11-05): make model results easier to narrow and more
relevant. Group structured filtering, sorting, and semantic relevance under one
search contract rather than disconnected provider-specific controls.

**Acceptance criteria**:

- [ ] Approve a shared filter/sort contract for Hugging Face, CivitAI, and My models: assess source, family/type, local/downloaded/bookmarked state, usability, size, recency, popularity, and relevance. Expose only supported fields and explain missing/unknown metadata.
- [ ] Combine text queries, filters, and sorting with stable pagination/deduplication. Distinguish provider-side filtering from filtering fetched results; never imply that a limited fetched page represents the entire catalog.
- [ ] Add genuine semantic retrieval/reranking for natural-language model queries, not just a renamed keyword search. Assess provider capabilities versus an on-device index, approve metadata coverage, embedding model/license, distribution, storage, and resource costs before implementation; do not upload private local data or introduce a cloud inference dependency without explicit approval.
- [ ] Define a representative judged query set and measurable relevance, latency, and memory acceptance thresholds in the approved plan. Compare semantic results against the existing lexical baseline and report coverage limits; support index rebuild/versioning if a local index is selected.
- [ ] Preserve mature-content controls and resolver abstention. Rankings and metadata-based usability filters must not claim compatibility without existing detection evidence. Surface provider/index errors and any explicitly labeled lexical fallback; stale requests cannot replace newer results.
- [ ] Add combined-filter, stable-sort/pagination, missing-metadata, stale-response, content-control, and semantic-relevance tests plus a native walkthrough. Update offline Help and the manual runbook.

**Dependencies**: DMS-038 and DMS-016; DMS-069 for bookmark filtering only.
**Related**: DMS-073 consumes the shared query/ranking contract.

#### DMS-073 · P2 · OPEN · Model discovery sub-tabs

**Add Featured, Recents, and Recommended model sub-tabs**

Owner request (2026-11-05): provide focused model discovery views.

**Acceptance criteria**:

- [ ] Add accessible Featured, Recents, and Recommended sub-tabs within Models while preserving existing search, My models, detail selection, and download/import flows.
- [ ] Before implementation, approve each tab's meaning and data source: curated versus provider-featured entries, recently viewed/used models versus recently published models, and hardware/family/preference-based recommendation signals. Label these distinctions clearly.
- [ ] Persist personal recent-model activity locally when that definition is selected, with stable model identity and approved retention/clear controls. Do not send private generation history, prompts, bookmarks, or usage to catalog providers.
- [ ] Explain why an entry is recommended and distinguish advisory hardware fit from verified compatibility. Do not auto-download or auto-select a model; preserve mature-content controls across all tabs.
- [ ] Define ordering, deduplication, refresh, loading, empty/error, and offline states. Show cached/curated provenance and freshness rather than fabricating featured or recommended results when a provider is unavailable.
- [ ] Add ordering, persisted-recents, recommendation-reason, content-control, offline/error, and tab-navigation tests plus a native walkthrough. Update offline Help and the manual runbook.

**Dependencies**: DMS-038, DMS-016, and the DMS-072 shared search/ranking contract.
**Related**: DMS-069 for bookmark-based signals and DMS-070 for usage-history
signals if selected; neither is required for non-personalized recommendations.

#### DMS-075 · P2 · OPEN · Hugging Face LoRA discovery

**Discover and download SafeTensors LoRAs from Hugging Face alongside CivitAI**

Owner request (2026-11-06): extend LoRA discovery to Hugging Face and make
the "Search for" choices vendor-neutral. Result source tags already identify
Hugging Face or CivitAI.

**Acceptance criteria**:

- [x] Use "Models" and "LoRAs" as the "Search for" choices; retain source tags on results and details rather than putting vendor names in the type filter (DMS-020 UX follow-up).
- [ ] Search Hugging Face and CivitAI for LoRAs through the shared discovery UI. Distinguish catalog tags from verified file detection, handle mixed-content repositories, and report provider errors and coverage limits without implying unsupported files are usable.
- [ ] Inspect and download SafeTensors adapters through the existing bounded header-validation, pinned-revision, checksum, credential, license, and mature-content flows. Do not deserialize pickle files or add GGUF adapter support.
- [ ] Register downloaded adapters in My models and make them available to the DMS-020 Create selector without duplicate registrations. Preserve source provenance, family mismatch blocking, unknown-compatibility confirmation, and Gallery re-run checks.
- [ ] Add provider, mixed-repository/file-detection, invalid-file, download/registration, stale-response, and content-control coverage plus a native walkthrough. Update offline Help and the manual runbook.

**Dependencies**: DMS-016 and DMS-020. DMS-072 is related, not a prerequisite
for basic LoRA discovery; semantic search remains outside this ticket.

#### DMS-078 · P2 · DONE (2026-11-11) · Model-page library and inline file details

**Group downloaded files by their source model page**

Owner request (2026-11-11): replace the crowded individual-file listing with
source model pages, similar to Bookmarks. Put files first in shared model
details, embed individual-file details there, show download progress in place,
and replace the body-level provider link with a header link-out icon.

**Acceptance criteria**:

- [x] My models lists one entry per known source model page instead of one
      entry per downloaded file. Keep imported files and downloads without verified
      source provenance accessible; never infer identity from filenames or require
      a model to remain bookmarked.
- [x] Shared model/setup details show their files before descriptions and other
      model information, separated visually. Catalog lists include downloaded and
      not-yet-downloaded files; preserve CivitAI version selection.
- [x] Expand downloaded-file rows in place to inspect local status, location,
      compatibility, setup usage, and existing Create/reveal/removal actions without
      leaving the model page. Preserve confirmed deletion and active-transfer guards.
- [x] Show queued, transferring, verifying, saving, failed, and interrupted
      download states beside the exact file, with progress and existing retry/cancel
      behavior. Use stable source/file identities, not display-name matching.
- [x] Move the provider link to an accessible, titled link-out icon immediately
      before Close in the detail header; preserve native external-link handling and
      explicit errors.
- [x] Preserve bookmark independence, mature-content controls, offline/error
      states, stable download ordering, and existing compatibility/license checks.
- [x] Add focused Rust/IPC and UI regressions, update offline Help and the
      manual runbook.
- [x] Obtain owner approval for the changes and commit.
- [x] Complete the full native walkthrough.

**Implementation/verification state (2026-11-11)**: `make check` passed with
471 Rust and 389 UI tests (45 Rust tests ignored). Regressions include duplicate
local copies of the same checksum, exact-file transfer events/actions, and
unstarred offline Hugging Face/CivitAI local actions and confirmed removal.
A local Chromium fixture verified source grouping, expanded controls, files-first
DOM order, header links, progress-to-verification updates, and offline local
access at wide and narrow sizes in light/dark themes. This is mocked-IPC browser
evidence, not a native Tauri walkthrough. Screenshots, fixture, and gate logs
are retained under ignored `tmp/dms078-*`. The owner approved the changes and
confirmed the native macOS manual walkthrough was completed. Windows/Linux
verification remains pending.

**Owner visual revision (2026-11-11)**: Merge each
filename/checkbox header, downloaded/progress status, and expandable Local file
details into a single bordered card with internal dividers. Applied to both
catalogs and local-only fallback rows without changing download/removal behavior.
No tests were run for this revision, as explicitly requested; the results above
precede it. Existing Help remains accurate because the workflow is unchanged.

**Owner follow-up fixes (2026-11-11)**:
The owner directed implementation of the three reported fixes without unrelated
test runs. Downloaded-page snapshots now include every verified associated local
checksum, including shared encoders, instead of relying on the exclusive links
used for bookmark disambiguation. Library counts and offline fallback rows reuse
that membership. Available local cards use green borders and readable filenames.
Setup file links prefer the dependency's explicit source page and expand/focus
the requested local file; an exclusive verified link is the secondary route,
and standalone details remain only when a source cannot be determined safely.
Changes are in `bookmarks.rs`, `ModelSetup.tsx`, `ModelDetails.tsx`, and
`styles.css`, with focused regressions and Help/decision/runbook updates.
Verification at this stage: 1 focused Rust and 6 focused UI regressions passed,
as did TypeScript and changed-file lint/format checks. The full gate and unrelated
tests had not yet been rerun. The owner subsequently approved the changes;
the pre-commit `make check` passed with 472 Rust and 390 UI tests
(45 Rust tests ignored).

**Implementation plan (owner-approved 2026-11-11)**:

- `crates/dmstudio-data/src/bookmarks.rs`: expose downloaded source-page
  identities/metadata independently of whether a page is starred, using existing
  verified provenance and visibility rules; colocate regression tests.
- `apps/desktop/src-tauri/src/lib.rs`: expose safe typed source/file identity
  for download listings, responses, and progress events using existing persisted
  job payloads; keep raw payloads and credentials private; colocate contract tests.
- `apps/desktop/src/core.ts` and `core.test.ts`: align IPC types, response
  validation, and fixtures with the additive provenance/identity fields.
- `apps/desktop/src/ModelSetup.tsx`: group library entries by source page,
  retain unassociated local files, and pass current jobs and existing actions to
  the shared details surfaces without changing queue reconciliation.
- `apps/desktop/src/ModelDetails.tsx`: put files first for catalog pages and
  setups, extract reusable local-file content for expandable inline details,
  render exact-file download status/actions, and move provider links to headers.
- `apps/desktop/src/styles.css`: style grouped rows, compact expandable file
  details, progress, separators, and accessible header icons responsively.
- `apps/desktop/src/App.test.tsx` and `ModelBookmarks.test.tsx`: cover grouping,
  unstarred downloads, local fallback, files-first ordering, inline actions,
  download event updates, provider links, and visibility/error regressions.
- `apps/desktop/src/Help.tsx` and `Help.test.tsx`: describe the model-page
  library, expandable file controls, and inline transfer states.
- `docs/manual-testing.md`, `docs/requirements.md`, `docs/CHANGELOG.md`,
  `docs/agents/STATUS.md`, and this tracker: record the behavior, manual
  walkthrough, and accurate implementation/verification state.
- `docs/decisions/0031-local-model-bookmarks.md` and
  `docs/decisions/0016-download-queue-and-header-checks.md`: document the
  independent library grouping and safe file/job identity contract amendments.

**Out of scope**: changing transfer scheduling or speed, storage layout,
automatic downloads, new providers, discovery ranking, or generation behavior.
No new dependency or push is planned.

**Dependencies**: DMS-038, DMS-016, DMS-069, and DMS-077 (complete).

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

#### DMS-018 · P2 · OPEN · Local MCP transport

**Provide an opt-in, authenticated local MCP endpoint owned by the desktop app**

**Acceptance criteria**:

- [ ] Serve the standard MCP Streamable HTTP transport only while DM Studio is running; keep it disabled by default and controllable from Settings.
- [ ] Bind only to `127.0.0.1` on a stable documented port; validate Host and Origin, require a generated bearer token, enforce request-size limits, and send no permissive CORS headers.
- [ ] Use the desktop app's existing registry, resolver, credentials, download and generation queues, and Gallery; do not start a second worker or access database files independently.
- [ ] Report server state, connection details, and actionable startup/authentication errors without exposing catalog credentials or local diagnostics.
- [ ] Keep native Tauri IPC unchanged and document the local threat model and token lifecycle.
- [ ] Verify protocol and local-security behavior with automated tests and at least one independent MCP client.

**Dependencies**: DMS-008 (complete). DMS-015 is deferred and is not a prerequisite for local agent interoperability.

**Scope revision (2026-11-12)**: The initial proposal coupled MCP to an OpenAI-compatible REST API and headless hosting. Neither is required when the desktop app owns the MCP endpoint and remains running. Those capabilities are tracked separately in DMS-079.

#### DMS-031 · P2 · OPEN · MCP

**Expose DM Studio workflows to chat and coding agents over MCP**

**Acceptance criteria**:

- [ ] Expose runtime/hardware and usable-model discovery; catalog search/details; explicit model import and dependency/download planning and job control.
- [ ] Expose text-to-image with LoRA selection, supported image-to-image, and gated inpainting using bounded inputs and the same app validation/readiness rules.
- [ ] Expose asynchronous generation job status/progress/cancel/retry and return usable image content, metadata, and local paths.
- [ ] Expose Gallery listing/inspection, re-run compatibility checks, explicit re-runs, bookmarks, and ratings without exposing arbitrary filesystem access or file deletion.
- [ ] Return structured, actionable errors; preserve explicit user intent for downloads and re-runs; do not return credential values.
- [ ] Document client configuration and verify representative end-to-end workflows in Claude Code, GitHub Copilot, OpenCode, Antigravity, LM Studio, and Unsloth.

**Dependencies**: DMS-018.

#### DMS-079 · P2 · DEFERRED · OpenAI API and headless hosting

**Add an OpenAI-compatible image API and headless service mode**

**Acceptance criteria**:

- [ ] Specify and test `POST /v1/images/generations` and native model, job, and download endpoints (FR-23, FR-24).
- [ ] Support service-only startup without the desktop UI (FR-26), reusing the same application services rather than creating duplicate state or workers.
- [ ] Use secure loopback defaults, Host validation, and authentication for any non-loopback binding; document the threat model.
- [ ] Document and test integration with an independent API client.

**Dependencies**: DMS-018. This work is not required for local MCP clients and remains outside the current implementation.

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
- [ ] Establish signed-index release, verification, pinning, rollback, review, deprecation, and vulnerability-reporting processes. Include the DMS-029 deferrals: index signature and hash verification, last-verified local snapshots, rejection with an explanation, rollback, and local recipe import with an untrusted-content warning. Build on the recipe lock history ([ADR-023](decisions/0023-bundled-recipes-and-recipe-lock.md)).
- [ ] Before accepting any remote or imported recipe, reject recipes whose `resolver_compatibility` range excludes the running app, with an explanation. Compare against a recipe-contract version that changes only when recipe meaning changes, not the app release version. DMS-030 removed this check because it rejected every bundled recipe on each app-version bump.
- [ ] Provide contribution guidance and CI for schema, fixture, dependency, runtime-compatibility, and reference-generation validation.
- [ ] Demonstrate one independent integration or external recipe contribution without requiring a desktop-app release.
- [ ] Track adoption, recipe review latency, and stale/deprecated recipe rate.

**Dependencies**: DMS-006, DMS-007, DMS-029, and DMS-015. The contract and resolver implementation are Phase 1/2 work; this ticket covers public release and ecosystem governance. **Epic**: split before starting.

#### DMS-020 · P3 · DONE (2026-11-06) · SafeTensors LoRA integration

**Apply optional, individually weighted LoRA adapters to image generation**

**Acceptance criteria**:

- [x] Support local and CivitAI SafeTensors LoRAs with up to eight distinct, individually weighted selections. Preserve format validation, known-mismatch blocking, explicit unknown-compatibility confirmation, queue snapshots, and safe Gallery re-runs.
- [x] Record bounded native runtime and app-path evidence for the exact SD 1.5, SDXL, and FLUX.1 Schnell pairs on macOS M3 Max/Metal, including adapter effects, eight distinct adapters, and failure recovery. Do not extrapolate to untested adapters, devices, or platforms.
- [x] Investigate the reported style differences and record the evidence and limits. The owner accepted the observed line-art and pixel-art comparisons without an exact Anything V4.5 plus OrangeMix VAE reproduction; that combination remains unverified.
- [x] Identify a test owner for the tested macOS M3 Max/Metal LoRA scope. Shivam confirmed capacity for the remaining manual verification on 2026-11-06.
- [x] Move LoRA controls into Create's Advanced section and automatically open it for preselected adapters. The owner approved the layout fixes on 2026-11-06; the full preselection and re-run walkthrough was not separately reported.
- [ ] **Not reported; not a closure blocker at the owner's direction**: Record a complete native desktop walkthrough covering import/discovery, compatibility, weights, Advanced preselection, and Gallery re-runs. Do not treat these individual checks as passed.
- [x] Update the first-release boundary to include the implemented LoRA scope while retaining the limits of the recorded evidence.

**Dependencies**: DMS-016 and DMS-024. The owner approved this work ahead of
the deferred DMS-015 release-readiness ticket.

**Scope adjustment (2026-11-06)**: The owner removed prioritization of future
editing modalities and platform expansion from DMS-020. Image-to-image and
inpainting remain independently tracked by DMS-063 and DMS-064, with their
own feasibility and validation requirements. No additional platform support
is implied.

**DMS-001 scope decision (2026-10-25)**: LoRA application was originally
deferred. The owner's DMS-020 closeout amends that first-release boundary.

**Owner-selected LoRA integration (2026-11-06)**: Implement local and
CivitAI SafeTensors LoRAs, up to eight per image with individual weights from
`-2.0` to `2.0`, default `1.0`. GGUF adapters are deferred; GGUF base models
are unaffected. Block known family mismatches and require an explicit warning
and confirmation for unknown compatibility. Allow a missing or changed LoRA
to be replaced or removed on Gallery re-run by editing the selection; the
owner removed the separate change-confirmation checkbox in the UX follow-up.
The owner approved the implementation plan ahead of deferred DMS-015 and
selected LoRA functionality and a first-release boundary update. On
2026-11-06 the owner closed the ticket on the existing evidence without a
separately reported complete desktop walkthrough. The boundary now includes
the feature, but that decision does not establish that the unreported
walkthrough steps passed.

The [native feasibility report](research/dms-020-lora-feasibility.md) records
one exact SD 1.5, SDXL, and FLUX.1 Schnell pair on macOS M3 Max/Metal, numeric
effect gates, and product exit criteria. All three pairs passed the CLI gates
at weight `1.0` and both selected endpoints, as well as native app-path
weight-`1.0` effect checks. Default automatic application aborted for the
tested SD 1.5 and SDXL pairs, so the implementation forces runtime application.
The product integration adds a separate CivitAI LoRA path without
replacing DMS-016 checkpoint discovery. Live CivitAI downloads and an
eight-distinct-adapter stack passed the native app-path checks on that device;
these bypass Tauri IPC and React. See
[ADR-033](decisions/0033-lora-integration.md). Shivam confirmed ownership of
the tested macOS M3 Max/Metal scope; no expanded matrix is approved here.

**Related**: DMS-074 is the dedicated Windows Vulkan feasibility investigation;
it does not itself approve additional platform support.

**Owner feedback (2026-11-06; implemented and UX approved)**:

- Limit newest-added-first sorting to **My models**; leave other lists unchanged. Use registration time rather than detection-refresh time, with deterministic ordering for ties.
- Replace the Create inventory checkboxes with a LoRA dropdown and selected rows with weight input (default `1.0`, range `-2.0` to `2.0`) and removal control. Exclude already-selected adapters from the dropdown; disable the dropdown at eight selections.
- Known unsupported/unavailable choices are disabled without reason suffixes; the info overlay and Help explain compatibility. Unknown compatibility stays selectable with explicit confirmation. Selected missing, changed, or mismatched adapters stay visible and removable, with disabled weights and full-row warnings; generation stays blocked until resolved.
- No adapter-reordering controls are needed. The compact picker uses immediate selection and X removal, truncated names, accessible weight inputs, and an info overlay linked to Help. Re-run edits no longer require a separate confirmation checkbox.
- Hugging Face LoRA discovery remains DMS-075; vendor-neutral search labels are implemented.

**Selection-only follow-up (2026-11-06; owner verified)**:
The owner requested removing + because choosing an adapter looked like it had
already been added. Selection now adds the adapter immediately at weight `1`
and resets the dropdown. Already-added entries remain excluded; the picker
disables at eight selections and re-enables after removal. Compatibility
checks and X removal are unchanged. The owner confirmed immediate selection,
the eight-adapter limit, and re-enabling after removal.

The owner approved committing the UX and integration on 2026-11-06. Numeric
image differences alone do not prove an advertised style. The owner requested two
reproducible LoRA example setups.
The integration is committed in `39761e9`, the example setups in `c2d917a`,
and the Advanced follow-up in `a99b716`. Subsequent native-worker
comparisons show visible line-art and pixel-art effects with the exact
downloaded adapters; see the research report. The owner selected extending
setup recipes to include LoRA dependencies/default weights and optional sample
prompts clickable from setup cards into Create. The approved plan is
implemented with two experimental setups, SD 1.5 Stickers and SDXL Pixel Art.
The owner confirmed both setups passed manual testing; individual steps were
not reported. The owner accepted the bounded style comparisons and the
unverified creator-recommended VAE limitation for this ticket.

#### DMS-063 · P3 · DONE (2026-11-08; fd7ae05, 9322f40, 22cbb7b) · Image-to-image generation

**Generate an image using a user-selected source image**

**Acceptance criteria**:

- [x] Before implementation, record feasibility evidence for at least one model, pinned runtime/backend, and hardware combination; identify a test owner and define measurable exit criteria for this ticket. Do not claim support for unverified combinations.
- [x] Let the user select, preview, replace, and remove a local source image and adjust a validated denoising strength. Explain supported formats and size handling, and surface missing, corrupt, unsupported, or oversized inputs.
- [x] Carry the bounded, validated source image and strength through Create, the versioned worker protocol, and the native bridge to the runtime. Ensure queued jobs use the selected input and settings or fail explicitly if the input changed. Preserve existing text-to-image behavior and queue progress, cancellation, retry, and error reporting.
- [x] Report model and setup compatibility for image-to-image separately from text-to-image; explain unsupported or uncertain combinations instead of treating all recognized models as compatible.
- [x] Record privacy-conscious source-image identity and generation settings for Gallery re-runs without logging raw image data. Re-run the same workflow when its input is available, and explicitly handle missing or changed inputs instead of silently falling back to text-to-image.
- [x] Show in the right-side Gallery details whether a reference image was used and its strength; show a compact preview of the retained source only in the View larger dialog's info area, preserving the use indicator if the preview cannot be loaded.
- [x] Let Gallery facts flow across available row space, keeping Prompt full-width. Prefill Create while saved settings are rechecked inline; load and validate the image-to-image source separately with local loading/errors, preserve edits, and block Generate until required checks pass or the source is explicitly replaced/removed.
- [x] Add automated coverage and a native end-to-end test for the selected matrix, including checks that the output responds to the source image and strength, invalid inputs, re-runs, and text-to-image regressions. Update offline Help and the manual runbook.
- [x] Support selected and setup-default LoRAs with image-to-image on the existing macOS/Metal families, preserving both inputs across queued jobs and Gallery/history re-runs. Negotiate the combined worker/bridge capability and prevent older Gallery readers from silently dropping either input.
- [x] Accept opaque JPEG/JPG and BMP references as well as PNG, preserving existing PNG identity and normalizing the other formats to retained RGB PNGs. Enforce the approved 64 MiB file limits and unchanged 16 Mi pixel bound, and fail clearly when an older worker cannot accept a larger retained source.
- [x] Owner accepted the JPEG/BMP follow-up for now; individual manual checks were not separately reported.
- [x] Owner tried SD 1.5 and SDXL image-to-image natively, with and without LoRA, and reported them fine (2026-11-08); individual walkthrough steps were not reported.
- [ ] **Not reported; not a closure blocker at the owner's direction**: Complete native desktop walkthrough on the M3 Max/macOS. FLUX.1 image-to-image, JPEG/BMP sources, and missing-source re-runs were not owner-checked; they rely on the automated and representative app-path evidence.

**Implementation boundary approved by the owner**: On macOS with Metal,
image-to-image is enabled for standard checkpoints recognized as SD 1.5, SDXL,
or FLUX.1. Compatibility is gated by model family, not an exact weight-file
SHA; only the representative checkpoints listed below have been individually
validated. Input is an opaque PNG, JPEG/JPG, or BMP up to 64 MiB and 16 Mi
pixels; fully opaque alpha and grayscale PNGs are allowed, transparent inputs
are rejected, and the runtime center-crops/resizes to output dimensions. PNG
bytes stay unchanged; JPEG/BMP are converted to retained RGB PNG, applying
JPEG EXIF orientation without color-managing profiles or retaining source
metadata. The retained PNG must also fit within 64 MiB, and older workers
without the large-source capability remain limited to 16 MiB. Strength is
0.05–1.00.
Selected or setup-default SafeTensors LoRAs may be combined with the source
under the existing adapter checks; only the selected native examples below have
been tested. Other model families, non-macOS platforms, and inpainting remain
out of scope. A specialized variant detected as one of the supported family IDs can
pass the gate but is not individually validated. Gallery metadata stores
source checksum and strength, not source path or bytes; a missing or changed
retained source blocks Generate in Create, not navigation to the prefilled form.
The source must be explicitly replaced or removed before generating. See
[ADR-034](decisions/0034-family-gated-image-to-image.md) for the family gate
and [ADR-035](decisions/0035-lora-image-to-image.md) for the LoRA amendment.
The source-format decision is [ADR-036](decisions/0036-reference-image-formats.md).
No technical dependency on DMS-015 remains.

**Source-format native evidence (2026-11-08)**: With the pinned SD 1.5
checkpoint and fixed portrait source on macOS/Metal, JPEG and BMP app-path
outputs differed from the text-only control by 78.570 and 78.857 mean RGB
levels respectively; each Gallery-prepared re-run matched its source output
exactly. The test bypasses React and Tauri IPC and does not establish general
image quality or compatibility. The owner responded "lgtm for now" to the
manual verification plan without reporting individual results.

**Closure (2026-11-08)**: The owner tried several native desktop variations,
including SD 1.5 and SDXL with and without LoRAs, reported them fine, and
closed the ticket. The complete desktop walkthrough was not reported. FLUX.1
image-to-image, JPEG/BMP sources, and missing-source re-runs were not
separately owner-checked; their evidence is limited to the automated suite and
representative app-path tests above.

**Feasibility evidence and approved validation target (2026-11-07)**:

- The pinned stable-diffusion.cpp runtime is commit
  `e41fbcf455e0fbb45e08bd535b00d6cba865e921`. Its image-generation parameters
  expose an initial image and strength, and its image pipeline preprocesses
  and encodes the initial image. This is runtime API/source evidence, not a
  successful DM Studio image-to-image run.
- At feasibility-planning time, DM Studio's worker command, queued generation
  spec, and native bridge carried text and settings only. Source selection,
  compatibility reporting, worker protocol, queue, native bridge, output
  metadata, Gallery re-runs, and automated coverage are now implemented.
- The owner approved an initial validation target of SD 1.5 on macOS 26.6.2,
  Apple M3 Max with 48 GB unified memory, using Metal, then approved expanding
  the target to SD 1.5, SDXL, and FLUX.1 with a representative native test for
  each family rather than a per-checkpoint hash allowlist. Test owner: Shivam
  Mishra.
- Owner-approved native exit check: with the fixed 512×512 `defaults-portrait.png`
  source, prompt, and seed used below, produce valid, nonblank outputs at
  strengths 0.25 and 0.75; the lower-strength output must exceed the
  higher-strength output's source-image luma SSIM by at least 0.05. This
  selected-fixture criterion is not a general guarantee for every input.
- An agent ran a direct runtime feasibility check on the approved device using
  the pinned Metal CLI and the patched ggml copy. The checkpoint was
  `Comfy-Org/stable-diffusion-v1-5-archive` `v1-5-pruned-emaonly.safetensors`
  (SHA-256 `6ce0161689b3853acaa03779ec93eafe75a02f4ced659bee03f50797806fa2fa`).
  Inputs were the committed `defaults-portrait.png` and `defaults-kite.png`
  parity fixtures. All runs used the prompt "A red paper kite flying over
  snowy mountains at sunset", seed 43, 512×512, 20 steps, CFG 7, Euler a,
  discrete schedule, CPU RNG, auto-fit, batched CFG and flash attention.
  At strengths 0.25 and 0.75, all outputs were valid and nonblank (luma mean
  and standard deviation both above 8). Source-image luma SSIM using the
  [ADR-022](decisions/0022-output-parity-validation.md) method was
  0.625875 and 0.381625 for the portrait (gap 0.244250), and 0.953553 and
  0.903074 for the kite (gap 0.050479). The kite result barely clears the
  proposed threshold; it should not be generalized to other images.
  Repeated kite runs produced identical RGB pixels at each strength; changing
  the source at 0.25 changed the output by 74.342 mean absolute RGB levels
  out of 255. Logs, images, and measurements are retained in
  `tmp/dms063-feasibility-20261107/`. This exercises the upstream CLI, not
  DM Studio's worker or bridge, and is not an owner app-path walkthrough or
  a general model/platform support claim.
- Native DM Studio app-path tests passed for all three selected families on
  2026-11-07 using the pinned Metal bridge and committed `defaults-portrait.png`
  fixture. Each test completed image-to-image jobs at strengths 0.25 and 0.75
  plus a text-only baseline, checked output dimensions/nonblank pixels, and
  confirmed source/strength response:
  - SD 1.5 `Comfy-Org/stable-diffusion-v1-5-archive`
    (`6ce0161689b3853acaa03779ec93eafe75a02f4ced659bee03f50797806fa2fa`):
    source luma SSIM 0.625875 at 0.25 and 0.381625 at 0.75.
  - SDXL base 1.0 (`31e35c80fc4829d14f90153f4c74cd59c90b779f6afe05a74cd6120b893f7e5b`):
    0.591733 and 0.216905.
  - FLUX.1 Schnell: 0.551312 and 0.252807, using the multi-file fixture
    recorded under `tmp/dms040`.
    The selected portrait fixture exceeds the 0.05 lower-vs-higher-strength
    threshold for each family; these values are not general quality scores or
    guarantees for other images and checkpoints. Tests also cover metadata,
    invalid inputs, re-run behavior, and the text-only baseline. They bypass
    Tauri IPC and React, so the complete owner desktop walkthrough remains
    pending.
- The owner approved the subsequent LoRA combination. New fixed-seed native
  app-path tests on the same Metal device use the committed portrait source,
  seed 42, one DMS-020 adapter at weight 1.0, and family-default settings
  (512×512 SD 1.5; 768×768 SDXL and FLUX.1). Repeated image-only baselines
  varied by 0.000 mean absolute RGB levels. Adding the adapter at strength
  0.25 changed the result by 13.866 (SD 1.5), 5.331 (SDXL), and 11.951
  (FLUX.1); the 0.25 vs 0.75 strength changes were 64.628, 44.901, and
  97.942 respectively. Each low-strength result also differed from a
  text-plus-LoRA control, and all outputs were nonblank, correct-sized, and
  preserved their metadata through Gallery indexing. The SD 1.5 explicitly
  empty-adapter case reproduced the image-only baseline. Logs and images are
  retained under `tmp/dms063-lora-validation-20261107/`.
  These selected examples do not prove broad checkpoint/adapter compatibility
  and bypass Tauri IPC and React. In both this combined test and the earlier
  image-only FLUX.1 test, strength 0.75 at Schnell's default four steps was
  pixel-identical to text-to-image; this pre-existing low-step behavior can
  remove the source's influence at that setting. The combined owner desktop
  walkthrough remains pending. The follow-up `make check` passed with 405
  Rust and 314 UI tests; 32 native or environment-specific Rust tests were
  ignored.
- The owner subsequently tried the combined workflow and reported it mostly
  fine, but did not report individual checklist steps or all-family coverage.
  Screenshot-led follow-ups widen the shared image dialog to 1360px with a
  capped information column and move size-preset grid layout inside the native
  fieldset to avoid inflated controls on tab reveal. Help adds denoising-strength
  versus LoRA-weight guidance and controlled comparisons. The owner confirmed
  the layout fixes looked good; the full suite was not rerun during that
  follow-up, as requested. The subsequent pre-commit `make check` passed with
  405 Rust and 315 UI tests; 32 Rust tests were ignored.
- The owner reports trying a few image-to-image generations and that they
  appeared to work, though some results looked poor. This is partial manual
  feedback, not confirmation of the complete walkthrough or a quality claim.
- During the next owner walkthrough attempt, Gallery failed to load with an
  adapter-metadata/index mismatch after an image-to-image output was saved. The
  cause was that the index reader treated valid v3 image-to-image metadata as
  invalid adapter metadata. The reader now accepts valid v3 records directly;
  a regression test covers listing and sync without requiring output deletion.
  The owner confirmed Gallery opens after the fix. Gallery details now expose
  reference use/strength and preview the retained source locally when available;
  the owner subsequently confirmed the flowing facts and progressive re-run
  follow-up walkthrough. The complete three-family desktop walkthrough remains
  pending.
- The owner approved progressive Gallery-to-Create preparation and flowing
  Model/Reference facts. The previous global delay preceded preview DOM loading:
  Create awaited another saved-settings check, including source read/hash/decode.
  The relative timing of those operations was not measured. Source validation is
  now deferred to an asynchronous, bounded preview read, with independent
  authoritative validation retained at enqueue. The form keeps local source
  errors and blocks Generate rather than silently dropping the source. Regression
  coverage includes deferred checks, edits, stale responses, missing/broken
  sources, explicit removal, same-source replacement, and retry. The owner
  confirmed this native follow-up walkthrough passed, including flowing facts,
  localized preparation, preserved edits, and explicit missing-source handling.
  The complete three-family walkthrough remains pending.
  That follow-up's `make check` passed with 398 Rust tests and 303 UI tests; 29 native
  or environment-specific Rust tests were ignored, not rerun or newly passed.
- The owner subsequently approved compact Create controls: PNG guidance moves
  to the shared hover/focus/click info overlay, source removal is a top-right
  accessible X (also during loading/errors), and only the right-side source
  rendition is capped at 200px with contained aspect ratio. The model descriptor
  now shows its actual human-readable family rather than a settings-profile
  name/revision. Tests and Help were updated without rerunning suites during
  the follow-up, at the owner's request; formatting and type checks passed.
  Individual compact-control checklist steps were not separately reported.
- The next screenshot-led refinement hides the source X until hover or keyboard
  focus (retaining access on non-hover devices), and anchors PNG guidance to the
  containing panel with a 300px maximum instead of the narrow legend. Coverage
  and Help were updated without running tests during the follow-up, as requested.
  The owner responded "lgtm" to this screenshot-led refinement. At the owner's
  subsequent commit request, `make check` passed with 398 Rust and 307 UI tests;
  29 native or environment-specific Rust tests were ignored.
- On 2026-11-07 the owner removed DMS-015 as a dependency: first-release
  readiness is not a technical prerequisite for image-to-image work. The owner
  approved the family-level expansion and source-input constraints. DMS-063
  remains in progress until the owner desktop walkthrough is complete; family
  recognition does not mean every compatible checkpoint has been validated.

#### DMS-064 · P3 · DONE (2026-11-11; `dbc1af2`) · Inpainting

**Edit a selected region of a source image using a mask**

**Owner closeout (2026-11-11):** The owner tried masked LoRA generation with
NextGen Pony and SDXL Inpainting 0.1, reported that the latter worked better,
and requested closure because the feature mostly seems fine. The around-mask
revision and focused model-switch walkthrough had previously passed owner
testing. The complete desktop walkthrough was not separately confirmed;
the remaining manual checks are not claimed as passed. Windows/Linux
inpainting remains unsupported.

**2026-11-10 revision:** Owner-approved compact source/mask controls and matching
Hugging Face/CivitAI inpainting-only download summaries are implemented. The
clothing-edit comparison led to the owner-approved experimental **SDXL Inpainting
0.1** recipe with pinned conversion identity, license and tested defaults.
Setup readiness now inspects actual headers and enforces the same
inpainting-only source/mask requirement as local files. Unsupported or unreadable
layouts stay unavailable. These additions remain part of DMS-064, not new
tickets. Anatomy quality is not established by download eligibility or creator
examples; the SDXL comparison is one fixed-seed case, not a lightweight or
perfection claim. A reported Width error on the new setup revealed that
Around mask validated hidden retained dimensions after model changes. Create
now uses safe model-default placeholders for Around mask, preserves the
whole-image dimensions, and continues validating all other settings. Its
memory estimate states that actual mask dimensions vary. The owner confirmed
the focused native model-switch, masked-generation and Whole image recovery
walkthrough passed; the broader compact-controls and recipe walkthroughs and
remaining hidden-size checks have not been separately confirmed.

**2026-11-10 LoRA revision:** The owner requested LoRAs with masked inpainting
as part of this ticket. Selected and setup-default adapters, their weights,
source and mask now survive queued jobs and Gallery/session re-runs. An
explicitly removed setup default remains empty; missing, changed or
incompatible inputs and older runtimes fail visibly. Five representative
macOS/Metal desktop-core combinations passed, including dedicated SD 1.5 and
SDXL inpainting checkpoints. These do not exercise React or Tauri IPC or
establish quality for other pairs. The owner tried Pixel Art XL with NextGen
Pony and SDXL Inpainting 0.1 and reported the latter worked better. The
[LoRA owner walkthrough](manual-testing.md#dms-064-mask-based-inpainting-native-macos)
and the broader walkthrough were not separately confirmed before owner-directed
closure.

**Acceptance criteria**:

- [x] Before implementation, record feasibility evidence for at least one inpainting-capable model, pinned runtime/backend, and hardware combination; identify a test owner and define measurable exit criteria for this ticket, including expected behavior inside and outside the mask. Do not claim support for unverified combinations.
- [x] Let the user paint, erase, preview, and clear a mask over the source image, with the area to be edited clearly indicated. Keep the mask aligned with the image and explain how image and mask dimensions are handled.
- [x] Carry the source image and mask through the shared DMS-063 generation path to the native runtime. Validate the inputs, explicitly handle missing, empty, corrupt, or mismatched masks, and ensure queued jobs use the selected mask or fail explicitly if it changed. Do not log raw image or mask data.
- [x] Report compatibility for inpainting separately from other workflows. The owner-approved revision accepts ready standard SD 1.5/SDXL and complete FLUX.1 configurations on Apple silicon macOS/Metal, distinguishing representative validation from eligibility. Ready 9-channel SD 1.5/SDXL checkpoints and the bundled experimental SDXL Inpainting 0.1 setup are inpainting only; preserve exclusions for other specialized variants.
- [x] Record privacy-conscious source and mask identities and generation settings for Gallery re-runs. Re-run the same workflow when its inputs are available, and explicitly handle missing or changed inputs instead of silently dropping the mask.
- [x] Add automated coverage and a native end-to-end test for the selected matrix, including mask alignment and region behavior, invalid inputs, re-runs, and regressions in image-to-image and text-to-image. Update offline Help and the manual runbook.
- [x] Support selected and setup-default LoRAs with inpainting, retaining the source, mask, adapter identities, and weights for queued jobs and Gallery/session re-runs. Fail explicitly for missing, changed, incompatible, or unsupported inputs and runtimes. The owner tried masked LoRA generation; the full desktop walkthrough was not separately confirmed.
- [x] Validate representative LoRA/inpainting combinations on the native macOS/Metal device, including a dedicated inpainting checkpoint; update Help, the runbook, and [compatibility evidence](research/dms-064-inpainting-feasibility.md#loras-with-inpainting-2026-11-10) without implying every model/adapter pair is tested.
- [ ] **Not separately confirmed; not a closure blocker at the owner's direction**: Complete the desktop walkthrough, including masked LoRA re-runs, adapter removal, fill and recovery, and the other remaining [runbook](manual-testing.md#dms-064-mask-based-inpainting-native-macos) checks. Do not treat these individual checks as passed.

On 2026-11-08 the owner approved testing the existing SD 1.5, SDXL, and
FLUX.1 models and a dedicated inpainting checkpoint, with Inside and Across
boundary feather placement. The
[feasibility report](research/dms-064-inpainting-feasibility.md) records
the test owner, exact files, Metal runtime and hardware, numeric region
criteria, results, and visual limitations before product implementation.
All four exact candidates met the bounded mask-response gate; raw runtime
outputs also changed outside the mask, so the approved product approach uses
post-generation compositing. The four native desktop-core/worker cases passed
the region and preservation gates; the SD 1.5 unmasked image-to-image and
text-to-image app-path regression also passed. No untested model variant or
platform is claimed. The owner trial reported an overly narrow editor, missing
step previews, and blocked downloaded checkpoints (AbsoluteRealityV1.6525_pruned).
The approved revision moves draft editing into a dialog, commits only on Save,
previews saved masks on the source thumbnail, resizes projected previews before
compositing, and replaces the standard-model hash allowlist with readiness/family
checks. Disabled Generate reasons remain visible beside the action. The original
trial is not acceptance. The revised native five-model matrix, including the
owner's AbsoluteReality checkpoint, passed with output-size step previews and
exact preservation boundaries. The unmasked SD 1.5 regression also passed.
The full gate passed 435 Rust and 341 UI tests (39 Rust tests ignored).
Browser fixtures verified dialog geometry, Save, opaque binary encoding, and
Escape/focus behavior without exercising Tauri. The owner later used the app;
the complete [DMS-064 runbook](manual-testing.md#dms-064-mask-based-inpainting-native-macos)
was not separately confirmed before closure.

The next owner trial reports improved UX, but nearly reconstructed leaf outputs
and a cropped-away bird-eye mask. Verification of the retained unmasked source
confirms the leaf was green; its apparent brown color came from the red editor
overlay. Direct native replay of the actual AbsoluteReality strength-0.20 run
was pixel-identical. Raising strength to 0.65/0.85 produces new yellow leaves
with the fixed yellow-leaf prompt on AbsoluteReality; SD 1.5 responds less
reliably. The bird's masks lie above row 420, where the square crop begins,
so the exact failure is reproduced without any missing/changed file.
This exposes misleading crop error wording and absent output-crop visibility.
The previous numeric mask-response gate is not evidence of semantic prompt
success. [Verification and artifacts](research/dms-064-inpainting-feasibility.md#owner-result-verification-2026-11-08)
are recorded. The owner approved the follow-up: the dialog now outlines the
output crop and shades excluded areas; Save and saved-mask readiness use exact
crop/nearest-resize preflight and revalidate output changes without losing drafts.
Cropped/resized-away and feather-too-small regions have distinct worker recovery,
not missing/changed-file advice. Low-strength guidance and approximate masked
preview labels clarify the verified limitations without changing settings or
samplers. `make check` passed with 437 Rust and 347 UI tests (39 ignored Rust
tests). The native production crop-geometry replay and unmasked SD 1.5 app-path
regression passed. A minimum-window browser fixture verified crop rejection,
alignment and preserved draft strokes; the full owner Tauri walkthrough was
not separately confirmed before closure.

On 2026-11-09 the owner reported that small edits, such as a crayon parrot eye,
were incoherent with their surroundings on every model. The
[quality spike](research/dms-064-inpainting-feasibility.md#around-mask-quality-spike-2026-11-09)
traced this to the whole-image resize leaving the eye only ~64 × 64 output pixels.
The owner approved a selectable **Around mask** area, now the default for new
masks: a padded context box shaped to the model's native size is generated and
composited into the full-resolution source, with Width/Height hidden and
metadata v6 for re-runs. Whole image keeps the previous behavior. The owner
confirmed "manual test passed" for this revision
([runbook step 9](manual-testing.md#dms-064-mask-based-inpainting-native-macos))
on 2026-11-09 and approved committing it as an in-progress checkpoint. The
owner extended this ticket, rather than opening new ones, to allow other
dedicated inpainting checkpoints, add an object-removal path, and add Gallery
and View larger actions that reuse an image as the image-to-image source.
Further UX feedback is deferred until the quality work is complete.

For those additions, any ready 9-channel
SD 1.5/SDXL checkpoint is now eligible as inpainting only (only Realistic Vision
V5.1 is natively validated). A **Masked content → Fill from surroundings** option
pre-fills the painted area from its edges before generation (metadata v7,
`inpainting_fill_v1`). **Re-run from this image** in Gallery details, Gallery View
larger, and CivitAI example dialogs prefills Create with that image as an
unmasked source. The native SD 1.5, dedicated, and community app-path cases
passed with the new fill case; `make check` passed with 460 Rust and 360 UI tests
(39 ignored). Individual results for runbook steps 10–12 were not separately
confirmed before owner-directed closure.

**Dependencies**: DMS-063 and an inpainting scope and validation decision
recorded in this ticket.

#### DMS-074 · P2 · DONE · Windows Vulkan feasibility

**Explore vendor-neutral Windows GPU inference through Vulkan**

Owner request (2026-11-05): investigate Vulkan GPU shaders to avoid separate
NVIDIA/AMD/Intel inference dependencies. Vulkan appears in the product vision,
DMS-021's original alternatives and DMS-020's former platform-expansion
scope, but has no dedicated implementation ticket. ADR-029 explicitly
excludes Vulkan from the current release; the tested Windows product backend
remains CUDA.

**Acceptance criteria**:

- [x] Inspected the pinned stable-diffusion.cpp/ggml Vulkan backend and existing worker/build abstractions. The report records upstream operators/shaders, tested SD 1.5 coverage, attention/precision and device-selection limitations, and Windows build/runtime requirements; no custom shaders were added.
- [x] Assessed upstream Vulkan support, SDK/compiler dependencies, loader/ICD and driver requirements, artifact sizes, licensing implications, and relevant device extensions. Vendor-neutral API support is not presented as driver-free or universally compatible.
- [x] Ran a bounded native Windows SD 1.5 spike on the NVIDIA baseline with matched Vulkan/CUDA CLI and FFI runs. Output quality, available context-load/warm-generation timings, sampled memory, progress, cancellation, crash recovery, and backend reporting are documented. Disk-cold model loading was not measured, and per-operator CPU fallback was not conclusively traced; neither is claimed absent.
- [x] Recorded NVIDIA and Intel evidence separately. AMD was unavailable and remains untested. All validation used native devices; no container, VM, emulator, or remote environment was used.
- [x] Published a go recommendation for a separate, owner-approval-gated integration and packaging evaluation, with measurable proposed exit criteria and remaining gaps. No DMS-075 ticket is created or approved by this research; CUDA measurements are not presented as Vulkan guarantees.
- [x] Kept macOS Metal and the current Windows CUDA release unchanged. Findings are in the [research report](research/dms-074-windows-vulkan.md) and [manual runbook](manual-testing.md#dms-074-windows-vulkan-feasibility-spike); ADR-029 and offline Help remain unchanged pending product-support approval.

**Dependencies**: DMS-005 and DMS-024.
**Related**: DMS-020 (separate macOS LoRA validation), DMS-030/ADR-029 (distribution),
DMS-035 (CUDA-only measured fit), and DMS-052 (attention policy).
Exploration is not a first-release blocker and does not require completion of
the unrelated DMS-020 LoRA work.

---

#### DMS-076 · P3 · OPEN · Custom VAE overrides

**Allow a separate VAE with SD 1.5 and SDXL checkpoints**

Owner request (2026-11-06): low-priority backlog work, to be picked up later
if needed. Let users replace a checkpoint's bundled VAE with a compatible
standalone file, similar to the explicit VAE dependency in FLUX setups.
This is not a first-release blocker.

**Acceptance criteria**:

- [ ] Verify checkpoint-plus-VAE support with the pinned native runtime for SD 1.5 and SDXL; document supported file formats and compatibility limits without assuming arbitrary VAEs are interchangeable.
- [ ] Support an optional VAE override alongside a checkpoint through setup resolution, the worker protocol, and native loading. Preserve bundled-VAE defaults and existing FLUX component setups.
- [ ] Let users select and clear a compatible local VAE in Create, and allow setups to declare a VAE dependency. Validate family compatibility, readiness, and missing or changed files explicitly.
- [ ] Record the selected VAE identity in saved image metadata and restore it for re-runs, explicitly handling unavailable or changed files rather than silently substituting another VAE.
- [ ] Add targeted automated and native-device coverage for both families, defaults, invalid combinations, and re-runs. Update offline Help and the manual runbook, explaining that a VAE affects decoding rather than supplying a LoRA's style.

**Related**: DMS-020 (LoRA/style investigation) and DMS-016 (model discovery).
No VAE implementation or expanded support claim is approved by this ticket.

---

_Add new tickets to their phase section using the next sequential ID (next: DMS-095). Keep tickets ordered by dependencies within each phase; IDs reflect creation order, not sequence._

---

## Recently closed

| Date       | Ticket         | Title                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        | Commit                             |
| ---------- | -------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ---------------------------------- |
| 2026-12-22 | DMS-094 · DONE | Relicensed under PolyForm Strict 1.0.0 (ADR-045), superseding Shield; rewrote unpublished history so no commit carries Shield, with authors, timestamps and messages unchanged. Owner republishes the hosted repository. | a9c11d8 |
| 2026-12-21 | DMS-093 · DONE | Relicensed under PolyForm Shield 1.0.0 (ADR-044); rewrote unpublished history so no commit carries MIT, with authors, timestamps and messages unchanged. Owner republishes the hosted repository. | 843aa16 |
| 2026-11-29 | DMS-086 · DONE | Reusable setups, model type filters and UI refinements; owner accepted existing bundled choices and closed with detailed walkthrough and broader curation evidence unreported.                                                                                                                                                                                                                                                                                                                               | 4f6adae (implementation)           |
| 2026-11-16 | DMS-081 · DONE | Separate active generation from idle housekeeping for resident controls; owner verified on Windows.                                                                                                                                                                                                                                                                                                                                                                                                          | e07e398                            |
| 2026-11-16 | DMS-082 · DONE | Report sampling-only native progress and reject older bridges; owner verified on Windows.                                                                                                                                                                                                                                                                                                                                                                                                                    | e07e398                            |
| 2026-11-16 | DMS-083 · DONE | Restore native test coverage and the optional CUDA tracing proxy; Windows checks passed.                                                                                                                                                                                                                                                                                                                                                                                                                     | e07e398                            |
| 2026-11-16 | DMS-084 · DONE | Preserve immediate Create model selection; owner verified on Windows.                                                                                                                                                                                                                                                                                                                                                                                                                                        | e07e398                            |
| 2026-11-11 | DMS-078 · DONE | Model-page library with inline local-file details and download progress; owner confirmed the native macOS walkthrough. Windows/Linux pending.                                                                                                                                                                                                                                                                                                                                                                | 6011c74                            |
| 2026-11-11 | DMS-064 · DONE | Masked inpainting with Around mask, dedicated checkpoints, fill and LoRAs; owner accepted after native use. The full desktop walkthrough was not separately confirmed; Windows/Linux unsupported.                                                                                                                                                                                                                                                                                                            | 3d81f60, 57f14d1, bd83f83, dbc1af2 |
| 2026-11-08 | DMS-063 · DONE | Image-to-image for SD 1.5, SDXL, and FLUX.1 on macOS/Metal with optional LoRAs, PNG/JPEG/BMP references, and Gallery re-runs. Owner checked SD 1.5 and SDXL with/without LoRA; FLUX.1, JPEG/BMP, and missing-source re-runs rely on automated/app-path evidence. Windows/Linux unsupported.                                                                                                                                                                                                                  | fd7ae05, 9322f40, 22cbb7b          |
| 2026-11-06 | DMS-077 · DONE | Stable download rows and cancelled-job removal; owner verified the UI and declined further throughput investigation. The cause of slow downloads remains unknown.                                                                                                                                                                                                                                                                                                                                            | 2296b75 (implementation)           |
| 2026-11-06 | DMS-020 · DONE | Weighted SafeTensors LoRAs, Advanced controls, and example setups; bounded macOS evidence accepted. A complete desktop walkthrough was not separately reported.                                                                                                                                                                                                                                                                                                                                              | 39761e9, a99b716 (implementation)  |
| 2026-11-06 | DMS-067 · DONE | Gallery NSFW/model filters, sorting, and SQLite filename/metadata index with portable PNG metadata and explicit folder sync; owner approved native macOS behavior and final toolbar correction. Windows/Linux pending.                                                                                                                                                                                                                                                                                       | a141551                            |
| 2026-11-05 | DMS-074 · DONE | Native Windows Vulkan feasibility: NVIDIA RTX A1000 and Intel Iris Xe SD 1.5 runs, matched CUDA comparison, progress/cancellation/crash evidence, and packaging/licensing review. AMD unavailable; disk-cold load and per-operator CPU fallback remain unverified. Product support unchanged; any integration evaluation requires owner approval.                                                                                                                                                            | 73d0d68                            |
| 2026-11-05 | DMS-069 · DONE | Persistent model-page and setup bookmarks, automatic download bookmarks, Downloaded badges, and offline browsing; applicable native macOS walkthrough steps passed, Windows/Linux pending.                                                                                                                                                                                                                                                                                                                   | d1bb75f                            |
| 2026-11-05 | DMS-068 · DONE | Local SQLite credentials for Hugging Face and CivitAI in the existing app-data registry; per-user directory permissions, explicit disk-storage disclosure, and owner-approved key re-entry after upgrade. `make check` and native macOS walkthrough passed; Windows/Linux pending.                                                                                                                                                                                                                           | 7c32b8c                            |
| 2026-11-05 | DMS-065 · DONE | CivitAI model examples, shared image viewer, best-effort re-run preparation, and the Create workspace follow-ups; owner native walkthrough passed.                                                                                                                                                                                                                                                                                                                                                           | This commit                        |
| 2026-11-04 | DMS-023 · DONE | Retained DM Studio and MIT; recorded preliminary name checks, best-effort support with no backups or SLA, current test boundary, private GitHub vulnerability reporting when enabled, issue triage, and the pinned-runtime support boundary.                                                                                                                                                                                                                                                                 | 32165e7                            |
| 2026-11-04 | DMS-062 · DONE | Recorded the SD 1.5 speed comparison and Metal profiling; implemented and owner-verified the Metal batched-CFG fix. The remaining cross-engine gap is documented but not attributed to an individual kernel; further profiling is paused.                                                                                                                                                                                                                                                                    | pending                            |
| 2026-11-02 | DMS-061 · DONE | Ordered generation queue notifications and sequence-aware UI reconciliation; clickable setup Required files; warned Gallery re-run fallback with compatible-settings preservation and explicit defaults. `make check` passed (313 Rust / 143 UI); owner native macOS walkthrough passed; Windows/Linux pending.                                                                                                                                                                                              | 44d4615                            |
| 2026-11-02 | DMS-052 · DONE | Deterministic flash attention `on` with no load-time probe; developer-only `DMS_FLASH_ATTN=off`; execution policy names the mode. Metal parity/app-path checks passed; owner macOS re-run faster (about 22 s, remaining gap DMS-062). Windows CUDA pending.                                                                                                                                                                                                                                                  | 43920a1                            |
| 2026-11-02 | DMS-054 · DONE | Offline searchable Help with six grouped chapters and a plain-language reading pane. Owner manual verification passed on native macOS; Windows/Linux pending.                                                                                                                                                                                                                                                                                                                                                | c6ec9c5                            |
| 2026-11-02 | DMS-055 · DONE | Saved/missing catalog-key state with explicit Replace/Cancel/Remove controls and no secret readback. Owner manual verification passed on native macOS; Windows/Linux pending.                                                                                                                                                                                                                                                                                                                                | c6ec9c5                            |
| 2026-11-02 | DMS-056 · DONE | Source-based potential-NSFW metadata, default thumbnail blur, persistent image-level marks/unmarks, and clear selected previews. Owner manual verification passed on native macOS; Windows/Linux pending.                                                                                                                                                                                                                                                                                                    | c6ec9c5                            |
| 2026-11-02 | DMS-057 · DONE | Square gallery cards fit portrait and landscape images without cropping or distortion. Owner manual verification passed on native macOS; Windows/Linux pending.                                                                                                                                                                                                                                                                                                                                              | c6ec9c5                            |
| 2026-11-02 | DMS-058 · DONE | Compact catalog results and sanitized rich model descriptions with unified detail/file loading. Owner manual verification passed on native macOS; Windows/Linux pending.                                                                                                                                                                                                                                                                                                                                     | c6ec9c5                            |
| 2026-11-02 | DMS-059 · DONE | Selected-file-only compatibility checks with incremental progress and stale-result protection. Owner manual verification passed on native macOS; Windows/Linux pending.                                                                                                                                                                                                                                                                                                                                      | c6ec9c5                            |
| 2026-11-02 | DMS-060 · DONE | Bounded local application diagnostics with visible log location and privacy-filtered events. Owner manual verification passed on native macOS; Windows/Linux pending.                                                                                                                                                                                                                                                                                                                                        | c6ec9c5                            |
| 2026-11-02 | DMS-016 · DONE | CivitAI catalog (ADR-026): checkpoint search merged with Hugging Face, mature models hidden by default, CivitAI API key in the OS credential store, version/file/SHA-256-pinned downloads re-verified at run time, catalog-bound credentials, registry schema v7, and measured unauthenticated coverage. Owner native check "mostly seems fine". Windows pending.                                                                                                                                            | ab1f612                            |
| 2026-11-01 | DMS-040 · DONE | Multi-file setups (ADR-025): additive worker-protocol `components`, `dms_sd_create_ex`, `text_encoder` recipe field, per-component readiness, metadata, and exact-set re-run. Experimental FLUX.1 schnell setup (Q8_0 GGUF + CLIP-L + T5-XXL fp16 + VAE, Apache-2.0, ungated) with fixed guidance 1 and FLUX.1 family card revision 2 presets. Native Metal app-path test passed at all four presets. Windows pending.                                                                                       | 3f04dec                            |
| 2026-11-01 | DMS-039 · DONE | Experimental SDXL base 1.0 setup (pinned, `openrail++`) and SDXL family card revision 2 with verified 1024×1024 defaults, SDXL presets (plus a 768×768 draft), and an inpainting-excluding UNet requirement; recognized SDXL checkpoints now generate. Native Metal app-path test passed at all four presets with previews and cancellation. Windows pending.                                                                                                                                                | 7f83fc6                            |
| 2026-11-01 | DMS-046 · DONE | UI polish (ADR-024): no repeated page headers; centered, draggable macOS title over an overlay title bar; tilted "D" app icon; maximized start with a 960×640 minimum; persisted System/Light/Dark theme; reorganized Settings; full-height Models/Gallery panel. Owner approved on macOS; Windows/Linux pending.                                                                                                                                                                                            | 1947d77                            |
| 2026-11-01 | DMS-029 · DONE | Bundled-recipe trust (ADR-023): `recipes/index.lock.json` pins every released recipe and family-card revision by SHA-256; `make check` rejects tampered, stale, rolled-back, incompatible, and unbundled data. Remote updates and recipe import gated until DMS-019.                                                                                                                                                                                                                                         | 49a5a40                            |
| 2026-11-01 | DMS-014 · DONE | First image workflow validated: fixed-seed parity through the full app path (`app_path_parity`; six SD 1.5 cases 0.958–0.999, same as worker-only) and a new-user end-to-end runbook. Owner closed on the automated result; app walkthrough not run.                                                                                                                                                                                                                                                         | 6c50a4d                            |
| 2026-11-01 | DMS-048 · DONE | Refresh selected-image re-run eligibility after model removal/re-import; add async regression coverage; owner native Windows verification passed.                                                                                                                                                                                                                                                                                                                                                            | e97884d                            |
| 2026-10-31 | DMS-028 · DONE | Fixed-seed SD 1.5 parity against ComfyUI references (SSIM ≥ 0.90; scores 0.958–0.999); torch-CPU-compatible noise; stable gate; SD 1.5 recipe revision 3 stable.                                                                                                                                                                                                                                                                                                                                             | 1d81d41                            |
| 2026-10-31 | DMS-047 · DONE | Preserve bounded worker crash diagnostics before reporting failure; owner native verification and all CI checks passed.                                                                                                                                                                                                                                                                                                                                                                                      | ca03daa                            |
| 2026-10-31 | DMS-027 · DONE | Gallery: versioned `dmstudio` metadata and A1111 `parameters` chunks in every saved PNG; file-backed Gallery with checksum-only re-run checks, Create pre-fill, Show in Finder, and confirmed deletion (ADR-021)                                                                                                                                                                                                                                                                                             | 0f77cde                            |
| 2026-10-31 | DMS-043 · DONE | Model-family settings cards (`recipes/families/`); `checkpoint` role and one `file_usability` rule for My models, pre-download checks, and Create; any confident, complete SD 1.5 checkpoint generates with SD 1.5 family defaults; SDXL/FLUX.1 detection only; inpainting/pix2pix variants excluded; jobs record checksum and settings revision; `model_load_failed` (ADR-020). `make check` passed (191 Rust / 58 UI); native load-failure test passed; owner reviewed natively with Realistic Vision 5.1. | fcd07c3                            |
| 2026-10-31 | DMS-041 · DONE | Pinned stable-diffusion.cpp as a `third_party/` git submodule; `make native` builds the bridge into `target/native/bin/` and the debug worker; debug builds find the bridge without `DMS_SD_BRIDGE` (still an override); CMake verifies the submodule and `ggml` pins (ADR-019); owner native macOS test and agent-driven Windows CUDA checks passed                                                                                                                                                         | 409f493                            |
| 2026-10-31 | DMS-042 · DONE | Advisory size-based fit estimates (Likely fits / Tight / Likely too large / Can't estimate) in setup, local-file, Hub-file details and Create; never block actions; measured profiles optional; §13 OOM-rate gate removed (ADR-018 amends ADR-010). `make check` passed (170 Rust / 52 UI); owner native manual test passed.                                                                                                                                                                                 | 8855fb7                            |
| 2026-10-30 | DMS-026 · DONE | Create workspace with recipe defaults/presets, advanced overrides, single-active queue with progress, latent previews, cancel/retry, and actionable worker errors; SD 1.5 recipe revision 2; `dms_sd_generate_ex` bridge; macOS reference profile re-measured (8 GiB budget, 60/60 rated, ADR-017). `make check` passed (157 Rust / 49 UI); owner generated images natively.                                                                                                                                 | a148c39                            |
| 2026-10-30 | DMS-038 · DONE | Persistent single-active download queue (schema v6) with cancel, retry, and interrupted-job recovery; one list/detail Models page with grouped My models rows and plain-language usability status; native import pickers; on-demand header-only Hub compatibility checks (ADR-016). `make check` passed (37 UI / 131 Rust); owner native manual tests passed.                                                                                                                                                | e6c55bb                            |
| 2026-10-30 | DMS-013 · DONE | Local import, unified Hugging Face search/details, pinned checksum downloads with Settings-managed tokens, visible downloaded/imported/partial files with reveal, cancellation, and reviewed deletion (ADR-015). `make check` passed (34 UI / 124 Rust); owner closed it as acceptable for now—UI follow-up in DMS-038, local import not owner-tested.                                                                                                                                                       | dc843bc                            |
| 2026-10-29 | DMS-012 · DONE | Recipe schema v2 dependencies, deterministic/catalog planning, registry schema v4 provenance, bundled pinned SD 1.5 recipe, and a Models-panel review/confirm/download/verify flow. Full `make check` passed; the full-size checkpoint verified in 9.77 s; owner native download and persistence verification passed.                                                                                                                                                                                        | 8b29776                            |
| 2026-10-29 | DMS-011 · DONE | Added HTTP(S) downloads with progress, validator-bound resumption, SHA-256 verification, atomic content-addressed storage, deduplication, and component source/license/checksum provenance. Full `make check` passed; owner native macOS backend verification passed.                                                                                                                                                                                                                                        | cb09599                            |
| 2026-10-29 | DMS-025 · DONE | Defined the SQLite model/component/provenance/recipe/evidence registry, transactional schema migrations, per-OS data/cache paths, typed user settings, and OS-backed Hugging Face credentials. Automated migration/concurrency/missing/corrupt-database tests and the owner native macOS credential-store, desktop, and SQLite checks passed. CivitAI integration remains later work.                                                                                                                        | ea7dc0c                            |
| 2026-10-29 | DMS-010 · DONE | Hardware snapshots, exact measured-profile fit classification, Models-panel reference check, and profile-gated offload. Scoped macOS baseline passed (7 GiB shared budget, 0/60 observed rated OOMs, owner desktop checks). Windows CUDA fit activation split to DMS-035; Windows stays Unknown.                                                                                                                                                                                                             | 1c86431                            |
| 2026-10-28 | DMS-009 · DONE | Bounded SafeTensors/GGUF detection, recipe matching, stable parser hardening, and bounded artifact-corpus gates; owner Windows verification and native macOS revalidation passed. No catalog-wide accuracy claim.                                                                                                                                                                                                                                                                                            | e929323                            |
| 2026-10-28 | DMS-024 · DONE | Implemented the isolated worker protocol/supervisor and native bridge; macOS Metal and Windows CUDA smoke tests and owner desktop verification passed. Signed artifact distribution remains DMS-030.                                                                                                                                                                                                                                                                                                         | 0918674                            |
| 2026-10-27 | DMS-008 · DONE | Added versioned Tauri health/capability IPC, typed frontend validation, recoverable connection errors, and Models/Generate/Settings navigation. Automated tests, full `make check`, and owner native startup/navigation/disconnect-reconnect smoke test passed; worker supervision remains DMS-024.                                                                                                                                                                                                          | 332f310                            |
| 2026-10-27 | DMS-007 · DONE | Defined strict YAML recipe schema v1 with resolver/runtime compatibility, immutable revisions, data-only allowlists, validation rules, and experimental fixtures for the initial architecture candidates; owner manual verification passed. Unknown support settings remain unspecified.                                                                                                                                                                                                                     | de5b859                            |
| 2026-10-27 | DMS-034 · DONE | Grouped desktop source under `apps/desktop/`, retained prefixed resolver names, isolated `spikes/native-worker/`, and documented future placement rules in ADR-008. Root commands preserved; product gate, 11 spike tests, and owner desktop smoke passed. Native inference runtime was not rebuilt/rerun; other-platform verification is not claimed.                                                                                                                                                       | 6a59f44                            |
| 2026-10-27 | DMS-006 · DONE | Defined the standalone resolver contract and detection baseline; added a conservative SafeTensors prototype, provenance-noted fixtures, and documented source/range probes and limitations.                                                                                                                                                                                                                                                                                                                  | 664eb50                            |
| 2026-10-27 | DMS-021 · DONE | Native worker feasibility and Rust MLX trial; owner-accepted outputs, Linux deferred, unverified performance target carried to DMS-005.                                                                                                                                                                                                                                                                                                                                                                      | c047f71                            |
| 2026-10-26 | DMS-004 · DONE | Reconciled the resolver gate at ≥95% eligible supported-bundle resolution; defined held-out detection metrics and gates, unknown/ambiguous abstention, and hardware-specific OOM limits.                                                                                                                                                                                                                                                                                                                     | 2c99d7c                            |
| 2026-10-26 | DMS-003 · DONE | Confirm initial platform and hardware test matrix: macOS M3 Max/48 GB as the release-blocking baseline; Windows RTX A1000/4 GB as a non-blocking target; Intel Macs and Linux excluded; other Apple Silicon best-effort. [ADR-004](decisions/0004-initial-platform-and-hardware-matrix.md).                                                                                                                                                                                                                  | 77611c8                            |
| 2026-10-27 | DMS-005 · DONE | Selected Rust core, Tauri v2 shell, and isolated stable-diffusion.cpp worker; recorded ADR-005 and architecture diagrams.                                                                                                                                                                                                                                                                                                                                                                                    | 9421877                            |
| 2026-10-27 | DMS-022 · DONE | Pinned Rust, frontend, and native C++ toolchains; scaffolded Tauri/React app; added product checks and macOS/Windows/Linux CI. Owner passed native macOS smoke. ADR-006/007.                                                                                                                                                                                                                                                                                                                                 | 37a2b9f                            |
| 2026-10-26 | DMS-002 · DONE | Evaluated zig-ai; owner chose independent implementation with zig-ai as inspiration/reference. [Research](research/dms-002-zig-ai-evaluation.md); [ADR-003](decisions/0003-independent-implementation-zig-ai-reference.md). DMS-005 later selected the product stack.                                                                                                                                                                                                                                        | a73e25d                            |
| 2026-10-25 | DMS-001 · DONE | Confirm first-release product boundary: SD 1.5, SDXL, FLUX.1 candidates; LoRA application deferred. Approved boundary: vision §5.5.                                                                                                                                                                                                                                                                                                                                                                          | 1cdfb72                            |
| 2026-10-25 | —              | ai-sdlc-bootstrap scaffold                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   | 2b81343                            |

_When a ticket is closed: move it to this table, set the commit hash, and remove it from the Open section. Keep the last ~20 closures here; archive older ones to `docs/CHANGELOG.md`._
