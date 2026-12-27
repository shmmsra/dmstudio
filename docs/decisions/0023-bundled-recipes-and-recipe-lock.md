# ADR-023: Bundled Recipes Pinned by a Recipe Lock for the First Release

**Date**: 2026-11-01
**Status**: Accepted
**Decider**: Shivam Mishra + Copilot (DMS-029)

## Context

DMS-029 requires minimum recipe trust for the first release. It allows two
options: verify a signed, versioned recipe index with snapshots and rollback,
or bundle recipes with the app and gate remote updates, recording which option
the release uses. The product vision places the public recipe repository,
signed index, and contributor flow in Phase 7 (DMS-019). No release hosting or
signing-key custody exists yet. The app already embeds its recipes and family
cards at build time, and its IPC accepts only bundled recipe IDs, never recipe
YAML.

The recipe format declares a published `(id, revision)` immutable, but nothing
enforced that. A bundled recipe could be edited in place, reverted to an older
revision, or left listing a runtime the app no longer pins, and every check
would still pass.

## Decision

The first release uses the **bundled** option. Recipes and family cards are
compiled into the app. The app performs no remote recipe updates and offers
no local recipe import; both stay gated until a signed index exists (DMS-019).

`recipes/index.lock.json` (schema version 1) pins the bundled data. It is an
append-only history of every released `(kind, id, revision, sha256)`, where
`kind` is `recipe` or `family` and the hash covers the exact YAML bytes.
`parse_recipe_lock` and `check_bundled_data` in `dmstudio-resolver` enforce it.
A `make check` test applies them to the app's embedded data and pinned
runtime and fails when bundled data:

- has bytes that differ from the locked hash for its revision (tampered);
- has a revision missing from the lock (stale lock);
- is older than the newest locked revision for its ID (rolled back);
- lists runtime versions that exclude the app's pinned runtime
  (incompatible);
- or when the lock pins data the app does not bundle.

**DMS-030 amendment (2026-12-27)**: The resolver no longer compares each
recipe's `resolver_compatibility` range with its own version. That version
is the app version, so every release bump rejected all bundled recipes even
though bundled data cannot drift from the app that compiles it in. The range
must still be well formed. Enforcement returns with remote recipes and local
imports in DMS-019.

A second test requires every YAML file in `recipes/` and `recipes/families/`
to be embedded, so no recipe data escapes the lock. A release is pinned by the
lock at its tagged commit.

## Rationale

- Recipes already ship inside the signed app binary (DMS-030), so the binary's
  signature covers them. A separate signature would add key custody and
  hosting with no new protection until recipes ship independently.
- The lock turns the immutability and rollback rules into enforced checks at
  the point where data enters a release, at little cost.
- Keeping the check in the resolver crate lets DMS-019 reuse the history and
  comparison logic for a signed index.
- Empty runtime versions mean "unknown" in the recipe format; detection-only
  family cards keep that meaning. Stable recipes and verified family cards must
  already list a version, so they must list the pinned one.

## Alternatives rejected

- **Signed index verification library now, unwired**: adds signature,
  snapshot, and rollback code that nothing in the release exercises, before
  the key and hosting decisions it depends on.
- **Full signed-index distribution with remote fetch, rollback UI, and local
  import**: requires hosting, key management, and UI not planned until Phase 7.
- **Checking the lock when the app starts**: the data is compiled in and
  cannot change after build, so the build-time gate is the point of control.
- **A top-level lock revision number**: the git commit of the lock already
  identifies the pinned set, and nothing could verify a manual counter.

## Consequences

- Changing a bundled recipe or family card requires a higher `revision` and a
  new lock entry with its SHA-256. Earlier entries stay in the lock.
- Updating the pinned runtime fails the gate until each bundled document that
  lists runtime versions is revised to include it.
- The tests cannot detect history entries deleted from the lock; code review
  must reject removals.
- Recipe changes reach users only through app releases. Release readiness
  (DMS-015) can confirm that remote recipe updates are gated.
- DMS-019 owns the signed index, its verification, last-verified snapshots,
  rollback, and local import with an untrusted-content warning.

## References

- [Recipe format: recipe lock](../recipe-format.md#recipe-lock-dms-029)
- [ADR-013](0013-recipe-component-requirements.md),
  [ADR-020](0020-model-family-settings-cards.md),
  [ADR-022](0022-output-parity-validation.md)
- [Product vision: lifecycle and trust contract](../dmstudio-product-vision.md#lifecycle-and-trust-contract)
