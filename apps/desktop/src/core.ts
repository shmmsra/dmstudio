import { invoke } from "./diagnostics";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export interface ServiceHealth {
  state: "available" | "unavailable";
  message: string | null;
  recovery: string | null;
}

function isDownloadJob(value: unknown): value is DownloadJob {
  return (
    isRecord(value) &&
    typeof value.id === "string" &&
    /^[a-f0-9]{64}$/.test(value.id) &&
    typeof value.displayName === "string" &&
    (value.kind === "hugging_face_file" ||
      value.kind === "civitai_file" ||
      value.kind === "recipe") &&
    [
      "queued",
      "downloading",
      "verifying",
      "saving",
      "cancelling",
      "interrupted",
      "failed",
      "cancelled",
      "completed",
    ].includes(String(value.status)) &&
    (value.source === undefined || isDownloadSource(value.source)) &&
    isOptionalByteCount(value.receivedBytes) &&
    isOptionalByteCount(value.totalBytes) &&
    (value.error === null || typeof value.error === "string")
  );
}

function isDownloadJobsResponse(value: unknown): value is DownloadJobsResponse {
  return (
    supportsContractVersion(value) &&
    Array.isArray(value.jobs) &&
    value.jobs.every(isDownloadJob)
  );
}

function isDownloadJobResponse(value: unknown): value is DownloadJobResponse {
  return (
    supportsContractVersion(value) &&
    isRecord(value.job) &&
    isDownloadJob(value.job)
  );
}

export interface CoreStatus {
  apiVersion: string;
  core: ServiceHealth;
  worker: ServiceHealth;
}

export interface CoreCapabilities {
  apiVersion: string;
  capabilities: string[];
}

export interface FitQuery {
  recipeId: string;
  quantization: string | null;
  width: number;
  height: number;
  workload: {
    modelSha256: string;
    bridgeSha256: string;
    executionPolicy: string;
    backend: string;
    steps: number;
    prompt: string;
  } | null;
}

export interface GpuMemory {
  vendor: string | null;
  model: string | null;
  kind: "unified" | "discrete_vram";
  totalBytes: number | null;
  availableBytes: number | null;
  workingSetLimitBytes: number | null;
}

export interface HardwareSnapshot {
  hardwareKey: string | null;
  systemTotalBytes: number | null;
  systemUsedBytes: number | null;
  systemAvailableBytes: number | null;
  gpu: GpuMemory | null;
}

export interface HardwareReport {
  apiVersion: string;
  snapshot: HardwareSnapshot;
  warnings: string[];
}

export interface FitResult {
  status: "fits" | "fits_with_offload" | "wont_fit" | "unknown";
  peakMemory: {
    gpuBytes: number;
    systemBytes: number;
    sharedBudgetBytes: number | null;
  } | null;
  evidence: string[];
  limitations: string[];
}

export interface HardwareFitResponse {
  apiVersion: string;
  hardware: HardwareReport;
  fit: FitResult;
  reference: FitQuery;
}

export type FitEstimateStatus =
  "likely_fits" | "tight" | "likely_too_large" | "unknown";

export interface FitEstimateQuery {
  architecture: string | null;
  weightBytes: number | null;
  width?: number | null;
  height?: number | null;
}

export interface FitEstimate {
  status: FitEstimateStatus;
  requiredBytes: number | null;
  availableBytes: number | null;
  systemSpillBytes: number | null;
  usesSystemMemory: boolean;
  width: number;
  height: number;
  notes: string[];
}

export type DependencyRole =
  | "checkpoint"
  | "diffusion-model"
  | "text-encoder"
  | "text-encoder-llm"
  | "vision-encoder-llm"
  | "tokenizer"
  | "vae"
  | "lora";

const DEPENDENCY_ROLES: DependencyRole[] = [
  "checkpoint",
  "diffusion-model",
  "text-encoder",
  "text-encoder-llm",
  "vision-encoder-llm",
  "tokenizer",
  "vae",
  "lora",
];
export type DependencyStatus =
  "cached" | "downloadable" | "uncertain" | "ambiguous" | "unresolved";

export interface DependencyPlan {
  recipeId: string;
  recipeRevision: number;
  architecture: string;
  status: "complete" | "ready_to_download" | "needs_resolution";
  components: {
    requirementId: string;
    role: DependencyRole;
    status: DependencyStatus;
    source: {
      kind: "hugging_face";
      repo_id: string;
      file: string;
      revision: string | null;
      sha256: string | null;
    } | null;
    sizeBytes: number | null;
    localSha256: string | null;
    explanation: string;
  }[];
  unresolved: string[];
}

export interface DependencyPlanResponse {
  apiVersion: string;
  plan: DependencyPlan;
  licenseHint?: string | null;
}

export interface CatalogRecipe {
  id: string;
  revision: number;
  displayName: string;
  status: "experimental" | "stable" | "deprecated";
  architecture: string;
  licenseHint: string | null;
  /** LoRAs the setup ships and applies by default (DMS-020). */
  loras?: RecipeLora[];
  samplePrompts?: RecipeSamplePrompt[];
  /** The official gated model whose license page the setup links to. */
  gatedAccess?: RecipeGatedAccess | null;
}

export interface RecipeGatedAccess {
  licenseName: string;
  repoId: string;
}

export interface RecipeLora {
  sha256: string;
  displayName: string;
  weight: number;
}

export interface RecipeSamplePrompt {
  prompt: string;
  negativePrompt: string | null;
}

function isRecipeLoras(value: unknown): value is RecipeLora[] | undefined {
  return (
    value === undefined ||
    (Array.isArray(value) &&
      value.every(
        (lora) =>
          isRecord(lora) &&
          typeof lora.sha256 === "string" &&
          /^[a-f0-9]{64}$/i.test(lora.sha256) &&
          typeof lora.displayName === "string" &&
          typeof lora.weight === "number" &&
          Number.isFinite(lora.weight),
      ))
  );
}

function isRecipeGatedAccess(
  value: unknown,
): value is RecipeGatedAccess | null | undefined {
  return (
    value === undefined ||
    value === null ||
    (isRecord(value) &&
      typeof value.licenseName === "string" &&
      typeof value.repoId === "string")
  );
}

function isRecipeSamplePrompts(
  value: unknown,
): value is RecipeSamplePrompt[] | undefined {
  return (
    value === undefined ||
    (Array.isArray(value) &&
      value.every(
        (sample) =>
          isRecord(sample) &&
          typeof sample.prompt === "string" &&
          (sample.negativePrompt === null ||
            typeof sample.negativePrompt === "string"),
      ))
  );
}

export interface CatalogRecipesResponse {
  apiVersion: string;
  recipes: CatalogRecipe[];
}

export type BookmarkKind = "huggingface" | "civitai" | "recipe" | "local";

export interface ModelBookmark {
  kind: BookmarkKind;
  modelId: string;
  displayName: string;
  creator: string | null;
  architecture: string | null;
  sourcePath: string | null;
  mature: boolean | null;
  fileHashes: string[];
}

export interface ModelBookmarksResponse {
  apiVersion: string;
  bookmarks: ModelBookmark[];
  links: {
    kind: "huggingface" | "civitai";
    modelId: string;
    sha256: string;
  }[];
  localStates: { sourcePath: string; bookmarked: boolean }[];
  hiddenCount: number;
  downloadedModels?: { kind: "huggingface" | "civitai"; modelId: string }[];
  downloadedPages?: ModelBookmark[];
}

export interface HuggingFaceFile {
  path: string;
  sizeBytes: number | null;
  sha256: string | null;
}

export interface HuggingFaceModel {
  id: string;
  revision: string | null;
  downloads: number | null;
  likes: number | null;
  pipelineTag: string | null;
  gated: boolean;
  license: string | null;
  baseModel?: string | null;
  files: HuggingFaceFile[];
}

export interface HuggingFaceModelsResponse {
  apiVersion: string;
  models: HuggingFaceModel[];
  bookmarkWarning?: string | null;
}

export interface HuggingFaceModelResponse {
  apiVersion: string;
  model: HuggingFaceModel;
  credentialAvailable: boolean;
  bookmarkWarning?: string | null;
}

export interface CivitaiFile {
  id: number;
  name: string;
  kind: string | null;
  format: string | null;
  precision: string | null;
  sizeVariant: string | null;
  sizeBytes: number | null;
  sha256: string | null;
  autoV2: string | null;
  primary: boolean;
  pickleScan: string | null;
  virusScan: string | null;
  /** Why DM Studio will not download this file; null when it can. */
  blockedReason: string | null;
}

export interface CivitaiVersion {
  id: number;
  name: string;
  /** Creator-declared; a hint only. Detection reads file headers. */
  baseModel: string | null;
  availability: string | null;
  description?: string | null;
  files: CivitaiFile[];
}

export interface CivitaiModel {
  id: number;
  name: string;
  kind?: "checkpoint" | "lora" | "vae";
  creator: string | null;
  description?: string | null;
  nsfw: boolean;
  availability: string | null;
  /** Commercial uses the creator permits; empty means none. */
  commercialUse: string[];
  versions: CivitaiVersion[];
}

export interface CivitaiModelsResponse {
  apiVersion: string;
  models: CivitaiModel[];
  /** Whether models CivitAI marks as mature were excluded. */
  matureHidden: boolean;
  hiddenModelIds?: number[];
  bookmarkWarning?: string | null;
}

export interface CivitaiModelResponse {
  apiVersion: string;
  model: CivitaiModel;
  credentialAvailable: boolean;
  bookmarkWarning?: string | null;
}

export interface CivitaiExampleResource {
  kind: string | null;
  name: string | null;
  hash: string | null;
}

export interface CivitaiExampleMetadata {
  prompt: string | null;
  negativePrompt: string | null;
  seed: number | string | null;
  sampler: string | null;
  scheduler: string | null;
  steps: number | null;
  cfgScale: number | null;
  model: string | null;
  modelHash: string | null;
  version: string | null;
  size: string | null;
  resources: CivitaiExampleResource[];
  warnings: string[];
}

export interface CivitaiExampleImage {
  url: string;
  width: number | null;
  height: number | null;
  nsfwLevel: number | null;
  metadata: CivitaiExampleMetadata;
}

export interface CivitaiVersionExamples {
  modelId: number;
  versionId: number;
  images: CivitaiExampleImage[];
}

export interface CivitaiVersionExamplesResponse {
  apiVersion: string;
  examples: CivitaiVersionExamples;
}

export type DownloadJobKind = "hugging_face_file" | "civitai_file" | "recipe";
export type DownloadJobStatus =
  | "queued"
  | "downloading"
  | "verifying"
  | "saving"
  | "cancelling"
  | "interrupted"
  | "failed"
  | "cancelled"
  | "completed";

export interface DownloadJob {
  id: string;
  displayName: string;
  kind: DownloadJobKind;
  status: DownloadJobStatus;
  receivedBytes: number;
  totalBytes: number | null;
  error: string | null;
  source?: DownloadSource;
}

export type DownloadSource =
  | {
      kind: "huggingface";
      modelId: string;
      revision: string;
      filePath: string;
      sha256: string;
    }
  | {
      kind: "civitai";
      modelId: string;
      versionId: number;
      fileId: number;
      sha256: string;
    }
  | { kind: "recipe"; recipeId: string };

function isDownloadSource(value: unknown): value is DownloadSource {
  if (!isRecord(value)) return false;
  if (value.kind === "recipe")
    return typeof value.recipeId === "string" && value.recipeId.length > 0;
  if (
    (value.kind !== "huggingface" && value.kind !== "civitai") ||
    typeof value.modelId !== "string" ||
    !isBookmarkIdentity(value.kind, value.modelId) ||
    typeof value.sha256 !== "string" ||
    !/^[a-f0-9]{64}$/i.test(value.sha256)
  )
    return false;
  return value.kind === "huggingface"
    ? typeof value.revision === "string" &&
        /^[a-f0-9]{40}$/i.test(value.revision) &&
        typeof value.filePath === "string" &&
        value.filePath.length > 0
    : isCount(value.versionId) &&
        value.versionId > 0 &&
        isCount(value.fileId) &&
        value.fileId > 0;
}

export interface DownloadJobsResponse {
  apiVersion: string;
  jobs: DownloadJob[];
}

export interface DownloadJobResponse {
  apiVersion: string;
  job: DownloadJob;
}

export type DownloadQueueProgress = DownloadJob;

/** Whether a file can generate on its own with its family's settings card. */
export type FileUsability =
  | {
      status: "ready";
      architecture: string;
      familyId: string;
      familyRevision: number;
    }
  | { status: "unrecognized"; code: string; reason: string }
  | { status: "ambiguous"; reason: string }
  | { status: "incomplete"; architecture: string; role: string }
  | { status: "family_not_supported"; architecture: string }
  | {
      status: "variant_not_supported";
      architecture: string;
      requirementId: string;
    };

export function isFileUsability(value: unknown): value is FileUsability {
  if (!isRecord(value)) return false;
  switch (value.status) {
    case "ready":
      return (
        typeof value.architecture === "string" &&
        typeof value.familyId === "string" &&
        isCount(value.familyRevision)
      );
    case "unrecognized":
      return typeof value.code === "string" && typeof value.reason === "string";
    case "ambiguous":
      return typeof value.reason === "string";
    case "incomplete":
      return (
        typeof value.architecture === "string" && typeof value.role === "string"
      );
    case "family_not_supported":
      return typeof value.architecture === "string";
    case "variant_not_supported":
      return (
        typeof value.architecture === "string" &&
        typeof value.requirementId === "string"
      );
    default:
      return false;
  }
}

export interface LocalImport {
  displayName: string;
  architecture: string | null;
  status: "detected" | "ambiguous" | "unsupported";
  sourcePath: string;
  sha256: string | null;
  format: string | null;
  sizeBytes: number;
  detectionJson: string;
  relativePath: string | null;
  role: string | null;
  confident: boolean;
  filePath: string;
  available: boolean;
  usability: FileUsability;
  inpaintingSupport?: InpaintingSupport;
  /** When the file was first added to My models (ISO 8601). */
  addedAt?: string;
}

export interface LocalImportsResponse {
  apiVersion: string;
  imports: LocalImport[];
}

export interface PartialDownload {
  id: string;
  displayName: string;
  filePath: string;
  receivedBytes: number;
  totalBytes: number | null;
  state: "partial" | "downloading" | "verifying" | "saving" | "cancelling";
  warning: string | null;
}

export interface FileRemovalReview {
  sourcePath: string;
  filePath: string;
  sha256: string | null;
  sizeBytes: number;
  managed: boolean;
  affectedModels: string[];
  affectedRecipes: string[];
}

function isPartialDownloadsResponse(
  value: unknown,
): value is { apiVersion: string; downloads: PartialDownload[] } {
  return (
    supportsContractVersion(value) &&
    Array.isArray(value.downloads) &&
    value.downloads.every(
      (item: unknown) =>
        isRecord(item) &&
        typeof item.id === "string" &&
        /^[a-f0-9]{64}$/.test(item.id) &&
        typeof item.displayName === "string" &&
        typeof item.filePath === "string" &&
        typeof item.receivedBytes === "number" &&
        isOptionalByteCount(item.receivedBytes) &&
        isOptionalByteCount(item.totalBytes) &&
        [
          "partial",
          "downloading",
          "verifying",
          "saving",
          "cancelling",
        ].includes(String(item.state)) &&
        (item.warning === null || typeof item.warning === "string"),
    )
  );
}

function isFileRemovalResponse(
  value: unknown,
): value is { apiVersion: string; review: FileRemovalReview } {
  if (!supportsContractVersion(value) || !isRecord(value.review)) return false;
  const review = value.review;
  return (
    typeof review.sourcePath === "string" &&
    typeof review.filePath === "string" &&
    (review.sha256 === null ||
      (typeof review.sha256 === "string" &&
        /^[a-f0-9]{64}$/.test(review.sha256))) &&
    typeof review.sizeBytes === "number" &&
    isOptionalByteCount(review.sizeBytes) &&
    typeof review.managed === "boolean" &&
    Array.isArray(review.affectedModels) &&
    review.affectedModels.every((name: unknown) => typeof name === "string") &&
    Array.isArray(review.affectedRecipes) &&
    review.affectedRecipes.every((name: unknown) => typeof name === "string")
  );
}

export type DetectionOutcome =
  | {
      status: "detected";
      details: {
        architecture: string;
        component_role: string;
        format: string;
        precision: string | null;
        quantization: string | null;
        confidence: string;
        evidence: unknown[];
        warnings: string[];
      };
    }
  | {
      status: "ambiguous";
      details: { reason: string; candidates: string[]; evidence: unknown[] };
    }
  | { status: "unsupported"; details: { code: string; reason: string } };

export class CoreRequestError extends Error {
  constructor(
    readonly code: "CORE_UNAVAILABLE" | "CONTRACT_VERSION_UNSUPPORTED",
    message: string,
    readonly recoverable: boolean,
    readonly action: string,
  ) {
    super(message);
    this.name = "CoreRequestError";
  }
}

export class DependencyRequestError extends Error {
  constructor(message: string) {
    super(message);
    this.name = "DependencyRequestError";
  }
}

export class CivitaiVisibilityError extends DependencyRequestError {
  constructor(
    message: string,
    readonly modelIds: number[] | null = null,
  ) {
    super(message);
    this.name = "CivitaiVisibilityError";
  }
}

export class MatureCatalogHiddenError extends CivitaiVisibilityError {
  constructor(message: string) {
    super(message);
    this.name = "MatureCatalogHiddenError";
  }
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

function isServiceHealth(value: unknown): value is ServiceHealth {
  return (
    isRecord(value) &&
    (value.state === "available" || value.state === "unavailable") &&
    (value.message === null || typeof value.message === "string") &&
    (value.recovery === null || typeof value.recovery === "string")
  );
}

function supportsContractVersion(
  value: unknown,
): value is Record<string, unknown> & { apiVersion: string } {
  return (
    isRecord(value) &&
    typeof value.apiVersion === "string" &&
    /^1\.\d+$/.test(value.apiVersion)
  );
}

function isCoreStatus(value: unknown): value is CoreStatus {
  return (
    supportsContractVersion(value) &&
    isServiceHealth(value.core) &&
    isServiceHealth(value.worker)
  );
}

function isCoreCapabilities(value: unknown): value is CoreCapabilities {
  return (
    supportsContractVersion(value) &&
    Array.isArray(value.capabilities) &&
    value.capabilities.every((capability) => typeof capability === "string")
  );
}

function isOptionalByteCount(value: unknown): value is number | null {
  return (
    value === null ||
    (typeof value === "number" && Number.isSafeInteger(value) && value >= 0)
  );
}

function isHardwareSnapshot(value: unknown): value is HardwareSnapshot {
  if (
    !isRecord(value) ||
    !(value.hardwareKey === null || typeof value.hardwareKey === "string") ||
    !isOptionalByteCount(value.systemTotalBytes) ||
    !isOptionalByteCount(value.systemUsedBytes) ||
    !isOptionalByteCount(value.systemAvailableBytes)
  ) {
    return false;
  }
  if (value.gpu === null) {
    return true;
  }
  return (
    isRecord(value.gpu) &&
    (value.gpu.vendor === null || typeof value.gpu.vendor === "string") &&
    (value.gpu.model === null || typeof value.gpu.model === "string") &&
    (value.gpu.kind === "unified" || value.gpu.kind === "discrete_vram") &&
    isOptionalByteCount(value.gpu.totalBytes) &&
    isOptionalByteCount(value.gpu.availableBytes) &&
    isOptionalByteCount(value.gpu.workingSetLimitBytes)
  );
}

function isHardwareFitResponse(value: unknown): value is HardwareFitResponse {
  return (
    supportsContractVersion(value) &&
    isFitQuery(value.reference) &&
    isRecord(value.hardware) &&
    supportsContractVersion(value.hardware) &&
    isHardwareSnapshot(value.hardware.snapshot) &&
    Array.isArray(value.hardware.warnings) &&
    value.hardware.warnings.every((warning) => typeof warning === "string") &&
    isRecord(value.fit) &&
    (value.fit.status === "fits" ||
      value.fit.status === "fits_with_offload" ||
      value.fit.status === "wont_fit" ||
      value.fit.status === "unknown") &&
    (value.fit.status === "unknown"
      ? value.fit.peakMemory === null
      : value.fit.peakMemory !== null) &&
    (value.fit.peakMemory === null ||
      (isRecord(value.fit.peakMemory) &&
        isOptionalByteCount(value.fit.peakMemory.gpuBytes) &&
        isOptionalByteCount(value.fit.peakMemory.systemBytes) &&
        typeof value.fit.peakMemory.gpuBytes === "number" &&
        typeof value.fit.peakMemory.systemBytes === "number" &&
        isOptionalByteCount(value.fit.peakMemory.sharedBudgetBytes) &&
        (value.fit.peakMemory.sharedBudgetBytes === null
          ? value.fit.peakMemory.gpuBytes > 0 &&
            value.fit.peakMemory.systemBytes > 0
          : value.fit.peakMemory.sharedBudgetBytes > 0 &&
            value.fit.peakMemory.gpuBytes === 0 &&
            value.fit.peakMemory.systemBytes === 0))) &&
    Array.isArray(value.fit.evidence) &&
    value.fit.evidence.every((item) => typeof item === "string") &&
    Array.isArray(value.fit.limitations) &&
    value.fit.limitations.every((item) => typeof item === "string")
  );
}

function isDependencyPlan(value: unknown): value is DependencyPlan {
  if (
    !isRecord(value) ||
    typeof value.recipeId !== "string" ||
    typeof value.recipeRevision !== "number" ||
    !Number.isSafeInteger(value.recipeRevision) ||
    value.recipeRevision <= 0 ||
    typeof value.architecture !== "string" ||
    !["complete", "ready_to_download", "needs_resolution"].includes(
      String(value.status),
    ) ||
    !Array.isArray(value.components) ||
    !Array.isArray(value.unresolved) ||
    !value.unresolved.every((item) => typeof item === "string")
  ) {
    return false;
  }
  return value.components.every(
    (component) =>
      isRecord(component) &&
      typeof component.requirementId === "string" &&
      DEPENDENCY_ROLES.includes(component.role as DependencyRole) &&
      [
        "cached",
        "downloadable",
        "uncertain",
        "ambiguous",
        "unresolved",
      ].includes(String(component.status)) &&
      (component.source === null ||
        (isRecord(component.source) &&
          component.source.kind === "hugging_face" &&
          typeof component.source.repo_id === "string" &&
          typeof component.source.file === "string" &&
          (component.source.revision === null ||
            typeof component.source.revision === "string") &&
          (component.source.sha256 === null ||
            typeof component.source.sha256 === "string"))) &&
      isOptionalByteCount(component.sizeBytes) &&
      (component.localSha256 === null ||
        typeof component.localSha256 === "string") &&
      typeof component.explanation === "string",
  );
}

function isDependencyPlanResponse(
  value: unknown,
): value is DependencyPlanResponse {
  return (
    supportsContractVersion(value) &&
    isRecord(value.plan) &&
    isDependencyPlan(value.plan)
  );
}

function isCatalogRecipesResponse(
  value: unknown,
): value is CatalogRecipesResponse {
  return (
    supportsContractVersion(value) &&
    Array.isArray(value.recipes) &&
    value.recipes.every(
      (recipe) =>
        isRecord(recipe) &&
        typeof recipe.id === "string" &&
        typeof recipe.revision === "number" &&
        Number.isSafeInteger(recipe.revision) &&
        recipe.revision > 0 &&
        typeof recipe.displayName === "string" &&
        ["experimental", "stable", "deprecated"].includes(
          String(recipe.status),
        ) &&
        typeof recipe.architecture === "string" &&
        (recipe.licenseHint === null ||
          typeof recipe.licenseHint === "string") &&
        isRecipeLoras(recipe.loras) &&
        isRecipeSamplePrompts(recipe.samplePrompts) &&
        isRecipeGatedAccess(recipe.gatedAccess),
    )
  );
}

function isBookmarkKind(value: unknown): value is BookmarkKind {
  return (
    value === "huggingface" ||
    value === "civitai" ||
    value === "recipe" ||
    value === "local"
  );
}

function isBookmarkIdentity(kind: BookmarkKind, id: string): boolean {
  if (kind === "huggingface") {
    const segments = id.split("/");
    return (
      segments.length === 2 &&
      segments.every(
        (segment) =>
          segment.length > 0 &&
          segment.length <= 96 &&
          !segment.startsWith(".") &&
          !segment.endsWith(".") &&
          /^[a-z0-9._-]+$/i.test(segment),
      )
    );
  }
  if (kind === "civitai") {
    const number = Number(id);
    return isCivitaiId(number) && String(number) === id;
  }
  if (kind === "recipe") return /^[a-z0-9._-]{1,200}$/i.test(id);
  return /^sha256:[a-f0-9]{64}$/.test(id) || id.startsWith("path:");
}

function isModelBookmark(value: unknown): value is ModelBookmark {
  if (
    !isRecord(value) ||
    !isBookmarkKind(value.kind) ||
    typeof value.modelId !== "string" ||
    !isBookmarkIdentity(value.kind, value.modelId) ||
    typeof value.displayName !== "string" ||
    value.displayName.trim().length === 0 ||
    !isOptionalString(value.creator) ||
    !isOptionalString(value.architecture) ||
    !isOptionalString(value.sourcePath) ||
    !Array.isArray(value.fileHashes) ||
    !value.fileHashes.every(
      (hash) => typeof hash === "string" && /^[a-f0-9]{64}$/.test(hash),
    )
  ) {
    return false;
  }
  if (value.kind === "local") {
    return (
      value.sourcePath !== null &&
      value.sourcePath.length > 0 &&
      (value.modelId.startsWith("sha256:") ||
        value.modelId === `path:${value.sourcePath}`) &&
      value.mature === null &&
      value.fileHashes.length === 0
    );
  }
  if (value.sourcePath !== null) return false;
  if (value.kind === "civitai")
    return value.mature === null || typeof value.mature === "boolean";
  return (
    value.mature === null &&
    (value.kind !== "recipe" || value.fileHashes.length === 0)
  );
}

function isModelBookmarksResponse(
  value: unknown,
): value is ModelBookmarksResponse {
  return (
    supportsContractVersion(value) &&
    Array.isArray(value.bookmarks) &&
    value.bookmarks.every(isModelBookmark) &&
    Array.isArray(value.links) &&
    value.links.every(
      (link) =>
        isRecord(link) &&
        (link.kind === "huggingface" || link.kind === "civitai") &&
        typeof link.modelId === "string" &&
        isBookmarkIdentity(link.kind, link.modelId) &&
        typeof link.sha256 === "string" &&
        /^[a-f0-9]{64}$/.test(link.sha256),
    ) &&
    Array.isArray(value.localStates) &&
    value.localStates.every(
      (state) =>
        isRecord(state) &&
        typeof state.sourcePath === "string" &&
        state.sourcePath.length > 0 &&
        typeof state.bookmarked === "boolean",
    ) &&
    (value.downloadedModels === undefined ||
      (Array.isArray(value.downloadedModels) &&
        value.downloadedModels.every(
          (model) =>
            isRecord(model) &&
            (model.kind === "huggingface" || model.kind === "civitai") &&
            typeof model.modelId === "string" &&
            isBookmarkIdentity(model.kind, model.modelId),
        ))) &&
    (value.downloadedPages === undefined ||
      (Array.isArray(value.downloadedPages) &&
        value.downloadedPages.every(
          (page) =>
            isModelBookmark(page) &&
            (page.kind === "huggingface" || page.kind === "civitai"),
        ))) &&
    typeof value.hiddenCount === "number" &&
    Number.isSafeInteger(value.hiddenCount) &&
    value.hiddenCount >= 0
  );
}

function isHuggingFaceModel(value: unknown): value is HuggingFaceModel {
  return (
    isRecord(value) &&
    typeof value.id === "string" &&
    (value.revision === null ||
      (typeof value.revision === "string" &&
        /^[a-f0-9]{40}$/i.test(value.revision))) &&
    (value.downloads === null ||
      (typeof value.downloads === "number" &&
        Number.isSafeInteger(value.downloads) &&
        value.downloads >= 0)) &&
    (value.likes === null ||
      (typeof value.likes === "number" &&
        Number.isSafeInteger(value.likes) &&
        value.likes >= 0)) &&
    (value.pipelineTag === null || typeof value.pipelineTag === "string") &&
    typeof value.gated === "boolean" &&
    (value.license === null || typeof value.license === "string") &&
    (value.baseModel === undefined || isOptionalString(value.baseModel)) &&
    Array.isArray(value.files) &&
    value.files.every(
      (file) =>
        isRecord(file) &&
        typeof file.path === "string" &&
        isOptionalByteCount(file.sizeBytes) &&
        (file.sha256 === null ||
          (typeof file.sha256 === "string" &&
            /^[a-f0-9]{64}$/.test(file.sha256))),
    )
  );
}

function isLocalImport(value: unknown): value is LocalImport {
  return (
    isRecord(value) &&
    typeof value.displayName === "string" &&
    (value.architecture === null || typeof value.architecture === "string") &&
    ["detected", "ambiguous", "unsupported"].includes(String(value.status)) &&
    typeof value.sourcePath === "string" &&
    (value.sha256 === null ||
      (typeof value.sha256 === "string" &&
        /^[a-f0-9]{64}$/.test(value.sha256))) &&
    (value.format === null || typeof value.format === "string") &&
    isOptionalByteCount(value.sizeBytes) &&
    typeof value.detectionJson === "string" &&
    (value.relativePath === null || typeof value.relativePath === "string") &&
    (value.role === null || typeof value.role === "string") &&
    typeof value.confident === "boolean" &&
    typeof value.filePath === "string" &&
    typeof value.available === "boolean" &&
    isFileUsability(value.usability) &&
    (value.inpaintingSupport === undefined ||
      isInpaintingSupport(value.inpaintingSupport)) &&
    (value.addedAt === undefined || typeof value.addedAt === "string")
  );
}

function isHuggingFaceModelsResponse(
  value: unknown,
): value is HuggingFaceModelsResponse {
  return (
    supportsContractVersion(value) &&
    (value.bookmarkWarning === undefined ||
      isOptionalString(value.bookmarkWarning)) &&
    Array.isArray(value.models) &&
    value.models.every(isHuggingFaceModel)
  );
}

function isHuggingFaceModelResponse(
  value: unknown,
): value is HuggingFaceModelResponse {
  return (
    supportsContractVersion(value) &&
    (value.bookmarkWarning === undefined ||
      isOptionalString(value.bookmarkWarning)) &&
    typeof value.credentialAvailable === "boolean" &&
    isRecord(value.model) &&
    isHuggingFaceModel(value.model)
  );
}

function isCivitaiId(value: unknown): value is number {
  return typeof value === "number" && Number.isSafeInteger(value) && value > 0;
}

function isCivitaiFile(value: unknown): value is CivitaiFile {
  return (
    isRecord(value) &&
    isCivitaiId(value.id) &&
    typeof value.name === "string" &&
    [
      value.kind,
      value.format,
      value.precision,
      value.sizeVariant,
      value.autoV2,
      value.pickleScan,
      value.virusScan,
      value.blockedReason,
    ].every(isOptionalString) &&
    isOptionalByteCount(value.sizeBytes) &&
    (value.sha256 === null ||
      (typeof value.sha256 === "string" &&
        /^[a-f0-9]{64}$/.test(value.sha256))) &&
    typeof value.primary === "boolean"
  );
}

function isCivitaiModel(value: unknown): value is CivitaiModel {
  return (
    isRecord(value) &&
    isCivitaiId(value.id) &&
    typeof value.name === "string" &&
    (value.kind === undefined ||
      value.kind === "checkpoint" ||
      value.kind === "vae" ||
      value.kind === "lora") &&
    isOptionalString(value.creator) &&
    (value.description === undefined || isOptionalString(value.description)) &&
    typeof value.nsfw === "boolean" &&
    isOptionalString(value.availability) &&
    Array.isArray(value.commercialUse) &&
    value.commercialUse.every((use) => typeof use === "string") &&
    Array.isArray(value.versions) &&
    value.versions.every(
      (version) =>
        isRecord(version) &&
        isCivitaiId(version.id) &&
        typeof version.name === "string" &&
        (version.description === undefined ||
          isOptionalString(version.description)) &&
        isOptionalString(version.baseModel) &&
        isOptionalString(version.availability) &&
        Array.isArray(version.files) &&
        version.files.every(isCivitaiFile),
    )
  );
}

function isCivitaiModelsResponse(
  value: unknown,
): value is CivitaiModelsResponse {
  return (
    supportsContractVersion(value) &&
    (value.bookmarkWarning === undefined ||
      isOptionalString(value.bookmarkWarning)) &&
    typeof value.matureHidden === "boolean" &&
    (value.hiddenModelIds === undefined ||
      (Array.isArray(value.hiddenModelIds) &&
        value.hiddenModelIds.every(isCivitaiId))) &&
    Array.isArray(value.models) &&
    value.models.every(isCivitaiModel)
  );
}

function isCivitaiModelResponse(value: unknown): value is CivitaiModelResponse {
  return (
    supportsContractVersion(value) &&
    (value.bookmarkWarning === undefined ||
      isOptionalString(value.bookmarkWarning)) &&
    typeof value.credentialAvailable === "boolean" &&
    isCivitaiModel(value.model)
  );
}

function isBoundedNullableText(
  value: unknown,
  maximumLength = 8192,
): value is string | null {
  return (
    value === null ||
    (typeof value === "string" && value.length <= maximumLength)
  );
}

function isCivitaiExampleImage(value: unknown): value is CivitaiExampleImage {
  if (!isRecord(value) || typeof value.url !== "string") return false;
  try {
    const url = new URL(value.url);
    if (
      url.protocol !== "https:" ||
      url.hostname !== "image.civitai.com" ||
      url.port !== "" ||
      url.username !== "" ||
      url.password !== "" ||
      url.hash !== "" ||
      value.url.length > 2048
    ) {
      return false;
    }
  } catch {
    return false;
  }
  const isDimension = (dimension: unknown) =>
    dimension === null ||
    (isCount(dimension) && dimension > 0 && dimension <= 16_384);
  const metadata = value.metadata;
  return (
    isDimension(value.width) &&
    isDimension(value.height) &&
    (value.nsfwLevel === null ||
      (isCount(value.nsfwLevel) && value.nsfwLevel <= 31)) &&
    isRecord(metadata) &&
    [
      metadata.prompt,
      metadata.negativePrompt,
      metadata.sampler,
      metadata.scheduler,
      metadata.model,
      metadata.modelHash,
      metadata.version,
      metadata.size,
    ].every((text) => isBoundedNullableText(text)) &&
    (metadata.seed === null ||
      (isCount(metadata.seed) && metadata.seed <= 4_294_967_295) ||
      (typeof metadata.seed === "string" && metadata.seed.length <= 8192)) &&
    (metadata.steps === null || isCount(metadata.steps)) &&
    (metadata.cfgScale === null ||
      (typeof metadata.cfgScale === "number" &&
        Number.isFinite(metadata.cfgScale) &&
        metadata.cfgScale >= 0 &&
        metadata.cfgScale <= 100)) &&
    Array.isArray(metadata.resources) &&
    Array.isArray(metadata.warnings) &&
    metadata.warnings.length <= 48 &&
    metadata.warnings.every(
      (warning) => typeof warning === "string" && warning.length <= 1024,
    ) &&
    metadata.resources.length <= 32 &&
    metadata.resources.every(
      (resource) =>
        isRecord(resource) &&
        [resource.kind, resource.name, resource.hash].every((text) =>
          isBoundedNullableText(text, 1024),
        ),
    )
  );
}

function isCivitaiVersionExamplesResponse(
  value: unknown,
): value is CivitaiVersionExamplesResponse {
  return (
    supportsContractVersion(value) &&
    isRecord(value.examples) &&
    isCivitaiId(value.examples.modelId) &&
    isCivitaiId(value.examples.versionId) &&
    Array.isArray(value.examples.images) &&
    value.examples.images.length <= 24 &&
    value.examples.images.every(isCivitaiExampleImage)
  );
}

function isLocalImportsResponse(value: unknown): value is LocalImportsResponse {
  return (
    supportsContractVersion(value) &&
    Array.isArray(value.imports) &&
    value.imports.every(isLocalImport)
  );
}

async function requestDependency<T>(
  command: string,
  arguments_: Record<string, unknown>,
  isResponse: (value: unknown) => value is T,
): Promise<T> {
  let response: unknown;
  try {
    response = await invoke<unknown>(command, arguments_);
  } catch (error: unknown) {
    const message =
      typeof error === "string"
        ? error
        : error instanceof Error
          ? error.message
          : "The dependency request failed.";
    throw new DependencyRequestError(message);
  }
  if (!isResponse(response)) {
    throw new DependencyRequestError(
      "The desktop core returned an invalid dependency response.",
    );
  }
  return response;
}

function isFitQuery(value: unknown): value is FitQuery {
  if (
    !isRecord(value) ||
    typeof value.recipeId !== "string" ||
    !(value.quantization === null || typeof value.quantization === "string") ||
    typeof value.width !== "number" ||
    !Number.isSafeInteger(value.width) ||
    value.width <= 0 ||
    typeof value.height !== "number" ||
    !Number.isSafeInteger(value.height) ||
    value.height <= 0
  ) {
    return false;
  }
  const identity = value.workload;
  return (
    identity === null ||
    (isRecord(identity) &&
      typeof identity.modelSha256 === "string" &&
      /^[a-f0-9]{64}$/.test(identity.modelSha256) &&
      typeof identity.bridgeSha256 === "string" &&
      /^[a-f0-9]{64}$/.test(identity.bridgeSha256) &&
      typeof identity.executionPolicy === "string" &&
      identity.executionPolicy.length > 0 &&
      typeof identity.backend === "string" &&
      identity.backend.length > 0 &&
      typeof identity.prompt === "string" &&
      identity.prompt.length > 0 &&
      typeof identity.steps === "number" &&
      Number.isSafeInteger(identity.steps) &&
      identity.steps > 0)
  );
}

async function request<T>(
  command: string,
  isResponse: (value: unknown) => value is T,
  arguments_?: Record<string, unknown>,
): Promise<T> {
  let response: unknown;

  try {
    response =
      arguments_ === undefined
        ? await invoke<unknown>(command)
        : await invoke<unknown>(command, arguments_);
  } catch {
    throw new CoreRequestError(
      "CORE_UNAVAILABLE",
      "The desktop core could not be reached.",
      true,
      "Retry the connection. If it continues, restart DM Studio.",
    );
  }

  if (!supportsContractVersion(response)) {
    throw new CoreRequestError(
      "CONTRACT_VERSION_UNSUPPORTED",
      "The desktop core returned an unsupported IPC contract version.",
      false,
      "Update DM Studio so its interface and desktop core are compatible.",
    );
  }

  if (!isResponse(response)) {
    throw new CoreRequestError(
      "CONTRACT_VERSION_UNSUPPORTED",
      "The desktop core returned an invalid IPC response.",
      false,
      "Update DM Studio so its interface and desktop core are compatible.",
    );
  }

  return response;
}

export function getCoreStatus(): Promise<CoreStatus> {
  return request("get_core_status", isCoreStatus);
}

export async function getLoggingStatus(): Promise<{
  directory: string;
  maxFileBytes: number;
  retainedFiles: number;
}> {
  const value = await invoke<unknown>("get_logging_status");
  if (
    !isRecord(value) ||
    typeof value.directory !== "string" ||
    typeof value.maxFileBytes !== "number" ||
    typeof value.retainedFiles !== "number"
  ) {
    throw new Error("The desktop core returned invalid logging status.");
  }
  return {
    directory: value.directory,
    maxFileBytes: value.maxFileBytes,
    retainedFiles: value.retainedFiles,
  };
}

export type ColorScheme = "system" | "light" | "dark";

/** Persisted user preferences. Unknown fields are preserved when saving. */
export interface UserSettings {
  colorScheme: ColorScheme;
  defaultModelId: string | null;
  outputDirectory: string | null;
  /** Show catalog models CivitAI marks as mature. Off when absent. */
  showMatureCatalogResults?: boolean;
  blurMatureGalleryImages?: boolean;
  mcpServerEnabled?: boolean;
  /** Most models kept loaded between jobs; null uses the device default. */
  maxLoadedModels?: number | null;
}

export function isColorScheme(value: unknown): value is ColorScheme {
  return value === "system" || value === "light" || value === "dark";
}

function isUserSettings(value: unknown): value is UserSettings {
  return (
    isRecord(value) &&
    isColorScheme(value.colorScheme) &&
    (value.defaultModelId === null ||
      typeof value.defaultModelId === "string") &&
    (value.outputDirectory === null ||
      typeof value.outputDirectory === "string") &&
    (value.showMatureCatalogResults === undefined ||
      typeof value.showMatureCatalogResults === "boolean") &&
    (value.blurMatureGalleryImages === undefined ||
      typeof value.blurMatureGalleryImages === "boolean") &&
    (value.mcpServerEnabled === undefined ||
      typeof value.mcpServerEnabled === "boolean") &&
    (value.maxLoadedModels === undefined ||
      value.maxLoadedModels === null ||
      typeof value.maxLoadedModels === "number")
  );
}

export async function getUserSettings(): Promise<UserSettings> {
  const settings = await invoke<unknown>("get_user_settings");
  if (!isUserSettings(settings)) {
    throw new Error("The desktop core returned invalid settings.");
  }
  return settings;
}

export async function setUserSettings(settings: UserSettings): Promise<void> {
  await invoke("set_user_settings", { settings });
}

export interface McpConnectionSettings {
  apiVersion: string;
  enabled: boolean;
  running: boolean;
  url: string;
  accessToken: string | null;
}

function isMcpConnectionSettings(
  value: unknown,
): value is McpConnectionSettings {
  return (
    isRecord(value) &&
    supportsContractVersion(value) &&
    typeof value.enabled === "boolean" &&
    typeof value.running === "boolean" &&
    typeof value.url === "string" &&
    (value.accessToken === null || typeof value.accessToken === "string")
  );
}

export function getMcpConnectionSettings(): Promise<McpConnectionSettings> {
  return request("get_mcp_connection_settings", isMcpConnectionSettings);
}

export function setMcpServerEnabled(
  enabled: boolean,
): Promise<McpConnectionSettings> {
  return request("set_mcp_server_enabled", isMcpConnectionSettings, {
    enabled,
  });
}

export function rotateMcpAccessToken(): Promise<McpConnectionSettings> {
  return request("rotate_mcp_access_token", isMcpConnectionSettings);
}

export interface LoadedModel {
  key: string;
  /** The My models id, when the loaded files belong to a known model. */
  modelId: string | null;
  displayName: string;
  offloadToCpu: boolean;
}

export interface LoadedModels {
  apiVersion: string;
  /** Most recently used first. */
  models: LoadedModel[];
  /** A generation is running, so models cannot be unloaded now. */
  busy: boolean;
  maxLoadedModels: number | null;
  defaultMaxLoadedModels: number;
  maxLoadedModelChoices: number[];
  idleUnloadMinutes: number;
}

function isLoadedModel(value: unknown): value is LoadedModel {
  return (
    isRecord(value) &&
    typeof value.key === "string" &&
    (value.modelId === null || typeof value.modelId === "string") &&
    typeof value.displayName === "string" &&
    typeof value.offloadToCpu === "boolean"
  );
}

function isLoadedModels(value: unknown): value is LoadedModels {
  return (
    isRecord(value) &&
    supportsContractVersion(value) &&
    Array.isArray(value.models) &&
    value.models.every(isLoadedModel) &&
    typeof value.busy === "boolean" &&
    (value.maxLoadedModels === null ||
      typeof value.maxLoadedModels === "number") &&
    typeof value.defaultMaxLoadedModels === "number" &&
    Array.isArray(value.maxLoadedModelChoices) &&
    value.maxLoadedModelChoices.every(
      (choice: unknown) => typeof choice === "number",
    ) &&
    typeof value.idleUnloadMinutes === "number"
  );
}

export function getLoadedModels(): Promise<LoadedModels> {
  return requestDependency("get_loaded_models", {}, isLoadedModels);
}

export function unloadLoadedModel(key: string): Promise<LoadedModels> {
  return requestDependency("unload_loaded_model", { key }, isLoadedModels);
}

export function unloadAllLoadedModels(): Promise<LoadedModels> {
  return requestDependency("unload_all_loaded_models", {}, isLoadedModels);
}

export function setMaxLoadedModels(
  maxLoadedModels: number | null,
): Promise<LoadedModels> {
  return requestDependency(
    "set_max_loaded_models",
    { maxLoadedModels },
    isLoadedModels,
  );
}

export function getCapabilities(): Promise<CoreCapabilities> {
  return request("get_capabilities", isCoreCapabilities);
}

export function getHardwareFit(query?: FitQuery): Promise<HardwareFitResponse> {
  return request("get_hardware_fit", isHardwareFitResponse, {
    query: query ?? null,
  });
}

function isFitEstimate(value: unknown): value is FitEstimate {
  return (
    isRecord(value) &&
    ["likely_fits", "tight", "likely_too_large", "unknown"].includes(
      String(value.status),
    ) &&
    isOptionalByteCount(value.requiredBytes) &&
    isOptionalByteCount(value.availableBytes) &&
    isOptionalByteCount(value.systemSpillBytes) &&
    (value.status === "unknown" ||
      (value.requiredBytes !== null && value.availableBytes !== null)) &&
    typeof value.usesSystemMemory === "boolean" &&
    isCount(value.width) &&
    isCount(value.height) &&
    Array.isArray(value.notes) &&
    value.notes.every((note) => typeof note === "string")
  );
}

/** Advisory size-based estimates, returned in the order requested. */
export async function estimateModelFit(
  queries: FitEstimateQuery[],
): Promise<FitEstimate[]> {
  if (queries.length === 0) return [];
  const response = await requestDependency(
    "estimate_model_fit",
    {
      queries: queries.map((query) => ({
        architecture: query.architecture,
        weightBytes: query.weightBytes,
        width: query.width ?? null,
        height: query.height ?? null,
      })),
    },
    (
      value: unknown,
    ): value is { apiVersion: string; estimates: FitEstimate[] } =>
      supportsContractVersion(value) &&
      Array.isArray(value.estimates) &&
      value.estimates.length === queries.length &&
      value.estimates.every(isFitEstimate),
  );
  return response.estimates;
}

export function listCatalogRecipes(): Promise<CatalogRecipesResponse> {
  return requestDependency(
    "list_catalog_recipes",
    {},
    isCatalogRecipesResponse,
  );
}

export function listModelBookmarks(): Promise<ModelBookmarksResponse> {
  return requestDependency(
    "list_model_bookmarks",
    {},
    isModelBookmarksResponse,
  );
}

export function setModelBookmark(
  bookmark: ModelBookmark,
  bookmarked: boolean,
): Promise<ModelBookmarksResponse> {
  return requestDependency(
    "set_model_bookmark",
    { bookmark, bookmarked },
    isModelBookmarksResponse,
  );
}

export function searchHuggingFaceModels(
  query: string,
  modelTypes?: DependencyRole[],
): Promise<HuggingFaceModelsResponse> {
  return requestDependency(
    "search_hugging_face_models",
    { query, ...(modelTypes === undefined ? {} : { modelTypes }) },
    isHuggingFaceModelsResponse,
  );
}

export function getHuggingFaceModel(
  repoId: string,
): Promise<HuggingFaceModelResponse> {
  return requestDependency(
    "get_hugging_face_model",
    { repoId },
    isHuggingFaceModelResponse,
  );
}

export function getHuggingFaceDescription(
  model: HuggingFaceModel,
): Promise<{ apiVersion: string; text: string }> {
  if (!model.revision)
    return Promise.reject(
      new Error("A pinned revision is needed to read the model card."),
    );
  return requestDependency(
    "get_hugging_face_description",
    { repoId: model.id, revision: model.revision },
    (value): value is { apiVersion: string; text: string } =>
      supportsContractVersion(value) && typeof value.text === "string",
  );
}

export function enqueueHuggingFaceDownload(
  model: HuggingFaceModel,
  file: HuggingFaceFile,
): Promise<DownloadJobResponse> {
  if (!model.revision || !file.sha256) {
    return Promise.reject(
      new DependencyRequestError(
        "This model file has no pinned revision and checksum, so it cannot be downloaded safely.",
      ),
    );
  }
  return requestDependency(
    "enqueue_hugging_face_download",
    {
      repoId: model.id,
      filePath: file.path,
      revision: model.revision,
      sha256: file.sha256,
      confirmed: true,
    },
    isDownloadJobResponse,
  );
}

export function listDownloadJobs(): Promise<DownloadJobsResponse> {
  return requestDependency("list_download_jobs", {}, isDownloadJobsResponse);
}

function handleCivitaiError(error: unknown): never {
  if (error instanceof DependencyRequestError) {
    const hiddenPrefix = "CIVITAI_MATURE_HIDDEN: ";
    if (error.message.startsWith(hiddenPrefix))
      throw new MatureCatalogHiddenError(
        error.message.slice(hiddenPrefix.length),
      );
    const visibilityPrefix = "CIVITAI_VISIBILITY_UNKNOWN: ";
    if (error.message.startsWith(visibilityPrefix)) {
      let payload: unknown;
      try {
        payload = JSON.parse(error.message.slice(visibilityPrefix.length));
      } catch {
        throw new CivitaiVisibilityError(
          "Cannot check model visibility: The desktop core returned an invalid visibility error.",
        );
      }
      if (
        isRecord(payload) &&
        typeof payload.message === "string" &&
        Array.isArray(payload.modelIds) &&
        payload.modelIds.every(isCivitaiId)
      ) {
        throw new CivitaiVisibilityError(payload.message, payload.modelIds);
      }
      throw new CivitaiVisibilityError(
        "Cannot check model visibility: The desktop core returned an invalid visibility error.",
      );
    }
  }
  throw error;
}

/** Checkpoint search; mature models are excluded unless enabled in Settings. */
export function searchCivitaiModels(
  query: string,
  modelTypes?: DependencyRole[],
): Promise<CivitaiModelsResponse> {
  return requestDependency(
    "search_civitai_models",
    { query, ...(modelTypes === undefined ? {} : { modelTypes }) },
    isCivitaiModelsResponse,
  ).catch(handleCivitaiError);
}

export function searchCivitaiLoras(
  query: string,
): Promise<CivitaiModelsResponse> {
  return requestDependency(
    "search_civitai_loras",
    { query },
    (value): value is CivitaiModelsResponse =>
      isCivitaiModelsResponse(value) &&
      value.models.every((model) => model.kind === "lora"),
  ).catch(handleCivitaiError);
}

export function getCivitaiModel(
  modelId: number,
): Promise<CivitaiModelResponse> {
  return requestDependency(
    "get_civitai_model",
    { modelId },
    isCivitaiModelResponse,
  ).catch(handleCivitaiError);
}

export function getCivitaiVersionExamples(
  modelId: number,
  versionId: number,
): Promise<CivitaiVersionExamplesResponse> {
  return requestDependency(
    "get_civitai_version_examples",
    { modelId, versionId },
    isCivitaiVersionExamplesResponse,
  );
}

/** Reads only file headers; each result's `filePath` is the file ID. */
export async function checkCivitaiFiles(
  model: CivitaiModel,
  version: CivitaiVersion,
  fileIds: number[],
): Promise<RemoteFileCompatibility[]> {
  if (fileIds.length === 0) return [];
  return (
    await requestDependency(
      "check_civitai_files",
      { modelId: model.id, versionId: version.id, fileIds },
      isRemoteFileChecksResponse,
    )
  ).checks;
}

export function enqueueCivitaiDownload(
  model: CivitaiModel,
  version: CivitaiVersion,
  file: CivitaiFile,
): Promise<DownloadJobResponse> {
  if (!file.sha256 || file.blockedReason) {
    return Promise.reject(
      new DependencyRequestError(
        file.blockedReason ??
          "This file has no published checksum, so it cannot be downloaded safely.",
      ),
    );
  }
  return requestDependency(
    "enqueue_civitai_download",
    {
      modelId: model.id,
      versionId: version.id,
      fileId: file.id,
      fileName: file.name,
      sha256: file.sha256,
      confirmed: true,
    },
    isDownloadJobResponse,
  );
}

export async function openCivitaiModelPage(
  modelId: number,
  versionId: number | null,
): Promise<void> {
  try {
    await invoke("open_civitai_model_page", { modelId, versionId });
  } catch (error: unknown) {
    throw new DependencyRequestError(
      typeof error === "string"
        ? error
        : error instanceof Error
          ? error.message
          : "Could not open the model page.",
    );
  }
}

export function retryDownloadJob(id: string): Promise<DownloadJobResponse> {
  return requestDependency("retry_download_job", { id }, isDownloadJobResponse);
}

export function cancelDownloadJob(id: string): Promise<DownloadJobResponse> {
  return requestDependency(
    "cancel_download_job",
    { id },
    isDownloadJobResponse,
  );
}

export function onDownloadQueueChanged(
  handler: (progress: DownloadQueueProgress) => void,
): Promise<UnlistenFn> {
  return listen<unknown>("download-queue-changed", (event) => {
    if (isDownloadJob(event.payload)) {
      handler(event.payload);
    }
  });
}

export function listLocalImports(): Promise<LocalImportsResponse> {
  return requestDependency("list_local_imports", {}, isLocalImportsResponse);
}

export function listPartialDownloads() {
  return requestDependency(
    "list_partial_downloads",
    {},
    isPartialDownloadsResponse,
  );
}

export async function reviewLocalFileRemoval(
  sourcePath: string,
): Promise<FileRemovalReview> {
  return (
    await requestDependency(
      "review_local_file_removal",
      { sourcePath },
      isFileRemovalResponse,
    )
  ).review;
}

async function mutateLocalFiles(
  command: string,
  args: Record<string, unknown>,
): Promise<void> {
  await requestDependency(
    command,
    args,
    (value): value is null | undefined => value === null || value === undefined,
  );
}

export function removePartialDownload(id: string): Promise<void> {
  return mutateLocalFiles("remove_partial_download", { id, confirmed: true });
}

export function removeLocalFile(approved: FileRemovalReview): Promise<void> {
  return mutateLocalFiles("remove_local_file", { approved, confirmed: true });
}

export async function revealLocalModelFile(sourcePath: string): Promise<void> {
  try {
    await invoke("reveal_local_model_file", { sourcePath });
  } catch (error: unknown) {
    throw new DependencyRequestError(
      typeof error === "string"
        ? error
        : error instanceof Error
          ? error.message
          : "Cannot reveal the local model file.",
    );
  }
}

export function importLocalModels(
  paths: string[],
  copyIntoStore: boolean,
): Promise<LocalImportsResponse> {
  return requestDependency(
    "import_local_models",
    { paths, copyIntoStore },
    isLocalImportsResponse,
  );
}

export function pickLocalModelPaths(folder: boolean): Promise<string[]> {
  return requestDependency(
    "pick_local_model_paths",
    { folder },
    (value): value is string[] =>
      Array.isArray(value) &&
      value.every((path: unknown) => typeof path === "string"),
  );
}

export type RemoteFileStatus =
  "detected" | "ambiguous" | "unsupported" | "unchecked";

export interface RemoteFileCompatibility {
  filePath: string;
  status: RemoteFileStatus;
  architecture: string | null;
  role: string | null;
  code: string | null;
  reason: string | null;
  /** The rule My models applies after download; null when unchecked. */
  usability: FileUsability | null;
  /** A dedicated inpainting checkpoint, usable only with a painted mask. */
  inpaintingOnly?: boolean;
}

function isRemoteFileChecksResponse(
  value: unknown,
): value is { apiVersion: string; checks: RemoteFileCompatibility[] } {
  return (
    supportsContractVersion(value) &&
    Array.isArray(value.checks) &&
    value.checks.every(
      (check: unknown) =>
        isRecord(check) &&
        typeof check.filePath === "string" &&
        ["detected", "ambiguous", "unsupported", "unchecked"].includes(
          String(check.status),
        ) &&
        [check.architecture, check.role, check.code, check.reason].every(
          (field) => field === null || typeof field === "string",
        ) &&
        (check.usability === null || isFileUsability(check.usability)) &&
        (check.inpaintingOnly === undefined ||
          typeof check.inpaintingOnly === "boolean"),
    )
  );
}

/** Reads only file headers at the pinned revision to predict compatibility. */
export async function checkHuggingFaceFiles(
  model: HuggingFaceModel,
  filePaths: string[],
): Promise<RemoteFileCompatibility[]> {
  if (!model.revision || filePaths.length === 0) return [];
  return (
    await requestDependency(
      "check_hugging_face_files",
      { repoId: model.id, revision: model.revision, filePaths },
      isRemoteFileChecksResponse,
    )
  ).checks;
}

export type CatalogProviderId = "huggingface" | "civitai";

const catalogNames: Record<CatalogProviderId, string> = {
  huggingface: "Hugging Face",
  civitai: "CivitAI",
};

export async function storeCatalogCredential(
  provider: CatalogProviderId,
  credential: string,
): Promise<void> {
  try {
    await invoke("store_catalog_credential", { provider, credential });
  } catch (error: unknown) {
    const message =
      typeof error === "string"
        ? error
        : error instanceof Error
          ? error.message
          : `Could not store the ${catalogNames[provider]} credential.`;
    throw new DependencyRequestError(message);
  }
}

export function getCatalogCredentialStatus(
  provider: CatalogProviderId,
): Promise<{ apiVersion: string; available: boolean }> {
  return requestDependency(
    "get_catalog_credential_status",
    { provider },
    (value): value is { apiVersion: string; available: boolean } =>
      isRecord(value) &&
      value.apiVersion === "1.0" &&
      typeof value.available === "boolean",
  );
}

export async function removeCatalogCredential(
  provider: CatalogProviderId,
): Promise<void> {
  try {
    await invoke("remove_catalog_credential", { provider });
  } catch (error: unknown) {
    const message =
      typeof error === "string"
        ? error
        : error instanceof Error
          ? error.message
          : `Could not remove the ${catalogNames[provider]} credential.`;
    throw new DependencyRequestError(message);
  }
}

export function storeHuggingFaceCredential(token: string): Promise<void> {
  return storeCatalogCredential("huggingface", token);
}

export function getHuggingFaceCredentialStatus(): Promise<{
  apiVersion: string;
  available: boolean;
}> {
  return getCatalogCredentialStatus("huggingface");
}

export async function openHuggingFaceModelPage(repoId: string): Promise<void> {
  try {
    await invoke("open_hugging_face_model_page", { repoId });
  } catch (error: unknown) {
    throw new DependencyRequestError(
      typeof error === "string"
        ? error
        : error instanceof Error
          ? error.message
          : "Could not open the model page.",
    );
  }
}

export async function openModelDescriptionLink(url: string): Promise<void> {
  try {
    await invoke("open_model_description_link", { url });
  } catch (error: unknown) {
    throw new DependencyRequestError(
      typeof error === "string"
        ? error
        : error instanceof Error
          ? error.message
          : "Could not open the description link.",
    );
  }
}

export function removeHuggingFaceCredential(): Promise<void> {
  return removeCatalogCredential("huggingface");
}

export function getDependencyPlan(
  recipeId: string,
  detection: DetectionOutcome | null = null,
): Promise<DependencyPlanResponse> {
  return requestDependency(
    "get_dependency_plan",
    { recipeId, detection },
    isDependencyPlanResponse,
  );
}

export function confirmDependencyDownload(
  recipeId: string,
  approvedPlan: DependencyPlan,
  detection: DetectionOutcome | null = null,
): Promise<DownloadJobResponse> {
  return requestDependency(
    "confirm_dependency_download",
    { recipeId, detection, approvedPlan, confirmed: true },
    isDownloadJobResponse,
  );
}

export type GenerationSampler = "euler" | "euler_a" | "heun" | "dpmpp2m";
export type GenerationSchedulerOption =
  "normal" | "karras" | "exponential" | "sgm_uniform" | "flux";

export interface GenerationSettings {
  width: number;
  height: number;
  steps: number;
  cfgScale: number;
  sampler: GenerationSampler;
  scheduler: GenerationSchedulerOption;
  flowShift?: number | null;
  sigmas?: number[] | null;
}

export interface NumericBounds {
  minimum: number;
  maximum: number;
}

export interface GenerationOptions {
  defaults: GenerationSettings;
  presets: { label: string; width: number; height: number }[];
  steps: NumericBounds;
  cfgScale: NumericBounds;
  width: NumericBounds;
  height: NumericBounds;
  flowShift?: NumericBounds | null;
  dimensionMultiple: number;
  samplers: GenerationSampler[];
  schedulers: GenerationSchedulerOption[];
}

/** Where a model's or job's settings came from. */
export interface SettingsSource {
  kind: "setup" | "family";
  id: string;
  revision: number;
}

/**
 * Whether a setup's pinned files support a workflow. Fixed by the setup, not
 * by downloads or the engine; `unknown` is only for uninspected local files.
 */
export type CapabilityStatus = "supported" | "unsupported" | "unknown";

export type CapabilityId =
  | "text-to-image"
  | "image-to-image"
  | "reference-editing"
  | "inpainting"
  | "lora"
  | "transparent-output";

export interface GenerationCapability {
  id: CapabilityId;
  status: CapabilityStatus;
  reason: string | null;
  /** Why this device cannot run a capability the setup supports. */
  deviceReason?: string;
}

export interface GenerationModel {
  /** `setup:<recipe-id>` or `file:<sha256>`. */
  id: string;
  kind: "setup" | "file";
  displayName: string;
  architecture: string;
  settings: SettingsSource;
  settingsName: string;
  modelSha256: string | null;
  components?: SpecComponent[];
  weightBytes: number | null;
  readiness: "ready" | "needs_files" | "unavailable";
  message: string | null;
  options: GenerationOptions | null;
  imageToImageSupport: { supported: boolean; reason: string | null };
  referenceImage?: boolean;
  inpaintingSupport?: InpaintingSupport;
  inpaintingOnly?: boolean;
  /** LoRAs a setup applies by default; Create starts with them. */
  defaultLoras?: RecipeLora[];
  samplePrompts?: RecipeSamplePrompt[];
  capabilities?: GenerationCapability[];
}

export type SetupSlot =
  | "checkpoint"
  | "diffusion-model"
  | "clip-l"
  | "t5-xxl"
  | "llm"
  | "llm-vision"
  | "tokenizer"
  | "vae";

export interface CustomSetup {
  name: string;
  subtitle?: string;
  description?: string;
  profile: { kind: "recipe" | "family"; id: string; revision: number };
  files: { slot: SetupSlot; sha256: string }[];
  loras: LoraSelection[];
  defaults: GenerationSettings;
  prompts: { name: string; prompt: string; negativePrompt: string }[];
}

export interface SavedSetup {
  id: string;
  revision: number;
  configuration: CustomSetup;
}

export interface SetupTemplate {
  modelId: string;
  displayName: string;
  inpaintingOnly: boolean;
  configuration: CustomSetup;
  options: GenerationOptions;
  files: {
    slot: SetupSlot;
    sha256: string;
    displayName: string;
    available: boolean;
  }[];
  loras: RecipeLora[];
}

export interface SetupEditorResponse {
  apiVersion: string;
  setups: SavedSetup[];
  templates: SetupTemplate[];
}

export interface CivitaiExampleRerunPrefill {
  modelSha256: string | null;
  modelName: string;
  modelKind?: CivitaiModel["kind"];
  versionName: string;
  metadata: CivitaiExampleMetadata;
  image?: Pick<CivitaiExampleImage, "url" | "width" | "height">;
  /** Set when the example image itself is the image-to-image source. */
  sourceImage?: GenerationSourceImage;
}

export interface CivitaiExampleRerunPreparation {
  prefill: CivitaiExampleRerunPrefill;
  modelId: string | null;
  prompt: string;
  negativePrompt: string;
  settings: GenerationSettings | null;
  seed: number | null;
  notices: string[];
}

export function prepareCivitaiExampleRerun(
  example: CivitaiExampleImage,
  model: CivitaiModel,
  version: CivitaiVersion,
  models: GenerationModel[],
): CivitaiExampleRerunPreparation {
  const metadata = example.metadata;
  const hashes = [
    metadata.modelHash,
    ...metadata.resources
      .filter((resource) =>
        ["model", "checkpoint"].includes(
          resource.kind?.trim().toLowerCase() ?? "",
        ),
      )
      .map((resource) => resource.hash),
  ].map((hash) => hash?.trim().toLowerCase());
  const file =
    model.kind === "lora" || model.kind === "vae"
      ? undefined
      : version.files.find(
          (candidate) =>
            candidate.sha256 !== null &&
            candidate.autoV2 !== null &&
            hashes.includes(candidate.autoV2.toLowerCase()),
        );
  return resolveCivitaiExampleRerun(
    {
      modelSha256: file?.sha256 ?? null,
      modelName: model.name,
      modelKind: model.kind,
      versionName: version.name,
      metadata,
      image: { url: example.url, width: example.width, height: example.height },
    },
    models,
  );
}

export function resolveCivitaiExampleRerun(
  prefill: CivitaiExampleRerunPrefill,
  models: GenerationModel[],
  selectedModelId?: string,
): CivitaiExampleRerunPreparation {
  const metadata = prefill.metadata;
  const readyModels = models.filter(
    (candidate) =>
      candidate.readiness === "ready" && candidate.options !== null,
  );
  const textModels = readyModels.filter(
    (candidate) => !candidate.referenceImage,
  );
  const exact = textModels.find(
    (candidate) =>
      prefill.modelSha256 !== null &&
      candidate.modelSha256?.toLowerCase() ===
        prefill.modelSha256.toLowerCase(),
  );
  const target =
    (selectedModelId
      ? readyModels.find((candidate) => candidate.id === selectedModelId)
      : undefined) ??
    exact ??
    textModels[0];
  const notices = [...metadata.warnings];
  if (prefill.modelKind === "lora") {
    notices.push(
      `The listed LoRA adapter ${prefill.modelName} is not applied automatically. Select it and its weight deliberately; results may differ.`,
    );
  }
  const prompt = metadata.prompt ?? "";
  const negativePrompt = metadata.negativePrompt ?? "";
  if (!prompt.trim())
    notices.push(
      "CivitAI did not provide a prompt; it is left blank for you to enter.",
    );
  if (!negativePrompt.trim())
    notices.push("The negative prompt is left blank.");
  const seed =
    typeof metadata.seed === "number" &&
    Number.isInteger(metadata.seed) &&
    metadata.seed >= 0 &&
    metadata.seed <= 4_294_967_295
      ? metadata.seed
      : null;
  if (seed === null) {
    notices.push(
      metadata.seed === null
        ? "CivitAI did not provide a seed; using a random seed."
        : "The source seed cannot be used locally; using a random seed.",
    );
  }
  const unsupported = metadata.resources.filter(
    (resource) =>
      !["model", "checkpoint"].includes(
        resource.kind?.trim().toLowerCase() ?? "",
      ),
  );
  if (unsupported.length > 0) {
    notices.push(
      `Source resources (${unsupported.map((resource) => `${resource.kind?.toLowerCase() === "lora" ? "LoRA" : resource.kind || "unknown"}${resource.name ? `: ${resource.name}` : ""}`).join(", ")}) are not applied automatically. Select available adapters and their weights deliberately; results may differ.`,
    );
  }
  if (metadata.resources.length - unsupported.length > 1) {
    notices.push(
      "Only the selected local model is used; additional source model resources are not applied.",
    );
  }
  if (!target?.options) {
    notices.push(
      "No model is ready locally. Your source parameters are retained; add a model in Models, then return to Create.",
    );
    return {
      prefill,
      modelId: null,
      prompt,
      negativePrompt,
      settings: null,
      seed,
      notices,
    };
  }
  if (target !== exact) {
    notices.push(
      `Using ${target.displayName} instead of the original ${prefill.modelName} (${prefill.versionName}); an exact source model match is not selected. Results will differ.`,
    );
  }
  const options = target.options;
  const settings = { ...options.defaults };
  const size = metadata.size?.match(/^\s*(\d{1,5})\s*[xX×]\s*(\d{1,5})\s*$/);
  const width = size ? Number(size[1]) : 0;
  const height = size ? Number(size[2]) : 0;
  if (
    size &&
    width >= options.width.minimum &&
    width <= options.width.maximum &&
    height >= options.height.minimum &&
    height <= options.height.maximum &&
    width % options.dimensionMultiple === 0 &&
    height % options.dimensionMultiple === 0
  ) {
    settings.width = width;
    settings.height = height;
  } else {
    notices.push(
      `Missing or unsupported source dimensions; using ${settings.width} × ${settings.height}, the local model's default.`,
    );
  }
  if (
    metadata.steps !== null &&
    Number.isInteger(metadata.steps) &&
    metadata.steps >= options.steps.minimum &&
    metadata.steps <= options.steps.maximum
  ) {
    settings.steps = metadata.steps;
  } else {
    notices.push(
      `Missing or unsupported source steps; using ${settings.steps}, the local model's default.`,
    );
  }
  if (
    metadata.cfgScale !== null &&
    Number.isFinite(metadata.cfgScale) &&
    metadata.cfgScale >= options.cfgScale.minimum &&
    metadata.cfgScale <= options.cfgScale.maximum
  ) {
    settings.cfgScale = metadata.cfgScale;
  } else {
    notices.push(
      `Missing or unsupported source CFG scale; using ${settings.cfgScale}, the local model's default.`,
    );
  }
  const normalize = (value: string) =>
    value
      .trim()
      .toLowerCase()
      .replace(/[_\s]+/g, " ");
  let samplerName = normalize(metadata.sampler ?? "");
  const schedulerNames = new Map<string, GenerationSchedulerOption>([
    ["normal", "normal"],
    ["karras", "karras"],
    ["exponential", "exponential"],
    ["sgm uniform", "sgm_uniform"],
    ["flux", "flux"],
  ]);
  let inferredScheduler: GenerationSchedulerOption | undefined;
  for (const [name, scheduler] of schedulerNames) {
    if (samplerName.endsWith(` ${name}`)) {
      samplerName = samplerName.slice(0, -name.length).trim();
      inferredScheduler = scheduler;
      break;
    }
  }
  const sampler = new Map<string, GenerationSampler>([
    ["euler", "euler"],
    ["euler a", "euler_a"],
    ["euler ancestral", "euler_a"],
    ["heun", "heun"],
    ["dpm++ 2m", "dpmpp2m"],
    ["dpmpp2m", "dpmpp2m"],
  ]).get(samplerName);
  if (sampler && options.samplers.includes(sampler)) {
    settings.sampler = sampler;
  } else {
    notices.push(
      `Missing or unsupported source sampler${metadata.sampler ? ` (${metadata.sampler})` : ""}; using ${settings.sampler}, the local model's default.`,
    );
  }
  const scheduler = metadata.scheduler?.trim()
    ? schedulerNames.get(normalize(metadata.scheduler))
    : inferredScheduler;
  if (scheduler && options.schedulers.includes(scheduler)) {
    settings.scheduler = scheduler;
  } else {
    notices.push(
      `Missing or unsupported source scheduler${metadata.scheduler ? ` (${metadata.scheduler})` : ""}; using ${settings.scheduler}, the local model's default.`,
    );
  }
  if (negativePrompt && options.cfgScale.maximum <= 1) {
    notices.push(
      "The selected model does not use a negative prompt; it will not be applied.",
    );
  }
  return {
    prefill,
    modelId: target.id,
    prompt,
    negativePrompt,
    settings,
    seed,
    notices: [...new Set(notices)],
  };
}

export interface GenerationOptionsResponse {
  apiVersion: string;
  runtime: {
    available: boolean;
    message: string | null;
    recovery: string | null;
  };
  models: GenerationModel[];
  loras?: GenerationLora[];
}

export interface GenerationSourceImage {
  sha256: string;
  name: string;
  width: number;
  height: number;
  sizeBytes: number;
}

export interface InpaintingSupport {
  supported: boolean;
  reason: string | null;
  inpaintingOnly?: boolean;
}

export type InpaintArea = "whole_image" | "around_mask";

/** The context area of an around-mask job, in source pixels. */
export interface InpaintRegion {
  x: number;
  y: number;
  width: number;
  height: number;
  sourceWidth: number;
  sourceHeight: number;
}

/** What the painted area starts from before denoising. */
export type MaskedContent = "original" | "surroundings";

export interface InpaintingSpec {
  maskSha256: string;
  feather: number;
  placement: "inside" | "across_boundary";
  /** Omitted means original, as in requests saved before the fill option. */
  content?: MaskedContent;
  /** Omitted means whole_image, as in requests saved before ADR-037's revision. */
  area?: InpaintArea;
  /** Computed by the app when an around-mask job is queued. */
  region?: InpaintRegion;
}

export interface GenerationMask {
  sha256: string;
  width: number;
  height: number;
  sizeBytes: number;
}

function isInpaintingSupport(value: unknown): value is InpaintingSupport {
  return (
    isRecord(value) &&
    typeof value.supported === "boolean" &&
    isOptionalString(value.reason) &&
    (value.inpaintingOnly === undefined ||
      typeof value.inpaintingOnly === "boolean")
  );
}

function isInpaintingSpec(value: unknown): value is InpaintingSpec {
  return (
    isRecord(value) &&
    typeof value.maskSha256 === "string" &&
    /^[a-f0-9]{64}$/i.test(value.maskSha256) &&
    isCount(value.feather) &&
    value.feather <= 64 &&
    (value.placement === "inside" || value.placement === "across_boundary") &&
    (value.content === undefined ||
      value.content === "original" ||
      value.content === "surroundings") &&
    (value.area === undefined ||
      value.area === "whole_image" ||
      value.area === "around_mask") &&
    (value.region === undefined ||
      (value.area === "around_mask" && isInpaintRegion(value.region)))
  );
}

function isInpaintRegion(value: unknown): value is InpaintRegion {
  return (
    isRecord(value) &&
    [
      value.x,
      value.y,
      value.width,
      value.height,
      value.sourceWidth,
      value.sourceHeight,
    ].every(isCount) &&
    (value.width as number) > 0 &&
    (value.height as number) > 0 &&
    (value.x as number) + (value.width as number) <=
      (value.sourceWidth as number) &&
    (value.y as number) + (value.height as number) <=
      (value.sourceHeight as number)
  );
}

export type GenerationJobStatus =
  "queued" | "running" | "completed" | "failed" | "cancelled";

/** Named work before the first sampling step. */
export type GenerationStage = "checking_model" | "loading_model" | "preparing";

export type ComponentSlot =
  | "diffusion_model"
  | "clip_l"
  | "t5xxl"
  | "llm"
  | "llm_vision"
  | "tokenizer"
  | "vae";
export interface SpecComponent {
  slot: ComponentSlot;
  sha256: string;
}

export interface LoraSelection {
  sha256: string;
  weight: number;
}

export interface GenerationLora {
  sha256: string;
  displayName: string;
  family: string | null;
  sizeBytes: number;
  available: boolean;
}

export interface LoraConfirmation {
  modelSha256: string;
  components: SpecComponent[];
  loras: LoraSelection[];
}

export interface LoraRerun {
  source:
    | { kind: "gallery"; id: string; sha256: string }
    | { kind: "history"; id: string };
  recordedLoras: LoraSelection[];
  confirmation?: LoraConfirmation;
}

export interface RecordedLora extends LoraSelection {
  displayName: string;
}

const COMPONENT_SLOTS: readonly string[] = [
  "diffusion_model",
  "clip_l",
  "t5xxl",
  "llm",
  "llm_vision",
  "tokenizer",
  "vae",
];

function isSpecComponents(value: unknown): boolean {
  return (
    value === undefined ||
    (Array.isArray(value) &&
      value.every(
        (component) =>
          isRecord(component) &&
          COMPONENT_SLOTS.includes(component.slot as string) &&
          typeof component.sha256 === "string",
      ))
  );
}

function isLoraSelections(value: unknown, withName = false): boolean {
  if (!Array.isArray(value) || value.length > 8) return false;
  const hashes = new Set<string>();
  return value.every((lora) => {
    if (
      !isRecord(lora) ||
      typeof lora.sha256 !== "string" ||
      !/^[a-f0-9]{64}$/i.test(lora.sha256) ||
      hashes.has(lora.sha256.toLowerCase()) ||
      typeof lora.weight !== "number" ||
      !Number.isFinite(lora.weight) ||
      lora.weight < -2 ||
      lora.weight > 2 ||
      (withName &&
        (typeof lora.displayName !== "string" ||
          !lora.displayName.trim() ||
          lora.displayName.length > 512))
    )
      return false;
    hashes.add(lora.sha256.toLowerCase());
    return true;
  });
}

function isLoraConfirmation(value: unknown): value is LoraConfirmation {
  return (
    isRecord(value) &&
    typeof value.modelSha256 === "string" &&
    /^[a-f0-9]{64}$/i.test(value.modelSha256) &&
    Array.isArray(value.components) &&
    isSpecComponents(value.components) &&
    isLoraSelections(value.loras)
  );
}

function isLoraRerun(value: unknown): value is LoraRerun {
  return (
    isRecord(value) &&
    isRecord(value.source) &&
    typeof value.source.id === "string" &&
    value.source.id.length > 0 &&
    (value.source.kind === "history" ||
      (value.source.kind === "gallery" &&
        typeof value.source.sha256 === "string" &&
        /^[a-f0-9]{64}$/i.test(value.source.sha256))) &&
    isLoraSelections(value.recordedLoras) &&
    (value.confirmation === undefined || isLoraConfirmation(value.confirmation))
  );
}

export interface GenerationJob {
  id: string;
  /** Monotonically increasing for this job; retries start a new sequence. */
  updateSequence: number;
  spec: {
    settings: SettingsSource;
    modelDisplayName: string;
    architecture: string;
    modelSha256: string;
    /** Every file of a multi-file model; empty for a single checkpoint. */
    components?: SpecComponent[];
    loras?: RecordedLora[];
    imageToImage?: { sourceSha256: string; strength: number };
    referenceImage?: { sourceSha256: string };
    inpainting?: InpaintingSpec;
    prompt: string;
    negativePrompt: string;
    width: number;
    height: number;
    steps: number;
    cfgScale: number;
    sampler: "euler" | "euler_a" | "heun" | "dpmpp2m";
    scheduler: "discrete" | "karras" | "exponential" | "sgm_uniform" | "flux";
    flowShift?: number;
    sigmas?: number[];
    seed: number;
  };
  status: GenerationJobStatus;
  step: number;
  totalSteps: number;
  /** Cleared once sampling reports progress; absent from older snapshots. */
  stage?: GenerationStage | null;
  previewStep: number | null;
  cancelRequested: boolean;
  outputPath: string | null;
  failure: {
    code: string;
    message: string;
    recovery: string;
    details: string;
  } | null;
  retryOf: string | null;
}

export interface GenerationJobResponse {
  apiVersion: string;
  job: GenerationJob;
}

export interface GenerationJobsResponse {
  apiVersion: string;
  jobs: GenerationJob[];
}

export interface GenerationInput {
  modelId: string;
  prompt: string;
  negativePrompt: string;
  settings: GenerationSettings;
  seed: number | null;
  loras?: LoraSelection[];
  imageToImage?: { sourceSha256: string; strength: number };
  referenceImage?: { sourceSha256: string };
  inpainting?: InpaintingSpec;
  loraConfirmation?: LoraConfirmation;
  loraRerun?: LoraRerun;
}

const GENERATION_SAMPLERS = ["euler", "euler_a", "heun", "dpmpp2m"];
const GENERATION_SCHEDULERS = [
  "normal",
  "karras",
  "exponential",
  "sgm_uniform",
  "flux",
];
const JOB_SCHEDULERS = [
  "discrete",
  "karras",
  "exponential",
  "sgm_uniform",
  "flux",
];
const JOB_STATUSES = ["queued", "running", "completed", "failed", "cancelled"];

function isCount(value: unknown): value is number {
  return typeof value === "number" && Number.isSafeInteger(value) && value >= 0;
}

function isBounds(value: unknown): value is NumericBounds {
  return (
    isRecord(value) &&
    typeof value.minimum === "number" &&
    typeof value.maximum === "number" &&
    value.minimum <= value.maximum
  );
}

function isOptionalFlowShift(value: unknown): boolean {
  return (
    value === undefined ||
    value === null ||
    (typeof value === "number" && Number.isFinite(value) && value > 0)
  );
}

function isOptionalSigmas(value: unknown, steps: number): boolean {
  return (
    value === undefined ||
    value === null ||
    (Array.isArray(value) &&
      value.length >= 2 &&
      value.length <= 10_001 &&
      Number.isSafeInteger(steps + 1) &&
      value.length === steps + 1 &&
      value.every(
        (sigma) =>
          typeof sigma === "number" &&
          Number.isFinite(sigma) &&
          sigma >= 0 &&
          sigma <= 1,
      ) &&
      value.slice(1).every((sigma, index) => value[index] > sigma))
  );
}

function isGenerationSettings(value: unknown): value is GenerationSettings {
  return (
    isRecord(value) &&
    isCount(value.width) &&
    isCount(value.height) &&
    isCount(value.steps) &&
    typeof value.cfgScale === "number" &&
    isOptionalFlowShift(value.flowShift) &&
    isOptionalSigmas(value.sigmas, value.steps) &&
    GENERATION_SAMPLERS.includes(value.sampler as string) &&
    GENERATION_SCHEDULERS.includes(value.scheduler as string)
  );
}

function isGenerationOptions(value: unknown): value is GenerationOptions {
  return (
    isRecord(value) &&
    isGenerationSettings(value.defaults) &&
    Array.isArray(value.presets) &&
    value.presets.every(
      (preset) =>
        isRecord(preset) &&
        typeof preset.label === "string" &&
        isCount(preset.width) &&
        isCount(preset.height),
    ) &&
    isBounds(value.steps) &&
    isBounds(value.cfgScale) &&
    isBounds(value.width) &&
    isBounds(value.height) &&
    (value.flowShift === undefined ||
      value.flowShift === null ||
      isBounds(value.flowShift)) &&
    isCount(value.dimensionMultiple) &&
    Array.isArray(value.samplers) &&
    value.samplers.every((sampler) => GENERATION_SAMPLERS.includes(sampler)) &&
    Array.isArray(value.schedulers) &&
    value.schedulers.every((scheduler) =>
      GENERATION_SCHEDULERS.includes(scheduler),
    )
  );
}

function isOptionalString(value: unknown): value is string | null {
  return value === null || typeof value === "string";
}

function isSettingsSource(value: unknown): value is SettingsSource {
  return (
    isRecord(value) &&
    ["setup", "family"].includes(value.kind as string) &&
    typeof value.id === "string" &&
    isCount(value.revision)
  );
}

function isGenerationCapabilities(
  value: unknown,
): value is GenerationCapability[] {
  if (!Array.isArray(value)) return false;
  const required = [
    "text-to-image",
    "image-to-image",
    "reference-editing",
    "inpainting",
    "lora",
  ];
  return (
    value.every(
      (row) =>
        isRecord(row) &&
        [...required, "transparent-output"].includes(row.id as string) &&
        ["supported", "unsupported", "unknown"].includes(
          row.status as string,
        ) &&
        isOptionalString(row.reason) &&
        (row.deviceReason === undefined ||
          typeof row.deviceReason === "string"),
    ) &&
    new Set(value.map((row) => row.id)).size === value.length &&
    required.every((id) => value.some((row) => row.id === id))
  );
}

function isGenerationOptionsResponse(
  value: unknown,
): value is GenerationOptionsResponse {
  return (
    supportsContractVersion(value) &&
    isRecord(value.runtime) &&
    typeof value.runtime.available === "boolean" &&
    isOptionalString(value.runtime.message) &&
    isOptionalString(value.runtime.recovery) &&
    (value.loras === undefined ||
      (Array.isArray(value.loras) &&
        value.loras.every(
          (lora) =>
            isRecord(lora) &&
            typeof lora.sha256 === "string" &&
            /^[a-f0-9]{64}$/i.test(lora.sha256) &&
            typeof lora.displayName === "string" &&
            isOptionalString(lora.family) &&
            isCount(lora.sizeBytes) &&
            typeof lora.available === "boolean",
        ))) &&
    Array.isArray(value.models) &&
    value.models.every(
      (model) =>
        isRecord(model) &&
        typeof model.id === "string" &&
        ["setup", "file"].includes(model.kind as string) &&
        typeof model.displayName === "string" &&
        typeof model.architecture === "string" &&
        isSettingsSource(model.settings) &&
        typeof model.settingsName === "string" &&
        isOptionalString(model.modelSha256) &&
        isSpecComponents(model.components) &&
        isOptionalByteCount(model.weightBytes) &&
        ["ready", "needs_files", "unavailable"].includes(
          model.readiness as string,
        ) &&
        isOptionalString(model.message) &&
        (model.options === null || isGenerationOptions(model.options)) &&
        isRecord(model.imageToImageSupport) &&
        typeof model.imageToImageSupport.supported === "boolean" &&
        isOptionalString(model.imageToImageSupport.reason) &&
        (model.referenceImage === undefined ||
          typeof model.referenceImage === "boolean") &&
        (model.inpaintingSupport === undefined ||
          isInpaintingSupport(model.inpaintingSupport)) &&
        (model.inpaintingOnly === undefined ||
          typeof model.inpaintingOnly === "boolean") &&
        (model.capabilities === undefined ||
          isGenerationCapabilities(model.capabilities)) &&
        isRecipeLoras(model.defaultLoras) &&
        isRecipeSamplePrompts(model.samplePrompts),
    )
  );
}

export function isGenerationJob(value: unknown): value is GenerationJob {
  if (!isRecord(value) || !isRecord(value.spec)) return false;
  const spec = value.spec;
  const failure = value.failure;
  return (
    typeof value.id === "string" &&
    isCount(value.updateSequence) &&
    isSettingsSource(spec.settings) &&
    typeof spec.modelDisplayName === "string" &&
    typeof spec.architecture === "string" &&
    typeof spec.modelSha256 === "string" &&
    isSpecComponents(spec.components) &&
    (spec.loras === undefined || isLoraSelections(spec.loras, true)) &&
    (spec.imageToImage === undefined ||
      (isRecord(spec.imageToImage) &&
        typeof spec.imageToImage.sourceSha256 === "string" &&
        /^[a-f0-9]{64}$/i.test(spec.imageToImage.sourceSha256) &&
        typeof spec.imageToImage.strength === "number" &&
        Number.isFinite(spec.imageToImage.strength) &&
        spec.imageToImage.strength >= 0.05 &&
        spec.imageToImage.strength <= 1)) &&
    (spec.referenceImage === undefined ||
      (isReferenceImage(spec.referenceImage) &&
        spec.imageToImage === undefined &&
        spec.inpainting === undefined &&
        spec.loras === undefined)) &&
    (spec.inpainting === undefined ||
      (isInpaintingSpec(spec.inpainting) &&
        isImageToImageMetadata(spec.imageToImage))) &&
    typeof spec.prompt === "string" &&
    typeof spec.negativePrompt === "string" &&
    isCount(spec.width) &&
    isCount(spec.height) &&
    isCount(spec.steps) &&
    typeof spec.cfgScale === "number" &&
    isOptionalFlowShift(spec.flowShift) &&
    isOptionalSigmas(spec.sigmas, spec.steps) &&
    GENERATION_SAMPLERS.includes(spec.sampler as string) &&
    JOB_SCHEDULERS.includes(spec.scheduler as string) &&
    isCount(spec.seed) &&
    JOB_STATUSES.includes(value.status as string) &&
    isCount(value.step) &&
    isCount(value.totalSteps) &&
    (value.previewStep === null || isCount(value.previewStep)) &&
    typeof value.cancelRequested === "boolean" &&
    isOptionalString(value.outputPath) &&
    isOptionalString(value.retryOf) &&
    (failure === null ||
      (isRecord(failure) &&
        typeof failure.code === "string" &&
        typeof failure.message === "string" &&
        typeof failure.recovery === "string" &&
        typeof failure.details === "string"))
  );
}

function isGenerationJobResponse(
  value: unknown,
): value is GenerationJobResponse {
  return supportsContractVersion(value) && isGenerationJob(value.job);
}

function isGenerationJobsResponse(
  value: unknown,
): value is GenerationJobsResponse {
  return (
    supportsContractVersion(value) &&
    Array.isArray(value.jobs) &&
    value.jobs.every(isGenerationJob)
  );
}

export function getGenerationOptions(): Promise<GenerationOptionsResponse> {
  return requestDependency(
    "get_generation_options",
    {},
    isGenerationOptionsResponse,
  );
}

const SETUP_SLOTS: readonly string[] = [
  "checkpoint",
  "diffusion-model",
  "clip-l",
  "t5-xxl",
  "llm",
  "llm-vision",
  "tokenizer",
  "vae",
];

function isCustomSetup(value: unknown): value is CustomSetup {
  return (
    isRecord(value) &&
    typeof value.name === "string" &&
    (value.subtitle === undefined || typeof value.subtitle === "string") &&
    (value.description === undefined ||
      typeof value.description === "string") &&
    isRecord(value.profile) &&
    (value.profile.kind === "recipe" || value.profile.kind === "family") &&
    typeof value.profile.id === "string" &&
    isCount(value.profile.revision) &&
    Array.isArray(value.files) &&
    value.files.every(
      (file) =>
        isRecord(file) &&
        typeof file.slot === "string" &&
        SETUP_SLOTS.includes(file.slot) &&
        typeof file.sha256 === "string" &&
        /^[a-f0-9]{64}$/i.test(file.sha256),
    ) &&
    Array.isArray(value.loras) &&
    value.loras.every(
      (lora) =>
        isRecord(lora) &&
        typeof lora.sha256 === "string" &&
        /^[a-f0-9]{64}$/i.test(lora.sha256) &&
        typeof lora.weight === "number" &&
        Number.isFinite(lora.weight) &&
        lora.weight >= -2 &&
        lora.weight <= 2,
    ) &&
    isGenerationSettings(value.defaults) &&
    Array.isArray(value.prompts) &&
    value.prompts.every(
      (prompt) =>
        isRecord(prompt) &&
        typeof prompt.name === "string" &&
        typeof prompt.prompt === "string" &&
        typeof prompt.negativePrompt === "string",
    )
  );
}

function isSavedSetup(value: unknown): value is SavedSetup {
  return (
    isRecord(value) &&
    typeof value.id === "string" &&
    isCount(value.revision) &&
    isCustomSetup(value.configuration)
  );
}

function isSetupEditorResponse(value: unknown): value is SetupEditorResponse {
  return (
    supportsContractVersion(value) &&
    Array.isArray(value.setups) &&
    value.setups.every(isSavedSetup) &&
    Array.isArray(value.templates) &&
    value.templates.every(
      (template) =>
        isRecord(template) &&
        typeof template.modelId === "string" &&
        typeof template.displayName === "string" &&
        typeof template.inpaintingOnly === "boolean" &&
        isCustomSetup(template.configuration) &&
        isGenerationOptions(template.options) &&
        Array.isArray(template.files) &&
        template.files.every(
          (file) =>
            isRecord(file) &&
            typeof file.slot === "string" &&
            SETUP_SLOTS.includes(file.slot) &&
            typeof file.sha256 === "string" &&
            /^[a-f0-9]{64}$/i.test(file.sha256) &&
            typeof file.displayName === "string" &&
            typeof file.available === "boolean",
        ) &&
        Array.isArray(template.loras) &&
        isRecipeLoras(template.loras),
    )
  );
}

export function getSetupEditor(): Promise<SetupEditorResponse> {
  return requestDependency("get_setup_editor", {}, isSetupEditorResponse);
}

export function saveCustomSetup(
  configuration: CustomSetup,
  saved: SavedSetup | null,
): Promise<SavedSetup> {
  return requestDependency(
    "save_custom_setup",
    {
      configuration,
      id: saved?.id ?? null,
      revision: saved?.revision ?? null,
    },
    isSavedSetup,
  );
}

export function deleteCustomSetup(saved: SavedSetup): Promise<void> {
  return requestDependency(
    "delete_custom_setup",
    {
      id: saved.id,
      revision: saved.revision,
    },
    (value): value is null => value === null,
  ).then(() => undefined);
}

export function enqueueGeneration(
  input: GenerationInput,
): Promise<GenerationJobResponse> {
  return requestDependency(
    "enqueue_generation",
    { input },
    isGenerationJobResponse,
  );
}

function isGenerationSourceImage(
  value: unknown,
): value is GenerationSourceImage {
  return (
    isRecord(value) &&
    typeof value.sha256 === "string" &&
    /^[a-f0-9]{64}$/i.test(value.sha256) &&
    typeof value.name === "string" &&
    isCount(value.width) &&
    value.width > 0 &&
    isCount(value.height) &&
    value.height > 0 &&
    isCount(value.sizeBytes) &&
    value.sizeBytes > 0 &&
    value.sizeBytes <= 64 * 1024 * 1024
  );
}

export async function pickGenerationSourceImage(): Promise<GenerationSourceImage | null> {
  let response: unknown;
  try {
    response = await invoke<unknown>("pick_generation_source_image");
  } catch (error: unknown) {
    throw new DependencyRequestError(
      typeof error === "string"
        ? error
        : error instanceof Error
          ? error.message
          : "The source image could not be selected.",
    );
  }
  if (response === null) return null;
  if (!isGenerationSourceImage(response)) {
    throw new DependencyRequestError(
      "The desktop core returned invalid source image details.",
    );
  }
  return response;
}

async function retainSourceImage(
  command: string,
  args: Record<string, unknown>,
  fallback: string,
): Promise<GenerationSourceImage> {
  let response: unknown;
  try {
    response = await invoke<unknown>(command, args);
  } catch (error: unknown) {
    throw new DependencyRequestError(
      typeof error === "string"
        ? error
        : error instanceof Error
          ? error.message
          : fallback,
    );
  }
  if (!isGenerationSourceImage(response)) {
    throw new DependencyRequestError(
      "The desktop core returned invalid source image details.",
    );
  }
  return response;
}

/** The recorded settings with `source` as the unmasked image-to-image input. */
export function withSourceImage<
  T extends NonNullable<GalleryRerunResponse["request"]>,
>(request: T, source: GenerationSourceImage): T {
  const unmasked = { ...request };
  delete unmasked.inpainting;
  if (request.referenceImage) {
    delete unmasked.imageToImage;
    return {
      ...unmasked,
      referenceImage: { sourceSha256: source.sha256 },
    } as T;
  }
  return {
    ...unmasked,
    imageToImage: {
      sourceSha256: source.sha256,
      strength: request.imageToImage?.strength ?? 0.75,
    },
  } as T;
}

/** Retains a saved Gallery image as an image-to-image source. */
export function retainGalleryImageAsSource(
  name: string,
): Promise<GenerationSourceImage> {
  return retainSourceImage(
    "use_gallery_image_as_source",
    { name },
    "The saved image could not be used as a source image.",
  );
}

/** Downloads a CivitAI example image and retains it as a source image. */
export function retainCivitaiExampleAsSource(
  url: string,
): Promise<GenerationSourceImage> {
  return retainSourceImage(
    "use_civitai_example_as_source",
    { url },
    "The example image could not be used as a source image.",
  );
}

export function getGenerationSourceImage(sha256: string): Promise<string> {
  return requestPngDataUrl("get_generation_source_image", { sha256 });
}

export async function releaseGenerationSourceImage(
  sha256: string,
): Promise<void> {
  try {
    await invoke("release_generation_source_image", { sha256 });
  } catch (error: unknown) {
    throw new DependencyRequestError(
      typeof error === "string"
        ? error
        : error instanceof Error
          ? error.message
          : "The unreferenced source image could not be removed.",
    );
  }
}

export async function saveGenerationMask(
  sourceSha256: string,
  bytes: Uint8Array,
): Promise<GenerationMask> {
  let response: unknown;
  try {
    response = await invoke<unknown>("save_generation_mask", bytes, {
      headers: { "x-source-sha256": sourceSha256 },
    });
  } catch (error: unknown) {
    throw new DependencyRequestError(
      typeof error === "string"
        ? error
        : error instanceof Error
          ? error.message
          : "The painted mask could not be saved.",
    );
  }
  if (
    !isRecord(response) ||
    typeof response.sha256 !== "string" ||
    !/^[a-f0-9]{64}$/i.test(response.sha256) ||
    !isCount(response.width) ||
    response.width === 0 ||
    !isCount(response.height) ||
    response.height === 0 ||
    !isCount(response.sizeBytes) ||
    response.sizeBytes === 0 ||
    response.sizeBytes > 64 * 1024 * 1024
  ) {
    throw new DependencyRequestError(
      "The desktop core returned invalid mask details.",
    );
  }
  return {
    sha256: response.sha256,
    width: response.width,
    height: response.height,
    sizeBytes: response.sizeBytes,
  };
}

export function getGenerationMask(sha256: string): Promise<string> {
  return requestPngDataUrl("get_generation_mask", { sha256 });
}

export async function releaseGenerationMask(sha256: string): Promise<void> {
  try {
    await invoke("release_generation_mask", { sha256 });
  } catch (error: unknown) {
    throw new DependencyRequestError(
      typeof error === "string"
        ? error
        : error instanceof Error
          ? error.message
          : "The unreferenced mask could not be removed.",
    );
  }
}

export function listGenerationJobs(): Promise<GenerationJobsResponse> {
  return requestDependency(
    "list_generation_jobs",
    {},
    isGenerationJobsResponse,
  );
}

export function cancelGeneration(id: string): Promise<GenerationJobResponse> {
  return requestDependency(
    "cancel_generation",
    { id },
    isGenerationJobResponse,
  );
}

export function retryGeneration(id: string): Promise<GenerationJobResponse> {
  return requestDependency("retry_generation", { id }, isGenerationJobResponse);
}

function bytesToBase64(bytes: Uint8Array): string {
  let binary = "";
  const chunk = 0x8000;
  for (let index = 0; index < bytes.length; index += chunk) {
    binary += String.fromCharCode(...bytes.subarray(index, index + chunk));
  }
  return btoa(binary);
}

async function requestPngDataUrl(
  command: string,
  args: Record<string, unknown>,
): Promise<string> {
  let response: unknown;
  try {
    response = await invoke<unknown>(command, args);
  } catch (error: unknown) {
    throw new DependencyRequestError(
      typeof error === "string"
        ? error
        : error instanceof Error
          ? error.message
          : "The image could not be loaded.",
    );
  }
  const bytes =
    response instanceof ArrayBuffer
      ? new Uint8Array(response)
      : response instanceof Uint8Array
        ? response
        : Array.isArray(response) &&
            response.every((byte) => Number.isInteger(byte))
          ? Uint8Array.from(response as number[])
          : null;
  if (!bytes || bytes.length === 0) {
    throw new DependencyRequestError(
      "The desktop core returned an invalid image.",
    );
  }
  return `data:image/png;base64,${bytesToBase64(bytes)}`;
}

/** Returns a PNG data URL for a job's saved output or latest preview. */
export function getGenerationImage(
  id: string,
  kind: "output" | "preview",
): Promise<string> {
  return requestPngDataUrl("get_generation_image", { id, kind });
}

/** Reproducibility metadata embedded in a saved image (ADR-021). */
export type SourceContentRating =
  { state: "unknown" } | { state: "potential_nsfw"; source: "civitai" };

export interface GenerationMetadata {
  contentRating?: SourceContentRating;
  schema: string;
  version: number;
  loras?: RecordedLora[];
  imageToImage?: { sourceSha256: string; strength: number };
  referenceImage?: { sourceSha256: string };
  inpainting?: InpaintingMetadata;
  app: { name: string; version: string };
  createdAtUnixMs: number;
  jobId: string;
  model: {
    displayName: string;
    architecture: string;
    components: { role: string; sha256: string }[];
  };
  settings: { kind: string; id: string; revision: number };
  prompt: string;
  negativePrompt: string;
  width: number;
  height: number;
  steps: number;
  cfgScale: number;
  sampler: string;
  scheduler: string;
  flowShift?: number;
  sigmas?: number[];
  seed: number;
  runtime: {
    name: string;
    version: string;
    backend: string;
    bridgeSha256: string | null;
  };
}

/**
 * Version 6 adds the around-mask fields; width and height stay the source size.
 * Version 7 records a painted area filled from its surroundings, for either area.
 * Version 8 also records an explicit LoRA selection.
 */
export interface InpaintingMetadata {
  maskSha256: string;
  feather: number;
  placement: "inside" | "across_boundary";
  content?: MaskedContent;
  area?: InpaintArea;
  contextBox?: { x: number; y: number; width: number; height: number };
  generationWidth?: number;
  generationHeight?: number;
}

function isInpaintingMetadata(
  value: unknown,
  version: number,
): value is InpaintingMetadata {
  if (!isRecord(value)) return false;
  const { area, contextBox, generationWidth, generationHeight, ...spec } =
    value;
  if (!isInpaintingSpec(spec) || spec.area !== undefined) return false;
  if (
    (version === 7 && spec.content !== "surroundings") ||
    (version !== 7 && version !== 8 && spec.content !== undefined)
  )
    return false;
  const wholeImage =
    version === 5 ||
    ((version === 7 || version === 8) &&
      (area === undefined || area === "whole_image"));
  if (wholeImage)
    return (
      (area === undefined || area === "whole_image") &&
      contextBox === undefined &&
      generationWidth === undefined &&
      generationHeight === undefined
    );
  return (
    area === "around_mask" &&
    isRecord(contextBox) &&
    [contextBox.x, contextBox.y, contextBox.width, contextBox.height].every(
      isCount,
    ) &&
    isCount(generationWidth) &&
    generationWidth > 0 &&
    isCount(generationHeight) &&
    generationHeight > 0
  );
}

export type GalleryMetadataState =
  | { state: "recorded"; metadata: GenerationMetadata }
  | { state: "missing" }
  | { state: "unsupported"; version: number | null }
  | { state: "malformed" }
  | { state: "unreadable" };

export interface GalleryImage {
  name: string;
  width: number | null;
  height: number | null;
  sizeBytes: number;
  modifiedUnixMs: number;
  metadata: GalleryMetadataState;
  sourceContentRating?: SourceContentRating;
  contentRatingOverride?: boolean | null;
}

export function galleryContentRating(
  image: GalleryImage,
): SourceContentRating | { state: "potential_nsfw"; source: "user" } {
  if (image.contentRatingOverride === false) return { state: "unknown" };
  if (image.contentRatingOverride === true)
    return { state: "potential_nsfw", source: "user" };
  if (
    image.metadata.state === "recorded" &&
    image.metadata.metadata.contentRating?.state === "potential_nsfw"
  )
    return image.metadata.metadata.contentRating;
  return image.sourceContentRating ?? { state: "unknown" };
}

export interface GalleryImagesResponse {
  apiVersion: string;
  images: GalleryImage[];
}

export interface RerunDifference {
  code: string;
  blocking: boolean;
  message: string;
}

export interface GalleryRerunResponse {
  apiVersion: string;
  name: string;
  status: "ready" | "changed" | "blocked";
  differences: RerunDifference[];
  request: (Omit<GenerationInput, "seed"> & { seed: number }) | null;
}

function isGenerationMetadata(value: unknown): value is GenerationMetadata {
  if (
    !isRecord(value) ||
    !isRecord(value.app) ||
    !isRecord(value.model) ||
    !isRecord(value.settings) ||
    !isRecord(value.runtime)
  ) {
    return false;
  }
  const { app, model, settings, runtime } = value;
  return (
    typeof value.schema === "string" &&
    (value.version === 9 || value.referenceImage === undefined) &&
    ((value.version === 9 &&
      isReferenceImage(value.referenceImage) &&
      value.loras === undefined &&
      value.imageToImage === undefined &&
      value.inpainting === undefined) ||
      (value.version === 1 &&
        value.loras === undefined &&
        value.imageToImage === undefined &&
        value.inpainting === undefined) ||
      (value.version === 2 &&
        isLoraSelections(value.loras, true) &&
        value.imageToImage === undefined &&
        value.inpainting === undefined) ||
      (value.version === 3 &&
        value.loras === undefined &&
        isImageToImageMetadata(value.imageToImage) &&
        value.inpainting === undefined) ||
      (value.version === 4 &&
        isLoraSelections(value.loras, true) &&
        isImageToImageMetadata(value.imageToImage) &&
        value.inpainting === undefined) ||
      ((value.version === 5 || value.version === 6 || value.version === 7) &&
        value.loras === undefined &&
        isImageToImageMetadata(value.imageToImage) &&
        isInpaintingMetadata(value.inpainting, value.version)) ||
      (value.version === 8 &&
        isLoraSelections(value.loras, true) &&
        isImageToImageMetadata(value.imageToImage) &&
        isInpaintingMetadata(value.inpainting, value.version))) &&
    (value.contentRating === undefined ||
      isSourceContentRating(value.contentRating)) &&
    typeof app.name === "string" &&
    typeof app.version === "string" &&
    isCount(value.createdAtUnixMs) &&
    typeof value.jobId === "string" &&
    typeof model.displayName === "string" &&
    typeof model.architecture === "string" &&
    Array.isArray(model.components) &&
    model.components.every(
      (component) =>
        isRecord(component) &&
        typeof component.role === "string" &&
        typeof component.sha256 === "string",
    ) &&
    typeof settings.kind === "string" &&
    typeof settings.id === "string" &&
    isCount(settings.revision) &&
    typeof value.prompt === "string" &&
    typeof value.negativePrompt === "string" &&
    isCount(value.width) &&
    isCount(value.height) &&
    isCount(value.steps) &&
    typeof value.cfgScale === "number" &&
    isOptionalFlowShift(value.flowShift) &&
    isOptionalSigmas(value.sigmas, value.steps) &&
    typeof value.sampler === "string" &&
    typeof value.scheduler === "string" &&
    typeof value.seed === "number" &&
    Number.isSafeInteger(value.seed) &&
    typeof runtime.name === "string" &&
    typeof runtime.version === "string" &&
    typeof runtime.backend === "string" &&
    isOptionalString(runtime.bridgeSha256)
  );
}

function isImageToImageMetadata(
  value: unknown,
): value is { sourceSha256: string; strength: number } {
  return (
    isRecord(value) &&
    typeof value.sourceSha256 === "string" &&
    /^[a-f0-9]{64}$/i.test(value.sourceSha256) &&
    typeof value.strength === "number" &&
    Number.isFinite(value.strength) &&
    value.strength >= 0.05 &&
    value.strength <= 1
  );
}

function isReferenceImage(value: unknown): value is { sourceSha256: string } {
  return (
    isRecord(value) &&
    Object.keys(value).length === 1 &&
    typeof value.sourceSha256 === "string" &&
    /^[a-f0-9]{64}$/i.test(value.sourceSha256)
  );
}

function isGalleryMetadataState(value: unknown): value is GalleryMetadataState {
  if (!isRecord(value)) return false;
  switch (value.state) {
    case "recorded":
      return isGenerationMetadata(value.metadata);
    case "unsupported":
      return value.version === null || isCount(value.version);
    case "missing":
    case "malformed":
    case "unreadable":
      return true;
    default:
      return false;
  }
}

function isGalleryImage(value: unknown): value is GalleryImage {
  return (
    isRecord(value) &&
    typeof value.name === "string" &&
    (value.width === null || isCount(value.width)) &&
    (value.height === null || isCount(value.height)) &&
    isCount(value.sizeBytes) &&
    isCount(value.modifiedUnixMs) &&
    (value.sourceContentRating === undefined ||
      isSourceContentRating(value.sourceContentRating)) &&
    (value.contentRatingOverride === undefined ||
      value.contentRatingOverride === null ||
      typeof value.contentRatingOverride === "boolean") &&
    isGalleryMetadataState(value.metadata)
  );
}

function isSourceContentRating(value: unknown): value is SourceContentRating {
  return (
    isRecord(value) &&
    (value.state === "unknown" ||
      (value.state === "potential_nsfw" && value.source === "civitai"))
  );
}

interface GalleryImageResponse {
  apiVersion: string;
  image: GalleryImage;
}

function isGalleryImageResponse(value: unknown): value is GalleryImageResponse {
  return supportsContractVersion(value) && isGalleryImage(value.image);
}

export function getGalleryImageDetails(
  name: string,
): Promise<GalleryImageResponse> {
  return requestDependency(
    "get_gallery_image_details",
    { name },
    isGalleryImageResponse,
  );
}

const IMAGE_RATING_EVENT = "dmstudio-gallery-rating-changed";

export async function setGalleryImageContentRating(
  name: string,
  flagged: boolean,
): Promise<GalleryImageResponse> {
  const result = await requestDependency(
    "set_gallery_image_content_rating",
    { name, flagged },
    isGalleryImageResponse,
  );
  window.dispatchEvent(
    new CustomEvent(IMAGE_RATING_EVENT, { detail: result.image }),
  );
  return result;
}

export function onGalleryImageRatingChanged(
  handler: (image: GalleryImage) => void,
): () => void {
  const listener = (event: Event) => {
    if (event instanceof CustomEvent && isGalleryImage(event.detail))
      handler(event.detail);
  };
  window.addEventListener(IMAGE_RATING_EVENT, listener);
  return () => window.removeEventListener(IMAGE_RATING_EVENT, listener);
}

function isGalleryImagesResponse(
  value: unknown,
): value is GalleryImagesResponse {
  return (
    supportsContractVersion(value) &&
    Array.isArray(value.images) &&
    value.images.every(isGalleryImage)
  );
}

function isGalleryRerunResponse(value: unknown): value is GalleryRerunResponse {
  if (!supportsContractVersion(value)) return false;
  const request = value.request;
  return (
    typeof value.name === "string" &&
    ["ready", "changed", "blocked"].includes(value.status as string) &&
    Array.isArray(value.differences) &&
    value.differences.every(
      (difference) =>
        isRecord(difference) &&
        typeof difference.code === "string" &&
        typeof difference.blocking === "boolean" &&
        typeof difference.message === "string",
    ) &&
    (request === null ||
      (isRecord(request) &&
        typeof request.modelId === "string" &&
        typeof request.prompt === "string" &&
        typeof request.negativePrompt === "string" &&
        (request.imageToImage === undefined ||
          isImageToImageMetadata(request.imageToImage)) &&
        (request.referenceImage === undefined ||
          (isReferenceImage(request.referenceImage) &&
            request.imageToImage === undefined &&
            request.inpainting === undefined &&
            request.loras === undefined)) &&
        (request.inpainting === undefined ||
          (isInpaintingSpec(request.inpainting) &&
            isImageToImageMetadata(request.imageToImage))) &&
        (request.loras === undefined ||
          (isLoraSelections(request.loras) &&
            isLoraRerun(request.loraRerun) &&
            request.loraRerun.source.kind === "gallery" &&
            request.loraRerun.source.id === value.name &&
            JSON.stringify(request.loraRerun.recordedLoras) ===
              JSON.stringify(request.loras))) &&
        isGenerationSettings(request.settings) &&
        isCount(request.seed))) &&
    (value.status === "blocked") === (request === null)
  );
}

export function listGalleryImages(): Promise<GalleryImagesResponse> {
  return requestDependency("list_gallery_images", {}, isGalleryImagesResponse);
}

export function syncGalleryImages(): Promise<GalleryImagesResponse> {
  return requestDependency("sync_gallery_images", {}, isGalleryImagesResponse);
}

/** Returns a PNG data URL for a saved gallery image. */
export function getGalleryImage(name: string): Promise<string> {
  return requestPngDataUrl("get_gallery_image", { name });
}

/** The caller owns this URL and must revoke it when the preview is released. */
export async function getGalleryImageUrl(
  name: string,
  thumbnail: boolean,
): Promise<string> {
  const command = thumbnail ? "get_gallery_thumbnail" : "get_gallery_image";
  let response: unknown;
  try {
    response = await invoke<unknown>(command, { name });
  } catch (error: unknown) {
    throw new DependencyRequestError(
      error instanceof Error ? error.message : String(error),
    );
  }
  const bytes =
    response instanceof ArrayBuffer
      ? new Uint8Array(response)
      : response instanceof Uint8Array
        ? response
        : Array.isArray(response) &&
            response.every(
              (byte) => Number.isInteger(byte) && byte >= 0 && byte <= 255,
            )
          ? Uint8Array.from(response as number[])
          : null;
  if (!bytes?.length)
    throw new DependencyRequestError(
      "The desktop core returned an invalid image.",
    );
  const pngSignature = [137, 80, 78, 71, 13, 10, 26, 10];
  const pngThumbnail =
    thumbnail &&
    bytes.length >= pngSignature.length &&
    pngSignature.every((byte, index) => bytes[index] === byte);
  return URL.createObjectURL(
    new Blob([new Uint8Array(bytes)], {
      type: thumbnail && !pngThumbnail ? "image/jpeg" : "image/png",
    }),
  );
}

export function checkGalleryRerun(name: string): Promise<GalleryRerunResponse> {
  return requestDependency(
    "check_gallery_rerun",
    { name },
    isGalleryRerunResponse,
  );
}

export async function revealGalleryImage(name: string): Promise<void> {
  try {
    await invoke("reveal_gallery_image", { name });
  } catch (error: unknown) {
    throw new DependencyRequestError(
      typeof error === "string"
        ? error
        : error instanceof Error
          ? error.message
          : "Cannot show the image in its folder.",
    );
  }
}

export function deleteGalleryImage(name: string): Promise<void> {
  return mutateLocalFiles("delete_gallery_image", { name, confirmed: true });
}

export function onGenerationQueueChanged(
  handler: (job: GenerationJob) => void,
  onInvalid?: (message: string) => void,
): Promise<UnlistenFn> {
  return listen<unknown>("generation-queue-changed", (event) => {
    if (isGenerationJob(event.payload)) {
      handler(event.payload);
    } else {
      const message =
        "The desktop core returned an invalid generation queue update.";
      console.error(message);
      onInvalid?.(message);
    }
  });
}
