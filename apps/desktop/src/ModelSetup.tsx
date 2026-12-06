import {
  useCallback,
  useEffect,
  useRef,
  useState,
  useSyncExternalStore,
  type FormEvent,
  type ReactNode,
} from "react";
import { isTauri } from "@tauri-apps/api/core";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import {
  cancelDownloadJob,
  deleteCustomSetup,
  CivitaiVisibilityError,
  getDependencyPlan,
  getSetupEditor,
  importLocalModels,
  listCatalogRecipes,
  listDownloadJobs,
  listLocalImports,
  listModelBookmarks,
  listPartialDownloads,
  onDownloadQueueChanged,
  pickLocalModelPaths,
  removePartialDownload,
  retryDownloadJob,
  saveCustomSetup,
  searchCivitaiModels,
  searchHuggingFaceModels,
  setModelBookmark,
  type CatalogRecipe,
  type CustomSetup,
  type RecipeSamplePrompt,
  type CivitaiExampleRerunPrefill,
  type CivitaiModel,
  type DependencyPlan,
  type DependencyRole,
  type DownloadJob,
  type HardwareFitResponse,
  type HuggingFaceModel,
  type LocalImport,
  type ModelBookmark,
  type ModelBookmarksResponse,
  type PartialDownload,
  type GenerationJob,
  type SavedSetup,
  type SetupEditorResponse,
} from "./core";
import {
  CivitaiDetail,
  CloseDetails,
  HuggingFaceDetail,
  LocalFileDetail,
  RecipeSetup,
  CustomSetupDetail,
  recipeSubtitle,
  recipeDescription,
  UnavailableBookmarkDetail,
} from "./ModelDetails";
import {
  BookmarkButton,
  ModelBookmarks,
  civitaiBookmark,
  huggingFaceBookmark,
  type BookmarkControls,
} from "./ModelBookmarks";
import {
  fileSortOptions,
  setupSortOptions,
  sortEntries,
  type FileSort,
  type SetupSort,
} from "./librarySort";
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
import SetupEditor, { matchingTemplate } from "./SetupEditor";
import InfoPopover from "./InfoPopover";
import { useToast } from "./Toasts";
import { SetupCapabilityCache } from "./setupCapabilityCache";

type Mode = "library" | "setups" | "search" | "bookmarks";
type FocusedFile = { sourcePath: string; remotePath?: string };
type Selection =
  | { kind: "recipe"; id: string }
  | { kind: "custom"; id: string }
  | { kind: "file"; sourcePath: string }
  | { kind: "hf"; modelId: string; focusedFile?: FocusedFile }
  | { kind: "civitai"; modelId: number; focusedFile?: FocusedFile };

type SetupAction =
  | { kind: "clone"; key: string; configuration: CustomSetup }
  | { kind: "delete"; key: string; saved: SavedSetup };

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

function formatProgress(received: number, total: number): string {
  const [unit, divisor] =
    total >= 1024 ** 3 ? ["GiB", 1024 ** 3] : ["MiB", 1024 ** 2];
  const digits = unit === "GiB" ? 2 : 1;
  return `${(received / divisor).toFixed(digits)} / ${(total / divisor).toFixed(digits)} ${unit}`;
}

function sameDownloadJob(left: DownloadJob, right: DownloadJob): boolean {
  return (
    left.displayName === right.displayName &&
    left.kind === right.kind &&
    left.status === right.status &&
    left.receivedBytes === right.receivedBytes &&
    left.totalBytes === right.totalBytes &&
    left.error === right.error &&
    JSON.stringify(left.source) === JSON.stringify(right.source)
  );
}

/** Newest-added first; files without a time sort last. */
function newestFirst(imports: LocalImport[]): LocalImport[] {
  return [...imports].sort((left, right) =>
    (right.addedAt ?? "").localeCompare(left.addedAt ?? ""),
  );
}

function baseName(path: string): string {
  return path.split(/[\\/]/).filter(Boolean).at(-1) ?? path;
}

function sameSelection(left: Selection | null, right: Selection): boolean {
  if (!left || left.kind !== right.kind) return false;
  switch (right.kind) {
    case "recipe":
      return left.kind === "recipe" && left.id === right.id;
    case "custom":
      return left.kind === "custom" && left.id === right.id;
    case "file":
      return left.kind === "file" && left.sourcePath === right.sourcePath;
    case "hf":
      return left.kind === "hf" && left.modelId === right.modelId;
    case "civitai":
      return left.kind === "civitai" && left.modelId === right.modelId;
  }
}

function bookmarkSelection(
  bookmark: ModelBookmark,
  imports: LocalImport[] | null,
): Selection {
  switch (bookmark.kind) {
    case "recipe":
      return { kind: "recipe", id: bookmark.modelId };
    case "huggingface":
      return { kind: "hf", modelId: bookmark.modelId };
    case "civitai":
      return { kind: "civitai", modelId: Number(bookmark.modelId) };
    case "local": {
      if (bookmark.sourcePath === null)
        throw new Error("A local bookmark has no registered path.");
      const item =
        imports?.find(
          (candidate) => candidate.sourcePath === bookmark.sourcePath,
        ) ??
        imports?.find(
          (candidate) =>
            candidate.sha256 !== null &&
            bookmark.modelId === `sha256:${candidate.sha256}`,
        );
      return {
        kind: "file",
        sourcePath: item?.sourcePath ?? bookmark.sourcePath,
      };
    }
  }
}

export default function ModelSetup({
  active = true,
  modelNavigation = null,
  hardwareFit,
  catalogCredentialAvailable,
  blurMatureImages,
  showMatureCatalogResults,
  onOpenSettings,
  onCreate,
  onRerunExample,
  onGenerated,
}: {
  active?: boolean;
  modelNavigation?: { modelId: string; nonce: number } | null;
  hardwareFit: HardwareFitResponse | null;
  catalogCredentialAvailable: boolean | null;
  blurMatureImages: boolean;
  showMatureCatalogResults: boolean;
  onOpenSettings: () => void;
  /**
   * Opens Create with a model id: `setup:<recipe-id>` or `file:<sha256>`,
   * optionally prefilled with one of the setup's sample prompts.
   */
  onCreate: (modelId: string, sample?: RecipeSamplePrompt) => void;
  onRerunExample: (prefill: CivitaiExampleRerunPrefill) => void;
  onGenerated: (job: GenerationJob) => void;
}) {
  const [mode, setMode] = useState<Mode>("library");
  const [fileSort, setFileSort] = useState<FileSort>("newest");
  const [setupSort, setSetupSort] = useState<SetupSort>("default");
  const [selection, setSelection] = useState<Selection | null>(null);
  const lastTrigger = useRef<HTMLButtonElement | null>(null);
  const libraryTab = useRef<HTMLButtonElement | null>(null);
  const modelList = useRef<HTMLElement | null>(null);
  // Deep links bump this so the selected row is scrolled into view once rendered.
  const [revealRequest, setRevealRequest] = useState(0);
  const revealedRequest = useRef(0);
  const [appliedNavigation, setAppliedNavigation] =
    useState<typeof modelNavigation>(null);

  const [recipes, setRecipes] = useState<CatalogRecipe[] | null>(null);
  const [recipesError, setRecipesError] = useState<string | null>(null);
  const [recipeAttempt, setRecipeAttempt] = useState(0);
  const [plans, setPlans] = useState<Record<string, DependencyPlan | null>>({});
  const [planErrors, setPlanErrors] = useState<Record<string, string>>({});
  const [inventoryRevision, setInventoryRevision] = useState(0);
  const [capabilityCache] = useState(() => new SetupCapabilityCache());
  const capabilitySnapshot = useSyncExternalStore(
    capabilityCache.subscribe,
    capabilityCache.getSnapshot,
  );
  const [setupSnapshot, setSetupSnapshot] =
    useState<SetupEditorResponse | null>(null);
  const customModels = capabilitySnapshot.response?.models ?? [];
  const [setupsError, setSetupsError] = useState<string | null>(null);
  const [setupEditorTarget, setSetupEditorTarget] = useState<{
    modelId: string | null;
  } | null>(null);
  const [setupAction, setSetupAction] = useState<SetupAction | null>(null);
  const [setupActionBusy, setSetupActionBusy] = useState(false);
  const [setupActionError, setSetupActionError] = useState<string | null>(null);
  const setupActionTrigger = useRef<HTMLButtonElement | null>(null);
  const editorRecipe = recipes?.find(
    (recipe) => `setup:${recipe.id}` === setupEditorTarget?.modelId,
  );
  const setupsRequest = useRef(0);
  const filter = useRef<HTMLDetailsElement>(null);
  const detailPane = useRef<HTMLElement>(null);
  const newSetupButton = useRef<HTMLButtonElement>(null);
  const pendingEditorSelection = useRef<Selection | null | undefined>(
    undefined,
  );
  const onFilesChanged = useCallback(() => {
    capabilityCache.invalidate();
    setInventoryRevision((value) => value + 1);
  }, [capabilityCache]);

  const [imports, setImports] = useState<LocalImport[] | null>(null);
  const [libraryError, setLibraryError] = useState<string | null>(null);
  const notify = useToast();
  const [libraryWarning, setLibraryWarning] = useState<string | null>(null);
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
  const [searchTypes, setSearchTypes] = useState<DependencyRole[]>([]);
  const [results, setResults] = useState<SearchResult[] | null>(null);
  const [searching, setSearching] = useState(false);
  const [searchErrors, setSearchErrors] = useState<string[]>([]);
  const [matureHidden, setMatureHidden] = useState(false);
  const [bookmarks, setBookmarks] = useState<ModelBookmarksResponse | null>(
    null,
  );
  const [bookmarksLoadError, setBookmarksLoadError] = useState<string | null>(
    null,
  );
  const [bookmarksSaveError, setBookmarksSaveError] = useState<string | null>(
    null,
  );
  const [bookmarksObservationWarning, setBookmarksObservationWarning] =
    useState<string | null>(null);
  const [hiddenCivitai, setHiddenCivitai] = useState<Map<string, string>>(
    () => new Map(),
  );
  const [hideAllCivitai, setHideAllCivitai] = useState(false);
  const [failedBookmark, setFailedBookmark] = useState<{
    bookmark: ModelBookmark;
    bookmarked: boolean;
  } | null>(null);
  const [savingBookmark, setSavingBookmark] = useState(false);

  const importsRequest = useRef(0);
  const queueRequest = useRef(0);
  const queueJobs = useRef(new Map<string, DownloadJob>());
  const queueUpdates = useRef(new Map<string, number>());
  const bookmarkRequest = useRef(0);
  const bookmarkSave = useRef<Promise<void> | null>(null);
  const maturityRevision = useRef(0);
  const matureBlockedAt = useRef(new Map<string, number>());
  const mounted = useRef(true);

  const refreshBookmarks =
    useCallback(async (): Promise<ModelBookmarksResponse | null> => {
      if (bookmarkSave.current) await bookmarkSave.current;
      if (!mounted.current) return null;
      const request = ++bookmarkRequest.current;
      try {
        const response = await listModelBookmarks();
        if (mounted.current && request === bookmarkRequest.current) {
          setBookmarks(response);
          setBookmarksLoadError(null);
          return response;
        }
        return null;
      } catch (failure: unknown) {
        if (mounted.current && request === bookmarkRequest.current)
          setBookmarksLoadError(errorMessage(failure));
        return null;
      }
    }, []);

  const catalogObserved = useCallback(
    (warning?: string | null): Promise<ModelBookmarksResponse | null> => {
      if (warning && mounted.current) setBookmarksObservationWarning(warning);
      return refreshBookmarks();
    },
    [refreshBookmarks],
  );
  const hideCivitai = useCallback((modelId: number, reason: string) => {
    if (!mounted.current) return;
    matureBlockedAt.current.set(String(modelId), ++maturityRevision.current);
    setHiddenCivitai((current) =>
      new Map(current).set(String(modelId), reason),
    );
  }, []);
  const startCivitaiObservation = useCallback(
    () => maturityRevision.current,
    [],
  );
  const observeCivitaiMaturity = useCallback(
    (
      model: CivitaiModel,
      warning: string | null | undefined,
      startedAt: number,
    ) => {
      if (!mounted.current) return;
      if (model.nsfw) {
        hideCivitai(
          model.id,
          "CivitAI marks this model as mature. Turn on mature CivitAI models in Settings to view it.",
        );
      } else if (!warning) {
        const hiddenAt = matureBlockedAt.current.get(String(model.id));
        // A stale safe response must not clear a newer unsaved mature flag.
        if (hiddenAt === undefined || hiddenAt > startedAt) return;
        matureBlockedAt.current.delete(String(model.id));
        setHiddenCivitai((current) => {
          if (!current.has(String(model.id))) return current;
          const next = new Map(current);
          next.delete(String(model.id));
          return next;
        });
      }
    },
    [hideCivitai],
  );

  const toggleBookmark = useCallback(
    (bookmark: ModelBookmark, bookmarked: boolean) => {
      if (bookmarkSave.current) return;
      const request = ++bookmarkRequest.current;
      setSavingBookmark(true);
      setBookmarksSaveError(null);
      setFailedBookmark(null);
      const save = (async () => {
        try {
          const response = await setModelBookmark(bookmark, bookmarked);
          if (mounted.current && request === bookmarkRequest.current)
            setBookmarks(response);
        } catch (failure: unknown) {
          if (mounted.current && request === bookmarkRequest.current) {
            setBookmarksSaveError(errorMessage(failure));
            setFailedBookmark({ bookmark, bookmarked });
          }
        } finally {
          bookmarkSave.current = null;
          if (mounted.current) setSavingBookmark(false);
        }
      })();
      bookmarkSave.current = save;
    },
    [],
  );
  const bookmarkControls: BookmarkControls = {
    snapshot: bookmarks,
    pending: savingBookmark || Boolean(bookmarksLoadError),
    onToggle: toggleBookmark,
  };

  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
      bookmarkRequest.current += 1;
    };
  }, []);

  const refreshSetups = useCallback(async () => {
    const request = ++setupsRequest.current;
    try {
      const snapshot = await getSetupEditor();
      if (!mounted.current || request !== setupsRequest.current) return;
      setSetupSnapshot(snapshot);
      setSetupsError(null);
    } catch (failure: unknown) {
      if (mounted.current && request === setupsRequest.current)
        setSetupsError(errorMessage(failure));
      throw failure;
    }
  }, []);

  useEffect(() => {
    if (!active) return;
    const load = () =>
      void refreshSetups().catch((failure: unknown) => {
        if (mounted.current) setSetupsError(errorMessage(failure));
      });
    load();
    window.addEventListener("focus", load);
    return () => {
      window.removeEventListener("focus", load);
      setupsRequest.current += 1;
    };
  }, [active, inventoryRevision, refreshSetups]);

  useEffect(() => {
    const dismiss = (event: PointerEvent) => {
      if (
        filter.current?.open &&
        event.target instanceof Node &&
        !filter.current.contains(event.target)
      )
        filter.current.open = false;
    };
    document.addEventListener("pointerdown", dismiss);
    return () => document.removeEventListener("pointerdown", dismiss);
  }, []);

  const setupSaved = async (saved: SavedSetup) => {
    capabilityCache.invalidate();
    await refreshSetups();
    setMode("setups");
    pendingEditorSelection.current = { kind: "custom", id: saved.id };
    setLibraryWarning(null);
  };

  const confirmSetupAction = async () => {
    if (!setupAction || setupActionBusy) return;
    setSetupActionBusy(true);
    setSetupActionError(null);
    try {
      if (setupAction.kind === "clone") {
        const configuration = setupAction.configuration;
        const saved = await saveCustomSetup(
          {
            ...configuration,
            name: `${configuration.name.slice(0, 95)} copy`,
          },
          null,
        );
        setSetupSnapshot(
          (current) =>
            current && { ...current, setups: [...current.setups, saved] },
        );
        setSelection({ kind: "custom", id: saved.id });
        notify("Setup cloned. Shared model files were kept in place.");
      } else {
        const saved = setupAction.saved;
        await deleteCustomSetup(saved);
        setSetupSnapshot(
          (current) =>
            current && {
              ...current,
              setups: current.setups.filter((item) => item.id !== saved.id),
            },
        );
        setSelection((current) =>
          current?.kind === "custom" && current.id === saved.id
            ? null
            : current,
        );
        notify("Setup deleted. Shared files and saved images are unchanged.");
      }
      // Clear the confirmation before refreshing so a failed read cannot
      // invite a second, already-successful clone or deletion.
      setSetupAction(null);
      capabilityCache.invalidate();
      await refreshSetups().catch((failure: unknown) => {
        setSetupsError(errorMessage(failure));
      });
      requestAnimationFrame(() => {
        const manager = detailPane.current?.querySelector<HTMLButtonElement>(
          "[data-setup-manager]",
        );
        (manager ?? newSetupButton.current)?.focus();
      });
    } catch (failure: unknown) {
      setSetupActionError(errorMessage(failure));
    } finally {
      setSetupActionBusy(false);
    }
  };

  const setupRowActions = (
    key: string,
    name: string,
    configuration: CustomSetup | undefined,
    saved?: SavedSetup,
  ) => (
    <>
      <button
        aria-label={`Clone ${name}`}
        title={configuration ? `Clone ${name}` : "Base setup is unavailable"}
        className="bookmark-button setup-row-action"
        type="button"
        disabled={setupActionBusy || !configuration}
        onClick={(event) => {
          if (!configuration) return;
          setupActionTrigger.current = event.currentTarget;
          setSetupActionError(null);
          setSetupAction({ kind: "clone", key, configuration });
        }}
      >
        <svg aria-hidden="true" viewBox="0 0 24 24">
          <rect x="8" y="8" width="12" height="12" rx="2" />
          <path d="M16 8V5a2 2 0 0 0-2-2H5a2 2 0 0 0-2 2v9a2 2 0 0 0 2 2h3" />
        </svg>
      </button>
      {saved && (
        <button
          aria-label={`Delete ${name}`}
          title={`Delete ${name}`}
          className="bookmark-button setup-row-action"
          type="button"
          disabled={setupActionBusy}
          onClick={(event) => {
            setupActionTrigger.current = event.currentTarget;
            setSetupActionError(null);
            setSetupAction({ kind: "delete", key, saved });
          }}
        >
          <svg aria-hidden="true" viewBox="0 0 24 24">
            <path d="M3 6h18M9 6V3h6v3M5 6l1 15h12l1-15M10 10v7M14 10v7" />
          </svg>
        </button>
      )}
    </>
  );

  const setupRowConfirmation = (key: string) =>
    setupAction?.key === key ? (
      <div
        className="setup-row-confirmation"
        role="group"
        aria-label={
          setupAction.kind === "clone"
            ? "Confirm setup cloning"
            : "Confirm setup deletion"
        }
      >
        <p>
          {setupAction.kind === "clone"
            ? `Clone ${setupAction.configuration.name}? The new setup reuses the same model files.`
            : `Delete ${setupAction.saved.configuration.name}? Shared model files and saved images will not be deleted.`}
        </p>
        {setupActionError && (
          <p role="alert" className="dependency-error">
            {setupActionError}
          </p>
        )}
        <div className="detail-actions">
          <button
            className="button-primary button-small"
            type="button"
            disabled={setupActionBusy}
            onClick={() => void confirmSetupAction()}
          >
            {setupActionBusy
              ? "Working..."
              : setupAction.kind === "clone"
                ? "Confirm clone setup"
                : "Confirm delete setup"}
          </button>
          <button
            className="button-secondary button-small"
            type="button"
            disabled={setupActionBusy}
            onClick={() => {
              setSetupAction(null);
              setSetupActionError(null);
              setupActionTrigger.current?.focus();
            }}
          >
            Cancel
          </button>
        </div>
      </div>
    ) : null;

  const closeSetupEditor = () => {
    setSetupEditorTarget(null);
    if (pendingEditorSelection.current === undefined) return;
    setSelection(pendingEditorSelection.current);
    pendingEditorSelection.current = undefined;
    requestAnimationFrame(() => {
      const target = detailPane.current?.querySelector<HTMLButtonElement>(
        "[data-setup-manager]",
      );
      (target ?? newSetupButton.current)?.focus();
    });
  };

  useEffect(() => {
    const load = () => void refreshBookmarks();
    load();
    window.addEventListener("focus", load);
    return () => window.removeEventListener("focus", load);
  }, [inventoryRevision, refreshBookmarks, showMatureCatalogResults]);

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

  const refreshPlan = useCallback(
    (recipeId: string) => {
      capabilityCache.invalidate();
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
    },
    [capabilityCache],
  );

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

  const applyQueueJobs = useCallback(
    (
      updates: DownloadJob[],
      preserveExisting = false,
      fromSnapshot = false,
    ) => {
      let changed = false;
      let completed = false;
      for (const job of updates) {
        const previous = queueJobs.current.get(job.id);
        const differs = !previous || !sameDownloadJob(previous, job);
        if (!fromSnapshot || differs) {
          queueUpdates.current.set(
            job.id,
            (queueUpdates.current.get(job.id) ?? 0) + 1,
          );
        }
        if (differs && (!preserveExisting || !previous)) {
          queueJobs.current.set(job.id, job);
          changed = true;
          if (
            job.status === "completed" &&
            previous?.status !== "completed" &&
            (!fromSnapshot || previous)
          )
            completed = true;
        }
      }
      if (changed) setJobs([...queueJobs.current.values()]);
      if (completed) {
        void refreshImports();
        onFilesChanged();
      }
    },
    [onFilesChanged, refreshImports],
  );

  const refreshQueue = useCallback(async () => {
    const request = ++queueRequest.current;
    const observedUpdates = new Map(queueUpdates.current);
    const [jobResult, partialResult] = await Promise.allSettled([
      listDownloadJobs(),
      listPartialDownloads(),
    ]);
    if (request !== queueRequest.current) return;
    if (jobResult.status === "fulfilled") {
      const updates = jobResult.value.jobs.filter(
        (job) =>
          queueUpdates.current.get(job.id) === observedUpdates.get(job.id),
      );
      applyQueueJobs(updates, false, true);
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
  }, [applyQueueJobs]);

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
      if (!active) return;
      applyQueueJobs([job]);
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
  }, [applyQueueJobs, onFilesChanged, refreshImports, refreshQueue]);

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

  useEffect(() => {
    if (revealRequest === revealedRequest.current) return;
    const row = modelList.current?.querySelector<HTMLElement>(
      '.library-row-button[aria-pressed="true"]',
    );
    if (!row) return;
    revealedRequest.current = revealRequest;
    row.scrollIntoView?.({ block: "nearest" });
  });

  // The setup row is hidden after switching tabs, so closing returns focus to My models.
  const openFileFromSetup = (next: Selection) => {
    setMode("library");
    lastTrigger.current = libraryTab.current;
    setSelection(next);
    setRevealRequest((request) => request + 1);
  };

  const select = (next: Selection, trigger: HTMLButtonElement | null) => {
    lastTrigger.current = trigger;
    setSelection(next);
  };

  const pickImport = async (folder: boolean) => {
    setImportError(null);
    setLibraryWarning(null);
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
        (item) =>
          item.usability.status === "ready" ||
          (item.inpaintingSupport?.supported &&
            item.inpaintingSupport.inpaintingOnly),
      ).length;
      const adapters = added.filter(
        (item) => item.role === "lora" && item.available,
      ).length;
      setImports(response.imports);
      setPendingImport(null);
      notify(
        added.length === 0
          ? "Those files were already in My models."
          : `Added ${added.length} ${added.length === 1 ? "file" : "files"}: ${ready} ready to generate, ${adapters ? `${adapters} LoRA ${adapters === 1 ? "adapter" : "adapters"}, ` : ""}${added.length - ready - adapters} can't generate. Select a file to see details.`,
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
      searchHuggingFaceModels(query, searchTypes),
      searchCivitaiModels(query, searchTypes),
    ]);
    const warnings = [
      huggingFace.status === "fulfilled" && huggingFace.value.bookmarkWarning
        ? `Hugging Face: ${huggingFace.value.bookmarkWarning}`
        : null,
      civitai.status === "fulfilled" && civitai.value.bookmarkWarning
        ? `CivitAI: ${civitai.value.bookmarkWarning}`
        : null,
    ].filter((warning): warning is string => warning !== null);
    if (warnings.length) setBookmarksObservationWarning(warnings.join(" "));
    if (civitai.status === "fulfilled") {
      for (const id of civitai.value.hiddenModelIds ?? [])
        hideCivitai(
          id,
          "CivitAI marks this model as mature. Turn on mature CivitAI models in Settings to view it.",
        );
      for (const model of civitai.value.models) {
        if (model.nsfw)
          hideCivitai(
            model.id,
            "CivitAI marks this model as mature. Turn on mature CivitAI models in Settings to view it.",
          );
      }
    } else if (civitai.reason instanceof CivitaiVisibilityError) {
      if (civitai.reason.modelIds === null) {
        setHideAllCivitai(true);
      } else {
        for (const id of civitai.reason.modelIds)
          hideCivitai(id, civitai.reason.message);
      }
    }
    void refreshBookmarks();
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
    // A worker event may arrive before the initial enqueue response.
    applyQueueJobs(queued, true);
    void refreshQueue();
  };

  const runJobAction = (job: DownloadJob, action: "cancel" | "retry") => {
    const observedUpdate = queueUpdates.current.get(job.id);
    setJobActionId(job.id);
    setQueueError(null);
    void (
      action === "cancel" ? cancelDownloadJob(job.id) : retryDownloadJob(job.id)
    )
      .then((response) => {
        if (queueUpdates.current.get(job.id) === observedUpdate)
          applyQueueJobs([response.job]);
      })
      .catch((failure: unknown) => setQueueError(errorMessage(failure)))
      .finally(() => setJobActionId(null));
  };

  const deletePartial = (item: PartialDownload) => {
    setPartialError(null);
    void removePartialDownload(item.id)
      .then(() => {
        setConfirmPartialId(null);
        notify("Partial download deleted.");
        return refreshQueue();
      })
      .catch((failure: unknown) => setPartialError(errorMessage(failure)));
  };

  const visibleJobs =
    jobs?.filter(
      (job) => job.status !== "completed" && job.status !== "cancelled",
    ) ?? [];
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
  const selectedCustom =
    selection?.kind === "custom"
      ? setupSnapshot?.setups.find((item) => item.id === selection.id)
      : undefined;
  const visibleResults = results?.filter(
    (result) =>
      result.source !== "civitai" ||
      showMatureCatalogResults ||
      (!hideAllCivitai &&
        !result.model.nsfw &&
        !hiddenCivitai.has(String(result.model.id))),
  );
  const selectedSaved =
    bookmarks?.bookmarks.find((bookmark) =>
      sameSelection(selection, bookmarkSelection(bookmark, imports)),
    ) ??
    bookmarks?.downloadedPages?.find((bookmark) =>
      sameSelection(selection, bookmarkSelection(bookmark, imports)),
    );
  const selectedHuggingFaceResult =
    selection?.kind === "hf"
      ? results?.find(
          (result) =>
            result.source === "hf" && result.model.id === selection.modelId,
        )
      : undefined;
  const selectedCivitaiResult =
    selection?.kind === "civitai"
      ? results?.find(
          (result) =>
            result.source === "civitai" &&
            result.model.id === selection.modelId,
        )
      : undefined;
  const selectedCivitaiBookmark =
    selectedSaved?.kind === "civitai"
      ? selectedSaved
      : selectedCivitaiResult?.source === "civitai"
        ? civitaiBookmark(selectedCivitaiResult.model)
        : null;
  const selectedHuggingFaceBookmark =
    selectedSaved?.kind === "huggingface"
      ? selectedSaved
      : selectedHuggingFaceResult?.source === "hf"
        ? huggingFaceBookmark(selectedHuggingFaceResult.model)
        : selection?.kind === "hf"
          ? {
              kind: "huggingface" as const,
              modelId: selection.modelId,
              displayName: selection.modelId,
              creator: selection.modelId.split("/")[0],
              architecture: null,
              sourcePath: null,
              mature: null,
              fileHashes: [],
            }
          : null;
  const civitaiHidden =
    !showMatureCatalogResults &&
    (hideAllCivitai ||
      (selection?.kind === "civitai" &&
        hiddenCivitai.has(String(selection.modelId))) ||
      (selectedCivitaiResult?.source === "civitai" &&
        selectedCivitaiResult.model.nsfw) ||
      (selectedCivitaiBookmark?.kind === "civitai" &&
        selectedCivitaiBookmark.mature !== false));

  const sourcePages = (bookmarks?.downloadedPages ?? []).filter(
    (page) =>
      page.kind !== "civitai" ||
      showMatureCatalogResults ||
      (!hideAllCivitai &&
        page.mature === false &&
        !hiddenCivitai.has(page.modelId)),
  );
  const pagesByKey = new Map(
    sourcePages.map((page) => [`${page.kind}:${page.modelId}`, page]),
  );
  const pageKeysByHash = new Map<string, Set<string>>();
  const associatePage = (hash: string, key: string) => {
    const keys = pageKeysByHash.get(hash.toLowerCase()) ?? new Set<string>();
    keys.add(key);
    pageKeysByHash.set(hash.toLowerCase(), keys);
  };
  for (const page of sourcePages) {
    for (const hash of page.fileHashes)
      associatePage(hash, `${page.kind}:${page.modelId}`);
  }
  for (const link of bookmarks?.links ?? [])
    associatePage(link.sha256, `${link.kind}:${link.modelId}`);
  const groups = new Map<
    string,
    { page: ModelBookmark; files: LocalImport[] }
  >();
  for (const item of imports ?? []) {
    const keys = item.sha256
      ? pageKeysByHash.get(item.sha256.toLowerCase())
      : undefined;
    for (const key of keys ?? []) {
      const page = pagesByKey.get(key);
      if (!page) continue;
      const group = groups.get(key) ?? { page, files: [] };
      group.files.push(item);
      groups.set(key, group);
    }
  }
  const groupedPaths = new Set(
    [...groups.values()].flatMap(({ files }) =>
      files.map((item) => item.sourcePath),
    ),
  );
  const libraryEntries = [...groups.values()]
    .map(({ page, files }) => ({
      page,
      files,
      addedAt: newestFirst(files)[0].addedAt ?? "",
    }))
    .sort((left, right) => right.addedAt.localeCompare(left.addedAt));
  const navigationFile = modelNavigation?.modelId.startsWith("file:")
    ? imports?.find(
        (item) =>
          item.sha256?.toLowerCase() ===
          modelNavigation.modelId.slice(5).toLowerCase(),
      )
    : undefined;
  const navigationPage = navigationFile
    ? libraryEntries.find(({ files }) =>
        files.some((item) => item.sourcePath === navigationFile.sourcePath),
      )?.page
    : undefined;
  const navigationSetupId = modelNavigation?.modelId.startsWith("setup:")
    ? modelNavigation.modelId.slice(6)
    : null;
  const navigationCustomId = modelNavigation?.modelId.startsWith("custom:")
    ? modelNavigation.modelId.split(":")[1]
    : null;
  if (
    modelNavigation &&
    appliedNavigation !== modelNavigation &&
    (navigationCustomId
      ? setupSnapshot || setupsError
      : navigationSetupId
        ? recipes || recipesError
        : (imports || libraryError) && (bookmarks || bookmarksLoadError))
  ) {
    setAppliedNavigation(modelNavigation);
    setMode(navigationCustomId || navigationSetupId ? "setups" : "library");
    setRevealRequest((request) => request + 1);
    setLibraryWarning(null);
    if (
      navigationCustomId &&
      setupSnapshot?.setups.some((item) => item.id === navigationCustomId)
    ) {
      setSelection({ kind: "custom", id: navigationCustomId });
    } else if (
      navigationSetupId &&
      recipes?.some((recipe) => recipe.id === navigationSetupId)
    ) {
      setSelection({ kind: "recipe", id: navigationSetupId });
    } else if (navigationFile) {
      const next = navigationPage
        ? bookmarkSelection(navigationPage, imports)
        : { kind: "file" as const, sourcePath: navigationFile.sourcePath };
      setSelection(
        next.kind === "hf" || next.kind === "civitai"
          ? {
              ...next,
              focusedFile: { sourcePath: navigationFile.sourcePath },
            }
          : next,
      );
    } else {
      setSelection(null);
      setLibraryWarning(
        "The selected model is no longer available in My models.",
      );
    }
  }
  // A file opened on its source page keeps its own My models row highlighted.
  const focusedSourcePath =
    selection?.kind === "hf" || selection?.kind === "civitai"
      ? selection.focusedFile?.sourcePath
      : undefined;
  const fileControls = {
    focusedFile:
      selection?.kind === "hf" || selection?.kind === "civitai"
        ? selection.focusedFile
        : undefined,
    jobs: jobs ?? [],
    jobActionId,
    onJobAction: runJobAction,
    removalBlocked: transferActive,
    usedBy: (item: LocalImport) => recipesUsingFile(item, recipes, plans),
    onCreate: (item: LocalImport) => {
      if (item.sha256) onCreate(`file:${item.sha256}`);
    },
    onOpenRecipe: (id: string) => {
      setMode("setups");
      setSelection({ kind: "recipe", id });
    },
    onRemoved: (message: string) => {
      notify(message);
      void refreshImports();
      onFilesChanged();
    },
  };

  const refreshButton = (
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
  );

  return (
    <div className="model-browser" data-detail-open={selection !== null}>
      <section
        aria-label="Model list"
        className="model-browser-results"
        ref={modelList}
      >
        <div aria-label="Model sources" className="mode-switch" role="group">
          <button
            aria-pressed={mode === "library"}
            onClick={() => setMode("library")}
            ref={libraryTab}
            type="button"
          >
            My models
          </button>
          <button
            aria-pressed={mode === "setups"}
            onClick={() => setMode("setups")}
            type="button"
          >
            Setups
          </button>
          <button
            aria-pressed={mode === "search"}
            onClick={() => setMode("search")}
            type="button"
          >
            Find a model
          </button>
          <button
            aria-pressed={mode === "bookmarks"}
            onClick={() => setMode("bookmarks")}
            type="button"
          >
            Bookmarks
          </button>
        </div>

        {bookmarksLoadError && (
          <div className="bookmark-error" role="alert">
            <p>Bookmarks could not be loaded: {bookmarksLoadError}</p>
            <button
              className="button-secondary button-small"
              onClick={() => void refreshBookmarks()}
              type="button"
            >
              Retry bookmarks
            </button>
          </div>
        )}
        {bookmarksSaveError && (
          <div className="bookmark-error" role="alert">
            <p>Bookmark could not be saved: {bookmarksSaveError}</p>
            {failedBookmark && (
              <button
                className="button-secondary button-small"
                disabled={savingBookmark || Boolean(bookmarksLoadError)}
                onClick={() =>
                  toggleBookmark(
                    failedBookmark.bookmark,
                    failedBookmark.bookmarked,
                  )
                }
                type="button"
              >
                Retry saving bookmark
              </button>
            )}
          </div>
        )}
        {bookmarksObservationWarning && (
          <div className="bookmark-error" role="alert">
            <p>
              Bookmark matching could not be refreshed:{" "}
              {bookmarksObservationWarning} Check local storage, then retry the
              search or reopen the model.
            </p>
            <button
              className="button-secondary button-small"
              onClick={() => setBookmarksObservationWarning(null)}
              type="button"
            >
              Dismiss warning
            </button>
          </div>
        )}

        {mode === "bookmarks" && (
          <ModelBookmarks
            controls={bookmarkControls}
            isSelected={(bookmark) =>
              sameSelection(selection, bookmarkSelection(bookmark, imports))
            }
            hiddenCivitaiIds={new Set(hiddenCivitai.keys())}
            hideAllCivitai={hideAllCivitai}
            onOpenSettings={onOpenSettings}
            onSelect={(bookmark, trigger) =>
              select(bookmarkSelection(bookmark, imports), trigger)
            }
            showMature={showMatureCatalogResults}
            unavailable={Boolean(bookmarksLoadError)}
          />
        )}

        {mode === "library" && (
          <section aria-label="My models" className="library">
            <div className="library-toolbar">
              <div className="library-toolbar-group">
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
              </div>
              <div className="library-toolbar-group">
                <SortSelect
                  label="Sort files"
                  onChange={setFileSort}
                  options={fileSortOptions}
                  value={fileSort}
                />
                {refreshButton}
              </div>
            </div>
            <p className="muted-copy library-intro">
              Downloads are grouped by their source model page. Open a page to
              inspect its files and local actions. Imported files and files
              without a known source remain listed individually. You can also
              drop model files onto this window.
            </p>

            <div className="model-list-scroll">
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
                        No extra disk space. Moving or deleting the original
                        makes it unavailable.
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
              {libraryWarning && (
                <p className="dependency-notice" role="status">
                  {libraryWarning}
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
                          <span
                            className="library-name"
                            title={job.displayName}
                          >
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
                          {(active || retryable) &&
                            job.status !== "cancelling" && (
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

              <LibraryGroup title="Files">
                {imports === null && !libraryError && (
                  <li className="library-message">
                    <p role="status">Loading local files…</p>
                  </li>
                )}
                {imports?.length === 0 && (
                  <li className="library-message">
                    No files yet. Import files from this computer or find a
                    model to download.
                  </li>
                )}
                {sortEntries(
                  [
                    ...libraryEntries.map(({ page, files, addedAt }) => ({
                      name: page.displayName,
                      sizeBytes: files.reduce(
                        (sum, item) => sum + item.sizeBytes,
                        0,
                      ),
                      addedAt,
                      rank: page.kind === "huggingface" ? 0 : 1,
                      render: () => {
                        const next = bookmarkSelection(page, imports);
                        return (
                          <SelectableRow
                            badge={
                              page.kind === "huggingface"
                                ? "Hugging Face"
                                : "CivitAI"
                            }
                            bookmark={page}
                            bookmarkControls={bookmarkControls}
                            key={`${page.kind}:${page.modelId}`}
                            name={page.displayName}
                            onSelect={(trigger) => select(next, trigger)}
                            selected={sameSelection(selection, next)}
                            size={formatBytes(
                              files.reduce(
                                (sum, item) => sum + item.sizeBytes,
                                0,
                              ),
                            )}
                            status={`${files.length} local ${files.length === 1 ? "file" : "files"}`}
                            tone="muted"
                          />
                        );
                      },
                    })),
                    ...(imports ?? [])
                      .filter((item) => !groupedPaths.has(item.sourcePath))
                      .map((item) => ({
                        name: item.displayName,
                        sizeBytes: item.sizeBytes,
                        addedAt: item.addedAt,
                        rank: isDownloadedFile(item) ? 2 : 3,
                        render: () => {
                          const usedBy = recipesUsingFile(item, recipes, plans);
                          const next: Selection = {
                            kind: "file",
                            sourcePath: item.sourcePath,
                          };
                          return (
                            <SelectableRow
                              badge={
                                isDownloadedFile(item)
                                  ? "Downloaded"
                                  : "Imported"
                              }
                              bookmarkControls={bookmarkControls}
                              key={item.sourcePath}
                              name={item.displayName}
                              onSelect={(trigger) => select(next, trigger)}
                              selected={
                                sameSelection(selection, next) ||
                                focusedSourcePath === item.sourcePath
                              }
                              size={formatBytes(item.sizeBytes)}
                              status={fileStatusLabel(item, usedBy)}
                              tone={fileState(item, usedBy)}
                            />
                          );
                        },
                      })),
                  ].map((entry, order) => ({ ...entry, order })),
                  fileSort,
                ).map((entry) => entry.render())}
              </LibraryGroup>
            </div>
          </section>
        )}

        {mode === "setups" && (
          <section aria-label="Setups" className="library">
            <div className="library-toolbar">
              <div className="library-toolbar-group">
                <button
                  className="button-secondary"
                  type="button"
                  ref={newSetupButton}
                  onClick={() => setSetupEditorTarget({ modelId: null })}
                >
                  New setup
                </button>
              </div>
              <div className="library-toolbar-group">
                <SortSelect
                  label="Sort setups"
                  onChange={setSetupSort}
                  options={setupSortOptions}
                  value={setupSort}
                />
                {refreshButton}
              </div>
            </div>
            <p className="muted-copy library-intro">
              A setup lists the files a model needs and the settings it uses.
              Open one to check its files, download what is missing, or create
              an image.
            </p>

            <div className="model-list-scroll">
              <LibraryGroup title="All setups">
                {setupsError && (
                  <li className="library-message">
                    <p className="dependency-error" role="alert">
                      {setupsError}
                    </p>
                    <button
                      className="button-secondary"
                      type="button"
                      onClick={() => onFilesChanged()}
                    >
                      Retry saved setups
                    </button>
                  </li>
                )}
                {!setupSnapshot && !setupsError && (
                  <li className="library-message">
                    <p role="status">Loading saved setups…</p>
                  </li>
                )}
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
                    No bundled models are available. You can still import or
                    find one.
                  </li>
                )}
                {sortEntries(
                  [
                    ...(setupSnapshot?.setups ?? []).map((saved) => {
                      const model = customModels.find(
                        (item) =>
                          item.id === `custom:${saved.id}:${saved.revision}`,
                      );
                      return {
                        name: saved.configuration.name,
                        sizeBytes: model?.weightBytes ?? null,
                        rank: model?.readiness === "ready" ? 0 : 1,
                        render: () => {
                          const next: Selection = {
                            kind: "custom",
                            id: saved.id,
                          };
                          const template = setupSnapshot
                            ? matchingTemplate(
                                saved.configuration,
                                setupSnapshot.templates,
                              )
                            : undefined;
                          return (
                            <SelectableRow
                              key={`custom:${saved.id}`}
                              badge="Custom"
                              name={saved.configuration.name}
                              subtitle={
                                saved.configuration.subtitle ||
                                `Based on ${template?.displayName ?? saved.configuration.profile.id}`
                              }
                              onSelect={(trigger) => select(next, trigger)}
                              selected={sameSelection(selection, next)}
                              size={formatBytes(model?.weightBytes ?? null)}
                              status={
                                model?.readiness === "ready"
                                  ? "Ready"
                                  : "Needs review"
                              }
                              tone={
                                model?.readiness === "ready"
                                  ? "complete"
                                  : "muted"
                              }
                              actions={setupRowActions(
                                `custom:${saved.id}`,
                                saved.configuration.name,
                                saved.configuration,
                                saved,
                              )}
                              confirmation={setupRowConfirmation(
                                `custom:${saved.id}`,
                              )}
                            />
                          );
                        },
                      };
                    }),
                    ...(recipes ?? []).map((recipe) => ({
                      name: recipe.displayName,
                      sizeBytes: planTotalBytes(plans[recipe.id]),
                      rank:
                        plans[recipe.id]?.status === "complete"
                          ? 0
                          : plans[recipe.id]
                            ? 1
                            : 2,
                      render: () => {
                        const next: Selection = {
                          kind: "recipe",
                          id: recipe.id,
                        };
                        const template = setupSnapshot?.templates.find(
                          (item) => item.modelId === `setup:${recipe.id}`,
                        );
                        return (
                          <SelectableRow
                            badge="Setup"
                            key={recipe.id}
                            name={recipe.displayName}
                            subtitle={recipeSubtitle(recipe)}
                            onSelect={(trigger) => select(next, trigger)}
                            selected={sameSelection(selection, next)}
                            size={formatBytes(planTotalBytes(plans[recipe.id]))}
                            status={planStatusLabel(plans[recipe.id])}
                            tone={plans[recipe.id]?.status ?? "muted"}
                            actions={setupRowActions(
                              `setup:${recipe.id}`,
                              recipe.displayName,
                              template
                                ? {
                                    ...template.configuration,
                                    name: recipe.displayName,
                                    subtitle: recipeSubtitle(recipe),
                                    description: recipeDescription(recipe),
                                  }
                                : undefined,
                            )}
                            confirmation={setupRowConfirmation(
                              `setup:${recipe.id}`,
                            )}
                          />
                        );
                      },
                    })),
                  ].map((entry, order) => ({ ...entry, order })),
                  setupSort,
                ).map((entry) => entry.render())}
              </LibraryGroup>
            </div>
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
              <details
                className="model-type-filter"
                ref={filter}
                onKeyDown={(event) => {
                  if (event.key === "Escape" && filter.current?.open) {
                    event.preventDefault();
                    filter.current.open = false;
                    filter.current.querySelector("summary")?.focus();
                  }
                }}
              >
                <summary>
                  <svg
                    aria-hidden="true"
                    viewBox="0 0 20 20"
                    fill="none"
                    stroke="currentColor"
                    strokeWidth="1.5"
                  >
                    <path d="M3 5h14M5 10h10M7 15h6" />
                  </svg>
                  <span>
                    File types:{" "}
                    {searchTypes.length
                      ? `${searchTypes.length} selected`
                      : "All"}
                  </span>
                  <svg
                    className="filter-chevron"
                    aria-hidden="true"
                    viewBox="0 0 20 20"
                    fill="none"
                    stroke="currentColor"
                    strokeWidth="1.5"
                  >
                    <path d="m6 8 4 4 4-4" />
                  </svg>
                </summary>
                <fieldset disabled={searching}>
                  <legend className="visually-hidden">File types</legend>
                  <div className="model-filter-heading">
                    Include any of these types
                  </div>
                  {(
                    [
                      ["checkpoint", "Checkpoint"],
                      ["diffusion-model", "Diffusion model"],
                      ["text-encoder", "Text encoder"],
                      ["vae", "VAE"],
                      ["lora", "LoRA"],
                    ] as const
                  ).map(([type, label]) => (
                    <label key={type}>
                      <input
                        type="checkbox"
                        checked={searchTypes.includes(type)}
                        onChange={(event) => {
                          setSearchTypes((types) =>
                            event.target.checked
                              ? [...types, type]
                              : types.filter((value) => value !== type),
                          );
                          setResults(null);
                          setSearchErrors([]);
                          setMatureHidden(false);
                        }}
                      />{" "}
                      {label}
                    </label>
                  ))}
                  <div className="model-filter-footer">
                    <span>No selection includes all supported categories.</span>
                    <button
                      className="link-button"
                      type="button"
                      disabled={!searchTypes.length}
                      onClick={() => {
                        setSearchTypes([]);
                        setResults(null);
                        setSearchErrors([]);
                        setMatureHidden(false);
                      }}
                    >
                      Clear
                    </button>
                  </div>
                </fieldset>
              </details>
              <button
                className="button-primary"
                disabled={searching}
                type="submit"
              >
                {searching ? "Searching…" : "Search"}
              </button>
            </form>
            <div className="model-search-guidance">
              <p className="model-search-hint" id="model-search-source">
                Searching Hugging Face and CivitAI. Match any selected file
                type.
              </p>
              <InfoPopover
                id="catalog-coverage"
                label="Catalog coverage and limitations"
                guidanceLabel="Catalog coverage and limitations"
              >
                {() => (
                  <>
                    <strong>Catalog coverage and limitations</strong>
                    <span>
                      Types are discovery hints, not compatibility guarantees.
                      No selection includes all supported categories.
                    </span>
                    <span>
                      Hugging Face inspects at most 20 repositories and 12
                      bounded metadata/header reads; unidentified repositories
                      are omitted.
                    </span>
                    <span>
                      CivitAI supports Checkpoint, VAE and LoRA types only, not
                      separate diffusion models or text encoders. Check files
                      and permissions before downloading.
                    </span>
                  </>
                )}
              </InfoPopover>
            </div>
            <div className="model-list-scroll">
              {(matureHidden || results !== null) &&
                !showMatureCatalogResults && (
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
              {visibleResults && (
                <p className="model-count" role="status">
                  {visibleResults.length} results returned
                </p>
              )}
              {visibleResults?.length === 0 && (
                <p className="catalog-empty">
                  No models matched. Try a different name or creator.
                </p>
              )}
              {visibleResults && visibleResults.length > 0 && (
                <ul className="model-search-results">
                  {visibleResults.map((result) => {
                    const next: Selection =
                      result.source === "hf"
                        ? { kind: "hf", modelId: result.model.id }
                        : { kind: "civitai", modelId: result.model.id };
                    return (
                      <li className="bookmark-row" key={result.key}>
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
                              <span className="search-result-meta">
                                <span>by {result.model.id.split("/")[0]}</span>
                                <span>
                                  {result.model.baseModel ??
                                    "Family not declared"}
                                </span>
                                <span className="model-source">
                                  Hugging Face
                                </span>
                              </span>
                            </div>
                          ) : (
                            <div>
                              <strong>{result.model.name}</strong>
                              <span className="search-result-meta">
                                <span>
                                  {result.model.creator
                                    ? `by ${result.model.creator}`
                                    : "Creator not listed"}
                                </span>
                                <span>
                                  {result.model.versions[0]?.baseModel ??
                                    "Family not declared"}
                                </span>
                                <span className="model-source">CivitAI</span>
                                {result.model.kind === "lora" && (
                                  <span>LoRA</span>
                                )}
                              </span>
                            </div>
                          )}
                        </button>
                        <BookmarkButton
                          bookmark={
                            result.source === "hf"
                              ? huggingFaceBookmark(result.model)
                              : civitaiBookmark(result.model)
                          }
                          controls={bookmarkControls}
                        />
                      </li>
                    );
                  })}
                </ul>
              )}
            </div>
          </section>
        )}
      </section>

      <section
        aria-label="Model details"
        className="model-browser-detail"
        ref={detailPane}
      >
        {selectedCustom && setupsError && (
          <p className="dependency-error" role="alert">
            {setupsError}
          </p>
        )}
        {selection &&
          mode !== "library" &&
          [queueError, queueListenerError, libraryError]
            .filter(Boolean)
            .map((message) => (
              <p className="dependency-error" key={message} role="alert">
                {message}
              </p>
            ))}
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
            capabilityCache={capabilityCache}
            capabilitiesEnabled={active && mode === "setups"}
            onManage={() =>
              setSetupEditorTarget({ modelId: `setup:${selectedRecipe.id}` })
            }
            defaults={
              setupSnapshot?.templates.find(
                (item) => item.modelId === `setup:${selectedRecipe.id}`,
              )?.configuration.defaults
            }
            fileControls={fileControls}
            hardwareFit={hardwareFit}
            imports={imports}
            key={selectedRecipe.id}
            onClose={() => setSelection(null)}
            onCreate={(sample) =>
              onCreate(`setup:${selectedRecipe.id}`, sample)
            }
            onOpenSettings={onOpenSettings}
            onOpenFile={(sourcePath, source) => {
              if (source) {
                openFileFromSetup({
                  kind: "hf",
                  modelId: source.repo_id,
                  focusedFile: { sourcePath, remotePath: source.file },
                });
                return;
              }
              const file = imports?.find(
                (item) => item.sourcePath === sourcePath,
              );
              const link = bookmarks?.links.find(
                (item) =>
                  item.sha256.toLowerCase() === file?.sha256?.toLowerCase(),
              );
              if (link) {
                openFileFromSetup(
                  link.kind === "huggingface"
                    ? {
                        kind: "hf",
                        modelId: link.modelId,
                        focusedFile: { sourcePath },
                      }
                    : {
                        kind: "civitai",
                        modelId: Number(link.modelId),
                        focusedFile: { sourcePath },
                      },
                );
              } else {
                openFileFromSetup({ kind: "file", sourcePath });
              }
            }}
            onQueued={(job) => onQueued([job])}
            onRefreshPlan={() => void refreshPlan(selectedRecipe.id)}
            plan={plans[selectedRecipe.id]}
            planError={planErrors[selectedRecipe.id] ?? null}
            recipe={selectedRecipe}
          />
        )}
        {selectedCustom && (
          <CustomSetupDetail
            capabilityCache={capabilityCache}
            capabilitiesEnabled={active && mode === "setups"}
            key={selectedCustom.id}
            saved={selectedCustom}
            template={
              setupSnapshot
                ? matchingTemplate(
                    selectedCustom.configuration,
                    setupSnapshot.templates,
                  )
                : undefined
            }
            imports={imports}
            onManage={() =>
              setSetupEditorTarget({
                modelId: `custom:${selectedCustom.id}:${selectedCustom.revision}`,
              })
            }
            onClose={() => setSelection(null)}
            onCreate={(sample) =>
              onCreate(
                `custom:${selectedCustom.id}:${selectedCustom.revision}`,
                sample,
              )
            }
            onOpenFile={(sourcePath) =>
              openFileFromSetup({ kind: "file", sourcePath })
            }
          />
        )}
        {selection?.kind === "custom" && !selectedCustom && (
          <p className="dependency-error" role="status">
            {setupsError ??
              "This saved setup is no longer available. Reload the Setups list."}
          </p>
        )}
        {selection?.kind === "recipe" &&
          !selectedRecipe &&
          recipes &&
          selectedSaved?.kind === "recipe" && (
            <UnavailableBookmarkDetail
              bookmark={selectedSaved}
              bookmarkControls={bookmarkControls}
              onClose={() => setSelection(null)}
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
              notify(message);
              void refreshImports();
              onFilesChanged();
            }}
            removalBlocked={transferActive}
            usedBy={recipesUsingFile(selectedFile, recipes, plans)}
          />
        )}
        {selection?.kind === "file" &&
          imports &&
          !selectedFile &&
          (selectedSaved?.kind === "local" ? (
            <UnavailableBookmarkDetail
              bookmark={selectedSaved}
              bookmarkControls={bookmarkControls}
              onClose={() => setSelection(null)}
            />
          ) : (
            <p className="muted-copy">This file is no longer in My models.</p>
          ))}
        {selection?.kind === "hf" && selectedHuggingFaceBookmark && (
          <HuggingFaceDetail
            fileControls={fileControls}
            bookmark={selectedHuggingFaceBookmark}
            bookmarkControls={bookmarkControls}
            catalogCredentialAvailable={catalogCredentialAvailable}
            imports={imports}
            key={selection.modelId}
            modelId={selection.modelId}
            onClose={() => setSelection(null)}
            onCatalogObserved={catalogObserved}
            onOpenSettings={onOpenSettings}
            onQueued={onQueued}
          />
        )}
        {selection?.kind === "civitai" && civitaiHidden && (
          <article className="detail-card">
            <div className="detail-heading">
              <h2>CivitAI model</h2>
              <CloseDetails onClose={() => setSelection(null)} />
            </div>
            <p role="alert">
              This model is hidden by your mature-content setting.{" "}
              {hiddenCivitai.get(String(selection.modelId))}
            </p>
          </article>
        )}
        {selection?.kind === "civitai" && !civitaiHidden && (
          <CivitaiDetail
            fileControls={fileControls}
            bookmark={selectedCivitaiBookmark}
            bookmarkControls={bookmarkControls}
            blurMatureImages={blurMatureImages}
            imports={imports}
            key={`${selection.modelId}:${showMatureCatalogResults ? "mature" : "safe"}`}
            modelId={selection.modelId}
            onClose={() => setSelection(null)}
            onCatalogObserved={catalogObserved}
            onMatureHidden={hideCivitai}
            onMaturityObservationStart={startCivitaiObservation}
            onMaturityObserved={observeCivitaiMaturity}
            onOpenSettings={onOpenSettings}
            onQueued={onQueued}
            onRerunExample={onRerunExample}
            showMature={showMatureCatalogResults}
          />
        )}
      </section>
      {active && setupEditorTarget && (
        <SetupEditor
          initialModelId={setupEditorTarget.modelId}
          initialSubtitle={
            editorRecipe ? recipeSubtitle(editorRecipe) : undefined
          }
          initialDescription={
            editorRecipe ? recipeDescription(editorRecipe) : undefined
          }
          onClose={closeSetupEditor}
          onSaved={setupSaved}
          onGenerated={onGenerated}
          onOpenModels={(modelId) => {
            pendingEditorSelection.current = undefined;
            setSetupEditorTarget(null);
            setMode(modelId.startsWith("setup:") ? "setups" : "library");
            setRevealRequest((request) => request + 1);
            if (modelId.startsWith("setup:")) {
              setSelection({ kind: "recipe", id: modelId.slice(6) });
            } else {
              const file = imports?.find(
                (item) => `file:${item.sha256}` === modelId,
              );
              setSelection(
                file ? { kind: "file", sourcePath: file.sourcePath } : null,
              );
              if (!file)
                setLibraryWarning(
                  "The base file is no longer available in My models.",
                );
            }
          }}
        />
      )}
    </div>
  );
}

function SortSelect<T extends string>({
  label,
  value,
  options,
  onChange,
}: {
  label: string;
  value: T;
  options: { value: T; label: string }[];
  onChange: (value: T) => void;
}) {
  return (
    <label className="library-sort">
      <span>Sort by</span>
      <select
        aria-label={label}
        onChange={(event) => onChange(event.target.value as T)}
        value={value}
      >
        {options.map((option) => (
          <option key={option.value} value={option.value}>
            {option.label}
          </option>
        ))}
      </select>
    </label>
  );
}

function LibraryGroup({
  title,
  children,
  actions,
}: {
  title: string;
  children: ReactNode;
  actions?: ReactNode;
}) {
  return (
    <section aria-label={title} className="library-group">
      <div className="section-heading">
        <h3>{title}</h3>
        {actions}
      </div>
      <ul className="library-list">{children}</ul>
    </section>
  );
}

function SelectableRow({
  name,
  subtitle,
  badge,
  bookmark,
  bookmarkControls,
  status,
  tone,
  size,
  selected,
  onSelect,
  actions,
  confirmation,
}: {
  name: string;
  subtitle?: string;
  badge: string;
  bookmark?: ModelBookmark;
  bookmarkControls?: BookmarkControls;
  status: string;
  tone: string;
  size: string;
  selected: boolean;
  onSelect: (trigger: HTMLButtonElement) => void;
  actions?: ReactNode;
  confirmation?: ReactNode;
}) {
  return (
    <li className={`bookmark-row${actions ? " setup-library-row" : ""}`}>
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
          {subtitle && (
            <span className="library-subtitle" title={subtitle}>
              {subtitle}
            </span>
          )}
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
      {bookmark && bookmarkControls && (
        <BookmarkButton bookmark={bookmark} controls={bookmarkControls} />
      )}
      {actions && <div className="setup-row-actions">{actions}</div>}
      {confirmation}
    </li>
  );
}
