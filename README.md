# DM Studio

> A platform for running diffusion-model inference across multiple environments.

---

## Status

See [`docs/agents/STATUS.md`](docs/agents/STATUS.md) for current phase, in-progress work, and what's next.

## Getting started

Full setup — language toolchains, dependencies, tools, agent skills, MCP servers, git hooks — is documented in **[`docs/dev-setup.md`](docs/dev-setup.md)**. Read that first on a fresh clone.

Quick start (assumes prerequisites already installed — see dev-setup.md for those):

```bash
git clone <repo-url>
cd dmstudio
# install dependencies — see docs/dev-setup.md §2
make setup-hooks    # one-time: installs the pre-commit hook
make check   # verify baseline
```

## Project layout

```
docs/
├── agents/             # AI-agent rules — read FIRST on every session
│   ├── OVERVIEW.md     # Context, architecture, tech stack
│   ├── CONVENTIONS.md  # Hard constraints — non-negotiable
│   └── STATUS.md       # Current state + what's next
├── dev-setup.md        # Onboarding
├── decisions/          # ADRs — read before changing anything covered
├── CHANGELOG.md
├── requirements.md
├── manual-testing.md
└── issues.md           # Ticket tracker (in-repo)
```

## AI-Driven SDLC

This project is built by humans collaborating with multiple AI coding agents (Claude, Codex, Cursor, Gemini) across many sessions. The workflow is documented in **[`CONTRIBUTING.md`](CONTRIBUTING.md)** and is non-optional. Highlights:

- **Plan first** — agents write a plan and wait for explicit human approval before coding.
- **Pre-commit gate** — `make check` currently checks staged and unstaged whitespace; choose a stack and configure tests before product implementation.
- **Docs as part of done** — every feature updates `STATUS.md`, `CHANGELOG.md`, `requirements.md`, `issues.md`, and (if dependencies changed) `dev-setup.md`.
- **Commit attribution** — no co-author trailer or automatic audit is enabled; see `CONTRIBUTING.md`.
- **Merge policy**: `direct` (see [`CONTRIBUTING.md §6`](CONTRIBUTING.md)).

If you're a new contributor (human or agent), read in this order: this file → `docs/dev-setup.md` → `docs/agents/OVERVIEW.md` → `CONTRIBUTING.md`.

## License

PolyForm Strict 1.0.0 — see [`LICENSE`](LICENSE).

## Owner

Shivam Mishra
