# ADR-014: Creative-first desktop experience

**Date**: 2026-10-29
**Status**: Accepted
**Decider**: Shivam + Copilot (2026-10-29)

## Context

DMS-036's source audit found that the current desktop shell foregrounds
worker/core diagnostics and hardware telemetry, while its Generate and Settings
destinations remain placeholders. This conflicts with the DMS-001 user: a
technically curious local-generation user who wants to avoid Python setup and
manual model-component assembly.

Owner-supplied screenshots dated 2026-10-29 showed complementary patterns:
Zig-AI's compact prompt and large output area, Stability Matrix's visual model
discovery cards, and LM Studio's searchable model list with selected-model
details and fit/download information. These are inspiration for task hierarchy,
not implementations or visual assets to copy. See the [DMS-036 audit and
wireframes](../research/dms-036-ui-audit.md).

## Decision

DM Studio will use a **hybrid creative-first** product direction: make image
creation the central user task, keep model discovery and the local model
library as distinct adjacent workspaces, and present technical readiness,
license, dependency, and hardware-fit information contextually with progressive
disclosure. Advanced controls and diagnostics should not dominate the default
creative flow. The experience should feel simple, elegant, intuitive, and
classy; these are qualitative goals, not a selected visual system. The owner
selected this direction on 2026-10-29 and will refine detailed feedback after
reviewing the actual DM Studio UI.

### Approved first UI pass

After supplying native screenshots, the owner approved the concrete first UI
implementation plan on 2026-10-29:

- Keep the existing React/CSS stack, with no new component library or
  dependencies. Native controls and original outline icons keep the foundation
  small and independently implemented.
- Use neutral graphite surfaces, a restrained lavender accent, system
  typography, semantic CSS tokens, and system-following light/dark themes.
- Keep Models as the usable landing page while generation is unimplemented.
  Rename Generate to Create; keep Settings secondary. Do not expose fake
  discovery, import, gallery, or install controls.
- Replace repeated branding/oversized enclosing cards with page-specific
  headings, a focused model-review surface, and a compact reference-fit card.
  Keep hardware uncertainty and the distinction from selected-model fit clear.
- Move raw capabilities to Settings diagnostics and detailed hardware evidence
  into disclosure. Runtime setup state remains visible without a global warning
  dominating model review.
- Preserve download consent, license/source information, transfer/verification/
  saving states, retry, and registry persistence. Keep in-flight model review
  mounted when navigating between destinations.
- Keep visible navigation labels at narrow widths, keyboard focus and a skip
  link; use a compact rail and then top navigation rather than clipping labels.

The [audit's foundation and feature guidance](../research/dms-036-ui-audit.md#first-implementation-pass)
describes the reusable patterns. The plan authorizes this first implementation,
not final visual sign-off; owner native review and feedback remain required.

## Rationale

- The first-release workflow ends in a generated image, so the interface
  should orient around creation rather than runtime administration.
- Discovery and local management are prerequisites to creation and deserve
  clear, separate destinations.
- The screenshots suggest a useful balance: Zig-AI's focused creation surface,
  Stability Matrix's visual discovery, and LM Studio's model-detail review.
- Progressive disclosure can make the product approachable without discarding
  precise evidence needed for safe downloads and honest fit claims.
- The direction fits the approved image workflow and preserves the project's
  differentiation in model resolution and hardware honesty.

## Alternatives rejected

- **Model-first home**: not selected as the primary organizing principle;
  discovery and model management remain first-class destinations.
- **Canvas-first workspace**: not selected for the initial workflow because it
  risks implying editing/canvas functionality beyond the approved first
  release.
- **Runtime-dashboard home**: rejected because core state, capabilities, and
  raw device telemetry are implementation details, not the user's primary
  task.
- **New UI library for this pass**: not needed for the current small control
  surface. Reconsider through a separate approved plan if future interaction
  complexity warrants it, rather than introducing a dependency speculatively.

## Consequences

- The Create screen should center prompt and result with essential controls
  visible and advanced controls secondary.
- Discovery and My Models should communicate source, license, readiness,
  dependencies, and fit clearly, including explicit uncertainty.
- Download review, confirmation, progress, verification, and recoverable errors
  remain part of the user-facing experience.
- Future gallery and settings concepts should follow the same direction but
  remain unimplemented until their own tickets.
- The first implementation remains subject to native owner verification.
  Discovery/import, the generation workspace/queue, and the gallery still
  require their own feature plans; this ADR does not authorize them.
