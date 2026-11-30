# DM Studio

> A platform for running diffusion-model inference across multiple environments.

---

## Status

See [`docs/agents/STATUS.md`](docs/agents/STATUS.md) for current phase, in-progress work, and what's next.

## Install or update

Run the same command again to update to the latest
[release](https://github.com/shmmsra/dmstudio/releases). Your models, settings,
and images are kept.

macOS (Apple Silicon, macOS 13.3 or later):

```bash
curl -fsSL https://raw.githubusercontent.com/shmmsra/dmstudio/main/scripts/install.sh | bash
```

Windows x64 (NVIDIA GPU with driver 527.41 or later), in PowerShell:

```powershell
irm https://raw.githubusercontent.com/shmmsra/dmstudio/main/scripts/install.ps1 | iex
```

Set `DMSTUDIO_VERSION=v0.1.0` (any release tag) to install a specific version,
for example to roll back. Builds are unsigned: if you download a release asset
in a browser instead, macOS Gatekeeper and Windows SmartScreen will warn. The
Windows download is large because it includes NVIDIA's CUDA runtime
libraries; Windows PCs without an NVIDIA GPU cannot generate images yet.
Uninstall by deleting `DM Studio.app` on macOS, or on Windows the
`%LOCALAPPDATA%\Programs\DM Studio` folder and its Start menu shortcut. See [ADR-029](docs/decisions/0029-bundled-runtime-and-unsigned-github-releases.md).

**Rollback warning for the DMS-085 development build**: Opening existing app
data migrates its registry to schema v19. Older app versions cannot open that
registry. Before upgrading, quit DM Studio and make a private, consistent
SQLite backup of `registry.sqlite3`, including any WAL state. Restoring that
backup for an older version loses later registry changes; copied PNGs remain
on disk, but older versions cannot faithfully re-run v2 adapter metadata.
Registry backups may contain catalog credentials and should be protected.
See [ADR-033](docs/decisions/0033-lora-integration.md).

Experimental MOSS-Image, Krea 2 and Qwen-Image setups are in progress. Review
each model's license and access requirements, and see
[DMS-085](docs/issues.md) for validated workflows and current limitations.

## Getting started

Full setup — language toolchains, dependencies, tools, agent skills, MCP servers, git hooks — is documented in **[`docs/dev-setup.md`](docs/dev-setup.md)**. Read that first on a fresh clone.

Quick start (assumes prerequisites already installed — see dev-setup.md for those):

```bash
git clone <repo-url>
cd dmstudio
npm ci             # install all npm workspace dependencies
make setup-hooks    # one-time: installs the pre-commit hook
make check   # verify baseline
```

## Project layout

```
.
├── apps/
│   ├── desktop/
│   │   ├── src/                 # React/TypeScript UI and colocated tests
│   │   ├── src-tauri/           # Tauri shell, native adapters, capabilities, icons
│   │   └── package.json         # Desktop dependencies and tool commands
│   └── inference-worker/       # Isolated Rust worker and pinned native bridge
├── crates/
│   ├── dmstudio-data/          # Local SQLite registry, settings, and OS credentials
│   ├── dmstudio-resolver/       # Independent Rust resolver and fixtures
│   └── dmstudio-worker/         # Worker protocol and process supervisor
├── recipes/                    # Bundled setup recipes, embedded in the app
│   ├── index.lock.json         # Pinned revisions and hashes of bundled data
│   ├── families/               # Per-family generation settings cards
│   └── parity/                 # Fixed-seed reference images and parity records
├── third_party/
│   └── stable-diffusion.cpp/   # Pinned native runtime (git submodule)
├── spikes/
│   └── native-worker/          # Disposable DMS-021 feasibility harness
├── docs/
│   ├── agents/                 # Canonical context, conventions, and status
│   ├── decisions/              # Architecture decision records
│   ├── dev-setup.md            # Onboarding
│   ├── manual-testing.md       # Native verification runbook
│   └── issues.md               # In-repo ticket tracker
├── scripts/                    # Repository maintenance scripts
├── Cargo.toml / Cargo.lock     # Product Rust workspace and shared lockfile
├── package.json                # npm workspace and root command forwarding
├── package-lock.json           # Single product npm lockfile
└── Makefile                    # Shared local/CI check gate and native build
```

Group applications by purpose; retain framework conventions inside each app.
Reusable Rust packages use matching `dmstudio-<responsibility>` folder/package
names. Experiments stay separate from production. See
[repository conventions](docs/agents/CONVENTIONS.md#8-repository-layout-and-naming)
and [ADR-008](docs/decisions/0008-repository-layout-and-naming.md).

Run commands from the repository root:

```bash
make native         # once: fetch the pinned runtime and build the bridge/worker
npm run tauri dev   # native desktop development
npm run dev        # frontend-only development
make check         # product Rust and frontend checks
```

Generated `node_modules/`, `target/` (including the `target/native/` bridge
build), `apps/desktop/dist/`, and retained local
`tmp/` artifacts are ignored, not source modules. The disposable spike has a
separate lockfile and test command documented in its
[README](spikes/native-worker/README.md). Local product worker build instructions
are in [`apps/inference-worker/README.md`](apps/inference-worker/README.md).

## AI-Driven SDLC

This project is built by humans collaborating with multiple AI coding agents (Claude, Codex, Cursor, Gemini) across many sessions. The workflow is documented in **[`CONTRIBUTING.md`](CONTRIBUTING.md)** and is non-optional. Highlights:

- **Plan first** — agents write a plan and wait for explicit human approval before coding.
- **Pre-commit gate** — `make check` runs whitespace checks, Rust formatting/lint/tests/build checks, and frontend formatting/lint/type-check/tests/build.
- **Docs as part of done** — every feature updates `STATUS.md`, `CHANGELOG.md`, `requirements.md`, `issues.md`, and (if dependencies changed) `dev-setup.md`.
- **Commit attribution** — no co-author trailer or automatic audit is enabled; see `CONTRIBUTING.md`.
- **Merge policy**: `direct` (see [`CONTRIBUTING.md §6`](CONTRIBUTING.md)).

If you're a new contributor (human or agent), read in this order: this file → `docs/dev-setup.md` → `docs/agents/OVERVIEW.md` → `CONTRIBUTING.md`.

## License

PolyForm Strict 1.0.0 — see [`LICENSE`](LICENSE).

## Support and security

Support is best-effort and currently limited to the tested platform boundary
in [ADR-004](docs/decisions/0004-initial-platform-and-hardware-matrix.md).
Only the latest release with its pinned runtime is in scope; there is no
response-time or runtime-support guarantee. Do not disclose vulnerabilities in
public issues. See [`SECURITY.md`](SECURITY.md) for the private reporting
channel and current limitations.

## Owner

Shivam Mishra
