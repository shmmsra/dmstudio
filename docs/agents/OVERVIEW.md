# DM Studio — Project Overview

> Canonical reference for project context, architecture, tech stack, and build commands.
> Read before asking architecture questions or evaluating new libraries/frameworks.

---

## What is this project?

**DM Studio** — A native, Python-free desktop app for discovering, downloading, and running local image and video generation models: the LM Studio experience for diffusion models. The [first-release product boundary](../dmstudio-product-vision.md#55-approved-initial-product-boundary-dms-001) was owner-approved in DMS-001 on 2026-10-25: a desktop image workflow, initially targeting SD 1.5, SDXL, and FLUX.1 candidates subject to validation. DMS-020 amended that boundary to include optional SafeTensors LoRAs; native evidence is limited to the recorded macOS combinations, and a complete desktop walkthrough was not separately reported. The DMS-005 stack decision is recorded in [ADR-005](../decisions/0005-rust-tauri-inference-worker.md); broader video/integration capabilities remain later work.

**Owner**: Shivam Mishra
**AI-first SDLC**: Designed to be built by humans and multiple AI agents across many sessions. Every significant decision and status change is committed to this repo so agents never need manual context transfer.

---

## Architecture

The owner-approved DMS-005 architecture uses a Tauri v2 desktop shell, a Rust application core/resolver, and an isolated Rust worker that calls the pinned stable-diffusion.cpp runtime through a C ABI. The UI communicates with Rust through Tauri commands; the app supervisor communicates with the worker through a versioned, length-prefixed JSON protocol over stdio. Platform/backend worker artifacts are pinned, verified, and fetched during first-run setup before model setup is considered complete. See [ADR-005](../decisions/0005-rust-tauri-inference-worker.md) and the [architecture and generation-flow diagrams](../architecture/dms-005-stack-architecture.drawio.xml).

Per ADR-002, core, resolver, worker protocol, and fit logic remain platform-agnostic; platform-specific builds sit behind interfaces. The DMS-003 test baselines are macOS 26.6.2 on an Apple M3 Max with 48 GB unified memory (Metal) and Windows 11 Enterprise x64 on an NVIDIA RTX A1000 Laptop GPU with 4 GB VRAM (CUDA-capable). DMS-021 verifies only bounded SD 1.5 worker feasibility on those targets, not general product or model support. macOS is release-blocking; Windows is non-blocking. Other Apple Silicon configurations are best-effort; Linux is a build target but remains outside the initial runtime support matrix pending native-device validation.

---

## Key decisions (quick reference)

Full ADRs in [`docs/decisions/`](../decisions/). Read the ADR before changing anything related to that decision.

| # | Decision | Short rationale |
|---|----------|-----------------|
| [ADR-001](../decisions/0001-adopt-ai-sdlc.md) | Adopt the ai-sdlc-bootstrap workflow | Plan-first, TDD-enforced, docs-as-done, multi-agent compatible |
| [ADR-002](../decisions/0002-platform-agnostic-macos-first.md) | Platform-agnostic design; macOS on Apple Silicon first | Owner direction; avoid OS/vendor lock-in; CI on all three OSes |
| [ADR-003](../decisions/0003-independent-implementation-zig-ai-reference.md) | Implement independently; use zig-ai as a reference | Owner direction; learn from its UI and workflow without adopting it as the application base |
| [ADR-004](../decisions/0004-initial-platform-and-hardware-matrix.md) | Initial platform and hardware matrix | M3 Max/48 GB macOS baseline; non-blocking Windows RTX A1000 target |
| [ADR-005](../decisions/0005-rust-tauri-inference-worker.md) | Rust core, Tauri shell, isolated stable-diffusion.cpp worker | Lightweight cross-platform shell; process-isolated native inference |
| [ADR-006](../decisions/0006-react-vite-frontend-foundation.md) | React, Vite, and Vitest frontend foundation | TypeScript UI and shared frontend tooling |
| [ADR-007](../decisions/0007-native-cpp-toolchain-baseline.md) | Native C++ toolchain baselines | C++17 and per-OS compiler/CMake versions |
| [ADR-008](../decisions/0008-repository-layout-and-naming.md) | Purpose-based repository layout and naming | Desktop app grouped under `apps/desktop/`; reusable prefixed crates; isolated spikes |
| [ADR-028](../decisions/0028-gallery-rerun-fallback.md) | Warned Gallery re-run fallback | Prefer the exact component set; explicitly explain any replacement and settings defaults |
| [ADR-031](../decisions/0031-local-model-bookmarks.md) | Local model bookmarks | SQLite model-page bookmarks, automatic download bookmarks, and persistent manual unstar choices |
| [ADR-032](../decisions/0032-sqlite-gallery-index.md) | SQLite Gallery inventory | Filename/metadata-only index, one-time import, journaled saves/deletions, explicit folder sync; portable PNG metadata preserved |
| [ADR-033](../decisions/0033-lora-integration.md) | SafeTensors LoRA integration | Local/CivitAI adapters, bounded weights, explicit compatibility and re-run checks; native evidence is limited |
| [ADR-034](../decisions/0034-family-gated-image-to-image.md) | Family-gated image-to-image | Opaque sources with strength on supported macOS/Metal families |
| [ADR-035](../decisions/0035-lora-image-to-image.md) | LoRAs with image-to-image | Combined capability and metadata preserve both inputs; native evidence remains bounded |
| [ADR-036](../decisions/0036-reference-image-formats.md) | Reference image formats | Preserve PNG identity; normalize opaque JPEG/BMP with bounded size and worker compatibility |
| [ADR-037](../decisions/0037-mask-based-inpainting.md) | Mask-based inpainting | Ready standard SD 1.5/SDXL and complete FLUX.1 on Apple silicon macOS/Metal, ready 9-channel SD 1.5/SDXL checkpoints as inpainting only, modal binary masks, bounded feathering |
| [ADR-040](../decisions/0040-reusable-generation-setups.md) | Reusable generation setups | Separate versioned custom configurations, exact-stack compatibility, explicit saved defaults and queueable named test prompts |
| [ADR-041](../decisions/0041-app-wide-toasts.md) | App-wide transient notifications | Bounded, timed completion toasts across tabs/dialogs; actionable errors remain inline |
| [ADR-042](../decisions/0042-next-generation-image-families.md) | Next-generation image families | Experimental pinned component stacks, gated access, alpha and sampling preservation; validation in progress |
| [ADR-043](../decisions/0043-setup-capabilities-and-cache.md) | Authoritative setup capabilities and session cache | Backend-owned eligibility and prerequisites; shared, revision-guarded memory snapshot with explicit invalidation |
| [ADR-044](../decisions/0044-polyform-shield-license.md) | PolyForm Shield 1.0.0 license | Superseded by ADR-045 |
| [ADR-045](../decisions/0045-polyform-strict-license.md) | PolyForm Strict 1.0.0 license | Noncommercial use only; no modification or redistribution; no outside contributions |

*Add new rows as ADRs accumulate.*

---

## Tech stack

| Layer | Tech | Key files |
|-------|------|-----------|
| Core / resolver / worker | Rust 1.93.1; standalone resolver and worker-supervisor crates; C++17 stable-diffusion.cpp through a C ABI inside the isolated worker | `crates/dmstudio-resolver/`, `crates/dmstudio-worker/`, `apps/inference-worker/`, `rust-toolchain.toml`; compiler baselines in ADR-007 |
| Local data | SQLite registry, versioned custom setups, typed preferences, model bookmarks, filename/metadata Gallery index, and local disk-backed catalog credentials | `crates/dmstudio-data/`; [ADR-011](../decisions/0011-local-data-storage.md), [ADR-030](../decisions/0030-local-catalog-credentials.md), [ADR-031](../decisions/0031-local-model-bookmarks.md), [ADR-032](../decisions/0032-sqlite-gallery-index.md), [ADR-040](../decisions/0040-reusable-generation-setups.md) |
| Desktop UI | Tauri v2 with React 19, TypeScript, and Vite | `apps/desktop/src-tauri/`, `apps/desktop/src/`; [ADR-005](../decisions/0005-rust-tauri-inference-worker.md) |
| UI notifications | App-owned React toast provider/hook; timed, dismissible bottom-center completion overlays | `apps/desktop/src/Toasts.tsx`; [ADR-041](../decisions/0041-app-wide-toasts.md) |
| Worker protocol | Versioned, length-prefixed UTF-8 JSON over stdio | DMS-024 specification and tests |
| Local diagnostics | `log` + `tauri-plugin-log` v2, rotating local-only allowlisted events and timings | `apps/desktop/src-tauri/src/logging.rs`, `apps/desktop/src/diagnostics.ts`; [ADR-027](../decisions/0027-local-diagnostics-and-content-provenance.md) |
| Testing | Rust unit tests; Vitest 5.0.5; TypeScript 6.0.3 | `make check` |
| CI | GitHub Actions on macOS, Windows, and Linux | `.github/workflows/ci.yml` |
| Build | GNU Make, Cargo, npm; Node.js 24.16.0; CMake for the native bridge (`target/native/`) | `Makefile`, `.nvmrc`, `.gitmodules` |

*Add rows for: framework(s), databases, external services, third-party API integrations, deploy target.*

---

## Build and run

```bash
make check   # pre-commit gate — run before every commit
make setup-hooks    # one-time: installs the pre-commit hook
npm ci              # install all npm workspace dependencies from the root
make native         # fetch pinned runtime submodule; build bridge + worker (macOS/Windows)
npm run tauri dev   # native desktop development
```

Run these commands from the repository root. Root npm scripts forward to
`@dmstudio/desktop`; desktop tooling lives in `apps/desktop/`, while the
independent native worker lives in `apps/inference-worker/`.
Rust unit tests are colocated with implementation; integration tests and fixtures
live under each crate's `tests/`. UI tests are colocated `*.test.tsx` files in
`apps/desktop/src/`, with shared setup in `src/test/`. The disposable spike is
excluded from the product Cargo workspace and has its own test command in
[`spikes/native-worker/README.md`](../../spikes/native-worker/README.md).

**First-time setup**: see [`docs/dev-setup.md`](../dev-setup.md) for the full bootstrap (dependencies, tools, MCP servers, skills, language toolchains, environment variables). The dev-setup doc is the single source of truth for onboarding — if it's out of date, fix it in the same commit as whatever broke it.

If the project later requires credentials, document the variables in `docs/dev-setup.md` and provide an `.env.example`. **Never** commit `.env`.

---

## Repository layout

```
.
├── README.md               # Project description + dev-setup pointer
├── LICENSE                 # PolyForm Strict 1.0.0
├── CODEOWNERS              # Default ownership
├── .gitignore              # Shared and selected-stack build/cache ignores
├── Cargo.toml / Cargo.lock # Rust workspace and locked dependencies
├── package.json            # npm workspace and root command forwarding
├── package-lock.json       # Single product npm lockfile
├── .prettierrc.json         # Shared frontend formatting policy
├── apps/
│   ├── desktop/
│       ├── src/             # React/TypeScript UI and colocated tests
│       ├── src-tauri/       # Tauri shell, native adapters, capabilities, icons
│       ├── package.json     # Desktop dependencies and scripts
│       ├── index.html       # Vite HTML entry
│       └── *.config.* / tsconfig.json # Desktop lint/test/build configuration
│   └── inference-worker/    # Isolated Rust worker and native C ABI bridge
├── crates/
│   ├── dmstudio-data/       # Local registry, settings, and disk-backed catalog credentials
│   ├── dmstudio-resolver/   # Independent resolver contract/detection and tests
│   └── dmstudio-worker/     # Versioned protocol and process supervisor
├── recipes/                # Bundled setup recipes (embedded in the app)
│   ├── index.lock.json     # Pinned revisions and SHA-256 of bundled data (ADR-023)
│   ├── families/           # Per-family generation settings cards (ADR-020)
│   └── parity/             # Fixed-seed reference images and parity records (ADR-022)
├── third_party/
│   └── stable-diffusion.cpp/ # Pinned runtime git submodule (ADR-019); fetched by `make native`
├── patches/
│   ├── ggml/               # Runtime fixes applied to a ggml copy (DMS-062)
│   └── stable-diffusion.cpp/ # LoRA checks and sampling progress applied to a runtime copy
├── spikes/
│   └── native-worker/      # Disposable DMS-021 harness; separate Cargo lockfile
├── docs/                   # All project documentation
│   ├── architecture/       # Approved architecture and flow diagrams
│   ├── agents/             # AGENT-CRITICAL: OVERVIEW.md, CONVENTIONS.md, STATUS.md
│   ├── decisions/          # ADRs
│   ├── CHANGELOG.md
│   ├── requirements.md
│   ├── issues.md
│   ├── manual-testing.md
│   └── dev-setup.md        # Onboarding and hook setup
├── scripts/
│   ├── setup-hooks.sh      # Installs the pre-commit check
│   └── parity/             # ComfyUI reference generator (developer tooling, ADR-022)
├── CLAUDE.md / AGENTS.md / GEMINI.md / .cursor/rules/   # Agent entry points
├── CONTRIBUTING.md         # Workflow + merge policy + hygiene
├── Makefile                # `make check`, `make native`, `make setup-hooks`
└── .github/workflows/ci.yml # Cross-platform checks
```

Follow [repository naming rules](CONVENTIONS.md#8-repository-layout-and-naming)
and [ADR-008](../decisions/0008-repository-layout-and-naming.md) when adding code.
Application names describe purpose; reusable Rust folder/package names match
`dmstudio-<responsibility>`. Keep framework conventions within apps, Tauri
adapters thin, and experiments separate. Add no speculative packages.
Update this tree and the README map together as the project grows.

---

## Further reading

External docs / wikis that were used to inform this scaffold (read these for deeper context):

- [DM Studio product vision (draft v0.4)](../dmstudio-product-vision.md) — problem, landscape, requirements, proposed architecture, and phased plan.
