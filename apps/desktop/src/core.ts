import { invoke } from "@tauri-apps/api/core";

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
  } | null;
  evidence: string[];
  limitations: string[];
}

export interface HardwareFitResponse {
  apiVersion: string;
  hardware: HardwareReport;
  fit: FitResult;
}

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
    (value.fit.peakMemory === null ||
      (isRecord(value.fit.peakMemory) &&
        isOptionalByteCount(value.fit.peakMemory.gpuBytes) &&
        isOptionalByteCount(value.fit.peakMemory.systemBytes) &&
        typeof value.fit.peakMemory.gpuBytes === "number" &&
        typeof value.fit.peakMemory.systemBytes === "number")) &&
    Array.isArray(value.fit.evidence) &&
    value.fit.evidence.every((item) => typeof item === "string") &&
    Array.isArray(value.fit.limitations) &&
    value.fit.limitations.every((item) => typeof item === "string")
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

export function getHardwareFit(query: FitQuery): Promise<HardwareFitResponse> {
  return request("get_hardware_fit", isHardwareFitResponse, { query });
}
