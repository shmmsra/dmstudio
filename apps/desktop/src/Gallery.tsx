import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import {
  checkGalleryRerun,
  deleteGalleryImage,
  getGalleryImageUrl,
  getGenerationSourceImage,
  retainGalleryImageAsSource,
  withSourceImage,
  type GenerationSourceImage,
  galleryContentRating,
  listGalleryImages,
  syncGalleryImages,
  onGenerationQueueChanged,
  onGalleryImageRatingChanged,
  revealGalleryImage,
  type GalleryImage,
  type GalleryRerunResponse,
  type GenerationMetadata,
} from "./core";
import { jobSchedulerLabels, samplerLabels } from "./Create";
import { architectureLabel, errorMessage, formatBytes } from "./modelLabels";
import ImageContentRating from "./ImageContentRating";
import ImageDetailDialog from "./ImageDetailDialog";
import { useToast } from "./Toasts";

const PAGE_SIZE = 48;
type SortMode = "date" | "model" | "nsfw";

function positionModelMenu(dropdown: HTMLDetailsElement | null) {
  if (!dropdown?.open) return;
  const toolbar = dropdown.parentElement;
  const menu = dropdown.querySelector<HTMLElement>(".gallery-model-options");
  if (!toolbar || !menu) return;
  const bounds = toolbar.getBoundingClientRect();
  const trigger = dropdown.getBoundingClientRect();
  const width = Math.max(0, Math.min(300, bounds.width - 24));
  const left = Math.max(
    bounds.left + 12,
    Math.min(trigger.left, bounds.right - 12 - width),
  );
  menu.style.width = `${width}px`;
  menu.style.left = `${left - trigger.left}px`;
}

function imageModel(image: GalleryImage): {
  key: string;
  label: string;
  detail: string;
} {
  if (image.metadata.state !== "recorded")
    return {
      key: "unknown",
      label: "Unknown model",
      detail: "metadata unavailable",
    };
  const { model } = image.metadata.metadata;
  const components = [...model.components].sort((left, right) =>
    left.role.localeCompare(right.role),
  );
  return {
    key: JSON.stringify([model.displayName, model.architecture, components]),
    label: model.displayName,
    detail: components.length
      ? components.map((component) => short(component.sha256)).join(" / ")
      : architectureLabel(model.architecture),
  };
}

/** A saved image and the request most recently checked in Gallery. */
export type RerunRequest = NonNullable<GalleryRerunResponse["request"]> & {
  imageName: string;
  /** Set when the saved image itself is the image-to-image source. */
  sourceImage?: GenerationSourceImage;
};

function createdAt(image: GalleryImage): number {
  return image.metadata.state === "recorded"
    ? image.metadata.metadata.createdAtUnixMs
    : image.modifiedUnixMs;
}

function formatDate(unixMs: number): string {
  return new Date(unixMs).toLocaleString(undefined, {
    dateStyle: "medium",
    timeStyle: "short",
  });
}

function imageLabel(image: GalleryImage): string {
  return image.metadata.state === "recorded"
    ? image.metadata.metadata.prompt
    : `Image saved ${formatDate(createdAt(image))}`;
}

function unrecordedExplanation(image: GalleryImage): string | null {
  switch (image.metadata.state) {
    case "recorded":
      return null;
    case "missing":
      return "DM Studio didn't record how this image was made (it was saved before images included their settings), so it can't be re-run.";
    case "unsupported":
      return "This image's settings were saved by a different version of DM Studio and can't be read here.";
    case "malformed":
      return "This image's saved settings are damaged and can't be read.";
    case "unreadable":
      return "This file isn't a readable image.";
  }
}

function short(value: string): string {
  return value.slice(0, 12);
}

type ImageLoader = (
  name: string,
  thumbnail?: boolean,
  signal?: AbortSignal,
) => Promise<string>;

/** Bound disk/IPC work; queued requests are cancelled when their view leaves. */
function useImageSources() {
  const pending = useRef<(() => void)[]>([]);
  const running = useRef(0);
  const load = useCallback<ImageLoader>(
    (name, thumbnail = false, signal) =>
      new Promise((resolve, reject) => {
        const aborted = () =>
          reject(new DOMException("Image request cancelled.", "AbortError"));
        const start = () => {
          signal?.removeEventListener("abort", cancel);
          if (signal?.aborted) {
            aborted();
            return;
          }
          running.current += 1;
          void getGalleryImageUrl(name, thumbnail)
            .then((source) => {
              if (signal?.aborted) {
                URL.revokeObjectURL(source);
                aborted();
              } else resolve(source);
            }, reject)
            .finally(() => {
              running.current -= 1;
              pending.current.shift()?.();
            });
        };
        const cancel = () => {
          const index = pending.current.indexOf(start);
          if (index >= 0) pending.current.splice(index, 1);
          aborted();
        };
        if (signal?.aborted) {
          aborted();
        } else if (running.current < 3) {
          start();
        } else {
          if (thumbnail) pending.current.push(start);
          else pending.current.unshift(start);
          signal?.addEventListener("abort", cancel, { once: true });
        }
      }),
    [],
  );
  return load;
}

function SavedImage({
  name,
  load,
  alt,
  className,
  width,
  height,
  active,
  thumbnail = false,
}: {
  name: string;
  load: ImageLoader;
  alt: string;
  className: string;
  width: number | null;
  height: number | null;
  active: boolean;
  thumbnail?: boolean;
}) {
  const frame = useRef<HTMLSpanElement>(null);
  const [nearViewport, setNearViewport] = useState(
    typeof IntersectionObserver === "undefined",
  );
  const [loaded, setLoaded] = useState<{
    name: string;
    source: string | null;
    error: string | null;
    decoded: boolean;
  } | null>(null);

  useEffect(() => {
    if (!thumbnail || !active || !frame.current) return;
    if (typeof IntersectionObserver === "undefined") return;
    const element = frame.current;
    const root = element.closest(".gallery-list-scroll");
    let observer: IntersectionObserver;
    const observe = () => {
      observer?.disconnect();
      observer = new IntersectionObserver(
        ([entry]) => setNearViewport(entry.isIntersecting),
        {
          root,
          rootMargin: `${(root?.clientHeight ?? window.innerHeight) * 2}px 0px`,
        },
      );
      observer.observe(element);
    };
    observe();
    const resizeObserver =
      root && typeof ResizeObserver !== "undefined"
        ? new ResizeObserver(observe)
        : null;
    if (root) resizeObserver?.observe(root);
    window.addEventListener("resize", observe);
    return () => {
      window.removeEventListener("resize", observe);
      resizeObserver?.disconnect();
      observer.disconnect();
    };
  }, [active, thumbnail]);

  const enabled = active && (!thumbnail || nearViewport);
  useEffect(() => {
    if (!enabled) return;
    const controller = new AbortController();
    let url: string | null = null;
    void load(name, thumbnail, controller.signal)
      .then((source) => {
        if (controller.signal.aborted) URL.revokeObjectURL(source);
        else {
          url = source;
          setLoaded({ name, source, error: null, decoded: false });
        }
      })
      .catch((failure: unknown) => {
        if (!controller.signal.aborted)
          setLoaded({
            name,
            source: null,
            error: errorMessage(failure),
            decoded: false,
          });
      });
    return () => {
      controller.abort();
      if (url) URL.revokeObjectURL(url);
      setLoaded(null);
    };
  }, [enabled, load, name, thumbnail]);

  const current = enabled && loaded?.name === name ? loaded : null;
  return (
    <span
      ref={frame}
      className={`${className} gallery-image-frame`}
      style={
        width && height ? { aspectRatio: `${width} / ${height}` } : undefined
      }
      aria-busy={enabled && !current?.decoded && !current?.error}
    >
      {current?.error ? (
        <span className="gallery-image-error" role="status">
          {current.error}
        </span>
      ) : (
        <>
          {!current?.decoded && enabled && (
            <span className="gallery-image-loading" role="status">
              <span className="gallery-spinner" aria-hidden="true" />
              <span className="visually-hidden">Loading image…</span>
            </span>
          )}
          {current?.source && (
            <img
              alt={alt}
              className="gallery-image-pixels"
              decoding="async"
              height={height ?? undefined}
              src={current.source}
              width={width ?? undefined}
              onLoad={() =>
                setLoaded((value) =>
                  value?.source === current.source
                    ? { ...value, decoded: true }
                    : value,
                )
              }
              onError={() =>
                setLoaded((value) =>
                  value?.source === current.source
                    ? {
                        ...value,
                        source: null,
                        error: "The saved image could not be displayed.",
                      }
                    : value,
                )
              }
            />
          )}
        </>
      )}
    </span>
  );
}

const componentChecksumLabels: Record<string, string> = {
  checkpoint: "Model file checksum",
  "diffusion-model": "Diffusion model checksum",
  "text-encoder-clip-l": "CLIP-L text encoder checksum",
  "text-encoder-t5-xxl": "T5-XXL text encoder checksum",
  vae: "VAE checksum",
};

function ReferenceImagePreview({ sourceSha256 }: { sourceSha256: string }) {
  const [preview, setPreview] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    let active = true;
    void getGenerationSourceImage(sourceSha256)
      .then((source) => {
        if (active) setPreview(source);
      })
      .catch((failure: unknown) => {
        if (active) setError(errorMessage(failure));
      });
    return () => {
      active = false;
    };
  }, [sourceSha256]);

  if (error) {
    return (
      <small className="gallery-reference-preview-status" role="status">
        Preview unavailable: {error}
      </small>
    );
  }
  if (!preview) {
    return (
      <small className="gallery-reference-preview-status" role="status">
        Loading reference image preview…
      </small>
    );
  }
  return (
    <img
      alt="Reference image used for this generation"
      className="gallery-reference-preview"
      onError={() =>
        setError("The retained source image could not be displayed.")
      }
      src={preview}
    />
  );
}

function MetadataFacts({
  metadata,
  image,
}: {
  metadata: GenerationMetadata;
  image: GalleryImage;
}) {
  const rating = galleryContentRating(image);
  const sampler =
    samplerLabels[metadata.sampler as keyof typeof samplerLabels] ??
    metadata.sampler;
  const scheduler =
    jobSchedulerLabels[metadata.scheduler as keyof typeof jobSchedulerLabels] ??
    metadata.scheduler;
  const componentFacts = metadata.model.components.map((component) => ({
    label:
      componentChecksumLabels[component.role] ?? `${component.role} checksum`,
    sha256: component.sha256,
  }));
  return (
    <>
      <dl className="create-job-facts gallery-facts">
        <div className="gallery-fact-wide">
          <dt>Prompt</dt>
          <dd>{metadata.prompt}</dd>
        </div>
        {metadata.negativePrompt && (
          <div className="gallery-fact-wide">
            <dt>Negative prompt</dt>
            <dd>{metadata.negativePrompt}</dd>
          </div>
        )}
        <div>
          <dt>Model</dt>
          <dd>
            {metadata.model.displayName}
            {architectureLabel(metadata.model.architecture) !==
              metadata.model.displayName && (
              <small>{architectureLabel(metadata.model.architecture)}</small>
            )}
          </dd>
        </div>
        {metadata.loras && (
          <div className="gallery-fact-wide">
            <dt>LoRA adapters</dt>
            <dd>
              {metadata.loras.length === 0
                ? "None"
                : metadata.loras
                    .map(
                      (lora) =>
                        `${lora.displayName} · weight ${lora.weight} · ${short(lora.sha256)}`,
                    )
                    .join(", ")}
            </dd>
          </div>
        )}
        {metadata.imageToImage || metadata.referenceImage ? (
          <div>
            <dt>Reference image</dt>
            <dd>
              Used
              {metadata.imageToImage &&
                ` · strength ${metadata.imageToImage.strength.toFixed(2)}`}
            </dd>
          </div>
        ) : (
          <div>
            <dt>Reference image</dt>
            <dd>Not used</dd>
          </div>
        )}
        {metadata.inpainting && (
          <div className="gallery-fact-wide">
            <dt>Inpainting mask</dt>
            <dd>
              {short(metadata.inpainting.maskSha256)} · feather{" "}
              {metadata.inpainting.feather} px ·{" "}
              {metadata.inpainting.placement === "inside"
                ? "inside painted area"
                : "across boundary"}
              {metadata.inpainting.area === "around_mask" &&
                metadata.inpainting.contextBox &&
                ` · around mask (${metadata.inpainting.contextBox.width} × ${metadata.inpainting.contextBox.height} area generated at ${metadata.inpainting.generationWidth} × ${metadata.inpainting.generationHeight})`}
              {metadata.inpainting.content === "surroundings" &&
                " · filled from surroundings"}
            </dd>
          </div>
        )}
        <div>
          <dt>Size</dt>
          <dd>
            {metadata.width} × {metadata.height}
          </dd>
        </div>
        <div>
          <dt>Seed</dt>
          <dd>{metadata.seed}</dd>
        </div>
        <div>
          <dt>Sampling</dt>
          <dd>
            {metadata.steps} steps · CFG {metadata.cfgScale} · {sampler} ·{" "}
            {scheduler}
          </dd>
        </div>
        <div>
          <dt>Settings</dt>
          <dd>
            {metadata.settings.kind === "family" ? "Family defaults" : "Setup"}{" "}
            {metadata.settings.id}, revision {metadata.settings.revision}
          </dd>
        </div>
        <div>
          <dt>Image engine</dt>
          <dd>
            {metadata.runtime.name} {short(metadata.runtime.version)} ·{" "}
            {metadata.runtime.backend.toUpperCase()}
          </dd>
        </div>
        <div>
          <dt>Created</dt>
          <dd>{formatDate(metadata.createdAtUnixMs)}</dd>
        </div>
        <div>
          <dt>Content rating</dt>
          <dd>
            {rating.state === "potential_nsfw"
              ? rating.source === "user"
                ? "Potentially NSFW — marked by you"
                : "Potentially NSFW — model or adapter flagged by CivitAI"
              : "Unknown — image content has not been assessed"}
            {image.contentRatingOverride == null &&
              metadata.contentRating?.state !== "potential_nsfw" &&
              image.sourceContentRating?.state === "potential_nsfw" && (
                <p className="muted-copy">
                  Updated source evidence; the saved PNG is unchanged.
                </p>
              )}
          </dd>
        </div>
        <div>
          <dt>Made with</dt>
          <dd>
            {metadata.app.name} {metadata.app.version}
          </dd>
        </div>
      </dl>
      {(componentFacts.length > 0 || metadata.inpainting) && (
        <details className="gallery-technical-details">
          <summary>Technical details</summary>
          <dl className="create-job-facts gallery-facts">
            {componentFacts.map((fact) => (
              <div className="gallery-fact-wide" key={fact.label}>
                <dt>{fact.label}</dt>
                <dd className="gallery-checksum">{fact.sha256}</dd>
              </div>
            ))}
            {metadata.inpainting && (
              <div className="gallery-fact-wide">
                <dt>Mask SHA-256</dt>
                <dd className="gallery-checksum">
                  {metadata.inpainting.maskSha256}
                </dd>
              </div>
            )}
          </dl>
        </details>
      )}
    </>
  );
}

function ImageDetails({
  active,
  image,
  load,
  onClose,
  onRerun,
  onDeleted,
}: {
  active: boolean;
  image: GalleryImage;
  load: ImageLoader;
  onClose: () => void;
  onRerun: (request: RerunRequest) => void;
  onDeleted: (name: string) => void;
}) {
  const recorded = image.metadata.state === "recorded";
  const [checkScope, setCheckScope] = useState({ active, recorded });
  const [check, setCheck] = useState<{
    name: string;
    result: GalleryRerunResponse | null;
    error: string | null;
  } | null>(null);
  const [confirmingDelete, setConfirmingDelete] = useState(false);
  const [busy, setBusy] = useState(false);
  const [sourcing, setSourcing] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [zoomSrc, setZoomSrc] = useState<string | null>(null);
  const [zoomError, setZoomError] = useState<string | null>(null);
  const [zoomLoading, setZoomLoading] = useState(false);
  const mounted = useRef(true);
  const zoomRequest = useRef<AbortController | null>(null);

  useEffect(() => {
    return () => zoomRequest.current?.abort();
  }, [active]);

  useEffect(() => {
    return () => {
      if (zoomSrc) URL.revokeObjectURL(zoomSrc);
    };
  }, [zoomSrc]);

  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  // Invalidate the previous visit before its result can be used again.
  if (checkScope.active !== active || checkScope.recorded !== recorded) {
    setCheckScope({ active, recorded });
    setCheck(null);
    if (!active) {
      setZoomSrc(null);
      setZoomLoading(false);
    }
  }

  useEffect(() => {
    if (!active || !recorded) return;
    let current = true;
    void checkGalleryRerun(image.name)
      .then((result) => {
        if (current) setCheck({ name: image.name, result, error: null });
      })
      .catch((failure: unknown) => {
        if (current)
          setCheck({
            name: image.name,
            result: null,
            error: errorMessage(failure),
          });
      });
    return () => {
      current = false;
    };
  }, [active, image.name, recorded]);

  const current = active && check?.name === image.name ? check : null;
  const result = current?.result ?? null;
  const explanation = unrecordedExplanation(image);

  const confirmDelete = async () => {
    setBusy(true);
    setError(null);
    try {
      await deleteGalleryImage(image.name);
      onDeleted(image.name);
    } catch (failure: unknown) {
      setError(errorMessage(failure));
      setBusy(false);
    }
  };

  const rerunFromImage = async () => {
    const request = result?.request;
    if (!request) return;
    setBusy(true);
    setSourcing(true);
    setError(null);
    try {
      const source = await retainGalleryImageAsSource(image.name);
      if (!mounted.current) return;
      setZoomSrc(null);
      onRerun({
        ...withSourceImage(request, source),
        imageName: image.name,
        sourceImage: source,
      });
    } catch (failure: unknown) {
      if (mounted.current) setError(errorMessage(failure));
    } finally {
      if (mounted.current) {
        setBusy(false);
        setSourcing(false);
      }
    }
  };

  const openZoom = async () => {
    zoomRequest.current?.abort();
    const controller = new AbortController();
    zoomRequest.current = controller;
    setZoomLoading(true);
    setZoomError(null);
    try {
      const source = await load(image.name, false, controller.signal);
      if (mounted.current && !controller.signal.aborted) setZoomSrc(source);
      else URL.revokeObjectURL(source);
    } catch (failure: unknown) {
      if (mounted.current && !controller.signal.aborted)
        setZoomError(errorMessage(failure));
    } finally {
      if (mounted.current && !controller.signal.aborted) setZoomLoading(false);
    }
  };

  return (
    <article className="gallery-detail-body">
      <button
        aria-label="Close details"
        className="detail-close gallery-detail-close"
        onClick={onClose}
        type="button"
      >
        <span aria-hidden="true" className="detail-close-icon">
          ×
        </span>
        <span aria-hidden="true" className="detail-back-label">
          ← Back
        </span>
      </button>
      <div className="gallery-detail-stage">
        <SavedImage
          active={active}
          alt={
            recorded
              ? `Saved image: ${imageLabel(image)}`
              : `Saved image ${image.name}`
          }
          className="gallery-detail-image"
          height={image.height}
          load={load}
          name={image.name}
          width={image.width}
        />
        <button
          aria-label="Open image details"
          className="image-zoom-button"
          disabled={zoomLoading}
          onClick={() => void openZoom()}
          type="button"
        >
          {zoomLoading ? "Loading image…" : "View larger"}
        </button>
      </div>

      {image.metadata.state === "recorded" && (
        <>
          {!current && (
            <p className="muted-copy" role="status">
              Checking whether this image can be made again…
            </p>
          )}
          {current?.error && (
            <p className="dependency-error" role="alert">
              {current.error}
            </p>
          )}
          {result && result.differences.length > 0 && (
            <section
              aria-label={
                result.status === "blocked"
                  ? "Why this image can't be re-run"
                  : "What's different now"
              }
              className={
                result.status === "blocked"
                  ? "create-failure gallery-differences"
                  : "create-blocker gallery-differences"
              }
            >
              <p>
                <strong>
                  {result.status === "blocked"
                    ? "This image can't be re-run right now."
                    : "You can re-run this image, but some things have changed."}
                </strong>
              </p>
              <ul>
                {result.differences.map((difference) => (
                  <li key={difference.code}>{difference.message}</li>
                ))}
              </ul>
            </section>
          )}
          <MetadataFacts metadata={image.metadata.metadata} image={image} />
        </>
      )}
      {explanation && <p className="muted-copy">{explanation}</p>}
      <ImageContentRating name={image.name} initialImage={image} />

      <div className="detail-actions">
        {recorded && (
          <button
            className="button-primary"
            disabled={!result?.request || busy}
            onClick={() =>
              result?.request &&
              onRerun({ ...result.request, imageName: image.name })
            }
            type="button"
          >
            Re-run with these settings
          </button>
        )}
        {recorded && (
          <button
            className="button-secondary"
            disabled={!result?.request || busy}
            onClick={() => void rerunFromImage()}
            type="button"
          >
            {sourcing ? "Preparing image…" : "Re-run from this image"}
          </button>
        )}
        <button
          className="button-secondary"
          disabled={busy}
          onClick={() => {
            setError(null);
            void revealGalleryImage(image.name).catch((failure: unknown) =>
              setError(errorMessage(failure)),
            );
          }}
          type="button"
        >
          {navigator.userAgent.includes("Mac")
            ? "Show in Finder"
            : "Show in file manager"}
        </button>
        {!confirmingDelete && (
          <button
            className="button-secondary button-destructive"
            disabled={busy}
            onClick={() => setConfirmingDelete(true)}
            type="button"
          >
            Delete image
          </button>
        )}
      </div>
      {confirmingDelete && (
        <section
          aria-label="Confirm image deletion"
          className="file-removal-confirmation"
        >
          <h3>Delete this image?</h3>
          <p>
            {formatBytes(image.sizeBytes)} will be permanently deleted from this
            device, including its recorded settings.
          </p>
          <div className="detail-actions">
            <button
              className="button-secondary"
              disabled={busy}
              onClick={() => setConfirmingDelete(false)}
              type="button"
            >
              Keep image
            </button>
            <button
              className="button-secondary button-destructive"
              disabled={busy}
              onClick={() => void confirmDelete()}
              type="button"
            >
              {busy ? "Deleting…" : "Confirm deletion"}
            </button>
          </div>
        </section>
      )}
      {error && !zoomSrc && (
        <p className="dependency-error" role="alert">
          {error}
        </p>
      )}
      {zoomError && (
        <p className="dependency-error" role="alert">
          Could not open image details: {zoomError}
        </p>
      )}
      {active && zoomSrc && (
        <ImageDetailDialog
          alt={
            recorded
              ? `Saved image: ${imageLabel(image)}`
              : `Saved image ${image.name}`
          }
          onClose={() => setZoomSrc(null)}
          src={zoomSrc}
          title={recorded ? "Saved image details" : "Saved image"}
        >
          {image.metadata.state === "recorded" ? (
            <>
              <MetadataFacts image={image} metadata={image.metadata.metadata} />
              {(image.metadata.metadata.referenceImage ??
                image.metadata.metadata.imageToImage) && (
                <section
                  aria-label="Reference image preview"
                  className="gallery-reference-preview-area"
                >
                  <p className="muted-copy">Reference image</p>
                  <ReferenceImagePreview
                    key={
                      (image.metadata.metadata.referenceImage ??
                        image.metadata.metadata.imageToImage)!.sourceSha256
                    }
                    sourceSha256={
                      (image.metadata.metadata.referenceImage ??
                        image.metadata.metadata.imageToImage)!.sourceSha256
                    }
                  />
                </section>
              )}
              <div className="detail-actions">
                <button
                  className="button-primary"
                  disabled={!result?.request || busy}
                  onClick={() => {
                    if (!result?.request) return;
                    setZoomSrc(null);
                    onRerun({ ...result.request, imageName: image.name });
                  }}
                  type="button"
                >
                  Re-run with these settings
                </button>
                <button
                  className="button-secondary"
                  disabled={!result?.request || busy}
                  onClick={() => void rerunFromImage()}
                  type="button"
                >
                  {sourcing ? "Preparing image…" : "Re-run from this image"}
                </button>
              </div>
              {error && (
                <p className="dependency-error" role="alert">
                  {error}
                </p>
              )}
            </>
          ) : (
            <p className="muted-copy">{explanation}</p>
          )}
        </ImageDetailDialog>
      )}
      <p className="muted-copy gallery-file-name">
        {image.name} · {formatBytes(image.sizeBytes)}
      </p>
    </article>
  );
}

export default function Gallery({
  active,
  blurMatureImages = true,
  onRerun,
  onOpenCreate,
}: {
  active: boolean;
  blurMatureImages?: boolean;
  onRerun: (request: RerunRequest) => void;
  onOpenCreate: () => void;
}) {
  const [images, setImages] = useState<GalleryImage[] | null>(null);
  const [listError, setListError] = useState<string | null>(null);
  const [refresh, setRefresh] = useState(0);
  const [selectedName, setSelectedName] = useState<string | null>(null);
  const [visibleCount, setVisibleCount] = useState(PAGE_SIZE);
  const notify = useToast();
  const [includeNsfwOverride, setIncludeNsfwOverride] = useState<
    boolean | null
  >(null);
  const [models, setModels] = useState<string[]>([]);
  const [sort, setSort] = useState<SortMode>("date");
  const [descending, setDescending] = useState(true);
  const [syncing, setSyncing] = useState(false);
  const [syncError, setSyncError] = useState<string | null>(null);
  const [sourceRevision, setSourceRevision] = useState(0);
  const modelDropdown = useRef<HTMLDetailsElement>(null);
  const load = useImageSources();
  const imageRevision = useRef(0);
  const includeNsfw = includeNsfwOverride ?? !blurMatureImages;
  const modelOptions = useMemo(() => {
    const options = new Map<string, { label: string; detail: string }>();
    for (const image of images ?? []) {
      const model = imageModel(image);
      options.set(model.key, model);
    }
    return [...options]
      .map(([key, { label, detail }]) => ({
        key,
        label:
          [...options.values()].filter((value) => value.label === label)
            .length > 1
            ? `${label} (${detail})`
            : label,
      }))
      .sort((left, right) => left.label.localeCompare(right.label));
  }, [images]);
  const filtered = useMemo(() => {
    const result = (images ?? []).filter(
      (image) =>
        (includeNsfw ||
          galleryContentRating(image).state !== "potential_nsfw") &&
        (models.length === 0 || models.includes(imageModel(image).key)),
    );
    return result.sort((left, right) => {
      const primary =
        sort === "date"
          ? createdAt(left) - createdAt(right)
          : sort === "model"
            ? imageModel(left).label.localeCompare(imageModel(right).label)
            : Number(galleryContentRating(left).state === "potential_nsfw") -
              Number(galleryContentRating(right).state === "potential_nsfw");
      return (
        primary * (descending ? -1 : 1) ||
        createdAt(right) - createdAt(left) ||
        right.name.localeCompare(left.name)
      );
    });
  }, [images, includeNsfw, models, sort, descending]);
  const resetFilters = () => {
    setIncludeNsfwOverride(null);
    setModels([]);
    setVisibleCount(PAGE_SIZE);
  };
  const syncFolder = async () => {
    setSyncing(true);
    setSyncError(null);
    // Invalidate earlier listings before and after the scan, not rating updates.
    const revision = ++imageRevision.current;
    try {
      const response = await syncGalleryImages();
      const unchanged = revision === imageRevision.current;
      imageRevision.current += 1;
      setSourceRevision((value) => value + 1);
      setListError(null);
      notify("Folder synchronized.");
      setVisibleCount(PAGE_SIZE);
      if (unchanged) setImages(response.images);
      else setRefresh((value) => value + 1);
    } catch (failure: unknown) {
      setSyncError(errorMessage(failure));
    } finally {
      setSyncing(false);
    }
  };

  useEffect(() => {
    const closeDropdown = (event: PointerEvent) => {
      if (
        event.target instanceof Node &&
        !modelDropdown.current?.contains(event.target)
      )
        modelDropdown.current?.removeAttribute("open");
    };
    document.addEventListener("pointerdown", closeDropdown);
    const reposition = () => positionModelMenu(modelDropdown.current);
    window.addEventListener("resize", reposition);
    return () => {
      document.removeEventListener("pointerdown", closeDropdown);
      window.removeEventListener("resize", reposition);
    };
  }, []);

  useLayoutEffect(() => {
    positionModelMenu(modelDropdown.current);
  }, [models, sort, descending, active, selectedName]);

  useEffect(
    () =>
      onGalleryImageRatingChanged((updated) => {
        imageRevision.current += 1;
        if (!images?.some((image) => image.name === updated.name))
          setRefresh((value) => value + 1);
        setImages(
          (current) =>
            current?.map((image) =>
              image.name === updated.name ? updated : image,
            ) ?? null,
        );
      }),
    [images],
  );

  useEffect(() => {
    if (!active) return;
    let current = true;
    const revision = imageRevision.current;
    void listGalleryImages()
      .then((response) => {
        if (!current || revision !== imageRevision.current) return;
        setListError(null);
        setImages(response.images);
      })
      .catch((failure: unknown) => {
        if (current && revision === imageRevision.current)
          setListError(errorMessage(failure));
      });
    return () => {
      current = false;
    };
  }, [active, refresh]);

  useEffect(() => {
    if (!active) return;
    let disposed = false;
    let unlisten: (() => void) | null = null;
    void onGenerationQueueChanged((job) => {
      if (job.status === "completed") setRefresh((value) => value + 1);
    }).then((stop) => {
      if (disposed) stop();
      else unlisten = stop;
    });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [active]);

  if (listError && !images) {
    return (
      <section className="create-workspace">
        <p className="dependency-error" role="alert">
          {listError}
        </p>
        <button
          className="button-secondary"
          onClick={() => {
            setListError(null);
            setRefresh((value) => value + 1);
          }}
          type="button"
        >
          Try again
        </button>
      </section>
    );
  }
  if (!images) {
    return (
      <p className="loading-state" role="status">
        Loading your images…
      </p>
    );
  }
  if (images.length === 0) {
    return (
      <section className="create-workspace" aria-labelledby="gallery-title">
        <p className="eyebrow">Nothing here yet</p>
        <h2 id="gallery-title">Images you create appear here.</h2>
        <p className="empty-copy">
          Each image keeps the prompt, model, and settings that made it, so you
          can make it again.
        </p>
        <button className="button-primary" onClick={onOpenCreate} type="button">
          Go to Create <span aria-hidden="true">→</span>
        </button>
        <button
          className="button-secondary"
          disabled={syncing}
          onClick={() => void syncFolder()}
          type="button"
        >
          {syncing ? "Syncing folder…" : "Sync folder"}
        </button>
        {syncError && (
          <p className="dependency-error" role="alert">
            {syncError}
          </p>
        )}
        <p className="muted-copy">
          Copied images here yourself? Sync folder to update the gallery.
        </p>
      </section>
    );
  }

  const selected = images.find((image) => image.name === selectedName) ?? null;
  const visible = filtered.slice(0, visibleCount);
  const directionLabel =
    sort === "date"
      ? descending
        ? "Newest first"
        : "Oldest first"
      : sort === "model"
        ? descending
          ? "Z to A"
          : "A to Z"
        : descending
          ? "NSFW first"
          : "Unmarked first";

  return (
    <div
      className="model-browser gallery-browser"
      data-detail-open={selected !== null}
    >
      <section aria-label="Saved images" className="model-browser-results">
        <div
          className="gallery-toolbar"
          role="group"
          aria-label="Gallery filters and sorting"
        >
          <label
            className="gallery-nsfw-filter"
            title="Include potentially NSFW-marked images. Thumbnail blurring is controlled separately in Settings."
          >
            <input
              type="checkbox"
              checked={includeNsfw}
              onChange={(event) => {
                setIncludeNsfwOverride(event.target.checked);
                setVisibleCount(PAGE_SIZE);
              }}
            />
            Include NSFW
          </label>
          <details
            className="gallery-model-filter"
            ref={modelDropdown}
            onToggle={(event) => positionModelMenu(event.currentTarget)}
            onKeyDown={(event) => {
              if (event.key === "Escape") {
                event.currentTarget.open = false;
                event.currentTarget.querySelector("summary")?.focus();
              }
            }}
          >
            <summary>
              Models ·{" "}
              {models.length === 0 ? "All" : `${models.length} selected`}
            </summary>
            <div className="gallery-model-options">
              <div className="gallery-model-options-header">
                <span>Filter by model</span>
                <button
                  type="button"
                  className="gallery-clear-models"
                  disabled={models.length === 0}
                  onClick={() => {
                    setModels([]);
                    setVisibleCount(PAGE_SIZE);
                  }}
                >
                  Clear all
                </button>
              </div>
              <div className="gallery-model-options-list">
                {modelOptions.map((model) => (
                  <label key={model.key}>
                    <input
                      type="checkbox"
                      checked={models.includes(model.key)}
                      onChange={(event) => {
                        setModels((current) =>
                          event.target.checked
                            ? [...current, model.key]
                            : current.filter((key) => key !== model.key),
                        );
                        setVisibleCount(PAGE_SIZE);
                      }}
                    />
                    <span>{model.label}</span>
                  </label>
                ))}
              </div>
              <p>No selection shows all models.</p>
            </div>
          </details>
          <div className="gallery-sort-controls">
            <label>
              <span className="visually-hidden">Sort by</span>
              <select
                value={sort}
                onChange={(event) => {
                  const next = event.target.value;
                  if (next !== "date" && next !== "model" && next !== "nsfw")
                    return;
                  setSort(next);
                  setDescending(next === "date");
                  setVisibleCount(PAGE_SIZE);
                }}
              >
                <option value="date">Date created</option>
                <option value="model">Model</option>
                <option value="nsfw">NSFW status</option>
              </select>
            </label>
            <button
              type="button"
              className="button-secondary"
              aria-label={`Sort direction: ${directionLabel}. Reverse order`}
              onClick={() => {
                setDescending((value) => !value);
                setVisibleCount(PAGE_SIZE);
              }}
            >
              <span aria-hidden="true">{descending ? "↓" : "↑"}</span>{" "}
              {directionLabel}
            </button>
          </div>
        </div>
        <div className="gallery-results-summary">
          <p role="status">
            {filtered.length} of {images.length} images
          </p>
          {(models.length > 0 || includeNsfwOverride !== null) && (
            <button
              type="button"
              className="gallery-clear-models"
              onClick={resetFilters}
            >
              Reset filters
            </button>
          )}
          <button
            type="button"
            className="gallery-clear-models gallery-sync"
            disabled={syncing}
            title="Update the index after files are changed outside DM Studio"
            onClick={() => void syncFolder()}
          >
            {syncing ? "Syncing folder…" : "Sync folder"}
          </button>
        </div>
        {syncError && (
          <p className="dependency-error" role="alert">
            {syncError}
          </p>
        )}
        {listError && (
          <p className="dependency-error" role="alert">
            {listError}
          </p>
        )}
        {filtered.length === 0 && (
          <div className="gallery-no-matches">
            <h3>No images match your filters.</h3>
            <p>
              Try including NSFW-marked images or clearing the model selection.
              Unrated images are not verified safe.
            </p>
          </div>
        )}
        <div className="model-list-scroll gallery-list-scroll">
          <ul className="gallery-grid" aria-label="Gallery images">
            {visible.map((image) => (
              <li key={image.name}>
                <button
                  aria-label={imageLabel(image)}
                  aria-pressed={image.name === selectedName}
                  className="gallery-tile"
                  data-blurred={
                    blurMatureImages &&
                    galleryContentRating(image).state === "potential_nsfw"
                  }
                  onClick={() => {
                    setSelectedName(image.name);
                  }}
                  title={imageLabel(image)}
                  type="button"
                >
                  <SavedImage
                    active={active}
                    thumbnail
                    key={`${image.name}-${sourceRevision}`}
                    alt=""
                    className="gallery-thumbnail"
                    height={image.height}
                    load={load}
                    name={image.name}
                    width={image.width}
                  />
                  {galleryContentRating(image).state === "potential_nsfw" && (
                    <span className="gallery-content-label">
                      Potentially NSFW
                    </span>
                  )}
                </button>
              </li>
            ))}
          </ul>
          {filtered.length > visibleCount && (
            <button
              className="button-secondary gallery-more"
              onClick={() => setVisibleCount((count) => count + PAGE_SIZE)}
              type="button"
            >
              Show more ({filtered.length - visibleCount} more)
            </button>
          )}
        </div>
      </section>
      <section aria-label="Image details" className="model-browser-detail">
        {selected ? (
          <ImageDetails
            active={active}
            image={selected}
            key={`${selected.name}-${sourceRevision}`}
            load={load}
            onClose={() => setSelectedName(null)}
            onDeleted={(name) => {
              setImages((current) =>
                (current ?? []).filter((image) => image.name !== name),
              );
              setSelectedName(null);
              notify("Image deleted.");
            }}
            onRerun={onRerun}
          />
        ) : (
          <div className="model-detail-empty">
            <h3>Choose an image</h3>
            <p>
              Its prompt, model, and settings appear here, with an option to
              make it again.
            </p>
          </div>
        )}
      </section>
    </div>
  );
}
