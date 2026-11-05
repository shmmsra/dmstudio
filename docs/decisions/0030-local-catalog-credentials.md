# ADR-030: Disk-backed local catalog credentials

**Date**: 2026-11-05
**Status**: Accepted
**Decider**: Shivam Mishra + Copilot (session date)

## Context

DMS-068 replaces OS credential-store access because repeated Keychain prompts
disrupt catalog use. Hugging Face and CivitAI credentials must remain separate,
durable across launches, and available to catalog operations without reading
secrets into the frontend. The owner accepts local disk storage and chose to
have users re-enter existing credentials rather than import them from Keychain.

## Decision

Store each provider's credential in a separate row in a `catalog_credentials`
table in the existing SQLite registry under Tauri's platform-resolved
`com.dmstudio.desktop` app-data directory. Use transactional writes and restrict
the app-data directory to the current user on Unix; on Windows, use the
per-user ACLs of Tauri's app-data location. Do not encrypt the values or access
the OS credential store. After upgrade, users re-enter keys; existing Keychain
entries are neither read nor deleted. Never return credential values to the
frontend or include them in logs, and retain the existing provider-bound
network restrictions.

## Rationale

- The existing registry already has transactional persistence and lives in the
  required per-user app-data location.
- A separate provider key preserves independent save, replace, status, and
  remove behavior without adding a credential file format or another path.
- Re-entry avoids requiring Keychain access during normal operation or adding a
  one-time import path that would still depend on the OS credential service.
- Restrictive app-data access reduces exposure to other local accounts, while
  honestly acknowledging that disk storage is not protected by Keychain.

## Alternatives rejected

- **Continue using the OS credential service**: rejected because repeated
  credential prompts disrupt normal catalog use.
- **Import existing Keychain entries**: rejected in favor of asking users to
  re-enter credentials, avoiding Keychain access and migration failure states.
- **A separate credentials file**: rejected because the existing SQLite
  registry provides transactional writes and the same app-data boundary.
- **Encrypt with a new application-managed key**: rejected because this would
  require a key-protection mechanism and recreate the OS credential dependency.

## Consequences

- Catalog keys are stored on disk in the SQLite registry and are not protected
  by Keychain or another OS credential manager. Anyone with access to the
  user's app-data files or their backups may be able to read them.
- Existing keys are not migrated and remain untouched in the OS credential
  store; users must enter them again after upgrading.
- Credential reads and writes no longer require a keychain/Secret Service
  provider. Database and filesystem failures remain explicit errors.
- SQLite schema version 10 adds the credential table transactionally.
