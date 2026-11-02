import {
  useCallback,
  useEffect,
  useRef,
  useState,
  type FormEvent,
  type ReactNode,
} from "react";
import { isTauri } from "@tauri-apps/api/core";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import {
  cancelDownloadJob,
  getDependencyPlan,
  importLocalModels,
  listCatalogRecipes,
  listDownloadJobs,
  listLocalImports,
  listPartialDownloads,
  onDownloadQueueChanged,
  pickLocalModelPaths,
  removePartialDownload,
  retryDownloadJob,
  searchCivitaiModels,
  searchHuggingFaceModels,
  type CatalogRecipe,
  type CivitaiModel,
  type DependencyPlan,
  type DownloadJob,
  type HardwareFitResponse,
  type HuggingFaceModel,
  type LocalImport,
  type PartialDownload,
} from "./core";
import {
  CivitaiDetail,
  hasResolverDownloadFormat,
  HuggingFaceDetail,
  LocalFileDetail,
  RecipeSetup,
} from "./ModelDetails";
import { FitEstimateBadge, useFitEstimates } from "./FitEstimate";
import {
  activeJobStatuses,
  downloadStatusLabel,
  errorMessage,
  fileState,
  fileStatusLabel,
  formatBytes,
  isDownloadedFile,
  planStatusLabel,
  planTotalBytes,
  recipesUsingFile,
  retryableJobStatuses,
} from "./modelLabels";

type Mode = "library" | "search";
type Selection =
  | { kind: "recipe"; id: string }
  | { kind: "file"; sourcePath: string }
  | { kind: "hf"; modelId: string }
  | { kind: "civitai"; modelId: number };

/** One search result from either connected catalog. */
type SearchResult =
  | { source: "hf"; key: string; model: HuggingFaceModel }
  | { source: "civitai"; key: string; model: CivitaiModel };

/** Alternates sources so neither catalog's results are buried. */
function interleave(
  huggingFace: HuggingFaceModel[],
  civitai: CivitaiModel[],
): SearchResult[] {
  const results: SearchResult[] = [];
  for (
    let index = 0;
    index < Math.max(huggingFace.length, civitai.length);
    index++
  ) {
    if (index < huggingFace.length)
      results.push({
        source: "hf",
        key: `hf:${huggingFace[index].id}`,
        model: huggingFace[index],
      });
    if (index < civitai.length)
      results.push({
        source: "civitai",
        key: `civitai:${civitai[index].id}`,
        model: civitai[index],
      });
  }
  return results;
}

function isNonCommercialLicense(license: string | null): boolean {
  return (
    license !== null &&
    (/non[- ]commercial/i.test(license) || /(^|[-_])nc([-_.]|$)/i.test(license))
  );
}

/** Smallest usable model file with a known size, if the result lists any. */
function smallestModelFileBytes(model: HuggingFaceModel): number | null {
  const sizes = model.files
    .filter((file) => hasResolverDownloadFormat(file.path))
    .map((file) => file.sizeBytes)
    .filter((size): size is number => size !== null);
  return sizes.length > 0 ? Math.min(...sizes) : null;
}

/** Smallest downloadable file in the newest CivitAI version. */
function smallestCivitaiFileBytes(model: CivitaiModel): number | null {
  const sizes = (model.versions[0]?.files ?? [])
    .filter((file) => file.blockedReason === null)
    .map((file) => file.sizeBytes)
    .filter((size): size is number => size !== null);
  return sizes.length > 0 ? Math.min(...sizes) : null;
}

function resultWeightBytes(result: SearchResult): number | null {
  return result.source === "hf"
    ? smallestModelFileBytes(result.model)
    : smallestCivitaiFileBytes(result.model);
}

function formatProgress(received: number, total: number): string {
  const [unit, divisor] =
    total >= 1024 ** 3 ? ["GiB", 1024 ** 3] : ["MiB", 1024 ** 2];
  const digits = unit === "GiB" ? 2 : 1;
  return `${(received / divisor).toFixed(digits)} / ${(total / divisor).toFixed(digits)} ${unit}`;
}

function baseName(path: string): string {
  return path.split(/[\\/]/).filter(Boolean).at(-1) ?? path;
}

function sameSelection(left: Selection | null, right: Selection): boolean {
  if (!left || left.kind !== right.kind) return false;
  switch (right.kind) {
    case "recipe":
      return left.kind === "recipe" && left.id === right.id;
    case "file":
      return left.kind === "file" && left.sourcePath === right.sourcePath;
    case "hf":
      return left.kind === "hf" && left.modelId === right.modelId;
    case "civitai":
      return left.kind === "civitai" && left.modelId === right.modelId;
  }
}

export default function ModelSetup({
  hardwareFit,
  catalogCredentialAvailable,
  onOpenSettings,
  onCreate,
}: {
  hardwareFit: HardwareFitResponse | null;
  catalogCredentialAvailable: boolean | null;
  onOpenSettings: () => void;
  /** Opens Create with a model id: `setup:<recipe-id>` or `file:<sha256>`. */
  onCreate: (modelId: string) => void;
}) {
  const [mode, setMode] = useState<Mode>("library");
  const [selection, setSelection] = useState<Selection | null>(null);
  const lastTrigger = useRef<HTMLButtonElement | null>(null);

  const [recipes, setRecipes] = useState<CatalogRecipe[] | null>(null);
  const [recipesError, setRecipesError] = useState<string | null>(null);
  const [recipeAttempt, setRecipeAttempt] = useState(0);
  const [plans, setPlans] = useState<Record<string, DependencyPlan | null>>({});
  const [planErrors, setPlanErrors] = useState<Record<string, string>>({});
  const [inventoryRevision, setInventoryRevision] = useState(0);
  const onFilesChanged = useCallback(
    () => setInventoryRevision((value) => value + 1),
    [],
  );

  const [imports, setImports] = useState<LocalImport[] | null>(null);
  const [libraryError, setLibraryError] = useState<string | null>(null);
  const [libraryNotice, setLibraryNotice] = useState<string | null>(null);
  const [partials, setPartials] = useState<PartialDownload[] | null>(null);
  const [partialError, setPartialError] = useState<string | null>(null);
  const [confirmPartialId, setConfirmPartialId] = useState<string | null>(null);
  const [jobs, setJobs] = useState<DownloadJob[] | null>(null);
  const [queueError, setQueueError] = useState<string | null>(null);
  const [queueListenerError, setQueueListenerError] = useState<string | null>(
    null,
  );
  const [jobActionId, setJobActionId] = useState<string | null>(null);

  const [pendingImport, setPendingImport] = useState<string[] | null>(null);
  const [copyIntoStore, setCopyIntoStore] = useState(false);
  const [importing, setImporting] = useState(false);
  const [importError, setImportError] = useState<string | null>(null);

  const [query, setQuery] = useState("");
  const [results, setResults] = useState<SearchResult[] | null>(null);
  const [searching, setSearching] = useState(false);
  const [searchErrors, setSearchErrors] = useState<string[]>([]);
  const [matureHidden, setMatureHidden] = useState(false);

  const importsRequest = useRef(0);
  const queueRequest = useRef(0);

  // The Hub search API currently lists no file sizes, so Hugging Face results
  // usually have no estimate; details show per-file estimates instead.
  const sizedResults = (results ?? [])
    .filter((result) => resultWeightBytes(result) !== null)
    .slice(0, 200);
  const resultEstimateList = useFitEstimates(
    sizedResults.map((result) => ({
      architecture: null,
      weightBytes: resultWeightBytes(result),
    })),
  );
  const resultEstimates = new Map(
    resultEstimateList
      ? sizedResults.map((result, index) => [
          result.key,
          resultEstimateList[index],
        ])
      : [],
  );

  useEffect(() => {
    let active = true;
    void listCatalogRecipes()
      .then((response) => {
        if (active) setRecipes(response.recipes);
      })
      .catch((failure: unknown) => {
        if (active) setRecipesError(errorMessage(failure));
      });
    return () => {
      active = false;
    };
  }, [recipeAttempt]);

  const refreshPlan = useCallback((recipeId: string) => {
    setPlans((current) => {
      const next = { ...current };
      delete next[recipeId];
      return next;
    });
    return getDependencyPlan(recipeId)
      .then((response) => {
        setPlans((current) => ({ ...current, [recipeId]: response.plan }));
        setPlanErrors((current) => {
          const next = { ...current };
          delete next[recipeId];
          return next;
        });
      })
      .catch((failure: unknown) => {
        setPlans((current) => ({ ...current, [recipeId]: null }));
        setPlanErrors((current) => ({
          ...current,
          [recipeId]: errorMessage(failure),
        }));
      });
  }, []);

  useEffect(() => {
    let active = true;
    for (const recipe of recipes ?? []) {
      void getDependencyPlan(recipe.id)
        .then((response) => {
          if (active)
            setPlans((current) => ({ ...current, [recipe.id]: response.plan }));
        })
        .catch((failure: unknown) => {
          if (!active) return;
          setPlans((current) => ({ ...current, [recipe.id]: null }));
          setPlanErrors((current) => ({
            ...current,
            [recipe.id]: errorMessage(failure),
          }));
        });
    }
    return () => {
      active = false;
    };
  }, [recipes, inventoryRevision]);

  const refreshImports = useCallback(async () => {
    const request = ++importsRequest.current;
    try {
      const response = await listLocalImports();
      if (request === importsRequest.current) {
        setImports(response.imports);
        setLibraryError(null);
      }
    } catch (failure: unknown) {
      if (request === importsRequest.current)
        setLibraryError(errorMessage(failure));
    }
  }, []);

  const refreshQueue = useCallback(async () => {
    const request = ++queueRequest.current;
    const [jobResult, partialResult] = await Promise.allSettled([
      listDownloadJobs(),
      listPartialDownloads(),
    ]);
    if (request !== queueRequest.current) return;
    if (jobResult.status === "fulfilled") {
      setJobs(jobResult.value.jobs);
      setQueueError(null);
    } else {
      setQueueError(errorMessage(jobResult.reason));
    }
    if (partialResult.status === "fulfilled") {
      setPartials(partialResult.value.downloads);
      setPartialError(null);
    } else {
      setPartialError(errorMessage(partialResult.reason));
    }
  }, []);

  useEffect(() => {
    const load = () => void refreshImports();
    load();
    window.addEventListener("focus", load);
    return () => {
      window.removeEventListener("focus", load);
      importsRequest.current += 1;
    };
  }, [refreshImports]);

  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | undefined;
    const load = () => void refreshQueue();
    load();
    const timer = window.setInterval(load, 1000);
    window.addEventListener("focus", load);
    void onDownloadQueueChanged((job) => {
      setJobs((current) => [
        job,
        ...(current ?? []).filter((item) => item.id !== job.id),
      ]);
      if (job.status === "completed") {
        void refreshImports();
        onFilesChanged();
      }
    })
      .then((stopListening) => {
        if (active) unlisten = stopListening;
        else stopListening();
      })
      .catch((failure: unknown) => {
        if (active) setQueueListenerError(errorMessage(failure));
      });
    return () => {
      active = false;
      window.clearInterval(timer);
      window.removeEventListener("focus", load);
      unlisten?.();
      queueRequest.current += 1;
    };
  }, [onFilesChanged, refreshImports, refreshQueue]);

  useEffect(() => {
    if (!isTauri()) return;
    let active = true;
    let unlisten: (() => void) | undefined;
    void getCurrentWebview()
      .onDragDropEvent((event) => {
        if (event.payload.type !== "drop") return;
        setMode("library");
        setImportError(null);
        setPendingImport(event.payload.paths);
      })
      .then((stopListening) => {
        if (active) unlisten = stopListening;
        else stopListening();
      })
      .catch((failure: unknown) => {
        if (active) setImportError(errorMessage(failure));
      });
    return () => {
      active = false;
      unlisten?.();
    };
  }, []);

  useEffect(() => {
    if (selection === null) lastTrigger.current?.focus();
  }, [selection]);

  const select = (next: Selection, trigger: HTMLButtonElement | null) => {
    lastTrigger.current = trigger;
    setSelection(next);
  };

  const pickImport = async (folder: boolean) => {
    setImportError(null);
    setLibraryNotice(null);
    try {
      const paths = await pickLocalModelPaths(folder);
      if (paths.length > 0) setPendingImport(paths);
    } catch (failure: unknown) {
      setImportError(errorMessage(failure));
    }
  };

  const runImport = async () => {
    if (!pendingImport || importing) return;
    setImporting(true);
    setImportError(null);
    const before = new Set(imports?.map((item) => item.sourcePath));
    try {
      const response = await importLocalModels(pendingImport, copyIntoStore);
      const added = response.imports.filter(
        (item) => !before.has(item.sourcePath),
      );
      const ready = added.filter(
        (item) => item.usability.status === "ready",
      ).length;
      setImports(response.imports);
      setPendingImport(null);
      setLibraryNotice(
        added.length === 0
          ? "Those files were already in My models."
          : `Added ${added.length} ${added.length === 1 ? "file" : "files"}: ${ready} ready to generate, ${added.length - ready} can't generate. Select a file to see details.`,
      );
      onFilesChanged();
    } catch (failure: unknown) {
      setImportError(errorMessage(failure));
    } finally {
      setImporting(false);
    }
  };

  const search = async (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (searching) return;
    setSearching(true);
    setSearchErrors([]);
    const [huggingFace, civitai] = await Promise.allSettled([
      searchHuggingFaceModels(query),
      searchCivitaiModels(query),
    ]);
    const errors: string[] = [];
    if (huggingFace.status === "rejected")
      errors.push(`Hugging Face: ${errorMessage(huggingFace.reason)}`);
    if (civitai.status === "rejected")
      errors.push(`CivitAI: ${errorMessage(civitai.reason)}`);
    setMatureHidden(
      civitai.status === "fulfilled" ? civitai.value.matureHidden : false,
    );
    setResults(
      errors.length === 2
        ? null
        : interleave(
            huggingFace.status === "fulfilled" ? huggingFace.value.models : [],
            civitai.status === "fulfilled" ? civitai.value.models : [],
          ),
    );
    setSearchErrors(errors);
    setSearching(false);
  };

  const onQueued = (queued: DownloadJob[]) => {
    setJobs((current) => [
      ...queued,
      ...(current ?? []).filter(
        (job) => !queued.some((item) => item.id === job.id),
      ),
    ]);
    void refreshQueue();
  };

  const runJobAction = (job: DownloadJob, action: "cancel" | "retry") => {
    setJobActionId(job.id);
    setQueueError(null);
    void (
      action === "cancel" ? cancelDownloadJob(job.id) : retryDownloadJob(job.id)
    )
      .then((response) =>
        setJobs(
          (current) =>
            current?.map((item) =>
              item.id === job.id ? response.job : item,
            ) ?? [response.job],
        ),
      )
      .catch((failure: unknown) => setQueueError(errorMessage(failure)))
      .finally(() => setJobActionId(null));
  };

  const deletePartial = (item: PartialDownload) => {
    setPartialError(null);
    void removePartialDownload(item.id)
      .then(() => {
        setConfirmPartialId(null);
        setLibraryNotice("Partial download deleted.");
        return refreshQueue();
      })
      .catch((failure: unknown) => setPartialError(errorMessage(failure)));
  };

  const visibleJobs = jobs?.filter((job) => job.status !== "completed") ?? [];
  const retainedPartials =
    partials?.filter((item) => item.state === "partial") ?? [];
  const transferActive =
    importing ||
    (jobs ?? []).some((job) =>
      ["downloading", "verifying", "saving", "cancelling"].includes(job.status),
    );
  const selectedRecipe =
    selection?.kind === "recipe"
      ? recipes?.find((recipe) => recipe.id === selection.id)
      : undefined;
  const selectedFile =
    selection?.kind === "file"
      ? imports?.find((item) => item.sourcePath === selection.sourcePath)
      : undefined;

  return (
    <div className="model-browser" data-detail-open={selection !== null}>
      <section aria-label="Model list" className="model-browser-results">
        <div aria-label="Model sources" className="mode-switch" role="group">
          <button
            aria-pressed={mode === "library"}
            onClick={() => setMode("library")}
            type="button"
          >
            My models
          </button>
          <button
            aria-pressed={mode === "search"}
            onClick={() => setMode("search")}
            type="button"
          >
            Find a model
          </button>
        </div>

        {mode === "library" && (
          <section aria-label="My models" className="library">
            <div className="library-toolbar">
              <button
                className="button-secondary"
                disabled={importing}
                onClick={() => void pickImport(false)}
                type="button"
              >
                Import files…
              </button>
              <button
                className="button-secondary"
                disabled={importing}
                onClick={() => void pickImport(true)}
                type="button"
              >
                Import folder…
              </button>
              <button
                className="button-secondary"
                onClick={() => {
                  void refreshImports();
                  void refreshQueue();
                  onFilesChanged();
                }}
                type="button"
              >
                Refresh
              </button>
            </div>
            <p className="muted-copy library-intro">
              Setups are curated models DM Studio knows how to run. Files you
              download or import are checked to see whether DM Studio can use
              them. You can also drop model files onto this window.
            </p>

            {pendingImport && (
              <section
                aria-label="Import local models"
                className="import-prompt"
              >
                <h3>
                  Import {pendingImport.length}{" "}
                  {pendingImport.length === 1 ? "item" : "items"}
                </h3>
                <ul className="import-paths">
                  {pendingImport.slice(0, 5).map((path) => (
                    <li key={path} title={path}>
                      {baseName(path)}
                    </li>
                  ))}
                  {pendingImport.length > 5 && (
                    <li>and {pendingImport.length - 5} more</li>
                  )}
                </ul>
                <fieldset disabled={importing}>
                  <legend>Where should recognized models live?</legend>
                  <label>
                    <input
                      checked={!copyIntoStore}
                      name="import-storage"
                      onChange={() => setCopyIntoStore(false)}
                      type="radio"
                    />{" "}
                    Keep files where they are
                    <span className="option-hint">
                      No extra disk space. Moving or deleting the original makes
                      it unavailable.
                    </span>
                  </label>
                  <label>
                    <input
                      checked={copyIntoStore}
                      name="import-storage"
                      onChange={() => setCopyIntoStore(true)}
                      type="radio"
                    />{" "}
                    Copy into DM Studio storage
                    <span className="option-hint">
                      Uses extra disk space. Originals are never moved or
                      changed.
                    </span>
                  </label>
                </fieldset>
                <div className="detail-actions">
                  <button
                    className="button-primary"
                    disabled={importing}
                    onClick={() => void runImport()}
                    type="button"
                  >
                    {importing ? "Importing…" : "Import"}
                  </button>
                  <button
                    className="button-secondary"
                    disabled={importing}
                    onClick={() => setPendingImport(null)}
                    type="button"
                  >
                    Cancel
                  </button>
                </div>
              </section>
            )}

            {[
              ...new Set(
                [
                  importError,
                  libraryError,
                  queueError,
                  queueListenerError,
                  partialError,
                ].filter((message): message is string => Boolean(message)),
              ),
            ].map((message) => (
              <p className="dependency-error" key={message} role="alert">
                {message}
              </p>
            ))}
            {libraryNotice && (
              <p className="dependency-notice" role="status">
                {libraryNotice}
              </p>
            )}

            {(visibleJobs.length > 0 || retainedPartials.length > 0) && (
              <LibraryGroup title="Downloads">
                {visibleJobs.map((job) => {
                  const active = activeJobStatuses.includes(job.status);
                  const retryable = retryableJobStatuses.includes(job.status);
                  return (
                    <li className="library-row" key={job.id}>
                      <span className="library-main">
                        <span className="library-name" title={job.displayName}>
                          {job.displayName}
                        </span>
                        <span className="library-meta">
                          <span className="type-badge">Download</span>
                          <span
                            className="library-status"
                            data-tone={job.status}
                          >
                            {downloadStatusLabel(job)}
                          </span>
                        </span>
                        {active && job.status !== "queued" && (
                          <progress
                            aria-label={`${job.displayName} progress`}
                            max={job.totalBytes ?? 1}
                            value={
                              job.totalBytes === null
                                ? undefined
                                : Math.min(job.receivedBytes, job.totalBytes)
                            }
                          />
                        )}
                        {job.error && (
                          <span className="library-error">{job.error}</span>
                        )}
                      </span>
                      <span className="library-size">
                        {job.status === "queued" || job.totalBytes === null
                          ? formatBytes(job.totalBytes)
                          : formatProgress(job.receivedBytes, job.totalBytes)}
                      </span>
                      <span className="library-actions">
                        {active && job.status !== "cancelling" && (
                          <button
                            aria-label={
                              job.status === "queued"
                                ? "Remove from queue"
                                : "Cancel"
                            }
                            className="button-secondary button-small"
                            disabled={jobActionId === job.id}
                            onClick={() => runJobAction(job, "cancel")}
                            type="button"
                          >
                            {job.status === "queued" ? "Remove" : "Cancel"}
                          </button>
                        )}
                        {retryable && (
                          <button
                            className="button-secondary button-small"
                            disabled={jobActionId === job.id}
                            onClick={() => runJobAction(job, "retry")}
                            type="button"
                          >
                            Retry
                          </button>
                        )}
                      </span>
                    </li>
                  );
                })}
                {retainedPartials.map((item) => (
                  <li className="library-row" key={item.id}>
                    <span className="library-main">
                      <span className="library-name" title={item.filePath}>
                        {item.displayName}
                      </span>
                      <span className="library-meta">
                        <span className="type-badge">Partial</span>
                        <span
                          className="library-status"
                          data-tone="interrupted"
                        >
                          Incomplete data kept
                        </span>
                      </span>
                      {item.warning && (
                        <span className="library-error">{item.warning}</span>
                      )}
                    </span>
                    <span className="library-size">
                      {formatBytes(item.receivedBytes)}
                    </span>
                    <span className="library-actions">
                      {confirmPartialId === item.id ? (
                        <>
                          <button
                            className="button-secondary button-small button-destructive"
                            disabled={transferActive}
                            onClick={() => deletePartial(item)}
                            type="button"
                          >
                            Confirm delete
                          </button>
                          <button
                            className="button-secondary button-small"
                            onClick={() => setConfirmPartialId(null)}
                            type="button"
                          >
                            Keep
                          </button>
                        </>
                      ) : (
                        <button
                          aria-label="Delete partial download"
                          className="button-secondary button-small"
                          disabled={transferActive}
                          onClick={() => setConfirmPartialId(item.id)}
                          type="button"
                        >
                          Delete
                        </button>
                      )}
                    </span>
                  </li>
                ))}
              </LibraryGroup>
            )}

            <LibraryGroup title="Setups">
              {recipesError && (
                <li className="library-message">
                  <p className="dependency-error" role="alert">
                    {recipesError}
                  </p>
                  <button
                    className="button-secondary"
                    onClick={() => {
                      setRecipesError(null);
                      setRecipes(null);
                      setRecipeAttempt((value) => value + 1);
                    }}
                    type="button"
                  >
                    Retry model list
                  </button>
                </li>
              )}
              {!recipes && !recipesError && (
                <li className="library-message">
                  <p className="loading-state" role="status">
                    Loading bundled models…
                  </p>
                </li>
              )}
              {recipes?.length === 0 && (
                <li className="library-message">
                  No bundled models are available. You can still import or find
                  one.
                </li>
              )}
              {recipes?.map((recipe) => {
                const next: Selection = { kind: "recipe", id: recipe.id };
                return (
                  <SelectableRow
                    badge="Setup"
                    key={recipe.id}
                    name={recipe.displayName}
                    onSelect={(trigger) => select(next, trigger)}
                    selected={sameSelection(selection, next)}
                    size={formatBytes(planTotalBytes(plans[recipe.id]))}
                    status={planStatusLabel(plans[recipe.id])}
                    tone={plans[recipe.id]?.status ?? "muted"}
                  />
                );
              })}
            </LibraryGroup>

            <LibraryGroup title="Files">
              {imports === null && !libraryError && (
                <li className="library-message">
                  <p role="status">Loading local files…</p>
                </li>
              )}
              {imports?.length === 0 && (
                <li className="library-message">
                  No files yet. Import files from this computer or find a model
                  to download.
                </li>
              )}
              {imports?.map((item) => {
                const usedBy = recipesUsingFile(item, recipes, plans);
                const next: Selection = {
                  kind: "file",
                  sourcePath: item.sourcePath,
                };
                return (
                  <SelectableRow
                    badge={isDownloadedFile(item) ? "Downloaded" : "Imported"}
                    key={item.sourcePath}
                    name={item.displayName}
                    onSelect={(trigger) => select(next, trigger)}
                    selected={sameSelection(selection, next)}
                    size={formatBytes(item.sizeBytes)}
                    status={fileStatusLabel(item, usedBy)}
                    tone={fileState(item, usedBy)}
                  />
                );
              })}
            </LibraryGroup>
          </section>
        )}

        {mode === "search" && (
          <section aria-label="Find a model" className="search-panel">
            <form
              className="model-search"
              onSubmit={(event) => void search(event)}
            >
              <label htmlFor="hugging-face-query">Search models</label>
              <input
                autoCapitalize="off"
                autoComplete="off"
                autoCorrect="off"
                aria-describedby="model-search-source"
                id="hugging-face-query"
                onChange={(event) => setQuery(event.target.value)}
                placeholder="Search by model name or creator"
                spellCheck={false}
                value={query}
              />
              <button
                className="button-primary"
                disabled={searching}
                type="submit"
              >
                {searching ? "Searching…" : "Search"}
              </button>
            </form>
            <p className="model-search-hint" id="model-search-source">
              Searching Hugging Face and CivitAI. Choose a result to check which
              files DM Studio can use before downloading.
            </p>
            {matureHidden && (
              <p className="model-search-hint">
                Models CivitAI marks as mature are hidden.{" "}
                <button
                  className="button-link"
                  onClick={onOpenSettings}
                  type="button"
                >
                  Change in Settings
                </button>
              </p>
            )}
            {searchErrors.map((error) => (
              <p className="dependency-error" key={error} role="alert">
                {error}
              </p>
            ))}
            {results && (
              <p className="model-count" role="status">
                {results.length} results returned
              </p>
            )}
            {results?.length === 0 && (
              <p className="catalog-empty">
                No models matched. Try a different name or creator.
              </p>
            )}
            {results && results.length > 0 && (
              <ul className="model-search-results">
                {results.map((result) => {
                  const next: Selection =
                    result.source === "hf"
                      ? { kind: "hf", modelId: result.model.id }
                      : { kind: "civitai", modelId: result.model.id };
                  const estimate = resultEstimates.get(result.key);
                  return (
                    <li key={result.key}>
                      <button
                        aria-pressed={sameSelection(selection, next)}
                        className="model-search-result"
                        disabled={searching}
                        onClick={(event) => select(next, event.currentTarget)}
                        type="button"
                      >
                        {result.source === "hf" ? (
                          <div>
                            <strong>{result.model.id}</strong>
                            <span className="model-source">Hugging Face</span>
                            <span>
                              {result.model.license ?? "License not declared"}
                            </span>
                            {isNonCommercialLicense(result.model.license) && (
                              <span className="license-warning">
                                Non-commercial license terms
                              </span>
                            )}
                            {result.model.gated && <span>Gated access</span>}
                            {estimate && (
                              <FitEstimateBadge estimate={estimate} />
                            )}
                          </div>
                        ) : (
                          <div>
                            <strong>{result.model.name}</strong>
                            <span className="model-source">CivitAI</span>
                            {result.model.creator && (
                              <span>by {result.model.creator}</span>
                            )}
                            {result.model.versions[0]?.baseModel && (
                              <span>
                                Declared base:{" "}
                                {result.model.versions[0].baseModel}
                              </span>
                            )}
                            {result.model.commercialUse.length === 0 && (
                              <span className="license-warning">
                                No commercial use permitted
                              </span>
                            )}
                            {result.model.nsfw && (
                              <span className="license-warning">Mature</span>
                            )}
                            {result.model.versions[0]?.availability ===
                              "EarlyAccess" && <span>Early access</span>}
                            {estimate && (
                              <FitEstimateBadge estimate={estimate} />
                            )}
                          </div>
                        )}
                      </button>
                    </li>
                  );
                })}
              </ul>
            )}
          </section>
        )}
      </section>

      <section aria-label="Model details" className="model-browser-detail">
        {selection === null && (
          <div className="model-detail-empty">
            <h3>Choose a model or file</h3>
            <p>
              Details, required files, and actions appear here. Catalog metadata
              alone does not confirm model support or hardware fit.
            </p>
          </div>
        )}
        {selectedRecipe && (
          <RecipeSetup
            hardwareFit={hardwareFit}
            key={selectedRecipe.id}
            onClose={() => setSelection(null)}
            onCreate={() => onCreate(`setup:${selectedRecipe.id}`)}
            onQueued={(job) => onQueued([job])}
            onRefreshPlan={() => void refreshPlan(selectedRecipe.id)}
            plan={plans[selectedRecipe.id]}
            planError={planErrors[selectedRecipe.id] ?? null}
            recipe={selectedRecipe}
          />
        )}
        {selectedFile && (
          <LocalFileDetail
            item={selectedFile}
            key={selectedFile.sourcePath}
            onCreate={() => {
              if (selectedFile.sha256) onCreate(`file:${selectedFile.sha256}`);
            }}
            onClose={() => setSelection(null)}
            onOpenRecipe={(id) => setSelection({ kind: "recipe", id })}
            onRemoved={(message) => {
              setSelection(null);
              setLibraryNotice(message);
              void refreshImports();
              onFilesChanged();
            }}
            removalBlocked={transferActive}
            usedBy={recipesUsingFile(selectedFile, recipes, plans)}
          />
        )}
        {selection?.kind === "file" && imports && !selectedFile && (
          <p className="muted-copy">This file is no longer in My models.</p>
        )}
        {selection?.kind === "hf" && (
          <HuggingFaceDetail
            catalogCredentialAvailable={catalogCredentialAvailable}
            imports={imports}
            key={selection.modelId}
            modelId={selection.modelId}
            onClose={() => setSelection(null)}
            onOpenSettings={onOpenSettings}
            onQueued={onQueued}
          />
        )}
        {selection?.kind === "civitai" && (
          <CivitaiDetail
            imports={imports}
            key={selection.modelId}
            modelId={selection.modelId}
            onClose={() => setSelection(null)}
            onOpenSettings={onOpenSettings}
            onQueued={onQueued}
          />
        )}
      </section>
    </div>
  );
}

function LibraryGroup({
  title,
  children,
}: {
  title: string;
  children: ReactNode;
}) {
  return (
    <section aria-label={title} className="library-group">
      <h3>{title}</h3>
      <ul className="library-list">{children}</ul>
    </section>
  );
}

function SelectableRow({
  name,
  badge,
  status,
  tone,
  size,
  selected,
  onSelect,
}: {
  name: string;
  badge: string;
  status: string;
  tone: string;
  size: string;
  selected: boolean;
  onSelect: (trigger: HTMLButtonElement) => void;
}) {
  return (
    <li>
      <button
        aria-label={`${name}, ${badge}, ${status}, ${size}`}
        aria-pressed={selected}
        className="library-row library-row-button"
        onClick={(event) => onSelect(event.currentTarget)}
        type="button"
      >
        <span className="library-main">
          <span className="library-name" title={name}>
            {name}
          </span>
          <span className="library-meta">
            <span className="type-badge">{badge}</span>
            <span className="library-status" data-tone={tone}>
              {status}
            </span>
          </span>
        </span>
        <span className="library-size">{size}</span>
        <span aria-hidden="true" className="library-actions library-chevron">
          ›
        </span>
      </button>
    </li>
  );
}
