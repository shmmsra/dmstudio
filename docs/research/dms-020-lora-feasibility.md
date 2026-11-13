# DMS-020 — LoRA feasibility on macOS Metal

**Status**: Native runtime investigation and the LoRA implementation are
complete. On 2026-11-06 the owner closed DMS-020 on the recorded evidence and
included the implemented feature in the first-release boundary. Controls are
in Create's Advanced section. A complete native desktop walkthrough was not
separately reported, and no broad compatibility or platform claim follows.

The implemented scope is local and CivitAI SafeTensors LoRAs, up to
eight per image with individual weights from `-2.0` to `2.0`, defaulting to
`1.0`. The owner selected SafeTensors-only adapters initially; this does not
exclude GGUF base models. Known family mismatches should be blocked; unknown
compatibility requires an explicit warning and confirmation. A Gallery
re-run preserves recorded adapters until the user edits them. The owner later
removed the extra change-confirmation checkbox; Generate submits a source-bound
selection snapshot. Unknown compatibility still requires explicit confirmation.
The original CLI investigation did not exercise the app or a
CivitAI download; subsequent product-path evidence is recorded separately
below.

## Result

One exact adapter/base pair in each of SD 1.5, SDXL, and FLUX.1 Schnell
generated nonblank, measurably different images on the pinned Metal runtime
when LoRA application was forced to `at_runtime`. This is a bounded runtime
feasibility result, not a claim that other adapters, model variants, devices,
or operating systems work.

The runtime's default `auto` mode selected immediate application and **aborted**
for the tested SD 1.5 and SDXL pairs. Its scheduler reported a pre-allocated
Metal tensor view that could not run `ADD`. With the tested quantized FLUX.1
Schnell pair, `auto` selected runtime application and succeeded. An integration
must choose and verify a safe application strategy; it cannot assume the
default is safe.

The project owner, Shivam Mishra, is the current project test owner under
DMS-023 and confirmed capacity for the tested macOS M3 Max/Metal LoRA scope.
The original first-release LoRA deferral was amended at DMS-020 closeout;
the owner approved this integration ahead of DMS-015. No expanded matrix is
approved.

## Native application-path evidence

The same exact pairs were exercised through isolated desktop core, queue,
worker, patched bridge, PNG metadata, and Gallery inventory code on the same
M3 Max. The harness registers pinned base components using links to existing
files; it models completed setup registration rather than an actual setup
download. It does **not** exercise Tauri IPC, the import dialog, or React.
Two fixed-seed no-adapter baselines and one weight-`1.0` adapter output passed
the same size, nonblank, and numeric-difference gates as the CLI comparison.
PNG metadata retained the selected adapter identity and weight.

| Pair | Baseline variation (RGB levels) | LoRA effect (RGB levels) | Baseline job times | LoRA job time | Maximum sampled worker footprint |
| --- | ---: | ---: | --- | ---: | ---: |
| SD 1.5 | 0.000 | 54.816 | 13.517 s, 12.008 s | 26.230 s | 5,160,866,496 bytes |
| SDXL | 0.000 | 34.888 | 34.579 s, 31.533 s | 65.961 s | 8,186,387,200 bytes |
| FLUX.1 Schnell | 0.000 | 44.108 | 57.092 s, 42.226 s | 111.265 s | 25,584,323,616 bytes |

These are individual elapsed times and sampled physical footprints, not
controlled performance benchmarks or memory guarantees. All three individual
tests passed after the native diagnostic fix described below. An earlier
combined run passed the SD 1.5 and SDXL image assertions but failed a later
FLUX setup-helper assertion; that helper was corrected. The final log and
PNGs are under `tmp/dms020-final-pairs.log` and
`tmp/dms020-final-pairs-20261106-01/`. Earlier evidence remains under
`tmp/dms020-app-20261106-02/`, `tmp/dms020-flux-20261106-01/`,
`tmp/dms020-app-pairs-02.log`, and `tmp/dms020-flux-app.log`.

### Live CivitAI and resident-worker checks

On the same device, the isolated SD 1.5 app-path harness searched and
inspected public CivitAI LoRAs, then downloaded and SHA-256-verified seven
eligible files (299,261,339 bytes total). Each was registered through the
desktop data path. Their creator permission summaries were observed during
the test; they are not a substitute for checking current terms:

| Model / version / file | SHA-256 | Observed commercial-use summary |
| --- | --- | --- |
| `58390 / 62833 / 44319` | `47aaaf0d2945ca937151d61304946dd229b3f072140b85484bc93e38f2a6e2f7` | No commercial use |
| `16014 / 28907 / 23894` | `2fcd88e6aa07b2db73befca54b3956131e1decc8e6e719508ce32c28768f9b91` | No commercial use |
| `82098 / 87153 / 59655` | `d9cf2f88dec53a8dd8c09aba2b1d67963b265ebdf8255660f5bcd7f1c8edba33` | Image, RentCivit, Rent |
| `8730 / 44566 / 33579` | `3be24d2e6d581baec264ecaa843b0ca45524c95984c576da641e8a8406f0ec5f` | Image |
| `13941 / 16576 / 14333` | `81680c064e9f50dfcc11ec5e25da1832f523ec84afd544f372c7786f3ddcbbac` | Image, RentCivit |
| `11177 / 28609 / 23644` | `8a122035c8f93558b5b6dd7f09f0855da0ea42c8d1dd0e72a83522bfaf23cbd9` | No commercial use |
| `43820 / 121559 / 87407` | `8a2e1ea746eaff717cd8451d9a28349ee7d1d5594e15d7b91e0ed6f9ef743fd3` | Image, RentCivit |

Using these seven and the retained SD 1.5 adapter, eight distinct LoRAs
generated together at weights `0.0, 0.2, 0.4, -0.25, 0.1, 0.5, -0.1, 0.3`.
Repeating that stack varied by `0.000` RGB levels; changing only the first
weight to `1.0` changed the result by `63.745`. A ninth adapter was rejected
before enqueue. The three stack jobs took 74.280 s, 77.758 s, and 85.718 s,
with a maximum sampled worker footprint of 5,607,773,368 bytes.

The same worker process also ran no adapter → A → B → A+B → A → no adapter.
The baseline and repeated-A variations were `0.000` RGB levels; B and A+B
differed from the baseline by `23.302` and `55.175`, respectively. A
zero-weight adapter matched the baseline within one RGB level. These checks
do not establish compatibility of other files or devices. The app-path
harness bypasses Tauri IPC and React; the full log is
`tmp/dms020-civitai-stack-01.log`.

### Failure and recovery checks

The native app-path harness derived isolated fixtures from the retained
SD 1.5 adapter. A text-encoder-only adapter changed the image by `31.112`
RGB levels against a `0.000` baseline variation. A structurally recognized
adapter with no matching tensors and an incompatible tensor pair both
failed with `lora_failed` and produced no final image; a corrupt adapter
also failed. Queued missing and changed files failed after an active job was
cancelled. Restoring those files allowed the two failed jobs and cancelled
job to retry with their original adapter snapshots, and a subsequent
no-adapter output matched the original baseline within one RGB level.

The first no-match run exposed upstream tensor-shape diagnostics written
directly to stdout, corrupting the worker protocol. The build-time patch now
routes those diagnostics through the bridge's stderr logger; the complete
recovery test then passed. Its log and isolated fixtures are under
`tmp/dms020-recovery-03.log` and `tmp/dms020-recovery-20261106-03/`.
These checks do not exercise Tauri IPC or React. The owner closed DMS-020
without a separately reported complete native desktop walkthrough.

## Environment and inputs

| Item | Tested value |
| --- | --- |
| Device | Apple M3 Max, 48 GiB unified memory |
| OS | macOS 26.6.2, build 25G83 |
| Runtime | stable-diffusion.cpp `e41fbcf455e0fbb45e08bd535b00d6cba865e921`, CLI `master-1015-e41fbcf` |
| ggml | Pin `a5915eb0e47adef21c3f25b889a008925ea838c2`, with the product's `patches/ggml/0001-metal-group-norm-batch.patch`; patch-set Git blob `ae2d8c19501112d0aaf587a6fa6b344de02353ad` |
| Build | CMake 4.1.1, Apple clang 21.0.0, Release, `SD_METAL=ON`, `SD_WEBP=OFF`, `SD_WEBM=OFF`, `GGML_CCACHE=OFF`; examples enabled for the CLI |
| Path | Direct native CLI, not the DM Studio worker, bridge, queue, Tauri IPC, or UI |
| Common settings | Metal, auto-fit on, batched CFG on, flash attention on, CPU RNG, seed 42, discrete scheduler, no image metadata |

The test CLI linked the product's patched ggml source copy; the product builds
a bridge rather than this CLI. Tests ran on the native device, not a VM,
container, emulator, or remote machine. The ignored evidence directory is
`tmp/dms020-lora-feasibility-20261106/`. It contains the build, adapters,
images, and logs; no weights or images are distributed with this report.

The six existing base and component files were hashed before and after the
tests, including after the endpoint runs; their hashes did not change.

| Pair | Base input and SHA-256 | Adapter source, size, and SHA-256 |
| --- | --- | --- |
| SD 1.5 | `v1-5-pruned-emaonly.safetensors`, `6ce0161689b3853acaa03779ec93eafe75a02f4ced659bee03f50797806fa2fa`; recipe source revision `451f4fe16113bff5a5d2269ed5ad43b0592e9a14` | [J-YOON/animate-lora-sd1.5](https://huggingface.co/J-YOON/animate-lora-sd1.5/tree/34fa68c7a9ccda17858b6b0fcbe4a8a66b659733), `animate_v1-000005.safetensors`, 151,112,096 bytes, `23b2cf95d702b5b64ca9e691c4eebd43b665c66c12cee6675e9bde2f1885b838` |
| SDXL | `sd_xl_base_1.0.safetensors`, `31e35c80fc4829d14f90153f4c74cd59c90b779f6afe05a74cd6120b893f7e5b` | [stabilityai/stable-diffusion-xl-base-1.0](https://huggingface.co/stabilityai/stable-diffusion-xl-base-1.0/tree/462165984030d82259a11f4367a4eed129e94a7b), `sd_xl_offset_example-lora_1.0.safetensors`, 49,553,604 bytes, `4852686128f953d0277d0793e2f0335352f96a919c9c16a09787d77f55cbdf6f` |
| FLUX.1 Schnell | `flux1-schnell-q8_0.gguf`, `098c424cfa97526d9227da984563ad1509298f7573458ed210cd5ba0220ab635`, plus the three companions below | [Manojb/FLUX.1-schnell-3dgen-LORA](https://huggingface.co/Manojb/FLUX.1-schnell-3dgen-LORA/tree/b682603f0c2a22ede60277b6f5c39ad8669104d4), `weights/3dgen.safetensors`, 39,770,864 bytes, `af69db4f4851edd6a5e621f06aa4cab428e82a076c7ac143bdcf8a195444cd65` |

The FLUX companions match the pinned [Schnell recipe](../../recipes/flux-1-schnell.yaml):
CLIP-L `660c6f5b1abae9dc498ac2d21e1347d2abdb0cf6c0c0c8576cd796491d9a6cdd`,
T5-XXL fp16 `6e480b09fae049a72d2a8c5fbccb8d3e92febeb233bbe9dfe7256958a9167635`,
and VAE `afc8e28272cd15db3919bacdb6918ce9c1ed22e96cb12c4d5ed0fba823529e38`.
All three downloaded adapter hashes were verified before and after testing,
including after the endpoint runs.

The SD 1.5 base is marked CreativeML OpenRAIL-M; the adapter card is marked
MIT but says the exact relationship between its preserved training artifacts
and released checkpoint is uncertain. The SDXL repository is marked
OpenRAIL++. The FLUX adapter's metadata says MIT while its card text says the
same license as FLUX.1 Schnell; that apparent inconsistency needs review
before redistribution or other reliance. The FLUX recipe lists its chosen
components as Apache-2.0; the official FLUX.1 Schnell base repository is
access-gated. These observations are not legal advice or permission to
redistribute the test artifacts.

## Pairwise results

For each pair, two no-LoRA baselines and one LoRA at weight `1.0` used the
same prompt and settings, with `--lora-apply-mode at_runtime` for all three.
The LoRA tag was prefixed without a separator, so removing it leaves the
exact baseline prompt for text conditioning. A pass required
successful adapter application, valid nonblank images of the requested size,
no runtime failure, and mean absolute RGB difference from the first baseline
of at least `1/255` and at least three times the difference between the two
baselines. The nonblank check required luma mean and standard deviation above
8 on the 0–255 scale. The images were also visually inspected; these checks do
not establish prompt fidelity or model quality.

| Pair | Size / steps / CFG / sampler | Baseline variation (RGB levels) | LoRA effect (RGB levels) | Applied tensor log | Result |
| --- | --- | ---: | ---: | --- | --- |
| SD 1.5 | 512x512 / 20 / 7 / Euler A | 0 | 54.816 | 216/216 and 576/576 | Pass |
| SDXL | 768x768 / 20 / 7 / Euler A | 0 | 34.888 | 2364/2364 | Pass |
| FLUX.1 Schnell Q8_0 | 768x768 / 4 / 1 / Euler | 0 | 44.108 | 216/216 and 912/912 | Pass |

One RGB level is `1/255` after normalization. The application counts are
runtime log reports, not an independent audit of tensor semantics. The SD 1.5
prompt was `sms landscape, evening sky over a quiet city, cinematic diary
illustration`; the SDXL prompt was `A ceramic teapot on a wooden table beside
a sunlit window, natural photograph`; the FLUX prompt was `3dgen, intricate
mechanical gear assembly on a metal plate, isolated on a white background`.

| Pair | Baseline wall times | LoRA wall time | LoRA process peak footprint |
| --- | --- | ---: | ---: |
| SD 1.5 | 15.00 s, 14.56 s | 17.98 s | 5.03 GiB |
| SDXL | 37.13 s, 39.20 s | 49.02 s | 7.66 GiB |
| FLUX.1 Schnell | 78.06 s, 70.94 s | 66.00 s | 22.83 GiB |

Each timing starts a new CLI process and includes model loading; filesystem and
GPU state were not controlled. Earlier SDXL LoRA runs took 120.23 s and 49.38 s,
followed by a 34.70 s baseline; these were pixel-identical to their respective
exact-prompt outputs. The 120.23 s sample therefore should not be treated as
a stable slowdown. Peak footprint is the macOS `/usr/bin/time -l` process
lifetime measurement, not a per-operation peak, dedicated GPU allocation, or
hardware-fit guarantee.

### Additional probes

- After the owner chose the weight range, both endpoints generated valid,
  nonblank images with measurable changes on each exact pair, using the same
  prompt, seed, runtime mode, and numeric gates as above:

  | Pair | Effect at `-2.0` (RGB levels) | Effect at `2.0` (RGB levels) | Wall times at `-2.0` / `2.0` |
  | --- | ---: | ---: | --- |
  | SD 1.5 | 91.025 | 82.223 | 17.74 s / 16.29 s |
  | SDXL | 71.988 | 77.898 | 50.50 s / 48.68 s |
  | FLUX.1 Schnell | 54.993 | 38.535 | 65.46 s / 66.75 s |

  These endpoint checks do not establish image quality or behavior for every
  adapter or intermediate weight.
- On SD 1.5, weight `0` was pixel-identical to the no-LoRA baseline; weight
  `0.5` differed from the baseline by 22.375 RGB levels and from weight `1.0`
  by 45.095. This is one adapter's weight response, not a validated weight
  range for all adapters.
- Eight distinct symlink paths to that **same** SD 1.5 adapter were supplied at
  weight `0.125` each. The CLI logged all eight entries, produced a nonblank
  image in 40.83 s with 5.92 GiB peak footprint, and differed from the single
  weight-1 image by 0.869 RGB levels. This exercises eight runtime entries, not
  eight different adapters, independent weight controls, or the app path.
- Default `auto` aborted with exit 134 for both SD 1.5 and SDXL after logging
  `apply lora immediately`. The failing tensor views and full traces are in
  `sd15-lora.log` and `sdxl-auto-lora.log`. Forced `at_runtime` succeeded for
  those exact pairs. FLUX `auto` logged `apply lora at runtime`, succeeded in
  62.93 s, and was pixel-identical to the forced-runtime LoRA image.
- The three adapter headers contain creator-supplied family declarations.
  The SDXL sample itself declares `sdxl_base_v0-9` in one field and SDXL v1
  in other fields. Header and CivitAI declarations are hints, not proof of
  compatibility; conflicts and missing declarations must not be silently
  promoted to verified matches.

## Original gates and remaining evidence limits

These criteria guided the implementation; the CLI spike alone does not
satisfy them. The owner confirmed test capacity and accepted closure on the
recorded macOS M3 Max/Metal evidence on 2026-11-06. A complete, step-by-step
native desktop walkthrough was not separately reported. Including the
feature in the first-release scope does not turn unreported checks into passes
or establish support for other combinations.

1. On the exact three pairs above, run through the native app generation path
   on the stated Metal device. Repeat the fixed-seed baseline/effect test and
   the numeric image gates above; record adapter loading, failures, timing,
   process footprint, and a human visual check. Do not extend the claim to
   untested files or platforms.
2. Verify eight **different** adapters in one job with individually retained
   weights and reject a ninth. With all other settings held fixed, changing
   one adapter's weight from `0` to `1` must change mean RGB by at least
   `1/255` and at least three times same-configuration repeat variability.
   Accept only finite weights from `-2.0` through `2.0`, default to `1.0`,
   and reject values outside that range. The alias probe above is not
   sufficient.
3. In one resident worker, exercise no adapter, A, B, A+B, and no adapter
   again. No-adapter outputs must match within mean absolute RGB difference
   `1/255`; repeated identical adapter configurations must meet the same
   bound. Missing, changed, unreadable, or invalid selected files must fail
   explicitly rather than be omitted. Verify queued snapshots, cancellation,
   failure recovery, and subsequent jobs.
4. Reject known family mismatches before generation. Require explicit
   confirmation for unknown compatibility and invalidate that confirmation
   when the relevant model or adapter changes. Creator declarations are not
   compatibility verification.
5. Preserve exact adapter identities and weights in output metadata and
   re-runs. If an adapter is missing or changed, retain a visible blocked row
   until the user resolves or removes it, and record the actual resulting
   adapter list. The owner-approved UX no longer asks for a separate
   change-confirmation checkbox. Never silently omit or replace an adapter.
6. Exercise a real eligible CivitAI LoRA discovery, inspection, verified
   download, and generation, without relaxing the existing version/file/hash
   pinning, scan, format, mature-content, permission, and credential rules.
   Preserve existing checkpoint discovery and downloads.
7. Preserve no-LoRA behavior, document the supported matrix and limitations in
   offline Help and the manual runbook, and identify a test owner. The owner
   reviewed the UX and example setups and closed the ticket, but did not
   separately report the complete native desktop walkthrough.

## Expected-style investigation after owner UX approval

The owner approved the UX and implementation commit `39761e9` on 2026-11-06,
but reported weak advertised-style results. Read-only inspection of saved
generation metadata identified these relevant differences:

- The exact `animeoutlineV4_16.safetensors` hash matches CivitAI model
  `16014`, version `28907`, file `23894`. The
  [creator's card](https://civitai.com/models/16014) recommends Anything V4.5,
  Orangemix VAE, weight 1, DPM++ 2M Karras, 20 steps, and CFG 7. The version
  lists `lineart, monochrome` as trained words. The saved owner prompt asks
  for a realistic garden and does not include those words; its negative
  prompt includes `sketch`. The saved base checkpoints are vanilla SD 1.5
  and AbsoluteReality, not the creator's recommended checkpoint.
- The exact Pixel Art XL v1.1 hash matches CivitAI model `120096`, version
  `135931`, file `99321`. The
  [creator's card](https://civitai.com/models/120096) explicitly says no
  trigger keyword is required, recommends no refiner, and describes optional
  nearest-neighbor downscaling by eight for pixel-perfect output. Its sample
  workflow uses SDXL base 1.0, weight 1, 20 steps, CFG 8, Euler ancestral,
  and negative terms including `realistic` and `3d render`. One saved owner
  run instead positively emphasizes photorealism and negatively weights
  illustration/cartoon/anime. Another uses only `cute puppy` at weight 2.
  Lack of a mandatory pixel-art trigger is **not** an explanation here.

These are plausible contributors, not isolated causal proofs. A family
match does not mean every fine-tuned checkpoint has the same style response,
and raising the weight to 2 is not a general quality fix.

### Controlled native worker comparisons

Six new images were generated through the existing product worker and
patched bridge, bypassing desktop queue, Tauri IPC, React, and the Gallery
writer. Each pair holds prompt, negative prompt, seed 42, dimensions, and
sampling fixed; only the selected adapter's weight changes from 0 to 1.
Weight 0 is an adapter-loaded control, not a separately measured no-adapter
job. No files were downloaded and no live registry records were modified.

| Exact base / adapter | Settings | Mean absolute RGB difference | Visual observation |
| --- | --- | ---: | --- |
| SD 1.5 / Anime Lineart v3 | 512x512, 20 steps, CFG 7, DPM++ 2M Karras | 58.120 | Both images reflect the line-art prompt; the adapter output has cleaner, lighter lines and more white space. |
| Counterfeit V2.5 / Anime Lineart v3 | Same prompt and settings as above | 61.167 | The darker shaded drawing becomes a cleaner, lighter outline drawing. This is not the creator's Anything V4.5 reference. |
| SDXL base 1.0 / Pixel Art XL v1.1 | 1024x1024, 20 steps, CFG 8, Euler A / discrete | 53.905 | A flat vector-like corgi becomes visibly blocky pixel art, without a trigger token or postprocessing. |

The line-art prompt is `lineart, monochrome, a small cottage beside a winding
garden path, trees and flowers, clean ink drawing, white background`.
Its negative prompt is `photograph, photorealistic, color, blurry, text,
watermark`. The pixel-art prompt is `a cheerful corgi sitting beside a red
flower pot, flat shading, minimalist, simple background`; its negative prompt
is `text, watermark, blurry, deformed, depth of field, realistic, 3d render,
outline`.

The base/adapter hashes are recorded in the local manifest; the SD 1.5 and
SDXL bases match the bundled recipes. Counterfeit V2.5 has SHA-256
`71e703a0fca0e284dd9868bca3ce63c64084db1f0d68835f0a31e1f4e5b7cca6`.
The bridge SHA-256 is
`cdff5734f6808e4031901fbc33175d449d6e093c9791a644a21d2244001db4be`,
matching the saved owner outputs. Native logs report 216/216 plus 576/576
applied tensors for each line-art run and 2166/2166 for each pixel-art run,
with no skipped/incompatible-adapter warnings. These are runtime reports,
not independent proof of tensor semantics.

Images, the comparison sheet, exact requests, timings, image statistics, and
native logs are retained under
`tmp/dms020-style-investigation-20261106/`. Visual inspection establishes a
useful style response for these exact examples, not advertised-image parity,
multi-seed quality, or universal adapter compatibility.

**Owner decision (2026-11-06)**: Accept these bounded comparisons for DMS-020
without reproducing the creator's full recommended Anything V4.5 plus
OrangeMix VAE setup. DM Studio cannot select that separate VAE today; custom
VAE overrides remain DMS-076. The exact recommended combination and the
cause of the owner's earlier weak results remain unverified.

### Requested next step: LoRA-aware setup recipes

The owner chose actual setup/recipe enhancement rather than Gallery-only
examples. In the current app, a setup is the UI presentation of a bundled,
versioned recipe. Before this follow-up, recipes declared base components and
generation defaults, but neither LoRA dependencies/default weights nor sample
prompts.
The owner wants models and default parameters to remain the recipe's core;
optional sample prompts should be shown on setup cards and open Create with
the setup selected, without generating automatically.

**Implemented after owner approval.** Recipes may declare up to eight `lora`
dependencies, each pinned to a Hugging Face revision and SHA-256, with a
`.safetensors` file and a finite `default_weight` in -2..2, plus up to four
sample prompts. CivitAI-pinned recipe sources are not supported. The bundled
examples are:

| Setup | Base | LoRA (pinned) | Default |
| --- | --- | --- | --- |
| SD 1.5 Stickers | SD 1.5 recipe checkpoint | `artificialguybr/stickers-redmond-1-5-version-stickers-lora-for-sd-1-5` @ `a44a1407`, SHA-256 `62e93990…`, license `other` | weight 1, prompts start with `Stickers, Sticker,` |
| SDXL Pixel Art | SDXL base recipe checkpoint | `nerijs/pixel-art-xl` @ `8bf4a4d9`, SHA-256 `4234637c…`, `creativeml-openrail-m` | weight 1, CFG 8, prompts start with `pixel art,` |

The line-art pair was not used: its creator recommends a different base
(Anything V4.5). Ignored app-path tests (`sd15_stickers_setup_applies_its_lora_through_the_app`,
`sdxl_pixel_art_setup_applies_its_lora_through_the_app`) generate the first
sample prompt at seed 42 with and without the setup's default LoRA. Mean
absolute pixel differences were 77.433 and 26.816; SD 1.5 took 14.5 s / 34.3 s
and SDXL 60.4 s / 172.2 s (baseline / LoRA) with about 5.1 GB and 8.2 GB
sampled peak footprint. Visual inspection shows a die-cut sticker outline and a
coarser pixel grid. The sheet is in `tmp/dms020-lora-setups/evidence/`. One
seed per setup does not establish quality or universal compatibility.
The owner confirmed both setups passed manual testing; individual steps were
not reported.

## Reproducing the pairwise comparison

Use the exact base/component files and verified adapter hashes above. The
recorded local adapter names are `sd15.safetensors`, `sdxl.safetensors`, and
`flux.safetensors` in the evidence directory's `models/` folder. Before
building, verify `target/native/ggml-src/.dms-patches` contains the ggml pin and
patch-set blob listed above. The CLI was built separately without changing the
submodule:

```bash
ROOT=tmp/dms020-lora-feasibility-20261106
cmake -S third_party/stable-diffusion.cpp -B "$ROOT/sdcli-build" \
  -DCMAKE_BUILD_TYPE=Release -DSD_METAL=ON -DSD_BUILD_EXAMPLES=ON \
  -DSD_WEBP=OFF -DSD_WEBM=OFF -DSD_BUILD_SHARED_LIBS=OFF \
  -DSD_BUILD_SHARED_GGML_LIB=OFF -DGGML_CCACHE=OFF \
  -DSD_GGML_SOURCE_DIR="$PWD/target/native/ggml-src"
cmake --build "$ROOT/sdcli-build" --target sd-cli --parallel 4
```

The following creates a new output directory and refuses to overwrite a
previous reproduction. It checks for at least 5 GiB free disk and at least 15%
system-wide free memory before each job; those snapshots do not monitor peak
pressure during a job.

```bash
(
set -eu
ROOT=tmp/dms020-lora-feasibility-20261106
RUN="$ROOT/reproduce"
mkdir "$RUN"
CLI="$ROOT/sdcli-build/bin/sd-cli"
COMMON=(--backend metal --auto-fit on --batched-cfg on --flash-attn on
  --rng cpu --lora-model-dir "$ROOT/models" --lora-apply-mode at_runtime
  --scheduler discrete -s 42 --disable-image-metadata)
for family in sd15 sdxl flux; do
  case "$family" in
    sd15)
      MODEL=(-m tmp/dms021-sd15.safetensors)
      PARAMS=(-W 512 -H 512 --steps 20 --cfg-scale 7 --sampling-method euler_a)
      PROMPT='sms landscape, evening sky over a quiet city, cinematic diary illustration'
      ;;
    sdxl)
      MODEL=(-m tmp/dms039/sd_xl_base_1.0.safetensors)
      PARAMS=(-W 768 -H 768 --steps 20 --cfg-scale 7 --sampling-method euler_a)
      PROMPT='A ceramic teapot on a wooden table beside a sunlit window, natural photograph'
      ;;
    flux)
      MODEL=(--diffusion-model tmp/dms040/flux1-schnell-q8_0.gguf
        --clip_l tmp/dms040/clip_l.safetensors --t5xxl tmp/dms040/t5xxl_fp16.safetensors
        --vae tmp/dms040/ae.safetensors)
      PARAMS=(-W 768 -H 768 --steps 4 --cfg-scale 1 --sampling-method euler)
      PROMPT='3dgen, intricate mechanical gear assembly on a metal plate, isolated on a white background'
      ;;
  esac
  for phase in baseline1 baseline2 lora; do
    df -Pk . | awk 'NR==2 { if ($4 < 5242880) exit 1 }'
    memory_pressure | awk '/System-wide memory free percentage/ {
      found=1; gsub(/%/, "", $NF); if ($NF < 15) exit 1
    } END { if (!found) exit 1 }'
    TEXT="$PROMPT"
    if [ "$phase" = lora ]; then TEXT="<lora:$family:1.0>$PROMPT"; fi
    /usr/bin/time -l "$CLI" "${MODEL[@]}" "${COMMON[@]}" "${PARAMS[@]}" \
      -p "$TEXT" -o "$RUN/$family-$phase.png" > "$RUN/$family-$phase.log" 2>&1
  done
done
)
```

Using the preinstalled Pillow 10.4.0, compare decoded RGB pixels, ignoring PNG
metadata. Inspect the logs for the reported applied tensors and any errors:

```bash
python3 - <<'PY'
from pathlib import Path
from PIL import Image, ImageChops, ImageStat

root = Path("tmp/dms020-lora-feasibility-20261106/reproduce")
for family, size in (("sd15", 512), ("sdxl", 768), ("flux", 768)):
    images = [Image.open(root / f"{family}-{phase}.png").convert("RGB")
              for phase in ("baseline1", "baseline2", "lora")]
    for image in images:
        stats = ImageStat.Stat(image.convert("L"))
        assert image.size == (size, size) and stats.mean[0] > 8 and stats.stddev[0] > 8
    diff = lambda a, b: sum(ImageStat.Stat(ImageChops.difference(a, b)).mean) / 3
    variation, effect = diff(images[0], images[1]), diff(images[0], images[2])
    print(f"{family}: baseline={variation:.6f}, effect={effect:.6f} RGB levels")
    assert effect >= 1 and effect >= 3 * variation
PY
```
