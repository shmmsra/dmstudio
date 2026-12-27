# DM Studio — Current Status & Backlog

> Updated: 2026-12-27
> For the full feature history see [`docs/CHANGELOG.md`](../CHANGELOG.md).
> For per-ticket detail see [`docs/issues.md`](../issues.md).
> For the full phase breakdown see [`docs/requirements.md`](../requirements.md).
> Current commit references use IDs from the 2026-12-22 rewrite (DMS-094),
> which changed only license lines and commit citations; timestamps are
> unchanged. Historical tests and CI ran against the original commits.

---

## Phase status

| Phase                                     | Status         |
| ----------------------------------------- | -------------- |
| 0 — Project bootstrap                     | ✅ Complete    |
| 1 — Decisions and feasibility             | 🔄 In progress |
| 2 — Resolver, hardware, and UI foundation | 🔄 In progress |
| 3 — Curated image workflow                | 🔄 In progress |
| 4 — Catalog expansion                     | 🔄 In progress |
| 5 — Video                                 | 📋 Planned     |
| 6 — Local integrations                    | 📋 Planned     |
| 7 — Resolver ecosystem and expansion      | 📋 Planned     |

_Update this table as phases progress. Use ✅ Complete / 🔄 In progress / 📋 Planned / 🚫 Blocked._

**PolyForm Strict license (DMS-094, 2026-12-22; owner republish pending)**:
DM Studio is licensed under PolyForm Strict 1.0.0
([ADR-045](../decisions/0045-polyform-strict-license.md)), superseding the
PolyForm Shield choice in ADR-044. It permits noncommercial use only and does
not permit modifying or redistributing the software, so outside contributions
are not accepted. It is source-available, not open source. `main`'s
unpublished history was rewritten so no commit carries Shield or MIT, with
authors, timestamps and messages unchanged; per-commit verification and
`make check` passed. The owner must recreate the hosted repository and push
`main` rather than force-pushing, so the old commits are not retained.

**Non-blocking unknown LoRA compatibility (ADR-033 amendment, 2026-12-06;
owner check pending)**: Create no longer shows the unknown-compatibility
confirmation checkbox. An adapter of unknown family shows a muted
`(compatibility unknown)` note and does not block Generate; the backend
ignores the legacy `loraConfirmation` field. Known mismatches, missing or
changed files, weights and duplicates still block. Focused Rust and Create,
Help and ModelDetails tests pass.

**Setup capabilities (DMS-092, 2026-12-02; native walkthrough pending)**:
Setup details show the availability of text-to-image, image-to-image, reference
editing, inpainting and LoRA. Since the 2026-12-06 ADR-043 amendment, Rust
reports what each setup's pinned files support (Supported/Not supported) before
download; device limits are separate notes and file/engine readiness is shown
separately, so downloads never change rows. Dedicated 9-channel checkpoints
remain inpainting-only, including their platform-bound LoRA support.
Qwen-Image 2.1 text setups, including custom ones, show transparent output.
A shared, in-memory snapshot avoids repeat capability requests when switching
or reopening unchanged setups. The request starts when a setup detail opens,
not while the saved setup list loads. File/setup mutations, Check again and
Refresh invalidate it; focus alone does not. Setup display checks file
presence/size, while generation-time checksum validation remains authoritative.
Late responses cannot restore stale results, and errors offer a retry. Setup
Create actions and sample prompts stay visible but disabled until the cached
readiness confirms the setup is usable on this device; unavailable prompts
show the reason instead of silently doing nothing. Generation guards and
supported inference combinations are unchanged. See
[ADR-043](../decisions/0043-setup-capabilities-and-cache.md) and the
[manual walkthrough](../manual-testing.md#dms-092-setup-capabilities-and-cache).
The full native Windows `make check` gate passes, including 498 frontend tests,
with `NO_PROXY=127.0.0.1,localhost`. The owner walkthrough remains pending;
no native Mac verification was performed for this change.

**Setup prompt guidance (2026-12-02; native walkthrough pending)**:
Every bundled setup description now has model-specific prompt guidance, with
a useful generic tip for unlisted setups. The guidance covers styles, exact
text, edits and masks as appropriate. Defaults and sample prompts are
unchanged. Focused tests pass; the full gate was not run.

**Gallery card scrolling (2026-12-02; owner check passed)**:
The filters and image count stay fixed while the cards and Show more scroll
separately. Thumbnail preloading follows the card pane. Focused Gallery tests
and browser checks with sample images passed, as did the owner-confirmed
native scrolling check. The full gate was not rerun at the owner's request.

**New-family source editing (DMS-085, 2026-12-09; owner walkthrough pending)**:
The exact bundled MOSS Base, MOSS SFT and Krea 2 Turbo stacks support strength-based
image-to-image and inpainting on
Apple silicon with Metal. Changing only the source at seed 42 changed the
outputs by 43.51 and 45.26 mean RGB levels respectively. A zero-feather mask
preserved every unpainted pixel and changed the painted half by 8.63 and 5.08
mean RGB levels. The equivalent Turbo comparisons measured 64.94 and 40.85
mean RGB levels, with exact preservation outside the mask. These results
establish input influence, not prompt accuracy. Qwen-Image 2.1 Turbo
also supports strength-based image-to-image: its same-seed source comparison
changed by 32.36 mean RGB levels. Its RGBA output is preserved. Its inpainting
probe failed because the bridge's mask compositor accepts only RGB, so
inpainting remains gated. Krea Raw and original Qwen checkpoints were not
available in the local test fixtures. Remaining editing and LoRA support
is still open.

**MOSS LoRAs (DMS-085, 2026-12-01; owner check partial)**:
Base and SFT now allow compatible text-to-image LoRAs with the existing
mismatch and checksum checks; since 2026-12-06 unknown compatibility is a
non-blocking note instead of a confirmation. One MOSS
anime adapter changed recognizable outputs for both variants on the native
M3 Max desktop-core queue; repeated baselines and Gallery re-runs matched
pixel-for-pixel, and the Gallery index retained the adapter metadata. This
does not validate other adapters, platforms or parity. On 2026-12-02 the owner
confirmed Base generates with and without the anime adapter at default ramen
settings, but reported no apparent anime style. The same-seed images visibly
differ and the adapter is recorded at weight 1; style quality and the complete
desktop walkthrough remain pending. Krea and Qwen LoRAs and DMS-085 remain open.
The full `make check` gate passes with 451 frontend tests using
`NO_PROXY=127.0.0.1,localhost`.

**Delete setup files (DMS-085, 2026-12-01; owner walkthrough passed)**:
A setup's Required files section offers Delete setup files to reclaim disk
space. A confirmation lists exclusive files and the space freed. Shared files
are kept unless Also delete shared files is selected, and original-location
imports are only removed from the list. Each file uses the existing re-checked
single-file deletion, and the action is unavailable during downloads.
Setup download/delete actions sit beside Check again. Hugging Face and
CivitAI model/file previews place Download selected files beside Check
compatibility. Download review (files, sizes, license/creator permissions,
warnings and acknowledgement) now opens in a dialog instead of expanding
inline; cancellation does not enqueue files.
The full `make check` gate passes with 446 frontend tests using
`NO_PROXY=127.0.0.1,localhost`. The owner confirmed the catalog download
dialog and setup/file deletion workflows passed.

**Models action defaults (DMS-085, 2026-11-30; owner walkthrough passed)**:
Create with this model/file loads complete recommended generation settings
on each invocation, even for the same selected model, instead of carrying
stale Flow shift, Scheduler or sigma values. Prompt, seed and source inputs
are preserved with compatibility checks. Dropdown selection and Gallery/history
restoration retain their existing behavior; no reset-button workaround was added.
Three regressions reproduced the failures before implementation. The full
`make check` gate passes with 443 frontend tests using
`NO_PROXY=127.0.0.1,localhost`. The owner confirmed the walkthrough passed
on 2026-12-01.

**Qwen 2.1 reference edits (DMS-085, 2026-11-30; owner walkthrough passed)**:
Separate experimental Base and Turbo edit setups use the existing pinned text
stacks plus a vision encoder. Create, queue, Gallery and MCP preserve a
required reference without strength, masks or LoRAs. Both variants changed a
red kite to blue in bounded native desktop-core runs, with metadata and re-run
checks; this is not parity evidence. The owner confirmed the reference-edit
workflow passed on 2026-12-01. The owner has tried some new-family
text-to-image models but has not reported a complete family walkthrough.
DMS-085 and other editing, LoRA, fit and parity work remain open.

**Setups tab and library sorting (DMS-091, 2026-11-30)**:
Models now separates My models (Downloads and Files) from a new Setups tab, with
per-tab Sort by controls and toolbars. Setup bookmark stars are gone; earlier
setup bookmarks remain removable in Bookmarks. Setup file links select My models
and reveal the highlighted row. Models subtab headers and controls stay fixed,
with separately scrolling lists and details. Focused regressions pass; full
`make check` passes with `NO_PROXY=127.0.0.1,localhost` to bypass this Mac's
system proxy for local test servers. The owner verified it natively and
approved the commit.

**Inactive download cancellation (DMS-090, 2026-11-30)**:
Failed and interrupted download rows now offer Cancel alongside Retry.
Cancellation dismisses the inactive job and clears its error while preserving
completed files and retained partials. Stale recipe plans still require explicit
review and a new confirmed download job. Focused data/UI regressions and `make check` pass;
the native owner walkthrough and commit approval remain pending.

**Recipe revision recovery (DMS-085, 2026-11-30)**:
The owner cancelled and re-queued Krea but encountered an immutable stored
revision conflict. The seven changed next-generation recipes now use revision 2
and refreshed lock hashes, preserving revision-1 history and component
identities. Experimental recipes used in the development app are immutable
too; unreleased status does not exempt them. A desktop regression reproduces
the conflict and verifies registration alongside old history; `make check`
passes. Restart, cancel
the failed job and confirm a fresh setup plan; no database reset is required.
Native owner verification and commit approval remain pending.

**Krea encoder source correction (DMS-085, 2026-11-30)**:
Both Krea recipes used a nonexistent encoder filename. The pinned Hugging
Face tree confirms `Qwen3VL-4B-Instruct-Q4_K_M.gguf` with the existing checksum
and size. The recipes and lock hashes now use that path; a
regression reproduced the mismatch. Native download verification is pending.
Queue the corrected setup after restart rather than retrying its stale
approved plan; already completed components remain reusable.

**Gated license links (DMS-085, 2026-11-30; native walkthrough pending)**:
Recipes can declare an optional `gated_access` block; Krea 2 Raw and Turbo do.
Setup details link to the official Hugging Face license page and Settings, and
backend access checks read the recipe instead of hard-coded Krea values.
Owner screenshots confirmed access can become downloadable, but exposed
duplicate acceptance copy and actions. The approved refinement removes the
License-table CTA, keeps the two blocked-access actions in a wrapping row,
separates the confirmation panel from files, and retains concise restrictions
after successful verification. Provider errors no longer append duplicate
instructions. Regression tests and `make check` pass; native review of this
refinement remains pending.

**Multi-file download fix (DMS-088, 2026-11-30; owner verified multi-file Retry)**:
The owner-reported failure at full byte count reproduced with small local HTTP
fixtures. A setup reused a cancellation control left permanently in committing
after its first file. A scoped transfer guard now marks completed commit phases
finished, so the next file can become cancellable without resetting a live
commit or real cancellation. New, cached and complete retained files finish
sequentially; cancelling a later file preserves prior completed files and
removes only its partial data. Focused downloader tests and `make check` pass.
Queue, UI, authentication, checksum and retry policies are unchanged. The owner
confirmed the native multi-file Retry check passed; later-file cancellation
was not separately confirmed and commit approval remains pending. DMS-085
remains incomplete.

**Reusable setups complete (DMS-086, 2026-11-29; implementation `4f6adae`)**:
The owner accepted the existing bundled setups and requested closure. Detailed
native walkthrough results and broader comparative per-family curation evidence
were not reported or claimed as complete. DMS-085 and the remaining related
tickets stay open.

**Implementation history (2026-11-18)**: The owner approved the
[DMS-086](../issues.md) file-level plan and [ADR-040](../decisions/0040-reusable-generation-setups.md)
direction. Manage setups in Models' Setups previews stores named
editable/cloneable configurations
with exact-stack file checks, saved defaults, weighted LoRAs and named queueable
test prompts. SQLite schema 18 separates custom configurations from trusted
bundled recipes. Create overrides are not automatic saves; stale revisions
cannot silently resolve a different stack. Model search has OR multi-select
type filters with explicit provider limitations. At that stage, native owner
verification and curated quality/performance evidence remained pending.
DMS-085 new-family implementation and remaining DMS-044/049/050/066 scope are
not automatically included or completed.
Owner review refinements move New setup to the Setups header, add optional
subtitle/description metadata and informative previews, remove redundant
preview badges, and refine the File types dropdown. Create links back to Models
and blocks stale/deleted setup selections rather than silently choosing another
model. Native owner review had not yet been reported. Before the second UX review,
the `make check` gate passed on native macOS: frontend formatting, lint, type checking, production
build and 411 UI tests pass; Rust formatting, workspace Clippy/check and 513
tests pass with 49 ignored. A local Chromium fixture exercised the real Models
components with mocked IPC in wide/dark and narrow/light layouts; it is not
a native Tauri walkthrough or catalog/runtime validation.
The previously reported range-resume test hang did not recur.
The second approved UX revision aligns all tabs with Create's outer padding,
uses a compact catalog info icon and reliable filter heading, adds setup-specific
purpose descriptions, places Manage in the preview header, moves clickable
sample prompts/Create before files, removes excess file-section spacing, and
uses a right-side Save-only editor CTA. Confirmed Clone/Delete icons now belong
to setup rows, with Delete limited to custom configurations. Provider, runtime,
schema and recipe-lock behavior are unchanged. Related regression expectations
and the manual runbook are updated. No full test/check rerun was performed at
this UX step, per owner direction; the preceding counts do not validate it.
Native UX review had not yet been reported.
The next approved review removes the visible Description heading and duplicate
Use saved defaults CTA, consolidating custom generation/LoRA restoration into
Create's existing Advanced reset. [ADR-041](../decisions/0041-app-wide-toasts.md)
adds dependency-free, app-wide bottom-center completion toasts: manual Close,
six-second unpaused lifetime, hover/focus pause, at most three messages, and
cross-tab/dialog visibility. Models/setup editor, download queuing, Gallery
sync/deletion and Settings copy/access completions now use them; errors,
readiness and compatibility warnings remain inline. Focus-safe modal outlets
retain toast access without changing dialog trapping. Formatting/type checking
passes; notification/reset regressions are updated but not run, and no full
gate was rerun, per owner direction. Native review had not yet been reported.
On 2026-11-29 the owner reviewed the changes, requested removal of the redundant
catalog info dismiss link, and subsequently said "lgtm for now" and requested
a commit. Detailed native walkthrough results were not reported; curated
quality/performance evidence remains pending. The pre-commit `make check`
passed with 513 Rust tests (49 ignored) and 418 UI tests.

**New image families in progress (DMS-085)**: The owner requested first-class
MOSS-Image, Krea 2, original Qwen-Image, and Qwen-Image 2.1 support, with
compatible local companions reused and missing downloads offered for
confirmation, and approved the implementation plan. Alpha-preserving output,
Gallery PNG thumbnails, extended component negotiation, the FLUX scheduler,
and optional flow-shift/fixed-sigma transport through desktop requests and
Gallery re-runs are implemented. Resolver recipe contracts now represent the
four architecture identifiers plus LLM, vision-encoder, and tokenizer slots;
the desktop maps those slots to the existing worker protocol. A local imported
component with an exact pinned SHA-256 is reusable even when its imported role
is unknown; unknown roles do not match unpinned requirements. New and existing
unclassified imports are hashed when their size can match a pinned requirement;
setup plans exclude missing or size-changed files, and execution rechecks
content. Tokenizer JSON import and setup downloads are bounded and
checksum-validated against trusted pinned requirements. Experimental MOSS
Base and SFT setups share a pinned tokenizer, encoder and VAE. Their native
app-path test imported the files in place, generated both variants and checked
Gallery metadata and re-run settings; the output images show the requested red
kite. A separate live check downloaded and registered only the missing pinned
tokenizer after importing the large Base components in place; it bypassed the
download queue and UI. Schema 19 adds the new recipe component roles while
preserving prior associations. Experimental original Qwen, Qwen 2.1 and
2.1 Turbo setups passed native desktop-core in-place import, readiness,
queue generation, PNG metadata and Gallery re-run reconstruction. The 2.1
outputs retained non-opaque alpha, and Turbo's fixed schedule survived metadata
round-tripping. Its sample showed the requested kite but not the requested
lake. Experimental Krea Raw and Turbo setups now pin the tested components
and check access to the corresponding official gated model before downloading.
Both passed native desktop-core import, generation, metadata and re-run
reconstruction; their outputs show the requested cat and sign. Authorized live
access and UI validation remain pending. Krea and Qwen LoRAs remain blocked.
Advisory hardware-fit estimates now report unknown for these families rather
than applying an uncalibrated activation heuristic.
A MOSS Base worker image-to-image investigation ran at strengths 0.6 and 0.75
but did not recolor the kite as requested; a separate 0.75 CLI run did produce
a predominantly blue kite. Repeating the CLI run with the worker's CPU RNG
produced pixel-identical RGB output to the worker, which is not the independent
stable-recipe parity gate. This early probe did not establish editing support;
the later controlled source and mask comparisons are recorded above.
Qwen 2.1 reference editing uses a separate vision component and reference-image
input, not the existing initial-image bridge. A pinned-runtime Turbo CLI
probe with the vision encoder successfully changed the source's red kite to
blue while retaining a lake scene. The owner selected separate edit setups;
the reference-image worker, desktop queue, Create, Gallery and MCP now carry
the reference input. The owner confirmed the workflow passed its walkthrough.
A licensed MOSS SFT anime LoRA also produced an anime-style astronaut through
the native worker and changed the output compared to a same-seed baseline; the
CLI reported applying all 504 tensors. Subsequent desktop-core tests verified
that adapter with both MOSS variants, as noted above; this is not general LoRA
compatibility or parity evidence.
An isolated native app's MCP queue re-ran Qwen 2.1 Turbo with alpha and its
original metadata intact. A separate MCP-confirmed MOSS Base download queued
and verified only the missing tokenizer and made the setup ready. Full
downloads, authorized Krea access, owner UI walkthroughs, parity and fit
evidence remain pending. Pinned-runtime
CLI smokes cover MOSS Base and SFT, Krea Raw, and Qwen-Image 2.1. Source LFS
metadata now verifies the local Krea Qwen3-VL encoder and Wan VAE, plus the
original Qwen-Image VAE. Original Qwen-Image now also passes a 512x512
supervisor/worker/native smoke with valid PPM output, sampling progress, and a
resident LLM component (189.58 s); Krea 2 Turbo passes its corresponding RGB
smoke (179.82 s); Qwen-Image 2.1 passes its RGBA smoke (140.08 s). These tests
do not establish the complete desktop app path, parity, or fit evidence.
Krea Turbo also produced a recognizable prompt-conditioned eight-step worker
output with Euler/discrete, CFG 1 and flow shift 1.15 in 54.90 s. The upstream
CFG 0 convention produced an unrelated image under this runtime and is not
equivalent to its no-guidance value. Krea Raw's 52-step, CFG 3.5 worker smoke
produced the requested cat and sign in 442.77 s; its model card recommends
Turbo rather than Raw for inference.
Detection cards recognize the MOSS, Krea, original Qwen and Qwen 2.1 reference
GGUF headers. Qwen Layered and MAGE variants remain unsupported. Complete
discovery/download and MCP coverage, native owner verification, and release
decisions remain pending.

**Windows CI fix (2026-11-14)**: The model replacement verification test now
opens its fixture with write access before restoring its modification time.
The native Windows desktop Rust library tests passed (135 passed, 7 ignored).
Production verification behavior is unchanged.

**Settings visual refinement (2026-11-14; manual verification pending)**:
Loaded models uses aligned rows, consistent buttons, and a numeric maximum.
MCP and catalog field actions are inline, wrapping at narrow widths.
Saved credentials show Replace/Remove; replacement shows Save/Cancel.
Storage and inference behavior are unchanged.

**Create model-name navigation (2026-11-13; manual verification pending)**:
The linked Model name beneath Create's selector opens My models with the
matching setup or file selected. Grouped files open their source page with
local details expanded. Inference behavior and generation inputs are unchanged.

**DMS-018 / DMS-031 in progress (2026-11-12)**: The desktop app now has an
opt-in, token-authenticated Streamable HTTP MCP endpoint on loopback and
Settings controls for connection details and token rotation. Its allowlisted
tools cover catalog/model discovery, explicit downloads and queue management,
generation/editing and jobs, bookmarks, and Gallery workflows. Client setup
guidance, offline Help, and a native manual runbook are included. Automated
`make check` passes: 477 Rust tests passed (45 ignored) and 392 UI tests passed.
The owner confirmed the applicable native macOS walkthrough passed and reported
the GitHub Copilot connection working. Other client verification remains pending;
both tickets stay open. The OpenAI-compatible API and headless hosting remain
deferred under DMS-079.

**DMS-078 complete (2026-11-11; implementation `6011c74`)**:
My models groups verified downloaded files by source model page independently
of bookmarks, with individual entries retained for unassociated files. Shared
catalog/setup details put files before model information; local details/actions
expand inline, including known files absent from a catalog listing or available
when the catalog request fails. Exact-file transfer identity powers inline
progress and retry/cancel; provider link-out icons precede Close.
No transfer-engine, generation, dependency, or storage-schema change.
Before the owner's shared-file-card revision, `make check` passed with
471 Rust and 389 UI tests (45 Rust tests ignored).
The owner reported that filename, downloaded status, and Local file details
looked disconnected. They now share one bordered file card with internal
dividers in both catalogs and the other-local-files fallback. No tests were run
at that presentation-only step, per the owner's request.
Subsequent owner feedback fixes shared-file undercounts by including verified
per-page local hashes without changing exclusive bookmark links. Available local
cards now have green borders and readable filenames. Setup required-file links
open their explicit source page with the matching local details expanded/focused,
falling back to an exclusive verified source or standalone details if unknown.
For this follow-up, 1 focused Rust and 6 focused UI regressions passed, alongside
TypeScript and changed-file lint/format checks; no full gate was run at that
stage. The owner subsequently approved the changes and requested a commit.
The pre-commit `make check` passed with 472 Rust and 390 UI tests
(45 Rust tests ignored).
A local mocked-IPC Chromium fixture checked wide/narrow light/dark layouts,
expanded controls, progress events, header links, and offline local actions;
it does not replace the native Tauri walkthrough. Regression tests also retain
access to multiple local paths sharing one checksum and unstarred CivitAI
pages offline. Evidence is under ignored `tmp/dms078-*`. The owner confirmed the
[native macOS walkthrough](../manual-testing.md#dms-078-model-page-library-and-inline-files-native-macos)
was completed. Windows/Linux verification remains pending.

**Gallery responsiveness revision (2026-11-11; focused owner checks passed)**:
Cards previously fetched full PNGs for all 48 rendered entries, converted
them to base64 on the UI thread, and retained them in an unbounded cache.
Cards now load native 256-pixel thumbnails near the viewport, with at most
three concurrent requests and independent loading/error states. Full-size
details use owned blob URLs, not base64; offscreen/hidden views release image
memory and queued work beyond a two-viewport-height buffer above and below
the visible area. The owner confirmed improved native performance but
reported repeated loaders on back-scrolling. The initial window-root buffer
was ineffective inside the nested scrolling pane; the corrected pane-root
observer retains images during browser round-trip scrolling and follows pane
as well as window resizing. The owner approved the corrected back-scrolling
behavior on native macOS.
Inventory, filters, ratings, re-runs and Sync folder
semantics are unchanged. See the [ADR-032 amendment](../decisions/0032-sqlite-gallery-index.md#responsive-previews-amendment-2026-11-11).
`make check` passed with the in-progress masked-LoRA changes also present:
470 Rust and 383 UI tests (45 Rust tests ignored).
A 5,000-entry browser fixture verified bounded requests and image URL release;
native thumbnail sizing/encoding was also checked on a real retained source.
Other Gallery runbook checks and other platforms were not separately confirmed.

**DMS-064 complete (2026-11-11; masked LoRA implementation `dbc1af2`)**:
Selected and setup-default SafeTensors LoRAs now work with supported
inpainting models, retaining the source, mask, adapter identities and
weights through queued jobs and Gallery/session re-runs. An explicitly
removed setup default remains empty, including across model switches.
Separate worker and bridge capabilities fail closed with older runtimes;
metadata v8 and the Gallery companion retain the combined inputs.
The owner tried Pixel Art XL with masked inpainting on NextGen Pony and SDXL
Inpainting 0.1, and reported the SDXL setup worked better. Five native
macOS/Metal desktop-core comparisons passed: standard SD 1.5,
Realistic Vision V5.1 inpainting, standard SDXL, SDXL Inpainting 0.1 and
FLUX.1 Schnell, each with a selected adapter. These tests bypass React and
Tauri IPC and do not guarantee semantic quality or compatibility of other
pairs. The owner reported the feature mostly seems fine and requested closure.
The full desktop walkthrough, including LoRA re-runs, adapter removal, fill
and recovery, was not separately confirmed; those individual checks are not
claimed as passed. Windows/Linux inpainting remains unsupported. See the
[measured results](../research/dms-064-inpainting-feasibility.md#loras-with-inpainting-2026-11-10)
and [runbook step 18](../manual-testing.md#dms-064-mask-based-inpainting-native-macos).

**DMS-064 compact-controls revision (2026-11-10)**: Owner approved
thumbnail Replace/Remove icons, removal of the Saved PNG source caption, info
overlays for strength/inpainting guidance, and side-by-side mask actions.
Hugging Face and CivitAI download summaries now agree with per-file
inpainting-only compatibility instead of claiming such downloads are unusable.
The owner's ZenityX clothing edit was reproduced exactly and compared locally
with Realistic Vision V5.1 and dedicated SDXL Inpainting 0.1. SDXL at 0.99/0.90
gave a black outfit without the third arm in this fixed-seed test, but changes
pose and costs about 74 seconds versus 21–24 seconds for SD 1.5. SDXL is the
quality-oriented experimental recipe, not a lightweight/perfection
claim. The owner approved bundling it: **SDXL Inpainting 0.1** now pins the
tested conversion and 832×1216/20-step/CFG 7/Euler a/Normal defaults.
Single-checkpoint setups inspect their headers and carry inpainting-only
readiness into UI and execution, rejecting unsupported/unreadable layouts.
Dedicated setups require a source and saved mask; ordinary setup behavior and
strength defaults remain unchanged. The owner's reported Width warning exposed
an Around-mask bug: hidden dimensions retained from another model were still
validated even though the native core replaces them from the mask. Create now
uses the model defaults as safe request/estimate placeholders for Around mask
and preserves the previously entered dimensions for Whole image; non-size
checks remain active. The owner confirmed the focused native model-switch,
masked-generation and Whole image recovery walkthrough passed. The broader
compact-controls and recipe walkthroughs and remaining hidden-size checks have
not been separately confirmed. The prior additions were
committed as `57f14d1`; the initial inpainting work is `3d81f60`.

**DMS-064 initial implementation (2026-11-08)**: Modal mask drafts, separate family/readiness
Apple silicon macOS/Metal eligibility for ready standard SD 1.5/SDXL and
complete FLUX.1 configurations, the exact dedicated-checkpoint exception, bounded Inside/Across feather
compositing, queue snapshots, and Gallery/session re-runs are implemented. The
[feasibility report](../research/dms-064-inpainting-feasibility.md) records
the four tested model configurations and their limitations; [ADR-037](../decisions/0037-mask-based-inpainting.md)
records the binary-mask and preservation boundary. All four native
desktop-core/worker cases and the SD 1.5 unmasked app-path regression passed.
LoRA-plus-inpainting was excluded at this stage; the owner-approved revision
above supersedes that exclusion. The later dedicated-checkpoint amendment
expanded inpainting eligibility; unsupported specialized variants and other
platforms remain excluded, and the first-release boundary is unchanged.
Owner feedback reported cramped inline
editing, missing intermediate previews, and blocked downloaded checkpoints.
The approved revision adds Save/Close draft semantics, masked source thumbnails,
output-size projected-preview compositing, and visible disabled-Generate reasons.
The original trial is not acceptance. The revised five-model native matrix
(including the owner's AbsoluteReality checkpoint) passed preview delivery,
output geometry, region response, and exact preservation checks. The unmasked
SD 1.5 app-path regression also passed. Chromium fixture checks covered portrait/
landscape alignment, Save/Close, binary encoding, and Escape focus restoration;
they do not replace Tauri owner testing. The full desktop re-test of that
revision was not separately confirmed before owner-directed closure.

**DMS-064 around-mask revision (2026-11-09)**: The owner found small-region results
incoherent with their surroundings (a crayon parrot eye) on every model. A
[quality spike](../research/dms-064-inpainting-feasibility.md#around-mask-quality-spike-2026-11-09)
showed the whole-image path gives the eye only ~64 × 64 output pixels; generating
a context box around the mask produced a complete, fitting eye on both tested
checkpoints. The owner approved a selectable **Around mask** area (default for
new masks): the app computes a padded context box shaped to the model's native
size, the worker crops, generates, and composites into the full-resolution
source, and metadata v6 records the area for re-runs. Whole image is unchanged.
The owner confirmed "manual test passed" on 2026-11-09 and approved an
in-progress commit. The ticket was then extended for other dedicated inpainting
checkpoints, object removal, and image-as-source actions in Gallery and View
larger. These were subsequently implemented and the owner requested closure.
Further UX feedback is deferred.

**DMS-064 owner-requested additions (2026-11-09, committed `57f14d1`)**:
Any ready 9-channel SD 1.5/SDXL inpainting checkpoint is eligible as inpainting
only, replacing the exact-file exception (only Realistic Vision V5.1 is natively
validated). **Masked content → Fill from surroundings** pre-fills the painted
area from its edges for object removal (metadata v7, worker capability
`inpainting_fill_v1`). **Re-run from this image** in Gallery details, Gallery View
larger, and CivitAI example dialogs prefills Create with that image as an
unmasked source; CivitAI downloads are limited to CivitAI hosts, PNG/JPEG/BMP,
and 64 MiB. Native SD 1.5, dedicated, and community app-path cases passed with
the new fill case; see runbook steps 10–12.

**Earlier DMS-064 owner feedback**: The dialog UX is better, but the owner
reported source-like leaf results and a bird-eye crop failure. Direct replay
of the actual AbsoluteReality inputs reproduced the strength-0.20 output exactly:
it mainly reconstructs the original green leaf. With the same fixed yellow-leaf
prompt, strengths 0.65/0.85 produce new yellow leaves on AbsoluteReality; SD 1.5
follows the color request less reliably. The portrait bird's eye mask is entirely
outside the square center crop, not missing or changed. Earlier pixel-response
tests did not prove semantic editing quality. See the
[owner-result verification](../research/dms-064-inpainting-feasibility.md#owner-result-verification-2026-11-08).
The owner-approved follow-up implements crop outlines/excluded-area shading,
draft and output-keyed saved-mask crop/resize preflight, distinct crop/feather
recovery, and low-strength/approximate-preview guidance. Output changes preserve
draft strokes; no settings defaults or sampler behavior change. Native production
worker verification of the bird crop geometry and the unmasked SD 1.5 app-path
regression passed. A Chromium fixture verified exact crop percentages, rejected
excluded strokes, preserved 806 painted pixels on output changes, and image/overlay
alignment at 960x640. The full crop-related Tauri walkthrough was not
separately confirmed before closure.

**Latest full-suite baseline**: The closeout passed macOS `make check` on
2026-11-11 with **470 Rust and 383 UI tests**, with 45 ignored Rust tests
(`tmp/dms064-closeout-make-check.log`). The masked LoRA revision passed macOS
`make check` on 2026-11-10 with **467 Rust and 375 UI tests**, with 45 ignored
Rust tests (`tmp/dms064-lora-make-check.log`). The separately invoked five-case
native matrix passed; the complete owner desktop walkthrough was not separately
confirmed before closure.
The DMS-064 hidden-size correction passed macOS
`make check` on 2026-11-10 with **461 Rust and 370 UI tests**, with 40 ignored
Rust tests. Its browser fixture confirmed Around-mask model switching and safe
request dimensions; the owner confirmed the focused native walkthrough passed.
The experimental SDXL recipe revision
passed macOS `make check` on 2026-11-10 with **461 Rust and 367 UI tests**, with
40 ignored Rust tests. Its separately invoked native SDXL inpainting setup
case passed in 234.94 seconds: four generations, composited previews, both
mask areas, Inside/Across preservation, filled content, setup metadata and
Gallery re-runs, plus rejection of text-only/unmasked requests.
Evidence: `tmp/dms064-recipe-make-check.log` and
`tmp/dms064-sdxl-recipe-native.log`. The broader owner Tauri walkthrough was
not separately confirmed before closure.
The DMS-064 compact-controls revision passed
macOS `make check` on 2026-11-10 with **460 Rust and 366 UI tests**, with
39 ignored Rust tests. Browser fixtures checked layout/focus/cancellation;
native worker comparisons covered the owner's actual clothing source/mask.
The DMS-064 owner-requested additions passed
macOS `make check` on 2026-11-09 with **460 Rust tests and 360 UI tests**, with
39 ignored Rust tests. The around-mask revision passed 452 Rust and 357 UI tests
and its five-case native matrix. The crop
follow-up passed 437 Rust and 347 UI tests. The preceding DMS-064 revision passed 435 Rust and 341 UI tests.
The initial implementation passed 435 Rust and 335 UI tests, with 38 ignored.
The DMS-063 LoRA follow-up gate passed with 405 Rust and 315 UI tests, with 32
ignored Rust tests. Its earlier gate passed with 405 Rust and 314 UI tests; the preceding
DMS-063 gate passed with 398 Rust and 307 UI tests, with 29 ignored. The DMS-077
gate passed on 2026-11-06 with 387 Rust and 287 UI tests,
with 28 ignored. The earlier DMS-020 gate passed with 387 Rust and 277 UI tests;
the owner approved the native LoRA UX and follow-up layout fixes and accepted
the bounded style investigation. The owner closed DMS-020 without a separately
reported complete native desktop walkthrough. The earlier DMS-067 gate passed with 360 Rust and 246 UI tests,
with 19 ignored Rust tests. The
owner approved DMS-067 native macOS behavior and the final toolbar
correction on 2026-11-06. The earlier DMS-069 gate
passed 352 Rust and 234 UI tests with 19 ignored; its applicable owner native
walkthrough steps passed. The earlier DMS-065 gate
passed 324 Rust and 172 UI tests with 20 ignored. The DMS-061 queue fix and
owner-requested usability follow-ups are implemented; the owner confirmed
their native macOS walkthrough passed on 2026-11-02. The original DMS-062
investigation passed owner verification on 2026-11-03; Windows/Linux
verification remains pending.

**DMS-077 download follow-up (2026-11-06; closed, owner verified UI)**:
Download events, listings, and command responses now merge without moving
existing rows or overwriting intervening per-job updates. Cancelled jobs are
hidden after cleanup, including on restart; Cancelling stays visible and failed
or interrupted jobs retain Retry. An additional fix prevents late action
responses from overriding newer polling results when events are missed. The
owner rechecked and approved the UI; the pre-commit gate passed.
The observed transfer rate was about 0.09 MiB/s, and a small direct CivitAI
probe was also slow. This does not isolate a cause or establish a speed fix.
The owner suspects CivitAI and declined further throughput investigation;
whether the slowdown is API-key-specific or affects others remains unknown.
The single-active-transfer backend is unchanged.

**DMS-020 compact LoRA picker follow-up**: Info-overlay guidance and an offline
Help link, immediate dropdown selection with X removal, unlabeled weight
inputs with accessible names, and truncated adapter names are implemented.
Unsupported re-run entries keep
enabled removal but disabled weights and full-row warnings. Full-suite testing
was initially not repeated at the owner's request; the pre-commit gate
subsequently passed. The owner approved the UX on 2026-11-06. Changed re-runs
no longer need a separate checkbox, and the search choice is named **LoRAs**;
unknown-compatibility confirmation remains.

**DMS-020 selection-only follow-up (2026-11-06)**: Choosing a dropdown entry
now adds the adapter immediately; the separate + button is removed. The picker
resets after selection and disables at eight adapters until one is removed.
The owner confirmed this behavior, and the pre-commit gate passed before
`0d20fab`.
**DMS-076** records custom SD 1.5/SDXL VAE overrides as low-priority P3 backlog
work only, with no implementation started.

**DMS-020 Advanced follow-up (2026-11-06)**: LoRA controls moved under
Advanced. The section opens for preselected adapters, including setup defaults
and re-runs, and blocked selections retain a visible path back to the
controls. Follow-up fixes constrain Models to the window with scrolling panes,
add spacing below the LoRA box, and fit its legend to the label/info icon.
The owner approved these visual fixes on 2026-11-06 and closed DMS-020 without
a separately reported full desktop walkthrough, including individual Advanced
preselection and re-run checks. The owner narrowed DMS-020 to LoRA work and
confirmed test-owner capacity for the tested macOS M3 Max/Metal scope.

**DMS-020 style follow-up (2026-11-06)**: The UX/integration is committed in
`39761e9`. New fixed-seed native-worker comparisons show visible line-art
effects with the exact Anime Lineart adapter on SD 1.5 and Counterfeit V2.5,
and a clear pixel-art effect with Pixel Art XL v1.1 on SDXL base. The owner
prompts and checkpoint choices differ from creator guidance; this is not an
isolated cause or a broad quality claim. The owner accepted the existing
bounded evidence; the recommended Anything V4.5 plus OrangeMix VAE combination
remains unverified. Evidence is in the
[research report](../research/dms-020-lora-feasibility.md#expected-style-investigation-after-owner-ux-approval).
LoRA-aware setup recipes are implemented: pinned LoRA
dependencies with default weights, optional sample prompts that prefill
Create, and experimental **SD 1.5 Stickers** and **SDXL Pixel Art** setups.
Ignored native app-path tests show visible effects for each (one seed).
The owner confirmed both setups passed manual testing on 2026-11-06;
individual steps were not reported.

**DMS-062 investigation (owner-verified 2026-11-03; review pending)**: Five
warm native worker requests had a 21.514 s median versus 9.337 s for the
Stability Matrix ComfyUI backend/API workflow on the same M3 Max and checkpoint.
Most of the measured inference difference was in sampling; decode also differed.
These are not equivalent UI-to-UI timings. A paired direct-bridge measurement
separates context creation and logged lazy tensor loads, but excludes unlogged
preparation and disk-cold effects. A PyTorch CFG-splitting control is not proof
of a corresponding stable-diffusion.cpp speedup; that original measurement
preceded the Metal batched-CFG fix below.
See the [research report](../research/dms-062-generation-speed.md) and
[owner runbook](../manual-testing.md#dms-062-generation-speed-investigation).
The owner's separate worker repeat had a 21.456 s warm median, and both
desktop generations produced matching nonblank images with previews.

**DMS-062 batched-CFG fix (owner verified 2026-11-04)**: `make native` applies
`patches/ggml/0001-metal-group-norm-batch.patch` (Metal `GROUP_NORM` batch fix)
and the bridge enables batched CFG on Metal only. About 6 s less sampling at
30 steps, byte-identical images. The owner confirmed the native macOS build
"seems fine." ggml is built without sccache because cached embedded Metal
kernels hid the patch. `make check` passed (319 Rust, 20 ignored; 143 UI).

**DMS-062 remaining gap (profiling paused 2026-11-03)**: After the fix,
warm worker medians were 15.847 s total, 13.630 s sampling, and 2.210 s
decode; the separate ComfyUI API medians were 9.523 s, 9.213 s, and 0.195 s,
with different UI/save boundaries and sample counts. Owner Metal traces
reproduce the GPU-interval gap, but a follow-up Shader Timeline capture
reported an unsupported counter profile and yielded no shader samples.
The desktop and worker were debug binaries, while the measured native C++
bridge used a Release `-O3` build. No controlled Rust debug/release A/B or
per-kernel attribution has been performed. DMS-062 acceptance is complete;
any further profiling is follow-up work. See the
[research handoff](../research/dms-062-generation-speed.md#post-fix-comparison-the-remaining-gap).

**DMS-080 in progress (2026-11-14)**: Benchmarks of quantization, UCache,
Spectrum, TAESD decode, and flash attention are recorded in the
[research report](../research/dms-080-inference-performance.md). Adding,
changing, or removing LoRAs now reuses the resident context, and Metal keeps up to two models resident
behind an available-memory gate
([ADR-039](../decisions/0039-resident-context-reuse.md)). Native parity tests
pass; owner manual verification is pending. Phase C needs a separate plan.
Settings > Loaded models shows the resident models, unloads one or all, and
sets the Metal limit (one to three, default two).
The Lamington delay exposed repeated desktop checksum scans even with an
empty LoRA selection: each 6.94 GB debug scan took about 15 s. Successful
verification now caches unchanged Unix file stamps, preserving revalidation
and mismatch errors; other platforms keep full checks. A desktop-executor
image-to-image reproduction proved one hash and one context across two jobs,
with first-step delay 16.12 → 2.82 s and pixel-identical outputs. Create's
zero-step label is now Preparing image. Owner UI verification is pending.
Hardware SHA-256 on ARM64 cut that cold hash to about 3 s, successful checks
persist across restarts on Unix (schema 17), and Create names the checking,
loading, preparing, sampling, and finishing stages. The owner responded
"lgtm" and requested a commit; individual walkthrough steps were not reported.
On 2026-11-15, Windows CUDA context reuse and SD 1.5 desktop-core parity
passed, but validation found a residency-control race, misleading native
progress, ignored-test gaps, and an early Create selection race
(DMS-081–084 in the [issue tracker](../issues.md)). The fixes separate
generation activity from idle housekeeping, forward sampling-only progress,
preserve early selection, and restore the native test paths. SD 1.5 parity
and SDXL/FLUX text-to-image desktop-core tests passed on Windows; the latter
explicitly rejected and skipped unsupported image-to-image comparisons.
The tests bypass React and Tauri IPC. The optional CUDA tracer passed its
self-check, one traced generation, and incompatible-bridge rejection; its
full 36-generation study was not rerun. The Windows `make check` passed with
499 Rust and 396 UI tests (22 Rust tests ignored). The owner confirmed the
Windows native UI walkthrough passed. A macOS/Metal worker recheck with the
rebuilt bridge passed LoRA reuse, SD 1.5/SDXL model switching, flash attention,
and cold/warm generation tests after the native measurement helper was updated
to accept stage and residency events. Model switching passed on retry after an
initial available-memory gate. These checks bypass the desktop and do not
cover every macOS performance path; broader macOS and Linux validation remains
pending. Windows retains full checksums for jobs requiring model identity
verification.

The earlier queue-only DMS-061 gate passed 306 Rust and 132 UI tests, with 16
ignored integration tests.

The earlier DMS-052 macOS `make check` retry passed 302 Rust and 123 UI tests,
with 16 ignored integration tests. Its first gate exposed the queue event-order
race tracked as DMS-061; the 25 isolated repetitions at that time passed
without fixing it.

On 2026-11-02, the DMS-054–060 macOS `make check`
gate passed **292 Rust tests and 122 UI tests**, with 14 ignored integration
tests. This includes source-rating persistence, legacy metadata/settings,
v7/v8 migrations, persistent image-only marks/unmarks, unchanged PNG bytes,
sanitized rich model cards, unified detail loading, saved-key replacement,
incremental/stale compatibility results, stable description-image identities,
grouped Help chapters, collapsed checksum details, and privacy-filtered diagnostics.
The owner confirmed completing DMS-054–060 manual verification on native macOS
on 2026-11-02. Windows/Linux verification remains pending. Earlier baselines
follow.

11 tests for the disposable DMS-021 spike. On
2026-11-02, the native Windows gate passed 288 Rust and 89 UI tests, with 16
ignored tests, using pinned Node 24.16.0. `make native` rebuilt
the CUDA bridge and worker. The ignored DMS-014 SD 1.5 app-path parity test
passed all six cases (SSIM 0.9584–0.9988; threshold 0.90). The DMS-039 SDXL
and DMS-040 FLUX.1 CUDA app-path tests passed all four presets, previews,
cancellation, and recovery; the generated preset images were visually
inspected by the agent. These app-path tests bypass Tauri IPC and React.
An isolated native Windows desktop check covered setup defaults, window
chrome, theme and mature-setting persistence, and public catalog search and
CivitAI header inspection. The live public Hugging Face and CivitAI tests,
credential-store round trip, full-size checksum/registration, and WDDM counter
test also passed separately. A full CivitAI file download, signed-in CivitAI
coverage, and the owner Windows desktop walkthrough remain pending. The 36-job
and 60-job CUDA studies and two CUPTI tracing checks were not rerun.

On 2026-11-01, after DMS-016, the macOS gate passed 280 Rust tests (69
Tauri-core, 58 local-data, 101 resolver, 45 worker protocol/supervisor/queue, 3
native-sampler, and 4 worker-binary tests) and 89 UI tests, with 14 ignored
integration tests. The ignored DMS-016 live CivitAI coverage, live Hub, and
full-size download verification tests passed separately on macOS. The ignored
DMS-028 native parity and DMS-014 app-path parity tests passed on Metal (before
DMS-039), as did the DMS-039 SDXL and DMS-040 FLUX.1 app-path tests. Earlier
Windows runs also passed three ignored native CUDA smoke tests and native
parity.

The DMS-010 macOS sampler now records the worker's
`rusage_info_v4` physical-footprint lifetime maximum; measurements remain
historical exploratory data. Exact-workload activation now uses separately
frozen shared-budget data and a new 60-job native evaluation. DMS-008
implementation, automated tests, the full project gate, and owner native
manual smoke test passed; implementation landed in `332f310`. DMS-022
implementation and the owner's native desktop smoke test passed; the ticket is
complete in `37a2b9f`. DMS-006's resolver prototype and owner manual
verification passed; implementation landed in `664eb50`. DMS-007's schema,
validator, documentation, automated tests, and owner manual verification
passed; implementation landed in `de5b859`. DMS-024 is complete (`0918674`):
native macOS Metal and Windows CUDA smoke tests and owner desktop verification
passed.

The isolated Rust MLX candidate additionally passed 54 upstream library tests
(4 ignored); these are not product or supervisor tests.

---

## Recently completed

**DMS-020 LoRA integration (2026-11-06; closed)**:
The owner approved implementation ahead of deferred DMS-015 for local and
CivitAI SafeTensors LoRAs, up to eight with
individual weights from `-2.0` to `2.0` (default `1.0`), with known mismatches
blocked and unknown compatibility confirmed. GGUF adapters are deferred, not
GGUF base models. Gallery re-runs preserve recorded adapters until the user
edits them; Generate submits the current source-bound selection without a
separate change-confirmation checkbox. The implementation adds
local import, separate CivitAI LoRA discovery, Create selection, a
capability-negotiated worker command and required-adapter runtime patch, plus
v2 Gallery metadata and source-bound re-run checks
([ADR-033](../decisions/0033-lora-integration.md)). Schema v15 needs a
pre-upgrade backup for rollback.

The three exact pairs passed CLI endpoint/effect checks and native macOS
app-path effect checks. A live CivitAI download and an eight-distinct-adapter
stack also passed through the app path, including resident-worker switching
and ninth-adapter rejection. Failure, cancellation, retry, and subsequent
baseline recovery passed after correcting a native stdout/protocol collision.
These tests bypass Tauri IPC and React.
Default automatic application aborted for the tested SD 1.5 and SDXL pairs,
so the product forces runtime application. See the
[feasibility report](../research/dms-020-lora-feasibility.md) for provenance,
measurements, and evidence limits. The owner closed the ticket and included
the implemented LoRA functionality in the first-release boundary on existing
evidence. The full desktop walkthrough was not separately reported as passed.
Shivam confirmed test ownership for the tested macOS M3 Max/Metal scope; no
broad family or platform support claim is made.

## What's next

Recommended next tickets, in order. See [`docs/issues.md`](../issues.md) for the full proposed sequence, acceptance criteria, and later-phase candidates.

**DMS-067 complete (`a141551`; owner approved native macOS behavior and final toolbar correction 2026-11-06)**:
The owner replaced collapsed NSFW groups with Include NSFW, multi-model
selection/Clear all, and date/model/NSFW sorting with explicit direction.
Filtering/sorting precede pagination; rating changes preserve selected details.
Initial NSFW visibility follows the inverse of the blur preference until
explicitly overridden, with choices retained during navigation, not restart.
Schema v14 stores a filename/metadata-only Gallery inventory; image bytes stay
on disk and PNG generation/interoperability chunks remain intact. One-time
import and explicit Sync folder replace routine folder scans; new saves and
deletions update the index with recoverable filename journals.
See [ADR-032](../decisions/0032-sqlite-gallery-index.md) and the
[native walkthrough](../manual-testing.md#dms-067-gallery-filters-sorting-and-sqlite-inventory).
Windows/Linux verification remains pending.
The full gate passed after the final toolbar correction (360 Rust, 246 UI, 19
ignored Rust). Real-component
Chromium checks with synthetic PNGs/metadata passed at 960 x 640 and
1600 x 900 in Light/Dark styling, including the 28-pixel overlay title-bar
budget: no document overflow, a popup contained within the results pane,
independent results scrolling, and Escape focus restoration. An initial
minimum-width popup clipping issue was corrected before these final checks.
These checks do not exercise native IPC or generation.
The owner approved the remaining native behavior and requested a toolbar-only
correction after model selection. A two-row revision was rejected; the compact
toolbar now keeps control text on single lines and anchors the model popup
directly beneath its button, constrained to the pane. Final focused Gallery
tests passed (34), with TypeScript and real-component layout checks for
selected-model labels and popup placement at wide/minimum widths. This
correction was approved by the owner on native macOS; individual walkthrough
steps were not reported. The full suite was not rerun at that stage, per owner
instruction.

**DMS-065 complete (owner native walkthrough passed 2026-11-05)**:
The latest owner-directed Create revision uses left session history, a central
height-bounded preview, and right-side controls. Create does not scroll as a
page; panes scroll independently and Generate stays in a fixed controls
footer. Square/Portrait/Landscape presets synchronize editable custom
Width/Height inputs with model bounds/multiples. Preparation details and
warnings start collapsed under Notes; blocking errors remain visible.
The latest minor follow-up pins + New Session above history to reset the form
and selected result without clearing history or cancelling jobs; View larger
is available only for completed outputs.
The next owner-directed follow-up restores right-pane parameters on history
selection and displays Gallery/CivitAI re-run source images in Create.
Completed history uses the existing Gallery re-run checks; unfinished jobs
restore compatible recorded settings with explicit fallback notes. Source
images are references only, not inference inputs. Focused regression checks
cover these changes; the owner confirmed the native walkthrough and final
model-switch correction passed on 2026-11-05.
The final Create, App, and Help regression run passed 135 tests; the repository
pre-commit hook runs the full `make check` for this commit.
Per owner instruction, this revision ran only Create/Help tests (**56 passed**),
TypeScript, changed-frontend lint/format checks, and a focused real-component
Chromium layout check at 1600×1000 and the native minimum 960×640.
Both sizes had no document overflow, independently scrolled history/settings,
stationary Generate, and contained tall previews; View larger still opened.
No generation benchmarks were performed for this UI-only follow-up.

Selected-version CivitAI examples now share an accessible image-detail dialog
with Create and Gallery zoom actions. The owner-approved follow-up supersedes
strict remote re-run blocking: prefer the exact ready checkpoint, otherwise
the first ready model with explicit substitution/default notices. Copy
compatible parameters individually, retain no-ready source parameters and
editable text with Generate disabled, and remap against current capabilities
when a model becomes ready. Explicit model changes retain reviewed parameters
and require unsupported settings to be corrected. Unsupported resources, including LoRAs, are
disclosed but not applied. The user reviews the prefill and explicitly
generates. Image-level ratings remain distinct from
model-level mature flags. Owner-requested revisions add a continuous horizontal
strip without paging buttons, visible optional-metadata warnings and lossless
unsupported seeds, portrait/landscape containment, and an accessible X close
control. The shared viewer now portals outside background scroll panes,
locks/restores document scrolling, and contains metadata overscroll.
The follow-up `make check` passed with 324 Rust and 172 UI tests (20 ignored).
The live application client accepted all ten OmnigenXL examples, including
rating 16 and unchanged large seeds. Chromium layout checks passed for
portrait/landscape containment and horizontal scrolling at wide/narrow widths.
Follow-up Chromium wheel checks at 1440×900 and 500×700 kept background
scrollTop at 120 while metadata scrolled to 600 and past its boundary;
closing restored background scrolling to 720 and prior overflow styles.
These checks use the real shared viewer with synthetic content. The owner
subsequently confirmed the native walkthrough passed. See
[ADR-026](../decisions/0026-civitai-catalog-integration.md) and the
[DMS-065 manual walkthrough](../manual-testing.md#dms-065-civitai-examples-and-shared-image-viewer).

**Remaining owner-requested enhancements**: DMS-066's Create model selector
now preserves edits and flags incompatibilities; explicit Models-tab launch
defaults still need work. DMS-067 Gallery filtering/sorting and its SQLite
filename/metadata inventory are complete and owner-approved on macOS.
DMS-068 now stores catalog keys in the existing SQLite
registry under app data; the owner approved re-entering keys after upgrade
without reading or deleting old Keychain entries. Automated checks and the
implementation are complete; `make check` and the owner native macOS walkthrough
passed 2026-11-05. Windows/Linux verification is pending. See
[ADR-030](../decisions/0030-local-catalog-credentials.md) and the
[DMS-068 runbook](../manual-testing.md#dms-068-local-catalog-credentials).

**DMS-069 complete (2026-11-05)**: Local model bookmarks use accessible
stars and the existing SQLite registry (schema v13), with offline
cached metadata and automatic source-page bookmarks after downloads per
[ADR-031](../decisions/0031-local-model-bookmarks.md). CivitAI mature-content
visibility and failed-write handling remain explicit. Owner revisions remove
file-level stars and Last saved labels, align header icons, add Downloaded
badges, and preserve manual unstar choices. Bookmarks appear newest first.
The full `make check` and applicable [native macOS owner walkthrough](../manual-testing.md#dms-069-local-model-bookmarks)
steps passed. Windows/Linux verification remains pending.

**New owner-requested backlog (2026-11-05)**: DMS-070 adds cross-session
generation history; DMS-071 covers safe
storage relocation; DMS-072 groups model filtering, sorting, and semantic
search; DMS-073 adds Featured/Recents/Recommended sub-tabs. DMS-074's native
Windows Vulkan feasibility research is complete: the NVIDIA RTX A1000 and
Intel Iris Xe generated SD 1.5 images, and a matched CUDA comparison,
cancellation, and crash evidence are recorded in the
[research report](../research/dms-074-windows-vulkan.md). AMD was unavailable;
disk-cold load and per-operator CPU fallback remain unverified. Existing
Gallery persistence and DMS-045 storage visibility are related, not
substitutes. Current CUDA/Metal support and release scope remain unchanged.
Any DMS-075 integration/packaging evaluation requires separate owner approval;
no such ticket or support commitment is created here. See
[`docs/issues.md`](../issues.md).

**DMS-030 resumed (2026-12-27) — distribution.**
Implemented per [ADR-029](../decisions/0029-bundled-runtime-and-unsigned-github-releases.md):
the root `VERSION` file drives all manifests (`make version-sync`; checked by
`make check`); merging a `VERSION` change into `main` tags `vX.Y.Z` and runs
`release.yml`, which publishes unsigned macOS arm64 (Metal) and Windows x64
(CUDA, with bundled CUDA runtime/cuBLAS DLLs) builds to GitHub Releases.
`scripts/install.sh` and `scripts/install.ps1` install or update in one line.
The macOS bundle was built and installed natively (25 MB zip). The first
Windows ZIP was built natively after correcting Git/MSVC linker precedence.
After the owner reported console pop-ups, the Windows inference worker and
NVIDIA GPU probe were changed to start without console windows; regression
tests cover both launches. The owner confirmed model previews and SD 1.5
generation from the updated ZIP without console pop-ups on 2026-11-05.
Windows ZIP installation and rollback are tested with a mocked download. The
repository is now public. Release publication requires both expected ZIPs,
with an exact copy of the tagged PolyForm Strict license and the applicable
runtime notices inside each archive. Bumping the app version no longer
invalidates bundled recipes: their declared resolver range is not enforced
until remote recipes and imports exist (DMS-019). The first hosted release
and owner install/update verification are still pending.

**DMS-063 LoRA follow-up (2026-11-07; owner walkthrough pending)**: Selected
and setup-default SafeTensors LoRAs can now be combined with image-to-image
on the supported macOS/Metal families. A distinct worker capability and
bridge symbol fail closed with older runtimes; metadata v4 and the existing
legacy-safe Gallery companion preserve both inputs. Native app-path
comparisons passed for one SD 1.5, SDXL, and FLUX.1 checkpoint/adapter pair,
but bypass React and Tauri IPC. At FLUX.1 Schnell's default four steps, the
tested strength 0.75 matched text-to-image pixels with and without LoRA; the
pre-existing low-step behavior does not imply source influence at every
strength. See [ADR-035](../decisions/0035-lora-image-to-image.md).
The owner tried the combined workflow and reported it mostly fine, without
reporting individual checks or all three families. After screenshot feedback,
the owner confirmed the wider shared image dialog and content-sized size-preset
grid looked good. Help now separately explains denoising strength versus LoRA
weight and controlled comparisons. The full suite was not rerun during this UI
follow-up, as requested.

**DMS-063 closed (2026-11-08)**: The owner tried several native desktop
variations, including SD 1.5 and SDXL with and without LoRAs, and closed the
ticket; the complete desktop walkthrough was not reported. FLUX.1
image-to-image, JPEG/BMP sources, and missing-source re-runs were not
separately owner-checked and rely on automated and representative app-path
evidence.

**DMS-063 source-format follow-up (2026-11-08; owner accepted for now)**:
Opaque JPEG/JPG and BMP selections are normalized to RGB PNG for previews and
re-runs, with JPEG EXIF orientation applied; existing PNGs retain their bytes
and identities. Selected files and retained PNGs are each limited to 64 MiB,
with the existing 16 Mi pixel limit. Large retained sources require a worker
advertising the new additive capability; older workers still accept up to
16 MiB. Color profiles are not managed, source metadata is not copied into
normalized PNGs, and large previews/conversions can use substantial temporary
memory. A representative SD 1.5 app-path test generated and re-ran both JPEG
and BMP references, but bypassed React/Tauri IPC. The owner responded "lgtm
for now" to the manual verification plan without reporting individual results;
the complete desktop walkthrough remains pending. See
[ADR-036](../decisions/0036-reference-image-formats.md).
The pre-commit `make check` passed with 418 Rust and 319 UI tests; 34 Rust
tests were ignored.

**DMS-063 implementation in progress (2026-11-07)**: The owner expanded the
macOS/Metal image-to-image matrix to standard SD 1.5, SDXL, and FLUX.1 models,
initially without LoRAs; compatibility is family-gated rather than tied to each
checkpoint's SHA. Source selection, worker/native plumbing, Gallery metadata
and re-runs, compatibility reporting, Help, and automated coverage are
implemented. Representative native app-path tests passed for all three
families, including source/strength response and a text-to-image baseline.
The owner's partial walkthrough surfaced a Gallery index-reader bug for valid
v3 image-to-image metadata; it is fixed with a regression test, but Gallery
now opens in the updated app. The right-side details show reference use and
strength; the View larger dialog's info area previews the locally retained
source when available. Model/Reference facts now flow across available row space.
Gallery re-runs prefill Create while saved settings are checked inline, with
source loading/validation and errors localized to the source area. Generate is
blocked until required checks pass or a failed source is explicitly replaced or
removed; enqueue retains authoritative validation. Deferred-check/edit/recovery
regressions are covered; the owner confirmed this native follow-up walkthrough
passed.
The subsequent compact Create controls (shared PNG info overlay, top-right
source-removal X, 200px contained source rendition, and Model family label) are
implemented with updated coverage/Help. Test suites were not rerun during the
UI follow-up at the owner's request; formatting/type checks passed. Individual
compact-control checklist steps were not separately reported.
The next refinement makes X hover/focus-only on mouse devices and gives PNG
guidance up to 300px of panel width. Tests were not run during the follow-up,
as requested; the owner responded "lgtm" to this refinement. The pre-commit
`make check` subsequently passed with 398 Rust and 307 UI tests; 29 Rust tests
were ignored.
The owner reported a few generations worked but some
looked poor; the complete three-family desktop walkthrough remains pending,
and quality is not guaranteed for every checkpoint. The owner
removed DMS-015 as a dependency; it is not a technical prerequisite. The
family decision is in
[`ADR-034`](../decisions/0034-family-gated-image-to-image.md). Direct CLI
feasibility and the selected-fixture app-path results are documented in
[`docs/issues.md`](../issues.md#dms-063--p3--in-progress-implementation-native-owner-walkthrough-pending--image-to-image-generation).
DMS-064 builds separately on this foundation and was closed after owner use;
its complete native inpainting walkthrough was not separately confirmed.

**DMS-023 complete (2026-11-04; `32165e7`) — project governance.**
The owner retained the DM Studio name and MIT license, with no custom domain or
standalone public launch planned; a future open-source project may use GitHub
Pages. The project owner remains the only named maintainer, so support is
best-effort with no response-time or runtime-support SLA. GitHub private
vulnerability reporting is the designated channel when enabled for the hosted
repository. The existing macOS-primary, non-blocking Windows test boundary is
unchanged. See [`SECURITY.md`](../../SECURITY.md) and DMS-023 in
[`docs/issues.md`](../issues.md). DMS-030 is deferred until the repository is
ready to be public. DMS-015 is also deferred (2026-11-06) as non-blocking; the
owner will resume it with DMS-030 when the repository is public and builds are
published.

**DMS-061 complete (2026-11-02) — generation queue ordering and Gallery/model
navigation follow-ups.**
Queue snapshots are published in state-change order on a separate observer
thread; a slow observer does not hold the state lock or stop generation, though
pending notifications accumulate in memory. Per-job update sequences keep
Create from replacing newer events with stale list, enqueue, retry, or cancel
responses, and Create subscribes before its initial queue snapshot. Invalid
events and subscription failures are surfaced with a retry. The full gate
passes, and 50 repetitions of the three deterministic concurrency regressions
pass; evidence is in `tmp/dms061-validation-20261102/`. The owner confirmed the
native macOS walkthrough passed; Windows and Linux are not verified. See the
[manual runbook](../manual-testing.md#dms-061-generation-queue-event-ordering).
The owner's follow-ups also make available setup Required files open their My
models details and allow a warned Gallery re-run with the first ready
replacement when the recorded file set is unavailable. Compatible settings,
the prompt, and the seed are preserved; incompatible settings use explained
defaults. See [ADR-028](../decisions/0028-gallery-rerun-fallback.md). Create
re-checks availability but enqueue does not atomically bind component identity.
The combined gate passed with 313 Rust and 143 UI tests; the owner confirmed the
native macOS walkthrough passed. Windows/Linux verification remains pending.

**DMS-052 complete (2026-11-02; `43920a1`) — deterministic flash attention.**
The bridge now requests flash attention on instead of probing at each load;
`DMS_FLASH_ATTN=off` is a developer-only override, not a Settings control.
The worker requires the new additive bridge export, and measured fit identity
includes the selected attention policy. The previous profile remains
unmatched; the override is not saved in PNG metadata. On native macOS Metal,
fresh default SD 1.5 loads were byte-identical and the disabled mode was
nonblank, with no auto-probe. DMS-028 and DMS-014 passed all six SD 1.5
cases (SSIM 0.9583–0.9992); SDXL and FLUX.1 app-path presets, previews,
cancellation, and recovery passed with visually inspected nonblank 8-bit
outputs. Internal NaNs were not directly inspected and SDXL/FLUX.1 have no
calibrated reference SSIM here. See the [runbook](../manual-testing.md#dms-052-deterministic-flash-attention)
for timings, the initial timeout and retry, and retained evidence. The owner's
macOS re-run of the `nsfw_v10` comparison was faster (about 22 s)
but still slower than StabilityMatrix (about 12 s); the owner approved closure.
Windows CUDA remains pending; DMS-053 is separate. DMS-062 later measured the
gap, implemented the batched-CFG fix, and paused further profiling without
establishing the remaining GPU-kernel cause.

**DMS-054–060 implemented, focused native layout review passed (2026-11-02).**
The owner approved a combined implementation plan and requested separate tickets:
DMS-054 offline searchable Help; DMS-055 saved-credential status and explicit
Replace/Cancel; DMS-056 source-based potentially-NSFW metadata and default-on
thumbnail blur; DMS-057 contain-fit gallery thumbnails; DMS-058 rich model
descriptions and compact catalog cards; DMS-059 selected-file-only incremental
checks; and DMS-060 bounded local application logs. Registry schema v8 retains
positive CivitAI model-rating evidence by checksum. New PNGs embed the label;
older PNGs and unrated models remain Unknown, not safe. Selected previews stay
clear and blurring is independent of mature-catalog discovery. Hugging Face
README text is separately fetched at the pinned revision with a 256 KiB limit;
CivitAI model/version descriptions use sanitized rich Markdown/HTML with
automatically loaded HTTPS images (explicitly owner-approved), no referrers or
app catalog tokens. Help now uses six chapter entries and concept subsections
in a reading pane, with concept-text search and reset-on-chapter-change scrolling. Files and
description/error appear together; compatibility progress stays in a fixed-width
button. Reviewing mature-flagged CivitAI models refreshes source evidence for
existing outputs. Schema v9 adds file-specific mark/unmark sidecars, controlled
by checkboxes in Create and Gallery; explicit unmarks override source-based blur
for one image only, never certifying it safe. The owner's `nsfw_v10` example
exposed the limitation of source-only warnings: its matching public catalog
entry reports `nsfw: false`. No classifier or filename guessing was added.
`log` plus `tauri-plugin-log` rotates allowlisted local events and operation
timings near 2 MiB with three retained rotations, excluding private payloads
and raw worker stderr. See [ADR-027](../decisions/0027-local-diagnostics-and-content-provenance.md)
and the [native runbook](../manual-testing.md#dms-054060-help-settings-gallery-catalog-details-and-diagnostics).
The revised Help and rich model pane were visually checked in local macOS
Chrome using synthetic catalog data: remote illustration loading works, lists
and tables are formatted, and measured button/file-list rectangles are identical
before and during "Checked 1 of 2 selected files". Evidence is retained in
ignored `tmp/dms054-review-help.png`, `tmp/dms058-review-description.png`, and
`tmp/dms059-review-layout.json`. The revised full `make check` gate passes;
evidence is retained in `tmp/dms054-060-review-check.log`.
Follow-up native feedback prompted an owner-approved layout correction: removed
the generic description heading and nested vertical scrolling; description and
Files form one document, with wide code/table blocks contained locally. Stable
React renderers prevent image remounts on surrounding updates, and preserve
supplied image dimensions. Gallery short facts now wrap together, checksums
are collapsed under Technical details, and the shared NSFW checkbox is one line.
Local Chrome checks with synthetic data found no horizontal pane overflow or
nested vertical scrollers at 1440, 900, and 700 px window widths. The synthetic
four-component Gallery fixture retained a 520 px preview stage at 1440 × 1000
and 286 px at 900 × 800, with no pane overflow. This is browser layout evidence,
not native owner confirmation. The latest full gate passes; evidence is in
`tmp/dms054-060-layout-check.log`, with red regressions and the synthetic fixture
retained alongside it.
The owner subsequently confirmed completing manual verification for all
DMS-054–060 tickets on native macOS (2026-11-02). Windows/Linux verification
remains pending. DMS-052/053 remain separate.

**DMS-016 complete (2026-11-02; `ab1f612`) — CivitAI search and downloads.**
Implemented per [ADR-026](../decisions/0026-civitai-catalog-integration.md).
`make check` passes, and the owner's native check (2026-11-02) found it "mostly
seems fine". One search box
now lists Hugging Face and CivitAI results together with source badges, and
each catalog reports its own errors. CivitAI is limited to checkpoints.
Models CivitAI flags as mature are hidden until Settings → Connected catalogs
→ **Mature content** is turned on, and preview images are never shown.
Downloads accept only scanned, checksummed `.safetensors`/`.gguf` files. They
are pinned by version, file ID, and SHA-256 and re-checked when the job runs.
A CivitAI API key was stored in the OS credential store at DMS-016 closure;
DMS-068 later moved it to the local SQLite registry (ADR-030). The key is sent
only to `civitai.com`. Registry schema v7 adds the `civitai_file` job kind. Measured
coverage on 30 models and 45 files without a key: 13 ready, 3 correctly
unsupported, 18 need sign-in, 11 not downloadable. See the
[manual test](../manual-testing.md#dms-016-civitai-search-and-downloads).
Agent-run public search and header checks passed on Windows; a full CivitAI
download, signed-in coverage, and owner Windows verification remain pending.
During review, the owner found SD 1.5 generation about 5× slower than
StabilityMatrix. The cause is the runtime's noisy flash-attention probe, filed
as DMS-052. The owner also requested generation timings in metadata (DMS-053).
Recommended next: DMS-052, then DMS-053.

**DMS-040 complete (2026-11-01; `3f04dec`) — FLUX.1 schnell multi-file setup.**
Setups can now use several files
([ADR-025](../decisions/0025-multi-file-model-components.md)). The worker
protocol (still v1) accepts an optional `components` list with
`diffusion_model`, `clip_l`, `t5xxl`, and `vae` slots. The bridge's new
`dms_sd_create_ex` takes `{slot, path}` pairs through one slot table, recipes
name each text encoder (`text_encoder: clip-l | t5-xxl`), and family cards
list the files a family needs (`required_components`). Adding a family is
data plus, at most, a new slot in four places. A multi-file setup is ready only when every
component is present with a matching checksum; otherwise Create names the
missing parts. Saved images record every component. At DMS-040 closure a re-run
required the exact set; ADR-028 now permits a warned replacement. The owner
chose an experimental **FLUX.1 schnell** setup: the
runtime author's Q8_0 GGUF, CLIP-L, T5-XXL fp16, and the FLUX VAE, all
Apache-2.0 and ungated (about 23.2 GB). Its verified defaults are 1024×1024, 4
steps, guidance fixed at 1, `euler`/`normal`, and the runtime's flow shift.
Create shows guidance as fixed and disables the negative prompt. The FLUX.1
family card revision 2 adds four presets and stays detection-only, so a FLUX.1
file alone still can't generate (follow-up DMS-050). A new ignored native test
(`cargo test -p dmstudio --lib flux_app_path -- --ignored`, with
`DMS_FLUX_DIR` set) passed on macOS Metal at all four presets with previews,
a missing-component error, cancellation, and recovery. Images took 51–96 s
plus about 40 s for the first model load; the peak worker footprint was about
23 GiB. The owner tested it in the desktop app and approved it, noting it is
slow; DMS-051 covers speed. On 2026-11-02 the agent passed all four Windows
CUDA app-path presets, missing-component handling, cancellation, and recovery;
the Windows owner desktop walkthrough remains pending. See the
[manual test](../manual-testing.md#dms-040-flux1-schnell-multi-file-setup).
Recommended next: DMS-016 (CivitAI); DMS-051 (FLUX.1 speed) and DMS-050
(FLUX.1 files with companion files) are follow-ups.

**DMS-039 complete (2026-11-01; `7f83fc6`) — SDXL setup and family defaults.**
A bundled, experimental Stable Diffusion XL setup pins
`sd_xl_base_1.0.safetensors` (`openrail++`). Its verified defaults are
1024×1024, 20 steps, CFG 7, `euler_a`/`normal`, and sizes range from 512 to
1536 pixels. The SDXL family card revision 2 carries the same settings, the
Square/Portrait/Landscape presets (1024×1024, 832×1216, 1216×832), a 768×768
Draft (lower quality) preset, and a
4-channel UNet requirement. Recognized single-file SDXL checkpoints, including
community fine-tunes, now generate; refiner and inpainting files stay
excluded. No pipeline or UI code changed. A new ignored native test
(`cargo test -p dmstudio --lib sdxl_app_path -- --ignored`, with
`DMS_SDXL_MODEL` set) passed on macOS Metal at all four presets (about a
minute per 1024-pixel image, about 40 s for Draft), with previews,
cancellation, and recovery. The Create result image is now centered. The peak worker footprint was about
7.6 GiB. On 2026-11-02 the agent passed all four Windows CUDA app-path presets,
previews, cancellation, and recovery; the Windows owner desktop walkthrough
remains pending. See the
[manual test](../manual-testing.md#dms-039-sdxl-setup-and-family-defaults).
Recommended next: DMS-040 (FLUX.1), then DMS-016 (CivitAI).

**DMS-046 complete (2026-11-01; `1947d77`) — UI enhancements and Settings polish.**
The owner approved the native macOS result. Pages drop repeated titles and intro copy. On macOS,
an overlay title bar shows a centered, draggable "DM Studio"; Windows and
Linux keep native decorations. The window opens maximized with a 960×640
minimum, and the app icon is the tilted "D". Settings → Appearance saves
System, Light, or Dark. See
[ADR-024](../decisions/0024-native-window-chrome-and-theme-choice.md) and the
[manual test](../manual-testing.md#dms-046-window-chrome-icon-and-appearance).
The Models and Gallery panels fill the window height. In dev mode the Dock
shows `dmstudio`; the packaged app is "DM Studio". `make check` passed with
244 Rust and 83 UI tests. Windows agent checks passed for native window chrome,
maximized startup, minimum track size, and saved theme. Taskbar appearance,
the complete minimum-size layout, owner Windows verification, and Linux
remain pending. Recommended next: DMS-015.

**DMS-029 complete (2026-11-01; `49a5a40`) — Recipe trust.**
The owner chose the bundled option ([ADR-023](../decisions/0023-bundled-recipes-and-recipe-lock.md)).
The first release ships only recipes and family cards compiled into the app,
with no remote recipe updates or recipe import. The new
`recipes/index.lock.json` is an append-only history of every released
revision and its SHA-256, including SD 1.5 recipe revisions 1–3. A `make
check` test rejects bundled data that was edited without a revision bump, is
missing from the lock, is older than a locked revision, or doesn't work with
this resolver or the pinned runtime. It also rejects lock entries the app
doesn't bundle, and every recipe file must be embedded. No user-facing change.
The signed index, snapshots, rollback, and recipe import move to DMS-019. See
the [manual test](../manual-testing.md#dms-029-bundled-recipe-lock), which
the owner confirmed passed. Recommended next: DMS-015.

**DMS-014 complete (2026-11-01; `6c50a4d`) — First image workflow.** No user-facing
change; this ticket validates that the earlier pieces connect. A new ignored
native test (`cargo test -p dmstudio --lib app_path_parity -- --ignored`) starts
from empty app data and records the SD 1.5 checkpoint as a setup download
would. It then runs the six DMS-028 cases through Create's request handling
(`enqueue_job`), the job queue, the worker, PNG saving with metadata, and the
gallery listing. All six passed on macOS Metal with the same scores as the
worker-only run. The new [DMS-014 runbook](../manual-testing.md#dms-014-first-image-workflow-end-to-end)
walks a new user from empty app data to a re-runnable image, including
failure and cancellation paths. The owner reran the test with identical scores
and closed the ticket on that result; the walkthrough was not run. Filed DMS-049
(an imported copy of a setup's pinned file doesn't satisfy the setup).
Windows CUDA app-path parity passed all six cases on 2026-11-02; the owner
Windows walkthrough remains pending. Recommended next: DMS-015.

**DMS-048 complete (2026-11-01; `e97884d`) — Stale gallery re-run eligibility.** The
selected image now invalidates its previous re-run check when Gallery becomes
inactive and checks again on return. Re-run remains disabled while checking;
obsolete responses cannot replace the current result. The selected image and
other details state stay intact. Regression tests and an isolated native
Windows check passed for removal and re-import without reselecting; the
automated re-import used IPC. The owner confirmed the native Windows manual
test passed on 2026-11-01. See the
[DMS-048 issue](../issues.md#dms-048--p2--done--gallery-re-run-availability)
and [manual test](../manual-testing.md#dms-048-gallery-re-run-refresh).

**DMS-028 complete (2026-10-31; `1d81d41`) — Output parity.** The SD 1.5 recipe now
matches ComfyUI at the same seed. The bridge uses stable-diffusion.cpp's
torch-CPU-compatible noise (`CPU_RNG`), so a DM Studio seed starts from the
same noise as ComfyUI; existing seeds now give different images. Six fixed-seed
ComfyUI 0.42.5 references (recipe defaults on four prompts including 512×768,
`euler`, and `dpmpp2m`/`karras` with a negative prompt) are committed in
`recipes/parity/stable-diffusion-1-5/` with provenance, generated by
`scripts/parity/generate_references.py` using ComfyUI's own Python. A
dependency-free luma SSIM in the resolver scores the app against them: matched
pairs scored 0.958–0.999 and wrong-seed controls 0.23–0.83, so the threshold
is 0.90 ([ADR-022](../decisions/0022-output-parity-validation.md)). A `make
check` gate refuses any bundled stable recipe without a passing record for its
exact revision, runtime, checkpoint, and defaults; the ignored native test
regenerates every case. SD 1.5 recipe revision 3 is `stable`. `make check`
passes (225 Rust / 71 UI on macOS). Agent-driven native Windows CUDA parity
also passed all six cases on 2026-11-01; Windows owner visual verification
remains pending. See the
[DMS-028 manual test](../manual-testing.md#dms-028-output-parity-against-comfyui-references).
Recommended next: DMS-014 first end-to-end image workflow (now unblocked).

**DMS-047 complete (2026-10-31; `ca03daa`) — Worker crash diagnostics.** Failure
diagnostics now wait for worker termination and stderr collection, bounded to
one second with an explicit error if collection fails. Stderr is retained as a
32 KiB streaming tail, including unterminated lines; stdout reading stops on
EOF instead of repeatedly queuing errors. Immediate exits retain crash
classification even when writing the request encounters a broken pipe.
A gated regression reproduced the missing diagnostic before the fix.
`make check` passes (212 Rust / 71 UI), and 50 repetitions of the crash tests
passed, including 1,000 unterminated-tail crash/retry cases. The owner confirmed
native verification and all CI checks passed, including Linux. On 2026-11-01
the agent also ran the targeted tests and 50 crash-test repetitions on the
native Windows device; see the
[DMS-047 runbook](../manual-testing.md#dms-047-worker-crash-diagnostics).

**DMS-027 complete (2026-10-31) — Gallery.** Every new image embeds a
versioned `dmstudio` metadata chunk (prompt, negative prompt, size, steps, CFG,
sampler, scheduler, seed, model name/architecture/checksum, setup or family
revision, app version, pinned runtime commit, backend, and bridge digest) plus
an Automatic1111-style `parameters` chunk for other tools. A new **Gallery**
page lists saved PNGs (the files are the only source of truth; no migration)
with selected-image details, **Re-run with these settings** (pre-fills Create,
including the seed), Show in Finder, and confirmed deletion. At DMS-027 closure,
re-run matched by checksum and blocked on a missing model or out-of-range value;
ADR-028 now permits a warned replacement. Changed revisions, settings source,
or engine build are explained.
Pre-DMS-027 images are shown without re-run
([ADR-021](../decisions/0021-generation-metadata-and-gallery.md)). `make check`
passes (207 Rust / 71 UI). After an owner-requested details-pane layout
change (no title, floating close, image sized to fit without scrolling), the
owner approved it natively; see the
[DMS-027 manual test](../manual-testing.md#dms-027-gallery-embedded-metadata-and-re-run).
Native Windows validation later found the stale selected-image state tracked
as DMS-048; the owner confirmed its fix natively on Windows, and it is complete
in `e97884d`.

**DMS-043 complete (2026-10-31) — Generate with recognized files.** Any confident, complete single-file SD 1.5 checkpoint
(for example a community fine-tune) now appears in Create and generates with
the SD 1.5 family settings card. Family cards in `recipes/families/` hold
per-architecture defaults, ranges, presets, detection rules, and checkpoint
requirements as data ([ADR-020](../decisions/0020-model-family-settings-cards.md)).
The resolver reports a `checkpoint` role for files with UNet, text encoder, and
VAE, and one `file_usability` rule drives My models, pre-download Check
compatibility, and Create, so "Compatible" means ready after download. Other
files state a specific reason: unrecognized, couldn't identify, can't generate
on its own, SDXL/FLUX.1 not supported yet, or SD 1.5 inpainting/instruct-edit
variant not supported yet. Jobs record the file checksum and the setup or
family settings revision; load failures report `model_load_failed` with a
recovery step, verified natively not to affect the next model. SDXL defaults
remain DMS-039. `make check` passes (191 Rust / 58 UI). The owner reviewed it
natively with Realistic Vision 5.1 and approved closure; see the
[DMS-043 manual test](../manual-testing.md#dms-043-recognized-files-with-family-defaults).
Follow-ups filed: DMS-044 (read-only settings view) and DMS-045 (disk space
visibility). Recommended next: DMS-027 gallery.

**DMS-041 complete (2026-10-31) — Native runtime dev build.** stable-diffusion.cpp is now a pinned git submodule at
`third_party/stable-diffusion.cpp`. `make native` builds the bridge into
`target/native/bin/` and the debug worker, and plain `npm run tauri dev` finds
the bridge without `DMS_SD_BRIDGE`, which still overrides
([ADR-019](../decisions/0019-native-runtime-submodule-and-dev-build.md)). The
rebuilt bridge's digest differs from the measured one, so the optional
measured section is hidden. The owner passed the native macOS test. Agent-driven
Windows CUDA build, native smoke, and desktop generation checks also passed
on the RTX A1000; see the [recorded result](../manual-testing.md#dms-041-native-runtime-submodule-and-development-bridge).
Recommended next: DMS-027 gallery.

**DMS-042 complete (2026-10-31) — Advisory fit estimates.** Every model
with known file sizes now shows a labeled memory estimate (Likely fits / Tight / Likely too large / Can't estimate) from
file sizes, architecture, image size, and runtime overhead, compared with
current unified memory or free VRAM plus RAM overflow. It appears in setup,
local-file, and Hugging Face file details and in Create at the chosen size,
and never blocks downloads or generation. The Hub search API returns no file
sizes, so search results usually show none. Measured profiles are optional
evidence, shown only when an exact profile applies; bridge rebuilds no longer
need re-measurement. The vision's measured OOM-rate release gate is removed
([ADR-018](../decisions/0018-advisory-fit-estimates.md), amending ADR-010).
DMS-035 is now P3 optional evidence. The owner passed the native manual test.
Recommended next: DMS-027 gallery.

**DMS-026 complete (2026-10-30) — Generation UI.** Create is now a prompt-and-result workspace: ready bundled
setups only, recipe defaults and size presets, collapsed Advanced overrides
(negative prompt, seed, steps, CFG, sampler, scheduler), a single-active
in-memory job queue with live step progress, latent previews, cancel, retry,
and actionable worker-error messages; finished PNGs are saved under app data
`outputs/`. The SD 1.5 recipe is revision 2 with verified runtime defaults
(still experimental pending DMS-028). The bridge gained `dms_sd_generate_ex`,
so the macOS reference profile was re-measured: 36/36 calibration jobs, the
unchanged rule now gives an **8 GiB** budget, and the separate rated run passed
60/60 with zero OOMs ([ADR-017](../decisions/0017-generation-queue-and-previews.md),
[research](../research/dms-010-hardware-fit.md#dms-026-bridge-rebuild-re-measurement-2026-10-30)).
`make check` passes (157 Rust, 49 UI). The owner generated images natively
and approved closure; cancellation, crash, missing-runtime, and fit checks
were not separately reported for that macOS run. Agent-driven Windows checks
subsequently covered queued and active cancellation, worker-crash recovery,
missing-runtime guidance, and advisory estimates. Recommended next: DMS-027 gallery (embedded metadata, browse, re-run). More setups are filed as
DMS-039 (SDXL single checkpoint) and DMS-040 (FLUX.1 multi-file pipeline). DMS-041 moves the native runtime
source/bridge dev build out of `tmp/`. Remaining gaps: jobs do
not persist across restarts, cancel restarts the worker, and user-imported
checkpoints cannot be used for generation.

**DMS-038 complete (2026-10-30) — Model library and download manager.**
Downloads run from a persistent single-active queue with cancel, retry, and
interrupted-job recovery. The Models page is one list/detail view with grouped
My models rows, plain-language usability status, native import pickers, and
on-demand header-only Hub compatibility checks
([ADR-016](../decisions/0016-download-queue-and-header-checks.md)). `make check`
passes with 131 product Rust tests and 37 UI tests; the owner reported the
native manual tests fine. Recommended next: DMS-026 generation UI, then DMS-027
gallery; DMS-035 remained the P2 Windows-only fit follow-up (P3 optional since DMS-042). Known gaps outside
DMS-038: finished/failed jobs cannot be cleared from Downloads yet, and a
recognized user checkpoint cannot yet be used with a setup.

**DMS-013 complete (2026-10-30) — Model ingestion.** Local file/folder import,
Hugging Face discovery, explicit revision/checksum-pinned downloads, and shared
resolver/planner registration are implemented. The full `make check` gate
passes with 124 product Rust tests and 34 UI tests. The owner closed the ticket
on 2026-10-30 as acceptable "for now" while stating dissatisfaction with the UI;
local import was not owner-tested (no local models available), and native
cancellation/deletion/reveal checks were not separately reported. The UI
redesign and download/library decoupling continue in DMS-038, which is the
recommended next ticket, followed by DMS-026 generation UI and DMS-027 gallery.
DMS-035 remains the P2 Windows-only fit follow-up.

The owner-approved discovery follow-up replaces provider sections with a
single search surface and source badges (Hugging Face only for now), adjacent
results/detail panes, narrow-window Back navigation, and a collapsed local
import action. Search fields opt out of text suggestions; native WebView
inline prediction behavior still needs owner confirmation. CivitAI stays
deferred to DMS-016.

The next owner-approved pass moves catalog credentials into Settings with
non-secret status and removal, replaces tall file cards with compact multi-select
rows, and adds confirmed sequential file batches with stop/retry semantics and
validated platform-page links opened in the system browser. Native credential
and browser-opening verification remains pending.

On 2026-10-30 the owner reported other flows "mostly fine", but lacked local
models for import checks and found the completed-download experience incomplete.
The approved DMS-013 fix exposes a persistent **Downloaded & imported files**
list, actual paths and system-file-manager reveal, checksum-matched local file
markers, and recovery for missing/size-changed files. Backend repeat requests
rehash/reuse stored bytes rather than transferring them again. Regression
checks also cover detection using original filenames and correction of legacy
managed downloads misclassified because their storage filenames lack extensions.
Full automated and Chromium fixture checks pass; native reveal and import confirmation remain
pending at that point; see the closure note above.

The subsequent owner-approved lifecycle fix also inventories active/interrupted
partials (including legacy/orphan staging files), shows bytes and paths, and
provides confirmed partial deletion and active **Cancel and delete**. Managed
file deletion previews affected library entries/setups, removes shared registry
associations, and refreshes dependency availability; original imports only offer
**Remove from list**, preserving their bytes. Store locks and recoverable
deletion tombstones protect concurrent operations and interrupted removals
([ADR-015](../decisions/0015-model-file-lifecycle.md)). Cancellation is cooperative:
a blocked network read must return before cleanup finishes, and the UI waits
for confirmed disappearance rather than claiming success on request acceptance.
The full gate, real small Hub download, and Chromium fixture lifecycle checks
pass; the owner then closed DMS-013 without a separate native lifecycle report.

DMS-038 completed this queue/library redesign and the owner-requested UI
improvements; see the summary at the top of this section.

**DMS-037 recorded (2026-10-30; P3, deferred by owner)**: A debug-only
HTTP/WebSocket bridge will let Chromium-based agent tooling drive the real Rust
core; release builds keep Tauri IPC only. Until then, the Vite URL in a normal
browser shows the core-connection error by design.

**DMS-036 complete (2026-10-29)**: Owner-requested UI/UX audit, competitor
comparison (LM Studio, Zig-AI, StabilityMatrix, Draw Things, DiffusionBee,
and ComfyUI front ends), and a hybrid creative-first direction (ADR-014).
The shell now has compact navigation, system light/dark themes, a model
list-to-detail flow with explicit return, independent file-review
visibility/refresh, recipe-matched fit inside model detail, a Settings device
profile, and honest unavailable states. Screen/state guidance for DMS-013,
DMS-026, and DMS-027 is in `docs/research/dms-036-ui-audit.md`. The owner
passed the full native runbook and accepted the redesign. Its closure gate
passed with 99 Rust tests and 21 UI tests.

**DMS-007 complete (`de5b859`)**: strict YAML recipe schema v1, validation,
documentation, and initial experimental fixtures are implemented and owner
verified. DMS-009's DMS-007 dependency is now satisfied.

**DMS-009 complete (2026-10-28; `e929323`)**: Added 23 complete model-derived
metadata headers with pinned provenance/licenses. The first 13-artifact
evaluation exposed an FP8 FLUX namespace gap; its entire set became development
data after the recipe fix. A fresh ten-artifact evaluation then passed D1 3/3,
D2 4/4, supported precision/recall 7/7, negative abstention 3/3, and zero confident
false positives. The samples are small, source/model-correlated, and not
population-accuracy estimates. GGUF dimension order is now normalized correctly.
Stable-only randomized/mutation parser tests replace the nightly-only harness
under explicit owner approval; no coverage-guidance/sanitizer equivalence is
claimed. Native Windows and macOS `make check` passed with all 41 product Rust
tests and six UI tests. The owner supplied passing Windows runbook output;
the macOS rerun passed all 20 targeted tests and 8,192 deterministic parser
cases on 2026-10-28, and the owner accepted the result. Logs remain under
`tmp/dms009-macos-revalidation/`. This reproduces the existing evaluation,
not a fresh holdout. DMS-010 hardware fit is now in progress.

**DMS-010 in progress (2026-10-28)**: Hardware adapters, exact measured-profile
fit classification, a minimal Models-panel reference check, profile-gated
offload behavior, and macOS worker physical-footprint sampling are implemented.
The initial macOS M3 Max sampler
passed five standard and five offload generations; worker lifetime maximum
footprints were 5,182,771,736 and 6,687,020,456 bytes respectively. These
single-worker, five-trial high-water marks are exploratory, not per-run or
GPU-only requirements. System-wide memory samples are context only. Production
profile registration and the §13 OOM-rate gate were initially pending, as was
Windows verification at that checkpoint. The owner confirmed the initial Models-panel hardware and Unknown
state. The new repeatability harness completed 36/36 native macOS jobs over
12 fresh workers in separate calibration/verification series, with zero
reported OOMs. Every job remains `Unknown`, so §13 is not evaluated. Profile
activation was blocked at that checkpoint on safe workload identity and a
defensible unified-memory budget. The owner confirmed that evidence review.
The approved follow-up binds checkpoint/bridge hashes and exact settings,
loads validated schema-v1 profile JSON, enforces actual generation identity,
and shows a conservative 7 GiB shared-memory budget rather than GPU peaks.
The native bridge must match the reference build; other hosts/settings abstain.
The frozen candidate passed 60/60 new `Fits` jobs (12 cold, 48 resident), zero
reported OOMs or other failures, with maximum lifetime footprint 5,143,007,648
bytes below the unchanged 7 GiB budget. Observed 0/60 is not a statistical
guarantee; the prior 36 `Unknown` jobs are excluded. No offload entry is enabled.
The owner supplied passing output for both final native desktop checks:
the measured bridge showed Fits and the labeled 7 GiB shared budget; the
missing bridge showed Unknown, an explicit verification error, no budget, and
generation-unavailable guidance. The scoped macOS baseline is complete.
Native Windows agent validation also passed: `make check` (67 Rust and ten
UI tests), rebuilt CUDA bridge/native desktop, SD 1.5 supervisor generation,
and actual Models-panel/IPC checks with configured and missing bridges.
The RTX A1000 reports 4 GiB discrete VRAM separately from system RAM and
correctly remains `Unknown`, with no budget or CUDA profile. Evidence is under
`tmp/dms010-windows-validation/20261028-224749/`. Windows owner review remains
pending; the ticket is not globally complete. See
[`research/dms-010-hardware-fit.md`](../research/dms-010-hardware-fit.md).

**DMS-010 Windows scope expansion (2026-10-28)**: The owner chose native CUDA
standard/CPU-offload measurements instead of closing against only the Mac
baseline. A Windows-only, ignored native harness completed 36/36 `Unknown`
jobs over 12 fresh workers (12 cold, 24 resident), zero reported OOMs/other
failures, valid images, PID-attributed WDDM traces, and unchanged input hashes.
Standard auto-fit already places parameters on CPU RAM; explicit CPU offload
showed identical GPU maxima, not an additional recovery tier. WDDM maxima
were 2,615,193,600 bytes dedicated, 2,933,915,648 shared, and 5,549,109,248
committed; these do not separate CUDA device demand from mapped host memory
or paging. **CUDA profile activation and its proposed separate rated
evaluation are blocked on that attribution**, not passed. Production profile
data, Mac behavior, and retry gating are unchanged; Windows remains Unknown
with zero eligible rated jobs. Evidence:
`tmp/dms010-windows-study/1793210052-25604/`. The final Windows full gate
passed 70 product Rust tests and ten UI tests. The research record now maps
acceptance evidence and explicitly lists validated/unvalidated combinations.
Owner evidence review is still pending; DMS-010 is not closed.

**DMS-010 CUDA attribution follow-up (2026-10-28)**: Owner-approved optional
CUPTI instrumentation now separates public requested-device and pinned-host
allocations while preserving the original production bridge. Native synthetic
and real-bridge/live-read/clean-shutdown checks passed. The final fresh study
passed 36/36 `Unknown` jobs with valid images/traces and unchanged inputs;
all 12 worker traces ended balanced. Both modes peaked at 2,524,586,240
requested device bytes and 2,851,326,080 pinned-host bytes, with no managed
allocations and no extra explicit-offload benefit. Evidence:
`tmp/dms010-windows-study/1793212249-34472/` (36 PPMs, four PNG previews).
Bring-up failures are retained and excluded. Attribution does not measure
hidden driver overhead or prove absence of paging. At that checkpoint,
calibration supported reviewing a proposed 3.75 GiB GPU /
9 GiB system policy budget, not activation. The final attributed study started
on 2026-10-29 local time. Production profiles and Mac behavior are unchanged.
Final Windows `make check` passed 74 Rust and ten UI tests.

**DMS-010 Windows candidate evaluation (2026-10-29)**: The owner approved
freezing that exact candidate and running the independent uninstrumented
60-slot evaluation without activation. It **did not pass**: all 12 cold jobs
completed, zero reported OOMs/other failures, but all 48 resident slots were
ineligible under the unchanged full-budget classifier. Cold free VRAM was
4,157,603,840 bytes; resident free VRAM was 3,929,014,272, below the frozen
4,026,531,840-byte GPU budget. RAM remained sufficient. Every slot is
accounted for; the candidate-only denominator is 12, not 60.
Evidence: `tmp/dms010-windows-rated/1793247929-36784/` (12 PPMs, two PNG
previews); unchanged candidate digest
`cd9701b62cf30b4ab2c1355ebe7d21ad27eb4c8d564a6021488cf27774639289`.
No budgets were lowered and no worker-owned memory added back. The remaining
blocker is a reviewed resident admission/accounting policy plus a new full
evaluation, not a generation OOM. No production CUDA profile or offload tier
is enabled; Windows remains Unknown in the product.
The final ordinary project gate passed 76 Rust and ten UI tests; the
separately enabled candidate evaluation remains explicitly failed.

**DMS-010 closed (2026-10-29; `1c86431`)**: The owner closed DMS-010 on the
completed, release-blocking macOS baseline and split the Windows CUDA fit
work into **DMS-035 (P2, open)**: resident-aware admission, a fresh complete
60-job evaluation, owner review, and Windows profile/UI activation. Until then
Windows fit stays `Unknown` with no budget.

**DMS-025 complete (2026-10-29; `ea7dc0c`)**: Added the `dmstudio-data`
SQLite registry/schema migrations, typed settings, concurrent access, and
corrupt-database preservation/recovery; wired Tauri app-data/cache initialization
and settings/credential IPC. The full project gate passed. The owner supplied
passing native macOS credential-store output, SQLite schema `1`/integrity `ok`,
and confirmed the desktop opened and closed normally. Windows and Linux
DMS-025 runtime verification are not claimed.

**DMS-011 complete (2026-10-29; `cb09599`)**: Added the backend
component-store API, streamed progress, validator-bound HTTP range resumption,
SHA-256 verification, atomic content-addressed publication, concurrent
deduplication, and source/license/checksum registry provenance through schema
version 2. The full project gate passed with 80 product Rust tests and ten UI
tests; the owner supplied passing native macOS backend-test and Clippy output.
No recipe planning or catalog discovery was included.

**DMS-012 in progress (2026-10-29)**: Added strict recipe schema v2 component
requirements, deterministic dependency planning with cache/uncertainty handling,
schema-v3 recipe/component provenance links, a versioned Tauri plan and
explicit-confirmation download contract, and the Models-panel review empty
state. Resolver, local-server download, desktop-core, and UI tests cover
complete, partial, ambiguous, cached, stale-plan, unconfirmed, gated, and
unavailable cases. The owner passed the native desktop empty-state smoke test.
The initial candidate recipes still have no established dependencies or
download sources, so an end-to-end real model download was not exercised; no
model support claim is made. DMS-013 remains responsible for model import and
discovery.

**DMS-012 update (2026-10-29)**: Added a `checkpoint` role, catalog planning,
registry schema v4, and a bundled experimental SD 1.5 recipe pinned to a
Hugging Face revision and SHA-256. The Models panel lists bundled recipes with
license and status, shows the plan, requires explicit confirmation, and reports
download progress; IPC accepts bundled recipe IDs only and allows one download
at a time. The real ~4.3 GB native download awaits owner verification.

**DMS-012 verification fix (2026-10-29)**: The owner completed the transfer
but found the UI apparently stuck at 3.97/3.97 GiB. Native sampling identified
unoptimized software SHA-256 verification, not a stalled network request.
The dev profile now optimizes SHA-256, and progress distinguishes downloading,
verifying, and saving. The existing pinned 4,265,146,304-byte file verified and
registered in an isolated store in 9.77 seconds, with registry persistence
checked after reopen and the original file preserved. Browser interactions
using simulated IPC passed the full review-to-cached flow; they do not attach
to the native Tauri webview. The owner confirmed the native flow completes and
the verified checkpoint persists across launches. **DMS-012 is complete.**

**DMS-008 complete (2026-10-27; `332f310`)**: A versioned Tauri
health/capability contract, placeholder navigation, and recoverable
connection-error UI are implemented. The full project gate and owner native
startup/navigation/disconnect-reconnect smoke test passed. Worker supervision,
native inference, and worker status are handled by DMS-024.

**DMS-024 complete (2026-10-28; `0918674`)**: Added the bounded v1 JSON framing
contract, worker supervisor, fake-worker failure/recovery tests, and the
promoted stable-diffusion.cpp native worker/Metal bridge. Local native image
generation and progress streaming passed on the macOS baseline. The owner app
smoke tests passed on macOS and Windows on 2026-10-28. Windows RTX A1000 CUDA
generation passed the 512x512 SD 1.5 supervisor smoke test with progress;
12 worker tests, six UI tests, three desktop-core tests, and native builds
passed. The owner confirmed unavailable-worker guidance, recovery, tab switching,
and window functionality. Windows used Node 24.18.0 rather than pinned 24.16.0;
the pin is unchanged. Signed artifact
publishing, first-run downloads, and verification are deferred to DMS-030 by
owner-approved scope; local build artifacts are not distributable.

**DMS-034 complete (2026-10-27; `6a59f44`)**: Desktop source now
lives under `apps/desktop/`; `crates/dmstudio-resolver/` is unchanged and the
disposable spike lives in `spikes/native-worker/`. Root npm commands are
preserved through an npm workspace. ADR-008 and the canonical conventions
document future placement/naming rules. Clean installation, the product gate,
11 standalone spike tests, Tauri discovery/debug build, and frontend serving
passed on native macOS. The owner supplied passing command output and confirmed
the desktop welcome panel, resizing, and clean close on 2026-10-27. The owner
approved the commit; other-platform verification is not claimed.

**DMS-001 complete (1cdfb72).** Owner approved the first user/workflow/exclusions, selected SD 1.5, SDXL, and FLUX.1 as candidate families subject to validation, and originally deferred LoRA application to DMS-020. The owner amended the LoRA boundary at DMS-020 closeout. Full approved boundary: vision §5.5. Do not reopen these product choices without new owner direction.

**DMS-002 complete (a73e25d).** Owner chose independent implementation with zig-ai as inspiration/reference where useful ([ADR-003](../decisions/0003-independent-implementation-zig-ai-reference.md)). DMS-005 later selected the implementation stack; DMS-022 selected React/Vite and its test runner ([ADR-006](../decisions/0006-react-vite-frontend-foundation.md)).

**DMS-003 recorded.** The primary, release-blocking test baseline is macOS 26.6.2 on Apple M3 Max/48 GB unified memory with Metal; the non-blocking Windows target is Windows 11 Enterprise x64 on NVIDIA RTX A1000/4 GB VRAM (CUDA-capable). Shivam is the test owner for both. DMS-021 now provides owner-confirmed SD 1.5 worker evidence on both targets, not general product or model-family support. Other Apple Silicon is best-effort; Intel Macs and Linux are outside the initial release matrix. See [ADR-004](../decisions/0004-initial-platform-and-hardware-matrix.md).

**DMS-021 feasibility complete (c047f71).** Owner accepted corrected
macOS/Windows worker evidence and both MLX images, deferred Linux verification,
and delegated setting a performance expectation before moving on. The provisional
goal is resident SDXL at 1024x1024/20 steps, median ≤30 s over five measured runs
after a warm-up on M3 Max/48 GB. This is unverified, not a release gate. Only
512x512 MLX smoke timings exist; the matched stable-diffusion.cpp comparison
failed model detection. MLX necessity is unproven; keep it experimental.
Native-device-only testing and ignored repo-local `tmp/` artifacts remain required.

1. **DMS-005 complete** — Stack selected with owner approval; ADR-005, architecture
   overview, and diagrams are documented. **DMS-022 is complete
   (`37a2b9f`)**. DMS-006's contract, fixture corpus, source probes, prototype
   baseline, and owner manual test are complete. The small, mostly synthetic
   corpus is not a D1/D2 gate and makes no broad coverage claim.
   Keep the SDXL performance goal unverified and obtain matched evidence before
   adopting MLX on performance grounds.

The DMS-002 research is documented in [`docs/research/dms-002-zig-ai-evaluation.md`](../research/dms-002-zig-ai-evaluation.md). The remaining ticket sequence is proposed from draft vision v0.4. DMS-001 approves product scope; ADR-002 approves platform-agnostic design with macOS on Apple Silicon first; ADR-003 approves independent implementation with zig-ai as a reference; ADR-004 records the initial hardware test matrix; ADR-005 records the owner-approved Rust/Tauri/isolated-worker stack; ADR-006 records the React/Vite frontend foundation; ADR-007 records the native C++ toolchain baselines. DMS-004 defines the resolver and hardware-fit gates in the vision. DMS-005 used the DMS-021 worker-spike evidence and completed DMS-001, DMS-002, and DMS-003. Other product/architecture decisions remain open.

---

## Recently closed

| Date       | Ticket  | Summary                                                                                                                                                                                                                                                         | Commit                             |
| ---------- | ------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------- |
| 2026-11-11 | DMS-064 | Masked inpainting with dedicated checkpoints, Around mask, fill and LoRAs; owner accepted after native use, without separately confirming the full desktop walkthrough.                                                                                         | 3d81f60, 57f14d1, bd83f83, dbc1af2 |
| 2026-11-06 | DMS-077 | Stable download rows and cancelled-job removal; owner verified the UI and declined further throughput investigation.                                                                                                                                            | 2296b75 (implementation)           |
| 2026-11-06 | DMS-020 | Weighted SafeTensors LoRAs and example setups; bounded macOS evidence accepted, complete desktop walkthrough not separately reported.                                                                                                                           | 39761e9, a99b716 (implementation)  |
| 2026-11-05 | DMS-069 | Local model-page and setup bookmarks, automatic download bookmarks, and offline browsing; applicable native macOS walkthrough steps passed, Windows/Linux pending.                                                                                              | d1bb75f                            |
| 2026-11-05 | DMS-068 | Local SQLite catalog credentials in the existing app-data registry, explicit storage disclosure, Unix per-user directory permissions, and owner-approved re-entry after upgrade. `make check` and owner native macOS walkthrough passed; Windows/Linux pending. | 7c32b8c                            |
| 2026-11-02 | DMS-052 | Deterministic flash attention `on`, developer-only `DMS_FLASH_ATTN=off`, attention-aware execution policy; Metal checks passed; owner approved on macOS; Windows CUDA pending                                                                                   | 43920a1                            |
| 2026-11-01 | DMS-029 | Bundled-recipe trust: recipe lock pins every released recipe/family-card revision by SHA-256; `make check` rejects tampered, stale, rolled-back, incompatible, and unbundled data; remote updates and import gated until DMS-019 (ADR-023)                      | 49a5a40                            |
| 2026-10-31 | DMS-028 | Fixed-seed SD 1.5 parity against ComfyUI (SSIM ≥ 0.90; 0.958–0.999); torch-CPU-compatible noise; stable gate; SD 1.5 recipe revision 3 stable (ADR-022)                                                                                                         | 1d81d41                            |
| 2026-10-31 | DMS-047 | Bounded worker crash diagnostics; owner native verification and all CI checks passed                                                                                                                                                                            | ca03daa                            |
| 2026-10-31 | DMS-027 | Gallery with embedded PNG generation metadata, checksum-only re-run into Create, and confirmed deletion (ADR-021); owner native review passed                                                                                                                   | 0f77cde                            |
| 2026-10-31 | DMS-041 | Pinned runtime git submodule; `make native` builds the bridge into `target/native/`; debug builds find it automatically (ADR-019)                                                                                                                               | 409f493                            |
| 2026-10-31 | DMS-042 | Advisory size-based fit estimates for every model; measured profiles optional; OOM-rate release gate removed (ADR-018); owner native test passed                                                                                                                | 8855fb7                            |
| 2026-10-30 | DMS-026 | Generation UI and job queue with previews, cancel/retry, and actionable errors; reference fit re-measured (8 GiB, 60/60); owner generated natively                                                                                                              | a148c39                            |
| 2026-10-29 | DMS-012 | Recipe dependency planning and bundled pinned SD 1.5 download/verify flow; owner native verification passed                                                                                                                                                     | 8b29776                            |
| 2026-10-29 | DMS-025 | SQLite registry and migrations, typed settings, app data/cache layout, and OS credentials; owner native macOS checks passed                                                                                                                                     | ea7dc0c                            |
| 2026-10-29 | DMS-010 | Hardware fit: scoped macOS baseline passed (7 GiB shared budget, 0/60 observed rated OOMs); Windows CUDA fit split to DMS-035                                                                                                                                   | 1c86431                            |
| 2026-10-28 | DMS-009 | Bounded model detection, stable parser hardening, and artifact-corpus gates; owner Windows verification and native macOS revalidation passed                                                                                                                    | e929323                            |
| 2026-10-28 | DMS-024 | Isolated worker protocol/supervisor; native macOS Metal and Windows CUDA smoke tests and owner desktop verification passed                                                                                                                                      | 0918674                            |
| 2026-10-27 | DMS-034 | Purpose-based repository layout, root workspace commands, and lasting naming rules (ADR-008)                                                                                                                                                                    | 6a59f44                            |
| 2026-10-27 | DMS-021 | Native worker feasibility and Rust MLX trial; Linux deferred, MLX experimental                                                                                                                                                                                  | c047f71                            |
| 2026-10-26 | DMS-003 | Confirmed initial hardware test matrix (ADR-004)                                                                                                                                                                                                                | 77611c8                            |
| 2026-10-26 | DMS-002 | Approved independent implementation with zig-ai as inspiration/reference (ADR-003)                                                                                                                                                                              | a73e25d                            |
| 2026-10-25 | DMS-001 | Approved first-release image workflow, candidate families, and deferred LoRA application                                                                                                                                                                        | 1cdfb72                            |
| 2026-10-25 | —       | ai-sdlc-bootstrap scaffold                                                                                                                                                                                                                                      | 2b81343                            |

---

## Deferred — pull only when a specific need surfaces

_Add tickets here when they're explicitly de-prioritized rather than open._
