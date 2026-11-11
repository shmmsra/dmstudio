# DMS-064 — Inpainting feasibility on macOS Metal

**Status:** Bounded runtime feasibility and the native product-path matrix
passed on 2026-11-08. The owner requested DMS-064 closure on 2026-11-11 after
native use; the full desktop walkthrough was not separately confirmed. Test
owner: Shivam Mishra. The comparisons below were run by the agent and do not
claim support for other models, versions, devices, operating systems, prompts,
or settings.

## Scope and exit criteria

The owner approved comparing the existing SD 1.5, SDXL, and FLUX.1 Schnell
models with a dedicated inpainting checkpoint, blurred input masks, and
post-generation blending. Each candidate must produce nonblank 512 × 512
images with at least 5/255 mean absolute RGB change inside **each** of two
different painted regions and a measurable response when the mask moves.

For the product, the source and mask must undergo the same center-crop and
resize. With **Inside** feathering, every pixel outside the transformed
painted region must equal the transformed source exactly. With **Across
boundary** feathering, differences may extend into the indicated feather
halo, but every pixel beyond that halo must equal the transformed source
exactly. Missing, empty, changed, corrupt, and dimension-mismatched masks must
fail explicitly, including for queued jobs and Gallery re-runs. Native app-path
checks and the owner's desktop walkthrough are distinct evidence; the owner
accepted closure without separately confirming the complete walkthrough.

The test host was macOS 26.6.2 arm64 on an Apple M3 Max with 48 GiB unified
memory, using Metal and stable-diffusion.cpp commit
`e41fbcf455e0fbb45e08bd535b00d6cba865e921`, CPU RNG, automatic fit, batched
CFG, and flash attention. The CLI and retained files are under the ignored
`tmp/` directory; the model files are not redistributed.

| Candidate | Exact tested files and SHA-256 | Variant |
| --- | --- | --- |
| SD 1.5 | `v1-5-pruned-emaonly.safetensors`: `6ce0161689b3853acaa03779ec93eafe75a02f4ced659bee03f50797806fa2fa` | Standard 4-channel checkpoint |
| SDXL base 1.0 | `sd_xl_base_1.0.safetensors`: `31e35c80fc4829d14f90153f4c74cd59c90b779f6afe05a74cd6120b893f7e5b` | Standard 4-channel checkpoint |
| FLUX.1 Schnell | `flux1-schnell-q8_0.gguf`: `098c424cfa97526d9227da984563ad1509298f7573458ed210cd5ba0220ab635`; `clip_l.safetensors`: `660c6f5b1abae9dc498ac2d21e1347d2abdb0cf6c0c0c8576cd796491d9a6cdd`; `t5xxl_fp16.safetensors`: `6e480b09fae049a72d2a8c5fbccb8d3e92febeb233bbe9dfe7256958a9167635`; `ae.safetensors`: `afc8e28272cd15db3919bacdb6918ce9c1ed22e96cb12c4d5ed0fba823529e38` | Q8_0 multi-file setup |
| Realistic Vision V5.1 | `Realistic_Vision_V5.1_fp16-no-ema-inpainting.safetensors`: `dbcf026dd6498122e239b06fa83a2cecca9e3ce2a39f50bef000594bd2b28ad2` | Dedicated 9-channel SD 1.x inpainting checkpoint |

The dedicated checkpoint was downloaded from
[`SG161222/Realistic_Vision_V5.1_noVAE`](https://huggingface.co/SG161222/Realistic_Vision_V5.1_noVAE/tree/1e9f017a7b1eaefb63a1900ea6c5953d2739fd21)
at revision `1e9f017a7b1eaefb63a1900ea6c5953d2739fd21`; its published
license is `creativeml-openrail-m`. The other files and their source
revisions are pinned in the SD 1.5, SDXL, and FLUX.1 Schnell recipes. Every
local file above was SHA-256 checked. The runtime identified the dedicated
file as `SD 1.x Inpaint`; SDXL inpainting, instruct-edit, and other variants
were not tested.

## Method and results

The source was `recipes/parity/stable-diffusion-1-5/defaults-portrait.png`
(512 × 512 RGB). Two disjoint white-on-black rectangular masks occupied
`(72,132)`–`(247,257)` and `(264,132)`–`(439,257)`, inclusive. The
blurred control was the left mask with Pillow Gaussian radius 12. All
outputs used seed 42, strength 0.75, and the prompt
`An elderly man wearing dark sunglasses, black and white photographic portrait`.
SD 1.5, SDXL, and the dedicated checkpoint used 20 steps, CFG 7, Euler a,
and discrete scheduling; FLUX used 4 steps, CFG 1, Euler, and discrete.

Mean differences are absolute RGB levels, averaged over pixels and three
channels. “Outside” is the complement of the hard painted rectangle before
any postprocessing; “moving” compares the two outputs in each rectangle.
All outputs had the requested dimensions and nonzero channel standard
deviations.

| Candidate | Left inside | Right inside | Left/right outside | Moving: left/right | Hard vs blurred, whole image |
| --- | ---: | ---: | ---: | ---: | ---: |
| SD 1.5 | 25.014 | 55.950 | 4.752 / 4.800 | 25.229 / 55.661 | 0.197 |
| SDXL | 36.429 | 64.686 | 6.410 / 6.324 | 36.557 / 64.715 | 0.753 |
| FLUX.1 Schnell | 59.219 | 111.212 | 5.180 / 5.480 | 58.842 / 110.513 | 1.425 |
| Realistic Vision inpainting | 13.336 | 32.036 | 6.003 / 5.827 | 12.558 / 29.883 | 0.199 |

All four meet the numeric mask-position gate. The raw runtime does **not**
preserve unpainted pixels exactly. A blurred input is not a continuous
denoising mask here: the pinned runtime rounds its mask tensor before
sampling. The blur can still change thresholded edge pixels and therefore
the generated content; it is not reliable feathering.

For FLUX at four steps, repeating the left and right masks at strength 0.50
produced mean inside changes of 20.001 and 31.750, and moving the mask
changed those regions by 19.616 and 31.257 respectively. At strength 1.00,
the left output was byte-for-byte identical to the strength-0.75 output.
The 0.50 left output differed from the 0.75 output by 5.680 RGB levels
across the whole image. Thus the strength slider does not imply a distinct
result at every value for this distilled, four-step configuration.

A separate post-generation comparison used the right-mask output and a
12-pixel box-blurred alpha. Inside clips this alpha to the hard mask; Across
keeps its bounded halo. With Inside, the maximum outside-pixel difference
was **0** for every candidate. With Across, the maximum difference beyond
the nonzero alpha halo was **0** for every candidate; outside-rectangle mean
differences were 0.138, 0.108, 0.326, and 0.046 for SD 1.5, SDXL, FLUX,
and the dedicated checkpoint respectively. This CLI postprocessing comparison
checks the compositing rule for these fixtures, independently of the product
path below.

Visual inspection found incomplete or implausible sunglasses in several
outputs: the dedicated checkpoint softened the eye rather than consistently
adding sunglasses, and SDXL/FLUX sometimes produced conspicuous artifacts
inside the rectangles. Feathering reduces an edge transition; it cannot
guarantee prompt adherence, realism, or seamless results. Strength and a
small painted region can materially affect the result.

Individual CLI runs took approximately 12.7–14.7 seconds for SD 1.5 and
the dedicated checkpoint, 18.2 seconds for SDXL, and 37.2–38.6 seconds for
FLUX on this host. These are isolated observations, not performance or
memory guarantees. The CLI does not exercise DM Studio, its IPC, or its
editor.

## Native product-path validation

The four ignored desktop-core tests passed sequentially on the same
macOS/Metal host and exact model identities. They exercised the app's model
readiness, generation queue, worker, native bridge, saved PNG metadata, and
Gallery re-run checks. The 640 × 512 source and matching masks were center
cropped to 512 × 512, with 12-pixel feathering. The left mask used Inside and
the right used Across boundary. Mean differences are RGB levels as above:

| Candidate | Inside change: left/right | Moving mask: left/right |
| --- | ---: | ---: |
| SD 1.5 | 23.378 / 51.852 | 23.378 / 51.852 |
| SDXL | 34.130 / 61.142 | 34.130 / 61.142 |
| FLUX.1 Schnell | 54.865 / 99.747 | 54.865 / 99.747 |
| Realistic Vision inpainting | 12.752 / 30.889 | 12.752 / 30.889 |

Every measured region exceeded the 5/255 gate. All pixels outside the Inside
mask and beyond the Across halo were exactly preserved. The tests rejected
corrupt, empty, and mismatched masks, verified v5 source/mask metadata and
Gallery re-run settings, and blocked a changed retained mask. SD 1.5 also
failed a mask changed while queued and completed an actual Gallery re-run.
The existing SD 1.5 app-path regression passed unmasked image-to-image at
strengths 0.25 and 0.75 and text-to-image. Artifacts and the matrix log are
retained in `tmp/dms064-product-matrix-20261108/`,
`tmp/dms064-product-matrix-20261108.log`, and
`tmp/dms064-unmasked-regression-20261108/`.

A separate Chromium fixture using the real editor canvas exercised painting,
erasing, save, Across selection, and empty-mask rejection. Its saved 512 × 512
PNGs contained only opaque binary black and white pixels. This fixture mocked
desktop IPC and does not replace the owner's native Tauri walkthrough.

## Reproduction

The comparison files and logs are retained at
`tmp/dms064-feasibility-20261108/`. To reproduce the three single-checkpoint
cases with the locally retained files:

```bash
ROOT=tmp/dms064-feasibility-20261108
CLI=tmp/dms020-lora-feasibility-20261106/sdcli-build/bin/sd-cli
for family in sd15 dedicated sdxl; do
  case "$family" in
    sd15) MODEL=tmp/dms063-lora-validation-20261107/inputs/sd15.safetensors ;;
    dedicated) MODEL="$ROOT/dedicated.safetensors" ;;
    sdxl) MODEL=tmp/dms039/sd_xl_base_1.0.safetensors ;;
  esac
  for mask in left right left-blurred; do
    "$CLI" -m "$MODEL" --backend metal --auto-fit on --batched-cfg on \
      --flash-attn on --rng cpu --scheduler discrete -s 42 \
      --disable-image-metadata --strength 0.75 -i "$ROOT/source.png" \
      --mask "$ROOT/mask-$mask.png" -W 512 -H 512 --steps 20 \
      --cfg-scale 7 --sampling-method euler_a \
      -p 'An elderly man wearing dark sunglasses, black and white photographic portrait' \
      -o "$ROOT/$family-$mask.png"
  done
done
```

For FLUX, use the same common options and masks with
`--diffusion-model tmp/dms040/flux1-schnell-q8_0.gguf`,
`--clip_l tmp/dms040/clip_l.safetensors`,
`--t5xxl tmp/dms040/t5xxl_fp16.safetensors`,
`--vae tmp/dms040/ae.safetensors`, `--steps 4 --cfg-scale 1`, and
`--sampling-method euler`.

The approved integration uses a hard runtime mask and post-generation
feathering rather than modifying the pinned runtime for soft masks.

## Owner-feedback revision (2026-11-08)

The original desktop trial was not acceptance: the owner reported the inline
editor's cramped layout, no masked step previews, and disabled Generate for
downloaded checkpoints, including `AbsoluteRealityV1.6525_pruned.safetensors`.
The preview bug was in the bridge: fast projected images have latent-scale
dimensions, and the compositor rejected them because they were not output-sized.
Projected RGB is now nearest-neighbor resized to output geometry before blending
with the source; final outputs still require exact requested dimensions.
No expensive per-step VAE decoding or sampler changes were introduced.

The owner approved replacing the standard-model exact-hash gate with ready
standard SD 1.5/SDXL checkpoints and complete, ready FLUX.1 configurations on
Apple silicon macOS/Metal. The reference identities above remain evidence, not
an allowlist. Individual checkpoints/component sets are not all validated.
The dedicated 9-channel checkpoint keeps its exact-file exception; other
specialized variants, LoRA-plus-inpainting, and other platforms were excluded
at this stage; the later dedicated-checkpoint and LoRA revisions supersede
the first two exclusions.
Execution still verifies the snapshotted model/component SHA-256 identities.

Editing now uses the shared accessible image dialog, with image left and controls
right. Save commits and closes; Close/Escape discards draft strokes and feather
settings. A validated saved-mask thumbnail supports Edit/Remove without opening
the editor during re-runs. Generate displays the blocking reason beside it.
### Revised validation

The rebuilt native matrix passed all five cases on the same M3 Max/Metal host.
`AbsoluteRealityV1.6525_pruned.safetensors`, from the owner's registered local
storage, has SHA-256
`be1d90c4abb7bb0183f267f899f38b44112ad6ef9a757a6723514ea4e9be15dc`.
Its standard SD 1.5 detection/readiness passed without a base-model hash exception.

| Case | Mean RGB change, Inside region | Mean RGB change, Across region | Composited previews per recorded run |
|------|-------------------------------:|-------------------------------:|------------------------------------:|
| SD 1.5 base | 23.378 | 51.852 | 16 |
| SDXL base | 34.130 | 61.142 | 16 |
| FLUX.1 Schnell | 54.865 | 99.747 | 4 |
| Dedicated Realistic Vision | 12.752 | 30.889 | 16 |
| AbsoluteReality | 33.964 | 52.162 | 16 |

Every captured preview was 512×512 and preserved the corresponding unpainted
boundary exactly, as did final outputs. Each region exceeded the existing 5/255
response gate; moving the mask changed both selected regions. These measurements
are not prompt adherence or image-quality scores. The separate SD 1.5 unmasked
image-to-image/text-to-image app-path regression passed; its source SSIM values
remained 0.625875 at strength 0.25 and 0.381625 at 0.75.

Evidence: `tmp/dms064-revision-matrix-20261108-02/`,
`tmp/dms064-revision-matrix-final.log`, and
`tmp/dms064-revision-unmasked.log`. Chromium fixtures additionally checked aligned
portrait/landscape overlays, minimum-window containment, Save closing, opaque
binary mask encoding (806 painted pixels in the sample), and Escape discard/focus
restoration; results are in `tmp/dms064-revision-browser/`. Temporary fixture source
and server were removed. The full gate passed 435 Rust and 341 UI tests with 39
ignored Rust tests; log: `tmp/dms064-revision-make-check-verified.log`.
Native tests bypass React/Tauri IPC and the browser fixture mocks IPC. The
complete owner desktop re-test was not separately confirmed before closure.

## Owner-result verification (2026-11-08)

The owner reports better dialog UX but nearly unchanged results with SD 1.5
and AbsoluteReality, blocky step previews, and an empty-after-crop error when
painting a bird's eye. This is not acceptance. The original leaf was green;
the red editor overlay made it appear brown in the screenshot. Verification
uses the retained unmasked source, not that apparent screenshot color.

All four leaf outputs used strength **0.20**, 20 configured steps, seed
2405411325, Euler a, CFG 7, and 768×512 output. The source was 1920×1234;
the worker center-cropped it to 1851×1234 at x=34 before resizing.
Masked mean absolute RGB changes were 4.687–5.093/255, with exactly zero
change outside each hard mask. Visual crops confirm mostly reconstruction
and small texture/color changes, not the requested yellow-leaf replacement.
Thus pixel-response thresholds alone do not establish successful semantic editing.

The production worker was invoked directly with the actual retained inputs,
same seed/sampler/configured steps, fixed yellow-leaf prompt, and three strengths.
Its bridge SHA-256 matched the owner's saved PNG metadata:
`8937623b811c0fa0d45eabeec0e3ed01184692adb0a2852a1684ce078951cdd7`.
The AbsoluteReality strength-0.20 replay reproduced the owner's yellow-prompt
output **pixel-for-pixel**. The actual denoising preview totals were 5, 14,
and 18 for strengths 0.20, 0.65, and 0.85 respectively; model-loading progress
is not counted as denoising.

| Model | Strength 0.20 | Strength 0.65 | Strength 0.85 |
|-------|---------------|---------------|---------------|
| AbsoluteReality | Original green leaf largely reconstructed | New yellow leaf and changed shape | New yellow leaf and changed shape |
| SD 1.5 | Original green leaf largely reconstructed | Changed shape, still predominantly green | Changed shape and yellow-green color; weaker prompt adherence |

All six runs preserved unpainted pixels exactly. Higher strength demonstrates
real generation but does not guarantee correct color, stem attachment, or quality.
The blocky masked previews are low-resolution latent projections composited over
the full-detail source, not full VAE reconstructions; their mismatched visual
detail is expected from the current preview mode and needs clearer presentation.

The bird source is 1080×1920. Square output uses source rows **420–1499**,
while the two painted-eye masks occupy rows **150–362** and **155–354**.
Both masks are entirely outside the output crop. The exact worker request
reproduced `mask_image_changed:the painted area is empty after cropping or resizing`.
The files were not missing or changed; the current generic failure wording is
misleading. The 512×768 portrait crop starts at row 150 and retains these masks.
The editor currently shows the full source without an output-crop boundary,
so it permits painting a region that will never reach inference.

Evidence is retained in `tmp/dms064-owner-results-20261108/`: original/output
crops, strength comparisons and metrics, actual step previews, the bird crop
illustration, protocol events, and worker logs. No product code, user inputs,
or Gallery inventory was changed by this investigation. Follow-up crop preflight,
distinct recovery errors, and clearer strength/preview guidance require an
approved implementation plan, which the owner subsequently approved.

## Crop and interpretation follow-up (2026-11-08)

The approved follow-up shows the worker's integer crop as an outline and shades
excluded source areas. Draft Save and saved-mask readiness sample the same
center-cropped nearest-neighbor pixels as the worker, including regions lost
only during resizing. Readiness and thumbnail results include output dimensions;
changing them immediately blocks stale readiness and triggers fresh validation.
Changing output dimensions does not reload canvases or reset draft strokes.
Recovery distinguishes empty transformed regions (`mask_region_outside_output`)
and zero-opacity feathering (`mask_region_too_small`) from changed/missing bytes.
Low-strength guidance and approximate masked preview labels explain the verified
behavior without changing selected strengths, step decoding, model eligibility,
or sampler code.

Regression tests cover the 1080x1920 bird crop, portrait recovery, exact leaf
crop geometry, nearest-resize disappearance, invalid dimensions, saved-mask
revalidation, Close/recovery, preserved drafts, masked/unmasked preview labels,
feather recovery, actual missing-file wording, and offline Help.
Validation:

- `make native` and the unmasked SD 1.5 app-path regression passed; its SSIM
  measurements remain 0.625875 at strength 0.25 and 0.381625 at 0.75.
- The rebuilt production worker classifies an opaque synthetic source/mask with
  the owner's 1080x1920 bird-eye region geometry as
  `mask_region_outside_output` before inference; no output/preview is created.
  The original retained source/mask paths were unavailable at this follow-up
  replay, so this is geometry verification, not a new exact-owner-file replay.
  Earlier exact-owner-file verification remains documented above.
- A Chromium fixture using the real editor and stylesheet at 960x640 verifies
  square crop top/height 21.875%/56.25%, portrait 7.8125%/84.375%,
  source/overlay alignment, dialog containment, rejected excluded strokes and
  preservation of all 806 painted pixels when output dimensions change.
  Mocked Tauri loading and synthetic pointer capture do not replace owner testing.
- `make check` passed with 437 Rust tests and 347 UI tests, with 39 ignored Rust
  tests. The existing Vite large-chunk advisory is unchanged.

Evidence: `tmp/dms064-crop-{ui,rust,native,unmasked,make-check}.log`,
`tmp/dms064-crop-native-replay/events.json`, and
`tmp/dms064-crop-browser-result.json`. The temporary browser fixture and server
were removed/stopped; the complete native Tauri walkthrough was not separately
confirmed before closure.

## Around-mask quality spike (2026-11-09)

The owner reported that a painted parrot eye (135 × 132 pixels in a 1080 × 1920
crayon drawing) produced an eye that did not match its surroundings on every
model. In the whole-image path, the source is center-cropped and resized to the
output size (512 × 768), so the eye covers about 64 × 64 output pixels, roughly
8 × 8 latent cells: too few for a coherent eye, whatever the model.

`tmp/dms064-quality-spike/run.py` replayed the owner's retained source and mask
with `sd-cli` (seed 536373225, strength 1.0, 20 steps, CFG 7, Euler a) on the
community Realistic Vision checkpoint and the dedicated 9-channel inpainting
checkpoint:

- **Whole image** (512 × 768, the app's path): both models produced an
  incoherent eye with misplaced photographic texture, matching the owner's
  app output.
- **Around mask** (a 384 × 384 context box around the eye, generated at
  512 × 512 and pasted back with a feathered mask): both models produced a
  complete, centered eye that fits the socket, with both prompts. The iris
  shading is still smoother than the crayon texture around it.

`tmp/dms064-quality-spike/eye-comparison.png` shows the results side by side.
This is a visual comparison on one drawing and two checkpoints, not a quality
guarantee. The owner approved a selectable around-mask area with automatic
generation resolution; [ADR-037](../decisions/0037-mask-based-inpainting.md)
records the geometry.

The native app-path matrix (`inpainting_app_path`, 2026-11-09) adds an
around-mask job to each of the five cases: a 640 × 512 source with a left mask
and requested settings of 64 × 64. All five passed in 703 seconds: SD 1.5,
the community checkpoint, and the dedicated checkpoint generated a 488 × 488
context at 512 × 512; SDXL and FLUX generated 492 × 434 at 1088 × 960. Each
output stayed 640 × 512, was bit-identical outside the painted area plus its
feather, and changed inside by 29.2, 17.2, 12.8, 28.0, and 66.5 mean RGB
respectively. Previews arrived and v6 metadata re-ran with the same area and
generation size. Evidence: `tmp/dms064-around-native-matrix.log`.

## Fill from surroundings native check (2026-11-09)

Owner-reported problem: removing Luigi with a background prompt redrew another
character, because denoising starts from the object's own pixels. The
owner-approved **Fill from surroundings** option replaces painted pixels with a
push-pull pyramid color fill before generation (see
[ADR-037](../decisions/0037-mask-based-inpainting.md)).

The desktop app-path matrix (`inpainting_app_path`, run IDs
`dms064-fill-20261109174520` and `dms064-fill-xl-20261109175017`) adds an
around-mask fill case at strength 1.0 on the fixed portrait and left-eye
rectangle. All five configurations passed: every pixel outside the padded
context box was bit-identical, metadata v7 recorded the content, and the re-run
check was Ready. Mean absolute RGB change inside the box:

| Model | Keep original (0.75) | Fill from surroundings (1.0) |
| --- | --- | --- |
| SD 1.5 | 29.197 | 28.510 |
| SDXL | 28.025 | 61.710 |
| FLUX.1 schnell | 66.450 | 66.366 |
| AbsoluteReality (community) | 17.245 | 23.265 |
| Realistic Vision V5.1 inpainting (dedicated) | 12.832 | 13.404 |

`tmp/dms064-fill-comparison.png` shows SD 1.5, AbsoluteReality, and the dedicated
checkpoint side by side. This fixture's prompt asks for sunglasses, so it checks
the pipeline and preservation boundary, not object-removal quality; object
removal quality is model- and image-dependent and is left to owner testing.

## Clothing-edit quality comparison (2026-11-10)

The owner reported a third arm with ZenityX and requested a lightweight recipe
comparable to the creator's clothing-swap examples. Examples do not disclose
the complete mask, seeds, candidate selection, or possible postprocessing, so
they are not a reproducible quality benchmark.

The actual saved clothing edit used a 2000 × 3000 source, a mask bounding box
`(236,1093)`–`(1141,2506)` (exclusive upper bounds), and an around-mask context
box spanning the entire source. Its SD 1.5 generation size was 448 × 640,
20 Euler a steps, CFG 7, normal/discrete schedule, strength 1.0, seed 11915399,
and prompt `indian, one piece black dress, sling bag`, without a negative
prompt. The mask includes the crossed forearms as well as clothing and bag.
Those arms are therefore eligible for regeneration; compositing preserves
unpainted pixels but cannot enforce anatomy within the painted region.

The production native worker and current Metal bridge replayed that edit
exactly: ZenityX at strength 1.0 matched the owner's output pixel-for-pixel,
including the unwanted extra arm. This is a semantic generation failure,
not evidence of a source/mask alignment or preservation failure.

With the same source, mask, seed, prompt, and sampling settings, compare:

| Model | Checkpoint bytes | Strengths | End-to-end seconds |
| --- | ---: | --- | --- |
| ZenityX mix inpainting | 3,177,185,330 | 1.0 / 0.9 / 0.75 | 24.09 / 22.52 / 21.00 |
| Realistic Vision V5.1 inpainting | 2,132,679,782 | 1.0 / 0.9 / 0.75 | 23.12 / 22.12 / 20.76 |

Every result kept 2000 × 3000 dimensions and every unpainted pixel exactly.
Realistic Vision is smaller, but these runs do not establish it as better:
both models exhibit anatomy/pose problems or miss the requested black dress
at lower strength. Raising strength is not an anatomy-quality fix. A larger
native-resolution model and/or preserving existing arms in the mask is a more
promising next comparison than declaring another SD 1.5 merge the best.
One source and one seed per setting cannot rank general inpainting quality.

Evidence: `tmp/dms064-clothing-benchmark.py`,
`tmp/dms064-clothing-benchmark/metrics.json`, `comparison.png`, `mask-overlay.png`,
and per-run event/worker logs. The script reads retained sources and writes
only ignored evidence; it does not change the app registry or Gallery.

### SDXL candidate provenance

The official [SDXL Inpainting 0.1 model card](https://huggingface.co/diffusers/stable-diffusion-xl-1.0-inpainting-0.1)
describes dedicated 9-channel conditioning, 1024-pixel training, human-anatomy
limitations, and degraded sharpness at strength 1.0 (its example uses 0.99).
The official repository distributes separate Diffusers components, not a
drop-in single checkpoint. For native comparison, use the original converter's
single-file distribution rather than claiming the app directly loads that
Diffusers directory:

- Repository: `benjamin-paine/sd-xl-alternative-bases`
- Revision: `2c65165f0d5c3d93f671ef7613f3a94f4b3ec30a`
- File: `sd_xl_base_1.0_inpainting_0.1.safetensors`
- SHA-256: `fe1b97fe6544814eb6fc8ce53f04ad8d339ec6946b58b0afd566fcc47813fa8a`
- Size: 6,938,069,944 bytes (6.46 GiB); repository license hint `openrail++`

The downloaded bytes match the published checksum. Its SafeTensors header has
UNet input shape `[320,9,3,3]`, the expected dedicated inpainting layout.
The owner subsequently approved an experimental recipe using these exact bytes;
this is not a guarantee of clothing/identity/pose preservation.

The same native production worker completed three 832 × 1216 SDXL runs at
strengths 0.99, 0.90 and 0.75, using the same actual source, mask, full-source
context box, prompt, seed, 20 steps and CFG 7 as above. End-to-end times were
73.97, 73.52 and 81.34 seconds, respectively. All retained the 2000 × 3000
output size and every unpainted pixel exactly. The larger model and resolution
are intentionally a different quality/cost configuration, not an equal-compute
model-only comparison.

Visual inspection: 0.99 generated a black dress and sling bag with two arms
and hands; 0.90 also generated the black outfit without the third-arm defect.
Both change the arm pose, because the mask includes the original arms. At 0.75
the result remained anatomically more coherent than the reported SD 1.5 result
but did not follow the requested black color. This establishes a useful next
recipe candidate for this image, not a best-model ranking or Photoshop-level
perfection. Preserve the existing arms/hands in the mask if their exact pixels
and pose must remain; a pose-conditioned workflow would be separate work.

Evidence: `tmp/dms064-clothing-benchmark-sdxl/metrics.json`, `comparison.png`,
per-run event/worker logs, and the same benchmark script with
`DMS_QUALITY_SDXL=1`. No personal source image or mask was uploaded. SDXL
Inpainting 0.1 is the owner-approved quality-oriented experimental setup; Realistic
Vision V5.1 remains a smaller baseline, not a demonstrated quality upgrade.

### Compact-control verification

The real Create component and stylesheet were exercised in a browser fixture
with mocked Tauri and synthetic source/mask images at 1200 and 960 pixels wide.
Replace/Remove appeared on keyboard focus, the source caption and Choose CTA
were absent after selection, cancelling Replace retained the saved mask, the
info overlay stayed within the viewport and dismissed with Escape, and both
mask buttons occupied the same row at equal height. This is not native Tauri
owner acceptance. Evidence: `tmp/dms064-compact-browser-results.json`,
`tmp/dms064-compact-ui-1200.png`, targeted UI logs and
`tmp/dms064-compact-make-check-final.log`. The gate passed with 460 Rust and
366 UI tests; no runtime behavior was changed in this revision.

### Experimental setup integration (2026-11-10)

The approved recipe pins the original conversion above, its license hint, and
the tested 832×1216/20-step/CFG 7/Euler a/Normal defaults. It is bundled and
hash-locked as `stable-diffusion-xl-inpainting`, revision 1, with experimental
status and no parity claim. Setup readiness inspects the actual header and
derives the 9-channel inpainting-only flag rather than treating every recipe
checkpoint as text-to-image. The flag is carried into Create and execution;
text-only and unmasked source requests are rejected. Unsupported and corrupt
headers remain visibly unavailable, and standard setups retain ordinary
readiness. No recipe schema expansion, runtime replacement, automatic strength
adjustment, pose control or personal app-registry writes were introduced.

Regression coverage includes the catalog/Create handoff, Help, recipe lock,
dedicated/unsupported/corrupt setup layouts, and unchanged standard/LoRA-backed
setup readiness. The isolated native app-path case uses the checksum-verified
candidate as a recipe dependency and exercises previews, both mask areas,
Inside/Across preservation, filled content, PNG setup identity and Gallery
re-run. The broader owner native UI walkthrough was not separately confirmed
before closure.

The separate native SDXL setup case passed on the same macOS/Metal M3 Max in
234.94 seconds. It completed four generations, delivered 16 composited previews
for each whole-image case, preserved the required unpainted boundaries exactly,
and restored setup identity and retained inputs through Gallery. Around-mask
generation used a 492×434 source context at 1088×960 and returned the original
640×512 source size. Mean in-region response was 11.324/255 for Around mask
and 14.325/255 for surroundings fill; these establish generation response,
not semantic quality. Text-only and unmasked-source requests were rejected.
Evidence: `tmp/dms064-sdxl-recipe-native.log` and its isolated
`tmp/sdxl-inpainting-recipe-*/` app data. The full gate passed with 461 Rust
and 367 UI tests, 40 ignored Rust tests (`tmp/dms064-recipe-make-check.log`).

### LoRAs with inpainting (2026-11-10)

The owner extended DMS-064 to allow selected and setup-default LoRAs with a
mask. On the same M3 Max/macOS Metal device, the native desktop-core, queue,
worker, bridge and Gallery path ran five fixed-seed comparisons sequentially.
The committed portrait was padded to 640 × 512; Whole image used the left
rectangle above at 512 × 512, strength 0.75, seed 42, feather 12 and Inside
placement. For each pair, the harness repeated a no-adapter baseline, then
generated with the adapter at weight 1.0. It required at least 1/255 mean RGB
difference inside the mask and at least three times baseline variation.
Differences are absolute RGB levels averaged over the painted rectangle.

| Model / adapter | Baseline variation | Adapter effect | Gallery replay difference |
| --- | ---: | ---: | ---: |
| Standard SD 1.5 / SD 1.5 adapter | 0.000 | 11.523 | 0.000 |
| Realistic Vision V5.1 inpainting / SD 1.5 adapter | 0.000 | 4.394 | 0.000 |
| Standard SDXL / SDXL adapter | 0.000 | 48.943 | 0.000 |
| SDXL Inpainting 0.1 setup / SDXL adapter | 0.000 | 6.196 | 0.000 |
| FLUX.1 Schnell / FLUX adapter | 0.000 | 42.147 | 0.000 |

Model identities are the checksums in this report and the SDXL candidate above;
adapter identities and provenance are recorded in the
[DMS-020 pair table](dms-020-lora-feasibility.md#environment-and-inputs).
Each test also verified step previews and exact unpainted-pixel preservation,
v8 PNG metadata and Gallery indexing, an explicitly empty adapter selection,
a source-bound Gallery replay, and Around mask with Fill from surroundings.
The latter retained the full source size, preserved unpainted pixels, and
restored the area, fill and adapter settings on re-run.

The log and isolated outputs are under
`tmp/dms064-lora-native-sd15.log`,
`tmp/dms064-lora-native-matrix.log`, and
`tmp/dms064-lora-native-20261109-{a,b}/`. The harness bypasses React and
Tauri IPC; the complete owner desktop walkthrough was not separately confirmed
before closure. The numeric changes
establish an adapter effect, not prompt adherence or coherent edits: the
inspected SD 1.5 eye/glasses outputs still show imperfect details. These
single-prompt, single-seed comparisons do not establish compatibility or quality
for every adapter, checkpoint, device or platform. The macOS `make check`
passed with 467 Rust and 375 UI tests, with 45 ignored Rust tests.
