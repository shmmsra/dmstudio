# ADR-012: Verified Downloads and Content-Addressed Component Store

**Date**: 2026-10-29
**Status**: Accepted
**Decider**: Shivam Mishra + Copilot (session date)

## Context

DMS-011 needs durable component downloads that can survive supported network
interruptions, avoid duplicate model files, and preserve their source and
license provenance. The existing DMS-025 registry already has component and
source entities, but its source rows cannot refer to a standalone component.
The transfer/storage boundary must remain usable without Tauri so DMS-012 can
plan and fetch recipe bundles through the same implementation.

## Decision

Implement `ComponentStore` in the reusable `dmstudio-data` crate. Stream
HTTP(S) responses into a per-transfer staging file under app data, report
byte progress through a callback, and resume only when the server supports
byte ranges and supplies an ETag or Last-Modified validator. Validate optional
declared SHA-256 checksums and always calculate the content hash. Publish
verified files under a SHA-256 content-addressed path using an atomic
same-filesystem hard link, then register the component and its source,
revision, checksum, and license in SQLite schema version 2. Use per-transfer
file locks and SQLite transactions to make concurrent downloads safe. Refuse
URLs with embedded credentials or recognized credential-bearing query
parameters; catalog-specific credential handling and UI are separate work.

## Rationale

- Keeping transfer and registry semantics in `dmstudio-data` preserves the
  framework-independent boundary established by ADR-011.
- Content hashing lets different source URLs share one immutable stored file;
  atomic publication prevents readers from observing incomplete files.
- Range requests are safe only when bound to a stable server validator. If
  those conditions are absent, the implementation restarts rather than
  appending potentially unrelated bytes.
- SHA-256 validation detects corrupt or changed downloads when the source
  declares a checksum, while calculated hashes still provide stable local
  identity when no expected checksum is available.
- Progress callbacks keep the library independent of Tauri events and future
  UI decisions.

## Alternatives rejected

- **Store downloads under source filenames/URLs**: rejected because the same
  content may be named differently or shared by multiple models, and
  user-controlled path names create unnecessary path-handling risk.
- **Resume every interrupted response**: rejected because a byte range without
  a stable validator can combine bytes from different source revisions.
- **Implement downloads in Tauri commands**: rejected because it couples
  storage semantics to the desktop adapter and prevents DMS-012 from reusing
  the service independently.
- **Persist raw catalog credentials in download URLs**: rejected because
  URLs are stored as source provenance; credentials are kept separately from
  download records. Their persistence was later changed by
  [ADR-030](0030-local-catalog-credentials.md).

## Consequences

- The registry schema migrates from version 1 to 2 by adding an optional
  component reference to source records.
- `dmstudio-data` depends on the locked stable `reqwest`, `fs2`, and `sha2`
  crates. The download API is synchronous; callers must keep it off UI/event
  loops and can forward callback updates through their own event mechanism.
- Sources that do not advertise ranges and a validator remain downloadable,
  but interrupted transfers restart from byte zero.
- This ticket supplies the backend API only. Recipe planning, catalog
  discovery/authentication, download UI, and cancellation remain outside its
  scope.
