# ADR-034: Family-Gated Image-to-Image Support

**Date**: 2026-11-07
**Status**: Accepted; amended by ADR-035 for LoRA combinations and ADR-036 for source formats
**Decider**: Shivam Mishra + Copilot (owner approval, 2026-11-07)

## Context

ADR-035 subsequently allows LoRAs on the same supported families, and
ADR-036 adds JPEG/BMP sources and raises the encoded-size limit. The decision
and rationale below record the original no-LoRA boundary; platform and
measured-fit constraints remain.

DMS-063 initially enabled image-to-image only for the exact pinned SD 1.5
checkpoint, because that was the only checkpoint with an end-to-end native
app-path test. The owner asked to use other checkpoints from the same model
families and to enable SDXL and FLUX.1 as well. A checksum-only allowlist would
require an approval entry for every weight file, while an unrestricted model
gate would claim compatibility for architectures and adapters that the runtime
does not support.

The pinned stable-diffusion.cpp runtime accepts an initial image and denoising
strength through its common generation parameters. The worker must also permit
the role-specific components required by multi-file models such as FLUX.1.
At this original decision, LoRAs and measured-fit/offload profiles were not part
of the validated path.

## Decision

The original decision was to enable image-to-image on macOS with Metal for
models recognized as the standard `stable-diffusion-1.5`,
`stable-diffusion-xl`, or `flux.1` architectures when their setup has no default
LoRAs; reject explicit LoRAs and retain the worker's measured-fit/offload-profile
restriction. ADR-035 amends the LoRA exclusion. Use family identity rather than
a model-file SHA to gate the UI and generation request, and allow the multi-file
components required by the architecture. Require a representative native
app-path test for each family before enabling it. This first validated matrix
covers the pinned SD 1.5 checkpoint, SDXL base 1.0, and FLUX.1 schnell.

## Rationale

Ordinary checkpoints that share a supported architecture use the same runtime
image-conditioning interface, so a family gate avoids needless per-file
allowlisting. Representative native tests verify that each selected family
can respond to the source and strength at the tested settings. The original
gate excluded other architectures, LoRA combinations, and platforms;
ADR-035 later permits LoRAs on the supported families.

## Alternatives rejected

- **Require an exact SHA for every checkpoint**: needlessly excludes ordinary
  checkpoints with the same supported architecture and requires ongoing
  allowlist maintenance.
- **Enable every recognized architecture without native validation**: risks
  silently ignoring the source or producing invalid output on an unsupported
  pipeline.
- **Enable LoRAs and measured fit/offload profiles at the same time**: those
  combinations have not been validated and need separate compatibility work.

## Consequences

- Any standard model reported as one of the three supported architectures is
  family-gated, but only the representative checkpoints above have been
  individually tested. Family recognition is not a quality guarantee; unusual
  variants can have different requirements or poor results.
- Other architecture IDs and non-macOS platforms remain unsupported.
  ADR-035 subsequently permits LoRA combinations on the supported families.
  A specialized variant reported as one of the supported IDs can pass the
  family gate but is not individually validated.
- A new family must pass a native app-path test for source response, strength
  response, nonblank output, dimensions, and a text-only baseline before it is
  added to the supported architecture set.
- Image-to-image does not use measured base-model fit or validated offload
  profiles under this decision.
- Gallery re-run preparation checks models/settings without reading or decoding
  the retained source. Create prefills from the handoff while the settings check
  runs, then validates the source asynchronously in its own preview area. Pending
  or failed required checks disable Generate; a missing source retains its
  identity/strength until explicitly replaced or removed. Enqueue independently
  revalidates source identity/content, family support, and adapter selections.
