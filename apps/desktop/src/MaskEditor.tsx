import {
  useEffect,
  useRef,
  useState,
  type KeyboardEvent,
  type PointerEvent,
} from "react";
import {
  getGenerationMask,
  getGenerationSourceImage,
  saveGenerationMask,
  type InpaintingSpec,
  type MaskedContent,
} from "./core";
import ImageDetailDialog from "./ImageDetailDialog";
import {
  aroundMaskContext,
  paintedBounds,
  type Rectangle,
  type GenerationSizeRules,
} from "./inpaint";

type Point = { x: number; y: number };
export function outputCrop(
  sourceWidth: number,
  sourceHeight: number,
  width: number,
  height: number,
) {
  if (
    ![sourceWidth, sourceHeight, width, height].every(
      (value) => Number.isSafeInteger(value) && value > 0,
    )
  )
    return null;
  if (sourceWidth * sourceHeight > 16_777_216 || width * height > 16_777_216)
    return null;
  const cropWidth = Math.max(
    1,
    Math.min(sourceWidth, Math.floor((sourceHeight * width) / height)),
  );
  const cropHeight = Math.max(
    1,
    Math.min(sourceHeight, Math.floor((sourceWidth * height) / width)),
  );
  return {
    x: Math.floor((sourceWidth - cropWidth) / 2),
    y: Math.floor((sourceHeight - cropHeight) / 2),
    width: cropWidth,
    height: cropHeight,
  };
}

export function maskCropIssue(
  pixels: Uint8ClampedArray,
  sourceWidth: number,
  sourceHeight: number,
  width: number,
  height: number,
): string | null {
  const crop = outputCrop(sourceWidth, sourceHeight, width, height);
  if (!crop)
    return "Choose valid output dimensions before saving or generating with a mask.";
  if (pixels.length !== sourceWidth * sourceHeight * 4)
    return "The mask dimensions do not match the source image.";
  for (let y = 0; y < height; y++) {
    const sourceY =
      crop.y + Math.floor(((2 * y + 1) * crop.height) / (2 * height));
    for (let x = 0; x < width; x++) {
      const sourceX =
        crop.x + Math.floor(((2 * x + 1) * crop.width) / (2 * width));
      if (pixels[(sourceY * sourceWidth + sourceX) * 4] >= 128) return null;
    }
  }
  let painted = false;
  for (let y = 0; y < sourceHeight; y++) {
    for (let x = 0; x < sourceWidth; x++) {
      if (pixels[(y * sourceWidth + x) * 4] < 128) continue;
      painted = true;
      if (
        x >= crop.x &&
        x < crop.x + crop.width &&
        y >= crop.y &&
        y < crop.y + crop.height
      )
        return "The painted area is too small to survive resizing. Paint a larger area or choose a larger output size.";
    }
  }
  return painted
    ? "The painted area is outside the output crop. Choose output dimensions that include it or paint inside the crop."
    : "Paint an area before saving or generating with a mask.";
}
type LoadedImages = {
  sourceUrl: string;
  source: HTMLImageElement;
  mask: HTMLImageElement | null;
};

function loadImage(url: string): Promise<HTMLImageElement> {
  return new Promise((resolve, reject) => {
    const image = new Image();
    image.onload = () => resolve(image);
    image.onerror = () =>
      reject(new Error("The image could not be displayed."));
    image.src = url;
  });
}

function tintMask(pixels: Uint8ClampedArray) {
  for (let index = 0; index < pixels.length; index += 4) {
    const painted = pixels[index] >= 128;
    pixels[index] = 255;
    pixels[index + 1] = 40;
    pixels[index + 2] = 55;
    pixels[index + 3] = painted ? 255 : 0;
  }
}

/**
 * Tints a saved mask for display. With `outputSize`, it also checks that the
 * painted area survives the whole-image crop; `null` (around mask) only
 * requires a painted area.
 */
export async function maskOverlayImage(
  sourceUrl: string,
  maskUrl: string,
  outputSize?: { width: number; height: number } | null,
): Promise<string> {
  const [source, mask] = await Promise.all([
    loadImage(sourceUrl),
    loadImage(maskUrl),
  ]);
  if (
    !source.naturalWidth ||
    !source.naturalHeight ||
    mask.naturalWidth !== source.naturalWidth ||
    mask.naturalHeight !== source.naturalHeight
  )
    throw new Error("The mask dimensions do not match the source image.");
  const canvas = document.createElement("canvas");
  canvas.width = source.naturalWidth;
  canvas.height = source.naturalHeight;
  const context = canvas.getContext("2d", { willReadFrequently: true });
  if (!context)
    throw new Error("The saved mask preview is unavailable on this device.");
  context.drawImage(mask, 0, 0);
  const pixels = context.getImageData(0, 0, canvas.width, canvas.height);
  const issue =
    outputSize === null
      ? paintedBounds(pixels.data, canvas.width, canvas.height)
        ? null
        : "Paint an area before saving or generating with a mask."
      : maskCropIssue(
          pixels.data,
          canvas.width,
          canvas.height,
          outputSize?.width ?? canvas.width,
          outputSize?.height ?? canvas.height,
        );
  if (issue) throw new Error(issue);
  tintMask(pixels.data);
  context.putImageData(pixels, 0, 0);
  return canvas.toDataURL("image/png");
}

/** Canvas strokes are antialiased; the native mask deliberately is binary. */
export function normalizeMaskPixels(pixels: Uint8ClampedArray): boolean {
  let painted = false;
  for (let index = 0; index < pixels.length; index += 4) {
    const value = pixels[index] >= 128 ? 255 : 0;
    pixels[index] = value;
    pixels[index + 1] = value;
    pixels[index + 2] = value;
    pixels[index + 3] = 255;
    painted ||= value === 255;
  }
  return painted;
}

function canvasBlob(canvas: HTMLCanvasElement): Promise<Blob> {
  return new Promise((resolve, reject) => {
    canvas.toBlob((blob) => {
      if (blob) resolve(blob);
      else reject(new Error("The painted mask could not be encoded."));
    }, "image/png");
  });
}

export default function MaskEditor({
  sourceSha256,
  outputWidth,
  outputHeight,
  sizeRules,
  initialMask,
  onSaved,
  onDirtyChange,
  onAbandonedError,
  onAbandonedMask,
  onAbandonedSource,
  onClose,
}: {
  sourceSha256: string;
  outputWidth?: number;
  outputHeight?: number;
  /** The selected model's size limits, used to preview the around-mask area. */
  sizeRules?: GenerationSizeRules | null;
  initialMask: InpaintingSpec | null;
  onSaved: (mask: InpaintingSpec) => void;
  onDirtyChange: (dirty: boolean) => void;
  onAbandonedError: (message: string) => void;
  onAbandonedMask: (sha256: string) => void;
  onAbandonedSource: (sha256: string) => void;
  onClose: () => void;
}) {
  const maskCanvas = useRef<HTMLCanvasElement | null>(null);
  const overlayCanvas = useRef<HTMLCanvasElement | null>(null);
  const lastPoint = useRef<Point | null>(null);
  const mounted = useRef(true);
  const [images, setImages] = useState<LoadedImages | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [ready, setReady] = useState(false);
  const [saving, setSaving] = useState(false);
  const [dirty, setDirty] = useState(initialMask === null);
  const [tool, setTool] = useState<"paint" | "erase">("paint");
  const [brush, setBrush] = useState(32);
  const [feather, setFeather] = useState(initialMask?.feather ?? 8);
  const [placement, setPlacement] = useState<InpaintingSpec["placement"]>(
    initialMask?.placement ?? "inside",
  );
  const [content, setContent] = useState<MaskedContent>(
    initialMask?.content ?? "original",
  );
  // New masks default to around mask; saved masks keep their recorded area.
  const [area, setArea] = useState<NonNullable<InpaintingSpec["area"]>>(
    initialMask ? (initialMask.area ?? "whole_image") : "around_mask",
  );
  const [bounds, setBounds] = useState<Rectangle | null>(null);
  const [preview, setPreview] = useState(true);
  const [cursor, setCursor] = useState<Point | null>(null);
  const [initialMaskSha256] = useState(initialMask?.maskSha256);

  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  useEffect(() => {
    let active = true;
    void Promise.all([
      getGenerationSourceImage(sourceSha256).then((url) => {
        if (!active) onAbandonedSource(sourceSha256);
        return url;
      }),
      initialMaskSha256
        ? getGenerationMask(initialMaskSha256).then((url) => {
            if (!active) onAbandonedMask(initialMaskSha256);
            return url;
          })
        : Promise.resolve(null),
    ])
      .then(async ([sourceUrl, maskUrl]) => {
        const [source, mask] = await Promise.all([
          loadImage(sourceUrl),
          maskUrl ? loadImage(maskUrl) : Promise.resolve(null),
        ]);
        if (
          !source.naturalWidth ||
          !source.naturalHeight ||
          (mask &&
            (mask.naturalWidth !== source.naturalWidth ||
              mask.naturalHeight !== source.naturalHeight))
        )
          throw new Error("The mask dimensions do not match the source image.");
        if (active) setImages({ sourceUrl, source, mask });
      })
      .catch((failure: unknown) => {
        if (!active) return;
        setImages(null);
        setError(
          failure instanceof Error
            ? failure.message
            : "The mask could not be loaded.",
        );
        setDirty(true);
        onDirtyChange(true);
      });
    return () => {
      active = false;
    };
  }, [
    sourceSha256,
    initialMaskSha256,
    onDirtyChange,
    onAbandonedMask,
    onAbandonedSource,
  ]);

  useEffect(() => {
    if (!images) return;
    const mask = maskCanvas.current;
    const overlay = overlayCanvas.current;
    if (!mask || !overlay) return;
    const { naturalWidth: width, naturalHeight: height } = images.source;
    mask.width = overlay.width = width;
    mask.height = overlay.height = height;
    const maskContext = mask.getContext("2d", { willReadFrequently: true });
    const overlayContext = overlay.getContext("2d");
    if (!maskContext || !overlayContext) {
      setError("The mask editor is unavailable on this device.");
      onDirtyChange(true);
      return;
    }
    maskContext.fillStyle = "#000";
    maskContext.fillRect(0, 0, width, height);
    if (images.mask) {
      maskContext.drawImage(images.mask, 0, 0);
      const source = maskContext.getImageData(0, 0, width, height);
      tintMask(source.data);
      overlayContext.putImageData(source, 0, 0);
    }
    setBounds(
      images.mask
        ? paintedBounds(
            maskContext.getImageData(0, 0, width, height).data,
            width,
            height,
          )
        : null,
    );
    setCursor({ x: Math.floor(width / 2), y: Math.floor(height / 2) });
    setDirty(images.mask === null);
    onDirtyChange(images.mask === null);
    setReady(true);
  }, [images, onDirtyChange]);

  const refreshContext = () => {
    const canvas = maskCanvas.current;
    const maskContext = canvas?.getContext("2d", { willReadFrequently: true });
    if (!canvas || !maskContext) return;
    setBounds(
      paintedBounds(
        maskContext.getImageData(0, 0, canvas.width, canvas.height).data,
        canvas.width,
        canvas.height,
      ),
    );
  };

  const setChanged = () => {
    setDirty(true);
    setError(null);
    onDirtyChange(true);
  };

  const stroke = (from: Point, to: Point) => {
    const maskContext = maskCanvas.current?.getContext("2d");
    const overlayContext = overlayCanvas.current?.getContext("2d");
    if (!maskContext || !overlayContext || !ready || saving) return;
    for (const context of [maskContext, overlayContext]) {
      const overlay = context === overlayContext;
      context.globalCompositeOperation =
        overlay && tool === "erase" ? "destination-out" : "source-over";
      context.fillStyle = context.strokeStyle = overlay
        ? "#ff2837"
        : tool === "paint"
          ? "#fff"
          : "#000";
      context.lineWidth = brush;
      context.lineCap = "round";
      context.lineJoin = "round";
      context.beginPath();
      context.moveTo(from.x, from.y);
      context.lineTo(to.x, to.y);
      context.stroke();
      context.beginPath();
      context.arc(to.x, to.y, brush / 2, 0, Math.PI * 2);
      context.fill();
      context.globalCompositeOperation = "source-over";
    }
    setCursor(to);
    setChanged();
  };

  const pointFor = (event: PointerEvent<HTMLCanvasElement>): Point => {
    const canvas = event.currentTarget;
    const bounds = canvas.getBoundingClientRect();
    return {
      x: Math.max(
        0,
        Math.min(
          canvas.width - 1,
          ((event.clientX - bounds.left) / bounds.width) * canvas.width,
        ),
      ),
      y: Math.max(
        0,
        Math.min(
          canvas.height - 1,
          ((event.clientY - bounds.top) / bounds.height) * canvas.height,
        ),
      ),
    };
  };

  const onKeyDown = (event: KeyboardEvent<HTMLCanvasElement>) => {
    if (!cursor || !overlayCanvas.current) return;
    const step = event.shiftKey ? 10 : 1;
    const movement: Record<string, Point> = {
      ArrowLeft: { x: -step, y: 0 },
      ArrowRight: { x: step, y: 0 },
      ArrowUp: { x: 0, y: -step },
      ArrowDown: { x: 0, y: step },
    };
    if (event.key in movement) {
      event.preventDefault();
      const delta = movement[event.key];
      setCursor({
        x: Math.max(
          0,
          Math.min(overlayCanvas.current.width - 1, cursor.x + delta.x),
        ),
        y: Math.max(
          0,
          Math.min(overlayCanvas.current.height - 1, cursor.y + delta.y),
        ),
      });
    } else if (event.key === " " || event.key === "Enter") {
      event.preventDefault();
      stroke(cursor, cursor);
      refreshContext();
    }
  };

  const clear = () => {
    const mask = maskCanvas.current;
    const overlay = overlayCanvas.current;
    const maskContext = mask?.getContext("2d");
    const overlayContext = overlay?.getContext("2d");
    if (!mask || !overlay || !maskContext || !overlayContext) return;
    maskContext.fillStyle = "#000";
    maskContext.fillRect(0, 0, mask.width, mask.height);
    overlayContext.clearRect(0, 0, overlay.width, overlay.height);
    setBounds(null);
    setChanged();
  };

  const save = async () => {
    const canvas = maskCanvas.current;
    const context = canvas?.getContext("2d");
    if (!canvas || !context || !ready) return;
    setSaving(true);
    setError(null);
    try {
      const pixels = context.getImageData(0, 0, canvas.width, canvas.height);
      if (!normalizeMaskPixels(pixels.data))
        throw new Error("Paint an area before saving the mask.");
      const issue =
        area === "around_mask"
          ? sizeRules &&
            !aroundMaskContext(
              canvas.width,
              canvas.height,
              paintedBounds(pixels.data, canvas.width, canvas.height)!,
              sizeRules,
            )
            ? "The selected model can't generate an area around this mask."
            : null
          : maskCropIssue(
              pixels.data,
              canvas.width,
              canvas.height,
              outputWidth ?? canvas.width,
              outputHeight ?? canvas.height,
            );
      if (issue) throw new Error(issue);
      context.putImageData(pixels, 0, 0);
      const blob = await canvasBlob(canvas);
      const mask = await saveGenerationMask(
        sourceSha256,
        new Uint8Array(await blob.arrayBuffer()),
      );
      onSaved({
        maskSha256: mask.sha256,
        feather,
        placement,
        area,
        ...(content === "surroundings" ? { content } : {}),
      });
      if (!mounted.current) return;
      setDirty(false);
      onDirtyChange(false);
    } catch (failure: unknown) {
      const message =
        failure instanceof Error
          ? failure.message
          : "The painted mask could not be saved.";
      if (!mounted.current) {
        onAbandonedError(message);
        return;
      }
      setError(message);
      setDirty(true);
      onDirtyChange(true);
    } finally {
      if (mounted.current) setSaving(false);
    }
  };

  const updateSettings = (
    nextFeather: number,
    nextPlacement: InpaintingSpec["placement"],
  ) => {
    setFeather(nextFeather);
    setPlacement(nextPlacement);
    setChanged();
  };

  const crop =
    images && area === "whole_image"
      ? outputCrop(
          images.source.naturalWidth,
          images.source.naturalHeight,
          outputWidth ?? images.source.naturalWidth,
          outputHeight ?? images.source.naturalHeight,
        )
      : null;
  const context =
    images && bounds && sizeRules
      ? aroundMaskContext(
          images.source.naturalWidth,
          images.source.naturalHeight,
          bounds,
          sizeRules,
        )
      : null;
  const contextBox = area === "around_mask" ? context?.region : null;
  return (
    <ImageDetailDialog
      title={initialMask ? "Edit mask" : "Paint a mask"}
      onClose={onClose}
      closeLabel="Close mask editor"
      infoLabel="Mask controls"
      className="mask-editor-dialog"
      stage={
        <div className="mask-editor-stage">
          {images ? (
            <div
              className="mask-editor-image"
              style={{
                width: `min(100cqw, calc(100cqh * ${images.source.naturalWidth / images.source.naturalHeight}))`,
              }}
            >
              <img
                src={images.sourceUrl}
                alt="Source image for mask painting"
              />
              <canvas
                ref={overlayCanvas}
                aria-label="Mask painting area"
                aria-describedby="mask-keyboard-help"
                className="mask-editor-overlay"
                role="application"
                tabIndex={0}
                style={{ opacity: preview ? 0.55 : 0 }}
                onPointerDown={(event) => {
                  if (!ready || saving || event.button !== 0) return;
                  event.currentTarget.setPointerCapture?.(event.pointerId);
                  const point = pointFor(event);
                  lastPoint.current = point;
                  stroke(point, point);
                }}
                onPointerMove={(event) => {
                  if (!lastPoint.current) return;
                  const point = pointFor(event);
                  stroke(lastPoint.current, point);
                  lastPoint.current = point;
                }}
                onPointerUp={() => {
                  if (lastPoint.current) refreshContext();
                  lastPoint.current = null;
                }}
                onPointerCancel={() => {
                  if (lastPoint.current) refreshContext();
                  lastPoint.current = null;
                }}
                onKeyDown={onKeyDown}
              />
              {crop && images && (
                <span
                  className="mask-editor-crop"
                  role="img"
                  aria-label="Output crop boundary; shaded areas are excluded"
                  style={{
                    left: `${(crop.x / images.source.naturalWidth) * 100}%`,
                    top: `${(crop.y / images.source.naturalHeight) * 100}%`,
                    width: `${(crop.width / images.source.naturalWidth) * 100}%`,
                    height: `${(crop.height / images.source.naturalHeight) * 100}%`,
                  }}
                />
              )}
              {contextBox && images && (
                <span
                  className="mask-editor-crop mask-editor-context"
                  role="img"
                  aria-label={`Generated area: ${contextBox.width} × ${contextBox.height} source pixels around the mask`}
                  style={{
                    left: `${(contextBox.x / images.source.naturalWidth) * 100}%`,
                    top: `${(contextBox.y / images.source.naturalHeight) * 100}%`,
                    width: `${(contextBox.width / images.source.naturalWidth) * 100}%`,
                    height: `${(contextBox.height / images.source.naturalHeight) * 100}%`,
                  }}
                />
              )}
              {cursor && ready && (
                <span
                  aria-hidden="true"
                  className="mask-editor-cursor"
                  style={{
                    left: `${(cursor.x / images.source.naturalWidth) * 100}%`,
                    top: `${(cursor.y / images.source.naturalHeight) * 100}%`,
                  }}
                />
              )}
              <canvas ref={maskCanvas} hidden />
            </div>
          ) : (
            <p role="status">Loading mask editor…</p>
          )}
        </div>
      }
    >
      <section aria-label="Mask editor" className="mask-editor">
        <p className="muted-copy">
          Paint the area to change in red.{" "}
          {area === "around_mask"
            ? "Only the outlined area around the mask is generated, at the model's native size, then blended back into the full-size image. Surrounding detail stays sharp and the result keeps the source size."
            : "Source and mask are center-cropped together and resized to the output size. The outlined area is the output crop; shaded areas are excluded. Save checks that the painted area survives cropping and resizing."}
        </p>
        <fieldset className="mask-editor-area">
          <legend>Inpaint area</legend>
          <label>
            <input
              type="radio"
              name="mask-area"
              value="around_mask"
              checked={area === "around_mask"}
              disabled={saving}
              onChange={() => {
                setArea("around_mask");
                setChanged();
              }}
            />
            Around mask (recommended for small edits)
          </label>
          <label>
            <input
              type="radio"
              name="mask-area"
              value="whole_image"
              checked={area === "whole_image"}
              disabled={saving}
              onChange={() => {
                setArea("whole_image");
                setChanged();
              }}
            />
            Whole image
          </label>
          {area === "around_mask" && context && (
            <p className="muted-copy" role="status">
              Generates a {context.region.width} × {context.region.height} area
              at {context.width} × {context.height}.
            </p>
          )}
        </fieldset>
        <div className="mask-editor-tools" aria-label="Mask tools">
          <button
            type="button"
            aria-pressed={tool === "paint"}
            disabled={saving}
            onClick={() => setTool("paint")}
          >
            Paint
          </button>
          <button
            type="button"
            aria-pressed={tool === "erase"}
            disabled={saving}
            onClick={() => setTool("erase")}
          >
            Erase
          </button>
          <button type="button" disabled={!ready || saving} onClick={clear}>
            Clear mask
          </button>
          <button
            type="button"
            aria-pressed={preview}
            onClick={() => setPreview(!preview)}
          >
            {preview ? "Hide mask preview" : "Show mask preview"}
          </button>
        </div>
        <label htmlFor="mask-brush">Brush size ({brush} source pixels)</label>
        <input
          id="mask-brush"
          type="range"
          min={1}
          max={256}
          value={brush}
          disabled={saving}
          onChange={(event) => setBrush(Number(event.target.value))}
        />
        <p id="mask-keyboard-help" className="muted-copy">
          Focus the painting area and use arrow keys to move; Shift moves
          faster. Press Space or Enter to paint or erase.
        </p>
        <label htmlFor="mask-feather">Feather ({feather} output pixels)</label>
        <input
          id="mask-feather"
          type="range"
          min={0}
          max={64}
          value={feather}
          disabled={saving}
          onChange={(event) =>
            updateSettings(Number(event.target.value), placement)
          }
        />
        <label htmlFor="mask-placement">Feather placement</label>
        <select
          id="mask-placement"
          value={placement}
          disabled={saving}
          onChange={(event) =>
            updateSettings(
              feather,
              event.target.value as InpaintingSpec["placement"],
            )
          }
        >
          <option value="inside">Inside painted area</option>
          <option value="across_boundary">Across boundary</option>
        </select>
        <p className="muted-copy">
          Inside preserves unpainted pixels; Across boundary can also blend
          pixels in the surrounding feather.
        </p>
        <label htmlFor="mask-content">Masked content</label>
        <select
          id="mask-content"
          value={content}
          disabled={saving}
          onChange={(event) => {
            setContent(event.target.value as MaskedContent);
            setChanged();
          }}
        >
          <option value="original">Keep original</option>
          <option value="surroundings">Fill from surroundings</option>
        </select>
        <p className="muted-copy">
          {content === "original"
            ? "The painted area starts from the source pixels, so the model tends to keep their shapes and colors."
            : "To remove an object, the painted area starts from colors blended in from around it. Describe only the background in the prompt and use a strength of 0.9-1.0."}
        </p>
        {error && (
          <p className="dependency-error" role="alert">
            {error}
          </p>
        )}
        <div className="mask-editor-actions">
          <button
            type="button"
            disabled={!ready || saving || !dirty}
            onClick={() => void save()}
          >
            {saving ? "Saving mask…" : "Save mask"}
          </button>
          <button type="button" onClick={onClose}>
            Close
          </button>
          <span role="status">
            {dirty ? "Mask changes are not saved." : "Mask saved."}
          </span>
        </div>
      </section>
    </ImageDetailDialog>
  );
}
