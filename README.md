<div align="center">

<img src="apps/desktop/src-tauri/icons/128x128@2x.png" alt="DM Studio icon" width="112" height="112">

# DM Studio

**Discover, download and run image-generation models on your own computer.**<br>
A native, Python-free desktop app: the LM Studio experience for diffusion models.

[![CI](https://github.com/shmmsra/dmstudio/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/shmmsra/dmstudio/actions/workflows/ci.yml)
[![Version](https://img.shields.io/badge/version-0.1.0-blue)](VERSION)
[![Status](https://img.shields.io/badge/status-alpha-orange)](#project-status)
[![Platforms](https://img.shields.io/badge/platforms-macOS%20%7C%20Windows-lightgrey)](#supported-platforms)
[![License: PolyForm Strict 1.0.0](https://img.shields.io/badge/license-PolyForm%20Strict%201.0.0-red)](LICENSE)

[Install](#install) · [Features](#features) · [Status](#project-status) · [Build from source](#build-from-source) · [Documentation](#documentation) · [Contributing](#contributing)

</div>

---

## Why DM Studio?

Running diffusion models locally usually means Python environments, node
graphs and guessing which files belong together. DM Studio packages the whole
workflow into one native app: browse Hugging Face and CivitAI, download a
complete, verified model setup, check whether it fits your hardware, and
generate. Inference runs on your machine through
[stable-diffusion.cpp](https://github.com/leejet/stable-diffusion.cpp) in an
isolated worker process, so a crash or out-of-memory error never takes the app
down with it.

## Features

**Models**
- 🔎 **One search across Hugging Face and CivitAI**, with sanitized model
  descriptions, example images and per-file compatibility checks before you
  download.
- 🧩 **Content-based model detection**: files are recognized from their
  tensors, not their filenames, with visible evidence and safe abstention when
  a file can't be identified.
- 📦 **Curated setups** that pin exact files, revisions and checksums, plus
  reusable custom setups for your own file stacks, LoRAs and defaults.
- ⬇️ **Resumable, integrity-checked downloads** with a persistent queue,
  deduplicated storage, local imports and bookmarks.
- 📏 **Hardware-fit estimates** for every model before you commit disk space.

**Generation**
- 🎨 **Text-to-image** with recommended per-family defaults, presets, advanced
  overrides, live previews, a job queue and cancellation.
- 🖼️ **Image-to-image and mask-based inpainting** with adjustable strength
  and feathering.
- 🎚️ **LoRAs**: up to eight local or CivitAI SafeTensors adapters, each with its
  own weight, and known-mismatch protection.
- 🔁 **Reproducible outputs**: every PNG embeds its full generation metadata,
  and the Gallery can re-run any image with the same model stack.

**App**
- 🗂️ **Gallery** with filters, sorting and conservative, source-based
  potentially-NSFW labels with thumbnail blurring.
- 📖 **Searchable offline Help** explaining model families, files, inference
  controls and hardware trade-offs in plain language.
- 🔒 **Local by default**: images, models and settings stay on your device.
  Diagnostic logs are local, rotated and never include prompts, paths or
  credentials.

## Supported models

| Family | Status | Workflows |
|---|---|---|
| Stable Diffusion 1.5 | ✅ Supported | Text-to-image, image-to-image, inpainting, LoRAs |
| Stable Diffusion XL | ✅ Supported | Text-to-image, image-to-image, inpainting, LoRAs |
| FLUX.1 | ✅ Supported | Text-to-image, image-to-image, inpainting, LoRAs |
| MOSS-Image | 🧪 Experimental | Text-to-image, image-to-image, inpainting; LoRAs on Base and SFT |
| Krea 2 | 🧪 Experimental | Text-to-image; image-to-image and inpainting on Turbo |
| Qwen-Image | 🧪 Experimental | Text-to-image; image-to-image on 2.1 Turbo |

Image-to-image and inpainting are verified on Apple silicon with Metal.
Experimental setups are pinned and validated for specific workflows only; see
[DMS-085](docs/issues.md) for current results and limitations. Review each
model's license and access requirements before downloading.

## Project status

DM Studio is in **active alpha development**. The image workflow is usable
end to end, and features are verified on native hardware before they are
marked complete. Expect rough edges and breaking changes to stored data
between versions. See [`docs/agents/STATUS.md`](docs/agents/STATUS.md) for
detailed, current progress.

### Supported platforms

| Platform | GPU backend | Support level |
|---|---|---|
| macOS 13.3+ on Apple silicon | Metal | ✅ Primary, release-blocking |
| Windows x64 | NVIDIA CUDA (driver 527.41+) | 🟡 Supported, not release-blocking |
| Linux | — | ⚪ Builds in CI; not yet supported at runtime |

Testing baselines are an Apple M3 Max MacBook Pro with 48 GB and a Windows 11
laptop with an NVIDIA RTX A1000 (4 GB). Other Apple silicon Macs are best-effort. Windows
PCs without an NVIDIA GPU cannot generate images yet. See
[ADR-004](docs/decisions/0004-initial-platform-and-hardware-matrix.md).

### Roadmap

| Phase | Scope | Status |
|---|---|---|
| 0 | Project bootstrap | ✅ Complete |
| 1 | Decisions and feasibility | 🔄 In progress |
| 2 | Resolver, hardware detection and UI foundation | 🔄 In progress |
| 3 | Curated image workflow | 🔄 In progress |
| 4 | Catalog expansion | 🔄 In progress |
| 5 | Video generation | 📋 Planned |
| 6 | Local integrations (MCP, OpenAI-compatible API, LM Studio import) | 📋 Planned |
| 7 | Resolver ecosystem and expansion | 📋 Planned |

The full breakdown is in [`docs/requirements.md`](docs/requirements.md), and
individual tickets are tracked in [`docs/issues.md`](docs/issues.md).

## Install

Run the same command again to update to the latest
[release](https://github.com/shmmsra/dmstudio/releases). Your models, settings
and images are kept.

**macOS** (Apple silicon, macOS 13.3 or later):

```bash
curl -fsSL https://raw.githubusercontent.com/shmmsra/dmstudio/main/scripts/install.sh | bash
```

**Windows x64** (NVIDIA GPU with driver 527.41 or later), in PowerShell:

```powershell
irm https://raw.githubusercontent.com/shmmsra/dmstudio/main/scripts/install.ps1 | iex
```

<details>
<summary>Installing a specific version, unsigned builds and uninstalling</summary>

- **Specific version or rollback**: set `DMSTUDIO_VERSION` to a release tag,
  for example `DMSTUDIO_VERSION=v0.1.0`, before running the installer.
- **Unsigned builds**: if you download a release asset in a browser instead,
  macOS Gatekeeper and Windows SmartScreen will warn. The Windows download is
  large because it includes NVIDIA's CUDA runtime libraries. See
  [ADR-029](docs/decisions/0029-bundled-runtime-and-unsigned-github-releases.md).
- **Uninstall**: delete `DM Studio.app` on macOS. On Windows, delete the
  `%LOCALAPPDATA%\Programs\DM Studio` folder and its Start menu shortcut.

</details>

<details>
<summary>Upgrading from a DMS-085 development build</summary>

Opening existing app data migrates its registry to schema v19, which older app
versions cannot open. Before upgrading, quit DM Studio and make a private,
consistent SQLite backup of `registry.sqlite3`, including any WAL state.
Restoring that backup for an older version loses later registry changes;
copied PNGs remain on disk, but older versions cannot faithfully re-run v2
adapter metadata. Registry backups may contain catalog credentials and should
be protected. See [ADR-033](docs/decisions/0033-lora-integration.md).

</details>

## Build from source

Full setup, including toolchains, dependencies and git hooks, is in
**[`docs/dev-setup.md`](docs/dev-setup.md)**. With the prerequisites
installed (Rust 1.93.1, Node.js 24.16.0, CMake and a C++17 compiler):

```bash
git clone https://github.com/shmmsra/dmstudio.git
cd dmstudio
npm ci              # install npm workspace dependencies
make setup-hooks    # one-time: install the pre-commit hook
make native         # fetch the pinned runtime and build the native worker
npm run tauri dev   # run the desktop app in development mode
```

| Command | Purpose |
|---|---|
| `make check` | Full pre-commit gate: formatting, linting, type checks, Rust and UI tests, builds |
| `npm run tauri dev` | Run the native desktop app in development mode |
| `npm run dev` | Frontend-only development server |
| `make native` | Build the native bridge and inference worker (`target/native/`) |

## Architecture

```mermaid
flowchart LR
    UI["React + TypeScript UI"] -- "Tauri commands" --> Core["Rust core<br>resolver · registry · downloads"]
    Core -- "versioned JSON over stdio" --> Worker["Isolated inference worker<br>(Rust)"]
    Worker -- "C ABI" --> SD["stable-diffusion.cpp / ggml<br>Metal · CUDA"]
    Core --- DB[("SQLite<br>registry · gallery")]
    Core -- "HTTPS" --> Catalogs["Hugging Face · CivitAI"]
```

- **Desktop shell**: [Tauri v2](https://tauri.app) with a React 19 and Vite
  frontend ([ADR-005](docs/decisions/0005-rust-tauri-inference-worker.md),
  [ADR-006](docs/decisions/0006-react-vite-frontend-foundation.md)).
- **Core**: platform-agnostic Rust crates for the model resolver, local data
  and worker supervision.
- **Inference**: a separate worker process drives a pinned stable-diffusion.cpp
  build, so native crashes are contained and reported.

<details>
<summary>Repository layout</summary>

```
.
├── apps/
│   ├── desktop/                # Tauri app: React UI (src/) and Rust shell (src-tauri/)
│   └── inference-worker/       # Isolated Rust worker and pinned native bridge
├── crates/
│   ├── dmstudio-data/          # Local SQLite registry, settings and credentials
│   ├── dmstudio-resolver/      # Independent model resolver and fixtures
│   └── dmstudio-worker/        # Worker protocol and process supervisor
├── recipes/                    # Bundled, pinned setup recipes and parity records
├── third_party/
│   └── stable-diffusion.cpp/   # Pinned native runtime (git submodule)
├── spikes/                     # Disposable feasibility experiments
├── docs/                       # Status, decisions, requirements and runbooks
├── scripts/                    # Install and maintenance scripts
└── Makefile                    # Shared local/CI check gate and native build
```

Conventions are in [`docs/agents/CONVENTIONS.md`](docs/agents/CONVENTIONS.md#8-repository-layout-and-naming)
and [ADR-008](docs/decisions/0008-repository-layout-and-naming.md).

</details>

## Documentation

| Document | Contents |
|---|---|
| [Project overview](docs/agents/OVERVIEW.md) | Architecture, tech stack and key decisions |
| [Current status](docs/agents/STATUS.md) | Progress, verification results and what's next |
| [Requirements](docs/requirements.md) | Phased roadmap with completed and planned work |
| [Architecture decisions](docs/decisions/) | ADRs explaining why the project works the way it does |
| [Changelog](docs/CHANGELOG.md) | What changed and why |
| [Product vision](docs/dmstudio-product-vision.md) | Problem, landscape and long-term direction |
| [Manual testing](docs/manual-testing.md) | Native verification runbook |

## Contributing

DM Studio is built by a human owner working with AI coding agents (Claude,
Codex, Copilot, Cursor and Gemini), using a documented, test-driven workflow:

- **Plan first**: non-trivial changes start with a written plan that the owner
  approves before any code is written.
- **Test-driven**: tests are written with every change, and `make check` must
  pass before each commit.
- **Verified on real hardware**: runtime changes are manually verified on
  native devices before they land.
- **Docs are part of done**: status, changelog, requirements, tickets and ADRs
  are updated with every change.

Read [`CONTRIBUTING.md`](CONTRIBUTING.md) before opening a pull request. New
contributors, human or agent, should read this file, then
[`docs/dev-setup.md`](docs/dev-setup.md),
[`docs/agents/OVERVIEW.md`](docs/agents/OVERVIEW.md) and `CONTRIBUTING.md`.

## Support and security

Support is best-effort and limited to the [tested platforms](#supported-platforms).
Only the latest release with its pinned runtime is in scope, with no
response-time guarantee. Please report bugs and feature requests through
[GitHub Issues](https://github.com/shmmsra/dmstudio/issues).

**Do not report security vulnerabilities in public issues.** See
[`SECURITY.md`](SECURITY.md) for the private reporting channel.

## License

DM Studio is **source-available** under the
[PolyForm Strict License 1.0.0](LICENSE). You may use it for personal,
noncommercial purposes such as experimentation, study and hobby projects.
Commercial use, modifying the software and redistributing it are not
permitted. It is not an OSI-approved open-source license.

Third-party components keep their own licenses, including the MIT-licensed
[stable-diffusion.cpp](third_party/stable-diffusion.cpp/LICENSE) and
[ggml](third_party/stable-diffusion.cpp/ggml/LICENSE). Models you download
are governed by their own licenses and access terms.

## Acknowledgements

DM Studio builds on
[stable-diffusion.cpp](https://github.com/leejet/stable-diffusion.cpp),
[ggml](https://github.com/ggml-org/ggml), [Tauri](https://tauri.app) and
[React](https://react.dev), and discovers models through
[Hugging Face](https://huggingface.co) and [CivitAI](https://civitai.com).
Its desktop experience is inspired by [LM Studio](https://lmstudio.ai).

---

<div align="center">

Made by [Shivam Mishra](https://github.com/shmmsra)

</div>
