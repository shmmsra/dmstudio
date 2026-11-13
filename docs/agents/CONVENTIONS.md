# DM Studio — Engineering Conventions

> Hard constraints and contribution rules for all agents working in this repository.
> These apply to every session, every agent, every change — no exceptions.

---

## 1. Contribution workflow

### Issue tracking

All tickets (`DMS-NNN`) are tracked locally in [`docs/issues.md`](../issues.md).
There is no Jira, GitHub Issues, or other external tracker; do not query or
update one for this project.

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
6. **Use stable releases only** for dependencies and toolchains, including optional validation tooling. Do not introduce nightly, beta, release-candidate, or other prerelease requirements. Preserve the repository's exact stable toolchain pins and lockfiles.
7. **Keep in-app Help current for every ticket** — When planning a ticket, assess whether its user-facing changes affect the offline reference, even if the ticket does not mention Help. For relevant changes, include [Help.tsx](../../apps/desktop/src/Help.tsx) in the approved plan and add, revise, or remove chapters and concepts in the same change. Cover relevant features, model families, inference controls, workflows, and limitations; describe actual supported behavior in plain language and avoid obsolete or speculative claims. Preserve offline search and update [Help tests](../../apps/desktop/src/Help.test.tsx) and the manual runbook as appropriate. Tickets unrelated to the reference need no Help edits.

---

## 3. Hard constraints

**Universal rules**:

- **No credentials in code**: Never hard-code or check secrets into source
  control. DM Studio catalog API keys are stored in the user's local SQLite
  app-data registry as documented in [ADR-030](../decisions/0030-local-catalog-credentials.md);
  `.env` is only for explicitly documented development or service configuration.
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

**No co-author trailers.** Every agent, including Claude, Copilot, Codex,
Cursor, and Gemini, must omit all `Co-authored-by:` trailers from every commit
message it creates, regardless of capitalization or who is named. Inspect the
complete message and disable or remove trailers inserted by tooling before
committing. If the tool cannot omit one, stop and report the blocker instead of
committing.

The repository does not install a commit-message hook to enforce this policy.
Commit authorship is not automatically tagged or audited; no post-commit hook
or commit log is installed. The human reviews and approves changes before
committing.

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

---

## 8. Repository layout and naming

Follow [ADR-008](../decisions/0008-repository-layout-and-naming.md). Name
application boundaries by purpose and reusable packages by responsibility;
preserve ecosystem conventions within those boundaries.

- **Applications**: `apps/<purpose>/`. The desktop app owns its frontend source,
  configuration, and dependencies in `apps/desktop/`. Retain `src/` for the React
  UI and `src-tauri/` for the Tauri shell, native adapters, capabilities, and
  icons. Do not introduce top-level `react/`, `rust/`, or generic `backend/`
  directories.
- **Reusable Rust code**: `crates/dmstudio-<responsibility>/`, with the same
  Cargo package name. Keep `dmstudio-resolver` independent of Tauri. Put reusable
  application/domain logic and worker protocol code in responsibility-specific
  crates when those implementations need an independent boundary; keep Tauri
  command handlers thin. Rust library identifiers use underscores as usual.
- **New executables**: put application entry points under `apps/<purpose>/`
  when implemented; shared libraries belong in `crates/`. A production worker
  remains a separate process, not code imported from the experimental harness.
  Do not scaffold empty apps or crates for future features.
- **Experiments**: `spikes/<purpose>/`, with the ticket ID, evidence, and
  limitations recorded in the spike README. Keep them out of product workspaces
  and dependency graphs. The DMS-021 harness lives in `spikes/native-worker/`
  and retains its existing package/binary names and separate Cargo lockfile.
- **Third-party native sources**: pinned upstream C/C++ sources are shallow git
  submodules under `third_party/<project>/`; the recorded submodule commit is
  the pin ([ADR-019](../decisions/0019-native-runtime-submodule-and-dev-build.md)).
  Do not vendor copies or build product code from `tmp/`. Native development
  builds go under `target/native/` via `make native`.
- **Tests**: colocate UI `*.test.tsx` files with source, with shared setup under
  `src/test/`. Rust unit tests sit beside implementation; integration tests and
  fixtures live in each crate's `tests/`. Do not create a root test directory
  merely to consolidate unrelated suites.
- **Tooling**: keep Cargo and npm workspace manifests/lockfiles, shared formatting
  policy, toolchain pins, and `Makefile` at the root. Keep desktop-specific
  configuration in `apps/desktop/`. Use root `npm ci`, `npm run ...`, and
  `make check`; the root npm scripts forward to the desktop workspace. Maintain
  one product npm lockfile and one product Cargo lockfile.
- **Documentation and artifacts**: project documentation belongs in `docs/`;
  maintenance scripts in `scripts/`. Keep generated output ignored and local
  test evidence under root `tmp/`; never move it into source directories.

Any layout change must update workspace membership, scripts, build paths, CI,
ignores, documentation links, and both repository maps together. Reconfigure
native CMake builds in a fresh directory after a source move; do not delete
retained evidence or reuse an old cache with embedded source paths.
