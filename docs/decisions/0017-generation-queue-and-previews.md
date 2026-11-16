# ADR-017: Text-to-Image Job Queue, Previews, and Verified Recipe Defaults

**Date**: 2026-10-30
**Status**: Accepted; extended by ADR-020 (family-card readiness and `model_load_failed`)
**Decider**: Shivam Mishra + Copilot (owner-approved DMS-026 plan and decisions)

**DMS-020 amendment**: [ADR-033](0033-lora-integration.md) adds immutable
LoRA snapshots, adapter-aware failure handling, and conservative fit-profile
behavior without changing the existing no-adapter queue contract.

**DMS-082 amendment (2026-11-15)**: The native runtime's general progress
callback also reports loading and decoding/tiling, so it cannot identify
sampling from numeric totals. A patch to the generated runtime copy adds a
sampling-specific callback while preserving the general callback for other
consumers. The bridge forwards only sampling progress, including the
runtime's effective total for source-image jobs. The current worker requires
the bridge's `dms_sd_sampling_progress_v1` marker and rejects older bridges
with rebuild guidance; protocol v1 and its existing events are unchanged.
Rebuilding can invalidate exact measured-fit profiles, without affecting
advisory estimates.

## Context

DMS-026 adds the first image-creation screen. The worker protocol (DMS-024)
accepted only prompt, size, steps, and seed; the bundled SD 1.5 recipe declared
`generation.status: unknown`, so the recipe contract forbade presenting any
defaults; the runtime could report step progress but not previews; and the
macOS measured fit profile (DMS-010) was bound to the exact native bridge
digest and execution policy.

## Decision

1. **Verified defaults in recipe revision 2.** The bundled SD 1.5 recipe now
   declares parameter ranges (steps 1–100, CFG 1–20, 256–1024 px in multiples
   of 64, four samplers, four schedulers) and `verified` defaults equal to the
   pinned runtime's SD 1.5 defaults: 512×512, 20 steps, CFG 7, `euler_a`,
   normal (`discrete`) schedule. "Verified" means these settings completed on
   the native baselines (DMS-024, DMS-010) with runtime
   `e41fbcf455e0fbb45e08bd535b00d6cba865e921`; it is not reference parity.
   The recipe stays `experimental` until DMS-028.
2. **Additive protocol fields, still v1.0.** `generate` accepts optional
   `negative_prompt`, `cfg_scale`, `sampler`, `scheduler`, and `preview_path`.
   Absent fields mean runtime defaults, so earlier requests are unchanged. A
   `preview` event is sent only when `preview_path` was requested; an
   unrequested preview is a protocol error. Sampler/scheduler values are a
   closed enum mapped to runtime names in Rust.
3. **New bridge entry point.** `dms_sd_generate_ex` takes a parameter struct
   and a preview callback; `dms_sd_generate` remains for existing harnesses.
   Previews use the runtime's latent projection (cheap; 64×64 for SD 1.5),
   written atomically to a worker-owned PPM. The desktop core encodes PNG on
   demand.
4. **Execution policy v2 and refrozen profile.** Rebuilding the bridge changes
   its digest. The policy string becomes
   `sdcpp-worker-v2-batch1-runtime-defaults-no-preview-batched-cfg-off-auto-fit`;
   a measured workload now also requires no sampling overrides and no preview.
   The macOS reference profile was re-measured and re-evaluated with the new
   bridge under the unchanged DMS-010 procedure and budget rule (owner
   decision) before being frozen again.
5. **In-memory queue in `dmstudio-worker`.** One active job, FIFO, cancel
   (queued: immediate; running: worker process terminated, as in DMS-024) and
   retry (new job, identical settings including seed). Worker errors map to
   stable, actionable failure codes (`runtime_unavailable`, `worker_crashed`,
   `out_of_memory`, `generation_failed`, `timed_out`, `runtime_error`) with the
   raw error kept as technical detail. Jobs are not persisted across restarts;
   finished PNGs are saved under the app data `outputs/` directory.
6. **Readiness is recipe + files + runtime.** Only bundled single-checkpoint
   setups with complete dependency plans, present files, and verified defaults
   can generate. Runtime absence blocks the Generate action, not the page.
   The model path is resolved under the shared model-inventory lock but the
   lock is not held while generating, because download cancellation needs it
   exclusively; a loaded model is unaffected if its file is removed later, and
   the next job reports the missing file.

## Rationale

Using the runtime's own defaults as the recipe defaults means no new numbers
are invented; the native smoke test shows explicit defaults reproduce the
implicit-default image byte for byte. Additive optional fields preserve the
protocol and the existing harnesses. Killing the worker on cancel reuses the
proven DMS-024 isolation path, at the cost of reloading the model next time.
An in-memory queue keeps scope small; persistence and browsing belong to the
DMS-027 gallery.

## Alternatives rejected

- **App-level fallback defaults labeled "unverified"**: contradicts the recipe
  contract that unknown defaults are not usable values.
- **Leaving the bridge unchanged** (no CFG/sampler/negative prompt): fails
  FR-13.
- **Accepting a temporary `Unknown` reference fit**: the owner chose to
  re-measure within this ticket.
- **Inline base64 preview frames**: risks the 1 MiB frame limit for larger
  models; files keep frames small.
- **Graceful in-process cancel via `dms_sd_cancel`**: needs a concurrent
  command reader in the worker; deferred.
- **Persisting jobs across restarts**: deferred to the gallery's metadata work.
