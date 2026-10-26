# ADR-003: Independent implementation, zig-ai as a reference

**Date**: 2026-10-26
**Status**: Accepted
**Decider**: Shivam Mishra; recorded by Copilot (2026-10-26)

## Context

DMS-002 evaluated whether to contribute to, reuse, or fork zig-ai instead of implementing DM Studio independently. The [evaluation](../research/dms-002-zig-ai-evaluation.md) documents substantial product overlap as well as differences in model resolution and runtime integration.

The owner tried zig-ai on an Apple M3 Max. They liked its clean, responsive interface, but reported that a downloaded WAI SDXL Illustrious GGUF repeatedly failed to load for generation. The exact artifact and inference-time backend logs were not supplied, so the cause is unknown. This is evidence of one unsuccessful workflow, not a general conclusion about zig-ai's reliability.

The owner then directed: "okay, lets proceed with dmstudio, we can take inspirations/references from zigai, wherever needed".

## Decision

Implement DM Studio independently rather than adopting or forking zig-ai as the application base. Use zig-ai for inspiration and technical reference where useful, including its interface and local-generation workflow. This permits learning from the project, not copying unlicensed code or assets. Collaboration is not a prerequisite for proceeding.

## Rationale

Independent implementation lets DM Studio pursue its approved image-first boundary and validate model resolution, dependency planning, hardware fit, and actionable errors directly. zig-ai remains valuable prior art; the owner's positive interface experience is worth learning from without inheriting its entire architecture.

## Alternatives rejected

- **Adopt or fork zig-ai as the application base**: not the owner's chosen direction; would couple the application to its current UI, runtime integration, and model-handling approach.
- **Require upstream collaboration before proceeding**: not required to implement the approved scope; future collaboration remains possible when useful.
- **Ignore zig-ai entirely**: discards useful product and technical reference material.

## Consequences

DM Studio owns the implementation and maintenance cost of its application and resolver. References must be checked against DM Studio's requirements rather than treated as compatibility evidence. Any future code or asset reuse requires suitable permission and a separate evaluation.

This decision does not select a language, desktop framework, inference runtime, worker integration mode, or supported hardware matrix. DMS-003, DMS-021, and DMS-005 retain their respective decisions. DMS-002 is complete.
