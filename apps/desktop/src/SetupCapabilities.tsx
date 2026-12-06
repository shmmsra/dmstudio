import { useEffect, useSyncExternalStore } from "react";
import type { CapabilityId, CapabilityStatus, GenerationModel } from "./core";
import type { SetupCapabilityCache } from "./setupCapabilityCache";

export interface SetupCapability {
  id: CapabilityId;
  label: string;
  status: CapabilityStatus;
  detail?: string;
  deviceDetail?: string;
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
      status: "unknown",
      detail:
        "Capability information is unavailable. Restart or update DM Studio and check again.",
    }));
  }
  return model.capabilities.map(({ id, status, reason, deviceReason }) => ({
    id,
    label: CAPABILITY_LABELS[id],
    status,
    detail: reason ?? undefined,
    deviceDetail: deviceReason,
  }));
}

const STATUS_LABELS: Record<CapabilityStatus, string> = {
  supported: "Supported",
  unsupported: "Not supported",
  unknown: "Unknown",
};

const STATUS_MARKERS: Record<CapabilityStatus, string> = {
  supported: "✓",
  unsupported: "×",
  unknown: "?",
};

function CapabilityList({ capabilities }: { capabilities: SetupCapability[] }) {
  return (
    <section aria-label="Capabilities" className="setup-capabilities">
      <h3>Capabilities</h3>
      <p className="muted-copy setup-capabilities-note">
        What this setup's files support, known before you download them.
        Download and device readiness are shown separately.
      </p>
      <table aria-label="Setup capabilities">
        <thead>
          <tr>
            <th scope="col">Capability</th>
            <th scope="col">Supported</th>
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
                  {STATUS_MARKERS[item.status]}
                </span>
                <span className="setup-capability-label">{item.label}</span>
                {item.detail && (
                  <span className="setup-capability-detail">{item.detail}</span>
                )}
                {item.deviceDetail && (
                  <span className="setup-capability-detail setup-capability-device">
                    Not available on this device: {item.deviceDetail}
                  </span>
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
