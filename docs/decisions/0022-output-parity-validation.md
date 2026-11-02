# ADR-022: Fixed-Seed Output Parity Against ComfyUI References

**Date**: 2026-10-31
**Status**: Accepted
**Decider**: Shivam Mishra + Copilot (owner-approved DMS-028 plan and promotion, 2026-10-31)

## Context

DM Studio runs diffusion models on stable-diffusion.cpp rather than the PyTorch
implementations most tools use. A recipe whose verified defaults complete can
still produce worse images than the reference implementations because of an
engine bug, a mismatched scheduler, or a wrong default. NFR-4 requires each
recipe to be validated against a fixed-seed reference output (ComfyUI or
upstream) with a documented perceptual-similarity threshold, and the recipe
format already requires `validation.reference_generation` before a recipe may
be `stable`. Same-seed images from two implementations are only comparable when
both start from the same noise: the app used stable-diffusion.cpp's default
`CUDA_RNG` (a Philox imitation of PyTorch CUDA noise), while ComfyUI draws its
initial noise from a seeded PyTorch CPU generator.

## Decision

1. **Torch-CPU-compatible noise in the app.** The bridge creates contexts with
   `rng_type = CPU_RNG`, stable-diffusion.cpp's MT19937 imitation of
   `torch.randn` on the CPU. A seed therefore yields the same initial latent
   noise as ComfyUI. Ancestral samplers keep drawing per-step noise from the
   same generator (the runtime shares one generator for both purposes).
2. **ComfyUI references, generated offline.** `scripts/parity/generate_references.py`
   runs with ComfyUI's own Python, imports ComfyUI as a library (no server or
   UI), verifies the checkpoint SHA-256, and renders each case in fp32. Its
   ancestral noise sampler continues the initial-noise CPU generator, mirroring
   the runtime. The script records the ComfyUI version and commit, torch
   version, device, precision, noise method, and platform. DM Studio itself
   stays Python-free; the script is developer tooling only.
3. **Committed evidence.** Each recipe's evidence lives in
   `recipes/parity/<recipe-id>/`: `manifest.json` (cases, reference provenance,
   image SHA-256 digests, and the acceptance record) and the reference PNGs.
   The SD 1.5 set is six cases (about 2.4 MB): the recipe defaults on three
   prompts plus a tall 512×768 image, deterministic `euler`, and `dpmpp2m` +
   `karras` with a negative prompt.
4. **Metric: SSIM.** Mean structural similarity of BT.601 luma with an 11×11
   Gaussian window (σ 1.5, K1 0.01, K2 0.03, valid region), implemented in
   `dmstudio-resolver` with no new dependency.
5. **Threshold 0.90, from calibration.** On the macOS Metal baseline, matched
   pairs scored 0.958–0.999 and the same cases with seed + 1 scored
   0.23–0.83. ComfyUI on MPS reproduced its references bit for bit and the app
   reproduced its scores exactly across runs. 0.90 separates the two groups
   with a margin on both sides.
6. **Stable gate.** `check_stable_parity` accepts a stable recipe only with an
   acceptance record for its exact revision, one of its runtime versions, its
   pinned checkpoint, a case that uses its generation defaults, and every score
   at or above the threshold. A `make check` test applies it to every bundled
   stable recipe and verifies the committed reference image digests.
7. **Automated regeneration where hardware exists.** The ignored native test
   `apps/inference-worker/tests/parity.rs` regenerates every case through the
   real worker, scores it, runs a wrong-seed control per case, writes
   `tmp/dms028-parity/report.json`, and fails if any case falls below the
   threshold or any control reaches it.
8. **Deterministic attention policy (DMS-052, 2026-11-02).** The bridge
   requests flash attention `on` for every load instead of timing a noisy
   load-time `auto` probe. The runtime may still fall back for unsupported
   kernels. A developer may set `DMS_FLASH_ATTN=off` before launch for
   troubleshooting; it is not a Settings control. On and off can produce
   different fixed-seed pixels, and the override is not recorded in PNG
   metadata. Identical results are not promised across runtime builds,
   backends, or hardware. The execution policy identifies the selected mode,
   so old measured fit profiles remain unmatched rather than being presented
   as newly measured evidence.

## Rationale

Matching the noise is what makes a pixel-level comparison meaningful; without
it, correct images from both engines look unrelated. Switching the app to the
CPU generator needs only plain PyTorch on the reference side and makes DM
Studio seeds reproduce ComfyUI seeds, which users can verify themselves. SSIM is
a standard, deterministic, dependency-free formula; with matched noise it
separates correct output from different output clearly. Committing small
references makes the regression check reproducible without ComfyUI installed.

## Alternatives rejected

- **Keep `CUDA_RNG` and inject Philox noise into ComfyUI**: requires porting
  the Philox generator into the reference script; the runtime's implementation
  is itself a port of AUTOMATIC1111's AGPL-licensed code, and it changes no
  user-visible behavior.
- **Distribution-level comparison (for example CLIP score) without matched
  noise**: cannot detect subtle engine regressions and needs a model.
- **LPIPS**: closer to human judgement but needs a neural network and Python or
  an ONNX runtime; SSIM was decisive at calibration.
- **ComfyUI's HTTP API**: workflows cannot supply the continuing ancestral
  noise generator; library use can.
- **Storing references outside the repository**: the gate and native test would
  depend on artifacts a fresh clone lacks.

## Consequences

- SD 1.5 recipe revision 3 is `stable`.
- The same seed now produces a different image than it did before this change.
  Gallery re-run of earlier images still works and already explains the changed
  bridge build (ADR-021); the result will not match the original.
- DMS-052 can also change fixed-seed output from a pre-DMS-052 runtime or an
  `off` run. Re-run uses the currently selected attention policy; it cannot
  reconstruct an unrecorded developer override.
- Bundled bridge rebuilds change the bridge digest but not the acceptance
  record; rerun the native parity test after runtime or bridge changes.
  Replacing the recipe's runtime version requires a new acceptance record.
- Reference generation and the native check run on macOS Metal only so far;
  Windows CUDA parity is pending human verification.
- SDXL and FLUX.1 need their own cases and calibration before becoming stable.
