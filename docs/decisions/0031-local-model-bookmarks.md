# ADR-031: Local model bookmarks

**Date**: 2026-11-05
**Status**: Accepted
**Decider**: Shivam Mishra + Copilot (session date)

## Context

DMS-069 needs persistent model bookmarks across catalog discovery and My models
without requiring a download or a catalog account. A model can have many
versions and files, and the same bytes can appear locally or in multiple
catalogs. The existing default-off CivitAI mature-content setting must also
apply to cached bookmarks and asynchronous catalog responses.

## Decision

Store bookmarks and relevant catalog-file evidence in the existing
`registry.sqlite3` under per-user app data. Schema v11 adds bookmark and
catalog-file tables; v12 adds persistent ordering tokens for catalog
observations; v13 migrates file bookmarks to model pages and tracks automatic
download-bookmark events. The accessible control is a star, with a separate Bookmarks view.
Hugging Face identity is the whole repository, CivitAI identity is the whole
model, and curated setups use recipe IDs. Individual files are not bookmark
targets in the app.

Automatically bookmark a source model page after a file download succeeds.
Backfill existing verified download provenance once. Persist processed download
events so manually removing a star survives restart; a new download from the
page may bookmark it again. Never infer a page from a filename or merge distinct
providers. Convert legacy file bookmarks only when their checksum/provenance
identifies one model unambiguously; unlinked files remain in My models, not
Bookmarks. No model files or import records are removed by this migration.

Show Downloaded when a registered file from verified download provenance is
currently available at its recorded size. This is not a new checksum check,
complete-setup readiness, or compatibility guarantee. Removing files clears
that badge but retains the bookmark. Remove the repetitive Last saved row
label; explain cached metadata when a detail request fails offline.
Unbookmarking never removes a file. Star and close controls use 40-pixel hit
targets and explicit 20-pixel SVG icons.

CivitAI bookmarks and links marked mature or with unknown maturity are hidden
when mature catalog results are disabled. Catalog requests reserve ordering
tokens before network access; older responses cannot overwrite later accepted
observations or bookmark mutations. When a newly mature detail cannot be saved,
the current app session hides it immediately and reports the storage failure.
A later successfully recorded safe observation may make it visible again;
an earlier in-flight safe response cannot clear a newer session block.
If a visibility read fails after a CivitAI response arrives, the affected
model IDs are withheld from cached views for the session while the error is
reported. Filtered mature search results likewise carry only their IDs so
stale bookmarks can be hidden even if updating the registry failed.

## Rationale

- The existing local registry supports transactional persistence and the same
  app-data lifetime as the rest of the library, without another service.
- Model-level identity prevents one bookmark per remote version while keeping
  source-specific identities explicit.
- Download provenance saves the source page without requiring file-level
  bookmarks or guessing a relationship from display names.
- Last-saved metadata keeps bookmarks useful offline without claiming that a
  model remains available or supported.
- Ordered observations prevent stale network responses from restoring old
  metadata or weakening mature-content visibility.

## Alternatives rejected

- **Browser storage or provider favourites**: not shared with the registry,
  dependent on a webview/account, and less useful for offline local files.
- **Per-version bookmarks**: creates duplicates and conflicts with a single
  model-level star across versions.
- **Individual-file bookmarks**: the owner prefers bookmarking the source
  model page, including automatically after downloads.
- **Name-based or automatic cross-provider merging**: cannot establish model
  identity reliably and can conflate unrelated or ambiguous sources.
- **Caching every catalog search**: stores unnecessary browsing activity;
  observation evidence is retained only for saved models or local matches.

## Consequences

- Schema migration preserves existing registry data; bookmark errors are
  visible and failed writes are not presented as successful.
- Existing downloads without cached page metadata initially use a provider
  identity as their name. CivitAI pages with unknown maturity remain hidden
  while mature results are disabled until a successful detail observation.
- Processed download-event records preserve explicit unstar choices. The
  Downloaded badge can disappear when a file is removed without removing the
  source-page bookmark.
- Bookmarks appear newest first by creation time; a new star after an unstar
  becomes the newest entry, while metadata refreshes do not change the order.
- Bookmarks do not download files, confer access, or certify compatibility.
  Their display metadata can be stale or refer to a removed remote model.
- A registry write failure cannot persist a newly learned mature flag across an
  app restart. The current session fails closed and reports the failure;
  restore local storage and retry to persist the observation.
- Windows and Linux remain subject to native-device verification.

## Model-page library amendment (DMS-078, 2026-11-11)

My models groups registered files by their verified source page, rather than
using bookmarks as its inventory. The snapshot additionally exposes
`downloadedPages` derived from completed-download/source provenance even when
the star was removed or a registered file is currently missing. Existing
per-page `fileHashes` expose registered files with verified checksum associations,
including encoders shared by several pages. Library membership/counts and offline
local-file fallback use these associations; the exclusive `links` contract remains
unchanged for bookmark disambiguation. Shared bytes may appear under each relevant
page without duplicating storage. Files with no known source page remain accessible
as individual entries.
The existing Downloaded badge still requires an available file and does not
become a completeness claim. Group ordering follows the newest associated
file's added time; bookmark ordering remains unchanged.

No schema migration or new browsing-history cache is required. Saved page
metadata is reused when present; otherwise the provider identity is shown.
CivitAI unknown/mature visibility filtering and current-session blocks apply
equally to downloaded pages and bookmarks. Removing a star never removes a
library entry, and listing the library never creates a new star.

Files appear first in shared catalog/setup details. Local controls expand
in place; registered files absent from the selected version/current catalog
remain in a separate local-files section, also usable on explicit catalog
failure. Additional local fit details mount only while expanded. A provider
link-out icon precedes Close and retains an accessible provider-specific label.
Setup required-file navigation prefers the dependency's explicit source page,
with the matching local file expanded and focused. Without an explicit source,
only an exclusive verified association may choose the page; ambiguous/unassociated
files retain standalone access rather than guessing an origin.
