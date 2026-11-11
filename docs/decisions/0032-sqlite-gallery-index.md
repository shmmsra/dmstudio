# ADR-032: SQLite Gallery Index with Portable PNG Metadata

**Date**: 2026-11-05
**Status**: Accepted; amends ADR-021's listing/storage decision
**Decider**: Shivam Mishra + Copilot (owner-approved expanded DMS-067 plan)

**DMS-020 amendment**: Registry schema v15 stores full v2 adapter metadata in
a transactional companion table. The legacy column contains an unsupported-v2
sentinel so an older already-running reader cannot silently drop adapter
fields. Missing or stale companions fail explicitly and Sync folder can repair
them from the PNG. See [ADR-033](0033-lora-integration.md).

## Context

The owner replaced DMS-067's collapsed NSFW section with Gallery filters and
sorting, and requested a database-backed image inventory instead of routine
folder scans. ADR-021 originally enumerated all output PNGs and read their
headers on every Gallery listing. The owner explicitly requires images to
retain their embedded generation information and forbids storing image bytes
in the database.

## Decision

The existing SQLite registry, schema v14, stores image filenames, dimensions,
size/modification time, creation time, and typed metadata JSON. It stores no
image BLOBs, binary data, base64 images, or absolute output paths. PNGs remain
on disk; both the `dmstudio` and interoperability `parameters` chunks continue
to be written during generation, unchanged by indexing or rating controls.
Existing source-rating evidence and image-level overrides are applied when
reading the index rather than duplicated into cached effective ratings.

Existing outputs are imported once on first use, with a persistent
initialization marker. Ordinary listings and subsequent launches read SQLite,
not the directory or all PNG headers. New generation outputs are journaled,
atomically saved using the existing PNG writer, and indexed before completion
is announced. Confirmed in-app deletions journal the filename before removing
the file and its index/override records. A pending operation is reconciled
against its named file on the next listing: a published file is indexed, a
removed file is removed from the index, and an interrupted deletion that left
the file intact retains the image. Errors remain visible and pending records
remain recoverable; a PNG is never deleted just because indexing failed.

An explicit **Sync folder** action reconciles externally added, changed, or
deleted files. After initial import this is the only full directory scan.
Metadata is reused for entries whose size and millisecond modification time
are unchanged; unreadable entries are retried. Directory/entry enumeration
failures do not replace the index. Reconciliation publishes in one SQLite
transaction. A mutex shared by the application's registry clones serializes
initialization, synchronization, publication, and deletion. This coordination
is scoped to one running application, not arbitrary external writers.

Gallery filters and sort order are applied to the loaded inventory before
48-item pagination. Include NSFW initially follows the inverse of the blur
preference, then an explicit user choice remains independent until Reset
filters or app restart. Models are identified by recorded name, architecture,
and component checksums, with Unknown model for unavailable metadata.
Sort choices are creation date, model name, and effective NSFW status;
direction is a separate visible button, not a hidden repeated-selection gesture.
Equal keys use newest creation time and filename for deterministic ordering.
Unknown/unmarked never means assessed safe.

### Responsive previews amendment (2026-11-11)

The owner reported delayed Gallery tab switches and approved independent card
and detail loading. Cards now request JPEG thumbnails bounded to 256 pixels
on their longest side, without upscaling. PNG decoding/resizing/encoding runs
on the native blocking pool, with 64 MiB encoded and 128 MiB decoded limits.
The inventory remains metadata-only; no pixels or thumbnails enter SQLite.

Cards within two viewport heights above and below the visible area request
and retain thumbnails. This owner-requested buffer replaces the initial
240-pixel margin to avoid repeated loaders during nearby back-scrolling,
and updates when the pane or window resizes. The observer root is the
Gallery results scrolling pane, not the outer window: a window-root margin
does not bypass the nested pane's clipping. A Gallery-local queue permits three
image requests at once; leaving this buffer or hiding Gallery drops queued
requests and ignores/releases in-flight results.
Cards and selected details own blob URLs rather than encoding full PNGs as
base64 on the UI thread. URLs are revoked when their view leaves, changes,
or unmounts. There is no unbounded cross-view image cache; buffered components
retain their own previews. Full originals load only for details/View larger.
Sync folder remounts image views so changed files cannot reuse stale previews.
Loading placeholders preserve geometry, show progress through image decoding,
and report read/display errors locally instead of blocking navigation.

## Rationale

Database listings avoid repeated filesystem/PNG-header work while preserving
portable, self-describing images. A small filename journal makes the
filesystem/database boundary recoverable without routine full scans.
Explicit synchronization avoids new filesystem-watcher dependencies and
keeps reconciliation deliberate. Existing file validation still applies to
image reads, details, re-run checks, and deletion.

## Alternatives rejected

- **Store image pixels in SQLite**: expressly rejected by the owner.
- **Remove embedded metadata once indexed**: expressly rejected; copied images
  must remain self-describing.
- **Scan on every visit or restart**: defeats the requested database inventory.
- **Automatic filesystem watchers**: additional lifecycle/dependency scope,
  unnecessary for app-managed outputs and explicit external synchronization.
- **Collapsed NSFW groups**: superseded by the owner's filter/sort UX.
- **SQL-side filtering/pagination and a persistent thumbnail cache**: deferred.
  The responsive-previews amendment replaces full PNG card reads with on-demand
  bounded thumbnails without adding cache files or database image bytes.

## Consequences

- The index is a recoverable local inventory, not a replacement for PNG metadata.
- External changes can leave listings stale until Sync folder. Individual
  file access reports missing/unreadable files rather than returning fake images.
- Changes preserving both size and millisecond modification time may evade
  the lightweight cache comparison; image bytes are not hashed on each sync.
- Index corruption/write errors are explicit. Existing registry corruption
  recovery creates a new uninitialized index, allowing a fresh initial import.
- Model/source-rating changes remain independent of PNG bytes and cached metadata.
- Persistent job/session history (DMS-070), SQL-side browsing, filesystem watching,
  storage relocation, and persistent thumbnail caching remain separate work.
