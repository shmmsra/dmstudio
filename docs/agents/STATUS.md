# DM Studio — Current Status & Backlog

> Updated: 2026-10-25
> For the full feature history see [`docs/CHANGELOG.md`](../CHANGELOG.md).
> For per-ticket detail see [`docs/issues.md`](../issues.md).
> For the full phase breakdown see [`docs/requirements.md`](../requirements.md).

---

## Phase status

| Phase | Status |
|-------|--------|
| 0 — Project bootstrap | ✅ Complete |
| 1 — Decisions and feasibility | 🔄 In progress |
| 2 — Resolver, hardware, and UI foundation | 📋 Planned |
| 3 — Curated image workflow | 📋 Planned |
| 4 — Catalog expansion | 📋 Planned |
| 5 — Video | 📋 Planned |
| 6 — Local integrations | 📋 Planned |
| 7 — Resolver ecosystem and expansion | 📋 Planned |

*Update this table as phases progress. Use ✅ Complete / 🔄 In progress / 📋 Planned / 🚫 Blocked.*

**Current test counts**: 0 tests; the language-neutral `make check` currently checks staged and unstaged whitespace only. Select a stack and configure actual tests before the first product-code implementation.

---

## What's next

Recommended next tickets, in order. See [`docs/issues.md`](../issues.md) for the full proposed sequence, acceptance criteria, and later-phase candidates.

**DMS-001 complete (4c6bdc1).** Owner approved the first user/workflow/exclusions, selected SD 1.5, SDXL, and FLUX.1 as candidate families subject to validation, and deferred LoRA application to DMS-020. Full approved boundary: vision §5.5. Do not reopen these product choices without new owner direction.

1. **DMS-002** — Evaluate zig-ai reuse, collaboration, and build-from-scratch options.
2. **DMS-003** — Confirm the initial supported platform and hardware matrix.
3. **DMS-004** — Reconcile success thresholds after DMS-003.

Once DMS-003 is confirmed, the DMS-021 worker spike can run in parallel with DMS-002; DMS-005 depends on both.

The remaining ticket sequence is proposed from draft vision v0.4. DMS-001 approves product scope only; ADR-002 approves platform-agnostic design with macOS on Apple Silicon first. Other product/architecture decisions remain open. Tauri is not selected. Update this list when work starts or decisions change.

---

## Recently closed

| Date | Ticket | Summary | Commit |
|------|--------|---------|--------|
| 2026-10-25 | DMS-001 | Approved first-release image workflow, candidate families, and deferred LoRA application | 4c6bdc1 |
| 2026-10-25 | — | ai-sdlc-bootstrap scaffold | 2b81343 |

---

## Deferred — pull only when a specific need surfaces

*Add tickets here when they're explicitly de-prioritized rather than open.*
