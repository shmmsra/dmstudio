# ADR-008: Purpose-Based Repository Layout and Naming

**Date**: 2026-10-27
**Status**: Accepted
**Decider**: Shivam Mishra + Copilot (DMS-034)

## Context

The product combines a React/TypeScript UI, a Tauri desktop shell, an independent
Rust resolver, and a disposable native-worker feasibility harness. The original
root-level `src/`, `src-tauri/`, and `crates/` layout follows Tauri conventions
but mixes source, application, and package boundaries at one level. The owner
requested clearer grouping and rules future contributors can follow, and
approved the specific migration plan on 2026-10-27.

ADR-005's Rust/Tauri and isolated-worker boundaries and ADR-006's frontend
toolchain remain unchanged. This decision changes organization, not product
behavior or the status of experimental inference code.

## Decision

Group executable applications under `apps/<purpose>/`. Put the existing desktop
application in `apps/desktop/`, retaining its conventional `src/` and `src-tauri/`
directories and keeping frontend manifests and tooling alongside the application.
Use `@dmstudio/desktop` as the private npm workspace package.

Keep reusable Rust packages under `crates/dmstudio-<responsibility>/`, with folder
and Cargo package names matching. Retain `crates/dmstudio-resolver/` unchanged.
Keep Tauri command handlers and native adapters thin; framework-independent
domain logic belongs in reusable crates when a real implementation needs that
boundary. Add new application entry points, such as a production worker, under
`apps/` only when implemented, preserving the separate process boundary.

Keep disposable experiments under `spikes/<purpose>/`, outside product
workspaces and dependency graphs. Rename the DMS-021 harness directory to
`spikes/native-worker/` while retaining its ticket identity, binary/package
names, separate Cargo lockfile, measurements, and ignored artifact paths.
Explicitly exclude it from the root Cargo workspace so its standalone test
command works without making it a product dependency.

Keep root Cargo and npm workspace manifests, product lockfiles, shared formatter
policy, toolchain pins, and the Makefile. Root npm scripts forward to the desktop
workspace; preserve `npm ci`, existing npm commands, and `make check` from the
repository root. Keep one product npm lockfile, not per-app lockfiles. Project
documentation remains under `docs/`, maintenance scripts under `scripts/`, and
local test evidence under ignored root `tmp/`.

## Rationale

- Purpose-based application grouping makes the repository's product boundaries
  visible without naming every top-level directory after a technology.
- Tauri's conventional `src-tauri/` remains recognizable within the desktop
  app and works with its CLI. Moving the UI and shell together preserves their
  relative frontend build paths.
- Prefixed Rust package names remain identifiable in dependencies, build output,
  documentation, and possible independent distribution; matching folder names
  avoid an unnecessary naming translation.
- Native npm workspaces preserve a single install/lockfile and familiar root
  commands without adding a separate build framework.
- Keeping the spike independent prevents feasibility dependencies and native
  build prerequisites from becoming part of the product gate.

## Alternatives rejected

- **Keep the default Tauri layout at the repository root**: valid for a single
  desktop app, but less clear as independent Rust components and a worker grow.
- **Rename `src-tauri/` to `backend/`**: less precise, obscures the framework
  boundary, and risks confusing the desktop host with the inference worker.
- **Top-level language/framework directories**: `rust/` and `react/` describe
  implementation technology rather than application boundaries.
- **Shorten only Rust folder names**: valid, but retaining prefixed package
  names and matching folders is easier to navigate consistently.
- **Add Nx, Turborepo, or speculative packages**: unnecessary for the existing
  Cargo/npm workspaces and Makefile.
- **Promote or rename experimental package APIs**: this is a layout cleanup,
  not production adoption or a change to the DMS-021 evidence identity.

## Consequences

- Layout changes must update workspace membership, scripts, build paths, CI,
  ignores, documentation links, and both repository maps together.
- Frontend build output now lives in `apps/desktop/dist/`. The desktop Tauri
  configuration keeps `frontendDist: "../dist"` because its relative layout
  is unchanged. Product Cargo output remains in root `target/`.
- Existing ignored root `dist/` output may remain from older builds; it is not
  the current desktop output. Do not delete retained local artifacts as cleanup.
- Native CMake caches embed source paths. Reconfigure in a fresh ignored build
  directory after the spike move; keep existing evidence and binaries intact.
- Unit/integration test placement remains idiomatic to each ecosystem. Product
  checks remain in `make check`; spike tests run separately.
- Canonical future placement rules live in `docs/agents/CONVENTIONS.md`, with
  navigation maps in `README.md` and `docs/agents/OVERVIEW.md`.

## References

- [Tauri project structure](https://v2.tauri.app/start/project-structure/)
- [Cargo workspaces](https://doc.rust-lang.org/cargo/reference/workspaces.html)
- [npm workspaces](https://docs.npmjs.com/cli/using-npm/workspaces)
- [ADR-005](0005-rust-tauri-inference-worker.md)
- [ADR-006](0006-react-vite-frontend-foundation.md)
