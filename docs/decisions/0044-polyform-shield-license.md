# ADR-044: PolyForm Shield 1.0.0 project license

**Date**: 2026-12-21
**Status**: Superseded by [ADR-045](0045-polyform-strict-license.md)
**Decider**: Shivam Mishra (owner) + Copilot (2026-12-21 session)

## Context

The bootstrap added an MIT `LICENSE`, and DMS-023 retained it while the
repository was private. The owner now intends to make the repository public
but does not want competitors to use the code to provide competing products.
MIT permits that use.

The repository had always been private and had never been shared or
distributed, so no one had received the MIT terms. Publishing the existing
history unchanged would still have distributed every earlier snapshot with an
MIT `LICENSE` file.

## Decision

License DM Studio under [PolyForm Shield
1.0.0](https://polyformproject.org/licenses/shield/1.0.0), with the required
notice `Required Notice: Copyright (c) 2026 Shivam Mishra` at the top of
`LICENSE`. The Cargo workspace uses the SPDX identifier
`PolyForm-Shield-1.0.0`.

Before publication, `main`'s history was rewritten so every commit that
contains a `LICENSE` carries the Shield text instead of MIT. The README
license line, the Cargo `license` field and the repository-map comment in
`docs/agents/OVERVIEW.md` were changed in every commit where they exist.
Citations of earlier `main` commits in Markdown documents were updated to the
rewritten IDs. Commit authors, committers, timestamps, messages and all other
content are unchanged. The unpublished `v0.1.0` tag and
`dms-062-batched-cfg` branch were deleted. Earlier documents that record the
decision to keep MIT remain as history; this ADR supersedes them.

## Rationale

Shield allows any use, including commercial use, except providing a product
that competes with the software or with a licensor product that uses it.
That matches the owner's goal: people can study, run, modify and experiment
with DM Studio, and businesses can use it in noncompeting ways. It is a
standard, plainly written license rather than custom terms.

Rewriting the unpublished history keeps the project's full history in one
repository without publishing any revision whose `LICENSE` file grants MIT
rights.

## Alternatives rejected

- **Keep MIT**: allows competitors to ship DM Studio or derived products.
- **PolyForm Noncommercial 1.0.0**: blocks all commercial use, including
  noncompeting use, which is broader than needed.
- **Functional Source License (FSL-1.1-MIT)**: each version becomes MIT after
  two years, so the restriction expires.
- **Business Source License 1.1**: requires an Additional Use Grant and
  changes each version to a GPL-compatible license within four years.
- **Creative Commons BY-NC**: Creative Commons recommends against its licenses
  for software.
- **Change the license in a new commit only**: publishing the history would
  still distribute every earlier snapshot with an MIT `LICENSE`.
- **Publish a fresh single-commit snapshot or a second repository**: loses the
  history or splits the project across repositories.

## Consequences

- DM Studio is source-available, not open source under the OSI definition.
  It cannot be described as open source.
- Anyone can view and fork the public repository. Shield governs use, not
  access, and enforcement relies on copyright in the code.
- Rewritten commit IDs differ from those recorded before 2026-12-21. Any local
  clone made earlier must be replaced, and the hosted repository must be
  recreated rather than force-pushed so old MIT commits are not retained.
- Third-party components keep their own licenses, including the MIT-licensed
  stable-diffusion.cpp submodule, and their notices must be preserved.
- Contributions accepted in the future must be licensed compatibly so the
  owner can continue offering Shield or other terms.
