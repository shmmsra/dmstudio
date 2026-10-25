# ADR-002: Platform-agnostic design, macOS first

**Date**: 2026-10-25
**Status**: Accepted
**Decider**: Shivam Mishra + AI agent (session 2026-10-25)

---

## Context

Product vision draft v0.3 proposed Windows and Linux with NVIDIA GPUs as the first platform, treating macOS as later compatibility work. Its reasoning was that Draw Things already serves Apple users, so Windows/Linux was the open lane. The project owner does not want the product tied to Windows/Linux first, and wants the product to be platform-agnostic throughout.

## Decision

DM Studio is designed platform-agnostic from the start: the core, resolver, recipe format, worker protocol, hardware-fit model, and UI must not assume a specific OS or GPU vendor, and platform-specific code sits behind interfaces. Where the project must pick a first tested and released target, it is **macOS on Apple Silicon (Metal backend)**. Windows and Linux combinations join a release when they have test hardware and a test owner; they are not first-release blockers, and macOS is.

## Rationale

- Matches the owner's direction and available hardware.
- Designing for all three OSes from the first commit is cheaper than retrofitting portability later.
- Apple Silicon's unified memory forces the hardware-fit model to handle shared CPU/GPU memory from the start, rather than assuming discrete VRAM.

## Alternatives rejected

- **Windows/Linux NVIDIA first (vision v0.3 proposal)**: rejected by the owner; it would also encourage CUDA- and discrete-VRAM-specific assumptions.
- **Ship all platforms at parity in the first release**: unrealistic without test owners and hardware for every combination; conflicts with the "hardware-honest" principle.

## Consequences

- CI builds and tests on macOS, Windows, and Linux from the first product code (DMS-022), even where only macOS has GPU test hardware.
- Draw Things is the main incumbent on Apple; differentiation on macOS must come from open content-based resolution, the open recipe format, catalog breadth (Hugging Face and later CivitAI), and local APIs.
- Hardware fit must model unified memory and the GPU working-set limit on Apple Silicon, not just discrete VRAM.
- First-release signing requires an Apple Developer ID and notarization.
- Vision open question 6 (sd.cpp Metal vs an MLX path) becomes Phase 1 work.
- Intel Macs and specific Apple Silicon memory tiers remain to be confirmed in DMS-003.
