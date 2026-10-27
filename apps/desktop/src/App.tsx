import { useCallback, useEffect, useState } from "react";
import {
  CoreRequestError,
  getCapabilities,
  getCoreStatus,
  type CoreCapabilities,
  type CoreStatus,
} from "./core";

const sections = [
  { id: "models", label: "Models" },
  { id: "generation", label: "Generate" },
  { id: "settings", label: "Settings" },
] as const;

type SectionId = (typeof sections)[number]["id"];

export default function App() {
  const [activeSection, setActiveSection] = useState<SectionId>("models");
  const [coreStatus, setCoreStatus] = useState<CoreStatus | null>(null);
  const [coreCapabilities, setCoreCapabilities] =
    useState<CoreCapabilities | null>(null);
  const [requestError, setRequestError] = useState<CoreRequestError | null>(
    null,
  );
  const [isLoading, setIsLoading] = useState(true);

  const requestCore = useCallback(
    () => Promise.all([getCoreStatus(), getCapabilities()]),
    [],
  );

  useEffect(() => {
    let active = true;

    void requestCore()
      .then(([status, capabilities]) => {
        if (active) {
          setCoreStatus(status);
          setCoreCapabilities(capabilities);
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
                    .then(([status, capabilities]) => {
                      setCoreStatus(status);
                      setCoreCapabilities(capabilities);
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
            {activeSection === "models" &&
              "Model discovery and local imports will be available in a later milestone."}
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
        </section>
      </main>
    </div>
  );
}
