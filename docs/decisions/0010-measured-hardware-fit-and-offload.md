# ADR-010: Exact Measured Hardware-Fit Profiles and Gated Offload Retry

**Date**: 2026-10-28
**Status**: Accepted; amended by [ADR-018](0018-advisory-fit-estimates.md) (2026-10-31)
**Decider**: Shivam Mishra + Copilot (2026-10-28)

## Context

DMS-010 requires conservative fit guidance without conflating Apple Silicon
unified memory with discrete VRAM. The app must disclose uncertain hardware
readings, avoid implying that unmeasured model variants fit, and retry an OOM
only when an offload profile has evidence. DMS-024 already isolates native
inference in a worker process, but its protocol had no offload setting or
profile-gated OOM retry.

## Decision

Represent hardware snapshots and fit estimates as platform-neutral Rust data.
Collect system memory through `sysinfo`, Apple GPU identity and recommended
working-set limit through Metal, and NVIDIA discrete VRAM through the
read-only `nvidia-smi` query interface. Match a measured profile only on exact
hardware identity, recipe, quantization, and resolution. Return `Unknown`
whenever that identity, profile, or required current-memory value is missing.
Allow the worker supervisor to retry once with CPU parameter offload only on
an explicit native out-of-memory result and a typed token produced by an exact
measured offload fit. If the standard profile does not fit the current snapshot
but its exact offload profile does, begin with offload instead of intentionally
trying the known-insufficient standard mode. A `Won't fit` result requires
measured standard and offload modes that both exceed current capacity; without
measured offload data, the result is `Unknown`.

## Rationale

- Exact profile matching avoids making statistical memory predictions from
  model file size or transferring results across unsupported hardware.
- Unified memory is one system pool; fit checks account for current available
  system memory and the Metal working-set limit without reporting it as VRAM.
- A discrete GPU reports VRAM independently from system RAM.
- `sysinfo` provides current system-memory availability; the Metal API reports
  the device's recommended working-set ceiling. Current system availability
  accounts for other processes, but the app cannot attribute that use to
  individual applications.
- An additive optional `offload_to_cpu` field preserves compatibility with
  existing v1 worker requests. Explicit OOM classification and a single retry
  limit prevent arbitrary failures from being hidden by fallback behavior.
- A retry token is available only when the exact measured offload profile fits
  the current snapshot and includes evidence. If standard mode is already known
  not to fit, the worker starts in offload mode rather than spending time on a
  predictably failing attempt.
- The internal token is bound to the hardware identity and exact recipe,
  quantization, and resolution query. The supervisor rejects a token attached
  to a different generation configuration.

## Alternatives rejected

- **Infer memory from checkpoint file size or architecture labels**: rejected
  because it cannot account for runtime buffers, quantization, resolution, or
  current device pressure.
- **Reuse one model's profile for another GPU or resolution**: rejected because
  the ticket requires measured evidence and exposes no safe extrapolation rule.
- **Retry every worker crash or inference failure**: rejected because it can
  hide protocol/runtime failures and repeat non-memory errors.
- **Call unified memory "VRAM"**: rejected because it misrepresents the shared
  Apple Silicon memory pool.

## Consequences

- Fit results remain `Unknown` until a reviewed native measurement profile is
  registered. A passing unit test of the fit classifier is not hardware
  evidence.
- The Windows adapter currently queries NVIDIA devices with `nvidia-smi`;
  missing tools or unsupported GPUs are reported as unavailable rather than
  guessed. Multiple detected NVIDIA devices are treated as ambiguous rather
  than silently selecting one.
- Apple system-memory availability is global; other-app usage is reflected in
  available memory but cannot be attributed per application.
- Native measurements and the §13 OOM target must be recorded separately for
  each claimed hardware configuration before fit classifications or offload
  retry are enabled.

## Initial activation review (2026-10-28)

The cold/resident repeatability study completed 36 jobs on native macOS, but
all remain `Unknown` and do not satisfy the rated-job gate. The current query
cannot bind measurements to a checkpoint digest, runtime/backend revision, or
complete generation settings. Before registering a production profile, refine
that identity and the unified-memory budgeting policy; a process physical
footprint is not independently measured GPU allocation. Do not interpret one
checkpoint's results as evidence for all files matching its recipe. No
production profile or offload advantage is approved by this study.

## Exact-workload activation policy (owner-approved follow-up)

Keep the classifier and hardware discovery generic. Store reviewed measurements
as schema-versioned JSON data, not branches for a particular Mac. Bind
profiles to checkpoint/bridge SHA-256, backend, versioned execution policy,
prompt, steps, resolution, quantization, GPU identity, and system RAM capacity.
An unbound or changed query abstains. The supervisor verifies actual files and
settings before using measured identity and replaces a resident worker when
that identity changes.

Use an explicit shared-pool budget for unified memory rather than inventing
separate GPU/system peaks from physical footprint. The approved initial rule
is calibration maximum times 1.25 plus 1 GiB, rounded up to whole GiB: 7 GiB
for this reference. Compare the entire budget with both current available
system memory and Metal's working-set limit. This deliberately conservative
comparison is not a measurement of GPU allocations.

Freeze the candidate before a separate 60-job standard-mode evaluation.
Retain every attempted rated job and its outcome, including failures; do not
recycle the 36 earlier `Unknown` jobs. Report the observed OOM rate, not a
statistical guarantee or a model-family claim. Keep CPU offload disabled for
this profile because its measured process footprint was higher.

The Models panel requests the backend's exact reference metadata and labels
its budget and limitations. A native bridge mismatch or unavailable memory
returns `Unknown`. It forecasts the named reference only; local import and
generation readiness are not implied. A rebuilt bridge with a different
digest needs new evidence, even on the same hardware. Native Windows
verification remains a separate handoff.

## Amendment (2026-10-31, ADR-018)

The product no longer shows fit only for exact measured profiles. Every model
gets an advisory size-based estimate ([ADR-018](0018-advisory-fit-estimates.md)),
and measured profiles become optional evidence. A rebuilt bridge with a
different digest no longer needs re-measurement; its exact profile simply stops
matching. The §13 measured OOM-rate gate is removed. Hardware detection, the
exact-profile classifier, and profile-gated offload retry described above are
unchanged.
