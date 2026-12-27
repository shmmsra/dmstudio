# DM Studio — Changelog

> Chronological log of what changed in this repo and _why_. The "why" matters more than the "what" — the diff already shows the what.
>
> Update at the end of every session. Newest entries at the top.

---

## 2026-12-27 — DMS-030 bundle the CUDA EULA on hosted runners

v0.1.2 built both platforms but did not publish: staging the Windows runtime
failed because the CUDA sub-package install does not include `EULA.txt`,
which must ship beside the bundled CUDA DLLs. The release workflow now
extracts it from NVIDIA's installer for the pinned CUDA version right after
installing the toolkit. Committing a copy of the EULA was rejected because it
could drift from the bundled CUDA version. Cold builds took up to 2h15m, so
the job timeout rose from 180 to 300 minutes. v0.1.3 retries the release.

## 2026-12-27 — DMS-030 Windows release runner

The first hosted release (v0.1.1) tagged correctly but did not publish: the
Windows bundle failed because `windows-latest` moved to Visual Studio 2026,
whose MSVC 14.52 crashes CUDA 12.6's `cudafe++`. The Windows release job now
pins `windows-2022` (Visual Studio 2022). Upgrading to a newer CUDA release
was rejected for now because CUDA 13 raises the minimum NVIDIA driver and
changes the bundled DLLs, which ADR-029 would need to revisit. v0.1.2 retries
the release.

## 2026-12-27 — Recipe resolver-version check deferred to DMS-019

Bumping `VERSION` to 0.1.1 made every bundled recipe invalid. Each recipe
declares the resolver versions it supports (`0.1.0` to `0.1.0`), and the
resolver compared that range with its own crate version, which `make
version-sync` sets to the app version. Bundled recipes are compiled into the
app and cannot drift from it, so the comparison is removed; the range must
still be well formed. Widening each recipe's range on every release was
rejected because it requires a recipe revision and lock update each time.
DMS-019 restores the check, against a separate recipe-contract version, for
remote and imported recipes.

## 2026-12-27 — DMS-030 resume distribution

The repository is now public, so anonymous release downloads are no longer
blocked. The existing `VERSION`-driven tag and release flow now checks both
named ZIPs for the unchanged PolyForm Strict license and required runtime
notices before publishing. Uploading whatever files happen to be in the
build output would allow an incomplete release. Next: run the first hosted
release and verify install, update, generation, and uninstall on both
supported platforms.

## 2026-12-22 — DMS-094 PolyForm Strict license

The owner clarified that DM Studio should be used only for experimentation and
personal, noncommercial use. PolyForm Shield (ADR-044) still allowed
noncompeting commercial use, modification and redistribution, so DM Studio is
now licensed under PolyForm Strict 1.0.0
([ADR-045](decisions/0045-polyform-strict-license.md)). PolyForm Noncommercial
was rejected because it allows redistributing modified copies; a custom
personal-use license was rejected as nonstandard.

The repository was still private, so `main`'s history was rewritten again so
no commit carries Shield: `LICENSE`, the Cargo `license` field
(`LicenseRef-PolyForm-Strict-1.0.0`), the README license statements and the
repository-map comment were changed in every commit, and Markdown citations
were updated to the new IDs. Authors, committers, timestamps, messages and all
other content are unchanged, verified commit by commit. The README now states
that outside contributions are not accepted, since Strict does not permit
modifications, and no longer includes the roadmap section. Next: the owner
recreates the hosted repository and pushes the rewritten `main`.

## 2026-12-21 — DMS-093 PolyForm Shield license

The owner plans to make the repository public but does not want competitors
to use the code for competing products. DM Studio is now licensed under
PolyForm Shield 1.0.0 ([ADR-044](decisions/0044-polyform-shield-license.md)),
which allows any use except providing a competing product. MIT was rejected
because it allows that use; PolyForm Noncommercial was rejected because it
blocks all commercial use; FSL and BSL were rejected because their
restrictions expire.

Because the repository had never been shared, `main`'s history was rewritten
so no commit carries MIT: `LICENSE`, the Cargo `license` field, the README
license line and the repository-map comment were changed in every commit,
and Markdown citations of earlier commits were updated to the new IDs.
Authors, committers, timestamps, messages and all other content are
unchanged, verified commit by commit; `make check` passes. The unpublished
`v0.1.0` tag and `dms-062-batched-cfg` branch were deleted. Next: the owner
recreates the hosted repository and pushes the rewritten `main`.

## 2026-12-09 — DMS-085 New-family source editing

The pinned experimental MOSS Base, MOSS SFT and Krea 2 Turbo stacks can use a source image or a
source with a painted mask on Apple silicon with Metal. Setup capabilities
show support before download, and Gallery retains the source and mask for
re-runs. Native comparisons verified that changing the source changes the
result and a zero-feather mask preserves unpainted pixels. Prompt accuracy is
not guaranteed. Qwen-Image 2.1 Turbo also supports strength-based
image-to-image and retains RGBA output; it does not support masks in the app.
Krea Raw and the other Qwen text setups remain gated for strength-based
editing. Krea and Qwen LoRA support is unchanged.

## 2026-12-06 — Non-blocking unknown LoRA compatibility

The owner found the "Confirm unknown LoRA compatibility" checkbox excessive.
Per an ADR-033 amendment, Create removes it: an adapter of unknown family
keeps only its muted `(compatibility unknown)` note and no longer blocks
Generate. The Rust resolver drops the confirmation gate and ignores the legacy
`loraConfirmation` field. Known family mismatches, missing or changed files,
checksums, weight bounds and duplicates still fail. Help, model details,
manual tests and requirements were updated; Rust and Create tests were
rewritten first and confirmed failing.

## 2026-12-06 — Responsive setup capability loading

The saved Setups list no longer waits for capability checks. Capabilities are
loaded when a setup detail is opened, retained in the shared session cache, and
not invalidated solely by returning focus to the app. Setup display now checks
registered-file presence and expected size without hashing model weights;
generation-time checksum validation still rejects changed content before load.
Create actions and sample prompts now stay visible but disabled until cached
readiness confirms the setup is usable on this device, with an explanation
instead of a silent no-op. Added regressions for lazy loading, responsive
lists, focus reuse, same-size file edits and unavailable setup actions. The
Windows `make check` gate passes with 498 frontend tests; the owner native
walkthrough remains pending.

## 2026-12-06 — Setup-pinned capabilities

The Capabilities table now shows what a setup's pinned files support, before
download: Supported or Not supported. Downloads and the image engine no longer
change rows (Needs setup and Not verified are removed); readiness stays in the
setup's own status. Device hardware limits appear as a separate "Not available
on this device" note. SDXL Inpainting 0.1 is recognized as inpainting-only from
its pinned checksum. See the ADR-043 amendment.

## 2026-12-02 — Setup capabilities

Setup details show a compact capability table with backend-owned statuses for
text-to-image, image-to-image, reference editing, inpainting and LoRA. DMS-092
corrects misleading dedicated-checkpoint explanations and prevents missing
files from hiding platform/family restrictions or promising an unverified SD
checkpoint workflow. Available now requires the existing image-engine readiness
check as well as model prerequisites. Qwen-Image 2.1 text setups, including
custom ones, also identify transparent output.

An in-memory, shared generation-options snapshot makes unchanged setup revisits
immediate without another capability IPC request. Imports, completed downloads,
removals and custom setup mutations invalidate it, as do Check again, Refresh
and window focus. Requests are deduplicated and revision-guarded; failures show
an explicit retry instead of retaining stale success. Persistent disk caching,
new inference support and recipe/default changes were deliberately excluded.
Offline Help and the manual runbook cover the four statuses and refresh behavior;
owner native acceptance remains pending. See ADR-043.

## 2026-12-02 — Prompt guidance in setup descriptions

Every bundled setup description now includes model-specific prompt guidance;
setups without a dedicated description get a general tip. The tips cover
subjects, styles, exact text, image edits and masks where relevant. In
particular, the MOSS anime LoRA tip says to describe an anime character
naturally and that its trigger is optional. Generation defaults, sample
prompts and setup behavior are unchanged. Focused description tests pass;
native UI review remains pending.

## 2026-12-02 — MOSS LoRA style check

The owner generated the default ramen prompt with MOSS Base, with and without
the anime adapter. Both completed, and the same-seed images visibly differ,
but both look photographic. The LoRA run records the correct adapter at weight
1; this is not an anime-quality pass. The creator favors SFT and explicitly
anime-character prompts, with an optional trigger. Corrected the runbook's
trigger requirement; further style and complete walkthrough checks remain open.

## 2026-12-02 — Gallery card scrolling

The shared Models layout had clipped Gallery's image list. Gallery now keeps
its filters and image count fixed while cards and Show more scroll in their
own pane. Thumbnail preloading follows that pane, preserving buffered
back-scrolling. Focused Gallery tests and browser checks with sample images
passed. The owner confirmed the native scrolling check on 2026-12-02. The full
test gate was not rerun at the owner's request.

## 2026-12-01 — DMS-085 MOSS LoRAs

Experimental MOSS Base and SFT setups can use compatible SafeTensors LoRAs in
text-to-image. Unknown compatibility still requires confirmation; known family
mismatches, missing files and changed checksums remain blocked. The existing
worker capability and required-adapter checks and Gallery re-run safeguards
are unchanged. On the M3 Max, one MOSS anime LoRA changed recognizable
astronaut images for both setups through the desktop-core queue. Repeated
same-seed baselines and Gallery re-runs were pixel-identical within each pair;
the adapter changed mean RGB values by 44.088 and 40.817 respectively. This is
bounded evidence for one adapter, not general compatibility or parity. The
owner's desktop walkthrough remains pending. Krea and Qwen LoRAs, MOSS
image-to-image and inpainting, and the rest of DMS-085 remain open.

## 2026-12-01 — DMS-085 delete a setup's files

The owner ran low on disk space and asked for the counterpart of downloading a
setup's files. A setup's Required files section now offers Delete setup files.
It reviews every matched local file through the existing per-file removal check
before anything changes. Files only that setup uses are deleted; files other
setups use are kept unless the owner selects Also delete shared files; files
imported from their original location are only removed from the list. Deletion
reuses the single-file path, which re-checks each file, and is blocked during
downloads. A failure part-way leaves earlier removals in place and asks the
user to check again. At the owner's request, both this confirmation and the
single-file Delete file/Remove from list confirmation open in a modal dialog
that shares the image dialog's focus trap, Escape and scroll lock, instead of
expanding in place. Also at the owner's request, Delete setup files and a new
Download setup files button now sit beside Check again in the Required files
heading, and the license review and download confirmation moved from an
inline panel into a dialog. Hugging Face and CivitAI model/file previews use
the same pattern: Download selected files sits beside Check compatibility,
with file sizes, license or creator permissions, compatibility warnings and
the acknowledgement checkbox in a dialog. Cancel queues nothing and reopening
requires fresh acknowledgement; existing access checks and partial-failure
retry behavior are unchanged. Download confirmations use a primary action;
deletion confirmations retain their destructive styling. The owner confirmed
the catalog dialog and setup/file deletion workflows passed on 2026-12-01.

## 2026-11-30 — DMS-085 Models action prefills recommended settings

Create with this model/file now replaces the generation settings with the
selected model's defaults on every invocation, including the same model again.
This removes stale Flow shift and Scheduler values and replaces fixed sigma
schedules instead of merging incompatible fields. A new reset-button workaround
was rejected in favor of correcting the action. Prompt, negative prompt, seed
and source inputs remain; compatibility checks, dropdown parameter preservation
and Gallery/history restoration are unchanged. The owner confirmed the
manual walkthrough passed on 2026-12-01; DMS-085 stays open.

## 2026-11-30 — DMS-085 Qwen 2.1 reference edits

Separate experimental Base and Turbo edit setups reuse their pinned
text-to-image components and add a vision encoder. Create, the queue, Gallery
and MCP preserve a required strengthless reference; incompatible masks and
LoRAs are blocked. Version 9 output metadata and the Gallery index preserve
edit intent across readers. Bounded native desktop-core runs of both variants
changed a red kite to blue; this is not output parity or comprehensive quality
validation. The owner confirmed the reference-edit workflow passed its manual
walkthrough on 2026-12-01. Other editing features and DMS-085 remain pending.
No runtime upgrade or existing recipe revision overwrite was needed.

## 2026-11-30 — DMS-091 Setups tab, library sorting and page-only bookmarks

The owner found files and setups hard to scan in one list. Models now has a
separate Setups tab; My models keeps Downloads and Files. Each tab has a Sort by
control remembered for the session, and its toolbar holds only the actions that
apply there: imports in My models, New setup in Setups, Refresh in both. Setup
bookmark stars were removed because bookmarks are meant for model pages;
previously saved setup bookmarks stay listed so they can be removed. Opening a
required file from a setup switches to My models, highlights that file's row
even when it opens on its source page, and scrolls the row into view; deep
links into Models reveal their selected row the same way. Closing that file
page returns focus to the My models tab. Models subtabs, toolbars/search controls
and introductory text now remain fixed while only their result lists scroll;
Files, Downloads and All setups headings stick above their rows. The details
pane retains independent scrolling. No backend changes were needed for this
layout adjustment. `make check` passes. An earlier hang in
the Rust download test `resumes_a_truncated_range_capable_response_using_its_etag`
came from this Mac's system HTTP proxy (127.0.0.1:14025) intercepting the
test's localhost server. With `NO_PROXY=127.0.0.1,localhost` the test passes in
under a second. Native owner verification and commit approval remain pending.

## 2026-11-30 — DMS-085 recover downloads after recipe updates

Cancelling and re-queueing Krea exposed an immutable-revision conflict:
the earlier prompt, license and source edits changed revision 1 after the
development app had stored it. All seven changed next-generation recipes now
use revision 2 with refreshed lock hashes. A desktop regression reproduces
the conflict and verifies new content registers alongside unchanged revision-1
history; `make check` passes. No database reset, record replacement or retry-policy relaxation is
needed; completed components keep their checksum identities and remain reusable.
Restart the app, cancel the failed job and confirm a fresh plan. Native owner
verification and commit approval remain pending. The earlier assumption that
unreleased recipes could be changed in place was incorrect once used locally.

## 2026-11-30 — DMS-090 cancel failed and interrupted downloads

My models now offers Cancel alongside Retry for failed and interrupted jobs.
The registry can cancel these inactive jobs and clear their obsolete errors
without touching completed files, retained partials or saved transfer state.
Running jobs keep their existing cancellation/cleanup path. A stale setup plan
still requires reviewing and confirming a new plan; Retry does not silently
substitute a different source. Data and UI regressions reproduced the missing
action and stale error; `make check` passes. Owner native verification and
commit approval are pending.

## 2026-11-30 — DMS-085 Krea encoder download filename correction

Krea Turbo's encoder download returned HTTP 404 because both Krea recipes
used `Qwen3-VL-4B-Instruct-Q4_K_M.gguf` instead of the upstream filename
`Qwen3VL-4B-Instruct-Q4_K_M.gguf`. The pinned repository's LFS metadata
confirms the existing revision, size and checksum; only the path changed.
The unreleased recipe lock hashes are refreshed, and a bundled-recipe
regression covers both variants. Existing downloaded components and gated
access checks remain unchanged. Queue a new reviewed setup plan after restart;
Retry retains the old approved source and must reject the changed plan.
Native download verification is pending.

## 2026-11-30 — DMS-085 gated-access copy and layout refinement

Owner review found repeated acceptance/token instructions after access had
already succeeded and a duplicate Accept button in the License table. Access
actions now appear only above that table while the setup is blocked, sharing
a wrapping row. Shorter Krea license disclosures retain use/deployment and
companion restrictions without implying access is still missing. The download
review checkbox remains required, and its panel is spaced from the files.
Access errors retain the provider's failure reason and repository identity
without appending another copy of the instructions. Regression tests cover
the blocked-to-downloadable refresh and required review; `make check` passes.
Native review of this
refinement remains pending.

## 2026-11-30 — DMS-085 gated license links

Krea setups told users to accept a license but offered no way to reach it. The
gated official file moved from hard-coded backend values into an optional
recipe `gated_access` block, so any recipe can declare one. Setup details now
show an Accept license and request access button, when
access is missing, beside the unresolved explanation together with Manage
access in Settings. The button opens the official Hugging Face page through the
existing validated command; DM Studio never accepts a license on the user's
behalf. Only Krea 2 Raw and Turbo declare gated access; their unreleased
revision-1 lock hashes were updated in place.

## 2026-11-30 — DMS-085 sample prompts for new setups

The seven experimental MOSS-Image, Krea 2, Qwen-Image and Qwen-Image 2.1
setups showed no sample prompts on their details pages. Each now declares three.
Qwen prompts exercise in-image text rendering. Turbo setups omit negative
prompts because CFG 1 ignores them. These recipes are unreleased, so their
revision-1 lock hashes were updated in place rather than adding revisions.

## 2026-11-30 — DMS-088 multi-file download cancellation lifecycle

Fixed the shared setup-job cancellation control remaining permanently in its
saving state after the first component. Later components could download fully
but failed with `Download cancelled before saving.` Retry created a fresh
control and repeated the failure on the following file. A scoped transfer
guard now distinguishes a finished commit from live publication and lets only
the next transfer reopen cancellation. Real cancellation remains sticky, and
publication remains non-cancellable. Regression fixtures cover sequential
downloads, cached-file reuse, fully retained files without another transfer,
and cancelling a later component while preserving completed files. Queue
ordering, authentication, checksums, explicit retries, UI and stored files are
unchanged. The owner confirmed the native multi-file Retry check passed.
Later-file cancellation was not separately confirmed; commit approval remains
pending.

## 2026-11-29 — DMS-085 alpha groundwork (in progress)

The worker image path can carry RGBA output as PAM without stripping alpha;
PNG publication and transparent Gallery thumbnails preserve it. Experimental
new-family support and bounded native model checks are in progress; the
remaining integration and owner walkthrough are still pending. Extended encoder,
vision, and tokenizer worker slots negotiate support with the worker and native
bridge; tokenizer assignment strings are rejected rather than expanded. Dependency planning also reuses an imported local component when
its content hash exactly matches a trusted recipe pin, even if its imported
role is unknown; unpinned matches still require a recognized role. Local
imports now hash unclassified, parseable model files when their size could
match a pinned requirement, including older kept-in-place imports. A managed
copy of an unclassified file is made only for an exact pinned match; missing
or size-changed files no longer appear cached in setup dependency plans.
Execution still verifies file contents before loading.
Tokenizer import and setup downloads now require a size-bounded JSON asset
pinned by revision and SHA-256, with a valid tokenizer model object. Folder
scans consider only `tokenizer.json` at a trusted size; unrelated JSON is not
imported. Experimental MOSS Base and SFT setups now pin the shared tokenizer,
encoder and VAE. Their in-place imports, desktop queue, output metadata and
Gallery re-run checks passed on the native macOS baseline; download and owner
UI walkthroughs are pending. A live dependency check downloaded and registered
the missing tokenizer after reusing the three large Base components; it did
not exercise the download queue or UI. Schema 19 preserves prior recipe
associations and permits the LLM, vision-encoder and tokenizer roles needed
for these downloads. A GGUF whose header exceeds parser bounds may
be hashed as an unclassified file when its size matches a trusted pin, but is
usable only for an exact matching checksum. Unverified new-family LoRAs are
blocked in Create and the backend. Experimental Krea Raw and Turbo setups pin
the tested files and require verified access to their official gated model
before setup downloads. Both passed native desktop-core import, generation,
metadata and re-run reconstruction, producing the requested cat and sign;
authorized live access and UI validation remain pending. Qwen cards
identify the tested original and 2.1 GGUFs while rejecting Layered, MAGE and
conflicting evidence. Original Qwen and 2.1 Base/Turbo experimental setups
passed native desktop-core import, generation, PNG metadata and Gallery re-run
checks; 2.1 alpha and Turbo's fixed sigma schedule were retained. Turbo's
sample showed the kite but not the requested lake. These checks bypass Tauri
IPC and React, and do not establish parity, fit or owner UI validation.
Advisory fit estimates report unknown for these new architectures rather than
claiming likely fit from an uncalibrated existing-family heuristic.
A MOSS Base worker image-to-image probe at strengths 0.6 and 0.75 did not
produce the requested kite recoloring; a separate 0.75 CLI probe did. Editing
remains gated. With the worker's CPU RNG, the CLI produced pixel-identical RGB
to the 0.75 worker result; this is not the stable-recipe parity gate. Qwen
2.1's documented reference-image
editing is distinct from the existing initial-image bridge.
A Qwen 2.1 Turbo reference-image probe with its vision encoder successfully
recolored a kite through the new worker/bridge command. Separate edit setups
and desktop integration remain outstanding.
A licensed MOSS SFT anime LoRA generated a recognizable worker result; general
new-family LoRA support was gated pending app-path validation. See the later
MOSS LoRA entry for subsequent desktop-core evidence.
An isolated native app's MCP queue successfully re-ran Qwen 2.1 Turbo with
its saved settings and transparency. A separate confirmed MCP download job
fetched only the missing pinned MOSS tokenizer and made the setup ready.
The Krea Turbo eight-step worker smoke also confirms that this runtime needs
CFG 1 for the prompt-conditioned, no-guidance path; the upstream example's CFG
0 produced an unrelated image. This is not app-path or parity validation.
Krea Raw also produced the requested scene at 52 steps and CFG 3.5; its
official card positions Raw as a fine-tuning base rather than the preferred
inference release.
Hugging Face LFS metadata has also verified the downloaded Krea companions and
original Qwen-Image VAE; this is source-integrity evidence, not generation or
support evidence. Original Qwen-Image now passes a 512x512 worker/native smoke
with sampling progress and a resident LLM component. Krea 2 Turbo passes the
same bounded worker/native smoke. App-path parity and fit remain unverified.

## 2026-11-29 — DMS-086 owner closure

The owner accepted the existing bundled SD 1.5, SDXL and FLUX.1 setups and
closed DMS-086 on the implemented scope (`4f6adae`). Detailed native
walkthrough results and broader comparative per-family quality/performance
evidence were not reported and are not claimed as complete. DMS-085 and the
other related tickets remain open.

## 2026-11-29 — DMS-086 pre-commit review

Removed the redundant catalog information dismiss link; Escape, pointer exit and
focus exit retain dismissal. Corrected the custom setup reset test fixture to
include its resolved component list. The owner said "lgtm for now" and requested
a commit; detailed native walkthrough results and curated evidence were not
reported. The pre-commit `make check` passed with 513 Rust tests (49 ignored)
and 418 UI tests.

## 2026-11-29 — DMS-086 app-wide toasts and simpler previews (native review pending)

Removed redundant Description headings from setup previews while retaining
their text and accessible section names. Removed the duplicate Use saved
defaults button in Create; Advanced's existing reset now also restores a custom
setup's saved LoRA weights, without writing the setup or changing the reset's
negative-prompt/random-seed behavior.

Added the dependency-free app-wide notification provider in ADR-041. Completion
messages overlay the bottom center, survive tab/dialog navigation, auto-dismiss
after six unpaused seconds, pause on hover/focus and have individual Close
buttons. At most three remain visible. Modal outlets keep them inside the focus
boundary. Migrated existing Models/setup editing, download queuing, Gallery
sync/deletion and Settings copy/catalog access success messages. Errors,
compatibility warnings, readiness and progress stay inline.

Rejected per-page timers, an external library, durable toast storage and
auto-expiring blockers. No backend/schema/inference or recipe-lock change.
Formatting/type consistency passes; focused regressions and Help/manual docs
are updated but tests/full gates were not rerun, per owner direction. Native
owner review and curated setup evidence remain pending.

## 2026-11-29 — DMS-086 second UX review (native review pending)

Aligned Models, Gallery, Help and Settings outer padding with Create. Replaced
the coverage disclosure block with the existing hover/focus/click info-overlay
pattern and fixed the file-type dropdown heading. Setup cards now have individual
purpose summaries and previews have labeled descriptions, header management
actions, and clickable prompt rows/Create above required files without surplus
file-section spacing. Bundled copies inherit editable descriptive notes.

The editor now has a single right-side Save CTA with clearer spacing. Clone
icons on setup rows and Delete icons on custom rows require confirmation;
Cancel changes nothing. Bundled definitions, shared model bytes, snapshots,
provider semantics and runtime/schema behavior remain unchanged. Rejected
floating/duplicated editor CTAs and new quality claims. Regression expectations,
offline Help and the manual runbook were updated; no full test/check rerun was
performed, per owner direction. Earlier gate counts apply to the prior revision,
not this UX step. Native review and curated evidence remain pending.

## 2026-11-29 — DMS-086 owner review refinements (native review pending)

Moved setup management from Create into Models' Setups previews, with New
setup in the section header. Custom configurations now store optional subtitle
and description fields without a new SQLite migration. Cards show subtitles;
previews show notes, defaults, required files and positive/negative prompts.
Removed the redundant Setup badge above preview titles. Create still restores
saved defaults and links to Models, and requires an explicit current selection
when a saved setup changes or is deleted.

Refined File types into a compact checkbox dropdown with Clear, keyboard/outside
dismissal and expandable provider coverage. Provider semantics and compatibility
rules are unchanged. Rejected new UI dependencies and invented bundled quality
claims; native owner review and curated evidence remain pending.
The full `make check` gate passes with 513 Rust tests (49 ignored) and 411 UI
tests. Mocked-IPC Chromium checks cover real-component layout, not native
catalog or generation behavior.

## 2026-11-18 — DMS-086 custom setups and catalog type filters (in progress)

Added separately persisted, revision-checked custom generation configurations,
Create's Manage setups editor, explicit saved defaults, shared-file clones,
role-aware exact-stack choices, weighted LoRAs and named test-prompt trials
through the existing queue. Missing or incompatible drafts cannot generate.
Custom revision IDs prevent stale forms from resolving newly edited stacks;
existing queue and PNG snapshots retain their effective files and settings.
Deleting a configuration keeps model bytes and saved images.

Replaced the LoRA-only search mode with OR multi-select Checkpoint, Diffusion
model, Text encoder, VAE and LoRA discovery. CivitAI uses native categories
where available; unsupported-only selections do not issue an unfiltered query.
Hugging Face uses bounded repository metadata/header classification, which can
omit unrecognized or inaccessible files. Categories do not prove compatibility.

Rejected family-name-only compatibility and editable arbitrary recipe imports.
Bundled recipes and their existing evidence/licenses are unchanged. No new
model-family support or unmeasured quality/performance claim is made. Native
owner walkthrough, updated curation evidence and final ticket closure remain
pending; related setup/settings tickets are not implicitly closed.

## 2026-11-16 — DMS-086 reusable setup requirements

Recorded the owner's setup-first UX requirements: named custom and cloned
setups with easily swappable compatible file stacks, multiple LoRAs, saved
defaults, and editable quick-test prompts. Each supported family should ship
one or two curated setups balancing quality with performance and size.
The ticket preserves shared files, recipe trust, and exact generation history,
and requires consistent, simple UX plus Help updates. Linked overlapping
settings/component tickets and DMS-085; no implementation or architecture
change is approved by this documentation update.

## 2026-11-16 — macOS native performance recheck

The native measurement helper now accepts generation-stage and residency
events, restoring older ignored performance tests without changing production
behavior. With the rebuilt bridge on macOS/Metal, LoRA context reuse,
SD 1.5/SDXL model switching, flash attention, and cold/warm worker generation
tests passed. Model switching first hit the available-memory gate and passed
on an isolated retry. These worker tests do not replace a desktop walkthrough
or verify every macOS performance path.

## 2026-11-15 — DMS-081–084 Windows validation fixes

Windows validation exposed false residency busy states when the idle reaper
held the worker mutex, native loading/tiling progress mislabeled as sampling,
stale ignored native tests, and an early Create model-selection race. The
supervisor now separates generation activity from idle housekeeping, while
retaining busy rejection and deferred limit changes. Create initializes its
selection before the options can be used, and Help distinguishes Windows
full checksum verification from Unix reuse.

A patch to the generated stable-diffusion.cpp copy supplies sampling-only
progress without changing the general callback; the worker rejects older
bridges that lack the capability with rebuild guidance. A rebuilt bridge
can stop matching an exact measured-fit profile; advisory estimates are
unchanged. Native smoke coverage retains stages, previews, overrides, and
the runtime's effective image-to-image step total. SDXL and FLUX app-path
tests keep macOS/Metal image-to-image cases and explicitly check rejection on
Windows. The optional CUDA allocation tracer forwards the current bridge
ABI, and its study accepts stage and residency events. The tracing
self-check, one traced Windows generation, and incompatible-bridge
rejection passed; the 36-generation study was not rerun.

On the Windows device, SD 1.5 desktop-core parity and SDXL/FLUX
text-to-image desktop-core tests passed, as did `make check` (499 Rust and
396 UI tests; 22 Rust tests ignored). The owner confirmed the Windows native
desktop walkthrough passed; validation on macOS and Linux remains pending.
Windows desktop image-to-image and inpainting remain unsupported.

## 2026-11-15 — DMS-085 image-family support plan

Recorded the owner-directed plan for first-class MOSS-Image, Krea 2, and both
original and 2.1 Qwen-Image, including compatible local companion matching and
confirmed missing-component downloads. The plan covers native protocol and
sampling, RGBA output, licensing, existing workflows, and validation. No model
support has been implemented or verified, and the runtime pin is unchanged.

## 2026-11-14 — Windows model verification test fix

The replacement-file verification test now opens its fixture with write access
before restoring its modification time, as Windows requires. The existing
test still checks same-size, same-time replacements; production verification
is unchanged. The native Windows desktop Rust library tests passed.

## 2026-11-14 — DMS-080 hardware hashing, persisted verification, job stages (manual verification pending)

After the warm fix, the owner asked why checksums run at all and whether the
Create labels are accurate. Checksums tie each job to the exact file whose
identity drives LoRA compatibility, the inpainting allowlist, and output
metadata, so they stay. But `sha2` 0.10 used its portable code on Apple
Silicon: 14.3 s for Lamington versus 3.7 s for OpenSSL. Enabling its `asm`
feature on non-Windows ARM64 takes 2.9 s, and benefits download/import
hashing too. Successful verifications are now also stored in the registry
(schema 17, `verified_files`) under the same Unix file stamp, so the first job
after a restart skips unchanged files; store failures fall back to hashing.

The worker now sends `stage` events: loading only when it creates a context,
then preparing. The desktop sends checking only when it actually hashes, then,
just before handing the job to the worker, loading if the model is not resident
(so worker startup counts as loading) or preparing if it is. Preparing never
precedes a load. Create shows Checking model file, Loading model, Preparing
image, Step N of total, and Finishing image once the last step reports (decode
and save).

The Lamington desktop reproduction now reaches step one in 4.31 s cold
(hash ~3.2 s, was 16.12 s) and 2.73 s warm, with stages
checking → loading → preparing cold and preparing only warm.
Evidence: `tmp/dms080/lamington-stage-order.log`.

## 2026-11-14 — DMS-080 desktop verification overhead (manual verification pending)

The owner reported a 20-second "Loading model" interval on back-to-back
Lamington jobs despite residency. The desktop executor hashed the whole
6.94 GB checkpoint for every adapter-aware request, including empty adapter
selections. Two debug hashes each took about 15 seconds; worker-only
benchmarks bypassed this cost.

Successful verification is now reused on Unix while file size, modification
time, device/inode, and ctime are unchanged. Changes reverify, mismatches
fail, and files changed during hashing are not cached. Other platforms retain
full verification. Preparation, verification, and worker timings are logged
without prompts or paths. Create now says Preparing image until the first
sampling update instead of claiming the model is loading.

A Lamington desktop-executor reproduction with the owner's source image,
768×512, and 20 steps reached its first step in 16.12 s cold and 2.82 s
warm; total times were 38.27 s and 20.67 s. It proved one checkpoint hash,
one native context creation, one context reuse, and identical output pixels.
Evidence: `tmp/dms080/lamington-hash-baseline.log`,
`tmp/dms080/lamington-desktop-reuse.log`, and the artifact directory named
in that log. Native UI confirmation remains pending.

## 2026-11-14 — Settings visual refinement (manual verification pending)

Loaded models now uses aligned rows instead of bullets, consistent secondary
buttons, a header-level Unload all action, and a numeric maximum (2 by
default). MCP copy/show actions and catalog credential actions sit beside
their fields, wrapping on narrow windows. Saved catalog credentials show
Replace and Remove, rather than a redundant disabled Save; replacement mode
shows Save and Cancel. Existing themes, credential storage, and inference
behavior are unchanged. No new UI framework or backend changes were needed.

## 2026-11-13 — Create model-name navigation (manual verification pending)

Create now shows a linked Model name above Model family. It opens My models
with the selected setup or file selected, including the source model page
and expanded local details for grouped downloads. This reuses existing
model details; generation parameters and inference behavior are unchanged.

## 2026-11-14 — DMS-080 inference performance and model residency (in progress)

The owner asked for further speed work after DMS-062. Benchmarks of the
pinned runtime's options on the M3 Max showed quantization gives no Metal
speedup, Spectrum caching degrades images, and TAESD decode is the best
quality-preserving candidate for later work.

The worker rebuilt its model context on every LoRA selection or weight
change and kept only one model. Neither was necessary: the runtime applies
LoRAs per generation. Every context is now created for runtime LoRAs and
serves any adapter set, including none, so adding the first LoRA no longer
reloads the model. Metal keeps up to two models resident while available
memory allows
(ADR-039). Returning to a resident model skips its load, with byte-identical
output. Owner manual verification is pending.

Settings now has a Loaded models card. It lists the models the worker keeps
loaded, most recently used first, with links to My models, per-model
Unload, and Unload all; changes wait for any running generation. Maximum
loaded models (one to three on Metal; CUDA keeps one) is saved and applied
to the running worker. The worker reports residency with a `resident` event
and new `unload_model` and `set_resident_limit` commands behind the
`residency_v1` capability.

## 2026-11-13 — Commit attribution history

The owner requested removing co-author trailers from main's prior commits and
prohibiting them for every agent. The history rewrite preserved each commit's
file tree and author and committer timestamps. Current documentation uses the
rewritten commit IDs; frozen test data retains its original recorded ID and
checksums. Historical tests and CI ran against the original commits.

## 2026-11-12 — DMS-018 / DMS-031 app-hosted MCP (in progress)

The desktop app now hosts an opt-in MCP Streamable HTTP endpoint on loopback,
authenticated with a generated bearer token managed in Settings. The allowlisted
tools use existing app services for model/catalog discovery, explicit downloads
and queue management, generation and supported edits, generation jobs,
bookmarks, and Gallery access. Source images and masks are passed as bounded
base64 payloads; the endpoint does not expose arbitrary Tauri commands,
filesystem browsing, or catalog credentials. The app must remain running.

Client connection guidance, offline Help, and the owner-run native manual test
plan are included. `make check` passes with 477 Rust tests (45 ignored) and 392
UI tests. The owner confirmed the applicable native macOS walkthrough passed
and reported the GitHub Copilot connection working. Verification with other
clients remains pending; DMS-018 and DMS-031 stay open. The OpenAI-compatible
API and headless hosting remain deferred as DMS-079.

## 2026-11-11 — DMS-078 model-page library and inline files

My models now groups files with verified source provenance under their model
page, instead of listing every downloaded file separately. This is independent
of a star; imports and ambiguous/unassociated files remain individually
accessible. Group rows use the newest associated file's added time. Existing
visibility rules also apply to downloaded-page identities. A source without
saved display metadata uses its provider identity rather than a guessed name.

Shared Hugging Face, CivitAI, and setup details put files first, followed by a
separator and model information/examples. Local file information and the existing
Create, reveal, setup, and confirmed-removal actions expand in place and load
their additional fit estimate only when opened. Local files from other versions
or absent from the current catalog remain accessible, including after explicit
catalog load errors. Provider links are accessible header link-out icons just
before Close.

Owner visual follow-up: filename/checkbox, transfer status, and expandable
Local file details now share one bordered card with internal dividers, rather
than separate boxes and floating status text. This applies to both catalogs
and local-only fallback rows; checkbox and detail controls remain separate
interactive elements. No workflow or Help content changed. No tests were run
at this presentation-only stage, at the owner's request.

Owner feedback fixes: shared encoders now count toward every source page with
verified checksum membership, matching detail-page local availability without
claiming a unique download origin or duplicating storage. Offline fallback rows
retain shared files. Available local cards have green borders and readable
filenames. Setup required-file links open the declared source model page and
expand/focus the matching local file; exclusive verified links are used when
no source is declared, otherwise standalone access remains. Initially, only
focused checks were run for these fixes.

Download responses and events expose an allowlisted source identity, not raw
job payloads. Inline file progress, status, and retry/cancel match pinned
revision/path/checksum or CivitAI model/version/file/checksum; duplicate display
names cannot attach another transfer's progress. Setup transfers retain
aggregate progress. Queue ordering, race reconciliation, transfer scheduling,
license review, generation, and storage schema are unchanged. Filename-based
grouping and treating bookmarks as the library inventory were rejected.

Implementation-plan approval was obtained before coding. The owner approved the
changes and confirmed the native macOS manual walkthrough was completed.
Windows/Linux verification remains pending. Automated regression results are
recorded in STATUS.

## 2026-11-11 — DMS-064 closeout

The owner tried masked LoRA generation with NextGen Pony and SDXL Inpainting
0.1, reported the latter worked better, and requested closure because the
feature mostly seems fine. Earlier around-mask and focused model-switch
walkthroughs passed. The complete desktop runbook, including LoRA re-runs,
adapter removal, fill and recovery, was not separately confirmed; those checks
are not claimed as passed. Five representative macOS/Metal masked-LoRA
desktop-core cases passed, but model-specific quality is not guaranteed and
Windows/Linux inpainting remains unsupported. The implementation is `dbc1af2`;
`make check` passed with 470 Rust and 383 UI tests (45 Rust tests ignored).

## 2026-11-11 — Responsive Gallery previews

The owner reported a slow Gallery tab and requested independent card loaders,
not an app-wide wait. The inventory was already asynchronous, but all rendered
cards requested full-resolution originals, synchronously base64-encoded them,
and kept an unbounded image cache. Cards now request native JPEG thumbnails
bounded to 256 pixels only near the viewport. Following owner feedback about
repeated spinners on back-scrolling, thumbnails now load and remain in memory
within two viewport heights above and below the visible area. The buffer
tracks window resizing. Three requests may run at once; cards beyond that
buffer and hidden views cancel queued work and release completed blob URLs.
Details and View larger still use the original PNG, without main-thread
base64 conversion. Stable placeholders cover fetching and decoding; read and
display failures stay local to the image.

The first buffer revision incorrectly used the outer browser viewport:
Gallery's nested scrolling pane still clipped offscreen cards immediately.
Reproduced the repeated loaders in a constrained browser fixture and fixed
the observer root to the Gallery results pane, with a buffer measured from
that pane's height and updated on pane/window resizing. Previously loaded
cards retained their decoded image URLs during nearby round-trip scrolling.

No dependencies, database image bytes, disk thumbnail cache, model behavior,
or Gallery workflow changes were introduced. Spinners alone were rejected
because they would leave full-image transfer/encoding/decoding work unchanged.
`make check` passed with the in-progress masked-LoRA changes also present:
470 Rust and 383 UI tests (45 Rust tests ignored).
A real 2000x3000 retained source produced a 171x256, 19,617-byte thumbnail
through the native helper. A 5,000-entry Chromium fixture using that thumbnail
and delayed mocked IPC switched in about 8 ms; request concurrency stayed at
three, full details retained 2000x3000 dimensions, and hiding Gallery released
all image URLs and closed its zoom dialog. This is bounded component/native
helper evidence, not an end-to-end Tauri or cross-platform performance claim.
The owner confirmed improved native macOS performance and approved the
corrected buffered back-scrolling. Other runbook checks and other platforms
were not separately confirmed.
See the [ADR-032 amendment](decisions/0032-sqlite-gallery-index.md#responsive-previews-amendment-2026-11-11).

## 2026-11-10 — DMS-064 LoRAs with inpainting

The owner requested LoRAs with masked inpainting within the still-open DMS-064
ticket. Create now permits selected or setup-default adapters with the existing
supported models and masks, preserving normal compatibility and confirmation
checks. Removing a setup default records an explicit empty selection instead
of restoring it during a model switch or re-run.

A distinct worker capability and native bridge entry point prevent older
components from silently dropping an adapter or mask. Metadata v8 and the
legacy-safe Gallery companion preserve source, mask, area, content, adapter
identities and weights; missing or changed inputs fail visibly. Existing
mask-only and unmasked workflows remain separate. Base-model measured
fit/offload profiles are not applied to adapter jobs.

Five fixed-seed native macOS/Metal desktop-core comparisons passed, including
dedicated SD 1.5 and SDXL inpainting checkpoints; they showed an adapter
effect, preserved the unpainted boundary, and restored the combined inputs.
The result is not a quality guarantee and does not exercise React or Tauri
IPC. The full macOS `make check` passed with 467 Rust and 375 UI tests
(45 ignored Rust tests). The owner later requested closure after trying masked
LoRA generation; the complete [owner walkthrough](manual-testing.md#dms-064-mask-based-inpainting-native-macos)
was not separately confirmed. See the
[measured evidence](research/dms-064-inpainting-feasibility.md#loras-with-inpainting-2026-11-10)
and [ADR-037](decisions/0037-mask-based-inpainting.md).

## 2026-11-10 — DMS-064 around-mask hidden-size validation

The owner reported a Width warning when using the SDXL inpainting setup.
Create retained the previous model's width and height, hid them for Around
mask, but still blocked the request if they were outside the new model's
range. Around-mask generation already calculates its actual dimensions from
the mask and model in the native core. Create now validates and sends the
model's safe default dimensions as placeholders, without changing the saved
whole-image settings. Switching back to Whole image restores those dimensions
and their normal validation; steps, sampler, guidance and other checks remain
active. The memory estimate explicitly uses the model's default size because
the actual around-mask dimensions depend on the painted area. The owner
confirmed the focused native model-switch, masked-generation and Whole image
recovery walkthrough passed on 2026-11-10; the broader walkthrough was not
separately confirmed before closure.

`make check` passed with 461 Rust and 370 UI tests (40 ignored Rust tests).
Targeted regression coverage exercises model switching, hidden invalid sizes,
other settings validation, request dimensions and Whole image restoration.
A browser fixture also confirmed the UI handoff, but mocked native IPC.

## 2026-11-10 — DMS-064 experimental SDXL inpainting setup

The owner approved bundling the compared SDXL Inpainting 0.1 conversion as an
experimental setup within DMS-064. The recipe pins its original conversion
commit, SHA-256, 6,938,069,944-byte size and OpenRAIL++ license, with tested
832×1216, 20-step, CFG 7, Euler a/Normal defaults. It is not lightweight and
does not promise correct anatomy or Photoshop-level editing.

Single-checkpoint setups previously assumed ordinary generation readiness.
They now inspect their checkpoint header, retain ordinary readiness for
standard layouts, and mark supported 9-channel checkpoints inpainting only
in both Create and execution. Unsupported/unreadable layouts fail visibly.
A source and saved mask are mandatory, including for direct generation
requests. No recipe schema expansion, ordinary family-gate relaxation,
automatic strength adjustment, pose control or runtime upgrade is introduced.
Help and the runbook explain installation, usage, costs and bounded evidence.
The broader native recipe walkthrough was not separately confirmed before closure.

`make check` passed with 461 Rust and 367 UI tests (40 ignored Rust tests).
The separately invoked native SDXL setup case passed in 234.94 seconds,
covering four masked generations, projected previews, both mask areas,
Inside/Across preservation, filled content, recorded setup identity and
Gallery re-runs. Text-only and unmasked-source requests were rejected.
The broader owner walkthrough of the Tauri controls was not separately
confirmed before closure.

## 2026-11-10 — DMS-064 compact controls and accurate download summaries

The owner requested a smaller source/mask panel. Once a source is selected,
Replace moves to an accessible thumbnail icon next to Remove, the redundant
Saved PNG source caption is hidden, strength and mask explanations move to info
overlays, and Edit/Remove mask share a row. Real filenames and dimensions remain
visible. Unsupported-model and invalid-input errors remain inline.

Both Hugging Face and CivitAI summaries counted dedicated inpainting variants
as unusable because they checked only text-to-image readiness, contradicting
their positive per-file inpainting labels. The summaries now use the same
recognized inpainting-only classification as those labels; genuine incompatible
files still warn. No model restriction or runtime setting changes. A local
clothing-edit comparison informs the next recipe proposal; no recipe or
perfection claim is introduced here. The detailed owner native UI walkthrough
was not separately confirmed before closure.

`make check` passed with 460 Rust and 366 UI tests. A real-component browser
fixture verified keyboard access, cancellation, equal-height mask actions and
contained info overlays. Actual native clothing replays reproduced ZenityX's
extra-arm result exactly; Realistic Vision was smaller but not a reliable
anatomy upgrade. Dedicated SDXL Inpainting 0.1 at 0.99/0.90 produced a black
outfit with two arms/hands in the same fixed-seed case, taking about 74 seconds
versus 21–24 seconds for the SD 1.5 runs. Its 6.46 GiB checkpoint is not the
lightweight option, and the masked pose still changes. The proposed next
experimental recipe is based on that bounded evidence, not creator examples.

## 2026-11-09 — DMS-064 dedicated checkpoints, object removal, image sources

The owner extended DMS-064 instead of opening new tickets. A ZenityX inpainting
checkpoint was blocked only because it was not the one validated file, so any
ready 9-channel SD 1.5/SDXL checkpoint is now eligible as inpainting only; this
lets the owner compare models, while Help states that only Realistic Vision V5.1
was tested natively. Removing an object (Luigi) redrew a similar character
because denoising starts from the object's pixels. A new **Masked content → Fill
from surroundings** option replaces the painted pixels with a push-pull color
fill from their edges before generation; metadata v7 records it and a worker
capability makes older engines fail visibly. **Re-run from this image** in
Gallery details, View larger, and CivitAI example dialogs reuses an image as the
image-to-image source without retyping settings; CivitAI downloads are limited
to CivitAI hosts, PNG/JPEG/BMP, and 64 MiB. Native SD 1.5, dedicated, and
community app-path cases passed with a new fill case; `make check` passed with
460 Rust and 360 UI tests (39 ignored). Individual owner walkthrough checks
were not separately confirmed before closure.

## 2026-11-09 — DMS-064 around-mask inpainting area

The owner found small masked edits (a parrot eye) incoherent with their
surroundings on every model. A spike showed the cause is resolution, not the
model: the whole-image path resizes the source to the output size, leaving a
small region only a few latent cells. Generating a context box around the mask
fixed it on both tested checkpoints. The owner approved a selectable area:
**Around mask** (default for new masks) computes a padded box shaped to the
model's native size in the app, and the worker crops, generates, and composites
into the full-resolution source so nothing outside the painted area is resized.
Whole image is unchanged. Metadata v6 records the area, context box, and
generation size so re-runs recompute the same region; older workers are blocked
by a capability check. The mask dialog outlines the context box; Create hides
Width/Height and Gallery shows the generated area. The five-case native
app-path matrix passed for both areas; `make check` passed with 452 Rust and
357 UI tests (39 ignored). The owner confirmed "manual test passed" on
2026-11-09; at that time DMS-064 stayed in progress for owner-requested additions.

## 2026-11-08 — DMS-064 crop and interpretation follow-up

The owner-approved follow-up displays the exact output crop and shades excluded
source areas. Save checks that painted pixels survive cropping and nearest
resizing; saved-mask readiness rechecks output changes and rejects stale results
without resetting drafts. Cropped/resized-away regions and feather-too-small
regions now have distinct worker codes and recovery, preserving actual
missing/changed-mask handling. Low-strength advice explains source reconstruction;
masked intermediate previews are labeled approximate latent projections.
Strength defaults, output choices, supported models, and the sampler are unchanged;
per-step VAE decoding remains excluded. Regression coverage and offline Help
describe these boundaries. `make native` and the unmasked SD 1.5 app-path
regression passed; the production worker correctly classifies a synthetic mask
with the owner's bird crop geometry before inference. A real-component Chromium
fixture verified exact crop geometry, alignment, draft preservation and excluded
region Save rejection at 960x640. `make check` passed with 437 Rust and 347 UI
tests, with 39 ignored Rust tests. The full Tauri re-test was not separately
confirmed before closure.

## 2026-11-08 — DMS-064 actual owner-result verification

The owner reports improved dialog UX but source-like edits and an eye mask lost
when cropping a portrait bird to square. The unmasked original leaf is green;
the red editor overlay, not the original pixels, caused the apparent brown color.
Direct production-worker replay of the owner's AbsoluteReality yellow-leaf run
at strength 0.20 reproduced its pixels exactly. With the same prompt and seed,
strengths 0.65/0.85 generate new yellow leaves on AbsoluteReality; SD 1.5 changes
shape but follows the color request less reliably. The configured 20 steps yield
5/14/18 denoising updates at these strengths. Blocky masked step images are
projected previews, not full decoded results.

The bird eye masks occupy source rows 150–362/155–354; square output keeps
rows 420–1499. The worker reproduces the empty-after-crop failure: the files are
intact, but the painted area never reaches inference. Current missing/changed-mask
wording and the editor's lack of a crop boundary need correction.
Earlier pixel-response/preservation tests did not prove semantic edit quality.
Evidence is in `tmp/dms064-owner-results-20261108/` and the feasibility report.
This investigation changed documentation only; the subsequent crop/interpretation
follow-up was owner-approved. Its complete desktop walkthrough was not
separately confirmed before the later owner-directed closure.

## 2026-11-08 — DMS-064 owner-feedback revision in progress

The owner trial reported cramped inline editing, missing intermediate previews,
and blocked downloaded models such as AbsoluteRealityV1.6525_pruned. The approved
revision moves mask editing into the shared image dialog with controls on the
right. Save commits and closes; Close/Escape discards only draft strokes/settings.
The source thumbnail shows the saved red overlay with Edit/Remove actions.
Generate stays blocked while editing or for invalid inputs, with a visible reason.

Ready standard SD 1.5/SDXL checkpoints and complete, ready FLUX.1 configurations
replace the standard-checkpoint hash allowlist on Apple silicon macOS/Metal.
Individual checkpoints are not all tested. The exact dedicated 9-channel exception
and exclusions for other specialized variants/LoRAs/platforms remain unchanged.
Model/component SHA verification at execution is retained. Fast projected step
previews are resized to output geometry before source/feather compositing; final
images still require requested dimensions. Full-quality per-step VAE decoding
and sampler changes were not introduced.

The rebuilt native five-model matrix passed, including the owner's
AbsoluteRealityV1.6525_pruned (`be1d90c4…`); each SD case delivered 16 composited
previews per recorded run, and FLUX delivered four. Output-size previews and final
images preserved the required unpainted boundaries exactly. The unmasked SD 1.5
app-path regression passed. Chromium fixtures verified portrait/landscape geometry,
Save closing, opaque binary PNG encoding, and Escape discard/focus restoration.
The full `make check` passed with 435 Rust and 341 UI tests (39 ignored Rust tests).
Evidence is retained under `tmp/dms064-revision-*`. At that time, owner
desktop re-testing was still pending; the owner later requested closure after
further trials.

## 2026-11-08 — DMS-064 initial inpainting implementation

The owner approved testing standard SD 1.5, SDXL, and FLUX.1 Schnell plus a
dedicated SD 1.x inpainting checkpoint, with Inside and Across boundary
feathering. The [feasibility report](research/dms-064-inpainting-feasibility.md)
records exact SHA-256 identities, M3 Max/Metal and runtime details, measured
mask response, and visual limitations. Blurred runtime masks do not provide
continuous soft-mask denoising with the pinned runtime.

The Create editor paints, erases, previews, clears, and saves binary masks.
Initially only the exact tested model/component identities received separate
inpainting readiness on Apple silicon Macs with Metal; the validated
dedicated checkpoint is inpainting-only.
The worker receives aligned source/mask inputs and composites generated
pixels with bounded Inside or Across feather alpha. Metadata v5 retains
source/mask identities and settings for Gallery and session re-runs; missing
or changed inputs fail rather than being dropped. Older workers require the
new negotiated capability. At that stage LoRAs with masks, untested
variants/platforms, and a first-release scope change were excluded; the later
LoRA revision supersedes that specific exclusion. See
[ADR-037](decisions/0037-mask-based-inpainting.md). The four native
desktop-core/worker cases passed the measured region and preservation gates,
and an SD 1.5 app-path regression passed unmasked image-to-image and
text-to-image. The macOS `make check` passed with 435 Rust and 335 UI tests
(38 Rust tests ignored). The owner's native desktop walkthrough remains
pending; the subsequent trial reported defects addressed by the revision above.

## 2026-11-08 — DMS-063 closed

The owner tried several native desktop variations, including SD 1.5 and SDXL
image-to-image with and without LoRAs, reported them fine, and closed DMS-063.
FLUX.1 image-to-image, JPEG/BMP sources, and missing-source re-runs were not
separately owner-checked; they rely on automated and representative app-path
evidence. Documentation only; no code changed.

## 2026-11-08 — DMS-063 JPEG and BMP reference images

The owner approved opaque JPEG/JPG and BMP sources in addition to PNG, with
64 MiB selected-file and retained-PNG limits and the existing 16 Mi pixel
limit. Existing PNGs keep their bytes and checksum; JPEG/BMP are normalized to
RGB PNG, with JPEG EXIF orientation applied and the original files untouched.
Source metadata is not copied into normalized PNGs and embedded color profiles
are not color-managed. Conversion, JPEG stream validation, and large previews
can require extra processing time and temporary memory. GIF, TIFF, WebP,
HEIC/HEIF, and AVIF remain unsupported.

An additive worker capability preserves the old 16 MiB limit for older workers
and gives explicit rebuild/reinstall guidance for larger retained sources.
Full-precision PNG alpha is checked before 16-bit downconversion. See
[ADR-036](decisions/0036-reference-image-formats.md). A representative SD 1.5
native app-path test generated and re-ran JPEG and BMP sources; it bypassed
React and Tauri IPC. The owner accepted the follow-up for now without reporting
individual manual results; the complete native desktop walkthrough remains
pending. The pre-commit `make check` passed with 418 Rust and 319 UI tests;
34 Rust tests were ignored. This does not change model-family or platform
support.

## 2026-11-07 — DMS-063 LoRAs with image-to-image

The owner approved combining selected or setup-default SafeTensors LoRAs with
image-to-image on the existing macOS/Metal SD 1.5, SDXL, and FLUX.1 family
gate. A distinct worker capability and bridge entry point prevent older
components from silently dropping an input. Output metadata v4 preserves both
the source checksum/strength and adapter snapshot; Gallery uses the existing
legacy-safe companion index. Missing or changed inputs still require explicit
recovery or removal. Measured base-only fit/offload profiles remain excluded.
See [ADR-035](decisions/0035-lora-image-to-image.md).

Native app-path comparisons passed for one checkpoint/adapter pair per family;
they bypass React and Tauri IPC and do not establish broad compatibility.
At FLUX.1 Schnell's default four steps, the tested 0.75-strength image was
pixel-identical to text-to-image with and without a LoRA, a pre-existing
low-step runtime behavior. Lower strength showed source influence in the
test. The complete owner desktop walkthrough remains pending.
The follow-up `make check` passed with 405 Rust and 314 UI tests; 32 native
or environment-specific Rust tests were ignored.

The owner subsequently tried the combined workflow and reported it mostly fine;
individual checklist steps and all-family coverage were not reported. The shared
image dialog now allows up to 1360px width, with a capped information column so
extra width goes to the image. Size presets now use a grid inside their fieldset
to address inflated controls on tab reveal without forcing a redraw or fixing
control heights. The owner confirmed both layout changes looked good. Help adds
a technical topic distinguishing denoising strength from LoRA weight, with
fixed-seed comparisons and creator-recommended settings. No inference behavior
changed; the full suite was not rerun during the UI follow-up at the owner's
request. The subsequent pre-commit `make check` passed with 405 Rust and 315 UI
tests; 32 native or environment-specific Rust tests were ignored.

## 2026-11-07 — DMS-063 image-to-image implementation in progress

The owner removed DMS-015 as a dependency of image-to-image work: first-release
readiness is a separate release milestone, not a technical prerequisite. This
does not change other release milestones.

The owner expanded the macOS/Metal first-release matrix to standard SD 1.5,
SDXL, and FLUX.1 models, using family-level compatibility rather than a
per-checkpoint SHA allowlist. Source selection, worker/native plumbing, Gallery
metadata and re-runs, compatibility reporting, Help, and automated coverage
are implemented. Representative native app-path tests passed for all three
families, each exercising 0.25 and 0.75 strength plus a text-only baseline.
The fixed portrait fixture's source luma SSIM values (0.25 / 0.75) were
0.625875 / 0.381625 for SD 1.5, 0.591733 / 0.216905 for SDXL, and
0.551312 / 0.252807 for FLUX.1 Schnell. These are selected-fixture measurements,
not quality scores or guarantees for other images/checkpoints. The owner
reports a few generations appeared to work, though some looked poor; the
complete desktop walkthrough remains pending. Help now explains denoising
strength and SSIM. The initial desktop attempt also exposed a Gallery index
reader error for valid v3 image-to-image metadata; the reader now accepts those
records directly, with regression coverage for list and sync operations. After
the owner confirmed Gallery loads, its right-side details were updated to show
reference use and strength, while the View larger dialog's info area shows a
preview of the retained local source when available. Model and Reference image
now flow in the existing responsive facts grid; Prompt remains full-width.
Gallery re-runs prefill Create once options are available, with saved-settings
checks inline and independent loading/validation in the source area. Missing or
broken sources keep their selection and strength visible and disable Generate
until explicitly replaced or removed. Late checks preserve edits; enqueue still
revalidates the retained source. Source read/hash/decode now runs off the Tauri
command thread, rather than holding up the entire form. No measured speedup or
dominant timing cause is claimed. The owner confirmed this native follow-up
walkthrough passed; the complete three-family desktop walkthrough remains pending.
The next owner-requested compact Create follow-up moves PNG guidance into the
shared info overlay, replaces the removal row with an accessible top-right X,
and caps only the right-side source preview at 200px without distorting it.
The model descriptor now reads Model family using the recognized architecture
label; actual generation settings/metadata are unchanged. Coverage and Help
were updated without rerunning suites during the follow-up, at the owner's
request. Individual compact-control checklist steps were not separately reported.
The screenshot-led refinement reveals source removal only on hover or keyboard
focus (always on non-hover devices) and sizes PNG guidance against the panel,
up to 300px, instead of its narrow legend. Tests were not run during the
follow-up, at the owner's request. The owner responded "lgtm" to the refinement.
At the subsequent commit request, `make check` passed with 398 Rust and 307 UI
tests; 29 native or environment-specific Rust tests were ignored.
The generated PNG remains unchanged. The family decision is in
[`ADR-034`](decisions/0034-family-gated-image-to-image.md), and the matrix,
validation results, and limits are documented in
[`docs/issues.md`](issues.md#dms-063--p3--in-progress-implementation-native-owner-walkthrough-pending--image-to-image-generation).

## 2026-11-06 — Close DMS-020 and DMS-077

The owner closed DMS-077 after confirming the download ordering and
cancellation UI. Further throughput investigation was declined; the cause
of the slow transfer, including whether it is API-key-specific, remains
unknown and no speed fix is claimed.

The owner closed DMS-020 on the existing bounded native evidence and approved
including optional SafeTensors LoRAs in the first-release boundary. The owner
approved the LoRA UX and confirmed both example setups worked, but a complete
desktop walkthrough and its individual steps were not separately reported.
The tested macOS M3 Max/Metal pairs do not establish general adapter or
platform compatibility. GGUF adapters, Hugging Face LoRA discovery, custom
VAE overrides, and additional platform validation remain outside this
closeout.

## 2026-11-06 — DMS-077 stable download rows and cancelled-job removal

Progress events previously moved the updated job to the top while polling
restored registry order, producing visible row swapping. Jobs now merge in
place, and delayed listings or cancel/retry/enqueue replies cannot overwrite
intervening updates. Cancelled jobs disappear after cleanup rather than
remaining as Retry rows; failed and interrupted jobs remain retryable.
Persisted records and the transfer backend are unchanged.

Offline Help and the native runbook describe the revised behavior. The owner
approved the earlier UI, then an additional polling-race fix was added to
prevent a late action response overriding a newer snapshot when an event is
missed. The full pre-commit gate passed, and the owner confirmed the native
recheck passed on 2026-11-06.

The active transfer measured about 0.09 MiB/s over six seconds. A direct,
unauthenticated 256 KiB CivitAI range probe also measured about 0.10 MiB/s
overall, including request latency. This is not a controlled throughput
comparison and does not identify a source/network/client cause or claim a
download-speed improvement.

## 2026-11-06 — DMS-020 Advanced placement and narrowed scope

LoRA controls are now in Create's Advanced section to keep the default view
simple. Advanced opens when adapters are preselected by a setup or re-run;
blocked selections retain a visible action to reopen their controls. The owner
confirmed the earlier immediate-selection and eight-adapter picker behavior.
Follow-up UI fixes keep Models within the window with independently scrolling
panes, add spacing before Negative prompt, and restore the LoRA box's top border
after its info icon. The owner approved the visual fixes on 2026-11-06; the
final native desktop walkthrough remains pending.

The owner narrowed DMS-020 to LoRA work and accepted the existing bounded
style comparisons, with the creator-recommended Anything V4.5 and OrangeMix VAE
combination still unverified. Shivam confirmed test ownership for the tested
macOS M3 Max/Metal scope. Future editing and platform prioritization are
outside this ticket; the first-release boundary remains unchanged until
validation is complete.

## 2026-11-06 — DMS-020 immediate LoRA selection; DMS-076 VAE backlog

Selecting a LoRA in Create now adds its weight row immediately and resets the
dropdown; the separate + button is removed because it was easy to mistake a
pending selection for an added adapter. Existing compatibility restrictions,
duplicate prevention, weights, and removal remain unchanged. The dropdown
disables at eight adapters and re-enables after removal. Offline Help and the
manual runbook describe the selection-only flow. Owner manual verification
is pending; the full suite is not repeated at the owner's request.

DMS-076 records custom VAE overrides for SD 1.5 and SDXL as P3 backlog work.
No VAE runtime or UI support is implemented.

## 2026-11-06 — DMS-020 expected-style investigation and recipe follow-up

The owner approved committing the LoRA integration and compact UX in
`39761e9`, while keeping output-quality investigation open. Six controlled
native-worker outputs show visible line-art changes for Anime Lineart v3 on
SD 1.5 and Counterfeit V2.5, and a clear pixel-art effect for Pixel Art XL
v1.1 on SDXL base. All use already-downloaded files; no live registry data
was modified. The creator guidance and saved owner prompts/checkpoints differ,
but these comparisons do not isolate every cause or establish broad support.
Exact requests, observations, and limitations are in the
[research report](research/dms-020-lora-feasibility.md#expected-style-investigation-after-owner-ux-approval).

The owner chose actual setup/recipe enhancement rather than Gallery-only
examples and approved the plan. Recipes can now declare up to eight pinned
Hugging Face SafeTensors LoRA dependencies with default weights (-2 to 2) and
up to four optional sample prompts. Two experimental bundled setups were
added: **SD 1.5 Stickers** (Stickers Redmond) and **SDXL Pixel Art** (Pixel
Art XL v1.1, CFG 8). Setup details list the included LoRA; downloading a
setup fetches and checksums its adapter; readiness requires it. Clicking a
sample prompt opens Create with the setup, prompt, negative prompt, and
default LoRA prefilled, without generating. Switching models swaps untouched
setup defaults in or out and keeps user-edited selections. LoRA setups are
excluded from file-family detection rules.

**Why**: Creator-recommended trigger words and base models can affect results;
a matching family alone does not guarantee the desired style. Ignored native
app-path tests generated each setup's first
sample prompt (seed 42) with and without its LoRA: mean absolute pixel
differences 77.4 (stickers) and 26.8 (pixel art), with visible die-cut sticker
and pixel-grid styling. The owner confirmed both setups passed manual testing;
individual steps were not reported. One seed per automated test is not a
quality or universal compatibility claim. The first-release boundary remains
unchanged.

## 2026-11-06 — DMS-020 LoRA integration in progress

**What changed**: Implemented local and separate CivitAI SafeTensors LoRA
discovery/import, up to eight weighted selections, explicit unknown-family
confirmation and source-bound re-run checks, adapter-aware worker capability negotiation,
a required-application patch on a build-time runtime copy, and v2 portable
Gallery metadata with a legacy-safe SQLite companion record. Schema v15 needs
a pre-upgrade backup for rollback. Offline Help, the worker and resolver
contracts, and [ADR-033](decisions/0033-lora-integration.md) describe the
boundaries.

**Why**: The owner approved LoRAs ahead of the deferred DMS-015 work; older
worker and Gallery readers must not silently discard an adapter selection.

**What was rejected**: Upstream automatic application for these Metal pairs
and silently omitting unavailable or unapplied adapters.

**Status**: Native app-path effect tests for the three exact feasibility pairs,
live CivitAI downloads, and an eight-distinct-adapter stack pass on the macOS
M3 Max. A failure/recovery test also passed after correcting upstream
unused-tensor diagnostics that corrupted the worker protocol. These tests do
not exercise Tauri IPC or React. The pre-commit macOS `make check` passed
(382 Rust, 270 UI, 26 ignored Rust). The owner approved the native UX and
requested a follow-up investigation into weak advertised-style effects,
including `animeoutlineV4_16` on SD 1.5. The
first-release boundary is unchanged, and support claims still require validation,
LoRA-specific test-owner capacity, and human confirmation.

**What's next**: Investigate expected-style quality and reproducible LoRA
examples; confirm remaining validation and capacity before changing the
first-release boundary.

**Owner feedback (same day)**: Create now adds LoRAs from a dropdown with a
separate **Add** button instead of a checkbox list; added adapters become rows
with a weight and **Remove**, leave the dropdown, and Add stops at eight.
Mismatched or missing adapters are greyed out and listed last. My models →
Files now lists newest-added first; other lists keep their order. Adapter
order is not exposed because runtime deltas are additive. Hugging Face LoRA
discovery is tracked in DMS-075; vendor-neutral search labels are implemented.

**Compact-picker follow-up**: Moved compatibility and weight guidance into
a hover/focus/click info overlay linked to the offline LoRA topic. Dropdown
entries now show names only; Add/Remove use +/X icons and weight inputs keep
accessible labels without visible label text. Long names truncate with
full-name hover text. Unsupported recorded adapters have greyed names and
disabled weights, enabled removal, full-row warnings, and entry separators.
Full-suite testing was initially omitted for this UX-only follow-up; the
pre-commit gate subsequently passed, and the owner approved the native UX.

**Re-run follow-up**: Removed the Create checkbox for confirming recorded-LoRA
changes on re-runs (Help notes that changed LoRAs change results), and renamed
the Models "Search for" option to the vendor-neutral **LoRAs**.

## 2026-11-06 — DMS-020 LoRA feasibility

**What changed**: Recorded pinned sources, verified hashes, licenses and
caveats, a macOS M3 Max/Metal test matrix, numeric image-effect checks, and
proposed product exit criteria for one SD 1.5, SDXL, and FLUX.1 Schnell LoRA
pair. Forced runtime application generated nonblank images with measurable
effects for all three at weight `1.0` and both endpoints of the owner's chosen
`-2.0` to `2.0` range. Default automatic application aborted for the tested
SD 1.5 and SDXL pairs. An eight-entry SD 1.5 probe used aliases of one adapter,
not eight different adapters. The owner selected SafeTensors-only adapters
initially and required explicit confirmation before replacement or removal
of missing or changed adapters on Gallery re-runs. The owner selected default
visibility and a first-release boundary update after validation. See the
[feasibility report](research/dms-020-lora-feasibility.md).

**Why**: The owner selected LoRA first and approved investigation ahead of
the deferred DMS-015 release work. Real runtime evidence and measurable gates
are required before choosing a product integration.

**At the end of the feasibility investigation**: No app code, CivitAI behavior, release boundary, or
support claim changed. CivitAI LoRA downloads, eight distinct adapters, worker
state isolation, and the native app path remain unverified. Confirm
LoRA-specific test-owner capacity and obtain separate owner approval for the
implementation plan and proceeding ahead of DMS-015. The owner subsequently
approved that plan; see the integration entry above.

## 2026-11-05 — DMS-067 Gallery filters, sorting, and SQLite inventory

**What changed**: Replaced the proposed collapsed NSFW section with a
theme-matched toolbar: Include NSFW, multi-model checkboxes with Clear all,
date/model/NSFW sorting, and explicit direction buttons. Filters/sorting apply
before 48-image pagination; counts, Reset filters, and no-matches states are
explicit. Include NSFW initially follows the inverse of the blur preference,
then preserves the user's independent choice through tab navigation. Existing
image ratings, selected details, zoom, re-run, and confirmed deletion remain.

The existing SQLite registry now has a schema-v14 image index and a filename
save/delete journal. Records contain filenames and typed metadata, never image
bytes; all PNG generation/interoperability chunks remain embedded and new
outputs continue writing them. Existing outputs are imported once; routine
listings and later launches use SQLite. App-managed outputs update the index,
interrupted changes recover only named files, and Sync folder explicitly
reconciles external edits/additions/deletions transactionally. Added migration,
recovery, metadata-preservation, UI/contract/Help coverage and
[ADR-032](decisions/0032-sqlite-gallery-index.md).

**Why**: Owner direction favored intuitive browsing controls over hidden
groups, and a database inventory over repeated folder/header scans. The model
dropdown is constrained to its results pane so it remains usable at the
native minimum width.
The owner approved the remaining native behavior and requested a layout-only
follow-up. The two-row revision was rejected in favor of a compact row with
non-wrapping control labels; narrow panes wrap complete controls. The model
popup now anchors beneath its own button and adjusts horizontally to stay
inside the pane, including after selection or window resizing. Focused Gallery
regressions and selected-model layout checks passed. The owner approved native
macOS Gallery behavior and the final correction on 2026-11-06; individual
walkthrough steps were not reported.

**Rejected / next**: No classifier, collapsed group, hidden double-selection
sort gesture, image BLOB storage, PNG metadata removal, filesystem watcher,
thumbnail cache, or persistent filter preference. SQL-side pagination and
generation-job history are outside this change. Windows/Linux are unverified.

## 2026-11-05 — DMS-074 Windows Vulkan feasibility

**What changed**: Recorded native Windows SD 1.5 Vulkan generation on an
NVIDIA RTX A1000 and Intel Iris Xe, matched NVIDIA CUDA CLI/FFI comparisons,
output-quality metrics, sampled memory and timings, progress, cancellation,
and worker-crash evidence. Added the evidence and rerun steps to the research
report and manual runbook. No product backend, build, packaging, ADR, or Help
behavior changed.

**Why**: Determine whether the pinned upstream Vulkan backend merits a
separate, bounded product evaluation without inferring support from API
availability or one device.

**Not changed / next**: AMD was unavailable; disk-cold model loading and
per-operator CPU fallback were not conclusively measured. Only SD 1.5 on the
tested NVIDIA and Intel devices is evidenced. Keep Windows CUDA and macOS
Metal unchanged. A DMS-075 integration/packaging evaluation and any support
claims require separate owner approval; proposed gates are recorded but are
not approved commitments.

## 2026-11-05 — DMS-030 Windows release as a zip

**What changed**: Windows `make bundle` now builds `dmstudio.exe` without an
installer and publishes `DMStudio-windows-x64.zip`: a `DMStudio` folder with
the exe and the staged worker, bridge, CUDA DLLs, and licenses beside it.
`install.ps1` extracts it to `%LOCALAPPDATA%\Programs\DM Studio` and adds a
Start menu shortcut. It checks for the executable and runtime files before
replacing an existing install, restoring the previous version if replacement
fails. The macOS deployment-target flag is no longer passed to the Windows
bridge build. Removed the unused NSIS configuration. Windows shell selection
preserves the developer prompt's MSVC linker precedence over Git's `link.exe`.
The inference worker and NVIDIA GPU probe now start without console windows
while retaining their captured output and diagnostics.

**Why**: The owner wants a zip, like macOS, instead of an NSIS installer.
Tauri resolves resources from the exe's folder on Windows, so resource lookup
needs no app change. Embedding the worker and DLLs inside the exe would need
runtime extraction code. The owner also reported console windows during
generation and model previews.

**Not changed / next**: Windows still needs WebView2 (bundled with Windows 11)
and must be built from a VS x64 developer prompt. The owner confirmed model
previews and SD 1.5 generation from the updated zip without console pop-ups.
The first GitHub release and real install/update checks remain pending.

## 2026-11-05 — DMS-069 local model bookmarks

**What changed**: Added accessible stars across catalog and My models
list/detail views, plus offline-capable Bookmarks. The existing per-user SQLite
registry stores model-page and setup identities with cached metadata.
Downloads automatically bookmark their source pages, with Downloaded badges
while known files remain available. Manual unstar choices survive restart
until a new download completes. Individual-file stars and Last saved row
labels were removed at owner request; header star/close controls now share
40-pixel hit targets and 20-pixel SVGs. Bookmarks are ordered newest first by
when they were starred. CivitAI example images are flagged as potentially NSFW
only when their rating is greater than 2. Schema v13 preserves existing model
bookmarks and converts only unambiguously linked legacy file bookmarks.
Mature CivitAI entries respect the existing visibility setting. Storage and
observation errors are surfaced without claiming a failed save succeeded.
Added offline Help, regression coverage, and [ADR-031](decisions/0031-local-model-bookmarks.md).

**Why**: Preserve useful model selections without downloading or requiring a
provider account, and avoid conflating similarly named or cross-provider models.
The owner preferred a star and the existing SQLite registry over a heart or a
separate store.

**Not changed / next**: A star does not certify availability or compatibility,
and removing it never deletes files. The applicable owner native macOS
walkthrough steps passed. Windows/Linux verification remains pending.

## 2026-11-05 — DMS-068 local catalog credentials

**What changed**: Hugging Face and CivitAI keys now live in separate rows in
the existing SQLite registry under the platform-resolved app-data directory.
The app-data directory is restricted to the current user on Unix. Settings and
offline Help disclose that disk storage is not Keychain-protected and that
existing keys must be entered again; the app neither reads nor deletes old
Keychain entries. Removed the keyring dependency and documented the decision
in ADR-030, superseding ADR-011's credential-storage requirement.

**Why**: Repeated OS credential prompts disrupted catalog use. The owner
approved local SQLite storage and re-entry instead of a Keychain import flow.

**Not changed / next**: Credentials are not encrypted; provider-specific
network restrictions remain unchanged. Automated Rust and UI tests pass.
`make check` and owner native macOS walkthrough passed 2026-11-05; Windows/Linux
verification remains pending.

## 2026-11-05 — DMS-069–074 feature-request backlog

**What changed**: Added six OPEN P2 tickets for local model bookmarks,
cross-session SQLite generation history, configurable storage with safe
relocation, combined filtering/sorting/semantic model search,
Featured/Recents/Recommended model sub-tabs, and Windows Vulkan feasibility.
Synchronized requirements and agent status and linked related existing work.

**Why**: Capture the owner's requests as independently actionable scopes with
acceptance criteria and dependencies. File-backed Gallery already persists
outputs but is not durable Create job/session history. DMS-045 displays storage
space but does not move data. Vulkan was previously mentioned as a future
alternative, not tracked in a dedicated ticket.

**Not changed / next**: No feature implementation, database migration, backend
selection, or release-scope change. Approve file-level implementation plans and
open behavior/design choices when each ticket is picked up; Vulkan begins as
research, with native Windows and cross-vendor evidence required before support
claims or a separate integration decision.

## 2026-11-04 — DMS-065 CivitAI examples and shared image viewer

**What changed**: Added selected-version CivitAI example images with bounded
metadata, image-level rating and thumbnail blur, and a shared accessible
image-detail dialog for catalog examples, Create outputs, and Gallery images.
Remote examples prepare Create with the exact ready checkpoint when available,
otherwise the first ready local model with explicit substitution/default
notices; the user must review and explicitly generate.
Updated ADR-026, offline Help, the DMS-065 tracker, and native manual runbook.
Owner-requested revisions replace paging with a continuous horizontal image
strip, preserve images with explicit optional-metadata warnings and lossless
unsupported seeds, contain portrait/landscape images within the dialog, and
use an accessible X close control.
The approved follow-up portals the dialog outside background scroll panes,
locks/restores document scrolling, and contains metadata overscroll. Re-run
now copies compatible parameters independently, leaves missing text blank,
defaults unsupported controls with warnings, and uses random for unsupported
seeds while retaining the original source metadata. LoRAs are disclosed but
not applied. With no ready model, Create retains source parameters and editable
text with Generate disabled, then remaps when a model becomes ready.
Corrected the rating bound to include CivitAI's public bit 16 while excluding
Blocked bit 32.
The Create workspace follow-up moves session history left, preview center,
and controls right, bounded to the window with independently scrollable panes.
Generate stays in the controls footer. Three shape presets synchronize
custom Width/Height inputs; long preparation warnings collapse under Notes.
Tall live/output previews use a viewport-height cap and contain scaling,
retaining View larger for completed outputs only. A pinned + New Session
action resets the form and selected result while preserving history and
running jobs.
History selection now restores generation parameters as well as the preview.
Completed history items reuse Gallery's re-run checks; unfinished items keep
compatible recorded settings and disclose model/default substitutions.
Gallery and CivitAI re-run handoffs display the selected source image as a
visual reference until a new job, history selection, or New Session replaces
it. Async history checks cannot overwrite a newer preparation or reset.
The Create model selector preserves current parameters instead of restoring
defaults; incompatible values stay visible and must be corrected before
generation. Fixed guidance can be corrected when it conflicts with the newly
selected model, and unsupported sampler choices are labeled explicitly.

**Why**: Reuse one image-first viewer while preserving the distinction between
remote metadata and DM Studio generation records. The owner-approved
best-effort amendment supersedes initial strict local-model blocking; explicit
notices prevent silent substitution, and generation/download stay opt-in.
OmnigenXL's public examples use seeds beyond u32; rejecting these optional
values hid otherwise valid images. Unsupported values no longer block viewing
or preparation; local defaults are explained rather than silently substituted.
Autoplay, duplicate infinite-loop images, and seed clamping were not introduced.

**Limitations / next**: The earlier re-run follow-up full `make check` passed with 324 Rust and
172 UI tests (20 ignored). The live application client accepted all ten
OmnigenXL examples. Chromium checks verified wide/narrow image containment,
independent metadata scrolling, and horizontal strip scrolling. Follow-up
wheel checks at 1440×900 and 500×700 verified stationary background panes
while scrolling the dialog and restoration after closing. The owner confirmed
the native walkthrough and model-switch follow-up passed on 2026-11-05;
Windows/Linux verification remains pending. The final focused Create/App/Help
run passed 135 tests; the pre-commit hook runs the full gate. For the earlier
UI-only layout revision, the owner requested focused validation: 56 Create/Help
tests, TypeScript, changed-file lint/format, and actual-component Chromium
layout checks at 1600×1000 and 960×640 passed. Document height matched viewport
height, Generate stayed fixed during controls scrolling, and tall previews
stayed within 52% of viewport height. No unrelated Rust/full-suite reruns.

## 2026-11-04 — DMS-065–068 requested usability enhancements

**What changed**: Recorded four owner requests: CivitAI showcases plus a shared
image-detail/re-run overlay and Create/Gallery zoom actions; parameter
preservation during Create model switches; a collapsed NSFW Gallery section;
and disk-backed catalog keys. Added matching requirements and issue tracking.

**Why**: Group the related image-viewer requests into one consistent design
while keeping independent behavior and persistence changes separately scoped.
Repeated keychain prompts are the owner's stated reason for requesting local
key storage.

**Limitations / next**: DMS-065 was subsequently implemented under the
approved plan above; native owner verification remains pending. DMS-066–068
remain open and require approved plans, including cross-family parameter
handling and an existing-key transition.

## 2026-11-04 — DMS-063/064 image-editing candidates

**What changed**: Added separate post-launch tickets for image-to-image
generation and mask-based inpainting, with inpainting depending on the shared
image-to-image foundation.

**Why**: The workflows have different user interfaces, model compatibility,
and validation needs, so each can be scoped and tracked independently.

**Limitations**: Neither workflow is implemented or validated. DMS-020 still
governs prioritization and the model/runtime/hardware scope for each.

## 2026-11-04 — DMS-030 releases and one-line install (`a20b9b2`)

**What changed**: Added a root `VERSION` file with `make version-sync` /
`version-check`, `make bundle` for self-contained macOS arm64 and Windows x64
bundles, a tag-on-version-bump workflow, a release workflow that publishes to
GitHub Releases, and `scripts/install.sh` / `scripts/install.ps1` for
one-line install and update. ADR-029 records the decision.

**Why**: The owner chose a simple open-source flow: unsigned GitHub Releases,
an explicitly controlled version file, and no first-run downloads. Windows
bundles the CUDA runtime, cuBLAS, and cuBLASLt because the NVIDIA driver alone
does not provide them.

**Limitations**: Unsigned (Gatekeeper/SmartScreen apply to browser
downloads). The Windows bundle is several hundred MB, above NFR-2's target,
and needs an NVIDIA GPU. Linux and Intel Macs are not released. The release
workflow and Windows bundle have not run yet; the macOS bundle was built and
installed natively.

## 2026-11-04 — DMS-023 project governance (`32165e7`)

**What changed**: Kept the DM Studio name and MIT license; documented the
preliminary name-availability findings, best-effort support boundary, issue
triage, pinned-runtime support scope, and private vulnerability-reporting
instructions.

**Why**: The owner does not plan a standalone public launch or custom domain;
the project may be open source and use GitHub Pages. No backup maintainers or
response-time guarantees are currently available.

**Limitations**: `dmstudio.com` is registered and the `DMStudio` GitHub
organization exists. The exact npm lookup was not found, crates.io lookup was
blocked, and public trademark searches did not establish legal clearance.
GitHub private vulnerability reporting must be enabled for the hosted
repository before it can be used; no alternate security email or SLA is
configured.

## 2026-11-04 — DMS-062 native verification complete

**What changed**: Recorded the owner's native macOS verification of the
batched-CFG build and completed DMS-062's remaining acceptance item.

**Why**: The owner confirmed the build "seems fine." The performance
investigation and fix are complete for this ticket.

**Limitations**: The post-fix gap versus ComfyUI remains, and profiling did
not identify an individual slow kernel. This is documented as follow-up
work, not as a claim of performance parity. Documentation closeout commit is
pending.

## 2026-11-03 — DMS-062 post-fix performance research

**What changed**: Documented the warm post-batched-CFG worker/ComfyUI
comparison, the owner's three Metal traces, observed graph and precision
differences, preview and convolution controls, and the debug-versus-release
build evidence. No product behavior changed.

**Why**: The owner still observed approximately 17–18 s versus 10–11 s.
The recorded GPU compute intervals reproduce a substantial gap, while the
Rust desktop/worker were debug binaries and the measured native inference
bridge was already built with Release `-O3`.

**Limitations**: Timing boundaries and sample counts differ; the traces do
not prove workload identity or GPU utilization. Instruments rejected a
counter profile and produced no shader samples, so individual kernel
causes remain unknown. No controlled debug/release worker comparison has
been run. The owner paused further profiling for a later session and
subsequently verified the batched-CFG build on native macOS. See the
[research report](research/dms-062-generation-speed.md#post-fix-comparison-the-remaining-gap).

## 2026-11-03 — DMS-062 batched CFG on Metal (owner verified 2026-11-04)

**What changed**: `make native` applies `patches/ggml/0001-metal-group-norm-batch.patch` to a
ggml copy in `target/native/ggml-src`, leaving the submodule clean
(fixes Metal `GROUP_NORM` ignoring the batch dimension, upstream #2149) and the
bridge enables batched CFG on Metal. CUDA keeps it off. The execution policy
now reads `batched-cfg-metal`. `make native` disables sccache for ggml and
rebuilds embedded Metal kernels, because a cached build kept the unpatched
kernel.

**Why**: Running the prompt and negative prompt as one batch cuts about 6 s of
SD 1.5 sampling at 30 steps (about 20 s to 14 s) with byte-identical images.

**Rejected**: Enabling it on CUDA before Windows verification.

**Verification**: `make check` passed (319 Rust tests, 20 ignored; 143 UI
tests). Patched-bridge native smoke tests pass; batched and unbatched outputs
are byte-identical for the same seed.

## 2026-11-03 — DMS-062 SD 1.5 speed investigation (owner-verified, review pending)

**What changed**: Added test-only native worker stage and reuse profiling,
timing-integrity regressions, and a desktop-core metadata-bearing PNG-save
measurement. Documented a controlled ComfyUI backend/API comparison,
reproducible workload, timing boundaries, and measured limitations.

**Why**: The owner's approximately 22 s versus 12 s report did not establish
matching model bytes, runtime settings, warm state, or timing boundaries.
On the M3 Max the measured warm medians were 21.514 s for the worker and
9.337 s for ComfyUI's backend/API; the largest stage difference was
sampling, with a smaller decode difference.

**Rejected**: A user-facing toggle or a change to flash attention or batched
CFG. ComfyUI's CFG-splitting experiment does not establish the effect of
batching in the pinned native runtime. An upstream runtime patch and a
dependency-patching system are deferred because no patch is justified by
these measurements.

**Verification**: The macOS `make check` passed with 319 Rust and 143 UI tests
(19 ignored tests). The native tests, paired cold-load components, repeated
comparison, and measurement limits are documented in the
[research report](research/dms-062-generation-speed.md). The owner native
walkthrough passed on 2026-11-03: the owner repeated the worker profile and
confirmed two matching nonblank desktop images with previews; the agent ran
the PNG-save check on that worker output. No production generation behavior
or metadata changed.

---

## 2026-11-02 — DMS-061 owner-requested usability follow-ups (complete)

**What changed**: Available entries under a setup's **Required files** open the
matching file in My models; missing or unavailable entries stay informational.
Gallery prefers the exact recorded component set, but can offer the first ready
replacement with an explicit warning. Create re-checks availability and shows
the warning before generation. The saved prompt and seed are retained;
compatible settings are reused, otherwise replacement defaults are explained.
An unsupported negative prompt is cleared with an explanation. Invalid
essential metadata or no ready model still blocks re-run.

**Why**: The owner requested direct access to setup files and a useful,
transparent alternative when the original model is unavailable. This amends
the previous no-substitution policy ([ADR-028](decisions/0028-gallery-rerun-fallback.md)).

**Rejected**: Silent substitution, mixing recorded and replacement components,
automatically queueing the image, and discarding compatible settings.

**Verification**: Backend and simulated-IPC desktop regressions cover the new
paths. The combined macOS `make check` passed with 313 Rust and 143 UI tests
(16 ignored integration tests). The owner confirmed the combined native macOS
walkthrough passed. Windows/Linux verification remains pending. Model
availability is re-checked on entering Create, but enqueue does not atomically
bind the checked component identity.

---

## 2026-11-02 — DMS-061 generation queue ordering (complete)

**What changed**: Queue changes enqueue observer snapshots under the state lock
and dispatch them in order on a separate thread. Each generation job carries
an `updateSequence` in app IPC responses and events. Create subscribes before
listing jobs and accepts only newer snapshots, including when a command or list
response arrives after an event. Invalid queue events and subscription failures
are surfaced with a retry. A slow observer no longer blocks queue operations,
although pending notifications accumulate in memory. The new field is
required by this frontend, so it must run with the matching desktop core; the
worker protocol and user-facing generation workflow are unchanged.

**Why**: Publishing after releasing the queue lock allowed a running, progress,
or cancellation event to overtake an earlier snapshot. Even with ordered
events, a delayed IPC response could replace a newer desktop state.

**Rejected**: Calling observers under the state lock, assuming IPC responses
always arrive before events, and dropping intermediate progress snapshots.
Offline Help is updated for the owner-requested usability follow-ups above.

**Verification**: The pre-fix `make check` reproduced all three deterministic
queue races. The combined macOS gate passes with 313 Rust and 143 UI tests,
with 16 integration tests ignored; 50 repetitions of the three forced
concurrency interleavings also pass. The owner confirmed the combined native
macOS walkthrough passed on 2026-11-02. Evidence is under
`tmp/dms061-validation-20261102/`. The desktop race tests use simulated IPC,
not the native webview. Windows/Linux verification remains pending.

---

## 2026-11-02 — DMS-052 deterministic flash attention

**What changed**: The native bridge requests flash attention `on` for each
model load instead of using the runtime's noisy auto-probe. Its original C
entry points retain their signatures and default to `on`; a new entry point
accepts the worker's developer-only `DMS_FLASH_ATTN=off` override. Invalid
values fail explicitly, and an older bridge produces rebuild/reinstall
guidance. The supervisor freezes the effective mode and binds measured fit
evidence to a mode-specific execution policy. The old profile is not
re-labeled as a new measurement. Help notes that runtime updates can change
fixed-seed results; the override itself is not recorded in PNG metadata.

**Why**: The load-time timing probe could select different kernels across
loads, affecting both speed and pixels. The runtime can still fall back when
a flash kernel is unsupported.

**Rejected**: A user-facing Settings toggle, batched CFG, pretending the old
measured profile was re-measured, and adding attention/timing metadata
(DMS-053 remains separate).

**Verification**: On the macOS M3 Max Metal baseline, two fresh default loads
produced byte-identical SD 1.5 images in 26.20 and 25.73 seconds; the `off`
run produced a nonblank, different image in 79.02 seconds. Neither mode logged
an auto-probe. The first attempt's `off` run exceeded the test's 180-second
deadline after 179.15 seconds of sampling; the test timeout was increased to
10 minutes and the retry passed. These individual times include model loading
and are not a controlled benchmark. DMS-028 worker parity and DMS-014 app-path
parity both passed all six SD 1.5 cases at SSIM 0.9583–0.9992 (threshold
0.90); wrong-seed controls scored 0.2300–0.8283. The worker suite took
257.08 seconds and the app-path suite 144.60 seconds.

The four SDXL app-path presets took 76.9, 75.4, 82.3, and 43.7 seconds;
FLUX.1 took 95.5, 75.4, 75.7, and 43.7 seconds. Both covered previews,
cancellation, and recovery, and their eight preset images were visually
inspected and passed saved-image luma checks. These are 8-bit output checks,
not inspection of intermediate floating-point NaNs; SDXL and FLUX.1 have no
calibrated SSIM references here. Evidence and the failed first attempt are in
`tmp/dms052-validation-20261102a/`, with generated images in the run-specific
`tmp/dms052-*-20261102b/` directories and
`tmp/dms052-native-attention/1793616647741128000-63532/`.
The first `make check` exposed an existing queue event-order race (DMS-061);
25 isolated repetitions and the full gate retry passed, without fixing that
race.

**Owner verification**: 2026-11-02, macOS. Re-running the `nsfw_v10`
comparison was faster (about 22 s) but still slower than StabilityMatrix
(about 12 s); the owner approved closure. Windows CUDA remains pending.

**What's next**: DMS-053 for generation metadata.

---

## 2026-11-02 — DMS-054–060 Help, gallery, catalog UX, and local diagnostics

**What changed**: Added a searchable offline Help reference with six left-hand
chapters and a right reading pane containing concept subsections; explicit locked
saved-credential inputs with Replace/Cancel; contain-fit square gallery cards;
source-based potentially-NSFW PNG metadata and default-on thumbnail blurring
with a separate persisted setting; sanitized rich catalog descriptions and compact
search cards; and selected-file-only incremental compatibility checks with
stale-version protection. Compatibility progress lives inside a fixed-width button.
Schema v8 retains positive CivitAI model-rating evidence by checksum, including
across file removal/re-import; reviewing a flagged CivitAI model refreshes this
evidence without downloading weights. Gallery can annotate existing outputs
without changing their PNG metadata. Schema v9 adds file-specific manual marks
and unmarks, exposed by a checkbox on saved results in Create and Gallery.
Explicit unmarks override source-based blur only for that image. No existing
PNG is rewritten; unknown or unmarked never means assessed safe.
Hugging Face cards are fetched separately at the selected revision with a
256 KiB limit. Details and descriptions/errors appear together, so late card
loading does not push files down after they appear. The shared rich renderer
formats Markdown and sanitized HTML, supports headings/lists/tables/code/links,
and bounds parsing to 256 Ki characters. HTTPS images load automatically at the
owner's request, without referrers or app catalog tokens. Active content, embedded
frames, unsafe URLs and credentials in URLs are blocked; image failures are
visible. Descriptions and Files now form one continuous document in the detail
pane, without a second vertical scroller or the redundant "About this model"
heading. Wide code/table content is contained locally rather than widening the
pane. Stable renderer identities preserve image nodes and failed-image state
across re-renders; supplied image dimensions reserve loading space. Missing
descriptions are omitted. Gallery short facts wrap in a compact grid, checksums
are collapsed under Technical details, and the NSFW control is one line.
The shared agent conventions require every ticket to assess and maintain the
in-app Help reference when relevant.

The desktop now uses `log` and `tauri-plugin-log` for deliberate local startup,
generation/download lifecycle, operation duration, and enum-only UI/error
events. Logs rotate at approximately 2 MiB with three retained rotations.
Settings → Advanced diagnostics displays the directory. Dependencies,
credentials, prompts, arbitrary errors/payloads, and full model paths are not
written to these logs. Worker stderr diagnostics remain separate and bounded.
See [ADR-027](decisions/0027-local-diagnostics-and-content-provenance.md).

**Why**: Owner-requested usability and debugging improvements, approved
2026-11-02. Native review exposed nested scrolling, image flicker, wasted
Gallery preview space, and overly granular Help navigation; the owner approved
these layout corrections. Independent requirements have separate DMS-054 through DMS-060
tickets in the in-repository tracker.

**Rejected**: Image-classifier downloads, prompt/name keyword heuristics,
claiming unrated images safe, model-level manual labels,
unselected-file checks, logging raw error stacks or IPC arguments, and telemetry.
The initial text-only/no-media description policy was superseded by the owner's
review and explicit approval of automatic images. The public CivitAI entry for
`nsfw_v10.safetensors` is not mature-flagged; this confirmed that source-only
labels cannot guarantee detection of nudity and motivated image-level controls.

**Verification**: The owner confirmed completing manual verification for
DMS-054–060 on native macOS on 2026-11-02. Windows/Linux verification remains
pending.

**What's next**: DMS-052 (generation speed) and DMS-053 (generation metadata)
remain separate follow-up tickets.

---

## 2026-11-02 — Native Windows regression validation

**What changed**: Recorded agent-run Windows coverage for the recent recipe,
SDXL, FLUX.1, catalog, and desktop changes. No product behavior changed.

**Why**: These changes had primarily been validated on macOS; Windows is a
separate native CUDA target.

**Verification**: On Windows 11 Enterprise build 26200 with an RTX A1000
Laptop GPU (4 GiB), the pinned Node 24.16.0 `make check` passed 288 Rust and
89 UI tests, with 16 ignored. `make native` rebuilt the CUDA bridge and worker.
The six SD 1.5 app-path parity cases passed (SSIM 0.9584–0.9988, threshold
0.90). SDXL and FLUX.1 each passed all four CUDA app-path presets, streamed
previews, cancellation, and recovery; the agent inspected all eight preset
images. An isolated native desktop check covered window chrome, startup,
minimum track size, setup defaults, theme and mature-setting persistence,
public search across both catalogs, and DreamShaper header compatibility.
Public live catalog tests, a credential-store round trip, full-size SD 1.5
checksum/registration, the WDDM counter test, and the 11 spike tests passed.
An initial WDDM attempt could not relink the worker while an SDXL test was
using it; the test passed when rerun after that worker exited.
Logs, screenshots, and verified model fixtures are retained under
`tmp\windows-validation-20261102\`; generation reports and images are in
`tmp\dms014-app-path\`, `tmp\dms039-app-path\`, and `tmp\dms040-app-path\`.

**Limits/next**: App-path generation bypasses Tauri IPC and React. The owner
Windows walkthrough, taskbar appearance and complete minimum-size layout, a
full CivitAI file download, and signed-in CivitAI coverage remain untested.
The CUDA fit studies and CUPTI tracing were not rerun; these results do not
establish a measured fit profile.

---

## 2026-11-02 — DMS-016 CivitAI search and downloads

**What changed**: CivitAI is now a connected catalog
([ADR-026](decisions/0026-civitai-catalog-integration.md)). A new
`CivitaiClient` in `dmstudio-data` searches checkpoints, reads model details,
and reads header byte ranges through the pinned
`/api/download/models/{version}?fileId={file}` URL. Its errors are specific to
CivitAI: sign-in, early access, not found, rate limit, and invalid data. One
search box now queries Hugging Face and CivitAI in parallel. Results are
interleaved in one list with source badges, and each catalog's failure is
reported separately. A new CivitAI detail pane shows the creator,
commercial-use permissions, the declared base model (a hint only), and a
version picker. It lists files with format, precision, size, and scan status,
plus header-only **Check compatibility**, confirmed multi-file queueing, and
**View on CivitAI**. Only scanned, checksummed `.safetensors`/`.gguf`
checkpoint files can be downloaded; other files show the reason. Queued jobs
(`civitai_file`, registry schema v7) re-read the model and refuse a removed,
renamed, re-hashed, or newly blocked file before downloading and SHA-256
verification. Settings → Connected catalogs gains a CivitAI API key (OS
credential store) and **Show models CivitAI marks as mature (NSFW)**, off by
default. While it is off, search asks CivitAI to exclude mature models, drops
any that remain, and detail, check, and download calls refuse flagged models.
No CivitAI preview images are shown. The downloader now binds each credential
to its own catalog host (Hugging Face → `huggingface.co`, CivitAI →
`civitai.com`, HTTPS only). An ignored live test measures CivitAI detection
coverage. On 30 models and 45 files, 13 were ready to generate, 3 SD 2.1
files were correctly reported as unsupported, and none was misclassified.
18 files needed sign-in and 11 were not downloadable; see the
[manual test](manual-testing.md#dms-016-civitai-search-and-downloads).

**Why**: Vision FR-1/FR-7 and Phase 4. Owner approved the plan on 2026-11-01
and chose to proceed before DMS-015.

**Rejected**: filtering on `nsfwLevel`, which rates showcase images and would
hide mainstream checkpoints such as DreamShaper; a source picker instead of a
merged list; sending the key as a `token` query parameter; showing preview
images; downloading pickle, `.sft`, VAE, or LoRA files.

**Owner verification**: 2026-11-02, "mostly seems fine". Slow SD 1.5
generation reported during review was traced to the runtime's flash-attention
probe (DMS-052); the owner also requested generation timings in metadata
(DMS-053).

**What's next**: DMS-052, then DMS-053. Signed-in CivitAI coverage needs an API
key; the later Windows public checks are recorded above. Other follow-ups
remain DMS-020 (LoRA), DMS-050, and DMS-051.

---

## 2026-11-01 — DMS-040 FLUX.1 schnell multi-file setup

**What changed**: Setups whose model is split across several files now work
end to end ([ADR-025](decisions/0025-multi-file-model-components.md)). The
worker protocol's `generate` command takes an optional `components` list of
`{slot, path}` (`diffusion_model`, `clip_l`, `t5xxl`, `vae`) instead of
`model_path`. The version stays `1.0`, and single-checkpoint requests are
unchanged. The native bridge adds `dms_sd_create_ex`, which takes a list of
`{slot, path}` pairs and maps slot names through one table to the runtime's
inputs, so a new kind of file is one row, not an ABI change. The worker keeps a
model resident only while the whole file set is unchanged. Recipes must name
each text encoder (`text_encoder: clip-l | t5-xxl`), declare at most one file
per slot, and not combine a checkpoint with other files. Which files a family
needs is family-card data: the new `required_components` list (FLUX.1:
diffusion model, CLIP-L, T5-XXL, VAE), so no family rule lives in code.
Setup readiness checks every component's checksum and file and names the
missing ones. Jobs carry `components`, saved images record each one by role,
the A1111 "Model hash" uses the diffusion model, and a Gallery re-run requires
the exact recorded set. A new bundled, experimental **FLUX.1 schnell** setup
(`recipes/flux-1-schnell.yaml`, revision 1) pins
`leejet/FLUX.1-schnell-gguf` `flux1-schnell-q8_0.gguf`,
`comfyanonymous/flux_text_encoders` `clip_l.safetensors` and
`t5xxl_fp16.safetensors`, and the FLUX VAE from `Comfy-Org/Z-Image-Turbo`.
That VAE is byte-identical to the gated Black Forest Labs copy. All four are
Apache-2.0, ungated, and about 23.2 GB in total. Its verified defaults are
1024×1024, 4 steps (1–8), guidance fixed at 1, `euler`/`normal`, and the
runtime's FLUX.1 flow shift; sizes range from 512 to 1536 pixels. The FLUX.1
family card moves to revision 2 with Square, Portrait, Landscape, and Draft
presets and its required components, and stays detection-only. Create shows guidance as fixed and disables
the negative prompt when a model's guidance is fixed at 1. Gallery lists each
component's checksum. Filed DMS-050 (recognized FLUX.1 files with companion
files) and DMS-051 (FLUX.1 speed).

**Why**: Owner priority (more model families). The owner chose FLUX.1
schnell Q8_0: permissive license, no gated download, near-full quality, and it
fits the 48 GB baseline.

**Rejected**: FLUX.1 dev (non-commercial, gated, needs a distilled-guidance
setting); the original bf16 schnell weights (gated, about 34 GB); Q4_0 (lower
quality); an fp8 T5; inferring text encoders from tensor headers; boxing
protocol fields to satisfy Clippy's large-variant lint (allowed with a comment
instead); a fixed-field bridge struct and a FLUX-specific completeness rule in
code (both replaced during owner review so new families are data plus additive
slots); a recipe schema v3 (recipes are bundled only); making FLUX.1 files
generate through the family card (DMS-050).

**Verification**: New protocol tests (multi-file round trip, unknown slots,
model-form validation), supervisor tests (components forwarded, invalid
forms rejected before starting a worker, measured workloads limited to
checkpoints), worker-binary tests (slot-to-path mapping, order-independent
resident model, missing component named by role), resolver tests (FLUX.1
composition, text-encoder kinds, family `required_components` validation and
completeness checks, the pinned GGUF header detected by the bundled recipe,
presets and fixed guidance), desktop-core tests (readiness per
component, job file resolution, multi-file requests and metadata, exact-set
re-run), a data-crate test (model identity), and UI tests (fixed guidance,
negative prompt skipped, component checksums). A new ignored native test
(`flux_app_path`) runs from empty app data on macOS Metal, reading the four
files in place. All four presets completed with previews through step 4 and
correct images: square 135 s (including about 40 s first load), portrait 96 s,
landscape 94 s, draft 51 s. The missing-component error, cancellation, and
recovery also passed. The worker's peak physical footprint, sampled with
`footprint(1)`, was about 23 GiB. After the owner-requested refactor the native test passed again with
identical images. `make check` passed with 265 Rust and 86 UI tests. The owner
tested it in the desktop app and approved it, noting that it is slow (filed
DMS-051, FLUX.1 speed). Windows CUDA was pending at this checkpoint; later
agent-run Windows app-path coverage is recorded above.

**What's next**: DMS-016 (CivitAI).

## 2026-11-01 — DMS-039 SDXL setup and family defaults

**What changed**: A bundled, experimental **Stable Diffusion XL** setup
(`recipes/stable-diffusion-xl.yaml`, revision 1). It pins
`stabilityai/stable-diffusion-xl-base-1.0` / `sd_xl_base_1.0.safetensors` by
commit, SHA-256, and size, with the `openrail++` license hint. Its verified
defaults are 1024×1024, 20 steps, CFG 7, `euler_a`/`normal`, and sizes range
from 512 to 1536 pixels. The SDXL family card moves to revision 2. It has the
same verified settings, Square/Portrait/Landscape presets (1024×1024,
832×1216, 1216×832), a 768×768 "Draft (lower quality)" preset the owner asked
for after review, and a 4-channel UNet requirement that excludes
inpainting variants. Recognized single-file SDXL checkpoints, such as
community fine-tunes, are now ready to generate. Both revisions are appended to
`recipes/index.lock.json`. There are no pipeline or UI code changes: the
existing single-checkpoint path and data-driven Create screen handle SDXL.
The Create result image is now centered horizontally (owner review).

**Why**: Owner priority (more model families, ahead of CivitAI). The owner
chose to include the family card so most SDXL-based community checkpoints
become usable, not only the base model.

**Rejected**: A separate fp16-fix VAE dependency. The runtime applies its
SDXL VAE convolution scale when no VAE is given, and native images were
correct; a VAE would need DMS-040's multi-file support. Also rejected: SDXL
refiner support, Turbo/Lightning-specific defaults, a measured fit profile
(ADR-018 advisory estimates already cover SDXL), and stable status (no parity
references yet).

**Verification**: New resolver tests check that the bundled setup and card
share settings, the real `sd_xl_base_1.0` header meets the UNet requirement,
and a 9-channel SDXL inpainting UNet is not ready. Desktop-core tests check
SDXL setup readiness with presets and size limits, and that SDXL files are
ready with family revision 2. The FLUX.1 checkpoint fixture now covers
"family not supported", and the recipe-lock tests use the FLUX.1 card as
their detection-only fixture. A new ignored native test (`sdxl_app_path`) runs
the app path from empty app data on macOS Metal. All four presets completed
with previews and correct images. On an idle GPU, `sd-cli` took about 61–67 s
at 1024×1024 and 39 s at 768×768, against about 14 s for SD 1.5 at 512×512.
That matches SDXL's larger UNet and pixel count; CPU-compatible noise costs
nothing, and flash attention would save about 8%. Cancellation mid-run and recovery
also passed. The peak worker footprint was about 7.6 GiB. Windows CUDA was
pending at this checkpoint; later agent-run Windows app-path coverage is
recorded above.

**What's next**: DMS-040 (FLUX.1 multi-file setup), then DMS-016 (CivitAI).

## 2026-11-01 — DMS-046 window chrome, app icon, and appearance

**What changed**: Pages no longer repeat their title, intro copy, or "Local
image studio"; each keeps one visually hidden heading. On macOS, a new
`tauri.macos.conf.json` uses an overlay title bar with a hidden native title,
and the app draws a centered, draggable "DM Studio" strip. Windows and Linux
keep native decorations. The window opens maximized with a 1200×800 restore
size and a 960×640 minimum. The app icon is now the tilted "D" brand mark,
regenerated for every size. Settings → Appearance offers System, Light, and
Dark. The choice is saved in the existing `UserSettings.colorScheme`, applied
to the interface and the native window, and cached to avoid a startup flash.
Settings is ordered Appearance → Connected catalogs → Device profile →
collapsed Advanced diagnostics. The Models and Gallery panels fill the window
height instead of stopping at a fixed cap. See
[ADR-024](decisions/0024-native-window-chrome-and-theme-choice.md).

**Why**: Owner request (DMS-046). macOS 26 left-aligns native titles, and
AppKit has no option to center them again. The stored theme preference had no
control in the interface.

**Rejected**: Frameless windows with custom controls on every OS; storing the
theme only in `localStorage`; adding an OS-detection plugin.

**Verification**: 6 new UI tests and 4 Rust window-configuration tests.
`make check` passed on macOS with 244 Rust and 83 UI tests. A browser check
with simulated IPC at 960×640 showed no horizontal overflow on any tab, and an
explicit Dark choice overrode a light OS. The owner approved the native macOS
result on 2026-11-01; Windows and Linux were pending at this checkpoint. Later
agent-run Windows checks are recorded above. In `npm run tauri dev` the Dock
shows the executable name `dmstudio`; the packaged app is named "DM Studio".

## 2026-11-01 — DMS-029 bundled recipes pinned by a recipe lock

**What changed**: The first release uses DMS-029's bundled option
([ADR-023](decisions/0023-bundled-recipes-and-recipe-lock.md)). The new
`recipes/index.lock.json` records every released recipe and family-card
revision with the SHA-256 of its YAML. It includes SD 1.5 recipe revisions
1–3, taken from git history. `dmstudio-resolver` gained `parse_recipe_lock`
and `check_bundled_data`, and `sha2` became a regular dependency. Two desktop
tests in `make check` apply the lock:

- The embedded data must match the lock and the worker's pinned runtime.
- Every YAML file under `recipes/` and `recipes/families/` must be embedded.

`recipe-format.md` documents the lock and the steps for changing a bundled
recipe. App behavior is unchanged.

**Why**: Recipe revisions were declared immutable, but nothing enforced it. A
bundled recipe could be edited in place, reverted, or left behind a runtime
update without any check failing. Recipes ship inside the signed app, so a
separate index signature adds nothing until recipes ship on their own, and no
hosting or signing keys exist yet.

**Rejected**: A signed-index verification library with nothing using it; full
remote updates with rollback UI and recipe import (Phase 7 work, DMS-019); a
startup check of compiled-in data; and a manual lock revision counter.

**Verification**: 12 new resolver tests cover a valid lock, tampered, stale,
rolled-back, resolver- and runtime-incompatible, unbundled, and duplicate data,
and strict lock parsing. Appending a comment to the SD 1.5 recipe made the
desktop gate fail with a clear message. `make check` passed on macOS with 240
Rust and 77 UI tests. The owner confirmed the manual test passed on
2026-11-01.

## 2026-11-01 — DMS-014 first image workflow validation

**What changed**: A new ignored native test, `app_path_parity` in the desktop
crate, runs the DMS-028 fixed-seed cases through the app's own path instead of
the bare worker. Starting from empty app data, it records the checkpoint as a
setup download does and checks that the setup becomes ready. It then queues
each case through Create's request handling, waits for the saved PNG, checks
its embedded metadata and gallery listing, and scores it against the ComfyUI
reference. To make that possible:

- `enqueue_generation`'s body is now `enqueue_job`.
- `GenerationState::new` takes a job observer instead of an `AppHandle`.
- The setup-download role/compatibility recording is now
  `record_setup_component`, with its own unit test.

App behavior is unchanged. `docs/manual-testing.md` gained a new-user
walkthrough covering discovery, import, fit, download, generation, gallery
re-run, and the failure and cancellation paths.

**Why**: DMS-028 validated the worker alone. Request validation, the queue,
PNG conversion, and metadata sit between the worker and the user, and each
earlier ticket was tested in isolation. DMS-014 confirms they connect.

**Rejected**: Driving the test through Tauri IPC or a browser (needs a running
app and window; the IPC layer is a thin wrapper), and repeating the
wrong-seed controls (DMS-028 already calibrated them).

**Verification**: On macOS Metal all six cases passed, with scores equal to
the DMS-028 worker-only scores to four decimals (0.9583–0.9992). This shows the
app path adds no drift. The owner reran the test with identical scores and
closed DMS-014 on that result on 2026-11-01; the new-user walkthrough was not
run. Windows CUDA was pending at this checkpoint; later agent-run Windows
app-path coverage is recorded above. Filed DMS-049: an imported copy of a
setup's pinned file doesn't satisfy the setup.

**Next**: DMS-015 first release readiness.

## 2026-11-01 — DMS-048 refresh gallery re-run availability

**What changed**: A selected image discards its previous re-run eligibility
when Gallery is left and checks again on return. Re-run stays disabled while
the new check is pending; failed checks are shown, and obsolete responses are
ignored. Selection and other detail state are preserved.

**Why**: The selected details stay mounted across workspace navigation, so the
old result previously remained enabled after model removal or blocked after
the same file was re-imported.

**Rejected**: Remounting the whole details pane on navigation, which would
discard unrelated state such as a pending deletion confirmation. The backend,
IPC contract, and model-matching rules are unchanged.

**Verification**: Regression tests failed before the fix and now pass for both
readiness transitions, pending checks, failures, out-of-order results, preserved
detail state, and application navigation. `make check` passed on native Windows
with pinned Node 24.16.0 (233 Rust and 77 UI tests; 12 ignored). An isolated
native Tauri check confirmed removal blocks and re-import enables the selected
image without reselection, then pre-filled Create without queueing. Re-import
was driven through IPC, not the native picker. Evidence is in
`tmp\windows-validation-20261101\desktop-dms048-20261101-112440\`. The owner
confirmed the native Windows manual test passed.

**Next**: Committed as `e97884d`.

## 2026-11-01 — Native Windows regression validation

**What changed**: Validated the recent recognized-file generation, gallery,
worker-crash diagnostics, and output-parity changes on the Windows target.
Recorded the selected-image re-run refresh defect as DMS-048; no product code
was changed.

**Why**: These commits had previously been validated on macOS but not on the
native Windows device.

**Verification**: On Windows 11 Enterprise build 26200.9711, RTX A1000 Laptop
GPU (4 GiB, driver 610.60), and CUDA 12.6, `make check` passed with pinned
Node 24.16.0 (233 Rust and 71 UI tests; 12 ignored). `make native`, three
separately enabled CUDA smoke tests, the public live Hub integration, and 50
repetitions of two crash tests passed. Six matched parity cases scored
0.9584–0.9988 against ComfyUI; all wrong-seed controls scored below 0.90. A
native desktop image matched the corresponding CUDA worker output pixel for
pixel. Isolated desktop checks covered generation and previews, PNG metadata,
same-seed re-run, restart persistence, legacy images, model removal, confirmed
image deletion, worker-crash retry, and missing-bridge guidance. The
selected-image re-run state did not refresh after model removal or re-import
(DMS-048); the backend reported the correct state and Create warned before
queueing. Closing and reopening details worked around it.

**Limits and evidence**: These were agent-driven native checks, not owner visual
approval. The recognized-file fixture has the same tensor weights as the
pinned checkpoint, with only JSON-header whitespace changed; it is not a
community fine-tune. Local imports used IPC rather than the native picker, and
no full community model download or file-manager reveal was exercised. Logs,
screenshots, and the approximately 4.27 GB fixture remain in ignored
`tmp\windows-validation-20261101\`; parity outputs are in
`tmp\dms028-parity\`.

**Next**: Address DMS-048 under the project's plan-and-approval workflow; owner
Windows visual verification remains pending.

## 2026-10-31 — DMS-028 fixed-seed output parity

**What changed**: The native bridge now creates contexts with
stable-diffusion.cpp's torch-CPU-compatible noise (`CPU_RNG`), so a seed starts
from the same noise as ComfyUI. `scripts/parity/generate_references.py`
(run with ComfyUI's own Python, ComfyUI imported as a library) renders six
fixed-seed SD 1.5 cases with matching initial and ancestral noise; the PNGs,
provenance, and image digests are committed in
`recipes/parity/stable-diffusion-1-5/`. `dmstudio-resolver` gained a
dependency-free luma SSIM, a strict parity manifest parser, and
`check_stable_parity`; a `make check` test refuses any bundled stable recipe
without a passing record for its revision, runtime, checkpoint, and defaults,
and verifies the committed reference digests. An ignored native test
regenerates every case through the worker with a wrong-seed control each. The
SD 1.5 recipe is revision 3 and `stable` (ADR-022).

**Why**: NFR-4 and DMS-014 require recipes to be validated against reference
outputs; "verified" defaults only proved that generation completes. Without
matched noise, correct images from two engines look unrelated.

**Rejected**: Keeping `CUDA_RNG` and porting Philox noise into the reference
script (AGPL-derived code, more tooling), CLIP-score or LPIPS comparisons, the
ComfyUI HTTP API (cannot supply the continuing ancestral noise), and storing
references outside the repository.

**Verification**: On the macOS Metal baseline, matched pairs scored
0.958–0.999 and wrong-seed controls 0.23–0.83 (threshold 0.90); three native
runs gave identical scores and ComfyUI reproduced its references bit for bit.
A mutated below-threshold score made the gate fail. `make check` passes
(225 Rust / 71 UI). Existing seeds now produce different images than before.
Windows CUDA parity is pending human verification.

**Next**: DMS-014 first end-to-end image workflow.

## 2026-10-31 — DMS-047 synchronize worker crash diagnostics

**What changed**: The supervisor terminates/reaps failed workers and waits
for stderr collection before formatting diagnostics. Collection is bounded
to one second, with explicit timeout/read/disconnection errors. A fixed-size
reader retains the last 32 KiB, including unterminated output, rather than
allocating an unbounded line. Stdout collection stops after its first error.
Broken pipes from immediately exited workers are reported as crashes.

**Why**: Linux CI exposed a race: stdout EOF reached the supervisor before
the detached stderr thread, so the queue's crash details omitted the worker's
final message. A gated collector regression reproduced this deterministically
on macOS before implementation.

**Rejected**: Sleeps in the fake worker, weaker assertions, CI retries, and
unbounded waits for diagnostic pipes. No protocol or dependency change.

**Verification**: `make check` passes on native macOS (212 Rust / 71 UI).
Four collector tests cover synchronization, bounded unterminated tails, read
errors, and a bounded wait; an integration test exercises immediate crash and
retry 20 times. Fifty repetitions of the crash-focused integration tests
passed, including 1,000 tail/retry cases. Logs are in ignored
`tmp/ci-worker-diagnostics/`. The owner confirmed native verification and all
CI checks passed for original commit `77c4dda` (rewritten equivalent `ca03daa`),
including the Linux, macOS, and Windows matrix. No native Windows-device
verification is claimed.

**Next**: DMS-028 output parity.

## 2026-10-31 — DMS-027 gallery with embedded metadata and re-run

**What changed**: Saved images now embed a versioned `dmstudio` iTXt JSON chunk
(schema `dmstudio.generation` v1: app version, creation time, job id, model
display name/architecture/checkpoint SHA-256, setup or family id and revision,
prompts, size, steps, CFG, sampler, scheduler, seed, and runtime
`stable-diffusion.cpp` pinned commit, backend, and bridge digest) and a
write-only Automatic1111-style `parameters` chunk. A new `dmstudio-data`
`gallery` module writes, reads, lists, and safely resolves/deletes outputs; job
specs gain `architecture`. New Tauri commands list, load, check re-run, reveal,
and delete (with `confirmed`) gallery images (capability `generation.gallery`).
A **Gallery** page shows saved images with selected-image details; **Re-run
with these settings** pre-fills Create with the recorded model, prompts,
settings, and seed. Re-run matches only by checksum and blocks or explains
missing models, out-of-range values, changed settings revisions or sources, and
different engine builds.

**Why**: FR-15 and DMS-027: images must record how they were made and be
repeatable after a restart, without silently substituting a different model.

**Rejected**: A registry table of outputs (migration and drift), a bridge or
protocol change for the runtime version, immediate re-run (owner chose
pre-fill), matching models by name or architecture, and OS Trash for deletion
(new dependency) ([ADR-021](decisions/0021-generation-metadata-and-gallery.md)).

**Verification**: `make check` passed (207 Rust / 71 UI). Tests cover metadata
round-trip with Unicode prompts, Latin-1/iTXt A1111 chunk choice, missing,
unsupported, malformed, and unreadable metadata, listing order and exclusions,
name/link safety, deletion, bridge digest caching, the runtime pin matching
verified bundled settings, every re-run outcome, and the Gallery, Create
pre-fill, and App flows. The owner reviewed it natively on 2026-10-31, requested a details-pane layout change (no title, floating close, image sized to fit without scrolling), and approved the result ("lgtm"); step-by-step runbook results were not reported. The revised pane was checked in a browser
with mocked IPC at 1440×860, 1280×800, 1100×700, and 760×700 with no pane
scrolling.

**Next**: DMS-028 output parity.

## 2026-10-31 — DMS-043 generate with recognized files via family defaults

**What changed**: Model-family settings cards (`recipes/families/`, schema 1)
now hold per-architecture defaults, ranges, resolution presets, detection
rules, and optional checkpoint requirements, validated by the recipe code and
verified-defaults rules. SD 1.5 is verified (identical to the recipe, enforced
by a test) and requires a 4-channel UNet input; SDXL and FLUX.1 cards are
detection only. The resolver adds a `checkpoint` role (UNet, text encoder, and
VAE in one file; `cond_stage_model.` is now a text-encoder prefix), records one
role-evidence tensor per role, detects with recipe and family rules together,
and exposes `file_usability`. The desktop applies that one rule to My models,
pre-download checks (same header reader for local and remote files), and
Create, which lists ready setups and then ready files by stable model id. Job
specs record the checksum and `settings {kind, id, revision}`. The worker
reports `model_load_failed`. Stale stored results are re-checked from headers
only; newly usable kept-in-place files are hashed once. Presets moved from Rust
to the family cards.

**Why**: Owner direction to reach the LM Studio experience without its
"downloads but cannot run" failure mode. Full checkpoints were previously
reported as role `unknown` and shown as "Not supported", so community
fine-tunes could never generate.

**Rejected**: Family cards as the only settings source (recipe schema change;
owner chose recipe settings for pinned setups), shipping unverified SDXL
defaults (owner chose detection only until DMS-039), treating UNet-only files
or inpainting/pix2pix variants as ready (owner chose a checkpoint requirement),
and re-detecting every file on every listing ([ADR-020](decisions/0020-model-family-settings-cards.md)).

**Verification**: `make check` passed (191 Rust / 58 UI). Tests reproduce the
DMS-009 held-out labels with the bundled family rules and classify real SD
1.5/SDXL checkpoint headers. Real Hub headers for Realistic Vision 5.1 fp16
classify as ready and its inpainting variant as unsupported. The native
load-failure test passed on macOS. The owner reviewed it natively with
Realistic Vision 5.1 and approved closure. Follow-ups: DMS-044 (read-only
settings view) and DMS-045 (disk space visibility).

## 2026-10-31 — Native Windows validation

**Verification**: On Windows 11 Enterprise build 26200 with an NVIDIA RTX
A1000 Laptop GPU (4 GiB, driver 610.60) and CUDA 12.6, `make check` passed
184 Rust and 52 UI tests. The pinned Windows CUDA bridge built with `make
native`; its second build was a no-op, and both native generation smoke tests
passed. The real Tauri development app generated a 512 × 512 image with
progress and previews, handled queued and running cancellation, recovered from
a test-owned worker crash with a same-seed retry, showed advisory estimates,
and blocked generation with an absent bridge override. Public Hub search and
header compatibility were also checked in the app.

The app's isolated storage was seeded through the component-store API with a
verified copy of the existing pinned checkpoint, rather than confirming a
download license. The separate credential-store, full-size verification,
WDDM counter, and live public Hub checks passed. Four expensive ignored CUDA
study/tracing checks, release packaging, and owner visual review were not run.
Logs and screenshots are retained under
`tmp/windows-validation-20261031-160027-255/`.

## 2026-10-31 — DMS-041 native runtime submodule and development bridge

**What changed**: The pinned stable-diffusion.cpp source is now a shallow git
submodule at `third_party/stable-diffusion.cpp`; the recorded commit is the
pin. `make native-source` initialises it with only `ggml`. `make native` also
builds the bridge into `target/native/bin/` (Metal on macOS, CUDA/Ninja on
Windows) and the debug worker. The worker `CMakeLists.txt` defaults to the
submodule and verifies, without fetching, that the checkout and its `ggml`
match the recorded pins. Debug desktop builds load the bridge from
`target/native/bin/` without `DMS_SD_BRIDGE`; the variable still overrides,
and release lookup is unchanged.

**Why**: The source and bridge lived in scratch `tmp/` folders, and plain
`npm run tauri dev` reported the engine as missing unless `DMS_SD_BRIDGE` was
set.

**Rejected**: A custom fetch script and pin file, CMake FetchContent, a
Cargo-built `-sys` crate (native GPU builds in every Rust build and CI), and a
build root outside `target/` ([ADR-019](decisions/0019-native-runtime-submodule-and-dev-build.md)).

**Consequence**: The first rebuilt macOS bridge (`032e184a…`) differs from the
measured DMS-026 bridge (`29422be8…`), so the optional measured section is
hidden with it; advisory estimates are unaffected (ADR-018).

**Verification**: `make check` passed (175 Rust / 52 UI) with four new
bridge-lookup unit tests; `make native` (about 1 minute) and both native smoke
tests passed on macOS; the CMake pin checks
rejected a wrong stable-diffusion.cpp commit, a missing source, and a wrong
`ggml` commit. The owner passed the native desktop test (plain `npm run tauri
dev` generated; an absent override showed the missing engine). Windows CUDA
verification was pending at that checkpoint; see the Windows validation above.

**Next**: DMS-027 gallery.

## 2026-10-31 — DMS-042 advisory fit estimates

**What changed**: A new resolver module estimates peak memory for any model
from its file sizes, architecture (SD 1.5 1.5 GiB/MP, SDXL 2.5, FLUX.1 and
unknown 3.0), image size, and a 0.75 GiB runtime allowance. It compares the
estimate with current unified memory (min of free memory and the Metal
working-set limit) or free discrete VRAM, with system RAM as slower overflow.
Labels are Likely fits (≤80%), Tight, Likely too large, or Can't estimate. A
batched `estimate_model_fit` command feeds setup, local-file, and Hugging Face
file details, search results that list sizes, and Create at the chosen size.
`GenerationModel` now reports architecture and combined file size. Measured
profiles appear only as optional "Measured on this device" evidence when an
exact profile applies.

**Why**: Owner direction. Exact measured profiles covered one model on one
machine and cost about 40 minutes per bridge rebuild; other users got nothing.
An LM Studio-style estimate for every model is more useful. The SD 1.5
reference estimates about 5.1 GiB against a 4.83 GiB measured peak.

**Rejected**: Keeping measured-only fit; blocking actions on estimates;
per-result Hub requests for file sizes; per-model calibration (deferred).

**Docs**: ADR-018 amends ADR-010. The vision's Phase 2 exit criteria and the
§13 OOM-rate gate are replaced by advisory-estimate criteria. DMS-015 is
updated, DMS-035 is now P3 optional evidence, and DMS-041 no longer implies
required re-measurement.

**Verification**: `make check` passed (170 Rust / 52 UI); the owner passed
the native manual test.

**Next**: DMS-027 gallery.

Also hardened a Create test that could click **Generate** before the
recipe defaults enabled it. The extra estimate render made that race visible.

## 2026-10-31 — Windows lock-contention and cross-platform build fixes

**What changed**: Listing partial downloads now treats Windows
`ERROR_LOCK_VIOLATION` (os error 33) as "download in progress", like
`WouldBlock` on macOS/Linux.

**Why**: Windows CI failed
`retained_partials_are_listed_after_reopen_and_deleted_under_the_writer_lock`;
on Windows, My models would fail to list partials while a transfer was active.
A cross-platform unit test now covers the contention check. Also fixed a
DMS-026 regression: `native_smoke.rs` imported `SamplingOptions` only on macOS
although two cross-platform ignored tests use it, breaking Linux and Windows
compilation. Verified on macOS; Linux and Windows CI must confirm.

## 2026-10-30 — DMS-026 generation UI

**What changed**: Create now generates images. The bundled SD 1.5 recipe is
revision 2 with parameter ranges and verified defaults (the pinned runtime's
own 512×512, 20 steps, CFG 7, Euler a, normal schedule). The worker protocol
gained optional negative prompt, CFG, sampler, scheduler, and preview fields
(still v1.0) and a `preview` event; the bridge gained `dms_sd_generate_ex`
with latent-projection previews. `dmstudio-worker` has an in-memory
single-active queue with cancel/retry and stable, actionable failure codes. The
desktop core exposes readiness, enqueue/cancel/retry/list, and PNG output and
preview images; Models shows **Ready to generate** with **Create with this
model**.

**Why**: DMS-026 acceptance (FR-11, FR-13, FR-14). The owner chose verified
runtime defaults in a new recipe revision, live previews, and re-measuring the
macOS reference profile within this ticket because the bridge digest changed.

**Measurement**: 36/36 calibration/verification jobs; the unchanged budget
rule moved the reference budget from 7 to 8 GiB; the frozen candidate passed a
separate 60/60 rated run with zero OOMs (max footprint 5,295,772,232 bytes).

**Rejected**: Unverified app-level defaults, leaving the bridge unchanged,
inline base64 preview frames, graceful in-process cancel, and persisting jobs
across restarts ([ADR-017](decisions/0017-generation-queue-and-previews.md)).
Holding the model-inventory lock for a whole job was dropped because it would
block download-cancel cleanup.

**Validation**: `make check` passed (157 Rust, 49 UI). Native smoke tests show
explicit defaults reproduce the runtime-default image byte for byte, that
overrides change output, and that 64×64 previews stream. Chromium checks with
simulated IPC covered the Create layout at 1360, 700, and 400 px with no
horizontal overflow (`tmp/dms026-ui/`). Windows CUDA was not rebuilt or run
at that checkpoint; see the Windows validation above.

**Closure**: The owner generated images natively with the `dms026` bridge and
approved the commit; cancellation, crash, missing-runtime, and fit checks were
not separately reported. Filed DMS-039 (SDXL setup), DMS-040 (FLUX.1
multi-file setup), and DMS-041 (move the native runtime dev build out of
`tmp/`).

**Next**: DMS-027 gallery.

## 2026-10-30 — DMS-038 closed

**What changed**: Closed DMS-038 after the owner reported "the manual tests
seems fine" for the native queue, layout, import pickers, compatibility checks,
cancellation, retry, and restart flow.

**Next**: DMS-026 generation UI, then DMS-027 gallery. Gaps left for later
tickets: clearing finished/failed jobs from Downloads, and using a recognized
user checkpoint with a setup.

## 2026-10-30 — DMS-038 on-demand compatibility checks

**What changed**: Hugging Face model details no longer check file headers
automatically. A **Check compatibility** button beside the Files heading runs
the header-only check (selected files first, up to 24) and becomes **Check
again** afterwards; selected unchecked files show a reminder to check.

**Why**: Owner feedback after native review of 992bdca preferred an explicit
action. **Rejected**: checking on **Add to queue**, because the warning would
arrive after the decision and slow confirmation.

## 2026-10-30 — DMS-038 Models UI revision and pre-download compatibility

**What changed**: The Models page is now one list/detail view. **My models** /
**Find a model** switch the left list; bundled setups, downloaded or imported
files, and Hugging Face results all open in the right-hand pane with a close
button (Back only on narrow windows). My models rows are grouped (Downloads,
Setups, Files) and aligned, completed downloads no longer appear twice, and each
file states whether DM Studio can use it and why. **Import files…** / **Import
folder…** open native pickers and ask whether to keep originals in place or copy
them only after selection. Hugging Face file rows show header-based
compatibility before download. Generation runtime details moved to Settings →
Advanced diagnostics. The active-cancel message now states that partial data
was deleted, matching store behavior.

**Why**: Owner review found the file-storage dropdown ineffective without a
drop, **Back to results** redundant, My models unstructured, the setup section
disconnected at the page bottom, the difference between setups and downloaded
files unclear, and runtime details confusing on the Models page.

**Rejected**: Trusting Hub tags for compatibility, blocking unsupported
downloads, granting the webview dialog permissions, and filing the header check
as a follow-up instead of doing it now (owner decision). See
[ADR-016](decisions/0016-download-queue-and-header-checks.md).

**Validation**: `make check` passed (37 UI tests; registry/desktop Rust suites
including range-read and remote-detection tests). The live Hub test confirmed
header-only detection matches full-file detection. Native verification pending.

## 2026-10-30 — DMS-038 download queue and My models (native verification pending)

**What changed**: Downloads now enter a registry-backed FIFO queue with one
active transfer, persisted progress/status, explicit cancellation, retry, and
startup recovery. Jobs active at shutdown become **Interrupted** and need an
explicit Retry; queued jobs remain queued and are processed after launch.
Retries re-evaluate recipe dependencies and accept only approved downloadable
components that are now verified cached. **My models** brings bundled setups,
registered imports, and download jobs together with progress, errors, Cancel,
and Retry; catalog search remains available during transfers.

**Why**: DMS-013 downloads blocked discovery until completion and did not retain
user-facing job state across app restarts.

**Validation**: `make check` passed with 36 UI tests and the registry/desktop
Rust test suites passing. The native manual runbook was added; owner
verification in the Tauri app remains pending, so DMS-038 stays open.

## 2026-10-30 — DMS-037 recorded (debug browser bridge)

**What changed**: Added P3 ticket DMS-037 for a debug-only, token-protected
HTTP/WebSocket bridge so Chrome DevTools MCP/Playwright agents can test the
real Rust core end to end.

**Why**: Tauri IPC exists only inside the native WKWebView, so the Vite URL in a
browser cannot reach the core.

**Rejected**: Migrating all IPC to HTTP—it would add a localhost attack surface
to release builds and still need Tauri for native actions. A public local API
remains DMS-018. **Next**: deferred by owner; DMS-038 remains next.

## 2026-10-30 — DMS-013 closed

**What changed**: Closed DMS-013 on the owner's instruction: "i dont like the UI
much, but lets commit and close it for now."

**Why/limits**: The functional ingestion scope and automated gates are complete.
The owner did not test local import (no local models) and did not report separate
native lifecycle checks. UI dissatisfaction is carried into DMS-038, the next
recommended ticket, together with download/library decoupling.

## 2026-10-30 — DMS-013 partial downloads and safe file removal

**What changed**: The file list now includes active and retained partials with
bytes, paths, and missing-metadata warnings, including staging files from earlier
versions. Confirmed **Delete partial download** removes retained bytes;
**Cancel and delete** requests writer cancellation and waits for observed cleanup.
Completed managed files have a deletion review listing affected library entries
and recipe setups; deletion clears shared associations and refreshes dependency
availability. Original imports only offer **Remove from list**, never source-file
deletion. Recipe downloads are also indexed into the visible file list. Shared
inventory/transfer locks, stale-review validation, and recoverable deletion
tombstones protect concurrent use and interrupted filesystem/registry updates
([ADR-015](decisions/0015-model-file-lifecycle.md)).

**Why**: Owner review found partial downloads invisible and both partial and
completed downloads impossible to remove. The owner approved this scoped
DMS-013 lifecycle repair.

**Rejected/limits**: No persistent job queue, parallel transfers, or async HTTP
rewrite. Cancellation checks surround blocking network reads and hashing;
an in-flight network operation must return before cancellation can clean up.
Final publication rejects late cancellation explicitly. DMS-038 still owns
decoupling discovery from downloads and the unified My models experience.

**Next/evidence**: `make check` passes 34 UI and 124 Rust tests. The real small
Hub download passes again. Chromium simulated-IPC interactions cover completion
regressions, confirmation/dismissal, marker reset, partial persistence/deletion,
active cancellation cleanup, error retention, and narrow layouts. Native owner
acceptance was not separately reported; see the closure entry above.

## 2026-10-30 — DMS-013 download completion and file locations

**What changed**: Downloaded and imported files now have a visible list outside
the import disclosure, including actual storage paths, detection status, and a
system-file-manager reveal action. Search file rows show **Downloaded** (or
**Available locally** for original files) and cannot be selected again when
matching checksum-registered bytes are present. Availability refreshes on app
focus and manually; missing or size-changed files are labeled and downloadable
again. Managed copies resolve to the store, not an original that may have moved.
Backend repeat downloads rehash and reuse stored content before any weight
transfer, retaining source provenance; corrupt stored content raises an explicit
error. File reveal accepts registered entries only and reports launch failures.
Download detection now retains the original format filename instead of using
the extensionless content hash; previously misclassified managed downloads are
re-inspected and corrected in the registry when the local list loads.

**Why**: Owner native review found that completed downloads were hidden, had no
discoverable location, and could be selected/downloaded again. This is a DMS-013
completion defect, not a feature deferred to the download-manager ticket.

**Limits/next**: Presence checks use file existence/type/size, not a full
multi-gigabyte hash on every list refresh; repeat backend requests still verify
SHA-256 before reuse. No queue, background transfer, or generation-ready claim
was added. DMS-038 retains that separate library/manager redesign. The full gate
passes with 31 UI and 115 Rust tests; Chromium fixture checks cover completion,
reload, reveal IPC/error, and missing-file recovery. Native Finder/import
verification remains pending. The owner reported other flows "mostly fine",
not a blanket sign-off; DMS-013 stays in progress.

## 2026-10-29 — DMS-013 catalog access and compact batch selection

**What changed**: Moved Hugging Face token status/save/replace/removal into
Settings → Connected catalogs. Gated model details link to Settings, preserving
the current search/selection and immediately reflecting saved/removed access.
Status IPC returns a boolean only, never a stored token. Compact checkbox-backed
file rows replace tall cards and individual Select buttons; selected rows are
highlighted and support multiple files. A single license confirmation lists
the selected count/total size; transfers run sequentially with per-file progress.
Failures stop the batch and preserve failed/unattempted selections, excluding
completed files from retry. Added a model-page link through Tauri's official
opener, with a Rust command restricted to validated Hugging Face repository IDs.

**Why**: Owner feedback identified misplaced global credentials, oversized
download options, redundant file-selection CTAs, and no path to the source page.

**Limits/next**: There is no concurrent/background queue, new catalog provider,
or broader model support. Browser fixtures cover batch failure/retry and Settings
state; native Keychain and actual system-browser launch remain owner checks.
The changes remain uncommitted and DMS-013 remains in progress.

## 2026-10-29 — DMS-013 discovery UX follow-up

**What changed**: Made provider-neutral model search the primary entry point,
with selectable results on the left and model files/download options in an
independently scrolling detail pane on the right. Narrow windows show one pane
at a time with an explicit return action and restored selection focus. Model
weight files appear before ancillary repository files. Local import is now a
collapsed **Import local models** action with clearer guidance; dropping files
opens it automatically. Search inputs opt out of autocomplete, autocorrect,
capitalization, and spellcheck. Download navigation is locked during transfer,
and stale detail requests cannot replace the current selection.

**Why**: Owner feedback identified a confusing top-level local-files section,
WebView text suggestions, and model inspection appearing below the result list.
The approved direction follows the reference's list/detail interaction rather
than creating separate provider search sections.

**Limits/next**: Hugging Face is the only connected source, identified in the
interface. Actual CivitAI integration remains DMS-016; no new catalog backend,
dependency, or compatibility claim is introduced. Native macOS inline
prediction behavior and owner acceptance of the revised layout remain pending.

## 2026-10-29 — DMS-013 model ingestion in progress

**What changed**: Added local file/folder inspection and optional managed-store
copies, bounded Hugging Face model search/detail inspection, secure
credential-backed downloads pinned to repository revision and SHA-256, explicit
license/download confirmation, progress reporting, resolver detection, and
registry persistence. Downloaded and local components use the existing
dependency-planning flow.

**Why**: DMS-013 is the next curated image-workflow ticket after the UI
foundation. It adds discovery and import without implying that catalog
metadata proves file compatibility or hardware fit.

A live Hub end-to-end test (ignored by default) found that model details read
the LFS checksum from the wrong field; it now reads `lfs.sha256`, matching the
Hub API.

**Limits/next**: The full `make check` gate passes. Owner native macOS
verification remains pending; DMS-013 stays in progress. Coverage is limited
to files with pinned revision/checksum metadata and the existing resolver
evidence, not all Hugging Face repositories or model architectures.

## 2026-10-29 — DMS-036 closed

**What changed**: The owner completed the remaining native DMS-036 runbook
review (cached file review, Settings, Create, theme switching, narrow windows,
keyboard focus, and relaunch persistence) and accepted the redesigned
experience. DMS-036 is marked done.

**Why**: Owner native acceptance was the final open criterion; the code,
regression tests, and future-screen guidance were already in place.

**Limits/next**: DMS-013 model ingestion is next and should apply the DMS-036
foundation and screen guidance.

## 2026-10-29 — DMS-036 model-specific fit placement

**What changed**: Moved the complete reference-fit report into the matching
model's detail view, including its evidence, limitations, and nested exact
workload disclosure. Settings now presents a device profile and hardware facts
without duplicating a recipe fit.

**Why**: The owner preferred fit information to answer the model-specific
question "will this model fit my device?" at the point where they inspect that
model. Device capabilities remain global and belong in Settings.

**Limits/next**: Fit remains explicitly tied to a reference workload and is
shown only for a matching recipe ID; unknown fit never blocks downloads. The
owner passed native review of this fit-placement change; overall DMS-036 visual
acceptance and review of other states remain pending.

## 2026-10-29 — DMS-036 model list/detail UX pass

**What changed**: Replaced the expandable model card with a compact model list
and explicit detail view with a return action. Required-file review now has an
independent show/hide control and a separate **Review again** refresh action.
Reference fit appears in model detail only when its recipe matches; device
hardware and full-width fit evidence are grouped in Settings.

**Why**: Owner feedback found that the first visual pass still had unclear
relationships between model and hardware content, no obvious way to leave the
expanded card, and a narrow view for long technical details. The revised
structure makes model selection, inspection, and file review distinct steps.

**Limits/next**: Download confirmation, progress phases, errors, and in-session
review state remain intact. No discovery, import, generation, or installer
functionality was added. UI tests pass; owner native interaction and visual
acceptance remain pending.

## 2026-10-29 — DMS-036 first desktop UI pass

**What changed**: Implemented the owner-approved React/CSS redesign: compact
icon-and-label navigation, page-specific headings, graphite/lavender semantic
tokens with system light/dark themes, model identity cards and a clear file
review action, a compact reference-fit card, and intentionally honest Create
and Settings states. Raw capabilities and hardware evidence move into
disclosures; runtime configuration status remains visible. Catalog loading,
empty, and retry states are explicit. Model review stays mounted across
navigation to preserve in-flight state.

**Why**: The native screenshots showed that diagnostics and oversized framing
dominated the actual tasks. Reorganizing hierarchy and actions addresses that
without inventing later features. License/source disclosure, explicit download
consent, verification/saving, registry persistence, and Unknown fit are retained.

**Rejected/limits**: No new UI library, dependency, downloaded font, competitor
asset, fake model imagery, or nonfunctional discovery/import/install controls.
Generation, queue, and gallery remain later tickets. Browser layout/interaction
checks use simulated Tauri responses and do not establish native integration.
The runbook, ADR-014, and feature-ticket guidance are updated. Owner native
review and final visual approval remain pending; DMS-036 is not closed.

## 2026-10-29 — DMS-036 native screenshot review

**What changed**: Reviewed the owner's native Models, Generate, and Settings
screenshots and added prioritized visual findings to the DMS-036 audit.

**Why**: The screenshots confirm that oversized framing, repeated diagnostic
content, and a global warning dominate the actual application. The problem
requires reorganizing task hierarchy and actions, not just changing colors.

**Limits/next**: Evidence covers the core-available/worker-unavailable state
only. Other runtime states and interactions remain pending. The next step is a
separately approved redesign plan for the existing screens; future discovery,
generation, and gallery functionality stays in its own tickets.

## 2026-10-29 — DMS-036 UI/UX audit started

**What changed**: Started the audit-only phase of DMS-036 and recorded initial
source-level UX findings and first-party competitor references in
[`docs/research/dms-036-ui-audit.md`](research/dms-036-ui-audit.md).

**Why**: The owner approved reviewing the existing experience and gathering
design options before choosing a direction or modifying UI code.

**Limits/next**: DMS-036 remains in progress. The browser preview cannot access
Tauri IPC, so its connection-error screenshot is not treated as representative
or retained as product evidence. The owner supplied screenshots of LM Studio,
Stability Matrix, and Zig-AI; they are retained under ignored `tmp/screenshots/`
and their release versions are not visible. The owner selected a hybrid
creative-first direction; ADR-014 and wireframes record it. A native DM Studio
app capture remains pending; the owner wants to review the actual app before
refining visual details, with a simple, elegant, intuitive, classy experience
as the qualitative goal. No UI code or component library has been selected.

## 2026-10-29 — DMS-036 UI/UX audit and design foundation queued

**What changed**: Added the owner-requested P1 ticket for a current-app audit,
competitor comparison, collaborative design exploration, approved mockups and
information architecture, a reusable design foundation, and a redesign of the
existing shell/screens. Comparison includes LM Studio, Zig-AI,
StabilityMatrix, Draw Things, DiffusionBee, and ComfyUI front ends.

**Why**: The current developer-oriented UI does not match the intended
approachable desktop experience. Establishing the design foundation before
model ingestion, generation, and gallery UI avoids extending that experience
and reworking those screens later.

**Limits/next**: DMS-036 is open and next to pick, ahead of DMS-013 and
DMS-026; DMS-027 follows DMS-026 using the same foundation. No design, UI
library, or implementation is selected by this ticket. Owner design approval
precedes implementation, and later tickets retain their functional scope.
This update changes planning documentation only.

## 2026-10-29 — DMS-012 verification progress and native-size regression

**What changed**: Download progress now distinguishes transfer, SHA-256
verification (with bytes checked), and saving. Listener setup errors restore
retry controls instead of leaving setup stuck. The dev profile optimizes only
the SHA-256 crate, preserving normal debug behavior elsewhere.

**Why**: The owner reached 3.97/3.97 GiB but still saw “Downloading…”.
A sample of the running native app confirmed CPU-bound, unoptimized software
SHA-256 verification. Restarting retained the full staging file and retried
verification, not a second transfer. Skipping verification was rejected.

**Verification**: The actual pinned 4,265,146,304-byte file verified and
registered in an isolated test store in 9.77 seconds; the original was preserved
and no network transfer occurred. Reopening the test registry preserved the
verified checkpoint association. Automated browser interaction with simulated
IPC exercised confirmation, transfer, verification, saving, and cached success;
this is not native-webview end-to-end coverage. Regression tests cover complete
retained transfers and listener setup failures. Evidence is retained in
`tmp/dms012-verification/`.

**Result**: The owner confirmed the native flow completes and the verified
checkpoint persists across launches. DMS-012 is complete; DMS-013 (model
ingestion) and DMS-026 remain before first image generation.

## 2026-10-29 — DMS-012 bundled SD 1.5 download flow (in progress)

**What changed**: Added a `checkpoint` dependency role, catalog planning
without a detected model, registry schema v4, and a bundled experimental SD 1.5
recipe pinned to a Hugging Face revision, size, and SHA-256. The Models panel
lists bundled recipes with status and license, reviews the plan, requires an
explicit confirmation checkbox, and shows download progress. Tauri commands
take bundled recipe IDs instead of arbitrary YAML and permit one download at a
time.

**Why**: The DMS-012 plumbing had no real source to exercise. An ungated,
pinned recipe allows an end-to-end download without DMS-013 authentication.

**Verification**: Resolver, data, desktop-core, and frontend tests pass; the
real native download is pending owner manual verification.

**Limits/next**: No cancel button, no gated-source auth, no generation; the
recipe makes no runtime-support claim.

## 2026-10-29 — DMS-012 dependency planning (in progress)

**What changed**: Added strict recipe schema v2 component requirements and a
deterministic resolver plan that reuses only evidence-backed local components.
The data registry now records recipe/component associations in schema v3. New
versioned Tauri commands expose plans and require an unchanged reviewed plan
plus explicit confirmation before downloads; gated and unavailable HTTP
sources receive actionable errors. Added a Models-panel review empty state and
the schema decision in ADR-013.

**Why**: DMS-011 supplied verified storage, but recipes did not express which
model components were required. DMS-012 now provides the typed contract and
review gate without guessing component compatibility or source metadata.

**Verification**: Focused resolver, data, desktop-core, and frontend tests and
type checking passed. The owner passed the native Models-panel empty-state
smoke test; the real model download path remains unverified.

**Limits/next**: DMS-012 remains open until manual verification. Existing
candidate recipes have empty dependency lists, so no real model download is
advertised. DMS-013 owns model import/discovery and credentialed gated-source
support.

## 2026-10-29 — DMS-011 verified downloads and component store

**What changed**: Added a reusable `dmstudio-data` component-store API that
streams HTTP(S) downloads with progress, resumes only with byte-range support
and a stable ETag/Last-Modified validator, verifies optional declared
SHA-256, and atomically publishes files by calculated content hash. Concurrent
downloads deduplicate safely. SQLite schema version 2 associates source,
revision, checksum, and license provenance with stored components. Added
focused local-server tests and ADR-012.

**Why**: DMS-025 supplied the registry but deliberately left model-file
storage and download behavior to consuming tickets. DMS-011 establishes the
framework-independent storage API that DMS-012 can reuse.

**Verification**: Full `make check` passed, including 80 product Rust tests,
ten UI tests, and `cargo check --workspace`; the one native credential-store
test remains ignored. The owner separately supplied passing native macOS
output for all 13 regular data-crate tests and Clippy. Implementation landed
in `cb09599`.

**Limits/next**: This is a backend API only; download UI, recipe planning,
catalog discovery/authentication, and CivitAI support are not included. Next
is DMS-012 (recipe dependency planning and fetch).

## 2026-10-29 — DMS-025 local data foundation

**What changed**: Added the `dmstudio-data` crate with a versioned SQLite
registry schema, typed user preferences, concurrent settings access, and
corrupt-database preservation/recovery. The Tauri app now initializes separate
platform app-data/cache directories and exposes settings, credential
set/remove, and recovery-status commands. Catalog secrets use the OS credential
store and are never returned over IPC. Added ADR-011 and native manual steps.

**Why**: DMS-025 establishes the persistence and credential boundary needed by
model ingestion and downloads without putting secrets in ordinary app files.

**Verification**: The full project gate passed with 73 Rust and ten UI tests.
The owner supplied a passing native credential-store round-trip, SQLite schema
version `1` and integrity `ok`, and confirmed the desktop opened and closed
normally on macOS.

**Limits/next**: Windows/Linux DMS-025 runtime verification is not claimed.
Registry entity CRUD and model-file storage remain with the tickets that
consume them. Next is DMS-011 (reliable downloads and a deduplicated component
store). No settings UI or catalog/download workflow was added.

## 2026-10-29 — DMS-010 closed; Windows fit split to DMS-035

**What changed**: Documentation only. Closed DMS-010 on the completed,
release-blocking macOS baseline and opened DMS-035 (P2) for the non-blocking
Windows RTX A1000 fit work.

**Why**: The Windows resident-admission redesign and fresh 60-job evaluation
are substantial and not needed for the macOS release baseline (ADR-004).
Windows users keep the current, safe `Unknown` result with no budget until
DMS-035 passes. Existing Windows tooling and evidence are its starting point.

## 2026-10-29 — DMS-010 frozen Windows candidate evaluation

**What changed**: Added an ignored candidate-only native evaluation with
strict identity/budget checks, raw live hardware snapshots, complete planned-slot
accounting, WDDM/RAM budget checks, and no tracing proxy. Added regressions
for malformed snapshots, resident-capacity abstention, and incomplete
denominators. The approved candidate stays under ignored `tmp/`; production
profiles, desktop behavior, and Mac policy are unchanged.

**Result**: The frozen 3.75 GiB GPU / 9 GiB system candidate **did not pass**.
Twelve cold jobs completed without OOMs or other failures, but all 48
resident slots were ineligible: free VRAM was 3,747 MiB versus the 3,840 MiB
full budget. Candidate/model/bridge hashes were unchanged. The observed
candidate rate is 0/12, not 0/60. Evidence:
`tmp/dms010-windows-rated/1793247929-36784/` (12 PPMs, two PNGs, complete
ledger and independent audit). The native test correctly returned failure.
The final ordinary `make check` passed 76 Rust and ten UI tests; that
does not turn the separately enabled native evaluation into a pass.

**Rejected/next**: Did not lower the budget, add back worker-owned memory,
count Unknown slots as successes, or substitute fresh-worker generations.
A reviewed resident admission/headroom policy and another independent
evaluation are required before activation; DMS-010 remains open.

## 2026-10-29 — DMS-010 CUDA allocation attribution

**What changed**: Added opt-in Windows-only CUPTI tracing targets, strict
requested-allocation accounting regressions, and native synthetic/real-bridge
smoke checks. The measurement harness can collect CUDA device, pinned-host,
managed, and VMM backing lifetimes alongside its existing WDDM/RAM traces.
It records separate production-bridge and tracing-proxy hashes and requires
clean worker shutdown and tracing unsubscribe boundaries.

**Why**: WDDM dedicated/shared totals alone could not distinguish CUDA device
requests from pinned host buffers. Environment-based injection did not load
for the dynamic inference bridge, so a test-only forwarding DLL initializes
CUPTI before loading the original bridge. Bring-up failures are preserved
and excluded from successful measurement results; native coverage now checks
live file sharing, dependency discovery, and safe callback teardown.

**Limits**: Tracing is disabled by default, uses the already-installed stable
CUDA 12.6 / CUPTI 2024.3.1 SDK, and changes no production inference settings,
bridge source, profile data, or Mac behavior. Public requested-byte peaks
exclude hidden CUDA driver/context/module overhead and are not physical
residency or paging measurements. No rated Windows result is implied.

**Evidence**: Final attributed study passed 36/36 `Unknown` jobs, with no
reported OOMs/other failures, valid images, unchanged inputs, and 12 balanced
final worker traces. Evidence:
`tmp/dms010-windows-study/1793212249-34472/`; 36 PPMs and four PNG previews.
Requested device/pinned-host peaks were 2,524,586,240 / 2,851,326,080 bytes
for both modes; no managed allocation or extra explicit-offload benefit.
Final Windows `make check` passed 74 Rust and ten UI tests.

**Next**: Review a calibration-only 3.75 GiB GPU / 9 GiB system policy-budget
proposal, not yet frozen or activated. A separate uninstrumented eligible-job
evaluation must follow that freeze, not reuse `Unknown` study jobs.

## 2026-10-28 — DMS-010 Windows CUDA memory study

**What changed**: Added a Windows-only native calibration/verification
integration harness and PID-attributed WDDM/process-memory sampler, using a
Windows-only `windows-sys` dev dependency. Added deterministic PID/value,
measurement-completeness, and image regressions; native counter and 36-job
checks remain ignored by default. Documented exact commands, the disclosed
fit matrix, acceptance evidence, and remaining activation prerequisites.
Reconciled completed reporting/state/gating criteria without closing DMS-010.

**Evidence**: The native study completed 36/36 `Unknown` jobs over 12 workers
(12 cold, 24 resident), zero reported OOMs/other failures, unchanged inputs,
valid images, and per-job traces. Evidence:
`tmp/dms010-windows-study/1793210052-25604/`. The earlier pre-hardening study
also passed 36/36 and remains separate evidence. Final `make check` passed
70 product Rust tests and ten UI tests. Standard auto-fit already placed
parameters in CPU RAM; explicit CPU offload showed identical GPU maxima.

**Rejected/limits**: No CUDA profile was invented from dedicated residency
alone or from WDDM commit that includes ambiguous host/shared accounting.
No new offload advantage, Windows rated denominator, or general fit claim.
Production execution, native bridge, profile data, and the Mac 0/60 result
are unchanged. Sampled GPU maxima are not allocator peaks.

**Next**: Separate device demand, pinned/mapped host memory, and WDDM paging;
freeze defensible budgets before a separate rated evaluation. This is a
blocker, not a passing Windows fit gate. Owner review remains pending.

## 2026-10-28 — DMS-010 native Windows validation

**What changed**: Recorded passing native Windows `make check` (67 Rust tests,
ten UI tests), CUDA bridge rebuild, native debug/no-bundle desktop build, and
the separately enabled SD 1.5 supervisor smoke. Actual WebView text and native
IPC checks passed for configured and missing bridges; navigation passed.
Added Windows PowerShell validation commands to the runbook. No product code
or measured-profile data changed.

**Why**: The macOS evidence cannot validate Windows hardware reporting or
CUDA execution. The RTX A1000 correctly reports 4 GiB discrete VRAM separately
from system RAM and abstains as `Unknown` without displaying a memory budget.
The missing bridge produces an explicit verification error and generation
recovery guidance.

**Evidence/limits**: Logs, hardware JSON, and screenshots are retained under
`tmp/dms010-windows-validation/20261028-224749/`; generated image:
`tmp/dms024-native-smoke/image-34600.ppm`. Smoke-test wall time was 177.30
seconds including identity checks, not an inference benchmark. Node 24.18.0
differs from pinned 24.16.0; the pin remains unchanged. No CUDA memory profile,
offload benefit, Windows rated-job denominator, or real OOM recovery is claimed.

**Next**: Owner review of Windows evidence; DMS-010 remains in progress.

## 2026-10-28 — DMS-010 exact-workload shared-memory fit

**What changed**: Added strict schema-v1 measured-profile JSON, checkpoint and
bridge SHA-256 identities, backend/execution-policy/prompt/step binding, and
exact system-capacity matching. The supervisor verifies actual files/settings
and replaces resident workers when measured identity changes. The UI gets the
reference from the core, displays full workload identity and a conservative
shared-memory budget, and abstains when its native build cannot be verified.
Added a separate 60-job rated native evaluation with frozen candidate,
live pre-job classifications, durable attempts/outcomes, footprint/image
checks, and provenance.

**Why**: Recipe-wide measurements could incorrectly rate unrelated files;
process physical footprint must not be presented as isolated GPU allocation.
The 7 GiB budget is calibration maximum × 1.25 + 1 GiB rounded up, explicitly
policy headroom. It is checked against one shared pool and the Metal limit.
Hardware-specific evidence stays in data rather than device-specific branches.

**Rejected/limits**: No recipe-family, arbitrary Mac, Windows, or statistical
failure-rate guarantee; no fallback profile when CPU offload used more total
footprint. The reference panel does not claim a local model is imported or
generation-ready. Files must remain immutable during verification/execution.
Real OOM exhaustion has not been deliberately forced.

**Evidence**: Frozen candidate passed 60/60 new standard-mode `Fits` jobs over
12 fresh workers (12 cold, 48 resident), zero reported OOMs or other failures.
Maximum worker lifetime footprint was 5,143,007,648 bytes, below the unchanged
7 GiB budget. Every persisted attempt has a completed result. The prior 36
`Unknown` jobs do not enter this denominator. Evidence remains under ignored
`tmp/dms010-rated-evaluation/1793205357-77277/`.

**Owner verification**: Both final macOS desktop checks passed: measured
bridge showed Fits, exact workload, and the labeled 7 GiB shared budget;
missing bridge showed Unknown, a verification error, no budget, and
unavailable-worker guidance. The scoped macOS baseline is complete.

**Next**: Separate native Windows verification. DMS-010 remains open until
the remaining matrix is verified.

## 2026-10-28 — DMS-010 fresh-worker repeatability evidence

**What changed**: Added a bounded native macOS evidence harness with separate
calibration and verification series, three fresh workers per mode/series, and
one cold plus two resident jobs per worker. It preserves model/bridge/worker
hashes, source revision/patch, settings, per-worker logs, and a durable
attempt/outcome CSV ledger. Added regression checks for complete nonuniform
images and consistent lifetime-footprint samples.

**Why**: One worker's cumulative maximum over five jobs did not demonstrate
repeatability across model loads or preserve a usable job denominator.

**Evidence**: All 36 attempted generations completed over 12 workers, with
zero reported OOMs or other failures. Standard lifetime peaks ranged from
4,791,570,608 to 5,263,413,832 bytes; CPU parameter offload ranged from
6,678,566,312 to 6,689,887,704 bytes. No independent resident peak or GPU-only
measurement is inferred. Native macOS bridge/desktop builds and the full
project gate pass (62 Rust tests, eight UI tests).

**Rejected / next**: All jobs remain `Unknown`; they cannot pass §13. Do not
enable profiles until evidence can be bound to exact checkpoint/runtime/
workload identity and mapped to a defensible unified-memory/GPU budget.
Then freeze candidate requirements and evaluate separately. Owner evidence
review passed; native Windows verification remains pending. DMS-010 stays open.

## 2026-10-28 — DMS-010 worker-attributed macOS memory sampling

**What changed**: Added a macOS-only native bridge query using the SDK-declared
`proc_pid_rusage(RUSAGE_INFO_V4)` API. The worker reports current physical
footprint and lifetime high-water values after each generation; the ignored
native harness records separate per-mode worker stderr logs and checks that
current usage does not exceed a non-decreasing lifetime maximum. The manual
runbook, research evidence, and project status now describe the method and
results.

**Why**: The prior sampler observed only noisy system-wide available-memory
deltas and could not attribute memory use to the inference worker.

**Evidence and limits**: Five sequential runs on the M3 Max reported worker
lifetime maxima of 5,182,771,736 bytes in standard mode and 6,687,020,456 bytes
with CPU parameter offload. These are single-process high-water marks across
startup/model load and all five trials, not individual-generation peaks or
GPU-only measurements. Keep the production profile registry empty; no §13 OOM
claim or Windows measurement is established. The ignored logs remain under
`tmp/dms010-memory-profile/`.

## 2026-10-28 — DMS-010 hardware-fit implementation checkpoint

**What changed**: Added platform-neutral hardware snapshots and exact-profile
fit classification, a minimal Models-panel hardware/fit reference check, and
an optional CPU-offload worker request. The supervisor starts in offload mode
when only the exact measured offload profile fits, or retries once after an
explicit OOM when both the standard fit and an exact offload fallback are
measured to fit.

**Why**: DMS-010 needs fit guidance that abstains outside measured hardware,
recipe, quantization, and resolution combinations while making unified memory
and discrete VRAM distinct.

**What was rejected**: Registering a production profile from global system
availability deltas, extrapolating across configurations, or claiming the §13
OOM target without per-configuration job evidence.

**Verification**: Targeted resolver and worker suites pass, including exact
profile matching, incomplete-memory abstention, offload selection, and retry
gating. Native exploratory generation produced outputs in standard and
offload modes on the M3 Max baseline, but the available measurements are
system-wide and noisy, not attributable peak-memory evidence. The native
sampler passed once and its log is retained in ignored
`tmp/dms010-memory-profile/run.log`. Full `make check` passed with 59 Rust tests
and eight UI tests. The owner confirmed the native Models-panel Unknown state,
Apple M3 Max unified-memory label, working-set limit, and system-memory
snapshot; measurement/OOM evidence remains pending.

**Next**: Improve measurement attribution, review native results, collect
per-configuration OOM evidence, and verify the desktop panel manually before
considering ticket closure.

## 2026-10-28 — DMS-009 macOS revalidation and completion

**What changed**: Recorded native macOS revalidation of `e929323` and marked
DMS-009 complete in the tracker, requirements, status, and corpus evidence.
The owner accepted the result and directed recording completion.

**Verification**: All 20 targeted detection/corpus/parser-hardening tests passed,
including 8,192 deterministic randomized/mutation cases. The existing evaluation
reproduced D1 3/3, D2 4/4, negative abstention 3/3, and zero confident false
positives. Full `make check` passed with 41 product Rust tests and six UI tests.
Logs remain in `tmp/dms009-macos-revalidation/`.

**Scope unchanged**: This reproduces the small correlated artifact evaluation;
it is not a fresh holdout, population-accuracy estimate, or sanitizer claim.
Native inference and other platforms were not revalidated for this ticket.

## 2026-10-28 — DMS-009 stable-only hardening and artifact evaluation

**What changed**: Replaced the nightly-only parser fuzz harness with stable-Rust
deterministic randomized/mutation, truncation, and resource-limit tests under
explicit owner approval. Recorded stable-only dependency/toolchain policy.
Added 23 complete model-derived metadata headers and an offline provenance/
evaluation harness. Corrected GGUF dimension order and added exact, shape-checked
FLUX bundle namespace rules after the initial evaluation exposed an FP8 miss.

**Why**: Synthetic successes did not establish the ticket's artifact-corpus
gates, and nightly validation conflicted with the owner's stable-only policy.

**What was rejected**: Counting duplicate headers as independent successes,
relabeling tuned-on data as held out, downloading model weights for metadata
tests, claiming sanitizer equivalence, or claiming population accuracy from
small correlated samples.

**Evidence**: The initial evaluation passed D1 3/3 but D2 only 3/4 unique
supported headers. All 13 initial artifacts became development data after the
fix. Ten new, preselected artifact headers then passed D1 3/3, D2 4/4, supported
precision/recall 7/7, and negative abstention 3/3, with zero confident false
positives. These results are bounded to the disclosed corpus and source scope.
Native Windows `make check` passed: 41 product Rust tests, six UI tests,
formatting, linting, type checking, and build checks. All 23 fixture checksums
and both frozen-selection checksums were verified.

**Owner verification**: The owner supplied passing Windows resolver and full
`make check` output on 2026-10-28 and approved committing this checkpoint.

**Next**: Native macOS revalidation of this revision is required before closing
DMS-009. Other-platform verification of these changes is not claimed.

## 2026-10-28 — DMS-009 bounded model detection

**What changed**: Added bounded SafeTensors and GGUF header parsers, recipe-rule
architecture matching, conservative ambiguity handling, component-role and
GGUF tensor-type reporting, explicit pickle-suffix rejection, parser fuzz
targets, and parser/detection regression metrics.

**Why**: DMS-009 extends the DMS-006 prototype to safely classify supported
headers using DMS-007 declarative recipes without reading model weights.

**What was rejected**: Filename-based classification, pickle deserialization,
model-level quantization claims from mixed GGUF tensor types, and claims that
the current fixture set meets the held-out D1/D2 gates.

**Verification**: All 35 product Rust tests and `make check` pass. Seeded
60-second fuzz runs of each parser completed without findings. The current
fixture set reports precision 4/4, recall 4/4, abstention 7/11, and no confident
false positives. The owner confirmed the detection tests and both fuzz runs
passed on 2026-10-28. These hand-selected results are not held-out evidence;
DMS-009 remains open pending corpus expansion and held-out evaluation.

## 2026-10-28 — DMS-024 Windows validation and ticket completion

**What changed**: Marked DMS-024 complete and synchronized the ticket,
requirements, status, and verification records with native Windows evidence.

**Why**: Windows CUDA verification was the remaining validation item.

**Verification**: Runtime/model pins matched; product CUDA bridge/worker and
native debug desktop builds passed on the RTX A1000/4 GB device. All 12 worker,
six UI, and three desktop-core tests passed. The native supervisor generated
a non-uniform 512x512 SD 1.5 image with progress in 11.28 seconds; sampled GPU
utilization reached 100% and memory use 2,367 MiB. Owner confirmation covered
missing-bridge guidance, recovery, tab switching, and window functionality.
Logs and images remain in ignored `tmp/dms024-*` directories. Windows used
Node 24.18.0 rather than pinned 24.16.0; the project pin is unchanged.

**Scope unchanged**: This records bounded SD 1.5 validation, not broad model
support or a performance benchmark. Signed artifact publishing, first-run
downloads, and verification remain deferred to DMS-030.

## 2026-10-27 — DMS-024 worker protocol and supervisor

**What changed**: Added a versioned, size-bounded, length-prefixed JSON worker
protocol and a Rust supervisor with strict backend matching, serialized jobs,
streamed progress, cancellation by process termination, request timeouts,
stderr diagnostics, crash/failure recovery, and idle-TTL model release. Promoted
the pinned stable-diffusion.cpp C ABI path into a separate product worker
executable. The Tauri core now reports worker configuration. Added fake-worker
contract/failure tests, a gated native smoke test, a wire-protocol specification,
and local build/manual-test instructions.

**Why**: DMS-024 supplies the isolated worker boundary needed for later fit
estimation and generation while keeping native inference crashes out of the
desktop core.

**What was rejected**: A Python runtime, MLX backend, automatic OOM retry without
validated DMS-010 offload profiles, generation UI, and promotion of disposable
spike files as production code. Signed artifact publishing, first-run downloads,
and verification are deferred to DMS-030 by owner-approved scope.

**Verification**: Worker protocol/supervisor tests passed; the local native
Metal bridge built against the pinned source; a 512x512 SD 1.5 generation
through the supervisor passed on the current macOS device. Owner desktop
verification passed on 2026-10-28. Windows CUDA verification subsequently
passed on 2026-10-28 as recorded above.

## 2026-10-27 — DMS-008 desktop shell and core IPC

**What changed**: Added a versioned Tauri contract for core health and capability
discovery, with explicit worker-unavailable status and recovery guidance. Added
a typed frontend bridge that validates contract versions and normalizes core
connection failures, plus placeholder navigation for models, generation, and
settings. Added Rust and UI tests for contract responses, command names,
navigation, incompatible versions, and retry after a simulated disconnect.

**Why**: The app needs a stable UI/core boundary and recoverable startup behavior
before later tickets build model discovery and generation on the shell.

**What was rejected**: Implementing worker supervision, model discovery,
resolver integration, or generation; these remain in DMS-024 and later tickets.

**Verification**: Targeted UI and Rust tests and the full `make check` pass.
The owner also confirmed native startup/navigation/disconnect-reconnect
verification on 2026-10-27.

**Closure**: Owner approved committing; implementation landed in `332f310`.

## 2026-10-27 — DMS-034 purpose-based repository organization

**What changed**: Grouped the desktop UI, Tauri shell, and frontend tooling under
`apps/desktop/`, keeping conventional `src/` and `src-tauri/` names inside the
app. Retained `crates/dmstudio-resolver/` and moved the disposable DMS-021 harness
to `spikes/native-worker/`. Added a thin npm workspace with unchanged root
developer commands and a single root lockfile; all existing locked dependency
versions are preserved. Updated Cargo membership, ignores, CI, live links,
onboarding, both repository maps, and the manual runbook. Recorded ADR-008 and
future placement/naming rules in the canonical conventions. Corrected stale
whitespace-only and unconfigured-test descriptions in README/CONTRIBUTING.

**Why**: The owner requested clearer repository boundaries and conventions that
future development can follow, and approved the specific migration plan.
Explicit Cargo exclusion keeps the spike independent and fixes the existing
standalone-test workspace-membership error exposed during baseline verification.

**What was rejected**: Renaming the resolver package, adding a monorepo build
framework, scaffolding future components, changing product behavior, or promoting
disposable spike code into production. Retained local artifacts and historical
measurements were not relocated or deleted.

**Verification**: Clean npm installation, the product gate (six resolver tests,
one UI test), 11 standalone spike tests, Cargo/Tauri project discovery, the native
debug desktop build, argument forwarding, frontend HTTP serving, and relative
Markdown link checks passed on native macOS. Relocated source/tooling/icons are
byte-identical except the updated spike README. No other-platform result or
native inference-runtime rebuild is claimed. The owner supplied passing product
gate, spike-test, discovery, and launch output, and confirmed the desktop welcome
panel, resizing, and clean window close on 2026-10-27.

**Closure**: Owner approved committing; implementation landed in `6a59f44`.

**What's next**: Follow ADR-008 for future development. Reconfigure native
inference CMake builds in a fresh ignored directory when next rebuilding after
the spike source move.

## 2026-10-27 — DMS-007 versioned recipe format

**What changed**: Chose strict YAML schema v1 and recorded the decision in
ADR-009. Added typed recipe parsing and validation to the standalone resolver,
including immutable revisions, resolver/runtime compatibility, Hugging Face
source references, declarative detection rules, parameter/runtime-flag
allowlists, provenance/license/deprecation metadata, and stable-versus-
experimental validation requirements. Added experimental SD 1.5, SDXL, and
FLUX.1 fixtures using only the DMS-006 prototype signatures; unknown sources,
runtime versions, and generation defaults remain explicit.

**Why**: DMS-009 and later recipe consumers need a versioned contract that is
reviewable, independently testable, and cannot carry executable instructions or
invent unsupported model settings.

**What was rejected**: TOML, permissive unknown fields, arbitrary URLs or
commands, regex/script detection, and treating a stable label or local recipe as
trusted proof. Recipe index signatures, downloads/rollback, model detection,
and measured generation defaults remain outside DMS-007.

**Verification**: All 12 resolver tests and the full `make check` passed. The
owner ran the documented recipe test and Clippy commands successfully on
native macOS.

**Closure**: Owner approved committing; implementation landed in `de5b859`.

## 2026-10-27 — DMS-006 resolver contract and prototype

**What changed**: Added a standalone Rust resolver crate with a versioned
SafeTensors header detector, explicit tensor-name/shape evidence, conservative
abstention for partial/conflicting signatures, and safe unsupported outcomes
for malformed headers, pickle-based checkpoints, and unimplemented GGUF.
Defined the language-neutral detection, dependency-planning, compatibility, and
fit-estimate contract. Added a provenance-noted fixture corpus, a baseline
report, and source metadata/range probes.

**Why**: DMS-006 requires an independently testable resolver boundary and
empirical evidence before the desktop UI or recipe contract depends on it.

**What was rejected**: A hashed signature table for the initial small corpus,
filename-based positive detection, pickle deserialization, and claims of
general model coverage. Dependency planning, compatibility, fit calculation,
GGUF support, and a real SD 1.5/FLUX.1-derived corpus remain unimplemented or
unvalidated.

**What's next**: Expand the permitted real-model fixture corpus and run a
held-out evaluation before treating this as a D1/D2 baseline. The current
fixture baseline does not support a broad coverage claim.

## 2026-10-27 — DMS-022 CI toolchain and line-ending fixes

**What changed**: Explicitly install `rustfmt` and `clippy` in the CI toolchain
setup. Add `.gitattributes` to enforce LF checkouts for text files, matching
`.editorconfig`, while leaving binary assets unconverted.

**Why**: All three CI targets initially lacked Rust check components. After
fixing that setup, macOS and Ubuntu passed, but Windows reported Prettier errors
across otherwise formatted files, consistent with CRLF checkout conversion.

**What was rejected**: Relaxing Prettier's line-ending checks or reformatting
correctly formatted source files to accommodate platform-dependent checkouts.

**What's next**: Rerun Windows CI after the line-ending fix is published.

## 2026-10-27 — DMS-022 product foundation

**What changed**: Added a pinned Rust/Tauri v2 and React/TypeScript/Vite desktop
foundation, one UI-shell test, and a shared `make check` gate for formatting,
linting, tests, type checking, and builds. GitHub Actions now runs the gate on
macOS, Windows, and Linux. Recorded platform-specific C++17/CMake/compiler
baselines in ADR-007. Updated onboarding and the manual runbook with exact tool
versions and the native desktop smoke test. Verified the gate stops on an
intentionally failing temporary test; the temporary case was removed afterward.
The owner passed the native macOS desktop smoke test.

**Why**: DMS-005 selected the stack, and the product test/CI gate must exist before
product implementation starts.

**What was rejected**: Adding model discovery, inference, or worker integration
to the foundation; those remain in their own tickets.

**What's next**: Begin DMS-006.

## 2026-10-27 — DMS-005 stack and worker architecture selected

**What changed**: Recorded the owner-approved Rust application core/resolver,
Tauri v2 desktop shell, TypeScript frontend boundary, and isolated persistent
Rust worker calling the pinned stable-diffusion.cpp C API. The worker protocol is
versioned length-prefixed JSON over stdio. Platform/backend worker artifacts are
pinned, signature/digest-verified, downloaded during first-run setup, and retained for
offline generation. Added ADR-005, updated the architecture/overview and
onboarding docs, and added component-architecture and generation-flow diagrams.
The specific TypeScript UI library and exact toolchain/test versions remain
assigned to DMS-022.

**Why**: DMS-021 showed nonblank SD 1.5 worker feasibility on the native Mac Metal
and Windows CPU/CUDA test targets. Rust plus Tauri aligns the resolver/core with
the native worker boundary and the installer-size target, while process isolation
keeps native inference failures out of the UI process. The FFI path supports
resident models and structured callbacks; a per-request CLI reload is not the
product choice.

**What was rejected**: Electron as the first choice because its bundled Chromium
runtime is less aligned with the installer target; Qt/C++ remains a viable
alternative but was not selected for this Rust-first core and deployment path.
In-process inference and one CLI process per image were rejected for isolation
and model-reuse reasons. MLX remains experimental: the matched SDXL comparison
failed before inference, and the provisional 1024x1024 performance goal remains
unverified. No SDXL, FLUX.1, Linux runtime, or broad hardware support claim follows.

**What's next**: DMS-022 pins the toolchain, chooses the frontend library and
test runner, scaffolds the source layout, and configures cross-platform CI before
product-code implementation. DMS-024 specifies and tests the worker protocol and
backend lifecycle.

## 2026-10-27 — DMS-021 Rust MLX SDXL trial and Windows acceptance

**What changed**: Recorded the owner's Windows verification and ran a bounded,
pinned Rust MLX experiment on the native M3 Max Mac. After installing Apple's
missing Metal compiler component, the unchanged locked candidate built with the
installed Rust 1.93.1 override; 54 upstream library tests passed (4 ignored), GPU
evaluation passed, and two nonblank SDXL images were generated and visually
inspected. Generation calls took 10.620 s / 9.226 s at 512x512/20 steps.
Peak process footprint was 21.6 GB versus 4.8 GB RSS. Local prototype, weights,
builds, images, and logs stay under ignored `tmp/`; tracked changes are documentation.
Split the Windows/Linux ticket criterion so accepted Windows evidence is checked
off independently, and carried the Rust/C++-first constraint and experimental MLX
status into DMS-005.

**Why**: Evaluate a real Rust/C++ route before introducing another implementation
language, and replace speculation about low-adoption libraries with bounded
native-device evidence.

**What was rejected**: Product adoption based on this smoke test; conflating SDXL
timings with the earlier SD 1.5 runs; reporting RSS as total unified-memory cost;
patching upstream or downloading another full checkpoint to rescue the comparison.
The same-weight sd.cpp directory and explicit-component loads failed model
detection before inference, so no speedup claim is supported.

**Owner follow-up**: Both MLX images accepted; native Linux verification explicitly
deferred, without a Linux support claim or an active DMS-021 closure blocker.

The owner then delegated defining the expectation and directed moving on.
Concluded DMS-021 feasibility with MLX experimental, necessity unproven, and a
provisional resident SDXL 1024x1024/20-step median goal of ≤30 s on M3 Max/48 GB
(five runs after warm-up; generation/decode only). That resolution/target is
unverified; the blocked comparator is not represented as a successful benchmark.
Linux remains deferred, not passed. Ticket closure recorded in `c047f71`.

**What's next**: DMS-005 selects the product stack, Rust/C++ first, carrying the
unverified target and matched-comparison limitation. Obtain performance evidence
before adopting MLX on performance grounds; no further owner latency input needed.

## 2026-10-26 — DMS-021 Windows CPU and RTX A1000 CUDA evidence

**What changed**: Built and ran the pinned disposable spike on native Windows 11
Enterprise using CPU, then a separate CUDA 12.6/MSVC build targeting the RTX A1000
Laptop GPU (4 GB, compute capability 8.6). Both CLI and FFI paths generated two
nonblank images, survived controlled worker kills, and propagated cancellation.
All 11 harness tests passed. Recorded timings, CUDA logs, and sampled GPU-wide
memory peaks (2,367 MiB CLI, 2,489 MiB FFI); CUDA CLI uses GPU computation with
host-resident weights, not fully GPU-resident inference. No product/runtime code
changed; artifacts stay in the worktree's ignored `tmp/`.

**Why**: CPU checks establish Windows portability but do not validate the documented
NVIDIA target. The CUDA runs provide device-specific feasibility evidence without
claiming broader model/hardware support or a controlled performance ranking.

**What's next**: Owner review of Windows outputs, Linux manual verification, and
the MLX assessment. DMS-021 remains open; no implementation stack was selected.

## 2026-10-26 — DMS-021 native worker spike (partial)

**What changed**: Added a disposable Rust supervisor with CLI and C-ABI/FFI worker paths, built against pinned stable-diffusion.cpp. On the macOS 26.6.2 Apple M3 Max/48 GB Metal baseline, both paths wrote 512×512 files, survived a controlled worker kill, and exercised cancellation. Owner manual testing exposed uniform white output, invalidating the earlier successful-generation claim. Diagnosed the pinned runtime's Metal batched-CFG/GROUP_NORM defect (upstream #2149); explicitly disabled batched CFG in both paths without falling back to CPU. Added shared PNG/PPM output decoding, dimension and uniform-color checks, and six regression tests (11 spike tests total). Corrected full-Metal outputs passed pixel and visual inspection; cancellation and crash handling still work. Recorded corrected measurements separately from failed-run timings.

**Why**: Gather measured worker-integration evidence for DMS-005 without prematurely choosing the product runtime or adopting spike code into product source.

**What was rejected**: Treating one macOS SD 1.5 run as cross-platform or family-wide support evidence; inducing a real OOM; deciding that MLX is unnecessary without a defined latency threshold and comparable benchmark.

**Testing clarification**: Owner directed agents to test only on the current device's native OS, never launching Docker, containers, VMs, emulators, or remote environments. Added an already-built macOS quick start with exact local artifact paths; other platforms are human manual verification only.

**Artifact retention**: Owner accepted the corrected Mac results and requested local artifacts under the repository's git-ignored `tmp/`. Relocated the upstream checkout, checkpoint, images, and logs; recreated the native build and rebuilt Cargo output against the new paths. Updated commands and agent guidance; test fixtures also use repo-local scratch storage. The original native build is archived under `tmp/archive/` because its CMake cache is not relocatable.

**What's next**: Human manual verification on Windows and Linux, and establishing whether an MLX comparison is needed. DMS-021 remains open; DMS-005 and the product core-runtime decision remain unselected.

## 2026-10-26 — DMS-004 resolver and hardware-fit success thresholds

**What changed**: Reconciled the bundle-resolution release gate at ≥95% for eligible supported test bundles from currently supported sources. Defined the held-out corpus denominator and detection precision, recall, abstention, and D1/D2 gate relationship; unknown and ambiguous fixtures must abstain and are never resolution successes. Set the <2% OOM gate per claimed hardware configuration, with the macOS baseline blocking and Windows target non-blocking. Updated the requirements and issue tracker.

**Why**: Resolve conflicting thresholds and make the release claims measurable without overgeneralizing beyond validated architectures, sources, or hardware.

**What was rejected**: Counting unsupported or ambiguous cases as successes, pooling hardware results, or claiming fit on untested configurations.

**What's next**: DMS-021 validates the native worker against the available hardware targets; DMS-005 selects the implementation stack after the required evidence is available.

## 2026-10-26 — DMS-003 initial platform and hardware matrix

**What changed**: Recorded the owner-confirmed primary macOS test baseline (Apple M3 Max, 48 GB unified memory, Metal) and the non-blocking Windows test target (NVIDIA RTX A1000 Laptop GPU, 4 GB VRAM, CUDA-capable) in the vision and agent context. Named Shivam as test owner for both. Intel Macs and Linux are outside the initial matrix; other Apple Silicon configurations remain best-effort until tested. Added ADR-004 and updated the requirements and ticket tracker.

**Why**: Make platform support claims track actual owner/tester availability while preserving the platform-agnostic architecture and macOS-first release boundary from ADR-002.

**What was rejected**: Claiming all Apple Silicon configurations are tested, including Intel Macs, or making Windows validation a first-release blocker. Linux has no identified hardware/test owner for this release.

**What's next**: DMS-021 validates the native worker against the available hardware targets; DMS-005 selects the implementation stack after the required evidence is available.

## 2026-10-26 — DMS-002 independent implementation decision

**What changed**: Recorded the owner's decision in ADR-003: implement DM Studio independently, taking inspiration/references from zig-ai where useful. Added the owner's trial observations to the research memo, distinguishing the reported model-load failure from an unverified cause. Closed DMS-002 and aligned the vision, requirements, decision index, and agent context.

**Why**: Preserve the owner's chosen direction and useful interface feedback without treating one failed model workflow as proof of general unreliability.

**What was rejected**: Adopting/forking zig-ai as the application base or making upstream collaboration a prerequisite. References remain welcome; code or asset copying is not authorized by this decision.

**What's next**: DMS-003 confirms the initial supported platform and hardware matrix. DMS-021 and DMS-005 still determine feasibility and implementation choices.

---

## 2026-10-25 — DMS-002 zig-ai evaluation

**What changed**: Added a source-linked evaluation of zig-ai's capabilities, licensing, recent activity, platform claims, model discovery, and runtime integration; compared upstream contribution, reuse/fork, and independent implementation paths. The ticket's research criteria are complete, but DMS-002 remains open pending the owner's decision.

**Why**: Establish evidence and tradeoffs before DMS-005 selects an implementation stack and worker integration.

**What was rejected**: Reusing or forking zig-ai by default. The repository does not declare a license, its filename-based GGUF discovery does not meet the proposed resolver boundary, and its in-process backend design differs from the proposed worker isolation.

**What's next**: The owner reviews the recommendation and decides whether to implement independently, approach the maintainer about collaboration, or defer the strategy. No architecture decision was recorded.

---

## 2026-10-25 — DMS-001 first-release product boundary

**What changed**: Recorded the owner's approval of the first user, image workflow, and exclusions in vision §5.5 and the requirements. Selected SD 1.5, SDXL, and FLUX.1 as initial candidate families, subject to runtime and hardware validation. Deferred LoRA application to DMS-020; supported detection should identify LoRA inputs without loading them as standalone models. Updated agent context and closed DMS-001 after owner review in commit `1cdfb72`. Clarified recipes and proposed shared multi-family services in vision §7–8 without selecting an implementation structure.

**Why**: Establish a bounded target for feasibility research, resolver fixtures, and recipes without promising universal checkpoint support or prematurely selecting a stack.

**What was rejected**: Including LoRA application in the first release. Broader model-family coverage is not an initial commitment.

**What's next**: DMS-002 evaluates zig-ai against the approved boundary. Hardware/platform support, success thresholds, and stack selection remain separate decisions.

---

## 2026-10-25 — ai-sdlc-bootstrap scaffold

**What changed**: Bootstrapped the AI-driven SDLC workflow on this repo via the `ai-sdlc-bootstrap` skill. Added agent-config layer (CLAUDE.md, AGENTS.md, GEMINI.md, .cursor/rules/dm-studio.mdc), `docs/agents/` triad, `CONTRIBUTING.md`, `docs/issues.md`, ADR template, language-neutral whitespace check (`make check`), and CI workflow.

**Why**: This project will be developed by humans + multiple AI agents across many sessions. Without the agent-config layer and a strict plan/review/commit-approval workflow, every session would start from zero. The scaffold installs the contract.

**What was rejected**: _(none — first scaffold)_

**What's next**: Begin Phase 1 work as tracked in `docs/issues.md`.

---

_Add new entries above this line. Format: `## YYYY-MM-DD — Short title`, followed by `What / Why / Rejected / Next` sub-headings._
