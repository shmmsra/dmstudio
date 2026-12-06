# ADR-043: Authoritative setup capabilities and session cache

**Date**: 2026-12-02
**Status**: Accepted; amended 2026-12-06; owner native walkthrough pending
**Decider**: Owner-approved capability logic and caching plan

## Context

Setup details inferred capabilities from incomplete frontend readiness flags.
This obscured the platform restriction on dedicated inpainting checkpoints,
turned unsupported workflows into download suggestions and retained stale
results after local setup changes. Repeating the generation-options request
on every setup visit also repeats unnecessary inventory work.

## Decision

Return typed per-model capability rows from Rust's generation-options command.
Check workflow, family and platform eligibility before prerequisites. Available
requires a usable model and the existing installed-engine readiness check;
Needs setup identifies missing prerequisites, Not verified abstains when an SD
checkpoint layout has not been inspected, and Unavailable explains unsupported
combinations. Dedicated 9-channel SD 1.5/SDXL checkpoints remain inpainting-only
on Apple silicon macOS/Metal, including their LoRA workflow.

Keep one shared generation-options snapshot in the Models view's session
memory for bundled and custom setups. Load it only when a setup detail showing
capabilities is opened, never as part of fetching the saved setup list. Reuse
completed data and in-flight requests. Invalidate the snapshot on imports,
completed downloads, removals, custom setup saves/clones/deletions, Check again
and Refresh; returning focus alone does not invalidate it. Revision guards
discard responses started before invalidation. Clear stale success immediately
and surface fetch failures with a retry. Older responses without capability
metadata render Not verified rather than frontend guesses.

## Amendment (2026-12-06): setup-pinned capabilities

The owner found the four-state table confusing and noted that a bundled setup
pins its exact files, so capabilities must be known before download to help
choose what to download. Capability rows now report only what the setup's
pinned files support: Supported or Not supported. File downloads and the image
engine are readiness, shown separately, and never change a row. A device that
lacks required hardware keeps the row Supported with a separate device note.
The checkpoint layout of bundled setups comes from their pinned SHA-256
(SDXL Inpainting 0.1 is the pinned dedicated 9-channel checkpoint), and
inpainting identity uses the recipe's pinned file hashes before download.
Unknown remains only for a saved setup whose unpinned local checkpoint is
absent. Needs setup and Not verified are removed. The cache and invalidation
decisions above are unchanged.

## Rationale

The backend already knows layout, component identities and platform policy.
One authoritative calculation avoids competing frontend rules. The command
already returns all models, so a shared snapshot avoids redundant scans across
setup switches. Deferring the request keeps setup lists responsive and avoids
work until the user opens a capability panel. Coarse invalidation is simpler
and safer than maintaining a second file-to-capability dependency graph.

## Alternatives rejected

- **Cache only by setup ID**: does not capture changed files, engine or revisions.
- **Keep frontend heuristics**: cannot reliably distinguish absent header
  evidence from a normal or dedicated checkpoint.
- **Persist to disk or use a time-to-live**: risks stale capability claims
  across app/engine changes and adds lifecycle complexity without a need.
- **Preserve Available rows after refresh failure**: presents stale success.
- **Treat family support as current availability**: hides missing engine/files.

## Consequences

Unrelated local model changes can invalidate the whole snapshot; this is
deliberately conservative. Reopening unchanged setups requires no capability
IPC, and focus changes do not trigger a scan. Setup readiness checks file
presence and expected size without hashing model weights; generation-time
checksum validation remains authoritative for changed content. The engine
check reports the existing configured-worker status, not a new bridge
handshake or proof of every adapter/model pair. The cache is display-only:
execution-time validation, runtime support gates, recipes and generation
defaults remain unchanged.
