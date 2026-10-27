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

async function request<T>(
  command: string,
  isResponse: (value: unknown) => value is T,
): Promise<T> {
  let response: unknown;

  try {
    response = await invoke<unknown>(command);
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
