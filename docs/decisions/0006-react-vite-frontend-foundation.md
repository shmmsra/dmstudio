# ADR-006: React, Vite, and Vitest Frontend Foundation

**Date**: 2026-10-27
**Status**: Accepted
**Decider**: Shivam Mishra + Copilot (DMS-022)

## Context

ADR-005 selected Tauri v2 with a TypeScript web frontend and deferred the
frontend library and test runner to DMS-022. The product needs a small,
cross-platform desktop UI foundation and a reproducible test/build gate before
product features are implemented.

## Decision

Use **React 19 with TypeScript and Vite 8** for the frontend, and **Vitest 5**
with jsdom and Testing Library for UI tests. Pin Rust 1.93.1 and Node.js 24.16.0;
pin JavaScript package versions and lock them in `package-lock.json`, and resolve
Rust dependencies into `Cargo.lock`. The Tauri shell remains the native desktop
host. No component library or product-level UI architecture is selected here.

## Rationale

- React provides a component-based UI foundation that integrates cleanly with
  Tauri's web frontend without changing the approved Rust/Tauri boundary.
- Vite supplies the development server and production bundler with minimal
  project configuration; Vitest shares its transform and module configuration.
- Testing Library exercises the rendered accessible UI rather than implementation
  details. The first test verifies the desktop shell's application heading.
- Exact toolchain and dependency pins make local setup and the three-OS CI matrix
  reproducible. These versions are foundation pins, not a promise to avoid
  reviewed upgrades.

## Alternatives rejected

- **Vue or Svelte**: not selected for this foundation; no current product
  requirement justifies adding another UI ecosystem to the already-selected
  TypeScript/Tauri stack. This does not claim either is technically unsuitable.
- **Jest**: not selected because Vitest shares Vite's configuration and
  transformation pipeline.
- **A component design system**: deferred until product screens establish their
  accessibility, visual, and interaction requirements.

## Consequences

- `make check` runs Rust formatting, lint, tests, and build checks plus frontend
  formatting, lint, type-checking, tests, and build checks.
- GitHub Actions runs the same gate on macOS, Windows, and Linux; native desktop
  behavior still requires manual verification on supported devices.
- Toolchain upgrades must update the version pins, lockfiles, onboarding guide,
  and CI together.
- This decision adds no product features, inference integration, or claim of
  runtime support beyond ADR-005.
