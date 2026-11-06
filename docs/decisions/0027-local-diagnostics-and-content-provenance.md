# ADR-027: Local diagnostics and source-based gallery content provenance

**Date**: 2026-11-02
**Status**: Accepted
**Decider**: Shivam Mishra + Copilot (approved implementation plan, 2026-11-02)
**Review amendment**: Owner approved automatic description images and requested
image-level manual mark/unmark controls in Create and Gallery on 2026-11-02.

**DMS-020 amendment**: Positive CivitAI evidence for any selected adapter or
base component also propagates to new output provenance and Gallery
annotations. This remains source evidence, not an image classification; see
[ADR-033](0033-lora-integration.md).

## Context

The owner requested persistent debugging information and a conservative way to
blur potentially mature gallery thumbnails. Existing worker stderr is bounded
crash evidence, not an application logging framework. CivitAI supplies a
model-level mature flag, but it does not classify generated images; imported
files and older outputs have no such evidence.

## Decision

Use the stable `log` facade with `tauri-plugin-log` v2 in the desktop shell.
Only the exact `dmstudio::diagnostics` target is persisted. Write deliberate
event names, success states, and durations, never arbitrary errors, prompts,
credentials, model paths, catalog text, or complete IPC payloads. The frontend
reports enum-only events and operation categories through a dedicated command;
it does not receive general-purpose plugin logging permission. Keep logs local
in the OS app log directory, rotate at approximately 2 MiB, and retain three
rotations plus the current file. Settings displays the location. Preserve the
existing bounded worker stderr channel without copying its contents to logs.

Registry schema v8 stores positive CivitAI mature-model evidence by SHA-256,
independently of library registration. Record it after validating the pinned
catalog entry and before publishing downloaded bytes. This preserves a
conservative label when the same bytes are reused, renamed, or re-imported.
New output metadata includes `contentRating`: `unknown` by default, or
`potential_nsfw` with source `civitai`. This is an additive schema-v1 PNG field;
old readers ignore it, and current readers default missing fields to Unknown.
Reviewing a CivitAI model also refreshes this evidence, so old downloads do not
need another weight transfer. Gallery can show checksum-linked source evidence
alongside an older PNG's original metadata, explicitly identifying the update.
Existing PNGs are not rewritten. Blurring is default-on, affects only flagged
gallery thumbnails, and is separate from mature-catalog discovery. Selected
previews intentionally remain clear.

Registry schema v9 stores manual image-level overrides, keyed by saved file name
and bound to its byte size and modification time. Replacing a file does not
inherit an old annotation. An explicit true/false override takes precedence over
source-based warnings for that image's display only. Mark/unmark checkboxes appear
below completed Create results and in Gallery; changes synchronize between the
two. Manual marks do not propagate to other images using the same model. An
explicit unmark is not a content-safety assessment. Deleting an output removes
the corresponding override. DMS-068 later advances the registry to schema v10
for local catalog credentials (ADR-030).
its annotation. Sidecars do not travel with exported/renamed PNGs; embedded
generation provenance remains unchanged.

Catalog descriptions are untrusted rich content. `react-markdown` and
`remark-gfm` parse Markdown; `rehype-raw` parses HTML, then `rehype-sanitize`
applies its allowlist before React rendering. Scripts, styles, frames, handlers
and unsafe URL schemes are not mounted. User-clicked links pass through a
validating native HTTPS opener. Image/link URLs reject embedded credentials and
obvious local hosts/IP literals. Description images load automatically at the
owner's explicit request, without referrers or app catalog tokens. Images can
contact third-party hosts; this is a deliberate change from the original
text-only policy, not an assurance against tracking by image hosts. Failed or
unsupported images show placeholders. No executable embeds/video are supported.
Hugging Face model-card text is fetched separately
from file details, pinned to the selected revision, and bounded to 256 KiB.
The rich renderer additionally rejects descriptions exceeding 256 Ki characters.
The pane waits for both metadata and the card request to settle before revealing
description/error and file controls together. Missing/oversized/unreadable cards
are explicit and do not prevent using files. The owner's follow-up native review
rejected the nested description scroller. Descriptions and Files now flow in one
pane-level vertical scroll area; code and tables may scroll horizontally within
their own bounds, never widening the pane. No embedded source website or scraping
fallback is used. Missing descriptions are omitted, and the generic "About this
model" heading is removed. Stable React renderer identities preserve loaded
illustrations and failed-image state when surrounding controls update.

## Rationale

Controlled diagnostics provide actionable lifecycle/timing evidence without
turning logs into a second store of private generation inputs. Reusing the
Tauri logging plugin avoids a custom file writer and rotation implementation.
Checksum-linked source evidence survives local file lifecycle changes while
clearly separating a model-level warning from an image-level classification.
Sanitized formatting preserves document structure without mounting active HTML.
Explicit per-image controls cover source-rating gaps without pretending to
classify pixels. The public CivitAI entry serving `nsfw_v10.safetensors` reports
`nsfw: false` and `nsfwLevel: 1`; the filename and generated nudity cannot be
derived from the source flag. `nsfwLevel` remains a showcase aggregate, not a
substitute for the model-level mature flag.

## Alternatives rejected

- **Persist raw console/IPC/worker output**: can expose secrets, prompts, paths,
  or third-party messages; retain only explicit event categories.
- **Image classifier or keyword guessing**: adds models, performance costs, and
  false assurance without validated coverage.
- **Treat missing source flags as safe**: unsupported by the available evidence.
- **Rewrite existing PNGs**: destructive and cannot reconstruct missing provenance.
- **Model-level manual overrides**: owner explicitly requested per-image controls.
- **Blur selected previews**: conflicts with the owner's explicit interaction.
- **Render arbitrary active HTML**: retain a sanitizer boundary instead.
- **Opt-in-only description images**: initially proposed, but the owner explicitly
  chose automatic loading during native review.

## Consequences

Debugging detailed worker failures still requires the separate stderr diagnostic;
local application logs intentionally provide categories, not sensitive stacks.
Content warnings can overflag benign outputs and miss mature images from unrated
models. Old downloads remain Unknown until positive source evidence is recorded
by reviewing the source or downloading, or the owner marks a particular image.
Old PNGs always keep their original metadata; local annotations supplement their
presentation and can be lost when moving/exporting files or removing the registry.
No content-safety guarantee follows from an unblurred thumbnail.
