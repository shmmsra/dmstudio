# ADR-033: SafeTensors LoRA Integration with Explicit Re-run Safety

**Date**: 2026-11-06
**Status**: Accepted; amended by ADR-035 for image-to-image combinations and ADR-039 for context reuse
**Decider**: Shivam Mishra + Copilot (owner-approved DMS-020 implementation plan)

## Context

ADR-035 extends this decision to combined image-to-image and LoRA requests;
the original text-to-image constraints and v2 metadata behavior below remain.

The owner prioritized local and CivitAI LoRAs ahead of the deferred DMS-015
release work. On the M3 Max, the pinned runtime's automatic application mode
aborted for the investigated SD 1.5 and SDXL pairs. The runtime can also
skip an adapter or its incompatible tensors without reporting a failure.
Older v1 workers ignore unknown JSON fields, and older Gallery index readers
do not validate the version of cached recorded metadata. Simply adding fields
could therefore generate an image without the selected adapters.

## Decision

- Accept local or CivitAI SafeTensors LoRAs, not GGUF adapters, with at most
  eight distinct identities and finite individual weights from `-2.0` to
  `2.0`, default `1.0`. GGUF base models remain unchanged. Bounded header
  analysis recognizes paired LoRA tensors; structural family signals are
  suggestions, not compatibility proofs. Block known family mismatches. Since the
  2026-12-06 amendment, unknown compatibility is a non-blocking
  `(compatibility unknown)` note rather than a confirmation gate.
- Keep CivitAI checkpoint search intact and add a separate LoRA search.
  Preserve mature filtering, clean scan requirements, pinned model/version/
  file/SHA-256 identities, verified downloads, source-bound credentials, and
  creator-permission review. Example-image resources and the listing's
  LoRA are never applied automatically.
- Snapshot adapter identities and weights in queued jobs. Use a distinct
  `generate_with_loras` command only after the worker advertises `lora_v1`.
  Recheck adapter hashes and bounded headers in the worker and recheck base
  components for adapter-aware jobs. A missing or incompatible bridge or
  adapter fails explicitly. Force runtime LoRA application. (ADR-039
  replaced the original rule to rebuild the resident context when the
  selection or weight changes; every context is now created for runtime
  LoRAs and serves any adapter set, including none, for the same model.)
- Apply the required-LoRA verification patch to a build-time copy of the
  pinned runtime, leaving the submodule untouched. Each selected adapter must
  contribute at least one matched, non-skipped down/up pair before an image
  is accepted. Unused-tensor diagnostics go through the runtime logger,
  which the bridge directs to stderr, rather than corrupting the worker's
  stdout protocol. This is not a guarantee that every tensor applies or that
  an adapter is semantically compatible with every model of the same family.
- Preserve v1 PNG metadata for ordinary no-adapter generations. Adapter-aware
  jobs use v2 with an explicit adapter list, even when an edited re-run
  removes all adapters. Gallery stores an unsupported-v2 sentinel in its
  legacy index column and the full v2 record in a transactionally updated
  companion table. A missing or stale companion fails visibly and Sync folder
  can rebuild it from the PNG.
- Gallery and history re-runs preserve the recorded adapter snapshot. The
  owner-approved UX follow-up removes the extra change-confirmation checkbox:
  Generate submits the current selection with the existing source-bound
  snapshot of model components, adapter identities, and weights. Unknown-family
  compatibility is shown as a note and does not block Generate. A failed or blocked saved-image check cannot be
  bypassed by editing the draft; choose another history item or start a new
  session. The source PNG is hashed again before enqueue. These checks are
  not a security boundary against a malicious IPC client or concurrent
  adversarial file mutation.
- Measured fit and offload profiles remain base-only and are not applied to
  LoRA jobs. The UI does not present them as adapter-inclusive estimates.

### Amendment (2026-12-06): non-blocking unknown compatibility

The owner found the unknown-compatibility checkbox excessive. Create now shows
only the muted `(compatibility unknown)` note on such an adapter row, and
Generate is not blocked by it. The backend no longer requires
`loraConfirmation` for unknown-family adapters; the field is still accepted
for older clients and ignored. Known family mismatches, missing or changed
files, checksum verification, weight bounds, duplicate and count limits, and
the source-bound Gallery re-run snapshot are unchanged. An unknown adapter may
still fail at load or produce a different result than expected.

## Rationale

Explicit capability negotiation and a separate metadata version prevent old
code from silently discarding selected adapters. Source-bound snapshots
keep changed re-runs tied to the reviewed selection, while content hashes preserve identity
across import and download paths. A small reviewed patch handles the runtime's
otherwise success-shaped no-op without editing the vendored checkout.

## Alternatives rejected

- **Add optional fields to `generate` or v1 metadata**: older readers can
  ignore them and silently omit adapters.
- **Trust catalog names or creator declarations as compatibility**: they
  cannot prove the tensor mapping or runtime behavior.
- **Use upstream automatic application**: it aborted for two tested Metal
  pairs; runtime application is explicitly selected.
- **Silently drop missing adapters or automatically apply example resources**:
  neither reflects the user's reviewed selection.
- **Mutate the pinned submodule**: a build-time patched copy is reproducible
  and keeps the recorded source pin clean.

## Consequences

Registry schema v15 is a one-way migration for older app versions. Save a
pre-upgrade registry backup before opening a downgrade candidate; restoring it
loses registry changes made afterward. PNG images remain portable, but old
readers treat v2 metadata as unsupported and cannot faithfully re-run it.
LoRA support is not a broad family or platform claim: current evidence is
limited to the specifically recorded native macOS device and artifacts in
the [feasibility report](../research/dms-020-lora-feasibility.md). The owner
confirmed test capacity, accepted the recorded evidence, and closed DMS-020
with the first-release boundary amended. A complete native desktop walkthrough
was not separately reported; this decision does not assert that its
individual steps passed.
