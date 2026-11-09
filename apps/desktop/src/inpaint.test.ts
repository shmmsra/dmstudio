import { describe, expect, it } from "vitest";
import {
  aroundMaskContext,
  MIN_CONTEXT_PADDING,
  paintedBounds,
  type GenerationSizeRules,
} from "./inpaint";

// The same vectors as crates/dmstudio-worker/src/inpaint.rs.
const SD15: GenerationSizeRules = {
  nativeWidth: 512,
  nativeHeight: 512,
  multiple: 64,
  minWidth: 256,
  maxWidth: 2048,
  minHeight: 256,
  maxHeight: 2048,
};
const SDXL = { ...SD15, nativeWidth: 1024, nativeHeight: 1024 };
const box = (x: number, y: number, width: number, height: number) => ({
  x,
  y,
  width,
  height,
});

describe("around-mask geometry", () => {
  it("finds the painted bounds", () => {
    const pixels = new Uint8ClampedArray(6 * 4 * 4);
    pixels[(6 + 2) * 4] = 255;
    pixels[(2 * 6 + 4) * 4] = 255;
    expect(paintedBounds(pixels, 6, 4)).toEqual(box(2, 1, 3, 2));
    expect(paintedBounds(new Uint8ClampedArray(96), 6, 4)).toBeNull();
    expect(paintedBounds(new Uint8ClampedArray(92), 6, 4)).toBeNull();
  });

  it("pads the parrot eye to a square native-size context", () => {
    expect(
      aroundMaskContext(1080, 1920, box(718, 192, 135, 132), SD15),
    ).toEqual({ region: box(583, 56, 405, 405), width: 512, height: 512 });
  });

  it("uses the minimum padding for tiny masks", () => {
    const context = aroundMaskContext(4000, 3000, box(2000, 1500, 4, 4), SD15);
    expect(context?.region.width).toBe(4 + 2 * MIN_CONTEXT_PADDING);
    expect(context?.region.height).toBe(4 + 2 * MIN_CONTEXT_PADDING);
  });

  it("keeps the native pixel count for wide masks", () => {
    const context = aroundMaskContext(
      4000,
      3000,
      box(1000, 1400, 900, 100),
      SDXL,
    );
    expect([context?.width, context?.height]).toEqual([1216, 832]);
  });

  it("shifts edge masks inside the source", () => {
    const context = aroundMaskContext(800, 600, box(0, 0, 50, 50), SD15);
    expect(context?.region.x).toBe(0);
    expect(context?.region.y).toBe(0);
    expect(context?.region.width).toBe(context?.region.height);
  });

  it("grows large masks to the whole source", () => {
    expect(
      aroundMaskContext(1080, 1920, box(10, 10, 1000, 1800), SD15),
    ).toEqual({ region: box(0, 0, 1080, 1920), width: 384, height: 704 });
  });

  it("rejects inconsistent inputs", () => {
    expect(aroundMaskContext(100, 100, box(90, 90, 20, 20), SD15)).toBeNull();
    expect(aroundMaskContext(0, 100, box(0, 0, 1, 1), SD15)).toBeNull();
    expect(aroundMaskContext(100, 100, box(0, 0, 0, 1), SD15)).toBeNull();
  });
});
