# ADR-026: CivitAI Catalog Integration

**Date**: 2026-11-01
**Status**: Accepted
**Decider**: Shivam Mishra + Copilot (DMS-016)

**DMS-020 amendment**: [ADR-033](0033-lora-integration.md) adds a separate
LoRA search and SafeTensors-only adapter downloads while preserving checkpoint
search and the existing mature, pinning, scan, credential, and permission
rules. Family declarations remain unverified hints. Example LoRAs are
disclosed but never applied automatically.

## Context

The vision (FR-1, FR-7, §16 item 5) calls for CivitAI search next to Hugging
Face, an NSFW filter that is on by default, and API-key handling for files
that need sign-in. DMS-013 deliberately left CivitAI out. A live probe of the
public REST API on 2026-11-01 found:

- `GET /api/v1/models` and `/api/v1/models/{id}` work without a key. They
  return models → versions → files with a SHA-256, size, declared format
  (`SafeTensor`, `PickleTensor`, `GGUF`, `Other`), precision, and pickle and
  virus scan results.
- Each file has a pinned URL,
  `https://civitai.com/api/download/models/{versionId}?fileId={fileId}`. It
  redirects (307) to a signed Cloudflare R2 URL that honors `Range`.
- Creators may require sign-in to download (HTTP 401, "The creator of this
  asset requires you to be logged in"), or limit a version to early access
  (403). In the DMS-016 corpus, 18 of 45 files required sign-in.
- The model-level `nsfw` flag is separate from `nsfwLevel`, a rating
  bitmask of showcase images. Mainstream checkpoints such as DreamShaper are
  `nsfw: false` but `nsfwLevel: 15`.
- Licensing is a set of creator permissions (`allowCommercialUse`, etc.), not
  an SPDX license.

## Decision

- **Client**: a `CivitaiClient` in `dmstudio-data` mirrors the Hugging Face
  client. The original merged search uses `types=Checkpoint` (20 results, most
  downloaded); DMS-020 adds a separate `types=LORA` search. Model details
  accept those two types, not arbitrary resources.
  Responses are capped at 32 MiB, and IDs must be positive integers no larger
  than 2^53−1. Errors are specific to CivitAI: 401 means "save a CivitAI API
  key", 403 means early access or no permission, 404, 429 means rate limited,
  and invalid data is reported as such. No error includes the key.
- **Mature content (FR-7)**: the user setting
  `showMatureCatalogResults` is off by default. While off, search sends
  `nsfw=false` and also drops any result CivitAI flags `nsfw: true`. Model
  details, compatibility checks, and queued downloads refuse a flagged model,
  so a hidden model cannot be opened or downloaded directly. The filter uses
  the model flag, not `nsfwLevel`, which would hide mainstream checkpoints.
  DMS-065 adds selected-version example images. Their own `nsfwLevel` is
  independent evidence: positive values use the existing mature-thumbnail
  blur preference, missing ratings stay Unknown, and intentionally opening an
  image reveals it with its rating shown. Neither the model flag nor the image
  rating is an independent safety assessment.
- **Pinning and integrity**: a download job stores the model, version, and
  file IDs, the file name, and the published SHA-256. When it runs, it reads
  the model again. It refuses the file if the version or file was removed, the
  name or checksum changed, or the file is now blocked. The download is
  verified by SHA-256 before it is saved. Provenance records
  `source_type: civitai`, the version ID as the revision, and a summary of the
  creator's commercial-use permissions as the license.
- **Downloadable files**: eligible checkpoint `Model`/`Pruned Model` files
  may be `.safetensors` (format `SafeTensor`) or `.gguf` (format `GGUF`);
  LoRA adapters must be `.safetensors`/`SafeTensor`. Both require a published
  SHA-256 and both scans reported `Success`. Pickle files, `.sft`, training
  data, VAEs, GGUF adapters, and unscanned files are listed with the reason
  they can't be downloaded.
- **Credentials**: `CatalogProvider::Civitai` stores the API key in its own
  row in the local SQLite registry, as specified by
  [ADR-030](0030-local-catalog-credentials.md). The downloader binds each
  credential to its source type: a `huggingface` source may only send
  its token to `https://huggingface.co`, a `civitai` source only to
  `https://civitai.com`, and other sources receive none. The key travels only
  in the `Authorization` header. reqwest drops that header on the cross-host
  redirect to signed storage, so R2 never receives it. Search never sends the
  key.
- **Header checks**: "Check compatibility" reads byte ranges through the same
  pinned download URL (redirect included) and uses the same
  `detect_model_header` rules as Hugging Face and local files for checkpoints,
  or the bounded LoRA detector for adapters. File names and block reasons
  come from a fresh server-side read, not from the caller.
- **Search UI**: checkpoint mode queries both catalogs in parallel. Results
  are interleaved in one list with source badges (FR-1), and each catalog's
  failure is reported separately without hiding the other's results. The
  separate LoRA mode searches CivitAI only.
- **Version examples and remote re-runs (DMS-065)**: examples are fetched
  lazily from the selected version endpoint after confirming that version
  belongs to the selected model. The response is bounded to 24 images and
  validated before reaching the UI; image URLs must use HTTPS on
  `image.civitai.com`, and image requests send no referrer. Metadata is shown
  only when supplied by CivitAI. Examples appear together in a horizontally
  scrollable strip, without previous/next buttons or autoplay. Optional
  malformed metadata does not hide otherwise valid images: display explicit
  warnings. Numeric strings for supported settings are
  normalized; out-of-range seeds are displayed losslessly as text and cannot
  be re-run locally. URL, response, image-count, dimension, rating, text, and
  resource-count bounds remain enforced. The shared viewer contains portrait
  and landscape images within a viewport-bounded stage, scrolls information
  independently, and uses an accessible X close control. It is portaled to
  the document body outside background scroll panes, locks body/root overflow
  while open, and contains information-pane overscroll. Closing restores
  prior overflow values and focus.
  The rating bound is 31, covering CivitAI's public rating bits 1, 2, 4, 8,
  and 16; the Blocked bit 32 remains excluded
  ([upstream definitions](https://github.com/civitai/civitai/blob/main/src/server/common/enums.ts)).
  **Owner-approved best-effort re-run amendment**: the original exact-model
  blocking policy is superseded. Prefer the exact ready local checkpoint
  identified by source AutoV2 and version-file SHA-256; otherwise choose the
  first ready local model and explicitly disclose the substitution. Copy each
  compatible parameter independently, including valid non-preset dimensions.
  Missing/unsupported controls use local defaults with notices; missing text
  stays blank, and missing/unsupported seeds use random with a notice while
  the original metadata remains unchanged. Known combined sampler/scheduler
  names are mapped conservatively, never replacing an unknown algorithm with
  a different one. Additional example resources, including LoRAs, are
  disclosed but not applied automatically. With no ready model, retain source metadata and
  editable text in Create and disable Generate. Create rechecks current
  availability/capabilities on entry and remaps source controls when a model
  becomes ready, retaining edited text/seed. Explicitly choosing another model
  preserves all current controls; incompatible settings remain visible and
  must be corrected before generation.
  Availability-read failures remain explicit errors, not an empty model list.
  The action never downloads or starts generation; the user reviews and
  explicitly selects Generate. This amendment does not change Gallery policy
  or the remaining explicit Models-tab launch behavior tracked by DMS-066.
- **Create review workspace (DMS-065 owner follow-up)**: session history sits
  left, the preview in the center, and generation controls right. Bound the
  workspace to the available window height, including native title-bar space;
  scroll panes independently rather than the whole Create tab. Generate sits
  in a non-scrolling controls footer. Cap live/output preview height at
  `min(52dvh, 560px)` with contain scaling; retain View larger. Offer only
  model-provided Square/Portrait/Landscape presets followed by editable
  Width/Height inputs honoring model bounds and dimension multiples.
  Custom source dimensions populate the same inputs, not an extra preset.
  Collapse preparation notes and non-blocking warnings by default with a
  count and short source status; keep blocking errors visible.
- **Registry**: schema v7 rebuilds `download_jobs` to allow the
  `civitai_file` kind and preserves existing rows and their order.

## Consequences

- CivitAI results go through the same detection and usability rules as other
  sources. The creator-declared base model is shown only as a hint.
- Coverage is measured separately for CivitAI with the ignored
  `live_civitai_detection_coverage` test. Results are recorded in the
  [DMS-016 manual test](../manual-testing.md#dms-016-civitai-search-and-downloads).
- CivitAI's API terms apply: keys are account-scoped and revocable, creators'
  permissions and download requirements must be respected, and rate limits
  apply. DM Studio searches, inspects headers, shows selected-version example
  images, and downloads files a user confirms. It does not mirror or
  bulk-download.
- CivitAI sources are not used in recipes or dependency plans. The original
  DMS-016 scope excluded VAE and other resource types, OAuth, and pickle files;
  [ADR-040](0040-reusable-generation-setups.md) amends catalog discovery to add
  Checkpoint, VAE, and LoRA search categories. CivitAI has no separate
  diffusion-model or text-encoder category. VAE results remain components, not
  standalone generation models, and downloads retain the existing file
  safety, checksum, and explicit-confirmation requirements. LoRA eligibility
  remains governed by [ADR-033](0033-lora-integration.md).

## Alternatives considered

- **Filter on `nsfwLevel`**: rejected because it hides most popular general
  checkpoints, whose showcase images include mature ratings.
- **A source picker instead of a merged list**: rejected because FR-1 asks
  for a unified list with source badges.
- **Sending the key as a `token` query parameter**: rejected because query
  credentials leak into logs and redirects, and the downloader already rejects
  them.
