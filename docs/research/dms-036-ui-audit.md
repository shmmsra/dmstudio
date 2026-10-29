# DMS-036 — UI/UX audit and design foundation

**Started**: 2026-10-29
**Status**: In progress; owner passed native review of the list/detail and fit placement; overall visual acceptance pending
**Owner**: Shivam

## Scope and evidence

This audit follows the DMS-001 first-release boundary: help a technically
curious desktop user discover or import a supported image model, understand its
required files and hardware fit, download it, and produce a repeatable image
without managing Python environments or assembling model components manually.
It does not expand that boundary or claim support for unvalidated models.

The current-app review is based on `apps/desktop/src/App.tsx`,
`ModelSetup.tsx`, `styles.css`, and `App.test.tsx`, plus three native-app
screenshots supplied by the owner on 2026-10-29. They show Models (16:59:20),
Generate (16:59:22), and Settings (16:59:24), with the core available and the
generation worker unavailable. The screenshot attachments remain in this
session; they are not copied into tracked source. They establish the visible
layout and copy in that state, not keyboard behavior, contrast compliance,
download behavior, or a usability study. A browser preview was attempted, but a
regular browser has no Tauri IPC and renders the generic core-connection error;
that state is not representative of the native app and is not accepted as
product screenshot evidence. Other native states and interaction review remain
pending.

Competitor evidence below uses project landscape research, first-party
product documentation/marketing pages available on 2026-10-29, and
owner-supplied screenshots captured on 2026-10-29. The screenshots do not show
application version numbers, and no interaction was performed in those
applications during this pass. Where evidence is product copy or documentation
rather than a direct screen, that distinction is explicit. Competitor names,
assets, and visual identity are references for independent design, not
material to copy.

## Initial current-app findings

| Priority | Finding                                                                                                      | Evidence                                                                                                                                                                                                                                                               | Direction to explore                                                                                                                                                                                                          |
| -------- | ------------------------------------------------------------------------------------------------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| P1       | The Models view does not lead with the user's goal or a strong next action.                                  | `App.tsx` renders a generic “Workspace / DM Studio” header, then “Models” and “Review model dependencies”; there is no model discovery or library screen yet.                                                                                                          | Make the first-run path explicit: discover/import, understand a model, review required files, then create. Use helpful empty states rather than implementation-milestone text.                                                |
| P1       | Internal health and measurement details compete with the model task.                                         | The default screen exposes core/worker state, raw capability strings, fit evidence/limitations, memory pools, and detailed device values. A “Exact reference workload” disclosure already hides hashes and a prompt, which is a useful progressive-disclosure pattern. | Keep health/recovery available but quiet; present fit as a concise, contextual status with a plain-language explanation, and move diagnostic evidence into details. Never hide uncertainty or imply an unmeasured model fits. |
| P1       | The app exposes internal vocabulary and roadmap language.                                                    | “Core”, “worker”, “recipe”, “checkpoint”, “capabilities”, “Reference check”, and “Local model import and Hugging Face search are part of DMS-013” appear in the visible UI.                                                                                            | Translate implementation terms into user language; explain “experimental”, missing files, and unknown fit in context. Replace ticket references with user-oriented next steps.                                                |
| P1       | Two primary destinations are visibly unfinished.                                                             | Generate says generation will be available when the worker is ready; Settings says settings will be available in a later milestone. The worker-unavailable state tells users to configure a local worker and native bridge.                                            | Design an intentional first-run/setup state and clear readiness path. Do not promise generation until the runtime is configured; avoid asking ordinary users to configure developer artifacts without a guided flow.          |
| P2       | Model and hardware information is presented as text-heavy technical detail instead of a scannable workspace. | Catalog recipes, component plans, license text, sources, status, size, hardware evidence, and memory values are rendered in nested text sections/lists; no model imagery, visual grouping by task, or library cards exist.                                             | Explore cards and clear sections for identity, availability, license, fit, and action. Preserve precise details behind disclosures and never let decoration substitute for status evidence.                                   |
| P2       | The UI's responsive navigation sacrifices visible labels on narrow windows.                                  | At widths up to 640px, the sidebar shrinks to 4.5rem and text is clipped/hidden; button accessible names remain, but the controls have no visible icon/label treatment.                                                                                                | Test actual narrow and resized windows; use a deliberate compact navigation pattern with visible affordances, focus indication, and no clipped text.                                                                          |
| P2       | License and download safety are sound foundations but use technical phrasing.                                | License hint is displayed as a raw identifier (for example `creativeml-openrail-m`); download requires explicit checkbox confirmation and the UI separates downloading, verification, and saving.                                                                      | Keep consent, source, and verification visible. Humanize license names/restrictions and make the consequences clear without removing the explicit review gate.                                                                |

### Existing behaviors to preserve

- The user must review dependencies and explicitly confirm before downloading.
- License hints are shown before download.
- Progress distinguishes transfer, SHA-256 verification, and saving.
- Errors are surfaced and retry is available where recovery is safe.
- Hardware fit can remain `Unknown`; unsupported or unmeasured combinations are
  not presented as supported.
- Exact workload hashes and measurement detail are already disclosed
  progressively rather than placed in the primary task flow.

### Native screenshot findings — 2026-10-29

The supplied screens confirm that the problem is task hierarchy and use of
space, not merely the choice of dark colors.

| Priority | Observed issue                                                                                         | Screenshot evidence                                                                                                                                                                                                           | Redesign response                                                                                                                                                                                                                                                                                |
| -------- | ------------------------------------------------------------------------------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| P1       | The warning is the strongest visual element on every page, but provides no direct next action.         | The same large amber worker-unavailable panel appears above Models, Generate, and Settings. It asks users to configure a worker and native bridge.                                                                            | Keep unavailability explicit, with concise wording and accessible setup details. Make the full blocking explanation prominent where generation is attempted; do not make unrelated model review feel unusable. A working installer/setup action is not available yet and must not be fabricated. |
| P1       | The screen reads like a centered documentation page rather than an application workspace.              | A wide sidebar, large main-area inset, repeated “Workspace / DM Studio” heading, and padded outer card consume space before any task content. Models reaches hardware information only near the bottom of the visible window. | Use a compact page-specific header, restrained navigation, and task-sized sections. Remove repeated branding and the enclosing card where it contributes no hierarchy.                                                                                                                           |
| P1       | Developer diagnostics appear before useful model content and recur on every page.                      | Raw `core.health`, `hardware.fit`, and other capability names occupy a text block in all three screenshots. Models places it before the download card.                                                                        | Move raw capabilities and technical evidence into an explicit diagnostics disclosure, preserving errors and recovery guidance in context.                                                                                                                                                        |
| P1       | The Generate screen offers no productive next step and overstates what worker setup alone will unlock. | The main card says image generation will become available when the worker is ready; there is no creation UI yet.                                                                                                              | Explain the current product boundary honestly and offer navigation to the working model-review flow. Do not show functional-looking generation controls before DMS-026 implements them.                                                                                                          |
| P2       | The real model action has weaker visual emphasis than headings, warnings, and surrounding text.        | “Review dependencies” is a small neutral button inside another bordered card; the license identifier and roadmap paragraph dominate the model section.                                                                        | Give the model identity and next action a clear hierarchy, keep experimental/license information visible, and explain required files in plain language. Use an intentional fallback graphic rather than inventing model preview imagery.                                                         |
| P2       | The sparse pages and long Models page use the same large-container pattern despite different tasks.    | Generate and Settings leave most of the window unused; Models continues below the fold.                                                                                                                                       | Size empty states intentionally and make Models scannable rather than squeezing all views into the same padded card. Empty space should support a focal point, not just surround a placeholder.                                                                                                  |

These are screenshot-backed findings for the worker-unavailable state. Transfer,
verification, saving, connection failure, keyboard focus, and narrow-window
behavior still need separate review. No additional competitor screenshots are
needed to start a concrete redesign proposal.

## Competitor comparison — evidence reviewed

This is a product-pattern comparison, not a feature-parity claim. Product
documentation can show which tasks and safeguards are represented; it does not
establish that every interaction or visual detail is successful. Owner-supplied
screenshots are retained locally under `tmp/screenshots/{lmstudio,stability-matrix,zig-ai}/`;
these untracked images are evidence for this audit, not deliverables to commit.

| Product              | Evidence reviewed                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      | Useful pattern to evaluate                                                                                                                                                                                 | Caution / relevance                                                                                                                                                                                                                                                                                                                                                   |
| -------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **LM Studio**        | Owner supplied Library, Model Search, and Chat screens (3 screenshots in `tmp/screenshots/lmstudio/`; version not visible). The Model Search screenshot has query/results at left, a selected-model detail panel at right, visible quantization/size, and a “Full GPU Offload Possible” badge. The Library has a searchable model table and persistent details pane. The project landscape also records model discovery and fit badges (`docs/dmstudio-product-vision.md` §5.2–5.4). The live official homepage now presents “Bionic” as an agent product, so it is not evidence for the desktop model-browser screen.                                                                                                                 | Model Search is a strong task-level reference: results, model explanation, file/quantization choice, size, fit, and download are visible together. Library and Search are clearly distinct destinations.   | Dense metadata and the selected-model pane work for technical users; adapt the hierarchy and fit honesty, not the LLM-specific labels, exact layout, or branding. Confirm current release/version with the owner before finalizing screenshot attribution.                                                                                                            |
| **Zig-AI**           | Owner supplied Image Generation, Models, and Settings screens (3 screenshots in `tmp/screenshots/`; version not visible). The generation view uses a left task rail, model selector, compact prompt/steps/guidance, a large output region, and a visually secondary Advanced toggle; status sits at the bottom of the rail. The Models view uses categories and “Get” actions with component hints. Current [README and screenshot gallery](https://github.com/ddalcu/zig-ai) describe a native app with light/dark themes and a Hugging Face model browser. The project feasibility review calls it a proof of concept ([DMS-002 evaluation](dms-002-zig-ai-evaluation.md)).                                                          | The supplied generation screen is the clearest reference for reducing visible controls while giving the image/result area room. It keeps the primary creation action obvious and advanced detail optional. | The screenshot still exposes extra non-v1 areas (video, audio, MCP, logs), and its generation screen is a particular product’s implementation. Its architecture/UI are not a code, asset, or identity source; DM Studio remains independent.                                                                                                                          |
| **Stability Matrix** | Owner supplied Packages, Inference, and Model Browser screens (3 screenshots in `tmp/screenshots/`; version not visible). The Model Browser uses source tabs, search/filter controls, and a preview-led card grid; Inference has configurable model/workflow/sampler controls, prompt, and output in adjacent columns. Current [documentation index](https://github.com/LykosAI/StabilityMatrix/blob/main/docs/README.md), [first-image guide](https://github.com/LykosAI/StabilityMatrix/blob/main/docs/inference/text-to-image.md), and [Checkpoint Manager guide](https://github.com/LykosAI/StabilityMatrix/blob/main/docs/checkpoint-manager/overview.md) cover model browsing, local imports, inference, and package management. | The screenshot grid makes discovery visually scannable; source tabs/filters help orient catalog browsing. The separate package-management surface makes the backend prerequisite explicit.                 | The inference surface is dense and exposes many backend parameters simultaneously; do not copy that as the default. Its documented import default moves the original unless changed to Copy, and workflows can require a separate ComfyUI package plus companion files. Preserve originals by default and avoid backend folder taxonomy as the primary model concept. |
| **Draw Things**      | Official [product site](https://drawthings.ai/) describes prompt-to-image, an infinite canvas, editing, local model downloads, and offline use; its [downloads/release notes](https://drawthings.ai/downloads/) show ongoing interface and model changes. The product vision describes it as a mature native Apple app. No owner screenshot was supplied.                                                                                                                                                                                                                                                                                                                                                                              | Evaluate the creative framing, visual-first feedback, and how generation, editing, and canvas space fit together.                                                                                          | Apple-only experience is not a cross-platform template, and DM Studio’s approved first-release boundary is narrower. The website and release notes are not a direct walkthrough of the desktop UI.                                                                                                                                                                    |
| **DiffusionBee**     | Official [product site](https://diffusionbee.com/) presents an “AI canvas” for prompts plus human drawing/editing and local/offline use; it includes a canvas screenshot. No owner screenshot was supplied.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            | Evaluate a friendly creative workspace that gives users a visible result and invites iteration rather than foregrounding runtime configuration.                                                            | The site is marketing material, not proof of current release behavior or model breadth. Training/editing claims are outside the first-release scope for DM Studio.                                                                                                                                                                                                    |
| **ComfyUI Desktop**  | Official [Comfy Desktop overview](https://docs.comfy.org/installation/desktop/overview) includes setup screenshots and describes first-run Cloud/Local choice, terms, recommended install, hardware-aware guidance, and independent instances. The project vision notes that ComfyUI itself is node-graph-first. No owner screenshot was supplied.                                                                                                                                                                                                                                                                                                                                                                                     | Make consequential setup choices explicit, explain defaults, preserve the ability to review settings, and use hardware-aware recommendations without silently selecting for the user.                      | The desktop app installs/manages a node-based Python environment. Node graphs and extension/configuration surface are explicitly not the target first-run experience for DM Studio.                                                                                                                                                                                   |

The existing landscape analysis remains the broader product-level comparison:
[`dmstudio-product-vision.md` §§4–5](../dmstudio-product-vision.md#5-gap-analysis).
It already includes Stability Matrix and supports learning from its catalog UI
while distinguishing DM Studio's independent resolver and native runtime.

### Screenshot-based synthesis

The strongest complementary patterns in the supplied set are:

- **Zig-AI for Create**: one primary prompt area, compact basic controls,
  large output canvas, and advanced controls collapsed by default.
- **Stability Matrix for Discover**: image-rich result cards, source filters,
  and clear catalog-vs-installed destinations. Its generation panel is a
  counterexample for default complexity.
- **LM Studio for model detail**: searchable library, selection-driven
  details, and a visible fit/download decision. Its metadata density should be
  reduced for DM Studio's less technical first-use path.

The common design opportunity is not to copy a competitor shell, but to give
DM Studio a visual-first creative home, keep discover/library and create as
distinct user tasks, and surface only the next useful decision at each step.
For DM Studio, dependency review, license, safe hardware-fit claims, and
verification remain visible parts of that flow.

## Selected direction and proposal

On 2026-10-29 the owner selected **Hybrid creative-first studio** as the
direction to develop. The direction is accepted at a high level in
[ADR-014](../decisions/0014-creative-first-desktop-experience.md). It combines
the simplicity of a creation-first workspace with separate visual discovery
and model-library tasks:

The owner wants the experience to feel **simple, elegant, intuitive, and
classy**, and prefers to refine the proposal after reviewing the actual DM
Studio UI. Treat these as qualitative design goals; they do not choose a
palette, typography, or component library.

- **Create** centers the prompt and image result. Show only a model/readiness
  summary and essential controls by default; expose advanced parameters on
  demand.
- **Discover** helps users evaluate supported models visually before choosing
  one. **My Models** presents imported and downloaded models with clear
  readiness.
- **Model details** explain source, license, architecture where known, fit
  status, and required components. Preserve the explicit review/confirmation
  gate and display unknown fit honestly.
- **Gallery** and **Settings** remain dedicated destinations, without
  implying their future functionality is already implemented.

### Proposed information architecture

**Primary navigation**: Create, Discover, My Models, Gallery; Settings is
available as a quieter utility destination. Exact ordering and labels remain
open to prototype review.

**First-image journey**:

1. Choose a model in Discover or import a local file/folder in My Models.
2. Read its supported/unknown status, license, fit, and required components.
3. Explicitly confirm any download; show transfer, verification, and saving as
   distinct stages.
4. Enter Create with the selected model and safe recipe defaults; keep advanced
   settings collapsed.
5. Generate and return to the saved result in Gallery with an option to rerun.

If model fit is unknown, explain what is unmeasured and do not claim validated
fit. Unknown fit alone does not block model ingestion or download.
If the worker is unavailable, give the next user-actionable setup step rather
than displaying implementation capability strings.

### Representative screen wireframes

These are structural wireframes, not pixel-accurate visuals. They show the
selected mental model and user-facing hierarchy only; they do not choose a
palette, component library, icon set, or final interaction details.

**Shared navigation**

```text
┌──────────────────┐
│ DM Studio        │
│                  │
│  Create          │
│  Discover        │
│  My Models       │
│  Gallery         │
│                  │
│  Settings        │
│  Device status   │
└──────────────────┘
```

**Create — default empty state / first run**

```text
┌──────────────────────────────────────────────────────────────────────┐
│ Create                                      Model: Choose a model  ▾ │
│                                                                      │
│ ┌─────────────────────────────┐  ┌────────────────────────────────┐ │
│ │ Describe your image         │  │                                │ │
│ │ [ Prompt                    ]  │  │         Your image            │ │
│ │                             │  │                                │ │
│ │ More settings  ▸            │  │       No image yet              │ │
│ │                             │  │       Choose a model to start   │ │
│ │ [ Choose a model ]          │  │                                │ │
│ └─────────────────────────────┘  └────────────────────────────────┘ │
└──────────────────────────────────────────────────────────────────────┘
```

When a model is selected, the model selector becomes a compact readiness and
fit summary. If fit is unknown, it remains explicit and opens details. Advanced
controls stay available without competing with prompt and result.

**Discover — visual catalog**

```text
┌──────────────────────────────────────────────────────────────────────┐
│ Discover image models                          Search models…       │
│ Hugging Face    Supported architectures    Sort ▾                   │
│                                                                      │
│ ┌──────────────────┐ ┌──────────────────┐ ┌──────────────────┐     │
│ │ Preview / icon   │ │ Preview / icon   │ │ Preview / icon   │     │
│ │ Model name       │ │ Model name       │ │ Model name       │     │
│ │ Architecture     │ │ Architecture     │ │ Architecture     │     │
│ │ License · Fit    │ │ License · Fit    │ │ License · Fit    │     │
│ │ [View details]   │ │ [View details]   │ │ [View details]   │     │
│ └──────────────────┘ └──────────────────┘ └──────────────────┘     │
└──────────────────────────────────────────────────────────────────────┘
```

Model details should be a focused review surface: source and files, license,
detected support/fit with evidence or uncertainty, required components, then
the explicit download confirmation. Never imply every result is supported.

**My Models — local library**

```text
┌──────────────────────────────────────────────────────────────────────┐
│ My Models                         [ Import files or folders ]       │
│ Search library…      All ▾     Ready ▾                               │
│                                                                      │
│ ┌──────────────────────┐ ┌──────────────────────┐                  │
│ │ Model preview / icon │ │ Model preview / icon │                  │
│ │ Name · architecture  │ │ Name · architecture  │                  │
│ │ Ready / Needs files  │ │ Fit not measured     │                  │
│ │ [Details] [Create]   │ │ [Details] [Create]   │                  │
│ └──────────────────────┘ └──────────────────────┘                  │
└──────────────────────────────────────────────────────────────────────┘
```

Imports preserve originals by default. Status labels should describe what a
user can do next, not expose internal resolver states without explanation.

**Gallery and Settings — future-screen concepts**

Gallery uses visual result cards with a clear path to inspect settings or rerun;
it must distinguish unavailable/changed model references instead of silently
substituting. Settings groups ordinary preferences and storage separately from
advanced diagnostics. These concepts define design continuity only; their
features remain in later tickets.

## First implementation pass

The owner approved a concrete first-pass plan on 2026-10-29 after reviewing the
native screenshots. It modifies the existing React/CSS UI, its tests and HTML
theme metadata, and the directly related design/runbook/tracker documents.
No new dependency, component library, IPC contract, or backend feature is added.
This is a working UI for owner review, not final visual approval.

### Reusable visual and interaction foundation

`apps/desktop/src/styles.css` is the source of truth for token values and
responsive rules. Use its semantic tokens rather than hard-coding colors in
future components.

| Area                  | First-pass convention                                                                                                                                                                                                                                                                                                                                                                                          |
| --------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Color and themes      | Neutral graphite canvas and surfaces; one muted lavender accent for selection, focus, and the primary action. Light mode follows the system preference through `prefers-color-scheme`. Semantic `--warning`, `--error`, and `--success` colors supplement explicit text, never replace it.                                                                                                                     |
| Typography            | Native system sans-serif; 14px root, restrained heading scale, normal-case labels, short explanatory copy. No downloaded fonts. Zoom and long text must reflow.                                                                                                                                                                                                                                                |
| Spacing and shape     | A 4px-based spacing rhythm; 12px surface corners and 7px control corners. Separate meaningful groups, not nested cards for every text block.                                                                                                                                                                                                                                                                   |
| Navigation and layout | Models opens to a compact model list, then an explicit model detail view with a return action. Create is an honest unavailable-feature state; Settings is a quieter utility. At 800px and below, the sidebar becomes an icon-and-label rail; at 480px and below, it becomes a top row. Labels remain visible. Model details and technical disclosures use the full content width rather than a narrow sidebar. |
| Controls              | Use `.button-primary` for the next executable action, `.button-secondary` for review-again/retry, and native checkbox, progress, and details controls. **Show/Hide required files** changes visibility without refreshing the plan; **Review again** refreshes it explicitly. No fake search/import/install controls or inactive destination placeholders.                                                     |
| Iconography           | Small original outline SVG navigation icons, an abstract model identity fallback, and a restrained Create empty-state motif. No competitor assets or fabricated model outputs.                                                                                                                                                                                                                                 |
| Disclosure            | Sources, license, and recipe-matched reference fit remain in model detail; full fit evidence is under **Reference fit details**, with hashes one level deeper. Settings holds device-wide hardware facts under **Device profile**, not a duplicate fit report. Raw capabilities are in Settings → **Advanced diagnostics**. Runtime configuration state remains visible beside **Generation setup details**.   |
| Safety and states     | Explicit review/confirmation before download; downloading, verifying, saving, success, and error remain distinct. Loading and empty catalogs are explicit; catalog failures have retry. Unknown fit never blocks model-file download. A completed file download does not imply generation readiness.                                                                                                           |
| Accessibility         | Skip link, one active page heading, named navigation, `aria-current`, visible two-pixel focus outline, text status labels, live progress/success/error feedback, and native disclosure/checkbox keyboard behavior. No motion is required to understand a state. Native keyboard/screen-reader review remains pending.                                                                                          |

Model review stays mounted while navigating, so switching to Settings or Create
does not reset confirmation/review state or hide an in-flight download from the
returning Models view. This is in-session continuity, not new persistence:
verified file persistence still comes from the existing registry.

## Second interaction pass — model selection and detail

The owner reviewed the first pass and identified that the large model card
expanded in place without an obvious way back, while a separately aligned
hardware card implied a relationship it did not establish. Opening technical
details in that narrow card also made them difficult to read. The owner
approved a list-to-detail structure on 2026-10-29.

The second pass implements that structure:

- Models is a compact list. **View <model>** opens a distinct detail view with
  an explicit **Back to models** action.
- File review is a separate **Show/Hide required files** disclosure.
  **Review again** remains a distinct refresh action.
- The model detail shows a compact reference-fit summary only when its recipe
  ID matches the model. It names the model and exact resolution, and does not
  imply installed files or generation readiness.
- Device-wide hardware facts remain in Settings → **Device profile**. The full
  reference-fit report is in the matching model detail, so its status,
  evidence, and limitations answer a model-specific question in one place.
- Model detail components remain mounted when hidden, preserving review,
  consent, transfer, verification, saving, success, and error state when
  returning to the model.

This is an interaction and hierarchy correction, not a feature expansion. It
does not add catalog search/import, generation, or a setup installer. The
owner's native visual and interaction acceptance remains pending.

After reviewing this structure, the owner agreed that model-specific fit status
and evidence should be coupled to the matching model detail, while Settings
should contain device facts only. The implementation now keeps the complete
reference-fit report in model detail behind its disclosure and gives Settings
a **Device profile** with hardware details. This avoids duplicating fit
information or implying that a global Settings panel belongs to every model.

### Guidance for the next feature tickets

| Ticket  | Carry this foundation forward                                                                                                                                                                                                                                                                                                                               |
| ------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| DMS-013 | Add real discovery/import controls when their backend is implemented. Separate finding a model from local-file management; reuse the model identity, source/license, required-files review, honest uncertainty, confirmation, and transfer states. Real preview metadata can replace the abstract fallback when available.                                  |
| DMS-026 | Replace the Create empty state with a prompt-and-result workspace. Model choice and essential generation settings are primary; seed and advanced controls are secondary. Runtime blockers belong beside the attempted action, not above every page. Keep queue/loading/cancel/error states distinct and never infer readiness from file availability alone. |
| DMS-027 | Make saved images primary, with metadata and rerun actions in selected-item details. Use the same surfaces, spacing, focus, empty/error states, and responsive rules; do not make a diagnostics dashboard out of the gallery.                                                                                                                               |

### Evidence and remaining review

The first-pass browser checks use the real frontend with **simulated Tauri
responses**, not a connection to the native webview. They cover all three
destinations at 320, 480, 640, 800, 1024, 1440, and 1920 CSS pixels in both
themes, including expanded file review, with no horizontal overflow in those
42 combinations. Keyboard checks cover the skip link and native disclosure
activation. Simulated download interaction covers consent, navigation away and
back, verification, saving, and cached success. UI regressions also cover list/detail/back navigation, independent file-plan
collapse and refresh, matching/mismatching reference-fit association,
loading/empty/catalog-error retry, core retry, measured/unknown reference fit,
and listener/download errors.

Nine text token/background pairs were calculated in each theme; all exceed
4.5:1 (lowest checked: 5.07:1, muted text on the light canvas). This is a bounded
palette check, not an accessibility certification or a native screen-reader
test. Local screenshots and gate logs are under ignored `tmp/dms036-ui/`;
they are browser evidence unless explicitly labeled native.

The first-pass native macOS `make check` passed with 99 product Rust tests and
18 UI tests; the latest full gate passed with 99 Rust tests and 21 UI tests.
`npm run tauri dev` built and launched the native desktop process with the
redesigned frontend. The owner confirmed the list/detail and model-specific fit
placement in native review. Overall visual acceptance and review of remaining
states are still pending.

## Next audit work

- Native Models, Generate, and Settings screenshots with an unavailable worker
  have been reviewed. Inspect the remaining native loading, model-review,
  download/verification, error, keyboard, and narrow-window states separately.
  Do not use a browser-without-Tauri screenshot as product evidence.
- Confirm competitor screenshot attribution/version where possible. Owner
  screenshots now cover LM Studio Library/Model Search/Chat, Stability Matrix
  Packages/Inference/Model Browser, and Zig-AI Image Generation/Models/Settings;
  version numbers are not visible in the supplied images.
- Review the running redesigned UI with the owner using the DMS-036 manual
  runbook. Confirm native theme changes, keyboard focus, reference details,
  cached-file persistence, unavailable/error states, and resized windows.
- Refine visual details from the owner's actual-app feedback. The future-screen
  wireframes remain guidance, not authorization for their feature work.

## Sources

- [DM Studio product vision — landscape and first-release user boundary](../dmstudio-product-vision.md#5-gap-analysis), checked 2026-10-29.
- [Zig-AI README and screenshot gallery](https://github.com/ddalcu/zig-ai), checked 2026-10-29.
- [Stability Matrix documentation](https://github.com/LykosAI/StabilityMatrix/blob/main/docs/README.md), [text-to-image guide](https://github.com/LykosAI/StabilityMatrix/blob/main/docs/inference/text-to-image.md), and [Checkpoint Manager guide](https://github.com/LykosAI/StabilityMatrix/blob/main/docs/checkpoint-manager/overview.md), checked 2026-10-29.
- [Draw Things product site](https://drawthings.ai/) and [downloads/release notes](https://drawthings.ai/downloads/), checked 2026-10-29.
- [DiffusionBee product site](https://diffusionbee.com/), checked 2026-10-29.
- [Comfy Desktop overview](https://docs.comfy.org/installation/desktop/overview), checked 2026-10-29.
- [LM Studio official homepage](https://lmstudio.ai/), checked 2026-10-29; the live homepage describes Bionic and does not provide direct evidence for the model-browser UI.
