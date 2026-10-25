# DM Studio — Requirements

> What this project must do, broken into phases. Use this to plan; use `docs/issues.md` to track individual tickets.
> Tick items as complete. Add new items as scope emerges.

---

## Phase 0 — Bootstrap (✅ done 2026-10-25)

- [x] Agent-config layer in place (CLAUDE.md, AGENTS.md, GEMINI.md, .cursor/rules/dm-studio.mdc)
- [x] `docs/agents/` triad written (OVERVIEW, CONVENTIONS, STATUS)
- [x] `CONTRIBUTING.md` defines the plan/test/commit workflow
- [x] `docs/issues.md` ticket tracker initialised
- [x] `docs/decisions/` ADR archive seeded with ADR-001
- [x] Language-neutral whitespace gate (`make check`) wired up; product tests await stack selection
- [x] CI workflow invokes the local gate
- [x] `docs/manual-testing.md` runbook initialised

---

## Proposed product milestones

> Proposed sequence derived from [`dmstudio-product-vision.md`](dmstudio-product-vision.md), not approved scope or a schedule. Track execution detail and acceptance criteria in [`issues.md`](issues.md). Confirm the product boundary in DMS-001, platform matrix in DMS-003, and stack/UI choice in DMS-005 before treating them as commitments.
> Phase numbers here are canonical across this file, the vision's §10, and the issue tracker.

### Phase 1 — Decisions and feasibility

- [ ] Confirm the first-release product boundary, initial image architectures, and LoRA scope (DMS-001)
- [ ] Evaluate zig-ai reuse/collaboration versus independent implementation (DMS-002)
- [ ] Confirm the initial supported platform and hardware matrix, starting from macOS on Apple Silicon per ADR-002 (DMS-003)
- [ ] Reconcile resolver and hardware-fit success thresholds (DMS-004)
- [ ] Confirm the project name, licence, support policy, and security reporting (DMS-023)
- [ ] Validate a native stable-diffusion.cpp worker spike, including CLI vs FFI integration (DMS-021)
- [ ] Select the implementation stack, desktop shell, worker integration, and GPU backend distribution (DMS-005)
- [ ] Set up the product toolchain, test runner, and CI gate (DMS-022)
- [ ] Define the resolver contract and establish the first detection fixture corpus and baseline (DMS-006)

### Phase 2 — Resolver, hardware, and UI foundation

- [ ] Specify and validate the versioned, data-only recipe contract (DMS-007)
- [ ] Build the basic desktop shell and IPC contract (DMS-008)
- [ ] Implement the worker supervisor, protocol, and backend selection (DMS-024)
- [ ] Implement content-based detection with confidence/evidence, safe abstention, and hardened parsers (DMS-009)
- [ ] Measure conservative fit estimates and offload tiers for the initial support matrix (DMS-010)

### Phase 3 — Curated image workflow

- [ ] Implement the model registry, app data layout, and OS credential storage (DMS-025)
- [ ] Implement resumable, integrity-aware downloads and deduplicated component storage (DMS-011)
- [ ] Resolve and fetch required components from recipes (DMS-012)
- [ ] Support local model import and Hugging Face discovery through the shared resolver path (DMS-013)
- [ ] Build the text-to-image screen and job queue (DMS-026)
- [ ] Save outputs with reproducibility metadata and support re-runs (DMS-027)
- [ ] Validate recipes against fixed-seed reference outputs (DMS-028)
- [ ] Implement minimum recipe-index trust and rollback, or gate remote recipe updates (DMS-029)
- [ ] Package, sign, and update the desktop app (DMS-030)
- [ ] Deliver and validate the end-to-end desktop image-generation workflow (DMS-014)
- [ ] Complete first-release reliability, support-boundary, and distribution gates (DMS-015)

### Phase 4 — Catalog expansion

- [ ] Add CivitAI only with default-safe content behavior, access handling, and separately measured coverage (DMS-016)

### Phase 5 — Video

- [ ] Add video recipes and long-job UX only after the image resolution and hardware-fit gates pass (DMS-017)

### Phase 6 — Local integrations

- [ ] Add a secure local HTTP API and headless mode without making it a first-release blocker (DMS-018)
- [ ] Add an MCP server for supported operations (DMS-031)
- [ ] Add optional prompt enhancement through an external OpenAI-compatible endpoint (DMS-032)
- [ ] Add opt-in import from the LM Studio model directory (DMS-033)

### Phase 7 — Resolver ecosystem and expansion

- [ ] Publish and govern the independent resolver/recipe ecosystem, with an external adoption proof point (DMS-019)
- [ ] Prioritize editing modalities and additional hardware platforms based on evidence and maintainer capacity (DMS-020)
