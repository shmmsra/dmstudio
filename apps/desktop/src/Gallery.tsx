import { useCallback, useEffect, useRef, useState } from "react";
import {
  checkGalleryRerun,
  deleteGalleryImage,
  getGalleryImage,
  galleryContentRating,
  listGalleryImages,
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

const PAGE_SIZE = 48;

/** A saved image and the request most recently checked in Gallery. */
export type RerunRequest = NonNullable<GalleryRerunResponse["request"]> & {
  imageName: string;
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

/** Loads each saved image once per gallery visit. */
function useImageSources() {
  const cache = useRef(new Map<string, Promise<string>>());
  return useCallback((name: string) => {
    let source = cache.current.get(name);
    if (!source) {
      source = getGalleryImage(name);
      void source.catch(() => cache.current.delete(name));
      cache.current.set(name, source);
    }
    return source;
  }, []);
}

function SavedImage({
  name,
  load,
  alt,
  className,
  width,
  height,
}: {
  name: string;
  load: (name: string) => Promise<string>;
  alt: string;
  className: string;
  width: number | null;
  height: number | null;
}) {
  const [loaded, setLoaded] = useState<{
    name: string;
    source: string | null;
    error: string | null;
  } | null>(null);

  useEffect(() => {
    let active = true;
    void load(name)
      .then((source) => {
        if (active) setLoaded({ name, source, error: null });
      })
      .catch((failure: unknown) => {
        if (active)
          setLoaded({ name, source: null, error: errorMessage(failure) });
      });
    return () => {
      active = false;
    };
  }, [load, name]);

  const current = loaded?.name === name ? loaded : null;
  if (current?.error) {
    return (
      <span className={`${className} gallery-image-error`}>
        {current.error}
      </span>
    );
  }
  if (!current?.source) {
    return (
      <span
        aria-hidden="true"
        className={`${className} gallery-image-placeholder`}
        style={
          width && height ? { aspectRatio: `${width} / ${height}` } : undefined
        }
      />
    );
  }
  return (
    <img
      alt={alt}
      className={className}
      height={height ?? undefined}
      src={current.source}
      width={width ?? undefined}
    />
  );
}

const componentChecksumLabels: Record<string, string> = {
  checkpoint: "Model file checksum",
  "diffusion-model": "Diffusion model checksum",
  "text-encoder-clip-l": "CLIP-L text encoder checksum",
  "text-encoder-t5-xxl": "T5-XXL text encoder checksum",
  vae: "VAE checksum",
};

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
                : "Potentially NSFW — model flagged by CivitAI"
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
      {componentFacts.length > 0 && (
        <details className="gallery-technical-details">
          <summary>Technical details</summary>
          <dl className="create-job-facts gallery-facts">
            {componentFacts.map((fact) => (
              <div className="gallery-fact-wide" key={fact.label}>
                <dt>{fact.label}</dt>
                <dd className="gallery-checksum">{fact.sha256}</dd>
              </div>
            ))}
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
  load: (name: string) => Promise<string>;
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
  const [error, setError] = useState<string | null>(null);
  const [zoomSrc, setZoomSrc] = useState<string | null>(null);
  const [zoomError, setZoomError] = useState<string | null>(null);
  const mounted = useRef(true);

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

  const openZoom = async () => {
    setZoomError(null);
    try {
      const source = await load(image.name);
      if (mounted.current) setZoomSrc(source);
    } catch (failure: unknown) {
      if (mounted.current) setZoomError(errorMessage(failure));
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
          onClick={() => void openZoom()}
          type="button"
        >
          View larger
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
      {error && (
        <p className="dependency-error" role="alert">
          {error}
        </p>
      )}
      {zoomError && (
        <p className="dependency-error" role="alert">
          Could not open image details: {zoomError}
        </p>
      )}
      {zoomSrc && (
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
              </div>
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
  const [notice, setNotice] = useState<string | null>(null);
  const load = useImageSources();
  const imageRevision = useRef(0);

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
      </section>
    );
  }

  const selected = images.find((image) => image.name === selectedName) ?? null;
  const visible = images.slice(0, visibleCount);

  return (
    <div
      className="model-browser gallery-browser"
      data-detail-open={selected !== null}
    >
      <section aria-label="Saved images" className="model-browser-results">
        {notice && (
          <p className="muted-copy" role="status">
            {notice}
          </p>
        )}
        {listError && (
          <p className="dependency-error" role="alert">
            {listError}
          </p>
        )}
        <ul className="gallery-grid">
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
                  setNotice(null);
                  setSelectedName(image.name);
                }}
                title={imageLabel(image)}
                type="button"
              >
                <SavedImage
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
        {images.length > visibleCount && (
          <button
            className="button-secondary gallery-more"
            onClick={() => setVisibleCount((count) => count + PAGE_SIZE)}
            type="button"
          >
            Show more ({images.length - visibleCount} more)
          </button>
        )}
      </section>
      <section aria-label="Image details" className="model-browser-detail">
        {selected ? (
          <ImageDetails
            active={active}
            image={selected}
            key={selected.name}
            load={load}
            onClose={() => setSelectedName(null)}
            onDeleted={(name) => {
              setImages((current) =>
                (current ?? []).filter((image) => image.name !== name),
              );
              setSelectedName(null);
              setNotice("Image deleted.");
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
