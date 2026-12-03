# DM Studio — Requirements

> What this project must do, broken into phases. Use this to plan; use `docs/issues.md` to track individual tickets.
> Tick items as complete. Add new items as scope emerges.

---

## Phase 0 — Bootstrap (✅ done 2026-10-25)

- [x] Agent-config layer in place (CLAUDE.md, AGENTS.md, GEMINI.md, .cursor/rules/dm-studio.mdc)
- [x] `docs/agents/` triad written (OVERVIEW, CONVENTIONS, STATUS)
- [x] `CONTRIBUTING.md` defines the plan/test/commit workflow
- [x] `docs/issues.md` ticket tracker initialised
- [x] `docs/decisions/` ADR archive seeded with ADR-001
- [x] Language-neutral whitespace gate (`make check`) wired up; product tests await stack selection
- [x] CI workflow invokes the local gate
- [x] `docs/manual-testing.md` runbook initialised

---

## Proposed product milestones

> Proposed sequence derived from [`dmstudio-product-vision.md`](dmstudio-product-vision.md), not a schedule. The first-release product boundary is owner-approved in DMS-001 (vision §5.5), the initial platform/hardware matrix is recorded in DMS-003 (vision §5.5), and the stack is selected in DMS-005/ADR-005. Track execution detail and acceptance criteria in [`issues.md`](issues.md).
> Phase numbers here are canonical across this file, the vision's §10, and the issue tracker.

**Approved first-release boundary (DMS-001, 2026-10-25; amended by DMS-020, 2026-11-06)**: Serve a technically curious desktop user who does not want Python setup or manual component assembly. Discover through Hugging Face or import a supported local image model, inspect dependencies and hardware fit, download required files, and generate a repeatable image. Initial candidate families are **SD 1.5, SDXL, and FLUX.1**, subject to runtime, variant, and hardware validation; this is not blanket checkpoint support. Include optional local and CivitAI SafeTensors LoRAs, with evidence limited to the recorded macOS combinations and no separately reported complete desktop walkthrough. GGUF adapters remain deferred. Video, bundled LLM/chat, MCP, training, arbitrary node graphs, and broad plugin systems were excluded from the original boundary. **Owner amendment (2026-11-12)**: add opt-in, app-hosted MCP access for compatible local chat clients (DMS-018/DMS-031); this does not add bundled chat, an OpenAI-compatible API, or headless hosting, which remain out of scope/deferred. The original CivitAI checkpoint-catalog timing remains unchanged; the LoRA-specific path is included by the DMS-020 amendment. This scope decision does not select a stack, zig-ai strategy, hardware matrix, or success threshold; ADR-002 remains the platform direction.

### Phase 1 — Decisions and feasibility

- [x] Confirm the first-release product boundary, initial image architectures, and LoRA scope (DMS-001; 1cdfb72)
- [x] Evaluate zig-ai reuse/collaboration versus independent implementation (DMS-002; independent implementation with zig-ai as a reference approved 2026-10-26, ADR-003)
- [x] Confirm the initial platform and hardware test matrix: macOS Apple M3 Max/48 GB, plus non-blocking Windows RTX A1000/4 GB; other Apple Silicon best-effort, Intel Macs and Linux out of scope until tested (DMS-003; ADR-004)
- [x] Reconcile resolver and hardware-fit success thresholds (DMS-004; vision §§9, 10, 13)
- [x] Confirm the project name, licence, support policy, and security reporting (DMS-023; retained DM Studio and MIT, documented best-effort support and private vulnerability reporting when enabled; no domain, backup-maintainer, or SLA commitment)
- [x] Validate a native stable-diffusion.cpp worker spike, including CLI vs FFI integration (DMS-021; c047f71; macOS/Windows and MLX smoke images owner-accepted; Linux owner-deferred. MLX remains experimental, necessity unproven. Agent-defined resident SDXL 1024x1024/20-step goal: median ≤30 s, unverified; matched benchmarking carried to DMS-005 if needed.)
- [x] Select the Rust core, Tauri v2 shell, isolated stable-diffusion.cpp worker, and first-run pinned backend-artifact distribution (DMS-005; ADR-005)
- [x] Set up the product toolchain, test runner, and CI gate (DMS-022; owner smoke passed 2026-10-27; ADR-006 and ADR-007)
- [x] Define the resolver contract and establish the first detection fixture corpus and baseline (DMS-006; implementation and owner manual verification passed; [contract](resolver-contract.md), [baseline](research/dms-006-resolver-baseline.md))

### Phase 2 — Resolver, hardware, and UI foundation

- [x] Replace OS keychain catalog-key storage with SQLite in the existing per-user app-data registry, explicit local-storage disclosure, restrictive access, and owner-approved key re-entry after upgrade (DMS-068; [ADR-030](decisions/0030-local-catalog-credentials.md); `make check` and owner native macOS walkthrough passed 2026-11-05; Windows/Linux pending).

- [x] Searchable offline plain-language Help with six chapter entries and concept subsections in a reading pane for model families, files, inference parameters, and hardware tradeoffs (DMS-054; `c6ec9c5`; owner manual verification passed on native macOS 2026-11-02; Windows/Linux pending).
- [x] Privacy-filtered, rotating local runtime/UI and performance diagnostics with visible log location (DMS-060; `c6ec9c5`; owner manual verification passed on native macOS 2026-11-02; Windows/Linux pending).

- [x] Group desktop source under `apps/desktop/` and document application/crate/spike placement and naming conventions (DMS-034; 6a59f44; automated checks and owner desktop smoke passed 2026-10-27)
- [x] Specify and validate the versioned, data-only recipe contract (DMS-007; de5b859; owner manual verification passed)
- [x] Build the basic desktop shell and IPC contract (DMS-008; implementation, automated checks, and owner manual verification passed; `332f310`)
- [x] Implement the worker supervisor, protocol, and backend selection (DMS-024; `0918674`; native macOS Metal and Windows CUDA smoke tests and owner desktop verification passed; signed artifact distribution deferred to DMS-030)
- [x] Synchronize worker crash diagnostics with bounded stderr collection while preserving progress, retry, cancellation, and timeouts (DMS-047; `ca03daa`; automated checks and owner native verification passed on macOS; owner reported all CI checks passed)
- [x] Implement content-based detection with confidence/evidence, safe abstention, and hardened parsers (DMS-009; e929323; bounded post-fix artifact evaluation passed D1 3/3 and D2 4/4 with zero confident false positives; stable-only hardening replacement owner-approved; owner Windows verification and native macOS revalidation passed 2026-10-28; no population-accuracy claim)
- [x] Measure conservative fit estimates and offload tiers for the initial support matrix (DMS-010 closed 2026-10-29 on the release-blocking macOS baseline; Windows CUDA fit activation split to DMS-035 and remains open. Scoped macOS baseline complete: 7 GiB shared budget, 0/60 observed rated OOMs, owner desktop checks passed. Windows WDDM-only and fresh CUPTI-attributed studies each passed 36/36 unrated jobs. Owner-approved 3.75 GiB GPU / 9 GiB system candidate was frozen and independently evaluated on 2026-10-29: 12 cold Fits jobs completed with zero OOMs, but 48 resident slots were Unknown/ineligible because raw free VRAM was below the full budget. The required 60-job denominator failed; no activation. Resident admission/headroom policy, new full evaluation, and owner review remain open. No additional offload benefit; Windows remains Unknown in the product.)
- [x] Audit UI/UX, compare desktop competitors including StabilityMatrix, approve the experience/design direction, and redesign the existing shell with a reusable accessible design foundation before DMS-013, DMS-026, and DMS-027 feature UI work (DMS-036; list/detail navigation, independent file-review disclosure, and model-specific fit evidence are implemented; owner passed the full native review and accepted the redesign on 2026-10-29)
- [x] Polish the desktop shell: remove redundant page headers, center the macOS window title, use the tilted "D" app icon, open maximized with a 960×640 minimum, and add a persisted Light/Dark/System theme choice in a reorganized Settings (DMS-046; ADR-024; owner approved on native macOS 2026-11-01; Windows/Linux pending)
- [ ] Add a debug-only, token-protected HTTP/WebSocket bridge so browser-based agent tooling can exercise the real Rust core during development; release builds keep Tauri IPC only (DMS-037; P3, deferred)

### Phase 3 — Curated image workflow

- [ ] Investigate the remaining SD 1.5 generation-speed gap (DMS-062):
      [native worker and ComfyUI API measurements](research/dms-062-generation-speed.md)
      localize most of the measured inference difference to sampling; paired
      cold-load components are measured with documented limits. Owner verification
      passed on 2026-11-03. A local Metal `GROUP_NORM` patch enables batched CFG
      (about 6 s faster sampling, identical images); owner verification pending.
- [x] Request deterministic flash attention without a Settings toggle, keep
      measured fit bound to the actual execution policy, and validate fixed-seed
      Metal output (DMS-052; `43920a1`; owner approved on macOS 2026-11-02;
      Windows CUDA validation pending).
- [x] Preserve generation-queue observer event order under concurrent
      scheduling and prevent stale desktop job snapshots (DMS-061; `make check`
      passed with 313 Rust and 143 UI tests; owner native macOS walkthrough passed
      2026-11-02; Windows/Linux pending).
- [x] Open available setup Required files in My models and offer an explicit
      warning before a Gallery re-run uses the first ready replacement (DMS-061;
      [ADR-028](decisions/0028-gallery-rerun-fallback.md); owner native macOS
      walkthrough passed 2026-11-02; Windows/Linux pending).
- [x] Clearly distinguish saved catalog credentials and require explicit replacement before editing (DMS-055; `c6ec9c5`; owner manual verification passed on native macOS 2026-11-02; Windows/Linux pending).
- [x] Source-based potentially-NSFW PNG labels, refreshed source evidence for older outputs, and persistent image-level mark/unmark controls in Create and Gallery; default thumbnail blurring and a separate persisted preference; unmarked/unrated never means assessed safe (DMS-056; `c6ec9c5`; owner manual verification passed on native macOS 2026-11-02; Windows/Linux pending).
- [x] Preserve gallery thumbnail aspect ratio within square cards (DMS-057; `c6ec9c5`; owner manual verification passed on native macOS 2026-11-02; Windows/Linux pending).
- [ ] Preserve edited Create parameters when changing models; the dropdown now retains edits and flags incompatible controls, while explicit Models-tab launch actions remain to be addressed (DMS-066).
- [ ] Persist generation job/session history in local SQLite across app restarts, with interrupted-job recovery and existing Gallery/re-run integration (DMS-070).
- [ ] Allow changing the local storage location through Settings with an approved data scope, verified migration, and interruption/failure recovery (DMS-071; complements DMS-045 space visibility).
- [x] Gallery NSFW/model filters and date/model/NSFW sorting with explicit directions before pagination; SQLite filename/metadata inventory with one-time import, journaled app-managed updates, and explicit folder sync. Never store image bytes or remove embedded PNG metadata (DMS-067; `a141551`; implemented per [ADR-032](decisions/0032-sqlite-gallery-index.md), owner approved native macOS behavior and final toolbar correction 2026-11-06; Windows/Linux pending; replaces collapsed NSFW sections).
- [ ] Keep Gallery navigation independent of image loading: native bounded thumbnails loaded and retained within two Gallery scroll-pane heights above and below the visible area (pane-root observer, updated on pane/window resize), at most three concurrent image requests, per-image loading/errors through decoding, full originals only for details, and release image URLs/queued work beyond the buffer or while hidden. Owner confirmed improved performance and corrected buffered back-scrolling on native macOS; other follow-up runbook checks were not separately confirmed.
- [x] Show sanitized rich catalog descriptions with automatic HTTPS images, reveal descriptions/errors and files together, and retain compact name/creator/family/source results (DMS-058; `c6ec9c5`; owner manual verification passed on native macOS 2026-11-02; Windows/Linux pending).
- [x] Check only selected catalog files with incremental progress and stale-result protection (DMS-059; `c6ec9c5`; owner manual verification passed on native macOS 2026-11-02; Windows/Linux pending).

- [x] Implement the model registry, app data layout, and OS credential storage (DMS-025; full project gate and owner native macOS credential-store, desktop, and SQLite verification passed 2026-10-29)
- [x] Implement resumable, integrity-aware downloads and deduplicated component storage (DMS-011; full project gate and owner native macOS verification passed 2026-10-29)
- [x] Resolve and fetch required components from recipes (DMS-012; bundled pinned SD 1.5 recipe; owner native verification passed)
- [x] Support local model import and Hugging Face discovery through the shared resolver path, using one provider-neutral search surface with adjacent model details and secondary local import (DMS-013; Hugging Face is the only connected source, CivitAI remains DMS-016; automated checks pass; owner closed 2026-10-30 as acceptable for now, with UI follow-up in DMS-038; see the [DMS-013 manual test](manual-testing.md#dms-013-local-import-and-hugging-face-discovery))
- [x] Implement catalog credential management in Settings, compact multi-select file rows with confirmed sequential downloads/retry, and source-platform browser links (DMS-013 follow-up; closed with DMS-013)
- [x] Expose downloaded/imported files and their actual paths outside import controls, support system-file-manager reveal, mark present checksum-matched files as local across restarts, and reuse verified stored bytes on repeat download requests (DMS-013 completion fix)
- [x] Surface active/interrupted partials and support confirmed partial cancellation/deletion and managed-file deletion with affected-setup review; unregister originals without deleting their bytes and recover interrupted managed removals (DMS-013 lifecycle fix)
- [x] Decouple downloads from discovery with a persistent backend queue and unified My models library, with native import pickers and on-demand header-only pre-download compatibility checks (DMS-038; owner native manual tests passed 2026-10-30; see [ADR-016](decisions/0016-download-queue-and-header-checks.md) and the [DMS-038 manual test](manual-testing.md#dms-038-persistent-download-queue-and-my-models))
- [x] Build the text-to-image screen and job queue (DMS-026; implemented with recipe-bounded defaults, presets, advanced overrides, single-active queue, cancellation, previews, and actionable worker errors per [ADR-017](decisions/0017-generation-queue-and-previews.md); owner generated images natively and closed it 2026-10-30 — see the [DMS-026 manual test](manual-testing.md#dms-026-text-to-image-generation-and-job-queue))
- [x] Save outputs with reproducibility metadata and support re-runs (DMS-027; implemented per [ADR-021](decisions/0021-generation-metadata-and-gallery.md) — embedded `dmstudio` metadata and A1111 `parameters` chunks, Create pre-fill, and confirmed deletion. The original checksum-only blocking policy is amended by ADR-028; DMS-067/ADR-032 replaces file-scanned listings with a SQLite index while retaining PNG metadata. Complete 2026-10-31; owner reviewed natively — see the [DMS-027 manual test](manual-testing.md#dms-027-gallery-embedded-metadata-and-re-run). The DMS-048 selected-image refresh fix passed owner native Windows verification and is complete in `e97884d`.)
- [x] Generate with any confidently recognized, complete single-file checkpoint using per-family defaults (DMS-043; SD 1.5 family defaults per [ADR-020](decisions/0020-model-family-settings-cards.md); SDXL family defaults added by DMS-039. Complete 2026-10-31; owner reviewed natively.)
- [ ] Add first-class MOSS-Image, Krea 2, original Qwen-Image, and Qwen-Image 2.1 workflows, matching compatible local components and offering confirmed downloads for missing ones (DMS-085; experimental text-to-image, MOSS Base/SFT LoRAs, and Qwen 2.1 Base/Turbo strengthless reference edits have bounded native desktop-core evidence; the owner confirmed the reference-edit walkthrough, while the MOSS LoRA walkthrough, full editing workflows, parity and broader owner walkthrough remain pending; original release boundary unchanged).
- [x] Delete all of a setup's local files from its Required files section after a reviewed confirmation: exclusive files are deleted, shared files only when explicitly selected, original-location imports only unlisted; blocked during downloads (DMS-085 follow-up; owner walkthrough passed 2026-12-01).
- [x] Load complete model-recommended generation defaults on every Models Create with this model/file action, including repeat selection of the same model; preserve prompt, seed and source inputs with compatibility checks, ordinary dropdown edits and Gallery/history restoration (DMS-085 follow-up; owner walkthrough passed 2026-12-01).
- [ ] Show a read-only view of setup and family settings and their provenance (DMS-044)
- [x] Make reusable named setups a generation choice: create/clone/customize compatible file stacks and LoRAs, save defaults and quick-test prompts, and reuse existing bundled choices across supported families. Manage setups in Models' preview headers with confirmed Clone/Delete actions; Create remains focused on selection and generation. The owner closed DMS-086 on the implemented scope (`4f6adae`); detailed native walkthrough results were not reported. Remaining DMS-044, DMS-049, DMS-050, DMS-066 and DMS-085 scope stays open.
- [ ] Establish broader comparative quality/performance curation evidence for bundled setups per supported family. Existing SD 1.5, SDXL and FLUX.1 choices and their bounded evidence remain; this was not required for owner-approved DMS-086 closure. DMS-085 addresses new families separately.
- [x] Replace the LoRA-only search mode with OR multi-select model/component categories, including VAE, text encoder and diffusion discovery where supported; use a compact dropdown with Clear and explicit keyboard/outside dismissal, expose provider coverage through an accessible info icon and keep discovery separate from compatibility (DMS-086; owner accepted closure without a detailed native walkthrough).
- [x] Use app-wide, bottom-center completion toasts instead of page-shifting success blocks: manual Close, six-second auto-dismiss paused on hover/focus, bounded stack and cross-tab/dialog visibility. Keep blockers, readiness and compatibility warnings inline. Setup descriptions need no visible heading; custom defaults/LoRA restoration belongs in Create's existing Advanced reset, not a duplicate button (DMS-086 / ADR-041; owner accepted closure without detailed walkthrough results).
- [ ] Show free disk space before downloads, in Settings → Storage, and as a low-space indicator (DMS-045)
- [x] Add an experimental SDXL single-checkpoint setup that generates (DMS-039; SDXL base 1.0 setup and SDXL family card revision 2 with verified 1024×1024 defaults, SDXL presets, and a 768×768 draft preset, so recognized SDXL checkpoints also generate. Native Metal app-path test passed 2026-11-01; Windows CUDA text-to-image desktop-core test passed 2026-11-15, native UI pending.)
- [x] Support multi-file setups and add an experimental FLUX.1 setup (DMS-040; role-specific components through the protocol, bridge, readiness, metadata, and re-run per [ADR-025](decisions/0025-multi-file-model-components.md); FLUX.1 schnell Q8_0 setup with fixed guidance and FLUX.1 family card revision 2 presets. Native Metal app-path test and owner desktop test passed 2026-11-01; Windows CUDA text-to-image desktop-core test passed 2026-11-15, native UI pending. Speed follow-up DMS-051.)
- [x] Move the pinned runtime source and native bridge dev build out of `tmp/` with automatic debug discovery (DMS-041; a `third_party/stable-diffusion.cpp` submodule and `make native` into `target/native/` per [ADR-019](decisions/0019-native-runtime-submodule-and-dev-build.md). Complete 2026-10-31; owner native macOS test and agent-driven RTX A1000 Windows CUDA checks passed.)
- [x] Show size-based advisory fit estimates for every model; make measured profiles optional and drop the measured OOM-rate release gate (DMS-042; ADR-018. Complete 2026-10-31; owner native test passed.)
- [x] Validate recipes against fixed-seed reference outputs (DMS-028; SSIM against ComfyUI references per [ADR-022](decisions/0022-output-parity-validation.md). SD 1.5 recipe revision 3 is stable; macOS Metal verified, Windows CUDA desktop-core parity passed 2026-11-15.)
- [x] Implement minimum recipe-index trust and rollback, or gate remote recipe updates (DMS-029; bundled option per [ADR-023](decisions/0023-bundled-recipes-and-recipe-lock.md): recipes are compiled in and pinned by `recipes/index.lock.json`, remote updates and recipe import are gated until DMS-019 — see the [DMS-029 manual test](manual-testing.md#dms-029-bundled-recipe-lock))
- [ ] Package, release, and update the desktop app (DMS-030; implementation in progress per [ADR-029](decisions/0029-bundled-runtime-and-unsigned-github-releases.md): `VERSION`-driven tags, GitHub Releases for macOS arm64 and Windows x64 CUDA, bundled runtime, one-line install scripts, unsigned. First release run and owner verification pending)
- [x] Deliver and validate the end-to-end desktop image-generation workflow (DMS-014; app-path parity passed on macOS Metal for the owner and the agent; closed 2026-11-01 on that result, new-user walkthrough not run — see the [DMS-014 manual test](manual-testing.md#dms-014-first-image-workflow-end-to-end))
- [ ] Let an imported copy of a setup's pinned file satisfy the setup (DMS-049)
- [ ] Complete first-release reliability, support-boundary, and distribution gates (DMS-015)

### Phase 4 — Catalog expansion

- [x] Group known local downloads by source model page independently of bookmarks; show files first across shared catalog/setup details, expandable local actions, exact-file transfer progress and retry/cancel, and header link-out icons (DMS-078; owner confirmed the native macOS walkthrough; Windows/Linux pending).

- [x] Add local SQLite-backed model-page/setup bookmarks with synchronized stars, automatic bookmarks after file downloads, Downloaded badges, persistent manual unstar choices, and offline browsing (DMS-069; [ADR-031](decisions/0031-local-model-bookmarks.md); applicable owner native macOS walkthrough steps passed 2026-11-05; Windows/Linux pending).
- [ ] Add combined model filtering/sorting and genuine semantic search with approved data/resource scope and measurable relevance evaluation (DMS-072).
- [ ] Add Featured, Recents, and Recommended model sub-tabs with explicit provenance, approved recommendation/recency semantics, and private local activity storage (DMS-073).

- [x] Show bounded CivitAI version examples above Files in a continuous horizontal strip and share an accessible image/info/re-run dialog with top-left zoom actions in Create and Gallery (DMS-065; portrait/landscape containment, X close control, background scroll lock, explicit optional-metadata warnings, lossless source seeds, exact-model-first/first-ready fallback with individual parameter mapping and notices, retained no-model prefills, and image-level rating behavior). Create uses independently scrollable left history, center bounded preview, right controls with a fixed Generate footer, three shape presets plus custom dimensions, and collapsed preparation Notes. View larger is available only after completion; pinned + New Session resets the form and selected result while preserving history and running jobs. Owner confirmed the native walkthrough passed on 2026-11-05.
- [x] Restore Create parameters when selecting session history, reuse Gallery re-run checks for completed outputs, disclose fallback models/settings, and show the actual Gallery/CivitAI re-run source as a visual reference until replaced or reset (DMS-065 follow-up; owner native verification passed 2026-11-05).

- [x] Add CivitAI only with default-safe content behavior, access handling, and separately measured coverage (DMS-016; implemented 2026-11-01 per [ADR-026](decisions/0026-civitai-catalog-integration.md): checkpoint search merged with Hugging Face, mature models hidden by default, API key storage later changed to local SQLite by DMS-068/ADR-030, pinned and checksum-verified downloads, and measured coverage in the [DMS-016 manual test](manual-testing.md#dms-016-civitai-search-and-downloads); `make check` passes; owner native check 2026-11-02 "mostly seems fine")

### Phase 5 — Video

- [ ] Add video recipes and long-job UX only after the image resolution and hardware-fit gates pass (DMS-017)

### Phase 6 — Local integrations

- [ ] Add an opt-in, authenticated MCP Streamable HTTP endpoint owned by the running desktop app (DMS-018)
- [ ] Expose the supported model, download, generation/editing, job, and Gallery workflows to chat clients through MCP (DMS-031)
- [ ] Add the OpenAI-compatible API and headless hosting as separate deferred work (DMS-079)
- [ ] Add optional prompt enhancement through an external OpenAI-compatible endpoint (DMS-032)
- [ ] Add opt-in import from the LM Studio model directory (DMS-033)

### Phase 7 — Resolver ecosystem and expansion

- [ ] Publish and govern the independent resolver/recipe ecosystem, with an external adoption proof point (DMS-019)
- [x] Implement local and CivitAI SafeTensors LoRAs with up to eight individually weighted adapters (`-2.0` to `2.0`, default `1.0`), known-mismatch blocking, explicit unknown-compatibility confirmation, and source-bound replacement/removal for missing or changed adapters on re-run without an extra change-confirmation checkbox (DMS-020; GGUF adapters deferred). The owner accepted the bounded macOS M3 Max/Metal evidence, included the feature in the first-release boundary, and closed the ticket without a separately reported complete desktop walkthrough; see the [tested matrix and evidence limits](research/dms-020-lora-feasibility.md) and [ADR-033](decisions/0033-lora-integration.md).
- [x] Investigate upstream Vulkan GPU inference on native Windows and compare against CUDA (DMS-074; [research report](research/dms-074-windows-vulkan.md), [manual runbook](manual-testing.md#dms-074-windows-vulkan-feasibility-spike)). NVIDIA RTX A1000 and Intel Iris Xe SD 1.5 runs succeeded; AMD was unavailable. Disk-cold model loading and per-operator CPU fallback remain unverified. No product backend/support change; a separate integration evaluation requires owner approval.
- [x] Add image-to-image generation for standard SD 1.5, SDXL, and FLUX.1 on macOS/Metal, with an opaque PNG, JPEG/JPG, or BMP, adjustable strength, and optional selected or setup-default LoRAs. JPEG/BMP normalize to retained PNGs; existing PNG identity is unchanged, with 64 MiB encoded and 16 Mi pixel limits ([ADR-036](decisions/0036-reference-image-formats.md)). Gallery records and restores both inputs; re-runs retain missing inputs visibly and block Generate until corrected or explicitly removed. Representative native app-path tests pass for each family and one adapter, with no blanket compatibility guarantee; the owner closed DMS-063 after checking SD 1.5 and SDXL combinations, while individual FLUX and format steps were not separately reported ([ADR-035](decisions/0035-lora-image-to-image.md)).
- [x] Add mask-based inpainting on the shared image-to-image foundation for ready standard SD 1.5/SDXL checkpoints and complete FLUX.1 configurations on Apple silicon macOS/Metal, with ready 9-channel SD 1.5/SDXL dedicated checkpoints as inpainting only, modal draft editing, a selectable around-mask or whole-image area (around mask generates a native-resolution context box and keeps the source size), visible output crop and crop/resizing preflight, output-keyed saved-mask readiness, precise region recovery, approximate preview and low-strength guidance, composited step previews, Inside/Across feathering, a Fill from surroundings option for object removal, retained inputs, fail-closed re-runs, and Re-run from this image actions for Gallery and CivitAI example images. Compact source controls, workflow-aware download summaries and the owner-approved experimental SDXL Inpainting 0.1 recipe are implemented; setup header inspection enforces inpainting-only readiness without changing ordinary family gates or strength defaults. Around-mask ignores hidden retained dimensions while Whole image preserves and validates them; the Around-mask memory estimate uses model defaults. The owner accepted closure after native use and focused walkthroughs; the full desktop walkthrough was not separately confirmed ([ADR-037](decisions/0037-mask-based-inpainting.md); DMS-064).
- [x] Add LoRA support to the DMS-064 inpainting workflow: selected and setup-default adapters, explicit empty selections, retained source/mask/adapter metadata and fail-closed re-runs are implemented. Five representative macOS/Metal desktop-core combinations passed, including dedicated SD 1.5 and SDXL checkpoints; other pairs are not individually validated. The owner tried masked LoRA generation and accepted closure without separately confirming the full desktop walkthrough ([ADR-037](decisions/0037-mask-based-inpainting.md), [evidence](research/dms-064-inpainting-feasibility.md#loras-with-inpainting-2026-11-10)).
