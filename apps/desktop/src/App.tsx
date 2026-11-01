import { useCallback, useEffect, useRef, useState } from "react";
import {
  CoreRequestError,
  getCapabilities,
  getCoreStatus,
  getHardwareFit,
  getHuggingFaceCredentialStatus,
  storeHuggingFaceCredential,
  removeHuggingFaceCredential,
  getUserSettings,
  setUserSettings,
  type ColorScheme,
  type CoreCapabilities,
  type CoreStatus,
  type HardwareReport,
  type HardwareFitResponse,
} from "./core";
import Create, { type CreateRerun } from "./Create";
import {
  applyColorScheme,
  readCachedColorScheme,
  usesOverlayTitleBar,
} from "./desktopWindow";
import Gallery from "./Gallery";
import ModelSetup from "./ModelSetup";

const sections = [
  { id: "models", label: "Models" },
  { id: "generation", label: "Create" },
  { id: "gallery", label: "Gallery" },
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
      {section === "gallery" && (
        <>
          <rect x="3" y="4" width="18" height="16" rx="2" />
          <circle cx="9" cy="10" r="1.6" />
          <path d="m3 17 5-5 4 4 3-3 6 6" />
        </>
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

function GenerationRuntime({ worker }: { worker: CoreStatus["worker"] }) {
  return (
    <div className="runtime-diagnostics">
      <h3>
        Generation runtime{" "}
        <span className="runtime-state">
          {worker.state === "unavailable" ? "Not configured" : "Configured"}
        </span>
      </h3>
      <p>
        DM Studio creates images with a separate local runtime (the inference
        worker and its native bridge). It is not needed to browse, download, or
        import models.
      </p>
      {worker.state === "unavailable" ? (
        <>
          <p>{worker.message}</p>
          <p>{worker.recovery}</p>
        </>
      ) : (
        <p>The runtime is configured. Create images from the Create page.</p>
      )}
    </div>
  );
}

function formatMemory(bytes: number | null): string {
  return bytes === null
    ? "Unavailable"
    : `${(bytes / 1024 ** 3).toFixed(1)} GiB`;
}

function DeviceProfile({ hardware }: { hardware: HardwareReport }) {
  return (
    <section
      aria-labelledby="device-profile-title"
      className="settings-card device-profile"
    >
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

const colorSchemeOptions: { value: ColorScheme; label: string }[] = [
  { value: "system", label: "System" },
  { value: "light", label: "Light" },
  { value: "dark", label: "Dark" },
];

function Appearance({
  colorScheme,
  saving,
  error,
  onChange,
}: {
  colorScheme: ColorScheme;
  saving: boolean;
  error: string | null;
  onChange: (scheme: ColorScheme) => void;
}) {
  return (
    <section className="settings-card" aria-labelledby="appearance-title">
      <h2 id="appearance-title">Appearance</h2>
      <div className="settings-row">
        <div>
          <span className="settings-label" id="theme-label">
            Theme
          </span>
          <p className="muted-copy">
            System follows your device's light or dark appearance.
          </p>
        </div>
        <div
          aria-labelledby="theme-label"
          className="segmented-control"
          role="radiogroup"
        >
          {colorSchemeOptions.map((option) => (
            <label key={option.value}>
              <input
                checked={colorScheme === option.value}
                disabled={saving}
                name="color-scheme"
                onChange={() => onChange(option.value)}
                type="radio"
                value={option.value}
              />
              <span>{option.label}</span>
            </label>
          ))}
        </div>
      </div>
      {error && (
        <p className="dependency-error" role="alert">
          {error}
        </p>
      )}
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
  const [createModelId, setCreateModelId] = useState<string | null>(null);
  const [createRerun, setCreateRerun] = useState<CreateRerun | null>(null);
  const [colorScheme, setColorScheme] = useState<ColorScheme>(
    readCachedColorScheme,
  );
  const [savingColorScheme, setSavingColorScheme] = useState(false);
  const [appearanceError, setAppearanceError] = useState<string | null>(null);
  const colorSchemeChosen = useRef(false);
  const [overlayTitleBar] = useState(usesOverlayTitleBar);

  useEffect(() => {
    applyColorScheme(colorScheme);
  }, [colorScheme]);

  const changeColorScheme = async (next: ColorScheme) => {
    const previous = colorScheme;
    colorSchemeChosen.current = true;
    setColorScheme(next);
    setAppearanceError(null);
    setSavingColorScheme(true);
    try {
      const settings = await getUserSettings();
      await setUserSettings({ ...settings, colorScheme: next });
    } catch {
      setColorScheme(previous);
      setAppearanceError("Appearance could not be saved. Try again.");
    } finally {
      setSavingColorScheme(false);
    }
  };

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

  useEffect(() => {
    let active = true;
    void getUserSettings()
      .then((settings) => {
        if (active && !colorSchemeChosen.current) {
          setColorScheme(settings.colorScheme);
        }
      })
      .catch(() => {
        if (active && !colorSchemeChosen.current) {
          setAppearanceError(
            "Your saved appearance could not be read. DM Studio is using the last theme applied on this device.",
          );
        }
      });
    return () => {
      active = false;
    };
  }, []);

  const activeLabel =
    sections.find((section) => section.id === activeSection)?.label ?? "Models";

  return (
    <div
      className="app-shell"
      data-title-bar={overlayTitleBar ? "overlay" : undefined}
    >
      {overlayTitleBar && (
        <div
          aria-hidden="true"
          className="window-title-bar"
          data-tauri-drag-region
          data-testid="window-title-bar"
        >
          <span data-tauri-drag-region>DM Studio</span>
        </div>
      )}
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
        <h1 className="visually-hidden">{activeLabel}</h1>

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
              onCreate={(modelId) => {
                setCreateModelId(modelId);
                setActiveSection("generation");
                mainRef.current?.focus();
              }}
            />
          )}
        </section>

        <section
          hidden={activeSection !== "generation"}
          aria-label="Create workspace"
        >
          {coreStatus && !requestError && (
            <Create
              active={activeSection === "generation"}
              preferredModelId={createModelId}
              rerun={createRerun}
              onOpenModels={() => {
                setActiveSection("models");
                mainRef.current?.focus();
              }}
            />
          )}
        </section>

        <section
          hidden={activeSection !== "gallery"}
          aria-label="Gallery workspace"
        >
          {coreStatus && !requestError && (
            <Gallery
              active={activeSection === "gallery"}
              onOpenCreate={() => {
                setActiveSection("generation");
                mainRef.current?.focus();
              }}
              onRerun={(request) => {
                setCreateRerun((current) => ({
                  ...request,
                  nonce: (current?.nonce ?? 0) + 1,
                }));
                setActiveSection("generation");
                mainRef.current?.focus();
              }}
            />
          )}
        </section>

        {activeSection === "settings" && (
          <section className="settings-workspace" aria-label="Settings">
            <Appearance
              colorScheme={colorScheme}
              error={appearanceError}
              onChange={(scheme) => void changeColorScheme(scheme)}
              saving={savingColorScheme}
            />
            {coreStatus && !requestError && (
              <CatalogAccess
                onCredentialChange={setCatalogCredentialAvailable}
              />
            )}
            {hardwareFit && !requestError && (
              <DeviceProfile hardware={hardwareFit.hardware} />
            )}
            <details className="diagnostics">
              <summary>Advanced diagnostics</summary>
              {coreStatus && !requestError && (
                <GenerationRuntime worker={coreStatus.worker} />
              )}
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
