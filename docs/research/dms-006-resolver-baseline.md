# DMS-006 Resolver Baseline

**Date:** 2026-10-27
**Status:** DMS-009 complete; bounded artifact evaluation, owner Windows verification, and native macOS revalidation passed
**Scope:** SafeTensors and GGUF metadata for SD 1.5, SDXL, and FLUX.1 candidates.
Earlier sections retain the historical DMS-006/DMS-009 checkpoint results;
the current evidence and limitations are recorded below.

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

## DMS-009 stable-only validation and held-out artifact evaluation

On 2026-10-28 the owner required stable dependency/toolchain releases only and
explicitly approved replacing nightly-only fuzzing with stable-Rust
randomized/mutation parser tests. The replacement uses the existing dependencies,
8,192 deterministic cases (seed `0x444d533030390001`), raw/wrapped/mutated inputs,
every truncation of valid seeds, and structured length/count/rank/name bounds.
This is not coverage-guided fuzzing and provides no sanitizer coverage. Earlier
fuzz results above are historical; Windows nightly fuzzing did not complete.

Collection added 23 complete model-derived tensor headers, with pinned source
files/revisions, expected labels, model-card/configuration evidence, licenses,
and SHA-256 records. It requested only metadata ranges and retained no weights.
Details and the frozen selections are in the
[corpus README](../../crates/dmstudio-resolver/tests/fixtures/held-out/README.md).

The first 13-artifact evaluation passed D1 3/3 but failed D2 at **3/4 unique
supported headers**: an FP8 FLUX bundle prefixed tensor names with
`model.diffusion_model.`. Two SDXL variant artifacts had identical normalized
headers to the canonical sample and were excluded from gate denominators.
The fix adds exact prefixed names and shape checks to FLUX recipe revision 2;
it does not weaken exact-name predicate semantics or use filenames as evidence.
All first-round artifacts were then demoted to development/regression data.

After that fix, ten new artifact headers and their labels were frozen before
evaluation. Their observed native Windows/stable Rust 1.93.1 results were:

| Gate/metric | Result | Scope |
|---|---:|---|
| D1 correct canonical classifications | 3/3 (100%) | SD 1.5 full checkpoint, SDXL F32 diffusers UNet, FLUX.1 dev |
| D2 correct supported variants | 4/4 (100%) | Realistic Vision, Segmind-Vega, FLUX dev FP8 and GGUF Q5_0 |
| Negative controls abstaining | 3/3 | SD 2.1, standalone text encoder, standalone LoRA |
| Supported precision / recall | 7/7 / 7/7 | Seven supported artifacts |
| Abstention | 3/10 (30%) | All ten evaluation artifacts; supported abstentions 0/7 |
| Automatic-classification coverage | 7/10 (70%) | All ten evaluation artifacts |
| Confident false positives | 0 | Evaluation and development cases |

This passes the numerical D1/D2 gates **for this small, correlated artifact
corpus only**. It is not evidence that population accuracy is at least 98% or
95%. Canonical SD 1.5/SDXL files share base models with first-round files;
FLUX quantizations share base models. Exact-header deduplication does not make
them statistically independent. All sources are Hugging Face, and model-derived
GGUF cases are FLUX only. The now-visible evaluation files are regression
fixtures for future work, not a perpetual fresh holdout. The owner supplied
passing Windows resolver and `make check` output on 2026-10-28. Native macOS
revalidation of `a5ab8dd` passed that day: 15 detection tests, two corpus tests,
three parser-hardening tests (including 8,192 deterministic cases), and full
`make check` with 41 product Rust tests and six UI tests. D1 3/3, D2 4/4,
negative abstention 3/3, and zero confident false positives were reproduced.
Logs remain in `tmp/dms009-macos-revalidation/`. The owner accepted this result
and directed recording ticket completion. The rerun is a reproducibility check,
not a new held-out evaluation.

A separate native-layout regression also exposed GGUF dimension ordering:
GGUF stores the contiguous dimension first, while recipe shapes use
outermost-first order. The parser now reverses GGUF dimensions before matching;
synthetic GGUF encoders were corrected to emit native order. This fix preceded
the corpus evaluations and changes no public API or SafeTensors behavior.

## Current limitations and next evidence

- The DMS-006 prototype parsed SafeTensors only. DMS-009 adds GGUF parsing, but
  model-derived GGUF evidence is limited to two FLUX quantizations.
- The new artifact corpus includes real SD 1.5, SDXL, and FLUX.1 metadata but is
  small, source-limited, and correlated. Expand it before broadening coverage
  claims; do not silently reuse observed failures as held-out successes.
- File roles beyond the detected diffusion-model patterns, merged/finetuned
  checkpoints, quantized SafeTensors, unusual naming, and real near-collisions
  need permitted fixtures and measured tests.
- Source metadata, signed URLs, and range support vary by repo, file, and access
  state. Catalog metadata must not substitute for detection evidence.
- The contract's dependency planning, compatibility, and fit operations are
  defined but not implemented here.

No general catalog coverage, generation compatibility, or stable recipe
readiness follows from these bounded detection results.
