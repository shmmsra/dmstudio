import type {
  CatalogRecipe,
  DependencyPlan,
  DownloadJob,
  DownloadJobStatus,
  LocalImport,
  RemoteFileCompatibility,
} from "./core";

export function formatBytes(bytes: number | null): string {
  if (bytes === null) {
    return "Unknown size";
  }
  if (bytes >= 1024 ** 3) {
    return `${(bytes / 1024 ** 3).toFixed(2)} GiB`;
  }
  return `${(bytes / 1024 ** 2).toFixed(1)} MiB`;
}

export function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : "The request failed.";
}

const architectureLabels: Record<string, string> = {
  "stable-diffusion-1.5": "Stable Diffusion 1.5",
  "stable-diffusion-xl": "Stable Diffusion XL",
  flux: "FLUX",
  "flux.1": "FLUX.1",
};

const roleLabels: Record<string, string> = {
  checkpoint: "checkpoint",
  "diffusion-model": "diffusion model",
  "text-encoder": "text encoder",
  vae: "VAE",
};

export function describeModelKind(
  architecture: string | null,
  role: string | null,
): string {
  const name = architecture
    ? (architectureLabels[architecture] ?? architecture)
    : "Model";
  return role ? `${name} ${roleLabels[role] ?? role}` : name;
}

/** Plain-language explanation for resolver "unsupported" codes. */
export function unsupportedExplanation(
  code: string | null,
  reason: string | null,
): string {
  switch (code) {
    case "unknown_architecture":
      return "It isn't an image model type DM Studio supports.";
    case "unsupported_checkpoint_format":
      return ".ckpt, .pt, and .bin files can't be used safely. Look for a SafeTensors or GGUF version.";
    case "unsupported_file_format":
      return "Only SafeTensors and GGUF model files are supported.";
    case "no_tensors":
    case "invalid_header":
    case "truncated_header":
    case "header_too_large":
    case "invalid_tensor_metadata":
    case "unsupported_gguf_version":
      return "Its header couldn't be read as a supported model file.";
    case "missing_local_file":
      return "The stored file is missing.";
    case "ambiguous":
      return "DM Studio couldn't identify it confidently.";
    default:
      return reason ?? "DM Studio can't use this file.";
  }
}

interface StoredDetection {
  code: string | null;
  reason: string | null;
}

export function storedDetection(item: LocalImport): StoredDetection {
  try {
    const parsed: unknown = JSON.parse(item.detectionJson);
    if (
      typeof parsed === "object" &&
      parsed !== null &&
      "details" in parsed &&
      typeof parsed.details === "object" &&
      parsed.details !== null
    ) {
      const details = parsed.details as Record<string, unknown>;
      return {
        code:
          typeof details.code === "string"
            ? details.code
            : item.status === "ambiguous"
              ? "ambiguous"
              : null,
        reason: typeof details.reason === "string" ? details.reason : null,
      };
    }
  } catch {
    // Older records may not carry structured detection details.
  }
  return {
    code: item.status === "ambiguous" ? "ambiguous" : null,
    reason: null,
  };
}

export function isDownloadedFile(item: LocalImport): boolean {
  return item.relativePath !== null && item.sourcePath === item.filePath;
}

export function recipesUsingFile(
  item: LocalImport,
  recipes: CatalogRecipe[] | null,
  plans: Record<string, DependencyPlan | null>,
): CatalogRecipe[] {
  if (!item.sha256 || !recipes) return [];
  return recipes.filter((recipe) =>
    plans[recipe.id]?.components.some(
      (component) =>
        component.status === "cached" && component.localSha256 === item.sha256,
    ),
  );
}

export type FileState = "used" | "recognized" | "unsupported" | "missing";

export function fileState(
  item: LocalImport,
  usedBy: CatalogRecipe[],
): FileState {
  if (!item.available) return "missing";
  if (usedBy.length > 0) return "used";
  return item.status === "detected" ? "recognized" : "unsupported";
}

export function fileStatusLabel(
  item: LocalImport,
  usedBy: CatalogRecipe[],
): string {
  switch (fileState(item, usedBy)) {
    case "missing":
      return "File missing or changed";
    case "used":
      return `Used by ${usedBy.map((recipe) => recipe.displayName).join(", ")}`;
    case "recognized":
      return `Recognized: ${describeModelKind(item.architecture, item.role)}`;
    case "unsupported":
      return item.status === "ambiguous"
        ? "Couldn't identify"
        : "Not supported by DM Studio";
  }
}

export function planStatusLabel(
  plan: DependencyPlan | null | undefined,
): string {
  if (plan === undefined) return "Checking files…";
  if (plan === null) return "Couldn't check files";
  switch (plan.status) {
    case "complete":
      return "Files ready · generation coming soon";
    case "ready_to_download":
      return `Needs ${formatBytes(planDownloadBytes(plan))} download`;
    case "needs_resolution":
      return "Needs attention";
  }
}

export function planDownloadBytes(plan: DependencyPlan): number | null {
  return plan.components
    .filter((component) => component.status === "downloadable")
    .reduce<number | null>(
      (total, component) =>
        total === null || component.sizeBytes === null
          ? null
          : total + component.sizeBytes,
      0,
    );
}

export function planTotalBytes(plan: DependencyPlan | null | undefined) {
  if (!plan) return null;
  return plan.components.reduce<number | null>(
    (total, component) =>
      total === null || component.sizeBytes === null
        ? null
        : total + component.sizeBytes,
    0,
  );
}

export function downloadStatusLabel(job: DownloadJob): string {
  const percent =
    job.totalBytes && job.totalBytes > 0
      ? ` ${Math.min(100, Math.floor((job.receivedBytes / job.totalBytes) * 100))}%`
      : "";
  const labels: Record<DownloadJobStatus, string> = {
    queued: "Queued",
    downloading: `Downloading${percent}`,
    verifying: "Verifying checksum",
    saving: "Saving",
    cancelling: "Cancelling",
    interrupted: "Interrupted",
    failed: "Failed",
    cancelled: "Cancelled",
    completed: "Downloaded",
  };
  return labels[job.status];
}

export const activeJobStatuses: DownloadJobStatus[] = [
  "queued",
  "downloading",
  "verifying",
  "saving",
  "cancelling",
];

export const retryableJobStatuses: DownloadJobStatus[] = [
  "interrupted",
  "failed",
  "cancelled",
];

export function remoteStatusLabel(
  check: RemoteFileCompatibility | undefined,
  checking: boolean,
): { tone: "ok" | "warn" | "muted"; text: string } {
  if (!check) {
    return checking
      ? { tone: "muted", text: "Checking compatibility…" }
      : { tone: "muted", text: "Compatibility not checked" };
  }
  switch (check.status) {
    case "detected":
      return {
        tone: "ok",
        text: `Compatible · ${describeModelKind(check.architecture, check.role)}`,
      };
    case "unsupported":
      return {
        tone: "warn",
        text: `Not supported · ${unsupportedExplanation(check.code, check.reason)}`,
      };
    case "ambiguous":
      return {
        tone: "warn",
        text: "Not supported · DM Studio couldn't identify it confidently.",
      };
    case "unchecked":
      return {
        tone: "muted",
        text: `Compatibility unknown · ${check.reason ?? "The check failed."}`,
      };
  }
}
