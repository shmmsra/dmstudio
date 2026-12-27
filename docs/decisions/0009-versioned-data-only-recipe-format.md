# ADR-009: Versioned Data-Only Recipe Format

**Date**: 2026-10-27
**Status**: Superseded by ADR-013
**Decider**: Shivam Mishra + Copilot (DMS-007)

## Context

DMS-007 requires a human-readable, versioned recipe format that can describe
architecture detection, component sources, runtime compatibility, and
generation constraints without becoming an executable plugin system. The
vision draft used YAML but left YAML vs TOML and recipe/app versioning open.
Recipes must be independently validated and must not imply model or runtime
support where evidence is missing.

## Decision

Use strict YAML with schema major version `1` for recipes. Recipes carry a
stable ID and immutable positive revision separately from the schema version,
declare resolver semantic-version compatibility and exact runtime build
identifiers, and use typed allowlists for sources, detection predicates,
parameters, and runtime flags. Reject unknown fields and unsupported values.
Only recipes with complete recorded validation and verified generation defaults
may carry `stable` status. Local imports remain untrusted regardless of their
declared status.

**DMS-030 amendment (2026-12-27)**: Recipes still declare resolver
compatibility, but the bundled-only resolver does not enforce it against its
own version ([ADR-023](0023-bundled-recipes-and-recipe-lock.md)). DMS-019
restores enforcement for remote and imported recipes.

## Rationale

- YAML is already the human-authored format in the vision draft and is
  well-suited to reviewable recipe data.
- Typed Rust deserialization with strict unknown-field rejection keeps the
  implementation's accepted data narrow; enum-based fields prevent a recipe
  from expressing arbitrary commands or detection code.
- A schema major, immutable recipe revision, resolver range, and explicit
  runtime identifiers separate schema evolution from recipe corrections and
  application releases.
- `yaml_serde` is used as the maintained Serde-compatible YAML implementation;
  runtime and source values remain data and are never executed by the parser.

## Alternatives rejected

- **TOML**: viable and explicit, but would diverge from the existing recipe
  draft and offers no material advantage for this nested recipe structure.
- **Permissive YAML with unknown fields ignored**: rejected because typos or
  unsupported fields could be mistaken for accepted behavior.
- **Executable hooks, arbitrary URLs, regexes, or arbitrary runtime arguments**:
  rejected because recipes are data, not plugins or authorization.
- **Treating a `stable` label as trust or support proof**: rejected; the label
  requires recorded validation, local imports stay untrusted, and DMS-029 owns
  cryptographic index verification.

## Consequences

- Recipe schema changes that alter accepted data require an explicit schema
  major-version decision; consumers must update rather than silently ignore
  unknown fields.
- DMS-012 supersedes the version-1 dependency representation with schema
  version 2; see [ADR-013](0013-recipe-component-requirements.md).
- Candidate recipes remain experimental until measured source/runtime settings
  and required validations exist. Unknown values stay unknown.
- DMS-009 can implement detection from the declarative predicates. DMS-012 and
  DMS-029 remain responsible for dependency resolution and trusted distribution.
- YAML parsing adds a maintained Rust dependency and strict typed fixtures to
  the resolver's test gate.

## References

- [DMS-007 recipe format specification](../recipe-format.md)
- [DMS-006 resolver contract](../resolver-contract.md)
- [ADR-005](0005-rust-tauri-inference-worker.md)
