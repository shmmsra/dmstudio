# DMS-080 — Inference performance options

**Status**: Phase A measurements and Phase B (LoRA context reuse and
two-context residency) are complete; owner manual verification is pending.
Phase C options below are recommendations only and are not implemented.

## Setup

- M3 Max, 48 GB unified memory, macOS, Metal.
- stable-diffusion.cpp at the pinned `e41fbcf`, with the DMS-062 ggml
  `GROUP_NORM` patch, built as the upstream `sd-cli` from the same patched
  sources as the bridge.
- SD 1.5: `addc3ac9…` checkpoint, 512×512, 30 steps.
- SDXL: base 1.0 (`31e35c80…`), 1024×1024, 20 steps.
- Fixed prompt and seed. Flash attention on unless stated.
- Run-to-run noise is about ±15%: three identical SD 1.5 base runs sampled
  in 14.1, 15.0, and 18.8 s.

Times are seconds from `sd-cli` stage logs. "Image" compares visually with
the base image of the same family; mean absolute difference is per channel
on a 0–255 scale.

## Phase A results

### SD 1.5

| Variant                      | Load | Sampling | Decode | Total | Image                                   |
| ---------------------------- | ---: | -------: | -----: | ----: | --------------------------------------- |
| Base (median of 3)           | 1.03 |    14.99 |   2.49 | 17.73 | Reference                               |
| Weights `q8_0`               | 1.03 |    14.35 |   2.47 | 17.06 | Drift (difference 5.9); no real speedup |
| Weights `q4_0`               | 1.02 |    15.83 |   2.46 | 18.63 | Worse (difference 19.7); slower         |
| UCache threshold 0.1         | 1.01 |    20.01 |   2.45 | 22.69 | Skipped no steps; about 40% overhead    |
| UCache threshold 0.25        | 1.04 |    13.50 |   2.47 | 16.21 | Skipped 10/30; looks the same           |
| UCache threshold 0.5         | 1.01 |    11.57 |   2.42 | 14.23 | Skipped 13/30; looks the same           |
| Spectrum cache               | 1.03 |     6.98 |   2.41 |  9.63 | Washed out, haloes, phantom signature   |
| TAESD decoder                | 1.03 |    14.56 |   0.63 | 15.43 | Good                                    |
| Flash attention off          | 1.65 |    16.32 |   2.46 | 19.02 | Same; flash attention helps about 13%   |

### SDXL

| Variant               | Load | Sampling | Decode | Total | Image                            |
| --------------------- | ---: | -------: | -----: | ----: | -------------------------------- |
| Base                  | 5.27 |    58.63 |  10.44 | 70.67 | Reference                        |
| Base repeat           | 3.71 |    58.01 |   9.86 | 69.48 | Reference                        |
| UCache threshold 0.25 | 5.27 |    68.55 |  10.22 | 80.39 | Skipped no steps; slower         |
| Spectrum cache        | 5.06 |    34.04 |   9.37 | 45.01 | Visibly blurred                  |
| Weights `q8_0`        | 4.89 |    59.63 |   9.28 | 70.51 | No gain                          |
| TAESDXL decoder       | 3.67 |    57.33 |   1.63 | 60.58 | Small quality cost               |
| Flash attention off   | 2.28 |    56.93 |   9.70 | 67.66 | Identical (difference 0.0)       |

The contact sheets and logs are in the ignored `tmp/dms080/` directory and
are not committed.

### Findings

- **Quantization** does not speed up Metal sampling for these models and
  costs quality. Keep full-precision weights.
- **UCache** adds per-step overhead and only helps when it skips steps.
  The useful threshold depends on the model and step count; at SDXL's
  20 steps it skipped nothing.
- **Spectrum** gives the largest speedup but visibly degrades both models.
  It is not suitable as a default.
- **TAESD/TAESDXL** cut decode from about 2.5 to 0.6 s (SD 1.5) and from
  about 10 to 1.6 s (SDXL). This is the best quality-preserving win but
  changes final images.
- **Flash attention** helps SD 1.5 and is neutral on SDXL; keep it on.

## Phase B: context reuse

Before DMS-080, the worker rebuilt its context whenever the LoRA selection
or a weight changed, and kept only one model. See
[ADR-039](../decisions/0039-resident-context-reuse.md) for the policy.

The native test
`adapter_changes_reuse_one_resident_context_with_fresh_context_parity`
runs, in one worker: no LoRA, adapter A at 1.0 and 0.5, adapter B, A+B,
A again, and no LoRA again. Every context is created for runtime LoRAs, so
it created one context in total, including for the first LoRA after a job
without one. (An earlier revision created a plain context for jobs without
LoRAs, which forced one rebuild when the first LoRA was added.) Every repeated case and every fresh-worker comparison had a mean
absolute difference of 0.0. Adapter effects were 17–23, so the adapters
were applied.

The native test
`alternating_models_reuse_two_resident_contexts_with_fresh_context_parity`
runs SD 1.5, SDXL, SD 1.5, and SDXL in one worker at 512 px and 12 steps.
It created two contexts in total, and the memory gate allowed both (about
16–26 GB available out of 48 GB).

| Job      | First use (s) | Resident return (s) |
| -------- | ------------: | ------------------: |
| SD 1.5   |         14.25 |               10.43 |
| SDXL     |         19.13 |               12.74 |

Resident outputs matched the first run and a fresh worker exactly. Evidence
for both tests is written under the ignored `tmp/dms080-lora-residency/` and
`tmp/dms080-model-residency/` directories.

To reproduce, with the bridge built by `make native`:

```sh
C=~/Library/Application\ Support/com.dmstudio.desktop/components/sha256
DMS_SD_BRIDGE=$PWD/target/native/bin/libdmstudio-sdcpp-bridge.dylib \
DMS_SD_MODEL="$(ls "$C"/ad/addc3ac9*)" \
DMS_SDXL_MODEL="$(ls "$C"/31/31e35c80*)" \
cargo test -p dmstudio-inference-worker --test native_smoke -- --ignored \
  --nocapture alternating_models adapter_changes_reuse
```

## Phase C recommendations (not implemented)

1. **Fast preview decode**: offer TAESD/TAESDXL as an opt-in "fast decode"
   setting. It needs an extra pinned component, an ADR, Help text, and
   Gallery metadata recording which decoder made the image.
2. **UCache as an opt-in**: only with a per-family threshold that is shown
   to skip steps, and only after more seeds and prompts confirm quality.
3. **Do not adopt** weight quantization or Spectrum as defaults.
4. **Upstream pin bump**: re-measure after updating stable-diffusion.cpp,
   since upstream has continued Metal and cache work.
