import { useCallback, useEffect, useRef, useState } from "react";
import {
  CoreRequestError,
  getCapabilities,
  getCoreStatus,
  getHardwareFit,
  getCatalogCredentialStatus,
  storeCatalogCredential,
  removeCatalogCredential,
  getUserSettings,
  getMcpConnectionSettings,
  getLoggingStatus,
  getLoadedModels,
  rotateMcpAccessToken,
  setMaxLoadedModels,
  unloadAllLoadedModels,
  unloadLoadedModel,
  setMcpServerEnabled,
  setUserSettings,
  type CatalogProviderId,
  type CivitaiExampleRerunPrefill,
  type ColorScheme,
  type CoreCapabilities,
  type CoreStatus,
  type HardwareReport,
  type HardwareFitResponse,
  type LoadedModels as LoadedModelsState,
  type McpConnectionSettings,
  type GenerationJob,
} from "./core";
import Create, {
  type CreateExamplePrefill,
  type CreateRerun,
  type CreateSamplePrompt,
} from "./Create";
import {
  applyColorScheme,
  readCachedColorScheme,
  usesOverlayTitleBar,
} from "./desktopWindow";
import Gallery from "./Gallery";
import Help from "./Help";
import ModelSetup from "./ModelSetup";
import ToastProvider, { useToast } from "./Toasts";

const sections = [
  { id: "models", label: "Models" },
  { id: "generation", label: "Create" },
  { id: "gallery", label: "Gallery" },
  { id: "help", label: "Help" },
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
      {section === "help" && (
        <>
          <circle cx="12" cy="12" r="9" />
          <path d="M9.5 9a2.5 2.5 0 0 1 5 .5c0 2-2.5 2-2.5 4M12 17h.01" />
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

const LOADED_MODELS_REFRESH_MS = 5000;

function LoadedModels({
  onOpenModel,
}: {
  onOpenModel: (modelId: string) => void;
}) {
  const [loaded, setLoaded] = useState<LoadedModelsState | null>(null);
  const [changing, setChanging] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let active = true;
    const refresh = () =>
      void getLoadedModels()
        .then((next) => {
          if (active) setLoaded(next);
        })
        .catch((cause: unknown) => {
          if (active) {
            setError(
              cause instanceof Error
                ? cause.message
                : "Could not read the loaded models.",
            );
          }
        });
    refresh();
    const timer = window.setInterval(refresh, LOADED_MODELS_REFRESH_MS);
    return () => {
      active = false;
      window.clearInterval(timer);
    };
  }, []);

  async function change(action: () => Promise<LoadedModelsState>) {
    setChanging(true);
    setError(null);
    try {
      setLoaded(await action());
    } catch (cause) {
      setError(
        cause instanceof Error
          ? cause.message
          : "Could not change the loaded models.",
      );
    } finally {
      setChanging(false);
    }
  }

  const locked = changing || !loaded || loaded.busy;
  const choices = loaded?.maxLoadedModelChoices ?? [];

  return (
    <section className="settings-card" aria-labelledby="loaded-models-title">
      <div className="settings-card-header">
        <h2 id="loaded-models-title">Loaded models</h2>
        <button
          className="button-secondary"
          type="button"
          disabled={locked || loaded.models.length === 0}
          onClick={() => void change(() => unloadAllLoadedModels())}
        >
          Unload all
        </button>
      </div>
      <p>
        Models stay loaded after a job so the next image with the same model
        starts faster. Unload them to free memory for other apps.
      </p>
      {loaded && loaded.models.length === 0 && (
        <p role="status">No models are loaded.</p>
      )}
      {loaded && loaded.models.length > 0 && (
        <ul
          className="loaded-model-list"
          aria-label="Loaded models, most recently used first"
        >
          {loaded.models.map((model) => (
            <li key={model.key}>
              <div className="loaded-model-name">
                {model.modelId ? (
                  <button
                    type="button"
                    className="link-button"
                    onClick={() => onOpenModel(model.modelId ?? "")}
                  >
                    {model.displayName}
                  </button>
                ) : (
                  <span>{model.displayName}</span>
                )}
                {model.offloadToCpu && (
                  <p className="muted-copy">Partly in system memory</p>
                )}
              </div>
              <button
                className="button-secondary"
                type="button"
                disabled={locked}
                aria-label={`Unload ${model.displayName}`}
                onClick={() => void change(() => unloadLoadedModel(model.key))}
              >
                Unload
              </button>
            </li>
          ))}
        </ul>
      )}
      {loaded?.busy && (
        <p role="status" className="muted-copy">
          An image is being generated. Models can be unloaded when it finishes.
        </p>
      )}
      <div className="settings-row settings-divider">
        <div className="settings-row-copy">
          <label className="settings-label" htmlFor="max-loaded-models">
            Maximum loaded models
          </label>
          <p className="muted-copy" id="loaded-model-limit-hint">
            {loaded
              ? choices.length < 2
                ? "This graphics backend keeps one model loaded at a time."
                : "Keep extra models ready when enough memory is free."
              : "Loading model settings…"}
          </p>
        </div>
        <select
          id="max-loaded-models"
          className="settings-select"
          aria-describedby="loaded-model-limit-hint"
          value={
            loaded?.maxLoadedModels ?? loaded?.defaultMaxLoadedModels ?? ""
          }
          disabled={changing || !loaded || choices.length < 2}
          onChange={(event) => {
            const value = Number(event.target.value);
            void change(() =>
              setMaxLoadedModels(
                value === loaded?.defaultMaxLoadedModels ? null : value,
              ),
            );
          }}
        >
          {choices.map((choice) => (
            <option key={choice} value={choice}>
              {choice}
            </option>
          ))}
        </select>
      </div>
      <p className="muted-copy settings-footnote">
        Models unload automatically after {loaded?.idleUnloadMinutes ?? 10}{" "}
        minutes without a job.
      </p>
      {error && (
        <p role="alert" className="dependency-error">
          {error}
        </p>
      )}
    </section>
  );
}

function McpAccess() {
  const [settings, setSettings] = useState<McpConnectionSettings | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const notify = useToast();
  const [showToken, setShowToken] = useState(false);

  useEffect(() => {
    let active = true;
    void getMcpConnectionSettings()
      .then((connection) => {
        if (active) setSettings(connection);
      })
      .catch((cause: unknown) => {
        if (active) {
          setError(
            cause instanceof Error
              ? cause.message
              : "Could not load MCP connection settings.",
          );
        }
      });
    return () => {
      active = false;
    };
  }, []);

  async function updateConnection(
    action: () => Promise<McpConnectionSettings>,
  ) {
    setBusy(true);
    setError(null);
    try {
      setSettings(await action());
    } catch (cause) {
      setError(
        cause instanceof Error
          ? cause.message
          : "Could not update MCP connection settings.",
      );
    } finally {
      setBusy(false);
    }
  }

  async function copy(value: string, label: string) {
    setError(null);
    try {
      await navigator.clipboard.writeText(value);
      notify(`${label} copied.`);
    } catch {
      setError(`Could not copy the ${label.toLowerCase()}.`);
    }
  }

  return (
    <section className="settings-card" aria-labelledby="mcp-access-title">
      <h2 id="mcp-access-title">AI agent access (MCP)</h2>
      <p>
        Let compatible chat agents use DM Studio while this app is running. The
        local server is disabled by default and exposes only approved model,
        generation, job, and Gallery workflows.
      </p>
      <label className="settings-checkbox">
        <input
          type="checkbox"
          checked={settings?.enabled ?? false}
          disabled={busy || !settings}
          onChange={(event) =>
            void updateConnection(() =>
              setMcpServerEnabled(event.target.checked),
            )
          }
        />{" "}
        Enable the local MCP server
      </label>
      {settings && (
        <>
          <p role="status">
            {settings.running
              ? "Server running"
              : settings.enabled
                ? "Server is enabled but not running. Check whether the MCP port is already in use."
                : "Server stopped"}
          </p>
          <div className="settings-field">
            <label htmlFor="mcp-server-url">Server URL</label>
            <div className="settings-input-actions">
              <input id="mcp-server-url" readOnly value={settings.url} />
              <div className="settings-actions">
                <button
                  className="button-secondary"
                  type="button"
                  disabled={busy}
                  onClick={() => void copy(settings.url, "Server URL")}
                >
                  Copy URL
                </button>
              </div>
            </div>
          </div>
          {settings.accessToken && (
            <div className="settings-field">
              <label htmlFor="mcp-access-token">Bearer token</label>
              <div className="settings-input-actions">
                <input
                  id="mcp-access-token"
                  readOnly
                  type={showToken ? "text" : "password"}
                  value={settings.accessToken}
                />
                <div className="settings-actions">
                  <button
                    className="button-secondary"
                    type="button"
                    disabled={busy}
                    onClick={() => setShowToken((visible) => !visible)}
                  >
                    {showToken ? "Hide token" : "Show token"}
                  </button>
                  <button
                    className="button-secondary"
                    type="button"
                    disabled={busy}
                    onClick={() =>
                      void copy(settings.accessToken ?? "", "Bearer token")
                    }
                  >
                    Copy token
                  </button>
                </div>
              </div>
            </div>
          )}
          <div className="settings-row settings-divider">
            <p className="muted-copy settings-row-copy">
              Configure the URL and an <code>Authorization: Bearer</code> header
              in your MCP client. Rotating the token immediately invalidates the
              previous one. The token is stored in DM Studio&apos;s private app
              data, not in the operating-system keychain.
            </p>
            <button
              className="button-secondary"
              type="button"
              disabled={busy || !settings.enabled}
              onClick={() =>
                void updateConnection(() => rotateMcpAccessToken())
              }
            >
              Rotate access token
            </button>
          </div>
        </>
      )}
      {busy && <p role="status">Updating MCP server…</p>}
      {error && (
        <p role="alert" className="dependency-error">
          {error}
        </p>
      )}
    </section>
  );
}

function LoggingDetails() {
  const [status, setStatus] = useState<Awaited<
    ReturnType<typeof getLoggingStatus>
  > | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    let active = true;
    const failed = () =>
      setError(
        "Local diagnostic logging failed. Restart DM Studio and check the log directory permissions.",
      );
    window.addEventListener("dmstudio-diagnostics-error", failed);
    void getLoggingStatus()
      .then((value) => {
        if (active) setStatus(value);
      })
      .catch(() => {
        if (active)
          setError(
            "The log location could not be read. Restart DM Studio and try again.",
          );
      });
    return () => {
      active = false;
      window.removeEventListener("dmstudio-diagnostics-error", failed);
    };
  }, []);
  return (
    <div className="runtime-diagnostics">
      <h3>Local diagnostic logs</h3>
      <p>
        Runtime and UI events and operation timings stay on this device.
        Prompts, credentials, raw errors, and model paths are not recorded.
      </p>
      {status && (
        <p className="model-description">
          Location: {status.directory}
          <br />
          Up to {status.retainedFiles} rotated files plus the current file,
          about {Math.round(status.maxFileBytes / 1024 ** 2)} MiB each.
        </p>
      )}
      {error && (
        <p role="alert" className="dependency-error">
          {error}
        </p>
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

const credentialCopy: Record<
  CatalogProviderId,
  {
    name: string;
    description: string;
    inputId: string;
    label: string;
    save: string;
    remove: string;
    saved: string;
    missing: string;
    savedNotice: string;
    removedNotice: string;
  }
> = {
  huggingface: {
    name: "Hugging Face",
    description:
      "Public search does not need a token. For gated downloads, use a token from an account approved for the model. Tokens are stored locally in DM Studio's app data, not protected by Keychain or another OS credential manager, and are never displayed. Tokens saved before this update are not migrated; enter them again here.",
    inputId: "hugging-face-token",
    label: "Hugging Face access token for approved gated downloads",
    save: "Save token",
    remove: "Remove token",
    saved: "Token saved locally on this device",
    missing: "No token saved",
    savedNotice: "Hugging Face access was saved locally in DM Studio app data.",
    removedNotice: "Hugging Face access was removed from this device.",
  },
  civitai: {
    name: "CivitAI",
    description:
      "Search does not need a key. Some creators require sign-in to download; create an API key in your CivitAI account settings. DM Studio sends it only to civitai.com over HTTPS. Keys are stored locally in DM Studio's app data, not protected by Keychain or another OS credential manager, and are never displayed. Keys saved before this update are not migrated; enter them again here.",
    inputId: "civitai-api-key",
    label: "CivitAI API key for sign-in-required downloads",
    save: "Save API key",
    remove: "Remove API key",
    saved: "API key saved locally on this device",
    missing: "No API key saved",
    savedNotice: "CivitAI access was saved locally in DM Studio app data.",
    removedNotice: "CivitAI access was removed from this device.",
  },
};

function CatalogCredential({
  provider,
  onCredentialChange,
}: {
  provider: CatalogProviderId;
  onCredentialChange?: (available: boolean) => void;
}) {
  const copy = credentialCopy[provider];
  const [available, setAvailable] = useState<boolean | null>(null);
  const [token, setToken] = useState("");
  const [replacing, setReplacing] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const notify = useToast();
  const [attempt, setAttempt] = useState(0);
  const statusRequest = useRef(0);

  useEffect(() => {
    let active = true;
    const request = ++statusRequest.current;
    void getCatalogCredentialStatus(provider)
      .then((status) => {
        if (active && request === statusRequest.current) {
          setAvailable(status.available);
          onCredentialChange?.(status.available);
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
  }, [provider, onCredentialChange, attempt]);

  const updateAccess = async (remove: boolean) => {
    statusRequest.current += 1;
    setBusy(true);
    setError(null);
    try {
      if (remove) {
        await removeCatalogCredential(provider);
      } else {
        await storeCatalogCredential(provider, token.trim());
      }
      setToken("");
      setReplacing(false);
      setAvailable(!remove);
      onCredentialChange?.(!remove);
      notify(remove ? copy.removedNotice : copy.savedNotice);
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
    <div className="catalog-provider">
      <h3>{copy.name}</h3>
      <p>{copy.description}</p>
      <p
        className="credential-status"
        role="status"
        data-saved={available === true}
      >
        {available === null
          ? error
            ? "Saved access status unavailable"
            : "Checking saved access…"
          : available
            ? copy.saved
            : copy.missing}
      </p>
      <form
        className="settings-field"
        onSubmit={(event) => {
          event.preventDefault();
          if (
            !busy &&
            available !== null &&
            (!available || replacing) &&
            token.trim()
          )
            void updateAccess(false);
        }}
      >
        <label htmlFor={copy.inputId}>{copy.label}</label>
        <div className="settings-input-actions">
          <input
            id={copy.inputId}
            type="password"
            autoComplete="new-password"
            autoCorrect="off"
            autoCapitalize="off"
            spellCheck={false}
            value={token}
            disabled={busy || available === null || (available && !replacing)}
            placeholder={available ? "Saved locally in app data" : undefined}
            onChange={(event) => setToken(event.target.value)}
          />
          <div className="settings-actions">
            {(!available || replacing) && (
              <button
                className="button-secondary"
                type="submit"
                disabled={busy || available === null || !token.trim()}
              >
                {copy.save}
              </button>
            )}
            {available && (
              <>
                <button
                  className="button-secondary"
                  type="button"
                  disabled={busy}
                  onClick={() => {
                    setToken("");
                    setReplacing((value) => !value);
                  }}
                >
                  {replacing
                    ? "Cancel replacement"
                    : provider === "civitai"
                      ? "Replace API key"
                      : "Replace token"}
                </button>
                {!replacing && (
                  <button
                    className="button-secondary"
                    type="button"
                    disabled={busy}
                    onClick={() => void updateAccess(true)}
                  >
                    {copy.remove}
                  </button>
                )}
              </>
            )}
          </div>
        </div>
      </form>
      {busy && <p role="status">Updating catalog access…</p>}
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
    </div>
  );
}

function MatureCatalogResults({
  onVisibilityChange,
}: {
  onVisibilityChange: (enabled: boolean) => void;
}) {
  const [enabled, setEnabled] = useState<boolean | null>(null);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let active = true;
    void getUserSettings()
      .then((settings) => {
        if (active) {
          const next = settings.showMatureCatalogResults ?? false;
          setEnabled(next);
          onVisibilityChange(next);
        }
      })
      .catch(() => {
        if (active) {
          onVisibilityChange(false);
          setError(
            "The mature content setting could not be read. Mature models stay hidden.",
          );
        }
      });
    return () => {
      active = false;
    };
  }, [onVisibilityChange]);

  const change = async (next: boolean) => {
    const previous = enabled;
    setEnabled(next);
    setSaving(true);
    setError(null);
    if (!next) onVisibilityChange(false);
    try {
      const settings = await getUserSettings();
      await setUserSettings({ ...settings, showMatureCatalogResults: next });
      onVisibilityChange(next);
    } catch {
      setEnabled(previous);
      onVisibilityChange(previous ?? false);
      setError("The mature content setting could not be saved. Try again.");
    } finally {
      setSaving(false);
    }
  };

  return (
    <div className="catalog-provider">
      <h3>Mature content</h3>
      <label>
        <input
          checked={enabled ?? false}
          disabled={enabled === null || saving}
          onChange={(event) => void change(event.target.checked)}
          type="checkbox"
        />{" "}
        Show models CivitAI marks as mature (NSFW)
      </label>
      <p className="muted-copy">
        Off by default. While off, DM Studio asks CivitAI to exclude mature
        models and hides any it still returns. Preview images are never shown.
        Turning this off immediately hides mature models and bookmarks. Search
        again after turning it on to include mature results.
      </p>
      {error && (
        <p className="dependency-error" role="alert">
          {error}
        </p>
      )}
    </div>
  );
}

function CatalogAccess({
  onCredentialChange,
  onMatureVisibilityChange,
}: {
  onCredentialChange: (available: boolean) => void;
  onMatureVisibilityChange: (enabled: boolean) => void;
}) {
  return (
    <section className="settings-card" aria-labelledby="catalog-access-title">
      <h2 id="catalog-access-title">Connected catalogs</h2>
      <CatalogCredential
        onCredentialChange={onCredentialChange}
        provider="huggingface"
      />
      <CatalogCredential provider="civitai" />
      <MatureCatalogResults onVisibilityChange={onMatureVisibilityChange} />
    </section>
  );
}

export default function App() {
  return (
    <ToastProvider>
      <Workspace />
    </ToastProvider>
  );
}

function Workspace() {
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
  const [createModelNonce, setCreateModelNonce] = useState(0);
  const [setupTrialJob, setSetupTrialJob] = useState<GenerationJob | null>(
    null,
  );
  const [modelNavigation, setModelNavigation] = useState<{
    modelId: string;
    nonce: number;
  } | null>(null);
  const [createSamplePrompt, setCreateSamplePrompt] =
    useState<CreateSamplePrompt | null>(null);
  const [helpTopic, setHelpTopic] = useState<string | undefined>();
  const [createRerun, setCreateRerun] = useState<CreateRerun | null>(null);
  const [createExamplePrefill, setCreateExamplePrefill] =
    useState<CreateExamplePrefill | null>(null);
  const [colorScheme, setColorScheme] = useState<ColorScheme>(
    readCachedColorScheme,
  );
  const [savingColorScheme, setSavingColorScheme] = useState(false);
  const [appearanceError, setAppearanceError] = useState<string | null>(null);
  const [blurMatureImages, setBlurMatureImages] = useState(true);
  const [showMatureCatalogResults, setShowMatureCatalogResults] =
    useState(false);
  const [savingGallery, setSavingGallery] = useState(false);
  const [gallerySettingsError, setGallerySettingsError] = useState<
    string | null
  >(null);
  const colorSchemeChosen = useRef(false);
  const matureVisibilityChosen = useRef(false);
  const [overlayTitleBar] = useState(usesOverlayTitleBar);

  const changeMatureVisibility = useCallback((enabled: boolean) => {
    matureVisibilityChosen.current = true;
    setShowMatureCatalogResults(enabled);
  }, []);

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

  const changeGalleryBlur = async (next: boolean) => {
    setSavingGallery(true);
    setGallerySettingsError(null);
    try {
      const settings = await getUserSettings();
      await setUserSettings({ ...settings, blurMatureGalleryImages: next });
      setBlurMatureImages(next);
    } catch {
      setGallerySettingsError(
        "The gallery setting could not be saved. Try again.",
      );
    } finally {
      setSavingGallery(false);
    }
  };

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
        if (active)
          setBlurMatureImages(settings.blurMatureGalleryImages ?? true);
        if (active && !matureVisibilityChosen.current)
          setShowMatureCatalogResults(
            settings.showMatureCatalogResults ?? false,
          );
        if (active && !colorSchemeChosen.current) {
          setColorScheme(settings.colorScheme);
        }
      })
      .catch(() => {
        if (active)
          setGallerySettingsError(
            "The gallery setting could not be read. Potentially NSFW thumbnails stay blurred.",
          );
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
        className={
          activeSection === "generation"
            ? "main-content main-content-create"
            : activeSection === "models"
              ? "main-content main-content-models"
              : "main-content"
        }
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
          className="models-workspace-panel"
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
              active={activeSection === "models"}
              onGenerated={setSetupTrialJob}
              modelNavigation={modelNavigation}
              hardwareFit={hardwareFit}
              catalogCredentialAvailable={catalogCredentialAvailable}
              blurMatureImages={blurMatureImages}
              showMatureCatalogResults={showMatureCatalogResults}
              onOpenSettings={() => {
                setActiveSection("settings");
                mainRef.current?.focus();
              }}
              onCreate={(modelId, sample) => {
                setCreateModelId(modelId);
                setCreateModelNonce((current) => current + 1);
                if (sample) {
                  setCreateSamplePrompt((current) => ({
                    ...sample,
                    modelId,
                    nonce: (current?.nonce ?? 0) + 1,
                  }));
                }
                setActiveSection("generation");
                mainRef.current?.focus();
              }}
              onRerunExample={(prefill: CivitaiExampleRerunPrefill) => {
                setCreateModelId(null);
                setCreateRerun(null);
                setCreateExamplePrefill((current) => ({
                  ...prefill,
                  nonce: (current?.nonce ?? 0) + 1,
                }));
                setActiveSection("generation");
                mainRef.current?.focus();
              }}
            />
          )}
        </section>

        <section
          className="create-workspace-panel"
          hidden={activeSection !== "generation"}
          aria-label="Create workspace"
        >
          {coreStatus && !requestError && (
            <Create
              active={activeSection === "generation"}
              preferredModelId={createModelId}
              preferredModelNonce={createModelNonce}
              samplePrompt={createSamplePrompt}
              queuedSetupTrial={setupTrialJob}
              rerun={createRerun}
              examplePrefill={createExamplePrefill}
              onOpenModels={(modelId) => {
                if (modelId) {
                  setModelNavigation((current) => ({
                    modelId,
                    nonce: (current?.nonce ?? 0) + 1,
                  }));
                }
                setActiveSection("models");
                mainRef.current?.focus();
              }}
              onOpenLoraHelp={() => {
                setHelpTopic("LoRA");
                setActiveSection("help");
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
              blurMatureImages={blurMatureImages}
              onOpenCreate={() => {
                setActiveSection("generation");
                mainRef.current?.focus();
              }}
              onRerun={(request) => {
                setCreateModelId(null);
                setCreateExamplePrefill(null);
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

        {activeSection === "help" && <Help initialTopic={helpTopic} />}
        {activeSection === "settings" && (
          <section className="settings-workspace" aria-label="Settings">
            <Appearance
              colorScheme={colorScheme}
              error={appearanceError}
              onChange={(scheme) => void changeColorScheme(scheme)}
              saving={savingColorScheme}
            />
            <section
              className="settings-card"
              aria-labelledby="gallery-settings-title"
            >
              <h2 id="gallery-settings-title">Gallery</h2>
              <label>
                <input
                  type="checkbox"
                  checked={blurMatureImages}
                  disabled={
                    savingGallery || !coreStatus || Boolean(requestError)
                  }
                  onChange={(event) =>
                    void changeGalleryBlur(event.target.checked)
                  }
                />{" "}
                Blur potentially NSFW thumbnails
              </label>
              <p className="muted-copy">
                On by default. Uses mature-model labels, not image analysis.
                Selected previews are always shown in full. Unrated images are
                not verified safe.
              </p>
              {gallerySettingsError && (
                <p role="alert" className="dependency-error">
                  {gallerySettingsError}
                </p>
              )}
            </section>
            {coreStatus && !requestError && (
              <LoadedModels
                onOpenModel={(modelId) => {
                  setModelNavigation((current) => ({
                    modelId,
                    nonce: (current?.nonce ?? 0) + 1,
                  }));
                  setActiveSection("models");
                  mainRef.current?.focus();
                }}
              />
            )}
            <McpAccess />
            {coreStatus && !requestError && (
              <CatalogAccess
                onCredentialChange={setCatalogCredentialAvailable}
                onMatureVisibilityChange={changeMatureVisibility}
              />
            )}
            {hardwareFit && !requestError && (
              <DeviceProfile hardware={hardwareFit.hardware} />
            )}
            <details className="diagnostics">
              <summary>Advanced diagnostics</summary>
              {coreStatus && !requestError && <LoggingDetails />}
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
