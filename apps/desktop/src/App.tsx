import { useCallback, useEffect, useRef, useState } from "react";
import {
  CoreRequestError,
  getCapabilities,
  getCoreStatus,
  getHardwareFit,
  getHuggingFaceCredentialStatus,
  storeHuggingFaceCredential,
  removeHuggingFaceCredential,
  type CoreCapabilities,
  type CoreStatus,
  type HardwareReport,
  type HardwareFitResponse,
} from "./core";
import ModelSetup from "./ModelSetup";

const sections = [
  { id: "models", label: "Models" },
  { id: "generation", label: "Create" },
  { id: "settings", label: "Settings" },
] as const;

type SectionId = (typeof sections)[number]["id"];

function SectionIcon({ section }: { section: SectionId }) {
  return (
    <svg
      aria-hidden="true"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.6"
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      {section === "generation" && (
        <path d="m12 3 2.4 6.6L21 12l-6.6 2.4L12 21l-2.4-6.6L3 12l6.6-2.4L12 3Z" />
      )}
      {section === "models" && (
        <>
          <path d="m12 3 9 5-9 5-9-5 9-5Z" />
          <path d="m3 12 9 5 9-5M3 16l9 5 9-5" />
        </>
      )}
      {section === "settings" && (
        <>
          <path d="M3 6h4m4 0h10M3 12h10m4 0h4M3 18h4m4 0h10" />
          <circle cx="9" cy="6" r="2" />
          <circle cx="15" cy="12" r="2" />
          <circle cx="9" cy="18" r="2" />
        </>
      )}
    </svg>
  );
}

function GenerationSetup({ worker }: { worker: CoreStatus["worker"] }) {
  return (
    <details className="setup-details">
      <summary>
        Generation setup details
        <span className="runtime-state">
          {worker.state === "unavailable" ? "Not configured" : "Configured"}
        </span>
      </summary>
      {worker.state === "unavailable" ? (
        <div>
          <p>
            Generation needs a local runtime. Model review and downloads are
            still available.
          </p>
          <p>{worker.message}</p>
          <p>{worker.recovery}</p>
          <p>
            Guided runtime installation is not available in this version.
            Runtime configuration alone does not enable the Create screen yet.
          </p>
        </div>
      ) : (
        <p>
          The local generation runtime is configured. Image creation is not
          implemented in this version yet.
        </p>
      )}
    </details>
  );
}

function formatMemory(bytes: number | null): string {
  return bytes === null
    ? "Unavailable"
    : `${(bytes / 1024 ** 3).toFixed(1)} GiB`;
}

function DeviceProfile({ hardware }: { hardware: HardwareReport }) {
  return (
    <section aria-labelledby="device-profile-title" className="device-profile">
      <h2 id="device-profile-title">Device profile</h2>
      <p className="device-name">
        {hardware.snapshot.gpu?.model ?? "GPU not identified"}
      </p>
      <p className="device-memory">
        {formatMemory(hardware.snapshot.systemTotalBytes)} system memory
      </p>
      <details className="device-details">
        <summary>Hardware details</summary>
        <dl className="hardware-details">
          <div>
            <dt>GPU</dt>
            <dd>
              {hardware.snapshot.gpu?.vendor ?? "Unknown"}
              {hardware.snapshot.gpu?.model
                ? ` — ${hardware.snapshot.gpu.model}`
                : ""}
            </dd>
          </div>
          <div>
            <dt>GPU memory type</dt>
            <dd>
              {hardware.snapshot.gpu?.kind === "unified"
                ? "Unified memory (shared with system)"
                : hardware.snapshot.gpu?.kind === "discrete_vram"
                  ? "Discrete VRAM"
                  : "Unknown"}
            </dd>
          </div>
          <div>
            <dt>GPU working-set limit</dt>
            <dd>
              {formatMemory(
                hardware.snapshot.gpu?.workingSetLimitBytes ?? null,
              )}
            </dd>
          </div>
          <div>
            <dt>Available GPU memory</dt>
            <dd>
              {formatMemory(hardware.snapshot.gpu?.availableBytes ?? null)}
            </dd>
          </div>
          <div>
            <dt>System memory in use (OS and other apps)</dt>
            <dd>{formatMemory(hardware.snapshot.systemUsedBytes)}</dd>
          </div>
          <div>
            <dt>System memory available</dt>
            <dd>{formatMemory(hardware.snapshot.systemAvailableBytes)}</dd>
          </div>
          <div>
            <dt>System memory total</dt>
            <dd>{formatMemory(hardware.snapshot.systemTotalBytes)}</dd>
          </div>
        </dl>
        {hardware.warnings.map((warning) => (
          <p className="hardware-warning" key={warning}>
            {warning}
          </p>
        ))}
      </details>
    </section>
  );
}

function CatalogAccess({
  onCredentialChange,
}: {
  onCredentialChange: (available: boolean) => void;
}) {
  const [available, setAvailable] = useState<boolean | null>(null);
  const [token, setToken] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [attempt, setAttempt] = useState(0);
  const statusRequest = useRef(0);

  useEffect(() => {
    let active = true;
    const request = ++statusRequest.current;
    void getHuggingFaceCredentialStatus()
      .then((status) => {
        if (active && request === statusRequest.current) {
          setAvailable(status.available);
          onCredentialChange(status.available);
        }
      })
      .catch((failure: unknown) => {
        if (active && request === statusRequest.current)
          setError(
            failure instanceof Error
              ? failure.message
              : "Could not read catalog access status.",
          );
      });
    return () => {
      active = false;
    };
  }, [onCredentialChange, attempt]);

  const updateAccess = async (remove: boolean) => {
    statusRequest.current += 1;
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      if (remove) {
        await removeHuggingFaceCredential();
      } else {
        await storeHuggingFaceCredential(token.trim());
      }
      setToken("");
      setAvailable(!remove);
      onCredentialChange(!remove);
      setNotice(
        remove
          ? "Hugging Face access was removed from this device."
          : "Hugging Face access was saved to the device credential store.",
      );
    } catch (failure: unknown) {
      setError(
        failure instanceof Error
          ? failure.message
          : "Could not update catalog access.",
      );
    } finally {
      setBusy(false);
    }
  };

  return (
    <section className="settings-card" aria-labelledby="catalog-access-title">
      <h2 id="catalog-access-title">Connected catalogs</h2>
      <h3>Hugging Face</h3>
      <p>
        Public search does not need a token. For gated downloads, use a token
        from an account approved for the model. Tokens stay in this device's
        credential store and are never displayed.
      </p>
      <p>
        {available === null
          ? error
            ? "Saved access status unavailable"
            : "Checking saved access…"
          : available
            ? "Token saved on this device"
            : "No token saved"}
      </p>
      <form
        className="catalog-credential"
        onSubmit={(event) => {
          event.preventDefault();
          if (!busy && token.trim()) void updateAccess(false);
        }}
      >
        <label htmlFor="hugging-face-token">
          Hugging Face access token for approved gated downloads
        </label>
        <input
          id="hugging-face-token"
          type="password"
          autoComplete="new-password"
          autoCorrect="off"
          autoCapitalize="off"
          spellCheck={false}
          value={token}
          disabled={busy}
          onChange={(event) => setToken(event.target.value)}
        />
        <button
          className="button-secondary"
          type="submit"
          disabled={busy || !token.trim()}
        >
          Save token securely
        </button>
      </form>
      {available && (
        <button
          className="button-secondary"
          type="button"
          disabled={busy}
          onClick={() => void updateAccess(true)}
        >
          Remove token
        </button>
      )}
      {busy && <p role="status">Updating catalog access…</p>}
      {notice && <p role="status">{notice}</p>}
      {error && (
        <div>
          <p role="alert" className="dependency-error">
            {error}
          </p>
          {available === null && (
            <button
              type="button"
              className="button-secondary"
              disabled={busy}
              onClick={() => {
                setError(null);
                setAttempt((value) => value + 1);
              }}
            >
              Retry access status
            </button>
          )}
        </div>
      )}
    </section>
  );
}

export default function App() {
  const mainRef = useRef<HTMLElement>(null);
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
  const [catalogCredentialAvailable, setCatalogCredentialAvailable] = useState<
    boolean | null
  >(null);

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
      <a className="skip-link" href="#main-content">
        Skip to content
      </a>
      <aside className="sidebar" aria-label="Workspace">
        <div className="brand">
          <span className="brand-mark" aria-hidden="true">
            <span />
          </span>
          <span>DM Studio</span>
        </div>
        <nav aria-label="Main navigation">
          {sections.map((section) => (
            <button
              aria-current={activeSection === section.id ? "page" : undefined}
              key={section.id}
              className={section.id === "settings" ? "nav-settings" : undefined}
              onClick={() => setActiveSection(section.id)}
              type="button"
            >
              <SectionIcon section={section.id} />
              <span>{section.label}</span>
            </button>
          ))}
        </nav>
        <p className="sidebar-caption">
          <span className="local-mark" aria-hidden="true" /> Local workspace
        </p>
      </aside>

      <main
        className="main-content"
        id="main-content"
        ref={mainRef}
        tabIndex={-1}
      >
        <header className="page-header">
          <div>
            <h1>{activeLabel}</h1>
            <p>
              {activeSection === "models" &&
                "A good image starts with the right model."}
              {activeSection === "generation" && "A space for your next idea."}
              {activeSection === "settings" &&
                "Your workspace and what powers it."}
            </p>
          </div>
          <span className="workspace-label">Local image studio</span>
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

        <section
          hidden={activeSection !== "models"}
          aria-label="Model workspace"
        >
          {isLoading && (
            <p className="loading-state" role="status">
              Connecting to your workspace…
            </p>
          )}
          {coreStatus && !requestError && (
            <ModelSetup
              hardwareFit={hardwareFit}
              catalogCredentialAvailable={catalogCredentialAvailable}
              onOpenSettings={() => {
                setActiveSection("settings");
                mainRef.current?.focus();
              }}
            />
          )}
          {coreStatus && !requestError && (
            <GenerationSetup worker={coreStatus.worker} />
          )}
        </section>

        {activeSection === "generation" && (
          <section className="create-workspace" aria-labelledby="create-title">
            <div className="create-art" aria-hidden="true">
              <div className="art-frame">
                <SectionIcon section="generation" />
              </div>
              <span className="art-orbit" />
            </div>
            <p className="eyebrow">Imagine what comes next</p>
            <h2 id="create-title">Every image starts with an idea.</h2>
            <p className="empty-copy">
              Image creation isn't available in this version yet. In the
              meantime, get to know the models and review the files they need.
            </p>
            <button
              className="button-primary"
              onClick={() => {
                setActiveSection("models");
                mainRef.current?.focus();
              }}
              type="button"
            >
              Explore models <span aria-hidden="true">→</span>
            </button>
            {coreStatus && !requestError && (
              <GenerationSetup worker={coreStatus.worker} />
            )}
          </section>
        )}

        {activeSection === "settings" && (
          <section
            className="settings-workspace"
            aria-labelledby="workspace-title"
          >
            <div className="settings-card">
              <p className="eyebrow">Appearance</p>
              <h2 id="workspace-title">At home on your desktop.</h2>
              <p>
                DM Studio follows your system's light or dark appearance. Model
                files stay on your device; downloading them requires your
                confirmation.
              </p>
              <p className="muted-copy">
                Additional workspace preferences are not available in this
                version.
              </p>
            </div>
            {coreStatus && !requestError && (
              <CatalogAccess
                onCredentialChange={setCatalogCredentialAvailable}
              />
            )}
            {hardwareFit && !requestError && (
              <DeviceProfile hardware={hardwareFit.hardware} />
            )}
            {coreStatus && !requestError && (
              <GenerationSetup worker={coreStatus.worker} />
            )}
            <details className="diagnostics">
              <summary>Advanced diagnostics</summary>
              <div className="connection-details">
                <span>
                  Core:{" "}
                  {isLoading
                    ? "connecting"
                    : requestError
                      ? "unavailable"
                      : (coreStatus?.core.state ?? "unknown")}
                </span>
                {coreStatus && !requestError && (
                  <span>Generation runtime: {coreStatus.worker.state}</span>
                )}
                {coreCapabilities && !requestError && (
                  <span>
                    Core capabilities:{" "}
                    {coreCapabilities.capabilities.join(", ")}
                  </span>
                )}
              </div>
            </details>
          </section>
        )}
      </main>
    </div>
  );
}
