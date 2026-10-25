# DM Studio — Dev Environment Setup

> Canonical onboarding guide for DM Studio. Follow this top-to-bottom on a fresh clone.
>
> **If you add a new dependency, tool, MCP server, or agent skill while working in this repo, update this file in the same commit.** Onboarding the next agent on a fresh clone is the regression test.

---

## 1. Prerequisites — language toolchains

The application stack has not been selected yet, so no language toolchain is currently required. Choose the stack before the first product-code implementation, then record its supported version and installation instructions here.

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
