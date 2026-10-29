import { useCallback, useEffect, useState } from "react";
import {
  CoreRequestError,
  getCapabilities,
  getCoreStatus,
  getHardwareFit,
  type CoreCapabilities,
  type CoreStatus,
  type HardwareFitResponse,
} from "./core";

const sections = [
  { id: "models", label: "Models" },
  { id: "generation", label: "Generate" },
  { id: "settings", label: "Settings" },
] as const;

type SectionId = (typeof sections)[number]["id"];

function formatMemory(bytes: number | null): string {
  return bytes === null
    ? "Unavailable"
    : `${(bytes / 1024 ** 3).toFixed(1)} GiB`;
}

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

export default function App() {
  const [activeSection, setActiveSection] = useState<SectionId>("models");
  const [coreStatus, setCoreStatus] = useState<CoreStatus | null>(null);
  const [coreCapabilities, setCoreCapabilities] =
    useState<CoreCapabilities | null>(null);
  const [hardwareFit, setHardwareFit] = useState<HardwareFitResponse | null>(
    null,
  );
  const [requestError, setRequestError] = useState<CoreRequestError | null>(
    null,
  );
  const [isLoading, setIsLoading] = useState(true);

  const requestCore = useCallback(
    () => Promise.all([getCoreStatus(), getCapabilities(), getHardwareFit()]),
    [],
  );

  useEffect(() => {
    let active = true;

    void requestCore()
      .then(([status, capabilities, fit]) => {
        if (active) {
          setCoreStatus(status);
          setCoreCapabilities(capabilities);
          setHardwareFit(fit);
          setRequestError(null);
        }
      })
      .catch((error: unknown) => {
        if (active) {
          setRequestError(
            error instanceof CoreRequestError
              ? error
              : new CoreRequestError(
                  "CORE_UNAVAILABLE",
                  "The desktop core could not be reached.",
                  true,
                  "Retry the connection. If it continues, restart DM Studio.",
                ),
          );
        }
      })
      .finally(() => {
        if (active) {
          setIsLoading(false);
        }
      });

    return () => {
      active = false;
    };
  }, [requestCore]);

  const activeLabel =
    sections.find((section) => section.id === activeSection)?.label ?? "Models";

  return (
    <div className="app-shell">
      <aside className="sidebar" aria-label="Main navigation">
        <div className="brand">
          <span className="brand-mark" aria-hidden="true">
            D
          </span>
          <span>DM Studio</span>
        </div>
        <nav>
          {sections.map((section) => (
            <button
              aria-current={activeSection === section.id ? "page" : undefined}
              key={section.id}
              onClick={() => setActiveSection(section.id)}
              type="button"
            >
              {section.label}
            </button>
          ))}
        </nav>
        <p className="sidebar-caption">Local image generation</p>
      </aside>

      <main className="main-content">
        <header className="page-header">
          <p className="eyebrow">Workspace</p>
          <h1>DM Studio</h1>
        </header>

        {requestError && (
          <section
            aria-label="Core connection error"
            className="error-banner"
            role="alert"
          >
            <div>
              <strong>{requestError.message}</strong>
              <p>{requestError.action}</p>
            </div>
            {requestError.recoverable && (
              <button
                disabled={isLoading}
                onClick={() => {
                  setIsLoading(true);
                  setRequestError(null);
                  void requestCore()
                    .then(([status, capabilities, fit]) => {
                      setCoreStatus(status);
                      setCoreCapabilities(capabilities);
                      setHardwareFit(fit);
                    })
                    .catch((error: unknown) => {
                      setRequestError(
                        error instanceof CoreRequestError
                          ? error
                          : new CoreRequestError(
                              "CORE_UNAVAILABLE",
                              "The desktop core could not be reached.",
                              true,
                              "Retry the connection. If it continues, restart DM Studio.",
                            ),
                      );
                    })
                    .finally(() => setIsLoading(false));
                }}
                type="button"
              >
                {isLoading ? "Connecting…" : "Retry connection"}
              </button>
            )}
          </section>
        )}

        {coreStatus?.worker.state === "unavailable" && (
          <section className="status-banner" role="status">
            <span className="status-dot" aria-hidden="true" />
            <div>
              <strong>Generation is unavailable</strong>
              <p>{coreStatus.worker.message}</p>
              <p>{coreStatus.worker.recovery}</p>
            </div>
          </section>
        )}

        <section aria-labelledby="section-title" className="content-panel">
          <p className="eyebrow">{activeLabel}</p>
          <h2 id="section-title">{activeLabel}</h2>
          <p className="welcome-copy">
            {activeSection === "generation" &&
              "Image generation will be available when the inference worker is ready."}
            {activeSection === "settings" &&
              "Application settings will be available in a later milestone."}
          </p>
          <div className="connection-details">
            <span>
              Core:{" "}
              {isLoading
                ? "connecting"
                : requestError
                  ? "unavailable"
                  : (coreStatus?.core.state ?? "unknown")}
            </span>
            {coreCapabilities && (
              <span>
                Core capabilities: {coreCapabilities.capabilities.join(", ")}
              </span>
            )}
          </div>
          {activeSection === "models" && (
            <section
              aria-labelledby="dependency-planning-title"
              className="dependency-planning"
            >
              <p className="eyebrow">Model setup</p>
              <h3 id="dependency-planning-title">Review model dependencies</h3>
              <p>
                Required components will be shown here for review before any
                download. Model import and detection are part of DMS-013.
              </p>
            </section>
          )}
          {activeSection === "models" && hardwareFit && (
            <section
              aria-labelledby="hardware-fit-title"
              className="hardware-fit"
            >
              <p className="eyebrow">Hardware fit</p>
              <h3 id="hardware-fit-title">Device and memory estimate</h3>
              <p>
                Reference check: {hardwareFit.reference.recipeId} at{" "}
                {hardwareFit.reference.width} × {hardwareFit.reference.height};
                quantization{" "}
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
              <p>
                <strong>Fit:</strong> {fitStatusLabel(hardwareFit.fit.status)}
              </p>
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
              <dl className="hardware-details">
                <div>
                  <dt>GPU</dt>
                  <dd>
                    {hardwareFit.hardware.snapshot.gpu?.vendor ?? "Unknown"}
                    {hardwareFit.hardware.snapshot.gpu?.model
                      ? ` — ${hardwareFit.hardware.snapshot.gpu.model}`
                      : ""}
                  </dd>
                </div>
                <div>
                  <dt>GPU memory type</dt>
                  <dd>
                    {hardwareFit.hardware.snapshot.gpu?.kind === "unified"
                      ? "Unified memory (shared with system)"
                      : hardwareFit.hardware.snapshot.gpu?.kind ===
                          "discrete_vram"
                        ? "Discrete VRAM"
                        : "Unknown"}
                  </dd>
                </div>
                <div>
                  <dt>GPU working-set limit</dt>
                  <dd>
                    {formatMemory(
                      hardwareFit.hardware.snapshot.gpu?.workingSetLimitBytes ??
                        null,
                    )}
                  </dd>
                </div>
                <div>
                  <dt>Available GPU memory</dt>
                  <dd>
                    {formatMemory(
                      hardwareFit.hardware.snapshot.gpu?.availableBytes ?? null,
                    )}
                  </dd>
                </div>
                <div>
                  <dt>System memory in use (OS and other apps)</dt>
                  <dd>
                    {formatMemory(
                      hardwareFit.hardware.snapshot.systemUsedBytes,
                    )}
                  </dd>
                </div>
                <div>
                  <dt>System memory available</dt>
                  <dd>
                    {formatMemory(
                      hardwareFit.hardware.snapshot.systemAvailableBytes,
                    )}
                  </dd>
                </div>
                <div>
                  <dt>System memory total</dt>
                  <dd>
                    {formatMemory(
                      hardwareFit.hardware.snapshot.systemTotalBytes,
                    )}
                  </dd>
                </div>
              </dl>
              {hardwareFit.hardware.warnings.map((warning) => (
                <p className="hardware-warning" key={warning}>
                  {warning}
                </p>
              ))}
            </section>
          )}
        </section>
      </main>
    </div>
  );
}
