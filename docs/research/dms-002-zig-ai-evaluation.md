# DMS-002 — zig-ai evaluation

**Checked**: 2026-10-25

**Status**: Complete; owner decision recorded 2026-10-26 in [ADR-003](../decisions/0003-independent-implementation-zig-ai-reference.md)

## Recommendation

Build DM Studio's resolver and application independently. Treat zig-ai as a useful feasibility reference, not a code or architecture base. Consider collaboration only after its maintainer clarifies licensing and contribution terms and confirms interest.

The owner selected independent implementation on 2026-10-26, with zig-ai available as inspiration/reference where useful. DMS-005 later selected Rust for the app core/worker and Tauri for the desktop shell (ADR-005), without adopting zig-ai's implementation.

## Owner trial and decision

The owner reported trying the macOS release on an Apple M3 Max. They described the interface as clean and performant, but a downloaded WAI SDXL Illustrious GGUF repeatedly produced "failed to load image model" when generation was attempted. The supplied terminal output establishes Metal initialization, not the underlying load failure. The exact model artifact, memory configuration, and inference-time backend logs are unknown; missing components, format/runtime incompatibility, and resource issues were not established as the cause.

This is a user-reported unsuccessful workflow, not evidence that every supported model fails. It reinforces the need to validate the complete download-to-generation path and surface actionable failures. It does not justify attributing low project visibility to poor reliability.

The owner directed DM Studio to proceed independently while taking inspiration/references from zig-ai where needed. See ADR-003 for the decision and its limits.

## Project fit

zig-ai is a Zig desktop proof of concept for local chat, image/video generation, and text-to-speech. Its README describes direct, in-process links to llama.cpp, stable-diffusion.cpp, and qwen3-tts.cpp, with each backend running on a worker thread. It has a Hugging Face downloader and a curated, code-level sidecar manifest for multi-file models.

| DMS-002 area | Evidence and fit for DM Studio |
|---|---|
| Capabilities | The repository describes image generation through stable-diffusion.cpp, including classic SD checkpoints and FLUX.1, plus video, chat, and TTS. This is useful feasibility evidence, but does not establish validated coverage for DM Studio's SD 1.5, SDXL, and FLUX.1 candidate set or supported hardware. |
| License | GitHub reports no detected license; its license endpoint returns 404, and the repository root has no `LICENSE` file. No permission to copy, modify, or redistribute zig-ai code can be inferred. This blocks code reuse and forking unless the owner grants permission or adds a suitable license. |
| Maintenance | The latest commit and push observed were on 2026-08-10; the latest versioned release observed was v0.4.0 on 2026-07-04. The repository was not archived and had no open issues when checked; those facts do not establish an ongoing maintenance commitment. |
| Platform fit | The README calls macOS on Apple Silicon/Metal the primary target. It describes Linux and Windows CI builds with CPU, Vulkan, and CUDA modules, and marks Windows experimental. This overlaps the project's platform-agnostic intent but does not provide the owner/tester-backed support matrix required by DMS-003. |
| Model resolution | `src/models.zig` classifies GGUF models using filename heuristics; `src/manifest.zig` contains curated sidecar entries. This is not the content-based, confidence/evidence-aware, safely abstaining resolver or independently governed data-only recipe format envisioned for DM Studio. The README's model browser also describes GGUF discovery, so coverage of DM Studio's supported import formats remains unverified. |
| Runtime integration | zig-ai links inference libraries into one application process and uses worker threads. That is materially different from the proposed sidecar-process isolation in the vision: a native backend crash is not isolated by a process boundary. Reuse would couple DM Studio to zig-ai's Zig UI, build system, and backend forks/submodules as well as its runtime choices. |

## Paths considered

| Path | Assessment |
|---|---|
| Contribute upstream | Potentially useful for shared fixes, but no contribution guide or license was found. Contact the maintainer first to clarify contribution terms, project direction, and whether resolver work is welcome. |
| Reuse code or fork | Not recommended. The absent license provides no basis to assume reuse or redistribution is permitted; a fork would also inherit the integration and maintenance coupling described above. Revisit only after explicit licensing permission. |
| Independent implementation | Recommended. DM Studio can use public, factual observations as research input while implementing its own resolver contract, recipe data, worker boundary, and tests. Keep runtime/library selection open for DMS-005 and DMS-021. |

## Implications for DMS-005

- Compare Zig and other viable stacks on their own merits; DMS-005 selected Rust for the app core/worker and Tauri for the desktop shell (ADR-005), without adopting zig-ai's implementation.
- Do not inherit zig-ai's UI, in-process inference design, source code, or curated manifest by default.
- Preserve the independently testable resolver boundary and evaluate crash isolation, backend pinning, and per-platform builds explicitly.
- Validate candidate-family and hardware coverage using the DMS-003 matrix and DMS-021 spike rather than treating zig-ai's README as compatibility evidence.
- If collaboration is pursued, first obtain explicit license and contribution terms and record the resulting architectural choice in an ADR.

## Unknowns / follow-up

- Whether the maintainer would welcome collaboration or provide a license that permits the intended reuse.
- Exact tested coverage of SD 1.5, SDXL, FLUX.1 variants and non-GGUF imports on DM Studio's eventual hardware matrix.
- Maintenance expectations, release cadence, and support commitments beyond the repository activity observed on the check date.
- Whether a narrow, non-code collaboration (for example, sharing compatibility findings) is acceptable to both projects.

These unknowns do not block the chosen independent path. Any future collaboration or code reuse would require a separate evaluation; the reference strategy does not authorize copying unlicensed code or assets.

## Sources

Primary sources, checked 2026-10-25:

- [zig-ai README](https://github.com/ddalcu/zig-ai/blob/main/README.md) — project status, architecture, platforms, build requirements, model browser, and APIs.
- [Repository metadata](https://api.github.com/repos/ddalcu/zig-ai) — archive status, detected license, repository dates, and activity counts.
- [Commit history](https://github.com/ddalcu/zig-ai/commits/main/) and [releases](https://github.com/ddalcu/zig-ai/releases) — latest observed commits and releases.
- [`src/models.zig`](https://github.com/ddalcu/zig-ai/blob/main/src/models.zig) and [`src/manifest.zig`](https://github.com/ddalcu/zig-ai/blob/main/src/manifest.zig) — filename-based model classification and curated sidecar manifest.
- [GitHub license endpoint](https://api.github.com/repos/ddalcu/zig-ai/license) — returned 404; the repository root also had no `LICENSE` file.
