// Mirrors crates/dmstudio-worker/src/inpaint.rs (ADR-037). The app computes
// the authoritative area when queueing; this copy draws it in the mask editor.
import type { GenerationOptions } from "./core";

export const MIN_CONTEXT_PADDING = 96;
const MAX_GENERATION_ASPECT = 2;

export interface Rectangle {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface GenerationSizeRules {
  nativeWidth: number;
  nativeHeight: number;
  multiple: number;
  minWidth: number;
  maxWidth: number;
  minHeight: number;
  maxHeight: number;
}

export interface AroundMaskContext {
  region: Rectangle;
  width: number;
  height: number;
}

export function sizeRules(options: GenerationOptions): GenerationSizeRules {
  return {
    nativeWidth: options.defaults.width,
    nativeHeight: options.defaults.height,
    multiple: options.dimensionMultiple,
    minWidth: Math.max(0, Math.ceil(options.width.minimum)),
    maxWidth: Math.max(0, Math.floor(options.width.maximum)),
    minHeight: Math.max(0, Math.ceil(options.height.minimum)),
    maxHeight: Math.max(0, Math.floor(options.height.maximum)),
  };
}

/** Bounds of RGBA pixels whose red channel is painted (≥ 128). */
export function paintedBounds(
  pixels: Uint8ClampedArray,
  width: number,
  height: number,
): Rectangle | null {
  if (width <= 0 || pixels.length !== width * height * 4) return null;
  let [x0, y0, x1, y1] = [Infinity, Infinity, 0, 0];
  for (let y = 0; y < height; y++) {
    const row = y * width * 4;
    let first = -1;
    let last = -1;
    for (let x = 0; x < width; x++) {
      if (pixels[row + x * 4] >= 128) {
        if (first < 0) first = x;
        last = x;
      }
    }
    if (first < 0) continue;
    x0 = Math.min(x0, first);
    x1 = Math.max(x1, last + 1);
    y0 = Math.min(y0, y);
    y1 = y + 1;
  }
  if (x0 === Infinity) return null;
  return { x: x0, y: y0, width: x1 - x0, height: y1 - y0 };
}

function roundToMultiple(
  value: number,
  multiple: number,
  minimum: number,
  maximum: number,
) {
  const step = Math.max(1, multiple);
  const rounded = Math.max(1, Math.round(value / step)) * step;
  const low = Math.ceil(minimum / step) * step;
  const high = Math.floor(maximum / step) * step;
  return Math.min(Math.max(rounded, Math.min(low, high)), Math.max(high, low));
}

function growSpan(
  start: number,
  length: number,
  target: number,
  limit: number,
) {
  const size = Math.min(Math.max(target, length), limit);
  const extra = size - length;
  return [
    Math.min(Math.max(0, start - Math.floor(extra / 2)), limit - size),
    size,
  ];
}

export function aroundMaskContext(
  sourceWidth: number,
  sourceHeight: number,
  bounds: Rectangle,
  rules: GenerationSizeRules,
): AroundMaskContext | null {
  if (
    sourceWidth <= 0 ||
    sourceHeight <= 0 ||
    bounds.width <= 0 ||
    bounds.height <= 0 ||
    bounds.x + bounds.width > sourceWidth ||
    bounds.y + bounds.height > sourceHeight ||
    rules.nativeWidth <= 0 ||
    rules.nativeHeight <= 0 ||
    rules.multiple <= 0 ||
    rules.minWidth > rules.maxWidth ||
    rules.minHeight > rules.maxHeight ||
    rules.maxWidth < rules.multiple ||
    rules.maxHeight < rules.multiple
  )
    return null;
  const padding = Math.max(
    MIN_CONTEXT_PADDING,
    Math.max(bounds.width, bounds.height),
  );
  const x0 = Math.max(0, bounds.x - padding);
  const y0 = Math.max(0, bounds.y - padding);
  const x1 = Math.min(sourceWidth, bounds.x + bounds.width + padding);
  const y1 = Math.min(sourceHeight, bounds.y + bounds.height + padding);
  const [boxWidth, boxHeight] = [x1 - x0, y1 - y0];
  const aspect = Math.min(
    Math.max(boxWidth / boxHeight, 1 / MAX_GENERATION_ASPECT),
    MAX_GENERATION_ASPECT,
  );
  const area = rules.nativeWidth * rules.nativeHeight;
  const width = roundToMultiple(
    Math.sqrt(area * aspect),
    rules.multiple,
    rules.minWidth,
    rules.maxWidth,
  );
  const height = roundToMultiple(
    Math.sqrt(area / aspect),
    rules.multiple,
    rules.minHeight,
    rules.maxHeight,
  );
  const targetWidth = Math.round((boxHeight * width) / height);
  const targetHeight = Math.round((boxWidth * height) / width);
  const [x, regionWidth, y, regionHeight] =
    targetWidth > boxWidth
      ? [...growSpan(x0, boxWidth, targetWidth, sourceWidth), y0, boxHeight]
      : [x0, boxWidth, ...growSpan(y0, boxHeight, targetHeight, sourceHeight)];
  return {
    region: { x, y, width: regionWidth, height: regionHeight },
    width,
    height,
  };
}
