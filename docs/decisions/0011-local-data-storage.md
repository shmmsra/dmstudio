# ADR-011: Local Registry, Settings, and Credential Storage

**Date**: 2026-10-29
**Status**: Superseded by ADR-030
**Decider**: Shivam Mishra + Copilot (session date)

## Context

DMS-025 needs durable local model metadata and user preferences, migrations and
recovery behavior, and catalog credentials that are not written to ordinary
application files. The app must keep its core local-data logic independent of
Tauri while obtaining platform-specific data/cache paths from Tauri.

## Decision

Implement local persistence in the reusable `dmstudio-data` crate. Use SQLite
with bundled SQLite and transactional, `user_version`-based schema migrations
under Tauri's per-user app-data directory; keep cache data in the separate
per-user app-cache directory. Store typed user preferences in SQLite and
catalog secrets through the OS credential store using the Rust `keyring` API.
If the database is corrupt, preserve it under a unique `.corrupt-*` name and
initialize a clean registry, reporting the backup path through a Tauri command.
Never fall back to plaintext credential storage.

The initial registry schema records models and statuses, content-addressed
components and statuses, model/component associations, source provenance,
recipe revisions, detection evidence, and typed user preferences. Schema
changes increment `PRAGMA user_version` and apply transactionally.

## Rationale

- SQLite is suitable for the local relational registry and transactions while
  keeping the app offline-capable.
- Tauri's app-data and app-cache resolvers follow platform conventions without
  hard-coding OS paths into the reusable crate.
- The OS credential service avoids storing tokens alongside ordinary settings.
  IPC only sets or removes the initial Hugging Face token; it does not return
  its value to the UI. CivitAI credentials remain future work with that catalog.
- Keeping the repository in a responsibility-specific crate makes migrations,
  settings persistence, and recovery testable without launching the desktop.
- Retaining corrupt database bytes provides a recovery trail instead of
  silently discarding user data.

## Alternatives rejected

- **Plaintext settings/config files for credentials**: rejected because a
  catalog token must not be written to ordinary application data or logs.
- **Tauri-only storage implementation**: rejected because it couples registry
  semantics and migrations to the desktop adapter and makes focused tests
  harder.
- **Delete and recreate a corrupt database**: rejected because it would
  discard potentially recoverable registry data without notice.

## Consequences

- The native credential store must be available when catalog credentials are
  used. Errors are surfaced; there is no insecure fallback.
- macOS and Windows use their native credential services; Linux uses the
  configured Secret Service backend and requires an available desktop secret
  service at runtime.
- The application creates its data and cache directories at startup. A corrupt
  registry starts fresh only after preserving the original and exposes the
  backup location for user recovery.
- Registry entity CRUD and model-file storage are added by the ingestion and
  download tickets that consume this schema.
