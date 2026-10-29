import { useEffect, useState } from "react";
import {
  confirmDependencyDownload,
  DependencyRequestError,
  getDependencyPlan,
  listCatalogRecipes,
  onDependencyDownloadProgress,
  type CatalogRecipe,
  type DependencyDownloadProgress,
  type DependencyPlan,
  type DependencyRole,
  type DependencyStatus,
  type HardwareFitResponse,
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
}: {
  hardwareFit: HardwareFitResponse | null;
}) {
  const [recipes, setRecipes] = useState<CatalogRecipe[] | null>(null);
  const [selectedRecipeId, setSelectedRecipeId] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [attempt, setAttempt] = useState(0);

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
              There are no models to review in this catalog. Model search and
              local import are not available in this version yet.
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
            key={recipe.id}
            onBack={() => setSelectedRecipeId(null)}
            recipe={recipe}
            selected={selectedRecipeId === recipe.id}
          />
        ))}
      </section>
    </section>
  );
}
