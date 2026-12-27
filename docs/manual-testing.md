# DM Studio — Manual Testing Runbook

> Canonical runbook for manual verification before commit. Automated tests and manual checks prove correctness; DMS-022 configures the Rust and frontend test runners.
>
> **When you add a new feature, CLI flag, UI element, or API route, add a section here in the same commit.**

---

## How to use this file

For every feature area, this file lists:

1. **The exact command(s)** to run
2. **The setup** (env vars, fixtures, preconditions)
3. **What to observe** (log lines, UI state, output fields)
4. **Pass criteria** (concrete, observable conditions)
5. **Fail indicators** (symptoms that mean the feature is broken or a regression has occurred)

The agent writes these for every new runtime-affecting change. The human runs them before commit approval.

Agents test only on the current device's native OS. Do not launch Docker, containers,
VMs, emulators, or remote environments for testing. Other platforms are human manual
verification only; leave their results pending until supplied.

Local model checkpoints, build outputs, generated images, and logs live in the
repository's git-ignored `tmp/` directory for later inspection. Do not commit them.

Set a fresh `DMS_TEST_RUN_ID` (letters, digits, `-`, and `_` only) for the
DMS-028, DMS-014, DMS-039, and DMS-040 native tests to retain results under
`tmp/<run-id>/<test-name>/`. A test refuses an existing namespaced output
directory. Without the variable, DMS-028 overwrites its existing output and
the three app-path tests delete their existing `tmp/dms014-app-path/`,
`tmp/dms039-app-path/`, or `tmp/dms040-app-path/` directories on startup;
preserve earlier results elsewhere first. The FLUX.1 missing-component check
temporarily renames an isolated VAE copy, not the original model file.

---

## Test template (copy this when adding a new section)

```markdown
### <feature name>

**Test command(s)**:
<exact shell command(s) to run>

**Setup** (if any):
<env vars, flags, or preconditions>

**What to observe**:
<exact log lines, UI state, CLI output, or JSON fields to inspect>

**Pass criteria**:
<concrete, observable — not "it should work" but "CLI prints X", "UI shows Y", "log contains Z">

**Fail indicators**:
<symptoms that mean the feature is broken or another feature has regressed>
```

## DMS-090 cancel failed and interrupted downloads (native macOS)

**Test command(s)**: Close the old app, then run `npm run tauri dev`.

**Setup**: Use the existing failed Krea setup job with the stale-plan error.
Keep completed components and any retained partials.

**What to observe**:

1. In Models, My models, the failed Downloads row has both Retry and Cancel.
   Click Cancel; the row and its error disappear without starting a transfer.
2. Completed components remain under Files, and any previously retained partials
   remain available for separate deletion. An interrupted job should offer the
   same actions when one is available; no extra interruption is required just
   to create a fixture.
3. Open the Krea setup, click Check again, review the corrected missing-file
   plan and confirm a new job. Already completed components remain reusable.

**Pass criteria**: The old job can be dismissed without Retry, file deletion,
or weakening the changed-plan guard. A corrected setup can be queued separately.

**Fail indicators**: Missing Cancel, a cancellation error, loss of completed
files or partials, or the obsolete failed row returning after restart.

Native owner verification and commit approval remain pending.

## DMS-088 sequential setup downloads (native macOS)

**Test command(s)**:

```bash
npm run tauri dev
```

**Setup**: Close the previously running app first so this command builds and
runs the fixed Rust backend. Use the normal app-data registry, sufficient free
disk space and a reviewed, licensed multi-file setup with at least two missing
components. Keep existing completed files and retained partials; do not delete
them or download extra multi-GiB copies solely for this check. Credentials and
source access requirements still apply.

**What to observe**:

1. In Models, Retry the affected failed setup job, or review and confirm a
   multi-file setup's dependency download. Let it continue across at least two
   files without selecting Retry between them.
2. Completed files remain available. Valid complete retained transfers are
   verified and saved; the next missing component continues normally. After
   all required files finish, the setup no longer requests those downloads.
3. For a separately reviewed download with a later component still transferring
   or verifying, choose Cancel. Cancelling remains visible until cleanup;
   completed components stay available and only the current partial is removed.
   Cancellation during Saving remains rejected until publication finishes.

**Pass criteria**: The multi-file job completes without false cancellation at
file boundaries. Cancelling a later file works before saving without removing
previously completed components or silently continuing the cancelled job.

**Fail indicators**: `Download cancelled before saving.` without cancellation,
needing Retry after each file, cancellation remaining blocked during a later
file's transfer/verification, deleted completed files, or a cancelled job
continuing to download its remaining components.

**Verification status**: Small local HTTP regression fixtures reproduced the
failure before the fix and pass afterward, including cache and complete-partial
reuse. The owner confirmed the native multi-file Retry walkthrough passed on
2026-11-30; later-file cancellation was not separately confirmed.

## DMS-085 exact pinned local component reuse (groundwork)

**Test command(s)**: `npm run tauri dev`

**Setup**: Obtain the exact FLUX.1 schnell T5-XXL file listed by its setup,
and keep a disposable copy under `tmp/`. The matching file is approximately
9.8 GB. Do not remove or alter an existing managed copy.

**What to observe**: Import the disposable file in place, then inspect the
FLUX.1 schnell setup's dependency plan. Rename the disposable copy and inspect
the plan again; restore it afterwards.

**Pass criteria**: The exact file is cached even if its architecture is
unrecognized, but it does not become a standalone checkpoint. With no other
matching copy, the plan offers the missing component after the rename.

**Fail indicators**: An unrelated same-sized file is marked cached, the
unrecognized file is offered as a standalone model, or a missing file is still
shown as cached. Generation must also reject content changed after import.

**Verification status**: Pending owner walkthrough. MOSS Base and SFT now
include a pinned tokenizer requirement.

## DMS-085 MOSS Base and SFT app path

**Test command(s)**:

```bash
DMS_MOSS_REFERENCE="$PWD/tmp/dms085-reference" \
DMS_SD_BRIDGE="$PWD/target/native/bin/libdmstudio-sdcpp-bridge.dylib" \
cargo test -p dmstudio --lib moss_setups_import_generate_and_rerun_through_the_app -- --ignored --nocapture

DMS_MOSS_REFERENCE="$PWD/tmp/dms085-reference" \
cargo test -p dmstudio --lib moss_setup_downloads_only_the_missing_pinned_tokenizer -- --ignored --nocapture
```

**Setup**: Run `make native`; place the pinned Base and SFT Q4_K diffusion
files, Qwen3.5 9B Q4_K_M encoder, FLUX.2 VAE and tokenizer under
`tmp/dms085-reference/` with the names used by the test. The test imports in
place rather than copying the multi-gigabyte weights.

**What to observe**: Each setup reuses its exact pinned files, generates a
512x512 image at 20 steps and CFG 3, saves it in Gallery, and reconstructs its
settings and component identities for re-run.
The second check imports only the Base diffusion file, LLM and VAE, verifies
approval and downloads the tokenizer from its pinned source.

**Pass criteria**: Both images show the requested red kite over a lake;
metadata includes the four component checksums, flow shift 5 and seed 42;
the re-run is ready without replacement or warnings. The download check
registers exactly the pinned tokenizer and reports the Base setup ready.

**Fail indicators**: A pinned component is treated as missing, generation
fails, output is unrelated, or Gallery loses a component or setting.

**Verification status**: The app path passed on the native macOS baseline; it
bypasses the Tauri IPC and React UI. The tokenizer download helper passed
against the live source; it does not exercise the download-job queue or UI.
A separate isolated native-app MCP call confirmed the same single-tokenizer
plan, completed its download job and made the setup ready. Full downloads and
owner walkthroughs, parity and measured fit guidance remain pending.

## DMS-085 MOSS and Krea Turbo editing

**Test command(s)**: On an Apple silicon Mac, run `npm run tauri dev` from
the repository root with the Metal image engine available.

**Setup**: Use the bundled MOSS-Image Base, MOSS-Image SFT and Krea 2 Turbo
setups. Check their
Capabilities before downloading: Image-to-image and Inpainting should both
show Supported. Download or import the exact pinned stacks and use an opaque
512×512 source PNG.

**What to observe**: In Create, pick each setup, enter a prompt describing a
change, select the source and set Strength to 0.75. Generate at seed 42, then
repeat with a visibly different source. Restore the first source, paint half
the image, set feather to 0 and generate again. In Gallery, re-run the masked
image and verify Create restores the source, strength and mask.

**Pass criteria**: The two sources produce different images at the same seed
and settings. In the masked result, the unpainted half matches the original
source and the painted half changes. The re-run retains both inputs.

**Fail indicators**: Generate falls back to text-to-image, the mask changes
unpainted pixels, or Gallery silently drops either recorded input. Prompt
accuracy varies and is evaluated separately from input preservation. Krea 2
Turbo is not a dedicated inpainting model: expect visible seams at the mask
edge, and use its defaults (8 steps, CFG 1, flow shift 1.15) — settings
carried over from MOSS (20+ steps, CFG 3, shift 5) badly distort the painted
area. For quality masked edits, use SDXL Inpainting 0.1.

Repeat the unmasked source check with the pinned Qwen-Image 2.1 Turbo text
setup. It should expose Strength, retain RGBA output, and restore the source
and strength on re-run. Inpainting stays unavailable. The separate Turbo Edit
setup should still require a strengthless reference.

## DMS-085 MOSS image-to-image investigation

**Test command(s)** (native macOS, repository root):

```bash
DMS_MOSS_REFERENCE="$PWD/tmp/dms085-reference" \
DMS_085_SOURCE="$PWD/tmp/dms085-moss-app-1795974502767783000/data/outputs/gen-1a2286c3306-1.png" \
DMS_SD_BRIDGE="$PWD/target/native/bin/libdmstudio-sdcpp-bridge.dylib" \
cargo test -p dmstudio-inference-worker --test native_smoke \
  investigates_moss_image_to_image_through_the_worker -- --ignored --nocapture
```

**Setup**: Build the native bridge and obtain both pinned MOSS stacks. Use
an opaque 512x512 PNG showing a red kite over a lake as the source.

**What to observe**: For Base and SFT, the worker compares two sources at
strength 0.75 with identical settings, then generates with a zero-feather
half-mask on the original source. It prints the mean RGB changes.

**Pass criteria**: Changing the source changes the output by more than five
RGB levels on average. The masked output preserves every unpainted pixel
and changes the painted half by more than five RGB levels on average.

**Fail indicators**: The worker rejects the input, fails to generate, loses
the component stack, or produces invalid output.

**Verification status**: Worker runs at strengths 0.6 and 0.75 completed on
native macOS, but their kites remained predominantly red. A separate CLI run
at 0.75 produced a predominantly blue kite; the different worker result does
not establish reliable recoloring.
The CLI default uses a different RNG; repeating it with `--rng cpu` produced
pixel-identical RGB to the worker. This is not the independent parity gate.
The later controlled comparisons passed for Base and SFT on Apple silicon.

## DMS-085 MOSS SFT LoRA investigation

**Test command(s)** (native macOS, repository root):

```bash
DMS_MOSS_REFERENCE="$PWD/tmp/dms085-reference" \
DMS_SD_BRIDGE="$PWD/target/native/bin/libdmstudio-sdcpp-bridge.dylib" \
cargo test -p dmstudio-inference-worker --test native_smoke \
  investigates_moss_sft_lora_through_the_worker -- --ignored --nocapture
```

**Setup**: Build the native bridge and obtain the pinned MOSS SFT stack. Place
the Apache-2.0 `MOSS-Image-Anime-LoRA-ComfyUI.safetensors` from
`axiomofmind/Moss-image-anime-lora` revision
`38fa56fa567b70412828ac67c050a4c2c1a5c40a` at
`tmp/dms085-reference/moss-anime-comfy.safetensors`. Its SHA-256 must be
`6661f88183757c7be9044578d3907335d6abe83a736995bd502b78db2c5b83cf`.

**What to observe**: The worker produces baseline and LoRA outputs using the
same astronaut prompt and seed. Compare the images.

**Pass criteria**: The test completes with progress, and the LoRA output
differs from the baseline. The result should depict an anime-style astronaut.

**Fail indicators**: The adapter fails to load, is rejected by the bridge,
generation fails, or the two outputs are identical.

**Verification status**: The worker produced a recognizable LoRA output that
differed from its same-seed baseline. The pinned CLI reported applying all
504 tensors. This was not a desktop-path test or general compatibility
validation; see the separate desktop-path check below.

## DMS-085 MOSS LoRAs in Create and Gallery

**Test command(s)** (native macOS, repository root):

```bash
npm run tauri dev
```

For the isolated desktop-core test, use a unique test run ID:

```bash
DMS_TEST_RUN_ID="moss-lora-$(date +%Y%m%d-%H%M%S)" \
DMS_MOSS_REFERENCE="$PWD/tmp/dms085-reference" \
cargo test -p dmstudio --lib lora_generates_and_reruns_through_the_app -- \
  --ignored --nocapture --test-threads=1
```

**Setup**: Build the native bridge with `make native`. Make MOSS Base and
SFT ready using their pinned component stacks. Import the MOSS anime LoRA
identified in the preceding section, keeping its original location to avoid
another model-file copy. The isolated test checks for at least 5 GiB free disk
and 15% free system memory and imports all model files in place.

**What to observe**: For each MOSS setup, create a baseline at seed 42, then
use the same settings and prompt with the adapter selected in Create's
Advanced controls at weight 1. The recorded native test used
`moss_seinen_style, an anime illustration of an astronaut standing on a hill beneath a starry sky`.
The adapter row shows `(compatibility unknown)`; generate without any
confirmation, then inspect the output in Gallery and re-run it.

For a creator-aligned style check, the [pinned model card](https://huggingface.co/axiomofmind/Moss-image-anime-lora/blob/38fa56fa567b70412828ac67c050a4c2c1a5c40a/README.md)
recommends SFT, 50 steps, CFG 3, weight 1 and typically 1024x1024, with natural
`anime character` wording. The trigger is optional; the preferred configuration
omits it. Photographic food-only prompts are not covered by the recorded style
evidence.

**Pass criteria**: Both setups produce recognizable images; the LoRA changes
the result compared with the same-seed baseline. Generate stays enabled with only the
`(compatibility unknown)` note and no confirmation checkbox. Gallery records
the adapter and weight; re-running retains them. Krea/Qwen LoRAs remain disabled.
The isolated test also checks repeated baseline variation, adapter influence,
the Gallery index, recorded settings and a source-bound re-run for each setup.

**Fail indicators**: The adapter is silently ignored, confirmation is
skipped, a known family mismatch is accepted, generation fails, the output is
unrecognizable, or Gallery loses or changes the recorded selection.

**Verification status**: Both variants passed the native M3 Max desktop-core
test with the listed adapter. Repeated baselines and Gallery re-runs were
pixel-identical; mean absolute RGB differences with the adapter were 44.088
for Base and 40.817 for SFT. The outputs show recognizable astronauts.
Evidence is under `tmp/moss-lora-20261201-231854/`. This does not exercise
Tauri IPC or React or establish compatibility with other adapters. On
2026-12-02 the owner generated MOSS Base ramen images with and without the
adapter at defaults. Both completed; the same-seed images visibly differ and
the LoRA metadata records weight 1, but both look photographic. Anime-style
quality and the complete desktop walkthrough remain pending.

## DMS-085 Qwen 2.1 Turbo reference-image investigation

**Test command(s)** (native macOS, repository root):

```bash
mkdir -p tmp/dms085-qwen21-reference-edit
tmp/dms039/sdcli-build/bin/sd-cli \
  --diffusion-model "$PWD/tmp/dms085-reference/qwen21-turbo-q4.gguf" \
  --vae "$PWD/tmp/dms085-reference/qwen21-vae.safetensors" \
  --llm "$PWD/tmp/dms085-reference/qwen3vl-8b-q4.gguf" \
  --llm_vision "$PWD/tmp/dms085-reference/qwen3vl-8b-mmproj-f16.gguf" \
  -r "$PWD/tmp/dms085-moss-app-1795974502767783000/data/outputs/gen-1a2286c3306-1.png" \
  -p 'Change the red kite to a blue kite, preserving the landscape and composition.' \
  --cfg-scale 1 --sampling-method euler --scheduler flux \
  --sigmas qwen-image-2.1-turbo --steps 8 --seed 42 --offload-to-cpu \
  -H 512 -W 512 -v -o "$PWD/tmp/dms085-qwen21-reference-edit/output.png"
```

**Setup**: Use a native CLI built from the pinned runtime and the documented
Qwen 2.1 Turbo files, including its Qwen3-VL vision encoder. The input is an
opaque 512x512 image of a red kite over a lake; replace the example path if
using another source.

**What to observe**: The CLI produces an image with a blue kite and a lake
scene. Compare the result with the input; neither pixel identity nor exact
composition preservation is implied.

**Pass criteria**: The CLI completes and produces a valid image showing the
requested blue kite while retaining a lake scene.

**Fail indicators**: The runtime cannot load the vision encoder or reference
image, fails to generate, or produces an image without the requested change.

**Verification status**: The retained native CLI result passed this bounded
check. The same edit subsequently passed through the separately negotiated
native worker/bridge path and visibly changed the kite to blue. This
reference-image API is distinct from DM Studio's initial-image editing path.

## DMS-085 catalog file download dialogs

**Test command(s)** (from the repository root):

```bash
npm run tauri dev
```

**Setup**: Open a Hugging Face model page from search or a file in My models;
use an authorized token if the model is gated. Repeat with a CivitAI model.

**What to observe**:

1. In Files, **Download selected files** sits beside **Check compatibility**
   (or **Check again**) and is disabled until a downloadable file is selected.
2. Select a file and click **Download selected files**. A dialog shows selected
   filenames, sizes, license or creator permissions, compatibility warnings
   and pinned source information. Focus starts on **Cancel**.
3. **Add 1 file to queue** is disabled until the acknowledgement is checked.
   Check it, then use **Cancel** or Escape: no download is queued. Reopen:
   acknowledgement is unchecked and the file selection is preserved.
4. Acknowledge and confirm. The dialog closes and the existing queue toast
   appears; My models > Downloads shows the queued file. The download button
   is disabled while queuing. Multi-file selection still queues each file;
   failed files remain selected for a fresh review and retry.
5. On a narrow window, confirm the header actions remain usable and long lists
   scroll within the dialog.

**Pass criteria**: Both providers use the header action and review dialog;
only explicit acknowledgement and confirmation enqueue selected files.

**Fail indicators**: An inline confirmation remains, Cancel starts a download,
acknowledgement survives reopening, or access restrictions can be bypassed.

**Verification status**: Automated regressions pass; the owner confirmed this
workflow passed on 2026-12-01.

## DMS-085 delete setup files

**Test command(s)** (from the repository root):

```bash
npm run tauri dev
```

**Setup**: Use a downloaded setup that shares at least one file with another
downloaded setup, such as Qwen-Image 2.1 and Qwen-Image 2.1 Edit. Note the free
disk space first.

**What to observe**:

1. In Models > Setups, open Qwen-Image 2.1 Edit. Under Required files, click
   **Delete setup files**. Nothing is deleted yet. A modal dialog opens with
   focus on **Keep files**; Escape closes it. It lists the
   files only this setup uses (the vision encoder) and the space they free.
   It names Qwen-Image 2.1 as a setup that shares the other files.
   **Also delete shared files** is unchecked.
2. Click **Keep files**: nothing changes. Open the confirmation again and click
   **Delete files**. A toast reports the files deleted and space freed. The
   setup shows the vision encoder as needing download, and Qwen-Image 2.1
   stays ready.
3. Open Qwen-Image 2.1, click **Delete setup files**, select **Also delete
   shared files**, and confirm. The space freed increases, all its files leave
   My models, and free disk space grows accordingly.
4. Start any download, then open a ready setup: **Delete setup files** is
   disabled with an explanation until the download finishes.
5. For a setup whose file was imported from its original location, confirm the
   file is only removed from the list and still exists on disk.
6. In My models, open a downloaded file's details and click **Delete file**.
   The confirmation opens in the same kind of dialog (focus on **Keep file**,
   Escape cancels) instead of expanding inside the details panel.
7. In the Required files heading, **Check again**, **Delete setup files** and,
   for a setup that needs files, **Download setup files** sit side by side.
   **Download setup files** opens a dialog listing the files to download, their
   sizes and the license; **Add to download queue** stays disabled until the
   review checkbox is selected, and **Cancel** closes it without queuing.

**Verification status**: Automated regressions pass; the owner confirmed this
workflow passed on 2026-12-01.

## DMS-085 Models action recommended-settings prefill

**Test command(s)** (from the repository root):

```bash
npm run tauri dev
```

**Setup**: Use ready Qwen-Image 2.1 Base and Turbo setups and a ready model
with Flow shift, such as MOSS. No generation is required for this check.

**What to observe**:

1. In Create, select MOSS, enter a distinctive prompt and negative prompt, set
   a fixed seed, and change Flow shift and Scheduler from their defaults.
   In Models > Setups, select Qwen-Image 2.1 and click **Create with this model**.
   The controls use that setup's recommended width, height, steps, CFG, sampler
   and scheduler. Flow shift is absent, and no stale Flow shift/Scheduler
   correction warning appears. Prompt, negative prompt and fixed seed remain.
2. Change Steps in Create. Navigate to Models and return using the sidebar's
   Create tab: the edit remains. Return to Models and click **Create with this
   model** for the same Qwen setup: Steps returns to its recommendation.
3. Use the same Models action for Qwen-Image 2.1 Turbo. Its recommended fixed
   8-step sigma schedule is shown and Steps is disabled. Use the action for
   Base again: the Turbo schedule disappears and Steps becomes editable.
4. Choose a source image in Create, then invoke **Create with this model** for
   the corresponding Qwen edit setup. The source remains, reference editing
   does not expose strength, and no new job is queued automatically.
5. In Create's Model dropdown, switch models after editing settings: the edits
   are retained, with correction warnings for unsupported values. Re-run a
   saved Gallery image and select a history card: saved settings and seed,
   not model defaults, populate the form subject to existing checks.
6. Open Help > Inference controls > Create workspace. It distinguishes Models
   actions from the dropdown and ordinary tab navigation.

**Pass criteria**: Each explicit Models action loads the target's full defaults,
even for the same model. Prompts, seed and source inputs remain; incompatible
inputs stay visibly blocked. Tab navigation, dropdown edits and saved re-runs
are not reset, and nothing generates without clicking Generate.

**Fail indicators**: Stale Flow shift/Scheduler warnings after the Models
action, a leaked Turbo sigma schedule on Base, ignored repeated actions, lost
inputs, automatic generation, or overwritten dropdown/re-run settings.

**Verification status**: The owner confirmed the walkthrough passed on
2026-12-01.

## DMS-085 Qwen 2.1 reference-edit app path

**Test command(s)** (native Apple silicon macOS, repository root):

```bash
make native
DMS_QWEN21_REFERENCE="$PWD/tmp/dms085-reference" \
DMS_QWEN21_EDIT_SOURCE="$PWD/tmp/dms085-moss-app-1795974502767783000/data/outputs/gen-1a2286c3306-1.png" \
  cargo test -p dmstudio --lib qwen_21_reference_edits_generate_and_rerun_through_the_app -- --ignored --nocapture
npm run tauri dev
```

**Setup**: Review the Qwen 2.1 research-only license and each companion's
terms. The automated test expects the pinned Base, Turbo, Qwen3-VL text and
vision encoders, and VAE under `tmp/dms085-reference/`; it imports them in
place into isolated test data, not the user's app data. The example source is
an opaque red-kite PNG; replace the path with an equivalent local file if
needed. In the app, use Models > Setups to review and download or match the
files for Qwen-Image 2.1 Edit and Turbo Edit. Existing exact-match text
components are reused; the vision encoder is additional.

**What to observe**: Run each edit setup in Create with the opaque red-kite
source and prompt `Change the red kite to a blue kite, preserving the landscape
and composition.` Generate is disabled until a source is chosen and checked.
There is no strength or mask control. Inspect the result, then in Gallery open
its details and larger preview and try both Re-run with these settings and
Re-run from this image. Re-run the first through Create; verify the source
thumbnail, settings and reference survive. In a separate selection, create a
mask with a supported inpainting setup and switch to an edit setup: generation
stays blocked until Remove mask is selected.

**Pass criteria**: Both setups finish and show a blue kite with the lake scene,
the Gallery identifies the used reference without a strength and previews it,
and the re-runs retain or replace the reference as selected. Missing or changed
references and selected LoRAs block generation rather than being dropped.
The automated test produces two initial outputs and a Turbo re-run; each records
version 9 and its source checksum, and both saved re-run checks are ready. Visually inspect its printed
output paths; a successful PNG alone does not establish a correct edit.

**Fail indicators**: A setup is unexpectedly unavailable after its pinned
files are present, generation succeeds without a source or with a mask/LoRA,
the requested change is absent, Gallery reports no reference, or re-running
silently becomes text-to-image.

**Verification status**: Both native desktop-core paths passed on the M3 Max;
both printed outputs visibly changed the red kite to blue. The owner confirmed
the desktop walkthrough passed on 2026-12-01. These examples do not establish
parity or general edit quality.

## DMS-085 transparent Gallery thumbnails (groundwork)

**Test command(s)** (native macOS, repository root):

```bash
npm run tauri dev
```

**Setup**: In Settings, find the output folder. Copy a disposable PNG with
transparent and partially transparent regions into that folder under a new
filename. Keep the original outside the output folder.

**What to observe**: Open Gallery and select **Sync folder**. Find the copied
image, compare its thumbnail with its full-size view, and restart the app.
Both views should retain the transparent and partially transparent areas after
the restart. Check an existing opaque output as well. Delete only the
disposable copy when finished.

**Pass criteria**: Transparency is visible in both views; opaque images still
display normally. The original source file is untouched.

**Fail indicators**: A solid opaque background replaces transparent pixels,
the thumbnail is broken, or existing opaque images no longer display.

**Verification status**: Pending owner walkthrough. This does not establish
native generation support for any new family.

## DMS-085 Qwen setup desktop-core paths

**Test command(s)** (native macOS, repository root):

```bash
DMS_QWEN_REFERENCE="$PWD/tmp/dms085-reference" \
DMS_SD_BRIDGE="$PWD/target/native/bin/libdmstudio-sdcpp-bridge.dylib" \
cargo test -p dmstudio --lib original_qwen_setup_imports_generates_and_reruns_through_the_app -- --ignored --nocapture

DMS_QWEN21_REFERENCE="$PWD/tmp/dms085-reference" \
DMS_SD_BRIDGE="$PWD/target/native/bin/libdmstudio-sdcpp-bridge.dylib" \
cargo test -p dmstudio --lib qwen_21_setup_imports_generates_and_reruns_through_the_app -- --ignored --nocapture

DMS_QWEN21_REFERENCE="$PWD/tmp/dms085-reference" \
DMS_SD_BRIDGE="$PWD/target/native/bin/libdmstudio-sdcpp-bridge.dylib" \
cargo test -p dmstudio --lib qwen_21_turbo_setup_imports_generates_and_reruns_through_the_app -- --ignored --nocapture
```

**Setup**: Run `make native`. Place the exact pinned diffusion, encoder and VAE
files named in `model_families_app_path.rs` under `tmp/dms085-reference/`.
Review all licenses; Qwen 2.1 is limited to non-commercial research and
evaluation. Files are imported in place rather than copied.

**What to observe**: Each setup becomes ready, queues a 512x512 generation
and records its exact component identities and settings in a Gallery PNG.
The 2.1 outputs preserve alpha; Turbo records and reconstructs its fixed
eight-step sigma schedule.

**Pass criteria**: Each command runs one test and passes; Gallery re-run is
ready with the recorded settings and seed. Inspect outputs for the requested
kite. Turbo's recorded sample showed a kite without the requested lake.

**Fail indicators**: Missing pinned files, generation failure, lost alpha or
component identity, altered Turbo schedule, or an incompatible re-run.

**Verification status**: Passed on native macOS desktop-core. A separate
isolated native-app MCP re-run of Turbo preserved the recorded settings and
non-opaque alpha. React, broader download and MCP coverage, fit, parity and
the owner walkthrough remain pending.

## DMS-085 Qwen-Image 2.1 worker and alpha smoke

**Test command(s)** (native macOS, repository root):

```bash
DMS_QWEN21_REFERENCE="$PWD/tmp/dms085-reference" \
DMS_SD_BRIDGE="$PWD/target/native/bin/libdmstudio-sdcpp-bridge.dylib" \
cargo test -p dmstudio-inference-worker --test native_smoke \
  generates_qwen_image_21_through_extended_component_worker -- --ignored --nocapture
```

**Setup**: Build the native bridge with `make native`. Keep the verified
Qwen-Image 2.1 diffusion model, Qwen3-VL 8B text encoder, and Qwen-Image 2.1
VAE under `tmp/dms085-reference/`.

**What to observe**: The test runs one 512x512 Qwen-Image 2.1 request through
the worker and native bridge, using the `flux` scheduler, then inspects the
worker's raw RGBA PAM output and progress.

**Pass criteria**: The test succeeds; the worker output contains a 512x512
four-channel RGBA image, the worker reports sampling progress, and the resident
model lists the LLM text encoder component.

**Fail indicators**: The worker rejects the component set or scheduler, the
generation fails, progress is missing, or the worker output is not four-channel
RGBA. The desktop app converts this raw output to a stored PNG; this test does
not verify that app conversion. This is worker and native-bridge evidence, not
the complete DM Studio app path, parity, or a hardware-fit guarantee.

## DMS-085 original Qwen-Image worker smoke

**Test command(s)** (native macOS, repository root):

```bash
DMS_QWEN_REFERENCE="$PWD/tmp/dms085-reference" \
DMS_SD_BRIDGE="$PWD/target/native/bin/libdmstudio-sdcpp-bridge.dylib" \
cargo test -p dmstudio-inference-worker --test native_smoke \
  generates_original_qwen_image_through_extended_component_worker -- --ignored --nocapture
```

**Setup**: Build the native bridge with `make native`. Keep the verified
original Qwen-Image Q4_K_M diffusion model, Qwen2.5-VL 7B Q4_K_M encoder, and
Qwen-Image VAE under `tmp/dms085-reference/`.

**What to observe**: The test runs one 512x512 request through the supervisor,
worker, and native bridge with Euler sampling, CFG 2.5, flow shift 3, 20 steps,
and seed 42. It checks the worker's RGB PPM output, sampling progress, and
resident LLM component.

**Pass criteria**: The test succeeds and emits a valid nonuniform 512x512 RGB
image with sampling progress and a resident LLM component.

**Fail indicators**: The worker rejects the component set or sampling options,
generation fails, progress is missing, or the output is invalid. This is worker
and native-bridge evidence only; it does not verify desktop app conversion,
output parity, or hardware fit.

**Verification status**: Passed on native macOS; this does not establish stable
family support or verify the desktop app path, parity, or hardware fit.

## DMS-085 Krea setup desktop-core paths and access

**Test command(s)** (native macOS, repository root):

```bash
DMS_085_REFERENCE="$PWD/tmp/dms085-reference" \
DMS_KREA_REFERENCE="$PWD/tmp/dms085-reference" \
DMS_SD_BRIDGE="$PWD/target/native/bin/libdmstudio-sdcpp-bridge.dylib" \
cargo test -p dmstudio --lib krea_ -- --ignored --nocapture --test-threads=1

npm run tauri dev
```

**Setup**: Run `make native`. Place the exact pinned Krea Raw and Turbo GGUFs,
Qwen3-VL 4B encoder, and Wan 2.1 VAE named in `model_families_app_path.rs`
under `tmp/dms085-reference/`. Review the Krea 2 Community License and
deployment requirements and accept the corresponding official model's
Hugging Face access terms before use.

**What to observe**: The native checks import files in place, generate Raw
and Turbo images and inspect Gallery metadata and re-run settings. In the app,
inspect each setup's missing-file plan without an authorized token. Click
**Accept Krea 2 Community License and request access** beside the explanation
above the License table; it opens the matching official Krea model page in
the browser. Click **Manage access in Settings**, save an authorized token,
return and click **Check again**. Review the license and confirm before
queueing a download; do not download another large copy merely for this test.

**Pass criteria**: Both native tests pass and preserve three component
identities and the variant-specific settings. Without gated access, the plan
explains the affected official model without repeating token/acceptance
instructions and cannot be confirmed. The single license
button opens the selected variant's official page (Raw: `krea/Krea-2-Raw`,
Turbo: `krea/Krea-2-Turbo`), and Settings opens from the setup. Ungated setups
show no license-page button. The License table has no Accept CTA. Access and
Settings buttons share a row when space permits and wrap on narrow screens.
With access, Check again removes both access buttons and the blocked message.
The confirmation panel has space above it, shows concise Krea use/deployment
and companion-license restrictions without acceptance/token instructions,
and requires explicit download confirmation.

**Fail indicators**: An unauthorized setup can be queued, a failed access
check is hidden, the wrong variant is checked, or output/re-run loses a
component or setting.

**Verification status**: Both desktop-core checks passed on native macOS;
the authorized live access/UI walkthrough remains pending. The access guard
has focused mocked tests. The desktop-core tests bypass Tauri IPC and React.

**Encoder HTTP 404 correction (2026-11-30)**: Close the old development app,
run `npm run tauri dev`, open Krea 2 Turbo and click **Check again**.
The encoder source must name `Qwen3VL-4B-Instruct-Q4_K_M.gguf` (not
`Qwen3-VL-4B-Instruct-Q4_K_M.gguf`). Review the updated missing-file plan,
check the download confirmation and queue it as a new job, rather than
retrying the failed job's stale approved plan. Already completed components
must show as cached and must not be downloaded again. Pass when the encoder
downloads without HTTP 404 and the setup becomes ready; failure includes a
wrong filename, repeated completed-component downloads or a checksum error.
Owner verification of this correction remains pending.

### DMS-091 Setups tab, sorting and page-only bookmarks

**Test command(s)**: Close the development app, then run `npm run tauri dev`
from the repository root.

**Setup**: Keep existing app data with several downloaded or imported files,
at least one custom setup and, if available, a setup bookmark from earlier.

**What to observe**: Models shows My models, Setups, Find a model and
Bookmarks. My models lists Downloads and Files only; Import files… and Import
folder… sit left, Sort by and Refresh right. Change Sort by through each option
and confirm the order. Setups lists all setups with New setup left and Sort by
and Refresh right; try each sort. Open a setup: no bookmark star appears on its
row or details. Switch tabs and back: sort choices are kept. In Bookmarks, an
earlier setup bookmark can still be removed. The setup link beneath Create's
model selector opens the setup in Setups. In a setup's Required files, click a
file on this device: the My models tab becomes selected with that file's page
open, its row highlighted and scrolled into view even in a long list, and
closing the page focuses the My models tab.

Scroll long lists in each Models subtab. The subtabs, toolbar/search controls
and introductory text must stay in place while only the rows scroll. Files,
Downloads and All setups headings stay pinned above their respective rows.
Scroll the right-hand details separately, resize the window, and verify that
search filters still open and that a setup file link reveals its selected row
without moving the header.

**Pass criteria**: Each list follows the chosen sort, toolbars show only their
tab's actions, setups have no stars, required-file links switch to My models and reveal the highlighted row,
headers remain visible while lists scroll, and imports, refresh and new-setup
flows still work.

**Fail indicators**: Setups appearing in My models, a sort leaving the list
unchanged or misordered, missing toolbar actions, a setup star, a file page
opened while Setups stays selected, scrolling headers, clipped search filters,
unreachable rows, or an earlier setup bookmark that cannot be removed.

### Setup description prompt guidance

**Test command(s)**: Close the development app, then run `npm run tauri dev`
from the repository root.

**Setup**: Open Models → Setups. Keep setup rows available for all bundled
families.

**What to observe**: Open each bundled setup and read its Description. Every
description includes a `Prompt tip:` tailored to that setup. Check that the
MOSS tips say anime-character wording is natural and the trigger is optional;
sticker and pixel-art tips name their style wording; Qwen edit tips say to
describe the change and what should stay unchanged; and inpainting guidance
mentions the masked area. Unlisted catalog recipes show the general prompt tip;
saved custom setups retain their own description.
Sample prompts and generation defaults remain unchanged. Beneath the
description, check the Capabilities table. The Supported column should line up
even when explanations wrap. Qwen edit setups should distinguish reference
editing from text-to-image; an inpainting-only checkpoint should require an
image and mask; MOSS should show LoRA Supported while Krea and Qwen show it Not
supported; and Qwen-Image 2.1 text-to-image setups should mention transparent
output. Rows are identical before and after downloading the setup's files:
readiness (missing files, image engine) is shown separately. On non-Metal
platforms, supported image-to-image and inpainting rows add a Not available on
this device note instead of changing. Check a saved custom setup too.

**Pass criteria**: Every bundled setup description contains relevant, usable
prompt guidance without claiming guaranteed output quality or changing its
generation defaults. Capability rows match the selected setup, are shown
before download, and do not change with file or engine readiness.

**Fail indicators**: A bundled setup lacks a prompt tip, tips are mismatched to
the setup, the MOSS trigger is presented as mandatory, or its defaults or sample
prompts change. Capabilities are missing or misreported, show Needs setup or
Not verified, or change after downloading files. Follow the capability-specific walkthrough below
for caching, invalidation and dedicated-checkpoint cases.

### DMS-092 setup capabilities and cache

**Test command(s)**: From the repository root, close any old development app
and run `npm run tauri dev`. For request-count evidence, inspect the Tauri
`get_generation_options` invoke traffic in the development WebView tools.

**Setup**: Use bundled and saved custom setups. Keep at least one ready
SD 1.5/SDXL setup, one incomplete setup and SDXL Inpainting 0.1 visible.
Do not delete valuable model bytes: use disposable files for removal tests.
The installed-engine and Apple silicon/Metal cases require the corresponding
native device; leave unavailable-device cases pending, not simulated.

**What to observe**:

1. Open a bundled setup whose files are not downloaded: every row is Supported
   or Not supported, never Needs setup or Not verified. Download its files (or
   open a ready one) and confirm the rows are unchanged; missing files or a
   missing engine appear only in the setup's readiness message.
2. Open SDXL Inpainting 0.1, before or after download. Text-to-image and
   unmasked image-to-image are Not supported because it requires a source and
   mask. Inpainting and LoRA are Supported; on Windows they add a Not available
   on this device note with the Apple silicon/Metal explanation. Its Create action and sample
   prompts remain visible but disabled with the device explanation; clicking a
   disabled prompt does not open Create. On a supported Mac with the checkpoint
   ready and engine installed, inpainting and LoRA have no device note and the sample
   prompt opens Create with its text prefilled, without starting a job.
3. Check an incomplete MOSS or Krea 2 Turbo setup: image-to-image and
   inpainting remain Supported for the pinned stack. Qwen-Image 2.1 Turbo's
   text setup shows image-to-image Supported but inpainting and LoRA Not
   supported. Krea Raw and the other Qwen text setups show all three Not
   supported.
   Qwen-Image 2.1 text setups and their custom clones show transparent output.
4. Open Setups and wait for the saved rows. Before selecting a setup, confirm
   the list loads without a `get_generation_options` request. Select a setup:
   its detail should show Loading capabilities… while the first request runs,
   without blocking or removing the saved list. Close and reopen the same or
   another setup; cached capability rows should appear without another
   request. Create may make its own generation-options request.
5. Switch away from DM Studio and return focus while a setup remains open.
   The existing capability snapshot should remain and no new
   `get_generation_options` request should occur. Click Check again or the
   Setups toolbar's Refresh and confirm the snapshot is fetched again. Import a
   disposable compatible file, complete a download, remove a disposable
   registered file, and save/edit/clone/delete a custom setup. Revisit affected
   details: current file and setup revisions must be reflected without
   restarting. A same-size edit may still appear present in the preview, but
   generation must reject its changed checksum before loading the file.
6. If a capability fetch fails, it must show an error with Retry capabilities,
   not the previous success. In Help, search for Setup capabilities and read
   the four statuses, dedicated-checkpoint platform boundary and in-memory
   refresh behavior.

**Pass criteria**: Statuses match actual workflow/platform/prerequisites;
the saved setup list loads independently of capability work; the first detail
visit loads capabilities, unchanged revisits reuse one snapshot, and focus
alone does not refresh it. Mutations and explicit refreshes replace it; no old
response restores stale capabilities. Generation rejects changed file bytes
even when the setup preview only checks file presence and size. Defaults and
supported inference combinations remain unchanged.

**Fail indicators**: A dedicated checkpoint promises ordinary text-to-image;
missing files override an unsupported platform/family; a missing engine shows
Available; the saved setup list waits for capability loading; capabilities
load before a setup detail is opened; every unchanged revisit or window-focus
change repeats capability IPC; changed file bytes pass generation-time
verification; custom revisions retain stale rows; errors display stale success
or have no retry.

### DMS-085 stored recipe revision recovery

**Test command(s)**: Close the development app, then run `npm run tauri dev`
from the repository root.

**Setup**: Keep the existing app-data database and downloads from the failed
Krea attempt. Save an authorized Hugging Face token as before. Do not reset
app data or delete downloaded components.

**What to observe**: In My models → Downloads, cancel the failed Krea 2 Turbo
job. Open Krea 2 Turbo in Setups, click **Check again**, review the updated plan, tick
the download confirmation and queue a fresh job. Completed components must
appear as cached/on this device, and only missing files should download.

**Pass criteria**: The cancelled job disappears, a new job starts without
`Recipe revisions are immutable; the stored content differs.`, and the encoder
uses `Qwen3VL-4B-Instruct-Q4_K_M.gguf` without HTTP 404. Completed files remain
available; on successful download the setup becomes ready.

**Fail indicators**: Another stored-revision conflict, re-downloading a
completed verified component, losing existing files/setups, or a wrong encoder
filename. Retry of an old approved plan must still reject the changed plan.

**Verification status**: Native owner recovery verification is pending. Agent
pre-check on 2026-11-30: a temporary copy of the owner's registry, which
already held revision 1 of Krea 2 Turbo and MOSS-Image Base, registered
revision 2 of all seven updated recipes without conflict. Plans resolved with
existing MOSS components cached. The failed Krea jobs had received 0 bytes, so
no Krea files existed to preserve. The copy was deleted afterwards.

## DMS-085 Krea 2 worker smokes

**Test command(s)** (native macOS, repository root):

```bash
DMS_KREA_REFERENCE="$PWD/tmp/dms085-reference" \
DMS_SD_BRIDGE="$PWD/target/native/bin/libdmstudio-sdcpp-bridge.dylib" \
cargo test -p dmstudio-inference-worker --test native_smoke \
  generates_krea_2_turbo_through_extended_component_worker -- --ignored --nocapture
DMS_KREA_REFERENCE="$PWD/tmp/dms085-reference" \
DMS_SD_BRIDGE="$PWD/target/native/bin/libdmstudio-sdcpp-bridge.dylib" \
cargo test -p dmstudio-inference-worker --test native_smoke \
  generates_krea_2_turbo_at_eight_steps_without_cfg -- --ignored --nocapture
DMS_KREA_REFERENCE="$PWD/tmp/dms085-reference" \
DMS_SD_BRIDGE="$PWD/target/native/bin/libdmstudio-sdcpp-bridge.dylib" \
cargo test -p dmstudio-inference-worker --test native_smoke \
  generates_krea_2_raw_at_reference_step_and_guidance_settings -- --ignored --nocapture
```

**Setup**: Build the native bridge with `make native`. Use the verified Krea 2
Turbo and Raw Q4_K_M diffusion models, Qwen3-VL 4B Q4_K_M encoder, and Wan 2.1 VAE
under `tmp/dms085-reference/`; confirm applicable Krea license/access
requirements before obtaining model files.

**What to observe**: The test runs a 512x512, 20-step request through the
supervisor, worker, and native bridge with seed 42 and runtime-default sampling.
The second runs eight Turbo Euler/discrete steps, CFG 1, and flow shift 1.15; the
pinned runtime uses CFG 1 for the prompt-conditioned, no-guidance path rather
than the official example's CFG 0. The third uses Raw with 52 Euler/discrete
steps, CFG 3.5 and flow shift 1.15. All check RGB PPM output, sampling progress,
and resident LLM.

**Pass criteria**: The test succeeds and emits a valid nonuniform 512x512 RGB
image with sampling progress and a resident LLM component. Inspect the
eight-step and Raw outputs for the requested cat and "Krea 2" sign.

**Fail indicators**: The worker rejects the component set, generation fails,
progress is missing, or the output is invalid. This is worker and native-bridge
evidence only; it does not verify desktop app conversion, output parity, or
hardware fit.

**Verification status**: Passed on native macOS; this does not establish stable
family support or verify the desktop app path, parity, or hardware fit.

## DMS-086 reusable setups and model search categories (native macOS)

**Test command(s)** (repository root):

```bash
npm run tauri dev
```

**Setup**: Use the native macOS device; back up app data before the schema-18
upgrade if a downgrade may be needed. Have a supported complete checkpoint,
and optionally the existing FLUX.1 schnell files and one of the bundled
LoRA-backed setups. Do not copy model weights just to clone a configuration.
Runtime/bridge installation is unchanged. Other platforms remain pending.

**What to observe**:

1. In **Models > My models > Setups**, inspect the different purpose subtitles
   on the six bundled setup cards and the description text beneath each preview
   header. No redundant **Description** heading should appear.
   Select the row's **Clone** icon: no configuration changes before confirmation.
   Cancel once, then confirm cloning. Open **Manage setups** in the new preview
   header beside the bookmark/close controls. Name it, add a subtitle and
   description, adjust steps and a valid sampler/scheduler, add a named test prompt and negative
   prompt, then **Save setup**. Close the editor; the custom card's subtitle
   and preview's description, defaults and positive/negative sample prompts
   must reflect the saved values. The copy initially inherits the bundled
   subtitle/description. Descriptive text, the ready **Create** action and
   **Sample prompts** must appear before **Required files**. Prompt rows align
   with the other content without list indentation; clicking a ready row
   prefills both prompts in Create without generating. Missing-file setups
   show disabled prompt rows. No redundant Setup badge appears above the
   preview title. Select the saved configuration in Create.
   Change generation controls, follow its model-name link back to Models,
   reopen the editor and confirm saved defaults
   are unchanged. There is no **Use saved defaults** button. In Create,
   **Advanced > Reset to recommended settings** restores saved generation
   settings and, for custom setups, saved LoRA weights. It retains the existing
   reset behavior of clearing the negative prompt and selecting a random seed.
2. Select **New setup** in the Models Setups header, name it and choose a
   supported local checkpoint.
   The dialog has one **Save setup** CTA on the right, with space beneath its
   heading/explanation and no floating footer or New/Clone/Delete buttons.
   Save it; rename it in Manage setups and clone it using the confirmed row action.
   Edit one clone and confirm
   the original retains its name, subtitle, description, defaults, files and
   prompts. Quit/restart DM Studio and inspect both saved entries in Models.
   Create must have no Manage setups editor entry point; its setup-name link
   opens the matching preview in Models.
3. Inspect a multi-file clone's role-aware stack. Remove a required encoder
   or VAE and save the draft: Create must show missing-file status and block
   Generate. Only present, exact compatible file matches are selectable.
   Choose another base and verify retained companions/adapters become visibly
   conflicting rather than being silently replaced. Restore correct choices.
   Unknown same-family files must not be selectable merely by their names.
4. On a clone of a bundled LoRA setup, adjust weights, remove and re-add its
   verified local adapter and save. Unrelated or unknown adapters must not
   appear as compatible. The existing direct-file Advanced LoRA flow retains
   its distinct explicit-compatibility behavior. Save a named trial, select
   **Run**, and observe a normal queue job with saved defaults, prompt and
   negative prompt. Unsaved prompt/default changes disable Run. A runtime
   failure must be visible, not reported as a successful trial.
5. Queue a trial, edit the setup and choose the clone's row **Delete** icon.
   Cancel once: the setup must remain unchanged. Then confirm deletion;
   bundled rows must have no Delete action. The queued job retains its original settings, files and
   LoRA weights; original setup, shared files and Gallery images remain.
   Re-run its saved output and confirm recorded parameters survive; if the
   original configuration is gone, any provenance/replacement warning must
   remain explicit. Do not assume a replacement is identical. Return to
   Create after editing/deleting its selected setup: Generate must stay blocked
   with an explicit changed/deleted message until a current setup is selected.
   A trial queued in Models must also appear in Create's normal generation queue.
6. With a cloned setup selected, remove an isolated test import through the
   normal reviewed file-removal flow (never delete a shared original just for
   this test). Refresh Create/editor. Missing files must block generation.
   Follow **Review files and downloads in Models** for a missing bundled
   component; inspect license, size/access and download confirmation, with no
   automatic download. Restoring/importing the exact file should restore
   readiness. Stale editor revisions must show a reload error if another
   editor changed or deleted the configuration.
7. In **Models > Find a model**, open **File types**. Select VAE and LoRA,
   search a term known to the providers, and inspect results. Clear all
   selections using **Clear** to search all supported categories. Confirm the
   trigger count updates and the search controls remain aligned, including
   **Include any of these types** inside the dropdown rather than overlapping
   its border. Hover, focus or click the **Catalog coverage and limitations**
   info icon for provider details; no large coverage block is shown by default.
   Dismiss it with Escape, by moving the pointer away, or by moving focus away. Select only
   Text encoder
   and/or Diffusion model: CivitAI must not silently return checkpoints.
   Hugging Face may omit unclassified/gated repositories; offline Help
   documents its bounded discovery, not a complete-catalog promise. Inspect a
   CivitAI VAE and verify it remains a component, not a standalone generation
   model.
   Mature-content preferences and normal download safeguards must still work.
8. Use Tab/Shift+Tab, Enter/Space and Escape in the filter/editor. Check
   wide/narrow windows in light and dark themes. Switch between Create, Models,
   Gallery, Help and Settings: their outer padding must match (18px normally,
   12px at widths up to 480px). Required files must have no surplus bottom
   margin or doubled separators. Long file and setup names
   must wrap/truncate without hiding actions. Close returns focus to the
   opening control, or the saved preview's Manage setups button after a save.
   A confirmed clone focuses its preview manager; deletion focuses the remaining
   preview manager or New setup when no preview remains. Cancelling a row action
   returns focus to its icon. Escape closes the filter and returns focus to
   its trigger; clicking outside dismisses it. Search Help offline for
   **Reusable generation setups** and **Model search filters**.

**Pass criteria**: Configurations survive restart independently, clone/delete
never copy/delete shared weights, invalid stacks cannot generate, saved versus
temporary settings are distinct, quick trials and re-runs preserve effective
snapshots, filters use OR semantics with honest provider coverage, errors are
visible and keyboard/theme/layout checks pass. Record exact artifacts, device,
settings and output observations for any curation quality/performance claim.

**Fail indicators**: Unknown files labeled compatible, automatic substitutions
or downloads, missing components ignored, silent default overwrites, changed
queued/history settings, shared bytes deleted with a setup, stale writes
accepted, unsupported-only searches broadened, hidden failures or inaccessible
controls. New-family support and fresh best-in-class curated evidence are not
claimed by this walkthrough; those results require separate evidence.

**Result**: On 2026-11-29 the owner reviewed the changes and said "lgtm for
now"; detailed walkthrough results and curated evidence were not reported.
The pre-commit `make check` passed with 513 Rust tests (49 ignored) and 418 UI
tests. The owner subsequently closed DMS-086 on the existing scope without
claiming the detailed walkthrough or broader curation evidence complete.

## App-wide transient notifications (native macOS)

**Test command(s)**: `npm run tauri dev` from the repository root.

**Setup**: Use disposable setup clones for deletion; do not delete shared weights
or valued Gallery images. Settings' MCP Copy URL action can produce a toast
without changing access settings or displaying a credential.

**What to observe**:

1. Save a setup, confirm a row clone/delete, or copy the Settings MCP URL.
   A bottom-center overlay shows the completion message without inserting a
   notice block into the page. Switching Models/Create/Gallery/Help/Settings
   must not dismiss it. It expires after about six seconds when untouched.
2. Hover a toast or Tab to its Close button for longer than six seconds:
   it remains visible. Move away; the remaining countdown resumes. Close
   dismisses immediately without stealing focus when a toast first appears.
3. Save from the setup dialog: its toast is visible and its Close button is
   reachable within the dialog's Tab/Shift+Tab loop. Dismissing it returns focus
   to the dialog's close control. Closing the editor while a toast is active
   keeps that toast visible in the app for its remaining lifetime.
4. Trigger several completions quickly: no more than three toasts remain;
   the oldest is replaced, and each Close button dismisses only its own toast.
   Check narrow windows and both themes for readable messages and visible Close
   controls. Toasts disappear on app restart.
5. Check a missing/incompatible setup, unavailable catalog or failed action:
   blocking errors, file readiness, actionable warnings and ongoing progress
   remain inline rather than auto-expiring. Confirming an action still happens
   before mutation; a toast is not a substitute for confirmation.

**Pass criteria**: Toasts overlay rather than shift content, survive tab/dialog
navigation, time out only when unpaused, stay keyboard-accessible and never
replace a blocking error or expose copied credential values.

**Fail indicators**: Premature dismissal on navigation, duplicate inline success
notices, inaccessible Close buttons, clipped overlays, lost modal focus,
persisting timers after dismissal, or a failure reported as success.

**Result**: On 2026-11-29 the owner said "lgtm for now"; detailed notification
walkthrough results were not reported. The pre-commit `make check` passed.

## Create model-name link (native macOS)

**Test command(s)**: `make dev`.

**Setup**: A ready setup and a ready imported or downloaded checkpoint.

**What to observe**: On Create, check that **Model name: <name>** appears
below the selector and above Model family. Click the name, then return to
Create and repeat with a different model and again with the same model.
Also try after switching Models to Bookmarks or Find a model.

**Pass criteria**: Each click opens Models > My models and selects the
matching setup or file. Grouped downloads open their source model page
with that file's Local file details expanded. Returning to Create preserves
the selected model and generation parameters.

**Fail indicators**: Wrong model selected, wrong Models section, missing
details, or changed generation parameters.

## DMS-081–084 residency, progress, and model selection (native Windows)

**Test command(s)** (PowerShell from the repository root):

```powershell
$node = (Resolve-Path 'tmp\windows-validation-20261031-160027-255\node\node-v24.16.0-win-x64').Path
$env:PATH = "$node;$env:PATH"
& $env:ComSpec /d /c 'call "C:\Program Files\Microsoft Visual Studio\2022\Enterprise\VC\Auxiliary\Build\vcvars64.bat" >nul && make native'
if ($LASTEXITCODE -ne 0) { throw "make native failed: $LASTEXITCODE" }
if (Test-Path Env:\DMS_SD_BRIDGE) { Remove-Item Env:\DMS_SD_BRIDGE }
npm run tauri dev
```

**Setup**: Quit other DM Studio instances before rebuilding. Use the CUDA
device and two ready models, including an SD 1.5 model; adjust the Node and
Visual Studio paths if needed. Retained SD 1.5 and SDXL files are at
`tmp\dms021-sd15.safetensors` and
`tmp\windows-validation-20261102\models\sdxl\sd_xl_base_1.0.safetensors`
if models need importing. Use a fixed seed and 12 steps. Windows keeps only
one model resident and still performs a full checksum whenever identity
verification is required. Image-to-image remains unsupported on Windows.

**What to observe**:

1. Open Create and select the second model as soon as its option appears.
   The choice remains selected. Enter a distinctive prompt and fixed seed,
   switch models and switch back; the entered values remain. If the other
   model does not support a preserved setting, a warning requires correcting
   it before generating.
2. Select SD 1.5 and generate. Watch the cold job: when visible, Loading
   model precedes Preparing image, then Step N of 12, Finishing image, and
   Done. Generate the same job again; it should not reload the model.
3. Increase the steps to 50 and start another job. During it, open Settings >
   Loaded models. Unload and Unload all are disabled while generating. After
   the job ends, the notice clears; unload the model and confirm the list
   becomes empty. Restore 12 steps, generate again, and confirm the model
   loads and the fixed-seed output matches step 2.
4. Open Help and search for loaded models. It says Windows performs a full
   checksum whenever verification is required; it does not promise a warm
   checksum-cache hit on Windows.
5. To check an older bridge, quit the app and run the following in the same
   PowerShell, then attempt an SD 1.5 generation:

   ```powershell
   $env:DMS_SD_BRIDGE = (Resolve-Path 'tmp\dms080-windows-validation-20261115-015750-40360\old-dmstudio-sdcpp-bridge.dll').Path
   npm run tauri dev
   ```

   The job fails rather than generating, and its Technical details mention
   sampling-specific progress and `make native`. Quit, remove the override
   with `Remove-Item Env:\DMS_SD_BRIDGE`, and restart `npm run tauri dev`
   to restore the current bridge.

**Pass criteria**: The selection stays on the chosen model; sampling labels
count only the actual 12 steps; controls are disabled during generation and
work promptly when idle; unload/reload and fixed-seed generation work; Help
and the old-bridge failure give the guidance above.

**Fail indicators**: The selection snaps back, Finishing image appears before
sampling, a loading/decoding count appears as a step, idle unload reports
busy, unload is possible while generating, or the old bridge silently runs.

**Verification state**: The owner confirmed this native Windows
walkthrough passed. Validation of these fixes on macOS and Linux remains
pending.

## DMS-080 resident context reuse (native macOS)

**Test command(s)**:
`make native`, then `make dev`.

**Setup** (if any):
An SD 1.5 model with at least one compatible LoRA, and a second model
(another SD 1.5 checkpoint or SDXL). Use a fixed seed throughout. Close
other memory-heavy applications.

**What to observe**:

1. Generate with the SD 1.5 model and no LoRA. Note the time. Generate once
   more with no changes and note this second time, which has no model load.
2. Add a LoRA and generate. Change only its weight and generate again. Then
   remove the LoRA and generate once more. Note each time.
3. Switch to the second model and generate. Switch back to the first model
   and generate again with the same seed and settings as step 1.

**Pass criteria**:

- In step 2, every generation, including the first with a LoRA, takes about
  as long as the second generation in step 1 (a newly added LoRA may add a
  second or two to read its file), not as long as the first. The LoRA
  visibly changes the image.
- In step 3, the return to the first model is noticeably faster than its
  first generation, and the image matches step 1.
- No generation fails, and the app stays responsive.

**Fail indicators**:
Any generation in step 2, including the first with a LoRA, or the return
switch takes as long as the first generation in step 1; a LoRA has no
visible effect; images differ for the same seed; out-of-memory
failures or heavy swapping that did not happen before this change.

## DMS-080 warm desktop preparation (native macOS)

**Test command(s)**: Restart the native app with `npm run tauri dev`.

**Setup**: A large checkpoint such as Lamington, with a fixed seed. To
reproduce the reported workflow, use image-to-image at 768×512, 20 steps,
strength 0.75, and no adapters. Keep the same source and settings for both
jobs; leave enough memory available and run the jobs back to back.

**What to observe**: Generate twice. Create displays Preparing image before
the first sampling update. Confirm the second job reaches its first step
without the repeated ~15-second checkpoint scan and the model remains in
Settings > Loaded models. The local diagnostics log contains
`generation_model_verification_cache_hit`; `generation_model_verification`
and `generation_preparation` durations should drop sharply on the second job.

**Pass criteria**: The warm job has no repeated multi-gigabyte checksum scan,
its fixed-seed output matches, and normal generation still works. The native
Lamington executor reproduction reached step one in about 2.8 s warm,
versus 16.1 s cold; these timings are evidence, not a hardware-independent SLA.

**Fail indicators**: Warm verification still takes many seconds, no cache-hit
event for unchanged files, changed output, or missing checksum errors for
modified/replaced files.

## DMS-080 generation stages and restart verification (native macOS)

**Test command(s)**: Quit the app, then `npm run tauri dev` (the first launch
migrates the registry to schema 17).

**Setup**: Lamington (or another large checkpoint) with the same settings as
above. Settings > Loaded models empty.

**What to observe**:

1. Generate once. The status shows Checking model file (about 3 s), then
   Loading model, Preparing image, Step N of 20, and Finishing image before
   Done.
2. Generate again. It shows only Preparing image, the steps, and Finishing
   image — never Checking model file or Loading model.
3. Unload all in Settings and generate: Loading model appears, Checking model
   file does not.
4. Quit and relaunch the app, then generate: Checking model file does not
   appear (the log contains `generation_model_verification_persisted_hit`).

**Pass criteria**: Labels match each step above and outputs are unchanged.

**Fail indicators**: Loading model on a warm job, Preparing image before
Loading model on a cold job, Checking model file after
a restart with an unchanged file, Step 20 of 20 lingering instead of
Finishing image, or verification errors for unchanged files.

## Loaded models in Settings (native macOS)

**Test command(s)**: `make native`, then `make dev`.

**Setup**: Two ready models, for example an SD 1.5 setup and an imported
checkpoint. Close other memory-heavy applications.

**What to observe**:

1. Open Settings before generating. Loaded models says none are loaded and
   Maximum loaded models shows 2.
2. Generate with model A, then model B. Return to Settings: B is listed
   above A. Select a name and check My models opens with that model
   selected.
3. Start a long generation and open Settings: Unload and Unload all are
   disabled with a generating notice. They re-enable when it finishes.
4. Unload A; only B remains. Generate with B and check it starts without a
   reload. Then Unload all and check the list is empty and the next job
   loads the model again.
5. Set the maximum to 1, generate with A then B; only B is listed. Restart
   the app and check the setting is kept. Set it to 3 and generate with
   three models, then back to 2.

**Pass criteria**: The list matches the models used, newest first; each
control frees memory as shown (Activity Monitor's worker memory drops);
the limit is respected and persists; no generation fails.

**Fail indicators**: Stale or missing entries, a name opening the wrong
model, controls enabled during generation, an unload that does not free
memory, or a limit that is ignored or lost after restart.

## Settings layout refinement (native macOS)

**Test command(s)**: `npm run tauri dev`.

**Setup**: Open Settings. Use a saved catalog credential if available;
never include a real credential in screenshots.

**What to observe**: Check both Light and Dark themes at wide and narrow
window widths. Loaded model names and Unload buttons form aligned rows;
Unload all sits beside the heading and Maximum loaded models shows a
number. MCP Copy URL, Show/Hide token, and Copy token sit beside their
fields. Catalog saved credentials show Replace/Remove beside the field;
Replace switches to Save/Cancel, and Cancel clears the draft.

**Pass criteria**: Consistent button heights and spacing, readable labels
and long filenames, actions beside fields where space permits, and clean
wrapping without horizontal overflow in narrower windows. Copy, show/hide,
replacement cancellation, model links, and unload controls still work.

**Fail indicators**: Full-width stacked action buttons on wide windows,
clipped fields or filenames, overlapping controls, a redundant disabled
Save for saved credentials, lost draft protection, or changed behavior.

## DMS-031 app-hosted MCP (native macOS)

**Test command(s)**:

```bash
npm run tauri dev
```

**Setup**: Use a native macOS session with the desktop app data you intend to
keep. No catalog key or model download is required for discovery checks. Use a
local MCP client that supports Streamable HTTP and custom request headers.
Never paste the bearer token into a shared conversation, repository, or log.

**What to observe**:

1. Open Settings → AI agent access (MCP). Confirm the server is disabled by
   default. Enable it; confirm the
   endpoint is `http://127.0.0.1:39127/mcp` and a bearer token is available to
   copy. Verify a client configured with that URL and
   `Authorization: Bearer <token>` can connect and list tools.
2. From the client, call non-destructive discovery tools such as model/catalog
   and recipe listing, then inspect the available generation options and
   Gallery listing. Confirm results correspond to the running app's local
   state, and that no provider credential is returned.
3. Make an unauthenticated request and a request with an incorrect bearer
   token. Both must be rejected without returning tool data. With the valid
   token, attempt a request with a non-loopback Host or an unapproved Origin;
   it must be rejected. Confirm the URL is not reachable through the machine's
   LAN address.
4. Rotate the token from Settings. The old token must stop working immediately
   and the new token must connect. Disable the server and verify the endpoint
   stops accepting connections; re-enable it and reconnect with the current
   token. Quit DM Studio and verify the endpoint is unavailable.
5. If testing an actual download or generation, choose a reviewed, compatible
   model and explicitly invoke only the intended tool. Confirm the app's normal
   queue/job status and validation apply. For image-to-image or inpainting,
   use a disposable source image and inspect that the MCP client sends bounded
   image data; do not use valuable originals.

**Pass criteria**: Default-off behavior, loopback-only binding, exact bearer
authentication, tool discovery, live token rotation, disable/shutdown, and
normal app validation all behave as above. Catalog credentials and arbitrary
local command/filesystem access are never exposed.

**Fail indicators**: The endpoint accepts requests without the current token,
binds beyond loopback, returns credentials, ignores shutdown/rotation, bypasses
normal app validation, or silently starts downloads/generation during
discovery.

**Result**: Owner confirmed the applicable native macOS walkthrough passed on
2026-11-12, including authentication, loopback, token rotation, shutdown, and
discovery checks. Individual results and optional generation/download tests
were not separately reported.

---

## DMS-078 model-page library and inline files (native macOS)

**Test command(s)**:

```bash
npm run tauri dev
```

**Setup**: Use this native macOS device and the existing app-data registry.
Have two known files downloaded from one Hugging Face or CivitAI model page,
one independently imported file, and a disposable file for removal testing.
Only download files you have reviewed and have disk space for; do not delete
valuable originals. A source with unknown CivitAI maturity is intentionally
hidden as a page while mature catalog results are disabled.

**What to observe**:

1. In Models → My models → Files, the known downloads share a single source
   page row with their local-file count. Open it; unassociated imports remain
   separate entries. Remove the source page's star and restart: the page and
   files remain in My models without reappearing in Bookmarks.
   For `stabilityai/stable-diffusion-xl-base-1.0`, verify that the downloaded
   `sd_xl_base_1.0.safetensors` and `text_encoder/model.fp16.safetensors` both
   count, even if the encoder is shared with another model. A shared file counts
   toward each verified page without another copy on disk.
2. Open that page through My models, Find a model, and Bookmarks. Files appear
   before the separator and description/examples. CivitAI's version selector
   changes the remote file list. Other registered versions/files stay accessible
   under Local files from this model. A setup also shows Required files first.
3. Check that the filename/checkbox, downloaded/progress status, and Local file
   details belong to one bordered card, with only internal dividers rather than
   separate boxes. Expand Local file details within that same card.
   Available local cards have green borders and readable filenames, distinct
   from non-downloaded choices in both themes; missing files are not highlighted.
   Check location, size, usability, setup usage,
   optional fit information, Create for a ready file, and Show in Finder.
   Review removal of the disposable file, choose Keep file, then review and
   explicitly confirm. Only that file is removed; the page stays selected.
   Removing an original-location import must never delete the original.
4. On a provider page, review/select a non-downloaded file and add it to the
   queue. Its row shows queued status, byte progress, verification/saving, and
   then local availability. Switching tabs and returning preserves updates.
   An active file cannot be queued again. Setup transfers show aggregate
   progress above Required files.
5. Cancel a queued/active transfer in place. Cancelling remains until cleanup;
   then transfer controls disappear and the file can be selected again.
   Cancel remains pinned to the right as status text changes length. If a
   transfer fails or is interrupted, Retry operates in place. Downloads remains
   consistent, with stable row order. Do not induce a failure by altering real
   files; an ordinary network interruption may be used if safe.
6. Temporarily disconnect networking and open a known source page. Its catalog
   error is explicit, but registered local-file controls remain usable. Restore
   networking and Retry model details; full remote listings return.
   Shared files remain accessible in this offline fallback too.
7. Check the link-out icon immediately before X/Close by mouse and keyboard.
   Its tooltip/accessibility label names the provider, and it opens the correct
   provider page (selected version for CivitAI). Repeat in a narrow window and
   both themes; long filenames must wrap without hiding file controls.
8. With mature CivitAI catalog results disabled, mature/unknown pages stay hidden
   across library/bookmark/discovery navigation. Existing unassociated local
   file access is unchanged. Check Help → Model files for the new workflow.
9. Open a setup and select a downloaded Required files entry, including by
   keyboard. Its declared source model page opens with the matching file's
   Local file details expanded, focused, and scrolled into view. Repeat with
   another file from the same page; only the requested file opens automatically.
   Close returns focus to the setup row. Files without a determinable source
   retain standalone access rather than opening an arbitrary page.

**Pass criteria**: One source row per verified model page, including shared files
in each relevant page's count; all registered files remain reachable; local actions work without changing
pages; files precede descriptions in every shared view; progress/actions refer
only to the matching file; stars, visibility, confirmation and queue behavior
remain consistent.

**Fail indicators**: Lost/unreachable imports, re-starred pages after restart,
wrong-file progress, duplicate active downloads, hidden errors, accidental
deletion, incorrect provider links, blocked local actions solely due to catalog
failure, or files still buried after the description.

**Result**: The owner approved the changes and confirmed the native macOS manual
walkthrough was completed on 2026-11-11. Windows/Linux pending.

---

## DMS-020 SafeTensors LoRAs (native macOS)

**Closeout result (2026-11-06)**: The owner approved the LoRA picker and
Advanced layout, and confirmed both example setups worked. Individual steps
of the full desktop walkthrough below, including import/discovery,
compatibility, preselection, and Gallery re-runs, were not separately
reported. The owner closed DMS-020 on the existing evidence; do not record
those unreported steps as passed. The app-path tests in the research report
do not exercise Tauri IPC or React.

**Scope and setup**: Run on the native M3 Max/macOS device, not a VM,
container, emulator, or remote host. The steps exercise development behavior,
not a blanket compatibility or platform claim. Keep at least 5 GiB free disk
and 15% system-wide free memory; FLUX in particular can use more than 25 GB
of worker footprint. Stop rather than continue if resources are insufficient.
Do not delete or alter the retained source fixtures. The commands create
isolated test outputs under `tmp/`; the desktop walkthrough also adds normal
imports, downloads, jobs, and images to the chosen app data.

The retained inputs and hashes are listed in the
[DMS-020 evidence](research/dms-020-lora-feasibility.md#environment-and-inputs).
The SD 1.5 walkthrough uses `tmp/dms021-sd15.safetensors` and
`tmp/dms020-lora-feasibility-20261106/models/sd15.safetensors`. The optional
SDXL/FLUX app-path tests additionally require the pinned recipe components in
`tmp/dms039/` and `tmp/dms040/`, and their corresponding adapters in that
`models/` folder. Missing files are a blocked test, not a pass.

**Backup before opening the development app**: Quit all DM Studio instances.
Schema v15 cannot be opened by older app versions. A consistent backup made
before the upgrade is the rollback path; restoring it loses later registry
changes. The registry backup can contain catalog credentials, so keep it
private. If the registry is already v15, a new backup does not restore an
older schema.

```bash
set -eu
cd /Volumes/Data/Work/github/shmmsra/dmstudio
df -h .
memory_pressure | grep 'System-wide memory free percentage'
export DMS_OWNER_RUN="$PWD/tmp/dms020-owner-$(date +%Y%m%d-%H%M%S)-$$"
umask 077
mkdir "$DMS_OWNER_RUN"
DB="$HOME/Library/Application Support/com.dmstudio.desktop/registry.sqlite3"
if [ -f "$DB" ]; then
  sqlite3 "$DB" 'PRAGMA user_version; PRAGMA integrity_check;'
  sqlite3 "$DB" ".backup '$DMS_OWNER_RUN/registry-before.sqlite3'"
  sqlite3 "$DMS_OWNER_RUN/registry-before.sqlite3" 'PRAGMA user_version; PRAGMA integrity_check;'
fi
shasum -a 256 tmp/dms021-sd15.safetensors \
  tmp/dms020-lora-feasibility-20261106/models/sd15.safetensors
printf 'Owner evidence and backup: %s\n' "$DMS_OWNER_RUN"
```

The two hashes must respectively be
`6ce0161689b3853acaa03779ec93eafe75a02f4ced659bee03f50797806fa2fa` and
`23b2cf95d702b5b64ca9e691c4eebd43b665c66c12cee6675e9bde2f1885b838`;
any reported integrity check must say `ok`.

Create a distinct **disposable** linked adapter for the missing-file check. The
single byte change only affects this copy, not the retained source:

```bash
cp tmp/dms020-lora-feasibility-20261106/models/sd15.safetensors \
  "$DMS_OWNER_RUN/owner-test.safetensors"
python3 - "$DMS_OWNER_RUN/owner-test.safetensors" <<'PY'
import sys
with open(sys.argv[1], "r+b") as output:
    output.seek(-1, 2)
    byte = output.read(1)
    output.seek(-1, 2)
    output.write(bytes([byte[0] ^ 1]))
PY
```

For the eight-selection desktop check, the seven retained CivitAI files can
be copied into the owner evidence folder with SafeTensors filenames. This
uses about 300 MB and leaves the original content-addressed files untouched.
The commands verify each retained and copied checksum and require at least
5.5 GiB free before copying. Skip this setup and record that check as blocked
if the files or space are unavailable. These are local test copies; review
the creator's current terms before any other use.

```bash
set -eu
STACK_SRC="$PWD/tmp/dms020-civitai-20261106-01/dms020-civitai-stack/app-data/components/sha256"
test -d "$STACK_SRC"
df -Pk "$DMS_OWNER_RUN" | awk 'NR==2 { if ($4 < 5767168) exit 1 }'
mkdir "$DMS_OWNER_RUN/civitai-fixtures"
for HASH in \
  47aaaf0d2945ca937151d61304946dd229b3f072140b85484bc93e38f2a6e2f7 \
  2fcd88e6aa07b2db73befca54b3956131e1decc8e6e719508ce32c28768f9b91 \
  d9cf2f88dec53a8dd8c09aba2b1d67963b265ebdf8255660f5bcd7f1c8edba33 \
  3be24d2e6d581baec264ecaa843b0ca45524c95984c576da641e8a8406f0ec5f \
  81680c064e9f50dfcc11ec5e25da1832f523ec84afd544f372c7786f3ddcbbac \
  8a122035c8f93558b5b6dd7f09f0855da0ea42c8d1dd0e72a83522bfaf23cbd9 \
  8a2e1ea746eaff717cd8451d9a28349ee7d1d5594e15d7b91e0ed6f9ef743fd3
do
  PREFIX="$(printf '%.2s' "$HASH")"
  shasum -a 256 "$STACK_SRC/$PREFIX/$HASH" | grep -q "^$HASH "
  cp "$STACK_SRC/$PREFIX/$HASH" "$DMS_OWNER_RUN/civitai-fixtures/$HASH.safetensors"
  shasum -a 256 "$DMS_OWNER_RUN/civitai-fixtures/$HASH.safetensors" | grep -q "^$HASH "
done
```

Start the development app:

```bash
make native
npm run tauri dev
```

**Desktop observations**:

Check the Models tab at normal and short window heights: the app frame and
navigation must stay fixed while the model list and details scroll independently.
In Create → Advanced, verify a visible gap between the LoRA box and Negative
prompt, and that the box's top border resumes immediately after the info icon.

1. In Models → My models, use **Import files…** for
   `owner-test.safetensors`, select **Keep files where they are**, and import.
   The file is identified as a LoRA rather than a standalone checkpoint.
   Ensure the pinned SD 1.5 setup or an appropriate ready SD 1.5 model exists.
   In a fresh session with a plain model and no preselected adapters,
   **Advanced** starts collapsed and the LoRA controls are hidden. Open
   **Advanced** to find **LoRA adapters (up to 8)**.
2. To exercise compatibility controls, also import
   `tmp/dms020-lora-feasibility-20261106/models/flux.safetensors` and
   `tmp/dms020-lora-feasibility-20261106/models/sdxl.safetensors` in place.
   With the SD 1.5 base selected in Create, the FLUX adapter must appear
   greyed out in the **LoRA adapter to add** dropdown, listed after usable
   adapters without a family-warning suffix and must not be selectable;
   the conflicting SDXL
   fixture is classified as unknown. Add the unknown adapter and enter a
   prompt: Generate must stay disabled until the compatibility checkbox is
   checked. Changing the model, adapter, or weight invalidates that
   confirmation. Remove it without generating; it must return to the dropdown.
   Under **Advanced**, select `owner-test.safetensors` in the **LoRA adapters
   (up to 8)** dropdown. It must be added immediately without a separate
   **+ (Add)** button, and the
   dropdown must reset to **Choose a LoRA…**. It must
   leave the dropdown and appear as a row with an unlabeled weight input and
   **X (Remove)**;
   the counter must read `1 / 8`. Added adapters cannot be selected twice.
   At eight adapters the dropdown must be disabled; removing one with X
   must re-enable it and make that adapter available again.
   Weight starts at `1`; values outside `-2`
   to `2` disable generation. With a LoRA
   selected, base-only fit/offload estimates are not presented as adapter
   guarantees.
   Hover or keyboard-focus the info icon beside **LoRA adapters**: guidance
   must overlay the controls without taking permanent space. Move the pointer
   into the overlay and select **More about LoRAs in Help**: Help must open
   the Model files chapter at LoRA. Escape must dismiss the overlay.
   Long added adapter names must stay on one line with an ellipsis; hover
   shows their full name. Re-run with an adapter from a different family:
   its name and weight input must be greyed out, the weight must be disabled,
   and X must remain enabled. Its warning spans the row below all controls;
   neighboring entries are separated by a line. Generation stays blocked
   until removal and the existing confirmation.
3. Use seed `42`, the SD 1.5 prompt in the evidence report, and identical
   settings for a no-LoRA baseline and a weight-`1` adapter generation.
   Both must complete as nonblank images and the adapter image must visibly
   differ. Open the saved image in Gallery and verify **LoRA adapters** shows
   its name and weight. Re-run it; the same adapter and weight must be
   selected. No re-run confirmation checkbox should appear.
4. Temporarily move only `owner-test.safetensors` out of its printed owner
   evidence folder, then refresh Models and prepare the saved Gallery image
   again. Its missing adapter must remain visible and block Generate. Removing
   it with X must enable Generate without an extra confirmation checkbox.
   Before removing it, collapse **Advanced**: **Review LoRA settings in
   Advanced** must remain visible. Selecting that action must reopen Advanced
   and focus its heading so the missing adapter can be resolved. A successful
   result after removal must show **LoRA adapters: None**, not the old adapter.
   Move the same file back afterward and refresh Models. In **My models →
   Files**, the most recently added file must be listed first. If the saved-image
   verification fails entirely, editing the prompt or choosing a model must not
   enable generation; select another history item or **+ New Session**.
5. In Models search choose **LoRAs**, search `Detail Tweaker`, open
   an eligible result, and inspect its version and file. Only a scanned
   SafeTensors LoRA with a pinned checksum may be selected. Review the
   creator's permissions and explicitly confirm before download; a listed GGUF
   adapter or unscanned file must not be selectable. After a successful
   download, check the managed adapter appears in Create. If an example image
   is available, **Prepare re-run** must disclose that example resources and
   the listing's LoRA are not automatically applied.
6. If the SDXL and FLUX setups are ready, repeat the fixed-seed baseline and
   one-adapter visual checks with the exact pairs and prompts in the evidence
   report. Record a blocked case if a setup, memory, or disk is unavailable.
   Check **Help → LoRA** and verify its limits and warnings match the controls.
7. If the optional CivitAI test copies are available, use **Import folder…**
   to import `civitai-fixtures` and **Import files…** for the retained
   `models/sd15.safetensors`, keeping both in place. Together with
   `owner-test.safetensors`, these are nine distinct SD 1.5 adapters. In
   Create, add `owner-test.safetensors` and the seven copies; at `8 / 8`
   confirm the LoRA dropdown is disabled while `sd15.safetensors` remains
   unselected. Change individual weights,
   and generate an image; unknown-compatibility adapters show only a note. Gallery
   must show those eight names, shortened checksums, and weights. Remove one
   and verify `sd15.safetensors` can be added. Record this step as
   blocked if the fixtures are unavailable.

**Optional quantitative reproduction**: After closing the app and without
running another GPU-heavy job, run the focused native tests below from the
same checkout. Each uses a fresh run ID and preserves PNGs/log output in
`tmp/`; the recovery test also creates and changes only its own fixtures.
They exercise core/queue/worker/bridge/Gallery, not Tauri IPC or React.

```bash
export DMS_TEST_RUN_ID="dms020-owner-tests-$(date +%s)-$$"
cargo test -p dmstudio --lib lora_app_path::sd15_pair_changes_images_through_the_app -- --ignored --nocapture
cargo test -p dmstudio --lib lora_app_path::sdxl_pair_changes_images_through_the_app -- --ignored --nocapture
cargo test -p dmstudio --lib lora_app_path::flux_pair_changes_images_through_the_app -- --ignored --nocapture
cargo test -p dmstudio --lib lora_app_path::text_encoder_failures_cancellation_and_retry_through_the_app -- --ignored --nocapture
```

**Pass criteria**: Every applicable UI step behaves as described, test commands
exit zero, and each exact-pair log reports `baseline_variation` and
`lora_effect` with effect at least `1.0` RGB level and at least three times
baseline variation. Record which steps, files, and device were actually
checked; do not treat skipped tests as passed.

**Fail indicators**: A selected LoRA silently disappears, a known mismatch
generates, an unknown-compatibility adapter blocks Generate or asks for
confirmation, generation proceeds after a failed/blocked saved-image check, a selected missing or changed file produces
an image, wrong weights/metadata are saved, a failed job poisons the next job,
an example auto-selects an adapter, an invalid file downloads, the app crashes,
or the measurements fail the stated thresholds.
Keep the evidence and report the exact step and visible error.

### LoRA setups (SD 1.5 Stickers, SDXL Pixel Art)

1. In Models, open **SD 1.5 Stickers**. Confirm **Included LoRA** shows the
   adapter at weight 1, **Required files** lists a checkpoint and a
   **LoRA adapter**, and sample prompts are listed (not clickable) until all
   files are stored. Download if needed (about 4.3 GB + 38 MB; the
   checkpoint is reused if already stored).
2. Once **All required files are stored on this device**, select a sample
   prompt. Expected: Create opens with the setup selected, prompt and negative
   prompt filled, and Advanced automatically expanded with the Stickers
   adapter added at weight 1. Nothing starts until you select **Generate**.
3. Generate with seed 42, then remove the adapter with X and generate again.
   Expected: the LoRA image has a clear die-cut sticker look; the base-only
   image does not.
4. Switch to plain **Stable Diffusion 1.5**. Expected: the untouched setup
   adapter is removed. Switch back: it returns. Change its weight, then switch
   models: the edited selection is kept.
5. Repeat steps 1–3 with **SDXL Pixel Art** (about 6.9 GB + 171 MB; CFG 8).
   Expected: a coarser, cleaner pixel grid with the LoRA.

Automated equivalent (ignored; native only), from `apps/desktop/src-tauri`
after `cargo build -p dmstudio-inference-worker`, with the base and adapter
files linked in `tmp/dms020-lora-setups/sd15-stickers/` and
`tmp/dms020-lora-setups/sdxl-pixel-art/`:

```sh
DMS_TEST_RUN_ID=setups-$(date +%s) cargo test -q --lib setup_applies_its_lora -- --ignored --nocapture --test-threads=1
```

Pass: both tests report `setup_lora_effect` of at least 5.

---

## Product foundation smoke test

**Test command(s)**:

```bash
npm run tauri dev
```

**Setup**: Follow [dev setup](dev-setup.md); install the native Tauri
prerequisites for the current OS and run `npm ci` from the repository root.

**What to observe**: A native desktop window opens with the title “DM Studio”
and the Models workspace. The navigation shows Models, Create, and Settings.
Confirm the window can be resized and closed normally.

**Pass criteria**: The app starts without a build/runtime error, displays the
expected title and Models workspace, and closes cleanly.

**Fail indicators**: The app does not launch, the window is blank, the title or
Models content is missing, or the process crashes on close.

## Windows validation with local fixtures

These are the agent-run commands for the Windows 11 RTX A1000 device, from a
PowerShell at the repository root. They use the retained, checksum-verified
fixtures and Node 24.16.0 from the runs recorded below; adjust the Node,
Visual Studio, or model paths if they are installed elsewhere. See the
individual feature sections for fixture checksums and desktop walkthroughs.
The run ID below preserves earlier app-path evidence. Stop any DM Studio
process using the bridge or worker before rebuilding them.

**Platform boundary (DMS-083)**: On Windows the SDXL and FLUX app-path tests
run their text-to-image checks and assert that image-to-image is rejected;
their image-to-image output comparisons remain enabled on macOS/Metal only.
These tests do not enable Windows image-to-image. The loop stops on the first
failure.

```powershell
$node = (Resolve-Path 'tmp\windows-validation-20261031-160027-255\node\node-v24.16.0-win-x64').Path
$env:PATH = "$node;$env:PATH"
make check
if ($LASTEXITCODE -ne 0) { throw "make check failed: $LASTEXITCODE" }
& $env:ComSpec /d /c 'call "C:\Program Files\Microsoft Visual Studio\2022\Enterprise\VC\Auxiliary\Build\vcvars64.bat" >nul && make native'
if ($LASTEXITCODE -ne 0) { throw "make native failed: $LASTEXITCODE" }
$env:DMS_SD_BRIDGE = (Resolve-Path 'target\native\bin\dmstudio-sdcpp-bridge.dll').Path
$env:DMS_SD_MODEL = (Resolve-Path 'tmp\dms021-sd15.safetensors').Path
$env:DMS_SDXL_MODEL = (Resolve-Path 'tmp\windows-validation-20261102\models\sdxl\sd_xl_base_1.0.safetensors').Path
$env:DMS_FLUX_DIR = (Resolve-Path 'tmp\windows-validation-20261102\models\flux').Path
$env:DMS_TEST_RUN_ID = "windows-validation-$(Get-Date -Format yyyyMMdd-HHmmss)-$PID"
foreach ($test in @('app_path_parity', 'sdxl_app_path', 'flux_app_path')) {
    cargo test -p dmstudio --lib --locked $test -- --ignored --nocapture
    if ($LASTEXITCODE -ne 0) { throw "$test failed: $LASTEXITCODE" }
}
& $env:ComSpec /d /c 'call "C:\Program Files\Microsoft Visual Studio\2022\Enterprise\VC\Auxiliary\Build\vcvars64.bat" >nul && cmake --build target\native\build --target dmstudio-sampling-progress-self-check --parallel 2'
if ($LASTEXITCODE -ne 0) { throw "sampling callback self-check build failed" }
& 'target\native\bin\dmstudio-sampling-progress-self-check.exe'
if ($LASTEXITCODE -ne 0) { throw "sampling callback self-check failed" }
cargo test -p dmstudio-inference-worker --test native_smoke applies_sampling_overrides_and_streams_previews_through_the_native_worker --locked -- --ignored --nocapture
if ($LASTEXITCODE -ne 0) { throw "native sampling smoke failed" }
$env:DMS_OLD_SD_BRIDGE = (Resolve-Path 'tmp\dms080-windows-validation-20261115-015750-40360\old-dmstudio-sdcpp-bridge.dll').Path
cargo test -p dmstudio-inference-worker --test native_smoke rejects_a_bridge_without_sampling_specific_progress --locked -- --ignored --nocapture
if ($LASTEXITCODE -ne 0) { throw "old-bridge rejection failed" }
Remove-Item Env:\DMS_OLD_SD_BRIDGE
```

The app-path tests use the desktop core, queue, native worker, and saved-image
metadata, but do not exercise Tauri IPC or the React interface. The full
native desktop walkthrough is separate. The sampling smoke's reduced-step
source-image case exercises the worker ABI directly; it does not enable that
workflow in the Windows desktop. The old-bridge check uses a retained
pre-fix DLL; adjust the path only to another bridge without the marker.

## DMS-030 release, install, and update

**Test command(s)** (native macOS, then native Windows from an x64 Visual
Studio developer prompt with the CUDA Toolkit, Ninja, and `CUDA_PATH`):

```bash
make check
make bundle
```

After the first GitHub release exists, on each OS:

```bash
curl -fsSL https://raw.githubusercontent.com/shmmsra/dmstudio/main/scripts/install.sh | bash
```

```powershell
irm https://raw.githubusercontent.com/shmmsra/dmstudio/main/scripts/install.ps1 | iex
```

**Setup**: An existing SD 1.5 model in My models (app data is shared with dev
builds). Quit DM Studio and any `npm run tauri dev` before installing. To test
the release pipeline, bump `VERSION`, run `make version-sync && make check`, and
land the bump on `main` on the hosted, public repository. If tagging succeeds
but the release dispatch fails, run
`gh workflow run release.yml --ref vX.Y.Z` on the existing tag, replacing
`vX.Y.Z` with the release version.

For a local Windows ZIP check, extract `target\dist\DMStudio-windows-x64.zip`,
start `DMStudio\dmstudio.exe`, open model details with fit estimates, and
generate an SD 1.5 image while observing the previews. Keep the worker and DLLs
beside the executable and watch for transient command windows.

**What to observe**:

1. `make bundle` ends by listing `target/dist/DMStudio-macos-arm64.zip`
   (macOS) or `target/dist/DMStudio-windows-x64.zip` (Windows; a `DMStudio`
   folder with `dmstudio.exe`, the worker, bridge, CUDA DLLs, and licenses).
   On macOS, `otool -L "target/release/bundle/macos/DM Studio.app/Contents/Resources/libdmstudio-sdcpp-bridge.dylib"`
   lists only `/usr/lib` and `/System` libraries.
2. After the merge, GitHub Actions shows **Tag on version bump** creating the
   tag, then **Release** building both OSes and publishing a release with both
   assets and install instructions. The **Verify release assets and bundled
   licenses** step must pass before publication. In the downloaded ZIPs, check
   `DM Studio.app/Contents/Resources/licenses/` (macOS) and `DMStudio/licenses/`
   (Windows). Both contain `DM-Studio-LICENSE.txt` matching the tagged `LICENSE`,
   `stable-diffusion.cpp-LICENSE.txt`, and `ggml-LICENSE.txt`. Windows also
   contains `NVIDIA-CUDA-EULA.txt`.
3. macOS: the install script prints `DM Studio <version> installed`, and the
   app opens from `/Applications` (or `~/Applications`) without a Gatekeeper
   prompt. Windows: the script prints `DM Studio installed in ...`, the app is
   in `%LOCALAPPDATA%\Programs\DM Studio`, and **DM Studio** is in the Start
   menu; no administrator prompt.
4. In the installed app, generate one SD 1.5 image. It completes and appears
   in Gallery. Existing models, settings, and images are still present. On
   Windows, model fit estimates and generation do not open command windows.
5. Run the script again: it replaces the app with the latest release, and
   data remains. Set `DMSTUDIO_VERSION` to an older tag (when one exists): that
   version installs.
6. With DM Studio open, run the script: it refuses with "DM Studio is running".
7. Uninstall (delete the app on macOS; on Windows delete
   `%LOCALAPPDATA%\Programs\DM Studio` and the Start menu shortcut); app data
   remains in the OS app-data folder.

**Pass criteria**: Both bundles build; the workflows tag and publish once per
`VERSION` bump; install, update, version pinning, and uninstall behave as
above; a generation succeeds from the installed app on macOS Metal and Windows
CUDA without the CUDA Toolkit on `PATH`.

**Fail indicators**: A release publishes with a missing ZIP or license notice,
or with a project license that differs from the tag; `make check` passes with
mismatched versions; a missing
worker/bridge/CUDA DLL error in the app or worker log
(`~/Library/Logs/com.dmstudio.desktop/` or
`%LOCALAPPDATA%\com.dmstudio.desktop\logs`); macOS reports the app as
damaged; Windows generation fails with `cudart64_12.dll`/`cublas64_12.dll`
not found; a command window appears during Windows model-fit checks or
generation; a second release is created for an unchanged `VERSION`; app data
is removed by install or update; an existing Windows app is lost after a failed
update.

**Recorded result (2026-11-04)**: Agent ran `make bundle` on macOS arm64: the
25 MB zip contains the worker, bridge (minimum macOS 13.3, system libraries
only), and licenses; the app is ad-hoc signed and `codesign --verify --deep
--strict` passes. The install script was run twice against the local zip into
`tmp/install-test` (fresh install and replacement), and the installed app
launched. Generation from the installed app, Windows, the GitHub workflows, and
owner verification are pending.

**Windows follow-up (2026-11-05)**: A native ZIP was built and launched. The
owner reported command windows during generation and model previews; regression
tests now cover windowless worker and NVIDIA GPU-probe launches. The owner
confirmed that model previews and SD 1.5 generation from the updated ZIP
completed without command windows. The real GitHub release and install/update
flow remain untested.

---

## DMS-062 generation-speed investigation

**Test command(s)** (native macOS, repository root):

```bash
# Use the absolute path to the checkpoint available on this machine.
export DMS_SD_MODEL="/absolute/path/to/nsfw_v10.safetensors"
make native
export DMS_SD_BRIDGE="$PWD/target/native/bin/libdmstudio-sdcpp-bridge.dylib"
caffeinate -i cargo test -p dmstudio-inference-worker --test native_smoke \
  profiles_cold_and_warm_native_worker_generation --locked -- \
  --ignored --nocapture --test-threads=1

# Substitute the evidence directory printed by the preceding command.
export DMS062_PPM="/absolute/path/to/printed-evidence-directory/warm-1.ppm"
cargo test -p dmstudio --lib profiles_metadata_bearing_png_save --locked -- \
  --ignored --nocapture --test-threads=1
npm run tauri dev
```

**Setup**: Stop any DM Studio process using the bridge before `make native`.
Use an SD 1.5 checkpoint and keep other generation workloads idle. The original
comparison used `nsfw_v10.safetensors`, SHA-256
`addc3ac90824def0cb18f18ea965c422d17d69e9c6b08686064077ee3d276a35`;
a different compatible checkpoint is useful as a smoke test but does not
reproduce those timings. The worker test runs seven worker generations and
one paired direct-bridge generation, retaining images, logs, and JSON in a
new ignored `tmp/dms062-performance/` directory. It removes any developer
`DMS_FLASH_ATTN` override for the measurement. The save test runs the desktop
core in a debug build.

**What to observe**: The worker prints `DMS062 evidence=...`, one `cold`,
one `warmup`, five `warm-*` lines with wall/text/sampling/decode times,
`context_creation_ms`, and `model_load_components_ms`; the save test prints
five `png_save_ms` values and `png_evidence=...`. In the desktop app select
the same ready model in Create,
choose 512×512, enter `a red paper kite in a blue sky`, and under Advanced set
negative prompt `blurry, low quality`, 30 steps, Guidance (CFG) 8, DPM++ 2M,
Karras, and seed 111237196 with Random seed unchecked. Generate twice,
allowing each to finish; observe previews and the saved images. If using a
stopwatch, record the boundary from clicking Generate until the saved image
appears, and label it as UI time rather than worker time.

**Pass criteria**: Both tests complete successfully. The worker reports seven
nonblank fixed-seed images, a preview for each, flash attention requested
`on` with no auto-probe, reused warm context, valid stage/clock bounds, and
direct-bridge context plus lazy-load components from the same cold generation;
the save test reads the expected embedded metadata back from five PNGs. Both
desktop generations complete with previews and visibly matching fixed-seed
images. Record the reported values and power/other workload conditions rather
than imposing a universal speed threshold.

**Fail indicators**: A test reports a missing/duplicate timing, cache or clock
inconsistency, disabled/probed flash attention, blank or changing fixed-seed
output, absent preview, or missing PNG metadata; the desktop job fails, hangs,
or produces a blank image. The measured cold model-loading components and
warm generation boundaries, comparison limitations, and a separately
reproducible ComfyUI API workflow are in the
[DMS-062 research report](research/dms-062-generation-speed.md).

**Results (macOS)**: Guarded native and isolated ComfyUI backend comparisons
passed the checks described in the report. On 2026-11-03, the owner repeated
the worker profile (21.456 s warm median), generated two desktop images in
approximately 22 s each, and confirmed matching nonblank images with previews.
The agent ran the PNG-save measurement successfully using that worker output.

### DMS-062 batched-CFG fix (owner verified 2026-11-04)

**Test command(s)**: Quit DM Studio, then run the same commands as above
(`make native` applies the patch; the worker profile re-measures).

**What to observe**: `make native` prints a `git -C …/ggml apply` line and
completes. The worker profile's warm median, then the same two desktop
generations as above.

**Pass criteria**: Worker warm median roughly 15–17 s (was about 21.5 s);
desktop generations about 16 s (was about 22 s); both desktop images nonblank,
with previews, and visibly matching each other and the earlier fixed-seed
images.

**Fail indicators**: White or uniform images (the patch is missing or a cached
kernel was used: run `make native` again), `make native` patch errors, or no
speed change.

**Owner result (native macOS, 2026-11-04)**: The owner confirmed the
batched-CFG build was verified and "seems fine." This completes the owner
verification criterion; it does not claim parity with ComfyUI or identify
the cause of the remaining performance gap.

## DMS-061 generation queue event ordering

**Test command(s)** (native macOS, repository root):

```bash
cargo test -p dmstudio-worker --test queue
npm run tauri dev
```

**Setup**: A Stable Diffusion 1.5 model must be ready in My models, and the
native worker and bridge must already be built as described in
[dev setup](dev-setup.md). This walkthrough creates images in the app's normal
output library. Choose **Advanced → Steps 50** so there is time to interact
with the queue before the first image finishes.

**What to observe**:

1. In Create, enter `queue ordering first` and select **Generate**. Once the
   result shows **Loading model…** or **Step N of 50**, it must not return to
   **Waiting in queue**. Switch to Models and back to Create while it is
   running; the running status and subsequent progress remain current.
2. Before it finishes, submit `queue ordering second` and `queue ordering
third`. Select the second job under **This session** and cancel it while it
   says **Waiting in queue**. It becomes **Cancelled** without starting.
   Choose **Retry with the same settings** and confirm the new job retains the
   same seed and waits behind the third job.
3. Select the first job and cancel it while it is running. It shows
   **Stopping…**, then **Cancelled**, and the third job starts. Let the third
   job finish and confirm it shows **Done** with its saved image; the retried
   job then starts. Cancel the retry if another output is not wanted.

**Pass criteria**: The queue test passes; no running, stopping, or finished job
returns to a stale waiting/progress state; queued and active cancellation,
retry, and the remaining job's completion behave as described. The desktop
remains responsive throughout.

**Fail indicators**: A job returns to **Waiting in queue** after it starts, a
cancelled or finished job reverts to an earlier status, progress goes
backwards, retry changes the seed, another queued job is skipped, or the UI
hangs. Repeat the walkthrough if a job completed before its cancellation was
requested.

**Recorded result (2026-11-02)**: The combined `make check` passed on macOS
with 313 Rust and 143 UI tests (16 ignored); queue UI regressions use simulated
IPC. The owner confirmed the combined native macOS walkthrough passed.
Windows/Linux verification has not been run.

## DMS-061 required files and Gallery fallback

**Test command(s)** (native macOS, repository root):

```bash
npm run tauri dev
```

**Setup**: A ready setup with stored required files and two distinct ready
models. For a safe removal, use a recognized checkpoint imported with **Keep
files where they are**; it must not be the same bytes as a ready setup's file.
Keep the original checkpoint for re-import. This walkthrough creates a saved
image in the normal output library.

**What to observe**:

1. In Models → My models, open a ready setup and select a stored entry under
   **Required files**, including by keyboard. Its source model page opens with
   the matching local details expanded; files without a known source retain
   standalone details. Closing returns focus to the setup row. An unavailable or
   unmatched entry, if present, remains informational rather than opening another file.
2. In Create, select the kept-in-place imported checkpoint, enter a prompt,
   set a fixed seed, and generate an image. Select the image in Gallery and
   leave its details selected. In Models remove that import using **Remove
   from list**, confirming that the original file will not be deleted.
3. Return to Gallery. The selected image shows a warning naming a different
   ready model and saying the new image may differ. Choose **Re-run with these
   settings**: Create shows that warning, the replacement model, the saved
   prompt, and the same fixed seed; it does not queue until **Generate** is
   selected. Compatible settings remain unchanged; otherwise the warning
   explains that the replacement's recommended defaults are used. If the
   replacement cannot use the saved negative prompt, that is explained too.
4. Re-import the original checkpoint with **Keep files where they are** and
   return to the selected Gallery image. The replacement warning disappears
   when its exact component set is ready again. If no model is ready, Gallery
   instead blocks re-run and explains why.

**Pass criteria**: File links open the correct details; a replacement is never
silent, the saved prompt and seed remain intact, incompatible settings are
explained, and nothing queues without **Generate**. Restoring the original
clears the replacement warning. The kept-in-place checkpoint is unchanged.

**Fail indicators**: A file opens the wrong details; an unavailable row acts as
a file link; an unannounced model substitution, changed prompt or seed, silent
settings reset, automatic generation, or removal of the original checkpoint.

**Recorded result (2026-11-02)**: The combined macOS `make check` passed with
313 Rust and 143 UI tests (16 ignored); UI regressions use simulated IPC. The
owner confirmed the native macOS walkthrough passed. Windows/Linux are not
verified. The Create check is not atomic with the later enqueue.

## DMS-052 deterministic flash attention

**Test command(s)** (native macOS, repository root):

```bash
make native
env -u DMS_FLASH_ATTN \
  DMS_SD_BRIDGE="$PWD/target/native/bin/libdmstudio-sdcpp-bridge.dylib" \
  DMS_SD_MODEL="$PWD/tmp/dms021-sd15.safetensors" \
  cargo test -p dmstudio-inference-worker --test native_smoke \
  flash_attention_is_deterministic_across_loads_and_can_be_disabled \
  --locked -- --ignored --nocapture
env -u DMS_FLASH_ATTN -u DMS_SD_BRIDGE npm run tauri dev
```

**Setup**: Use the pinned SD 1.5 checkpoint at `tmp/dms021-sd15.safetensors`
and an installed or imported SD 1.5 model in the app. The test starts three
fresh Metal workers and may take several minutes, especially with attention
off. It retains images and stderr under the printed
`tmp/dms052-native-attention/<run-id>/` path.

**What to observe**: The test prints `DMS052 case=default-1`, `default-2`,
and `off`, then passes. It verifies both default images are byte-identical,
each image is nonblank, the logs identify the requested mode, and no
`flash attention auto` probe appears. In the app, generate an SD 1.5 image
with a fixed prompt and seed, restart the app, and re-run it with the same
settings. Check that the images match, that Help's Seed entry explains runtime
updates can change a re-run, and that Settings has no flash-attention toggle.

**Pass criteria**: The native test and app start succeed; all three outputs
are nonblank; the two fresh default loads produce identical bytes without an
auto-probe; the app's fixed-seed re-run matches and existing generation
controls still work.

**Fail indicators**: A test timeout or failure, a probe line, mismatched
default images, blank output, a worker/runtime error, or a new Settings toggle.
The `off` override can legitimately change pixels and is not saved in image
metadata. This check does not establish reproducibility across backends,
hardware, or different runtime builds.

**Recorded agent result (2026-11-02, macOS M3 Max 48 GB, Metal)**:
Two fresh default SD 1.5 loads produced byte-identical PPMs in 26.20 and
25.73 seconds; `off` produced a nonblank, different image in 79.02 seconds.
All three logged the requested mode and no `flash attention auto` probe. An
initial `off` attempt hit the old 180-second test deadline after 179.15 seconds
of sampling; the bounded test deadline was raised to 10 minutes and the retry
passed. The times include loading and are not a controlled benchmark.

The DMS-028 worker and DMS-014 app-path suites passed all six SD 1.5 cases at
SSIM 0.9583–0.9992, with wrong-seed controls at 0.2300–0.8283 (threshold
0.90). The suites took 257.08 and 144.60 seconds respectively. DMS-039 SDXL
square/portrait/landscape/draft took 76.9/75.4/82.3/43.7 seconds; DMS-040
FLUX.1 took 95.5/75.4/75.7/43.7 seconds. Both passed previews, cancellation,
and recovery; the agent visually inspected all eight preset outputs. The saved
8-bit output checks reject blank or nearly blank images, but do not inspect
intermediate tensors for NaNs. SDXL and FLUX.1 have no calibrated reference
SSIM in these tests. Logs, including the first timeout, are retained in
`tmp/dms052-validation-20261102a/`; output reports and images are in
`tmp/dms052-parity-20261102b/`, `tmp/dms052-app-20261102b/`,
`tmp/dms052-sdxl-20261102b/`, `tmp/dms052-flux-20261102b/`, and
`tmp/dms052-native-attention/1793616647741128000-63532/`. The first
`make check` hit the pre-existing queue event-order race filed as DMS-061;
25 isolated repetitions and the complete gate retry passed.

**Owner result (2026-11-02, macOS)**: Re-running the `nsfw_v10` SD 1.5
comparison was faster (about 22 s) but still slower than StabilityMatrix
(about 12 s, same prompt and parameters); the owner approved closure. The
remaining gap is DMS-062. Windows CUDA validation is pending.

## Gallery responsiveness follow-up (2026-11-11)

**Status**: The owner confirmed improved native macOS performance and
approved the corrected buffered back-scrolling. The owner confirmed the
fixed-header scrolling check on 2026-12-02; other steps below and other
platforms were not separately confirmed.

**Test command(s)**: `npm run tauri dev` from the repository root.

**Setup**: Use an existing Gallery containing several pages of portrait and
landscape images, including large outputs. Do not remove or modify retained
test fixtures. Rebuild/relaunch the desktop core to register the new thumbnail
command. Other-platform verification remains pending.

**What to observe**:

1. Switch repeatedly between Models/Create and Gallery. Navigation and other
   controls should respond without waiting for image reads. On the first visit,
   an inventory loader may appear; each nearby card then loads independently
   without shifting its square layout.
2. Scroll and use Show more. Filters, sorting, the image count and Sync folder
   stay fixed while the cards and Show more scroll. Newly nearby cards load;
   unrelated controls remain usable. After thumbnails finish loading, scroll
   inside the Gallery cards pane down one or two pane heights and back: retained
   thumbnails must appear without another spinner. Resize the window and repeat;
   the two-viewport buffer above and below must follow the new viewport height.
   Cards farther away may reload on return. Leave Gallery while cards are
   loading, then return: no broken/revoked images or stale error messages should
   appear. Repeated browsing must not keep every previously viewed
   full-resolution PNG alive.
3. Select a portrait and a landscape image. The details preview should use the
   original resolution, show its own loader, and preserve proportions. View
   larger should show its loading label while preparing, then open the full
   original. Closing or switching tabs must not leave a dialog or loading state.
4. Verify model/date/rating filters, sorting, Show more, thumbnail blurring,
   detail ratings, both re-run actions, deletion and Sync folder still work.
   Sync must reload previews for changed files, not reuse old image URLs.
5. To exercise a missing-file error, use a disposable generated output, move
   just that PNG outside the output directory using the file manager, then
   revisit Gallery before Sync. Its card must show an error without blocking
   other cards. Restore the disposable file and Sync folder to recover.

**Pass criteria**: Navigation paints without waiting for card/detail loading;
the Gallery header stays fixed and the last cards and Show more are reachable.
Nearby cards show independent progress, full details remain sharp, errors stay
local, and existing Gallery actions work.

**Fail indicators**: App-wide freezes, every card fetching originals, blank
cards after tab switches, a clipped card list or moving Gallery header,
indefinite loaders, distorted/blurred full details, or broken
filters/re-runs/Sync.

## DMS-054–060 Help, settings, gallery, catalog details, and diagnostics

**Test command(s)** (repository root, current native OS):

```bash
npm run tauri dev
```

**Setup**: Existing portrait and landscape gallery images are useful. To verify
source-based labeling end to end, use a supported checkpoint that CivitAI
explicitly flags mature, allow mature catalog results in Settings, and download
it through DM Studio. Use a neutral prompt to generate a test image. A CivitAI
key is needed only if the creator requires sign-in. Do not share secrets or
private prompts. Existing PNGs are not rewritten; the registry can retain
separate image labels and refreshed checksum-linked source evidence.

**What to observe**:

1. **Help (DMS-054)**: Open Help, search `seed`, `scheduler`, and `memory`, then
   an unmatched term. Six chapters group the concepts; searches match both
   chapter titles and their concept text. No results shows an explanation.
   Select Model families: SDXL, FLUX, and fine-tunes appear as subsections.
   Select Inference controls: prompts, seed, sampler, scheduler and the other
   controls appear together. Select chapters from the left list: the right pane changes,
   while each pane scrolls independently without overflowing the window.
   The new chapter starts at the top; search preserves the chapter selection
   if it still matches. Help works offline and
   does not require the inference worker.
2. **Saved keys (DMS-055)**: In Settings, both providers show saved/missing
   status. A saved key/token leaves an empty, disabled input. Replace enables
   it; type a draft and Cancel to clear and lock it. Replace again and save:
   the field clears and locks. Remove changes the status to missing and enables
   entry. Restart and confirm saved status survives without showing a secret.
3. **Gallery proportions (DMS-057)**: Portrait and landscape thumbnails fit
   square cards without cropping or stretching, with empty space as needed.
4. **Content labels (DMS-056)**: A new image generated from the source-flagged
   checkpoint has a Potentially NSFW label and a blurred thumbnail. Select it:
   the full preview is clear, and metadata says "Potentially NSFW — model flagged
   by CivitAI". Settings → Gallery → Blur potentially NSFW thumbnails toggles
   only thumbnail blur and survives restart. The independent mature-catalog
   toggle does not change it. Old/unrated recorded images say Unknown, not safe.
   Review a mature-flagged CivitAI model already downloaded before this feature:
   matching old outputs should acquire a source warning without re-downloading
   weights or editing their PNGs.
   On any saved image (including `nsfw_v10` outputs), check **Mark image as NSFW**
   in Gallery: only that image becomes labeled/blurred, while its full preview
   stays clear. Uncheck it: that image is unblurred even if the source flags its
   model. Restart and verify both marks and explicit unmarks survive.
   Generate an image in Create and use the same checkbox below the completed
   result's facts. Switch to Gallery and verify it agrees; change it there and
   return to Create to verify synchronization. Other outputs from the same
   model must not inherit the manual label. Unmarked is not an assessed-safe
   state. The original PNG bytes/embedded metadata must remain unchanged.
   The checkbox occupies one line with no explanatory paragraph in Create or
   Gallery. Gallery's short facts (including Image engine, Created and Made with)
   wrap into columns as the window narrows. Checksums are initially collapsed
   under Technical details; expand it to inspect all model component checksums,
   then collapse it to recover image-preview space.
5. **Catalog details (DMS-058)**: Search either catalog. Left cards contain only
   name, creator, declared family (or a not-declared explanation), and source.
   Select a result: license/access information stays on the right, with creator
   notes below. Details show one loading state until the card and file data
   settle, then reveal both together (or a card error beside usable files).
   CivitAI version notes change with the version. Hugging Face cards use the
   pinned revision. Headings, bullets, code blocks, tables and automatic images
   are formatted, not raw Markdown/HTML. There is no generic "About this model"
   heading or nested vertical description scroller: scroll the pane through the
   description, then Files immediately after it. Wide code or tables may scroll
   horizontally within their own blocks, but the pane itself must not have a
   horizontal scrollbar or clip the compatibility button. Check this at normal
   and narrow window widths using a long README with tables and illustrations.
   Select a file or run compatibility: already loaded illustrations must not
   flash or restart, and failed-image placeholders must not retry on each update.
   Missing descriptions leave no empty placeholder section. User-clicked HTTPS
   links open in the system browser. Image failures
   have readable placeholders; blocked/oversized cards show explicit errors.
   No scripts, embedded frames, event handlers or unsafe URLs may execute.
6. **Compatibility (DMS-059)**: With no files selected, Check compatibility is
   disabled. Select two eligible files, leaving another unselected. Run checks:
   "Checked X of Y selected files" replaces the button label and each row updates
   independently, without a new status paragraph or button/file-list movement.
   The unselected file remains unchecked. Change CivitAI versions during a
   check: old results must not populate the new version. Close details during
   a check: later results must not reopen it.
7. **Logs (DMS-060)**: Open Settings → Advanced diagnostics. Inspect the displayed
   directory (`~/Library/Logs/com.dmstudio.desktop/` on macOS) and `dmstudio.log`.
   Startup includes `event=app_starting` and `event=app_ready`; generation
   includes `generation_started` and `generation_finished` with success and
   `duration_ms`. A download attempt records its lifecycle. UI requests record
   categories and elapsed times, not arguments. Restart and confirm logging
   continues. Inspect locally for any typed test secret/prompt or full model
   path: none should appear in these files. Do not confuse separate terminal
   output/worker stderr with these filtered log files.

**Pass criteria**: Every observation above holds, including saved status across
restart, clear selected previews, selected-file-only checks, and persisted local
logs with no sensitive payloads. Regression checks: model download, Create,
Gallery re-run, cancellation, and theme selection still work.

**Fail indicators**: A saved secret appears or remains editable without Replace;
thumbnails crop/stretch or a selected preview stays blurred; unknown content is
claimed safe; an unselected file is checked; old-version results appear; catalog
scripts/embedded frames execute; image-only labels affect sibling outputs or
disappear after restart; sensitive inputs appear in application log files; or
startup, generation, or existing navigation fails.

**Verification**: Automated checks are recorded in STATUS. On 2026-11-02, the
owner confirmed completing the manual verification for DMS-054–060 on native
macOS. Windows/Linux checks remain pending.

## DMS-016 CivitAI search and downloads

See [ADR-026](decisions/0026-civitai-catalog-integration.md).

**Test command(s)** (native macOS, repository root):

```bash
make check
cargo test -p dmstudio --lib live_civitai_detection_coverage -- --ignored --nocapture
npm run tauri dev
```

**Setup**: Network access. Optionally, use a CivitAI account to create an API
key (CivitAI → Account settings → API keys) and a model whose creator requires
sign-in. DreamShaper (model `4384`, version `128713`,
`dreamshaper_8.safetensors`, about 2.0 GiB) is a public SD 1.5 checkpoint with
no sign-in. To test signed-in coverage, set `DMS_CIVITAI_API_KEY` for the live
test. Never paste the key into an issue or log.

**What to observe**:

1. **Unified search.** In Models → **Find a model**, search `dreamshaper`. The
   hint says both catalogs are searched. One list mixes **Hugging Face** and
   **CivitAI** badges. CivitAI rows show the creator, the declared base model,
   and source. License/access warnings now live in the details pane. The note "Models CivitAI marks as mature are hidden.
   Change in Settings" appears. Search results do not load thumbnails; selected-version examples in model details are
   covered by [DMS-065](#dms-065-civitai-examples-and-shared-image-viewer).
2. **Details.** Open **DreamShaper**. The pane shows a CivitAI badge, **View
   on CivitAI** (opens the system browser at that version), Creator,
   Commercial use, and Declared base model, plus a **Version** selector when
   there are several. Files show format, precision, and size. Pickle,
   training-data, VAE, or unscanned files are disabled with a reason.
3. **Check compatibility.** Select the desired file, then click **Check compatibility**. Only selected headers are
   read; the call takes seconds, not a full download. `dreamshaper_8.safetensors`
   shows "Compatible · ready to generate after download (Stable Diffusion
   1.5 …)".
4. **Download.** Keep the file selected, click **Download selected files**
   beside **Check again**, review the creator permissions in the dialog,
   tick "I reviewed the creator's permissions…", and **Add 1 file to queue**.
   My models → Downloads shows progress, then
   the file appears under Files as Downloaded and Ready to generate. In
   Create, the file generates an image.
5. **Sign-in required.** Without a saved key, open a model whose files need
   sign-in, select its file, and click **Check compatibility**. Its files say "CivitAI file
   inspection requires sign-in. Save a CivitAI API key in Settings, then
   retry." Save a key in Settings → Connected catalogs → **CivitAI**; the
   status reads "API key saved on this device" and the field clears. **Check
   again** now succeeds. **Remove API key** removes it.
6. **Mature toggle.** Settings → Connected catalogs → **Mature content**:
   "Show models CivitAI marks as mature (NSFW)" is unchecked on a fresh
   profile. Turn it on and search again: the hidden-models note disappears
   and flagged models show **Marked mature by CivitAI** in their details. Turn it off: they disappear
   again. The setting persists after restarting the app.
7. **Per-source errors.** Disconnect the network and search: each catalog
   reports its own error. With only one catalog failing (for example, a CivitAI
   outage), the other's results still show.
8. **Live coverage.** The ignored test prints one line per file and two
   tables, by file format and by declared base model. The `nsfw` assertion
   holds for every result.

**Pass criteria**: Results from both catalogs appear in one list with badges,
and search results do not load CivitAI images. Mature models stay hidden until enabled.
Header checks run without a full download. The downloaded file is verified,
appears in My models, and generates. Sign-in failures name the CivitAI API key,
and the key is never displayed. The live test passes.

**Fail indicators**: A CivitAI image loads in a search result. A mature-flagged model appears
or opens while the setting is off. Selecting a pickle or unscanned file is
possible. A download proceeds after the file's checksum changed. Errors
mention Hugging Face for a CivitAI problem, or show the key. A search failure
in one catalog hides the other's results.

**Measured coverage (2026-11-01, macOS, no API key)**: default corpus (six
queries — `stable diffusion 1.5`, `sdxl`, `flux`, `realistic`, `anime`,
`pony` — five top checkpoint results each, newest version only), 30 models
and 45 files:

| File format  | Outcome                                        | Files |
| ------------ | ---------------------------------------------- | ----- |
| SafeTensor   | Detected SD 1.5, ready to generate             | 5     |
| SafeTensor   | Detected SDXL, ready to generate               | 8     |
| SafeTensor   | Unsupported (SD 2.1; correctly not claimed)    | 3     |
| SafeTensor   | Unchecked: creator requires sign-in            | 16    |
| GGUF         | Unchecked: creator requires sign-in            | 2     |
| SafeTensor   | Not downloadable: not a checkpoint (e.g. VAE)  | 4     |
| PickleTensor | Not downloadable: pickle format or not a model | 4     |
| Other        | Not downloadable: training data or other files | 3     |

Of the 16 downloadable files that could be read without signing in, 13 were
detected and ready (all SD 1.5 or SDXL, including Pony-tagged SDXL fine-tunes), 3 were
correctly reported as unsupported, and none was misclassified. Files declared
as FLUX.1, FLUX.2, Illustrious, and Pony V7 all required sign-in, so their
coverage is unmeasured without a key. A single FLUX.1 diffusion-model file
would remain detection-only (DMS-050). This is a small, popularity-ranked corpus,
not a release coverage gate. Rerun with `DMS_CIVITAI_API_KEY` to measure the
sign-in-required files.

**Recorded result (2026-11-02, agent, Windows)**: The unsigned live test
returned the same aggregate for 30 models and 45 files: 13 ready, 3 correctly
unsupported, 18 requiring sign-in, and 11 not downloadable. An isolated
native Tauri/WebView check showed both catalogs in one public search, no
mature results or preview images with the setting off, and DreamShaper header
compatibility. The mature setting persisted across restart. The public Hugging
Face search/inspect/download/register test also passed. Logs and desktop
screenshots are in `tmp\windows-validation-20261102\`. A full CivitAI file
download, signed-in coverage, and owner Windows walkthrough were not run.

**Owner result (2026-11-02, macOS)**: "mostly seems fine". The owner reported
that generation with a downloaded CivitAI SD 1.5 checkpoint was much slower than
StabilityMatrix. That comes from the runtime's flash-attention probe, not the
catalog (DMS-052).

## DMS-065 CivitAI examples and shared image viewer

See the approved metadata, image-rating, and best-effort re-run policies in
[ADR-026](decisions/0026-civitai-catalog-integration.md).

**Test command(s)** (native macOS, repository root):

```bash
make check
npm run tauri dev
```

**Setup**: Network access and a public CivitAI model version with example
images. Have at least one supported ready local model; optionally keep the
exact source checkpoint for comparison. To test no-ready retention, temporarily
remove model files through the app or use an otherwise empty local library.
No catalog key is needed for public examples.

**What to observe**:

1. In Models → **Find a model**, open a CivitAI model. Its **Examples** section
   appears above **Files** and loads only for the selected version. Change
   versions while loading; old examples must not replace the new selection.
   Scroll the continuous side-by-side image strip using a trackpad or its
   horizontal scrollbar; no previous/next buttons should appear. Focus an
   image and use Left/Right arrows and Home/End to move between images,
   including those initially offscreen. Select a later image and confirm its
   matching image and metadata open. A version with no
   images reports that clearly while Files remains usable; failed image loads
   do not break model details.
2. With examples rated 2 and greater than 2, confirm the former is not flagged
   or blurred and the latter is marked Potentially NSFW and blurred when
   mature-image blurring is enabled. Toggle the existing blur preference and
   confirm the flagged thumbnail follows it without changing the model-level
   mature-catalog setting. A missing image rating remains Unknown. Open the
   examples: each image is intentionally revealed, its rating is visible, and
   only metadata actually returned by CivitAI is shown. Record unavailable
   rating fixtures as not run.
3. Check the dialog's metadata and provenance, including prompt, negative
   prompt, seed, sampler/scheduler, steps, guidance, model/version, generation
   dimensions, image dimensions, resources, and CivitAI source. Any absent
   value says it was not provided; generation dimensions are not confused with
   the example image's dimensions.
   Open OmnigenXL (model 203014, version 228559) if still publicly available;
   its examples must load despite seeds larger than u32. Confirm a source seed
   such as `369558361399480` is displayed unchanged, a metadata warning explains
   the unsupported local range, and re-run preparation remains enabled after
   local availability is checked. Other unusable
   optional metadata must produce visible warnings without hiding valid images
   or silently substituting defaults. Its examples with CivitAI rating 16
   must also remain viewable and follow the existing blur preference.
4. Confirm **Prepare re-run in Create** is enabled after availability is
   checked, even if the source checkpoint is not installed. With the exact
   ready checkpoint, it is preferred; otherwise Create selects the first
   ready local model and explicitly identifies the substitution. Compatible
   parameters copy individually, including valid non-preset sizes and known
   combined names such as Euler a Karras. Missing text stays blank;
   unsupported/missing controls use local defaults with notices. Unsupported
   seeds become Random seed with an explanation, without altering the source
   seed displayed in the dialog. LoRAs and other unsupported resources are
   disclosed but never applied. Change the local model in Create: prompt,
   negative prompt, seed, size, steps, guidance, sampler, and scheduler
   remain unchanged. If any are incompatible, they stay visible, an
   explanation identifies them, and Generate stays disabled until corrected.
   A fixed-guidance model must allow correcting an incompatible retained value;
   unsupported sampler/scheduler choices must be labeled, not silently shown
   as a different choice. A model that does not use a negative prompt disables
   it without deleting the text; switching back restores it.
   With no model ready, Create retains editable prompt/negative prompt and
   source parameters, shows a Go to Models action, and disables Generate.
   Add/restore a ready model and return to Create: compatible source settings
   appear without losing text edits. No download or generation starts during
   any handoff or model selection. Explicit Generate is always required.
5. In Create, confirm a running preview has no **View larger** action. After
   completion, use its top-left **Open image details** action.
   Confirm the shared dialog preserves aspect
   ratio, displays the image's available generation metadata, and closes with
   the **X** (accessible name **Close image details**). In Gallery, select a saved image and use the same
   action. Confirm its dialog shows saved-image metadata while the inline
   details and re-run/delete/reveal controls remain usable after closing.
   Scroll the history pane and confirm **+ New Session** stays at its top.
   Select it after editing controls or preparing a re-run: the selected result
   clears, prompt/negative prompt are blank, the first ready model and its
   default settings are selected, Random seed is enabled, and Advanced is
   collapsed. History and running jobs remain; selecting an old history card
   shows its result again. Leave and return to Create: the reset form must
   not restore the old re-run. A new image starts only on explicit Generate.
   Select a history card after changing the right-hand controls: its prompt,
   negative prompt, model, dimensions, steps, guidance, sampler, scheduler,
   and fixed seed must be restored. Completed cards use Gallery re-run checks;
   replacements or defaulted settings must be explained in Notes. Select a
   queued/running/failed card too; it restores compatible recorded settings
   without submitting a new job. Quickly switch cards or select New Session
   while a check is pending; a late check must not overwrite the new selection.
   After showing one generated output in Create, prepare a different image
   from Gallery and then from a CivitAI example. Each handoff must show its own
   source image, not the previous output, with a source/reference label.
   It is a reference only, not an image-to-image input. Leave and return to
   Create; the source remains. Generate replaces it with the new job's preview;
   New Session clears it. An unavailable source image shows an error without
   displaying the unrelated previous output.
6. Use keyboard navigation to open and close each dialog. Focus stays inside
   while open, Escape closes it, and focus returns to the opener. At a narrow
   window width, the image and information pane stack without obscuring
   controls. Check portrait, very tall portrait, and landscape images at both
   wide and narrow widths: the entire image must fit without cropping or
   distortion, the X stays visible, and long metadata scrolls independently
   without pushing the image beyond the dialog. While it is open, scroll over
   the image, backdrop, and information pane (including beyond its ends):
   background Models/Create/Gallery scrollbars must remain stationary.
   Close with X or Escape: background scrolling must resume at its prior
   position. Verify both light and dark themes.
7. In Create, resize from a normal window to the native minimum 960×640.
   Session history is left, preview center, and controls right. Add several
   session jobs and expand Advanced and Notes. Scroll each pane: the whole
   Create tab must not move and Generate must stay visible at the bottom of
   its controls box. Tall live previews and finished images must be contained
   within a maximum `min(52dvh, 560px)` height, not stretch the page; View
   larger still opens the shared dialog. Notes starts collapsed with a count;
   opening it reveals preparation/default warnings, while blocking errors
   remain visible outside it. Square/Portrait/Landscape are the only shape
   presets. Select each and verify Width/Height update; enter a supported
   custom size (for SD 1.5, 640×960) and confirm those dimensions reach the
   generated job. Out-of-range, empty, or off-multiple dimensions must block
   submission rather than queue an invalid job. Switching presets restores
   their dimensions in both inputs.

**Pass criteria**: Version examples remain scoped to the selected model and
version. The image rating and blur preference work independently of the
model-level mature filter. The shared dialog is accessible from all three
entry points, contains the full image, and preserves each surface's existing
actions. Unusable optional metadata never hides a valid image, and source
seeds remain unchanged. Re-run prefers the exact ready model, otherwise
explains the first-ready substitution and every default/ignored resource.
No-ready preparation retains source parameters with Generate disabled.
The dialog prevents background scrolling while its information pane scrolls
independently, and restores normal scrolling on close. Preparation never
downloads or starts generation automatically.
Create has no document-level overflow at the native minimum window size;
history/settings scroll separately, Generate remains pinned, and custom
dimensions are visible/editable and validated.

**Fail indicators**: A stale version's examples replace the selected version;
an unknown rating is presented as safe; a model-level flag is treated as an
image rating; image metadata is invented; substitution/defaults or ignored
resources are not explained; Generate is enabled without a ready model;
invalid optional metadata hides all examples; a source seed is
rounded or silently replaced; background scrolling moves while the dialog
is open or stays locked after close; the dialog crops a portrait, loses focus, fails to close, or obscures
controls at narrow widths; Create starts generation or downloads files during
the handoff.
Whole-Create scrolling, a disappearing Generate button, a tall preview
stretching the page, lost custom dimensions, invalid dimensions reaching a
job, or preparation Notes initially expanded also indicate failure.

**Verification**: The follow-up `make check` passed on 2026-11-04 with 324 Rust
and 172 UI tests (20 ignored). A temporary native helper invoked the real
application client against OmnigenXL model 203014/version 228559 and accepted
all ten images, including rating 16, unchanged large seeds, and explicit
metadata warnings. Chromium rendered the actual shared dialog with synthetic
896×1152, 512×2048, and 2048×512 images at 1440×900 and 500×700 viewports;
image elements stayed within the stage and viewport with `object-fit: contain`,
and metadata scrolled independently. A ten-image strip using the real styles
preserved aspect ratios and scrolled horizontally without page overflow at
both widths. Follow-up Chromium wheel checks used the actual portaled viewer
at 1440×900 and 500×700: background scrollTop remained 120 while scrolling
the image stage and information pane (including beyond its boundary);
metadata scrolled from 0 to 600. After closing, prior body/root overflow
values were restored and background scrolling advanced from 120 to 720.
UI regressions cover missing-original-model fallback, no-ready retention and
later readiness, explicit local selection, unchanged reviewed settings on
re-entry, capability changes, conservative combined sampler names, and no
automatic downloads/generation.
The owner confirmed the native Tauri walkthrough and the model-switch
correction passed on 2026-11-05. Windows/Linux verification remains pending.

**Latest Create layout revision**: Per owner request, only Create/Help tests
(56 passed), TypeScript, changed-frontend lint/format, and a focused Chromium
check were run; the full gate/Rust suites were not rerun. The real Create
component with synthetic 40-job history, tall preview, and long notes was
checked at 1600×1000 and 960×640: document height equaled viewport height,
history/settings scrolled independently, Generate's position stayed fixed,
and preview height was bounded to 520px / 332.8px respectively. View larger
opened and closed successfully. This is layout evidence, not native generation
verification. Native owner walkthrough remains pending.

## DMS-040 FLUX.1 schnell multi-file setup

**Test command(s)** (native macOS, repository root):

```bash
make check
make native
# The four pinned FLUX.1 schnell files (about 23.2 GB); skips verified files.
mkdir -p tmp/dms040 && for f in \
  "comfyanonymous/flux_text_encoders/resolve/6af2a98e3f615bdfa612fbd85da93d1ed5f69ef5/clip_l.safetensors" \
  "comfyanonymous/flux_text_encoders/resolve/6af2a98e3f615bdfa612fbd85da93d1ed5f69ef5/t5xxl_fp16.safetensors" \
  "Comfy-Org/Z-Image-Turbo/resolve/6fc90a3b1b653e935a0d175e260736de25b84df5/split_files/vae/ae.safetensors" \
  "leejet/FLUX.1-schnell-gguf/resolve/c7f665ddaf9f197ff493f41fc211f5480f5f19ac/flux1-schnell-q8_0.gguf"; do
  curl -L --fail -C - -o "tmp/dms040/${f##*/}" "https://huggingface.co/$f"; done
shasum -a 256 tmp/dms040/*.safetensors tmp/dms040/*.gguf
DMS_TEST_RUN_ID="dms040-$(date +%s)-$$" DMS_FLUX_DIR="$PWD/tmp/dms040" \
  cargo test -p dmstudio --lib --locked flux_app_path -- --ignored --nocapture
npm run tauri dev
```

**Setup**: Expected checksums: `clip_l.safetensors`
`660c6f5b1abae9dc498ac2d21e1347d2abdb0cf6c0c0c8576cd796491d9a6cdd`,
`t5xxl_fp16.safetensors`
`6e480b09fae049a72d2a8c5fbccb8d3e92febeb233bbe9dfe7256958a9167635`,
`ae.safetensors`
`afc8e28272cd15db3919bacdb6918ce9c1ed22e96cb12c4d5ed0fba823529e38`,
`flux1-schnell-q8_0.gguf`
`098c424cfa97526d9227da984563ad1509298f7573458ed210cd5ba0220ab635`. All four
are public, ungated, and Apache-2.0; no credentials are needed. The automated
test reads the large files in place and makes an isolated 320 MiB VAE copy for
the missing-component check. The in-app download needs about another 23.2 GB free; delete
`tmp/dms040/` first if space is short. Expect about 10 minutes for the
automated test and roughly 24 GB of unified memory while generating.

**What to observe**:

1. **Automated app path.** The test prints the partial-setup message
   (`… Missing: CLIP-L text encoder, T5-XXL text encoder, VAE.`), the
   missing-VAE error (`… Missing: VAE.`), then
   `DMS040 case=<square|portrait|landscape|draft> size=<W>x<H> seconds=<s> preview_step=Some(4) …`
   four times, `DMS040 previews streamed: true`, and `after-cancel`, and
   passes. From empty app data it records the four files the way a completed
   setup download does. Create rejects guidance 3.5. Hiding the VAE file makes
   the setup unready and names the VAE. Each case runs through Create's
   validation, the queue, the worker loading the four components, and PNG
   saving with all four components in the metadata. An 8-step job is cancelled
   after its first step without an image, and a following job completes.
   Open the four PNGs in `tmp/<run-id>/dms040-app-path/outputs/` and confirm
   they show the prompts (lighthouse, astronaut, misty valley, fox) and are not
   black, noise, or washed out.
2. **Setup before download.** In Models → **My models**, a **FLUX.1 schnell**
   setup is listed after Stable Diffusion XL, `experimental`, license hint
   `apache-2.0`. Its plan lists four files with their roles and sources, about
   21.6 GiB in total, and a memory estimate labeled as an estimate. Create lists
   it under **Setups** as needing files.
3. **Download.** Confirm the setup download. All four files download with
   per-file progress and checksum verification. Pause or cancel one file and
   check that Create says which part is missing (for example **Missing: T5-XXL
   text encoder.**); resume and finish.
4. **Create.** Select **FLUX.1 schnell**: 1024 × 1024 (Square), Portrait,
   Landscape, and Draft presets; Advanced shows 4 steps, **Guidance (CFG)** 1
   read-only with "Fixed at 1 for this model.", sampler Euler, scheduler
   Normal, and a disabled negative prompt with "This model doesn't use a
   negative prompt." Generate a square image: progress reaches 4/4, previews
   update, and the image matches the prompt. Cancel a running job; the next
   job works.
5. **Gallery.** The FLUX.1 image lists **Diffusion model**, **CLIP-L text
   encoder**, **T5-XXL text encoder**, and **VAE** checksums instead of one
   model-file checksum. **Re-run with these settings** is ready and reproduces
   the same image with the same seed.
6. **Missing file.** Quit the app, move one of the setup's stored files (for
   example the VAE) out of app data, and restart. Create shows the setup as
   needing files and names the VAE; Gallery warns if another ready model is
   offered, or blocks re-run if none is ready. Restore the file.
7. **Regression.** SD 1.5 and SDXL setups and recognized single-file
   checkpoints still generate; a recognized FLUX.1 file in My models remains
   incomplete (a diffusion model alone can't generate).

**Pass criteria**: The automated test passes with four visibly correct images.
The FLUX.1 schnell setup downloads, names missing parts, generates every preset
with previews and cancellation, records every component, and re-runs exactly.
Guidance is fixed at 1 and the negative prompt is unavailable. Expect about 50 s
for Draft and 90–100 s for a 1024-pixel image on an M3 Max, plus about 40 s to
load the model for the first job.

**Fail indicators**: Black, noise, or garbled images; a worker crash or
out-of-memory failure; a ready setup with a missing component, or a generic
"model file" error instead of the component's name; the negative prompt or
guidance editable for FLUX.1; a re-run silently using a changed component set;
single-checkpoint setups or files behaving differently.

**Coverage limits**: Agent-run app-path tests cover macOS Metal and the Windows
RTX A1000 CUDA device; the owner Windows desktop walkthrough remains pending.
FLUX.1 dev, distilled guidance, a flow-shift override, LoRA, an fp8 T5, and
generating with recognized FLUX.1 files (which need companion files) are not
supported. No reference parity or measured fit profile.

**Recorded result (2026-11-01, agent, macOS M3 Max 48 GB, Metal)**: All four
files downloaded with the pinned checksums. `flux_app_path` passed in 582 s
(`tmp/dms040/app-path.log`): square 135.3 s (including the first model load),
portrait 96.2 s, landscape 93.5 s, draft 51.3 s, each with previews through
step 4; cancellation and a following job (126.9 s) behaved as expected. All
four images were visually correct. The worker's physical footprint, sampled with
`footprint(1)` at GB resolution, peaked at about 23 GiB
(`tmp/dms040/footprint.log`). After the owner-requested refactor (slot-list
bridge, family `required_components`), the test passed again in 454 s with
identical images (same luma statistics): square 90.1 s, portrait 74.0 s,
landscape 75.8 s, draft 44.9 s, after-cancel 101.2 s
(`tmp/dms040/app-path-2.log`; a warm file cache likely explains the faster
times). The owner then tested FLUX.1 schnell in the desktop app and approved
it, noting it feels slow (about as slow as SDXL or slower); speed is DMS-051.

**Recorded result (2026-11-02, agent, Windows 11, RTX A1000 4 GiB, CUDA)**:
All four pinned files matched their checksums. `flux_app_path` passed in 338.6 s:
square 74.9 s, portrait 54.4 s, landscape 47.9 s, draft 25.8 s, with previews
through step 4. Missing-component errors, cancellation, and a following
generation (86.0 s) passed. The agent visually inspected the four preset
images. Evidence: `tmp\windows-validation-20261102\flux-app-path.log`,
`tmp\dms040-app-path\report.json`, and `tmp\dms040-app-path\outputs\`.

## DMS-039 SDXL setup and family defaults

**Test command(s)** (native macOS, repository root):

```bash
make check
make native
# Pinned SDXL base 1.0 checkpoint (6.9 GB); skip if already present.
mkdir -p tmp/dms039 && curl -L --fail -C - -o tmp/dms039/sd_xl_base_1.0.safetensors \
  "https://huggingface.co/stabilityai/stable-diffusion-xl-base-1.0/resolve/462165984030d82259a11f4367a4eed129e94a7b/sd_xl_base_1.0.safetensors"
shasum -a 256 tmp/dms039/sd_xl_base_1.0.safetensors
DMS_TEST_RUN_ID="dms039-$(date +%s)-$$" \
  DMS_SDXL_MODEL="$PWD/tmp/dms039/sd_xl_base_1.0.safetensors" \
  cargo test -p dmstudio --lib --locked sdxl_app_path -- --ignored --nocapture
npm run tauri dev
```

**Setup**: The checksum must be
`31e35c80fc4829d14f90153f4c74cd59c90b779f6afe05a74cd6120b893f7e5b`. Free disk:
about 14 GB for the automated test (it copies the checkpoint temporarily) and
about 7 GB for the in-app download. The checkpoint is public and ungated,
licensed `openrail++`; confirm the license suits your use. No credentials are
needed. The automated test takes about 5 minutes on an M3 Max.

**What to observe**:

1. **Automated app path.** The test prints
   `DMS039 case=<square|portrait|landscape|draft> size=<W>x<H> seconds=<s> preview_step=Some(<n>) …`
   four times and passes. Starting from empty app data, it records the
   checkpoint the way a completed setup download does. Create rejects a
   1600-pixel-wide request. Each case goes through Create's request validation,
   the queue, the worker, and PNG saving with SDXL setup revision 1 metadata. A
   fourth job is cancelled after two steps without saving an image, and a short
   job afterwards completes. Images and `report.json` are kept in
   `tmp/<run-id>/dms039-app-path/`; open the four PNGs and confirm they show
   the prompts (lighthouse, astronaut, misty valley, fox) and are not black,
   noise, or washed out.
2. **Setup before download.** In Models → **My models**, a **Stable Diffusion
   XL** setup is listed after Stable Diffusion 1.5. Its detail shows
   `sd_xl_base_1.0.safetensors` from `stabilityai/stable-diffusion-xl-base-1.0`,
   about 6.5 GiB, license hint `openrail++`, status `experimental`, and a memory
   estimate labeled as an estimate. Create lists it under **Setups** as needing
   files.
3. **Pre-download check.** **Find a model** → open
   `stabilityai/stable-diffusion-xl-base-1.0` → **Check compatibility**:
   `sd_xl_base_1.0.safetensors` shows **Compatible · ready to generate after
   download (Stable Diffusion XL checkpoint)**.
4. **Download and generate.** Download the setup (or import
   `tmp/dms039/sd_xl_base_1.0.safetensors` and keep it in place). The setup row
   reads **Ready to generate**. In Create, choose **Stable Diffusion XL**:
   defaults are 1024 × 1024, 20 steps, CFG 7, Euler a, Normal, and the size
   presets are Square 1024 × 1024, Portrait 832 × 1216, Landscape 1216 × 832,
   and Draft (lower quality) 768 × 768. Generate one image at each preset; the
   image is centered horizontally in the result panel, and Draft is noticeably
   faster. Progress and previews update, and each
   image appears in Gallery with the setup's settings.
5. **Cancellation.** Start another image and **Cancel** it mid-run: it
   becomes cancelled and saves no image. The next image completes. (Create
   offers sizes only through the presets; the automated test covers the
   refusal of out-of-range sizes.)
6. **Community checkpoint (optional, about 6.9 GB).** Check compatibility on
   `SG161222/RealVisXL_V4.0` → `RealVisXL_V4.0.safetensors`; it shows
   **Compatible**. If downloaded, it reads **Ready to generate · Stable
   Diffusion XL checkpoint**, appears in Create under **Your files** with
   "Uses the Stable Diffusion XL default settings (revision 2)", and generates.
7. **Still excluded.** Check compatibility on
   `stabilityai/stable-diffusion-xl-refiner-1.0` → `sd_xl_refiner_1.0.safetensors`
   and `diffusers/stable-diffusion-xl-1.0-inpainting-0.1` →
   `unet/diffusion_pytorch_model.fp16.safetensors`; neither is compatible. SD
   1.5 generation still works.

**Pass criteria**: The automated test passes with four visibly correct images.
The SDXL setup and recognized SDXL checkpoints generate in Create with the
defaults and presets above; previews, cancellation, and out-of-range errors
behave as for SD 1.5. Expect about a minute per 1024-pixel image on an M3 Max
(roughly 5× an SD 1.5 512-pixel image) and about 40 s for Draft.

**Fail indicators**: Black, grey, or noise images (fp16 VAE overflow); a worker
crash or out-of-memory failure at 1024 pixels; the setup or a recognized SDXL
checkpoint missing from Create; SD 1.5 presets or limits on an SDXL model; an
SDXL refiner or inpainting file labeled compatible; SD 1.5 behaviour changed.

**Coverage limits**: Agent-run app-path tests cover macOS Metal and the Windows
RTX A1000 CUDA device; the owner Windows desktop walkthrough remains pending.
Distilled checkpoints (Turbo, Lightning) and fine-tunes that expect other
settings start from these defaults and may give poor images. No reference
parity, measured fit profile, refiner, or separate VAE.

**Recorded result (2026-11-01, agent, macOS M3 Max 48 GB, Metal)**: The
checkpoint downloaded with the pinned checksum. `sdxl_app_path` passed twice
with identical images (fixed seeds): square 71.9/70.9 s, portrait 67.0/65.8 s,
landscape 66.6/68.9 s (20 steps each), with previews through step 20. The cancellation and follow-up job behaved as expected, and
all three images were visually correct. The worker's physical footprint,
sampled with `footprint(1)`, peaked at about 7.6 GiB (7,751 MB). Log:
`tmp/dms039/app-path.log`. After the owner asked for a smaller size, a 768 × 768
Draft preset was added and the test passed again with four presets
(`tmp/dms039/app-path-draft.log`; the draft image was visually correct). With
the pinned runtime's `sd-cli` on an otherwise idle GPU, 20 steps took: SD 1.5
512 × 512 about 14 s; SDXL 768 × 768 about 39 s; SDXL 1024 × 1024 about 61–67 s,
of which VAE decoding is about 10 s. Flash attention on saved about 8% and
CPU-compatible noise made no measurable difference. App-path runs were slower
when the GPU was shared (draft 55 s, landscape 85 s). The owner's desktop
check found the result image left-aligned; it is now centered.

**Recorded result (2026-11-02, agent, Windows 11, RTX A1000 4 GiB, CUDA)**:
The pinned checkpoint matched its checksum. `sdxl_app_path` passed in 330.7 s:
square 79.6 s, portrait 69.6 s, landscape 69.9 s, draft 44.6 s, with previews
through step 20. Cancellation and the next generation passed. The agent
visually inspected the four preset images. Evidence:
`tmp\windows-validation-20261102\sdxl-app-path.log`,
`tmp\dms039-app-path\report.json`, and `tmp\dms039-app-path\outputs\`.

## DMS-046 window chrome, icon, and appearance

**Test command(s)** (from the repository root):

```bash
npm run tauri dev
```

**Setup**: Native macOS baseline with existing app data. Quit any running
DM Studio dev instance first. Tauri reads window and icon configuration at
startup, so hot reload doesn't apply it. If the Dock still shows the old icon,
quit the app and run `killall Dock` to refresh the icon cache.

**What to observe**:

1. **Startup**: The window opens maximized (zoomed to fill the screen, not in
   a separate full-screen Space). The Dock icon is the tilted "D" mark on a dark
   rounded square, not the old "M.". In `npm run tauri dev`, the Dock label is
   the executable name `dmstudio`. macOS takes the name from an app bundle, and
   Cargo binary names can't contain spaces. Check the name with the packaged
   app (see **App name** below).
2. **Title bar (macOS)**: Native traffic lights sit at the top left inside a
   thin strip, with "DM Studio" centered across the window width. Drag the
   strip to move the window; double-click it to zoom and restore. The traffic
   lights work and don't overlap the sidebar brand or navigation.
3. **No repeated headers**: Models, Create, Gallery, and Settings start
   directly with their content. On Models and Gallery (with images), the
   list/detail panel fills the window; the space below it equals the space
   above it, with no empty band at the bottom. "A good image starts with the right model.",
   the other intro lines, and "Local image studio" are gone. Empty states and
   subsection labels (for example _My models_, _Size_, _Images you create
   appear here._) remain. With VoiceOver (⌘F5), each page is still announced
   by its name as a heading.
4. **Minimum size**: Restore the window and drag it as small as possible. It
   stops at 960×640. On each tab, navigation shows full labels, and Settings
   stays at the bottom of the sidebar. Content and primary actions
   (**Find a model**, **Generate**, **Go to Create**, theme buttons) are
   visible or reachable by vertical scrolling, with no horizontal scrollbar,
   clipping, or overlap.
5. **Settings layout**: Settings shows **Appearance**, then **Connected
   catalogs** (token controls unchanged), then **Device profile** (with
   **Hardware details**), then a closed **Advanced diagnostics** disclosure.
   "At home on your desktop." and "not available in this version" are gone.
6. **Theme**: In Appearance, choose **Light**. The whole app and the native
   title-bar strip turn light immediately. Choose **Dark**, then switch macOS
   to Light in System Settings → Appearance. DM Studio stays dark. Choose
   **System**. DM Studio follows the OS and changes live when macOS switches
   between Light and Dark.
7. **Persistence**: Choose **Dark**, quit (⌘Q), and relaunch. The app opens
   dark with no light flash, and **Dark** is selected. Repeat with **Light** and
   **System**.
8. **Keyboard**: Tab to the theme control. A visible focus ring appears, arrow
   keys move between System/Light/Dark, and the choice applies. **Skip to
   content** stays hidden until focused and then appears below the title strip.

**App name** (packaged app): Quit every running DM Studio instance; both share
app data. Then run:

```bash
cd apps/desktop
npx tauri build --debug --bundles app --config '{"bundle":{"active":true}}'
open "../../target/debug/bundle/macos/DM Studio.app"
```

The Dock tooltip, the app menu, and ⌘Tab show **DM Studio** with the "D"
icon. This is a debug bundle without the inference worker; Create reports the
runtime as unavailable, which is expected. Quit it before returning to
`npm run tauri dev`.

**Pass criteria**: All observations hold on macOS. Downloads, generation,
gallery, and catalog-token behavior are unchanged.

**Fail indicators**: The title is left-aligned or missing. The window can't be
dragged by the strip. The traffic lights overlap content. The old "M." icon
still appears after a fresh launch. The window opens unmaximized or shrinks
below 960×640. An empty band remains below the Models or Gallery panel. The
packaged app's Dock name isn't "DM Studio". Content clips or scrolls horizontally at the minimum size. A
theme choice doesn't apply everywhere, isn't restored after relaunch, or
System doesn't follow OS changes. The app flashes the wrong theme at launch.
Settings loses token or device controls.

**Platform notes**: On Windows, expect the native title bar with the title on
the left, controls on the right, a maximized start, the new taskbar icon, and
the same minimum size. On Linux, expect the window manager's native
decorations. Record those results separately.

**Verification state**: Owner approved on native macOS on 2026-11-01, after
the full-height panel fix. Agent-run `make check` passed (244 Rust, 83 UI). A
browser layout check with simulated IPC at 960×640 (`tmp/dms046-*.png`)
covers layout and theme tokens only, not native window behavior.

**Recorded result (2026-11-02, agent, Windows)**: An isolated native Tauri
window opened maximized with the Windows title, caption controls, resize
frame, and minimum track size (976×679 outer pixels at 96 DPI). Light and Dark
applied, and the Dark choice survived reload and restart. The Windows
executable's embedded icon was the tilted "D". Evidence is in
`tmp\windows-validation-20261102\desktop\`. The actual taskbar appearance,
complete minimum-size layout walkthrough, owner Windows review, and Linux
verification remain pending.

## DMS-014 first image workflow (end to end)

The whole first-release journey as a new user, from empty app data to a saved,
re-runnable image, including the failure and cancellation paths. Earlier
sections test each area in depth; this one checks they connect.

**Test command(s)** (macOS, repository root):

```bash
make check
make native
DMS_TEST_RUN_ID="dms014-$(date +%s)-$$" DMS_SD_MODEL="$PWD/tmp/dms021-sd15.safetensors" \
  cargo test -p dmstudio --lib --locked app_path_parity -- --ignored --nocapture
# Start as a new user: set existing app data aside (restored at the end).
mv "$HOME/Library/Application Support/com.dmstudio.desktop" "$PWD/tmp/dms014-saved-app-data"
mv "$HOME/Library/Caches/com.dmstudio.desktop" "$PWD/tmp/dms014-saved-app-cache"
npm run tauri dev
```

To check the missing-engine path, quit the app and relaunch once with
`DMS_SD_BRIDGE="$PWD/tmp/dms014-absent.dylib" npm run tauri dev`.

Afterwards, quit the app and restore your data:

```bash
rm -rf "$HOME/Library/Application Support/com.dmstudio.desktop" "$HOME/Library/Caches/com.dmstudio.desktop"
mv "$PWD/tmp/dms014-saved-app-data" "$HOME/Library/Application Support/com.dmstudio.desktop"
mv "$PWD/tmp/dms014-saved-app-cache" "$HOME/Library/Caches/com.dmstudio.desktop"
```

**Setup**: The pinned SD 1.5 checkpoint (`6ce01616…fa2fa`) at
`tmp/dms021-sd15.safetensors` for the automated test and the import step; about
9 GiB free (the setup download is about 4 GiB, and the automated test copies the
checkpoint temporarily); a network connection. A Hugging Face token is not
needed. Skip the `mv` commands if you have no existing app data. Don't put
valuable files in the new app data; the steps delete files.

**What to observe**:

1. **Automated app-path parity.** The ignored test prints
   `DMS014 recipe=stable-diffusion-1-5 case=<id> ssim=<score>` for six cases and
   passes. Starting from empty app data, it records the checkpoint the way a
   completed setup download does. Each case then goes through Create's request
   validation, the job queue, the worker, and PNG saving. Each saved image must
   carry the case's settings and the runtime in its metadata, appear in the
   gallery listing, and score at least 0.90 against the ComfyUI reference. The
   images and `report.json` are kept in `tmp/<run-id>/dms014-app-path/`; the
   stored checkpoint copy is deleted.
2. **First launch.** The app opens on Models with **My models** empty except
   the **Stable Diffusion 1.5** setup. Create says **No model is ready to create
   with yet.**, and **Go to Models** returns to Models. Gallery is empty.
3. **Understand the model before downloading.** Open the Stable Diffusion 1.5
   setup. Its detail shows the required file with source, size, and license
   hint; the memory estimate (for example **Likely fits**), labeled as an
   estimate; and status `stable`.
4. **Download, with cancellation and retry.** Confirm the license and **Add to
   download queue**. While it transfers, **Cancel** it: after cleanup its row
   disappears and its partial data is deleted. Queue it again; the transfer
   shows downloading and **Verifying checksum** stages. While it runs, **Find a
   model** stays usable. Search `stable-diffusion-v1-5`, open
   `stable-diffusion-v1-5/stable-diffusion-v1-5`, and choose **Check
   compatibility**: `v1-5-pruned-emaonly.safetensors` shows **Compatible**.
   When the download finishes, the setup row reads **Ready to generate**.
5. **Import path.** **Import files…** → `tmp/dms021-sd15.safetensors` → **Keep
   files where they are**. The file appears under Files and is recognized as
   Stable Diffusion 1.5. Because it is the setup's own file, Create offers it
   once, as the setup.
6. **Generate.** Choose **Create with this model** on the setup detail. Create
   opens with the setup selected and the defaults (Square 512 × 512, Advanced
   collapsed). Enter `a red paper kite in a blue sky`, open Advanced, set seed
   `42`, and **Generate**. The result moves through **Waiting in queue**,
   **Loading model…**, and **Step N of 20** with a sharpening preview, to
   **Done** with seed 42. It closely matches
   `recipes/parity/stable-diffusion-1-5/defaults-kite.png`.
7. **Generation cancellation.** Queue three prompts. **Cancel** a waiting job:
   it becomes **Cancelled** without running. Cancel the running job midway: it
   shows **Stopping…**, then **Cancelled**, and the next job runs.
8. **Gallery and re-run.** Gallery lists the finished images, newest first.
   Selecting the kite shows its prompt, seed 42, model, and settings.
   **Re-run with these settings** opens Create pre-filled, including the seed;
   generating again gives the same image. **Show in Finder** reveals the PNG.
9. **Worker crash.** During a visible step, run
   `kill -9 $(pgrep -f dmstudio-inference-worker)`. The job becomes **Failed**
   with **The image engine stopped unexpectedly.**, a recovery step, and
   **Technical details**. **Retry with the same settings** completes.
10. **Missing engine.** With the absent bridge, Create keeps the form but
    shows **The image engine isn't installed on this device yet.** and a next
    step beside a disabled **Generate**. Models and Gallery still work.
11. **Missing file.** In My models, delete the downloaded setup file. If the
    kept-in-place import from step 5 is still listed, remove it from the list
    (the original file is not changed). Create then says no model is ready,
    the setup shows that it needs files, and Gallery images can no longer be
    re-run, with the reason shown. Nothing crashes.

**Pass criteria**: `make check` and the ignored app-path test pass, with every
case at or above 0.90. A new user can get from empty app data to a saved,
re-runnable image using only the app. Fit, license, and required files are
shown before download. Download and generation cancellation, the worker
crash, the missing engine, and the missing file each give a plain message with
a next step and leave the rest of the app working.

**Fail indicators**: Any case below 0.90 or a metadata mismatch in the
automated test; a step that needs the terminal or knowledge of file locations
(other than the developer-only `make native`); a model shown as ready before
its file is present; a fixed-seed kite that doesn't match the reference; a
cancelled download leaving partial data or a cancelled job affecting another;
a raw error with no next step; or the app freezing after a failure.

**Scope**: This is the macOS baseline with the developer build. Installing
the image engine for ordinary users (signed installers, first-run backend
download) is DMS-030; Windows CUDA is pending human verification.

**Recorded result (2026-11-01)**: The agent and the owner each ran the ignored
app-path test on macOS Metal: all six cases passed with identical scores
(0.9583–0.9992), equal to the DMS-028 worker-only scores. `make check` passed.
The owner closed DMS-014 on this result; steps 2–11 (the new-user app
walkthrough) were not run.

**Recorded result (2026-11-02, agent, Windows 11, RTX A1000 4 GiB, CUDA)**:
All six app-path cases passed with SSIM 0.9584–0.9988 against the 0.90
threshold. The report is `tmp\dms014-app-path\report.json` and the log is
`tmp\windows-validation-20261102\app-path-parity.log`. This did not run the
owner's new-user desktop walkthrough or exercise Tauri IPC and React.

## DMS-036 desktop design foundation

**Test command(s)** (from the repository root):

```bash
npm run tauri dev
```

**Setup**: Use the native macOS baseline and the existing app data. Do not clear
the registry or delete downloaded files. The previously verified SD 1.5 file
can exercise cached review without another download. For keyboard testing,
enable macOS Keyboard navigation if necessary. No credentials, new component
library, or additional dependency is required.

**What to observe**:

1. Models opens with a single page heading, labeled navigation, and a compact
   model list. Each model row shows its identity, experimental status, and
   license hint, with an explicit **View <model>** action. No transfer starts
   on launch. Raw capability names and device diagnostics are absent from the
   Models view.
2. Open the model. The detail view has a clear **Back to models** action,
   model identity, license terms, and the fit status/details only when the
   workload recipe matches that model. The reference label includes its
   resolution and does not imply installed files or generation readiness.
   Expand **Reference fit details** and **Exact reference workload** when
   available; evidence and limitations are associated with this model detail.
3. Choose **Review files**. The source, file size, and required components are
   readable. The existing verified checkpoint should report **Stored locally**
   with no download offered. If a file is missing, **Download** remains
   disabled until the review/license checkbox is selected; do not download
   again just for this visual check. **Hide required files** collapses only
   that plan; **Show required files** restores it, while **Review again**
   refreshes the plan independently.
4. Use **Back to models**, reopen the model, and navigate to Settings and back.
   The reviewed plan, confirmation state, errors, and any in-flight transfer
   state remain available. During an active transfer, verify the distinct
   download, verification, and saving feedback remains intact.
5. Settings contains a **Device profile**, with GPU and system-memory facts.
   Expand **Hardware details** for the GPU memory type/limits, available system
   memory, and warnings. It does not duplicate model-specific fit status or
   evidence. Unknown fit must not disable model-file review/download.
6. **Generation setup details** displays **Not configured** or **Configured**
   accurately. Expand it for the existing runtime guidance. There is no fake
   installer; file downloads remain independent of runtime configuration.
7. Create has an intentional empty state that explicitly says image creation
   is not available in this version. **Explore models** returns to Models.
   Settings describes the system-following appearance and contains a closed
   **Advanced diagnostics** disclosure; expand it to see `Core: available`,
   generation runtime status, and raw capabilities.
8. Switch the OS between Light and Dark appearance while the app is open.
   Resize from a wide window to a narrow window: model details and technical
   disclosures use the available width without a narrow side panel; navigation
   becomes an icon-and-label rail. At 480 CSS pixels
   or below, navigation becomes a top row. Keep labels, long sources, and
   controls readable without horizontal scrolling. Native minimum-window
   constraints may prevent reaching every browser-tested width.
9. Use Tab/Shift+Tab: **Skip to content** is the first focusable control; Enter
   moves into main content. Navigation, review, disclosures, and confirmation
   controls have a visible focus ring. Enter/Space activate buttons and
   disclosures; Space toggles a focused checkbox. Increase text/zoom where
   supported and check that content remains reachable. Close/relaunch and
   confirm verified files still report stored after review.

**Pass criteria**: Every applicable observation above holds, the owner accepts
the actual native visual direction, cached-file state survives relaunch, and
model review/confirmation behaves as before. No generation readiness is
inferred from a completed download or a configured worker. For a transfer
actually needed by the owner, also use the existing DMS-012 download runbook:
verify transfer, verification, saving, retry, and navigation away/back without
resetting the job.

**Fail indicators**: A download starts without consent, list/detail navigation
has no clear return path, collapsing file review refreshes or loses the plan,
navigation loses an in-flight job, a cached file is downloaded again, a fit
estimate is shown against an unrelated model, a configured runtime is
presented as an implemented Create screen, fit uncertainty blocks file
download, keyboard focus/labels disappear, theme contrast is unreadable, or
text/controls are clipped.

**Verification state**: Passed. On 2026-10-29 the owner reviewed every
observation above in the native macOS app, including cached review, Settings,
Create, theme switching, narrow windows, keyboard focus, and relaunch
persistence, and accepted the redesigned experience. The latest macOS
`make check` passed with 99 Rust tests and 21 UI tests, and the native app built
and launched. Browser evidence in
`tmp/dms036-ui/` uses simulated IPC; it covers
layout/theme checks, keyboard skip/disclosure behavior, and the download state
sequence, not native integration or persistence. Existing native download
evidence from DMS-012 does not constitute acceptance of this redesign.

## DMS-025 local data and credential storage

**Test command(s)**:

```bash
cargo test -p dmstudio-data --lib
npm run tauri dev
sqlite3 "$HOME/Library/Application Support/com.dmstudio.desktop/registry.sqlite3" \
  'PRAGMA user_version; PRAGMA integrity_check;'
```

**Setup**: Run on the native macOS baseline. Close DM Studio before inspecting
the SQLite file. Catalog credential storage is now covered by DMS-068; this
section records the original DMS-025 app-data/registry setup.

**What to observe**: `dmstudio-data` tests pass. The desktop starts and creates
the registry under the app-data directory. SQLite prints schema version `13`
and integrity result `ok`. The cache directory is separate at
`~/Library/Caches/com.dmstudio.desktop`.

**Pass criteria**: The Rust test command passes, the app opens normally, and
the registry reports version `12` and `ok`. No catalog token is entered or
printed during the check.

**Fail indicators**: The app cannot initialize its data directories, the
registry is missing or fails integrity checking, or a credential value is
written to app settings/logs.

**Recorded result (2026-10-29, native macOS)**: The owner supplied passing
credential-store output and SQLite schema `1`/integrity `ok`, and confirmed
that the desktop window opened and closed normally. Regular registry tests
passed in the agent's full project gate.

## DMS-068 local catalog credentials

**Test command(s)**:

```bash
cargo test -p dmstudio-data --lib
npm test -- --run src/App.test.tsx src/Help.test.tsx
npm run tauri dev
stat -f '%Lp %N' "$HOME/Library/Application Support/com.dmstudio.desktop"
sqlite3 "$HOME/Library/Application Support/com.dmstudio.desktop/registry.sqlite3" \
  'PRAGMA user_version; PRAGMA integrity_check; SELECT provider FROM catalog_credentials ORDER BY provider;'
```

**Setup**: Run on the native macOS baseline. Use disposable dummy strings for
the Hugging Face token and CivitAI key; do not make catalog requests with them.
Close DM Studio before inspecting the registry. Existing Keychain entries are
not imported, read, or deleted by this test.

**What to observe**:

1. Open Settings → Connected catalogs. Both provider descriptions state that
   credentials are stored locally in app data, are not protected by Keychain,
   and need to be re-entered if saved before this update.
2. Save distinct dummy values for Hugging Face and CivitAI. The inputs clear,
   status shows that access is saved locally, and neither value appears in the
   interface or a notification.
3. Close and relaunch the app. Both statuses remain saved without a keychain
   prompt. Replace one value, cancel another replacement, and confirm the
   cancelled draft does not change the stored status. Remove each saved key
   and confirm its status returns to missing.
4. The `stat` command reports app-data directory mode `700`. SQLite reports
   schema version `13`, integrity `ok`, and only provider identifiers from
   `catalog_credentials`; do not query or print the secret column.

**Pass criteria**: Both Rust and UI test commands pass; the native app persists
each provider independently across restart; replacement, cancellation, and
removal work; no keychain prompt occurs; and the app-data directory and
registry meet the observations above.

**Fail indicators**: Startup or credential operations require the OS
credential service, existing keys are silently imported or deleted, provider
values overwrite one another, a failed write loses a saved value, credentials
appear in the UI/logs, or database/permission errors are hidden.

**Recorded result (2026-11-05, native macOS)**: Owner confirmed the walkthrough
passed. Windows/Linux verification is pending.

## DMS-069 local model bookmarks

**Test command(s)** (from the repository root on native macOS):

```bash
npm run tauri dev
```

Close the app and stop the development command with Ctrl-C before running the
same command again for the restart and offline checks. After the final close,
inspect only the schema and integrity, not credential or bookmark values:

```bash
sqlite3 "$HOME/Library/Application Support/com.dmstudio.desktop/registry.sqlite3" \
  'PRAGMA user_version; PRAGMA integrity_check;'
```

**Setup**: Catalog access is needed initially; no account or new download is
required to bookmark a public result. Use an existing verified catalog download
for the automatic-backfill and Downloaded checks. Test a new completed download
only with a file you already intend to download, and file removal only with a
disposable fixture; otherwise record those checks as **not run**. Use a
CivitAI model whose detail says “Marked mature by
CivitAI” for the visibility check; enabling that setting can expose mature
catalog content. Record any missing fixture as **not run**, not as a pass.
Remember the original mature setting and pre-existing stars so they can be
restored. Temporarily disconnect the device from the network for the offline
check, then reconnect it.

**What to observe**:

1. In Models → My models, star a setup and open its details. The header's star
   and close controls have consistent sizes and alignment. The list and
   detail controls both read “Remove bookmark for …” when saved. Open
   Bookmarks and confirm one Setup row appears.
2. In Find a model, search the public catalog, star a Hugging Face model and a
   non-mature CivitAI model, and open their details. Their list/detail stars
   agree and Bookmarks shows the newest stars first without a repeated
   “Last saved” label. Changing a remote version does not create another
   bookmark. No download starts from starring a page.
3. Existing verified downloads appear as source model-page bookmarks with a
   Downloaded badge while their files remain available. Individual files have
   no stars in My models or file details, and no file rows in Bookmarks.
   Unstar a downloaded page; its file remains available and the page stays
   unstarred after restarting. Legacy unambiguous file bookmarks migrate to
   source pages; unlinked imported files remain in My models.
4. If testing a new download, confirm its source page becomes bookmarked only
   after the file succeeds and shows Downloaded. Another completed file from
   a previously unstarred page bookmarks it again without a duplicate row.
   Failed/cancelled transfers do not create a new bookmark. If removing a
   disposable downloaded fixture, its page remains bookmarked but loses the
   badge after the last available file is removed.
5. With mature results enabled, star a model whose detail says it is marked
   mature. Disable that setting in Settings while the detail is selected.
   Return to Models: its cached name, details, and star are hidden, and
   Bookmarks reports a hidden count. Re-enable the setting and verify the
   saved entry returns; restore the original setting afterward.
6. Close the app, disconnect the network, and relaunch with `npm run tauri
dev`. Bookmarks still lists the saved setup and non-mature remote models.
   Opening a remote bookmark reports the network error and keeps its
   last-saved context without claiming live availability. Search Help for
   “bookmark” and check the offline guidance. Remove a remote star offline and
   confirm it stays removed after reconnecting and restarting.
7. Restore the original network connection, preference, and any stars changed
   only for this walkthrough. Close the app; the SQLite command reports `13`
   and `ok`.

**Pass criteria**: Stars remain synchronized and persistent, one saved row
represents each unambiguous identity, offline browsing/removal works with clear
errors, automatic page bookmarks do not override an explicit unstar on restart,
Downloaded badges reflect available files, no individual-file stars remain,
mature details stay hidden while the setting is off, and the registry has
schema `13` with integrity `ok`.

**Fail indicators**: A star silently reverts, creates duplicate rows, changes
an unrelated or ambiguous model, starts a download, deletes/unregisters a
file, claims a stale model is currently available or compatible, leaks mature
details while hidden, or loses saved entries on restart without an error.

**Recorded result**: Owner confirmed the applicable native macOS walkthrough
steps passed on 2026-11-05. Windows/Linux verification remains pending.

## DMS-011 verified downloads and component storage

**Test command(s)**:

```bash
cargo test -p dmstudio-data --lib
cargo clippy -p dmstudio-data --all-targets -- -D warnings
```

**Setup**: Run on the native macOS baseline. The downloader tests use an
in-process loopback HTTP server and repository-local `tmp/` directories; no
external model, catalog credentials, or public network access is required.
This ticket exposes the framework-independent backend API only; there is no
download UI or Tauri command to exercise yet.

**What to observe**: Thirteen regular data-crate tests pass and the one native
credential-store test remains ignored. The test output includes interrupted
transfer resumption with an ETag, concurrent downloads of identical bytes,
registry deduplication and provenance, progress updates, HTTP failure handling,
disk-space rejection, and checksum mismatch rejection.

**Pass criteria**: Both commands exit successfully. No checksum-mismatched or
incomplete file is published under the content-addressed store; concurrent
downloads of identical content result in one component row and one stored
object; a supported interrupted transfer resumes at the saved byte offset.

**Fail indicators**: A test needs public-network access, an interrupted file
resumes without a stable validator, duplicate content creates multiple stored
objects, invalid checksums are registered as available, source metadata is
missing, or either command fails.

**Recorded result (2026-10-29, owner native macOS)**: The owner supplied
passing output for all 13 regular tests and the data-crate Clippy command.

## DMS-012 recipe dependency planning

**Test command(s)**:

```bash
cargo test -p dmstudio-resolver --test recipe --test dependencies --locked
cargo test -p dmstudio-data --lib --locked
cargo test -p dmstudio --lib --locked
npm test
npm run typecheck
npm run tauri dev
```

**Setup**: Use the native macOS baseline. No credentials or external model
downloads are required for automated tests; download behavior uses loopback
HTTP servers and repository-local `tmp/`. The shipped candidate recipe fixtures
currently have no established component sources.

**What to observe**: Resolver tests cover deterministic ordering, cached
reuse, partial plans, architecture mismatch, ambiguity, and uncertain
compatibility. Data tests cover immutable recipe revisions, component
associations, checksum validation, and explicit gated/unavailable source errors.
Desktop-core tests reject unconfirmed or stale plans. In the native app, the
Models panel shows “Available models” and explains that required files are
reviewed before download. Bundled-source review is covered separately below;
local import/discovery remain DMS-013, without ticket IDs in product copy.

**Pass criteria**: All listed commands pass; the panel does not initiate a
download on startup or navigation; and the desktop opens and closes normally.
When a detected model and source-backed recipe are available, the plan must be
reviewed unchanged and explicitly confirmed before the backend downloads it.

**Fail indicators**: A same-role component is silently treated as compatible,
an ambiguous or unresolved plan is downloadable, a stale/unconfirmed plan
starts a download, gated/unavailable errors are hidden, or the desktop fails to
open/close cleanly. The current source-empty fixtures do not permit a real
model-download smoke test; successful native model fetching remains unverified.

**Recorded result (2026-10-29, native macOS)**: The owner confirmed the
Models-panel empty state is visible, the stale model-import placeholder is
gone, and the app opens/closes cleanly. No real model download was exercised
because no candidate recipe declares an established source.

### Bundled SD 1.5 real download

**Setup**: Native macOS, network access, and about 4.3 GB of free disk space.
Run `npm run tauri dev` and open **Models**.

**Steps and pass criteria**:

1. The Stable Diffusion 1.5 card shows an `experimental` status badge and the
   `creativeml-openrail-m` license. Nothing downloads on open.
2. **Review files** says some components need to be downloaded and lists one Full checkpoint
   component marked Needs download, 3.97 GiB, and the pinned Hugging Face
   source. **Download** stays disabled until the confirmation box is ticked.
3. Confirm and download; the progress bar and “X of 3.97 GiB” advance.
   At transfer completion, the button changes to “Verifying…” and the UI
   explains that SHA-256 is being checked, with verification byte progress.
   “Saving…” follows while publishing and registering; neither stage is
   presented as another download or a completed setup.
4. Interrupt (disable networking or quit the app mid-download), reopen, review
   again, and download; the transfer resumes rather than restarting from zero.
5. On completion, “Downloaded and verified 1 component.” appears and the
   plan shows the component as Stored locally. After restarting the app,
   reviewing says all required components are stored locally, with no download offered.

**Fail indicators**: A download starts without confirmation, progress never
advances, the checksum fails, an interrupted download restarts from zero, or a
completed component is offered for download again.

### DMS-012 verification regression and final native confirmation

**Test command(s)**:

```bash
make check
# Optional full-size native regression, no network download; preserves input:
DMS_TEST_CHECKPOINT="/absolute/path/to/v1-5-pruned-emaonly.safetensors" \
  cargo test -p dmstudio-data --lib \
  verifies_full_size_sd15_retained_transfer_within_one_minute \
  --locked -- --ignored --nocapture
npm run tauri dev
```

**Setup**: The full-size regression expects the pinned 4,265,146,304-byte
checkpoint, uses an isolated store under `tmp/`, and leaves the input unchanged.
If the input is on another filesystem, preparation copies it and needs another
4.3 GB of disk space. It checks SHA-256, publication, registration, and registry
persistence after reopen. Do not remove the app's retained `.downloads` file.

**What to observe**: For the owner's existing completed transfer, open Models,
review and confirm once. Transfer progress may jump to 3.97 GiB immediately;
the app must then show “Verifying…” with advancing checked bytes, followed by
“Downloaded and verified 1 component.” and “Stored locally”. Restart and
review once to confirm the cached state remains. Saving may be too brief to see.

**Pass criteria**: The existing file is verified without another network
transfer, verification completes within one minute on the native Mac baseline,
and reviewing after restart reports all required components stored locally.

**Fail indicators**: “Downloading…” persists while hashing, verification
exceeds one minute on this baseline, an error leaves retry controls stuck, or
the verified component disappears after restart.

**Agent evidence (2026-10-29)**: Native sampling found software SHA-256 in
`hash_file` during the apparent stall. After the dev-profile fix, the retained
full-size checkpoint verified and registered in 9.77 seconds, with verified
registry state preserved after reopen and no network request. Automated browser
interaction passed confirmation gating, 50% transfer, 50% verification,
indeterminate saving, and cached success using simulated Tauri IPC. This does
not claim attachment to the native macOS webview. Logs are retained under
`tmp/dms012-verification/`.

**Recorded result (2026-10-29, owner native macOS)**: The owner confirmed the
download verifies to the stored state and is remembered across app launches.

## DMS-041 native runtime submodule and development bridge

**Test command(s)** (native macOS, repository root):

```bash
make check
git submodule status --recursive third_party/stable-diffusion.cpp
make native
ls target/native/bin/
DMS_SD_BRIDGE="$PWD/target/native/bin/libdmstudio-sdcpp-bridge.dylib" \
  DMS_SD_MODEL="$PWD/tmp/dms021-sd15.safetensors" \
  cargo test -p dmstudio-inference-worker --test native_smoke --locked \
    -- --ignored applies_sampling_overrides generates_an_image_through
npm run tauri dev
```

After closing the app, check that the override still wins, then close it
again:

```bash
DMS_SD_BRIDGE="$PWD/tmp/dms041-absent.dylib" npm run tauri dev
```

Windows (x64 Visual Studio developer PowerShell with CUDA Toolkit and Ninja):

```powershell
make native
Get-ChildItem target\native\bin
npm run tauri dev
```

**Setup**: Network access for the first `make native`, which fetches the
submodule with only `ggml` (about 300 MB). The bundled Stable Diffusion 1.5
files should be in My models (DMS-038). Do **not** set `DMS_SD_BRIDGE` for
the plain `npm run tauri dev` launch. Do not delete existing `tmp/` evidence.

**What to observe**:

1. `git submodule status` lists `e41fbcf455e0fbb45e08bd535b00d6cba865e921
third_party/stable-diffusion.cpp` (a leading `-` before `make native` is
   fine: not yet initialised) and, after `make native`, `ggml` at `a5915eb…`
   with no leading `+`. The `examples/server/frontend`, `libwebm`, and
   `libwebp` submodules stay uninitialised (leading `-`).
2. `make native` ends with the bridge linked into
   `target/native/bin/libdmstudio-sdcpp-bridge.dylib` (Windows:
   `dmstudio-sdcpp-bridge.dll`) and the worker built. A second run rebuilds
   nothing substantial.
3. Both native smoke tests pass with the new bridge.
4. Plain `npm run tauri dev`: Create offers **Generate** for Stable Diffusion
   1.5 (no "image engine isn't installed" message) and a generation completes.
   Models shows the advisory estimate; the optional **Measured on this
   device** section is absent, because the rebuilt bridge has a different
   digest from the measured one.
5. With the absent override, Create shows **The image engine isn't installed on
   this device yet.** beside a disabled **Generate**, proving `DMS_SD_BRIDGE`
   still takes precedence.

**Pass criteria**: The submodule is at the pin with only `ggml` initialised;
`make native` produces the bridge in `target/native/bin/`; smoke tests pass;
the plain dev launch generates without any environment variable; the
override still wins.

**Fail indicators**: `make native` fails to fetch or configure (a CMake
"pinned commit" error on an untouched checkout); the bridge appears anywhere
other than `target/native/bin/`; plain `npm run tauri dev` reports the engine
as missing; the absent override still generates; `make check` needs the
submodule or `third_party/` changes in `git status` after building.

The CMake pin check was also exercised by the agent: a different
stable-diffusion.cpp commit, a missing source folder, and a different `ggml`
commit each stop configuration with guidance, and the retained pinned
`tmp/dms021-sdcpp` checkout is still accepted via `-DSDCPP_SOURCE_DIR`.

**Recorded result (2026-10-31)**: Agent on native macOS: `make native` built
in about 1 minute; both native smoke tests passed with
`target/native/bin/libdmstudio-sdcpp-bridge.dylib` (SHA-256 `032e184a…`; the
measured DMS-026 bridge is `29422be8…`). The CMake pin checks behaved as
described. Logs are in `tmp/dms041/`. The owner then ran the native desktop
check: plain `npm run tauri dev` generated an image, and the absent override
showed the missing-engine state.

**Recorded result (2026-10-31, Windows)**: Agent-driven checks on Windows 11
Enterprise build 26200, NVIDIA RTX A1000 Laptop GPU (4 GiB, driver 610.60),
and CUDA 12.6 passed `make check` (184 Rust and 52 UI tests; 10 ignored),
`make native`, a no-op repeat build, and both native CUDA smoke tests. The
bridge SHA-256 was
`defc59b66034dcf25925ee8740d2ee210251e4098e93e3e2e2e0be528f31eb9b`.
The real Tauri development app discovered the bridge without an override,
generated a 512 × 512 image, and showed the missing-engine guidance with an
absent override. Its isolated app data was seeded through the component-store
API with a verified copy of the existing pinned checkpoint; no download or
license confirmation was performed. These were automated native-app checks,
not an owner visual review or a release-package test. Logs and screenshots are
in `tmp/windows-validation-20261031-160027-255/`.

## DMS-067 gallery filters, sorting, and SQLite inventory

**Test command(s)** (repository root, native macOS):

```bash
npm run tauri dev
```

Optional read-only inventory inspection on macOS:

```bash
sqlite3 -readonly "$HOME/Library/Application Support/com.dmstudio.desktop/registry.sqlite3" \
  "PRAGMA user_version; SELECT name, width, height, length(metadata_json) FROM gallery_images LIMIT 5; PRAGMA table_info(gallery_images);"
```

**Setup**: Use existing generated outputs, preferably from two models and with
at least one NSFW-marked image. Legacy images and a gallery with more than 48
matches provide additional coverage when available. A ready model and the
already-built native worker/bridge are needed for the new-generation step.
Use only disposable copies for external-file/deletion checks.

**What to observe**:

1. Open Gallery with thumbnail blurring enabled in Settings. Include NSFW
   starts unchecked; marked images are absent, and matching/total counts are
   shown. Check it: marked images appear but remain blurred. Before explicitly
   choosing a filter, disabling blurring in Settings makes Include NSFW checked.
   After choosing a filter, changing blur no longer overwrites that choice.
   Reset filters returns visibility to the settings default.
2. Open Models with keyboard or pointer, select two options, then Clear all.
   Matches use either selected model; no selection restores all models.
   Unknown model covers legacy/unreadable metadata when present. Tab reaches
   every checkbox and Clear all; Escape closes the dropdown and returns focus
   to its summary. At 960 x 640 and a wide window, the popup and controls fit
   the results pane without horizontal clipping in Light and Dark themes.
   Selecting a model keeps Include NSFW and the selection-count label on
   single lines. Filters and sorting share a compact row when space permits;
   narrow panes wrap complete controls, not their text. The model popup opens
   directly beneath its button and remains inside the toolbar's horizontal bounds.
3. Select Date created, Model, and NSFW status, reversing each with the direction
   button. Default dates are newest first, model order is A to Z, and NSFW
   order starts with unmarked/unknown. With more than 48 matches, Show more
   reaches all matches in the selected order. Changing a filter returns to
   the first page; excluded entries do not consume it.
4. Select an unmarked image with Include NSFW off, then mark it in details.
   Its tile disappears immediately but details/re-run/zoom remain usable.
   Unmark it: its tile returns. An explicit image unmark overrides source
   evidence without changing other images. No text describes unknown/unmarked
   images as assessed safe.
5. Generate one image in Create, return to Gallery, inspect its metadata,
   open its larger viewer, and prepare a re-run. It is listed automatically,
   with the recorded settings still embedded in its PNG. Use the optional
   [DMS-027 chunk inspection](#dms-027-gallery-embedded-metadata-and-re-run).
   Cancel an in-app deletion, then confirm deletion of a disposable image:
   both file and tile disappear. Restart: the inventory persists and filter/
   sort choices reset. SQLite shows schema 14, filename/metadata records, and
   no BLOB/image-bytes column.
6. Make a disposable copy of an output in the outputs folder with a new valid
   filename, for example `external-copy.png`. It is not discovered merely by
   switching tabs or restarting. Sync folder discovers it. Change or delete
   only that copy externally; Sync folder refreshes/removes it. Existing
   outputs, embedded metadata, and image-level labels remain intact.
7. Open Help and search for `Sync folder`, `Include NSFW`, or `sorting`.
   The offline reference explains visibility versus blur, model clearing,
   direction controls, database filenames/metadata without pixels, portable
   PNG metadata, and explicit external-file reconciliation.

**Pass criteria**: All applicable steps match the observations above. Native
image actions still work; no clipping occurs at minimum/wide window sizes.
Only the initial import and explicit Sync folder enumerate the entire outputs
directory; routine listings/restarts use SQLite. Recovery is separately covered
by automated save/delete journal and failed-indexing regression tests, without
requiring deliberate interruption of the owner's application.

**Fail indicators**: Wrong filter counts/order, missing matches after Show more,
filters changing unexpectedly across navigation, clipped controls/popup,
lost selection after marking, new outputs requiring manual sync, deleted
outputs returning after restart, missing PNG metadata, binary images in SQLite,
or a failed sync replacing the existing gallery.

**Verification status**: The owner approved native macOS Gallery behavior and
the final toolbar correction on 2026-11-06; individual walkthrough steps were
not reported. Agent
real-component Chromium checks use synthetic PNGs/metadata, not native IPC or
generation. Final 960 x 640 and 1600 x 900 checks, including a 28-pixel overlay
title-bar budget and Light/Dark styling, had no horizontal/document vertical
overflow, no popup clipping, independent results scrolling, and Escape focus
restoration. Full `make check` passed after the final correction: 360 Rust tests, 19 ignored, and 246 UI
tests. Windows/Linux verification remains pending.

## DMS-027 gallery, embedded metadata, and re-run

The file-backed listing described by the original ticket is now replaced by
the DMS-067 SQLite index. Embedded PNG chunks and image actions remain unchanged;
externally changed files require explicit Sync folder.

**Test command(s)** (native OS, repository root; on Windows use a CUDA-enabled
x64 Visual Studio developer shell for `make native`):

```bash
make check
make native   # skip if target/native/bin already has the bridge
npm run tauri dev
```

Inspect the embedded metadata of a saved image (macOS, optional):

```bash
OUT="$HOME/Library/Application Support/com.dmstudio.desktop/outputs"
ls -t "$OUT" | head -3
python3 - "$OUT/<file>.png" <<'PY'
import sys, zlib, struct
data = open(sys.argv[1], "rb").read()[8:]
while data:
    length, kind = struct.unpack(">I4s", data[:8]); body = data[8:8 + length]
    if kind in (b"tEXt", b"iTXt"):
        print(kind.decode(), body[:body.index(b"\0")].decode(), "→", body[body.index(b"\0") + 1:][:400])
    data = data[12 + length:]
PY
```

(If the outputs folder is elsewhere, use **Show in Finder** on macOS or
**Show in file manager** on Windows from the gallery.)

**Setup**: At least one ready model (the bundled Stable Diffusion 1.5 setup or
a recognized SD 1.5 file) and the native bridge from `make native`. For the
removal check, use an expendable kept-in-place import so the original file is
preserved. Images created before this change may already exist in `outputs/`.

**What to observe**:

1. **Empty and navigation.** The sidebar shows **Gallery** between Create and
   Settings. With no saved images it reads "Images you create appear here."
   with **Go to Create**. (Skip if older images exist.)
2. **Save with metadata.** In Create, generate "a red paper kite in a blue
   sky" with Advanced → steps 25, CFG 6.5, DPM++ 2M, Karras, seed 1234, and
   the Landscape size. Open **Gallery**: the new image is first. Select it:
   the detail pane shows the image, prompt, negative prompt (if any), model
   and architecture, 768 × 512, seed 1234, "25 steps · CFG 6.5 · DPM++ 2M ·
   Karras", the setup or family id and revision, image engine
   `stable-diffusion.cpp e41fbcf455e0 · METAL` on macOS or `· CUDA` on
   Windows, the model file checksum, created time, and DM Studio version. No
   "What's different now" notice.
3. **Embedded chunks.** Run the optional command on that file: an `iTXt
dmstudio` chunk with JSON (`"schema":"dmstudio.generation","version":1`,
   the same values, and a `bridgeSha256`), and a `tEXt parameters` chunk
   beginning `a red paper kite…` with `Steps: 25, Sampler: DPM++ 2M, Schedule
type: Karras, CFG scale: 6.5, Seed: 1234, Size: 768x512, Model hash: …`.
4. **Re-run.** Select **Re-run with these settings**. Create opens with focus
   on the page, the same model, prompt, negative prompt, size, steps, CFG,
   sampler, scheduler, **Random seed** unchecked with seed 1234, Advanced open,
   and "Settings loaded from a saved image, including its seed." Nothing is
   queued until you select **Generate**. Generate: the new image matches the
   original (same settings and seed on the same device and bridge build).
5. **Persistence.** Quit and relaunch. Gallery still lists both images with
   their details; Create's session queue is empty.
6. **Older images.** If images from before this change exist, selecting one
   shows "DM Studio didn't record how this image was made…" and no re-run
   button.
7. **Missing model.** Generate an image with a recognized SD 1.5 file (not the
   setup), select it in Gallery, then leave its details selected while removing
   that file in Models (or removing it from the list if kept in place). Return
   to Gallery: if another model is ready, a warning names the replacement and
   **Re-run with these settings** is enabled; otherwise it is disabled with an
   explanation. Leave the details selected, re-import or re-download the same
   file, and return: the exact model is used again without closing and
   reopening the details. Also check both states after explicitly closing and
   reopening the details.
8. **Delete.** Select an image → **Delete image**: a confirmation states its
   size will be permanently deleted. **Keep image** keeps it. Delete again →
   **Confirm deletion**: the tile disappears, "Image deleted." appears, and the
   file is gone from the outputs folder. **Show in Finder** on macOS or **Show
   in file manager** on Windows reveals a selected image's file.
9. **Live refresh and layout.** With Gallery open in one place, start a job in
   Create, return to Gallery after it finishes: the new image is listed. The
   details pane has no title and no scrollbar at common window sizes: the
   image is centered and shrinks so the facts and actions fit, with a floating
   **×**. At a narrow window width (< 800 px) selecting an image shows only the
   details with a floating **← Back**.

**Pass criteria**: Every new image embeds the versioned metadata and A1111
summary; the gallery shows exactly those values; re-run pre-fills Create without
queueing, uses the recorded model when ready, and explains any replacement;
images persist across restarts; deletion requires confirmation and removes only
that file.

**Fail indicators**: Saved PNGs without a `dmstudio` chunk; values in the
gallery that differ from the job; re-run silently selecting a different model,
using a random seed, or queueing immediately; re-run enabled when no model is
ready; older
images missing from the list or crashing the page; deletion without
confirmation or affecting other files; Create, Models, or downloads regressing.

**Recorded result** (2026-10-31, macOS): The owner reviewed it natively on 2026-10-31, requested a details-pane layout change (no title, floating close, image sized to fit without scrolling), and approved the result ("lgtm"); step-by-step runbook results were not reported.

**Recorded result (2026-11-01, Windows; agent-driven)**: An isolated native
Tauri app on the RTX A1000 CUDA target generated a 512 × 512 image with
progress and previews; metadata, re-run pre-fill, and identical same-seed
pixels passed. Gallery persistence across restart, an older image without
metadata, safe model removal, and confirmed deletion of only the selected
image also passed. Step 7 exposed DMS-048: keeping details selected leaves
re-run incorrectly enabled after removal and incorrectly blocked after
re-import, although `check_gallery_rerun` reported blocked and ready,
respectively. The stale enabled action showed a missing-model warning in
Create and queued nothing; closing and reopening details refreshed either
state. The fixture was imported/re-imported through IPC, not the native picker.
File-manager reveal and owner visual review were not exercised. Evidence is
in `tmp\windows-validation-20261101\desktop-20261101-104502\`.

## DMS-048 gallery re-run refresh

**Test command(s)** (repository root; use the pinned Node version):

```powershell
npm test --workspace @dmstudio/desktop -- src\Gallery.test.tsx src\App.test.tsx
npm run tauri dev
```

**Setup**: Use the existing native bridge and a ready SD 1.5 file imported
with **Keep files where they are**. Generate an image with that file and keep
the original checkpoint available for re-import. On this Windows device the
validation-only file is
`tmp\windows-validation-20261101\recognized-sd15-fixture.safetensors`.

**What to observe**:

1. In Gallery, select the image and leave its details selected. In Models,
   select the imported file, choose **Remove from list**, and confirm only
   after the dialog says the original file will not be deleted.
2. Return to Gallery without closing or reselecting the image. If another model
   is ready, Gallery warns and offers it; otherwise re-run is disabled with the
   missing-model explanation.
3. In Models, import the same file again with **Keep files where they are**.
   Return to Gallery without closing or reselecting the image. Re-run becomes
   enabled; it opens Create with the recorded settings without queueing a job.

**Pass criteria**: Both states update on return without reselecting, any
replacement is explained, the restored recorded model is selected in Create,
and the source checkpoint remains intact.

**Fail indicators**: Re-run silently substitutes a model, remains blocked after
re-import, queues immediately, or removal deletes the original.

**Recorded result (2026-11-01, Windows; agent-driven)**: The targeted tests
and full `make check` passed. A fresh isolated native Tauri snapshot passed
both model-readiness transitions and Create pre-fill without reselecting or
queueing. The re-import used IPC rather than the native picker. Owner manual
verification passed separately. Evidence is in
`tmp\windows-validation-20261101\desktop-dms048-20261101-112440\`.

**Recorded result (2026-11-01, Windows; owner)**: The owner confirmed the
native manual test passed.

## DMS-043 recognized files with family defaults

**Test command(s)** (native macOS, repository root):

```bash
make check
make native   # skip if target/native/bin already has the bridge
npm run tauri dev
```

Native load-failure isolation (worker level, optional):

```bash
DMS_SD_BRIDGE="$PWD/target/native/bin/libdmstudio-sdcpp-bridge.dylib" \
DMS_SD_MODEL="$PWD/tmp/dms021-sd15.safetensors" \
  cargo test -p dmstudio-inference-worker --test native_smoke --locked -- \
  --ignored a_model_that_fails_to_load
```

**Setup**: The bundled Stable Diffusion 1.5 setup files should already be in
My models. About 2.2 GB free disk for the community fine-tune. The suggested
fine-tune is public and ungated, licensed `creativeml-openrail-m`; confirm the
license suits your use before downloading. No credentials are needed.

**What to observe**:

1. **Pre-download check.** Models → Find a model → search
   `Realistic_Vision_V5.1_noVAE` and open `SG161222/Realistic_Vision_V5.1_noVAE`.
   Select the relevant files, then choose **Check compatibility**.
   - `Realistic_Vision_V5.1_fp16-no-ema.safetensors` shows **Compatible ·
     ready to generate after download (Stable Diffusion 1.5 checkpoint)**.
   - The `…-inpainting.safetensors` files show **Not supported for
     text-to-image** with a note that only individually validated inpainting
     checkpoints can be used with a mask. The pre-download check does not
     establish a file's final identity; the exact locally verified DMS-064
     checkpoint has separate inpainting-only readiness after import.
2. **Other reasons.** Check these repositories' files the same way (do not
   download them):
   - `Lykon/dreamshaper-8` → `unet/diffusion_pytorch_model.fp16.safetensors`:
     **Can't generate on its own · Stable Diffusion 1.5 diffusion model**.
   - `Comfy-Org/flux1-schnell` → `flux1-schnell-fp8.safetensors`:
     **Not supported yet · FLUX.1 generation isn't available.** (Before
     DMS-039 this step used the SDXL base checkpoint; SDXL is now compatible.)
3. **Download and library.** Download
   `Realistic_Vision_V5.1_fp16-no-ema.safetensors`. When it completes, its My
   models row reads **Ready to generate · Stable Diffusion 1.5 checkpoint**.
   The bundled SD 1.5 file still reads **Used by Stable Diffusion 1.5**.
   Open the fine-tune: the detail says it is a complete Stable Diffusion 1.5
   checkpoint usable with the Stable Diffusion 1.5 default settings, shows a
   memory estimate, and offers **Create with this file**. It offers no
   **Open … setup** button; only a setup's own file (the bundled SD 1.5 file)
   links to that setup.
4. **Create with the file.** Choose **Create with this file**. Create opens
   with the file selected under **Your files** (the setup is under
   **Setups**) and "Uses the Stable Diffusion 1.5 default settings (revision
   1)." Defaults are 512 × 512, 20 steps, CFG 7, Euler a, Normal. Generate a
   prompt such as "a lighthouse on a cliff at sunset, photo". Progress,
   previews, and a final image appear; the job's **Model** fact shows the file
   name.
5. **Other models unaffected.** Switch the model to **Stable Diffusion 1.5**
   and generate again; it completes normally.
6. **Load failure.** Make a damaged copy with a valid header:
   `head -c 8388608 "<fine-tune path from Show in Finder>" > tmp/dms043-damaged.safetensors`.
   Import it (Import files…, keep in place). It is listed as ready (only the
   header is checked). Generate with it: the job fails with **DM Studio
   couldn't load this model file.** and a recovery step to choose another
   model or re-import. Then generate with the fine-tune or the setup again; it
   succeeds. Remove the damaged file from the list afterwards.
7. **Existing imports.** If a full SD 1.5 checkpoint was imported before this
   change and showed "Not supported", reopen Models: it now reads **Ready to
   generate** without re-importing (kept-in-place files are hashed once).

**Pass criteria**: Only complete SD 1.5 text-to-image checkpoints are labeled
compatible or ready; every other checked or stored file states one specific
reason (unrecognized, couldn't identify, can't generate on its own, family not
supported yet, or variant not supported yet). A file labeled compatible before
download is ready after download and appears in Create with SD 1.5 defaults.
Generation with the fine-tune produces an image. A load failure is explained
with a next step and does not stop the next job with another model.

**Fail indicators**: A compatible-labeled file is not ready after download; a
VAE, UNet-only, standalone FLUX.1 file, or unverified inpainting file appears
ready in Create; a ready file is missing from Create or the setup's own file
appears twice; Create uses settings other than the SD 1.5 defaults for the
fine-tune; a damaged file shows a generic error or later jobs keep failing;
existing imports stay "Not supported"; console errors appear.

**Coverage limits**: SD 1.5 and, since DMS-039, SDXL have verified family
defaults; FLUX.1 files are recognized and explained only (the DMS-040 FLUX.1
schnell setup generates; a FLUX.1 file alone can't). Fine-tunes that
need different settings (few-step or distilled models, v-prediction
fine-tunes) still start from SD 1.5 defaults and may produce poor images; users
can adjust Advanced settings. Inpainting and instruct-pix2pix variants are
excluded from ordinary generation by the 4-channel UNet requirement. DMS-064
separately allows one exact verified inpainting checkpoint with a source and
mask; see [its runbook](#dms-064-mask-based-inpainting-native-macos).
GGUF SD 1.5 checkpoints follow the
same rules but none has been verified natively. A job records the checksum
taken at download or import; a kept-in-place file changed without a size
change is not re-hashed before generating.

**Recorded result (2026-10-31, agent, macOS M3 Max)**: `make check` passed
(191 Rust, 58 UI). The native load-failure test passed: an 8 MiB truncated SD
1.5 checkpoint failed with `model_load_failed`, and the same worker then
generated 256 × 256 with the healthy checkpoint
(`tmp/dms043-native-load.log`). Real Hub headers for about 30 files
(`tmp/dms043-candidates/`) classified as designed: SD 1.5 fine-tunes ready;
inpainting/pix2pix variants, SDXL, LoRA, and VAE files not ready.

**Owner result (2026-10-31)**: The owner downloaded
`Realistic_Vision_V5.1_fp16-no-ema.safetensors` natively; My models showed
**Ready to generate · Stable Diffusion 1.5 checkpoint** and Create listed it
under **Your files**. After review the owner asked that the unrelated
**Open Stable Diffusion 1.5 setup** button be removed (done) and approved
closure ("lgtm"). A step-by-step result for every runbook item, including the
damaged-file check in the desktop app, was not reported.

**Recorded result (2026-11-01, Windows; agent-driven)**: The native CUDA
load-failure test rejected a damaged checkpoint and successfully generated with
the healthy one afterward. An isolated desktop generated with a recognized
file and SD 1.5 family defaults. That fixture has the pinned checkpoint's
tensor weights and differs only in JSON-header whitespace, producing a
different checksum; it is not a community fine-tune. It was imported through
IPC, not the native file picker. A separate public Hugging Face integration
test passed search, inspection, download, detection, and registration of its
test file; a full community checkpoint download was not exercised. Logs are
in `tmp\windows-validation-20261101\`.

## DMS-042 advisory fit estimates

**Test command(s)** (native macOS, repository root):

```bash
make check
DMS_SD_BRIDGE="$PWD/tmp/dms026-build-mac/bin/libdmstudio-sdcpp-bridge.dylib" \
  npm run tauri dev
```

For the rebuilt/missing-bridge check, close the app and relaunch with:

```bash
DMS_SD_BRIDGE="$PWD/tmp/dms042-absent.dylib" npm run tauri dev
```

**Setup**: The bundled Stable Diffusion 1.5 files should be in My models
(DMS-038). No new dependencies or credentials. Do not force low-memory or OOM
conditions.

**What to observe**:

1. **Setup detail.** Models → Stable Diffusion 1.5. A **Memory estimate**
   panel shows a badge (expected **Likely fits** on the 48 GB M3 Max), an
   **Estimate** tag, and "Needs about 5.1 GiB at 512 × 512; N GiB available
   now". **How this is estimated** lists the basis and says it never blocks
   downloads or images.
2. **Optional measured evidence.** With the `dms026` bridge, a separate
   **Measured on this device (optional)** section shows **Fits** and
   **Measured reference details** (8.0 GiB shared budget). With the missing
   bridge, that section is absent, and the memory estimate still appears.
3. **Local file.** Open the SD 1.5 checkpoint (or any recognized file) under
   My models. Its detail shows the same kind of memory estimate.
4. **Hugging Face files.** Find a model, for example
   `stable-diffusion-v1-5/stable-diffusion-v1-5` or an SDXL repository, and
   open it. `.safetensors`/`.gguf` rows with sizes show a small badge after
   the size, and non-model files show none. Select files, then choose **Check compatibility**.
   Badges for recognized files may change once their architecture is known.
   Hover over a badge for the numbers. Very large files (for example a 23 GB
   FLUX file) show **Tight** or **Likely too large**.
5. **Search results.** Compact results no longer show memory badges; estimates
   remain in file details and Create.
6. **Create.** Below the settings, **Memory** shows a badge, an **Estimate**
   tag, and the required/available text for 512 × 512. Choose another size
   preset; the text updates (for example "at 512 × 768"). **Generate** stays
   enabled whatever the estimate says, and generation works as before.
7. **Settings → Device profile** is unchanged.

**Pass criteria**: Estimates appear in setup, local-file, Hub-file, and Create
views, always labeled as estimates. Numbers are plausible (SD 1.5 at 512 ×
512 ≈ 5.1 GiB). The Create estimate follows the chosen size. No download or
Generate control is ever disabled by an estimate. Measured evidence appears
only with the matching bridge, and its absence does not remove estimates.

**Fail indicators**: An estimate is missing, unlabeled, or shown for README
or other non-model files. A "Likely too large" result disables an action. The
Create estimate does not change with size. With the missing bridge, an
**Unknown** measured badge or verification error is shown in place of the
estimate. Console errors appear, or Models/Create stop working.

**Recorded result (2026-10-31)**: Agent ran `make check` (170 Rust, 52 UI).
The owner ran the native test and approved it. Hub files that couldn't be
selected were checksum-matched duplicates of the stored SD 1.5 checkpoint or
non-model files, which is existing, expected behavior.

**Windows agent check (2026-10-31)**: The native app displayed estimates in
setup, local-file, public Hugging Face file, and Create views. The Create
estimate followed 512 × 512 and 512 × 768 presets and did not block image
generation; an ancillary Hub file had no model estimate. A public GPT-2
fixture was correctly shown as unsupported after a header-only compatibility
check. No Hub file was downloaded in the desktop check.

This supersedes the earlier "Reference fit details" steps in the DMS-036,
DMS-026, and DMS-010 sections. The measured section is now titled **Measured
on this device (optional)** and is hidden when no exact profile applies.

## DMS-026 text-to-image generation and job queue

**Test command(s)** (native macOS, repository root):

```bash
make check
cmake -S apps/inference-worker/native -B "$PWD/tmp/dms026-build-mac" \
  -DSDCPP_SOURCE_DIR="$PWD/tmp/dms021-sdcpp" -DSD_METAL=ON \
  -DSD_WEBP=OFF -DSD_WEBM=OFF -DCMAKE_BUILD_TYPE=Release
cmake --build "$PWD/tmp/dms026-build-mac" --target dmstudio-sdcpp-bridge --parallel
cargo build -p dmstudio-inference-worker --locked
DMS_SD_BRIDGE="$PWD/tmp/dms026-build-mac/bin/libdmstudio-sdcpp-bridge.dylib" \
  DMS_SD_MODEL="$PWD/tmp/dms021-sd15.safetensors" \
  cargo test -p dmstudio-inference-worker --test native_smoke --locked \
    -- --ignored applies_sampling_overrides generates_an_image_through
DMS_SD_BRIDGE="$PWD/tmp/dms026-build-mac/bin/libdmstudio-sdcpp-bridge.dylib" \
  npm run tauri dev
```

For the unavailable-runtime check, close the app and relaunch with a missing
bridge:

```bash
DMS_SD_BRIDGE="$PWD/tmp/dms026-absent.dylib" npm run tauri dev
```

**Setup**: The bundled Stable Diffusion 1.5 setup's files must already be in
My models (download them through DMS-038 if needed; about 4 GiB). Bridges
built before DMS-026 lack `dms_sd_generate_ex` and must be rebuilt. Keep
Activity Monitor (or `ps`) available to find the `dmstudio-inference-worker`
process for the crash check.

**What to observe**:

1. **Native smoke.** Both ignored tests pass. The overrides test proves that
   explicit SD 1.5 defaults reproduce the runtime-default image byte for byte,
   that negative prompt/CFG/sampler/scheduler change the image, and that 64×64
   previews stream (`tmp/dms026-native-smoke/`).
2. **Readiness.** In Models, the Stable Diffusion 1.5 row reads **Ready to
   generate**; its detail shows **Create with this model**, which opens Create
   with that model selected. With its files deleted, Create instead says no
   model is ready and **Go to Models** returns to Models.
3. **Defaults.** Create shows the model, a prompt box, and Size presets
   **Square 512 × 512** (selected), **Portrait 512 × 768**, and **Landscape
   768 × 512**. **Advanced** is collapsed; expanded, it shows negative prompt,
   Steps 20, Guidance (CFG) 7, Sampler **Euler a**, Scheduler **Normal**, and
   **Random seed** checked.
4. **Generate.** Enter `a red paper kite in a blue sky` and choose
   **Generate** (or ⌘↩). The result shows **Waiting in queue**, then **Loading
   model…**, then **Step N of 20** with a progress bar and a coarse preview
   that sharpens, then **Done** with the 512×512 image, model, size, the seed
   actually used, and sampling settings. A PNG named after the job exists in
   the app data `outputs/` directory.
5. **Overrides.** Choose Portrait, set a fixed seed (for example 42), 30 steps,
   CFG 5.5, DPM++ 2M, Karras, and a negative prompt. The result reports those
   settings. Repeating with the same seed and settings gives the same image.
   **Reuse seed** fills the seed field; **Reset to recommended settings**
   restores the defaults. Out-of-range values (for example 101 steps) are
   rejected with a message next to Generate and nothing is queued.
6. **Queue and cancellation.** Queue three prompts quickly. Only one runs; the
   others show **Waiting in queue** under **This session** in submission order.
   **Cancel** a waiting job: it becomes **Cancelled** without running. Cancel the
   running job mid-way: it shows **Stopping…**, then **Cancelled**, and the
   next job starts (after reloading the model). **Retry with the same
   settings** queues a new job with the same seed.
7. **Worker crash mid-generation.** While a job is at a visible step, run
   `kill -9 <worker pid>` (find it with `pgrep -f dmstudio-inference-worker`).
   The job becomes **Failed** with **The image engine stopped unexpectedly.**, a
   recovery step, and **Technical details** containing the exit status. The app
   stays usable; **Retry with the same settings** completes on a fresh worker.
8. **Runtime unavailable.** With the missing bridge, Create keeps the form but
   shows **The image engine isn't installed on this device yet.** and a next
   step beside a disabled **Generate**; Models remains fully usable.
9. **Reference fit.** Models shows the Stable Diffusion 1.5 reference check
   as **Fits** with **Conservative shared-memory budget: 8.0 GiB** when
   launched with the `dms026` bridge (the refrozen DMS-010 profile).
10. **Missing file.** After a completed job, delete the SD 1.5 checkpoint in
    My models (only if you can download it again). Create then says no model
    is ready; a job queued just before removal fails with **The image engine
    couldn't start this job.** and a recovery step, not a crash.

**Pass criteria**: Automated checks and both native smoke tests pass; only
ready setups can be chosen; defaults, presets, and overrides match the recipe;
one job runs at a time in order; progress, previews, final image, and seed are
shown; queued and running cancellation are distinct and leave the app usable;
the worker crash is reported with recovery guidance and Retry succeeds; the
runtime blocker appears beside Generate only; finished PNGs are saved.

**Fail indicators**: Generate is offered for a setup without files or without
the runtime; settings outside the recipe ranges are queued; two jobs run at
once; progress stalls without a status; cancelling one job affects another; a
crash freezes the UI, loses other jobs, or is shown as a raw error only; Retry
changes the seed; the reference fit or Models page breaks; or a running
generation blocks download cancellation.

**Recorded result (2026-10-30)**: Agent checks: `make check` (157 Rust, 49
UI), both native smoke tests, the 36-job calibration and 60/60 rated
re-measurement, and Chromium layout checks with simulated IPC
(`tmp/dms026-ui/`). The owner generated images natively with the `dms026`
bridge and approved the commit. Without `DMS_SD_BRIDGE`, debug builds look for
the bridge in `target/debug/` and correctly report the engine as missing
(since DMS-041, debug builds use `target/native/bin/` from `make native`;
see the [DMS-041 section](#dms-041-native-runtime-submodule-and-development-bridge)). Steps 6–10 (cancellation, worker
crash, runtime blocker, reference fit, missing file) were not separately
reported.

**Windows agent check (2026-10-31)**: With the isolated, verified SD 1.5
fixture described under DMS-041, the native app generated a nonuniform
512 × 512 PNG with progress and previews. Queued and running cancellation
both worked; a queued successor completed after active cancellation. Stopping
the test-owned worker produced crash guidance, and retry completed with the
same seed. A missing bridge override disabled Generate with recovery guidance.
This did not exercise the missing-file, OOM, or all advanced-setting scenarios
in the manual runbook.

## DMS-038 persistent download queue and My models

**Test command(s)** (from the repository root):

```bash
make check
cargo test -p dmstudio --lib live_hugging_face -- --ignored
npm run tauri dev
```

**Setup**: Follow [dev setup](dev-setup.md) and launch the native Tauri app.
Use a public Hugging Face model with a small SafeTensors or GGUF file and a
published checksum (for example `peft-internal-testing/tiny-random-gpt2`), and
a repository with unsupported weights (for example
`microsoft/TRELLIS-image-large`). For gated sources, configure an authorized
token in Settings first. The bundled Stable Diffusion 1.5 setup downloads about
4 GiB; check the displayed size before confirming. Keep a disposable local
`.safetensors` file for import checks. Do not use valuable models to test
cancellation or deletion.

**What to observe**:

1. **Layout.** The Models page shows one bordered list/detail view. The left
   side switches between **My models** and **Find a model**; selecting any row
   or search result opens it in the right-hand pane. There is no separate setup
   section below the page and no Generation setup panel on Models or Create.
   On wide windows the detail pane has a × close button; below 800 px the list
   hides while details are open and the button reads **← Back**.
2. **My models structure.** Rows are grouped as Downloads (only active, queued,
   failed, or interrupted jobs and retained partials), Setups, and
   Files. Each row shows the name, a type badge (Download, Partial, Setup,
   Downloaded, or Imported), a one-line plain-language status, and an aligned
   size. A completed download appears once, as a Files row, not also as a job.
3. **Setup detail.** Select **Stable Diffusion 1.5**. The pane explains it is a
   curated setup, shows required files immediately, and offers **Check
   again**. Click **Download setup files** beside it; in the dialog, confirm the
   license checkbox and **Add to download queue**; the job
   appears in Downloads at once while **Find a model** stays usable.
4. **File detail.** Select a downloaded or imported file. The pane explains
   whether DM Studio can use it: **Used by** a setup, **Recognized** but not
   part of a setup, **Not supported** with a plain reason, or missing. Path,
   storage, **Show in Finder**, and **Delete file** / **Remove from list** live
   here. Removal is disabled while a transfer is active.
5. **Compatibility before download.** In **Find a model**, open the TRELLIS
   repository. Weight rows show **Compatibility not checked** and no check runs
   until you select files and choose **Check compatibility** beside the Files heading. Selecting
   a file first adds a reminder to check. After checking, only selected rows show **Not
   supported · It isn't an image model type DM Studio supports.**, the button
   becomes **Check again**, and a selected unsupported file shows a warning;
   download remains possible after license confirmation. A recognized file
   shows **Compatible · …**.
6. **Native import.** In My models choose **Import files…** and then **Import
   folder…**. Native pickers must open. After choosing, an inline prompt lists
   the items and asks **Keep files where they are** or **Copy into DM Studio
   storage** before anything is imported; **Cancel** imports nothing. Import a
   disposable file with each option: kept files show their original path,
   copied recognized files show DM Studio storage, and the original is never
   modified. Drag-and-drop onto the window opens the same prompt.
7. **Queue controls.** Queue a second file while another transfer runs. Use
   **Remove** on the waiting job and verify its row disappears without starting.
   **Cancel** an active job; it may show **Cancelling** while the writer stops,
   then disappears after its partial data is deleted. Cause a disposable failure
   (for example, a gated source without a token), fix the cause, and **Retry**.
8. **Restart.** Quit the native app during a transfer and relaunch. The former
   active job shows **Interrupted** with **Retry** and does not resume on its
   own; still-queued jobs may start. Retry and confirm it completes.
9. **Diagnostics.** Settings → **Advanced diagnostics** explains the
   generation runtime status in plain language.

**Pass criteria**: Automated checks and the live header-inspection test pass;
the Models page uses one list/detail layout; rows are aligned and grouped
without duplicates; each file states whether DM Studio can use it and why;
remote compatibility is checked from headers before download; native pickers
work and ask about storage before importing; queue order is FIFO with one
active transfer; cancellation, failure, retry, and interruption are explicit;
search remains usable during transfers. DMS-038 remains open until the owner
reports these checks passing natively.

**Fail indicators**: A detail opens outside the right-hand pane; rows misalign
or a completed download appears twice; an unsupported file is presented as
usable or a downloaded file as ready to generate; compatibility is claimed
from repository tags instead of file headers; a picker imports without asking
about storage or modifies an original; a download blocks discovery; more than
one transfer runs; an interrupted job resumes without Retry; or cancellation
claims cleanup before the writer stops.

**Recorded result**: `make check` passed with 37 UI tests and the registry and
desktop Rust suites (header-range reader, remote SafeTensors/GGUF inspection,
queue persistence, interruption/retry, and safe recipe-plan retry). The ignored
live test confirmed header-only inspection of a real Hub file matches
full-file detection (`tmp/dms038-remote-header-live.log`). Chromium checks with
simulated IPC covered the library, setup, file, import, and search panes at
1360 px and 700 px without horizontal overflow
(`tmp/dms038-ui-*.png`). These do not exercise native pickers, Finder,
WKWebView drag-and-drop, or real transfers.

**Owner feedback (2026-10-30)**: After reviewing the revised UI natively, the
owner said "its much better now, worth commiting!" and suggested an explicit
compatibility-check action. A step-by-step result for this runbook was not
reported at that point.

**Owner result (2026-10-30)**: After the on-demand compatibility change, the
owner reported "the manual tests seems fine". DMS-038 is closed on that basis.

**Windows agent check (2026-10-31)**: The native app searched a public Hub
repository and checked its file headers without a saved credential. A
keep-in-place import of the existing full SD 1.5 checkpoint was classified as
unsupported; using user-imported checkpoints for generation remains a known
DMS-043 gap. A separate live backend test downloaded and deduplicated a small
public fixture. Native file pickers and desktop download-queue controls were
not exercised in this Windows run.

### DMS-077 download ordering and cancellation follow-up

**Test command(s)**: `npm run tauri dev` from the repository root.

**Setup**: Use two disposable downloads whose licenses permit testing. Prefer
small files; do not cancel valuable transfers just to exercise this check.

**What to observe**:

1. Queue both files. Watch Downloads while received bytes increase, switch to
   Find a model and back, and switch focus away from the app and back. Existing
   rows must not repeatedly exchange positions or revert to earlier progress.
2. Remove a queued job or cancel an active transfer. A running cancellation
   may remain visible as Cancelling until cleanup finishes. Its row then
   disappears, stays gone after focus changes, and is still hidden after an
   app restart. To request that file again, return to its model page.
3. If a disposable transfer fails or is interrupted, verify Retry remains
   available. Retrying must not change a newer Downloading state back to Queued.
   Open Help and search for Downloads to check the cancellation explanation.

**Pass criteria**: Stable rows and progress, one active transfer, cancelled rows
removed only after cleanup, and retry retained for failed/interrupted jobs.

**Fail indicators**: Repeated row swapping, decreasing progress caused by a
refresh, a cancelled job reappearing, or a late reply restoring Queued/Cancelling
over a newer state. A low transfer rate alone does not establish a UI regression;
compare received bytes over time rather than a rounded percentage.

**Recorded result (2026-11-06)**: The owner confirmed the native recheck passed
after the polling-race fix; individual steps were not reported separately. The
full pre-commit gate passed. The owner closed DMS-077 without further
throughput investigation; its cause remains unknown and no transfer-speed
improvement is claimed.

## DMS-013 local import and Hugging Face discovery

**Test command(s)**:

```bash
make check
npm run tauri dev
```

**Setup**: Use the native macOS baseline. For local import, prepare a valid
SafeTensors or GGUF file that the resolver can identify, an unsupported model
file, and an ambiguous model file if available. For catalog download, use a
Hugging Face repository/file whose license permits your intended use; prefer a
small test file with published LFS SHA-256 metadata. A gated test requires a
Hugging Face account already approved for that repository. Check available disk
space before downloading. Do not paste credentials into logs, screenshots, or
commands.
Already downloaded files can be used for register-in-place import checks:
use the file-list reveal action to locate one, copy it into a test folder with
its original `.safetensors`/`.gguf` filename, then drag that copy into the app.
Do not rename the hash-addressed file in managed storage.
Managed-copy verification requires a resolver-detected supported file; a tiny
unsupported test file is not evidence that the detected-model copy path works.

**What to observe**:

1. Open **Models**. Search is primary; **Import local models** is collapsed.
   Expand it and confirm the explanation identifies files already on your
   computer and distinguishes inspection from optional managed copies.
   Nothing imports or downloads on startup. Drop the valid,
   unsupported, and ambiguous local files/folders with **Keep the original
   file in place** selected. Each result shows its detection status; the
   original path and file bytes remain unchanged. Results appear in the visible
   **Downloaded & imported files** list outside the import disclosure, including
   their actual paths. Repeat with **Also copy
   detected files into managed storage** and verify a detected file appears in
   the managed store while its original remains unchanged. Refresh the list and
   restart the app to confirm registrations persist. Dropping files while the
   import disclosure is closed must open it and show the inspection result.
2. Use **Search models**. Confirm that there is one search field, not separate
   provider sections, and that Hugging Face is honestly labeled as the only
   connected source. Type a model name and check that spelling correction,
   automatic capitalization, and inline text suggestions do not interfere.
   Select a result and confirm it is highlighted and its files appear in the
   adjacent right pane, not below the results. Each pane scrolls independently;
   model weight files precede ancillary files. Confirm the repository and file
   names, declared license (or “Not declared”), gated status, and
   **Fit: Unknown** are visible. A non-commercial license is flagged. Search
   and inspection alone must not download a file or claim that repository
   metadata proves resolver support or hardware fit. In a narrow window, selection opens a dedicated detail view;
   **Back to results** restores the list, query, and focus to the selected
   result. Returning while details load must not reopen them later.
   **View on Hugging Face** opens that repository page in the system browser,
   not in the app WebView. A browser-launch error must appear in model details.
3. For a gated repository, use **Manage access in Settings**. Under **Connected
   catalogs → Hugging Face**, check saved/not-saved status and save only a token
   authorized for that repository. No stored token is ever shown; the input clears
   after saving. Return to Models: the query and model selection remain intact,
   and gated file selection immediately becomes available. Removing the token in
   Settings must disable gated selection again. Storage errors show an alert and
   must not falsely change the saved status.
4. Click compact file rows to select/deselect multiple weights; the entire row
   is clickable and selected rows are highlighted. Tab/Space can toggle their
   checkboxes. Non-weight files and files missing a revision/checksum remain
   disabled with a reason. Check that selected count and combined size are shown
   (unknown if any selected size is absent). Review the license and confirm the
   checkbox before **Download N files** becomes available; changing selections
   clears that acknowledgement.
   Download the chosen files. Observe sequential transfer progress, checksum verification,
   and saving/registration. Confirm the result appears immediately in
   **Downloaded & imported files** with its filename, detection status, and
   actual storage path. Its search file row must now say **Downloaded** and
   cannot be selected again (an already registered original may say
   **Available locally**). Search and result/back navigation must be disabled during
   the transfer so its confirmation and progress cannot be displaced.
   For a detected supported component, use the matching file-list
   **Review … files** action and confirm it follows the existing dependency
   planner. Restart and confirm the import remains registered.
   The store's hash-only filename must not force a supported model to show
   **Unsupported**: detection uses the original file's format name. Existing
   downloads misclassified for this reason are corrected on list load/refresh.
   Use **View local files and locations** in details to jump to the file list.
5. Try an unavailable model/file or an unauthorized gated credential. The
   operation must show a recoverable, explicit error, keep credentials out of
   error text, and never register an unverified file. Files without a pinned
   revision or SHA-256 must not be downloadable.
   When a file in a batch fails, completed files remain registered and are
   deselected; only failed/unattempted files stay selected. The error identifies
   the failed filename. Reconfirming retries only the remaining files, rather
   than re-downloading completed files. There is no background/concurrent queue.
6. In **Downloaded & imported files**, click **Show in Finder** (or **Show in
   file manager** on another OS). The system file manager must reveal that exact
   file; a managed copy must reveal the stored copy, not its original.
   Relaunch the app, search for the same file, and confirm the list, path,
   downloaded marker, and disabled selection persist. A completed file must not
   require another weight transfer. Availability checks read existence/type/size;
   the backend rehashes cached bytes if a repeat download request reaches it.
   For missing-file recovery, move a disposable test download out of its stored
   location, return to the app (or use **Refresh files**), and check
   **File missing or size changed**, disabled reveal, and enabled search-file
   selection. Confirming a download should restore it. Do not remove valuable
   files to exercise this check. A file-manager launch failure must show an alert.
7. Start a disposable download and inspect the file list while it runs: an active
   row must show bytes/path and **Cancel and delete**. Confirm that action.
   The row stays visible as **Cancelling** until the writer stops and partial
   cleanup is observed; cancellation acceptance alone must not show success.
   A currently blocked network request/read can delay cleanup. Once saving has
   begun, cancellation is disabled or explicitly refused; wait for completion
   and use completed-file deletion instead.
8. Use an existing retained partial, or quit during a disposable transfer and
   relaunch. The row must reappear as **Partial / interrupted** with its retained
   byte count/path. Choose **Delete partial download**, then **Keep file**:
   neither bytes nor registration should change. Confirm deletion on a second
   attempt and verify that the displayed `.part` file and its metadata sidecar
   are gone. Persistent `.lock` files are intentional, not retained model data.
   Missing/invalid sidecars show an explicit warning; orphan partial bytes
   must still be visible and deletable.
9. For a disposable completed managed download, use **Delete downloaded file**.
   Review its exact path, size, affected library entries, and any affected recipe
   setups before confirming. Shared content is removed for all listed setups,
   not only the selected entry. Verify bytes are gone, entries disappear,
   search selection becomes available again, and affected setup availability
   refreshes instead of retaining a cached ready state. Restart and confirm
   deletion persists. If the file or affected setups change after review, or
   files are in use, deletion must fail explicitly and require retry/review.
10. Register a disposable original in place, then use **Remove from list**.
    Confirmation must state the original is kept; verify the registration
    disappears but the original file and its contents remain unchanged.
    Do not delete valuable existing models to perform any of these checks.

**Coverage boundary**: Local scanning selects `.safetensors`, `.gguf`, `.ckpt`,
`.pt`, and `.bin` files; the resolver inspects SafeTensors and GGUF headers and
records the legacy checkpoint extensions as unsupported without deserializing
them. Hugging Face downloads are limited to SafeTensors and GGUF files with a
40-hex repository revision and a published 64-hex LFS SHA-256. File detection
uses the same resolver as local imports. This is not a claim that every
repository, file variant, architecture, or license is supported; fit remains
Unknown unless existing measured evidence applies.
Search currently calls only Hugging Face; a provider-neutral layout is not a
claim of working CivitAI or other catalog integrations. The HTML input opt-outs
are automated assertions; native macOS inline prediction behavior needs manual
verification in WKWebView.

**Pass criteria**: All automated checks pass; local originals are preserved;
optional managed copies and registry entries persist; downloads require
license acknowledgement and explicit confirmation, use the pinned revision
and checksum, and report errors without leaking credentials. Resolver and fit
claims remain limited to the inspected file and existing detection evidence.
Completed files stay discoverable and unselectable for duplicate download
across relaunch; missing files have an explicit recovery path.
Active/retained partials are visible; cancellation waits for real cleanup.
Confirmed managed deletion removes actual bytes and invalidates affected setups,
while unregistering original imports preserves their source files.

**Fail indicators**: A local import moves or modifies its source, an
unsupported/ambiguous file is represented as detected, a download starts
without consent or a verifiable checksum, gated credentials are sent to a
non-Hugging-Face host, a failed download is registered as available, or
repository metadata is presented as proof of model support or fit.
Also fail if a completed file disappears from the list, has no usable location,
can still be selected for download while present, or a missing file remains
permanently marked downloaded.
Also fail if a partial is hidden after restart, cancellation falsely reports
cleanup before the writer stops, deletion silently hides a failed operation,
shared setups remain marked available after removal, or an original is deleted.

**Recorded result**: The full `make check` gate passed on 2026-10-29. Agent
end-to-end checks on the same date:

- Live backend (`cargo test -p dmstudio --lib live_hugging_face -- --ignored`):
  real Hub search, model detail, pinned-revision download of
  `peft-internal-testing/tiny-random-gpt2/model.safetensors` (454 KB) with
  SHA-256 verification, resolver detection (correctly `unsupported`), registry
  persistence, and an idempotent re-download all passed. This run found and
  fixed a defect: the Hub reports LFS checksums as `lfs.sha256`, not
  `lfs.oid`, so every file previously appeared without a checksum and could
  not be downloaded.
- UI (Chromium against the Vite build with a simulated Tauri IPC shim seeded
  with the live Rust-serialized search/detail payloads): search, inspect,
  non-weight files disabled, license confirmation gate, download/verify
  progress, completion notice, import-list refresh, backend error alert, and
  gated-model token gating all passed. This does not cover the native
  WKWebView, drag-and-drop, or the OS keychain.

The discovery UX follow-up additionally passed Chromium interactions at
1280x900 and 640x850 with the same simulated IPC: collapsed import, search input
opt-outs, adjacent pane geometry, selected-file confirmation, progress and
completion, transfer navigation locking, narrow detail/Back navigation, focus
restoration, import-list registration, and no horizontal page overflow.
Additional dark-theme and 320-pixel checks passed: weight files first,
gated-file selection/token save, visible credential confirmation, recoverable
download errors, and a sticky Back action that remains reachable after scrolling.
The final `make check` passed with 26 UI tests and 110 product Rust tests.
Screenshots are retained in `tmp/dms013-ux-desktop.png` and
`tmp/dms013-ux-narrow.png`. These are browser/fixture checks, not native
WKWebView or live-download verification of the revised UI.

The Settings/compact-file follow-up passed Chromium fixture interactions:
Settings-only token controls, preserved model/query, save/remove re-gating,
two highlighted selections, license confirmation, sequential stop on an injected
second-file failure, and retry excluding the completed first file. A standard
single-line weight row measured 50 CSS pixels in height. Platform links reached
the validated opener IPC; this does not verify actual OS browser launch.
The final gate now covers 29 UI tests and 111 product Rust tests.

**Owner feedback (2026-10-30)**: The owner had no local models for import checks
and reported the other flows "mostly fine". They found completed downloads
could still be selected and had no discoverable location/downloaded status.
This is not a full native acceptance result. The owner approved the scoped
DMS-013 completion fix; background queue/library redesign remains DMS-038.

The completion fix passes `make check` with 31 UI and 115 product Rust tests.
New native-code tests cover registered-only reveal-path resolution, real file
presence/size, managed-copy paths after the original is removed, registry
reopening, no-network verified reuse, corrupt-cache errors, and missing-file
re-download. Chromium fixture interactions cover immediate/persisted downloaded
markers, the visible list/path, reveal IPC and errors, missing-file recovery,
and 640-pixel overflow. Evidence: `tmp/dms013-completion-check.log`,
`tmp/dms013-completion-desktop.png`, and `tmp/dms013-completion-narrow.png`.
These browser checks simulate IPC; they do not prove native Finder launch,
WKWebView drag-and-drop, or Keychain behavior. Owner confirmation of the
completion fix and remaining native imports is pending; keep DMS-013 in progress.
The live Hub integration was rerun successfully after the fix; its log is
`tmp/dms013-completion-live.log`. The downloaded-format regression also covers
correcting a persisted legacy unsupported-format record into a detected model.

The partial/removal follow-up passes `make check` with 34 UI and 124 product Rust
tests. New Rust coverage exercises retained/orphan partial inventory and scoped
removal, cancellation during transfer/verification, active-transfer identity and
release, managed shared-file removal, stale reviews/in-use locks, original-byte
preservation, recipe-download indexing, and crash recovery on either side of the
deletion transaction. The real small Hub integration passed again after these
changes. Chromium simulated-IPC checks cover confirmation/dismissal, completed
marker reset, partial persistence across reload, active cancellation waiting for
cleanup, explicit deletion errors with rows retained, and desktop/narrow layouts.
Evidence is retained in `tmp/dms013-removal-check.log`,
`tmp/dms013-removal-live.log`, `tmp/dms013-removal-desktop.png`, and
`tmp/dms013-removal-narrow.png`. These are not proof of native WKWebView,
Finder, or live UI cancellation/deletion behavior.

**Owner closure (2026-10-30)**: The owner said "i dont like the UI much, but lets
commit and close it for now." DMS-013 is closed on that basis. This is not a
record of every native step above passing: local import was not owner-tested
(no local models available), and no separate native cancellation/deletion/reveal
result was reported. UI improvements carry into DMS-038.

## DMS-008 desktop shell and core IPC

**Test command(s)**:

```bash
# Start the frontend without the Tauri core to exercise the unavailable-core UI.
npm run dev --workspace @dmstudio/desktop

# After stopping the frontend-only server, start the native app.
npm run tauri dev
```

**Setup**: Follow [dev setup](dev-setup.md), install dependencies with `npm ci`,
and open `http://127.0.0.1:1420` in a browser for the frontend-only check. No
worker binary or model weights are required.

**What to observe**: In the frontend-only browser, the core connection error
offers actionable guidance and a retry button without blocking navigation.
After launching the native app, the core status is available, the worker is
explicitly reported as unavailable with generation guidance, and the Models,
Create, and Settings sections can each be selected. Open Settings →
**Advanced diagnostics** to inspect core status and capability names
`core.health` and `core.capabilities`; open **Generation setup details** for
runtime recovery guidance. Close
and relaunch the native app and confirm it returns to the available-core state.

**Pass criteria**: Both commands start successfully; browser-only mode displays
a recoverable core error, while native mode displays the versioned core
response, accurate worker-unavailable state, and all three navigable
destinations. Restarting the app restores the core status without losing the
ability to navigate.

**Fail indicators**: Blank or frozen UI, a retry action that leaves the app
stuck, a false claim that the worker is available, missing navigation, or an
incompatible contract response presented as a successful connection.

## DMS-029 bundled recipe lock

**Test command(s)** (from the repository root):

```bash
cargo test -p dmstudio-resolver --test recipe_lock --locked
cargo test -p dmstudio --lib recipe_lock --locked
mkdir -p tmp && cp recipes/stable-diffusion-1-5.yaml tmp/dms029-recipe.yaml
echo "# edited" >> recipes/stable-diffusion-1-5.yaml
cargo test -p dmstudio --lib recipe_lock --locked   # expect failure
cp tmp/dms029-recipe.yaml recipes/stable-diffusion-1-5.yaml
sed -i.bak 's/^revision: 3$/revision: 2/' recipes/stable-diffusion-1-5.yaml
cargo test -p dmstudio --lib recipe_lock --locked   # expect failure
cp tmp/dms029-recipe.yaml recipes/stable-diffusion-1-5.yaml
rm -f recipes/stable-diffusion-1-5.yaml.bak
git status --short recipes
npm run tauri dev
```

**Setup**: None. Restore the recipe with the `cp` lines even if a step fails.

**What to observe**:

- The resolver suite reports 12 passing tests, and the first desktop run
  reports 2 passing tests.
- After the appended comment, `bundled_recipes_and_family_cards_match_the_recipe_lock`
  fails with `recipe stable-diffusion-1-5 revision 3 does not match its locked
SHA-256`.
- After lowering the revision to 2, it fails with a message that revision 2 is
  older than locked revision 3. Changing the revision field also changes the
  hash, but the rollback check runs first.
- `git status --short recipes` shows no modified recipe files.
- In the app, Discover and Model details still show Stable Diffusion 1.5 as
  `stable`, and Create generates as before. The app offers no way to import or
  update a recipe.

**Pass criteria**: The unmodified runs pass, both modified runs fail with the
messages above, the recipe file is restored, and the app is unchanged.

**Fail indicators**: Either modified run passes; a message that doesn't name
the recipe and the problem; `make check` failing on a clean checkout; any UI
change.

**Verification state**: On 2026-11-01 the agent ran every command except the
app on macOS; each behaved as above. The owner confirmed the manual test passed
on 2026-11-01.

## DMS-028 output parity against ComfyUI references

**Test command(s)** (from the repository root, macOS):

```bash
make native
cargo test -p dmstudio-resolver --test parity --locked
DMS_TEST_RUN_ID="dms028-$(date +%s)-$$" \
  DMS_SD_BRIDGE="$PWD/target/native/bin/libdmstudio-sdcpp-bridge.dylib" \
  DMS_SD_MODEL="$PWD/tmp/dms021-sd15.safetensors" \
  cargo test -p dmstudio-inference-worker --test parity --locked -- --include-ignored --nocapture
npm run tauri dev
```

For Windows CUDA, from a Visual Studio developer PowerShell with CUDA and the
pinned checkpoint available:

```powershell
make native
cargo test -p dmstudio-resolver --test parity --locked
$env:DMS_SD_BRIDGE = (Resolve-Path .\target\native\bin\dmstudio-sdcpp-bridge.dll).Path
$env:DMS_SD_MODEL = (Resolve-Path .\tmp\dms021-sd15.safetensors).Path
$env:DMS_TEST_RUN_ID = "dms028-$(Get-Date -Format yyyyMMdd-HHmmss)-$PID"
cargo test -p dmstudio-inference-worker --test parity --locked -- --ignored --nocapture
npm run tauri dev
```

**Optional, only when references must be regenerated** (ComfyUI installed; see
[dev setup](dev-setup.md#optional-comfyui-for-output-parity-references)):

```bash
COMFYUI=~/ComfyUI-Installs/comfy-ui-1/ComfyUI
"$COMFYUI/.venv/bin/python3" scripts/parity/generate_references.py \
  --comfyui "$COMFYUI" --checkpoint tmp/dms021-sd15.safetensors \
  --manifest recipes/parity/stable-diffusion-1-5/manifest.json \
  --out tmp/dms028-references
```

**Setup**: The pinned SD 1.5 checkpoint
(`6ce01616…fa2fa`) at `tmp/dms021-sd15.safetensors` and a bridge rebuilt by
`make native` after this change. The native test takes about four minutes
(12 generations); its images and `report.json` go to ignored
`tmp/<run-id>/dms028-parity/`.

**What to observe**:

- The resolver tests (12) pass, including the gate that every bundled stable
  recipe has a passing parity record and that the committed reference image
  digests match.
- The native test prints `DMS028 case=<id> ssim=<score>` for six cases and a
  `control` line per case for seed + 1.
- In the app, Model details for Stable Diffusion 1.5 shows status `stable`.
- Create with the defaults, prompt `a red paper kite in a blue sky`, and seed
  `42` produces an image that closely matches
  `recipes/parity/stable-diffusion-1-5/defaults-kite.png`.
- If you regenerate references, the PNGs in `tmp/dms028-references/` should
  have the same SHA-256 digests as the committed ones on the same ComfyUI build.

**Pass criteria**: Every case scores ≥ 0.90 (calibrated: 0.958–0.999), every
wrong-seed control scores < 0.90 (calibrated: 0.23–0.83), and both commands exit 0.
The app image for the kite case looks like the reference: same composition,
colors, and subject.

**Fail indicators**: Any case below 0.90; a control at or above 0.90; a
manifest or digest error; the app image for a fixed seed unrelated to the
reference (noise mismatch, for example a bridge built before this change);
SD 1.5 still shown as experimental.

**Verification state**: On 2026-10-31 the agent generated the references with
ComfyUI 0.42.5 (MPS, fp32), confirmed ComfyUI reproduced two of them bit for
bit, and ran the native test on the macOS Metal baseline twice with identical
scores. On 2026-11-01 the agent ran all six cases on the native Windows RTX
A1000 CUDA device: matched SSIM was 0.9584–0.9988 and wrong-seed controls were
0.2296–0.8282. The desktop-generated kite image matched the CUDA worker output
pixel for pixel; that output scored 0.9814 against the ComfyUI reference.
See `tmp\dms028-parity\report.json` and
`tmp\windows-validation-20261101\full-app-parity.log`. Windows owner visual
verification remains pending.

## DMS-047 worker crash diagnostics

**Test command(s)** (from the repository root, on the current native OS):

```bash
cargo test -p dmstudio-worker --locked --lib --test supervisor --test queue
```

**Setup**: Use the pinned Rust toolchain. These tests launch the test-owned
fake worker through the real supervisor; no model, native bridge, or desktop
launch is required. Artifacts stay under ignored `tmp/`.

**What to observe**: The delayed-collector test waits for the final diagnostic.
Immediate startup and mid-generation crashes include stderr, and a retry
starts a fresh worker and succeeds with the same settings. The unterminated
tail test repeats 20 crash/retry cases. Collection-read failures are explicit;
a stalled collector times out rather than hanging. Existing cancellation,
request-timeout, protocol, preview, and queue-order tests still pass.

**Pass criteria**: All four library tests, 16 supervisor tests, and seven queue
tests pass; the command exits 0.

**Fail indicators**: Missing final crash text, a crash misclassified as an I/O
error, lost progress or changed retry settings, unbounded diagnostics, hangs,
or failures in existing cancellation/timeout tests.

**Verification state**: The agent reproduced the missing text with a gated
collector before implementation. Targeted tests, `make check` (212 Rust /
71 UI), and 50 repetitions of the crash tests passed on native macOS on
2026-10-31. The owner confirmed the native verification command passed and
reported that all CI checks passed for original commit `77c4dda` (rewritten
equivalent `ca03daa`), including the Linux, macOS, and Windows matrix. On
2026-11-01 the agent ran the targeted tests and 50 repetitions of the two
crash-focused tests on the native Windows device,
including 1,000 unterminated-tail crash/retry cycles. A controlled worker
termination in the isolated native desktop also showed the crash guidance and
successfully retried with the same seed. Logs are in
`tmp\windows-validation-20261101\`.

## DMS-024 worker protocol, supervisor, and native smoke test

**Test command(s)** (from the repository root):

```bash
cmake -S apps/inference-worker/native -B "$PWD/tmp/dms024-build-mac" \
  -DSDCPP_SOURCE_DIR="$PWD/tmp/dms021-sdcpp" -DSD_METAL=ON \
  -DSD_WEBP=OFF -DSD_WEBM=OFF -DCMAKE_BUILD_TYPE=Release
cmake --build "$PWD/tmp/dms024-build-mac" --target dmstudio-sdcpp-bridge --parallel
cargo build -p dmstudio-inference-worker --locked
cargo test -p dmstudio-worker --tests --locked
DMS_SD_BRIDGE="$PWD/tmp/dms024-build-mac/bin/libdmstudio-sdcpp-bridge.dylib" \
  DMS_SD_MODEL="$PWD/tmp/dms021-sd15.safetensors" \
  cargo test -p dmstudio-inference-worker --test native_smoke \
  generates_an_image_through_the_supervisor_and_native_worker -- --ignored --nocapture
DMS_SD_BRIDGE="$PWD/tmp/dms024-build-mac/bin/libdmstudio-sdcpp-bridge.dylib" \
  npm run tauri dev
```

**Setup**: Follow [dev setup](dev-setup.md), build the pinned stable-diffusion.cpp
checkout as described in the [worker README](../apps/inference-worker/README.md),
and use the licensed SD 1.5 checkpoint from the DMS-021 spike instructions. All
native source/build/image artifacts stay under ignored `tmp/`. The macOS test
uses the Metal backend; the Windows CUDA check must be run on the documented
Windows device and is not inferred from a macOS build.

**What to observe**: Fake-worker tests exercise framed protocol validation,
backend mismatch, progress, crash/stderr diagnostics, timeout, cancellation,
failure recovery, malformed messages, and idle-TTL process termination. The
native smoke test generates a 512x512 PPM through the supervisor and checks
that progress arrives and image pixels are non-uniform. In the native app, the
worker status should report configured only when both the worker executable and
native bridge are present.

**Pass criteria**: All commands exit 0. The native smoke test reports one
passing generation test, the PPM has a valid header and 512x512 RGB payload, and
the image is non-uniform. The desktop opens normally and reports the worker
configured when both local artifacts are available; without either artifact it
reports unavailable with recovery guidance.

**Fail indicators**: A protocol frame contains native-runtime logs, an
unsupported backend silently falls back, missing or malformed worker responses
are reported as success, cancellation/timeouts leave a worker running, native
generation fails or produces blank output, or the desktop core exits when the
worker is unavailable.

**Verification state**: Product protocol/supervisor tests and one native macOS
Metal generation smoke test passed on 2026-10-27. The owner desktop smoke test
passed on 2026-10-28. Windows RTX A1000 validation also passed on 2026-10-28:
product CUDA bridge/worker and desktop builds, 12 worker tests, six UI tests,
three desktop-core tests, and the 512x512 SD 1.5 native smoke test (11.28 seconds).
The owner confirmed missing-bridge guidance, configured-state recovery, tab
switching, and window functionality. `Core: available` is the expected status;
a configured worker removes the unavailable banner rather than displaying a
configured-worker message. Evidence is retained under `tmp/dms024-validation/`
and `tmp/dms024-native-smoke/`. Windows used Node 24.18.0 rather than pinned
24.16.0; this does not change the pin. Signed artifact
publishing, first-run download, and verification are deferred to DMS-030.

## DMS-009 SafeTensors and GGUF detection

**Test command(s)** (from the repository root):

```bash
cargo test -p dmstudio-resolver --test detection --test parser_hardening --test held_out --locked -- --nocapture
make check
```

**Setup**: Use stable Rust 1.93.1 and the existing product dependencies as described
in [`dev-setup.md`](dev-setup.md). The checked-in metadata corpus is evaluated
offline; no model downloads, GPU, credentials, nightly Rust, or extra native
compiler setup are required.

**What to observe**: Regression tests report current fixture precision `1.000`,
recall `1.000`, and abstention `0.636`; the output explicitly labels these
hand-selected fixture metrics as not held out. The separate corpus evaluator
reports D1 `correct=3/3`, D2 `correct=4/4`, held-out abstention `3/10`, and zero
false positives, with per-architecture/format/source results. Stable parser
hardening reports 8,192 deterministic cases with seed `0x444d533030390001`,
using raw, wrapped, and mutated inputs, plus exhaustive seed truncations and
structured resource-limit checks.

**Pass criteria**: All commands exit 0; D1 correct classifications are at least
98% and D2 at least 95% of their supported cases, with zero confident false
positives and all negative controls abstaining. Mutation tests must not panic.
These are bounded corpus results, not estimates of catalog-wide accuracy.
Once evaluation samples influence a fix, they become regression/development
data and must not be presented as fresh held-out evidence.

**Fail indicators**: A parser panic, confident match from a
filename alone, a malformed header reported as detected, or an unexpected
architecture/evidence result in the fixture tests; a missed accuracy threshold,
confident false positive, or negative control that fails to abstain.

**Tooling change (owner-approved 2026-10-28)**: Stable-only randomized/mutation
tests replace the former nightly `cargo-fuzz` requirement. They are not
coverage-guided fuzzing and do not provide sanitizer coverage. Earlier recorded
60-second fuzz results remain historical evidence, not current Windows results.

## DMS-010 hardware fit and offload

**Test command(s)** (from the repository root, on native macOS):

```bash
set -o pipefail
mkdir -p tmp/dms010-memory-profile
DMS_SD_BRIDGE="$PWD/tmp/dms024-build-mac/bin/libdmstudio-sdcpp-bridge.dylib" \
  DMS_SD_MODEL="$PWD/tmp/dms021-sd15.safetensors" \
  cargo test -p dmstudio-inference-worker --test native_smoke \
    records_native_memory_profiles_for_standard_and_cpu_offload_runs \
    -- --ignored --nocapture 2>&1 | tee tmp/dms010-memory-profile/run.log
DMS_SD_BRIDGE="$PWD/tmp/dms024-build-mac/bin/libdmstudio-sdcpp-bridge.dylib" \
  npm run tauri dev
```

**Setup**: Follow [dev setup](dev-setup.md), build the pinned native bridge as
in the DMS-024 section above, and provide the licensed SD 1.5 model used for
the DMS-021 smoke test. The harness runs five sequential 512x512/20-step
generations in each mode in a dedicated worker process. On macOS, the worker
reports its current physical footprint and lifetime maximum using
`proc_pid_rusage(RUSAGE_INFO_V4)` and Apple's SDK-defined `rusage_info_v4`.
The separately sampled system-wide available-memory deltas are contextual
only. This exploratory run is not a controlled, repeated hardware-fit study.
Generated images, per-mode worker stderr logs, and the test log stay under
ignored `tmp/`.

**What to observe**: Each native mode must generate five valid 512x512 PPMs
without a worker/protocol failure. On macOS, the log must contain five
`DMS010_PROCESS_MEMORY` samples per mode with current and lifetime-peak
physical-footprint byte values, plus a per-mode worker lifetime maximum. The
global available-memory deltas remain separate and explicitly labeled.
In the desktop Models panel, inspect the SD 1.5 512x512 reference check and
GPU/system-memory fields. This initial sampling run is exploratory; use the
exact-workload activation check below for current reference expectations.
Unmatched hardware/workloads must still show `Unknown`, no memory requirement,
and the no-exact-profile explanation.
On Apple Silicon, GPU memory must be described as unified/shared and
must not be labeled VRAM; current system-wide availability and the Metal
working-set limit should be visible. Hardware warnings must remain visible
when any required reading is missing.

**Pass criteria**: Both native modes complete and produce valid images; the
worker emits five valid footprint samples per mode and the lifetime peak is
monotonic and at least as large as current footprint; the app starts, displays
the detected hardware without conflating unified memory and discrete VRAM, and
abstains as `Unknown` for unmeasured configurations.
Do not register a production fit profile or claim the §13 OOM threshold from
these system-wide samples.

**Fail indicators**: A missing hardware reading is shown as a numeric estimate,
unified memory is labeled VRAM, an unmeasured configuration is marked as a fit
or `Won't fit`, standard/offload failures are confused with other worker errors,
an offload token is accepted for a different hardware/recipe/quantization/
resolution, the macOS worker-footprint API fails or is reported without a
metric label/unit, or either native mode fails to generate. The Windows
hardware UI still requires native Windows verification; macOS footprint
measurements make no Windows memory-usage claim.

**Verification state (2026-10-28)**: Automated fit/supervisor tests pass.
The macOS native sampling harness passed five standard and five offload
generations on the M3 Max and persisted `tmp/dms010-memory-profile/run.log`.
The worker lifetime maximum physical footprints were 5,182,771,736 bytes
(standard) and 6,687,020,456 bytes (CPU parameter offload). Those per-worker
high-water marks include model loading and all five sequential generations;
they are not per-generation peaks or GPU-only measurements. Sampled global
available-memory deltas remain context only. See the
[research record](research/dms-010-hardware-fit.md).
The owner confirmed the native Models-panel check on 2026-10-28: fit was
`Unknown`, no measured peak was shown, Apple M3 Max was labeled unified/shared
memory, and the working-set/system-memory snapshot and system-wide-use warning
were visible. At that initial checkpoint, controlled attributable
measurements, the §13 OOM target, and Windows native verification remained
pending; the later sections record the follow-up results and current blockers.

### DMS-010 cold-worker and resident repeatability

**Test command(s)** (native macOS, from the repository root):

```bash
set -o pipefail
DMS_SD_BRIDGE="$PWD/tmp/dms024-build-mac/bin/libdmstudio-sdcpp-bridge.dylib" \
  DMS_SD_MODEL="$PWD/tmp/dms021-sd15.safetensors" \
  cargo test -p dmstudio-inference-worker --test native_smoke \
    records_repeatable_cold_and_resident_memory_evidence --locked \
    -- --ignored --nocapture 2>&1 | tee tmp/dms010-repeatability-run.log
```

**Setup**: Use the rebuilt Metal bridge and licensed SD 1.5 model above.
Budget approximately 12 minutes for 36 generations on the baseline Mac.
Avoid running other generation workloads concurrently. Each run creates a
separate timestamp/PID evidence directory under ignored
`tmp/dms010-repeatability/`; existing evidence is preserved.

**What to observe**: The `DMS010 evidence=...` line identifies the new directory.
Inspect `provenance.txt`, `source.patch`, `jobs.csv`, `failures.txt`, worker stderr
logs, and PPM images. There are two series (`calibration`, `verification`), two
modes, three fresh workers per series/mode, and three jobs per worker. The
first is labeled `cold`; the other two are `resident`. Current footprint and
cumulative lifetime maximum use bytes; resident rows do not claim independent
per-generation peaks. Jobs are labeled `unknown`, not a production fit class.

**Pass criteria**: The ignored test passes; all 36 attempts have matching
`completed` rows and valid nonuniform images; `failures.txt` is empty.
Each series/mode has nine attempts and nine terminal results (three cold and
six resident). Do not count both attempt and result rows as separate jobs.
Within each worker, lifetime maximum never decreases or falls below current
footprint. The model/bridge/worker hashes and exact settings are recorded.
Review the retained agent-run evidence at
`tmp/dms010-repeatability/1793202057-68844/` if confirming the existing run
instead of rerunning it.

**Fail indicators**: A startup error, timeout, protocol mismatch, OOM, missing
or malformed memory sample, uniform/truncated image, unmatched attempt row,
or failed test. Preserve failures and unmatched attempts; do not remove them
from denominators. A passing repeatability test does not pass §13: there are
no eligible jobs in this repeatability study. Use the separate frozen-profile
evaluation below, not these `Unknown` jobs, for §13.

**Verification state (2026-10-28)**: The agent's native run completed 36/36
jobs across 12 workers with zero reported OOMs or other failures. The owner
confirmed this evidence review passed. At that checkpoint no UI behavior
changed and `Unknown` was the expected result. The subsequent exact-workload
check below supersedes that UI expectation. Native Windows verification was
pending at this checkpoint; the separate Windows sections record later work.

### DMS-010 frozen exact-workload evaluation and desktop check

**Test command(s)** (native macOS, repository root):

```bash
set -o pipefail
DMS_SD_BRIDGE="$PWD/tmp/dms024-build-mac/bin/libdmstudio-sdcpp-bridge.dylib" \
  DMS_SD_MODEL="$PWD/tmp/dms021-sd15.safetensors" \
  cargo test -p dmstudio-inference-worker --test native_smoke \
    evaluates_frozen_fit_profile_on_sixty_native_jobs --locked \
    -- --ignored --nocapture 2>&1 | tee tmp/dms010-rated-evaluation-run.log
DMS_SD_BRIDGE="$PWD/tmp/dms024-build-mac/bin/libdmstudio-sdcpp-bridge.dylib" \
  npm run tauri dev
```

After inspecting and closing that app, check an unavailable native bridge:

```bash
DMS_SD_BRIDGE="$PWD/tmp/dms010-absent.dylib" npm run tauri dev
```

**Setup**: The candidate profile must be frozen before evaluation. Use the
licensed checkpoint and native bridge with exactly the SHA-256 digests in
`crates/dmstudio-resolver/profiles/measured-v1.json`. Do not modify these files
while running. The initial baseline is the disclosed M3 Max/48 GiB host, not
every Mac. Allow approximately 20 minutes for 12 fresh workers × five
generations (one cold, four resident). Seeds 1000–1059, 512x512, 20 steps,
batch one, standard mode, and the exact reference prompt are fixed before
evaluation. No OOM is deliberately forced.

**What to observe**: `DMS010 rated_evidence=...` names a new ignored directory
with frozen candidate JSON, source patch, provenance, all images, per-worker
stderr logs, `jobs.jsonl`, and `summary.json`. Every attempted record contains
the pre-job `fits` decision, exact query, seed, and live hardware snapshot.
Every attempt has exactly one terminal result. Worker startup failures and
unrated planned jobs fail the evaluation; they are not silently included as
successful rated jobs. Raw provenance may contain identifying device details
and must not be committed or shared.

On the matching native build/host, Models shows a **Fits** reference badge when
current capacity is sufficient. Expand **Reference fit details** for the recipe,
resolution, and **Conservative shared-memory budget: 7.0 GiB**, explicitly not measured GPU
allocation. Expand **Exact reference workload** to inspect checkpoint/bridge
digests, Metal, 20 steps, batch one, execution policy, and the exact prompt.
The panel explicitly says no local model is selected/verified here; this is
not generation readiness or a family-wide fit guarantee. The hardware fields
remain unified/shared, not VRAM, and show current system availability and
Metal's working-set limit.

With the missing bridge, the **Unknown** badge and an explicit verification reason
must appear; the shared budget must not be displayed as a validated fit.
Other hardware, capacities, checkpoint/build identities, or settings abstain.
Low available memory also produces `Unknown` because no offload fallback is
validated for this profile. Do not force low-memory/OOM conditions for this UI
check.

**Pass criteria**: All 60 planned attempts have pre-job `fits` and completed,
valid nonuniform images; there are 12 cold and 48 resident jobs, zero missing
outcomes, and no other failures. `summary.json` reports `attempts: 60`,
`completed: 60`, `ooms: 0`, `inputsUnchanged: true`,
`observedGatePassed: true`, and a maximum lifetime footprint below the frozen
7 GiB budget. Current and lifetime footprint series are valid and monotonic.
This is an observed 0/60 OOM rate, not a population-confidence guarantee.
Desktop states and identity/limitations match the descriptions above.

**Fail indicators**: A digest mismatch is ignored; the default UI claims an
arbitrary imported SD 1.5 file fits; a shared budget is mislabeled GPU peak;
missing/changed bridge still rates Fits; partial ledger jobs are counted as
successes; a timeout, invalid image/sample, OOM, worker error, or non-Fits
planned job occurs. Preserve the entire failed run. Do not tune the budget on
evaluation results and reuse that same run as a new evaluation.

**Windows handoff**: On the native Windows device, run `make check`, the
DMS-024 native CUDA supervisor smoke, `nvidia-smi` reporting, and Models-panel
inspection using that device's bridge. Expect discrete VRAM distinct from
system RAM and `Unknown` until a separately measured CUDA profile is frozen
and evaluated. macOS footprint measurements and the 60-job denominator do not
transfer. Real OOM recovery remains unit-tested with a fake worker, not a claim
that hardware exhaustion was safely forced on either native device.

**Verification state (2026-10-28)**: The agent's separate rated run passed
60/60 attempts (12 cold, 48 resident), zero reported OOMs/other failures.
Maximum worker lifetime footprint was 5,143,007,648 bytes, below the unchanged
7 GiB budget; all model/bridge digests and attempt/outcome pairs were verified.
To review existing evidence rather than rerun the 25-minute evaluation, inspect
`tmp/dms010-rated-evaluation/1793205357-77277/summary.json`,
`jobs.jsonl`, `frozen-profile.json`, stderr logs, and images, together with
`tmp/dms010-rated-evaluation-run.log`. The full project gate and native bridge/
Tauri debug builds passed. The owner supplied passing output for both final
macOS desktop checks: measured bridge showed Fits, exact workload, the labeled
7 GiB shared budget, and reference-only limitations; missing bridge showed
Unknown, an explicit verification error, no budget, and generation-unavailable
guidance. Unified-memory labeling and hardware readings remained visible in
both cases. The scoped macOS baseline is complete. Native Windows agent
validation passed as recorded below; Windows owner review remains pending.

**DMS-026 update (2026-10-30)**: The bridge was rebuilt with
`dms_sd_generate_ex` and the profile refrozen under execution policy v2. Use
`tmp/dms026-build-mac/bin/libdmstudio-sdcpp-bridge.dylib` in the commands
above; the frozen budget is now **8.0 GiB** (unchanged rule applied to the new
calibration). The new rated run passed 60/60 with zero OOMs and a 5,295,772,232
byte maximum footprint (`tmp/dms010-rated-evaluation/1793376287-40200/`). The
`dms024` bridge no longer matches and shows `Unknown`.

### DMS-010 native Windows handoff

**Test command(s)** (PowerShell, repository root):

```powershell
make check
& $env:ComSpec /d /c 'call "C:\Program Files\Microsoft Visual Studio\2022\Enterprise\VC\Auxiliary\Build\vcvars64.bat" >nul && cmake --build tmp\dms024-build-windows-cuda --target dmstudio-sdcpp-bridge --parallel 4'
if ($LASTEXITCODE -ne 0) { throw "CUDA bridge build failed" }
$env:DMS_SD_BRIDGE = (Resolve-Path tmp\dms024-build-windows-cuda\bin\dmstudio-sdcpp-bridge.dll).Path
$env:DMS_SD_MODEL = (Resolve-Path tmp\dms021-sd15.safetensors).Path
nvidia-smi --query-gpu=name,memory.total,memory.used,memory.free,driver_version --format=csv
cargo test -p dmstudio-inference-worker --test native_smoke generates_an_image_through_the_supervisor_and_native_worker --locked -- --ignored --nocapture
npm run tauri build -- --debug --no-bundle
& .\target\debug\dmstudio.exe
```

After inspecting and closing that app, check an absent bridge:

```powershell
$env:DMS_SD_BRIDGE = Join-Path (Get-Location) 'tmp\dms010-absent.dll'
if (Test-Path $env:DMS_SD_BRIDGE) { throw "Negative-control bridge must not exist" }
& .\target\debug\dmstudio.exe
```

**Setup**: Use the native Windows RTX A1000 device, existing pinned runtime
checkout, licensed SD 1.5 checkpoint, and previously configured CUDA build under
`tmp\dms024-build-windows-cuda`. Adjust the Visual Studio installation path
for another installed edition. Keep all logs/images under ignored `tmp\`.
Do not run the macOS-only measurement or 60-job evaluation on Windows and do
not force an OOM.

**What to observe**: Models identifies NVIDIA RTX A1000 Laptop GPU; expand
**Reference fit details** to inspect
**Discrete VRAM**, available GPU memory separately from system-used/available/
total RAM, and an unavailable Metal working-set limit. Fit is **Unknown** with
no measured peak/shared budget: the exact reference is Metal, not a validated
CUDA profile. With the bridge absent, also expect an explicit bridge
verification error and generation-unavailable recovery guidance. Navigate
Models/Create/Settings and confirm the content changes.

**Pass criteria**: All checks/builds and the enabled native smoke exit 0.
The smoke validates progress and a complete nonuniform 512x512 PPM. Both native
app states show the correct memory distinction and safe abstention; missing
bridge guidance is actionable. A passing unrated smoke does not establish a
Windows §13 denominator or CUDA fit/offload profile.

**Fail indicators**: A Windows configuration inherits the Mac's Fits/7 GiB
budget, discrete VRAM is labeled unified memory, absent readings become numeric
estimates, bridge verification failures are hidden, native generation fails,
or navigation does not update after rendering.

**Verification state (2026-10-28)**: Agent validation passed the full gate
(67 Rust tests, ten UI tests; one native test ignored by default on Windows),
CUDA rebuild, native desktop build, enabled supervisor smoke, and real native
WebView text/IPC assertions for both bridge states plus navigation. The smoke
took 177.30 seconds including identity verification, not isolated inference
timing. Evidence, hardware JSON, and screenshots are retained under
`tmp/dms010-windows-validation/20261028-224749/`; generated image:
`tmp/dms024-native-smoke/image-34600.ppm`. Installed Node was 24.18.0 rather
than pinned 24.16.0; the pin is unchanged. Windows owner review remains pending.
The evidence directory also contains a copy of the PPM and a PNG preview.
This tests original cumulative HEAD `1e9313e` (rewritten equivalent
`3426f3d`), not every historical commit separately.
It includes foundation fit/offload fake-worker regressions, but only one
standard-mode native CUDA generation; native CUDA CPU-offload trials were
not run in that handoff. The original sampler, 36-job study, and 60-job
evaluation are macOS-only. The separate Windows study below adds native CUDA
CPU-offload and memory evidence; it does not rerun or replace the Mac studies.

### DMS-010 Windows CUDA memory study

**Test command(s)** (PowerShell, repository root):

```powershell
make check
if ($LASTEXITCODE -ne 0) { throw "Product gate failed" }
cargo test -p dmstudio-inference-worker --test windows_fit reads_native_counters_without_attributing_other_processes_to_this_pid --locked -- --ignored --nocapture
if ($LASTEXITCODE -ne 0) { throw "Native WDDM counter check failed" }
$env:DMS_SD_BRIDGE = (Resolve-Path tmp\dms024-build-windows-cuda\bin\dmstudio-sdcpp-bridge.dll).Path
$env:DMS_SD_MODEL = (Resolve-Path tmp\dms021-sd15.safetensors).Path
New-Item -ItemType Directory -Force tmp\dms010-windows-study | Out-Null
cargo test -p dmstudio-inference-worker --test windows_fit records_windows_cuda_calibration_and_verification --locked -- --ignored --nocapture > tmp\dms010-windows-study\run.log 2>&1
$studyExitCode = $LASTEXITCODE
Get-Content tmp\dms010-windows-study\run.log -Tail 8
if ($studyExitCode -ne 0) { throw "Native CUDA memory study failed" }
```

**Setup**: Use only the native Windows device, existing pinned bridge, and
licensed checkpoint. Avoid concurrent inference. Do not stop unrelated
applications or force an OOM. `windows-sys` is a Windows-only test dependency;
no separate telemetry utility is installed. Windows PDH's
`GPU Process Memory` counter set must exist. NVIDIA per-process usage can be
`N/A` under WDDM; that output is not usable attribution. Each study creates
a timestamp/PID evidence directory under ignored `tmp\dms010-windows-study`.
Use a unique console-log filename to retain earlier logs when rerunning.
Allow approximately ten minutes on the observed baseline, not a timing
guarantee.

**What to observe**: `DMS010 windows_evidence=...` names the directory with
`provenance.json`, source patch/harness snapshots, `jobs.jsonl`, `summary.json`,
36 PPM images, 12 worker stderr logs, and per-job memory traces. Each
calibration/verification and standard/CPU-offload combination has three
fresh workers, each with one cold and two resident jobs. Every job is
`Unknown`. GPU traces match the worker PID and record dedicated/shared/total
committed bytes at a target 20 ms interval with actual elapsed timestamps.
Missing PID counters before CUDA initializes are explicitly absent, not
validated zero usage. Worker RAM uses working set/private commit plus their
OS-reported lifetime peaks; resident rows do not claim independent RAM peaks.
The final sampler also takes a completion-boundary sample.

**Pass criteria**: Ordinary `make check`, the separately enabled counter
check, and the 36-job study pass. `summary.json` reports `planned: 36`,
`attempts: 36`, `completed: 36`, `failures: []`, `inputsUnchanged: true`,
`passed: true`, and `ratedDenominator: 0`. Count exactly 36 distinct job IDs,
each with an attempted and completed event; all generated images are complete
nonuniform 512x512 PPMs. Each job has valid worker RAM and at least two
PID-attributed GPU samples. Review both mode logs: standard auto-fit may
already choose CPU parameters, so standard must not be described as a
no-offload control.

For review of the existing run without repeating generation:

```powershell
$evidence = 'tmp\dms010-windows-study\1793210052-25604'
Get-Content "$evidence\summary.json"
$jobs = Get-Content "$evidence\jobs.jsonl" | ForEach-Object { $_ | ConvertFrom-Json }
$jobs | Group-Object jobId | Group-Object Count | Select-Object Name,Count
$jobs | Where-Object { $_.event -eq 'completed' } | Group-Object series,mode | Select-Object Name,Count
(Get-ChildItem "$evidence\*.ppm").Count
Select-String -Path "$evidence\calibration-standard-0.stderr.log" -Pattern 'auto-fit:|total params memory size'
Select-String -Path "$evidence\calibration-cpu-offload-0.stderr.log" -Pattern 'total params memory size'
```

Expect 36 job IDs with two records each, nine completed jobs per series/mode,
and 36 images. Inspect representative images and traces as well as counts.

**Fail indicators**: Missing/invalid counters, other processes' instances
counted as worker usage, no GPU samples after CUDA initialization, a failed
startup/generation, missing progress or outcome, invalid image, changed input
hash, or any study failure. Also reject an interpretation that calls sampled
dedicated residency a CUDA allocation peak, treats GPU commit as entirely
VRAM, sums overlapping GPU/host accounting, or counts `Unknown` trials in
the fit/OOM denominator. Preserve failed or incomplete runs.

**Verification state (2026-10-28)**: The final native study passed 36/36
jobs with zero reported OOMs/other failures and unchanged inputs. Evidence:
`tmp/dms010-windows-study/1793210052-25604/`. The pre-hardening run also
passed 36/36 and remains separately recorded, not pooled. Final `make check`
passed 70 product Rust tests and ten UI tests; the native counter check passed.
Standard and explicit-offload
GPU maxima were identical; standard's logs already selected CPU parameters.
WDDM shared/committed accounting does not establish a separate, non-spill
VRAM requirement. No defensible CUDA candidate was frozen, so the proposed
separate 60-job rated evaluation is blocked. Windows remains `Unknown`,
no extra retry profile is enabled, and owner evidence review is pending.
See the research record's matrix, detailed maxima, and activation prerequisites.

### DMS-010 Windows CUDA allocation tracing

**Test command(s)** (PowerShell, repository root; run `make native` first):

```powershell
# Keep MSVC environment setup and native build in the same cmd.exe process.
& $env:ComSpec /d /c 'call "C:\Program Files\Microsoft Visual Studio\2022\Enterprise\VC\Auxiliary\Build\vcvars64.bat" >nul && cmake -S apps\inference-worker\native -B target\native\build -DDMS_BUILD_CUDA_MEMORY_TRACE=ON && cmake --build target\native\build --target dmstudio-cuda-memory-trace dmstudio-cuda-memory-self-check --parallel 2'
if ($LASTEXITCODE -ne 0) { throw "CUDA trace targets failed to build" }
$env:DMS_CUDA_MEMORY_TRACER = (Resolve-Path target\native\bin\dmstudio-cuda-memory-trace.dll).Path
$env:DMS_SD_BRIDGE = (Resolve-Path target\native\bin\dmstudio-sdcpp-bridge.dll).Path
$env:DMS_SD_MODEL = (Resolve-Path tmp\dms021-sd15.safetensors).Path
cargo test -p dmstudio-inference-worker --test windows_fit verifies_native_cuda --locked -- --ignored --nocapture --test-threads=1
if ($LASTEXITCODE -ne 0) { throw "CUDA allocation self-check or proxy smoke failed" }
$env:DMS_OLD_SD_BRIDGE = (Resolve-Path 'tmp\dms080-windows-validation-20261115-015750-40360\old-dmstudio-sdcpp-bridge.dll').Path
cargo test -p dmstudio-inference-worker --test windows_fit rejects_an_incompatible_bridge_through_the_cuda_trace_proxy --locked -- --ignored --nocapture
if ($LASTEXITCODE -ne 0) { throw "CUDA tracing proxy compatibility check failed" }
Remove-Item Env:\DMS_OLD_SD_BRIDGE
& $env:ComSpec /d /c 'call "C:\Program Files\Microsoft Visual Studio\2022\Enterprise\VC\Auxiliary\Build\vcvars64.bat" >nul && cmake -S apps\inference-worker\native -B target\native\build -DDMS_BUILD_CUDA_MEMORY_TRACE=OFF'
if ($LASTEXITCODE -ne 0) { throw "Could not disable the optional trace build" }
```

The following 36-generation study is separate from the proxy smoke checks:

```powershell
$stamp = Get-Date -Format yyyyMMdd-HHmmss
cargo test -p dmstudio-inference-worker --test windows_fit records_windows_cuda_calibration_and_verification --locked -- --ignored --nocapture > "tmp\dms010-windows-study\cuda-attributed-$stamp.log" 2>&1
$studyExitCode = $LASTEXITCODE
Remove-Item Env:\DMS_CUDA_MEMORY_TRACER
if ($studyExitCode -ne 0) { throw "CUDA-attributed study failed" }
```

**Setup**: Native Windows only. CUDA 12.6 with matching CUPTI headers/library
and runtime is required only for these optional targets. Adjust the VS setup
path if the installed edition differs. Building just the two named targets
does not rebuild the production bridge; retain its existing hash. Do not set
`CUDA_INJECTION64_PATH` globally or attach tracing to unrelated applications.
The old-bridge check uses a retained pre-fix DLL without the
sampling-progress marker; adjust the path only to another such bridge.
If stopping after the smoke checks, remove `DMS_CUDA_MEMORY_TRACER` from the
PowerShell environment. Disabling the CMake option keeps the already-built
test DLL available for a separately started study.
Avoid concurrent inference, do not stop unrelated apps, and do not force
system-wide memory exhaustion. Do not run `make check` while study workers
are running, because Windows locks their executable.

**What to observe**: The native self-check allocates 16 MiB via the CUDA
runtime, 4 MiB directly through the driver, 8 MiB of pinned host RAM, and one
VMM backing allocation. Its trace must count each once, keep mapped backing
alive after its handle closes, and return live allocations to zero after
unmapping/freeing. On the baseline the backing granularity is 2 MiB, yielding
22 MiB requested-device and 8 MiB pinned-host peaks. These are known test
allocations, not an inference requirement.

For inference workers the test-only tracer DLL also acts as a forwarding
bridge: it initializes CUPTI explicitly, loads the unchanged real bridge from
the child-only `DMS_CUDA_TRACE_BRIDGE` path, and delegates the existing ABI.
It forwards the current worker's LoRA-aware entry points and sampling-progress
capability; an incompatible underlying bridge is rejected rather than being
advertised as compatible.
The original bridge digest and tracer/proxy digest are recorded separately.
The tracer's directory is prepended only to the child's DLL search `PATH`
so its matching CUPTI dependency can load. Before the worker unloads the
proxy, it destroys the delegated context, unsubscribes its callbacks, and
writes a `finished` boundary. Missing completion boundaries or nonzero
worker exits fail the study.
Instrumentation can perturb memory and timing; this is not an uninstrumented
rated evaluation. Environment-based injection is used for the synthetic
self-check only: it did not initialize tracing for the dynamically loaded
inference bridge in the first attempted study.

Each study worker additionally writes `<worker>.allocations.jsonl` and a
post-shutdown `<worker>.allocations.summary.json`. Job ledger records contain
`cudaAllocations` and explicit `allocationError` fields. The provenance records
the tracer digest; snapshots include the C++ tracer and Rust accounting code.
Logs must confirm actual CPU parameter placement, not infer placement from
the requested standard/offload flag alone.

**Pass criteria**: Ordinary accounting regressions, the native self-check,
and the fresh 36-job study pass with no missing/unsupported allocation events,
API failures, PID/schema mismatches, missing sequence numbers, or unmatched
releases. `allocationTracingRequested` is true; all jobs have allocation
summaries, valid WDDM/RAM samples, progress, and complete nonuniform images.
All worker shutdowns succeed. VMM handles are distinct from their physical
backing lifetime; virtual-address reservations and mappings are not counted
again as new physical allocations.

**Fail indicators/limits**: Injection that fails to load must fail validation,
not fall back to WDDM-only success. Async/pool/array/imported/registered memory
or partial/aliased VMM mappings outside the supported accounting must be
reported as unsupported. Public API requested-byte high-water marks do not
include hidden CUDA context, module, or driver allocations, and are not WDDM
residency or paging measurements. Host allocations overlap process/WDDM
accounting; do not sum overlapping pools. Cumulative worker peaks include
earlier jobs. Calibration/verification remains `Unknown` with rated denominator
zero; a new frozen-budget review must precede any separate rated evaluation.

**Verification state (2026-10-29)**: Native synthetic and real-bridge live-read/
clean-shutdown checks passed. The final attributed study passed 36/36 jobs
in 579.34 seconds including setup/hashing. Evidence:
`tmp/dms010-windows-study/1793212249-34472/`; console:
`tmp/dms010-windows-study/cuda-proxy-study-shared-trace-final.log`.
An independent audit checked every attempt/completion pair, all 36 PPMs,
and all 12 final balanced traces. Four PNG previews are in the same folder.
Both execution modes had identical requested device/pinned-host maxima
2,524,586,240 / 2,851,326,080 bytes and zero managed allocations.
The research record preserves bring-up failures and details the proposed
calibration-only 3.75 GiB GPU / 9 GiB system budgets. At that checkpoint they
were not yet frozen or activated. The later owner-approved frozen-candidate
evaluation below did not meet its denominator.

**Compatibility recheck (2026-11-15)**: On the Windows RTX A1000 device, the
updated proxy passed the synthetic accounting self-check, one traced native
generation with balanced shutdown, and an incompatible-bridge rejection.
Evidence is under `tmp\dms010-windows-study\proxy-smoke-9160\` and
`tmp\dms080-windows-validation-20261115-015750-40360\`.
The full 36-generation allocation study was not rerun.

### DMS-010 frozen Windows candidate evaluation

**Test command(s)** (PowerShell, repository root):

```powershell
if (Test-Path Env:\DMS_CUDA_MEMORY_TRACER) { Remove-Item Env:\DMS_CUDA_MEMORY_TRACER }
$env:DMS_SD_BRIDGE = (Resolve-Path tmp\dms024-build-windows-cuda\bin\dmstudio-sdcpp-bridge.dll).Path
$env:DMS_SD_MODEL = (Resolve-Path tmp\dms021-sd15.safetensors).Path
$env:DMS_CUDA_FIT_CANDIDATE = (Resolve-Path tmp\dms010-windows-candidate\frozen-v1.json).Path
Get-FileHash $env:DMS_CUDA_FIT_CANDIDATE -Algorithm SHA256
New-Item -ItemType Directory -Force tmp\dms010-windows-rated | Out-Null
$stamp = Get-Date -Format yyyyMMdd-HHmmss
cargo test -p dmstudio-inference-worker --test windows_fit evaluates_frozen_windows_candidate_on_sixty_jobs --locked -- --ignored --nocapture > "tmp\dms010-windows-rated\evaluation-$stamp.log" 2>&1
$evaluationExitCode = $LASTEXITCODE
if ($evaluationExitCode -ne 0) { throw "Frozen Windows candidate did not pass; inspect its summary and every planned slot" }
```

**Setup**: Require the retained owner-approved frozen candidate, not an
arbitrarily generated replacement. It fixes 4,026,531,840 GPU bytes and
9,663,676,416 system bytes, exact RTX A1000/system capacity, original
bridge/checkpoint hashes, and the 512x512/20-step reference workload.
If the candidate is missing, reproduce calibration and obtain budget review
before freezing a new file; do not tune against evaluation jobs.
No CUPTI/proxy is used, and production profile data is not changed. The
test records the candidate digest before any evaluation job and rechecks
candidate/model/bridge identities afterward. Do not stop unrelated apps,
force an OOM, lower the frozen budget, or add worker allocations back to
available-memory snapshots to obtain eligibility.

**What to observe**: `DMS010 windows_rated_evidence=...` identifies the retained
candidate copy, source/harness snapshots, provenance, job ledger, worker logs,
images, WDDM/process traces, and summary. Twelve fresh workers each have
five planned slots (one cold, four resident), with seeds 3000-3059. Each
slot records either candidate `Fits` followed by an attempted/terminal pair,
or an explicit `ineligible` record containing the live snapshot and reason.
Classification uses the isolated frozen candidate, not the production registry.
Raw NVIDIA free VRAM and current system availability are checked before
every slot; retained resident allocations are not added back.

**Pass criteria**: All 60 planned slots are eligible, attempted, and completed;
zero ineligible slots or other failures; observed reported OOM rate strictly
below 2%; valid complete nonuniform images/progress; sampled dedicated and
lifetime private-commit maxima below the unchanged budgets; expected CPU
parameter placement and clean worker shutdown; unchanged candidate, model,
and bridge hashes. Require `considered: 60`, `attempts: 60`, `completed: 60`,
`ineligible: 0`, `inputsUnchanged: true`, and `observedGatePassed: true`.
A passing candidate-only evaluation would still not activate a production
profile or constitute a statistical safety guarantee.

**Fail indicators**: Unknown/ineligible slots are neither OOMs nor successful
generations and cannot be included in the rated denominator. In particular,
a worker retaining GPU allocations may leave raw free VRAM below the full
prospective budget, making later resident slots ineligible even if generation
could succeed. An incomplete 60-job denominator fails the evaluation; do not
silently replace resident slots with fresh-worker jobs or reinterpret the
budget as incremental headroom. Any budget/identity/placement/image/counter/
shutdown failure also fails the gate.

**Verification state (2026-10-29)**: This candidate **did not pass**.
All 60 planned slots were considered, but only 12 cold jobs were eligible
and generated; all completed without OOMs/other failures. All 48 resident
slots were explicitly ineligible (`Unknown`) because free VRAM was 3,747 MiB,
below the unchanged 3,840 MiB GPU budget; system RAM was sufficient.
The observed candidate rate is 0/12, not 0/60. Budget, placement, image,
counter, shutdown, and unchanged-identity checks passed for attempted jobs,
but the required complete denominator failed and Cargo exited nonzero.
Evidence: `tmp/dms010-windows-rated/1793247929-36784/` contains the exact
frozen candidate, 12 PPMs, two PNG previews, all 60 slot records, and audit.
Candidate SHA-256:
`cd9701b62cf30b4ab2c1355ebe7d21ad27eb4c8d564a6021488cf27774639289`.
No production activation or budget tuning followed. Resident admission/
headroom policy needs separate review before a new full evaluation.
The final ordinary `make check` passed 76 Rust and ten UI tests;
`tmp/dms010-windows-rated/make-check-final.log` is retained. The candidate
evaluation is ignored in that ordinary gate and remains explicitly failed.

## Product check gate

**Test command(s)**:

```bash
make check
```

**Setup**: Fresh clone; Rust toolchain from `rust-toolchain.toml` and Node.js from
`.nvmrc` installed; `npm ci` and `make setup-hooks` have been run.

**What to observe**: Full output of the check pipeline.

**Pass criteria**:

- Exit code 0
- Rust and frontend format, lint, test, type-check, and build checks pass
- The gate exits nonzero when any configured check fails yet

**Fail indicators**:

- Exit code non-zero
- Whitespace errors in staged or unstaged changes
- Pre-commit hook missing or not executable (`.git/hooks/pre-commit` should exist after `make setup-hooks`)

## DMS-034 repository layout and command forwarding

**Test command(s)** (from the repository root):

```bash
npm ci
make check
npm run tauri info
CARGO_TARGET_DIR="$PWD/tmp/dms021-cargo-target" cargo test \
  --manifest-path spikes/native-worker/Cargo.toml --all-targets --locked
npm run tauri dev
```

**Setup**: Follow [dev setup](dev-setup.md) for the current native device.
No inference runtime or model weights are required for these checks.
Do not run the frontend-only Vite server concurrently on port 1420.

**What to observe**: Installation uses the root npm lockfile; frontend commands
run in `apps/desktop/` and the production frontend output is
`apps/desktop/dist/`. Tauri discovers the desktop app and reports React/Vite,
`frontendDist: ../dist`, and port 1420. The product Rust workspace contains the
desktop shell and resolver, not the spike. The standalone spike runs 11 tests.
The native desktop opens the same welcome panel as the product foundation smoke
test above; resize it and close it normally, then stop development with Ctrl-C.

**Pass criteria**: Installation and all check commands exit 0. Tauri discovers
the relocated application from the unchanged root command. The window title is
"DM Studio", the "Local image generation" welcome panel appears, and resizing
and closing work without errors.

**Fail indicators**: Missing workspace/configuration/source errors, a spike
"believes it's in a workspace" error, incorrect frontend output location,
missing assets, or desktop startup/resize/close regressions.

**Native build-cache note**: These checks do not rebuild the native inference
runtime. For a later spike runtime rebuild, follow its
[README](../spikes/native-worker/README.md#fetch-and-build-the-pinned-runtime)
and choose a fresh ignored CMake build directory after the source move. Do not
delete or move retained `tmp/dms021-*` evidence.

**Verification state**: Native macOS clean installation, the product gate, all
11 spike tests, Cargo/Tauri discovery, a native debug desktop build, argument
forwarding, and frontend HTTP serving passed on 2026-10-27. The owner supplied
passing command output and confirmed the welcome panel, resizing, and clean
window close on the same date. Other-platform verification remains pending
until supplied; this migration adds no runtime support claim. The native
inference runtime was not rebuilt and image generation was not rerun.

## DMS-007 recipe schema and fixtures

**Test command(s)**:

```bash
cargo test -p dmstudio-resolver --test recipe --locked
cargo clippy -p dmstudio-resolver --all-targets --locked -- -D warnings
```

**Setup**: Install the pinned Rust toolchain from `rust-toolchain.toml`. No
model weights, source credentials, or desktop runtime are required.

**What to observe**: Each initial candidate recipe parses as `experimental`.
Unsupported schema versions, arbitrary source URLs, traversal paths, unknown
detection predicates, unlisted runtime flags, invalid parameter bounds,
duplicate flags, incompatible resolver ranges, and stable recipes without
complete validation or an exact runtime version must be rejected.

**Pass criteria**: Both commands exit 0. SD 1.5, SDXL, and FLUX.1 fixtures pass
without claiming runtime versions, external sources, or generation defaults;
invalid recipe cases fail validation. No recipe content is executed or fetched.

**Fail indicators**: A fixture is rejected, unsafe or unknown data is accepted,
an unverified default is exposed as usable, or either command fails.

## DMS-006 resolver baseline

The original SafeTensors-only baseline is superseded by the current
[DMS-009 detection and parser test plan](#dms-009-safetensors-and-gguf-detection).
No DMS-006-only commands remain necessary.

## DMS-021 native worker feasibility spike

**Test command(s)**:

On the current Mac, use the [already-built quick start](../spikes/native-worker/README.md#quick-start-on-the-current-mac-already-built), including its copy-paste generation, output inspection, and cancellation commands. For fresh builds and human verification on other devices, follow the platform-specific build and launch commands in that README. On each manually tested platform, run both `--mode cli` and `--mode ffi` with `--exercise-crash`; run each with `--repeats 2` to compare reload versus resident-context behavior. Also run the FFI mode with `--cancel-after-ms 3000` and the CLI mode with `--cancel-after-ms 7000` to exercise cancellation during generation.

**Setup**: Use the pinned stable-diffusion.cpp commit, the same SD 1.5 checkpoint, prompt, dimensions, steps, and seed for both paths. Review the checkpoint's CreativeML OpenRAIL-M license and verify its SHA-256 as documented in the spike README. Record OS/build toolchain, CPU/GPU/backend, memory, and exact build settings.

**What to observe**:

- Both worker modes load the model and write an image; the CLI path writes PNG and the FFI path writes PPM.
- `--exercise-crash` reports a killed worker while the parent remains alive and proceeds to the requested generation.
- FFI logs include progress callbacks and model-load time; repeated FFI generations reuse one worker context.
- Both modes print `image-content validation passed` for each image. The CLI worker passes `--batched-cfg off` and the FFI bridge uses the equivalent setting to avoid upstream Metal issue #2149; both still use the requested Metal backend.
- Cancellation returns a failed/cancelled job without terminating the parent.
- Record wall time and peak memory for the cold load and each generation where measurable.

**Pass criteria**:

- On macOS Apple Silicon with Metal, both paths generate a 512×512 image from the selected candidate model, the parent survives the crash probe, and the evidence is recorded.
- Open the generated images and confirm they contain visible, nonblank image content. Correct dimensions, a valid file format, and exit code 0 alone are not a pass. Older builds produced white output; rebuild both Rust workers and the native bridge before retesting the fix.
- Windows and Linux each build and run the same spike with CPU or Vulkan; a compile-only result does not count as a run.
- Failure, cancellation, and any platform-specific limitations are reported explicitly. Do not claim broader model or hardware support from this spike.

**Fail indicators**:

- The parent exits when a worker is killed or reports a failed worker as successful.
- Either integration path cannot produce a nonblank image on a required test target, cancellation cannot be observed, or build/link/runtime errors prevent a valid comparison.
- The tested model/hash, hardware/backend, or output measurements are missing or differ between comparisons without explanation.

### Windows RTX A1000 CUDA output review and rerun

**Setup**: Use this Windows worktree and the retained artifacts in its ignored
`tmp\` directory. CUDA outputs were agent-verified and the owner subsequently
confirmed Windows verification.
These commands assume the already-built CUDA runtime, Rust workers, and verified
checkpoint described in the research report.

**Test command(s)** (PowerShell at the repository root):

```powershell
Invoke-Item '.\tmp\dms021-windows-cuda-cli.png'
Invoke-Item '.\tmp\dms021-windows-cuda-cli-2.png'
Invoke-Item '.\tmp\dms021-windows-cuda-ffi-preview.png'
Invoke-Item '.\tmp\dms021-windows-cuda-ffi-2-preview.png'

$root = (Get-Location).Path
$env:DMS_SD_CLI = "$root\tmp\dms021-build-windows-cuda-msvc\bin\sd-cli.exe"
$env:DMS_SD_BRIDGE = "$root\tmp\dms021-build-windows-cuda-msvc\bin\dms-sdcpp-bridge.dll"
$env:PATH = "$env:CUDA_PATH\bin;$env:PATH"
$exe = "$root\tmp\dms021-cargo-target\release\dms-021.exe"
$model = "$root\tmp\dms021-sd15.safetensors"
& $exe --mode cli --backend cuda0 --model $model `
  --output "$root\tmp\dms021-owner-cuda-cli.png" `
  --prompt "a red paper kite in a blue sky" --width 512 --height 512 `
  --steps 20 --seed 42 --repeats 2 --exercise-crash
& $exe --mode ffi --backend cuda0 --model $model `
  --output "$root\tmp\dms021-owner-cuda-ffi.ppm" `
  --prompt "a red paper kite in a blue sky" --width 512 --height 512 `
  --steps 20 --seed 42 --repeats 2 --exercise-crash
& $exe --mode cli --backend cuda0 --model $model `
  --output "$root\tmp\dms021-owner-cuda-cancel-cli.png" `
  --prompt "a red paper kite in a blue sky" --width 512 --height 512 `
  --steps 20 --seed 42 --cancel-after-ms 7000
& $exe --mode ffi --backend cuda0 --model $model `
  --output "$root\tmp\dms021-owner-cuda-cancel-ffi.ppm" `
  --prompt "a red paper kite in a blue sky" --width 512 --height 512 `
  --steps 20 --seed 42 --cancel-after-ms 3000
```

**What to observe**: Open each retained image and confirm visible, nonblank content.
The FFI preview PNGs are conversions of the original PPMs. For reruns, generation
should return exit 0, print two `image-content validation passed` messages and
`crash probe: parent survived`; cancellation should return nonzero, with explicit
cancellation/failure messages. In another terminal, `nvidia-smi -l 1` should show
GPU activity during inference. Inspect CLI auto-fit logs for CUDA0 computation
and parameter placement; host-resident weights are allowed and must be recorded.

**Pass criteria**: Both CUDA paths generate visible 512x512 images, worker-kill
probes leave the supervisor alive, cancellation is reported as failure, and GPU
activity is observed. No fully GPU-resident or general 4 GB support claim follows.

**Fail indicators**: Blank images, DLL-load errors, missing CUDA device, OOM,
unreported CPU computation, or cancellation reported as success. GPU sampling is
device-wide and may miss short peaks; do not treat it as exact process VRAM usage.

### DMS-074 Windows Vulkan feasibility spike

**Setup**: Native Windows 11 only. Use the retained DMS-021 supervisor,
hash-verified SD 1.5 checkpoint, and Vulkan/CUDA spike binaries in this
worktree's ignored `tmp\` directory. Install NVIDIA / Intel device drivers.
The Vulkan build used LunarG SDK 1.4.363.0; the SDK is needed only to rebuild,
while generation requires the Windows Vulkan loader and a working vendor
driver/ICD.
Review the [research report](research/dms-074-windows-vulkan.md) for exact
runtime pins, model license, hardware, and evidence limitations. Backend
indices below match the tested machine (`vulkan0` Intel, `vulkan1` NVIDIA);
re-enumerate and confirm device identity before using them on another system.

**Test command(s)** (PowerShell at the repository root):

```powershell
$root = (Get-Location).Path
$exe = "$root\tmp\dms021-cargo-target\release\dms-021.exe"
$model = "$root\tmp\dms021-sd15.safetensors"

# Native NVIDIA Vulkan CLI and FFI; Vulkan build has CUDA disabled.
$env:DMS_SD_CLI = "$root\tmp\dms074\bin\sd-cli.exe"
$env:DMS_SD_BRIDGE = "$root\tmp\dms074\bin\dms-sdcpp-bridge.dll"
& $exe --mode cli --backend vulkan1 --model $model `
  --output "$root\tmp\dms074-vulkan\rerun-nvidia-cli.png" `
  --prompt "a red paper kite in a blue sky" --width 512 --height 512 `
  --steps 20 --seed 42 --repeats 2 --exercise-crash
& $exe --mode ffi --backend vulkan1 --model $model `
  --output "$root\tmp\dms074-vulkan\rerun-nvidia-ffi.ppm" `
  --prompt "a red paper kite in a blue sky" --width 512 --height 512 `
  --steps 20 --seed 42 --repeats 2 --exercise-crash

# Native Intel Vulkan FFI.
& $exe --mode ffi --backend vulkan0 --model $model `
  --output "$root\tmp\dms074-vulkan\rerun-intel-ffi.ppm" `
  --prompt "a red paper kite in a blue sky" --width 512 --height 512 `
  --steps 20 --seed 42 --exercise-crash

# Matched NVIDIA CUDA comparison.
$env:DMS_SD_CLI = "$root\tmp\dms074-cuda\bin\sd-cli.exe"
$env:DMS_SD_BRIDGE = "$root\tmp\dms074-cuda\bin\dms-sdcpp-bridge.dll"
$env:PATH = "$env:CUDA_PATH\bin;$env:PATH"
& $exe --mode cli --backend cuda0 --model $model `
  --output "$root\tmp\dms074-vulkan\rerun-cuda-cli.png" `
  --prompt "a red paper kite in a blue sky" --width 512 --height 512 `
  --steps 20 --seed 42 --repeats 2 --exercise-crash
& $exe --mode ffi --backend cuda0 --model $model `
  --output "$root\tmp\dms074-vulkan\rerun-cuda-ffi.ppm" `
  --prompt "a red paper kite in a blue sky" --width 512 --height 512 `
  --steps 20 --seed 42 --repeats 2 --exercise-crash

# Inspect retained previews from the recorded feasibility runs.
Invoke-Item "$root\tmp\dms074-vulkan\nvidia-cli.png"
Invoke-Item "$root\tmp\dms074-vulkan\intel-ffi-preview.png"
Invoke-Item "$root\tmp\dms074-vulkan\cuda-cli.png"
```

For cancellation, restore the Vulkan paths above and run each command
separately; nonzero exit is expected:

```powershell
& $exe --mode cli --backend vulkan1 --model $model `
  --output "$root\tmp\dms074-vulkan\rerun-cancel-cli.png" `
  --prompt "a red paper kite in a blue sky" --width 512 --height 512 `
  --steps 20 --seed 42 --cancel-after-ms 7000
& $exe --mode ffi --backend vulkan1 --model $model `
  --output "$root\tmp\dms074-vulkan\rerun-cancel-ffi.ppm" `
  --prompt "a red paper kite in a blue sky" --width 512 --height 512 `
  --steps 20 --seed 42 --cancel-after-ms 3000
```

**What to observe**: Each completed run reports `image-content validation
passed`; crash probes report `crash probe: parent survived`. FFI logs report
progress and context-load time. Confirm Vulkan compute is assigned to the
selected device and note where parameters are placed. Cancellation reports a
failed/cancelled worker and a nonzero exit. The report's image comparison and
timings are single-machine feasibility evidence, not a benchmark.

**Pass criteria**: Selected Vulkan CLI/FFI runs on NVIDIA and FFI on Intel
produce nonblank 512x512 outputs; matched CUDA runs complete; the supervisor
survives controlled worker kills; cancellation is not reported as success; and
backend/device and parameter-placement evidence is recorded. Keep the report's
qualification that per-operator CPU fallback was not conclusively traced.
AMD, other models, and product support remain unverified.

**Fail indicators**: Blank output, backend/device mismatch, loader or driver
errors, OOM, supervisor exit during a worker crash, or cancellation reported as
success. Do not treat successful Vulkan generation as broad vendor/model
support or as proof of zero CPU operator fallback.

### Rust MLX SDXL local trial

**Setup**: Current native M3 Max Mac only. This is an unintegrated, disposable
example, not a supervisor worker. Commands require the retained local
`tmp/dms021-mlx-gen` checkout (including its untracked `dms021_smoke.rs` example),
release binary, and hash-verified `tmp/dms021-sdxl-base` snapshot.
They do not work from a fresh repository clone alone. See the
[research report](research/dms-021-native-worker-spike.md#native-rust-mlx-trial-2026-10-27)
for pins, model license, file provenance, memory, and comparison limitations.
Do not use the failing combined comparison script as the image rerun command.

**Test command(s)** (from the repository root):

```sh
# Inspect retained output without rerunning inference.
open tmp/dms021-mlx-sdxl-1.png tmp/dms021-mlx-sdxl-2.png

# Explicit GPU evaluation, without loading model weights.
tmp/dms021-mlx-target/release/examples/dms021_smoke

# Generate twice on one loaded model; retain original evidence in tmp/.
/usr/bin/time -l tmp/dms021-mlx-target/release/examples/dms021_smoke \
  "$PWD/tmp/dms021-sdxl-base" "$PWD/tmp/dms021-mlx-owner-review"
open tmp/dms021-mlx-owner-review/dms021-mlx-sdxl-1.png \
  tmp/dms021-mlx-owner-review/dms021-mlx-sdxl-2.png
```

If the local example needs rebuilding, first confirm `xcrun metal --version`
works; the component prerequisite is in [dev setup](dev-setup.md). Then:

```sh
CARGO_HOME="$PWD/tmp/dms021-mlx-cargo-home" \
CARGO_TARGET_DIR="$PWD/tmp/dms021-mlx-target" \
MACOSX_DEPLOYMENT_TARGET=26.2 RUST_TEST_THREADS=1 \
cargo +stable build --release --locked \
  --manifest-path tmp/dms021-mlx-gen/Cargo.toml \
  -p mlx-gen-sdxl --example dms021_smoke
```

**What to observe**: `MLX GPU smoke passed: Device(gpu, 0)`, 20-step progress for
each generation, and two `image-content validation passed` messages. Open both
images; expect visible red/pink kite-like content against blue rather than
all-white, uniform-color, or noise-only images. The workload is fixed in the
local example: SDXL, 512x512, 20 steps, seed 42, guidance 7, Euler/discrete.
The original two outputs are identical for this seed. Record wall time and both
maximum RSS and peak memory footprint; do not report the lazy model-handle
construction time as fully evaluated cold load.

**Pass criteria**: GPU evaluation and generation exit 0, two visible nonblank
512x512 RGB outputs pass shape/content guards, and the owner accepts their
appearance as smoke-test output. This does not establish speed versus sd.cpp,
1024x1024 quality, cancellation/crash isolation, production stability, or other
hardware/model support.

**Fail indicators**: Missing compiler/model/local harness, GPU or allocation
errors, unexpected image shape, uniform or visually unusable output, or runtime
failure. The matched sd.cpp SDXL load attempts currently fail model detection;
do not treat that failure as a successful comparison or silently switch model,
backend, or inference language.

## DMS-063 image-to-image generation (native macOS)

**Status**: The implementation and representative native app-path tests are
complete for standard SD 1.5, SDXL, and FLUX.1 models on macOS/Metal, with
or without selected or setup-default LoRAs. Eligibility is family-gated, not
tied to exact checkpoint hashes; only the representative checkpoint/adapter
combinations below have been individually validated. On 2026-11-08 the owner
tried SD 1.5 and SDXL with and without LoRAs on native macOS, reported them
fine, and closed DMS-063. FLUX.1 image-to-image, JPEG/BMP sources, and
missing-source re-runs were not separately owner-checked.

**Test command(s)**:

Run each app-path integration test with a fresh run ID. These tests exercise
Create validation, the job queue, worker, native bridge, PNG metadata, and the
Gallery listing. Prepare all three model fixtures first:

```sh
set -eu
cd /Volumes/Data/Work/github/shmmsra/dmstudio
export DMS_SD_MODEL="${DMS_SD_MODEL:-$PWD/tmp/dms063-lora-validation-20261107/inputs/sd15.safetensors}"
export DMS_SDXL_MODEL="${DMS_SDXL_MODEL:-$PWD/tmp/dms039/sd_xl_base_1.0.safetensors}"
export DMS_FLUX_DIR="${DMS_FLUX_DIR:-$PWD/tmp/dms040}"
export DMS_TEST_RUN_ID="dms063-owner-$(date +%Y%m%d-%H%M%S)-$$"
printf '%s  %s\n' \
  6ce0161689b3853acaa03779ec93eafe75a02f4ced659bee03f50797806fa2fa \
  "$DMS_SD_MODEL" | shasum -a 256 -c -
printf '%s  %s\n' \
  31e35c80fc4829d14f90153f4c74cd59c90b779f6afe05a74cd6120b893f7e5b \
  "$DMS_SDXL_MODEL" | shasum -a 256 -c -
printf '%s  %s\n' \
  10d677a8811fc8dffc00ff7ffde9ed0fbc802d0e3856905f2adbb5b86affb7b7 \
  recipes/parity/stable-diffusion-1-5/defaults-portrait.png | shasum -a 256 -c -
test -d "$DMS_FLUX_DIR"
make native
DMS_TEST_RUN_ID="${DMS_TEST_RUN_ID}-sd15" cargo test -p dmstudio --lib \
  image_to_image_app_path::opaque_png_generates_with_image_strength_through_the_app \
  -- --ignored --exact --nocapture
DMS_TEST_RUN_ID="${DMS_TEST_RUN_ID}-sdxl" DMS_SDXL_MODEL="$DMS_SDXL_MODEL" \
  cargo test -p dmstudio --lib \
  sdxl_app_path::the_sdxl_setup_generates_at_its_presets_through_the_app \
  -- --ignored --exact --nocapture
DMS_TEST_RUN_ID="${DMS_TEST_RUN_ID}-flux" DMS_FLUX_DIR="$DMS_FLUX_DIR" \
  cargo test -p dmstudio --lib \
  flux_app_path::the_flux_setup_generates_at_its_presets_through_the_app \
  -- --ignored --exact --nocapture
DMS_TEST_RUN_ID="${DMS_TEST_RUN_ID}-lora-sd15" DMS_SD_MODEL="$DMS_SD_MODEL" \
  cargo test -p dmstudio --lib \
  lora_app_path::sd15_image_and_lora_change_images_through_the_app \
  -- --ignored --exact --nocapture
DMS_TEST_RUN_ID="${DMS_TEST_RUN_ID}-lora-sdxl" DMS_SDXL_MODEL="$DMS_SDXL_MODEL" \
  cargo test -p dmstudio --lib \
  lora_app_path::sdxl_image_and_lora_change_images_through_the_app \
  -- --ignored --exact --nocapture
DMS_TEST_RUN_ID="${DMS_TEST_RUN_ID}-lora-flux" DMS_FLUX_DIR="$DMS_FLUX_DIR" \
  cargo test -p dmstudio --lib \
  lora_app_path::flux_image_and_lora_change_images_through_the_app \
  -- --ignored --exact --nocapture
DMS_TEST_RUN_ID="${DMS_TEST_RUN_ID}-formats" DMS_SD_MODEL="$DMS_SD_MODEL" \
  cargo test -p dmstudio --lib \
  lora_app_path::normalized_jpeg_and_bmp_generate_and_rerun_through_the_app \
  -- --ignored --exact --nocapture
```

The SDXL fixture can be provisioned by following the DMS-039 model-download
steps; its expected SHA-256 is shown above. Provision the four pinned FLUX.1
Schnell files using the DMS-040 steps; keep them together in `DMS_FLUX_DIR`.
The three LoRA tests also require the corresponding retained DMS-020
`models/{sd15,sdxl,flux}.safetensors` fixtures. Override `DMS_SD_MODEL` with
an available pinned checkpoint with a `.safetensors` filename if needed.
The tests create isolated data under `tmp/` and preserve their outputs.

For the desktop walkthrough, start the native app after `make native`:

```sh
npm run tauri dev
```

**Setup**: Use the native M3 Max/macOS device with Metal. Keep at least 15 GiB
free before running the SDXL integration test; its isolated app data duplicates
the 6.9 GB checkpoint temporarily. The FLUX.1 Schnell test requires roughly
23 GB of pinned model files in `DMS_FLUX_DIR` and sufficient unified memory.
The source fixture is the committed opaque RGB image
`recipes/parity/stable-diffusion-1-5/defaults-portrait.png`. The combined tests
require at least 5 GiB free disk and 15% system-wide free memory; run families
sequentially and stop if resources are insufficient. Supported models must be
recognized as standard SD 1.5, SDXL, or FLUX.1 architectures. Other families,
specialized variants reported under other architecture IDs, non-macOS platforms,
and inpainting are not part of this unmasked DMS-063 workflow; separately gated
DMS-064 inpainting is described below. A specialized variant reported as one of the
supported family IDs can pass the gate but is not individually tested. A family
match does not mean every checkpoint has been validated or will produce good
results.

**What to observe**:

1. In Create, select one ready model from each family: standard SD 1.5, SDXL,
   and FLUX.1. Image-to-image controls must be available for these setups,
   including those with default LoRAs; unsupported families must explain why
   the feature is disabled. Choose `defaults-portrait.png`; its preview and
   dimensions appear.
   The strength control accepts 0.05 through 1.00. Transparent PNGs, selected
   files or retained PNGs over 64 MiB, and images over 16,777,216 pixels must
   fail clearly; fully opaque alpha PNGs and grayscale PNGs are allowed.
2. With the same prompt, seed, and settings, generate at strength 0.25 and
   again at 0.75 for each family. Both jobs must complete; compare the lower
   strength with a text-only baseline and with the higher strength. On the
   fixed native test fixture, the lower strength
   had higher source luma SSIM for each representative checkpoint; this is not
   a general quality or prompt-accuracy measure. At FLUX.1 Schnell's default
   four steps, the tested 0.75 result was identical to text-to-image even with
   a source selected; try a lower strength when the source has too little
   influence. Remove the source and verify text-to-image still works.
3. Re-select a source, generate, then re-run that saved image from Gallery; its
   source preview and strength must be restored. Saved PNG metadata must record
   source checksum and strength without storing the source path or raw bytes.
   The Gallery tab must load the image-to-image result without an
   adapter-metadata/index error.
   The right-side details must show “Reference image: Used · strength …” but no
   source thumbnail. For text-to-image outputs, details must say “Reference
   image: Not used.” Open View larger; its info area must show a compact preview
   of the retained local source. If that source is unavailable, keep the “Used”
   fact and show that the preview is unavailable in the dialog.
   Resize the window: Model and Reference image should share a row when space
   permits and wrap on narrower panes; Prompt stays on its own full-width row.
   Re-run an image with a retained source: once model options are available, the
   form must show prompt/settings/seed and strength without waiting for the
   source preview or saved-settings check. Any pending settings check is inline;
   source loading stays in its own area. Generate remains disabled until required
   checks pass. Edit the prompt, seed, model, or strength while preparation is
   pending; late responses must not overwrite those edits or a newer selection.
   If the retained source is missing or changed, Create must keep the prompt,
   source selection and strength with a local source error, and disable Generate
   rather than silently falling back to text-to-image. Replace the source to
   recover, or explicitly remove it to choose text-to-image. Also check that a
   failed saved-settings check leaves the form visible with Try again, and that
   New Session discards the old handoff without a late response restoring it.
   Remove the source from Create,
   then delete the final output that references it and sync Gallery; the
   now-unreferenced retained source must be pruned.
4. With a supported model, source PNG, and fixed seed, add a known compatible
   LoRA in Advanced at weight 1 and generate at strength 0.25. Verify the
   job completes and compare it with an otherwise identical image without the
   adapter. Results depend on the adapter and prompt. In Gallery, the combined
   output must show both reference strength and LoRA name/weight. Re-run it:
   the source, strength, adapter, and weight must all be restored. Change the
   weight or remove the adapter and generate again; the source must remain
   selected. Select the completed combined job in Create's **This session**
   history and verify it restores both inputs as well. Cancel another combined
   job, select it in history, and verify its source, strength, adapter, and
   weight are also restored.
   For recovery checks, use a unique disposable adapter imported with **Keep
   files where they are**, as prepared in the DMS-020 runbook; never alter
   retained fixtures or a file shared by other jobs. Temporarily move that
   copy aside, refresh, and prepare the saved combined image again. Its
   missing adapter must stay visible and disable Generate until re-imported
   or explicitly removed; removing it must not remove the source. Restore
   the copy afterward. If its bytes change without changing its size, the
   worker's checksum check may detect that only after Generate; the job must
   fail visibly without producing an output. If a disposable retained source
   is missing or changed, it must stay visible with an error until replaced or
   explicitly removed; removing it must not remove the adapter. Restore test
   files afterward. An unknown-family adapter still requires explicit
   confirmation. If the SD 1.5 Stickers or SDXL Pixel Art setup is installed,
   check its default LoRA can be used with a source without selecting it a
   second time.
   Open Help → Image-to-image and confirm the family/platform scope, supported
   source formats and size limits, strength caveat, LoRA support, and
   source-retention limits.

**Owner follow-up result (2026-11-07)**: The owner confirmed the flowing Gallery
facts and progressive re-run walkthrough passed, including localized source
loading/errors, preserved edits, and explicit replacement/removal for an
unavailable source. This confirms the UI follow-up only, not the complete
three-family generation walkthrough below.

**Compact Create controls follow-up (native confirmation pending)**:

- **Test command**: `npm run tauri -- dev` from the repository root, or use the
  already-running native development app after its frontend reload.
- **Setup**: Choose a ready model and a valid opaque portrait or landscape PNG.
- **Observe**: The descriptor reads `Model family: ...` using the actual
  architecture label. PNG guidance is absent from the permanent form copy;
  hover, tab to, or click the info icon beside Image-to-image to open it, and
  press Escape to dismiss it. LoRA guidance retains the same interaction.
  PNG guidance uses the available panel width up to 300px, rather than a thin
  legend-width column; narrow panels must still contain the overlay.
  The right-side source rendition is at most 200px high and preserves its
  aspect ratio. The X is hidden until hovering the source area or focusing its
  removal button by keyboard; it remains visible on devices without hover.
  The X is in its top-right corner, also during loading/errors;
  activate it by mouse or keyboard to remove the source and strength controls.
  The center/result preview must retain its previous sizing.
- **Pass**: All observations above hold; removal remains explicit, and pending
  or failed source validation still blocks Generate until removal/replacement.
- **Fail**: Persistent guidance copy consumes form space, the overlay cannot
  be reached/dismissed by keyboard, a distorted/oversized source appears, X
  becomes unavailable during an error, stays visible without hover/focus on a
  mouse device, guidance stays unnecessarily narrow or escapes the panel, or
  the center/result preview shrinks.

The owner requested no test-suite rerun during this compact-control follow-up.
The owner later responded "lgtm" to the screenshot-led hover/overlay refinement;
individual checklist steps were not separately reported. The complete
three-family generation walkthrough remains pending. The subsequent
pre-commit `make check` passed with 398 Rust and 307 UI tests; 29 Rust tests
were ignored.

**Combined workflow UI follow-up (owner confirmed)**:

The owner tried the combined workflow and reported it mostly fine, without
reporting individual checklist steps or all-family coverage. The owner later
confirmed the layout changes looked good; individual checklist steps were not
separately reported. The owner requested no full-suite rerun during this UI
follow-up. The subsequent pre-commit `make check` passed with 405 Rust and 315
UI tests; 32 Rust tests were ignored.

**Test command(s)**: `npm run tauri dev` from the repository root, or use the
already-running native app after its frontend reload.

**Setup**: Have a saved landscape and portrait image and a ready model with
selected or setup-default LoRAs so Advanced starts expanded.

**What to observe**: Open View larger in Gallery at a wide window size: the
dialog uses up to 1360px width, with the information column capped at 400px
and extra width allocated to the image. Resize to a narrow window; the existing
stacked layout, contained image, independently scrolling information, and
keyboard close behavior remain usable. Check the shared dialog from Create
and CivitAI examples when available.
With Advanced expanded, navigate from Create to another tab and back repeatedly.
Before clicking any Create control, Square/Portrait/Landscape must have their
normal compact two-line height. Repeat with Advanced collapsed and after a
Gallery re-run that preselects LoRAs. Preset selection must still update Width
and Height; custom dimensions and selected-preset highlighting remain correct.
In Help, search for "Denoising strength and LoRA weight"; verify the explanation
distinguishes the two controls, recommends controlled fixed-seed comparisons,
and retains the separate Image-to-image topic's FLUX.1 low-step caveat.

**Pass criteria**: Extra dialog width benefits the image without distorting it
or clipping information; presets have stable compact height immediately on
return to Create without requiring another interaction; parameter guidance is
available offline.

**Fail indicators**: Inflated preset buttons on tab return, changed dimensions
or lost selections, a distorted image, clipped/overflowing dialog controls,
or inaccessible technical Help guidance.

**JPEG/BMP source-format follow-up (owner accepted for now)**:

The SD 1.5 app-path test passed on 2026-11-08 with the fixed portrait encoded
as JPEG and BMP, without an adapter. Both sources affected the generated
pixels and each Gallery-prepared re-run reproduced its first output exactly
(mean RGB difference 0.000). This exercises the queue, worker, native bridge,
metadata and Gallery index but bypasses React and Tauri IPC. It does not
establish results for other checkpoints, image contents, or devices.

**Owner result (2026-11-08)**: The owner responded "lgtm for now" to this
manual verification plan and requested a commit. Individual checks were not
separately reported; do not record each checklist item as passed. The complete
native desktop walkthrough remains pending.

**Test command(s)**: From the repository root, create a fresh disposable
fixture folder and start the native desktop app:

```sh
set -eu
cd /Volumes/Data/Work/github/shmmsra/dmstudio
export DMS_OWNER_DIR="$PWD/tmp/dms063-owner-formats-$(date +%Y%m%d-%H%M%S)-$$"
mkdir "$DMS_OWNER_DIR"
sips -s format jpeg recipes/parity/stable-diffusion-1-5/defaults-portrait.png \
  --out "$DMS_OWNER_DIR/source.jpg" >/dev/null
sips -s format bmp recipes/parity/stable-diffusion-1-5/defaults-portrait.png \
  --out "$DMS_OWNER_DIR/source.bmp" >/dev/null
python3 - "$DMS_OWNER_DIR" <<'PY'
import pathlib, struct, sys, zlib

root = pathlib.Path(sys.argv[1])
jpeg = (root / "source.jpg").read_bytes()
assert jpeg[:2] == b"\xff\xd8" and jpeg[-2:] == b"\xff\xd9"
(root / "source.jpeg").write_bytes(jpeg)
(root / "truncated.jpg").write_bytes(jpeg[:-2])

# Replace any EXIF supplied by the converter with orientation 6. The preview
# should rotate 90 degrees clockwise.
offset = 2
clean = bytearray(jpeg[:2])
while True:
    start = offset
    assert jpeg[offset] == 0xff
    while jpeg[offset] == 0xff:
        offset += 1
    marker = jpeg[offset]
    offset += 1
    if marker == 0xda:
        clean.extend(jpeg[start:])
        break
    if marker == 1 or 0xd0 <= marker <= 0xd7:
        clean.extend(jpeg[start:offset])
        continue
    size = int.from_bytes(jpeg[offset:offset + 2], "big")
    end = offset + size
    assert size >= 2 and end <= len(jpeg)
    if marker != 0xe1 or jpeg[offset + 2:offset + 8] != b"Exif\0\0":
        clean.extend(jpeg[start:end])
    offset = end
tiff = b"II" + struct.pack("<HIH", 42, 8, 1)
tiff += struct.pack("<HHIH", 0x112, 3, 1, 6) + b"\0\0"
tiff += struct.pack("<I", 0)
exif = b"Exif\0\0" + tiff
segment = b"\xff\xe1" + struct.pack(">H", len(exif) + 2) + exif
(root / "rotated-exif.jpg").write_bytes(clean[:2] + segment + clean[2:])

def chunk(name, data):
    return (struct.pack(">I", len(data)) + name + data
            + struct.pack(">I", zlib.crc32(name + data)))

ihdr = struct.pack(">IIBBBBB", 1, 1, 8, 6, 0, 0, 0)
png = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr)
png += chunk(b"IDAT", zlib.compress(b"\0\xff\0\0\x80")) + chunk(b"IEND", b"")
(root / "transparent.png").write_bytes(png)

# Sparse disposable files: the JPEG exceeds 64 MiB, and the valid black BMP
# is just above the 16,777,216-pixel limit while remaining under 64 MiB.
with (root / "over-64MiB.jpg").open("wb") as file:
    file.write(jpeg)
    file.truncate(64 * 1024 * 1024 + 1)
width, height = 4097, 4096
row_bytes = (width * 3 + 3) & ~3
size = row_bytes * height
with (root / "over-pixels.bmp").open("wb") as file:
    file.write(b"BM" + struct.pack("<IHHI", 54 + size, 0, 0, 54))
    file.write(struct.pack("<IiiHHIIiiII", 40, width, height, 1, 24, 0,
                           size, 2835, 2835, 0, 0))
    file.truncate(54 + size)
print(f"Fixtures: {root}")
PY
```

For an optional developer-only check of the fixture files through source
selection, run this in the same terminal before starting the app:

```sh
DMS_SOURCE_FIXTURES="$DMS_OWNER_DIR" cargo test --locked -p dmstudio --lib \
  generation::tests::manual_reference_fixtures_use_the_source_selection_path \
  -- --ignored --exact
```

Start the app:

```sh
make native
npm run tauri dev
```

**Setup**: Use macOS/Metal and a ready SD 1.5, SDXL, or FLUX.1 model; select a
compatible LoRA for the combined check. The commands create local fixtures in
the printed `tmp/` folder without changing the original portrait. Generation
creates normal app-data outputs and retained sources. Large reference images
and their previews can temporarily consume substantial memory. The converted
JPEG/BMP PNGs omit original metadata and do not color-manage embedded profiles.

**What to observe**:

1. In Create, select `source.jpg`, `source.jpeg`, and `source.bmp` in turn;
   each preview and its 512 × 512 dimensions must appear. `rotated-exif.jpg`
   must display the portrait rotated 90 degrees clockwise relative to
   `source.jpg`. The originals in the fixture folder must remain unchanged.
2. Select the committed `defaults-portrait.png` as a PNG regression check.
   Select `transparent.png`, `truncated.jpg`, `over-64MiB.jpg`, and
   `over-pixels.bmp` in turn; each must show a selection error rather than
   becoming the active source. If a valid source was already selected, it
   remains selected. GIF/TIFF/WebP are outside the picker's supported formats
   and must be rejected if selected.
3. Generate one image from JPEG and one from BMP with a fixed seed and strength
   0.25, adding a compatible LoRA to one. In Gallery, verify reference strength
   and, for the combined job, the LoRA name/weight. Re-run each: Create must
   restore its preview, strength, and any adapter; Generate must work. Select
   a completed combined job in This session history and confirm the same inputs.
   Remove the source and verify text-to-image is still available.
4. Open Help → Image-to-image and check the format, color-profile, 64 MiB,
   16-megapixel, and old-worker limitations. Older workers' 16 MiB compatibility
   boundary is covered by the focused supervisor test below; do not downgrade
   a working installation just to exercise it.

Run the following command in another terminal:

```sh
cd /Volumes/Data/Work/github/shmmsra/dmstudio
cargo test --locked -p dmstudio-worker --test supervisor \
  large_sources_require_an_explicit_worker_capability_for_both_image_commands \
  -- --exact
```

**Pass criteria**: Valid images preview with the expected orientation and
generate/re-run with the original reference and adapter selections; invalid or
oversized files produce an error; Help describes the above limitations. The
supervisor test passes without dispatching larger sources to an old worker.

**Fail indicators**: A supported image cannot be selected, orientation is
incorrect, a rejected input replaces the prior source, an output or re-run
silently drops the source/LoRA, text-to-image stops working, or limits/Help
are wrong. Preserve the printed fixture path and report the input and error.

**Pass criteria**: All image-only and combined app-path tests complete. At
strength 0.25, each combined fixture differs from its image-only and
text-plus-LoRA baselines; strength changes affect the tested outputs, and
Gallery preserves the recorded inputs. The owner confirms the complete desktop
walkthrough on the native Mac across all three model families and the combined
workflow. Record any missing or skipped manual steps as pending, not passed.
Record poor output quality as checkpoint-specific feedback, not as evidence
that all checkpoints work or fail.

**Fail indicators**: At the tested lower strength, the source or adapter has
no measurable effect; the worker accepts unsupported or transparent inputs,
a known incompatible LoRA is allowed, Gallery
silently drops either input on re-run, a changed/missing input is silently
discarded, or text-to-image behavior regresses. The documented FLUX
0.75/four-step limitation is not evidence that every strength preserves the
source. Do not infer Windows, Linux, untested architecture families, or
per-checkpoint quality from these representative tests.

---

## DMS-064 mask-based inpainting (native macOS)

**Status**: The owner confirmed "manual test passed" for the around-mask revision (step 9) on 2026-11-09. On 2026-11-10 the owner confirmed the focused hidden-size model-switch, masked-generation and Whole image recovery walkthrough passed. The memory-estimate and invalid non-size settings checks in step 17 and steps 10–16 have not been separately confirmed. Standard SD 1.5/SDXL and complete FLUX.1 eligibility is family/readiness
based; individual checkpoints are not all validated. Windows/Linux remain unsupported.
The owner tried Pixel Art XL with NextGen Pony and SDXL Inpainting 0.1 and
requested closure on 2026-11-11. The broader LoRA-plus-mask walkthrough in
step 18, including re-run, adapter-removal, fill and recovery checks, was not
separately confirmed and is not claimed as passed.

**Test command(s)**, from the repository root:

```sh
make native
npm run tauri dev
```

To reproduce the separate automated desktop-core/worker matrix, with the exact
local files from the feasibility report and sufficient available memory:

```sh
export DMS_TEST_RUN_ID="dms064-owner-$(date +%Y%m%d-%H%M%S)-$$"
export DMS_SD_MODEL="$PWD/tmp/dms063-lora-validation-20261107/inputs/sd15.safetensors"
export DMS_SDXL_MODEL="$PWD/tmp/dms039/sd_xl_base_1.0.safetensors"
export DMS_INPAINT_MODEL="$PWD/tmp/dms064-feasibility-20261108/dedicated.safetensors"
export DMS_SDXL_INPAINT_MODEL="$PWD/tmp/dms064-sdxl-inpainting.safetensors"
export DMS_FLUX_DIR="$PWD/tmp/dms040"
export DMS_COMMUNITY_MODEL="$HOME/Library/Application Support/com.dmstudio.desktop/components/sha256/be/be1d90c4abb7bb0183f267f899f38b44112ad6ef9a757a6723514ea4e9be15dc"
cargo test -p dmstudio --lib inpainting_app_path:: \
  -- --ignored --nocapture --test-threads=1
```

The test checks four reference configurations, the owner's locally registered
AbsoluteRealityV1.6525_pruned checkpoint (replace its path above if relocated),
and the pinned experimental SDXL Inpainting 0.1 setup. It also runs the
masked-LoRA comparisons using the SD 1.5, SDXL and FLUX fixtures under
`tmp/dms020-lora-feasibility-20261106/models/`; those files must be present.
The pinned SDXL setup is associated
with its recipe in isolated app data and must reject both text-only and unmasked
image-to-image requests before inference.
It checks preview delivery, output-size geometry, and exact preservation boundaries
as well as final output for both inpainting areas. Around-mask cases also check
the near-native generation size, a full source-size output, bit-identical pixels
outside the painted area, and v6 metadata re-runs. A Fill from surroundings
around-mask case at strength 1.0 checks the same preservation boundary, v7
metadata, and re-run. It uses isolated app data in
`tmp/$DMS_TEST_RUN_ID/`, and runs sequentially. The FLUX case needs its
four pinned files and about 23 GB of model storage; do not run the cases
concurrently. It exercises desktop core, queue, worker, bridge, saved
metadata, and Gallery re-run logic, not React or Tauri IPC.
The masked-LoRA cases compare repeated baselines with the same source, mask,
seed, model and settings, then require a measurable adapter effect at weight 1.
They check previews and pixel preservation, v8 metadata and the companion
index, explicit empty selections, a source-bound Gallery replay, and an
Around mask/Fill from surroundings combination.

**Setup**: Use the native M3 Max/macOS Metal device and sufficient free
memory. In Models, have the tested SD 1.5, SDXL, and FLUX.1 Schnell setup
files available; import the tested dedicated Realistic Vision V5.1
inpainting checkpoint locally if it is not already present. The exact
filenames and checksums are listed in the
[feasibility report](research/dms-064-inpainting-feasibility.md). Select
`recipes/parity/stable-diffusion-1-5/defaults-portrait.png` as the source.
For the unavailable-mask check, create a unique disposable mask that no
other output uses and restore it afterward; never alter a shared model file.

**What to observe**:

1. Select each reference model and the downloaded **AbsoluteRealityV1.6525_pruned**
   checkpoint. Inpainting is offered separately
   from image-to-image; the dedicated checkpoint says inpainting only and
   cannot generate until a source and saved mask are supplied. Choose the
   source and **Paint a mask**. Paint and erase, change brush size, hide and
   show the red preview, and clear the mask. The editor opens in a dialog
   with controls on the right; portrait and landscape sources fit without
   stretching the overlay. Focus the canvas and use arrow keys, Shift+arrow,
   Space, and Enter. Generate stays disabled while the dialog is open.
   Save a nonempty mask: the dialog closes and the source thumbnail shows red.
   Reopen with **Edit mask**, change feather and strokes, then **Close** or
   Escape: the previous saved mask/settings remain. Closing a new draft restores
   unmasked generation. Tab stays inside the dialog and focus returns to its opener.
2. With a fixed seed and prompt, create an output with feather 12 and **Inside
   painted area**; repeat with **Across boundary**, then move the painted
   area and generate again. The mask stays aligned with the source as output
   size/aspect ratio changes. Inside leaves the unpainted area of the
   transformed source unchanged; Across may change the specified halo but
   must leave pixels beyond it unchanged. The numeric checks in the automated
   matrix independently verify these boundaries and mask-position response.
   During denoising, step previews appear before the final image and preserve
   the same unpainted boundaries; their edited area can look blocky.
   Quality and prompt adherence can vary; feathering is not a seamlessness
   guarantee.
3. Add a compatible LoRA in Advanced while a mask is active: Generate remains
   enabled. Generate with and without that adapter at the same seed and
   settings; the mask and source stay present and the selected LoRA is recorded.
   A known mismatched adapter must still block Generate; an unknown-family
   adapter shows only a `(compatibility unknown)` note. Switch to a model outside the supported families or a disallowed specialized variant:
   Generate remains disabled with the mask retained and an explanation beside it.
   A ready downloaded standard SD 1.5/SDXL checkpoint must not be blocked solely
   because its checksum differs from a base model.
   Remove the mask or source explicitly and verify ordinary image-to-image
   and text-to-image still work on an ordinary supported model.
4. Open the saved masked image in Gallery. Details show the mask, feather,
   placement, and source strength; Technical details shows the full mask
   SHA-256. Re-run it and select the completed job in This session: each
   restores source, mask, strength, feather, and placement. Change a mask
   setting in **Edit mask** while the Gallery check is pending; a late response
   must not overwrite that draft. Save commits it; Close discards it. Re-runs show
   the masked source thumbnail without automatically opening the dialog.
5. To test a missing mask, copy the full checksum of the unique disposable
   output, then run the following in a second terminal and paste it at the
   prompt. The command refuses to overwrite an existing backup.

   ```sh
   read -r DMS_MASK_SHA
   DMS_MASK_FILE="$HOME/Library/Application Support/com.dmstudio.desktop/generation-masks/$DMS_MASK_SHA.png"
   test -f "$DMS_MASK_FILE" && test ! -e "$DMS_MASK_FILE.dms064-backup" && \
     mv "$DMS_MASK_FILE" "$DMS_MASK_FILE.dms064-backup"
   ```

   Re-run that image from Gallery: an explicit missing/changed input error
   must block the request, never switch it to unmasked generation. Restore
   the original immediately, even if the check fails:

   ```sh
   test ! -e "$DMS_MASK_FILE" && \
     mv "$DMS_MASK_FILE.dms064-backup" "$DMS_MASK_FILE"
   ```

6. In Help, search for **Inpainting** and verify mask controls, crop,
   feather placement, family/readiness and dedicated/platform scope, LoRA
   support and compatibility limits, Masked content guidance, local retention, and re-run failure
   behavior. Search for **Re-run from this image** and verify the Gallery and
   CivitAI example explanations.

7. Whole-image area: use the owner's 1080x1920 bird source, or another portrait
   with its target near the top. In the mask dialog, select **Inpaint area →
   Whole image** (new masks default to Around mask). At 512x512, the dialog's crop starts at source row 420 and
   excludes the top target: it is shaded. Paint only that target and Save:
   Save stays in the dialog with an outside-output-crop error, not a
   missing/changed-file error. Close, choose 512x768, and paint/save the target:
   this crop starts at row 150 and includes it. Generate must enable for a
   valid prompt/model. Switch back to square: Generate disables immediately
   and shows the crop reason. Restore portrait: it enables without repainting.
   Edit and Close an invalid saved crop, then restore dimensions: no stale
   validation or draft flag may keep generation enabled or blocked incorrectly.
   A tiny region lost during nearest resizing must give larger-area/output
   advice. If feathering rounds a region to zero opacity, worker recovery must
   say to reduce feathering or enlarge the region, not that files changed.

8. With the original green leaf and the saved leaf mask, fix a yellow-leaf
   prompt, seed, model, size and sampling settings. Compare strength 0.20 with
   0.65/0.85 on AbsoluteReality. The info button beside Denoising strength shows
   source-reconstruction advice;
   stronger values should allow visibly larger edits, not guarantee a color
   match on every model. Running masked previews say **approximate masked
   preview** and can be blocky; the final image has no approximate label.
   Remove the mask and verify ordinary previews/generation are unchanged.
   Help explains crop recovery, strength guidance and approximate projections.

9. Around-mask area: choose the owner's 1080x1920 parrot drawing and paint only
   one eye. New masks default to **Around mask**; the dialog outlines a blue
   context box around the eye (about 405 × 405 source pixels), dims the rest
   lightly, and states its generation size (512 × 512 on SD 1.5). Save: Width
   and Height are hidden in Create and a note says the result keeps the source
   size. With a fixed prompt such as "blue eyes of a parrot, drawn by crayons",
   seed and strength 1.0, generate on SD 1.5 and AbsoluteReality. Step previews
   show only the context area. The final image is 1080 × 1920 and the new eye is
   complete and fits its socket and line work, unlike the same mask with
   **Whole image**; the rest of the drawing is unchanged at full sharpness.
   Gallery details show "around mask (… area generated at …)". Re-run it: the
   mask and area are restored. Edit the saved mask, switch to Whole image, and
   save: the crop outline and Width/Height return. Repeat once on SDXL or FLUX
   if time permits; their context box is generated near 1024 × 1024.

10. Other dedicated inpainting checkpoints: in Models, open a CivitAI SD 1.5 or
    SDXL inpainting checkpoint such as **Inpainting By ZenityX AI Studio** and
    check compatibility. It must say it can be downloaded for inpainting with a
    saved mask (not "Only individually validated inpainting checkpoints"), and
    download. In Create it is labeled inpainting only: Generate stays disabled
    until a source and saved mask are supplied. Paint a mask and generate with
    both areas. Results are model-dependent; record which checkpoints you tried.

11. Object removal: use the owner's Luigi image, or any source with a distinct
    object on a plain or simple background. Paint over the object, slightly
    beyond its outline including any shadow. In the mask dialog choose **Masked
    content → Fill from surroundings**, keep Around mask, and Save. Write a
    prompt describing only the background (for example "empty grass field"),
    fix a seed, and use strength 0.85–1.00; Create shows removal guidance in the info overlay beside
    Denoising strength. Generate on a dedicated inpainting checkpoint and on
    AbsoluteReality, then repeat the same seed with **Keep original**. Fill from
    surroundings should replace the object with background more often; Keep
    original tends to redraw a similar object. Pixels outside the painted area
    are unchanged. Gallery details show "filled from surroundings"; re-run
    restores the setting. Results are not guaranteed: the fill is a color
    spread, not content-aware fill.

12. Re-run from this image: in Gallery, open any recorded image and select
    **Re-run from this image** both in details and in View larger. Create opens
    with the recorded prompt, model and settings, and the saved image itself as
    the image-to-image source (its file name and size are shown) at its recorded
    strength, or 0.75 when none was recorded, with no mask. **Re-run with these
    settings** still restores the original source and mask. In Models, open a
    CivitAI example in View larger and select **Re-run from this image**: the
    button shows "Downloading image…", then Create is prefilled with the example
    as source at 0.75. An example served as WebP or another unsupported format
    shows an error in the dialog and Create is unchanged. Neither action starts
    generation.

13. Compact source controls: run `npm run tauri dev` and choose an image in
    Create. The Choose source image button disappears; hover over or Tab into
    the thumbnail to reveal separate Replace source image and Remove source
    image icons. Replacing opens the file picker; cancelling preserves the
    source and saved mask. Selecting another image clears the old mask. Remove
    restores Choose source image. Both icons remain visible on touch devices.
    Gallery-restored sources have no redundant Saved PNG source caption;
    selected filenames and dimensions remain visible. Info buttons beside
    Denoising strength and Inpainting show their guidance on hover, focus or
    click and dismiss with Escape or focus leaving the overlay. Edit mask and
    Remove mask occupy one row without overlapping.

14. Check a dedicated SDXL inpainting file in both CivitAI and Hugging Face.
    A file labeled Compatible · inpainting only must not contribute to the
    selected-files-won't-be-ready warning. The label still states that a source
    and painted mask are required. Select a genuinely unsupported checkpoint
    too: that file still warns. Inpainting-only is not text-to-image readiness
    or a guarantee of edit quality.

15. Quality comparison (optional): select the experimental **SDXL Inpainting
    0.1** setup in Models and download its files, or import the already verified
    `tmp/dms064-sdxl-inpainting.safetensors` to avoid another download.
    This is the pinned single-file conversion recorded in the feasibility
    report, not the official Diffusers directory. Re-run the clothing edit with the same
    source/mask, prompt, seed 11915399, 20 steps, CFG 7, Euler a/Normal,
    Around mask, Keep original, and strength 0.99, then 0.90. Expect a black
    outfit and bag with more coherent anatomy than the reproduced ZenityX
    result; do not treat that single case as a guarantee for other images.
    Face, background and all unpainted pixels must stay unchanged. Arm pose
    can change where arms are masked. To preserve pose exactly, exclude
    existing arms/hands from the mask. Lower strength may miss the color.

16. Recipe readiness: open **SDXL Inpainting 0.1** in Models. It must show
    Experimental, the `openrail++` license and the approximately 6.46 GiB pinned
    checkpoint. Download/import it, then choose **Create with this model**.
    Create must select the setup and label it Inpainting only. A fresh session
    using its recommended settings has 832×1216, 20 steps, CFG 7, Euler a
    and Normal; switching an existing session preserves its current settings.
    Enter a prompt before checking
    the blocking reason: without a source/mask, Generate is disabled and says
    “This model requires a source image and a saved mask.” Choose a source;
    Generate must remain disabled until you paint and Save a nonempty mask.
    Use Around mask and Keep original with strength 0.90 or 0.99 explicitly
    for clothing replacement; no strength is silently changed by choosing the
    setup. Generation must complete with step previews and full source-size
    output. With Inside feather placement, all unpainted pixels must remain
    unchanged. Gallery **Re-run with these settings** restores the setup,
    source, mask and settings; removing the mask blocks generation again.
    Switch to the ordinary SDXL setup and remove the source: text-to-image
    remains available. This recipe does not promise flawless anatomy or
    preservation of arms/hands painted inside the mask.

17. Hidden-size regression: with an SD 1.5 model selected, set Width to 384 and
    Height to 448. Choose a source and paint a centered region that also falls
    inside the 384×448 whole-image crop. Save it as **Around mask**, then switch
    to **SDXL Inpainting 0.1**. Width and Height are hidden and
    there must be no “Update these settings … Width” warning; Generate is
    enabled when the remaining settings and inputs are valid. The memory
    estimate says the actual around-mask dimensions vary. Generate and confirm
    the result retains the source size. Edit the mask and choose **Whole
    image**: after saving, the retained 384×448 inputs reappear, the Width and
    Height warning is shown, and Generate is disabled. Change both to 512 and
    wait for mask validation: the size warning clears. Invalid Steps or other
    settings must still block generation in either area.

18. **LoRA plus inpainting owner walkthrough**: Start with a ready standard
    SD 1.5 or SDXL model and a compatible imported SafeTensors adapter. The
    tested local fixtures are `tmp/dms020-lora-feasibility-20261106/models/sd15.safetensors`
    and `sdxl.safetensors`, respectively; import the appropriate file in
    Models if needed. Choose a source image, paint and save a mask, set a fixed
    seed, and generate once without the adapter. Add the adapter in **Advanced**,
    keep the source, mask, prompt, seed and settings unchanged, then generate
    again at weight 1.
    Both jobs must show step previews and complete; the adapter job's Gallery
    details must show the adapter and weight along with the source and mask.
    Compare the edited area, but do not require a particular visual result:
    compatibility and prompt response depend on the adapter. In **Gallery →
    Re-run with these settings** and in **This session**, restore the adapter,
    weight, source and mask. Explicitly remove the adapter from the re-run and
    generate; its Gallery details must show **LoRA adapters: None**, and another
    re-run must not restore a setup default. If a setup with a default adapter
    is available, remove its default before a masked generation and verify the
    same explicit-empty behavior. Repeat one masked adapter generation with
    **SDXL Inpainting 0.1** or another ready 9-channel checkpoint, using an
    adapter compatible with that checkpoint's family. In the mask editor,
    select **Inpaint area → Around mask** and **Masked content → Fill from
    surroundings** for one run; verify its area, fill and adapter survive a
    Gallery re-run. Known mismatches and missing
    adapters stay visibly blocked; an unknown-family adapter needs confirmation.
    An older worker or bridge must report rebuild/reinstall guidance, not produce
    an image with the mask or adapter silently omitted.

**Pass criteria**: Every available tested model completes the described
masked runs; editor, model/LoRA gates, Gallery and history restore behavior,
and missing-mask error match the observations. The automated matrix completes
with at least 5/255 mean RGB change inside each selected region, measurable
mask-position response, and exact preservation outside each allowed boundary.
The separate masked-LoRA comparisons require at least 1/255 mean RGB adapter
effect inside the mask and at least three times repeated-baseline variation;
these measurements do not establish visual quality.
Around-mask outputs keep the source size, change only near the painted area,
and give a visibly more coherent small-region edit than Whole image.
Crop exclusion and tiny-region errors must have actionable region advice;
restoring valid dimensions must recover without repainting. Approximate labels
apply only to masked intermediate images, and strength defaults remain unchanged.
Other ready 9-channel SD 1.5/SDXL inpainting checkpoints download and run with a
mask. Fill from surroundings changes only the painted area and is restored by
re-runs. Re-run from this image prefills Create with the image as an unmasked
source and never starts generation. Record any model or manual step not run as
pending. The experimental SDXL recipe must remain mask-only, preserve its
recorded setup identity on re-run, and leave ordinary unmasked setups available.

**Fail indicators**: No step previews appear on the reference runs, a ready
standard checkpoint is blocked solely by its hash, Close commits draft changes,
Save does not close/show the masked thumbnail, a mask is silently dropped,
empty/missing masks generate, the mask shifts relative to the source, pixels outside the allowed
boundary change, an around-mask output is resized or softened outside the
painted area, a rerun loses its mask, area or settings, an unsupported model or
known-incompatible LoRA combination starts, a ready 9-channel SD 1.5/SDXL inpainting checkpoint is
blocked as unvalidated, Fill from surroundings changes unpainted pixels or is lost
on re-run, Re-run from this image keeps the old source or mask, an unsupported
example format changes Create, or ordinary unmasked workflows regress.

---

_Add new sections below this line as features land. Group by feature area (e.g. CLI, API, UI, integrations)._
