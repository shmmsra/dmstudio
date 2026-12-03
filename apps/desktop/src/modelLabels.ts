import type {
  CatalogRecipe,
  DependencyPlan,
  DownloadJob,
  DownloadJobStatus,
  FileUsability,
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
  "moss-image": "MOSS-Image",
  "krea-2": "Krea 2",
  "qwen-image": "Qwen-Image",
  "qwen-image-2-1": "Qwen-Image 2.1",
};

const roleLabels: Record<string, string> = {
  checkpoint: "checkpoint",
  "diffusion-model": "diffusion model",
  "text-encoder": "text encoder",
  "text-encoder-llm": "LLM text encoder",
  "vision-encoder-llm": "LLM vision encoder",
  tokenizer: "tokenizer",
  vae: "VAE",
};

export function architectureLabel(architecture: string): string {
  return architectureLabels[architecture] ?? architecture;
}

export function supportsLoraArchitecture(architecture: string): boolean {
  return !["krea-2", "qwen-image", "qwen-image-2-1"].includes(architecture);
}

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

export type FileState = "used" | "ready" | "adapter" | "unusable" | "missing";

export function fileState(
  item: LocalImport,
  usedBy: CatalogRecipe[],
): FileState {
  if (!item.available) return "missing";
  if (usedBy.length > 0) return "used";
  if (item.role === "lora") return "adapter";
  return item.usability.status === "ready" ||
    (item.inpaintingSupport?.supported && item.inpaintingSupport.inpaintingOnly)
    ? "ready"
    : "unusable";
}

function incompleteKind(architecture: string, role: string): string {
  return role === "unknown"
    ? `${architectureLabel(architecture)} part`
    : describeModelKind(architecture, role);
}

/** Short status of whether a checked file can generate on its own. */
export function usabilityShortLabel(usability: FileUsability): string {
  switch (usability.status) {
    case "ready":
      return `Ready to generate · ${describeModelKind(usability.architecture, "checkpoint")}`;
    case "incomplete":
      return `Can't generate on its own · ${incompleteKind(usability.architecture, usability.role)}`;
    case "family_not_supported":
      return `${architectureLabel(usability.architecture)} · generation not supported yet`;
    case "variant_not_supported":
      return `${architectureLabel(usability.architecture)} variant · not supported yet`;
    case "ambiguous":
      return "Couldn't identify";
    case "unrecognized":
      return "Not supported by DM Studio";
  }
}

/** Full explanation of whether and why a file can generate. */
export function usabilityExplanation(usability: FileUsability): string {
  switch (usability.status) {
    case "ready":
      return `DM Studio recognized this as a complete ${describeModelKind(usability.architecture, "checkpoint")}. Create images with it using the ${architectureLabel(usability.architecture)} default settings.`;
    case "incomplete":
      return `DM Studio recognized this as ${
        usability.role === "unknown"
          ? `part of a ${architectureLabel(usability.architecture)} model`
          : `a ${describeModelKind(usability.architecture, usability.role)}`
      }, but it can't generate on its own. Only complete single-file checkpoints (image model, text encoder, and VAE in one file) can create images in this version.`;
    case "family_not_supported":
      return `This is a ${architectureLabel(usability.architecture)} checkpoint. Creating images with ${architectureLabel(usability.architecture)} isn't supported yet.`;
    case "variant_not_supported":
      return `This is a ${architectureLabel(usability.architecture)} checkpoint variant, such as an inpainting or instruction-editing model. Creating images from text with it isn't supported yet.`;
    case "ambiguous":
      return "DM Studio couldn't identify it confidently, so it can't be used.";
    case "unrecognized":
      return `DM Studio can't use this file. ${unsupportedExplanation(usability.code, usability.reason)}`;
  }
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
    case "ready":
    case "unusable":
      if (
        item.inpaintingSupport?.supported &&
        item.inpaintingSupport.inpaintingOnly
      )
        return `Ready for inpainting only · ${describeModelKind(item.architecture, "inpainting checkpoint")}`;
      return usabilityShortLabel(item.usability);
    case "adapter":
      return item.architecture
        ? `LoRA adapter · ${architectureLabel(item.architecture)} family suggested`
        : "LoRA adapter · family unknown";
  }
}

export function planStatusLabel(
  plan: DependencyPlan | null | undefined,
): string {
  if (plan === undefined) return "Checking files…";
  if (plan === null) return "Couldn't check files";
  switch (plan.status) {
    case "complete":
      return "Ready to generate";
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

export function isInpaintingOnlyCheck(
  check: RemoteFileCompatibility | undefined,
): boolean {
  return (
    check?.usability?.status === "variant_not_supported" &&
    check.inpaintingOnly === true
  );
}

export function remoteStatusLabel(
  check: RemoteFileCompatibility | undefined,
  checking: boolean,
): { tone: "ok" | "warn" | "muted"; text: string } {
  if (!check) {
    return checking
      ? { tone: "muted", text: "Checking compatibility…" }
      : { tone: "muted", text: "Compatibility not checked" };
  }
  if (check.role === "lora" && check.status === "detected") {
    return {
      tone: "muted",
      text: check.architecture
        ? `LoRA · ${architectureLabel(check.architecture)} family suggested; compatibility is not guaranteed.`
        : "LoRA · family unknown; compatibility is not guaranteed.",
    };
  }
  if (check.role === "lora" && check.status === "unsupported") {
    return {
      tone: "warn",
      text: `Not recognized as a LoRA · ${check.reason ?? "The header could not be used."}`,
    };
  }
  if (
    check.usability?.status === "variant_not_supported" &&
    isInpaintingOnlyCheck(check)
  ) {
    return {
      tone: "ok",
      text: `Compatible · inpainting only after download (${describeModelKind(check.usability.architecture, "inpainting checkpoint")}). Use it with a source image and painted mask.`,
    };
  }
  if (check.usability) {
    return check.usability.status === "ready"
      ? {
          tone: "ok",
          text: `Compatible · ready to generate after download (${describeModelKind(check.usability.architecture, "checkpoint")})`,
        }
      : {
          tone: "warn",
          text: remoteProblemLabel(check.usability),
        };
  }
  switch (check.status) {
    case "detected":
    case "unsupported":
    case "ambiguous":
      return {
        tone: "muted",
        text: "Compatibility unknown · Check again.",
      };
    case "unchecked":
      return {
        tone: "muted",
        text: `Compatibility unknown · ${check.reason ?? "The check failed."}`,
      };
  }
}

function remoteProblemLabel(usability: FileUsability): string {
  switch (usability.status) {
    case "incomplete":
      return usabilityShortLabel(usability);
    case "family_not_supported":
      return `Not supported yet · ${architectureLabel(usability.architecture)} generation isn't available.`;
    case "variant_not_supported":
      return `Not supported · ${architectureLabel(usability.architecture)} variant, such as an instruction-editing model.`;
    case "ambiguous":
      return "Not supported · DM Studio couldn't identify it confidently.";
    case "unrecognized":
      return `Not supported · ${unsupportedExplanation(usability.code, usability.reason)}`;
    case "ready":
      return "Compatible";
  }
}
