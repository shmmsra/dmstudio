# ADR-045: PolyForm Strict 1.0.0 project license

**Date**: 2026-12-22
**Status**: Accepted
**Decider**: Shivam Mishra (owner) + Copilot (2026-12-22 session)

## Context

[ADR-044](0044-polyform-shield-license.md) chose PolyForm Shield 1.0.0 to stop
competitors from using DM Studio. Shield still allows noncompeting commercial
use, modification and redistribution. The owner clarified that DM Studio
should be available only for experimentation and personal, noncommercial
use, not for any commercial use.

The repository was still private and had not been shared, so no one had
received the Shield terms.

## Decision

License DM Studio under [PolyForm Strict
1.0.0](https://polyformproject.org/licenses/strict/1.0.0), with
`Copyright (c) 2026 Shivam Mishra` at the top of `LICENSE`. PolyForm Strict
is not on the SPDX license list, so the Cargo workspace uses
`LicenseRef-PolyForm-Strict-1.0.0`.

Before publication, `main`'s history was rewritten again so every commit that
contains a `LICENSE` carries the Strict text instead of Shield. The Cargo
`license` field, the README license statements and the repository-map
comment in `docs/agents/OVERVIEW.md` were changed in every commit where they
exist, and Markdown citations of earlier commits were updated to the
rewritten IDs. Authors, committers, timestamps, messages and all other
content are unchanged. Documents that record the Shield decision (ADR-044
and DMS-093) remain as history; this ADR supersedes them.

The project does not accept outside contributions, because Strict does not
permit modifying the software.

## Rationale

Strict permits only noncommercial use: personal research, experimentation,
study and hobby projects, plus use by noncommercial organizations such as
schools, charities and government institutions. It does not permit
distributing the software or making changes to it, so no one can publish a
modified or competing copy, even for free. It is the closest standard
license to "experimentation and self-use only".

## Alternatives rejected

- **PolyForm Shield 1.0.0** (ADR-044): allows noncompeting commercial use,
  modification and redistribution.
- **PolyForm Noncommercial 1.0.0**: allows modified copies to be
  redistributed for noncommercial use, including free substitutes for DM
  Studio.
- **A custom personal-use-only license**: could exclude organizations and
  allow private modifications, but is nonstandard and would need legal
  drafting.
- **Change the license in a new commit only**: publishing the history would
  still distribute every earlier snapshot under Shield.

## Consequences

- Users may run and build DM Studio for permitted purposes, but may not
  modify or redistribute it. Experimentation means using the app, not
  changing its code.
- Outside contributions are not accepted; a pull request would require
  modifying the software.
- Noncommercial organizations, not only individuals, may use DM Studio.
- GitHub's terms still let users view and fork a public repository on GitHub.
  The license governs use, not access, and enforcement relies on copyright in
  the code.
- Rewritten commit IDs differ from those recorded before 2026-12-22. The
  hosted repository must be recreated rather than force-pushed so the Shield
  commits are not retained.
- Third-party components keep their own licenses, including the MIT-licensed
  stable-diffusion.cpp submodule, and their notices must be preserved.
