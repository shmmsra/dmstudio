# DM Studio — Engineering Conventions

> Hard constraints and contribution rules for all agents working in this repository.
> These apply to every session, every agent, every change — no exceptions.

---

## 1. Contribution workflow

### What counts as non-trivial (requires a written plan + explicit human approval before coding)

- Any new file
- More than one file modified
- Any change touching architecture, API, or IPC boundaries

### Exempt from the planning step (implement directly)

- Single-file bug fixes of 1–3 lines
- Pure documentation updates
- Adding tests for an interface that is already fully designed and approved
- Dependency version bumps

### Exempt from manual testing (may commit after `make check` + diff approval)

- Pure documentation updates with zero code changes
- Test-only additions with no logic change
- Dependency version bumps with no behavioural change
- Pure internal refactors where the public API and observable output are provably unchanged

---

## 2. Implementation rules

1. **TDD is mandatory** — write the test before (or alongside) any logic change, in the same commit.
2. **`make check` must pass** before every commit.
3. **No `--no-verify`** except for docs/housekeeping commits with zero code changes.
4. **Documentation is part of done** — see `CONTRIBUTING.md §5` for the full list of docs to update per session.
5. **Read before you edit; check callers before you change a signature** — Read a file before your first edit to it in a session, and re-read it if it may have changed since (e.g. after a pull, another agent's commit, or a generated/build step) — don't edit from a stale mental model. Before changing a function/method signature, exported symbol, or public API, search the codebase for every call site and update them in the same change.

---

## 3. Hard constraints

**Universal rules**:

- **No credentials in code**: API keys go in `.env` only (git-ignored). Secrets in code are a hard failure.
- **All decisions get an ADR**: If you're about to change something another agent might wonder about, write an ADR. Template in `docs/decisions/README.md`.
- **Linear history**: No `git merge --no-ff`. Use rebase or `git merge --ff-only`. Agents never run `git push`.

**Project-specific domain rules**:

- **Test only on the current device and its native OS.** Do not launch Docker, containers, VMs, emulators, or remote environments for testing. Leave other platforms to human manual verification and record their results as pending until supplied.
- **Keep local test artifacts in the repository's git-ignored `tmp/` directory**, not OS temporary storage, so checkpoints, build outputs, generated images, and logs remain available for later inspection. Never stage or commit its contents.

## 4. Approval-gated operations

The following operations **always** require explicit human approval before execution, beyond the standard plan + commit approval:

No additional domain-specific approval gates were selected. Standard plan and commit approval still apply.

If you are uncertain whether an operation falls under one of these categories, ask. The cost of asking is low; the cost of an unwanted change in any of these areas is high.

---

## 5. Code-review and merge policy

This project's policy: **`direct`**.

Changes may be merged directly to `main` after local review and explicit human approval. Keep history linear using rebase or fast-forward; agents never run `git push`.

Full detail in `CONTRIBUTING.md §6`.

---

## 6. Commit conventions

AI-authored commits do not use a `Co-Authored-By` trailer. Commit authorship is not automatically tagged or audited; no post-commit hook or commit log is installed. The human reviews and approves changes before committing.

## 7. Repository hygiene files

These files are project artefacts, not metadata. **Keep them current.** Updating them is part of "done" for any change that affects them.

| File | What changes it |
|------|-----------------|
| `README.md` | New install/quick-start step, public-facing description change |
| `LICENSE` | Change in license (requires ADR) |
| `CODEOWNERS` | Module / directory ownership change |
| `.gitignore` | New build artefact, cache dir, IDE config, or secret pattern |
| `.vscode/`, `.zed/`, IDE configs | New recommended extension or workspace setting |
| `docs/dev-setup.md` | **New dependency, MCP, skill, language toolchain, or required tool** — onboarding will break otherwise |
| `docs/decisions/` | Architectural choice another agent might wonder about |
See `CONTRIBUTING.md §11` for the full policy.
