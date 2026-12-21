import { useEffect, useId, useRef, useState, type ReactNode } from "react";
import {
  checkCivitaiFiles,
  retainCivitaiExampleAsSource,
  checkHuggingFaceFiles,
  confirmDependencyDownload,
  enqueueCivitaiDownload,
  enqueueHuggingFaceDownload,
  getCivitaiModel,
  getCivitaiVersionExamples,
  getGenerationOptions,
  getHuggingFaceModel,
  getHuggingFaceDescription,
  CivitaiVisibilityError,
  MatureCatalogHiddenError,
  openCivitaiModelPage,
  openHuggingFaceModelPage,
  prepareCivitaiExampleRerun,
  removeLocalFile,
  revealLocalModelFile,
  reviewLocalFileRemoval,
  type CatalogRecipe,
  type CivitaiExampleImage,
  type CivitaiExampleRerunPreparation,
  type CivitaiFile,
  type CivitaiModel,
  type CivitaiVersion,
  type CivitaiVersionExamples,
  type CivitaiExampleRerunPrefill,
  type DependencyPlan,
  type DependencyRole,
  type DependencyStatus,
  type DownloadJob,
  type FileRemovalReview,
  type HardwareFitResponse,
  type HuggingFaceModel,
  type LocalImport,
  type ModelBookmark,
  type ModelBookmarksResponse,
  type RecipeGatedAccess,
  type RecipeSamplePrompt,
  type GenerationModel,
  type GenerationSettings,
  type SavedSetup,
  type SetupTemplate,
  type RemoteFileCompatibility,
} from "./core";
import { setupRoleLabels } from "./SetupEditor";
import {
  BookmarkButton,
  civitaiBookmark,
  huggingFaceBookmark,
  isBookmarked,
  type BookmarkControls,
} from "./ModelBookmarks";
import {
  describeModelKind,
  activeJobStatuses,
  downloadStatusLabel,
  errorMessage,
  fileState,
  formatBytes,
  isDownloadedFile,
  isInpaintingOnlyCheck,
  planDownloadBytes,
  remoteStatusLabel,
  retryableJobStatuses,
  usabilityExplanation,
} from "./modelLabels";
import {
  FitEstimateBadge,
  FitEstimateSummary,
  useFitEstimates,
} from "./FitEstimate";
import ConfirmDialog from "./ConfirmDialog";
import ImageDetailDialog from "./ImageDetailDialog";
import ModelDescription from "./ModelDescription";
import {
  CachedSetupCapabilities,
  useCachedSetupModel,
} from "./SetupCapabilities";
import type { SetupCapabilityCache } from "./setupCapabilityCache";
import { useToast } from "./Toasts";

const MAX_FILE_ESTIMATES = 200;

interface FileControls {
  focusedFile?: { sourcePath: string; remotePath?: string };
  jobs: DownloadJob[];
  jobActionId: string | null;
  onJobAction: (job: DownloadJob, action: "cancel" | "retry") => void;
  removalBlocked: boolean;
  usedBy: (item: LocalImport) => CatalogRecipe[];
  onCreate: (item: LocalImport) => void;
  onOpenRecipe: (id: string) => void;
  onRemoved: (message: string) => void;
}

function InlineLocalFile({
  item,
  controls,
  remotePath,
}: {
  item: LocalImport;
  controls: FileControls;
  remotePath?: string;
}) {
  const focused =
    controls.focusedFile?.sourcePath === item.sourcePath &&
    (!remotePath ||
      !controls.focusedFile.remotePath ||
      controls.focusedFile.remotePath === remotePath);
  const [expanded, setExpanded] = useState(focused);
  const details = useRef<HTMLDetailsElement>(null);
  useEffect(() => {
    if (!focused) return;
    details.current?.querySelector("summary")?.focus({ preventScroll: true });
    details.current
      ?.closest(".model-file-card")
      ?.scrollIntoView?.({ block: "nearest" });
  }, [focused]);
  return (
    <details
      className="inline-file-details"
      ref={details}
      open={expanded}
      onToggle={(event) => setExpanded(event.currentTarget.open)}
    >
      <summary aria-label={`Local file details for ${item.displayName}`}>
        Local file details
      </summary>
      {expanded && (
        <LocalFileDetail
          embedded
          item={item}
          usedBy={controls.usedBy(item)}
          removalBlocked={controls.removalBlocked}
          onCreate={() => controls.onCreate(item)}
          onOpenRecipe={controls.onOpenRecipe}
          onRemoved={controls.onRemoved}
          onClose={() => {}}
        />
      )}
    </details>
  );
}

function FileDownloadStatus({
  job,
  controls,
}: {
  job: DownloadJob;
  controls: FileControls;
}) {
  const active = activeJobStatuses.includes(job.status);
  return (
    <div className="inline-download" aria-label={`${job.displayName} download`}>
      <span role="status">{downloadStatusLabel(job)}</span>
      {active && job.status !== "queued" && (
        <progress
          aria-label={`${job.displayName} progress`}
          max={job.totalBytes ?? 1}
          value={
            job.totalBytes === null
              ? undefined
              : Math.min(job.receivedBytes, job.totalBytes)
          }
        />
      )}
      <span className="muted-copy">
        {formatBytes(job.receivedBytes)} / {formatBytes(job.totalBytes)}
      </span>
      {job.error && (
        <p className="dependency-error" role="alert">
          {job.error}
        </p>
      )}
      {active && job.status !== "cancelling" && (
        <button
          className="button-secondary button-small"
          disabled={controls.jobActionId === job.id}
          onClick={() => controls.onJobAction(job, "cancel")}
          type="button"
        >
          {job.status === "queued" ? "Remove from queue" : "Cancel"}
        </button>
      )}
      {retryableJobStatuses.includes(job.status) && (
        <button
          className="button-secondary button-small"
          disabled={controls.jobActionId === job.id}
          onClick={() => controls.onJobAction(job, "retry")}
          type="button"
        >
          Retry
        </button>
      )}
    </div>
  );
}

function latestJob(
  controls: FileControls,
  matches: (job: DownloadJob) => boolean,
) {
  const matching = controls.jobs.filter(matches);
  const active = matching.find((job) => activeJobStatuses.includes(job.status));
  if (active) return active;
  const job = matching.at(-1);
  return job?.status === "cancelled" ? undefined : job;
}

function OtherLocalFiles({
  imports,
  controls,
  bookmarks,
  kind,
  modelId,
  exclude = [],
}: {
  imports: LocalImport[] | null;
  controls: FileControls;
  bookmarks: ModelBookmarksResponse | null;
  kind: "huggingface" | "civitai";
  modelId: string;
  exclude?: (string | null)[];
}) {
  const hashes = new Set(
    [
      ...(bookmarks?.links
        .filter((link) => link.kind === kind && link.modelId === modelId)
        .map((link) => link.sha256) ?? []),
      ...(bookmarks?.downloadedPages?.find(
        (page) => page.kind === kind && page.modelId === modelId,
      )?.fileHashes ?? []),
    ].map((hash) => hash.toLowerCase()),
  );
  const excluded = new Set(exclude.map((hash) => hash?.toLowerCase()));
  const files =
    imports?.filter(
      (item) =>
        item.sha256 &&
        hashes.has(item.sha256.toLowerCase()) &&
        !excluded.has(item.sha256.toLowerCase()),
    ) ?? [];
  if (!files.length) return null;
  return (
    <section aria-label="Other local files" className="other-local-files">
      <h3>Local files from this model</h3>
      <p className="muted-copy">
        Registered files not in the current catalog listing or selected version.
        Local actions remain available when catalog details cannot be loaded.
      </p>
      <ul className="model-file-list">
        {files.map((item) => (
          <li
            className="model-file-card"
            data-local={item.available}
            key={item.sourcePath}
          >
            <strong className="model-file-name">{item.displayName}</strong>
            <InlineLocalFile item={item} controls={controls} />
          </li>
        ))}
      </ul>
    </section>
  );
}

function ProviderLink({
  provider,
  href,
  onOpen,
  onError,
}: {
  provider: string;
  href: string;
  onOpen: () => Promise<void>;
  onError: (message: string) => void;
}) {
  const label = `View on ${provider}`;
  return (
    <a
      className="model-platform-link detail-provider-link"
      href={href}
      aria-label={label}
      title={label}
      onClick={(event) => {
        event.preventDefault();
        void onOpen().catch((failure: unknown) =>
          onError(errorMessage(failure)),
        );
      }}
    >
      <svg
        aria-hidden="true"
        width="20"
        height="20"
        viewBox="0 0 24 24"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.8"
        strokeLinecap="round"
        strokeLinejoin="round"
      >
        <path d="M14 3h7v7M21 3 10 14M10 3H3v18h18v-7" />
      </svg>
    </a>
  );
}

function totalPlanBytes(plan: DependencyPlan): number | null {
  return plan.components.reduce<number | null>(
    (total, component) =>
      total === null || component.sizeBytes === null
        ? null
        : total + component.sizeBytes,
    0,
  );
}

function formatMemory(bytes: number): string {
  return `${(bytes / 1024 ** 3).toFixed(1)} GiB`;
}

const roleLabels: Record<DependencyRole, string> = {
  checkpoint: "Full checkpoint",
  "diffusion-model": "Diffusion model",
  "text-encoder": "Text encoder",
  "text-encoder-llm": "LLM text encoder",
  "vision-encoder-llm": "LLM vision encoder",
  tokenizer: "Tokenizer",
  vae: "VAE",
  lora: "LoRA adapter",
};

const statusLabels: Record<DependencyStatus, string> = {
  cached: "Stored locally",
  downloadable: "Needs download",
  uncertain: "Compatibility uncertain",
  ambiguous: "Ambiguous",
  unresolved: "Unresolved",
};

function fitStatusLabel(status: HardwareFitResponse["fit"]["status"]): string {
  switch (status) {
    case "fits":
      return "Fits";
    case "fits_with_offload":
      return "Fits with offload";
    case "wont_fit":
      return "Won't fit";
    case "unknown":
      return "Unknown";
  }
}

function isNonCommercialLicense(license: string | null): boolean {
  return (
    license !== null &&
    (/non[- ]commercial/i.test(license) || /(^|[-_])nc([-_.]|$)/i.test(license))
  );
}

export function hasResolverDownloadFormat(filePath: string): boolean {
  return /\.(safetensors|gguf)$/i.test(filePath);
}

export function CloseDetails({ onClose }: { onClose: () => void }) {
  return (
    <button
      aria-label="Close details"
      className="detail-close"
      onClick={onClose}
      type="button"
    >
      <svg
        aria-hidden="true"
        className="detail-close-icon"
        width="20"
        height="20"
        viewBox="0 0 24 24"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.8"
        strokeLinecap="round"
      >
        <path d="m3 3 18 18M21 3 3 21" />
      </svg>
      <span aria-hidden="true" className="detail-back-label">
        ← Back
      </span>
    </button>
  );
}

function DetailHeading({
  id,
  title,
  badge,
  bookmark,
  providerLink,
  actions,
  subtitle,
  onClose,
}: {
  id: string;
  title: string;
  badge?: string;
  subtitle?: string;
  bookmark?: ReactNode;
  providerLink?: ReactNode;
  actions?: ReactNode;
  onClose: () => void;
}) {
  const heading = useRef<HTMLHeadingElement>(null);
  useEffect(() => heading.current?.focus(), []);
  return (
    <div className="detail-heading">
      <div>
        {badge && <span className="type-badge">{badge}</span>}
        <h2 id={id} ref={heading} tabIndex={-1}>
          {title}
        </h2>
        {subtitle && <p className="setup-subtitle">{subtitle}</p>}
      </div>
      <div className="detail-heading-actions">
        {actions}
        {bookmark}
        {providerLink}
        <CloseDetails onClose={onClose} />
      </div>
    </div>
  );
}

const recipePresentation: Record<
  string,
  { subtitle: string; description: string }
> = {
  "stable-diffusion-1-5": {
    subtitle: "General-purpose images at 512 × 512",
    description:
      "A general-purpose starting point for text-to-image experiments, illustrations and portraits. This single-checkpoint setup defaults to 512 × 512 and can serve as a base for compatible SD 1.5 LoRAs. Use it when you want to explore prompts before choosing a more specialized style.",
  },
  "stable-diffusion-xl": {
    subtitle: "General-purpose images at 1024 × 1024",
    description:
      "A general-purpose SDXL base for larger compositions, illustrations and portraits. This single-checkpoint setup defaults to 1024 × 1024 and can serve as a base for compatible SDXL LoRAs. Use it for higher-resolution prompt experiments; memory requirements depend on your device and settings.",
  },
  "flux-1-schnell": {
    subtitle: "Four-step generation with a multi-file FLUX stack",
    description:
      "A distilled FLUX.1 setup that defaults to four sampling steps with guidance fixed at 1. It combines diffusion weights, CLIP-L and T5 text encoders, and a VAE. Use it for short-step text-to-image experiments; fewer steps do not guarantee faster runs or lower memory use on every device.",
  },
  "moss-image-base": {
    subtitle: "Experimental MOSS-Image Base",
    description:
      "A pinned Q4_K diffusion model with Qwen3.5 text encoder, FLUX.2 VAE and tokenizer. The default is 512 × 512 with 20 steps and guidance 3. On an Apple silicon Mac with Metal, choose a source image for image-to-image or add a mask for inpainting. Compatible LoRAs can be selected in Create; adapters with unknown compatibility are marked but not blocked.",
  },
  "moss-image-sft": {
    subtitle: "Experimental MOSS-Image SFT",
    description:
      "The SFT variant uses a pinned Q4_K diffusion model and shares the Qwen3.5 text encoder, FLUX.2 VAE and tokenizer with MOSS-Image Base. The default is 512 × 512 with 20 steps and guidance 3. On an Apple silicon Mac with Metal, choose a source image for image-to-image or add a mask for inpainting. Compatible LoRAs can be selected in Create; adapters with unknown compatibility are marked but not blocked.",
  },
  "krea-2-raw": {
    subtitle: "Experimental Krea 2 Raw text-to-image",
    description:
      "A pinned Q4_K_M diffusion model with Qwen3-VL text encoder and Wan 2.1 VAE. Raw is primarily a fine-tuning base. The default is 512 × 512 with 52 steps and guidance 3.5. LoRA, image-to-image and inpainting are not yet supported. Review the Krea 2 Community License and gated access requirements before use.",
  },
  "krea-2-turbo": {
    subtitle: "Experimental Krea 2 Turbo",
    description:
      "A pinned Q4_K_M diffusion model sharing the Qwen3-VL text encoder and Wan 2.1 VAE with Raw. The default is 512 × 512 with eight steps and guidance 1. On an Apple silicon Mac with Metal, choose a source for image-to-image or add a mask for inpainting; Turbo is not a dedicated inpainting model, so expect visible seams and keep its default settings. LoRAs are not yet supported. Review the Krea 2 Community License and gated access requirements before use.",
  },
  "qwen-image": {
    subtitle: "Experimental original Qwen-Image text-to-image",
    description:
      "A pinned Q4_K_M diffusion model with Qwen2.5-VL text encoder and Qwen-Image VAE. The default is 512 × 512 with 20 steps and guidance 2.5. LoRA, image-to-image and inpainting are not yet supported.",
  },
  "qwen-image-2-1": {
    subtitle: "Experimental Qwen-Image 2.1 text-to-image",
    description:
      "A pinned Q4_K diffusion model with Qwen3-VL text encoder and the Qwen-Image 2.1 VAE. Its default is 512 × 512 with 20 steps and guidance 6. The model can produce transparency when prompted. LoRA, image-to-image and inpainting are not yet supported. Research and evaluation use only; review the license before downloading.",
  },
  "qwen-image-2-1-turbo": {
    subtitle: "Experimental Qwen-Image 2.1 Turbo",
    description:
      "A pinned Q4_K_M diffusion model that shares the Qwen3-VL text encoder and Qwen-Image 2.1 VAE. It uses a fixed eight-step schedule and guidance 1. The model can produce transparency when prompted and supports strength-based image-to-image on Apple silicon Macs with Metal. LoRA and inpainting are not yet supported. Research and evaluation use only; review the license before downloading.",
  },
  "stable-diffusion-1-5-stickers": {
    subtitle: "Sticker-style illustrations with the Stickers Redmond LoRA",
    description:
      'Pairs SD 1.5 with the Stickers Redmond LoRA at weight 1 for sticker-style characters and objects. Start prompts with "Stickers, Sticker", as in the examples below. Useful for exploring outlined sticker designs; this experimental style setup is not a guarantee of print-ready results.',
  },
  "stable-diffusion-xl-pixel-art": {
    subtitle: "Pixel-art scenes and characters with the Pixel Art XL LoRA",
    description:
      'Pairs SDXL with the Pixel Art XL LoRA at weight 1 and CFG 8 for pixel-art scenes, characters and game-inspired concepts. Include "pixel art" in your prompt. This experimental style setup is a starting point for exploration, not a guarantee of grid-aligned or production-ready sprites.',
  },
  "stable-diffusion-xl-inpainting": {
    subtitle: "Masked edits to existing images; source and mask required",
    description:
      "A dedicated SDXL inpainting checkpoint for replacing or refining painted regions of an existing image, such as clothing or an object. Open Create, choose a source image, paint a mask and describe the desired change. It cannot run as a text-only trial. Experimental: results depend on the source, mask, prompt and strength; identity or anatomy preservation is not guaranteed.",
  },
};

const recipePromptTips: Record<string, string> = {
  "stable-diffusion-1-5":
    "Name the subject and action, then add a visual style, setting and lighting. Use the negative prompt for details to avoid.",
  "stable-diffusion-xl":
    "Describe the subject, environment and composition, then call out the visual style and lighting you want.",
  "flux-1-schnell":
    "Describe the scene in direct natural language and prioritize its subject, action and most important visual details.",
  "moss-image-base":
    "Name the subject and intended visual style explicitly. For the anime LoRA, describe an anime character naturally; its trigger is optional.",
  "moss-image-sft":
    "Name the subject and intended visual style explicitly. For the anime LoRA, describe an anime character naturally; its trigger is optional.",
  "krea-2-raw":
    "State the subject, desired style and scene clearly. Raw is primarily a fine-tuning base, so results may vary.",
  "krea-2-turbo":
    "Use a clear natural-language description of the subject, action, setting and lighting; Turbo uses a fixed eight-step schedule.",
  "qwen-image":
    "For visible text, include the exact wording in quotation marks; describe the subject and surrounding scene directly.",
  "qwen-image-2-1":
    "Describe the scene and visual style directly. Put exact desired wording in quotes; ask for a transparent background if needed.",
  "qwen-image-2-1-turbo":
    "Use a concise description of the subject, action and setting. Ask for a transparent background explicitly if needed.",
  "qwen-image-2-1-edit":
    "Describe the change to make to the reference and what should stay unchanged; the reference image is required.",
  "qwen-image-2-1-turbo-edit":
    "Describe the change to make to the reference and what should stay unchanged; the reference image is required.",
  "stable-diffusion-1-5-stickers":
    'Start with "Stickers, Sticker", then describe the character or object and its pose.',
  "stable-diffusion-xl-pixel-art":
    'Include "pixel art", then describe the scene, character and palette you want.',
  "stable-diffusion-xl-inpainting":
    "Describe what should replace or change inside the mask and how it should fit the surrounding image.",
};

export function recipeSubtitle(recipe: CatalogRecipe): string {
  return (
    recipePresentation[recipe.id]?.subtitle ??
    `${describeModelKind(recipe.architecture, null)} · Pinned file stack`
  );
}

export function recipeDescription(recipe: CatalogRecipe): string {
  const description =
    recipePresentation[recipe.id]?.description ??
    `A curated ${describeModelKind(recipe.architecture, null)} setup with pinned, checksum-verified files. Review its defaults, license and required files before use.`;
  const promptTip =
    recipePromptTips[recipe.id] ??
    "Describe the subject and action, then add its setting, visual style, lighting and composition. Put any exact text in quotes.";
  return `${description} Prompt tip: ${promptTip}`;
}

function SetupDefaults({ defaults }: { defaults: GenerationSettings }) {
  return (
    <section aria-label="Generation defaults">
      <h3>Generation defaults</h3>
      <dl className="detail-facts">
        <div>
          <dt>Image size</dt>
          <dd>
            {defaults.width} × {defaults.height}
          </dd>
        </div>
        <div>
          <dt>Steps</dt>
          <dd>{defaults.steps}</dd>
        </div>
        <div>
          <dt>Guidance (CFG)</dt>
          <dd>{defaults.cfgScale}</dd>
        </div>
        <div>
          <dt>Sampler / scheduler</dt>
          <dd>
            {defaults.sampler} / {defaults.scheduler}
          </dd>
        </div>
      </dl>
    </section>
  );
}

function SetupPrompts({
  prompts,
  ready,
  readinessMessage,
  onCreate,
}: {
  prompts: (RecipeSamplePrompt & { name?: string })[];
  ready: boolean;
  readinessMessage: string | null;
  onCreate: (sample: RecipeSamplePrompt) => void;
}) {
  if (!prompts.length) return null;
  return (
    <section aria-label="Sample prompts" className="sample-prompts">
      <h3>Sample prompts</h3>
      <p className="muted-copy">
        {ready
          ? "Open a prompt in Create to review it. Nothing runs until you choose Generate."
          : (readinessMessage ??
            "These prompts open in Create once this setup is ready.")}
      </p>
      <ul>
        {prompts.map((sample, index) => (
          <li key={index}>
            <button
              aria-label={`Use in Create: ${sample.prompt}`}
              className="setup-prompt-row"
              disabled={!ready}
              onClick={() => onCreate(sample)}
              type="button"
            >
              <span className="setup-prompt-content">
                {sample.name && <strong>{sample.name}</strong>}
                <span className="setup-prompt-text">{sample.prompt}</span>
                {sample.negativePrompt && (
                  <span className="muted-copy setup-prompt-text">
                    <strong>Negative prompt:</strong> {sample.negativePrompt}
                  </span>
                )}
              </span>
              <span aria-hidden="true">→</span>
            </button>
          </li>
        ))}
      </ul>
    </section>
  );
}

function setupReadiness(
  state: {
    model: GenerationModel | undefined;
    loading: boolean;
    error: string | undefined;
  },
  prerequisitesReady = true,
): { ready: boolean; message: string | null } {
  if (state.error) {
    return {
      ready: false,
      message:
        "Could not check this setup's availability. Retry capabilities before opening it in Create.",
    };
  }
  if (state.loading) {
    return {
      ready: false,
      message: "Checking whether this setup is available on this device…",
    };
  }
  if (!state.model) {
    return {
      ready: false,
      message:
        "This setup's availability could not be confirmed. Retry capabilities before opening it in Create.",
    };
  }
  if (state.model.readiness !== "ready") {
    return {
      ready: false,
      message:
        state.model.message ??
        "This setup is not currently available for generation.",
    };
  }
  if (!prerequisitesReady) {
    return {
      ready: false,
      message:
        "Download the required files before opening this setup in Create.",
    };
  }
  return { ready: true, message: null };
}

export function CustomSetupDetail({
  saved,
  capabilityCache,
  capabilitiesEnabled,
  template,
  imports,
  onManage,
  onClose,
  onCreate,
  onOpenFile,
}: {
  saved: SavedSetup;
  capabilityCache: SetupCapabilityCache;
  capabilitiesEnabled: boolean;
  template: SetupTemplate | undefined;
  imports: LocalImport[] | null;
  onManage: () => void;
  onClose: () => void;
  onCreate: (sample?: RecipeSamplePrompt) => void;
  onOpenFile: (sourcePath: string) => void;
}) {
  const configuration = saved.configuration;
  const modelId = `custom:${saved.id}:${saved.revision}`;
  const availabilityState = useCachedSetupModel(
    modelId,
    capabilityCache,
    capabilitiesEnabled,
  );
  const availability = setupReadiness(availabilityState);
  const ready = availability.ready;
  const titleId = `custom-setup-${saved.id}`;
  return (
    <article
      aria-labelledby={titleId}
      className="detail-card custom-setup-detail"
    >
      <DetailHeading
        id={titleId}
        title={configuration.name}
        subtitle={
          configuration.subtitle ||
          `Based on ${template?.displayName ?? configuration.profile.id}`
        }
        onClose={onClose}
        actions={
          <button
            className="button-secondary button-small"
            type="button"
            onClick={onManage}
            data-setup-manager
          >
            Manage setups
          </button>
        }
      />
      <section aria-label="Description">
        <p className="detail-lead setup-description">
          {configuration.description ||
            "No description yet. Add notes in Manage setups to explain when to use this setup."}
        </p>
      </section>
      <CachedSetupCapabilities
        modelId={modelId}
        cache={capabilityCache}
        enabled={capabilitiesEnabled}
      />
      <div className="detail-actions">
        <button
          className="button-primary"
          type="button"
          disabled={!ready}
          onClick={() => onCreate()}
        >
          Create with this setup <span aria-hidden="true">→</span>
        </button>
        {!ready && configuration.prompts.length === 0 && (
          <p className="dependency-error" role="status">
            {availability.message}
          </p>
        )}
      </div>
      <SetupPrompts
        prompts={configuration.prompts}
        ready={ready}
        readinessMessage={availability.message}
        onCreate={onCreate}
      />
      <hr className="model-files-separator" />
      <section aria-label="Required files" className="dependency-plan">
        <h3>Required files</h3>
        <p role="status" className={ready ? "muted-copy" : "dependency-error"}>
          {ready
            ? (availabilityState.model?.message ??
              "This setup is ready to generate.")
            : "This setup is not currently available. See the availability message above."}
        </p>
        <ul className="dependency-components">
          {configuration.files.map((file) => {
            const local = imports?.find(
              (item) =>
                item.sha256?.toLowerCase() === file.sha256.toLowerCase() &&
                item.available,
            );
            const name =
              local?.displayName ??
              template?.files.find(
                (item) =>
                  item.sha256.toLowerCase() === file.sha256.toLowerCase(),
              )?.displayName ??
              file.sha256;
            return (
              <li className="setup-component" key={file.slot}>
                <strong>{setupRoleLabels[file.slot]}</strong>
                {local ? (
                  <button
                    className="link-button"
                    type="button"
                    onClick={() => onOpenFile(local.sourcePath)}
                  >
                    {name}
                  </button>
                ) : (
                  <span>{name}</span>
                )}
                <span
                  className="library-status"
                  data-tone={local ? "complete" : "muted"}
                >
                  {local ? "On this device" : "Missing or unverified"}
                </span>
              </li>
            );
          })}
        </ul>
      </section>
      <hr className="model-files-separator" />
      <dl className="detail-facts">
        <div>
          <dt>Base setup</dt>
          <dd>{template?.displayName ?? configuration.profile.id}</dd>
        </div>
        <div>
          <dt>Revision</dt>
          <dd>{saved.revision}</dd>
        </div>
        {configuration.loras.map((lora) => (
          <div key={lora.sha256}>
            <dt>Included LoRA</dt>
            <dd>
              {template?.loras.find((item) => item.sha256 === lora.sha256)
                ?.displayName ?? lora.sha256}{" "}
              at weight {lora.weight}
            </dd>
          </div>
        ))}
      </dl>
      <SetupDefaults defaults={configuration.defaults} />
    </article>
  );
}

/** Opens the official model page where its gated license is accepted. */
function LicensePageButton({
  access,
  onError,
}: {
  access: RecipeGatedAccess;
  onError: (message: string) => void;
}) {
  return (
    <button
      className="button-secondary"
      type="button"
      onClick={() =>
        void openHuggingFaceModelPage(access.repoId).catch((failure: unknown) =>
          onError(errorMessage(failure)),
        )
      }
    >
      Accept {access.licenseName} and request access
    </button>
  );
}

interface SetupFileReview {
  review: FileRemovalReview;
  displayName: string;
  otherSetups: string[];
}

function SetupFileRemoval({
  recipe,
  files,
  controls,
  blocked,
  onDone,
  onError: setError,
}: {
  recipe: CatalogRecipe;
  files: LocalImport[];
  controls: FileControls;
  blocked: boolean;
  onDone: () => void;
  onError: (message: string | null) => void;
}) {
  const [reviews, setReviews] = useState<SetupFileReview[] | null>(null);
  const [includeShared, setIncludeShared] = useState(false);
  const [busy, setBusy] = useState(false);
  const removalBlocked = blocked || controls.removalBlocked;

  const startReview = async () => {
    setBusy(true);
    setError(null);
    setIncludeShared(false);
    try {
      const reviewed: SetupFileReview[] = [];
      for (const file of files) {
        const review = await reviewLocalFileRemoval(file.sourcePath);
        const others = new Map<string, string>();
        for (const other of controls.usedBy(file))
          if (other.id !== recipe.id) others.set(other.id, other.displayName);
        for (const entry of review.affectedRecipes) {
          const id = entry.replace(/@\d+$/, "");
          if (id !== recipe.id && !others.has(id)) others.set(id, id);
        }
        reviewed.push({
          review,
          displayName: file.displayName,
          otherSetups: [...others.values()],
        });
      }
      setReviews(reviewed);
    } catch (failure: unknown) {
      setError(errorMessage(failure));
    } finally {
      setBusy(false);
    }
  };

  const shared = reviews?.filter((item) => item.otherSetups.length > 0) ?? [];
  const selected =
    reviews?.filter((item) => includeShared || item.otherSetups.length === 0) ??
    [];
  const deleted = selected.filter((item) => item.review.managed);
  const unlisted = selected.filter((item) => !item.review.managed);
  const freedBytes = deleted.reduce(
    (total, item) => total + item.review.sizeBytes,
    0,
  );
  const sharedSetups = [...new Set(shared.flatMap((item) => item.otherSetups))];

  const confirm = async () => {
    setBusy(true);
    setError(null);
    let removedBytes = 0;
    let removedFiles = 0;
    let removedEntries = 0;
    try {
      for (const item of selected) {
        await removeLocalFile(item.review);
        if (item.review.managed) {
          removedFiles += 1;
          removedBytes += item.review.sizeBytes;
        } else {
          removedEntries += 1;
        }
      }
    } catch (failure: unknown) {
      setError(
        `${errorMessage(failure)} Files removed before the error stay removed; select Check again to review what's left.`,
      );
    }
    const parts = [];
    if (removedFiles > 0)
      parts.push(
        `Deleted ${removedFiles} setup ${removedFiles === 1 ? "file" : "files"} (${formatBytes(removedBytes)} freed).`,
      );
    if (removedEntries > 0)
      parts.push(
        `Removed ${removedEntries} imported ${removedEntries === 1 ? "file" : "files"} from the list; the originals were not deleted.`,
      );
    setBusy(false);
    setReviews(null);
    if (parts.length > 0) controls.onRemoved(parts.join(" "));
    onDone();
  };

  return (
    <>
      {!reviews && (
        <button
          className="button-secondary button-destructive"
          disabled={busy || removalBlocked || files.length === 0}
          onClick={() => void startReview()}
          type="button"
        >
          {busy ? "Checking files…" : "Delete setup files"}
        </button>
      )}
      {reviews && (
        <ConfirmDialog
          title={`Delete the files for ${recipe.displayName}?`}
          cancelLabel="Keep files"
          confirmLabel={busy ? "Deleting…" : "Delete files"}
          busy={busy}
          confirmDisabled={selected.length === 0 || removalBlocked}
          onCancel={() => {
            setReviews(null);
            setError(null);
          }}
          onConfirm={() => void confirm()}
        >
          <p>
            {formatBytes(freedBytes)} will be permanently deleted from DM Studio
            storage. You can download the setup again later.
          </p>
          {deleted.length > 0 && (
            <ul aria-label="Files to delete">
              {deleted.map((item) => (
                <li key={item.review.sourcePath}>
                  {item.displayName} ({formatBytes(item.review.sizeBytes)})
                </li>
              ))}
            </ul>
          )}
          {shared.length > 0 && (
            <>
              <label>
                <input
                  checked={includeShared}
                  disabled={busy}
                  onChange={(event) => setIncludeShared(event.target.checked)}
                  type="checkbox"
                />{" "}
                Also delete shared files (
                {formatBytes(
                  shared
                    .filter((item) => item.review.managed)
                    .reduce((total, item) => total + item.review.sizeBytes, 0),
                )}
                ). These setups will need them again:
              </label>
              <ul aria-label="Setups sharing these files">
                {sharedSetups.map((name) => (
                  <li key={name}>{name}</li>
                ))}
              </ul>
              <p className="muted-copy">
                Shared files:{" "}
                {shared.map((item) => item.displayName).join(", ")}
              </p>
            </>
          )}
          {unlisted.length > 0 && (
            <p className="muted-copy">
              Imported from their original location, removed from the list only
              (not deleted):{" "}
              {unlisted.map((item) => item.displayName).join(", ")}
            </p>
          )}
        </ConfirmDialog>
      )}
    </>
  );
}

export function RecipeSetup({
  fileControls,
  capabilityCache,
  capabilitiesEnabled,
  recipe,
  plan,
  planError,
  hardwareFit,
  imports,
  onRefreshPlan,
  onQueued,
  onClose,
  onCreate,
  onOpenFile,
  onManage,
  onOpenSettings,
  defaults,
}: {
  fileControls: FileControls;
  capabilityCache: SetupCapabilityCache;
  capabilitiesEnabled: boolean;
  recipe: CatalogRecipe;
  plan: DependencyPlan | null | undefined;
  planError: string | null;
  hardwareFit: HardwareFitResponse | null;
  imports: LocalImport[] | null;
  onRefreshPlan: () => void;
  onQueued: (job: DownloadJob) => void;
  onClose: () => void;
  /** Opens Create; a sample prompt is prefilled without starting a run. */
  onCreate: (sample?: RecipeSamplePrompt) => void;
  onManage: () => void;
  onOpenSettings: () => void;
  defaults?: GenerationSettings;
  onOpenFile: (
    sourcePath: string,
    source: DependencyPlan["components"][number]["source"],
  ) => void;
}) {
  const [confirmed, setConfirmed] = useState(false);
  const [reviewingDownload, setReviewingDownload] = useState(false);
  const [downloading, setDownloading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const notify = useToast();

  const download = async (approvedPlan: DependencyPlan) => {
    setDownloading(true);
    setError(null);
    try {
      const result = await confirmDependencyDownload(recipe.id, approvedPlan);
      notify(
        `Added ${result.job.displayName} to the download queue. Track it in My models.`,
      );
      onQueued(result.job);
    } catch (downloadError: unknown) {
      setError(errorMessage(downloadError));
    } finally {
      setDownloading(false);
      setConfirmed(false);
    }
  };

  const downloadBytes = plan ? planDownloadBytes(plan) : null;
  const [estimate] =
    useFitEstimates(
      plan
        ? [
            {
              architecture: recipe.architecture,
              weightBytes: totalPlanBytes(plan),
            },
          ]
        : [],
    ) ?? [];
  const titleId = `recipe-${recipe.id}`;
  const modelId = `setup:${recipe.id}`;
  const availabilityState = useCachedSetupModel(
    modelId,
    capabilityCache,
    capabilitiesEnabled,
  );
  const availability = setupReadiness(
    availabilityState,
    plan?.status === "complete",
  );
  const setupJob = latestJob(
    fileControls,
    (job) => job.source?.kind === "recipe" && job.source.recipeId === recipe.id,
  );
  const setupBusy =
    downloading ||
    Boolean(setupJob && activeJobStatuses.includes(setupJob.status));
  const setupFiles = plan
    ? [
        ...new Map(
          plan.components.flatMap((component) => {
            const sha256 = component.localSha256?.toLowerCase();
            const file = sha256
              ? imports?.find(
                  (item) =>
                    item.available && item.sha256?.toLowerCase() === sha256,
                )
              : undefined;
            return file ? [[file.sourcePath, file] as const] : [];
          }),
        ).values(),
      ]
    : [];
  return (
    <article
      aria-labelledby={titleId}
      className="detail-card recipe-setup-detail"
    >
      <DetailHeading
        id={titleId}
        onClose={onClose}
        title={recipe.displayName}
        subtitle={recipeSubtitle(recipe)}
        actions={
          <button
            className="button-secondary button-small"
            onClick={onManage}
            type="button"
            data-setup-manager
          >
            Manage setups
          </button>
        }
      />
      <section aria-label="Description">
        <p className="detail-lead setup-description">
          {recipeDescription(recipe)}
        </p>
      </section>
      <CachedSetupCapabilities
        modelId={modelId}
        cache={capabilityCache}
        enabled={capabilitiesEnabled}
      />
      {plan?.status === "complete" && (
        <div className="detail-actions">
          <button
            className="button-primary"
            disabled={!availability.ready}
            onClick={() => onCreate()}
            type="button"
          >
            Create with this model <span aria-hidden="true">→</span>
          </button>
          {!availability.ready && (recipe.samplePrompts?.length ?? 0) === 0 && (
            <p className="dependency-error" role="status">
              {availability.message}
            </p>
          )}
        </div>
      )}
      <SetupPrompts
        prompts={recipe.samplePrompts ?? []}
        ready={availability.ready}
        readinessMessage={availability.message}
        onCreate={onCreate}
      />
      <hr className="model-files-separator" />
      <section aria-label="Required files" className="dependency-plan">
        {setupJob && (
          <FileDownloadStatus job={setupJob} controls={fileControls} />
        )}
        <div className="section-heading">
          <h3>Required files</h3>
          <div className="section-heading-actions">
            <button
              className="button-secondary"
              disabled={downloading || plan === undefined}
              onClick={onRefreshPlan}
              type="button"
            >
              Check again
            </button>
            {setupFiles.length > 0 && (
              <SetupFileRemoval
                recipe={recipe}
                files={setupFiles}
                controls={fileControls}
                blocked={setupBusy}
                onDone={onRefreshPlan}
                onError={setError}
              />
            )}
            {plan?.status === "ready_to_download" && (
              <button
                className="button-primary"
                disabled={setupBusy}
                onClick={() => {
                  setConfirmed(false);
                  setReviewingDownload(true);
                }}
                type="button"
              >
                {downloading ? "Adding to queue…" : "Download setup files"}
              </button>
            )}
          </div>
        </div>
        {setupFiles.length > 0 &&
          (setupBusy || fileControls.removalBlocked) && (
            <p className="muted-copy setup-removal-note">
              Files can't be removed while a download is in progress.
            </p>
          )}
        {plan === undefined && !planError && (
          <p role="status">Checking which files are already on this device…</p>
        )}
        {planError && (
          <p className="dependency-error" role="alert">
            {planError}
          </p>
        )}
        {plan && (
          <>
            <p role="status">
              {plan.status === "complete" &&
                "All required files are stored on this device."}
              {plan.status === "ready_to_download" &&
                "Some required files need to be downloaded."}
              {plan.status === "needs_resolution" &&
                "This setup can't be downloaded until the items below are resolved."}
            </p>
            <ul className="dependency-components">
              {plan.components.map((component) => {
                const sha256 = component.localSha256?.toLowerCase();
                const file = sha256
                  ? imports?.find(
                      (item) =>
                        item.available && item.sha256?.toLowerCase() === sha256,
                    )
                  : undefined;
                const statusId = `requirement-${recipe.id}-${component.requirementId}-status`;
                const contents = (
                  <>
                    <span className="component-heading">
                      <strong>{roleLabels[component.role]}</strong>
                      <span id={statusId}>
                        {statusLabels[component.status]}
                      </span>
                      <span className="component-size">
                        {formatBytes(component.sizeBytes)}
                      </span>
                    </span>
                    {component.source && (
                      <span className="dependency-source">
                        Hugging Face {component.source.repo_id}/
                        {component.source.file}
                        {component.source.revision &&
                          ` @ ${component.source.revision.slice(0, 12)}`}
                      </span>
                    )}
                  </>
                );
                return (
                  <li key={component.requirementId}>
                    {file ? (
                      <button
                        aria-describedby={statusId}
                        aria-label={`View ${file.displayName} in My models`}
                        className="dependency-file-link"
                        onClick={() =>
                          onOpenFile(file.sourcePath, component.source)
                        }
                        type="button"
                      >
                        {contents}
                      </button>
                    ) : (
                      contents
                    )}
                    {file && (
                      <InlineLocalFile item={file} controls={fileControls} />
                    )}
                  </li>
                );
              })}
            </ul>
            {plan.unresolved.length > 0 && (
              <ul className="dependency-unresolved">
                {plan.unresolved.map((item) => (
                  <li key={item}>{item}</li>
                ))}
              </ul>
            )}
            {recipe.gatedAccess && plan.status === "needs_resolution" && (
              <div className="catalog-access-required">
                <LicensePageButton
                  access={recipe.gatedAccess}
                  onError={setError}
                />
                <button
                  className="button-secondary"
                  type="button"
                  onClick={onOpenSettings}
                >
                  Manage access in Settings
                </button>
              </div>
            )}
            {plan.status === "ready_to_download" && reviewingDownload && (
              <ConfirmDialog
                title={`Download ${recipe.displayName}?`}
                cancelLabel="Cancel"
                confirmLabel="Add to download queue"
                confirmVariant="primary"
                busy={downloading}
                confirmDisabled={!confirmed || setupBusy}
                onCancel={() => setReviewingDownload(false)}
                onConfirm={() => {
                  setReviewingDownload(false);
                  void download(plan);
                }}
              >
                <ul aria-label="Files to download">
                  {plan.components
                    .filter((component) => component.status === "downloadable")
                    .map((component) => (
                      <li key={component.requirementId}>
                        {roleLabels[component.role]} (
                        {formatBytes(component.sizeBytes)})
                      </li>
                    ))}
                </ul>
                <p>License: {recipe.licenseHint ?? "Not declared"}</p>
                <label>
                  <input
                    checked={confirmed}
                    disabled={setupBusy}
                    onChange={(event) => setConfirmed(event.target.checked)}
                    type="checkbox"
                  />{" "}
                  I reviewed these files and the license, and want to download{" "}
                  {formatBytes(downloadBytes)}.
                </label>
              </ConfirmDialog>
            )}
          </>
        )}
        {error && (
          <p className="dependency-error" role="alert">
            {error}
          </p>
        )}
      </section>
      <hr className="model-files-separator" />
      <dl className="detail-facts">
        <div>
          <dt>Status</dt>
          <dd>{recipe.status}</dd>
        </div>
        <div>
          <dt>License</dt>
          <dd>{recipe.licenseHint ?? "Not declared"}</dd>
        </div>
        {(recipe.loras ?? []).map((lora) => (
          <div key={lora.sha256}>
            <dt>Included LoRA</dt>
            <dd>
              {lora.displayName} at weight {lora.weight}
            </dd>
          </div>
        ))}
      </dl>
      <p className="muted-copy">
        Review the license and its use restrictions before downloading. Once its
        files are on this device, you can create images with it.
      </p>
      {estimate && <FitEstimateSummary estimate={estimate} />}
      {defaults && <SetupDefaults defaults={defaults} />}

      {hardwareFit?.reference.recipeId === recipe.id &&
        hardwareFit.fit.status !== "unknown" && (
          <section
            aria-labelledby={`reference-fit-${recipe.id}`}
            className="reference-fit-summary"
          >
            <div className="section-heading">
              <h3 id={`reference-fit-${recipe.id}`}>
                Measured on this device (optional)
              </h3>
              <span className={`fit-badge fit-${hardwareFit.fit.status}`}>
                {fitStatusLabel(hardwareFit.fit.status)}
              </span>
            </div>
            <p>
              Reference workload: {hardwareFit.reference.width} ×{" "}
              {hardwareFit.reference.height}; quantization{" "}
              {hardwareFit.reference.quantization ?? "bound to checkpoint"}.
            </p>
            <p>
              Extra evidence from one exact measured workload. The memory
              estimate above applies to everything else; re-measuring is never
              required.
            </p>
            <details className="fit-details">
              <summary>Measured reference details</summary>
              <p>
                Reference: {recipe.displayName} at {hardwareFit.reference.width}{" "}
                × {hardwareFit.reference.height}; quantization{" "}
                {hardwareFit.reference.quantization ?? "bound to checkpoint"}.
              </p>
              {hardwareFit.reference.workload && (
                <details>
                  <summary>Exact reference workload</summary>
                  <p>
                    Backend: {hardwareFit.reference.workload.backend}; steps:{" "}
                    {hardwareFit.reference.workload.steps}; batch: 1.
                  </p>
                  <p>Prompt: {hardwareFit.reference.workload.prompt}</p>
                  <p>
                    Checkpoint SHA-256:{" "}
                    <code>{hardwareFit.reference.workload.modelSha256}</code>
                  </p>
                  <p>
                    Native bridge SHA-256:{" "}
                    <code>{hardwareFit.reference.workload.bridgeSha256}</code>
                  </p>
                  <p>
                    Execution policy:{" "}
                    <code>
                      {hardwareFit.reference.workload.executionPolicy}
                    </code>
                  </p>
                </details>
              )}
              {hardwareFit.fit.peakMemory && (
                <p>
                  {hardwareFit.fit.peakMemory.sharedBudgetBytes !== null ? (
                    <>
                      Conservative shared-memory budget:{" "}
                      {formatMemory(
                        hardwareFit.fit.peakMemory.sharedBudgetBytes,
                      )}{" "}
                      (includes headroom; not measured GPU allocation).
                    </>
                  ) : (
                    <>
                      Measured peak: GPU{" "}
                      {formatMemory(hardwareFit.fit.peakMemory.gpuBytes)},
                      system{" "}
                      {formatMemory(hardwareFit.fit.peakMemory.systemBytes)}
                    </>
                  )}
                </p>
              )}
              {hardwareFit.fit.evidence.length > 0 && (
                <div>
                  <p>Evidence</p>
                  <ul>
                    {hardwareFit.fit.evidence.map((item) => (
                      <li key={item}>{item}</li>
                    ))}
                  </ul>
                </div>
              )}
              {hardwareFit.fit.limitations.map((limitation) => (
                <p key={limitation}>{limitation}</p>
              ))}
            </details>
          </section>
        )}
    </article>
  );
}

export function HuggingFaceDetail({
  fileControls,
  modelId,
  bookmark,
  bookmarkControls,
  imports,
  catalogCredentialAvailable,
  onOpenSettings,
  onCatalogObserved,
  onQueued,
  onClose,
}: {
  fileControls: FileControls;
  modelId: string;
  bookmark: ModelBookmark;
  bookmarkControls: BookmarkControls;
  imports: LocalImport[] | null;
  catalogCredentialAvailable: boolean | null;
  onOpenSettings: () => void;
  onCatalogObserved: (
    warning?: string | null,
  ) => Promise<ModelBookmarksResponse | null>;
  onQueued: (jobs: DownloadJob[]) => void;
  onClose: () => void;
}) {
  const [model, setModel] = useState<HuggingFaceModel | null>(null);
  const [credentialAvailable, setCredentialAvailable] = useState(false);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [loadAttempt, setLoadAttempt] = useState(0);
  const [checks, setChecks] = useState<Record<string, RemoteFileCompatibility>>(
    {},
  );
  const [checking, setChecking] = useState(false);
  const [selectedPaths, setSelectedPaths] = useState<string[]>([]);
  const [confirmed, setConfirmed] = useState(false);
  const [reviewingDownload, setReviewingDownload] = useState(false);
  const [queueing, setQueueing] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const notify = useToast();
  const accessAvailable = catalogCredentialAvailable ?? credentialAvailable;
  const [description, setDescription] = useState<string | null>(null);
  const [descriptionError, setDescriptionError] = useState<string | null>(null);
  const [loadingDescription, setLoadingDescription] = useState(true);
  const mounted = useRef(true);
  const checkRequest = useRef(0);
  const [checkProgress, setCheckProgress] = useState({ done: 0, total: 0 });

  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
      checkRequest.current += 1;
    };
  }, []);

  useEffect(() => {
    let active = true;
    setLoadError(null);
    setLoadingDescription(true);
    void getHuggingFaceModel(modelId)
      .then((response) => {
        if (!active) return;
        setModel(response.model);
        setCredentialAvailable(response.credentialAvailable);
        void onCatalogObserved(response.bookmarkWarning);
        void getHuggingFaceDescription(response.model)
          .then((card) => {
            if (active) setDescription(card.text);
          })
          .catch((failure: unknown) => {
            if (active) setDescriptionError(errorMessage(failure));
          })
          .finally(() => {
            if (active) setLoadingDescription(false);
          });
      })
      .catch((failure: unknown) => {
        if (active) setLoadError(errorMessage(failure));
      });
    return () => {
      active = false;
    };
  }, [modelId, loadAttempt, onCatalogObserved]);

  const eligiblePaths = model?.revision
    ? model.files
        .filter(
          (file) =>
            hasResolverDownloadFormat(file.path) && file.sha256 !== null,
        )
        .map((file) => file.path)
    : [];

  const checkCompatibility = async () => {
    if (!model || checking) return;
    const candidates = selectedPaths.filter((path) =>
      eligiblePaths.includes(path),
    );
    if (!candidates.length) return;
    const request = ++checkRequest.current;
    setChecking(true);
    setCheckProgress({ done: 0, total: candidates.length });
    for (const [index, path] of candidates.entries()) {
      try {
        const results = await checkHuggingFaceFiles(model, [path]);
        if (!mounted.current || request !== checkRequest.current) return;
        setChecks((current) => ({
          ...current,
          ...Object.fromEntries(
            results.map((check) => [check.filePath, check]),
          ),
        }));
      } catch (failure: unknown) {
        if (!mounted.current || request !== checkRequest.current) return;
        setChecks((current) => ({
          ...current,
          [path]: {
            filePath: path,
            status: "unchecked",
            architecture: null,
            role: null,
            code: null,
            reason: errorMessage(failure),
            usability: null,
          },
        }));
      }
      setCheckProgress({ done: index + 1, total: candidates.length });
    }
    if (mounted.current && request === checkRequest.current) setChecking(false);
  };

  const localFile = (sha256: string | null) =>
    sha256
      ? imports?.find(
          (item) =>
            item.available &&
            item.sha256?.toLowerCase() === sha256.toLowerCase(),
        )
      : undefined;
  const fileJob = (path: string, sha256: string | null) =>
    latestJob(fileControls, (candidate) => {
      const source = candidate.source;
      return (
        source?.kind === "huggingface" &&
        source.modelId === model?.id &&
        source.revision === model?.revision &&
        source.filePath === path &&
        source.sha256.toLowerCase() === sha256?.toLowerCase()
      );
    });
  const selectedFiles =
    model?.files.filter(
      (file) =>
        selectedPaths.includes(file.path) &&
        !localFile(file.sha256) &&
        !activeJobStatuses.includes(
          fileJob(file.path, file.sha256)?.status ?? "completed",
        ),
    ) ?? [];
  const selectedBytes = selectedFiles.reduce<number | null>(
    (total, file) =>
      total === null || file.sizeBytes === null ? null : total + file.sizeBytes,
    0,
  );
  const unusableSelected = selectedFiles.filter((file) => {
    const usability = checks[file.path]?.usability;
    return (
      usability !== undefined &&
      usability !== null &&
      usability.status !== "ready" &&
      !isInpaintingOnlyCheck(checks[file.path])
    );
  }).length;

  const queueSelected = async () => {
    if (!model || !selectedFiles.length || !confirmed || queueing) return;
    setQueueing(true);
    setError(null);
    const queued: DownloadJob[] = [];
    const failures: string[] = [];
    for (const file of selectedFiles) {
      try {
        queued.push((await enqueueHuggingFaceDownload(model, file)).job);
        setSelectedPaths((paths) => paths.filter((path) => path !== file.path));
      } catch (failure: unknown) {
        failures.push(`${file.path}: ${errorMessage(failure)}`);
      }
    }
    if (queued.length > 0) {
      onQueued(queued);
      notify(
        `Added ${queued.length} ${queued.length === 1 ? "file" : "files"} to the download queue. Track progress in My models; you can keep searching.`,
      );
    }
    if (failures.length > 0) setError(failures.join("\n"));
    setConfirmed(false);
    setQueueing(false);
  };

  const sortedFiles = model
    ? [...model.files].sort(
        (left, right) =>
          Number(hasResolverDownloadFormat(right.path)) -
          Number(hasResolverDownloadFormat(left.path)),
      )
    : [];
  const estimatedFiles = sortedFiles
    .filter(
      (file) => hasResolverDownloadFormat(file.path) && file.sizeBytes !== null,
    )
    .slice(0, MAX_FILE_ESTIMATES);
  const fileEstimateResults = useFitEstimates(
    estimatedFiles.map((file) => ({
      architecture: checks[file.path]?.architecture ?? null,
      weightBytes: file.sizeBytes,
    })),
  );
  const fileEstimates = new Map(
    fileEstimateResults
      ? estimatedFiles.map((file, index) => [
          file.path,
          fileEstimateResults[index],
        ])
      : [],
  );

  return (
    <article aria-labelledby="hugging-face-title" className="detail-card">
      <DetailHeading
        badge="Hugging Face"
        bookmark={
          <BookmarkButton
            bookmark={model ? huggingFaceBookmark(model) : bookmark}
            controls={bookmarkControls}
          />
        }
        id="hugging-face-title"
        providerLink={
          <ProviderLink
            provider="Hugging Face"
            href={`https://huggingface.co/${modelId}`}
            onOpen={() => openHuggingFaceModelPage(modelId)}
            onError={setError}
          />
        }
        onClose={onClose}
        title={modelId}
      />
      {(!model || loadingDescription) && !loadError && (
        <p role="status">Loading model details and description…</p>
      )}
      {loadError && (
        <div>
          <p className="dependency-error" role="alert">
            {loadError}
          </p>
          {isBookmarked(bookmarkControls.snapshot, bookmark) && (
            <p className="muted-copy">
              Showing the saved model identity. Its catalog metadata may have
              changed or become unavailable.
            </p>
          )}
          <button
            className="button-secondary button-small"
            onClick={() => setLoadAttempt((attempt) => attempt + 1)}
            type="button"
          >
            Retry model details
          </button>
        </div>
      )}
      {!model && error && (
        <p className="dependency-error" role="alert">
          {error}
        </p>
      )}
      {!model && loadError && (
        <OtherLocalFiles
          imports={imports}
          controls={fileControls}
          bookmarks={bookmarkControls.snapshot}
          kind="huggingface"
          modelId={modelId}
        />
      )}
      {model && (
        <div className="hugging-face-detail">
          {model.gated && (
            <p>
              Access is gated. Sign in with an account approved for this model.
            </p>
          )}
          {model.gated && !accessAvailable && (
            <div className="catalog-access-required">
              <p role="status">
                Save a Hugging Face token authorized for this gated model before
                selecting a file.
              </p>
              <button
                className="button-secondary"
                type="button"
                onClick={onOpenSettings}
              >
                Manage access in Settings
              </button>
            </div>
          )}
          <div className="section-heading">
            <h3>Files</h3>
            <div className="section-heading-actions">
              {eligiblePaths.length > 0 && (
                <button
                  className="button-secondary button-small compatibility-check-button"
                  disabled={
                    checking ||
                    !selectedPaths.some((path) => eligiblePaths.includes(path))
                  }
                  onClick={() => void checkCompatibility()}
                  type="button"
                >
                  <span aria-live="polite" aria-atomic="true">
                    {checking
                      ? `Checked ${checkProgress.done} of ${checkProgress.total} selected files`
                      : Object.keys(checks).length > 0
                        ? "Check again"
                        : "Check compatibility"}
                  </span>
                </button>
              )}
              <button
                className="button-primary button-small"
                disabled={
                  !selectedFiles.length ||
                  queueing ||
                  (model.gated && !accessAvailable)
                }
                onClick={() => {
                  setConfirmed(false);
                  setReviewingDownload(true);
                }}
                type="button"
              >
                {queueing ? "Adding to queue…" : "Download selected files"}
              </button>
            </div>
          </div>
          <p className="muted-copy">
            Check compatibility reads only selected files' headers at the pinned
            revision to see whether DM Studio can use them. Memory estimates use
            each file's size and, once checked, its detected model type; they
            are guidance only.
          </p>
          {model.files.length === 0 && (
            <p>No files were listed for this model.</p>
          )}
          <ul className="model-file-list" aria-label="Files">
            {sortedFiles.map((file) => {
              const local = localFile(file.sha256);
              const registered = imports?.filter(
                (item) =>
                  item.sha256 !== null &&
                  item.sha256.toLowerCase() === file.sha256?.toLowerCase(),
              );
              const job = fileJob(file.path, file.sha256);
              const eligible =
                hasResolverDownloadFormat(file.path) &&
                Boolean(model.revision) &&
                Boolean(file.sha256);
              const disabled =
                checking ||
                queueing ||
                Boolean(job && activeJobStatuses.includes(job.status)) ||
                Boolean(local) ||
                imports === null ||
                !eligible ||
                (model.gated && !accessAvailable);
              const compatibility = remoteStatusLabel(
                checks[file.path],
                checking && selectedPaths.includes(file.path),
              );
              return (
                <li
                  className="model-file-card"
                  data-local={Boolean(local)}
                  key={file.path}
                >
                  <label
                    className="model-file-row"
                    data-selected={selectedPaths.includes(file.path)}
                    data-disabled={disabled}
                  >
                    <input
                      type="checkbox"
                      aria-label={`Select ${file.path} for download`}
                      checked={selectedPaths.includes(file.path) && !local}
                      disabled={disabled}
                      onChange={(event) => {
                        const checked = event.target.checked;
                        setSelectedPaths((paths) =>
                          checked
                            ? [...paths, file.path]
                            : paths.filter((path) => path !== file.path),
                        );
                        setConfirmed(false);
                        setError(null);
                      }}
                    />
                    <span className="model-file-info">
                      <span className="model-file-name">{file.path}</span>
                      <span
                        className="model-file-metadata"
                        data-tone={
                          local || !eligible ? "muted" : compatibility.tone
                        }
                      >
                        {local
                          ? local.relativePath
                            ? "Downloaded"
                            : "Available locally"
                          : imports === null
                            ? "Refresh files to check local availability"
                            : !hasResolverDownloadFormat(file.path)
                              ? "Not a model file DM Studio can use"
                              : !eligible
                                ? "Verified revision and checksum unavailable"
                                : compatibility.text}
                      </span>
                    </span>
                    <span className="model-file-size">
                      {formatBytes(file.sizeBytes)}
                      {fileEstimates.get(file.path) && (
                        <FitEstimateBadge
                          estimate={fileEstimates.get(file.path)!}
                        />
                      )}
                    </span>
                  </label>
                  {job && (
                    <FileDownloadStatus job={job} controls={fileControls} />
                  )}
                  {registered?.map((item) => (
                    <InlineLocalFile
                      key={item.sourcePath}
                      item={item}
                      controls={fileControls}
                      remotePath={file.path}
                    />
                  ))}
                </li>
              );
            })}
          </ul>
          {reviewingDownload && (
            <ConfirmDialog
              title="Download selected files?"
              cancelLabel="Cancel"
              confirmLabel={`Add ${selectedFiles.length} ${selectedFiles.length === 1 ? "file" : "files"} to queue`}
              confirmVariant="primary"
              busy={queueing}
              confirmDisabled={
                !confirmed ||
                !selectedFiles.length ||
                (model.gated && !accessAvailable)
              }
              onCancel={() => setReviewingDownload(false)}
              onConfirm={() => {
                setReviewingDownload(false);
                void queueSelected();
              }}
            >
              <p>
                {selectedFiles.length}{" "}
                {selectedFiles.length === 1 ? "file" : "files"} selected ·{" "}
                {formatBytes(selectedBytes)}
              </p>
              <ul aria-label="Files to download">
                {selectedFiles.map((file) => (
                  <li key={file.path}>
                    {file.path} ({formatBytes(file.sizeBytes)})
                  </li>
                ))}
              </ul>
              <p>
                License: {model.license ?? "Not declared"}
                {isNonCommercialLicense(model.license) &&
                  " — non-commercial terms"}
              </p>
              {selectedFiles.some((file) => !checks[file.path]) && (
                <p role="status">
                  Check compatibility to see whether DM Studio can use the
                  selected files.
                </p>
              )}
              {unusableSelected > 0 && (
                <p className="license-warning" role="status">
                  {unusableSelected} selected{" "}
                  {unusableSelected === 1 ? "file" : "files"} won't be ready to
                  generate in DM Studio after download.
                </p>
              )}
              <p>
                Files are pinned to revision{" "}
                {model.revision?.slice(0, 12) ?? "unavailable"} and verified by
                SHA-256 before they are saved.
              </p>
              <label>
                <input
                  checked={confirmed}
                  disabled={queueing}
                  onChange={(event) => setConfirmed(event.target.checked)}
                  type="checkbox"
                />{" "}
                I reviewed the license and want to download the selected files.
              </label>
            </ConfirmDialog>
          )}
          {error && (
            <p className="dependency-error" role="alert">
              {error}
            </p>
          )}
          <OtherLocalFiles
            imports={imports}
            controls={fileControls}
            bookmarks={bookmarkControls.snapshot}
            kind="huggingface"
            modelId={modelId}
            exclude={model.files.map((file) => file.sha256)}
          />
          <hr className="model-files-separator" />
          <dl className="detail-facts">
            <div>
              <dt>License</dt>
              <dd>
                {model.license ?? "Not declared"}
                {isNonCommercialLicense(model.license) &&
                  " — non-commercial terms"}
              </dd>
            </div>
            <div>
              <dt>Access</dt>
              <dd>{model.gated ? "Gated" : "Public"}</dd>
            </div>
          </dl>
          {descriptionError ? (
            <p role="alert" className="dependency-error">
              Model description unavailable: {descriptionError}
            </p>
          ) : loadingDescription ? (
            <p role="status">Loading model description…</p>
          ) : (
            <ModelDescription
              text={description}
              baseUrl={`https://huggingface.co/${model.id}/resolve/${model.revision}/README.md`}
            />
          )}
        </div>
      )}
    </article>
  );
}

type ExampleRerunState =
  | { image: CivitaiExampleImage; status: "loading" }
  | { image: CivitaiExampleImage; status: "error"; message: string }
  | {
      image: CivitaiExampleImage;
      status: "ready";
      eligibility: CivitaiExampleRerunPreparation;
    };

function CivitaiExampleFacts({
  image,
  model,
  version,
  rerun,
  onPrepareRerun,
}: {
  image: CivitaiExampleImage;
  model: CivitaiModel;
  version: CivitaiVersion;
  rerun: ExampleRerunState | null;
  onPrepareRerun: (prefill: CivitaiExampleRerunPrefill) => void;
}) {
  const metadata = image.metadata;
  const sampling = [
    metadata.steps === null ? null : `${metadata.steps} steps`,
    metadata.sampler,
    metadata.scheduler,
    metadata.cfgScale === null ? null : `CFG ${metadata.cfgScale}`,
  ]
    .filter(Boolean)
    .join(" · ");
  const eligibility =
    rerun?.image === image && rerun.status === "ready"
      ? rerun.eligibility
      : null;
  const [sourcing, setSourcing] = useState(false);
  const [sourceError, setSourceError] = useState<string | null>(null);
  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);
  const prepareFromImage = async (prefill: CivitaiExampleRerunPrefill) => {
    setSourcing(true);
    setSourceError(null);
    try {
      const sourceImage = await retainCivitaiExampleAsSource(image.url);
      if (mounted.current) onPrepareRerun({ ...prefill, sourceImage });
    } catch (failure: unknown) {
      if (mounted.current) setSourceError(errorMessage(failure));
    } finally {
      if (mounted.current) setSourcing(false);
    }
  };
  return (
    <>
      {metadata.warnings.length > 0 && (
        <section
          aria-label="Metadata warnings"
          className="image-detail-metadata-warning"
          role="status"
        >
          <p>Some CivitAI metadata cannot be used for a local re-run:</p>
          <ul>
            {metadata.warnings.map((warning, index) => (
              <li key={index}>{warning}</li>
            ))}
          </ul>
        </section>
      )}
      <dl className="image-detail-facts">
        <div className="image-detail-fact-wide">
          <dt>Prompt</dt>
          <dd>{metadata.prompt ?? "Not provided by CivitAI"}</dd>
        </div>
        <div className="image-detail-fact-wide">
          <dt>Negative prompt</dt>
          <dd>{metadata.negativePrompt ?? "Not provided by CivitAI"}</dd>
        </div>
        <div>
          <dt>Seed</dt>
          <dd>{metadata.seed ?? "Not provided by CivitAI"}</dd>
        </div>
        <div>
          <dt>Sampling</dt>
          <dd>{sampling || "Not provided by CivitAI"}</dd>
        </div>
        <div>
          <dt>Model in image metadata</dt>
          <dd>{metadata.model ?? "Not provided by CivitAI"}</dd>
        </div>
        <div>
          <dt>Version in image metadata</dt>
          <dd>{metadata.version ?? "Not provided by CivitAI"}</dd>
        </div>
        <div>
          <dt>Generation dimensions</dt>
          <dd>{metadata.size ?? "Not provided by CivitAI"}</dd>
        </div>
        <div>
          <dt>Image dimensions</dt>
          <dd>
            {image.width && image.height
              ? `${image.width} × ${image.height}`
              : "Not provided by CivitAI"}
          </dd>
        </div>
        <div>
          <dt>Image rating</dt>
          <dd>
            {image.nsfwLevel === null
              ? "Unknown — CivitAI did not provide an image rating."
              : image.nsfwLevel > 2
                ? `Potentially NSFW — CivitAI image rating ${image.nsfwLevel}.`
                : `Not flagged as NSFW — CivitAI image rating ${image.nsfwLevel}; this is not an independent safety assessment.`}
          </dd>
        </div>
        <div className="image-detail-fact-wide">
          <dt>Provenance</dt>
          <dd>
            CivitAI · {model.name} ({model.id}) · {version.name} ({version.id})
          </dd>
        </div>
      </dl>
      <div className="detail-actions">
        <button
          className="button-primary"
          disabled={!eligibility}
          onClick={() => eligibility && onPrepareRerun(eligibility.prefill)}
          type="button"
        >
          Prepare re-run in Create
        </button>
        <button
          className="button-secondary"
          disabled={!eligibility || sourcing}
          onClick={() =>
            eligibility && void prepareFromImage(eligibility.prefill)
          }
          type="button"
        >
          {sourcing ? "Downloading image…" : "Re-run from this image"}
        </button>
        {sourceError && (
          <p className="dependency-error" role="alert">
            {sourceError}
          </p>
        )}
        {rerun?.image === image && rerun.status === "loading" && (
          <p className="muted-copy" role="status">
            Checking available local models and settings…
          </p>
        )}
        {rerun?.image === image && rerun.status === "error" && (
          <p className="dependency-error" role="alert">
            {rerun.message}
          </p>
        )}
        {eligibility && (
          <ul className="muted-copy" aria-label="Re-run preparation notes">
            {eligibility.notices
              .filter((notice) => !metadata.warnings.includes(notice))
              .map((notice) => (
                <li key={notice}>{notice}</li>
              ))}
          </ul>
        )}
        {eligibility && (
          <p className="muted-copy">
            Create will be prefilled for review. Results may differ from this
            remote example.
          </p>
        )}
      </div>
    </>
  );
}

export function CivitaiDetail({
  fileControls,
  modelId,
  bookmark,
  bookmarkControls,
  imports,
  blurMatureImages,
  showMature,
  onOpenSettings,
  onCatalogObserved,
  onMatureHidden,
  onMaturityObservationStart,
  onMaturityObserved,
  onRerunExample,
  onQueued,
  onClose,
}: {
  fileControls: FileControls;
  modelId: number;
  bookmark: ModelBookmark | null;
  bookmarkControls: BookmarkControls;
  imports: LocalImport[] | null;
  blurMatureImages: boolean;
  showMature: boolean;
  onOpenSettings: () => void;
  onCatalogObserved: (
    warning?: string | null,
  ) => Promise<ModelBookmarksResponse | null>;
  onMatureHidden: (modelId: number, reason: string) => void;
  onMaturityObservationStart: () => number;
  onMaturityObserved: (
    model: CivitaiModel,
    warning: string | null | undefined,
    startedAt: number,
  ) => void;
  onRerunExample: (prefill: CivitaiExampleRerunPrefill) => void;
  onQueued: (jobs: DownloadJob[]) => void;
  onClose: () => void;
}) {
  const [model, setModel] = useState<CivitaiModel | null>(null);
  const [credentialAvailable, setCredentialAvailable] = useState(false);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [loadAttempt, setLoadAttempt] = useState(0);
  const [cachedVisible, setCachedVisible] = useState(false);
  const [versionId, setVersionId] = useState<number | null>(null);
  const version =
    model?.versions.find((candidate) => candidate.id === versionId) ?? null;
  const [examplesRetry, setExamplesRetry] = useState(0);
  const [examples, setExamples] = useState<
    | { versionId: number; status: "loading" }
    | { versionId: number; status: "error"; message: string }
    | {
        versionId: number;
        status: "ready";
        value: CivitaiVersionExamples;
      }
    | null
  >(null);
  const [exampleIndex, setExampleIndex] = useState(0);
  const [failedExampleUrls, setFailedExampleUrls] = useState<Set<string>>(
    () => new Set(),
  );
  const [selectedExample, setSelectedExample] =
    useState<CivitaiExampleImage | null>(null);
  const [rerunCheck, setRerunCheck] = useState<ExampleRerunState | null>(null);
  const [checks, setChecks] = useState<Record<string, RemoteFileCompatibility>>(
    {},
  );
  const [checking, setChecking] = useState(false);
  const [selectedIds, setSelectedIds] = useState<number[]>([]);
  const [confirmed, setConfirmed] = useState(false);
  const [reviewingDownload, setReviewingDownload] = useState(false);
  const [queueing, setQueueing] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const notify = useToast();
  const mounted = useRef(true);
  const checkRequest = useRef(0);
  const [checkProgress, setCheckProgress] = useState({ done: 0, total: 0 });

  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
      checkRequest.current += 1;
    };
  }, []);

  useEffect(() => {
    let active = true;
    setLoadError(null);
    setCachedVisible(false);
    const startedAt = onMaturityObservationStart();
    void getCivitaiModel(modelId)
      .then((response) => {
        onMaturityObserved(response.model, response.bookmarkWarning, startedAt);
        void onCatalogObserved(response.bookmarkWarning);
        if (!active) return;
        setModel(response.model);
        setCredentialAvailable(response.credentialAvailable);
        setVersionId(response.model.versions[0]?.id ?? null);
      })
      .catch((failure: unknown) => {
        if (failure instanceof CivitaiVisibilityError) {
          onMatureHidden(modelId, failure.message);
          const warning =
            !active &&
            (!(failure instanceof MatureCatalogHiddenError) ||
              failure.message.includes("Cannot refresh model bookmarks:"))
              ? failure.message
              : undefined;
          void onCatalogObserved(warning);
          if (active) {
            setLoadError(errorMessage(failure));
            setModel(null);
          }
          return;
        }
        if (!active) return;
        setLoadError(errorMessage(failure));
        void onCatalogObserved().then((snapshot) => {
          if (active) {
            setCachedVisible(
              Boolean(
                [
                  ...(snapshot?.bookmarks ?? []),
                  ...(snapshot?.downloadedPages ?? []),
                ].some(
                  (item) =>
                    item.kind === "civitai" && item.modelId === String(modelId),
                ),
              ),
            );
          }
        });
      });
    return () => {
      active = false;
    };
  }, [
    modelId,
    loadAttempt,
    onCatalogObserved,
    onMatureHidden,
    onMaturityObservationStart,
    onMaturityObserved,
  ]);

  useEffect(() => {
    if (!model || versionId === null) {
      setExamples(null);
      return;
    }
    let active = true;
    const requestedModelId = model.id;
    const requestedVersionId = versionId;
    setExamples({ versionId: requestedVersionId, status: "loading" });
    setExampleIndex(0);
    setFailedExampleUrls(new Set());
    void getCivitaiVersionExamples(requestedModelId, requestedVersionId)
      .then((response) => {
        if (!active) return;
        if (
          response.examples.modelId !== requestedModelId ||
          response.examples.versionId !== requestedVersionId
        ) {
          throw new Error(
            "CivitAI returned examples for a different model version.",
          );
        }
        setExamples({
          versionId: requestedVersionId,
          status: "ready",
          value: response.examples,
        });
      })
      .catch((failure: unknown) => {
        if (active)
          setExamples({
            versionId: requestedVersionId,
            status: "error",
            message: errorMessage(failure),
          });
      });
    return () => {
      active = false;
    };
  }, [model, versionId, examplesRetry]);

  useEffect(() => {
    if (!selectedExample || !model || !version) {
      setRerunCheck(null);
      return;
    }
    let active = true;
    const image = selectedExample;
    setRerunCheck({ image, status: "loading" });
    void getGenerationOptions()
      .then((response) => {
        if (active)
          setRerunCheck({
            image,
            status: "ready",
            eligibility: prepareCivitaiExampleRerun(
              image,
              model,
              version,
              response.models,
            ),
          });
      })
      .catch((failure: unknown) => {
        if (active)
          setRerunCheck({
            image,
            status: "error",
            message: `Could not check local model availability: ${errorMessage(failure)}`,
          });
      });
    return () => {
      active = false;
    };
  }, [selectedExample, model, version]);

  const files = version?.files ?? [];
  const eligible = (file: CivitaiFile) =>
    file.blockedReason === null && file.sha256 !== null;
  const eligibleIds = files.filter(eligible).map((file) => file.id);
  const fileJob = (id: number, sha256: string | null) =>
    latestJob(fileControls, (candidate) => {
      const source = candidate.source;
      return (
        source?.kind === "civitai" &&
        source.modelId === String(modelId) &&
        source.versionId === version?.id &&
        source.fileId === id &&
        source.sha256.toLowerCase() === sha256?.toLowerCase()
      );
    });
  const localFile = (sha256: string | null) =>
    sha256
      ? imports?.find(
          (item) =>
            item.available &&
            item.sha256?.toLowerCase() === sha256.toLowerCase(),
        )
      : undefined;
  const selectedFiles = files.filter(
    (file) =>
      selectedIds.includes(file.id) &&
      !localFile(file.sha256) &&
      !activeJobStatuses.includes(
        fileJob(file.id, file.sha256)?.status ?? "completed",
      ),
  );
  const selectedBytes = selectedFiles.reduce<number | null>(
    (total, file) =>
      total === null || file.sizeBytes === null ? null : total + file.sizeBytes,
    0,
  );
  const unusableSelected = selectedFiles.filter((file) => {
    const check = checks[String(file.id)];
    const usability = check?.usability;
    return (
      (check?.role === "lora" && check.status === "unsupported") ||
      (usability !== undefined &&
        usability !== null &&
        usability.status !== "ready" &&
        !isInpaintingOnlyCheck(check))
    );
  }).length;
  const sortedFiles = [...files].sort(
    (left, right) => Number(eligible(right)) - Number(eligible(left)),
  );
  const estimatedFiles = (
    model?.kind === "lora" || model?.kind === "vae" ? [] : sortedFiles
  )
    .filter((file) => eligible(file) && file.sizeBytes !== null)
    .slice(0, MAX_FILE_ESTIMATES);
  const fileEstimateResults = useFitEstimates(
    estimatedFiles.map((file) => ({
      architecture: checks[String(file.id)]?.architecture ?? null,
      weightBytes: file.sizeBytes,
    })),
  );
  const fileEstimates = new Map(
    fileEstimateResults
      ? estimatedFiles.map((file, index) => [
          file.id,
          fileEstimateResults[index],
        ])
      : [],
  );

  const chooseVersion = (id: number) => {
    checkRequest.current += 1;
    setChecking(false);
    setVersionId(id);
    setChecks({});
    setSelectedIds([]);
    setSelectedExample(null);
    setRerunCheck(null);
    setConfirmed(false);
    setError(null);
  };

  const checkCompatibility = async () => {
    if (!model || !version || checking) return;
    const candidates = selectedIds.filter((id) => eligibleIds.includes(id));
    if (!candidates.length) return;
    const request = ++checkRequest.current;
    setChecking(true);
    setCheckProgress({ done: 0, total: candidates.length });
    for (const [index, id] of candidates.entries()) {
      try {
        const results = await checkCivitaiFiles(model, version, [id]);
        if (!mounted.current || request !== checkRequest.current) return;
        setChecks((current) => ({
          ...current,
          ...Object.fromEntries(
            results.map((check) => [check.filePath, check]),
          ),
        }));
      } catch (failure: unknown) {
        if (!mounted.current || request !== checkRequest.current) return;
        setChecks((current) => ({
          ...current,
          [String(id)]: {
            filePath: String(id),
            status: "unchecked",
            architecture: null,
            role: null,
            code: null,
            reason: errorMessage(failure),
            usability: null,
          },
        }));
      }
      setCheckProgress({ done: index + 1, total: candidates.length });
    }
    if (mounted.current && request === checkRequest.current) setChecking(false);
  };

  const queueSelected = async () => {
    if (!model || !version || !selectedFiles.length || !confirmed || queueing)
      return;
    setQueueing(true);
    setError(null);
    const queued: DownloadJob[] = [];
    const failures: string[] = [];
    for (const file of selectedFiles) {
      try {
        queued.push((await enqueueCivitaiDownload(model, version, file)).job);
        setSelectedIds((ids) => ids.filter((id) => id !== file.id));
      } catch (failure: unknown) {
        failures.push(`${file.name}: ${errorMessage(failure)}`);
      }
    }
    if (queued.length > 0) {
      onQueued(queued);
      notify(
        `Added ${queued.length} ${queued.length === 1 ? "file" : "files"} to the download queue. Track progress in My models; you can keep searching.`,
      );
    }
    if (failures.length > 0) setError(failures.join("\n"));
    setConfirmed(false);
    setQueueing(false);
  };

  const currentExamples = examples?.versionId === versionId ? examples : null;
  const exampleImages =
    currentExamples?.status === "ready" ? currentExamples.value.images : [];

  if (model?.nsfw && !showMature) {
    return (
      <article aria-labelledby="civitai-title" className="detail-card">
        <DetailHeading
          badge="CivitAI"
          id="civitai-title"
          onClose={onClose}
          title="CivitAI model"
        />
        <p>This model is hidden by your mature-content setting.</p>
      </article>
    );
  }

  const detailBookmark = model
    ? civitaiBookmark(model)
    : !loadError || cachedVisible
      ? bookmark
      : null;
  return (
    <article aria-labelledby="civitai-title" className="detail-card">
      <DetailHeading
        badge="CivitAI"
        bookmark={
          detailBookmark && (
            <BookmarkButton
              bookmark={detailBookmark}
              controls={bookmarkControls}
            />
          )
        }
        id="civitai-title"
        onClose={onClose}
        providerLink={
          (model || cachedVisible) && (
            <ProviderLink
              provider="CivitAI"
              href={`https://civitai.com/models/${modelId}${version ? `?modelVersionId=${version.id}` : ""}`}
              onOpen={() => openCivitaiModelPage(modelId, version?.id ?? null)}
              onError={setError}
            />
          )
        }
        title={
          model?.name ??
          (cachedVisible ? bookmark?.displayName : null) ??
          "CivitAI model"
        }
      />
      {!model && !loadError && <p role="status">Loading model details…</p>}
      {!model && error && (
        <p className="dependency-error" role="alert">
          {error}
        </p>
      )}
      {!model && cachedVisible && (
        <OtherLocalFiles
          imports={imports}
          controls={fileControls}
          bookmarks={bookmarkControls.snapshot}
          kind="civitai"
          modelId={String(modelId)}
        />
      )}
      {loadError && (
        <div>
          <p className="dependency-error" role="alert">
            {loadError}
          </p>
          {cachedVisible && bookmark && (
            <p className="muted-copy">
              Last saved{bookmark.creator ? ` by ${bookmark.creator}` : ""}.
              Catalog metadata and availability may have changed.
            </p>
          )}
          <button
            className="button-secondary button-small"
            onClick={() => setLoadAttempt((attempt) => attempt + 1)}
            type="button"
          >
            Retry model details
          </button>
        </div>
      )}
      {model && (
        <div className="hugging-face-detail">
          {model.versions.length > 1 && (
            <label className="civitai-version-select">
              Version
              <select
                disabled={queueing}
                onChange={(event) => chooseVersion(Number(event.target.value))}
                value={versionId ?? ""}
              >
                {model.versions.map((candidate) => (
                  <option key={candidate.id} value={candidate.id}>
                    {candidate.name}
                    {candidate.baseModel ? ` · ${candidate.baseModel}` : ""}
                  </option>
                ))}
              </select>
            </label>
          )}
          {version?.availability === "EarlyAccess" && (
            <p className="license-warning" role="status">
              This version is in early access. CivitAI may refuse downloads
              unless your account has access.
            </p>
          )}
          {!credentialAvailable && (
            <div className="catalog-access-required">
              <p>
                Some creators require sign-in to download. If a check or
                download asks for it, save a CivitAI API key.
              </p>
              <button
                className="button-secondary"
                type="button"
                onClick={onOpenSettings}
              >
                Manage access in Settings
              </button>
            </div>
          )}

          <div className="section-heading">
            <h3>Files</h3>
            <div className="section-heading-actions">
              {eligibleIds.length > 0 && (
                <button
                  className="button-secondary button-small compatibility-check-button"
                  disabled={
                    checking ||
                    !selectedIds.some((id) => eligibleIds.includes(id))
                  }
                  onClick={() => void checkCompatibility()}
                  type="button"
                >
                  <span aria-live="polite" aria-atomic="true">
                    {checking
                      ? `Checked ${checkProgress.done} of ${checkProgress.total} selected files`
                      : Object.keys(checks).length > 0
                        ? "Check again"
                        : "Check compatibility"}
                  </span>
                </button>
              )}
              <button
                className="button-primary button-small"
                disabled={!version || !selectedFiles.length || queueing}
                onClick={() => {
                  setConfirmed(false);
                  setReviewingDownload(true);
                }}
                type="button"
              >
                {queueing ? "Adding to queue…" : "Download selected files"}
              </button>
            </div>
          </div>
          <p className="muted-copy">
            {model.kind === "lora"
              ? "Check compatibility reads only selected files' headers. The detected family is a hint, not a guarantee that an adapter works with a particular model."
              : "Check compatibility reads only selected files' headers to see whether DM Studio can use them. Memory estimates use each file's size and, once checked, its detected model type; they are guidance only."}
          </p>
          {files.length === 0 && <p>No files were listed for this version.</p>}
          <ul className="model-file-list" aria-label="Files">
            {sortedFiles.map((file) => {
              const local = localFile(file.sha256);
              const registered = imports?.filter(
                (item) =>
                  item.sha256 !== null &&
                  item.sha256.toLowerCase() === file.sha256?.toLowerCase(),
              );
              const job = fileJob(file.id, file.sha256);
              const disabled =
                checking ||
                queueing ||
                Boolean(job && activeJobStatuses.includes(job.status)) ||
                Boolean(local) ||
                imports === null ||
                !eligible(file);
              const compatibility = remoteStatusLabel(
                checks[String(file.id)],
                checking && selectedIds.includes(file.id),
              );
              const details = [file.format, file.precision, file.sizeVariant]
                .filter(Boolean)
                .join(" · ");
              return (
                <li
                  className="model-file-card"
                  data-local={Boolean(local)}
                  key={file.id}
                >
                  <label
                    className="model-file-row"
                    data-selected={selectedIds.includes(file.id)}
                    data-disabled={disabled}
                  >
                    <input
                      type="checkbox"
                      aria-label={`Select ${file.name} for download`}
                      checked={selectedIds.includes(file.id) && !local}
                      disabled={disabled}
                      onChange={(event) => {
                        const checked = event.target.checked;
                        setSelectedIds((ids) =>
                          checked
                            ? [...ids, file.id]
                            : ids.filter((id) => id !== file.id),
                        );
                        setConfirmed(false);
                        setError(null);
                      }}
                    />
                    <span className="model-file-info">
                      <span className="model-file-name">{file.name}</span>
                      <span
                        className="model-file-metadata"
                        data-tone={
                          local || !eligible(file)
                            ? "muted"
                            : compatibility.tone
                        }
                      >
                        {local
                          ? "Downloaded"
                          : imports === null
                            ? "Refresh files to check local availability"
                            : (file.blockedReason ?? compatibility.text)}
                      </span>
                      {details && (
                        <span className="model-file-metadata" data-tone="muted">
                          {details}
                        </span>
                      )}
                    </span>
                    <span className="model-file-size">
                      {formatBytes(file.sizeBytes)}
                      {fileEstimates.get(file.id) && (
                        <FitEstimateBadge
                          estimate={fileEstimates.get(file.id)!}
                        />
                      )}
                    </span>
                  </label>
                  {job && (
                    <FileDownloadStatus job={job} controls={fileControls} />
                  )}
                  {registered?.map((item) => (
                    <InlineLocalFile
                      key={item.sourcePath}
                      item={item}
                      controls={fileControls}
                    />
                  ))}
                </li>
              );
            })}
          </ul>
          {version && reviewingDownload && (
            <ConfirmDialog
              title="Download selected files?"
              cancelLabel="Cancel"
              confirmLabel={`Add ${selectedFiles.length} ${selectedFiles.length === 1 ? "file" : "files"} to queue`}
              confirmVariant="primary"
              busy={queueing}
              confirmDisabled={!confirmed || !selectedFiles.length}
              onCancel={() => setReviewingDownload(false)}
              onConfirm={() => {
                setReviewingDownload(false);
                void queueSelected();
              }}
            >
              <p>
                {selectedFiles.length}{" "}
                {selectedFiles.length === 1 ? "file" : "files"} selected ·{" "}
                {formatBytes(selectedBytes)}
              </p>
              <ul aria-label="Files to download">
                {selectedFiles.map((file) => (
                  <li key={file.id}>
                    {file.name} ({formatBytes(file.sizeBytes)})
                  </li>
                ))}
              </ul>
              <p>
                Commercial use:{" "}
                {model.commercialUse.length === 0
                  ? "Not permitted by the creator"
                  : model.commercialUse.join(", ")}
              </p>
              {selectedFiles.some((file) => !checks[String(file.id)]) && (
                <p role="status">
                  Check compatibility to see whether DM Studio can use the
                  selected files.
                </p>
              )}
              {unusableSelected > 0 && (
                <p className="license-warning" role="status">
                  {unusableSelected} selected{" "}
                  {unusableSelected === 1 ? "file" : "files"}{" "}
                  {model.kind === "lora"
                    ? "could not be recognized as LoRA adapters."
                    : "won't be ready to generate in DM Studio after download."}
                </p>
              )}
              <p>
                Files are pinned to CivitAI version {version.name} ({version.id}
                ) and verified by SHA-256 before they are saved.
              </p>
              <label>
                <input
                  checked={confirmed}
                  disabled={queueing}
                  onChange={(event) => setConfirmed(event.target.checked)}
                  type="checkbox"
                />{" "}
                I reviewed the creator's permissions and want to download the
                selected files.
              </label>
            </ConfirmDialog>
          )}
          {error && (
            <p className="dependency-error" role="alert">
              {error}
            </p>
          )}
          <OtherLocalFiles
            imports={imports}
            controls={fileControls}
            bookmarks={bookmarkControls.snapshot}
            kind="civitai"
            modelId={String(modelId)}
            exclude={files.map((file) => file.sha256)}
          />
          <hr className="model-files-separator" />
          <dl className="detail-facts">
            {(model.kind === "lora" || model.kind === "vae") && (
              <div>
                <dt>Resource</dt>
                <dd>
                  {model.kind === "vae" ? "VAE component" : "LoRA adapter"}
                </dd>
              </div>
            )}
            <div>
              <dt>Creator</dt>
              <dd>{model.creator ?? "Not listed"}</dd>
            </div>
            <div>
              <dt>Commercial use</dt>
              <dd>
                {model.commercialUse.length === 0
                  ? "Not permitted by the creator"
                  : model.commercialUse.join(", ")}
              </dd>
            </div>
            {version && (
              <div>
                <dt>Declared base model</dt>
                <dd>{version.baseModel ?? "Not declared"}</dd>
              </div>
            )}
            {model.nsfw && (
              <div>
                <dt>Content</dt>
                <dd>Marked mature by CivitAI</dd>
              </div>
            )}
          </dl>
          <ModelDescription
            text={model.description}
            html
            baseUrl={`https://civitai.com/models/${model.id}`}
          />
          {version?.description && (
            <ModelDescription
              key={version.id}
              text={version.description}
              html
              heading={`About version ${version.name}`}
              baseUrl={`https://civitai.com/models/${model.id}?modelVersionId=${version.id}`}
            />
          )}
          <p className="muted-copy">
            The creator declares the base model and permissions; DM Studio
            identifies files by reading their headers. Description images are
            loaded from the creator's linked hosts.
          </p>
          <section
            aria-label="CivitAI example images"
            className="civitai-showcase"
          >
            <h3>Examples</h3>
            {!version && (
              <p className="muted-copy">
                Select a version to see its available examples.
              </p>
            )}
            {currentExamples?.status === "loading" && (
              <p className="muted-copy" role="status">
                Loading examples for {version?.name}…
              </p>
            )}
            {currentExamples?.status === "error" && (
              <div>
                <p className="dependency-error" role="alert">
                  {currentExamples.message}
                </p>
                <button
                  className="button-secondary"
                  onClick={() => setExamplesRetry((retry) => retry + 1)}
                  type="button"
                >
                  Retry examples
                </button>
              </div>
            )}
            {currentExamples?.status === "ready" &&
              currentExamples.value.images.length === 0 && (
                <p className="muted-copy">
                  No examples are available for this version. The files list
                  above remains available.
                </p>
              )}
            {exampleImages.length > 0 && version && model && (
              <div
                aria-label="Scrollable example images"
                className="civitai-showcase-carousel"
                role="group"
                onKeyDown={(event) => {
                  if (
                    !["ArrowLeft", "ArrowRight", "Home", "End"].includes(
                      event.key,
                    )
                  )
                    return;
                  const buttons = Array.from(
                    event.currentTarget.querySelectorAll<HTMLButtonElement>(
                      "button:not([disabled])",
                    ),
                  );
                  const index = buttons.findIndex(
                    (button) => button === event.target,
                  );
                  if (index < 0) return;
                  event.preventDefault();
                  const nextIndex =
                    event.key === "Home"
                      ? 0
                      : event.key === "End"
                        ? buttons.length - 1
                        : Math.max(
                            0,
                            Math.min(
                              buttons.length - 1,
                              index + (event.key === "ArrowRight" ? 1 : -1),
                            ),
                          );
                  buttons[nextIndex]?.focus();
                }}
              >
                {exampleImages.map((image, index) => (
                  <button
                    aria-label={`Open example ${index + 1} of ${exampleImages.length}`}
                    className="civitai-showcase-image"
                    key={`${image.url}-${index}`}
                    style={{
                      aspectRatio:
                        image.width && image.height
                          ? `${image.width} / ${image.height}`
                          : "1 / 1",
                    }}
                    data-blurred={
                      blurMatureImages &&
                      image.nsfwLevel !== null &&
                      image.nsfwLevel > 2
                    }
                    disabled={failedExampleUrls.has(image.url)}
                    onClick={() => {
                      setExampleIndex(index);
                      setSelectedExample(image);
                    }}
                    type="button"
                  >
                    {failedExampleUrls.has(image.url) ? (
                      <span role="img" aria-label="Example image unavailable">
                        This example image could not be loaded.
                      </span>
                    ) : (
                      <img
                        alt=""
                        loading="lazy"
                        onError={() =>
                          setFailedExampleUrls((current) =>
                            new Set(current).add(image.url),
                          )
                        }
                        referrerPolicy="no-referrer"
                        src={image.url}
                      />
                    )}
                    {image.nsfwLevel !== null && image.nsfwLevel > 2 && (
                      <span className="gallery-content-label">
                        Potentially NSFW · CivitAI rating {image.nsfwLevel}
                      </span>
                    )}
                  </button>
                ))}
              </div>
            )}
            {selectedExample && version && model && (
              <ImageDetailDialog
                alt={`CivitAI example ${exampleIndex + 1} for ${model.name}, version ${version.name}`}
                onClose={() => setSelectedExample(null)}
                src={selectedExample.url}
                title={`Example ${exampleIndex + 1} · ${version.name}`}
              >
                <CivitaiExampleFacts
                  image={selectedExample}
                  model={model}
                  onPrepareRerun={(prefill) => {
                    setSelectedExample(null);
                    onRerunExample(prefill);
                  }}
                  rerun={
                    rerunCheck?.image === selectedExample ? rerunCheck : null
                  }
                  version={version}
                />
              </ImageDetailDialog>
            )}
          </section>
        </div>
      )}
    </article>
  );
}

export function LocalFileDetail({
  embedded = false,
  item,
  usedBy,
  removalBlocked,
  onOpenRecipe,
  onCreate,
  onRemoved,
  onClose,
}: {
  embedded?: boolean;
  item: LocalImport;
  usedBy: CatalogRecipe[];
  removalBlocked: boolean;
  onOpenRecipe: (recipeId: string) => void;
  onCreate: () => void;
  onRemoved: (message: string) => void;
  onClose: () => void;
}) {
  const [review, setReview] = useState<FileRemovalReview | null>(null);
  const titleId = useId();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const downloaded = isDownloadedFile(item);
  const state = fileState(item, usedBy);
  const managed = item.relativePath !== null;
  const [estimate] =
    useFitEstimates(
      state === "used" || state === "ready"
        ? [{ architecture: item.architecture, weightBytes: item.sizeBytes }]
        : [],
    ) ?? [];

  const startRemoval = async () => {
    setBusy(true);
    setError(null);
    try {
      setReview(await reviewLocalFileRemoval(item.sourcePath));
    } catch (failure: unknown) {
      setError(errorMessage(failure));
    } finally {
      setBusy(false);
    }
  };

  const confirmRemoval = async () => {
    if (!review) return;
    setBusy(true);
    setError(null);
    try {
      await removeLocalFile(review);
      onRemoved(
        review.managed
          ? "Downloaded file deleted. Setups that used it will need it again."
          : "Removed from the list. The original file was not deleted.",
      );
    } catch (failure: unknown) {
      setError(errorMessage(failure));
      setBusy(false);
    }
  };

  return (
    <article
      aria-labelledby={embedded ? undefined : titleId}
      className={embedded ? "local-file-content" : "detail-card"}
    >
      {!embedded && (
        <DetailHeading
          badge={downloaded ? "Downloaded" : "Imported"}
          id={titleId}
          onClose={onClose}
          title={item.displayName}
        />
      )}
      <p className="detail-lead" data-tone={state}>
        {state === "used" &&
          `Part of the ${usedBy.map((recipe) => recipe.displayName).join(", ")} setup. Create images with it from that setup or the Create page.`}
        {(state === "ready" || state === "unusable") &&
          (item.inpaintingSupport?.supported &&
          item.inpaintingSupport.inpaintingOnly
            ? "This dedicated inpainting checkpoint is ready to use with a source image and painted mask. It cannot generate from text alone or use an unmasked source."
            : usabilityExplanation(item.usability))}
        {state === "adapter" &&
          `This SafeTensors LoRA can be selected in Create alongside a compatible model. ${item.architecture ? "Its detected family is a suggestion, not a guarantee." : "Its model family is unknown and requires confirmation."}`}
        {state === "missing" &&
          "The file was moved, deleted, or changed since it was added. Download or import it again."}
      </p>
      {item.available &&
        item.inpaintingSupport?.supported &&
        !item.inpaintingSupport.inpaintingOnly && (
          <p className="muted-copy">
            This checkpoint is also available for inpainting on this device.
            Individual checkpoints are not all tested.
          </p>
        )}
      <dl className="detail-facts">
        <div>
          <dt>Size</dt>
          <dd>{formatBytes(item.sizeBytes)}</dd>
        </div>
        <div>
          <dt>Storage</dt>
          <dd>
            {managed ? "DM Studio storage" : "Original location (not copied)"}
          </dd>
        </div>
        <div className="detail-fact-wide">
          <dt>Location</dt>
          <dd className="local-model-path">{item.filePath}</dd>
        </div>
      </dl>
      {estimate && <FitEstimateSummary estimate={estimate} />}
      <div className="detail-actions">
        {state === "ready" && (
          <button className="button-primary" onClick={onCreate} type="button">
            Create with this file
          </button>
        )}
        {usedBy.map((recipe) => (
          <button
            className="button-secondary"
            key={recipe.id}
            onClick={() => onOpenRecipe(recipe.id)}
            type="button"
          >
            Open {recipe.displayName} setup
          </button>
        ))}
        <button
          className="button-secondary"
          disabled={!item.available}
          onClick={() => {
            setError(null);
            void revealLocalModelFile(item.sourcePath).catch(
              (failure: unknown) => setError(errorMessage(failure)),
            );
          }}
          type="button"
        >
          {navigator.userAgent.includes("Mac")
            ? "Show in Finder"
            : "Show in file manager"}
        </button>
        {!review && (
          <button
            className="button-secondary button-destructive"
            disabled={busy || removalBlocked}
            onClick={() => void startRemoval()}
            type="button"
          >
            {managed ? "Delete file" : "Remove from list"}
          </button>
        )}
      </div>
      {removalBlocked && !review && (
        <p className="muted-copy">
          Files can't be removed while a download is in progress.
        </p>
      )}
      {review && (
        <ConfirmDialog
          title={
            review.managed
              ? "Delete this file from DM Studio storage?"
              : "Remove this file from the list?"
          }
          cancelLabel="Keep file"
          confirmLabel={
            busy
              ? "Removing…"
              : review.managed
                ? "Confirm deletion"
                : "Confirm removal"
          }
          busy={busy}
          onCancel={() => {
            setReview(null);
            setError(null);
          }}
          onConfirm={() => void confirmRemoval()}
        >
          <p className="local-model-path">{item.displayName}</p>
          <p>
            {formatBytes(review.sizeBytes)}
            {review.managed
              ? " will be permanently deleted."
              : ". The original file will not be deleted."}
          </p>
          {review.affectedRecipes.length > 0 && (
            <>
              <p>Setups that will need this file again:</p>
              <ul aria-label="Affected model setups">
                {review.affectedRecipes.map((name) => (
                  <li key={name}>{name}</li>
                ))}
              </ul>
            </>
          )}
          {error && (
            <p className="dependency-error" role="alert">
              {error}
            </p>
          )}
        </ConfirmDialog>
      )}
      {error && !review && (
        <p className="dependency-error" role="alert">
          {error}
        </p>
      )}
    </article>
  );
}

export function UnavailableBookmarkDetail({
  bookmark,
  bookmarkControls,
  onClose,
}: {
  bookmark: ModelBookmark;
  bookmarkControls: BookmarkControls;
  onClose: () => void;
}) {
  const local = bookmark.kind === "local";
  return (
    <article aria-labelledby="saved-unavailable-title" className="detail-card">
      <DetailHeading
        badge={local ? "Local file" : undefined}
        bookmark={
          <BookmarkButton bookmark={bookmark} controls={bookmarkControls} />
        }
        id="saved-unavailable-title"
        onClose={onClose}
        title={bookmark.displayName}
      />
      <p className="detail-lead">
        {local
          ? "This file is no longer registered in My models. Its original location may still exist."
          : "This setup is not available in the current bundled catalog."}
      </p>
      {bookmark.sourcePath && (
        <p className="local-model-path">{bookmark.sourcePath}</p>
      )}
      <p className="muted-copy">
        This is last-saved information; it does not confirm availability or
        compatibility. Removing the bookmark does not delete model files.
      </p>
    </article>
  );
}
