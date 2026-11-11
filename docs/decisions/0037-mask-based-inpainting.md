# ADR-037: Mask-Based Inpainting and Bounded Feathering

**Date**: 2026-11-08
**Status**: Accepted; DMS-064 closed at the owner's request 2026-11-11
**Decider**: Shivam Mishra + Copilot (owner-approved DMS-064 plan)

## Context

DMS-063 supplies retained reference images and image-to-image generation, but
does not identify an area to edit. The owner requested testing the existing
SD 1.5, SDXL, and FLUX.1 models and a dedicated inpainting checkpoint, with
both Inside and Across boundary feathering. The pinned runtime rounds its
mask before denoising, and raw masked outputs can change unpainted pixels.
The [feasibility report](../research/dms-064-inpainting-feasibility.md)
records the exact files, Metal runtime, M3 Max device, numeric criteria, and
limitations. It does not establish support for all models or platforms.

## Decision

**Owner-approved revision after desktop feedback (2026-11-08):** Offer
inpainting separately from image-to-image on Apple silicon macOS/Metal for
ready standard SD 1.5 and SDXL checkpoints and complete, ready FLUX.1
configurations. Family detection alone is insufficient: ordinary readiness
and required component slots must pass. The exact Realistic Vision V5.1
9-channel checkpoint retains its dedicated exception. Recheck SHA-256 identities
of the selected file set
at execution. Ordinary text/image-to-image readiness continues to exclude
9-channel inpainting and 8-channel instruct-edit variants. The exact tested
9-channel checkpoint has separate inpainting-only readiness; it is not
advertised for unmasked generation. Native evidence is limited to the M3 Max;
other Apple silicon devices remain best-effort. This does not change the
first-release boundary. LoRA-plus-inpainting was originally excluded and is
superseded by the owner-approved revision below.

Retain an opaque, nonempty, binary PNG mask matching the retained source,
bounded to 64 MiB and 16,777,216 pixels. Store it by SHA-256, protect active,
queued, and saved-image references, and reject missing, changed, corrupt,
empty, or mismatched inputs. The editor paints and erases over the source;
the image is in a modal stage with controls on the right. Save commits the
draft and closes; Close or Escape discards changes, including local feather
settings. The source thumbnail shows the saved red overlay, with Edit and
Remove mask actions. Thumbnail validation must not depend on opening the
editor. Generate is blocked while editing or when retained inputs are invalid,
with the blocking reason beside it. Source and mask are center-cropped
and resized together with the same nearest-neighbor geometry. A separate
worker capability and bridge entry point ensure older components fail visibly
instead of ignoring a mask.

Show the exact integer output crop as an outline with excluded-area shading.
Preflight draft masks on Save and saved masks when output dimensions change,
using the worker's centered nearest-neighbor sampling, not merely bounding-box
intersection. Validation results are keyed by source, mask and output dimensions;
stale results cannot enable Generate for a different crop. Output changes do not
reload canvases or erase drafts. Distinguish cropped/resized-away regions
(`mask_region_outside_output`) and zero-opacity feathering
(`mask_region_too_small`) from unavailable or changed bytes (`mask_image_changed`).

Send a hard binary mask to the runtime. Composite the output and previews
with a box-blurred alpha of 0–64 output pixels. Inside clips the alpha to the
painted region, preserving every pixel outside the transformed mask; Across
boundary permits blending within its bounded halo and preserves pixels
beyond it. A painted area lost by cropping or rounded entirely to zero
opacity fails explicitly.
Fast projected step previews are smaller than output images; resize their
RGB with nearest-neighbor sampling to output geometry before compositing.
Final images must already match the requested dimensions. Do not switch to
expensive per-step VAE decoding.

Label masked intermediate images as approximate projections. Low strengths can
mainly reconstruct the source and reduce actual denoising updates. Suggest
0.65-0.85 for stronger replacements without changing any default or selected
value; semantic prompt adherence is model-dependent, not guaranteed.

Store mask checksum, feather, and placement alongside the source checksum
and strength in PNG metadata v5. Gallery uses the existing transactional
legacy sentinel and companion record so older readers cannot silently discard
the mask. Gallery and session-history re-runs restore both inputs or block
when their retained bytes are unavailable or changed.

### Around-mask inpainting area (owner-approved revision, 2026-11-09)

Whole-image inpainting resizes the entire source to the output size, so a small
mask covers only a few latent cells: the owner's parrot-eye edit (135 × 132
pixels in a 1080 × 1920 drawing) became about 64 × 64 output pixels and an
incoherent eye on every model. A spike showed that generating a crop around the
mask gives coherent eyes on all tested models (see the
[quality spike](../research/dms-064-inpainting-feasibility.md#around-mask-quality-spike-2026-11-09)).

Each saved mask records an inpainting **area**: `around_mask` (the default for
new masks) or `whole_image` (the behavior above; masks saved before this revision
keep it). For around mask, the app computes a context box when it queues the job:

- pad the painted bounds by the larger of 96 source pixels and their longer side,
  then clamp to the source;
- choose a generation size with the model's native pixel count (its default
  width × height), the box's aspect ratio limited to 1:2–2:1, rounded to the
  model's dimension multiple and bounds;
- grow the box along one axis, centered and shifted inside the source, to the
  generation aspect ratio.

The worker crops the box, resizes it with a tent filter (the mask with an
"any painted" rule, so small strokes survive), generates at that size, and pastes
the feathered result back into the full-resolution source. Pixels with zero
alpha stay bit-identical, and the output keeps the source size. Width and Height
are hidden in Create; the editor outlines the box and states its generation
size. Retained whole-image dimensions are not validated for Around mask:
Create sends the selected model's default dimensions as safe placeholders,
then the native core replaces them with the computed context size before
validation. Switching to Whole image restores the retained dimensions and
validates them normally. The advisory memory estimate uses the model's default
size and states that the actual around-mask dimensions vary. A separate worker
capability (`inpainting_region_v1`) makes older engines fail visibly. Step
previews show the generated area only.

PNG metadata v6 records the area, the context box, and the generation size, and
its width and height are the source size. Re-runs restore the generation size and
recompute the box when queued; a different model or box is reported as a
non-blocking change. The editor's TypeScript box preview mirrors the Rust
geometry with shared test vectors; the app's computation is authoritative.

### Dedicated checkpoints, masked content, and image sources (owner-approved revision, 2026-11-09)

**Dedicated checkpoints.** The exact-file exception for Realistic Vision V5.1 is
replaced by a layout rule: any ready SD 1.5 or SDXL checkpoint whose UNet input
has 9 channels (latent, mask, and masked-image latent) is a dedicated inpainting
checkpoint. It is labeled inpainting only, requires a saved mask, and is never
offered for unmasked generation. Only Realistic Vision V5.1 was validated
natively; others are eligible by detected layout, not individually tested.
8-channel instruct-edit and other specialized variants remain excluded. This
lets the owner download and compare checkpoints such as ZenityX's.

**Masked content.** Each mask records `content`: `original` (the default and
the previous behavior) or `surroundings`. For object removal, Fill from
surroundings replaces the painted pixels before generation with a push-pull
pyramid fill: unpainted pixels are averaged into coarser levels, then holes take
smoothly interpolated colors from the coarser levels. The fill runs on the
full-resolution context box for Around mask (then resizes it with the source) or
on the resized source for Whole image. Compositing and preservation are
unchanged, so unpainted pixels stay bit-identical. It is a color spread, not
content-aware fill; it removes the object's colors and shape from the starting
latent so a background prompt and high strength (0.85–1.00) can replace it.
PNG metadata v7 records `content: surroundings` with either area; v5 and v6
remain valid only with original content. A worker capability
(`inpainting_fill_v1`) makes older engines fail visibly instead of ignoring the
setting.

**Saved and example images as sources.** Gallery details and View larger offer
Re-run from this image: the desktop core reads the saved PNG and retains it as an
image-to-image source through the same validation and 64 MiB limit as a picked
file. Create applies the recorded settings and strength (0.75 if none), with the
saved image as the source and no mask. CivitAI example dialogs offer the same
action: the core downloads only `https://image.civitai.com` URLs, follows at most
five redirects within CivitAI hosts, accepts PNG/JPEG/BMP within 64 MiB, and
rejects other formats with an explicit error. Neither action starts generation.

### Experimental SDXL inpainting setup (owner-approved revision, 2026-11-10)

Bundle SDXL Inpainting 0.1 as an experimental, inpainting-only setup using the
checksum-verified single-file conversion and exact commit documented in the
[feasibility report](../research/dms-064-inpainting-feasibility.md#sdxl-candidate-provenance).
The official Diffusers directory is not directly supported. The recipe retains
the tested 832×1216, 20-step, CFG 7, Euler a/Normal defaults and OpenRAIL++
license hint. It has no reference parity record and no other-device claim.

Single-checkpoint setup readiness must inspect the real checkpoint header,
not assume every recipe is text-to-image. Derive inpainting-only from the same
9-channel layout rule used for local files and carry it into the UI and
execution snapshot. Unknown, unsupported and unreadable layouts are visibly
unavailable; neither text-to-image nor unmasked image-to-image can use a
dedicated setup. The recipe schema and ordinary family requirements are
unchanged. This also preserves normal SDXL/SD 1.5 and LoRA-backed setup behavior.

The owner's ZenityX result was reproduced exactly, including its extra arm.
Realistic Vision V5.1 was smaller but not a reliable anatomy improvement.
The dedicated SDXL candidate produced two arms/hands and the black outfit at
0.99/0.90 in this one fixed-seed comparison, while changing masked pose. Its
6.46 GiB download and approximately 74-second cost are explicitly not a
lightweight/perfection claim. Strength remains a user choice, not a new
automatic default. Paint only clothing when existing arms/hands must remain
unchanged. Pose conditioning, runtime upgrades and Photoshop-level guarantees
are outside this revision.

### LoRAs with inpainting (owner-approved revision)

Allow selected and setup-default SafeTensors LoRAs with the existing supported
inpainting families and 9-channel checkpoints. Preserve all existing family,
identity, missing-adapter, unknown-compatibility confirmation, source, mask,
geometry, feather, preview, and fill checks. Incompatible or unapplied adapters
must fail rather than be ignored. Adapter jobs cannot use measured base-only fit
or offload profiles; adapter identity and weight changes replace the resident
model context.

Nonempty adapter selections use `generate_with_mask_and_loras`, negotiated via
`inpainting_lora_v1` in addition to the individual image, mask and LoRA
capabilities, and the separate native bridge export
`dms_sd_generate_with_mask_and_loras_v1`. Older workers and bridges fail
explicitly. An explicitly empty selection uses the existing mask-only command,
not the combined one.

PNG metadata v8 retains the source, mask, area, content, adapter identities and
weights for both inpainting areas, including an explicit empty adapter list.
The existing legacy sentinel and transactional companion index prevent older
readers from silently discarding these inputs. Gallery and session-history
re-runs preserve the adapter selection; a missing or changed adapter remains
visible and requires explicit removal or replacement. Removing all setup
defaults is an explicit empty selection, including across model switches.
Selected native fixtures are compatibility evidence, not a guarantee of
quality or compatibility for every model, adapter, or device.

## Rationale

The initial exact-file gate blocked ready community checkpoints, including
the owner's AbsoluteRealityV1.6525_pruned. The approved family/readiness policy
distinguishes eligibility from representative evidence; it does not claim
every fine-tune or component set has been individually tested. Post-generation
compositing provides a precise preservation boundary despite raw runtime
changes outside the mask. A separate protocol operation and versioned metadata
prevent success-shaped fallback across independently updated components.

## Alternatives rejected

- **Blur the runtime input mask**: the pinned runtime rounds it, so it is not
  continuous soft-mask denoising and does not guarantee unchanged surroundings.
- **Trust detection without readiness**: recognition alone does not establish
  a usable standard checkpoint or complete multi-file configuration.
- **Keep the standard-model exact-hash allowlist**: superseded by the owner's
  approved family/readiness policy after desktop testing.
- **Enable every 9-channel checkpoint for ordinary generation**: this would
  remove the existing variant safety gate without evidence.
- **Modify the pinned upstream sampler for soft masks**: not approved or
  validated for this ticket. The earlier LoRA-plus-mask exclusion was superseded
  by the owner-approved revision above.
- **Silently substitute a missing mask or store v5 only in a legacy index
  column**: either could make an apparent re-run omit the selected region.
- **Only raise the output resolution for small masks**: models lose coherence
  far above their native size, and a full-image regeneration still spends most
  of its latent cells outside the mask.
- **Let users choose the around-mask generation size**: the native pixel count
  gave coherent results on every tested model; manual sizes would add a
  setting without evidence that it helps.

## Consequences

Only the selected model/runtime/device combinations have bounded feasibility
evidence. Results may contain artifacts or fail to follow the prompt, and a
feathered transition is not a quality guarantee. Input and output geometry,
feather placement, and denoising strength all matter; low-step FLUX settings
may produce identical outputs at different strengths. Retained source and mask
files contain image data on local disk, while PNG metadata records identities
and settings rather than the input bytes or original path. Native app-path
tests bypass React and Tauri IPC. The owner accepted closure after native use,
without separately confirming the complete desktop walkthrough; Windows/Linux
inpainting remains unsupported.
