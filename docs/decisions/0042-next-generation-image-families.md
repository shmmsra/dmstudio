# ADR-042: Next-generation image families

**Date**: 2026-11-29
**Status**: Accepted direction; implementation and validation in progress
**Decider**: Owner-approved DMS-085 plan

## Context

MOSS-Image, Krea 2 and Qwen-Image require component stacks, schedules and
output channels not represented by the original image-family workflows.
Some model sources impose gated access or research-only restrictions. A
recognized diffusion file alone does not establish a runnable setup.

## Decision

Keep the pinned stable-diffusion.cpp runtime and the existing isolated worker
architecture. Add distinct family detection cards and experimental, pinned
variant setups with explicit LLM, VAE, tokenizer and, where required, vision
roles. Match imported files by exact trusted content identity, and require
confirmation for missing downloads. Disclose model terms in setup plans;
for Krea setup downloads verify access to the matching official gated model
before offering or executing the download. Preserve Qwen 2.1 alpha and
variant-specific sampling, including Turbo's fixed sigma schedule, through
worker requests and Gallery metadata.

Allow compatible LoRAs for MOSS Base and SFT text-to-image after independent
native desktop-core validation. Keep ADR-033's non-blocking unknown-family
note, mismatch and checksum checks, worker capability negotiation,
required-adapter application and source-bound re-run checks.

Enable strength-based image-to-image and inpainting for the exact pinned MOSS
Base, MOSS SFT and Krea 2 Turbo stacks on Apple silicon with Metal. Reuse the existing source,
mask and Gallery re-run paths. The native worker comparisons demonstrate that
the source influences the output and a zero-feather mask preserves unpainted
pixels. They do not establish that a particular prompt reliably achieves the
intended edit. Enable strength-based image-to-image without masks on the
pinned Qwen-Image 2.1 Turbo text stack, preserving its RGBA output. Its
separate reference-edit setup is unchanged. Substituting an unverified
component does not inherit support.

For Qwen-Image 2.1 Base and Turbo, ship separate experimental reference-edit
recipes with a pinned Qwen3-VL vision encoder. The required, strengthless
reference is a distinct worker request, not the strength-based image-to-image
path. It cannot be combined with masks or LoRAs. Version 9 PNG metadata retains
its checksum, and the Gallery index uses its existing future-version sentinel
so older readers do not silently drop edit intent. Re-runs require the
retained, unchanged reference and a compatible edit setup. Generation remains
gated to Apple silicon macOS/Metal.

## Rationale

Reuse of verified local components avoids large duplicate downloads without
guessing compatibility from filenames. Explicit roles and worker capability
negotiation avoid silently ignoring missing inputs. Separate variant defaults
avoid applying incorrect sampling conventions across families. Keeping alpha,
settings and component identities preserves the user's output and re-run intent.
Access checks prevent the community conversion source from circumventing the
official Krea gate.

## Alternatives rejected

- **Infer all companions from filenames**: naming does not prove compatibility.
- **Treat family detection as generation readiness**: required companion files
  and variant settings differ.
- **Use the public Krea conversion without the official gate**: it does not
  remove the model's access or license obligations.
- **Enable editing and LoRA from text-to-image evidence alone**: those paths
  require independent runtime and desktop validation.
- **Predict new-family fit using existing-family activation estimates**:
  these heuristics are not calibrated for the new architectures.

## Consequences

Recipes are experimental until the applicable parity gate and owner walkthrough
are complete. Downloads require immutable identities and license/access
disclosure; Krea access failures remain actionable and block setup downloads.
Krea and Qwen LoRAs, strength-based image-to-image for Krea Raw and the other
Qwen text setups, and inpainting for Krea Raw and all Qwen setups remain gated
pending independent validation and an owner decision if first-class scope must
be reduced. MOSS LoRA evidence is limited to one adapter on the native macOS
baseline; it does not establish general compatibility. Fit remains unknown
without calibrated guidance. See DMS-085 in
[`docs/issues.md`](../issues.md) for exact evidence and outstanding work.
