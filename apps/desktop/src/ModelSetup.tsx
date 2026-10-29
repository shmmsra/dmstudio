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

function errorMessage(error: unknown): string {
  return error instanceof DependencyRequestError || error instanceof Error
    ? error.message
    : "The dependency request failed.";
}

function RecipeSetup({ recipe }: { recipe: CatalogRecipe }) {
  const [plan, setPlan] = useState<DependencyPlan | null>(null);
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
    <article aria-labelledby={`recipe-${recipe.id}`} className="recipe-setup">
      <h4 id={`recipe-${recipe.id}`}>
        {recipe.displayName}{" "}
        <span className="recipe-status">{recipe.status}</span>
      </h4>
      <p className="recipe-license">
        <strong>License:</strong> {recipe.licenseHint ?? "Not declared"}. Review
        the license and its use restrictions before downloading.
      </p>
      <button
        disabled={reviewing || downloading}
        onClick={() => void review()}
        type="button"
      >
        {reviewing
          ? "Reviewing…"
          : plan
            ? "Review again"
            : "Review dependencies"}
      </button>

      {plan && (
        <div className="dependency-plan">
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
                <strong>{roleLabels[component.role]}</strong> —{" "}
                {statusLabels[component.status]} —{" "}
                {formatBytes(component.sizeBytes)}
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
      {notice && <p className="dependency-notice">{notice}</p>}
      {error && (
        <p className="dependency-error" role="alert">
          {error}
        </p>
      )}
    </article>
  );
}

export default function ModelSetup() {
  const [recipes, setRecipes] = useState<CatalogRecipe[] | null>(null);
  const [error, setError] = useState<string | null>(null);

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
  }, []);

  return (
    <section
      aria-labelledby="dependency-planning-title"
      className="dependency-planning"
    >
      <p className="eyebrow">Model setup</p>
      <h3 id="dependency-planning-title">Review model dependencies</h3>
      <p>
        Review the required components before anything is downloaded. Local
        model import and Hugging Face search are part of DMS-013.
      </p>
      {error && (
        <p className="dependency-error" role="alert">
          {error}
        </p>
      )}
      {recipes?.map((recipe) => (
        <RecipeSetup key={recipe.id} recipe={recipe} />
      ))}
    </section>
  );
}
