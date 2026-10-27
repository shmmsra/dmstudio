# DM Studio — Dev Environment Setup

> Canonical onboarding guide for DM Studio. Follow this top-to-bottom on a fresh clone.
>
> **If you add a new dependency, tool, MCP server, or agent skill while working in this repo, update this file in the same commit.** Onboarding the next agent on a fresh clone is the regression test.

---

## 1. Prerequisites — language toolchains

The application stack has not been selected yet, so no language toolchain is currently required. Choose the stack before the first product-code implementation, then record its supported version and installation instructions here.

The disposable DMS-021 feasibility spike additionally uses Rust stable, CMake 3.20+, and a C/C++17 toolchain. These are spike-only prerequisites, not a decision about the application stack. See [`spikes/dms-021/README.md`](../spikes/dms-021/README.md) for pinned-source and platform-specific build commands.

Cargo installs the spike's `ctrlc`, `libloading`, and `image` dependencies during the
documented build; `image` enables only PNG/PNM decoding for generated-output checks.
Both Rust workers and the C++ bridge must be rebuilt for the Metal batched-CFG
workaround. Agents run tests only on the current native device; other platforms are
human manual verification, not container or VM runs.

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

# No application dependencies are configured until the stack is selected.
make setup-hooks
make check
```

After choosing a language/framework, add its exact dependency installation command here and update `make check`.

---

## 3. Required external tools / CLIs

| Tool | Purpose | Install |
|------|---------|---------|
| `git` | Version control | Pre-installed on macOS/Linux |
| `make` | Build entry point | `brew install make` / `apt install make` |
| `rustc` / `cargo` | DMS-021 disposable Rust harness only | Install the current stable toolchain with [rustup](https://rustup.rs/) |
| `cmake` and C/C++17 compiler | DMS-021 native runtime and FFI bridge only | `brew install cmake` plus Xcode tools / Visual Studio C++ tools / distro compiler |

*Add rows for project-specific tools — e.g. `gh` CLI, `terraform`, `docker`, `kubectl`, `psql`, language-specific formatters/linters not bundled with the toolchain.*

---

## 4. Agent skills and MCP servers

This project integrates with the following agent skills / MCP servers. Install / authorise them in your local Claude Code / Codex / Cursor / Gemini setup before working in this repo.

| Skill / MCP | Purpose | How to install |
|-------------|---------|----------------|
| `ai-sdlc-bootstrap` | The skill that scaffolded this workflow (already applied) | n/a |

*Add rows when you integrate new skills or MCP servers. Include the install command + any auth steps. If a skill is required for an end-to-end test path, note that here.*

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

The current gate checks staged and unstaged whitespace only. No product tests, type checker, or linter are configured until a stack is selected.

---

## 7. Editor / IDE setup

The repo carries workspace settings for the IDEs the team uses. Open the repo in your editor of choice and accept the recommended extensions when prompted.

- **VS Code**: `.vscode/extensions.json` lists recommended extensions; settings in `.vscode/settings.json`.
- **Cursor**: `.cursor/rules/dm-studio.mdc` configures the project rules. Cursor reads it automatically.
- **JetBrains / Zed / other**: see project-specific notes if present.

*Remove entries for IDEs the project doesn't ship configs for. Add entries if you add IDE configs later.*

---

## 8. Environment variables / secrets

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
