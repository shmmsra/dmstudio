# ADR-013: Recipe Component Requirements and Dependency Planning

**Date**: 2026-10-29
**Status**: Accepted
**Decider**: Shivam Mishra + Copilot (DMS-012)

## Context

DMS-007 schema version 1 records general source references but cannot bind a
source to a required component role or state the component's known size.
DMS-012 needs a deterministic plan that can compare recipe requirements with
the local component store, abstain when compatibility is uncertain, and show
the full plan before a user authorizes downloads.

## Decision

Introduce strict recipe schema major version 2 with explicit component
requirements. Each requirement has a unique ID, a supported component role,
an optional allowlisted source, and an optional known size. The resolver
matches local components only when source/checksum evidence supports the match;
uncertain, ambiguous, and source-less requirements remain explicit and block
download. Downloads are a separate operation that requires explicit user
confirmation and a plan unchanged from the one reviewed.

## Rationale

- Modeling dependencies separately from general source references makes their
  required role explicit and avoids inferring bundle structure from filenames.
- The new major version keeps strict deserialization: consumers cannot silently
  ignore new semantics, and version-1 recipes must be migrated.
- The plan can be reviewed and reproduced before any network side effect.
- Optional size and source data preserve unknowns instead of inventing facts.

## Alternatives rejected

- **Add role fields to the general `sources` list**: source metadata does not
  imply that a file is required for a model bundle.
- **Infer dependencies from filenames or architecture**: this could silently
  omit required files or associate incompatible components.
- **Treat any same-role local component as compatible**: role alone is not
  sufficient evidence; the planner must report uncertainty.

## Consequences

- The resolver accepts schema major version 2 only; recipe authors must
  explicitly migrate version-1 data.
- Initial candidate recipes with empty dependency lists remain incomplete and
  cannot authorize downloads. No real model-source or license claim is implied
  by the schema or test fixtures.
- Registry schema version 3 records recipe-revision/component associations.
- DMS-013 remains responsible for model import and catalog discovery; this
  decision does not add credentialed gated-source support.

## Addendum (2026-10-29): bundled catalog recipes

- A `checkpoint` role represents a single-file full checkpoint (for example
  SD 1.5 `.safetensors`). Registry schema version 4 widens the
  recipe-component role constraint; version-3 databases are rebuilt in place.
- The desktop embeds reviewed recipes from `recipes/` and its IPC accepts only a
  bundled recipe ID, never arbitrary recipe YAML, so a renderer cannot request
  downloads from unreviewed locations.
- Catalog plans need no detected model; downloads remain gated on an unchanged
  reviewed plan plus explicit confirmation, run one at a time, and report
  throttled byte progress. Cancellation is not provided yet.
- Progress reports `downloading`, `verifying`, and `saving` separately.
  Verification counts bytes checked and must finish before publication and
  registration. The development profile optimizes the SHA-256 crate so
  multi-gigabyte integrity checks remain practical; checks are never bypassed.
  A complete retained transfer is reverified locally rather than fetched again.
