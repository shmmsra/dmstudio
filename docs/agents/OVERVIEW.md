# DM Studio — Project Overview

> Canonical reference for project context, architecture, tech stack, and build commands.
> Read before asking architecture questions or evaluating new libraries/frameworks.

---

## What is this project?

**DM Studio** — A native, Python-free desktop app for discovering, downloading, and running local image and video generation models: the LM Studio experience for diffusion models. The [first-release product boundary](../dmstudio-product-vision.md#55-approved-initial-product-boundary-dms-001) was owner-approved in DMS-001 on 2026-10-25: a desktop image workflow, initially targeting SD 1.5, SDXL, and FLUX.1 candidates subject to validation. LoRA application is deferred to DMS-020. The implementation stack remains open (DMS-005); broader video/integration capabilities remain later work.

**Owner**: Shivam Mishra
**AI-first SDLC**: Designed to be built by humans and multiple AI agents across many sessions. Every significant decision and status change is committed to this repo so agents never need manual context transfer.

---

## Architecture

Architecture and component boundaries have not yet been specified. Confirm them with the project owner before making design assumptions. Per ADR-002, nothing may assume a specific OS or GPU vendor; platform-specific code sits behind interfaces. The DMS-003 initial hardware test baselines are macOS 26.6.2 on an Apple M3 Max with 48 GB unified memory (Metal), and Windows 11 Enterprise x64 on an NVIDIA RTX A1000 Laptop GPU with 4 GB VRAM (CUDA-capable). Both are available test targets, not yet runtime-validated support claims. macOS is the release blocker; Windows is non-blocking. Other Apple Silicon configurations are best-effort until tested; Intel Macs and Linux are outside the initial release matrix.

---

## Key decisions (quick reference)

Full ADRs in [`docs/decisions/`](../decisions/). Read the ADR before changing anything related to that decision.

| # | Decision | Short rationale |
|---|----------|-----------------|
| [ADR-001](../decisions/0001-adopt-ai-sdlc.md) | Adopt the ai-sdlc-bootstrap workflow | Plan-first, TDD-enforced, docs-as-done, multi-agent compatible |
| [ADR-002](../decisions/0002-platform-agnostic-macos-first.md) | Platform-agnostic design; macOS on Apple Silicon first | Owner direction; avoid OS/vendor lock-in; CI on all three OSes |
| [ADR-003](../decisions/0003-independent-implementation-zig-ai-reference.md) | Implement independently; use zig-ai as a reference | Owner direction; learn from its UI and workflow without adopting it as the application base |
| [ADR-004](../decisions/0004-initial-platform-and-hardware-matrix.md) | Initial platform and hardware matrix | M3 Max/48 GB macOS baseline; non-blocking Windows RTX A1000 target |

*Add new rows as ADRs accumulate.*

---

## Tech stack

| Layer | Tech | Key files |
|-------|------|-----------|
| Language(s) | Not selected (stack deferred) | — |
| Testing | Not selected (stack deferred) | — |
| CI | GitHub Actions | `.github/workflows/ci.yml` |
| Build | make | `Makefile` |

*Add rows for: framework(s), databases, external services, third-party API integrations, deploy target.*

---

## Build and run

```bash
make check   # pre-commit gate — run before every commit
make setup-hooks    # one-time: installs the pre-commit hook
```

**First-time setup**: see [`docs/dev-setup.md`](../dev-setup.md) for the full bootstrap (dependencies, tools, MCP servers, skills, language toolchains, environment variables). The dev-setup doc is the single source of truth for onboarding — if it's out of date, fix it in the same commit as whatever broke it.

If the project later requires credentials, document the variables in `docs/dev-setup.md` and provide an `.env.example`. **Never** commit `.env`.

---

## Repository layout

```
.
├── README.md               # Project description + dev-setup pointer
├── LICENSE                 # PolyForm Strict 1.0.0
├── CODEOWNERS              # Default ownership
├── .gitignore              # Shared ignores; language blocks are pending stack selection
├── docs/                   # All project documentation
│   ├── agents/             # AGENT-CRITICAL: OVERVIEW.md, CONVENTIONS.md, STATUS.md
│   ├── decisions/          # ADRs
│   ├── CHANGELOG.md
│   ├── requirements.md
│   ├── issues.md
│   ├── manual-testing.md
│   └── dev-setup.md        # Onboarding and hook setup
├── scripts/
│   └── setup-hooks.sh      # Installs the pre-commit check
├── CLAUDE.md / AGENTS.md / GEMINI.md / .cursor/rules/   # Agent entry points
├── CONTRIBUTING.md         # Workflow + merge policy + hygiene
├── Makefile                # `make check`, `make setup-hooks`
├── .github/workflows/ci.yml
└── src/ (or equivalent)
```

*Update this tree as the project grows. Agents read it to navigate.*

---

## Further reading

External docs / wikis that were used to inform this scaffold (read these for deeper context):

- [DM Studio product vision (draft v0.4)](../dmstudio-product-vision.md) — problem, landscape, requirements, proposed architecture, and phased plan.
