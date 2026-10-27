# ADR-007: Native C++ Toolchain Baselines

**Date**: 2026-10-27
**Status**: Accepted
**Decider**: Shivam Mishra + Copilot (DMS-022)

## Context

ADR-005 selected a C++17 adapter around stable-diffusion.cpp, but the product
toolchain needs platform-specific compilers. DMS-021 recorded successful native
Mac and Windows spike builds; Linux is a build target but has no native runtime
validation. DMS-022 must record a reproducible baseline without turning spike
results into broader support claims.

## Decision

Use **C++17**. Pin the native build profiles to the DMS-021 verified Mac and
Windows toolchains, and use Ubuntu 24.04's GCC 13.3.0 / CMake 3.28.3 as a Linux
build-only baseline. CMake versions are platform-specific; the Windows-tested
3.27.7 is the minimum baseline. These pins establish reproducible environments,
not a claim that the product worker has been built or validated with them.

| Target | Compiler/toolchain | CMake | Evidence/status |
|--------|--------------------|-------|-----------------|
| macOS | Xcode 26.6, AppleClang 21.0.0.21000101 | 4.1.1 | DMS-021 native spike |
| Windows | Visual Studio 2022, MSVC 19.44.35222 | 3.27.7 | DMS-021 native spike |
| Linux | Ubuntu 24.04, GCC 13.3.0 | 3.28.3 | Build-only baseline; no native runtime validation |

## Rationale

- The macOS and Windows versions are recorded from the native DMS-021
  environments, not inferred from generic platform requirements.
- A platform-specific toolchain respects ADR-002's platform-agnostic design
  while using each OS's native compiler ecosystem.
- Linux is explicitly limited to a build baseline until a native test device and
  owner are available; it remains outside the initial runtime support matrix.

## Alternatives rejected

- **A single identical compiler version on all operating systems**: the
  platform-native compiler toolchains differ and are part of the target build
  environment.
- **Treating Linux CI compilation as runtime validation**: compilation does not
  validate a Linux inference backend, device, or runtime support.

## Consequences

- The versions and reproducible setup notes are recorded in
  [`docs/dev-setup.md`](../dev-setup.md).
- The product C++ adapter must use C++17 and validate its CMake/compiler
  compatibility against these profiles when implemented.
- Toolchain upgrades must update this ADR, setup instructions, and any CI
  compiler installation or validation steps together.
