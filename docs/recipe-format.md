# DM Studio Recipe Format v2

**Status:** DMS-012 contract; schema major version `2`

A recipe is declarative data describing one architecture candidate: its
compatibility, required component sources, detection evidence, parameter
constraints, and optional generation defaults. Recipes do not contain weights,
executable code, arbitrary URLs, shell commands, or plugin hooks. The Rust
resolver's `parse_recipe` function is the reference validator; unknown fields
and values outside the enums below are rejected.

## Versioning and lifecycle

### Custom generation configurations (DMS-086)

Custom setups are not recipes and do not change this YAML schema or the recipe
lock. SQLite schema 18 stores them separately with a stable ID, optimistic
revision, pinned recipe/family profile, role/checksum associations, generation
defaults, up to eight weighted LoRAs and up to sixteen named test prompts.
Names are bounded to 100 characters; prompts and negative prompts to 2,000
characters each. Clones reuse model bytes and deleting a setup keeps files.

The app validates custom defaults against trusted profile bounds. Complete
standalone checkpoints require supported detection/variant evidence; multi-file
stacks require exact pinned profile identities. LoRA choices require a bundled
declaration for the same complete base stack. Missing or conflicting drafts
may persist but cannot generate. Custom data cannot supply detection rules,
runtime flags, URLs, recipe YAML or wider parameter bounds.

Bundled definitions remain immutable. Custom generation IDs include the
configuration revision; queued jobs and PNGs keep their resolved file,
adapter-weight and effective-setting snapshots. See
[ADR-040](decisions/0040-reusable-generation-setups.md). The existing curated
recipes below are reused without new quality/performance claims. The owner
closed DMS-086 with broader comparative per-family evidence not completed.
SQLite schema 19 preserves recipe associations and adds LLM, vision-encoder,
and tokenizer roles for downloaded components.

### Bundled profile lifecycle

- `schema_version` is the integer major version. An incompatible schema change
  requires a new major version. Version 2 accepts only fields defined here;
  unknown fields are not ignored. The resolver does not silently migrate
  version-1 recipes.
- `id` is a stable lowercase slug. A published `(id, revision)` is immutable.
  Correcting a recipe creates a strictly higher positive `revision`; it does
  not replace a published revision.
  This also applies to experimental, uncommitted recipes already used in a
  development app: download execution records their revision and content hash
  in SQLite. Any YAML change, including prompts or license copy, requires a
  revision bump and refreshed lock hash once that revision has been used.
  Preserve old records; cancelling a download does not remove recipe history.
- `resolver_compatibility` is a semantic-version range, inclusive at both
  bounds. `max: null` means there is no declared upper bound. The resolver
  checks that the range is well formed but does not yet compare it with its
  own version: recipes are compiled into the app, so they cannot drift from
  it, and an app-version bump must not invalidate them. Enforcement returns
  with remote recipes and local imports (DMS-019).
- `runtime_compatibility.versions` lists exact runtime release, tag, or commit
  identifiers. An empty list means compatibility is unknown, not unrestricted.
- `experimental` recipes may contain partial evidence but cannot claim usable
  generation defaults while their generation status is `unknown`.
- A `stable` status requires passing schema, detection, dependency,
  compatibility, and reference-generation validation records plus verified
  generation defaults and at least one exact runtime version identifier.
  These fields are recipe metadata, not cryptographic proof. The
  [recipe lock](#recipe-lock-dms-029) pins bundled revisions; a signed index
  is deferred to DMS-019.
- `deprecated` recipes require a reason and may name a replacement recipe.
  Other statuses must not include deprecation details.

## Allowed data

| Field | Contract |
|---|---|
| `architecture` | `stable-diffusion-1.5`, `stable-diffusion-xl`, `flux.1`, `moss-image`, `krea-2`, `qwen-image`, or `qwen-image-2-1` |
| `reference_image` | Optional boolean, default false. When true, the recipe must be Qwen-Image 2.1 with a `vision-encoder-llm` and no LoRA dependencies. The reference-edit stack adds that vision slot to the normal family requirements and requires an input reference; it is not strength-based image-to-image. |
| `sources` | General provenance references, limited to Hugging Face references with a two-part `repo_id`, relative `file` path, and optional 40-hex commit revision and 64-hex SHA-256. No free-form URL or local path. |
| `dependencies` | Required bundle components, each with a unique slug `id`, role (`checkpoint` for a single-file full checkpoint, `diffusion-model`, `text-encoder`, `text-encoder-llm`, `vision-encoder-llm`, `tokenizer`, or `vae`), optional Hugging Face `source`, and optional positive `size_bytes`. `text-encoder` dependencies must name `text_encoder: clip-l` or `t5-xxl`; other roles must not (DMS-040). Each dependency maps to one runtime slot (`checkpoint`, `diffusion-model`, `clip-l`, `t5-xxl`, `llm`, `llm-vision`, `tokenizer`, `vae`). A recipe has at most one file per slot, a `checkpoint` cannot be combined with other files, and a multi-file recipe must include a `diffusion-model`. Which slots a family needs is family-card data (`required_components`). `source: null` or an empty list is unresolved, not permission to infer a source. |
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
They are embedded at build time and pinned by the
[recipe lock](#recipe-lock-dms-029); the app never fetches or accepts arbitrary
recipe YAML over IPC and has no remote recipe updates or recipe import. The stable
[`stable-diffusion-1-5.yaml`](../recipes/stable-diffusion-1-5.yaml) pins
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

The experimental
[`stable-diffusion-xl.yaml`](../recipes/stable-diffusion-xl.yaml) (DMS-039,
revision 1) pins `sd_xl_base_1.0.safetensors` (6,938,078,334 bytes) from
`stabilityai/stable-diffusion-xl-base-1.0` at revision
`462165984030d82259a11f4367a4eed129e94a7b` with its SHA-256 and the
`openrail++` license hint. Its `verified` defaults are the pinned runtime's
defaults at SDXL's native size (1024×1024, 20 steps, CFG 7, `euler_a`,
`normal` schedule); sizes range from 512 to 1536 pixels. These defaults and the
SDXL family card's 832×1216, 1216×832, and 768×768 presets completed natively through
the app path on the macOS Metal baseline using the checkpoint's built-in VAE.
The runtime applies its SDXL VAE convolution scale when no separate VAE is
given, which avoids fp16 overflow. The recipe has no parity record, so it
stays `experimental`.

The experimental
[`stable-diffusion-xl-inpainting.yaml`](../recipes/stable-diffusion-xl-inpainting.yaml)
(DMS-064, revision 1) pins the tested SDXL Inpainting 0.1 single-file conversion
from `benjamin-paine/sd-xl-alternative-bases` at
`2c65165f0d5c3d93f671ef7613f3a94f4b3ec30a`, SHA-256
`fe1b97fe6544814eb6fc8ce53f04ad8d339ec6946b58b0afd566fcc47813fa8a`,
6,938,069,944 bytes, license hint `openrail++`. Its verified portrait defaults
are 832×1216, 20 steps, CFG 7, `euler_a` and `normal`, with the same bounded
dimensions and sampling choices as the ordinary SDXL setup. It requires a
source and saved mask; it is not text-to-image or unmasked image-to-image.
Single-checkpoint setups inspect the actual header before becoming ready,
derive the dedicated 9-channel flag for both UI and execution, and visibly
reject unsupported or unreadable layouts. Standard checkpoints retain ordinary
readiness. No recipe schema extension or family-readiness relaxation is used.
The approximately 6.46 GiB model is a quality-oriented experimental candidate,
not lightweight or a guarantee of correct anatomy, pose or identity. See the
[bounded clothing comparison](research/dms-064-inpainting-feasibility.md#sdxl-candidate-provenance).

The experimental
[`flux-1-schnell.yaml`](../recipes/flux-1-schnell.yaml) (DMS-040, revision 1)
is the first multi-file setup
([ADR-025](decisions/0025-multi-file-model-components.md)). It pins four
Apache-2.0, ungated files by commit, SHA-256, and size:

| Role | Source | Size |
|---|---|---|
| `diffusion-model` | `leejet/FLUX.1-schnell-gguf` `flux1-schnell-q8_0.gguf` | 12,801,721,248 |
| `text-encoder` (`clip-l`) | `comfyanonymous/flux_text_encoders` `clip_l.safetensors` | 246,144,152 |
| `text-encoder` (`t5-xxl`) | `comfyanonymous/flux_text_encoders` `t5xxl_fp16.safetensors` | 9,787,841,024 |
| `vae` | `Comfy-Org/Z-Image-Turbo` `split_files/vae/ae.safetensors` | 335,304,388 |

The VAE is byte-identical to `black-forest-labs` `ae.safetensors`, which is
gated. Its `verified` defaults are FLUX.1 schnell's distilled settings: 4
steps (range 1–8), guidance fixed at 1 (so no negative prompt), `euler`,
`normal` schedule, 1024×1024, and the runtime's FLUX.1 flow shift
(`flow_shift: null`). Sizes range from 512 to 1536 pixels. These defaults and
the FLUX.1 family card's presets completed natively through the app path on
the macOS Metal baseline. The recipe stays `experimental` without parity.

### Gated access (DMS-085)

An optional `gated_access` block names the official license-gated Hugging Face
file a setup depends on, even when its files come from another source:

```yaml
gated_access:
  license_name: Krea 2 Community License
  repo_id: krea/Krea-2-Turbo
  revision: "98e0fe118d17c9e3547fbb2e25acdbae2cadf7c7"
  file: turbo.safetensors
```

All four fields are required and unknown fields are rejected. The license name
is non-blank and at most 200 characters; `repo_id` is `owner/name`, `revision`
is a 40-character commit and `file` is a safe relative path. Before a download,
the app reads one byte of that pinned file with the saved Hugging Face token. A
missing token or failed check leaves the plan unresolved and names the license
and official repository. The catalog exposes only the license name and
repository so setup details can link to the official page; the license is
accepted on Hugging Face, never in DM Studio. Krea 2 Raw and Turbo declare it.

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
| `required_components` | Optional list of runtime slots a multi-file setup of this family must declare exactly (DMS-040, [ADR-025](decisions/0025-multi-file-model-components.md)); unique, including `diffusion-model` and never `checkpoint`. Slots include `clip-l`, `t5-xxl`, `llm`, `llm-vision`, `tokenizer`, and `vae`. Without it, the family has no multi-file setups. |

A recognized file is ready to generate only when it is a confident, complete
single-file `checkpoint`, its family's `generation.status` is `verified`, and
it meets every checkpoint requirement. The SD 1.5 card requires
`model.diffusion_model.input_blocks.0.0.weight` with 4 input channels, which
excludes inpainting (9) and instruct-pix2pix (8) variants.
The SDXL card has the same requirement with its own rule id, which excludes
SDXL inpainting (9 channels).
These ordinary-generation requirements remain unchanged. DMS-064 adds
separate inpainting-only readiness for detected 9-channel SD 1.5 and SDXL
checkpoints, including the bundled SDXL Inpainting 0.1 setup; 8-channel
instruct-edit and other unsupported layouts remain unavailable. The
separate inpainting gate accepts ready standard SD 1.5 and SDXL checkpoints
or complete, ready FLUX.1 configurations on
Apple silicon macOS/Metal; see [ADR-037](decisions/0037-mask-based-inpainting.md).
This is a readiness policy, not an individual validation claim for every
checkpoint. Execution still verifies the snapshotted SHA-256 identities.
Bundled cards: `stable-diffusion-1-5` revision 1 (verified; settings,
detection, and runtime identical to the SD 1.5 recipe revision 2), and
`stable-diffusion-xl` revision 2 (DMS-039; verified; settings, detection, and
runtime identical to the SDXL recipe revision 1, with Square 1024×1024,
Portrait 832×1216, Landscape 1216×832, and Draft (lower quality) 768×768
presets). A test enforces that each
bundled recipe and its verified family card share one set of settings.
`flux-1` is detection only (generation `unknown`): a FLUX.1 file needs
companion files, so recognized FLUX.1 files cannot generate on their own.
Revision 2 (DMS-040) adds the presets the FLUX.1 schnell setup uses (the same
four sizes as SDXL) and `required_components: [diffusion-model, clip-l,
t5-xxl, vae]`. SDXL and FLUX.1 detection
rules are the DMS-009-evaluated signatures; a test reproduces the held-out
labels with the bundled cards.

Bundled setups take their resolution presets from the family card of the same
architecture; presets outside a recipe's bounds are not offered.

## Recipe lock (DMS-029)

The first release ships only bundled recipes and family cards
([ADR-023](decisions/0023-bundled-recipes-and-recipe-lock.md)).
[`recipes/index.lock.json`](../recipes/index.lock.json) pins them.
`parse_recipe_lock` validates schema version `1` and rejects unknown fields:

| Field | Contract |
|---|---|
| `entries` | Append-only history of every released revision. Each entry has a `kind` (`recipe` or `family`), a slug `id`, a positive `revision`, and the lowercase hex `sha256` of the exact YAML bytes. A `(kind, id, revision)` appears once. |

`check_bundled_data` requires each bundled document to:

- parse with this resolver;
- be the newest locked revision for its kind and ID;
- hash to that revision's locked SHA-256;
- list the app's pinned runtime whenever it lists runtime versions.

It also rejects documents bundled twice and locked IDs the app does not
bundle. A `make check` test applies it to the app's embedded data, and
another requires every YAML file in `recipes/` and `recipes/families/` to be
embedded.

To change a bundled recipe or family card, raise its `revision`, then append
an entry with `shasum -a 256 <file>` (or `Get-FileHash` on Windows; the
repository checks text out with LF line endings). Never edit or remove
existing entries.

## Trust boundary

A parser-valid recipe is not automatically trusted. Imported local recipes must
be presented as untrusted content, with no silent promotion based on their
`status` field. Consumers must not execute a recipe or use its metadata as
authorization to fetch arbitrary locations. Only a verified recipe index may
establish trusted distribution. Until DMS-019 delivers one, the app accepts
no recipe that is not compiled in and pinned by the recipe lock; index
signatures, last-verified snapshots, rollback, and local import are
deferred to DMS-019.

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
cargo test -p dmstudio-resolver --test recipe_lock --locked
cargo test -p dmstudio --lib recipe_lock --locked
```

The tests cover all three candidate fixtures, strict field/value allowlists,
duplicate runtime flags, compatibility ranges, parameter bounds, stable-status
requirements, Hugging Face source-path validation, deterministic planning,
cache reuse, uncertainty, and ambiguity. The parity tests cover SSIM,
manifest validation, the stable gate, and committed reference digests. The
recipe-lock tests cover tampered, stale, rolled-back, incompatible, and
unbundled data and strict lock parsing.
