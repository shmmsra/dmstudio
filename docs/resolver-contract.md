# DM Studio Resolver Contract

**Status:** DMS-006 draft, API version `1.0`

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
| `architecture` | `stable-diffusion-1.5`, `stable-diffusion-xl`, `flux.1`; an unrecognized architecture has no architecture value and returns `unsupported` |
| `component_role` | `diffusion-model`, `text-encoder`, `vae`, `lora`, `unknown` |
| `format` | `safetensors`, `gguf`; implementations may report other formats as unsupported |
| `precision` | A known storage dtype such as `float16`, `bfloat16`, `float32`, or `mixed`; `null` when it cannot be derived |
| `quantization` | A format-specific quantization label such as `Q4_K_M` or `Q8_0`; `null` when unknown. Do not infer quantization from a filename. |
| `confidence` | `high`, `medium`, `low`; explain supporting evidence and conflicts |
| outcome | `detected`, `ambiguous`, or `unsupported` |

`evidence` is a list of records with a stable `rule_id`, the observed tensor or
metadata key, its observed value/shape, and a short interpretation. An
ambiguous result carries candidate architectures and evidence. An unsupported
result carries an error `code` and `reason`. Pickle-based `.ckpt` and `.pt`
files must be rejected without deserialization; their extension is a safety
gate, not positive architecture evidence.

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
        "rule_id": "sdxl.cross-attention.v1",
        "tensor_name": "model.diffusion_model.block.attn2.to_k.weight",
        "observed_shape": [320, 2048],
        "interpretation": "Cross-attention width supports the SDXL candidate."
      }
    ],
    "warnings": []
  }
}
```

The Rust prototype's `detect_safetensors_header` parses a length-prefixed
SafeTensors header, while `detect_tensor_signatures` accepts normalized
metadata. The prototype implements SafeTensors detection only. GGUF is part of
the taxonomy but returns `unsupported_format` until a parser and corpus are
validated.

### `plan_dependencies`

Input is a recipe-supplied list of required/optional component roles and
compatible architecture/quantization constraints, plus already detected
components. Output lists matched, missing-required, and missing-optional
components. The resolver does not invent a recipe, select a download source, or
fetch a file. Matching must preserve unknowns rather than silently treating an
unknown quantization as compatible.

### `check_compatibility`

Input is a detection result, an explicit compatibility requirement, and a
runtime identity/version. Output is `compatible`, `incompatible`, or `unknown`,
with evidence and reasons. Missing runtime or recipe evidence produces
`unknown`; it must not be reported as compatible by default.

### `estimate_fit`

Input is an estimate produced by a caller or a later calibrated model, device
memory budget, and any explicitly assessed offload option. Output is `fits`,
`fits_with_offload`, `wont_fit`, or `unknown`, with the input estimate,
budget, assumptions, and reasons. The resolver contract does not claim that a
file header alone can predict peak inference memory. DMS-010 owns measured
hardware-fit logic; unknown estimates must remain unknown.

## Prototype boundary and current limitations

The standalone `dmstudio-resolver` crate tests the versioned detection response
without Tauri. Its initial detector recognizes a small set of SafeTensors
tensor-name/shape rules for the DMS-001 candidates. Two independent matching
tensors are required for an automatic result; a single matching tensor or
conflicting signatures abstains as ambiguous. The prototype does not implement
recipe interpretation, GGUF, component downloads, runtime compatibility, or
hardware-fit calculations. Those operations are specified here but remain
unimplemented until their dependent tickets.

This contract and the fixture baseline are provisional for DMS-006. No
arbitrary-file or broad model-coverage claim follows.
