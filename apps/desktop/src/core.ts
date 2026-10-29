import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export interface ServiceHealth {
  state: "available" | "unavailable";
  message: string | null;
  recovery: string | null;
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

export type DependencyRole =
  "checkpoint" | "diffusion-model" | "text-encoder" | "vae";

const DEPENDENCY_ROLES: DependencyRole[] = [
  "checkpoint",
  "diffusion-model",
  "text-encoder",
  "vae",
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
}

export interface CatalogRecipe {
  id: string;
  revision: number;
  displayName: string;
  status: "experimental" | "stable" | "deprecated";
  architecture: string;
  licenseHint: string | null;
}

export interface CatalogRecipesResponse {
  apiVersion: string;
  recipes: CatalogRecipe[];
}

export interface DependencyDownloadProgress {
  requirementId: string;
  phase: "downloading" | "verifying" | "saving";
  receivedBytes: number;
  totalBytes: number | null;
}

export interface DependencyDownloadResponse {
  apiVersion: string;
  downloaded: {
    sha256: string;
    sizeBytes: number;
    path: string;
  }[];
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
        (recipe.licenseHint === null || typeof recipe.licenseHint === "string"),
    )
  );
}

function isDependencyDownloadProgress(
  value: unknown,
): value is DependencyDownloadProgress {
  return (
    isRecord(value) &&
    typeof value.requirementId === "string" &&
    ["downloading", "verifying", "saving"].includes(String(value.phase)) &&
    typeof value.receivedBytes === "number" &&
    Number.isSafeInteger(value.receivedBytes) &&
    value.receivedBytes >= 0 &&
    isOptionalByteCount(value.totalBytes)
  );
}

function isDependencyDownloadResponse(
  value: unknown,
): value is DependencyDownloadResponse {
  return (
    supportsContractVersion(value) &&
    Array.isArray(value.downloaded) &&
    value.downloaded.every(
      (component) =>
        isRecord(component) &&
        typeof component.sha256 === "string" &&
        /^[a-f0-9]{64}$/.test(component.sha256) &&
        typeof component.sizeBytes === "number" &&
        Number.isSafeInteger(component.sizeBytes) &&
        component.sizeBytes >= 0 &&
        typeof component.path === "string",
    )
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

export function getCapabilities(): Promise<CoreCapabilities> {
  return request("get_capabilities", isCoreCapabilities);
}

export function getHardwareFit(query?: FitQuery): Promise<HardwareFitResponse> {
  return request("get_hardware_fit", isHardwareFitResponse, {
    query: query ?? null,
  });
}

export function listCatalogRecipes(): Promise<CatalogRecipesResponse> {
  return requestDependency(
    "list_catalog_recipes",
    {},
    isCatalogRecipesResponse,
  );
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
): Promise<DependencyDownloadResponse> {
  return requestDependency(
    "confirm_dependency_download",
    { recipeId, detection, approvedPlan, confirmed: true },
    isDependencyDownloadResponse,
  );
}

export function onDependencyDownloadProgress(
  handler: (progress: DependencyDownloadProgress) => void,
): Promise<UnlistenFn> {
  return listen<unknown>("dependency-download-progress", (event) => {
    if (isDependencyDownloadProgress(event.payload)) {
      handler(event.payload);
    }
  });
}
