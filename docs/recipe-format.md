# DM Studio Recipe Format v2

**Status:** DMS-012 contract; schema major version `2`

A recipe is declarative data describing one architecture candidate: its
compatibility, required component sources, detection evidence, parameter
constraints, and optional generation defaults. Recipes do not contain weights,
executable code, arbitrary URLs, shell commands, or plugin hooks. The Rust
resolver's `parse_recipe` function is the reference validator; unknown fields
and values outside the enums below are rejected.

## Versioning and lifecycle

- `schema_version` is the integer major version. An incompatible schema change
  requires a new major version. Version 2 accepts only fields defined here;
  unknown fields are not ignored. The resolver does not silently migrate
  version-1 recipes.
- `id` is a stable lowercase slug. A published `(id, revision)` is immutable.
  Correcting a recipe creates a strictly higher positive `revision`; it does
  not replace a published revision.
- `resolver_compatibility` is a semantic-version range, inclusive at both
  bounds. `max: null` means there is no declared upper bound. The resolver
  rejects recipes whose range excludes its own version.
- `runtime_compatibility.versions` lists exact runtime release, tag, or commit
  identifiers. An empty list means compatibility is unknown, not unrestricted.
- `experimental` recipes may contain partial evidence but cannot claim usable
  generation defaults while their generation status is `unknown`.
- A `stable` status requires passing schema, detection, dependency,
  compatibility, and reference-generation validation records plus verified
  generation defaults and at least one exact runtime version identifier.
  These fields are recipe metadata, not cryptographic proof; DMS-029 owns
  signed-index verification and rollback.
- `deprecated` recipes require a reason and may name a replacement recipe.
  Other statuses must not include deprecation details.

## Allowed data

| Field | Contract |
|---|---|
| `architecture` | `stable-diffusion-1.5`, `stable-diffusion-xl`, or `flux.1` |
| `sources` | General provenance references, limited to Hugging Face references with a two-part `repo_id`, relative `file` path, and optional 40-hex commit revision and 64-hex SHA-256. No free-form URL or local path. |
| `dependencies` | Required bundle components, each with a unique slug `id`, role (`checkpoint` for a single-file full checkpoint, `diffusion-model`, `text-encoder`, or `vae`), optional Hugging Face `source`, and optional positive `size_bytes`. `source: null` or an empty list is unresolved, not permission to infer a source. |
| `detection.rules` | A rule has a unique slug ID and non-empty `all` list. Predicates are exact/prefix/suffix tensor-name matches or a tensor dimension equality. Regexes, scripts, and arbitrary expressions are not part of v1. `minimum_matches` must be positive and no greater than the rule count. |
| `parameters.numeric` | Keys are `steps`, `cfg_scale`, `width`, `height`, and `flow_shift`; each has finite ordered bounds. Schema limits are 1–150 steps, 0–100 CFG/flow shift, and 64–8192 for each dimension. |
| `parameters.categorical` | Keys are `sampler` and `scheduler`. Samplers: `euler`, `euler_a`, `heun`, `dpmpp2m`. Schedulers: `normal`, `karras`, `exponential`, `sgm_uniform`. Lists must be non-empty and cannot mix values from the two categories. |
| `runtime_flags` | Only `--diffusion-fa`, `--offload-to-cpu`, and `--vae-tiling`; duplicates are rejected. No argument strings or commands can be supplied. |
| `generation` | `unknown` requires `defaults: null`. `verified` requires defaults to be present, allowlisted, and inside the declared parameter constraints. Missing values remain unknown; the schema does not invent defaults. |
| `license_hint` | Optional descriptive metadata only. It is not a verified license determination. |
| `provenance` | Required non-empty basis and a references list (which may be empty) describing where recipe evidence came from. |

`runtime_compatibility.runtime` is currently `stable-diffusion-cpp`.
Unknown runtime versions, sources, parameters, and generation settings must
remain explicitly unknown or absent; they must not be presented as usable
values. The limits above bound what a recipe can declare and do not claim that a
particular architecture, model, or runtime supports every value in those
limits. A dependency plan is deterministic for the supplied recipe, detection
result, and local component inventory. Same-role files without matching
checksum or pinned-source evidence are uncertain and are never silently reused.
The user must separately confirm a reviewed plan before downloads start.

Catalog planning (`plan_catalog_dependencies`) plans a recipe without a
detected local model: a fully pinned, missing component is downloadable, and a
cached component is reused only when its checksum matches.

## Bundled recipes

[`recipes/`](../recipes/) holds the recipes shipped inside the desktop app.
They are embedded at build time; the app never fetches or accepts arbitrary
recipe YAML over IPC, and remote recipe updates remain gated on DMS-029. The
only bundled recipe is the stable
[`stable-diffusion-1-5.yaml`](../recipes/stable-diffusion-1-5.yaml), which pins
`v1-5-pruned-emaonly.safetensors` (4,265,146,304 bytes) from
`stable-diffusion-v1-5/stable-diffusion-v1-5` at revision
`451f4fe16113bff5a5d2269ed5ad43b0592e9a14` with its SHA-256 and the
`creativeml-openrail-m` license hint.

Revision 2 (DMS-026) adds parameter ranges and `verified` generation defaults
equal to the pinned runtime's SD 1.5 defaults (512×512, 20 steps, CFG 7,
`euler_a`, `normal` schedule) and lists runtime
`e41fbcf455e0fbb45e08bd535b00d6cba865e921`. "Verified" records that these exact
settings completed on the native baselines; it is not reference-output parity
([ADR-017](decisions/0017-generation-queue-and-previews.md)). Revision 3
(DMS-028) is `stable`: it passed fixed-seed output parity (see below). The generation
screen offers only settings within these ranges, in multiples of 64 pixels,
plus the family card's resolution presets filtered by them.

## Output parity (DMS-028)

A recipe may be `stable` only with a passing parity record in
[`recipes/parity/<recipe-id>/manifest.json`](../recipes/parity/)
([ADR-022](decisions/0022-output-parity-validation.md)).
`parse_parity_manifest` validates schema version `1` and rejects unknown fields:

| Field | Contract |
|---|---|
| `recipe_id`, `checkpoint_sha256` | The recipe slug and its pinned checkpoint digest |
| `cases` | Non-empty; unique slug `id`, non-empty `prompt`, optional `negative_prompt`, `seed`, `width`/`height` (multiples of 64), `steps`, `cfg_scale`, recipe sampler and scheduler names, and once references exist a plain `image` file name and its `image_sha256` |
| `reference` | Reference tool, version, commit, torch version, device, precision, noise method, platform, and date, written by `scripts/parity/generate_references.py` |
| `acceptance` | `metric: ssim`, `threshold` in (0, 1], `recipe_revision`, `runtime_version`, `backend`, `bridge_sha256`, `evaluated_on`, and a score for exactly each case |

`check_stable_parity` requires the acceptance record to match the recipe's
id, revision, one runtime version, and checkpoint; at least one case to use
the recipe's generation defaults; and every score to meet the threshold. A test
applies it to every bundled stable recipe and checks the committed image
digests. The SD 1.5 threshold is 0.90 SSIM; its six cases scored 0.958–0.999
on the macOS Metal baseline. Bumping a stable recipe's revision or replacing
its runtime version requires a new acceptance record from the ignored native
parity test.

## Model family cards (DMS-043)

[`recipes/families/`](../recipes/families/) holds one settings card per
architecture, embedded in the app like bundled recipes
([ADR-020](decisions/0020-model-family-settings-cards.md)). `parse_model_family`
validates schema version `1` and rejects unknown fields:

| Field | Contract |
|---|---|
| `schema_version`, `id`, `revision`, `display_name` | As for recipes: `1`, a lowercase slug, a positive immutable revision, and a non-empty name |
| `architecture` | One of the recipe architectures; one card per architecture |
| `runtime_compatibility`, `provenance` | As for recipes. `verified` defaults require at least one exact runtime version |
| `detection` | Recipe detection rules; the app detects files with recipe and family rules together |
| `parameters`, `generation` | Exactly the recipe blocks, validated by the same code and verified-defaults rules |
| `presets` | Resolution presets (`label`, `width`, `height`) with unique labels, sizes in multiples of 64, and inside the declared width/height ranges |
| `checkpoint_requirements` | Optional rules (same predicates as detection rules, ids distinct from them) that a ready checkpoint must match; detection records evidence for each one met |

A recognized file is ready to generate only when it is a confident, complete
single-file `checkpoint`, its family's `generation.status` is `verified`, and
it meets every checkpoint requirement. The SD 1.5 card requires
`model.diffusion_model.input_blocks.0.0.weight` with 4 input channels, which
excludes inpainting (9) and instruct-pix2pix (8) variants.
Bundled cards: `stable-diffusion-1-5` revision 1 (verified; settings,
detection, and runtime identical to the SD 1.5 recipe revision 2, enforced by
a test), and `stable-diffusion-xl` and `flux-1` revision 1 (detection only,
generation `unknown`). SDXL and FLUX.1 detection rules are the DMS-009-evaluated
signatures; a test reproduces the held-out labels with the bundled cards.

Bundled setups take their resolution presets from the family card of the same
architecture; presets outside a recipe's bounds are not offered.

## Trust boundary

A parser-valid recipe is not automatically trusted. Imported local recipes must
be presented as untrusted content, with no silent promotion based on their
`status` field. Consumers must not execute a recipe or use its metadata as
authorization to fetch arbitrary locations. Only a verified recipe index may
establish trusted distribution; index signatures, hashes, pinning, and rollback
are intentionally deferred to DMS-029.

## Initial candidate fixtures

The resolver test fixtures at
[`crates/dmstudio-resolver/tests/fixtures/recipes/`](../crates/dmstudio-resolver/tests/fixtures/recipes/)
cover SD 1.5, SDXL, and FLUX.1. They are experimental and only encode the
prototype detection rules already exercised by DMS-006's fixtures. Their
dependency lists are empty; runtime versions, sources, generation parameters,
and output validation remain unknown. They establish no real-checkpoint
coverage or runtime-support claim.

## Validation

Run the schema and fixture tests from the repository root:

```bash
cargo test -p dmstudio-resolver --test recipe --locked
cargo test -p dmstudio-resolver --test dependencies --locked
cargo test -p dmstudio-resolver --test parity --locked
```

The tests cover all three candidate fixtures, strict field/value allowlists,
duplicate runtime flags, compatibility ranges, parameter bounds, stable-status
requirements, Hugging Face source-path validation, deterministic planning,
cache reuse, uncertainty, and ambiguity. The parity tests cover SSIM,
manifest validation, the stable gate, and committed reference digests.
