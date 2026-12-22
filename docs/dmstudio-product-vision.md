# dmstudio — Diffusion Model Studio

**Status:** Draft v0.4; first-release product boundary approved in DMS-001 · **Date:** 2026-10-25 · **Owner:** Shivam

**Amendment (2026-10-31, DMS-042):** Hardware fit is now an advisory size-based estimate shown for every model, with exact measured profiles as optional evidence; the measured OOM-rate release gate is removed ([ADR-018](decisions/0018-advisory-fit-estimates.md)).

**Changes in v0.4:** Replaced the Windows/Linux NVIDIA-first proposal with a platform-agnostic design and macOS on Apple Silicon as the first tested target ([ADR-002](decisions/0002-platform-agnostic-macos-first.md)). Hardware fit now covers unified memory.

**Changes in v0.3:** Added a proposed initial product boundary, maintainer/sustainability model, and strategic LM Studio approach. Made the resolver library a core architectural decision; specified recipe lifecycle, trust, and distribution; expanded architecture detection into research gates and phase sub-phases; clarified supported-model claims, requirements phasing, and success metrics.

**Changes in v0.2:** Added §5 Gap analysis (12 products researched, capability matrix, per-product profiles, table-stakes vs unmet, implications). Rewrote §4 Landscape with sourced findings; corrected v0.1 claims about Amuse (partly Python), KoboldCpp (now has Wan 2.2 video and an MCP server), and added zig-ai and LocalAI. Renumbered later sections.

> A native, Python-free desktop app for discovering, downloading, and running local image and video generation models — the LM Studio experience for diffusion models.

---

## 1. Problem

Local LLMs have a solved end-user experience: LM Studio (and Ollama) let a user search Hugging Face, see which quantizations fit their hardware, download with one click, and chat — no Python, no environment setup.

Local image and video generation has no equivalent:

- **ComfyUI / ComfyUI Desktop** is powerful but node-graph-first. Models are obtained via templates or the curated Manager list; arbitrary models require manual placement into `models/diffusion_models`, `text_encoders`, `vae`, etc.
- **Launchers (Stability Matrix, Pinokio, Krita AI Diffusion)** have model browsers but wrap Python backends (ComfyUI, diffusers). Python is hidden, not removed, so dependency breakage, multi-GB environments, and CUDA/torch mismatches remain.
- **Native apps** exist but each has a hard limitation: platform-locked (Draw Things: Apple only), Windows-only and partly Python (Amuse), CLI-first and narrow (Ollama image generation, experimental), no diffusion model catalog (KoboldCpp), or proof-of-concept with filename-based model handling (zig-ai). See §5.

The core missing capability is **"pick any model file from anywhere, and the app figures out everything else it needs to run it."**

### Why the gap exists

1. **No single-file model unit.** An LLM is one GGUF file plus a chat template. A diffusion model is a diffusion transformer/U-Net + 1–3 text encoders + a VAE (+ optional LoRAs), each with precision variants. Files on CivitAI/HF rarely declare their dependencies.
2. **Non-uniform pipelines.** Sampler, scheduler, CFG, steps, flow-shift, valid resolutions, and (for video) frame counts differ per architecture.
3. **Fast architecture churn.** A major new architecture appears every few months.
4. **VRAM pressure.** Video on consumer GPUs requires offloading and quantization strategies that are hard to automate.
5. **Native runtime maturity** — historically the blocker, now largely resolved (see §4.1).

---

## 2. Vision

A single cross-platform desktop app where a user can:

1. Search Hugging Face and CivitAI for image/video models.
2. See instantly which variants fit their GPU.
3. Click download — the app detects the architecture and fetches any missing text encoders and VAEs, deduplicating shared components.
4. Generate text-to-image / text-to-video with sensible per-model defaults.
5. Optionally pair with a local LLM for prompt enhancement or chat-driven generation.
6. Expose everything through an OpenAI-compatible API and MCP so other tools (LM Studio, Open WebUI, agents) can drive it.

All inference is native (C/C++ via stable-diffusion.cpp and llama.cpp). No Python at install time or runtime.

### Principles

- **Zero Python.** Native binaries only.
- **Any file, resolved automatically.** The catalog is open, not curated-only.
- **Hardware-honest.** Never let a user download something that won't run without telling them.
- **Recipes are data.** Architecture support is declarative and community-extensible, not hard-coded.
- **Headless-capable.** The UI is one client of a local server, not the only one.

---

## 3. Target users

| Persona | Need | Current pain |
|---|---|---|
| **LM Studio user** (primary) | Same one-click experience for images/video | ComfyUI graphs, manual file placement, Python installs |
| **Developer / agent builder** | Local image/video endpoint callable from code or MCP | Running ComfyUI as a headless API is brittle |
| **Low-memory enthusiast** (4–8 GB GPUs, 8–16 GB unified-memory Macs) | Know what fits; get working offload settings | Trial-and-error OOMs |
| **Model explorer** | Try new architectures quickly | Waiting on tooling, figuring out component combos |

**Non-target (v1):** power users who need arbitrary node graphs, ControlNet stacks, training/fine-tuning. ComfyUI serves them.

---

## 4. Landscape (researched Oct 2026)

### 4.1 Runtime: stable-diffusion.cpp

- Pure C/C++ diffusion inference built on ggml; MIT licensed.
- Weight formats: `.gguf` and `.safetensors`.
- Backends: CPU, CUDA, Vulkan, Metal, OpenCL, SYCL (ROCm via downstream builds).
- Coverage includes SD 1.x/2.x/3.5, SDXL, FLUX.1, FLUX.2 (dev/klein), Qwen-Image (incl. 2.1 and Edit), Z-Image, Chroma, Krea2, Ideogram4, LongCat, Wan 2.1/2.2 (incl. VACE), LTX-2.3/2.5, HunyuanVideo 1.5.
- Near day-0 support for new architectures in 2026 (Qwen-Image-2.1 on 2026-09-20; LTX-2.5 on 2026-08-20).
- Ships its own embedded web UI (since 2026-04-11) — a reference UI, not a product.
- Bindings: Rust (`newfla/diffusion-rs`), Go, Python, Flutter. Downstream users include KoboldCpp, LocalAI, Amuse (v3.7.0+), zig-ai.

**Implication:** the runtime is commodity. Every serious native competitor already uses sd.cpp, so runtime choice is not a differentiator. The product is the model-resolution, catalog, hardware-fit, and UX layer.

### 4.2 Products evaluated

| # | Product | Category | Inference stack | Platforms |
|---|---|---|---|---|
| 1 | **zig-ai** | Native all-in-one desktop app (PoC) | llama.cpp + sd.cpp + qwen3-tts.cpp, in-process | macOS (primary); Linux; Windows (experimental) |
| 2 | **KoboldCpp** | Native single-binary server + web UI | llama.cpp + sd.cpp | Win / Linux / macOS |
| 3 | **Amuse** | Windows desktop app | TensorStack (.NET); ONNX, Python env, and sd.cpp backends | Windows |
| 4 | **Draw Things** | Native Apple app | Custom Swift/Metal engine | macOS / iOS |
| 5 | **Ollama** | Native runner + CLI | Own engine; image gen experimental | Win / Linux / macOS (image gen launched macOS-first) |
| 6 | **LM Studio** | Native LLM desktop app | llama.cpp + MLX | Win / Linux / macOS |
| 7 | **LocalAI** | Self-hosted multi-backend server | Pluggable (sd.cpp, diffusers, llama.cpp, vLLM…) as OCI images | Linux-first (Docker); others via binaries |
| 8 | **ComfyUI Desktop** | Node-graph app | Python (PyTorch), embedded | Windows / macOS |
| 9 | **Stability Matrix** | Package manager / launcher | Wraps Python UIs (ComfyUI, Forge, …) + ComfyUI-powered Inference tab | Win / Linux / macOS |
| 10 | **SwarmUI** | Web UI frontend | .NET frontend over ComfyUI (Python) backend | Win / Linux / macOS (Apple Silicon) |
| 11 | **InvokeAI** | Image studio | Python (diffusers), managed by Invoke Launcher | Win / Linux / macOS |
| 12 | **Wan2GP (WanGP)** | Low-VRAM video/image UI | Python (Gradio, PyTorch); conda or Pinokio | Win / Linux |

**Also noted, lower relevance (not re-verified in this pass):** Krita AI Diffusion (Krita plugin that installs and manages its own ComfyUI), Pinokio (one-click launcher for Python apps — the install path Wan2GP recommends), Open WebUI (chat UI that delegates image generation to ComfyUI/A1111/OpenAI-compatible backends), Forge / SD.Next / Fooocus (Python web UIs), DiffusionBee (macOS), LTX Desktop (Lightricks' first-party single-family app; reported to need very high VRAM).

---

## 5. Gap analysis

### 5.1 Capability matrix

Legend: ✅ yes · ◐ partial / with caveats · ❌ no · ? unverified

| Capability (dmstudio req.) | zig-ai | KoboldCpp | Amuse | Draw Things | Ollama | LM Studio | LocalAI | ComfyUI Desktop | Stability Matrix | SwarmUI | InvokeAI | Wan2GP |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| **C1** No Python (NFR-1) | ✅ | ✅ | ◐ ¹ | ✅ | ✅ | ✅ | ◐ ² | ❌ | ❌ | ❌ | ❌ | ❌ |
| **C2** Native on NVIDIA Win/Linux | ◐ ³ | ✅ | ◐ Win only | ❌ | ◐ ⁴ | n/a | ◐ Docker-first | ✅ (Win) | ✅ | ✅ | ✅ | ✅ |
| **C3** In-app catalog search (FR-1) | ◐ HF only | ❌ | ◐ curated | ✅ curated + import | ◐ Ollama library | ✅ HF (LLMs) | ◐ gallery + HF | ◐ templates | ✅ CivitAI + HF | ◐ URL paste | ◐ repo ID / URL | ◐ plugin |
| **C4** Auto-fetch missing components (FR-4) | ◐ curated manifest | ❌ | ◐ curated bundles | ✅ curated | ✅ (bundled) | n/a | ◐ gallery entries | ◐ official templates only | ❌ | ❌ | ◐ starter models | ✅ own catalog |
| **C5** Detect architecture from file contents (FR-8) | ❌ filename heuristics | ❌ | ? | ? | n/a | n/a | ❌ YAML config | ◐ per-node loaders | ◐ CivitAI metadata | ◐ CivitAI metadata | ✅ probes files | ❌ |
| **C6** VRAM-fit estimate before download (FR-18) | ❌ | ❌ | ◐ static table | ? | ❌ | ✅ (LLMs) | ❌ | ❌ | ❌ | ❌ | ❌ | ◐ memory profiles |
| **C7** Text-to-image (FR-11) | ✅ | ✅ | ✅ | ✅ | ◐ 2 models | ❌ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| **C8** Text-to-video (FR-12) | ✅ Wan/LTX/MiniMax-H3 | ✅ Wan 2.2 | ✅ LTX-2.3 | ✅ LTX/Wan | ❌ | ❌ | ✅ LTX-2 | ✅ | ◐ via ComfyUI | ✅ | ❌ | ✅ |
| **C9** LLM chat / prompt enhancement (FR-21) | ✅ | ✅ | ✅ Qwen | ❌ | ✅ | ✅ | ✅ | ◐ custom nodes | ❌ | ◐ extension | ❌ | ◐ |
| **C10** OpenAI-compatible images API (FR-23) | ✅ + video | ◐ A1111-style API | ? | ◐ gRPC / CLI | ◐ native API | ❌ | ✅ | ◐ own API | ◐ via backend | ◐ own API | ◐ own API | ❌ |
| **C11** MCP server (FR-25) | ❌ (MCP client) | ✅ | ? | ? | ❌ | ❌ (MCP host) | ? | ❌ | ❌ | ❌ | ❌ | ❌ |
| **C12** Non-dev desktop GUI | ✅ | ◐ web UI | ✅ | ✅ | ◐ CLI-first | ✅ | ◐ web UI | ◐ node graph | ✅ | ✅ | ✅ | ◐ Gradio |
| **C13** Open, versioned recipe format | ◐ code-level manifest | ❌ | ❌ | ❌ | ◐ Modelfile | n/a | ◐ gallery YAML | ◐ workflow JSON | ❌ | ◐ presets | ❌ | ◐ finetune JSON |
| Maturity | PoC (6★) | Mature | Active, solo dev | Mature, commercial | Mature | Mature | Mature | Mature | Mature | Beta | Mature | Active |

Notes:
1. Amuse v3.7.0 added a Python-free sd.cpp backend, but the current README lists automatic installation of an isolated Python environment as a feature; other backends still depend on it.
2. LocalAI's sd.cpp backend is native; its diffusers backend is Python. Backends ship as OCI images.
3. zig-ai Linux/Windows builds ship CPU, Vulkan and CUDA ggml modules; Windows is labeled experimental and macOS is the primary target.
4. Ollama image generation launched on macOS in Jan 2026 with Windows/Linux on the roadmap; one third-party project lists native support on all three, unconfirmed from Ollama's own release notes.

### 5.2 Per-product profiles

**zig-ai** — closest match; effectively a proof of dmstudio's concept.
- *What it is:* one native app running chat, image, video and TTS in-process; built-in Hugging Face downloader that fetches a chosen quant plus support files and curated cross-repo sidecars (e.g., FLUX VAE / text encoder); scans `~/.lmstudio/models`; OpenAI-compatible `/v1/images/generations` and `/v1/video/generations`; MCP client with agent mode.
- *Better than dmstudio plan today:* exists and runs; already handles Wan 2.2, LTX-2.3 and MiniMax-H3 component sets; shares one ggml across llama.cpp and sd.cpp.
- *Gaps vs dmstudio:* classifies models by filename, not file contents; sidecar knowledge is a curated manifest in code, not an open format; HF only (no CivitAI); no VRAM-fit estimation; in-process design means a backend crash takes down the app; self-described proof of concept, macOS-primary, 6 stars.
- *Threat:* low as a product, high as a signal. It validates feasibility and shows the gap is real but unclaimed. **Evaluate collaboration or reuse before building from zero.**

**KoboldCpp** — broadest native feature set.
- *What it is:* single executable bundling llama.cpp and sd.cpp; image generation and editing (SD1.5, SDXL, SD3, Flux, Qwen Image, Z-Image, Klein), Wan 2.2 video, TTS, music, MCP server and tool calling, A1111-compatible image API.
- *Better:* zero-install single binary; already has MCP server and video; huge user base.
- *Gaps:* no in-app model discovery for diffusion models (models listed on its wiki, passed as CLI/launcher args); no component resolution; UI is roleplay/chat-oriented, not a generation studio; no hardware-fit guidance.
- *Threat:* medium. Could add a model browser, but its product focus is text.

**Amuse** — closest Windows desktop analogue.
- *What it is:* .NET desktop app (TensorStack SDK demo); safetensors, GGUF and ONNX; CUDA 12.8 and ROCm 7.2; component-based model system with a dedicated downloader (v3.5); Qwen LLMs (v3.6); sd.cpp backend with Vulkan/CUDA/ROCm covering FLUX.1, FLUX.2 Klein, Ideogram 4, Qwen Image (+Edit), Krea 2, Z-Image, LTX-2.3 (v3.7.0, Aug 2026). Also video editor, upscaling, interpolation, inpainting.
- *Better:* polished creative tooling beyond generation (editing, upscaling, interpolation).
- *Gaps:* Windows only; curated catalog; still provisions a Python environment for some backends; solo developer by its own description.
- *Threat:* medium on Windows; none on Linux/macOS.

**Draw Things** — the quality bar on Apple hardware.
- *What it is:* native macOS/iOS app with custom Metal engine; very fast model support (FLUX.3 [klein] 5.6B and MOSS Image on 2026-10-22; Qwen Image 2.1 on 2026-09-25; LTX-2.3); model import; `gRPCServerCLI` and `draw-things-cli` (Homebrew); MediaGenerationKit Swift package; optional cloud compute tiers.
- *Better:* best-in-class Apple performance and model velocity; mature UX.
- *Gaps:* Apple only; no LLM; proprietary engine.
- *Threat:* high on macOS. dmstudio should not compete on Apple first.

**Ollama** — biggest distribution risk.
- *What it is:* experimental image generation since 2026-01-20 (Z-Image Turbo, FLUX.2 [klein]), CLI-first, images saved to the working directory.
- *Better:* brand, install base, simple pull/run model.
- *Gaps:* tiny model set from its own library only; no video; no arbitrary-file import for diffusion; CLI UX.
- *Threat:* high long-term if it expands catalog and platforms. Its model is curated library, not open resolution.

**LM Studio** — the UX benchmark, not a competitor (yet).
- *What it is:* best-in-class LLM discovery, VRAM-fit badges, OpenAI-compatible server, MCP host. Vision input is supported; no image or video generation found in release notes checked.
- *Gaps:* no generation at all.
- *Threat:* high if it adds diffusion — it already owns the exact UX pattern dmstudio is copying. **Mitigation:** interoperate (read its model folder, expose an MCP/OpenAI endpoint it can call).

**LocalAI** — server, not desktop.
- *What it is:* multi-backend server with model gallery and Hugging Face downloads; sd.cpp ("stablediffusion-ggml") and diffusers backends; LTX-2 video (3.10, Jan 2026); video generation and redesigned UI (4.3.0, May 2026); auto GPU backend detection; Ollama- and OpenAI-compatible APIs.
- *Gaps:* Docker/self-host orientation; gallery entries are config-driven, not detected from files; not a consumer desktop app.
- *Threat:* low for desktop users; it is a possible backend-compatibility target.

**ComfyUI Desktop** — the incumbent for power users.
- *What it is:* one-click installer with embedded Python; "Browse Models" from the workflow menu detects missing files for official workflows and downloads them; Manager with 5,000+ extensions; official ROCm on Windows from v0.7.0 (Jan 2026); fastest support for new models.
- *Gaps:* Python stack (forum shows recurring startup/update-failure threads); node-graph UX; no catalog search for arbitrary models; resolution only works for official templates.
- *Threat:* low for dmstudio's target user; dmstudio is explicitly the non-graph alternative.

**Stability Matrix** — best catalog UX, wrong runtime.
- *What it is:* package manager for Python UIs; model browser for CivitAI and Hugging Face that routes files to the right folder by type; shared model directory; CivitAI workflow import (v2.16.3).
- *Gaps:* wraps Python backends; routes files by declared type but doesn't resolve missing components.
- *Threat:* low-medium. Its model browser is the UX reference for FR-1/FR-2.

**SwarmUI** — friendly frontend over ComfyUI.
- *What it is:* beta (.NET frontend + ComfyUI backend); image and video (LTX-V, Hunyuan, Cosmos, Wan); Model Downloader accepts CivitAI/HF URLs and pulls CivitAI metadata; HF/CivitAI API keys for gated content.
- *Gaps:* Python backend; URL paste rather than search; no component resolution.

**InvokeAI** — strongest file-probing model manager.
- *What it is:* image studio with Invoke Launcher (auto-manages Python 3.10/3.11); Model Manager installs from URL/local path, HF repo ID (lists multiple models in a repo), or folder scan; starter-model prompts; FLUX.2 klein support.
- *Better:* identifies model types by probing files — the closest existing implementation of FR-8.
- *Gaps:* Python; image only; no video; no LLM.

**Wan2GP** — the low-VRAM video reference.
- *What it is:* Gradio app supporting Wan, Hunyuan Video, LTX, Flux, Qwen, Z-Image and more; as low as 6 GB VRAM for some models; LTX-2 10 s at 720p on 8 GB; plugins incl. models manager and CivitAI browser/downloader; installs via conda or Pinokio.
- *Better:* best-in-class offload/memory profiles for video on small GPUs.
- *Gaps:* Python + CUDA kernel stack; Gradio UI.
- *Threat:* low; its memory profiles are a design reference for FR-19.

### 5.3 What's table stakes vs what's genuinely unmet

**Table stakes (already shipped by at least one Python-free product):**
- Native sd.cpp-based image + video generation — zig-ai, KoboldCpp, Amuse.
- LLM alongside diffusion in one app — zig-ai, KoboldCpp, Amuse.
- OpenAI-compatible images endpoint — zig-ai, LocalAI.
- MCP server — KoboldCpp.
- Hugging Face downloader with curated sidecars — zig-ai, Draw Things.

**Genuinely unmet (no product does it, Python or not):**
1. **Content-based architecture detection + open resolution across HF *and* CivitAI.** InvokeAI probes files but is Python and image-only; everyone native uses filenames or curated manifests.
2. **VRAM-fit estimation for diffusion before download** (the LM Studio badge, for image/video, including offload tiers).
3. **An open, versioned, validated recipe format** that third parties can contribute to without an app release.
4. **A polished, native, non-graph, cross-platform desktop app** that combines all of the above. (Draw Things is a polished native app on Apple but uses a curated model list; nobody is this on Windows/Linux.)

### 5.4 Implications for dmstudio

1. **Narrow the differentiation claim.** "Native + image + video + LLM + API" is no longer differentiated. The defensible core is items 1–3 in §5.3: the **resolution engine, recipe format, and hardware-fit model**.
2. **Be platform-agnostic; ship macOS first** ([ADR-002](decisions/0002-platform-agnostic-macos-first.md)). Design every layer for macOS, Windows, and Linux, with macOS on Apple Silicon as the first tested target. Draw Things and zig-ai are strong on Apple, so differentiation there must come from open content-based resolution, the open recipe format, catalog breadth, and local APIs rather than platform availability. Windows/Linux native remains an open lane to fill as test owners become available.
3. **Consider shipping the recipe/resolution engine as a standalone library and spec.** It could be adopted by zig-ai, KoboldCpp or LocalAI — turning competitors into distribution, and giving the format a chance to become a standard.
4. **Implement independently; learn from zig-ai.** DMS-002 evaluated contribution, reuse, fork, and independent paths. The owner chose independent implementation with zig-ai as inspiration/reference where useful ([ADR-003](decisions/0003-independent-implementation-zig-ai-reference.md)); this does not select a stack or authorize copying unlicensed code or assets.
5. **Interoperate with LM Studio rather than compete.** Read its model directory; expose OpenAI + MCP endpoints LM Studio can drive.
6. **Borrow proven designs:** Stability Matrix's model browser (catalog UX), InvokeAI's file probing (detection), Wan2GP's memory profiles (offload), LM Studio's VRAM badges (hardware fit).

### 5.5 Approved initial product boundary (DMS-001)

Approved by Shivam on 2026-10-25 and amended for LoRAs at DMS-020 closeout on 2026-11-06. This boundary keeps the first release testable; it is not a permanent limitation on the product.

- **First user:** a technically curious local-generation user who can install a desktop app but does not want to manage Python environments or hand-assemble model components.
- **First platform:** platform-agnostic design; the DMS-003 test matrix and support boundaries are recorded below. Do not claim platform or model parity without test evidence.
- **First workflow:** discover or import a supported image model, understand its required files and hardware fit, download it, and produce a repeatable image.
- **Initial candidate image families:** SD 1.5, SDXL, and FLUX.1. These are the targets for the DMS-006 detection corpus and DMS-007 recipes, not a claim that every checkpoint, variant, or quantization will run. Exact variants, component combinations, and supported settings require runtime and hardware validation before release.
- **LoRA scope:** include optional local and CivitAI SafeTensors LoRAs, with up to eight individually weighted adapters, known-mismatch blocking, and explicit confirmation for unknown compatibility (DMS-020, [ADR-033](decisions/0033-lora-integration.md)). GGUF adapters remain deferred; LoRAs are not standalone image models. Native runtime and app-path evidence covers specific SD 1.5, SDXL, and FLUX.1 Schnell combinations on macOS M3 Max/Metal, including the example setups. The owner closed the ticket without a separately reported complete desktop walkthrough; do not treat that walkthrough as passed or claim general adapter, family, or platform compatibility.
- **Defer from the first release:** video, bundled LLM/chat, MCP, model training, arbitrary node graphs, and broad plugin systems. Keep API/headless requirements in the architecture, but do not let them delay proving model resolution and a dependable desktop workflow. Image-to-image and editing were deferred from the DMS-001 release boundary under FR-16; DMS-063 was subsequently implemented and closed independently of DMS-015. DMS-064 implements separately gated inpainting for ready standard SD 1.5/SDXL checkpoints, ready 9-channel SD 1.5/SDXL inpainting checkpoints, and complete FLUX.1 configurations on Apple silicon macOS/Metal, with representative rather than per-model evidence. The owner requested closure after native use without separately confirming the full desktop walkthrough ([ADR-037](decisions/0037-mask-based-inpainting.md)); it does not amend the first-release boundary. The owner removed future editing and platform prioritization from DMS-020 on 2026-11-06.

The initial delivery sequence uses local import and Hugging Face discovery (DMS-013). DMS-001 originally placed general CivitAI catalog expansion after the first release; the DMS-020 amendment includes its separate LoRA discovery/download path without changing the original checkpoint-catalog timing. DMS-001 decides product scope only. The zig-ai strategy is resolved in DMS-002/ADR-003: implement independently, using zig-ai as inspiration/reference where useful. DMS-003 records the initial hardware test matrix in §5.5.1; DMS-004 defines the success thresholds in §13. DMS-005 selected Rust + Tauri v2 and an isolated stable-diffusion.cpp worker in ADR-005. ADR-002 remains the approved platform direction.

The initial supported-model promise is **any compatible file for a tested architecture and source**, not any model file on either catalog. Unknown, ambiguous, incomplete, gated, or unsupported models must be reported as such; never silently guess a recipe or imply a fit guarantee. Expand the promise only as measured coverage improves.

### 5.5.1 Initial platform and hardware test matrix (DMS-003)

The matrix below identifies hardware available for first-release validation; it does not claim that the application, runtime, GPU backend, or any model architecture has already passed on these devices. A platform/model combination becomes a tested support claim only after its evidence is recorded. Shivam is the test owner for both listed targets.

| Platform and baseline hardware | GPU/backend target | Release status | Evidence required before claiming support |
|---|---|---|---|
| macOS 26.6.2 (build 25G83), MacBook Pro (Mac15,9), Apple M3 Max, 48 GB unified memory | Apple GPU / Metal | Primary first-release target; macOS validation is release-blocking | Record OS/build, chip, memory, runtime/backend versions, and reproducible generation and hardware-fit results for each architecture claimed supported. |
| Windows 11 Enterprise x64 (build 26200), Dell Precision 5570, Intel Core i7-12800H, 64 GB RAM, NVIDIA RTX A1000 Laptop GPU with 4 GB VRAM (compute capability 8.6; driver 610.60) | NVIDIA CUDA-capable target; actual runtime/backend integration remains to be validated | Non-blocking first-release test target; does not block the macOS release | Record OS/build, GPU/driver, runtime/backend versions, and reproducible generation and hardware-fit results for each architecture claimed supported. |

**Boundaries:** Other Apple Silicon models and memory tiers are best-effort until individually tested; do not imply blanket Apple Silicon parity. Intel Macs and Linux are outside the initial release matrix. No Linux hardware/test owner was identified for this release. The Windows target is included because hardware and a test owner are available, but passing it is not a macOS release gate. Keep the design platform-agnostic per ADR-002, and treat unsupported configurations as unsupported rather than silently falling back.

### 5.6 Operating and sustainability model (proposal)

The project needs an explicit maintenance boundary because the runtime, GPU matrix, model catalogs, and recipes all change independently.

- Keep the **desktop app, resolver library, recipe schema, and recipe data** as separately versioned deliverables. Publish the resolver as a small Rust library and stable language-neutral spec/API so other projects can adopt it.
- Pin each app release to a known recipe-index revision and compatible runtime versions. Recipe updates may ship independently, but must pass validation and be rollbackable.
- Start with a **maintainer-led open-source project**: a named project owner, at least one release/security backup before promising ongoing support, documented areas of ownership, and a public issue triage policy. Until maintainers exist, state plainly that support is best-effort.
- Keep core functionality and recipe contributions open. Possible sustainability paths are sponsorship/donations, grants, and optional paid support or hosted services; do not make a revenue stream or hosted service a launch dependency.
- Set a support policy before public release: supported OS/GPU/backend combinations, runtime support window, security-reporting channel, and expected response level. Limit initial combinations to what maintainers can test on real hardware.

These are proposed operating choices to validate with the project owner and likely contributors; they are not yet commitments.

### 5.7 LM Studio strategy

Treat LM Studio as both the UX benchmark and a potential distribution surface, not merely a competitor to watch. Make the resolver and recipe specification usable independently of the dmstudio UI, and provide stable local APIs and documented integration examples so LM Studio or other hosts can call dmstudio. Read LM Studio's model directory only as an opt-in interoperability feature; do not depend on undocumented paths or behavior.

The strategic defense is a useful, trusted, cross-runtime resolution standard and a contributor ecosystem—not trying to out-distribute LM Studio as a desktop shell. Track adoption of the resolver/spec by external projects as a product signal. If LM Studio builds equivalent native resolution, dmstudio should still offer value as an open engine and compatibility service.

---

## 6. Requirements

These requirements describe the **eventual product**, not a commitment that every capability ships in v1. The phased plan in §10 is the release scope: phases 1–3 decide, build, and prove the initial image workflow on macOS (Apple Silicon) with a platform-agnostic design (Phase 0 is the completed project bootstrap); video, LLM/MCP, broader platform coverage, and advanced editing follow only after the resolver and hardware-fit gates pass.

### 6.1 Functional

**Catalog & download**
- FR-1: Search Hugging Face (model API) and CivitAI (public API) from within the app; unified result list with source badges.
- FR-2: For each result, show architecture (if detectable), available quantizations/precisions, file sizes, license, and VRAM-fit badge.
- FR-3: One-click download with resume, checksum verification, and progress.
- FR-4: On download, resolve and offer to fetch missing required components (text encoders, VAE) per the architecture recipe.
- FR-5: Shared component store with deduplication by content hash.
- FR-6: Import local files/folders; detect and register them without moving (optional symlink/copy).
- FR-7: NSFW filter on CivitAI results, on by default.

**Model detection**
- FR-8: Identify architecture by parsing safetensors JSON headers / GGUF metadata and fingerprinting tensor names and shapes.
- FR-9: Detect component role (diffusion model, text encoder, VAE, LoRA) and precision/quant.
- FR-10: Unknown architecture → clear "unsupported" state, with a path to contribute a recipe.

**Generation**
- FR-11: Text-to-image with per-recipe defaults (sampler, scheduler, steps, CFG, flow-shift, resolution presets).
- FR-12: Text-to-video with frame count, FPS, and resolution constrained to recipe-valid values.
- FR-13: Advanced panel exposing overrides (seed, steps, CFG, sampler, negative prompt, LoRA + weight).
- FR-14: Job queue with cancel, live step progress, and latent/frame previews where supported.
- FR-15: Gallery with full generation metadata embedded in output (PNG text chunks / video sidecar JSON); "re-run with these settings".
- FR-16 (later): Image-to-image, image editing (Qwen-Image-Edit, FLUX.2), image-to-video.

**Hardware**
- FR-17: Detect GPUs, vendor, VRAM or unified memory (and the GPU working-set limit on Apple Silicon), and system RAM at startup.
- FR-18: Estimate peak memory per (recipe × quant × resolution × frames); show fit as an advisory estimate (Likely fits / Tight / Likely too large / Can't estimate), refined by optional measured profiles (ADR-018).
- FR-19: Auto-select offload flags (CPU offload, VAE tiling, flash attention) based on estimates.
- FR-20: Choose backend build per GPU (CUDA / ROCm / Metal / Vulkan fallback).

**LLM integration**
- FR-21: Optional prompt enhancement via (a) a bundled llama.cpp worker or (b) any OpenAI-compatible endpoint (e.g., LM Studio at `localhost:1234/v1`).
- FR-22: VRAM-aware scheduler: unload the LLM before loading a diffusion model when both won't fit.

**API**
- FR-23: Local HTTP server with OpenAI-compatible `POST /v1/images/generations` (DMS-079; not required for MCP).
- FR-24: Native HTTP endpoints for video jobs, job status, model list, and downloads (DMS-079; not required for MCP).
- FR-25: MCP over Streamable HTTP for bounded, documented model discovery/preparation, text-to-image and supported editing, asynchronous jobs, image results, Gallery, and explicit re-runs. The desktop app owns the service and state; the endpoint is opt-in, loopback-only, and authenticated (DMS-018, DMS-031).
- FR-26: Headless mode (server only, no UI; DMS-079, deferred separately from MCP).

### 6.2 Non-functional

- NFR-1: **No Python** anywhere in install or runtime.
- NFR-2: Installer size target: < 150 MB excluding backend GPU libraries; GPU backends downloaded on first run for the detected vendor. *Amended by [ADR-029](decisions/0029-bundled-runtime-and-unsigned-github-releases.md): the runtime is bundled; the Windows CUDA bundle exceeds 150 MB (recorded deviation).*
- NFR-3: Worker crash or OOM must never crash the UI; surface a recoverable error.
- NFR-4: Output parity: each recipe validated against a reference output (ComfyUI or upstream) with fixed seed; perceptual similarity threshold documented.
- NFR-5: Signed binaries on every supported desktop platform before public release; the initial target is macOS (Developer ID signing and notarization), with Windows and Linux signing required as those platforms become supported. *Deferred by [ADR-029](decisions/0029-bundled-runtime-and-unsigned-github-releases.md): open-source releases are unsigned for now.*
- NFR-6: Works fully offline after models are downloaded; no telemetry by default.
- NFR-7: Low-memory target: supported core image recipes usable on low-memory hardware (e.g., 16 GB unified-memory Apple Silicon Macs, 4–8 GB discrete GPUs) via quantization and offload; publish per-recipe and per-resolution limits rather than implying every recipe fits.
- NFR-8: Platform-agnostic: core, resolver, recipes, worker protocol, and fit model make no OS- or GPU-vendor assumptions; platform-specific code sits behind interfaces, and CI builds and tests on macOS, Windows, and Linux.

---

## 7. Architecture

The stack and inference boundary below are owner-approved in DMS-005/ADR-005.
The detailed component and generation-flow diagrams are in
[`docs/architecture/dms-005-stack-architecture.drawio.xml`](architecture/dms-005-stack-architecture.drawio.xml).
The UI library, exact toolchain versions, and test runner remain DMS-022 work.

```
┌────────────────────────────────────────────────────────┐
│ Tauri v2 WebView / TypeScript UI                          │
│   Catalog · Generate · Queue · Gallery · Settings       │
└───────────────────────────┬────────────────────────────┘
                            │ Tauri IPC
┌───────────────────────────▼────────────────────────────┐
│ Rust app core / catalog / resolver / jobs                │
│  ┌────────────┐ ┌─────────────┐ ┌──────────────────┐   │
│  │ Catalog    │ │ Model store │ │ Recipe engine     │   │
│  │ (HF, Civit)│ │ (CAS, dedup)│ │ (detect, resolve) │   │
│  └────────────┘ └─────────────┘ └──────────────────┘   │
│  ┌────────────┐ ┌─────────────┐ ┌──────────────────┐   │
│  │ HW probe & │ │ Job queue & │ │ API server        │   │
│  │ mem model  │ │ scheduler   │ │ (OpenAI + MCP)    │   │
│  └────────────┘ └──────┬──────┘ └──────────────────┘   │
└────────────────────────┼───────────────────────────────┘
                         │ versioned, length-prefixed JSON over stdio
                         ▼
┌──────────────────────────────────────────────────────────────┐
│ Isolated Rust worker / stable-diffusion.cpp runtime       │
│ C ABI adapter / resident model / pinned backend           │
└──────────────────────────────────────────────────────────────┘
```

### Key decisions

| Decision | Choice | Rationale |
|---|---|---|
| Core language | Rust | Memory-safe resolver/core, native FFI available for the worker boundary |
| UI shell | Tauri v2 with a TypeScript web frontend; UI library deferred to DMS-022 | Avoids bundling a separate Chromium runtime; platform WebView dependencies are accepted and must be tested |
| Inference integration | **Isolated Rust worker process** using the stable-diffusion.cpp C API through a C ABI adapter | Crash/OOM isolation while retaining a resident model and structured progress/cancellation callbacks |
| Worker protocol | Versioned, length-prefixed UTF-8 JSON over stdio | Language-neutral, inspectable framing; details and limits belong to DMS-024 |
| Backend distribution | Pinned per-platform backend bundled in the app (Metal on macOS; CUDA with runtime libraries on Windows); see [ADR-029](decisions/0029-bundled-runtime-and-unsigned-github-releases.md) | Superseded the first-run download: no download host or signing identity; one backend per platform; works offline from install |
| Model storage | Content-addressed store + logical model registry (SQLite) | Dedup shared encoders/VAEs; atomic downloads |
| Architecture support | Versioned declarative recipes in a separate, independently published repository; resolver available as a standalone library | Community contributions without app releases; enables adoption outside dmstudio |

The tested DMS-021 backend evidence is limited to SD 1.5 on the specified macOS
Metal and Windows CPU/CUDA devices. This decision does not claim SDXL or FLUX.1
support, Linux runtime support, or attainment of the provisional SDXL performance
goal. MLX remains experimental; see ADR-005 and the
[DMS-021 evidence](research/dms-021-native-worker-spike.md).

The **resolver library and recipe contract are core architecture**, not a possible later packaging exercise. Keep UI, catalogs, and inference workers behind interfaces so the resolver can be tested and adopted without the desktop app. Define a narrow stable API for detection, dependency planning, compatibility checks, and fit estimates. The library must not execute recipe-provided commands or treat recipe text as trusted code.

### Multi-family support and maintainability (proposed)

Support multiple model families through shared application services and family-specific recipes, not duplicated application pipelines. Catalog access, downloads, the component store, job management, gallery, and common UI remain shared. Keep family-specific detection rules, component compatibility, parameter constraints, defaults, and measured memory profiles together in recipes and their validation fixtures.

Adding a family already supported by the pinned runtime should normally require recipe data and validation evidence, not changes throughout the application. A family with genuinely new capabilities may require runtime, resolver, worker, or UI changes; recipes cannot implement an unsupported neural-network architecture. Add shared capabilities when concrete requirements justify them rather than introducing a general executable plugin system.

Different models, including models from different families, may reuse compatible text encoders or VAEs. Compatibility must be explicitly validated; a similar name or component role is not sufficient. Store identical component files once by content hash and let logical models reference them; deduplication alone does not establish compatibility.

The main ongoing cost is maintaining detection fixtures, runtime compatibility, reference-generation checks, and hardware-fit evidence for each supported recipe. Recipe-only expansion is a design goal, not a guarantee of automatic support for every new family. Exact module boundaries, directory layout, and recipe schema remain subject to DMS-005, DMS-006, and DMS-007.

### Worker lifecycle

1. Core picks backend build for the target GPU.
2. Spawns worker with recipe-derived load parameters.
3. Worker keeps the model resident between jobs; idle TTL unloads it.
4. Scheduler serializes VRAM-heavy jobs; preempts the LLM worker if needed.
5. On crash: mark job failed, capture stderr, optionally retry with more aggressive offload.

---

## 8. Recipe format (draft)

A recipe is a versioned, machine-readable instruction sheet for a supported architecture or variant: how to detect it, what compatible components it needs, and which settings the runtime can use to run it. A family may need multiple recipes when variants have different requirements. It contains neither model weights nor executable inference code; the shared resolver interprets the data and the runtime performs generation.

### Lifecycle and trust contract

- Use a **schema major version** for incompatible format changes and a separate recipe revision for corrections. Each recipe declares supported resolver versions and minimum/maximum compatible runtime versions; the app records the exact recipe revision used for each model and generation.
- Publish recipes through a signed, versioned index with immutable releases. The app verifies index signatures and hashes, pins a known-good index revision, supports rollback, and can import a local recipe with an explicit untrusted-content warning.
- Recipes are data, not plugins: allow declarative detection rules, validated source references, parameter constraints, and allowlisted runtime flags only. No scripts, shell commands, arbitrary URLs outside declared source types, or executable hooks.
- Require a schema check, fixture-based detection tests, dependency-resolution tests, runtime compatibility checks, and (where hardware is available) reference-generation validation before a recipe is marked stable. Keep experimental recipes visibly separate.
- Record provenance for sources and checksums where available. A recipe can identify likely license metadata but must not claim that a model's license has been independently verified.
- If an index is unavailable, use the last verified local snapshot. If signature, schema, or compatibility checks fail, reject the update and explain why; do not fall back to unverified content silently.

The initial distribution can be a signed static index served from the project's release hosting. This avoids requiring a centralized recipe service while leaving room for mirrors. Define ownership, review expectations, deprecation policy, and vulnerability reporting for the recipe repository before inviting broad contributions.

The concrete v1 schema, versioning policy, trust boundary, and allowlists are
defined in the [DMS-007 recipe format specification](recipe-format.md) and
[ADR-009](decisions/0009-versioned-data-only-recipe-format.md). Initial SD 1.5,
SDXL, and FLUX.1 fixtures are explicitly experimental and contain no invented
sources, runtime versions, or generation defaults.

Video recipes add `frames: {min, max, step}`, `fps`, and resolution multiples.

---

## 9. Model resolution flow

1. User selects a file (catalog result or local import).
2. Read available metadata (HTTP range request when supported) → tensor names, shapes, dtypes, metadata. If range requests are unavailable, explain the additional download required before scanning.
3. Match against recipe `detect` rules → architecture + component role + quant, with a confidence and evidence record. A low-confidence or conflicting match requires user confirmation or remains unknown; do not auto-resolve from filename alone.
4. Compute missing required components; check the local store by family/hash.
5. Present plan: "This needs Qwen3-4B text encoder (Q8_0, 4.3 GB) and Flux VAE (335 MB). Total download 9.8 GB. Fits on your GPU with CPU offload."
6. Download all; register as one logical model.

For fine-tunes, merges, and partial component sets, distinguish **detected base architecture** from **verified compatibility**. A fallback recipe may be suggested, but running it requires an explicit confirmation and a clear warning about unvalidated behavior.

### Detection research plan and gates

Architecture identification is an empirical coverage problem, not a promise that a finite ruleset can recognize arbitrary uploads. Maintain a versioned corpus with provenance and permission to use each fixture. Include clean upstream files, quantized variants, renamed files, fine-tunes, merges, partial bundles, malformed headers, and intentionally ambiguous cases. Keep test fixtures small where possible (headers/metadata rather than model weights).

| Workstream | Scope | Exit target |
|---|---|---|
| D0 — Corpus and taxonomy | Define architecture, component-role, format, confidence, and unsupported/ambiguous labels; assemble representative fixtures for SD 1.5, SDXL, and FLUX.1 candidates selected in DMS-001 | Every fixture has an expected label, evidence, source, and licensing/provenance note |
| D1 — Known-file detection | Header and tensor fingerprint rules for canonical supported files and quantizations | ≥ 98% correct classification on held-out canonical fixtures; zero confident false positives in the fixture set |
| D2 — Variation and ambiguity | Renames, fine-tunes, merges, partial bundles, metadata gaps, and near-collisions | ≥ 95% correct classification for supported variants; ambiguous/unknown cases abstain rather than confidently misclassify |
| D3 — Catalog and local ingestion | Test HF/CivitAI metadata and range-request behavior, plus local files/folders; measure source-specific failure modes | Report precision, recall, abstention, and coverage separately by source and file type; publish limitations before broadening the claim |
| D4 — Ongoing drift | Add regression fixtures for newly supported architectures and community-reported failures | Every recipe release runs the corpus; changes to detection quality are reviewable and versioned |

These percentages are proposed release gates for the tested corpus, not claims about all files on HF or CivitAI. Expand the corpus before raising the coverage claim. Prioritize precision and safe abstention over maximizing automatic classification.

---

## 10. Phased plan

Phase numbers in this table are canonical across this vision, `docs/requirements.md`, and `docs/issues.md`. Phase 0 is the completed project bootstrap; implementation work starts in Phase 1.

| Phase | Scope | Exit criteria |
|---|---|---|
| **0 — Bootstrap (complete)** | Agent workflow, project docs, CI whitespace gate, and ticket tracker | Bootstrap checklist in `docs/requirements.md` complete |
| **1 — Decisions and feasibility** | Confirm product boundary, evaluate zig-ai, select initial support matrix, reconcile success metrics, choose stack/UI shell, validate a native worker spike, and define resolver contract/corpus | Decisions recorded; known files can be detected without loading weights; unknown/ambiguous files reliably abstain; publish corpus baseline and limitations |
| **2 — Resolver, hardware, and UI foundation** | Versioned recipe contract; minimal desktop shell and IPC; content-based detection; empirical memory/offload model for supported image recipes | Meet D1/D2 corpus gates with no confident false positives; every model with known file sizes shows a labeled advisory fit estimate that never blocks downloads or generation, and abstains when inputs are missing (ADR-018); measured profiles are optional evidence; OOMs remain recoverable (NFR-3); shell/core contract is tested |
| **3 — Curated image workflow** | Reliable downloads and CAS; dependency planning; local import and Hugging Face discovery; minimal generation UI, queue, gallery, and metadata | New user completes import/download → fit explanation → generation; ≥ 95% of eligible supported test bundles from currently supported sources resolve with zero manual component selection; fixed-seed reference tests pass on documented hardware |
| **4 — Catalog expansion** | CivitAI integration, gating/auth flows, NSFW defaults, source-specific error handling; broaden corpus with real catalog cases | Publish per-source precision/coverage and known limitations; no “any file” claim beyond verified support |
| **5 — Video** | Wan 2.2 5B, LTX-2.x recipes; frame previews; offload presets; long-job UX | 3–5 s clip on low-memory supported hardware (e.g., 16 GB unified-memory Mac or 8 GB GPU) with documented settings |
| **6 — Local integrations** | App-running MCP for external chat clients; OpenAI-compatible API and headless hosting separately; external prompt-enhancement endpoint; consider bundled LLM and VRAM scheduling separately | The supported model-preparation, generation/editing, job, and result workflows work through MCP in independent clients, including LM Studio; the built-in UI remains functional |
| **7 — Resolver ecosystem and expansion** | Public resolver/spec and recipe repo, signed index, contribution/deprecation flow, recipe CI, external integration; evaluate img2img/edit/i2v and additional platforms against adoption and maintainer capacity | External contributor publishes a compatible recipe without an app release; at least one independent integration exercises the resolver/spec |

Do not start a broad catalog launch until detection, abstention, and fit claims pass their gates. Define and test the resolver contract in Phase 1; the desktop shell in Phase 2 consumes it but does not own its semantics. Revisit scope at each phase gate against actual maintainer capacity; do not begin video or bundled LLM work while core resolution reliability is below target.

---

## 11. Risks & mitigations

| Risk | Impact | Mitigation |
|---|---|---|
| Recipe maintenance burden | New architectures lag; users churn | Declarative recipes, separate repo, community contributions, CI validation |
| sd.cpp API/flag churn | Breakage on upgrade | Sidecar isolation, pinned versions per recipe (`sdcpp_min_version`), integration tests |
| Output quality gap vs ComfyUI | "Your Flux looks worse" | Reference-image validation per recipe; document sampler equivalences |
| VRAM estimate inaccuracy | OOMs, broken trust | Label estimates as advisory and never block on them; keep formulas conservative; refine with optional measured profiles; recover from OOM without crashing (NFR-3); auto-retry with offload only when measured |
| Detection overclaim / false positives | Wrong dependencies, failed jobs, loss of trust | Scope support to tested architectures; report confidence and evidence; abstain on ambiguous files; gate releases on a versioned corpus |
| Recipe compromise or stale metadata | Malicious downloads, incompatible runtime flags, broken models | Signed immutable index; constrained data-only schema; source allowlists; compatibility checks; review and rollback |
| Distribution size / GPU matrix | Large installers, support load | Download vendor backend on first run; Vulkan universal fallback |
| Licensing of models | Users misuse non-commercial weights | Show license prominently; flag non-commercial |
| CivitAI content / API terms | NSFW exposure, API changes | Default filters; abstraction layer over catalog sources |
| Draw Things incumbency on macOS | macOS-first users already have a polished native app | Differentiate on open resolution, open recipes, catalog breadth, and local APIs; keep the design platform-agnostic so Windows/Linux can follow |
| Platform-specific assumptions creep in | Costly porting later; macOS-only behavior | Platform-agnostic interfaces (NFR-8); CI on macOS, Windows, and Linux from the first product code |
| Competitors close the gap | Reduced differentiation | Lead on the unmet items in §5.3 (resolution, recipes, VRAM-fit); ship the engine as a library others can adopt |
| Maintainer capacity | Stalled releases, untested platform claims, unsafe recipe backlog | Limit initial platform/model matrix; publish support boundaries; require an owner and backup for release-critical areas before promising support |
| LM Studio ships equivalent features | Desktop differentiation and distribution weaken | Keep resolver/spec independently useful; support documented APIs and opt-in interoperability; measure external integrations and community recipe adoption |

---

## 12. Open questions

1. Link sd.cpp as a library via FFI inside the worker, or drive its server/CLI? (Library gives progress callbacks and resident models; CLI is simpler to start.)
2. **Resolved in DMS-007/ADR-009:** use strict YAML recipe schema major version
   1, immutable recipe revisions, and explicit resolver/runtime compatibility.
   See the [recipe format specification](recipe-format.md).
3. **Resolved in DMS-006 (initial prototype):** use explicit hand-written
   tensor-name/shape rules instead of a hashed signature table so every match
   has inspectable evidence; revisit if corpus growth makes the rules difficult
   to maintain. This is a prototype decision, not a coverage claim. See the
   [DMS-006 baseline](research/dms-006-resolver-baseline.md).
4. Bundle llama.cpp, or rely on external OpenAI-compatible endpoints only?
5. CivitAI API key handling for gated/early-access models.
6. macOS: sd.cpp Metal vs adding an MLX path for Apple Silicon performance parity with Draw Things? Now Phase 1 work since macOS is the first target (DMS-021, DMS-005).
7. **Resolved in DMS-020:** Optional SafeTensors LoRA application is included in the amended first-release boundary. Detection remains bounded by tested coverage; identifying a LoRA does not establish its base-model compatibility.
8. **Resolved in DMS-094:** DM Studio is licensed under PolyForm Strict 1.0.0, which permits noncommercial use only and does not permit modification or redistribution ([ADR-045](decisions/0045-polyform-strict-license.md)). It supersedes the PolyForm Shield choice in DMS-093 and the bootstrap MIT `LICENSE` retained in DMS-023.
9. Name: "dmstudio" availability (domain, GitHub org, trademark).
10. **Resolved in DMS-002:** implement DM Studio independently, taking inspiration/references from zig-ai where useful ([ADR-003](decisions/0003-independent-implementation-zig-ai-reference.md)). This strategy does not select the implementation stack or worker integration mode.
11. **Proposed architectural direction, pending validation:** ship the resolver as a standalone library plus versioned, language-neutral recipe spec, with the desktop app as its first client. Validate the API and packaging in Phase 1; revisit only if the prototype shows the boundary adds material cost without enabling independent testing or integration.
12. Who will own release engineering, runtime upgrades, recipe review, security reports, and support for each OS/GPU combination? What contributor or funding path is credible before expanding the support matrix?
13. What external integration would prove the resolver is useful independently of dmstudio, and what adoption signal is meaningful enough to prioritize compatibility work?

---

## 13. Success metrics

- Time from install to first image: < 5 minutes on a supported GPU (excluding download time).
- **Detection corpus and gates:** On the versioned, provenance-noted, held-out corpus defined in §9, report precision, recall, abstention rate, and coverage separately by architecture, source, and file type. Precision is correct supported classifications divided by all non-abstained supported classifications; recall is correct supported classifications divided by fixtures whose expected label is supported; abstention rate is abstentions divided by all fixtures. Meet the D1/D2 classification targets in §9, with zero confident false positives. Expected unknown or ambiguous fixtures must abstain; report their abstentions separately and never count them as supported classifications.
- **Resolution release gate:** At least 95% of eligible held-out test bundles resolve all required components with zero manual component selection. The denominator is all bundles in the corpus whose ground-truth architecture is in the validated supported set and whose source is supported for the release; an abstention, unresolved dependency, or failed resolution is not a success. For initial base-model resolution, source scope is local import and Hugging Face discovery. The CivitAI LoRA path is separate; report its coverage separately rather than broadening this base-model claim. Unknown, ambiguous, and out-of-scope fixtures are excluded from this denominator and must not be counted as successes.
- **Hardware-fit estimates (advisory):** Every model with known file sizes shows a fit estimate (Likely fits / Tight / Likely too large / Can't estimate) that is labeled as an estimate and never blocks downloads or generation. Track OOMs observed on the release matrix as a quality signal, not a release gate; any OOM must be recoverable (NFR-3). Exact measured profiles are optional supporting evidence. The measured OOM-rate gate was removed on 2026-10-31 by owner direction ([ADR-018](decisions/0018-advisory-fit-estimates.md)).
- New architecture support latency after sd.cpp support lands: < 2 weeks.
- Resolver adoption: at least one independent integration or external contributor using the published library/spec by the ecosystem phase; track recipe contributions, review latency, and stale/deprecated recipe rate.
- Sustainability: every supported release-critical area has a named primary maintainer and backup, and each advertised platform/GPU combination has a documented test owner and test evidence.

---

## 14. References

- stable-diffusion.cpp — https://github.com/leejet/stable-diffusion.cpp
- diffusion-rs (Rust bindings) — https://github.com/newfla/diffusion-rs
- llama.cpp — https://github.com/ggml-org/llama.cpp
- Amuse v3.7.0 (sd.cpp backend) — https://github.com/saddam213/AmuseAI/releases/tag/v3.7.0
- Stability Matrix — https://github.com/LykosAI/StabilityMatrix
- zig-ai — https://github.com/ddalcu/zig-ai
- KoboldCpp — https://github.com/LostRuins/koboldcpp
- Amuse (AmuseAI) — https://github.com/saddam213/AmuseAI
- Draw Things downloads / release notes — https://drawthings.ai/downloads/
- LocalAI — https://github.com/mudler/LocalAI
- SwarmUI — https://github.com/mcmonkeyprojects/SwarmUI
- InvokeAI — https://github.com/invoke-ai/InvokeAI
- Wan2GP — https://github.com/deepbeepmeep/Wan2GP
- ComfyUI Desktop — https://comfy.org/download
- Ollama image generation (experimental) — https://ollama.com/blog/image-generation
- Hugging Face Hub API — https://huggingface.co/docs/hub/api
- CivitAI API — https://developer.civitai.com/docs/api/public-rest
