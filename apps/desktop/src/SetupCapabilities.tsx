import { useEffect, useState } from "react";
import { getGenerationOptions, type GenerationModel } from "./core";
import { errorMessage, supportsLoraArchitecture } from "./modelLabels";

export type CapabilityStatus = "available" | "unavailable" | "needs-setup";

export interface SetupCapability {
  id:
    | "text-to-image"
    | "image-to-image"
    | "reference-editing"
    | "inpainting"
    | "lora"
    | "transparent-output";
  label: string;
  status: CapabilityStatus;
  detail?: string;
}

const TRANSPARENT_OUTPUT_RECIPES = new Set([
  "qwen-image-2-1",
  "qwen-image-2-1-turbo",
]);

function setupStatus(model: GenerationModel): CapabilityStatus {
  if (model.readiness === "ready") return "available";
  return model.readiness === "needs_files" ? "needs-setup" : "unavailable";
}

function readinessDetail(model: GenerationModel): string {
  if (model.readiness === "needs_files")
    return "Complete the required downloads or imports to use this capability.";
  return model.message ?? "This capability is not available for this setup.";
}

function capability(
  model: GenerationModel,
  id: SetupCapability["id"],
  label: string,
  supported: boolean,
  detail?: string,
  status?: CapabilityStatus,
): SetupCapability {
  const resolvedStatus =
    status ?? (supported ? setupStatus(model) : "unavailable");
  return {
    id,
    label,
    status: resolvedStatus,
    detail:
      detail ??
      (resolvedStatus === "needs-setup" ? readinessDetail(model) : undefined),
  };
}

export function setupCapabilities(
  model: GenerationModel,
  recipeId?: string,
): SetupCapability[] {
  const loraSupported = supportsLoraArchitecture(model.architecture);
  const customSetup = model.id.startsWith("custom:");
  const hasConfiguredCustomLoras = (model.defaultLoras?.length ?? 0) > 0;
  const imageToImageDetail = model.referenceImage
    ? "This setup uses reference editing instead of image-to-image."
    : model.inpaintingOnly
      ? "This checkpoint requires inpainting with a painted mask."
      : (model.imageToImageSupport.reason ?? undefined);
  const rows: SetupCapability[] = [
    capability(
      model,
      "text-to-image",
      "Text-to-image",
      !model.referenceImage && !model.inpaintingOnly,
      model.referenceImage
        ? "This setup requires a reference image."
        : model.inpaintingOnly
          ? "This checkpoint requires a source image and painted mask."
          : undefined,
    ),
    capability(
      model,
      "image-to-image",
      "Image-to-image",
      model.imageToImageSupport.supported,
      imageToImageDetail,
    ),
    capability(
      model,
      "reference-editing",
      "Reference editing",
      model.referenceImage === true,
      model.referenceImage
        ? undefined
        : "This setup does not support reference-image editing.",
    ),
    capability(
      model,
      "inpainting",
      "Inpainting",
      model.inpaintingSupport?.supported === true,
      model.readiness === "needs_files"
        ? undefined
        : (model.inpaintingSupport?.reason ?? undefined),
      model.readiness === "needs_files" ? "needs-setup" : undefined,
    ),
    capability(
      model,
      "lora",
      "LoRA",
      loraSupported && (!customSetup || hasConfiguredCustomLoras),
      !loraSupported
        ? "LoRA adapters are not yet supported for this model family."
        : customSetup && !hasConfiguredCustomLoras
          ? "No adapter is configured in this saved setup."
          : "Compatible adapters only; unknown compatibility may require confirmation.",
      customSetup && loraSupported && !hasConfiguredCustomLoras
        ? "needs-setup"
        : undefined,
    ),
  ];

  if (recipeId && TRANSPARENT_OUTPUT_RECIPES.has(recipeId)) {
    rows.push(
      capability(
        model,
        "transparent-output",
        "Transparent output",
        true,
        "Ask for a transparent background in the prompt.",
      ),
    );
  }

  return rows;
}

const STATUS_LABELS: Record<CapabilityStatus, string> = {
  available: "Available",
  unavailable: "Unavailable",
  "needs-setup": "Needs setup",
};

function CapabilityList({ capabilities }: { capabilities: SetupCapability[] }) {
  return (
    <section aria-label="Capabilities" className="setup-capabilities">
      <h3>Capabilities</h3>
      <table aria-label="Setup capabilities">
        <thead>
          <tr>
            <th scope="col">Capability</th>
            <th scope="col">Status</th>
          </tr>
        </thead>
        <tbody>
          {capabilities.map((item) => (
            <tr
              className={`setup-capability setup-capability-${item.status}`}
              key={item.id}
            >
              <th scope="row">
                <span aria-hidden="true" className="setup-capability-marker">
                  {item.status === "available"
                    ? "✓"
                    : item.status === "needs-setup"
                      ? "!"
                      : "×"}
                </span>
                <span className="setup-capability-label">{item.label}</span>
                {item.detail && (
                  <span className="setup-capability-detail">{item.detail}</span>
                )}
              </th>
              <td className="setup-capability-status">
                {STATUS_LABELS[item.status]}
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </section>
  );
}

export function SetupCapabilities({
  model,
  recipeId,
}: {
  model: GenerationModel | undefined;
  recipeId?: string;
}) {
  if (!model) {
    return (
      <section aria-label="Capabilities" className="setup-capabilities">
        <h3>Capabilities</h3>
        <p className="muted-copy" role="status">
          Capabilities are unavailable until setup status loads.
        </p>
      </section>
    );
  }

  return <CapabilityList capabilities={setupCapabilities(model, recipeId)} />;
}

export function RecipeSetupCapabilities({ recipeId }: { recipeId: string }) {
  const [result, setResult] = useState<{
    recipeId: string;
    model?: GenerationModel;
    error?: string;
  }>();

  useEffect(() => {
    let active = true;
    void getGenerationOptions()
      .then(({ models }) => {
        if (active)
          setResult({
            recipeId,
            model: models.find((item) => item.id === `setup:${recipeId}`),
          });
      })
      .catch((failure: unknown) => {
        if (active) setResult({ recipeId, error: errorMessage(failure) });
      });
    return () => {
      active = false;
    };
  }, [recipeId]);

  const currentResult = result?.recipeId === recipeId ? result : undefined;
  if (!currentResult) {
    return (
      <section aria-label="Capabilities" className="setup-capabilities">
        <h3>Capabilities</h3>
        <p className="muted-copy" role="status">
          Loading capabilities…
        </p>
      </section>
    );
  }

  if (currentResult.error) {
    return (
      <section aria-label="Capabilities" className="setup-capabilities">
        <h3>Capabilities</h3>
        <p className="dependency-error" role="alert">
          Could not load setup capabilities: {currentResult.error}
        </p>
      </section>
    );
  }

  if (!currentResult.model) {
    return (
      <section aria-label="Capabilities" className="setup-capabilities">
        <h3>Capabilities</h3>
        <p className="muted-copy" role="status">
          No capability data is available for this setup.
        </p>
      </section>
    );
  }

  return <SetupCapabilities model={currentResult.model} recipeId={recipeId} />;
}
