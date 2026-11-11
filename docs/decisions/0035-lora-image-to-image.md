# ADR-035: LoRAs in Image-to-Image Workflows

**Date**: 2026-11-07
**Status**: Accepted; source formats amended by ADR-036; native owner walkthrough pending
**Decider**: Shivam Mishra + Copilot (owner-approved DMS-063 follow-up plan)

## Context

ADR-033 enabled SafeTensors LoRAs for text-to-image, while ADR-034 excluded
them from image-to-image until the combination was validated. The owner
requested LoRAs for image-to-image as well. Existing workers, bridges, and
Gallery readers may independently understand one input while ignoring the
other, so their separate capabilities are not enough to establish that a
combined request will be honored.

## Decision

Allow explicit and setup-default LoRAs alongside image-to-image for the
existing macOS/Metal SD 1.5, SDXL, and FLUX.1 family gate. Keep the existing
source, adapter, compatibility, confirmation, and model-identity checks, and
continue excluding measured base-only fit and offload profiles.

Send a distinct `generate_with_image_and_loras` command only to a worker
advertising `image_to_image_lora_v1`, and require the separate native bridge
entry point `dms_sd_generate_with_image_and_loras`. An older worker or bridge
must fail visibly rather than drop either input. The existing required-adapter
runtime verification remains in force.

Save combined outputs as metadata v4 with both the source checksum/strength
and adapter snapshot. An explicitly empty adapter list remains meaningful
for an edited re-run; it executes the image-only path while retaining v4.
Use the existing unsupported-v2 sentinel and transactional companion index
for v4 so older readers cannot silently discard either input. Missing, stale,
or incompatible companion records fail visibly and can be rebuilt from PNGs
with Sync folder. Versions 1 through 3 retain their existing formats.

ADR-037 later extends these checks to masked inpainting with a separate
capability and v8 metadata. The v4 format and unmasked path are unchanged.

## Rationale

Combining the existing safety checks gives the same selection and re-run
semantics across workflows. Distinct negotiated worker and bridge operations,
and downgrade-safe metadata, prevent success-shaped fallback when older
components only implement one side of the request. The source remains in
local app data; the PNG records its identity, not its path or bytes.

## Alternatives rejected

- **Combine the two existing capability flags or append optional fields**:
  older components could accept a request while ignoring one input.
- **Store v4 directly in the legacy Gallery index column**: older readers can
  mistake it for a usable record and lose the source or adapter snapshot.
- **Enable other families or platforms based only on the common API**: the
  selected native combinations do not establish broader compatibility.
- **Apply measured base-model fit or offload profiles**: they do not include
  source-image and adapter memory or behavior.

## Consequences

On the M3 Max/macOS Metal device, representative app-path comparisons passed
for the pinned SD 1.5 checkpoint, SDXL base 1.0, and FLUX.1 Schnell, each
with the corresponding DMS-020 test adapter. With the committed portrait
source, seed 42, adapter weight 1.0, and family defaults, repeated image-only
baselines varied by 0.000 mean absolute RGB levels. At strength 0.25, adding
the adapter changed the image by 13.866, 5.331, and 11.951 levels respectively;
each 0.25 output also differed measurably from its 0.75 output and from its
text-plus-LoRA control. Every output was nonblank, had the expected dimensions,
and was read back from its PNG and Gallery index. The SD 1.5
explicit-empty-adapter case also matched the image-only baseline.

This is selected-fixture evidence, not a guarantee for other checkpoints,
adapters, strengths, or devices. The tests bypass Tauri IPC and React; the
complete native owner walkthrough remains pending. With FLUX.1 Schnell's
four default steps, strength 0.75 produced pixels identical to text-to-image
for the tested seed, both with and without a LoRA. This pre-existing
low-step behavior reflects the pinned runtime's discrete denoising schedule;
strength 0.25 did show source influence. See the
[DMS-063 evidence and manual runbook](../issues.md#dms-063--p3--in-progress-implementation-native-owner-walkthrough-pending--image-to-image-generation).

Older versions cannot faithfully re-run v4 PNGs. Existing schema-v15 rollback
guidance in ADR-033 still applies; no new registry schema is introduced.
