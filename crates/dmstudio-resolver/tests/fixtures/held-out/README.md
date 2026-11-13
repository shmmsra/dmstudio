# DMS-009 metadata corpus

These are complete tensor-header records, not model weights or selected matching
tensors. `manifest.json` records each exact source revision and file, expected
label, label basis, upstream license, source URLs, tensor count, original-header
SHA-256, and checked-in-fixture SHA-256. Labels come from publisher model cards,
model lineage, and configurations, not the detector's answers.

The frozen selections record original detector commit `563ef26`; its
rewritten main equivalent `0a2ecad` has the same file tree. The selection files
and their recorded checksums remain unchanged.

## Collection and representation

Public Hugging Face model APIs supplied revisions, file lists, and license
declarations. SafeTensors acquisition required HTTP 206 with the exact requested
Content-Range: first bytes 0-7, then only the declared JSON header. The checked-in
JSON removes `__metadata__` and whitespace padding but retains every tensor name,
dtype, shape, and original offset. Tests add the new JSON-length prefix.

GGUF acquisition used exact byte ranges through the last tensor-info entry.
Reads were batched only where the declared remaining entry counts guaranteed
that the requested bytes were still within the header. The `.header.hex` files
encode those unmodified bytes; tests decode them before calling the real parser.
No alignment padding, tensor payload, checkpoint weights, or model-card prose is
included in this corpus.

Licenses are upstream provenance, not claims that the models are MIT-licensed.
SD 1.5 examples declare CreativeML OpenRAIL-M; SDXL examples OpenRAIL++ or
Apache-2.0; FLUX schnell Apache-2.0. FLUX dev examples declare the FLUX.1 dev
non-commercial license and are metadata-only non-commercial evaluation records,
not redistributable runtime artifacts or endorsements of commercial model use.
The canonical FLUX mirrors were checked against publisher LFS SHA-256 values;
the matching hashes are in their label-basis records. No authentication or gate
bypass was used.

## Two evaluation rounds

`selection.json` froze the original 13 sources and labels before their first
evaluation. That round passed D1 3/3 but failed D2 at 3/4 unique supported
headers: the Comfy FP8 FLUX bundle used an unrecognized exact namespace.
SDXL-Lightning and RealVisXL had identical normalized headers to the canonical
SDXL checkpoint, so they were not counted as independent gate cases.

After adding the explicit prefixed FLUX recipe rules, **all 13 round-one
artifacts became development/regression data**, not just the failed sample.
`selection-round-two.json` then froze ten new source artifacts and labels,
including the SHA-256 of FLUX recipe revision 2, before their evaluation.
GGUF dimension-order normalization had already been implemented and verified
against a separate native-layout regression before either evaluation.

The manifest marks every case `development` or `held-out`. The evaluator checks
all cases, excludes byte-identical decoded headers from gate denominators, and
uses only the round-two cases for D1/D2. Development entries precede held-out
entries so overlap is excluded rather than credited twice.

| Round-two case | Gate | Expected |
|---|---|---|
| `sd15-full` | D1 | SD 1.5 canonical EMA/non-EMA checkpoint |
| `sdxl-unet-f32` | D1 | SDXL canonical diffusers UNet |
| `flux-dev` | D1 | FLUX.1 dev canonical checkpoint |
| `realistic-vision` | D2 | SD 1.5 fine-tune/merge |
| `segmind-vega` | D2 | Distilled SDXL-derived UNet |
| `flux-dev-fp8` | D2 | FLUX.1 dev FP8 bundle |
| `flux-dev-q5` | D2 | FLUX.1 dev GGUF Q5_0 conversion |
| `sd21-base` | Negative | Abstain: SD 2.1 near-neighbor architecture |
| `sdxl-text-encoder-2` | Negative | Abstain: standalone text encoder |
| `lightning-lora` | Negative | Abstain: standalone LoRA |

## Results and limitations

On native Windows with stable Rust 1.93.1, the round-two artifact evaluation
passed D1 **3/3**, D2 **4/4**, and negative abstention **3/3**, with zero confident
false positives. Supported precision and recall were both **7/7**; abstention
was **3/10**; automatic-classification coverage was **7/10**. The first-round
development artifacts now also pass their expected results.

These are **small, correlated artifact-level samples**, not statistically
independent trained models, estimates of population accuracy, or proof of
98%/95% accuracy across public catalogs. SD 1.5 and SDXL round-two canonical
artifacts share base models with round one; FLUX conversions share their base
model. Deduplicating exact bytes does not remove that correlation. All sources
are Hugging Face; supported GGUF cases cover FLUX only. Ambiguity, partial-header,
renaming, and malformed-input cases remain separate synthetic regression tests,
not extra real-model successes in the denominators.

The ten artifact headers were held out for this evaluation only. Now that their
answers are visible, subsequent test runs are reproducibility/regression checks.
Future tuning requires a new frozen evaluation set before making a fresh
held-out claim. The owner supplied passing Windows verification output on
2026-10-28. Native macOS revalidation of `e929323` passed that day with the same
corpus results, all 20 targeted tests, and full `make check`. This rerun is a
reproducibility check, not a fresh held-out evaluation.
