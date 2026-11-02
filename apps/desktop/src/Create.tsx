import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  cancelGeneration,
  enqueueGeneration,
  getGenerationImage,
  getGenerationOptions,
  listGenerationJobs,
  onGenerationQueueChanged,
  retryGeneration,
  type GenerationJob,
  type GenerationModel,
  type GenerationOptionsResponse,
  type GenerationSampler,
  type GenerationSchedulerOption,
  type GenerationSettings,
} from "./core";
import {
  describeFitEstimate,
  FitEstimateBadge,
  useFitEstimates,
} from "./FitEstimate";
import type { RerunRequest } from "./Gallery";
import ImageContentRating from "./ImageContentRating";

/** A gallery re-run request; `nonce` distinguishes repeated requests. */
export type CreateRerun = RerunRequest & { nonce: number };

const MAX_SEED = 4294967295;

export const samplerLabels: Record<GenerationSampler, string> = {
  euler_a: "Euler a",
  euler: "Euler",
  heun: "Heun",
  dpmpp2m: "DPM++ 2M",
};

const schedulerLabels: Record<GenerationSchedulerOption, string> = {
  normal: "Normal",
  karras: "Karras",
  exponential: "Exponential",
  sgm_uniform: "SGM uniform",
};

export const jobSchedulerLabels: Record<
  GenerationJob["spec"]["scheduler"],
  string
> = {
  discrete: "Normal",
  karras: "Karras",
  exponential: "Exponential",
  sgm_uniform: "SGM uniform",
};

function errorText(error: unknown, fallback: string): string {
  return error instanceof Error ? error.message : fallback;
}

export function jobStatusLabel(job: GenerationJob): string {
  switch (job.status) {
    case "queued":
      return "Waiting in queue";
    case "running":
      if (job.cancelRequested) return "Stopping…";
      return job.step === 0
        ? "Loading model…"
        : `Step ${job.step} of ${job.totalSteps}`;
    case "completed":
      return "Done";
    case "failed":
      return "Failed";
    case "cancelled":
      return "Cancelled";
  }
}

function upsertJob(jobs: GenerationJob[], job: GenerationJob): GenerationJob[] {
  const index = jobs.findIndex((existing) => existing.id === job.id);
  if (index === -1) return [...jobs, job];
  const next = jobs.slice();
  next[index] = job;
  return next;
}

/** Shows the saved image when done, otherwise the latest preview. */
function JobImage({ job }: { job: GenerationJob }) {
  const kind = job.status === "completed" ? "output" : "preview";
  const revision = kind === "output" ? job.outputPath : job.previewStep;
  const key = `${job.id}:${kind}:${revision ?? ""}`;
  const [loaded, setLoaded] = useState<{
    key: string;
    source: string | null;
    error: string | null;
  } | null>(null);

  useEffect(() => {
    if (revision === null) return;
    let active = true;
    void getGenerationImage(job.id, kind)
      .then((source) => {
        if (active) setLoaded({ key, source, error: null });
      })
      .catch((failure: unknown) => {
        if (active)
          setLoaded({
            key,
            source: null,
            error:
              kind === "output"
                ? errorText(failure, "The image could not be loaded.")
                : null,
          });
      });
    return () => {
      active = false;
    };
  }, [job.id, kind, revision, key]);

  const current = loaded?.key === key ? loaded : null;
  const source = revision === null ? null : (current?.source ?? null);
  const error = current?.error ?? null;

  if (error) {
    return (
      <p className="dependency-error" role="alert">
        {error}
      </p>
    );
  }
  if (!source) {
    if (job.status !== "queued" && job.status !== "running") return null;
    return (
      <div
        className="create-canvas-placeholder"
        style={{ aspectRatio: `${job.spec.width} / ${job.spec.height}` }}
        aria-hidden="true"
      />
    );
  }
  return (
    <img
      className="create-image"
      data-preview={kind === "preview" ? "true" : undefined}
      src={source}
      width={job.spec.width}
      height={job.spec.height}
      alt={
        kind === "output"
          ? `Generated image: ${job.spec.prompt}`
          : `Preview at step ${job.previewStep ?? 0}: ${job.spec.prompt}`
      }
    />
  );
}

function JobResult({
  job,
  onCancel,
  onRetry,
  onUseSeed,
  busy,
}: {
  job: GenerationJob;
  onCancel: (id: string) => void;
  onRetry: (id: string) => void;
  onUseSeed: (seed: number) => void;
  busy: boolean;
}) {
  const active = job.status === "queued" || job.status === "running";
  const outputName =
    job.status === "completed" ? job.outputPath?.split(/[\\/]/).pop() : null;
  return (
    <div className="create-result-body">
      <JobImage job={job} />
      <div className="create-result-status">
        <p role="status">
          <strong>{jobStatusLabel(job)}</strong>
          {job.status === "running" && job.previewStep !== null && " · preview"}
        </p>
        {job.status === "running" && (
          <progress
            aria-label="Generation progress"
            max={job.totalSteps || 1}
            value={job.step}
          />
        )}
        {active && (
          <button
            className="button-secondary"
            disabled={busy || job.cancelRequested}
            onClick={() => onCancel(job.id)}
            type="button"
          >
            Cancel
          </button>
        )}
      </div>
      {job.failure && (
        <div className="create-failure" role="alert">
          <p>
            <strong>{job.failure.message}</strong>
          </p>
          <p>{job.failure.recovery}</p>
          <details>
            <summary>Technical details</summary>
            <p className="create-failure-details">{job.failure.details}</p>
          </details>
        </div>
      )}
      {(job.status === "failed" || job.status === "cancelled") && (
        <button
          className="button-secondary"
          disabled={busy}
          onClick={() => onRetry(job.id)}
          type="button"
        >
          Retry with the same settings
        </button>
      )}
      <dl className="create-job-facts">
        <div>
          <dt>Model</dt>
          <dd>{job.spec.modelDisplayName}</dd>
        </div>
        <div>
          <dt>Size</dt>
          <dd>
            {job.spec.width} × {job.spec.height}
          </dd>
        </div>
        <div>
          <dt>Seed</dt>
          <dd>
            {job.spec.seed}{" "}
            <button
              className="link-button"
              onClick={() => onUseSeed(job.spec.seed)}
              type="button"
            >
              Reuse seed
            </button>
          </dd>
        </div>
        <div>
          <dt>Sampling</dt>
          <dd>
            {job.spec.steps} steps · CFG {job.spec.cfgScale} ·{" "}
            {samplerLabels[job.spec.sampler]} ·{" "}
            {jobSchedulerLabels[job.spec.scheduler]}
          </dd>
        </div>
      </dl>
      {outputName && <ImageContentRating key={outputName} name={outputName} />}
    </div>
  );
}

export default function Create({
  active,
  preferredModelId,
  rerun = null,
  onOpenModels,
}: {
  active: boolean;
  preferredModelId: string | null;
  rerun?: CreateRerun | null;
  onOpenModels: () => void;
}) {
  const [options, setOptions] = useState<GenerationOptionsResponse | null>(
    null,
  );
  const [optionsError, setOptionsError] = useState<string | null>(null);
  const [attempt, setAttempt] = useState(0);
  const [jobs, setJobs] = useState<GenerationJob[]>([]);
  const [selectedJobId, setSelectedJobId] = useState<string | null>(null);
  const [modelId, setModelId] = useState<string | null>(null);
  const [prompt, setPrompt] = useState("");
  const [negativePrompt, setNegativePrompt] = useState("");
  const [settings, setSettings] = useState<GenerationSettings | null>(null);
  const [randomSeed, setRandomSeed] = useState(true);
  const [seed, setSeed] = useState("0");
  const [submitting, setSubmitting] = useState(false);
  const [actionBusy, setActionBusy] = useState(false);
  const [formError, setFormError] = useState<string | null>(null);
  const [rerunNotice, setRerunNotice] = useState(false);
  const advancedRef = useRef<HTMLDetailsElement>(null);
  const appliedRerun = useRef<number | null>(null);

  // Readiness can change while elsewhere (downloads, deletions), so refresh on
  // return. A gallery re-run is applied against this fresh list and never falls
  // back to another model.
  useEffect(() => {
    if (!active) return;
    let current = true;
    void Promise.all([getGenerationOptions(), listGenerationJobs()])
      .then(([response, jobList]) => {
        if (!current) return;
        setOptionsError(null);
        setOptions(response);
        setJobs((current) =>
          jobList.jobs.reduce((merged, job) => upsertJob(merged, job), current),
        );
        if (!rerun || appliedRerun.current === rerun.nonce) return;
        appliedRerun.current = rerun.nonce;
        const target = response.models.find(
          (candidate) =>
            candidate.id === rerun.modelId &&
            candidate.readiness === "ready" &&
            candidate.options !== null,
        );
        if (!target) {
          setRerunNotice(false);
          setFormError(
            "The model this image used is no longer ready to create with. Check it in Models.",
          );
          return;
        }
        setModelId(target.id);
        setSettings(rerun.settings);
        setPrompt(rerun.prompt);
        setNegativePrompt(rerun.negativePrompt);
        setRandomSeed(false);
        setSeed(String(rerun.seed));
        setFormError(null);
        setRerunNotice(true);
      })
      .catch((failure: unknown) => {
        if (current)
          setOptionsError(
            errorText(failure, "Could not load generation settings."),
          );
      });
    return () => {
      current = false;
    };
  }, [active, attempt, rerun]);

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | null = null;
    void onGenerationQueueChanged((job) => {
      setJobs((current) => upsertJob(current, job));
    }).then((stop) => {
      if (disposed) stop();
      else unlisten = stop;
    });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  const readyModels = useMemo(
    () =>
      options?.models.filter(
        (
          model,
        ): model is GenerationModel & {
          options: NonNullable<GenerationModel["options"]>;
        } => model.readiness === "ready" && model.options !== null,
      ) ?? [],
    [options],
  );
  const model =
    readyModels.find((candidate) => candidate.id === modelId) ?? null;
  // At guidance 1 the runtime skips the unconditional pass, so a negative
  // prompt has no effect.
  const guidanceFixed =
    model !== null &&
    model.options.cfgScale.minimum === model.options.cfgScale.maximum;
  const usesNegativePrompt =
    model === null || model.options.cfgScale.maximum > 1;
  const [fitEstimate] =
    useFitEstimates(
      model && settings
        ? [
            {
              architecture: model.architecture,
              weightBytes: model.weightBytes,
              width: settings.width,
              height: settings.height,
            },
          ]
        : [],
    ) ?? [];

  const appliedPreference = useRef<string | null>(null);
  useEffect(() => {
    if (readyModels.length === 0) return;
    let target = readyModels.find((candidate) => candidate.id === modelId);
    if (preferredModelId && preferredModelId !== appliedPreference.current) {
      const preferred = readyModels.find(
        (candidate) => candidate.id === preferredModelId,
      );
      if (preferred) {
        appliedPreference.current = preferredModelId;
        target = preferred;
      }
    }
    target ??= readyModels[0];
    if (target.id !== modelId || settings === null) {
      setModelId(target.id);
      setSettings(target.options.defaults);
    }
  }, [readyModels, preferredModelId, modelId, settings]);

  useEffect(() => {
    if (rerunNotice) advancedRef.current?.setAttribute("open", "");
  }, [rerunNotice]);

  const selectedJob =
    jobs.find((job) => job.id === selectedJobId) ?? jobs[jobs.length - 1];

  const updateSetting = useCallback(
    <K extends keyof GenerationSettings>(
      key: K,
      value: GenerationSettings[K],
    ) => {
      setSettings((current) =>
        current ? { ...current, [key]: value } : current,
      );
    },
    [],
  );

  const runAction = async (action: () => Promise<{ job: GenerationJob }>) => {
    setActionBusy(true);
    setFormError(null);
    try {
      const { job } = await action();
      setJobs((current) => upsertJob(current, job));
      setSelectedJobId(job.id);
    } catch (failure: unknown) {
      setFormError(errorText(failure, "The request failed."));
    } finally {
      setActionBusy(false);
    }
  };

  const submit = async () => {
    if (!model || !settings) return;
    if (!prompt.trim()) {
      setFormError("Describe the image you want to create.");
      return;
    }
    const seedValue = Number(seed);
    if (
      !randomSeed &&
      (!/^\d+$/.test(seed.trim()) ||
        !Number.isSafeInteger(seedValue) ||
        seedValue > MAX_SEED)
    ) {
      setFormError(`Seed must be a whole number from 0 to ${MAX_SEED}.`);
      advancedRef.current?.setAttribute("open", "");
      return;
    }
    setSubmitting(true);
    setFormError(null);
    setRerunNotice(false);
    try {
      const { job } = await enqueueGeneration({
        modelId: model.id,
        prompt,
        negativePrompt: usesNegativePrompt ? negativePrompt : "",
        settings,
        seed: randomSeed ? null : seedValue,
      });
      setJobs((current) => upsertJob(current, job));
      setSelectedJobId(job.id);
    } catch (failure: unknown) {
      setFormError(errorText(failure, "The image could not be queued."));
    } finally {
      setSubmitting(false);
    }
  };

  if (optionsError) {
    return (
      <section className="create-workspace">
        <p className="dependency-error" role="alert">
          {optionsError}
        </p>
        <button
          className="button-secondary"
          onClick={() => {
            setOptionsError(null);
            setAttempt((value) => value + 1);
          }}
          type="button"
        >
          Try again
        </button>
      </section>
    );
  }
  if (!options) {
    return (
      <p className="loading-state" role="status">
        Loading models you can create with…
      </p>
    );
  }
  if (readyModels.length === 0) {
    const waiting = options.models.find(
      (candidate) => candidate.readiness === "needs_files",
    );
    return (
      <section className="create-workspace" aria-labelledby="create-title">
        <p className="eyebrow">Imagine what comes next</p>
        <h2 id="create-title">No model is ready to create with yet.</h2>
        <p className="empty-copy">
          {waiting
            ? `Download the ${waiting.displayName} setup's files in Models, or add a complete ${waiting.displayName} checkpoint file, then come back here.`
            : "Get a supported model setup in Models, then come back here."}
        </p>
        <button className="button-primary" onClick={onOpenModels} type="button">
          Go to Models <span aria-hidden="true">→</span>
        </button>
      </section>
    );
  }

  const presets = model?.options.presets ?? [];
  const setupModels = readyModels.filter(
    (candidate) => candidate.kind === "setup",
  );
  const fileModels = readyModels.filter(
    (candidate) => candidate.kind === "file",
  );
  const modelOption = (candidate: GenerationModel) => (
    <option key={candidate.id} value={candidate.id}>
      {candidate.displayName}
    </option>
  );
  const runtimeBlocked = !options.runtime.available;
  const orderedJobs = [...jobs].reverse();

  return (
    <div className="create-layout">
      <form
        aria-label="Image settings"
        className="create-controls"
        onSubmit={(event) => {
          event.preventDefault();
          if (!submitting && !runtimeBlocked) void submit();
        }}
      >
        <label htmlFor="create-model">Model</label>
        <select
          aria-describedby={model ? "create-model-settings" : undefined}
          id="create-model"
          value={modelId ?? ""}
          onChange={(event) => {
            const next = readyModels.find(
              (candidate) => candidate.id === event.target.value,
            );
            if (next) {
              setModelId(next.id);
              setSettings(next.options.defaults);
              setRerunNotice(false);
            }
          }}
        >
          {fileModels.length === 0 ? (
            setupModels.map(modelOption)
          ) : (
            <>
              {setupModels.length > 0 && (
                <optgroup label="Setups">
                  {setupModels.map(modelOption)}
                </optgroup>
              )}
              <optgroup label="Your files">
                {fileModels.map(modelOption)}
              </optgroup>
            </>
          )}
        </select>
        {model && (
          <p className="muted-copy" id="create-model-settings">
            {model.kind === "file"
              ? `Uses the ${model.settingsName} default settings (revision ${model.settings.revision}).`
              : `Uses the ${model.settingsName} setup's settings.`}
          </p>
        )}

        <label htmlFor="create-prompt">Prompt</label>
        <textarea
          id="create-prompt"
          placeholder="A red paper kite in a blue sky"
          rows={4}
          value={prompt}
          onChange={(event) => setPrompt(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === "Enter" && (event.metaKey || event.ctrlKey)) {
              event.preventDefault();
              event.currentTarget.form?.requestSubmit();
            }
          }}
        />

        {settings && (
          <fieldset className="create-presets">
            <legend>Size</legend>
            {presets.map((preset) => (
              <label key={`${preset.width}x${preset.height}`}>
                <input
                  checked={
                    settings.width === preset.width &&
                    settings.height === preset.height
                  }
                  name="create-size"
                  onChange={() =>
                    setSettings({
                      ...settings,
                      width: preset.width,
                      height: preset.height,
                    })
                  }
                  type="radio"
                />
                <span>
                  {preset.label}
                  <small>
                    {preset.width} × {preset.height}
                  </small>
                </span>
              </label>
            ))}
          </fieldset>
        )}

        {settings && model && (
          <details className="create-advanced" ref={advancedRef}>
            <summary>Advanced</summary>
            <label htmlFor="create-negative">Negative prompt</label>
            <textarea
              id="create-negative"
              aria-describedby={
                usesNegativePrompt ? undefined : "create-negative-unused"
              }
              disabled={!usesNegativePrompt}
              placeholder="What to avoid"
              rows={2}
              value={usesNegativePrompt ? negativePrompt : ""}
              onChange={(event) => setNegativePrompt(event.target.value)}
            />
            {!usesNegativePrompt && (
              <p className="muted-copy" id="create-negative-unused">
                This model doesn't use a negative prompt.
              </p>
            )}
            <div className="create-advanced-grid">
              <div>
                <label htmlFor="create-steps">Steps</label>
                <input
                  id="create-steps"
                  type="number"
                  min={model.options.steps.minimum}
                  max={model.options.steps.maximum}
                  step={1}
                  value={settings.steps}
                  onChange={(event) =>
                    updateSetting("steps", Number(event.target.value))
                  }
                />
              </div>
              <div>
                <label htmlFor="create-cfg">Guidance (CFG)</label>
                <input
                  id="create-cfg"
                  type="number"
                  aria-describedby={
                    guidanceFixed ? "create-cfg-fixed" : undefined
                  }
                  min={model.options.cfgScale.minimum}
                  max={model.options.cfgScale.maximum}
                  readOnly={guidanceFixed}
                  step={0.5}
                  value={settings.cfgScale}
                  onChange={(event) =>
                    updateSetting("cfgScale", Number(event.target.value))
                  }
                />
                {guidanceFixed && (
                  <small id="create-cfg-fixed">
                    Fixed at {model.options.cfgScale.minimum} for this model.
                  </small>
                )}
              </div>
              <div>
                <label htmlFor="create-sampler">Sampler</label>
                <select
                  id="create-sampler"
                  value={settings.sampler}
                  onChange={(event) =>
                    updateSetting(
                      "sampler",
                      event.target.value as GenerationSampler,
                    )
                  }
                >
                  {model.options.samplers.map((sampler) => (
                    <option key={sampler} value={sampler}>
                      {samplerLabels[sampler]}
                    </option>
                  ))}
                </select>
              </div>
              <div>
                <label htmlFor="create-scheduler">Scheduler</label>
                <select
                  id="create-scheduler"
                  value={settings.scheduler}
                  onChange={(event) =>
                    updateSetting(
                      "scheduler",
                      event.target.value as GenerationSchedulerOption,
                    )
                  }
                >
                  {model.options.schedulers.map((scheduler) => (
                    <option key={scheduler} value={scheduler}>
                      {schedulerLabels[scheduler]}
                    </option>
                  ))}
                </select>
              </div>
            </div>
            <div className="create-seed">
              <label>
                <input
                  checked={randomSeed}
                  onChange={(event) => setRandomSeed(event.target.checked)}
                  type="checkbox"
                />{" "}
                Random seed
              </label>
              <label htmlFor="create-seed-value" className="visually-hidden">
                Seed
              </label>
              <input
                id="create-seed-value"
                disabled={randomSeed}
                inputMode="numeric"
                value={seed}
                onChange={(event) => setSeed(event.target.value)}
              />
            </div>
            <button
              className="link-button"
              onClick={() => {
                setSettings(model.options.defaults);
                setNegativePrompt("");
                setRandomSeed(true);
              }}
              type="button"
            >
              Reset to recommended settings
            </button>
          </details>
        )}

        {fitEstimate && (
          <p className="create-fit-estimate">
            <span>Memory</span>
            <FitEstimateBadge estimate={fitEstimate} />
            <span className="fit-estimate-tag">Estimate</span>
            {describeFitEstimate(fitEstimate) && (
              <span className="create-fit-detail">
                {describeFitEstimate(fitEstimate)}
              </span>
            )}
          </p>
        )}
        {rerunNotice && (
          <p className="create-rerun-notice" role="status">
            Settings loaded from a saved image, including its seed. Select
            Generate to make it again.
          </p>
        )}
        {runtimeBlocked && (
          <div className="create-blocker" role="alert">
            <p>
              <strong>{options.runtime.message}</strong>
            </p>
            <p>{options.runtime.recovery}</p>
          </div>
        )}
        {formError && (
          <p className="dependency-error" role="alert">
            {formError}
          </p>
        )}
        <button
          className="button-primary"
          disabled={submitting || runtimeBlocked || !settings}
          type="submit"
        >
          {submitting ? "Adding…" : "Generate"}
        </button>
      </form>

      <div className="create-result">
        <section aria-label="Result">
          {selectedJob ? (
            <JobResult
              busy={actionBusy}
              job={selectedJob}
              onCancel={(id) => void runAction(() => cancelGeneration(id))}
              onRetry={(id) => void runAction(() => retryGeneration(id))}
              onUseSeed={(value) => {
                setRandomSeed(false);
                setSeed(String(value));
                advancedRef.current?.setAttribute("open", "");
              }}
            />
          ) : (
            <div className="create-result-empty">
              <p className="eyebrow">Every image starts with an idea</p>
              <p className="empty-copy">
                Describe what you want to see and select Generate. Your image
                appears here as it forms.
              </p>
            </div>
          )}
        </section>
        {orderedJobs.length > 0 && (
          <section aria-label="Generation queue" className="create-queue">
            <h2>This session</h2>
            <ul>
              {orderedJobs.map((job) => (
                <li key={job.id}>
                  <button
                    aria-pressed={job.id === selectedJob?.id}
                    className="create-queue-item"
                    onClick={() => setSelectedJobId(job.id)}
                    type="button"
                  >
                    <span className="create-queue-prompt">
                      {job.spec.prompt}
                    </span>
                    <span
                      className="create-queue-status"
                      data-status={job.status}
                    >
                      {jobStatusLabel(job)}
                    </span>
                  </button>
                </li>
              ))}
            </ul>
            <p className="muted-copy">
              Finished images are saved on this device. The queue resets when DM
              Studio restarts.
            </p>
          </section>
        )}
      </div>
    </div>
  );
}
