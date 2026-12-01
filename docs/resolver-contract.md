# DM Studio Resolver Contract

**Status:** DMS-006 contract with DMS-009 parser/detection implementation, API version `1.0`

This document defines the language-neutral boundary between a resolver client
and an implementation. The resolver is a data-only library: it reads supplied
metadata, returns evidence and decisions, and does not access the filesystem,
network, model registry, or inference runtime.

## Compatibility and errors

Every request and response carries `api_version: "1.0"`. An implementation
must reject an unsupported major version. Additive fields may be introduced in
a minor version; existing fields and meanings remain stable within a major
version. Unknown fields must be ignored unless a request explicitly opts into
strict validation.

Input errors use a stable `code` and a human-readable `reason`. A failed parse,
unknown signature, or unsupported format is an `unsupported` result, not a
successful result with guessed defaults. Filename or catalog metadata may be
returned as provenance, but must never increase architecture confidence.

## Taxonomy

| Field | Values |
|---|---|
| `architecture` | `stable-diffusion-1.5`, `stable-diffusion-xl`, `flux.1`, `moss-image`, `krea-2`, `qwen-image`, or `qwen-image-2-1`; an unrecognized architecture has no architecture value and returns `unsupported`. Detection cards and experimental component setups are distinct; detection alone does not establish readiness. |
| `component_role` | `checkpoint` (a complete single file with diffusion-model, text-encoder, and VAE tensors; DMS-043), `diffusion-model`, `text-encoder`, `vae`, `lora`, `unknown` (mixed or partial roles) |
| `format` | `safetensors`, `gguf`; implementations may report other formats as unsupported |
| `precision` | A known storage dtype such as `float16`, `bfloat16`, `float32`, or `mixed`; `null` when it cannot be derived |
| `quantization` | A format-specific tensor quantization label such as `Q4_K` or `Q8_0`; `null` when unknown or when tensors use mixed types. Do not infer quantization from a filename or claim a model-level mixed quantization preset from tensor types alone. |
| `confidence` | `high`, `medium`, `low`; explain supporting evidence and conflicts |
| outcome | `detected`, `ambiguous`, or `unsupported` |

`evidence` is a list of records with a stable `rule_id`, the observed tensor or
metadata key, its observed dtype/value/shape, and a short interpretation. An
ambiguous result carries candidate architectures and evidence. An unsupported
result carries an error `code` and `reason`. Files ending in `.ckpt`, `.pt`, or
`.bin` are rejected before parsing; none are deserialized. These suffixes are
denylist safety gates, not positive architecture evidence.

Qwen-Image 2.1 recipes marked `reference_image` additionally require the
vision-encoder slot and cannot declare LoRAs. The family completeness check
permits this extra slot only for these marked Qwen 2.1 recipes. Text setups do
not become edit setups merely because they share diffusion weights.

## Operations

### `detect`

The logical request contains an API version, operation, source filename, format,
and normalized header metadata. It contains no local path or executable input.
An implementation may provide a streaming/header parser binding, but it must
only read the minimum metadata required and must not load tensor payloads.

```json
{
  "api_version": "1.0",
  "operation": "detect",
  "input": {
    "file_name": "weights.safetensors",
    "format": "safetensors",
    "tensors": [
      {
        "name": "model.diffusion_model.block.attn2.to_k.weight",
        "dtype": "F16",
        "shape": [320, 2048]
      }
    ]
  }
}
```

Example response:

```json
{
  "api_version": "1.0",
  "status": "detected",
  "details": {
    "architecture": "stable-diffusion-xl",
    "component_role": "diffusion-model",
    "format": "safetensors",
    "precision": "float16",
    "quantization": null,
    "confidence": "high",
    "evidence": [
      {
        "rule_id": "sdxl-cross-attention-key-v1",
        "tensor_name": "model.diffusion_model.block.attn2.to_k.weight",
        "observed_dtype": "F16",
        "observed_shape": [320, 2048],
        "interpretation": "Cross-attention width supports the SDXL candidate."
      }
    ],
    "warnings": []
  }
}
```

The Rust resolver's `detect_safetensors_header` and `detect_gguf_header` parse
only caller-supplied headers; neither reads files, fetches data, nor loads tensor
payloads. SafeTensors parsing accepts the 8-byte little-endian JSON header
length, requires valid tensor metadata and ordered offsets, limits headers to
16 MiB, tensor entries to 100,000, tensor names to 4 KiB, and rank to eight.
GGUF parsing supports versions 2 and 3, bounds the metadata/tensor counts and
input header to the same limits, and rejects malformed or truncated fields.
`detect_tensor_signatures` accepts already-normalized metadata for callers that
provide their own safe parser.

For DMS-020, `detect_lora_safetensors_header` is a separate bounded
SafeTensors-only adapter detector. It requires recognized down/up tensor pairs
but can return an adapter with no known family, rather than inventing the
architecture required by the ordinary checkpoint detection result. Certain
SD 1.5, SDXL, and FLUX tensor shapes and names provide conservative family
signals; insufficient or conflicting evidence stays unknown. Creator and
catalog declarations are untrusted hints, not proof of compatibility.
Filename or metadata alone cannot make an adapter compatible, and GGUF
adapters are outside this detector. The detector does not establish that all
tensors will match a particular checkpoint or runtime.

Detection evaluates each parsed recipe rule against a single tensor: every
predicate in that rule must match that tensor. A recipe's `minimum_matches`
applies to distinct matched rules, and automatic classification additionally
requires evidence from at least two distinct tensors. If there is some
incomplete match, detection abstains as `ambiguous`; competing architecture
matches are also ambiguous. A filename never contributes positive evidence.
Component role is reported only when recognized tensor-name conventions agree;
otherwise it remains `unknown`. GGUF reports quantization only when all tensors
have one recognized, uniform GGML type. Mixed tensor types do not prove a
model-level quantization preset and remain `null`.

The resolver returns `unsupported_checkpoint_format` for `.ckpt`, `.pt`, and
`.bin` suffixes before parsing,
including in the normalized-signature API. `.bin` is denied as a whole because
its content format cannot be safely established from the extension alone.

### `plan_dependencies`

Input is a recipe-supplied list of required/optional component roles and
compatible architecture/quantization constraints, plus already detected
components. Output lists matched, missing-required, and missing-optional
components. The resolver does not invent a recipe, select a download source, or
fetch a file. Matching must preserve unknowns rather than silently treating an
unknown quantization as compatible. A trusted requirement pinned by SHA-256 may
reuse a local file with that exact digest even when its imported role metadata
is unknown; the file identity is the compatibility evidence. Without an exact
digest, unknown local roles do not match a requirement.

### `check_compatibility`

Input is a detection result, an explicit compatibility requirement, and a
runtime identity/version. Output is `compatible`, `incompatible`, or `unknown`,
with evidence and reasons. Missing runtime or recipe evidence produces
`unknown`; it must not be reported as compatible by default.

### `file_usability` (DMS-043)

Input is a detection result and the bundled model-family cards
([ADR-020](decisions/0020-model-family-settings-cards.md)). Output is one of
`ready` (with the family id and revision), `unrecognized` (with the
`unsupported` code and reason), `ambiguous`, `incomplete` (architecture and
role), `family_not_supported` (architecture), or `variant_not_supported`
(architecture and unmet requirement id). Only a high-confidence `checkpoint`
whose family card has verified defaults and whose detection evidence covers
every family checkpoint requirement is `ready`. Clients must
use this one rule for library status, pre-download checks, and generation
readiness. Detection may combine recipe and family-card rules
(`detect_*_with` and `DetectionProfile`); existing recipe-only entry points
are unchanged.

### `estimate_fit`

Input is an exact query (recipe, quantization, width, height, and workload), a
hardware-memory snapshot, and measured profiles keyed to the exact hardware.
Workload binds checkpoint SHA-256, native bridge SHA-256, backend, execution
policy, exact prompt, and step count. Registered profiles additionally match
total system-memory capacity. Profiles are not extrapolated across devices,
checkpoints, runtime builds, settings, quantizations, or resolutions.
The output is `fits`, `fits_with_offload`, `wont_fit`, or `unknown`, with the
memory requirement, evidence, and limitations. A missing profile or
required memory reading returns `unknown`. Unified memory is represented as a
shared pool and is constrained by both currently available system memory and
the GPU working-set limit; discrete VRAM remains separate from system RAM.

The resolver never predicts peak memory from a model file header. If standard
mode does not fit and no exact measured offload profile exists, return
`unknown`; if both measured modes fail against current capacity, return
`wont_fit`. A fit result can create an internal offload token only when the
exact measured offload profile fits the current snapshot and carries evidence.
When standard mode is known not to fit, the token directs the supervisor to
start in offload mode; otherwise it permits one explicit-OOM retry. The desktop
core loads `crates/dmstudio-resolver/profiles/measured-v1.json` through the
schema-v1 validator. Invalid identities, ambiguous budgets, empty evidence,
unknown schema/fields, and duplicate keys are errors, never silently skipped.
Those measured profiles describe base-only workloads; LoRA-aware generation
does not reuse their fit or offload guarantees.

`peakMemory` is retained as the response field for compatibility, but a
`sharedBudgetBytes` value means a **conservative shared-pool budget**, not a
measured GPU peak. In that case `gpuBytes` and `systemBytes` are zero sentinels,
not independent allocations; the UI must display only the shared budget.
The mutually exclusive discrete representation uses positive GPU/system
requirements and `sharedBudgetBytes: null`. A shared budget is checked once
against system availability and independently against Metal's recommended
working-set limit; these capacities are not added together.

The initial standard-mode budget is calibration maximum physical footprint
plus 25% and 1 GiB, rounded up to whole GiB. Headroom is a disclosed policy,
not an attribution of process footprint to Metal allocations. No measured
offload advantage exists on this unified-memory baseline, so no production
offload token is issued. Missing workload identity safely abstains.

The supervisor hashes actual checkpoint and bridge files before accepting a
workload-bound generation and verifies backend, execution policy, prompt,
steps, and dimensions. A changed identity discards the resident worker before
loading the new workload. Files must remain immutable during verification and
execution; this is not protection against concurrent adversarial file mutation.
The execution-policy version must change when Rust request/default semantics
change; native build/default changes invalidate the bridge digest.

`get_hardware_fit` accepts an optional query. An omitted/null query selects the
registry reference and returns it as `reference`; the frontend does not
hardcode a device, workload, or threshold. The desktop checks its configured
bridge digest/policy/backend before rating that reference. It does **not**
inspect or claim to have imported a local model. The panel explicitly presents
a hypothetical exact-checkpoint memory forecast, not generation readiness.
Missing or mismatched native builds produce `Unknown` with visible reasons.
Other hosts and workloads remain `Unknown`. `Unknown` jobs never count toward
the §13 rated-job denominator.

## Prototype boundary and current limitations

The standalone `dmstudio-resolver` crate tests the versioned detection response
without Tauri. It uses DMS-007 recipe rules for the current SD 1.5, SDXL, and
FLUX.1 candidates, parses SafeTensors and GGUF headers without weight payloads,
and includes stable-Rust deterministic randomized/mutation tests for both parsers
(not sanitizer-backed or coverage-guided fuzzing). GGUF's contiguous-first
dimensions are normalized to the outermost-first order used by recipe shapes.
Current fixture metrics and their limitations are recorded in the
[DMS-006/DMS-009 resolver baseline](research/dms-006-resolver-baseline.md).
The original hand-selected fixtures are regression tests, not held-out evidence.
A separate ten-artifact post-fix evaluation passes the numerical D1/D2 gates on
its small, correlated corpus; it does not establish population accuracy or
general file coverage. All evaluated artifacts are now regression data for
future changes. Component downloads, runtime
compatibility, and hardware-fit calculations remain outside this contract's
implemented detection operations.

This contract and the fixture baseline are provisional for DMS-006. No
arbitrary-file or broad model-coverage claim follows. Hardware detection and
fit calculations are implemented as a separate pure fit operation; they do not
change the filesystem/network/runtime boundary of model-header detection.
