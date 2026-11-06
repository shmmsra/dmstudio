# ADR-025: Multi-File Model Components

**Date**: 2026-11-01
**Status**: Accepted; re-run substitution amended by [ADR-028](0028-gallery-rerun-fallback.md) (2026-11-02)
**Decider**: Shivam Mishra + Copilot (DMS-040)

**DMS-020 amendment**: [ADR-033](0033-lora-integration.md) keeps LoRA
adapters separate from base dependency slots. Adapter-aware jobs rehash all
selected base components before dispatch; confirmations bind the complete
component identity and selected adapters.

## Context

DMS-040 adds FLUX.1, which the pinned stable-diffusion.cpp runtime loads from
four separately distributed files: a diffusion model, CLIP-L and T5-XXL text
encoders, and a VAE. Until now every layer carried one checkpoint path: the
worker protocol (`model_path`), the native bridge (`dms_sd_create`), the
supervisor's `GenerationRequest`, the job's `GenerationSpec.model_sha256`,
setup readiness (exactly one `checkpoint` dependency), and image metadata (one
`checkpoint` component). The recipe format already listed `diffusion-model`,
`text-encoder`, and `vae` roles, but one `text-encoder` role cannot say which
runtime encoder a file is.

The owner chose FLUX.1 schnell as a Q8_0 GGUF diffusion model with fp16 T5-XXL
(all Apache-2.0 and ungated; about 23.2 GB).

## Decision

- **Worker protocol (v1, additive)**: `generate` gains an optional
  `components` list of `{slot, path}` with slots `diffusion_model`, `clip_l`,
  `t5xxl`, and `vae`. `model_path` becomes optional and is omitted when empty.
  A request has exactly one of `model_path` or `components`; components have
  unique slots, non-empty paths, and include `diffusion_model`
  (`validate_model_files`, shared by supervisor and worker). Older
  single-checkpoint requests are unchanged, so the version stays `1.0` as for
  DMS-026. Unknown slots fail parsing.
- **Native bridge**: `dms_sd_create_ex` takes an array of
  `dms_sd_model_file { slot, path }`. One slot table maps names (`model` for a
  full checkpoint, `diffusion_model`, `clip_l`, `t5xxl`, `vae`) to the
  runtime's `sd_ctx_params_t` fields, so a new slot is one table row and the
  C ABI never changes. It rejects unknown or repeated slots and requires
  exactly one of `model` or `diffusion_model`. `dms_sd_create` remains as a
  single-checkpoint wrapper. The worker keeps a model resident only while the
  whole file set (sorted by slot) is unchanged. Before loading, it reports a
  missing file by role with `model_load_failed`.
- **Recipes**: `text-encoder` dependencies must name `text_encoder: clip-l` or
  `t5-xxl`; other roles must not. Each dependency maps to one resolver
  `ModelSlot`. A recipe declares at most one file per slot, a `checkpoint`
  cannot be combined with other files, and a multi-file recipe must include a
  diffusion model. The schema stays version 2 because recipes are bundled
  only ([ADR-023](0023-bundled-recipes-and-recipe-lock.md)); single-checkpoint
  recipes are unaffected.
- **Family cards say which files a family needs**: an optional
  `required_components` list of slots (FLUX.1: `diffusion-model`, `clip-l`,
  `t5-xxl`, `vae`). A multi-file setup can generate only when its family card
  lists required components and the setup declares exactly those slots. No
  family-specific rule lives in code.
- **Readiness and jobs**: a multi-file setup is ready only when every planned
  component is cached with a matching checksum and its file is present;
  otherwise Create says which parts are missing. `ReadyModel` and
  `GenerationSpec` carry `components: [{slot, sha256}]` (empty for a
  checkpoint); `model_sha256` stays the model's identity (the checkpoint or
  the diffusion model). The job runner finds every file under the inventory
  lock and names a missing one by role.
- **Metadata and re-run**: saved images record each component with roles
  `diffusion-model`, `text-encoder-clip-l`, `text-encoder-t5-xxl`, and `vae`
  (metadata version unchanged). `model_sha256()` identifies the model. A
  re-run originally required exactly the recorded component set. ADR-028 now
  permits a complete ready replacement set with an explicit warning; it never
  mixes the replacement's files with recorded components.
- Measured fit-workload identities stay single-checkpoint; the supervisor
  rejects them with components.

## Adding a model family

A new family needs an `Architecture` value with detection rules, a family
card, and a setup recipe. If it uses a file kind that has no slot yet (for
example CLIP-G for SD3, or a language-model encoder), add the slot in four
places, each additive: resolver `ModelSlot` (and `TextEncoderKind` for a text
encoder), worker-protocol `ComponentSlot`, the desktop mapping between them
(an exhaustive `match`, so the compiler points to it), and a row in the
bridge's slot table. Existing families need no change.

## Rationale

- Explicit runtime slots keep the bridge a direct mapping to the runtime's
  own fields; guessing encoders from tensor headers would be heuristic.
- A slot list instead of fixed struct fields keeps the bridge ABI stable as
  families add file kinds; required parts as card data keep family knowledge
  out of code.
- One field per slot (rather than positional files) keeps requests
  self-describing and makes the resident-model check order-independent.
- Keeping `model_sha256` as the identity avoids changing the job IPC, Gallery
  listing, and A1111 "Model hash" for existing images.

## Consequences

- An older worker would reject a multi-file request when it reads no
  `model_path`; the app and worker ship together, so this fails closed.
- Data checks fail closed: a multi-file setup whose family card lists no
  required components, or that misses or adds a slot, is shown as unable to
  generate.
- `WorkerCommand` crossed Clippy's large-variant threshold; it is allowed
  with a comment because one command crosses the pipe per job.
- Recognized FLUX.1 files in Models remain incomplete (detection-only family
  card). Choosing companion files for an imported diffusion model needs a
  separate decision. Separate VAEs for SD 1.5 or SDXL and distilled guidance
  for FLUX.1 dev are not supported.
