# ADR-026: CivitAI Catalog Integration

**Date**: 2026-11-01
**Status**: Accepted
**Decider**: Shivam Mishra + Copilot (DMS-016)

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
  client. Search is limited to `types=Checkpoint` (20 results, most
  downloaded). Model details refuse any other type, so LoRA stays with DMS-020.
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
  DM Studio never shows CivitAI preview images.
- **Pinning and integrity**: a download job stores the model, version, and
  file IDs, the file name, and the published SHA-256. When it runs, it reads
  the model again. It refuses the file if the version or file was removed, the
  name or checksum changed, or the file is now blocked. The download is
  verified by SHA-256 before it is saved. Provenance records
  `source_type: civitai`, the version ID as the revision, and a summary of the
  creator's commercial-use permissions as the license.
- **Downloadable files**: only `Model`/`Pruned Model` files named `.safetensors`
  (format `SafeTensor`) or `.gguf` (format `GGUF`), with a published SHA-256,
  and with both scans reported `Success`. Pickle files, `.sft`, training data,
  VAEs, and unscanned files are listed with the reason they can't be
  downloaded.
- **Credentials**: `CatalogProvider::Civitai` stores the API key in the OS
  credential store as a separate entry (`civitai`). The downloader now binds
  each credential to its source type: a `huggingface` source may only send
  its token to `https://huggingface.co`, a `civitai` source only to
  `https://civitai.com`, and other sources receive none. The key travels only
  in the `Authorization` header. reqwest drops that header on the cross-host
  redirect to signed storage, so R2 never receives it. Search never sends the
  key.
- **Header checks**: "Check compatibility" reads byte ranges through the same
  pinned download URL (redirect included) and uses the same
  `detect_model_header` rules as Hugging Face and local files. File names and
  block reasons come from a fresh server-side read, not from the caller.
- **Search UI**: one search box queries both catalogs in parallel. Results are
  interleaved in one list with source badges (FR-1), and each catalog's
  failure is reported separately without hiding the other's results.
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
  apply. DM Studio only searches, inspects headers, and downloads files a user
  confirms. It does not mirror or bulk-download.
- CivitAI sources are not used in recipes or dependency plans. VAE, LoRA, and
  other resource types, OAuth, preview images, and pickle files remain out of
  scope.

## Alternatives considered

- **Filter on `nsfwLevel`**: rejected because it hides most popular general
  checkpoints, whose showcase images include mature ratings.
- **A source picker instead of a merged list**: rejected because FR-1 asks
  for a unified list with source badges.
- **Sending the key as a `token` query parameter**: rejected because query
  credentials leak into logs and redirects, and the downloader already rejects
  them.
