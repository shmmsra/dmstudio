import {
  useCallback,
  useEffect,
  useRef,
  useState,
  type FormEvent,
} from "react";
import { isTauri } from "@tauri-apps/api/core";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import {
  confirmDependencyDownload,
  DependencyRequestError,
  downloadHuggingFaceFile,
  getHuggingFaceModel,
  getDependencyPlan,
  importLocalModels,
  listLocalImports,
  listPartialDownloads,
  listCatalogRecipes,
  onDependencyDownloadProgress,
  openHuggingFaceModelPage,
  revealLocalModelFile,
  reviewLocalFileRemoval,
  removeLocalFile,
  removePartialDownload,
  searchHuggingFaceModels,
  type CatalogRecipe,
  type DependencyDownloadProgress,
  type DependencyPlan,
  type DependencyRole,
  type DependencyStatus,
  type HardwareFitResponse,
  type HuggingFaceModel,
  type LocalImport,
  type PartialDownload,
  type FileRemovalReview,
} from "./core";

function formatBytes(bytes: number | null): string {
  if (bytes === null) {
    return "Unknown size";
  }
  if (bytes >= 1024 ** 3) {
    return `${(bytes / 1024 ** 3).toFixed(2)} GiB`;
  }
  return `${(bytes / 1024 ** 2).toFixed(1)} MiB`;
}

function formatMemory(bytes: number): string {
  return `${(bytes / 1024 ** 3).toFixed(1)} GiB`;
}

const roleLabels: Record<DependencyRole, string> = {
  checkpoint: "Full checkpoint",
  "diffusion-model": "Diffusion model",
  "text-encoder": "Text encoder",
  vae: "VAE",
};

const statusLabels: Record<DependencyStatus, string> = {
  cached: "Stored locally",
  downloadable: "Needs download",
  uncertain: "Compatibility uncertain",
  ambiguous: "Ambiguous",
  unresolved: "Unresolved",
};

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

function errorMessage(error: unknown): string {
  return error instanceof DependencyRequestError || error instanceof Error
    ? error.message
    : "The dependency request failed.";
}

function formatImportStatus(item: LocalImport): string {
  if (item.status === "detected") {
    return `Detected ${item.architecture ?? "supported model"}`;
  }
  if (item.status === "ambiguous") {
    return "Could not identify model confidently";
  }
  return "Unsupported or unrecognized file";
}

function isNonCommercialLicense(license: string | null): boolean {
  return (
    license !== null &&
    (/non[- ]commercial/i.test(license) || /(^|[-_])nc([-_.]|$)/i.test(license))
  );
}

function hasResolverDownloadFormat(filePath: string): boolean {
  return /\.(safetensors|gguf)$/i.test(filePath);
}

function ModelDiscovery({
  recipes,
  onSelectRecipe,
  catalogCredentialAvailable,
  onOpenSettings,
  onFilesChanged,
}: {
  recipes: CatalogRecipe[] | null;
  onSelectRecipe: (recipeId: string) => void;
  catalogCredentialAvailable: boolean | null;
  onOpenSettings: () => void;
  onFilesChanged: () => void;
}) {
  const [imports, setImports] = useState<LocalImport[] | null>(null);
  const [importing, setImporting] = useState(false);
  const [copyIntoStore, setCopyIntoStore] = useState(false);
  const [importError, setImportError] = useState<string | null>(null);
  const [libraryError, setLibraryError] = useState<string | null>(null);
  const [partials, setPartials] = useState<PartialDownload[] | null>(null);
  const [partialError, setPartialError] = useState<string | null>(null);
  const [removal, setRemoval] = useState<
    | { kind: "partial"; item: PartialDownload }
    | { kind: "file"; review: FileRemovalReview }
    | null
  >(null);
  const [removalBusy, setRemovalBusy] = useState(false);
  const [removalNotice, setRemovalNotice] = useState<string | null>(null);
  const [cancelRequested, setCancelRequested] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  const [models, setModels] = useState<HuggingFaceModel[] | null>(null);
  const [selectedModelId, setSelectedModelId] = useState<string | null>(null);
  const [selectedModel, setSelectedModel] = useState<HuggingFaceModel | null>(
    null,
  );
  const [credentialAvailable, setCredentialAvailable] = useState(false);
  const [loadingDetails, setLoadingDetails] = useState(false);
  const [searching, setSearching] = useState(false);
  const [catalogError, setCatalogError] = useState<string | null>(null);
  const [selectedFilePaths, setSelectedFilePaths] = useState<string[]>([]);
  const [confirmedFile, setConfirmedFile] = useState(false);
  const [downloadingFile, setDownloadingFile] = useState(false);
  const [fileProgress, setFileProgress] =
    useState<DependencyDownloadProgress | null>(null);
  const [downloadNotices, setDownloadNotices] = useState<string[]>([]);
  const [activeFilePath, setActiveFilePath] = useState<string | null>(null);
  const [batchProgress, setBatchProgress] = useState({
    completed: 0,
    total: 0,
  });
  const accessAvailable = catalogCredentialAvailable ?? credentialAvailable;
  const importDisclosure = useRef<HTMLDetailsElement>(null);
  const selectedResult = useRef<HTMLButtonElement | null>(null);
  const detailHeading = useRef<HTMLHeadingElement>(null);
  const detailRequest = useRef(0);
  const importsRequest = useRef(0);
  const partialsRequest = useRef(0);
  const removalHeading = useRef<HTMLHeadingElement>(null);

  const refreshPartials = useCallback(() => {
    const request = ++partialsRequest.current;
    return listPartialDownloads()
      .then((response) => {
        if (request !== partialsRequest.current) return;
        setPartials(response.downloads);
        setPartialError(null);
        if (cancelRequested) {
          const remaining = response.downloads.find(
            (item) => item.id === cancelRequested,
          );
          if (!remaining) {
            setCancelRequested(null);
            setRemovalNotice(
              "The transfer stopped and its partial data was deleted.",
            );
            onFilesChanged();
          } else if (remaining.state === "partial") {
            setCancelRequested(null);
            setRemovalNotice(null);
            setLibraryError(
              "The transfer stopped, but partial data remains. Delete the partial download to retry cleanup.",
            );
          }
        }
      })
      .catch((error: unknown) => {
        if (request === partialsRequest.current)
          setPartialError(errorMessage(error));
      });
  }, [cancelRequested, onFilesChanged]);

  useEffect(() => {
    void refreshPartials();
    const timer = window.setInterval(() => void refreshPartials(), 1000);
    window.addEventListener("focus", refreshPartials);
    return () => {
      window.clearInterval(timer);
      window.removeEventListener("focus", refreshPartials);
      partialsRequest.current += 1;
    };
  }, [refreshPartials]);

  useEffect(() => {
    if (removal) removalHeading.current?.focus();
  }, [removal]);

  useEffect(() => {
    if (importError && importDisclosure.current) {
      importDisclosure.current.open = true;
    }
  }, [importError]);

  useEffect(() => {
    if (selectedModel) {
      detailHeading.current?.focus();
    }
  }, [selectedModel]);

  useEffect(() => {
    if (selectedModelId === null) {
      selectedResult.current?.focus();
    }
  }, [selectedModelId]);

  const refreshImports = async () => {
    const request = ++importsRequest.current;
    try {
      const response = await listLocalImports();
      if (request === importsRequest.current) {
        setImports(response.imports);
        setLibraryError(null);
      }
    } catch (error: unknown) {
      if (request === importsRequest.current) {
        setLibraryError(errorMessage(error));
      }
    }
  };

  useEffect(() => {
    let active = true;
    const load = () => {
      const request = ++importsRequest.current;
      void listLocalImports()
        .then((response) => {
          if (active && request === importsRequest.current) {
            setImports(response.imports);
            setLibraryError(null);
          }
        })
        .catch((error: unknown) => {
          if (active && request === importsRequest.current) {
            setLibraryError(errorMessage(error));
          }
        });
    };
    load();
    window.addEventListener("focus", load);
    return () => {
      active = false;
      window.removeEventListener("focus", load);
      importsRequest.current += 1;
      detailRequest.current += 1;
    };
  }, []);

  useEffect(() => {
    if (!isTauri()) {
      return;
    }
    let active = true;
    let unlisten: (() => void) | undefined;
    void getCurrentWebview()
      .onDragDropEvent((event) => {
        if (event.payload.type !== "drop") {
          return;
        }
        if (importDisclosure.current) {
          importDisclosure.current.open = true;
        }
        setImporting(true);
        setImportError(null);
        void importLocalModels(event.payload.paths, copyIntoStore)
          .then((response) => {
            setImports(response.imports);
            onFilesChanged();
          })
          .catch((error: unknown) => setImportError(errorMessage(error)))
          .finally(() => setImporting(false));
      })
      .then((stopListening) => {
        if (active) {
          unlisten = stopListening;
        } else {
          stopListening();
        }
      })
      .catch((error: unknown) => {
        if (active) {
          setImportError(errorMessage(error));
        }
      });
    return () => {
      active = false;
      unlisten?.();
    };
  }, [copyIntoStore, onFilesChanged]);

  const reviewRemoval = async (item: LocalImport) => {
    setRemovalBusy(true);
    setLibraryError(null);
    setRemovalNotice(null);
    try {
      setRemoval({
        kind: "file",
        review: await reviewLocalFileRemoval(item.sourcePath),
      });
    } catch (error: unknown) {
      setLibraryError(errorMessage(error));
    } finally {
      setRemovalBusy(false);
    }
  };

  const confirmRemoval = async () => {
    if (!removal || removalBusy) return;
    setRemovalBusy(true);
    setLibraryError(null);
    try {
      if (removal.kind === "partial") {
        await removePartialDownload(removal.item.id);
        if (removal.item.state !== "partial") {
          setCancelRequested(removal.item.id);
          setRemovalNotice(
            "Cancellation requested. Waiting for the transfer to stop and discard partial data.",
          );
        } else {
          setRemovalNotice("Partial download deleted.");
        }
      } else {
        await removeLocalFile(removal.review);
        setRemovalNotice(
          removal.review.managed
            ? "Downloaded file deleted. Affected setups will need the file again."
            : "Removed from the list. The original file was not deleted.",
        );
        onFilesChanged();
      }
      setRemoval(null);
      await Promise.all([refreshImports(), refreshPartials()]);
    } catch (error: unknown) {
      setLibraryError(errorMessage(error));
    } finally {
      setRemovalBusy(false);
    }
  };

  const search = async (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (searching || downloadingFile) {
      return;
    }
    selectedResult.current = null;
    setSearching(true);
    setCatalogError(null);
    detailRequest.current += 1;
    setSelectedModelId(null);
    setSelectedModel(null);
    setLoadingDetails(false);
    try {
      setModels((await searchHuggingFaceModels(query)).models);
    } catch (error: unknown) {
      setModels(null);
      setCatalogError(errorMessage(error));
    } finally {
      setSearching(false);
    }
  };

  const showModel = async (model: HuggingFaceModel) => {
    const request = ++detailRequest.current;
    setSelectedModelId(model.id);
    setSelectedModel(null);
    setCredentialAvailable(false);
    setSelectedFilePaths([]);
    setConfirmedFile(false);
    setDownloadNotices([]);
    setCatalogError(null);
    setLoadingDetails(true);
    try {
      const response = await getHuggingFaceModel(model.id);
      if (request !== detailRequest.current) {
        return;
      }
      setSelectedModel(response.model);
      setCredentialAvailable(response.credentialAvailable);
    } catch (error: unknown) {
      if (request === detailRequest.current) {
        setCatalogError(errorMessage(error));
      }
    } finally {
      if (request === detailRequest.current) {
        setLoadingDetails(false);
      }
    }
  };

  const localFileForChecksum = (sha256: string | null) =>
    sha256
      ? imports?.find((item) => item.available && item.sha256 === sha256)
      : undefined;
  const selectedFiles =
    selectedModel?.files.filter(
      (file) =>
        selectedFilePaths.includes(file.path) &&
        !localFileForChecksum(file.sha256),
    ) ?? [];
  const selectedBytes = selectedFiles.reduce<number | null>(
    (total, file) =>
      total === null || file.sizeBytes === null ? null : total + file.sizeBytes,
    0,
  );

  const downloadSelectedFiles = async () => {
    if (
      !selectedModel ||
      !selectedFiles.length ||
      !confirmedFile ||
      downloadingFile ||
      (selectedModel.gated && !accessAvailable)
    ) {
      return;
    }
    setDownloadingFile(true);
    setFileProgress(null);
    setCatalogError(null);
    setDownloadNotices([]);
    setBatchProgress({ completed: 0, total: selectedFiles.length });
    let activePath: string | null = null;
    let unlisten:
      Awaited<ReturnType<typeof onDependencyDownloadProgress>> | undefined;
    try {
      unlisten = await onDependencyDownloadProgress((progress) => {
        if (progress.requirementId === activePath) {
          setFileProgress(progress);
        }
      });
      for (const file of selectedFiles) {
        activePath = file.path;
        setActiveFilePath(file.path);
        setFileProgress(null);
        let imported: LocalImport;
        try {
          ({ imported } = await downloadHuggingFaceFile(selectedModel, file));
        } catch (error: unknown) {
          throw new DependencyRequestError(
            `${file.path}: ${errorMessage(error)}`,
          );
        }
        setImports((existing) => {
          const importsWithoutDuplicate = (existing ?? []).filter(
            (item) => item.sourcePath !== imported.sourcePath,
          );
          return [...importsWithoutDuplicate, imported];
        });
        setDownloadNotices((existing) => [
          ...existing,
          `Downloaded and inspected ${imported.displayName}. ${formatImportStatus(imported)}.`,
        ]);
        setSelectedFilePaths((existing) =>
          existing.filter((path) => path !== file.path),
        );
        setBatchProgress((existing) => ({
          ...existing,
          completed: existing.completed + 1,
        }));
      }
    } catch (error: unknown) {
      setCatalogError(errorMessage(error));
    } finally {
      unlisten?.();
      await refreshImports();
      setDownloadingFile(false);
      setConfirmedFile(false);
      setActiveFilePath(null);
      await refreshPartials();
      onFilesChanged();
    }
  };

  return (
    <section
      aria-labelledby="model-discovery-title"
      className="model-discovery"
    >
      <div className="section-heading">
        <h2 id="model-discovery-title">Find a model</h2>
        <span className="model-count">Connected source: Hugging Face</span>
      </div>
      <details className="local-import-disclosure" ref={importDisclosure}>
        <summary>Import local models</summary>
        <section aria-label="Local import" className="discovery-card">
          <h3>Use models already on your computer</h3>
          <p>
            Already have a model? Drop its files or folder anywhere in this
            window to identify it and add it to your local library. Originals
            stay where they are; unsupported and ambiguous files are listed with
            their status.
          </p>
          <label className="copy-import-option" htmlFor="local-import-mode">
            File storage
            <select
              id="local-import-mode"
              onChange={(event) =>
                setCopyIntoStore(event.target.value === "copy")
              }
              value={copyIntoStore ? "copy" : "original"}
            >
              <option value="original">Keep the original file in place</option>
              <option value="copy">
                Also copy detected files into managed storage
              </option>
            </select>
          </label>
          {importing && <p role="status">Inspecting local model files…</p>}
          {importError && (
            <p className="dependency-error" role="alert">
              {importError}
            </p>
          )}
        </section>
      </details>

      <div
        className="model-browser"
        data-detail-open={selectedModelId !== null}
      >
        <section aria-label="Search results" className="model-browser-results">
          <form
            className="model-search"
            onSubmit={(event) => void search(event)}
          >
            <label htmlFor="hugging-face-query">Search models</label>
            <input
              autoComplete="off"
              autoCorrect="off"
              autoCapitalize="off"
              spellCheck={false}
              aria-describedby="model-search-source"
              placeholder="Search by model name or creator"
              id="hugging-face-query"
              onChange={(event) => setQuery(event.target.value)}
              value={query}
            />
            <button
              className="button-primary"
              disabled={searching || downloadingFile}
              type="submit"
            >
              {searching ? "Searching…" : "Search"}
            </button>
          </form>
          <p className="model-search-hint" id="model-search-source">
            Search connected catalogs in one place. Currently searching Hugging
            Face.
          </p>
          {catalogError && !selectedModelId && (
            <p className="dependency-error" role="alert">
              {catalogError}
            </p>
          )}
          {models === null && !searching && (
            <p className="catalog-empty">
              Find a model, then choose a result to review its files and
              download options.
            </p>
          )}
          {models && (
            <>
              <p className="model-count" role="status">
                {models.length} results returned
              </p>
              <ul className="model-search-results">
                {models.map((model) => (
                  <li key={model.id}>
                    <button
                      aria-pressed={selectedModelId === model.id}
                      className="model-search-result"
                      disabled={downloadingFile || searching}
                      onClick={(event) => {
                        selectedResult.current = event.currentTarget;
                        void showModel(model);
                      }}
                      type="button"
                    >
                      <div>
                        <strong>{model.id}</strong>
                        <span className="model-source">Hugging Face</span>
                        <span>{model.license ?? "License not declared"}</span>
                        {isNonCommercialLicense(model.license) && (
                          <span className="license-warning">
                            Non-commercial license terms
                          </span>
                        )}
                        {model.gated && <span>Gated access</span>}
                      </div>
                    </button>
                  </li>
                ))}
              </ul>
            </>
          )}
          {models?.length === 0 && (
            <p className="catalog-empty">
              No models matched. Try a different name or creator.
            </p>
          )}
        </section>
        <section
          aria-label="Model details"
          className="model-browser-detail"
          aria-busy={loadingDetails}
        >
          {selectedModelId ? (
            <div className="section-heading">
              <button
                className="button-secondary"
                disabled={downloadingFile}
                type="button"
                onClick={() => {
                  detailRequest.current += 1;
                  setSelectedModelId(null);
                  setSelectedModel(null);
                  setLoadingDetails(false);
                  setCatalogError(null);
                }}
              >
                Back to results
              </button>
              <span className="model-count">Hugging Face</span>
            </div>
          ) : (
            <div className="model-detail-empty">
              <h3>Choose a model</h3>
              <p>
                Files, license terms, and download options appear here. Catalog
                metadata alone does not confirm model support or hardware fit.
              </p>
            </div>
          )}
          {loadingDetails && <p role="status">Loading model details…</p>}
          {catalogError && selectedModelId && (
            <p className="dependency-error" role="alert">
              {catalogError}
            </p>
          )}
          {selectedModel && (
            <div className="hugging-face-detail" aria-live="polite">
              <h3 ref={detailHeading} tabIndex={-1}>
                {selectedModel.id}
              </h3>
              <a
                className="model-platform-link"
                href={`https://huggingface.co/${selectedModel.id}`}
                onClick={(event) => {
                  event.preventDefault();
                  void openHuggingFaceModelPage(selectedModel.id).catch(
                    (error: unknown) => setCatalogError(errorMessage(error)),
                  );
                }}
              >
                View on Hugging Face
              </a>
              <p>
                License: {selectedModel.license ?? "Not declared"}
                {isNonCommercialLicense(selectedModel.license) &&
                  " — non-commercial terms"}
              </p>
              {selectedModel.gated && (
                <p>
                  Access is gated. Sign in with an account approved for this
                  model.
                </p>
              )}
              {selectedModel.gated && !accessAvailable && (
                <div className="catalog-access-required">
                  <p role="status">
                    Save a Hugging Face token authorized for this gated model
                    before selecting a file.
                  </p>
                  <button
                    className="button-secondary"
                    type="button"
                    onClick={onOpenSettings}
                  >
                    Manage access in Settings
                  </button>
                </div>
              )}
              <p>
                Fit: Unknown. Repository metadata is not a hardware measurement.
              </p>
              <h4>Download options</h4>
              {selectedModel.files.length === 0 && (
                <p>No files were listed for this model.</p>
              )}
              <ul className="model-file-list">
                {[...selectedModel.files]
                  .sort(
                    (left, right) =>
                      Number(hasResolverDownloadFormat(right.path)) -
                      Number(hasResolverDownloadFormat(left.path)),
                  )
                  .map((file) => (
                    <li key={file.path}>
                      <label
                        className="model-file-row"
                        data-selected={selectedFilePaths.includes(file.path)}
                        data-disabled={
                          !!localFileForChecksum(file.sha256) ||
                          !selectedModel.revision ||
                          !file.sha256 ||
                          !hasResolverDownloadFormat(file.path) ||
                          (selectedModel.gated && !accessAvailable)
                        }
                      >
                        <input
                          type="checkbox"
                          aria-label={`Select ${file.path} for download`}
                          checked={
                            selectedFilePaths.includes(file.path) &&
                            !localFileForChecksum(file.sha256)
                          }
                          disabled={
                            downloadingFile ||
                            !!localFileForChecksum(file.sha256) ||
                            imports === null ||
                            !selectedModel.revision ||
                            !file.sha256 ||
                            !hasResolverDownloadFormat(file.path) ||
                            (selectedModel.gated && !accessAvailable)
                          }
                          onChange={(event) => {
                            const checked = event.target.checked;
                            setSelectedFilePaths((existing) =>
                              checked
                                ? [...existing, file.path]
                                : existing.filter((path) => path !== file.path),
                            );
                            setConfirmedFile(false);
                            setCatalogError(null);
                            setDownloadNotices([]);
                          }}
                        />
                        <span className="model-file-info">
                          <span className="model-file-name">{file.path}</span>
                          <span className="model-file-metadata">
                            {localFileForChecksum(file.sha256)
                              ? localFileForChecksum(file.sha256)?.relativePath
                                ? "Downloaded"
                                : "Available locally"
                              : imports === null
                                ? "Refresh files to check local availability"
                                : !hasResolverDownloadFormat(file.path)
                                  ? "Only SafeTensors and GGUF downloads are supported."
                                  : !selectedModel.revision || !file.sha256
                                    ? "Verified revision and checksum unavailable"
                                    : `SHA-256 ${file.sha256.slice(0, 12)}`}
                          </span>
                        </span>
                        <span className="model-file-size">
                          {formatBytes(file.sizeBytes)}
                        </span>
                      </label>
                    </li>
                  ))}
              </ul>
              {selectedModel.files.some((file) =>
                localFileForChecksum(file.sha256),
              ) && (
                <a className="model-platform-link" href="#local-library-title">
                  View local files and locations
                </a>
              )}
              {(selectedFiles.length > 0 || downloadingFile) && (
                <div className="hugging-face-confirm">
                  <p>
                    {selectedFiles.length}{" "}
                    {selectedFiles.length === 1 ? "file" : "files"} selected ·{" "}
                    {formatBytes(selectedBytes)}
                  </p>
                  <p>
                    Review the repository license above. Selected files will be
                    pinned to revision{" "}
                    {selectedModel.revision?.slice(0, 12) ?? "unavailable"} and
                    each listed SHA-256 will be verified before local
                    registration.
                  </p>
                  <label>
                    <input
                      checked={confirmedFile}
                      disabled={downloadingFile}
                      onChange={(event) =>
                        setConfirmedFile(event.target.checked)
                      }
                      type="checkbox"
                    />{" "}
                    I reviewed the license and want to download the selected
                    files.
                  </label>
                  <button
                    className="button-primary"
                    disabled={
                      !confirmedFile ||
                      !selectedFiles.length ||
                      downloadingFile ||
                      (selectedModel.gated && !accessAvailable)
                    }
                    onClick={() => void downloadSelectedFiles()}
                    type="button"
                  >
                    {downloadingFile
                      ? fileProgress?.phase === "verifying"
                        ? "Verifying…"
                        : fileProgress?.phase === "saving"
                          ? "Saving…"
                          : "Downloading…"
                      : `Download ${selectedFiles.length} ${selectedFiles.length === 1 ? "file" : "files"}`}
                  </button>
                  {downloadingFile && (
                    <div className="dependency-progress">
                      <p role="status">
                        {batchProgress.completed} of {batchProgress.total} files
                        completed · {activeFilePath}
                      </p>
                      <progress
                        aria-label={
                          fileProgress?.phase === "verifying"
                            ? "Hugging Face file verification progress"
                            : fileProgress?.phase === "saving"
                              ? "Hugging Face file saving progress"
                              : "Hugging Face file download progress"
                        }
                        max={100}
                        value={
                          fileProgress?.phase === "saving"
                            ? undefined
                            : fileProgress?.totalBytes
                              ? Math.min(
                                  100,
                                  (fileProgress.receivedBytes /
                                    fileProgress.totalBytes) *
                                    100,
                                )
                              : undefined
                        }
                      />
                      <span>
                        {fileProgress
                          ? `${formatBytes(fileProgress.receivedBytes)} of ${formatBytes(fileProgress.totalBytes)}`
                          : "Starting download…"}
                      </span>
                    </div>
                  )}
                </div>
              )}
              {downloadNotices.map((notice) => (
                <p className="dependency-notice" role="status" key={notice}>
                  {notice}
                </p>
              ))}
            </div>
          )}
        </section>
      </div>
      <section
        aria-labelledby="local-library-title"
        className="discovery-card local-model-library"
      >
        <div className="section-heading">
          <h2 id="local-library-title" tabIndex={-1}>
            Downloaded &amp; imported files
          </h2>
          <button
            className="button-secondary"
            disabled={importing || downloadingFile}
            onClick={() =>
              void Promise.all([refreshImports(), refreshPartials()])
            }
            type="button"
          >
            Refresh files
          </button>
        </div>
        <p>
          Files saved on this computer. Downloaded files are not necessarily
          ready to generate; review their model setup separately.
        </p>
        {libraryError && (
          <p className="dependency-error" role="alert">
            {libraryError}
          </p>
        )}
        {partialError && (
          <p className="dependency-error" role="alert">
            {partialError}
          </p>
        )}
        {removalNotice && (
          <p className="dependency-notice" role="status">
            {removalNotice}
          </p>
        )}
        {removal && (
          <section
            aria-label="Confirm file removal"
            className="file-removal-confirmation"
          >
            <h3 ref={removalHeading} tabIndex={-1}>
              {removal.kind === "partial"
                ? removal.item.state === "partial"
                  ? "Delete partial download?"
                  : "Cancel and delete partial data?"
                : removal.review.managed
                  ? "Delete this downloaded file?"
                  : "Remove this file from the list?"}
            </h3>
            <p className="local-model-path">
              {removal.kind === "partial"
                ? removal.item.filePath
                : removal.review.filePath}
            </p>
            <p>
              {formatBytes(
                removal.kind === "partial"
                  ? removal.item.receivedBytes
                  : removal.review.sizeBytes,
              )}
              {removal.kind === "file" && !removal.review.managed
                ? " — The original file will not be deleted."
                : " of managed data will be permanently deleted."}
            </p>
            {removal.kind === "file" && (
              <>
                <p>
                  Affected library entries:{" "}
                  {removal.review.affectedModels.join(", ") || "None"}
                </p>
                {removal.review.affectedRecipes.length > 0 && (
                  <ul aria-label="Affected model setups">
                    {removal.review.affectedRecipes.map((name) => (
                      <li key={name}>{name}</li>
                    ))}
                  </ul>
                )}
                {removal.review.managed && (
                  <p>
                    Shared library entries will be removed and affected setups
                    will need to download the file again. Original files outside
                    managed storage are not deleted.
                  </p>
                )}
              </>
            )}
            {removal.kind === "partial" && removal.item.state !== "partial" && (
              <p>
                Cleanup waits for the current network operation to return and
                the writer to stop.
              </p>
            )}
            <button
              type="button"
              className="button-secondary"
              disabled={removalBusy}
              onClick={() => setRemoval(null)}
            >
              Keep file
            </button>
            <button
              type="button"
              className="button-secondary button-destructive"
              disabled={removalBusy}
              onClick={() => void confirmRemoval()}
            >
              {removalBusy
                ? "Removing…"
                : removal.kind === "file" && !removal.review.managed
                  ? "Confirm removal"
                  : "Confirm deletion"}
            </button>
          </section>
        )}
        {imports === null && !libraryError && (
          <p role="status">Loading local files…</p>
        )}
        {imports?.length === 0 && partials?.length === 0 && (
          <p>No downloaded or imported model files yet.</p>
        )}
        {partials && partials.length > 0 && (
          <ul
            className="imported-model-list"
            aria-label="Partial and active downloads"
          >
            {partials.map((item) => (
              <li key={item.id}>
                <strong>{item.displayName}</strong>
                <span>
                  {
                    {
                      partial: "Partial / interrupted",
                      downloading: "Downloading",
                      verifying: "Verifying",
                      saving: "Finishing download",
                      cancelling: "Cancelling…",
                    }[item.state]
                  }
                </span>
                <span>
                  {formatBytes(item.receivedBytes)} of{" "}
                  {formatBytes(item.totalBytes)}
                </span>
                <span className="local-model-path">{item.filePath}</span>
                {item.state !== "partial" && (
                  <progress
                    aria-label={`${item.displayName} download progress`}
                    max={item.totalBytes ?? 1}
                    value={
                      item.totalBytes === null
                        ? undefined
                        : Math.min(item.receivedBytes, item.totalBytes)
                    }
                  />
                )}
                {item.warning && (
                  <p className="dependency-error">{item.warning}</p>
                )}
                <button
                  type="button"
                  className="button-secondary button-destructive"
                  disabled={
                    removalBusy ||
                    item.state === "saving" ||
                    item.state === "cancelling" ||
                    cancelRequested === item.id ||
                    (item.state === "partial" && (downloadingFile || importing))
                  }
                  onClick={() => {
                    setLibraryError(null);
                    setRemovalNotice(null);
                    setRemoval({ kind: "partial", item });
                  }}
                >
                  {item.state === "partial"
                    ? "Delete partial download"
                    : "Cancel and delete"}
                </button>
              </li>
            ))}
          </ul>
        )}
        {imports && imports.length > 0 && (
          <ul className="imported-model-list">
            {imports.map((item) => (
              <li key={item.sourcePath}>
                <strong>{item.displayName}</strong>
                <span>
                  {item.available
                    ? formatImportStatus(item)
                    : "File missing or size changed"}
                </span>
                <span>{formatBytes(item.sizeBytes)}</span>
                <span>
                  {item.relativePath ? "Managed storage" : "Original file"}
                </span>
                <span className="local-model-path">{item.filePath}</span>
                <button
                  className="button-secondary"
                  disabled={!item.available}
                  onClick={() => {
                    setLibraryError(null);
                    void revealLocalModelFile(item.sourcePath).catch(
                      (error: unknown) => setLibraryError(errorMessage(error)),
                    );
                  }}
                  type="button"
                >
                  {navigator.userAgent.includes("Mac")
                    ? "Show in Finder"
                    : "Show in file manager"}
                </button>
                <button
                  type="button"
                  className="button-secondary button-destructive"
                  disabled={
                    removalBusy ||
                    importing ||
                    downloadingFile ||
                    !!partials?.some((partial) => partial.state !== "partial")
                  }
                  onClick={() => void reviewRemoval(item)}
                >
                  {item.relativePath
                    ? "Delete downloaded file"
                    : "Remove from list"}
                </button>
                {item.available &&
                  item.status === "detected" &&
                  recipes
                    ?.filter(
                      (recipe) => recipe.architecture === item.architecture,
                    )
                    .map((recipe) => (
                      <button
                        className="button-secondary"
                        key={recipe.id}
                        onClick={() => onSelectRecipe(recipe.id)}
                        type="button"
                      >
                        Review {recipe.displayName} files
                      </button>
                    ))}
              </li>
            ))}
          </ul>
        )}
      </section>
    </section>
  );
}

function RecipeSetup({
  recipe,
  hardwareFit,
  selected,
  onBack,
}: {
  recipe: CatalogRecipe;
  hardwareFit: HardwareFitResponse | null;
  selected: boolean;
  onBack: () => void;
}) {
  const [plan, setPlan] = useState<DependencyPlan | null>(null);
  const [planVisible, setPlanVisible] = useState(false);
  const [reviewing, setReviewing] = useState(false);
  const [confirmed, setConfirmed] = useState(false);
  const [downloading, setDownloading] = useState(false);
  const [progress, setProgress] = useState<DependencyDownloadProgress | null>(
    null,
  );
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const review = async () => {
    setReviewing(true);
    setPlanVisible(true);
    setError(null);
    setConfirmed(false);
    try {
      setPlan((await getDependencyPlan(recipe.id)).plan);
    } catch (reviewError: unknown) {
      setPlan(null);
      setError(errorMessage(reviewError));
    } finally {
      setReviewing(false);
    }
  };

  const download = async (approvedPlan: DependencyPlan) => {
    setDownloading(true);
    setError(null);
    setNotice(null);
    setProgress(null);
    let unlisten:
      Awaited<ReturnType<typeof onDependencyDownloadProgress>> | undefined;
    try {
      unlisten = await onDependencyDownloadProgress(setProgress);
      const result = await confirmDependencyDownload(recipe.id, approvedPlan);
      setNotice(
        `Downloaded and verified ${result.downloaded.length} component${
          result.downloaded.length === 1 ? "" : "s"
        }.`,
      );
      setPlan((await getDependencyPlan(recipe.id)).plan);
    } catch (downloadError: unknown) {
      setError(errorMessage(downloadError));
    } finally {
      unlisten?.();
      setDownloading(false);
      setConfirmed(false);
    }
  };

  const downloadBytes =
    plan?.components
      .filter((component) => component.status === "downloadable")
      .reduce<number | null>(
        (total, component) =>
          total === null || component.sizeBytes === null
            ? null
            : total + component.sizeBytes,
        0,
      ) ?? null;
  const percent =
    progress?.totalBytes && progress.totalBytes > 0
      ? Math.min(100, (progress.receivedBytes / progress.totalBytes) * 100)
      : null;
  const phase = progress?.phase ?? "downloading";
  const phaseLabel = {
    downloading: "Downloading…",
    verifying: "Verifying…",
    saving: "Saving…",
  }[phase];

  return (
    <article
      aria-labelledby={`recipe-${recipe.id}`}
      className="recipe-setup"
      hidden={!selected}
    >
      <button className="back-to-models" onClick={onBack} type="button">
        <span aria-hidden="true">←</span> Back to models
      </button>
      <div className="recipe-overview">
        <div className="model-art" aria-hidden="true">
          <span />
          <span />
          <span />
        </div>
        <div className="recipe-identity">
          <div className="recipe-heading">
            <h2 id={`recipe-${recipe.id}`}>{recipe.displayName}</h2>
            <span className="recipe-status">{recipe.status}</span>
          </div>
          <p>{recipe.architecture} · Image generation</p>
          <p className="recipe-description">
            Start with the model's required files. We'll check what's already on
            your device before you download.
          </p>
        </div>
      </div>
      {hardwareFit?.reference.recipeId === recipe.id && (
        <section
          aria-labelledby={`reference-fit-${recipe.id}`}
          className="reference-fit-summary"
        >
          <div className="section-heading">
            <h3 id={`reference-fit-${recipe.id}`}>
              Reference fit for {recipe.displayName}
            </h3>
            <span className={`fit-badge fit-${hardwareFit.fit.status}`}>
              {fitStatusLabel(hardwareFit.fit.status)}
            </span>
          </div>
          <p>
            Reference workload: {hardwareFit.reference.width} ×{" "}
            {hardwareFit.reference.height}; quantization{" "}
            {hardwareFit.reference.quantization ?? "bound to checkpoint"}.
          </p>
          <p>
            This estimate is for the reference workload on this device. It does
            not indicate that model files are installed or generation is ready.
          </p>
          <details className="fit-details">
            <summary>Reference fit details</summary>
            <p>
              Reference: {recipe.displayName} at {hardwareFit.reference.width} ×{" "}
              {hardwareFit.reference.height}; quantization{" "}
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
                  <code>{hardwareFit.reference.workload.executionPolicy}</code>
                </p>
              </details>
            )}
            {hardwareFit.fit.peakMemory && (
              <p>
                {hardwareFit.fit.peakMemory.sharedBudgetBytes !== null ? (
                  <>
                    Conservative shared-memory budget:{" "}
                    {formatMemory(hardwareFit.fit.peakMemory.sharedBudgetBytes)}{" "}
                    (includes headroom; not measured GPU allocation).
                  </>
                ) : (
                  <>
                    Measured peak: GPU{" "}
                    {formatMemory(hardwareFit.fit.peakMemory.gpuBytes)}, system{" "}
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
          </details>
        </section>
      )}
      <div className="recipe-action">
        <p>Nothing downloads without your confirmation.</p>
        <div className="recipe-action-buttons">
          {plan && (
            <button
              aria-expanded={planVisible}
              className="button-secondary"
              onClick={() => setPlanVisible((visible) => !visible)}
              type="button"
            >
              {planVisible ? "Hide required files" : "Show required files"}
            </button>
          )}
          <button
            className={plan ? "button-secondary" : "button-primary"}
            disabled={reviewing || downloading}
            onClick={() => void review()}
            type="button"
          >
            {reviewing ? "Reviewing…" : plan ? "Review again" : "Review files"}
            {!plan && !reviewing && <span aria-hidden="true"> →</span>}
          </button>
        </div>
      </div>
      <p className="recipe-license">
        <strong>License:</strong> {recipe.licenseHint ?? "Not declared"}. Review
        the license and its use restrictions before downloading.
      </p>

      {plan && planVisible && (
        <div className="dependency-plan">
          <h4>Required files</h4>
          <p role="status">
            {plan.status === "complete" &&
              "All required components are stored locally."}
            {plan.status === "ready_to_download" &&
              "Some required components need to be downloaded."}
            {plan.status === "needs_resolution" &&
              "This plan cannot be downloaded until the items below are resolved."}
          </p>
          <ul className="dependency-components">
            {plan.components.map((component) => (
              <li key={component.requirementId}>
                <div className="component-heading">
                  <strong>{roleLabels[component.role]}</strong>
                  <span>{statusLabels[component.status]}</span>
                  <span className="component-size">
                    {formatBytes(component.sizeBytes)}
                  </span>
                </div>
                {component.source && (
                  <p className="dependency-source">
                    Source: Hugging Face {component.source.repo_id}/
                    {component.source.file}
                    {component.source.revision &&
                      ` @ ${component.source.revision.slice(0, 12)}`}
                    {component.source.sha256 && " (SHA-256 pinned)"}
                  </p>
                )}
                <p>{component.explanation}</p>
              </li>
            ))}
          </ul>
          {plan.unresolved.length > 0 && (
            <ul className="dependency-unresolved">
              {plan.unresolved.map((item) => (
                <li key={item}>{item}</li>
              ))}
            </ul>
          )}
          {plan.status === "ready_to_download" && (
            <div className="dependency-confirm">
              <label>
                <input
                  checked={confirmed}
                  disabled={downloading}
                  onChange={(event) => setConfirmed(event.target.checked)}
                  type="checkbox"
                />{" "}
                I reviewed these components and the license, and want to
                download {formatBytes(downloadBytes)}.
              </label>
              <button
                className="button-primary"
                disabled={!confirmed || downloading}
                onClick={() => void download(plan)}
                type="button"
              >
                {downloading ? phaseLabel : "Download"}
              </button>
            </div>
          )}
        </div>
      )}

      {downloading && (
        <div className="dependency-progress">
          <progress
            aria-label={
              phase === "verifying"
                ? "Verification progress"
                : phase === "saving"
                  ? "Saving progress"
                  : "Download progress"
            }
            max={100}
            value={phase === "saving" ? undefined : (percent ?? undefined)}
          />
          {phase === "verifying" && (
            <p role="status">
              Download complete. Checking SHA-256 before marking this component
              as stored locally.
            </p>
          )}
          {phase === "saving" && (
            <p role="status">
              Checksum verified. Saving the component and its registry record.
            </p>
          )}
          <span>
            {progress
              ? `${formatBytes(progress.receivedBytes)} of ${formatBytes(
                  progress.totalBytes,
                )}`
              : "Starting download…"}
          </span>
        </div>
      )}
      {notice && (
        <p className="dependency-notice" role="status">
          {notice}
        </p>
      )}
      {error && (
        <p className="dependency-error" role="alert">
          {error}
        </p>
      )}
    </article>
  );
}

export default function ModelSetup({
  hardwareFit,
  catalogCredentialAvailable,
  onOpenSettings,
}: {
  hardwareFit: HardwareFitResponse | null;
  catalogCredentialAvailable: boolean | null;
  onOpenSettings: () => void;
}) {
  const [recipes, setRecipes] = useState<CatalogRecipe[] | null>(null);
  const [selectedRecipeId, setSelectedRecipeId] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [attempt, setAttempt] = useState(0);
  const [inventoryRevision, setInventoryRevision] = useState(0);
  const onFilesChanged = useCallback(
    () => setInventoryRevision((value) => value + 1),
    [],
  );

  useEffect(() => {
    let active = true;
    void listCatalogRecipes()
      .then((response) => {
        if (active) {
          setRecipes(response.recipes);
        }
      })
      .catch((listError: unknown) => {
        if (active) {
          setError(errorMessage(listError));
        }
      });
    return () => {
      active = false;
    };
  }, [attempt]);

  return (
    <>
      <ModelDiscovery
        recipes={recipes}
        onSelectRecipe={setSelectedRecipeId}
        catalogCredentialAvailable={catalogCredentialAvailable}
        onOpenSettings={onOpenSettings}
        onFilesChanged={onFilesChanged}
      />
      <section
        aria-labelledby="dependency-planning-title"
        className="dependency-planning"
      >
        <div hidden={selectedRecipeId !== null}>
          <div className="section-heading">
            <h2 id="dependency-planning-title">Available models</h2>
            {recipes && (
              <span className="model-count">{recipes.length} bundled</span>
            )}
          </div>
          <p>Choose a model to review its files before downloading.</p>
          {!recipes && !error && (
            <p className="loading-state" role="status">
              Loading models…
            </p>
          )}
          {error && (
            <div className="catalog-error">
              <p className="dependency-error" role="alert">
                {error}
              </p>
              <button
                className="button-secondary"
                type="button"
                onClick={() => {
                  setError(null);
                  setRecipes(null);
                  setAttempt((value) => value + 1);
                }}
              >
                Retry model list
              </button>
            </div>
          )}
          {recipes?.length === 0 && (
            <div className="catalog-empty">
              <h3>No bundled models are available.</h3>
              <p>
                There are no bundled recipes to review. You can still import a
                local model or search connected catalogs above.
              </p>
            </div>
          )}
          {recipes && recipes.length > 0 && (
            <ul className="model-list">
              {recipes.map((recipe) => (
                <li className="model-list-item" key={recipe.id}>
                  <div>
                    <div className="recipe-heading">
                      <h3>{recipe.displayName}</h3>
                      <span className="recipe-status">{recipe.status}</span>
                    </div>
                    <p>{recipe.architecture} · Image generation</p>
                    <p>{recipe.licenseHint ?? "License not declared"}</p>
                  </div>
                  <button
                    className="button-secondary"
                    onClick={() => setSelectedRecipeId(recipe.id)}
                    type="button"
                  >
                    View {recipe.displayName}
                  </button>
                </li>
              ))}
            </ul>
          )}
        </div>
        <section
          aria-label="Model detail"
          className="model-details"
          hidden={selectedRecipeId === null}
        >
          {recipes?.map((recipe) => (
            <RecipeSetup
              hardwareFit={hardwareFit}
              key={`${recipe.id}:${inventoryRevision}`}
              onBack={() => setSelectedRecipeId(null)}
              recipe={recipe}
              selected={selectedRecipeId === recipe.id}
            />
          ))}
        </section>
      </section>
    </>
  );
}
