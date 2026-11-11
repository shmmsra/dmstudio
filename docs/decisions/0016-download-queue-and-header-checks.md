# ADR-016: Persistent Download Queue and Header-Only Compatibility Checks

**Date**: 2026-10-30
**Status**: Accepted
**Decider**: Shivam Mishra + Copilot (owner-approved DMS-038 plan and UI revision)

## Context

DMS-013 downloads ran synchronously from the discovery UI, blocking search and
losing user-facing job state on restart. Owner review of the first DMS-038
pass also found that users could not tell whether a Hugging Face file was
usable until after downloading it (for example, TRELLIS 3D-mesh decoders that
DM Studio cannot use), and that local import relied only on drag-and-drop.

## Decision

1. **Persistent single-active queue.** Downloads are registry rows (schema v6
   `download_jobs`) processed FIFO by one backend worker sharing the existing
   `DownloadGate`. Job payloads store only source identity (repository,
   pinned revision, path, checksum, or approved recipe plan); credentials are
   read from the OS store when a job runs. Jobs active at shutdown become
   `interrupted` and require an explicit Retry; jobs still `queued` start after
   launch. Recipe retries accept only approved downloadable components that are
   now verified cached; any other plan change requires review again.
2. **Header-only compatibility checks before download.** The Hugging Face
   client reads bounded byte ranges at the pinned revision and runs the same
   resolver detection used for local files: SafeTensors reads the 8-byte length
   prefix and the declared JSON header (at most 16 MiB); GGUF reads 1 MiB and
   expands once to 16 MiB only when metadata is truncated. Checks run only when
   the user chooses **Check compatibility** (owner decision), covering at most
   24 files per request with selected files first. Results are advisory:
   unsupported files are labeled and warned about, not blocked.
3. **Native pickers from Rust.** `tauri-plugin-dialog` is invoked from a Rust
   command that returns selected paths; the webview receives no dialog
   permissions. The UI asks whether to keep originals in place or copy
   recognized models into managed storage after paths are chosen.

## Rationale

Backend ownership lets transfers survive UI navigation and keeps one writer at
a time, matching existing store locks. Requiring explicit retry after an
interrupted process avoids surprising network/disk use at launch. Header ranges
reuse the trusted resolver path, cost kilobytes for SafeTensors, and avoid
claiming support from repository metadata. Rust-side dialogs keep the IPC
surface to one narrow command, consistent with how the opener plugin is used.

## Alternatives rejected

- **Automatic resume of interrupted jobs**: surprising bandwidth and disk use;
  owner-approved scope required explicit Retry.
- **Parallel transfers**: conflicts with the single-writer store lock and adds
  little for multi-GiB files on one link.
- **Persisting tokens in job payloads**: duplicates secrets in download
  records; credentials remain separately stored as specified by
  [ADR-030](0030-local-catalog-credentials.md).
- **Trusting Hugging Face tags/pipeline metadata for compatibility**: tags are
  author-supplied and do not identify tensor layouts.
- **Checking automatically when details open**: the owner preferred an explicit
  action so viewing a model sends no file requests.
- **Checking when "Add to queue" is clicked**: the warning would arrive after
  the decision and slow the confirm action.
- **Blocking downloads of unsupported files**: users may download for other
  tools; DM Studio warns instead of refusing.
- **Granting the webview dialog/fs plugin permissions**: broader IPC surface
  than a single path-returning command.

## Consequences

- Interrupted, failed, and cancelled jobs stay listed with Retry; there is no
  clear-history action yet. Completed jobs are represented by their registered
  file instead of a separate queue row.
- Viewing a model makes no header requests until the user asks; checks may
  report "unknown" for gated files without a token or network failures.
- GGUF repositories with very large metadata can cost up to 16 MiB per checked
  file; the 24-file cap bounds worst-case reads.
- `tauri-plugin-dialog` (and its `tauri-plugin-fs` dependency) is now part of the
  desktop build.

## Inline transfer identity amendment (DMS-078, 2026-11-11)

Listings, enqueue/action responses, and progress events share an additive
allowlisted `source` object derived from the existing persisted payload.
Hugging Face identifies repository, pinned revision, file path, and checksum;
CivitAI identifies model, version, file ID, and checksum. Setup jobs identify
the recipe and retain aggregate progress. Raw job payloads, approval plans,
detection data, and credentials are not exposed by this object. Invalid
persisted payloads produce explicit command errors or local event-error logs.

Model details render progress and existing cancel/retry actions beside the
exact matching file, and prevent re-enqueueing an already-active selection.
Display names are never transfer identifiers. The existing stable queue
ordering and stale-response reconciliation remain in the parent Models view;
inline actions use the same commands and update path as Downloads.
Cancellation still disappears only after cleanup, and failed/interrupted jobs
retain Retry. The earlier cancelled-job-with-Retry consequence is superseded
by the owner-approved DMS-077 cancellation behavior.
No scheduler, parallelism, automatic-resume, throughput, or persisted schema
change is introduced.
