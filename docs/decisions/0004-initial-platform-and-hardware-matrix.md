# ADR-004: Initial platform and hardware test matrix

**Date**: 2026-10-26
**Status**: Accepted
**Decider**: Shivam Mishra + AI agent (session 2026-10-26)

---

## Context

ADR-002 establishes platform-agnostic design and macOS on Apple Silicon as the first tested and released target, while Windows and Linux combinations may join when hardware and test owners are available. DMS-003 requires a concrete initial matrix without claiming support for configurations that have not been validated. The owner has access to an Apple Silicon Mac and a Windows NVIDIA laptop, and will test both.

## Decision

Use macOS 26.6.2 on a MacBook Pro (Mac15,9) with Apple M3 Max and 48 GB unified memory, targeting Metal, as the primary and release-blocking hardware test baseline. Include Windows 11 Enterprise x64 build 26200 on a Dell Precision 5570 with NVIDIA RTX A1000 Laptop GPU (4 GB VRAM, compute capability 8.6, driver 610.60) as a non-blocking first-release test target; its CUDA-capable hardware does not yet select or validate a runtime backend. Shivam owns testing for both targets. Other Apple Silicon configurations are best-effort until tested; Intel Macs and Linux are outside the initial release matrix. These are test targets, not runtime-validated support claims.

## Rationale

- The Apple Silicon baseline follows ADR-002 and matches the available macOS test hardware.
- The Windows NVIDIA device and test owner are available, so it can surface portability issues without blocking the macOS-first release.
- Limiting explicit test claims to concrete hardware avoids implying unmeasured performance, compatibility, or hardware-fit behavior.

## Alternatives rejected

- **Claim all Apple Silicon configurations as tested**: no evidence exists across chip generations and memory tiers.
- **Include Intel Macs in the initial matrix**: the owner selected Apple Silicon for the initial release.
- **Make Windows validation release-blocking**: the macOS target remains the first-release blocker under ADR-002.
- **Include Linux now**: no Linux hardware or test owner was identified.

## Consequences

- Before claiming a platform/model combination supported, record its OS/build, hardware, runtime/backend versions, and reproducible generation and hardware-fit results.
- Other Apple Silicon configurations may be used best-effort but must not be represented as having parity with the baseline.
- Windows testing is expected where feasible but does not hold the macOS release; its actual runtime/backend path remains subject to DMS-021 and DMS-005.
- Platform-specific behavior remains behind interfaces; this matrix does not change the platform-agnostic design.
