# DM Studio — Dev Environment Setup

> Canonical onboarding guide for DM Studio. Follow this top-to-bottom on a fresh clone.
>
> **If you add a new dependency, tool, MCP server, or agent skill while working in this repo, update this file in the same commit.** Onboarding the next agent on a fresh clone is the regression test.

---

## 1. Prerequisites — language toolchains

The application stack is selected by DMS-005: Rust core and worker, Tauri v2
desktop shell, and a C++17 stable-diffusion.cpp worker adapter. DMS-022 pins the
foundation to Rust 1.93.1, Node.js 24.16.0/npm, React 19.3.1, TypeScript 6.0.3,
Vite 8.3.5, and Vitest 5.0.5. Cargo and npm lockfiles pin resolved dependencies.
The C++17 compiler and CMake baselines are platform-specific; see
[`ADR-007`](decisions/0007-native-cpp-toolchain-baseline.md). The promoted
product worker passed native macOS Metal and Windows RTX A1000 CUDA smoke
verification. Windows validation on 2026-10-28 used Node 24.18.0 rather than
pinned 24.16.0; the required project version remains unchanged.

The DMS-021 feasibility spike used Rust stable, CMake 3.20+, and a C/C++17
toolchain. DMS-024 promotes the pinned stable-diffusion.cpp C ABI path into the
product worker; it does not adopt the spike harness or MLX pipeline. Product
native build commands and local-artifact requirements are in the
[inference-worker README](../apps/inference-worker/README.md); the spike README
documents pinned-source setup and platform-specific feasibility commands.

Cargo installs the spike's `ctrlc`, `libloading`, and `image` dependencies during the
documented build; `image` enables only PNG/PNM decoding for generated-output checks.
Separately, DMS-063 uses locked stable `image` 0.25.10 with only BMP/JPEG
codecs and `jpeg-decoder` 0.3.2 without default features in the desktop crate.
The latter checks for missing JPEG end markers and other decoder-detected errors
before conversion; it does not detect every malformed scan. Both are installed
by Cargo and require no additional system tools. JPEG validation and conversion
each decode the image, so large references can take more time and memory.
Both Rust workers and the C++ bridge must be rebuilt for the Metal batched-CFG
workaround. Agents run tests only on the current native device; other platforms are
human manual verification, not container or VM runs.

DMS-011 uses the locked `reqwest` 0.13.5 blocking client for HTTP(S),
`fs2` for available-space checks and cross-process transfer locks, and the
existing `sha2` crate for content identity and integrity verification. These
are ordinary Cargo dependencies; no additional tools, credentials, or model
downloads are required for the local-server tests.

DMS-013 uses the stable `tauri-plugin-opener` v2 Cargo dependency (resolved in
`Cargo.lock`) to open a selected model's Hugging Face page in the system browser.
DMS-016 opens CivitAI model pages the same way, through an ID-validating command.
The frontend calls a repository-ID-validating Rust command; no generic
URL-opening frontend permission, JavaScript package, or additional system tool
is required. Catalog tokens are managed in **Settings → Connected catalogs**
and stored through the existing OS credential-store adapter.

DMS-058 rich descriptions add exact stable npm dependencies `react-markdown`
10.1.0, `remark-gfm` 4.0.1, `rehype-raw` 7.0.0, and `rehype-sanitize` 6.0.0;
`npm ci` installs them from the shared lockfile. HTML parsing is followed by
sanitization before React rendering. A separate validating native command opens
user-clicked HTTPS description links; it does not grant general frontend opener
permission. Relative image addresses resolve against the pinned model-card
location. Images load automatically (owner-approved), omit referrers and never
receive the app's catalog tokens. Their hosts still receive normal image requests;
this is not telemetry, but offline/blocked hosts can leave visible placeholders.
No scripts, embedded frames, or credential-bearing URLs are accepted.

DMS-060 adds the stable `log` and `tauri-plugin-log` v2 Cargo dependencies,
pinned by `Cargo.lock`; there is no new npm package or system prerequisite.
Settings → Advanced diagnostics shows the OS-specific application log directory
(macOS: `~/Library/Logs/com.dmstudio.desktop/`). `dmstudio.log` rotates near
2 MiB with three retained rotations. Only explicit event categories and timings
are persisted; dependency messages, credentials, prompts, arbitrary error text,
and full model paths are excluded. There is no remote collector or telemetry.
Worker crash stderr remains a separate, bounded diagnostic channel. When
retaining test evidence, copy only the relevant non-sensitive application logs
to repository `tmp/`; inspect any worker stderr before sharing it.

### App-hosted MCP for chat clients (DMS-031)

The desktop app can expose a curated MCP tool set over authenticated
Streamable HTTP for compatible clients, targeting Claude Code, GitHub Copilot,
OpenCode, Google Antigravity, LM Studio, and Unsloth. The app must be running;
the feature is disabled by default and the endpoint is reachable only from the
same computer. It does not provide the deferred headless mode or REST API.

1. In DM Studio, open **Settings → AI agent access (MCP)**, enable the server,
   and copy the displayed endpoint and bearer token.
2. In the client's MCP configuration, add a remote HTTP/Streamable HTTP server
   with the URL and header below. Use the client's own configuration UI or
   current documentation for its exact syntax and configuration scope:

   ```text
   URL: http://127.0.0.1:39127/mcp
   Authorization: Bearer <token copied from DM Studio>
   ```

3. Ask the client to list available MCP tools. The DM Studio tools cover
   catalog and recipe discovery, explicit downloads and queue management,
   generation/editing and job management, bookmarks, and Gallery access.
   The installed server's tool list is authoritative; not every workflow is
   available as a single call.
4. Keep the token private. It grants the local tool access exposed by the
   server; do not put it in a repository, shared prompt, or log. Rotation in
   DM Studio immediately invalidates the previous token. Disabling the server
   or quitting DM Studio makes the endpoint unavailable.

Client support and configuration syntax vary by client version; these clients
have not all been independently verified. Use each
client's current MCP documentation and select a remote HTTP/Streamable HTTP
transport that can send a custom `Authorization` header. The server does not
expose catalog credentials, arbitrary Tauri commands, shell access, or
filesystem browsing. Downloads require an explicit download-tool call, and
generation still uses DM Studio's normal validation. Image source and mask
payloads are bounded; clients must be able to supply image bytes to use
image-to-image or inpainting tools.

Keep local test artifacts in the repository's git-ignored `tmp/` directory. DMS-021
uses `tmp/dms021-sdcpp` for upstream source, `tmp/dms021-build-mac` for the native
Mac build, `tmp/dms021-cargo-target` for Rust output, and
`tmp/dms021-sd15.safetensors` for the model. Generated images and diagnostic logs
are also retained under `tmp/`; none of these are committed.

The optional DMS-021 Rust MLX experiment additionally needs Xcode's **Metal
Toolchain component**. `xcrun --find metal` alone can find a launcher without the
compiler: confirm `xcrun metal --version` works. On the tested Mac the component
was installed using:

```sh
xcodebuild -downloadComponent MetalToolchain \
  -exportPath "$PWD/tmp/dms021-metal-toolchain"
xcrun metal --version
```

Apple stores the installed component in an OS-managed location; its exported
bundle remains under repo `tmp/`. The verified build used Xcode 26.6, component
17F109, installed Rust 1.93.1 via `cargo +stable` (overriding the candidate's
requested 1.96.0), locked dependencies, and `MACOSX_DEPLOYMENT_TARGET=26.2`.
Set that deployment target and `RUST_TEST_THREADS=1` explicitly when building
through `--manifest-path` from the repository root; the child checkout's Cargo
configuration is not automatically applied there.

This is a spike-only Rust/native-MLX pipeline, not a Python/Swift inference
dependency or product-stack selection. Source/cache/builds use
`tmp/dms021-mlx-gen`, `tmp/dms021-mlx-cargo-home`, and `tmp/dms021-mlx-target`;
the verified SDXL snapshot is `tmp/dms021-sdxl-base` (CreativeML Open RAIL++-M).
Model and build artifacts together exceed 10 GiB; check free disk before
rebuilding/downloading and do not discard retained evidence automatically.
See the [local MLX runbook](manual-testing.md#rust-mlx-sdxl-local-trial) for
commands and its retained-artifact prerequisite.

---

## 2. Clone and install dependencies

```bash
git clone <repo-url>
cd dmstudio

rustup toolchain install 1.93.1 --component rustfmt --component clippy
npm ci
make setup-hooks
make check
```

The repository's `rust-toolchain.toml` selects Rust 1.93.1 and its `rustfmt` and
`clippy` components. Use Node.js 24.16.0 as pinned in `.nvmrc`; `package-lock.json`
and `Cargo.lock` keep dependency resolution reproducible.
Use stable dependency and toolchain releases only, including test tooling;
nightly Rust is not required or permitted by the project workflow.

Run installation and developer commands from the repository root. The root npm
manifest forwards commands to the private `@dmstudio/desktop` workspace in
`apps/desktop/`; its manifest owns frontend dependencies and tool configuration.
Use the single root `package-lock.json`; do not create an app-local lockfile.
The root Cargo workspace includes `apps/desktop/src-tauri/`,
`apps/inference-worker/`, `crates/dmstudio-resolver/`, and
`crates/dmstudio-worker/`, sharing root `Cargo.lock` and `target/`.

```bash
npm run tauri dev   # launch the native desktop app
npm run dev        # frontend-only Vite server on 127.0.0.1:1420
npm test           # desktop UI tests
npm run build      # frontend build into apps/desktop/dist/
cargo test -p dmstudio-resolver
cargo test -p dmstudio-worker
cargo test -p dmstudio-inference-worker
```

The resolver's parser-hardening and offline corpus checks use the pinned stable
Rust toolchain and existing dependencies:

```bash
cargo test -p dmstudio-resolver --test parser_hardening --test held_out --locked -- --nocapture
```

The owner approved replacing the nightly-only fuzz harness with deterministic
randomized/mutation tests on 2026-10-28. These tests are not coverage-guided fuzzing
and do not provide sanitizer coverage. No extra LLVM, nightly, `rust-src`, or
`cargo-fuzz` installation is needed. See the DMS-009 section in
[`manual-testing.md`](manual-testing.md) for the commands and limitations.

The DMS-010 Windows measurement integration tests use the stable, locked
`windows-sys` 0.61 bindings as a Windows-only dev dependency for PDH and
process-memory APIs. Cargo resolves it normally; no new runtime DLL or
separate SDK installation is introduced. Ordinary tests do not require a
GPU. The ignored native WDDM telemetry/study checks require Windows WDDM's
`GPU Process Memory` performance-counter set. The 36-generation study also
requires the existing native CUDA bridge, NVIDIA reporting, and licensed
checkpoint; see the [Windows measurement runbook](manual-testing.md#dms-010-windows-cuda-memory-study).
Unavailable/invalid counters fail the native study rather than becoming
zero-valued measured requirements.

The opt-in Windows allocation tracer additionally uses the stable CUDA Toolkit
12.6 CUPTI headers, import library, and matching `cupti64_*.dll` (verified with
CUPTI 2024.3.1). These were already installed on the Windows baseline; no new
package was installed. `DMS_BUILD_CUDA_MEMORY_TRACE=ON` adds only test targets,
disabled by default. The build copies the matching CUPTI DLL beside the test
tracing DLL. Neither is linked into or distributed with the production bridge.
When `DMS_CUDA_MEMORY_TRACER` is explicitly supplied, the harness loads a
test-only forwarding bridge that starts CUPTI before loading the original
bridge and delegates unchanged calls to it. Environment-only CUDA injection
worked for the self-check executable but did not load for the dynamically
loaded production bridge; missing traces were rejected, not accepted as
WDDM-only results. `CUDA_INJECTION64_PATH` is used only on the synthetic
self-check child, not set globally. Ordinary tests and the desktop need no
CUPTI installation. Use a configured VS 2022 x64 compiler/Ninja
environment to build the optional targets. See the
[allocation-tracing runbook](manual-testing.md#dms-010-windows-cuda-allocation-tracing).
Requested CUDA allocations are not physical residency, and do not include
hidden driver/context/module overhead.

The ignored Windows frozen-candidate evaluation needs no CUPTI or additional
dependency: it reuses the original bridge, locked resolver/protocol libraries,
`sysinfo`, WDDM sampler, and `nvidia-smi`. Its candidate stays under ignored
`tmp/dms010-windows-candidate/`, separate from the production registry.
Require retained owner-approved evidence and a pre-evaluation freeze; the
harness rejects changed workload/budgets and records ineligible slots instead
of manufacturing a complete rated denominator. See the
[Windows evaluation runbook](manual-testing.md#dms-010-frozen-windows-candidate-evaluation).

The native-worker spike remains excluded from the product Cargo workspace and
has its own lockfile and [build/test commands](../spikes/native-worker/README.md).
The product worker's native bridge is built from the pinned stable-diffusion.cpp
git submodule at `third_party/stable-diffusion.cpp` (DMS-041,
[ADR-019](decisions/0019-native-runtime-submodule-and-dev-build.md)). Run
`make native` once before generating in `npm run tauri dev`. It fetches the
submodule with only `ggml` (about 300 MB of source, network required),
applies `patches/ggml/` and `patches/stable-diffusion.cpp/` to separate
build-time copies in `target/native/ggml-src` and `target/native/sdcpp-src`.
The latter requires selected LoRAs to apply at least one compatible tensor
pair (DMS-020); neither submodule is modified. Both copies refresh when their
pin or patch set changes. It then builds the bridge into `target/native/bin/`
and the debug worker. It needs
git, CMake 3.20+, and the ADR-007 compiler. On Windows, run it from an x64
Visual Studio developer prompt with the CUDA Toolkit and Ninja on `PATH`.
`make check` and CI do not need the submodule. Debug builds find the bridge
automatically; `DMS_SD_BRIDGE` overrides it. Details are in
[`apps/inference-worker/README.md`](../apps/inference-worker/README.md). Keep existing `tmp/dms021-*` evidence; it does not need to move.
Older ignored root `dist/` output is not the current desktop build output.
See [ADR-008](decisions/0008-repository-layout-and-naming.md) and the
[placement rules](agents/CONVENTIONS.md#8-repository-layout-and-naming).

DMS-010 hardware reporting uses the Rust `sysinfo` dependency for current system
memory, Apple's Metal API for the unified-memory GPU identity and working-set
limit, and `nvidia-smi` for NVIDIA discrete-VRAM details on Windows. The
Windows GPU report is unavailable when `nvidia-smi` or a supported NVIDIA
device is absent, or when multiple NVIDIA devices make the selected device
ambiguous; the UI surfaces a warning rather than estimating those values. No
extra package installation is required beyond the pinned Cargo dependencies
and the native platform toolchain. The macOS-only DMS-010 exploratory sampler
uses the platform SDK's `proc_pid_rusage` / `rusage_info_v4` API through the
native bridge to report worker physical footprint; it adds no Rust dependency
and does not provide equivalent Windows evidence.

Workload verification uses the stable Rust `sha2` 0.10 dependency, resolved
through the product Cargo lockfile; no external hashing tool is required for
generation. The macOS rated-evaluation test also uses the existing Metal crate
as a target-specific dev dependency. Reviewed profile data lives in
`crates/dmstudio-resolver/profiles/measured-v1.json`. The reference requires the
exact checkpoint and bridge hashes recorded there. Rebuilding the native bridge
can change its digest, so that optional measured profile stops matching.
Advisory size-based estimates (ADR-018) are unaffected, and re-measurement is
not required.
Keep model and bridge files immutable while generating. Do not copy hardware
serial numbers or raw provenance reports into committed evidence.

### Releases (DMS-030)

The root `VERSION` file is the release version. To release, edit it, run
`make version-sync` (updates the Cargo, npm, and Tauri manifests and lockfiles),
and merge to `main`. `.github/workflows/tag-on-version-bump.yml` then tags
`vX.Y.Z` and starts `.github/workflows/release.yml`, which runs `make bundle`
on macOS and Windows and publishes `DMStudio-macos-arm64.zip` and
`DMStudio-windows-x64.zip` to a GitHub Release. To rerun a failed
release, start **Release** manually on the existing tag. `make check` fails if
any manifest differs from `VERSION`.

`make bundle` builds a portable bridge in `target/native-release/`
(`GGML_NATIVE=OFF`; macOS 13.3 deployment target on macOS), the release worker, stages
them with licenses in `target/bundle-runtime/`, and runs `tauri build` with
`apps/desktop/src-tauri/tauri.bundle.conf.json` on macOS. On Windows it builds
only `dmstudio.exe` and zips it in a `DMStudio` folder with the staged runtime
beside it. Output is in `target/dist/`.
On Windows it needs the `make native` prompt plus `CUDA_PATH`; the CUDA
runtime, cuBLAS, and cuBLASLt DLLs and NVIDIA's EULA are copied from the
toolkit. CI uses CUDA 12.6.3. Builds are unsigned (macOS is ad-hoc signed);
see [ADR-029](decisions/0029-bundled-runtime-and-unsigned-github-releases.md).

---

## 3. Required external tools / CLIs

| Tool | Purpose | Install |
|------|---------|---------|
| `git` | Version control | Pre-installed on macOS/Linux |
| `make` | Build entry point | `brew install make` / `apt install make` |
| `rustc` / `cargo` | Selected Rust app core and worker | Install with [rustup](https://rustup.rs/); `rust-toolchain.toml` pins 1.93.1 plus `rustfmt` and `clippy` |
| Node.js / npm | Tauri React/TypeScript frontend | Install Node.js 24.16.0 from [Node.js](https://nodejs.org/); `.nvmrc` pins the version |
| React / TypeScript / Vite / Vitest | UI, type-checking, bundling, and frontend tests | `npm ci` installs exact versions from `package-lock.json` |
| ESLint / Prettier | Frontend linting and formatting | Installed by `npm ci` |
| Tauri CLI | Desktop development and build commands | Installed by `npm ci` |
| `cmake` and C++17 compiler | Build the stable-diffusion.cpp native worker adapter | macOS: Xcode 26.6 / AppleClang 21.0.0.21000101 and CMake 4.1.1; Windows: Visual Studio 2022 / MSVC 19.44.35222 and CMake 3.27.7; Linux build-only baseline: Ubuntu 24.04 / GCC 13.3.0 and CMake 3.28.3. See [ADR-007](decisions/0007-native-cpp-toolchain-baseline.md). |
| Tauri platform dependencies | Native desktop build and WebView | macOS: Xcode Command Line Tools; Windows: Microsoft C++ Build Tools and WebView2; Linux: WebKitGTK 4.1 development libraries and build tools. See [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/). |
| `make` | Shared local and CI check entry point | `brew install make` / `apt install make`; Windows: install GNU Make, e.g. `choco install make` |

Catalog API keys are stored in the local SQLite registry under DM Studio's
platform-resolved per-user app-data directory. They are not protected by
Keychain or another OS credential manager; protect the local files and backups.
After upgrading from an earlier version, re-enter saved catalog keys in
Settings. The app does not read or delete prior Keychain entries.
`cargo` fetches the Rust SQLite library as part of the normal build.

*Add rows for project-specific tools — e.g. `gh` CLI, `terraform`, `docker`, `kubectl`, `psql`, language-specific formatters/linters not bundled with the toolchain.*

### Optional: ComfyUI for output-parity references

Only needed to regenerate the fixed-seed reference images in
`recipes/parity/` (DMS-028, [ADR-022](decisions/0022-output-parity-validation.md));
the committed references are enough for `make check` and the native parity
test. Install [ComfyUI](https://www.comfy.org/) (the references were made with
Comfy Desktop's standalone ComfyUI 0.42.5, commit `483dae43`, torch 2.12.1 on
MPS) and run `scripts/parity/generate_references.py` with ComfyUI's own Python,
as shown in the [DMS-028 manual test](manual-testing.md#dms-028-output-parity-against-comfyui-references).
The product never depends on Python.

---

## 4. Agent skills and MCP servers

This project integrates with the following agent skills / MCP servers. Install / authorise them in your local Claude Code / Codex / Cursor / Gemini setup before working in this repo.

| Skill / MCP | Purpose | How to install |
|-------------|---------|----------------|
| `ai-sdlc-bootstrap` | The skill that scaffolded this workflow (already applied) | n/a |
| DM Studio app-hosted MCP | Let a compatible local chat client use the running desktop app's model, generation, and Gallery workflows | Enable **Settings → AI agent access (MCP)** in DM Studio; configure `http://127.0.0.1:39127/mcp` with `Authorization: Bearer <token>` in the client. See [app-hosted MCP setup](#app-hosted-mcp-for-chat-clients-dms-031). |

Add rows when integrating skills or MCP servers. Include install and
authentication steps; note any skill required for end-to-end tests.

---

## 5. Install the git hooks (one-time)

```bash
make setup-hooks
```

This installs:

- **pre-commit** — runs `make check` before every commit. Aborts if anything fails.
- No post-commit hook is installed; manual commit attribution is convention-only.

You only need to run `make setup-hooks` once per clone. Re-run it if you delete `.git/hooks/`.

---

## 6. Run the baseline check

```bash
make check
```

The gate checks staged and unstaged whitespace, Rust formatting/lint/tests/build,
frontend formatting/lint/type-check/tests/build. Install dependencies with
`npm ci` first. CI runs this same gate on macOS, Windows, and Linux; only native
macOS manual desktop verification is performed by this session.

---

## 7. Editor / IDE setup

The repo carries workspace settings for the IDEs the team uses. Open the repo in your editor of choice and accept the recommended extensions when prompted.

- **VS Code**: `.vscode/extensions.json` recommends rust-analyzer, ESLint, and Prettier alongside the shared project extensions; settings are in `.vscode/settings.json`.
- **Cursor**: `.cursor/rules/dm-studio.mdc` configures the project rules. Cursor reads it automatically.
- **JetBrains / Zed / other**: see project-specific notes if present.

*Remove entries for IDEs the project doesn't ship configs for. Add entries if you add IDE configs later.*

---

## 8. Environment variables / secrets

`DMS_SD_BRIDGE` overrides the debug desktop's automatically discovered native
bridge. Build the current bridge and worker with `make native`; older bridges
without `dms_sd_sampling_progress_v1` and the required LoRA exports need
rebuilding. A rebuilt bridge has a different digest and may not match an
older exact measured-fit profile; advisory estimates remain available.

`DMS_FLASH_ATTN` is a developer-only troubleshooting override, read when the
desktop supervisor or standalone worker starts. Leave it unset or set it to
`on` for the default deterministic flash-attention request; set it to `off`
to disable flash attention. Other values are rejected. The runtime can fall
back when a kernel is unsupported. Changing this value can change fixed-seed
pixels, and the value is not recorded in PNG metadata. There is no user-facing
setting. For example, on macOS:

```bash
DMS_FLASH_ATTN=off npm run tauri dev
```

For the DMS-028, DMS-014, DMS-039, and DMS-040 native tests, set a fresh
`DMS_TEST_RUN_ID` made only of letters, digits, `-`, and `_` to keep evidence
under `tmp/<run-id>/<test-name>/` without overwriting earlier runs. A test
refuses to reuse an existing namespaced output directory. See the
[native runbook](manual-testing.md#dms-052-deterministic-flash-attention).

If the project needs secrets:

1. Copy `.env.example` to `.env`.
2. Fill in the required values (ask the project owner for any internal ones).
3. **Never commit `.env`.** It's in `.gitignore`.

*Remove this section if the project has no secrets.*

---

## 9. Verify the agent workflow

Read `CLAUDE.md` (or `AGENTS.md`) and the canonical documents under `docs/agents/`. Run `make setup-hooks`, then `make check`. The pre-commit hook should invoke the same check. Do not create a test commit just to verify hook installation.

---

## 10. Troubleshooting

| Symptom | Likely cause | Fix |
|---------|--------------|-----|
| `make check` fails on a fresh clone | This file is stale | Update the install steps above and re-run |

*Add new rows as the team discovers recurring setup gotchas.*
