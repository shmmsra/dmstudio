import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useReducer,
  useRef,
  useState,
} from "react";
import {
  cancelGeneration,
  checkGalleryRerun,
  withSourceImage,
  enqueueGeneration,
  getGenerationImage,
  getGenerationMask,
  getGenerationSourceImage,
  getGalleryImage,
  getGenerationOptions,
  listGenerationJobs,
  onGenerationQueueChanged,
  retryGeneration,
  pickGenerationSourceImage,
  releaseGenerationMask,
  releaseGenerationSourceImage,
  resolveCivitaiExampleRerun,
  type GenerationJob,
  type GenerationModel,
  type GenerationOptions,
  type GenerationOptionsResponse,
  type GenerationSampler,
  type GenerationSchedulerOption,
  type GenerationSettings,
  type GenerationSourceImage,
  type InpaintingSpec,
  type RerunDifference,
  type CivitaiExampleRerunPrefill,
  type GalleryRerunResponse,
  type GenerationLora,
  type LoraConfirmation,
  type LoraRerun,
  type LoraSelection,
  type RecipeSamplePrompt,
} from "./core";
import {
  describeFitEstimate,
  FitEstimateBadge,
  useFitEstimates,
} from "./FitEstimate";
import type { RerunRequest } from "./Gallery";
import ImageContentRating from "./ImageContentRating";
import ImageDetailDialog from "./ImageDetailDialog";
import CreateInfo from "./InfoPopover";
import MaskEditor, { maskOverlayImage } from "./MaskEditor";
import { sizeRules } from "./inpaint";
import { architectureLabel } from "./modelLabels";

/** A gallery re-run request; `nonce` distinguishes repeated requests. */
export type CreateRerun = RerunRequest & { nonce: number };
export type CreateExamplePrefill = CivitaiExampleRerunPrefill & {
  nonce: number;
};

/** A setup's sample prompt, opened from Models without starting a run. */
export type CreateSamplePrompt = RecipeSamplePrompt & {
  modelId: string;
  nonce: number;
};

/** The LoRAs a setup applies by default, or none for other models. */
export function setupLoras(
  model: Pick<GenerationModel, "defaultLoras"> | null | undefined,
): LoraSelection[] | null {
  const defaults = model?.defaultLoras ?? [];
  return defaults.length > 0
    ? defaults.map(({ sha256, weight }) => ({ sha256, weight }))
    : null;
}

/**
 * Switching models swaps a setup's default LoRAs in or out, but keeps a
 * selection the user has edited.
 */
export function switchedLoras(
  current: LoraSelection[] | null,
  from: Pick<GenerationModel, "defaultLoras"> | null | undefined,
  to: Pick<GenerationModel, "defaultLoras"> | null | undefined,
): LoraSelection[] | null {
  const untouched =
    current === null ||
    JSON.stringify(current) === JSON.stringify(setupLoras(from));
  return untouched ? setupLoras(to) : current;
}

const MAX_SEED = 4294967295;

type RerunSourceImage =
  | { kind: "gallery"; name: string; prompt: string }
  | { kind: "civitai"; url: string; prompt: string };

type SelectedSourceImage = GenerationSourceImage & { strength: number };

function maskOutputKey(aroundMask: boolean, width: number, height: number) {
  return aroundMask ? "around_mask" : `${width}:${height}`;
}

function InputSourcePreview({
  source,
  onValidated,
  onAbandonedSource,
  mask,
  onMaskValidated,
  onAbandonedMask,
  outputWidth,
  outputHeight,
  aroundMask,
}: {
  source: SelectedSourceImage;
  onValidated: (sha256: string, ready: boolean) => void;
  onAbandonedSource: (sha256: string) => void;
  mask: InpaintingSpec | null;
  outputWidth: number;
  outputHeight: number;
  /** Around-mask jobs keep the source size, so the output crop doesn't apply. */
  aroundMask: boolean;
  onMaskValidated: (
    sourceSha256: string,
    maskSha256: string,
    outputKey: string,
    issue: string | null,
  ) => void;
  onAbandonedMask: (sha256: string) => void;
}) {
  const [loaded, setLoaded] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [overlay, setOverlay] = useState<{
    maskSha256: string;
    outputKey: string;
    url: string;
  } | null>(null);
  const [maskError, setMaskError] = useState<{
    maskSha256: string;
    outputKey: string;
    message: string;
  } | null>(null);
  useEffect(() => {
    let current = true;
    void getGenerationSourceImage(source.sha256)
      .then((image) => {
        if (current) {
          setLoaded(image);
          onValidated(source.sha256, true);
        } else onAbandonedSource(source.sha256);
      })
      .catch((failure: unknown) => {
        if (current) {
          setError(errorText(failure, "The source image could not be loaded."));
          onValidated(source.sha256, false);
        }
      });
    return () => {
      current = false;
    };
  }, [source.sha256, onValidated, onAbandonedSource]);
  const maskSha256 = mask?.maskSha256;
  const outputKey = maskOutputKey(aroundMask, outputWidth, outputHeight);
  useEffect(() => {
    if (!loaded || !maskSha256) return;
    let current = true;
    void getGenerationMask(maskSha256)
      .then((url) => {
        if (!current) onAbandonedMask(maskSha256);
        return maskOverlayImage(
          loaded,
          url,
          aroundMask ? null : { width: outputWidth, height: outputHeight },
        );
      })
      .then((url) => {
        if (!current) return;
        setOverlay({ maskSha256, outputKey, url });
        setMaskError(null);
        onMaskValidated(source.sha256, maskSha256, outputKey, null);
      })
      .catch((failure: unknown) => {
        if (!current) return;
        const message = errorText(
          failure,
          "The saved mask could not be loaded.",
        );
        setMaskError({
          maskSha256,
          outputKey,
          message,
        });
        onMaskValidated(source.sha256, maskSha256, outputKey, message);
      });
    return () => {
      current = false;
    };
  }, [
    loaded,
    maskSha256,
    source.sha256,
    onMaskValidated,
    onAbandonedMask,
    outputWidth,
    outputHeight,
    outputKey,
    aroundMask,
  ]);
  if (error)
    return (
      <p className="dependency-error" role="alert">
        {error}
      </p>
    );
  if (!loaded) return <p role="status">Loading source image…</p>;
  return (
    <>
      <div className="create-image-frame">
        <img
          className="create-image"
          src={loaded}
          alt="Source image for generation"
          onError={() => {
            setError("The source image could not be displayed.");
            onValidated(source.sha256, false);
          }}
        />
        {overlay &&
          overlay.maskSha256 === maskSha256 &&
          overlay.outputKey === outputKey && (
            <img
              className="create-mask-overlay"
              src={overlay.url}
              alt="Saved mask preview"
              onError={() => {
                if (maskSha256)
                  setMaskError({
                    maskSha256,
                    outputKey,
                    message: "The saved mask preview could not be displayed.",
                  });
                if (maskSha256)
                  onMaskValidated(
                    source.sha256,
                    maskSha256,
                    outputKey,
                    "The saved mask preview could not be displayed.",
                  );
              }}
            />
          )}
      </div>
      {maskError &&
        maskError.maskSha256 === maskSha256 &&
        maskError.outputKey === outputKey && (
          <p className="dependency-error" role="alert">
            {maskError.message}
          </p>
        )}
    </>
  );
}

function SourceImage({ image }: { image: RerunSourceImage }) {
  const [loaded, setLoaded] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    if (image.kind !== "gallery") return;
    let current = true;
    void getGalleryImage(image.name)
      .then((source) => {
        if (current) setLoaded(source);
      })
      .catch((failure: unknown) => {
        if (current)
          setError(errorText(failure, "The source image could not be loaded."));
      });
    return () => {
      current = false;
    };
  }, [image]);
  if (error)
    return (
      <p className="dependency-error" role="alert">
        {error}
      </p>
    );
  const source = image.kind === "civitai" ? image.url : loaded;
  if (!source) return <p role="status">Loading re-run source image…</p>;
  return (
    <div className="create-image-frame">
      <img
        className="create-image"
        src={source}
        alt={`Source image for re-run: ${image.prompt}`}
        onError={() => setError("The source image could not be displayed.")}
      />
    </div>
  );
}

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
  flux: "Flux",
};

export const jobSchedulerLabels: Record<
  GenerationJob["spec"]["scheduler"],
  string
> = {
  discrete: "Normal",
  karras: "Karras",
  exponential: "Exponential",
  sgm_uniform: "SGM uniform",
  flux: "Flux",
};

type LoraReason = "missing" | "mismatch" | "unknown";

const loraReasonLabel: Record<LoraReason, string> = {
  missing: "missing or changed",
  mismatch: "different model family",
  unknown: "compatibility unknown",
};

/** Why an adapter needs attention for the selected model, if at all. */
function loraReason(
  adapter: GenerationLora | undefined,
  model: GenerationModel | null,
): LoraReason | null {
  if (!adapter?.available) return "missing";
  if (adapter.family === null) return "unknown";
  if (model && adapter.family !== model.architecture) return "mismatch";
  return null;
}

/** Usable adapters first, then unknown compatibility, then unusable ones. */
function loraReasonRank(reason: LoraReason | null): number {
  return reason === null ? 0 : reason === "unknown" ? 1 : 2;
}

function errorText(error: unknown, fallback: string): string {
  return error instanceof Error ? error.message : fallback;
}

function incompatibleSettings(
  settings: GenerationSettings,
  options: GenerationOptions,
): string[] {
  const invalid: string[] = [];
  const sigmaValues = settings.sigmas;
  const expectedSigmas = options.defaults.sigmas;
  if (
    !Number.isInteger(settings.width) ||
    settings.width < options.width.minimum ||
    settings.width > options.width.maximum ||
    settings.width % options.dimensionMultiple !== 0
  )
    invalid.push("Width");
  if (
    !Number.isInteger(settings.height) ||
    settings.height < options.height.minimum ||
    settings.height > options.height.maximum ||
    settings.height % options.dimensionMultiple !== 0
  )
    invalid.push("Height");
  if (
    !Number.isInteger(settings.steps) ||
    settings.steps < options.steps.minimum ||
    settings.steps > options.steps.maximum
  )
    invalid.push("Steps");
  if (
    !Number.isFinite(settings.cfgScale) ||
    settings.cfgScale < options.cfgScale.minimum ||
    settings.cfgScale > options.cfgScale.maximum
  )
    invalid.push("Guidance (CFG)");
  if (
    (settings.flowShift !== undefined &&
      settings.flowShift !== null &&
      (!options.flowShift ||
        settings.flowShift < options.flowShift.minimum ||
        settings.flowShift > options.flowShift.maximum)) ||
    (options.defaults.flowShift !== undefined &&
      options.defaults.flowShift !== null &&
      (settings.flowShift === undefined || settings.flowShift === null))
  )
    invalid.push("Flow shift");
  if (
    (sigmaValues !== undefined &&
      sigmaValues !== null &&
      (sigmaValues.length !== settings.steps + 1 ||
        sigmaValues.length < 2 ||
        sigmaValues.length > 10_001 ||
        sigmaValues.some(
          (sigma, index) =>
            !Number.isFinite(sigma) ||
            sigma < 0 ||
            sigma > 1 ||
            (index > 0 && sigmaValues[index - 1] <= sigma),
        ))) ||
    (expectedSigmas !== undefined &&
      expectedSigmas !== null &&
      (sigmaValues === undefined ||
        sigmaValues === null ||
        sigmaValues.length !== expectedSigmas.length ||
        sigmaValues.some(
          (sigma, index) =>
            Math.fround(sigma) !== Math.fround(expectedSigmas[index]),
        )))
  )
    invalid.push("Sigma schedule");
  if (!options.samplers.includes(settings.sampler)) invalid.push("Sampler");
  if (!options.schedulers.includes(settings.scheduler))
    invalid.push("Scheduler");
  return invalid;
}

export function jobStatusLabel(job: GenerationJob): string {
  switch (job.status) {
    case "queued":
      return "Waiting in queue";
    case "running":
      if (job.cancelRequested) return "Stopping…";
      // The final step update arrives before decoding and saving the image.
      if (job.step > 0 && job.step >= job.totalSteps) return "Finishing image…";
      if (job.step > 0) return `Step ${job.step} of ${job.totalSteps}`;
      if (job.stage === "checking_model") return "Checking model file…";
      if (job.stage === "loading_model") return "Loading model…";
      return "Preparing image…";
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
  // IPC responses can arrive after a newer event for the same job.
  if (jobs[index].updateSequence >= job.updateSequence) return jobs;
  const next = jobs.slice();
  next[index] = job;
  return next;
}

type QueueViewState = {
  jobs: GenerationJob[];
  retired: ReadonlySet<string>;
};

type QueueViewAction =
  | { type: "job"; job: GenerationJob }
  | {
      type: "listing";
      jobs: GenerationJob[];
      intervening: ReadonlySet<string>;
    };

function queueViewReducer(
  state: QueueViewState,
  action: QueueViewAction,
): QueueViewState {
  if (action.type === "job") {
    return state.retired.has(action.job.id)
      ? state
      : { ...state, jobs: upsertJob(state.jobs, action.job) };
  }
  const listed = new Set(action.jobs.map((job) => job.id));
  const retired = new Set(state.retired);
  const retained = state.jobs.filter((job) => {
    if (listed.has(job.id) || action.intervening.has(job.id)) return true;
    retired.add(job.id);
    return false;
  });
  const jobs = action.jobs.reduce(
    (merged, job) => (retired.has(job.id) ? merged : upsertJob(merged, job)),
    retained,
  );
  return { jobs, retired };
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
  const [zoomed, setZoomed] = useState(false);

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
  const alt =
    kind === "output"
      ? `Generated image: ${job.spec.prompt}`
      : `Preview at step ${job.previewStep ?? 0}: ${job.spec.prompt}`;
  return (
    <>
      <div className="create-image-frame">
        <img
          className="create-image"
          data-preview={kind === "preview" ? "true" : undefined}
          src={source}
          width={job.spec.width}
          height={job.spec.height}
          alt={alt}
        />
        {kind === "output" && (
          <button
            aria-label="Open image details"
            className="image-zoom-button"
            onClick={() => setZoomed(true)}
            type="button"
          >
            View larger
          </button>
        )}
      </div>
      {zoomed && kind === "output" && source && (
        <ImageDetailDialog
          alt={alt}
          onClose={() => setZoomed(false)}
          src={source}
          title={kind === "output" ? "Generated image" : "Generation preview"}
        >
          <dl className="image-detail-facts">
            <div className="image-detail-fact-wide">
              <dt>Prompt</dt>
              <dd>{job.spec.prompt}</dd>
            </div>
            <div className="image-detail-fact-wide">
              <dt>Negative prompt</dt>
              <dd>{job.spec.negativePrompt || "Not provided"}</dd>
            </div>
            <div>
              <dt>Model</dt>
              <dd>{job.spec.modelDisplayName}</dd>
            </div>
            <div>
              <dt>Dimensions</dt>
              <dd>
                {job.spec.width} × {job.spec.height}
              </dd>
            </div>
            <div>
              <dt>Seed</dt>
              <dd>{job.spec.seed}</dd>
            </div>
            <div>
              <dt>Sampling</dt>
              <dd>
                {job.spec.steps} steps · CFG {job.spec.cfgScale} ·{" "}
                {samplerLabels[job.spec.sampler]} ·{" "}
                {jobSchedulerLabels[job.spec.scheduler]}
              </dd>
            </div>
            {job.spec.loras && (
              <div>
                <dt>LoRA adapters</dt>
                <dd>
                  {job.spec.loras.length === 0
                    ? "None"
                    : job.spec.loras
                        .map((lora) => `${lora.displayName} (${lora.weight})`)
                        .join(", ")}
                </dd>
              </div>
            )}
            <div className="image-detail-fact-wide">
              <dt>Provenance</dt>
              <dd>Generated locally by DM Studio.</dd>
            </div>
          </dl>
        </ImageDetailDialog>
      )}
    </>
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
    <>
      <div className="create-result-preview">
        <JobImage job={job} />
      </div>
      <div
        aria-label="Generation details"
        className="create-result-info"
        role="region"
      >
        <div className="create-result-status">
          <p role="status">
            <strong>{jobStatusLabel(job)}</strong>
            {job.status === "running" &&
              job.previewStep !== null &&
              (job.spec.inpainting?.area === "around_mask"
                ? " · approximate preview of the area around the mask"
                : job.spec.inpainting
                  ? " · approximate masked preview"
                  : " · preview")}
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
        {outputName && (
          <ImageContentRating key={outputName} name={outputName} />
        )}
      </div>
    </>
  );
}

export default function Create({
  active,
  preferredModelId,
  preferredModelNonce = 0,
  rerun = null,
  examplePrefill = null,
  samplePrompt = null,
  queuedSetupTrial = null,
  onOpenModels,
  onOpenLoraHelp,
}: {
  active: boolean;
  preferredModelId: string | null;
  preferredModelNonce?: number;
  samplePrompt?: CreateSamplePrompt | null;
  queuedSetupTrial?: GenerationJob | null;
  rerun?: CreateRerun | null;
  examplePrefill?: CreateExamplePrefill | null;
  onOpenModels: (modelId?: string) => void;
  onOpenLoraHelp?: () => void;
}) {
  const preferredModelRequestKey = preferredModelId
    ? `${preferredModelNonce}:${preferredModelId}`
    : null;
  const [options, setOptions] = useState<GenerationOptionsResponse | null>(
    null,
  );
  const [optionsError, setOptionsError] = useState<string | null>(null);
  const [rerunCheckError, setRerunCheckError] = useState<string | null>(null);
  const [queueError, setQueueError] = useState<string | null>(null);
  const [attempt, setAttempt] = useState(0);
  const [subscribedAttempt, setSubscribedAttempt] = useState<number | null>(
    null,
  );
  const [{ jobs }, dispatchQueue] = useReducer(queueViewReducer, {
    jobs: [],
    retired: new Set<string>(),
  });
  const [selectedJobId, setSelectedJobId] = useState<string | null | undefined>(
    undefined,
  );
  const [sourceImage, setSourceImage] = useState<RerunSourceImage | null>(null);
  const [preparingHistory, setPreparingHistory] = useState(false);
  const historyRequest = useRef(0);
  const [modelId, setModelId] = useState<string | null>(null);
  const [appliedSetupTrialId, setAppliedSetupTrialId] = useState<string | null>(
    null,
  );
  const [prompt, setPrompt] = useState("");
  const [negativePrompt, setNegativePrompt] = useState("");
  const [settings, setSettings] = useState<GenerationSettings | null>(null);
  const [randomSeed, setRandomSeed] = useState(true);
  const [seed, setSeed] = useState("0");
  const [submitting, setSubmitting] = useState(false);
  const [actionBusy, setActionBusy] = useState(false);
  const [formError, setFormError] = useState<string | null>(null);
  const [inputSource, setInputSource] = useState<SelectedSourceImage | null>(
    null,
  );
  const [pickingSource, setPickingSource] = useState(false);
  const [sourcePreviewRevision, setSourcePreviewRevision] = useState(0);
  const [validatedSource, setValidatedSource] = useState<{
    sha256: string;
    ready: boolean;
  } | null>(null);
  const onSourceValidated = useCallback((sha256: string, ready: boolean) => {
    setValidatedSource({ sha256, ready });
  }, []);
  const [maskMode, setMaskMode] = useState(false);
  const [maskDirty, setMaskDirty] = useState(false);
  const [maskEditorOpen, setMaskEditorOpen] = useState(false);
  const maskEditorOpenRef = useRef(false);
  const selectedMaskRef = useRef<InpaintingSpec | null>(null);
  const inputSourceRef = useRef<SelectedSourceImage | null>(null);
  const [validatedMask, setValidatedMask] = useState<{
    sourceSha256: string;
    maskSha256: string;
    outputKey: string;
    issue: string | null;
    ready: boolean;
  } | null>(null);
  const onMaskValidated = useCallback(
    (
      sourceSha256: string,
      maskSha256: string,
      outputKey: string,
      issue: string | null,
    ) => {
      if (
        inputSourceRef.current?.sha256 !== sourceSha256 ||
        selectedMaskRef.current?.maskSha256 !== maskSha256
      )
        return;
      setValidatedMask({
        sourceSha256,
        maskSha256,
        outputKey,
        issue,
        ready: issue === null,
      });
    },
    [],
  );
  const [selectedMask, setSelectedMask] = useState<InpaintingSpec | null>(null);
  const [maskEditorRevision, setMaskEditorRevision] = useState(0);
  const maskEditorRevisionRef = useRef(0);
  const changeMaskMode = useCallback((enabled: boolean) => {
    setMaskMode(enabled);
  }, []);
  const reloadMaskEditor = useCallback(() => {
    maskEditorOpenRef.current = false;
    setMaskEditorOpen(false);
    maskEditorRevisionRef.current += 1;
    setMaskEditorRevision(maskEditorRevisionRef.current);
  }, []);
  const openMaskEditor = () => {
    reloadMaskEditor();
    maskEditorOpenRef.current = true;
    setMaskEditorOpen(true);
    setMaskDirty(true);
    changeMaskMode(true);
  };
  const closeMaskEditor = () => {
    reloadMaskEditor();
    changeMaskMode(selectedMaskRef.current !== null);
    setMaskDirty(false);
  };
  const releaseUnusedMask = useCallback((sha256: string) => {
    if (selectedMaskRef.current?.maskSha256 === sha256) return;
    void releaseGenerationMask(sha256).catch((failure: unknown) => {
      setFormError(errorText(failure, "The unused mask could not be removed."));
    });
  }, []);
  const replaceSelectedMask = useCallback(
    (mask: InpaintingSpec | null) => {
      const previous = selectedMaskRef.current;
      selectedMaskRef.current = mask;
      if (previous?.maskSha256 !== mask?.maskSha256) setValidatedMask(null);
      if (previous && previous.maskSha256 !== mask?.maskSha256) {
        releaseUnusedMask(previous.maskSha256);
      }
      setSelectedMask(mask);
    },
    [releaseUnusedMask],
  );
  const onMaskDirtyChange = useCallback(
    (dirty: boolean) => {
      if (
        maskEditorOpenRef.current &&
        maskEditorRevisionRef.current === maskEditorRevision
      )
        setMaskDirty(dirty);
    },
    [maskEditorRevision],
  );
  const releaseUnusedSource = useCallback((sha256: string) => {
    if (inputSourceRef.current?.sha256 === sha256) return;
    void releaseGenerationSourceImage(sha256).catch((failure: unknown) => {
      setFormError(
        errorText(failure, "The unused source image could not be removed."),
      );
    });
  }, []);
  const replaceInputSource = useCallback(
    (source: SelectedSourceImage | null, refresh = false) => {
      const previous = inputSourceRef.current;
      inputSourceRef.current = source;
      if (previous && previous.sha256 !== source?.sha256) {
        releaseUnusedSource(previous.sha256);
      }
      if (previous?.sha256 !== source?.sha256 || !source) {
        replaceSelectedMask(null);
        changeMaskMode(false);
        setMaskDirty(false);
        reloadMaskEditor();
      }
      if (refresh || previous?.sha256 !== source?.sha256) {
        setValidatedSource(null);
        setSourcePreviewRevision((value) => value + 1);
      }
      setInputSource(source);
    },
    [
      replaceSelectedMask,
      changeMaskMode,
      reloadMaskEditor,
      releaseUnusedSource,
    ],
  );
  const [rerunNotice, setRerunNotice] = useState(false);
  const [rerunSource, setRerunSource] = useState<
    "gallery" | "civitai" | "history" | null
  >(null);
  const [rerunDifferences, setRerunDifferences] = useState<RerunDifference[]>(
    [],
  );
  const [rerunBlocked, setRerunBlocked] = useState(false);
  const [unverifiedRerun, setUnverifiedRerun] = useState(false);
  const [selectedLoras, setSelectedLoras] = useState<LoraSelection[] | null>(
    null,
  );
  const [loraRerun, setLoraRerun] = useState<LoraRerun | null>(null);
  const [compatibilityApproval, setCompatibilityApproval] = useState("");
  const exampleSource = useRef<CivitaiExampleRerunPrefill | null>(null);
  const exampleTarget = useRef<GenerationModel | null>(null);
  const exampleSelection = useRef<string | undefined>(undefined);
  const applyExample = useCallback(
    (
      source: CivitaiExampleRerunPrefill,
      models: GenerationModel[],
      selectedModelId?: string,
      preserveText = false,
    ) => {
      const mapped = resolveCivitaiExampleRerun(
        source,
        models,
        selectedModelId,
      );
      exampleSource.current = source;
      exampleTarget.current =
        models.find((candidate) => candidate.id === mapped.modelId) ?? null;
      exampleSelection.current = selectedModelId;
      setModelId(mapped.modelId);
      setSettings(mapped.settings);
      if (!preserveText) {
        replaceInputSource(
          source.sourceImage ? { ...source.sourceImage, strength: 0.75 } : null,
        );
        setSelectedLoras(null);
        setLoraRerun(null);
        setPrompt(mapped.prompt);
        setNegativePrompt(mapped.negativePrompt);
        setRandomSeed(mapped.seed === null);
        setSeed(String(mapped.seed ?? 0));
      }
      setFormError(null);
      setRerunBlocked(false);
      setUnverifiedRerun(false);
      setRerunDifferences(
        mapped.notices.map((message, index) => ({
          code: `civitai_mapping_${index}`,
          blocking: false,
          message,
        })),
      );
      setRerunSource("civitai");
      setRerunNotice(true);
    },
    [replaceInputSource],
  );
  const [checkedRerun, setCheckedRerun] = useState<number | null>(null);
  const [checkedExamplePrefill, setCheckedExamplePrefill] = useState<
    number | null
  >(null);
  const advancedRef = useRef<HTMLDetailsElement>(null);
  const appliedRerun = useRef<number | null>(null);
  const prefilledRerun = useRef<number | null>(null);
  const appliedExamplePrefill = useRef<number | null>(null);
  const appliedPreference = useRef<string | null>(null);
  const formDraft = {
    modelId,
    prompt,
    negativePrompt,
    settings,
    randomSeed,
    seed,
    selectedLoras,
    inputSource,
    selectedMask,
    maskMode,
    maskDirty,
    maskEditorOpen,
  };
  const draftRef = useRef<typeof formDraft & { nonce: number | null }>({
    ...formDraft,
    nonce: null,
  });
  useLayoutEffect(() => {
    draftRef.current = { ...formDraft, nonce: prefilledRerun.current };
  });
  const applySavedRerun = useCallback(
    (
      request: GalleryRerunResponse["request"],
      models: GenerationModel[],
      differences: RerunDifference[],
      source: "gallery" | "history",
      sourceId?: string,
      previousRerun?: RerunRequest,
    ) => {
      exampleSource.current = null;
      exampleTarget.current = null;
      exampleSelection.current = undefined;
      setRerunSource(source);
      const draft = draftRef.current;
      // Only merge edits once this re-run's prefill has rendered.
      const previous =
        draft.nonce === prefilledRerun.current ? previousRerun : undefined;
      const changed = <T,>(value: T, original: T) =>
        previous !== undefined &&
        JSON.stringify(value) !== JSON.stringify(original);
      const selectedModelId =
        previous && changed(draft.modelId, previous.modelId)
          ? draft.modelId
          : request?.modelId;
      const rerunSourceImage =
        previousRerun?.sourceImage ??
        (request as Partial<RerunRequest> | null)?.sourceImage;
      if (request) {
        const recordedImage = request.referenceImage ?? request.imageToImage;
        const editedSource =
          previous &&
          changed(
            draft.inputSource
              ? previous.referenceImage
                ? { sourceSha256: draft.inputSource.sha256 }
                : {
                    sourceSha256: draft.inputSource.sha256,
                    strength: draft.inputSource.strength,
                  }
              : undefined,
            previous.referenceImage ?? previous.imageToImage,
          );
        replaceInputSource(
          editedSource
            ? draft.inputSource
            : recordedImage
              ? {
                  ...(rerunSourceImage?.sha256 === recordedImage.sourceSha256
                    ? rerunSourceImage
                    : {
                        sha256: recordedImage.sourceSha256,
                        name: "Saved PNG source",
                        width: 0,
                        height: 0,
                        sizeBytes: 0,
                      }),
                  strength: request.imageToImage?.strength ?? 0.75,
                }
              : null,
          previousRerun === undefined,
        );
        const editedMask =
          previous &&
          (changed(draft.selectedMask, previous.inpainting ?? null) ||
            draft.maskMode !== Boolean(previous.inpainting) ||
            draft.maskDirty ||
            draft.maskEditorOpen);
        if (!editedMask) {
          replaceSelectedMask(request.inpainting ?? null);
          changeMaskMode(Boolean(request.inpainting));
          setMaskDirty(false);
          reloadMaskEditor();
        }
        setModelId(selectedModelId ?? request.modelId);
        setSettings(
          previous && changed(draft.settings, previous.settings)
            ? draft.settings
            : request.settings,
        );
        setPrompt(
          previous && changed(draft.prompt, previous.prompt)
            ? draft.prompt
            : request.prompt,
        );
        setNegativePrompt(
          previous && changed(draft.negativePrompt, previous.negativePrompt)
            ? draft.negativePrompt
            : request.negativePrompt,
        );
        const editedSeed =
          previous &&
          (draft.randomSeed || draft.seed !== String(previous.seed));
        setRandomSeed(editedSeed ? draft.randomSeed : false);
        setSeed(editedSeed ? draft.seed : String(request.seed));
        setSelectedLoras(
          previous && changed(draft.selectedLoras, previous.loras ?? null)
            ? draft.selectedLoras
            : (request.loras ?? null),
        );
        setLoraRerun(
          request.loraRerun ??
            (request.loras && source === "history" && sourceId
              ? {
                  source: { kind: "history", id: sourceId },
                  recordedLoras: request.loras,
                }
              : null),
        );
        setCompatibilityApproval("");
      }
      const target =
        request &&
        models.find(
          (candidate) =>
            candidate.id === selectedModelId &&
            candidate.readiness === "ready" &&
            candidate.options !== null,
        );
      if (!request || !target) {
        setRerunNotice(false);
        setRerunDifferences([]);
        setRerunBlocked(true);
        setUnverifiedRerun(true);
        setFormError(
          request && source === "gallery"
            ? "Models changed while this image was being checked. Return to Gallery and try again."
            : differences
                .filter((difference) => difference.blocking)
                .map((difference) => difference.message)
                .join(" ") ||
                "The source model is no longer ready. Return to Gallery or start a New Session.",
        );
        return;
      }
      setFormError(null);
      setRerunBlocked(false);
      setUnverifiedRerun(false);
      setRerunDifferences(differences);
      setRerunNotice(true);
      advancedRef.current?.setAttribute("open", "");
    },
    [replaceInputSource, replaceSelectedMask, changeMaskMode, reloadMaskEditor],
  );
  const pendingQueueChanges = useRef<Set<string> | null>(null);
  const recordJob = useCallback((job: GenerationJob) => {
    pendingQueueChanges.current?.add(job.id);
    dispatchQueue({ type: "job", job });
  }, []);

  if (queuedSetupTrial && queuedSetupTrial.id !== appliedSetupTrialId) {
    setAppliedSetupTrialId(queuedSetupTrial.id);
    setSelectedJobId(queuedSetupTrial.id);
    setSourceImage(null);
  }
  useEffect(() => {
    if (queuedSetupTrial) recordJob(queuedSetupTrial);
  }, [queuedSetupTrial, recordJob]);

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | null = null;
    void onGenerationQueueChanged(
      (job) => {
        if (!disposed) recordJob(job);
      },
      (message) => {
        if (!disposed) setQueueError(message);
      },
    )
      .then((stop) => {
        if (disposed) stop();
        else {
          unlisten = stop;
          setSubscribedAttempt(attempt);
        }
      })
      .catch((failure: unknown) => {
        if (!disposed) {
          setQueueError(
            errorText(failure, "Could not listen for generation updates."),
          );
        }
      });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [attempt, recordJob]);

  // Readiness can change while elsewhere, including between Gallery and Create.
  useEffect(() => {
    if (!active || subscribedAttempt !== attempt) return;
    historyRequest.current += 1;
    let current = true;
    const pendingRerun =
      rerun && appliedRerun.current !== rerun.nonce ? rerun : null;
    const pendingExamplePrefill =
      examplePrefill && appliedExamplePrefill.current !== examplePrefill.nonce
        ? examplePrefill
        : null;
    const preparationRevision = historyRequest.current;
    const interveningJobs = new Set<string>();
    let optionsLoaded = false;
    pendingQueueChanges.current = interveningJobs;
    const load = async () => {
      const [response, jobList] = await Promise.all([
        getGenerationOptions(),
        listGenerationJobs(),
      ]);
      if (!current) return;
      optionsLoaded = true;
      setOptionsError(null);
      setOptions(response);
      dispatchQueue({
        type: "listing",
        jobs: jobList.jobs,
        intervening: interveningJobs,
      });
      if (pendingQueueChanges.current === interveningJobs)
        pendingQueueChanges.current = null;
      if (preparationRevision === historyRequest.current) {
        setPreparingHistory(false);
        if (pendingRerun || pendingExamplePrefill) {
          setSelectedJobId(null);
          setSourceImage(
            pendingExamplePrefill?.image
              ? {
                  kind: "civitai",
                  url: pendingExamplePrefill.image.url,
                  prompt: pendingExamplePrefill.metadata.prompt ?? "",
                }
              : pendingRerun
                ? {
                    kind: "gallery",
                    name: pendingRerun.imageName,
                    prompt: pendingRerun.prompt,
                  }
                : null,
          );
        }
        if (pendingRerun) {
          setRerunCheckError(null);
          setCheckedRerun(null);
          if (prefilledRerun.current !== pendingRerun.nonce) {
            prefilledRerun.current = pendingRerun.nonce;
            appliedPreference.current = preferredModelRequestKey;
            applySavedRerun(
              pendingRerun,
              response.models,
              [],
              "gallery",
              pendingRerun.imageName,
            );
            setRerunNotice(false);
            setRerunBlocked(true);
            setUnverifiedRerun(true);
            setFormError(null);
          }
        }
      }
      const check = pendingRerun
        ? await checkGalleryRerun(pendingRerun.imageName)
        : null;
      if (!current) return;
      if (check && check.name !== pendingRerun?.imageName) {
        throw new Error("The saved image check returned a different image.");
      }

      if (
        (pendingRerun || pendingExamplePrefill) &&
        preparationRevision !== historyRequest.current
      )
        return;
      if (pendingExamplePrefill) {
        appliedExamplePrefill.current = pendingExamplePrefill.nonce;
        setCheckedExamplePrefill(pendingExamplePrefill.nonce);
        appliedPreference.current = preferredModelRequestKey;
        applyExample(pendingExamplePrefill, response.models);
        return;
      }
      if (!pendingRerun && exampleSource.current) {
        const mapped = resolveCivitaiExampleRerun(
          exampleSource.current,
          response.models,
          exampleSelection.current,
        );
        const target = response.models.find(
          (candidate) => candidate.id === mapped.modelId,
        );
        const previous = exampleTarget.current;
        if (
          mapped.modelId !== (previous?.id ?? null) ||
          JSON.stringify(target?.options) !== JSON.stringify(previous?.options)
        ) {
          applyExample(
            exampleSource.current,
            response.models,
            exampleSelection.current,
            true,
          );
        }
      }
      if (!pendingRerun || !check) return;
      appliedRerun.current = pendingRerun.nonce;
      appliedPreference.current = preferredModelRequestKey;
      setCheckedRerun(pendingRerun.nonce);
      const differences = [...check.differences];
      const target = response.models.find(
        (candidate) => candidate.id === check.request?.modelId,
      );
      if (
        check.request &&
        target &&
        check.request.modelId !== pendingRerun.modelId
      ) {
        differences.unshift({
          code: "availability_changed",
          blocking: false,
          message: `Model availability changed since Gallery. The refreshed check selected ${target.displayName}; review your current model and settings before generating.`,
        });
      }
      applySavedRerun(
        check.request && pendingRerun.sourceImage
          ? withSourceImage(check.request, pendingRerun.sourceImage)
          : check.request,
        response.models,
        differences,
        "gallery",
        pendingRerun.imageName,
        pendingRerun,
      );
    };
    void load().catch((failure: unknown) => {
      if (
        !current ||
        ((pendingRerun || pendingExamplePrefill) &&
          preparationRevision !== historyRequest.current)
      )
        return;
      const message = errorText(failure, "Could not load generation settings.");
      if (pendingRerun && optionsLoaded) setRerunCheckError(message);
      else setOptionsError(message);
    });
    return () => {
      current = false;
      historyRequest.current += 1;
      if (pendingQueueChanges.current === interveningJobs)
        pendingQueueChanges.current = null;
    };
  }, [
    active,
    applyExample,
    applySavedRerun,
    attempt,
    examplePrefill,
    preferredModelRequestKey,
    rerun,
    subscribedAttempt,
  ]);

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
  const aroundMask = maskMode && selectedMask?.area === "around_mask";
  const effectiveSettings =
    aroundMask && settings && model
      ? {
          ...settings,
          width: model.options.defaults.width,
          height: model.options.defaults.height,
        }
      : settings;
  const invalidSettings =
    model && effectiveSettings
      ? incompatibleSettings(effectiveSettings, model.options)
      : [];
  const loraInventory = options?.loras ?? [];
  const loras = selectedLoras ?? [];
  const lorasUnsupported = model
    ? ["moss-image", "krea-2", "qwen-image", "qwen-image-2-1"].includes(
        model.architecture,
      )
    : false;
  const selectedAdapters = loras.map((selection) => ({
    selection,
    adapter: loraInventory.find(
      (candidate) =>
        candidate.sha256.toLowerCase() === selection.sha256.toLowerCase(),
    ),
  }));
  const missingAdapters = selectedAdapters.filter(
    ({ adapter }) => !adapter?.available,
  );
  const incompatibleAdapters = selectedAdapters.filter(
    ({ adapter }) =>
      adapter?.family && model && adapter.family !== model.architecture,
  );
  const loraPickerOptions = loraInventory
    .filter(
      (adapter) =>
        !model?.id.startsWith("custom:") ||
        model.defaultLoras?.some((lora) => lora.sha256 === adapter.sha256),
    )
    .filter(
      (adapter) =>
        !loras.some(
          (entry) =>
            entry.sha256.toLowerCase() === adapter.sha256.toLowerCase(),
        ),
    )
    .map((adapter) => ({ adapter, reason: loraReason(adapter, model) }))
    .sort(
      (left, right) =>
        loraReasonRank(left.reason) - loraReasonRank(right.reason),
    );
  const invalidLoraWeight = loras.some(
    ({ weight }) => !Number.isFinite(weight) || weight < -2 || weight > 2,
  );
  const unknownCompatibility = selectedAdapters.some(
    ({ adapter }) => adapter?.available && adapter.family === null,
  );
  const loraSnapshot: LoraConfirmation | null =
    model?.modelSha256 && model.components
      ? {
          modelSha256: model.modelSha256,
          components: model.components,
          loras,
        }
      : null;
  const compatibilityKey = loraSnapshot ? JSON.stringify(loraSnapshot) : "";
  const loraChanges =
    loraRerun !== null &&
    JSON.stringify(loraRerun.recordedLoras) !== JSON.stringify(loras);
  const loraBlocked =
    (lorasUnsupported && loras.length > 0) ||
    missingAdapters.length > 0 ||
    incompatibleAdapters.length > 0 ||
    invalidLoraWeight ||
    loras.length > 8 ||
    (loras.length > 0 && !loraSnapshot) ||
    (unknownCompatibility &&
      (!compatibilityKey || compatibilityApproval !== compatibilityKey)) ||
    (loraChanges && !loraSnapshot);
  const imageToImageBlocked =
    (model?.referenceImage === true && !inputSource) ||
    (inputSource !== null &&
      (!(
        model?.referenceImage ||
        (maskMode
          ? model?.inpaintingSupport?.supported
          : model?.imageToImageSupport.supported)
      ) ||
        validatedSource?.sha256 !== inputSource.sha256 ||
        !validatedSource.ready));
  const currentMaskKey = maskOutputKey(
    aroundMask,
    settings?.width ?? 0,
    settings?.height ?? 0,
  );
  const maskSizeRules = model ? sizeRules(model.options) : null;
  const inpaintingBlocked =
    maskEditorOpen ||
    (model?.referenceImage === true && (maskMode || selectedMask !== null)) ||
    (model?.inpaintingOnly && !maskMode) ||
    (maskMode &&
      (!inputSource ||
        !selectedMask ||
        maskDirty ||
        validatedMask?.sourceSha256 !== inputSource.sha256 ||
        validatedMask?.maskSha256 !== selectedMask.maskSha256 ||
        validatedMask?.outputKey !== currentMaskKey ||
        !validatedMask.ready ||
        !model?.inpaintingSupport?.supported));
  const inpaintingReason =
    model?.referenceImage && (maskMode || selectedMask)
      ? "Remove the saved mask before using this reference-edit setup."
      : maskEditorOpen
        ? "Save or close the mask editor before generating."
        : model?.inpaintingOnly && (!inputSource || !selectedMask)
          ? "This model requires a source image and a saved mask."
          : maskMode && !model?.inpaintingSupport?.supported
            ? (model?.inpaintingSupport?.reason ??
              "Inpainting is unavailable for this model.")
            : inpaintingBlocked
              ? validatedMask?.outputKey === currentMaskKey &&
                validatedMask.issue
                ? validatedMask.issue
                : "The saved mask is not ready. Edit or remove it before generating."
              : null;
  const checkingRerun =
    active && rerun !== null && checkedRerun !== rerun.nonce;
  const advancedAvailable = !!model && !!settings;
  useEffect(() => {
    if (selectedLoras?.length && modelId && advancedAvailable) {
      advancedRef.current?.setAttribute("open", "");
    }
  }, [selectedLoras, modelId, advancedAvailable]);
  // At guidance 1 the runtime skips the unconditional pass, so a negative
  // prompt has no effect.
  const guidanceFixed =
    model !== null &&
    model.options.cfgScale.minimum === model.options.cfgScale.maximum;
  const usesNegativePrompt =
    model === null || model.options.cfgScale.maximum > 1;
  const [fitEstimate] =
    useFitEstimates(
      model && effectiveSettings && loras.length === 0
        ? [
            {
              architecture: model.architecture,
              weightBytes: model.weightBytes,
              width: effectiveSettings.width,
              height: effectiveSettings.height,
            },
          ]
        : [],
    ) ?? [];

  useLayoutEffect(() => {
    if (readyModels.length === 0 || checkingRerun) return;
    let target = readyModels.find((candidate) => candidate.id === modelId);
    let usedPreference = false;
    if (
      preferredModelId &&
      preferredModelRequestKey !== appliedPreference.current
    ) {
      const preferred = readyModels.find(
        (candidate) => candidate.id === preferredModelId,
      );
      if (preferred) {
        exampleSource.current = null;
        exampleTarget.current = null;
        exampleSelection.current = undefined;
        appliedPreference.current = preferredModelRequestKey;
        target = preferred;
        usedPreference = true;
      }
    }
    if (
      !target &&
      !usedPreference &&
      !rerunNotice &&
      (modelId?.startsWith("custom:") ||
        options?.models.some(
          (candidate) =>
            candidate.id === modelId && candidate.readiness !== "ready",
        ))
    )
      return;
    target ??= readyModels[0];
    if (exampleSource.current) {
      if (target.id !== modelId || settings === null) {
        applyExample(
          exampleSource.current,
          readyModels,
          exampleSelection.current,
          true,
        );
      }
      return;
    }
    if (usedPreference && !unverifiedRerun) {
      setRerunNotice(false);
      setRerunSource(null);
      setRerunDifferences([]);
      setRerunBlocked(false);
      setFormError(null);
    } else if (modelId !== null && target.id !== modelId && rerunNotice) {
      setRerunNotice(false);
      setRerunDifferences([]);
      setRerunBlocked(true);
      setFormError(
        "The model loaded from Gallery is no longer ready. Return to Gallery to check available models, or select a model or edit the prompt to start a new request.",
      );
    }
    if (usedPreference || target.id !== modelId || settings === null) {
      const previous = readyModels.find(
        (candidate) => candidate.id === modelId,
      );
      const next = target;
      if (usedPreference || modelId === null) {
        setSelectedLoras((current) => switchedLoras(current, previous, next));
      }
      setModelId(target.id);
      setSettings((current) =>
        usedPreference
          ? target.options.defaults
          : (current ?? target.options.defaults),
      );
    }
  }, [
    readyModels,
    preferredModelId,
    preferredModelRequestKey,
    modelId,
    settings,
    rerunNotice,
    unverifiedRerun,
    applyExample,
    checkingRerun,
    options,
  ]);

  const appliedSamplePrompt = useRef<number | null>(null);
  useEffect(() => {
    const target =
      samplePrompt && appliedSamplePrompt.current !== samplePrompt.nonce
        ? readyModels.find((candidate) => candidate.id === samplePrompt.modelId)
        : undefined;
    if (samplePrompt && target) {
      appliedSamplePrompt.current = samplePrompt.nonce;
      historyRequest.current += 1;
      setPreparingHistory(false);
      setSourceImage(null);
      replaceInputSource(null);
      setSelectedJobId(null);
      exampleSource.current = null;
      exampleTarget.current = null;
      exampleSelection.current = undefined;
      appliedPreference.current = preferredModelRequestKey;
      setModelId(target.id);
      setSettings(target.options.defaults);
      setPrompt(samplePrompt.prompt);
      setNegativePrompt(samplePrompt.negativePrompt ?? "");
      setSelectedLoras(setupLoras(target));
      setLoraRerun(null);
      setCompatibilityApproval("");
      setFormError(null);
      setRerunNotice(false);
      setRerunSource(null);
      setRerunDifferences([]);
      setRerunBlocked(false);
      setUnverifiedRerun(false);
    }
  }, [samplePrompt, readyModels, preferredModelRequestKey, replaceInputSource]);

  useLayoutEffect(() => {
    if (rerunNotice) advancedRef.current?.setAttribute("open", "");
  }, [rerunNotice]);

  const selectedJob =
    selectedJobId === null
      ? undefined
      : (jobs.find((job) => job.id === selectedJobId) ?? jobs[jobs.length - 1]);

  const startNewSession = () => {
    historyRequest.current += 1;
    setPreparingHistory(false);
    setSourceImage(null);
    replaceInputSource(null);
    appliedRerun.current = rerun?.nonce ?? appliedRerun.current;
    appliedExamplePrefill.current =
      examplePrefill?.nonce ?? appliedExamplePrefill.current;
    if (rerun) setCheckedRerun(rerun.nonce);
    if (examplePrefill) setCheckedExamplePrefill(examplePrefill.nonce);
    const defaultModel = readyModels[0];
    exampleSource.current = null;
    exampleTarget.current = null;
    exampleSelection.current = undefined;
    appliedPreference.current = preferredModelRequestKey;
    setSelectedJobId(null);
    setModelId(defaultModel?.id ?? null);
    setSettings(defaultModel?.options.defaults ?? null);
    setPrompt("");
    setNegativePrompt("");
    setRandomSeed(true);
    setSeed("0");
    setSelectedLoras(setupLoras(defaultModel));
    setLoraRerun(null);
    setCompatibilityApproval("");
    setFormError(null);
    setRerunCheckError(null);
    setRerunNotice(false);
    setRerunSource(null);
    setRerunDifferences([]);
    setRerunBlocked(false);
    setUnverifiedRerun(false);
    advancedRef.current?.removeAttribute("open");
  };

  const selectHistoryJob = async (job: GenerationJob) => {
    const revision = ++historyRequest.current;
    setSelectedJobId(job.id);
    setSourceImage(null);
    replaceInputSource(
      job.spec.referenceImage || job.spec.imageToImage
        ? {
            sha256: (job.spec.referenceImage ?? job.spec.imageToImage)!
              .sourceSha256,
            name: "Saved PNG source",
            width: 0,
            height: 0,
            sizeBytes: 0,
            strength: job.spec.imageToImage?.strength ?? 0.75,
          }
        : null,
    );
    replaceSelectedMask(job.spec.inpainting ?? null);
    changeMaskMode(Boolean(job.spec.inpainting));
    setMaskDirty(false);
    reloadMaskEditor();
    setPreparingHistory(true);
    setRerunBlocked(true);
    setUnverifiedRerun(true);
    setRerunNotice(false);
    setRerunDifferences([]);
    setFormError(null);
    setSelectedLoras(null);
    setLoraRerun(null);
    setPrompt(job.spec.prompt);
    setNegativePrompt(job.spec.negativePrompt);
    setRandomSeed(false);
    setSeed(String(job.spec.seed));
    appliedRerun.current = rerun?.nonce ?? appliedRerun.current;
    appliedExamplePrefill.current =
      examplePrefill?.nonce ?? appliedExamplePrefill.current;
    if (rerun) setCheckedRerun(rerun.nonce);
    if (examplePrefill) setCheckedExamplePrefill(examplePrefill.nonce);
    exampleSource.current = null;
    exampleTarget.current = null;
    exampleSelection.current = undefined;
    appliedPreference.current = preferredModelRequestKey;
    try {
      const outputName =
        job.status === "completed"
          ? job.outputPath?.split(/[\\/]/).pop()
          : null;
      if (job.status === "completed" && !outputName) {
        throw new Error("The saved image is unavailable.");
      }
      if (outputName) {
        const check = await checkGalleryRerun(outputName);
        if (revision !== historyRequest.current) return;
        if (check.name !== outputName)
          throw new Error("The saved image check returned a different image.");
        applySavedRerun(
          check.request,
          options?.models ?? [],
          check.differences,
          "history",
          outputName,
        );
      } else {
        const eligible = readyModels.filter((candidate) =>
          job.spec.referenceImage
            ? candidate.referenceImage
            : candidate.referenceImage
              ? false
              : job.spec.inpainting
                ? candidate.inpaintingSupport?.supported
                : !candidate.inpaintingOnly,
        );
        const exact = eligible.find(
          (candidate) =>
            candidate.modelSha256 === job.spec.modelSha256 &&
            candidate.settings.kind === job.spec.settings.kind &&
            candidate.settings.id === job.spec.settings.id &&
            candidate.settings.revision === job.spec.settings.revision &&
            JSON.stringify(
              [...(candidate.components ?? [])].sort((a, b) =>
                a.slot.localeCompare(b.slot),
              ),
            ) ===
              JSON.stringify(
                [...(job.spec.components ?? [])].sort((a, b) =>
                  a.slot.localeCompare(b.slot),
                ),
              ),
        );
        const target = exact ?? eligible[0];
        const differences: RerunDifference[] = [];
        const recorded: GenerationSettings = {
          width: job.spec.width,
          height: job.spec.height,
          steps: job.spec.steps,
          cfgScale: job.spec.cfgScale,
          sampler: job.spec.sampler,
          scheduler:
            job.spec.scheduler === "discrete" ? "normal" : job.spec.scheduler,
          flowShift: job.spec.flowShift,
          sigmas: job.spec.sigmas,
        };
        const bounds = target?.options;
        const compatible =
          bounds &&
          recorded.width >= bounds.width.minimum &&
          recorded.width <= bounds.width.maximum &&
          recorded.height >= bounds.height.minimum &&
          recorded.height <= bounds.height.maximum &&
          recorded.width % bounds.dimensionMultiple === 0 &&
          recorded.height % bounds.dimensionMultiple === 0 &&
          recorded.steps >= bounds.steps.minimum &&
          recorded.steps <= bounds.steps.maximum &&
          recorded.cfgScale >= bounds.cfgScale.minimum &&
          recorded.cfgScale <= bounds.cfgScale.maximum &&
          (recorded.flowShift === undefined || recorded.flowShift === null
            ? bounds.defaults.flowShift === undefined ||
              bounds.defaults.flowShift === null
            : bounds.flowShift !== undefined &&
              bounds.flowShift !== null &&
              recorded.flowShift >= bounds.flowShift.minimum &&
              recorded.flowShift <= bounds.flowShift.maximum) &&
          (recorded.sigmas === undefined || recorded.sigmas === null
            ? bounds.defaults.sigmas === undefined ||
              bounds.defaults.sigmas === null
            : true) &&
          bounds.samplers.includes(recorded.sampler) &&
          bounds.schedulers.includes(recorded.scheduler);
        if (target && !exact) {
          differences.push({
            code: "history_model_changed",
            blocking: false,
            message: `The original model/settings are unavailable. Using ${target.displayName}; results will differ.`,
          });
        }
        if (target && !compatible) {
          differences.push({
            code: "settings_defaulted",
            blocking: false,
            message:
              "The recorded settings are no longer supported. Using the model's recommended settings.",
          });
        }
        applySavedRerun(
          target
            ? {
                modelId: target.id,
                prompt: job.spec.prompt,
                negativePrompt: job.spec.negativePrompt,
                settings: compatible ? recorded : target.options.defaults,
                seed: job.spec.seed,
                imageToImage: job.spec.imageToImage,
                referenceImage: job.spec.referenceImage,
                inpainting: job.spec.inpainting,
                loras: job.spec.loras?.map(({ sha256, weight }) => ({
                  sha256,
                  weight,
                })),
              }
            : null,
          options?.models ?? [],
          differences,
          "history",
          job.id,
        );
      }
    } catch (failure: unknown) {
      if (revision === historyRequest.current)
        setFormError(
          errorText(failure, "Could not prepare this history item."),
        );
    } finally {
      if (revision === historyRequest.current) setPreparingHistory(false);
    }
  };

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

  const chooseInputSource = async () => {
    const revision = historyRequest.current;
    setPickingSource(true);
    setFormError(null);
    try {
      const source = await pickGenerationSourceImage();
      if (revision !== historyRequest.current) {
        if (source && source.sha256 !== inputSourceRef.current?.sha256) {
          await releaseGenerationSourceImage(source.sha256);
        }
        return;
      }
      if (source) replaceInputSource({ ...source, strength: 0.75 }, true);
    } catch (failure: unknown) {
      setFormError(
        errorText(
          failure,
          "The source image could not be selected or released.",
        ),
      );
    } finally {
      setPickingSource(false);
    }
  };

  const runAction = async (action: () => Promise<{ job: GenerationJob }>) => {
    setActionBusy(true);
    setFormError(null);
    try {
      const { job } = await action();
      recordJob(job);
      setSourceImage(null);
      setSelectedJobId(job.id);
    } catch (failure: unknown) {
      setFormError(errorText(failure, "The request failed."));
    } finally {
      setActionBusy(false);
    }
  };

  const submit = async () => {
    if (
      !model ||
      !settings ||
      !effectiveSettings ||
      optionsError ||
      checkingRerun ||
      rerunBlocked ||
      unverifiedRerun ||
      loraBlocked ||
      imageToImageBlocked ||
      inpaintingBlocked ||
      invalidSettings.length > 0
    )
      return;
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
    const preparationRevision = historyRequest.current;
    try {
      const { job } = await enqueueGeneration({
        modelId: model.id,
        prompt,
        negativePrompt: usesNegativePrompt ? negativePrompt : "",
        settings: effectiveSettings,
        seed: randomSeed ? null : seedValue,
        ...(inputSource
          ? model.referenceImage
            ? { referenceImage: { sourceSha256: inputSource.sha256 } }
            : {
                imageToImage: {
                  sourceSha256: inputSource.sha256,
                  strength: inputSource.strength,
                },
              }
          : {}),
        ...(maskMode && selectedMask ? { inpainting: selectedMask } : {}),
        ...(selectedLoras !== null ? { loras: selectedLoras } : {}),
        ...(unknownCompatibility && loraSnapshot
          ? { loraConfirmation: loraSnapshot }
          : {}),
        ...(loraRerun
          ? {
              loraRerun: {
                ...loraRerun,
                ...(loraChanges && loraSnapshot
                  ? { confirmation: loraSnapshot }
                  : {}),
              },
            }
          : {}),
      });
      recordJob(job);
      if (preparationRevision === historyRequest.current) {
        setSourceImage(null);
        setSelectedJobId(job.id);
        setRerunNotice(false);
        setRerunDifferences([]);
      }
    } catch (failure: unknown) {
      setFormError(errorText(failure, "The image could not be queued."));
    } finally {
      setSubmitting(false);
    }
  };

  if (queueError || (optionsError && !options)) {
    return (
      <section className="create-workspace">
        <p className="dependency-error" role="alert">
          {queueError ?? optionsError}
        </p>
        <button
          className="button-secondary"
          onClick={() => {
            setOptionsError(null);
            setQueueError(null);
            setAttempt((value) => value + 1);
          }}
          type="button"
        >
          Try again
        </button>
      </section>
    );
  }
  if (!options || subscribedAttempt !== attempt) {
    return (
      <p className="loading-state" role="status">
        Loading models you can create with…
      </p>
    );
  }
  if (
    active &&
    examplePrefill &&
    checkedExamplePrefill !== examplePrefill.nonce
  ) {
    return (
      <p className="loading-state" role="status">
        Preparing the selected example…
      </p>
    );
  }
  if (readyModels.length === 0 && rerunSource === null) {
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
        <button
          className="button-primary"
          onClick={() => onOpenModels()}
          type="button"
        >
          Go to Models <span aria-hidden="true">→</span>
        </button>
      </section>
    );
  }

  const presets = ["Square", "Portrait", "Landscape"].flatMap((label) => {
    const preset = model?.options.presets.find(
      (candidate) => candidate.label === label,
    );
    return preset ? [preset] : [];
  });
  const setupModels = options.models.filter(
    (candidate) => candidate.kind === "setup",
  );
  const fileModels = readyModels.filter(
    (candidate) => candidate.kind === "file",
  );
  const modelOption = (candidate: GenerationModel) => (
    <option key={candidate.id} value={candidate.id}>
      {candidate.displayName}
      {candidate.inpaintingOnly ? " (inpainting only)" : ""}
      {candidate.readiness !== "ready"
        ? ` (${candidate.readiness === "needs_files" ? "missing files" : "unavailable"})`
        : ""}
    </option>
  );
  const runtimeBlocked = !options.runtime.available;
  const orderedJobs = [...jobs].reverse();

  return (
    <div className="create-layout">
      <section aria-label="Generation queue" className="create-queue">
        <header className="create-queue-header">
          <h2>This session</h2>
          <button
            className="button-secondary"
            disabled={submitting || actionBusy}
            onClick={startNewSession}
            type="button"
          >
            + New Session
          </button>
        </header>
        <div className="create-queue-scroll">
          {orderedJobs.length === 0 ? (
            <p className="muted-copy">No generations this session yet.</p>
          ) : (
            <ul>
              {orderedJobs.map((job) => (
                <li key={job.id}>
                  <button
                    aria-pressed={job.id === selectedJob?.id}
                    className="create-queue-item"
                    disabled={submitting || actionBusy}
                    onClick={() => void selectHistoryJob(job)}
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
          )}
          <p className="muted-copy">
            Finished images are saved on this device. The queue resets when DM
            Studio restarts.
          </p>
        </div>
      </section>
      <section aria-label="Result" className="create-result">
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
        ) : sourceImage ? (
          <>
            <div className="create-result-preview">
              <SourceImage
                key={
                  sourceImage.kind === "gallery"
                    ? sourceImage.name
                    : sourceImage.url
                }
                image={sourceImage}
              />
            </div>
            <div
              aria-label="Generation details"
              className="create-result-info"
              role="region"
            >
              <p className="eyebrow">
                Re-run source ·{" "}
                {sourceImage.kind === "gallery" ? "Gallery" : "CivitAI"}
              </p>
              <p className="muted-copy">
                This is the source image, not a new generation. Review the
                parameters before selecting Generate.
              </p>
            </div>
          </>
        ) : (
          <>
            <div className="create-result-preview">
              <div className="create-result-empty">
                <p className="eyebrow">Every image starts with an idea</p>
                <p className="empty-copy">
                  Describe what you want to see and select Generate. Your image
                  appears here as it forms.
                </p>
              </div>
            </div>
            <div
              aria-label="Generation details"
              className="create-result-info"
              role="region"
            >
              <p className="muted-copy">
                Status, settings, and seed for the selected generation appear
                here.
              </p>
            </div>
          </>
        )}
      </section>
      <form
        aria-label="Image settings"
        className="create-controls"
        onSubmit={(event) => {
          event.preventDefault();
          if (!submitting && !runtimeBlocked && !rerunBlocked) void submit();
        }}
      >
        <div className="create-controls-scroll">
          {preparingHistory && (
            <p role="status">Checking selected generation…</p>
          )}
          {unverifiedRerun && !preparingHistory && !checkingRerun && (
            <p role="status">
              Saved settings could not be verified. Select another history item
              or start a New Session before generating.
            </p>
          )}
          {readyModels.length === 0 && (
            <div className="create-blocker">
              <p>
                No model is ready to create with yet. Your source parameters are
                retained.
              </p>
              <button
                type="button"
                className="button-primary"
                onClick={() => onOpenModels()}
              >
                Go to Models
              </button>
            </div>
          )}
          <label htmlFor="create-model">Model</label>
          {checkingRerun && !optionsError && !rerunCheckError && (
            <p role="status">Checking the saved image and available models…</p>
          )}
          {(optionsError || rerunCheckError) && (
            <div className="create-blocker" role="alert">
              <p>{optionsError ?? rerunCheckError}</p>
              <button
                className="button-secondary"
                type="button"
                onClick={() => {
                  setOptionsError(null);
                  setRerunCheckError(null);
                  setAttempt((value) => value + 1);
                }}
              >
                Try again
              </button>
            </div>
          )}
          <select
            disabled={readyModels.length === 0}
            aria-describedby={model ? "create-model-settings" : undefined}
            id="create-model"
            value={modelId ?? ""}
            onChange={(event) => {
              const next = options.models.find(
                (candidate) => candidate.id === event.target.value,
              );
              if (next) {
                if (!checkingRerun) historyRequest.current += 1;
                setPreparingHistory(false);
                exampleSource.current = null;
                exampleTarget.current = null;
                exampleSelection.current = undefined;
                appliedPreference.current = preferredModelRequestKey;
                setModelId(next.id);
                setSettings((current) =>
                  next.id.startsWith("custom:")
                    ? (next.options?.defaults ?? null)
                    : (current ?? next.options?.defaults ?? null),
                );
                if (!loraRerun) {
                  setSelectedLoras((current) =>
                    next.id.startsWith("custom:")
                      ? setupLoras(next)
                      : switchedLoras(current, model, next),
                  );
                }
                if (!unverifiedRerun) {
                  setRerunNotice(false);
                  setRerunSource(null);
                  setRerunDifferences([]);
                  if (rerunBlocked) {
                    setRerunBlocked(false);
                    setFormError(null);
                  }
                }
              }
            }}
          >
            {readyModels.length === 0 && (
              <option value="">No ready local model</option>
            )}
            {modelId?.startsWith("custom:") &&
              !options.models.some((candidate) => candidate.id === modelId) && (
                <option value={modelId} disabled>
                  Saved setup changed — select a current setup
                </option>
              )}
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
          {model?.id.startsWith("custom:") && (
            <p className="muted-copy">
              Changes here are temporary. Manage saved defaults, verified LoRAs
              and named test prompts in Models.
            </p>
          )}
          {!model &&
            modelId?.startsWith("custom:") &&
            !options.models.some((candidate) => candidate.id === modelId) && (
              <p className="dependency-error" role="status">
                This saved setup changed or was deleted. Select a current setup
                before generating.
              </p>
            )}
          {!model &&
            options.models.find((candidate) => candidate.id === modelId)
              ?.message && (
              <p role="status" className="dependency-error">
                {
                  options.models.find((candidate) => candidate.id === modelId)
                    ?.message
                }
              </p>
            )}
          {model && (
            <p className="muted-copy">
              Model name:{" "}
              <button
                className="link-button"
                type="button"
                onClick={() => onOpenModels(model.id)}
              >
                {model.displayName}
              </button>
            </p>
          )}
          {model && (
            <p className="muted-copy" id="create-model-settings">
              Model family: {architectureLabel(model.architecture)}
              {model.inpaintingOnly && " · Inpainting only"}
            </p>
          )}
          {model && invalidSettings.length > 0 && (
            <p className="dependency-error" role="status">
              Update these settings for {model.displayName}:{" "}
              {invalidSettings.join(", ")}.
            </p>
          )}

          {loraBlocked && advancedAvailable && (
            <p className="dependency-error" role="status">
              <button
                className="link-button"
                type="button"
                onClick={() => {
                  const advanced = advancedRef.current;
                  if (advanced) {
                    advanced.open = true;
                    advanced.querySelector("summary")?.focus();
                  }
                }}
              >
                Review LoRA settings in Advanced
              </button>{" "}
              before generating.
            </p>
          )}

          <fieldset className="create-image-to-image">
            <legend>
              {model?.referenceImage ? "Reference image" : "Image-to-image"}{" "}
              <CreateInfo
                id="create-source-info"
                label="About source images"
                guidanceLabel="Source image guidance"
              >
                {() => (
                  <span>
                    Start from an opaque PNG, JPEG, or BMP.
                    {!model?.referenceImage &&
                      " The image is center-cropped and resized to the selected output dimensions."}{" "}
                    Transparent images are not supported.
                  </span>
                )}
              </CreateInfo>
            </legend>
            {model &&
              !model.referenceImage &&
              !model.imageToImageSupport.supported && (
                <p className="muted-copy" role="status">
                  {model.imageToImageSupport.reason}
                </p>
              )}
            {model?.referenceImage && !inputSource && (
              <p className="muted-copy" role="status">
                Choose a reference image before generating.
              </p>
            )}
            {model?.referenceImage && (selectedMask || maskMode) && (
              <button
                type="button"
                className="button-secondary"
                onClick={() => {
                  changeMaskMode(false);
                  setMaskDirty(false);
                  reloadMaskEditor();
                  replaceSelectedMask(null);
                }}
              >
                Remove mask
              </button>
            )}
            {!inputSource && (
              <button
                className="button-secondary"
                disabled={
                  (!model?.referenceImage &&
                    !model?.imageToImageSupport.supported &&
                    !model?.inpaintingSupport?.supported) ||
                  pickingSource
                }
                onClick={() => void chooseInputSource()}
                type="button"
              >
                {pickingSource ? "Choosing…" : "Choose source image"}
              </button>
            )}
            {inputSource && (
              <div className="create-image-to-image-source">
                <div className="create-source-preview">
                  <InputSourcePreview
                    key={`${inputSource.sha256}:${sourcePreviewRevision}`}
                    source={inputSource}
                    outputWidth={settings?.width ?? 0}
                    outputHeight={settings?.height ?? 0}
                    aroundMask={aroundMask}
                    onValidated={onSourceValidated}
                    onAbandonedSource={releaseUnusedSource}
                    mask={selectedMask}
                    onMaskValidated={onMaskValidated}
                    onAbandonedMask={releaseUnusedMask}
                  />
                  <button
                    className="create-source-replace"
                    disabled={
                      (!model?.referenceImage &&
                        !model?.imageToImageSupport.supported &&
                        !model?.inpaintingSupport?.supported) ||
                      pickingSource
                    }
                    onClick={() => void chooseInputSource()}
                    type="button"
                    aria-label="Replace source image"
                    title={pickingSource ? "Choosing…" : "Replace source image"}
                  >
                    <svg aria-hidden="true" viewBox="0 0 24 24">
                      <path d="M4 10a8 8 0 0 1 13-4l3 3M20 3v6h-6M20 14a8 8 0 0 1-13 4l-3-3M4 21v-6h6" />
                    </svg>
                  </button>
                  <button
                    className="create-source-remove"
                    onClick={() => replaceInputSource(null)}
                    type="button"
                    aria-label="Remove source image"
                    title="Remove source image"
                  >
                    <svg aria-hidden="true" viewBox="0 0 24 24">
                      <path d="M6 6l12 12M6 18L18 6" />
                    </svg>
                  </button>
                </div>
                {inputSource.name !== "Saved PNG source" && (
                  <p className="muted-copy">
                    {inputSource.name}
                    {inputSource.width > 0 &&
                      ` · ${inputSource.width} × ${inputSource.height}`}
                  </p>
                )}
                {!model?.referenceImage && (
                  <>
                    <div className="create-control-heading">
                      <label htmlFor="create-image-strength">
                        Denoising strength ({inputSource.strength.toFixed(2)})
                      </label>
                      <CreateInfo
                        id="create-strength-info"
                        label="About denoising strength"
                        guidanceLabel="Denoising strength guidance"
                      >
                        {() => (
                          <span>
                            Low strength mainly preserves or reconstructs the
                            source, so masked edits may be subtle. For stronger
                            replacements, try 0.65-0.85; prompt adherence
                            depends on the model. Intermediate masked previews
                            are approximate, blocky latent projections, not
                            decoded images. To remove an object with Fill from
                            surroundings, describe only the background and try
                            0.9-1.0.
                          </span>
                        )}
                      </CreateInfo>
                    </div>
                    <input
                      id="create-image-strength"
                      type="range"
                      min={0.05}
                      max={1}
                      step={0.05}
                      value={inputSource.strength}
                      onChange={(event) =>
                        replaceInputSource({
                          ...inputSource,
                          strength: Number(event.target.value),
                        })
                      }
                    />
                  </>
                )}
              </div>
            )}
            {!model?.referenceImage && (
              <div className="create-inpainting">
                <div className="create-control-heading">
                  <strong>Inpainting</strong>
                  <CreateInfo
                    id="create-inpainting-info"
                    label="About inpainting"
                    guidanceLabel="Inpainting guidance"
                  >
                    {() => (
                      <span>
                        Paint a mask to edit only part of the source image.
                      </span>
                    )}
                  </CreateInfo>
                </div>
                {!model?.inpaintingSupport?.supported && (
                  <p className="muted-copy" role="status">
                    {model?.inpaintingSupport?.reason ??
                      "Inpainting is unavailable for this model."}
                  </p>
                )}
                {inputSource && (
                  <div className="create-mask-actions">
                    <button
                      type="button"
                      className="button-secondary"
                      disabled={!model?.inpaintingSupport?.supported}
                      onClick={openMaskEditor}
                    >
                      {selectedMask ? "Edit mask" : "Paint a mask"}
                    </button>
                    {selectedMask && (
                      <button
                        type="button"
                        className="button-secondary"
                        onClick={() => {
                          changeMaskMode(false);
                          setMaskDirty(false);
                          reloadMaskEditor();
                          replaceSelectedMask(null);
                        }}
                      >
                        Remove mask
                      </button>
                    )}
                  </div>
                )}
                {inputSource && maskEditorOpen && (
                  <MaskEditor
                    key={`${inputSource.sha256}:${maskEditorRevision}`}
                    sourceSha256={inputSource.sha256}
                    outputWidth={settings?.width ?? 0}
                    outputHeight={settings?.height ?? 0}
                    sizeRules={maskSizeRules}
                    initialMask={selectedMask}
                    onDirtyChange={onMaskDirtyChange}
                    onAbandonedError={setFormError}
                    onAbandonedMask={releaseUnusedMask}
                    onAbandonedSource={releaseUnusedSource}
                    onClose={closeMaskEditor}
                    onSaved={(mask) => {
                      if (
                        !maskEditorOpenRef.current ||
                        inputSourceRef.current?.sha256 !== inputSource.sha256 ||
                        maskEditorRevisionRef.current !== maskEditorRevision
                      ) {
                        releaseUnusedMask(mask.maskSha256);
                        return;
                      }
                      replaceSelectedMask(mask);
                      setMaskDirty(false);
                      reloadMaskEditor();
                      changeMaskMode(true);
                    }}
                  />
                )}
              </div>
            )}
          </fieldset>

          <label htmlFor="create-prompt">Prompt</label>
          <textarea
            id="create-prompt"
            placeholder="A red paper kite in a blue sky"
            rows={4}
            value={prompt}
            onChange={(event) => {
              setPrompt(event.target.value);
              if (rerunBlocked && !unverifiedRerun) {
                setRerunBlocked(false);
                setFormError(null);
              }
            }}
            onKeyDown={(event) => {
              if (event.key === "Enter" && (event.metaKey || event.ctrlKey)) {
                event.preventDefault();
                event.currentTarget.form?.requestSubmit();
              }
            }}
          />

          {!settings && rerunSource === "civitai" && (
            <>
              <label htmlFor="create-negative">Negative prompt</label>
              <textarea
                id="create-negative"
                value={negativePrompt}
                onChange={(event) => setNegativePrompt(event.target.value)}
              />
              <p>
                Seed: {randomSeed ? "Random" : seed}. Other source settings will
                be matched when a model is ready.
              </p>
            </>
          )}
          {settings && aroundMask && (
            <p className="muted-copy" role="note">
              Size: the area around the mask is generated at the model&apos;s
              native size and blended back; the result keeps the source size
              {inputSource && inputSource.width > 0
                ? ` (${inputSource.width} × ${inputSource.height})`
                : ""}
              .
            </p>
          )}
          {settings && !aroundMask && (
            <>
              <fieldset className="create-presets">
                <legend>Size</legend>
                <div className="create-presets-grid">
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
                </div>
              </fieldset>
              {model && (
                <div className="create-dimensions">
                  <div>
                    <label htmlFor="create-width">Width</label>
                    <input
                      id="create-width"
                      type="number"
                      required
                      min={model.options.width.minimum}
                      max={model.options.width.maximum}
                      step={model.options.dimensionMultiple}
                      value={settings.width}
                      onChange={(event) =>
                        updateSetting("width", Number(event.target.value))
                      }
                      aria-describedby="create-dimensions-help"
                    />
                  </div>
                  <div>
                    <label htmlFor="create-height">Height</label>
                    <input
                      id="create-height"
                      type="number"
                      required
                      min={model.options.height.minimum}
                      max={model.options.height.maximum}
                      step={model.options.dimensionMultiple}
                      value={settings.height}
                      onChange={(event) =>
                        updateSetting("height", Number(event.target.value))
                      }
                      aria-describedby="create-dimensions-help"
                    />
                  </div>
                  <small id="create-dimensions-help">
                    Pixels, in multiples of {model.options.dimensionMultiple}.
                  </small>
                </div>
              )}
            </>
          )}

          {settings && model && (
            <details className="create-advanced" ref={advancedRef}>
              <summary>Advanced</summary>
              <fieldset className="create-loras">
                <legend>
                  LoRA adapters (up to 8){" "}
                  <CreateInfo
                    id="create-lora-info"
                    label="About LoRA adapters"
                    guidanceLabel="LoRA adapter guidance"
                  >
                    {(dismiss) => (
                      <>
                        <span>
                          Add up to eight adapters. The number beside each name
                          is its strength: -2 to 2, default 1; 0 has no effect.
                          Family matches are suggestions, not a guarantee of
                          compatibility. Disabled adapters belong to a different
                          model family or have missing or changed files. Unknown
                          compatibility requires confirmation.
                        </span>
                        {onOpenLoraHelp && (
                          <button
                            className="link-button"
                            type="button"
                            onClick={() => {
                              dismiss();
                              onOpenLoraHelp();
                            }}
                          >
                            More about LoRAs in Help
                          </button>
                        )}
                      </>
                    )}
                  </CreateInfo>
                </legend>
                {lorasUnsupported && (
                  <p role="status">
                    LoRA adapters are not yet supported for this model family.
                    Remove any selected adapters before generating.
                  </p>
                )}
                {!lorasUnsupported &&
                  loraInventory.length === 0 &&
                  loras.length === 0 && (
                    <p className="muted-copy">
                      Import or download a SafeTensors LoRA in Models to select
                      it.
                    </p>
                  )}
                {loraInventory.length > 0 && (
                  <div className="create-lora-picker">
                    <select
                      aria-label="LoRA adapter to add"
                      value=""
                      disabled={lorasUnsupported || loras.length >= 8}
                      onChange={(event) => {
                        const choice = loraPickerOptions.find(
                          ({ adapter }) =>
                            adapter.sha256 === event.target.value,
                        );
                        if (
                          loras.length < 8 &&
                          choice &&
                          (choice.reason === null ||
                            choice.reason === "unknown")
                        ) {
                          setSelectedLoras([
                            ...loras,
                            { sha256: choice.adapter.sha256, weight: 1 },
                          ]);
                        }
                      }}
                    >
                      <option value="">Choose a LoRA…</option>
                      {loraPickerOptions.map(({ adapter, reason }) => (
                        <option
                          key={adapter.sha256}
                          value={adapter.sha256}
                          disabled={reason !== null && reason !== "unknown"}
                        >
                          {adapter.displayName}
                        </option>
                      ))}
                    </select>
                    <span className="muted-copy" aria-live="polite">
                      {loras.length} / 8
                    </span>
                  </div>
                )}
                {selectedAdapters.length > 0 && (
                  <ul
                    className="create-lora-list"
                    aria-label="Added LoRA adapters"
                  >
                    {selectedAdapters.map(({ selection, adapter }) => {
                      const displayName =
                        adapter?.displayName ??
                        `Missing adapter ${selection.sha256.slice(0, 12)}`;
                      const reason = loraReason(adapter, model);
                      const disabled =
                        reason === "missing" || reason === "mismatch";
                      return (
                        <li key={selection.sha256} className="create-lora">
                          <span
                            className={`create-lora-name${disabled ? " create-lora-disabled" : ""}`}
                            title={displayName}
                          >
                            {displayName}
                          </span>
                          <input
                            aria-label={`Weight for ${displayName}`}
                            title={`Weight for ${displayName}: -2 to 2`}
                            disabled={disabled}
                            type="number"
                            min={-2}
                            max={2}
                            step="any"
                            value={
                              Number.isFinite(selection.weight)
                                ? selection.weight
                                : ""
                            }
                            onChange={(event) => {
                              const weight = event.target.valueAsNumber;
                              setSelectedLoras(
                                loras.map((entry) =>
                                  entry === selection
                                    ? { ...entry, weight }
                                    : entry,
                                ),
                              );
                            }}
                          />
                          <button
                            className="button-secondary create-lora-icon-button"
                            type="button"
                            aria-label={`Remove ${displayName}`}
                            title={`Remove ${displayName}`}
                            onClick={() => {
                              const next = loras.filter(
                                (entry) => entry !== selection,
                              );
                              setSelectedLoras(
                                next.length > 0 ||
                                  loraRerun ||
                                  (model?.defaultLoras?.length ?? 0) > 0
                                  ? next
                                  : null,
                              );
                            }}
                          >
                            <svg aria-hidden="true" viewBox="0 0 24 24">
                              <path d="m6 6 12 12M6 18 18 6" />
                            </svg>
                          </button>
                          {reason && (
                            <span
                              className={`create-lora-status ${disabled ? "create-lora-warning" : "muted-copy"}`}
                            >
                              ({loraReasonLabel[reason]})
                            </span>
                          )}
                        </li>
                      );
                    })}
                  </ul>
                )}
                {missingAdapters.length > 0 && (
                  <p role="status">
                    Re-import missing or changed adapters, or remove or replace
                    them before generating.
                  </p>
                )}
                {incompatibleAdapters.length > 0 && (
                  <p role="status">
                    Remove adapters from a different model family before
                    generating.
                  </p>
                )}
                {invalidLoraWeight && (
                  <p role="status">Enter a finite LoRA weight from -2 to 2.</p>
                )}
                {unknownCompatibility && (
                  <label>
                    <input
                      type="checkbox"
                      checked={
                        !!compatibilityKey &&
                        compatibilityApproval === compatibilityKey
                      }
                      onChange={(event) =>
                        setCompatibilityApproval(
                          event.target.checked ? compatibilityKey : "",
                        )
                      }
                    />{" "}
                    Confirm unknown LoRA compatibility for this model and
                    selection. The result may fail or differ.
                  </label>
                )}
              </fieldset>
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
                    aria-describedby={
                      settings.sigmas ? "create-sigma-fixed" : undefined
                    }
                    disabled={Boolean(settings.sigmas?.length)}
                    min={model.options.steps.minimum}
                    max={model.options.steps.maximum}
                    step={1}
                    value={settings.steps}
                    onChange={(event) =>
                      updateSetting("steps", Number(event.target.value))
                    }
                  />
                  {settings.sigmas && (
                    <small id="create-sigma-fixed">
                      This variant uses a fixed {settings.sigmas.length - 1}
                      -step sigma schedule.
                    </small>
                  )}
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
                    readOnly={
                      guidanceFixed &&
                      settings.cfgScale === model.options.cfgScale.minimum
                    }
                    step="any"
                    value={settings.cfgScale}
                    onChange={(event) =>
                      updateSetting("cfgScale", Number(event.target.value))
                    }
                  />
                  {guidanceFixed && (
                    <small id="create-cfg-fixed">
                      {settings.cfgScale === model.options.cfgScale.minimum
                        ? `Fixed at ${model.options.cfgScale.minimum} for this model.`
                        : `This model requires ${model.options.cfgScale.minimum}. Change the value to continue.`}
                    </small>
                  )}
                </div>
                {model.options.flowShift && (
                  <div>
                    <label htmlFor="create-flow-shift">Flow shift</label>
                    <input
                      id="create-flow-shift"
                      min={model.options.flowShift.minimum}
                      max={model.options.flowShift.maximum}
                      step="any"
                      type="number"
                      value={settings.flowShift ?? ""}
                      onChange={(event) =>
                        updateSetting(
                          "flowShift",
                          event.target.value === ""
                            ? null
                            : Number(event.target.value),
                        )
                      }
                    />
                  </div>
                )}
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
                    {!model.options.samplers.includes(settings.sampler) && (
                      <option value={settings.sampler} disabled>
                        {samplerLabels[settings.sampler]} (not supported)
                      </option>
                    )}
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
                    {!model.options.schedulers.includes(settings.scheduler) && (
                      <option value={settings.scheduler} disabled>
                        {schedulerLabels[settings.scheduler]} (not supported)
                      </option>
                    )}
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
                  if (model.id.startsWith("custom:"))
                    setSelectedLoras(setupLoras(model));
                  setNegativePrompt("");
                  setRandomSeed(true);
                }}
                type="button"
              >
                Reset to recommended settings
              </button>
            </details>
          )}

          {loras.length > 0 && (
            <p className="create-fit-estimate">
              Memory estimates cover the base model only; LoRA memory and
              offload behavior are not validated.
            </p>
          )}
          {fitEstimate && loras.length === 0 && (
            <p className="create-fit-estimate">
              <span>Memory</span>
              <FitEstimateBadge estimate={fitEstimate} />
              <span className="fit-estimate-tag">Estimate</span>
              {describeFitEstimate(fitEstimate) && (
                <span className="create-fit-detail">
                  {describeFitEstimate(fitEstimate)}
                </span>
              )}
              {aroundMask && (
                <span className="create-fit-detail">
                  Around-mask dimensions vary with the painted area; this
                  estimate uses the model&apos;s default size.
                </span>
              )}
            </p>
          )}
          {rerunNotice && (
            <>
              <p className="muted-copy" role="status">
                {rerunSource === "civitai"
                  ? "Remote CivitAI example prepared."
                  : rerunSource === "history"
                    ? "Session generation prepared."
                    : "Saved image prepared."}{" "}
                Review Notes before generating.
              </p>
              <details className="create-notes">
                <summary>Notes ({rerunDifferences.length + 1})</summary>
                {rerunDifferences.length > 0 && (
                  <section
                    aria-label="What's different now"
                    className="create-blocker gallery-differences"
                  >
                    <p>
                      <strong>Review what changed before generating.</strong>
                    </p>
                    <ul>
                      {rerunDifferences.map((difference) => (
                        <li key={difference.code}>{difference.message}</li>
                      ))}
                    </ul>
                  </section>
                )}
                <p className="create-rerun-notice" role="status">
                  {rerunSource === "civitai"
                    ? "Available prompt and compatible source settings are ready for review. No generation or download starts automatically."
                    : rerunDifferences.some(
                          (difference) =>
                            difference.code === "settings_defaulted",
                        )
                      ? "Prompt and seed loaded from a saved image. Review the replacement settings, then select Generate."
                      : "Settings loaded from a saved image, including its seed. Select Generate to make it again."}
                </p>
              </details>
            </>
          )}
          {runtimeBlocked && (
            <div className="create-blocker" role="alert">
              <p>
                <strong>{options.runtime.message}</strong>
              </p>
              <p>{options.runtime.recovery}</p>
            </div>
          )}
        </div>
        <footer className="create-controls-footer">
          {inpaintingReason && (
            <p className="dependency-error" role="status">
              {inpaintingReason}
            </p>
          )}
          {formError && (
            <p className="dependency-error" role="alert">
              {formError}
            </p>
          )}
          <button
            className="button-primary"
            disabled={
              submitting ||
              runtimeBlocked ||
              optionsError !== null ||
              checkingRerun ||
              rerunBlocked ||
              unverifiedRerun ||
              loraBlocked ||
              imageToImageBlocked ||
              inpaintingBlocked ||
              !model ||
              !settings ||
              invalidSettings.length > 0
            }
            type="submit"
          >
            {submitting ? "Adding…" : "Generate"}
          </button>
        </footer>
      </form>
    </div>
  );
}
