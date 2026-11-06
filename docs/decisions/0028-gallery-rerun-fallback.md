# ADR-028: Warned Gallery Re-run Fallback

**Date**: 2026-11-02
**Status**: Accepted
**Decider**: Shivam Mishra + Copilot (owner-approved DMS-061 follow-up)

**DMS-020 amendment**: [ADR-033](0033-lora-integration.md) preserves recorded
LoRA identities and weights. Changes require source- and selection-bound
confirmation; an unverified saved-image check stays blocked until another
history item or a new session is selected. LoRA-aware enqueue rechecks the
source PNG and current component identities.

## Context

Gallery originally blocked re-runs when the recorded model was unavailable
([ADR-021](0021-generation-metadata-and-gallery.md)) or any multi-file component
changed ([ADR-025](0025-multi-file-model-components.md)). The owner requested
that a saved image remain useful when another ready model is available, without
silently presenting the replacement as a faithful reproduction.

## Decision

Prefer a ready model with the complete recorded component set, comparing
checksums case-insensitively and preferring the recorded settings source. If
there is no exact match, choose the first ready model in Create's order: bundled
setups first, then recognized files sorted by name. Use that model's complete
file set, never a mixture with the recorded components. Gallery and Create
explain the replacement and that the image may differ; the user must still
select **Generate**.

Keep the recorded prompt and fixed seed. For a replacement, reuse all saved
generation settings when they are valid for it; otherwise use its recommended
defaults and explain the change. Clear a saved negative prompt with an
explanation when the replacement does not use one. Missing or invalid model
checksums, invalid prompt or seed, unreadable metadata, and the absence of any
ready model still block re-run. For an exact model, unavailable or out-of-range
saved settings retain their existing blocking behavior.

Create re-checks the image and model availability when it opens, warns if the
chosen model changed since Gallery, and blocks an inconsistent check. The
normal enqueue command resolves a model ID again; no expected component
identity is carried into enqueue, so this check is not atomic against a later
inventory change. The existing IPC response shape remains unchanged.

## Rationale

An explicit warning preserves the user's choice while allowing useful
variations from saved prompts. Keeping compatible settings avoids unnecessary
changes, while model-specific defaults prevent invalid sampling requests.
Matching the whole file set distinguishes exact repeats from substitutions.

## Alternatives rejected

- **Always block without the exact model**: prevents the owner-requested
  fallback even when a usable model is present.
- **Silently choose by name or mix individual components**: can change the
  resulting image while implying the recorded model was used.
- **Always replace saved settings**: discards settings the replacement can use.
- **Automatically enqueue**: prevents reviewing the changed model and settings.

## Consequences

The same prompt and seed can produce a different image, especially across
models. A replacement can use defaults and omit a negative prompt, with both
changes explained. Availability is checked again on entering Create but is not
atomically tied to the later enqueue. An image without trustworthy model
checksums or valid essential input remains blocked.
