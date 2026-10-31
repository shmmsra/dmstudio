# ADR-020: Model-Family Settings Cards and Complete-Checkpoint Readiness

**Date**: 2026-10-31
**Status**: Accepted
**Decider**: Shivam Mishra + Copilot (owner direction and approved DMS-043 plan, 2026-10-31)

## Context

DMS-026 could generate only with a bundled setup (recipe) whose pinned file was
present. Any other file, including a community SD 1.5 fine-tune, could be
downloaded or imported but never used: the LM Studio "downloads but cannot
run" failure mode. Two resolver details made this worse. A full single-file
checkpoint contains UNet, text-encoder, and VAE tensors, so its component role
was reported as `unknown` and the desktop showed it as "Not supported". The SD
1.x text-encoder prefix `cond_stage_model.` was not recognized at all. The app
also bundled only SD 1.5 detection rules, so SDXL and FLUX.1 files could only be
called "not a supported model type".

Owner direction (2026-10-31): keep one settings card per model family and
apply it to any file the resolver identifies confidently as that family.

## Decision

1. **Complete-checkpoint role.** The resolver reports
   `component_role: checkpoint` when a file has diffusion-model, text-encoder,
   and VAE tensors and nothing else role-bearing. `cond_stage_model.` is a
   text-encoder prefix. Partial bundles stay `unknown`; LoRA tensors never
   produce a checkpoint. Role evidence records one example tensor per role.
2. **Family cards as data.** `recipes/families/*.yaml` (schema version 1) hold,
   per architecture: id, immutable revision, display name, runtime
   compatibility, provenance, detection rules, and the recipe `parameters` and
   `generation` blocks validated by the same code and verified-defaults rules,
   plus resolution `presets` (moved out of Rust) and optional
   `checkpoint_requirements`: rules every ready checkpoint must match. Verified
   defaults require an exact runtime version. Bundled cards: SD 1.5 (verified,
   identical to the SD 1.5 recipe revision 2, and requiring a 4-channel UNet
   input), SDXL and FLUX.1 (detection only; generation `unknown`).
3. **One readiness rule.** `file_usability(detection, families)` returns
   `ready`, `unrecognized`, `ambiguous`, `incomplete`, `family_not_supported`,
   or `variant_not_supported`. A file is ready only when detection is
   confident, the role is `checkpoint`, its family card has verified defaults,
   and detection recorded evidence for every family checkpoint requirement.
   The pinned runtime selects SD 1.5 inpainting (9 input channels) and
   instruct-pix2pix (8) variants by that input width; the latter needs a
   reference image, so both are reported as variants not supported yet
   (owner decision). My
   models, pre-download Check compatibility, and Create all use this function,
   and local and remote checks read headers through one function, so
   "Compatible" means "ready to generate after download".
4. **Settings precedence.** A bundled setup's own file keeps the setup's
   settings; every other ready file uses its family card. A test enforces that
   the SD 1.5 recipe and family card declare identical settings, detection, and
   runtime compatibility.
5. **Create and jobs.** Create lists ready setups and then ready files (one per
   checksum; a file pinned by a ready setup appears only as the setup) under a
   stable model id (`setup:<recipe>` or `file:<sha256>`). Each job records the
   file checksum and `settings {kind: setup|family, id, revision}` instead of
   `recipeId/recipeRevision`, for DMS-027 metadata.
6. **Load failures.** The worker reports `model_load_failed` (an additive
   failure code) when the runtime cannot load a model; the queue explains it
   with a recovery step. The worker already discards a failed model, so later
   jobs with other models are unaffected.
7. **Existing records.** Listing re-reads only the header of files whose stored
   result predates these rules (role `unknown`, a checkpoint missing
   requirement evidence, unknown architecture, or the legacy format case) and
   hashes a kept-in-place file once if it becomes a recognized component.

## Rationale

The defaults verified for the base SD 1.5 checkpoint are runtime settings for
the architecture, not for one set of weights, so they apply to fine-tunes that
share it. Requiring a complete checkpoint keeps the single-path worker
contract unchanged; multi-file models remain DMS-040. One shared rule removes
the risk of the remote check and the library disagreeing. Keeping recipe
settings for pinned setups avoids a recipe schema change while the
consistency test prevents two divergent SD 1.5 cards.

## Alternatives rejected

- **Family cards as the only settings source**: would change the recipe schema
  and the meaning of recipe `generation` blocks; deferred until a recipe needs
  settings that differ from its family.
- **Per-file settings inferred from file names or model cards**: unverifiable
  and inconsistent with the verified-defaults rule.
- **Treat any detected diffusion model as usable**: a UNet-only file cannot
  generate through the single-file runtime path.
- **Ship SDXL defaults now**: no full SDXL checkpoint has been run natively
  with the pinned runtime; DMS-039 owns that verification.
- **Re-detect every file on every listing**: unnecessary reads; only results
  that can change are re-checked.

## Consequences

- Any confident, complete SD 1.5 SafeTensors checkpoint can generate. GGUF
  checkpoints follow the same rule when they keep the full tensor names; no
  GGUF checkpoint has been verified natively. Fine-tunes that need different settings (for example few-step distilled
  models) still use the family defaults; users can override them in Advanced.
- SDXL and FLUX.1 files are identified and explained, but not offered in
  Create until their family cards gain verified defaults. SD 1.5 inpainting
  and instruct-edit checkpoints are explained as unsupported variants.
- The job checksum is the one recorded at import or download; a kept-in-place
  file changed without a size change is not re-hashed before each job.
- Adding a family is a data change plus native verification; adding a
  family-wide preset no longer requires Rust changes.
