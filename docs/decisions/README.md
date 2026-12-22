# Architecture Decision Records (ADRs)

This directory holds the architectural decisions for DM Studio. Every significant design choice that another agent might wonder about — *"why is this done this way?"* — should be recorded here.

---

## When to write an ADR

Write one when:
- You picked one option over plausible alternatives (e.g. one library vs another, one architecture vs another)
- The choice is hard to reverse without rewriting code
- A future contributor (human or agent) might want to change it without understanding the reason
- You explicitly rejected an approach that someone else might propose later

You do **not** need an ADR for:
- Style preferences (those go in `docs/agents/CONVENTIONS.md`)
- Bug fixes (the commit message tells the story)
- Minor refactors with no design implications

---

## ADR Template

Copy this template to `docs/decisions/NNNN-kebab-case-title.md` and fill in all sections. Number sequentially after the highest existing ADR (start with `0001`).

```markdown
# ADR-NNN: Title

**Date**: YYYY-MM-DD
**Status**: Accepted | Superseded by ADR-NNN | Deprecated
**Decider**: <name> + <agent> (session date)

## Context

What situation forced this decision? What constraints, requirements, or external factors are in play?

## Decision

What was chosen? State it crisply in one paragraph.

## Rationale

Why this option over alternatives? What does it buy us? What does it cost?

## Alternatives rejected

- **Option A**: why not
- **Option B**: why not
- **Option C**: why not

## Consequences

What becomes easier? What becomes harder? What new commitments does this create?
```

---

## ADR index

| # | Title | Status |
|---|-------|--------|
| [0001](0001-adopt-ai-sdlc.md) | Adopt the ai-sdlc-bootstrap workflow | Accepted |
| [0002](0002-platform-agnostic-macos-first.md) | Platform-agnostic design, macOS first | Accepted |
| [0003](0003-independent-implementation-zig-ai-reference.md) | Independent implementation, zig-ai as a reference | Accepted |
| [0004](0004-initial-platform-and-hardware-matrix.md) | Initial platform and hardware test matrix | Accepted |
| [0005](0005-rust-tauri-inference-worker.md) | Rust core, Tauri desktop shell, and isolated inference worker | Accepted |
| [0006](0006-react-vite-frontend-foundation.md) | React, Vite, and Vitest frontend foundation | Accepted |
| [0007](0007-native-cpp-toolchain-baseline.md) | Native C++ toolchain baselines | Accepted |
| [0008](0008-repository-layout-and-naming.md) | Purpose-based repository layout and naming | Accepted |
| [0009](0009-versioned-data-only-recipe-format.md) | Versioned data-only recipe format | Superseded by ADR-013 |
| [0010](0010-measured-hardware-fit-and-offload.md) | Exact measured hardware-fit profiles and gated offload retry | Accepted; amended by ADR-018 |
| [0011](0011-local-data-storage.md) | Local registry, settings, and credential storage | Accepted |
| [0012](0012-download-and-component-store.md) | Verified downloads and content-addressed component store | Accepted |
| [0013](0013-recipe-component-requirements.md) | Recipe component requirements and dependency planning | Accepted |
| [0014](0014-creative-first-desktop-experience.md) | Creative-first desktop experience | Accepted; extended by ADR-024 |
| [0015](0015-model-file-lifecycle.md) | Reviewed model file removal and cooperative cancellation | Accepted |
| [0016](0016-download-queue-and-header-checks.md) | Persistent download queue and header-only compatibility checks | Accepted |
| [0017](0017-generation-queue-and-previews.md) | Text-to-image job queue, previews, and verified recipe defaults | Accepted; extended by ADR-020 and sampling-progress amendment |
| [0018](0018-advisory-fit-estimates.md) | Advisory size-based fit estimates; measured profiles optional | Accepted |
| [0019](0019-native-runtime-submodule-and-dev-build.md) | Native runtime as a git submodule with a fixed development build | Accepted; sampling-progress patch amendment |
| [0020](0020-model-family-settings-cards.md) | Model-family settings cards and complete-checkpoint readiness | Accepted |
| [0021](0021-generation-metadata-and-gallery.md) | Generation metadata in saved PNGs and a file-backed gallery | Accepted; amended by ADR-028 and ADR-032 |
| [0022](0022-output-parity-validation.md) | Fixed-seed output parity against ComfyUI references | Accepted |
| [0023](0023-bundled-recipes-and-recipe-lock.md) | Bundled recipes pinned by a recipe lock for the first release | Accepted |
| [0024](0024-native-window-chrome-and-theme-choice.md) | Native window chrome, window sizing, and explicit theme choice | Accepted |
| [0025](0025-multi-file-model-components.md) | Multi-file model components across protocol, bridge, recipes, and metadata | Accepted; amended by ADR-028 |
| [0026](0026-civitai-catalog-integration.md) | CivitAI catalog search, mature-content default, pinned downloads, and catalog-bound credentials | Accepted |
| [0027](0027-local-diagnostics-and-content-provenance.md) | Local allowlisted diagnostics, source-based gallery labels, and inert catalog descriptions | Accepted |
| [0028](0028-gallery-rerun-fallback.md) | Warned Gallery re-run fallback | Accepted |
| [0029](0029-bundled-runtime-and-unsigned-github-releases.md) | Bundled runtime and unsigned GitHub Releases | Accepted |
| [0030](0030-local-catalog-credentials.md) | Disk-backed local catalog credentials | Accepted |
| [0031](0031-local-model-bookmarks.md) | Local model bookmarks and verified identity | Accepted |
| [0032](0032-sqlite-gallery-index.md) | SQLite Gallery index with portable PNG metadata | Accepted |
| [0033](0033-lora-integration.md) | SafeTensors LoRA integration with explicit re-run safety | Accepted; amended by ADR-035 and ADR-039 |
| [0034](0034-family-gated-image-to-image.md) | Family-gated image-to-image support | Accepted; amended by ADR-035 and ADR-036 |
| [0035](0035-lora-image-to-image.md) | LoRAs in image-to-image workflows | Accepted; source formats amended by ADR-036; owner walkthrough pending |
| [0036](0036-reference-image-formats.md) | Reference image formats and retained sources | Accepted; owner walkthrough pending |
| [0037](0037-mask-based-inpainting.md) | Mask-based inpainting and bounded feathering | Accepted; owner closed after native use, full walkthrough not separately confirmed |
| [0038](0038-app-hosted-mcp-server.md) | App-hosted MCP server for local agent access | Accepted |
| [0039](0039-resident-context-reuse.md) | Resident context reuse for LoRAs and model switches | Accepted; idle-control amendment; owner manual verification pending |
| [0040](0040-reusable-generation-setups.md) | Reusable generation setups with exact-stack compatibility | Accepted; owner closed DMS-086; full walkthrough and broader curation evidence not reported |
| [0041](0041-app-wide-toasts.md) | App-wide transient notifications | Accepted; owner approved for now, detailed walkthrough not reported |
| [0042](0042-next-generation-image-families.md) | Next-generation image families | Accepted direction; implementation and validation in progress |
| [0043](0043-setup-capabilities-and-cache.md) | Authoritative setup capabilities and session cache | Accepted; owner native walkthrough pending |
| [0044](0044-polyform-shield-license.md) | PolyForm Shield 1.0.0 project license | Superseded by ADR-045 |
| [0045](0045-polyform-strict-license.md) | PolyForm Strict 1.0.0 project license | Accepted |

*Add new rows as ADRs accumulate.*

---

## Conventions

- **Numbering**: `0001`, `0002`, ... — zero-padded, four digits, gapless.
- **Filename**: `NNNN-short-kebab-title.md`.
- **Status**: never delete an ADR. If superseded, change `Status` to `Superseded by ADR-NNN` and update the new ADR's `Context` section to reference the old one.
- **Read before changing**: if you're about to modify code that's covered by an ADR, read it first. The Rationale section often contains constraints that aren't obvious from the code.
