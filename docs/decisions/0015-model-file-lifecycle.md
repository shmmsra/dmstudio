# ADR-015: Reviewed Model File Removal and Cooperative Cancellation

**Date**: 2026-10-30
**Status**: Accepted
**Decider**: Shivam Mishra + Copilot (owner-approved DMS-013 lifecycle plan)

## Context

The ADR-012 component store publishes immutable checksum-addressed objects, but
the original ingestion UI exposed only completed local-import registrations.
Owner review found retained partials invisible and no way to remove partial or
completed downloads. A shared object can back multiple models and recipe setups;
deleting only one registration would leave stale availability, while deleting
user-owned original files would violate local-import preservation.

## Decision

Keep lifecycle semantics in `dmstudio-data` without a schema migration.
Inventory validated per-transfer staging paths, retaining legacy/orphan partial
visibility with metadata warnings. Expose active transfer snapshots through the
desktop adapter and use a cooperative cancellation token with a final-publication
fence. Stop the writer before deleting its partial data. Require confirmation
and a current removal review containing the actual path, size, ownership, and
affected model/recipe associations. Remove managed shared content and dependent
associations together; unregister original imports without touching their bytes.

Use shared store locks during transfers, managed copies, inventory inspection,
and reindexing; deletion takes a nonblocking exclusive store lock plus the
per-transfer lock where applicable. Keep lock files persistent to avoid inode
races. For managed deletion, move the object into a same-filesystem
`<sha256>.removed` staging tombstone, commit the registry transaction, then
unlink it. Restore on transaction failure. On store opening, recover tombstones:
restore objects still registered, otherwise finish disk cleanup. Report recovery
conflicts and cleanup failures explicitly.

## Rationale

This extends existing storage guarantees without implementing the separate
DMS-038 job queue. Revalidating the user's review inside the removal transaction
prevents stale or forged paths/affected-setup claims from authorizing a different
removal. Store locks prevent deletion racing an active writer or inventory
re-registration. Tombstones bridge filesystem and SQLite updates and provide
application-interruption recovery without pretending those systems share one
atomic transaction.

## Alternatives rejected

- **Hide partial files until completion**: leaves retained disk usage invisible.
- **Unlink an active writer's file immediately**: the writer could continue
  consuming disk or publish after a misleading deletion success.
- **Delete an object through one model registration without shared review**:
  silently breaks other entries and recipe dependencies.
- **Delete original imports from disk**: violates the preservation contract.
- **Introduce persisted jobs or rewrite HTTP asynchronously here**: expands the
  approved repair into DMS-038 rather than fixing the existing lifecycle.

## Consequences

- The file list polls partial inventory and distinguishes cancellation accepted
  from cleanup observed. Errors preserve visible entries and allow retry.
- The synchronous HTTP implementation remains cooperative: a blocking network
  operation must return before cancellation can stop the writer. Cancellation
  during final publication is refused; completed files can then be deleted.
- Shared-object deletion intentionally invalidates all reviewed affected setups;
  frontend dependency plans must refresh after library mutations.
- Store locking also covers inventory's managed-component indexing and legacy
  detection repair so those writes cannot resurrect removed objects.
- Tombstones support application-interruption recovery, not an additional
  power-loss durability guarantee. Recovery and disk-cleanup failures are visible.
- Persistent queued jobs, independent search during transfer, and a unified
  My models experience remain DMS-038; schema version stays 5.
