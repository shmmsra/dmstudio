# ADR-039: Resident Context Reuse for LoRAs and Model Switches

**Date**: 2026-11-14
**Status**: Accepted; owner manual verification pending
**Decider**: Shivam Mishra + Copilot (owner-approved DMS-080 Phase B)

## Context

ADR-033 required the worker to rebuild its resident model context whenever
the LoRA selection or a weight changed. The worker also kept only one
context, so switching between two models reloaded each one every time. On the
measured M3 Max, an SD 1.5 load costs a few seconds and an SDXL load more.
Both costs are paid even though no model bytes changed.

The bridge passes LoRAs on each generate call. The pinned runtime applies
them in runtime mode (`LORA_APPLY_AT_RUNTIME`), reconciling the requested
adapter set and caching unchanged adapters. A context created for runtime
LoRAs differs from a plain context only in that mode. With no adapters, it
attaches none and runs the same kernels as a plain context.

Before this decision a job without LoRAs created a plain context, so adding
the first LoRA after such a job still rebuilt the context.

## Decision

**LoRA changes reuse the context.** Every context is created for runtime
LoRAs, including for jobs without adapters, and is identified by its model
files, backend, and CPU-offload setting. One context serves any adapter set
for those, including none, so adding, changing, or removing LoRAs never
reloads the model. Jobs without LoRAs use the plain generate call, because
the bridge rejects an empty LoRA list. This amends the rebuild rule in
ADR-033.

**Up to two contexts stay resident on Metal.** The worker keeps the
contexts in least-recently-used order:

- Metal keeps at most two contexts. CUDA keeps one, because its VRAM budget
  is separate and smaller.
- A job that uses CPU offload keeps nothing else resident. Loading a
  different variant of the same model files first drops the older variant.
- After each load, a second context is kept only if available system memory
  is at least a quarter of total memory and at least 6 GiB. Otherwise only
  the context just used is kept.
- If a load fails with an explicit `out_of_memory` while another context is
  resident, the worker frees the other contexts and retries the load once.
- Any failed generation still tears down the worker. The idle TTL still
  terminates the worker and frees every context.

**Users can see and control residency.** Settings > Loaded models lists the
resident models, most recently used first, and links known ones to My
models. Each can be unloaded, or all at once, while no image is generating.
The user can set the Metal limit to one, two, or three; the default stays
two, and the memory gate still applies above one. The worker reports its
resident set with a `resident` event and accepts `unload_model` and
`set_resident_limit` commands behind the `residency_v1` capability. The
setting is saved and passed to new workers as `--max-resident`.

**DMS-081 amendment (2026-11-15)**: The supervisor tracks active generation
separately from its worker-state mutex. Idle housekeeping can hold that
mutex without making Settings report a generation or reject an unload.
Unload operations still reject active generation; a limit changed during
generation is saved and applied before a subsequent job.

## Rationale

The native test
`adapter_changes_reuse_one_resident_context_with_fresh_context_parity`
starts without LoRAs, then changes adapters, weights, and stacks in one
worker. It creates one context in total, and each output is byte-identical
to a fresh worker. No-LoRA sampling on a runtime-LoRA context (10.4 s) was
within the range of earlier plain-context runs (10.9–14.1 s). The native test
`alternating_models_reuse_two_resident_contexts_with_fresh_context_parity`
alternates SD 1.5 and SDXL. It loads each model once, and the outputs match
earlier jobs and a fresh worker. Returning to an already-resident model took
10.4 s instead of 14.3 s for SD 1.5 and 12.7 s instead of 19.1 s for SDXL
(512 px, 12 steps). See the
[research report](../research/dms-080-inference-performance.md).

The memory gate uses live available memory, not the hardware profile.
Unified memory is shared with the OS and other applications. Fit estimates
in the app still use the hardware profile's total memory, so an extra
resident context does not change which models the app accepts.

## Alternatives rejected

- **Keep rebuilding on LoRA changes**: this repeats a full model load with
  no change in output.
- **Plain contexts for jobs without LoRAs**: the first LoRA added after such
  a job would still rebuild the context, for no output or speed benefit.
- **Unbounded residency**: SDXL and FLUX contexts are large enough to push
  the system into swap.
- **Residency on CUDA**: the second context would compete for limited VRAM.
- **Evicting during sampling**: the runtime cannot recover from an
  allocation failure mid-generation inside the worker.

## Consequences

Worker memory can hold two models (three if the user chooses) while it is
idle, up to the idle TTL. Users can free it sooner from Settings. An
out-of-memory during *generation* caused by the extra context is not retried
inside the worker. It fails the job like any other out-of-memory, the worker
is torn down, and the supervisor's existing offload-retry rules apply. The
memory gate is checked before each generation to make this unlikely. The
worker logs `DMS080_RESIDENCY` lines with the gate inputs and the number of
resident contexts.
