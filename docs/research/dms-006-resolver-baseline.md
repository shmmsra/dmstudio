# DMS-006 Resolver Baseline

**Date:** 2026-10-27
**Status:** Prototype; synthetic fixture coverage plus one real SDXL-derived header excerpt
**Scope:** SafeTensors metadata for SD 1.5, SDXL, and FLUX.1 candidates only

## Fingerprinting decision

Use explicit, hand-written tensor-name and shape rules for the initial
prototype. Each rule has a stable ID and yields inspectable evidence. Require
at least two matching tensors for a high-confidence classification; a single
match abstains as ambiguous, and any conflicting architecture signatures
abstain regardless of their relative counts.

A hashed signature table was rejected for this first corpus because the table
would obscure why a file matched, make partial/near-collision behavior harder
to review, and provide no advantage over a small, versioned set of rules.
Revisit the approach if measured corpus growth makes the rules difficult to
maintain. Filenames are not positive evidence.

The prototype currently recognizes:

| Candidate | Rule signal |
|---|---|
| SD 1.5 | SafeTensors tensor names ending in `.attn2.to_k.weight` or `.attn2.to_v.weight` with second dimension 768 |
| SDXL | The same attention tensor names with second dimension 2048 |
| FLUX.1 | Exact distinctive names `img_in.weight`, `double_blocks.0.img_attn.qkv.weight`, and `single_blocks.0.linear1.weight` |

The rules identify only these candidate patterns, not every variant or
component. Unknown shapes and names abstain. SafeTensors dtype supplies a
storage precision when all dtypes are recognized; the prototype does not infer
quantization from a filename or pretend that precision is quantization.

## Fixture provenance and licensing

The checked-in synthetic header fixtures are original metadata records with
tensor names, shapes, and dtypes only; they contain no model weights and have no
separate model license. They cover synthetic canonical signatures for the
three initial candidates, an incomplete signature, conflicting signatures,
malformed JSON, and renamed input paths. `.ckpt` and `.pt` examples are rejected
before parsing and are never deserialized.

One fixture contains a two-tensor excerpt from the header of
[`segmind/SSD-1B`](https://huggingface.co/segmind/SSD-1B), revision
`60987f37e94cd59c36b1cba832b9f97b57395a10`, file `SSD-1B.safetensors`.
The Hugging Face model metadata declares `StableDiffusionXLPipeline` and
`apache-2.0`. The excerpt retains only tensor names, shapes, and dtype; offsets
are synthetic, and no payload bytes or complete header are included. SSD-1B is
an SDXL-derived model, not the canonical SDXL base checkpoint.

No third-party SD 1.5 or FLUX.1 checkpoint metadata is included in this initial
corpus. The synthetic examples establish only rule behavior; they do not
replace permitted, provenance-noted real fixtures. Before adding any
checkpoint-derived record, record source revision, exact file, license or
permission, and whether the fixture contains only metadata.

## Source metadata and range-request probe

Probed public source endpoints on 2026-10-27:

| Source | Observation | Detection implication |
|---|---|---|
| Hugging Face model API for `segmind/SSD-1B` | Returned public model/revision metadata, `text-to-image`, `diffusers`, `StableDiffusionXLPipeline`, `apache-2.0`, and sibling filenames. | Useful hints for display/provenance, but catalog metadata is not content-based tensor evidence. |
| Hugging Face `SSD-1B.safetensors` at the pinned revision | The file is 4,465,671,506 bytes. `Range: bytes=0-7` returned `206` with 8 bytes; the prefix declared a 254,016-byte header. `Range: bytes=8-254023` returned `206` and exactly 254,016 header bytes. The header had 1,779 tensor entries; attention tensors included `model.diffusion_model.input_blocks.4.1.transformer_blocks.0.attn2.to_k.weight` and the matching `to_v` tensor, both `F16` `[640, 2048]`. No tensor payload was downloaded or retained. | When a source honors byte ranges and the header is at the beginning, detection can avoid downloading a multi-gigabyte payload. A complete source response or a small JSON metadata record alone is not enough to claim file-content classification. |
| CivitAI public search API, `query=sdxl&limit=1` | Returned a search item (`id=101055`, `SD XL`, type `Checkpoint`). The follow-up model-detail request returned HTTP 403 in this environment. | Search metadata is not sufficient for header detection. A usable file URL and access/permission context are required before probing ranges; this result does not establish that CivitAI supports or rejects ranges. |

Full download is required when the source does not provide a stable byte-range
read for the complete relevant metadata, when the file format places required
metadata outside an accessible range, or when the source requires an
unavailable authorization flow. Never treat a failed/blocked range request as
an unsupported model; report source-access failure separately. Re-probe
source-specific signed URLs and access behavior when implementing catalog
ingestion. The prototype does not contact sources or download files.

## DMS-006 baseline measurement

`cargo test -p dmstudio-resolver --test detection` evaluates the current corpus:

| Case | Expected | Result |
|---|---:|---:|
| Synthetic SD 1.5, SDXL, and FLUX.1 signatures | 3 detected | 3 detected with high confidence |
| Real SDXL-derived SSD-1B metadata excerpt | 1 detected | 1 detected with high confidence |
| Same four headers under misleading renamed filenames | 4 detected | 4 detected with high confidence |
| Single-signature partial header | 1 ambiguous | 1 ambiguous |
| Conflicting FLUX.1 and SDXL signatures | 1 ambiguous | 1 ambiguous |
| Malformed SafeTensors header and `.ckpt`/`.pt` inputs | 3 unsupported | 3 unsupported |
| GGUF metadata request | 1 unsupported | 1 unsupported (`unsupported_format`) |

That is 8/8 expected detections, 2/2 expected ambiguity abstentions, and 4/4
expected unsupported outcomes on a small, largely synthetic, hand-selected
fixture set. It is not a held-out evaluation: precision, recall, and coverage
on real catalogs or general model files are unknown. The real sample covers
only one SDXL-derived checkpoint. These measurements do not meet the vision's
D1/D2 corpus exit gates and do not support an “any file” claim.

## DMS-009 implementation checkpoint (2026-10-28)

The resolver now parses bounded SafeTensors and GGUF headers without reading
weight payloads and applies the DMS-007 recipe detection predicates. Two
independent matching tensors are required for an automatic architecture
classification. Incomplete and conflicting recipe matches abstain. Checkpoint `.ckpt`, `.pt`, and `.bin` suffixes are rejected before parsing. Parser fuzz
targets exist for both formats.

The regression suite reports the current SafeTensors fixture metrics:

| Metric | Result | Denominator |
|---|---:|---|
| Precision | 100% (4/4) | Correct supported classifications / all non-abstained supported classifications |
| Recall | 100% (4/4) | Correct supported classifications / fixtures labeled supported |
| Abstention | 63.6% (7/11) | Ambiguous or unsupported outcomes / all labeled fixtures |
| Confident false positives | 0 | All current fixtures |

These are reproducible metrics for the present, hand-selected regression
fixtures, not held-out D1/D2 results. The only model-derived fixture remains one
SDXL-derived checkpoint excerpt; the other supported examples are synthetic.
The targets in vision §9 therefore remain unverified and DMS-009 remains open
until the permitted, provenance-noted corpus is expanded and held out.

The owner ran the documented manual verification on 2026-10-28: all 14
detection tests passed, and both seeded 60-second parser fuzz runs completed
without crashes or sanitizer findings. This confirms the current regression
and parser checks only; it does not satisfy the held-out corpus gate.

GGUF tests exercise v3 metadata, tensor headers, quantized GGML type reporting,
and malformed/truncated count, version, and metadata cases. This is synthetic
parser coverage only; there are no model-derived GGUF fixtures yet.

## Limitations and next evidence

- The DMS-006 prototype parsed SafeTensors only. DMS-009 adds GGUF parsing, but
  no model-derived GGUF detection evidence has been gathered.
- The fixture set has no real SD 1.5 or FLUX.1 model-derived metadata and is not
  independent of the rules.
- File roles beyond the detected diffusion-model patterns, merged/finetuned
  checkpoints, quantized SafeTensors, unusual naming, and real near-collisions
  need permitted fixtures and measured tests.
- Source metadata, signed URLs, and range support vary by repo, file, and access
  state. Catalog metadata must not substitute for detection evidence.
- The contract's dependency planning, compatibility, and fit operations are
  defined but not implemented here.

Expand and hold out real, licensed fixtures before reporting general metrics or
moving the prototype rules into a stable resolver release.
