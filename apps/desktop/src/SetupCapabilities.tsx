import { useEffect, useSyncExternalStore } from "react";
import type { CapabilityId, CapabilityStatus, GenerationModel } from "./core";
import type { SetupCapabilityCache } from "./setupCapabilityCache";

export interface SetupCapability {
  id: CapabilityId;
  label: string;
  status: CapabilityStatus;
  detail?: string;
}

const CAPABILITY_LABELS: Record<CapabilityId, string> = {
  "text-to-image": "Text-to-image",
  "image-to-image": "Image-to-image",
  "reference-editing": "Reference editing",
  inpainting: "Inpainting",
  lora: "LoRA",
  "transparent-output": "Transparent output",
};

export function setupCapabilities(model: GenerationModel): SetupCapability[] {
  if (!model.capabilities) {
    return (
      [
        "text-to-image",
        "image-to-image",
        "reference-editing",
        "inpainting",
        "lora",
      ] as const
    ).map((id) => ({
      id,
      label: CAPABILITY_LABELS[id],
      status: "unverified",
      detail:
        "Capability information is unavailable. Restart or update DM Studio and check again.",
    }));
  }
  return model.capabilities.map(({ id, status, reason }) => ({
    id,
    label: CAPABILITY_LABELS[id],
    status,
    detail: reason ?? undefined,
  }));
}

const STATUS_LABELS: Record<CapabilityStatus, string> = {
  available: "Available",
  unavailable: "Unavailable",
  "needs-setup": "Needs setup",
  unverified: "Not verified",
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
                      : item.status === "unverified"
                        ? "?"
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
}: {
  model: GenerationModel | undefined;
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

  return <CapabilityList capabilities={setupCapabilities(model)} />;
}

export function useCachedSetupModel(
  modelId: string,
  cache: SetupCapabilityCache,
  enabled = true,
): {
  model: GenerationModel | undefined;
  loading: boolean;
  error: string | undefined;
  hasResponse: boolean;
} {
  const snapshot = useSyncExternalStore(cache.subscribe, cache.getSnapshot);

  useEffect(() => {
    if (!enabled) return;
    void cache.load();
  }, [cache, enabled, modelId, snapshot.revision]);

  return {
    model: snapshot.response?.models.find((item) => item.id === modelId),
    loading: enabled && !snapshot.response && !snapshot.error,
    error: snapshot.error,
    hasResponse: Boolean(snapshot.response),
  };
}

export function CachedSetupCapabilities({
  modelId,
  cache,
  enabled = true,
}: {
  modelId: string;
  cache: SetupCapabilityCache;
  enabled?: boolean;
}) {
  const { model, loading, error, hasResponse } = useCachedSetupModel(
    modelId,
    cache,
    enabled,
  );

  if (error) {
    return (
      <section aria-label="Capabilities" className="setup-capabilities">
        <h3>Capabilities</h3>
        <p className="dependency-error" role="alert">
          Could not load setup capabilities: {error}
        </p>
        <button
          className="button-secondary"
          type="button"
          onClick={() => void cache.load()}
        >
          Retry capabilities
        </button>
      </section>
    );
  }

  if (!hasResponse || !model) {
    return (
      <section aria-label="Capabilities" className="setup-capabilities">
        <h3>Capabilities</h3>
        <p className="muted-copy" role="status">
          {loading || !hasResponse
            ? "Loading capabilities…"
            : "No capability data is available for this setup."}
        </p>
      </section>
    );
  }

  return <SetupCapabilities model={model} />;
}
