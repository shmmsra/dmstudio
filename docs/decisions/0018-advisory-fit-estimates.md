# ADR-018: Advisory Size-Based Fit Estimates; Measured Profiles Optional

**Date**: 2026-10-31
**Status**: Accepted (amends ADR-010)
**Decider**: Shivam Mishra + Copilot (owner direction and approved DMS-042 plan, 2026-10-31)

## Context

ADR-010 deliberately showed fit only for exact measured profiles: one
checkpoint, one native bridge digest, one execution policy, exact settings, and
one hardware identity. That was safe but gave almost no product value. Every
other model, setting, or machine showed `Unknown`, and a rebuilt bridge with a
new digest needed roughly 40 minutes of re-measurement before even the
reference profile returned. The §13 release gate (fewer than 2% OOMs among jobs
rated Fits) only made sense for that measured-only design. LM Studio shows that
users find a rough, clearly labeled size-based estimate for every model more
useful than an exact answer for one.

## Decision

Add an advisory estimate for any model, computed in the platform-agnostic
resolver (`dmstudio_resolver::estimate`):

```
required = Σ weight file bytes
         + activation(architecture) × (width × height / 1,048,576)
         + 0.75 GiB runtime overhead
```

| Architecture | Activation per megapixel | Default size |
| --- | --- | --- |
| stable-diffusion-1.5 | 1.5 GiB | 512 × 512 |
| stable-diffusion-xl | 2.5 GiB | 1024 × 1024 |
| flux.1 | 3.0 GiB | 1024 × 1024 |
| unknown/other | 3.0 GiB (most demanding) | 1024 × 1024 |

Compare it with current capacity:

- **Unified memory (Apple):** the smaller of currently available system memory
  and the Metal recommended working-set limit.
- **Discrete GPU (NVIDIA):** currently free VRAM, with free system RAM as
  slower overflow.

Labels: **Likely fits** when required ≤ 80% of capacity; **Tight** when
required ≤ capacity, or (discrete only) when it fits in VRAM plus free system
memory, noted as slower; **Likely too large** otherwise; **Can't estimate**
when file sizes, image size, or memory readings are missing. Every estimate is
labeled "Estimate" and is guidance only. It never blocks a download or a
generation.

The desktop exposes `estimate_model_fit` (batched, at most 256 queries, one
hardware detection per batch) and shows estimates in setup, local-file, and
Hugging Face file details, in search results when the result lists file sizes,
and in Create at the chosen size.

Measured profiles (ADR-010) stay as **optional evidence**. When an exact
profile matches the verified bridge and settings, model details show it under
"Measured on this device (optional)"; otherwise that section is hidden. A
bridge rebuild that changes the digest no longer requires re-measurement.
Measured-profile matching, budgets, and offload-retry tokens are unchanged.
Automatic offload retry still requires an exact measured offload profile.

## Rationale

- The SD 1.5 reference checkpoint (4,265,146,304 bytes at 512 × 512) estimates
  about 5.1 GiB. The measured worker peak is 4.83 GiB (5,182,771,736 bytes), so
  the formula is slightly conservative where we have evidence.
- An 80% threshold leaves headroom for other apps and allocator overhead
  without needing per-model calibration.
- Unknown architectures use the most demanding activation rate, so the
  formula overestimates rather than underestimates.
- Treating free system RAM as overflow for discrete GPUs matches observed
  stable-diffusion.cpp auto-fit behavior on the 4 GB RTX A1000 (DMS-010), which
  places parameters in CPU RAM.

## Alternatives rejected

- **Keep measured-only fit:** too narrow and too costly to maintain. See Context.
- **Per-model calibration or parameter-count metadata:** more accurate but
  needs extra network requests or measurement. Defer until estimates prove
  insufficient.
- **Blocking generation on "Likely too large":** estimates can be wrong in both
  directions, and NFR-3 already makes OOM recoverable.
- **Fetching file sizes for every search result:** adds a Hub request per
  result. The Hub search API currently returns no sizes, so search results
  usually show no estimate, while details show per-file estimates.

## Consequences

- Every model with known file sizes gets a labeled estimate. Estimates can be
  wrong, especially for quantized GGUF files, VAE/text-encoder offload, or
  unusual pipelines; the copy says so.
- The measured OOM-rate release gate (vision §13, Phase 2 exit criteria) is
  removed. Release readiness instead requires that estimates are shown and
  labeled, never block actions, and that OOMs remain recoverable (NFR-3).
- DMS-035 (Windows CUDA measured activation) becomes optional evidence, not a
  release requirement.
- ADR-010's hardware detection, exact-profile classifier, and gated offload
  retry remain in force; only its "Unknown until measured" product stance and
  the requirement to re-measure after a bridge rebuild are superseded.
