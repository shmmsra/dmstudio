import {
  act,
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import MaskEditor, {
  maskCropIssue,
  outputCrop,
  maskOverlayImage,
  normalizeMaskPixels,
} from "./MaskEditor";
import {
  getGenerationMask,
  getGenerationSourceImage,
  saveGenerationMask,
} from "./core";

vi.mock("./core", () => ({
  getGenerationMask: vi.fn(),
  getGenerationSourceImage: vi.fn(),
  saveGenerationMask: vi.fn(),
}));

describe("mask editor", () => {
  it("uses the worker's exact center crop and rejects an eye outside square output", () => {
    expect(outputCrop(1080, 1920, 512, 512)).toEqual({
      x: 0,
      y: 420,
      width: 1080,
      height: 1080,
    });
    expect(outputCrop(1920, 1234, 768, 512)).toEqual({
      x: 34,
      y: 0,
      width: 1851,
      height: 1234,
    });
    const pixels = new Uint8ClampedArray(1080 * 1920 * 4);
    for (let y = 200; y < 230; y++)
      for (let x = 780; x < 810; x++) pixels[(y * 1080 + x) * 4] = 255;
    expect(maskCropIssue(pixels, 1080, 1920, 512, 512)).toMatch(
      /outside.*crop/i,
    );
    expect(maskCropIssue(pixels, 1080, 1920, 512, 768)).toBeNull();
  });

  it("rejects painted pixels lost in nearest-neighbor resizing and invalid output dimensions", () => {
    const pixels = new Uint8ClampedArray(8 * 8 * 4);
    pixels[0] = 255;
    expect(maskCropIssue(pixels, 8, 8, 1, 1)).toMatch(/too small.*resizing/i);
    expect(maskCropIssue(pixels, 8, 8, 0, 1)).toMatch(
      /valid output dimensions/i,
    );
    expect(outputCrop(8, 8, NaN, 8)).toBeNull();
  });
  beforeEach(() => {
    vi.clearAllMocks();
    class FakeImage {
      naturalWidth = 4;
      naturalHeight = 4;
      onload: (() => void) | null = null;
      onerror: (() => void) | null = null;
      set src(_value: string) {
        queueMicrotask(() => this.onload?.());
      }
    }
    vi.stubGlobal("Image", FakeImage);
    vi.mocked(getGenerationSourceImage).mockResolvedValue(
      "data:image/png;base64,source",
    );
    vi.mocked(getGenerationMask).mockResolvedValue(
      "data:image/png;base64,mask",
    );
    vi.mocked(saveGenerationMask).mockResolvedValue({
      sha256: "e".repeat(64),
      width: 4,
      height: 4,
      sizeBytes: 4,
    });
    const contexts = new WeakMap<HTMLCanvasElement, object>();
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockImplementation(
      function (this: HTMLCanvasElement) {
        let context = contexts.get(this);
        if (!context) {
          const pixels = new Uint8ClampedArray(4 * 4 * 4);
          const state = {
            fillStyle: "#000",
            strokeStyle: "#000",
            globalCompositeOperation: "source-over",
            lineWidth: 0,
            lineCap: "round",
            lineJoin: "round",
            fillRect: vi.fn(() => {
              pixels.fill(0);
              for (let index = 3; index < pixels.length; index += 4)
                pixels[index] = 255;
            }),
            clearRect: vi.fn(),
            beginPath: vi.fn(),
            moveTo: vi.fn(),
            lineTo: vi.fn(),
            stroke: vi.fn(),
            arc: vi.fn(),
            fill: vi.fn(() => {
              pixels[0] = state.fillStyle === "#fff" ? 255 : 0;
            }),
            drawImage: vi.fn(() => {
              pixels[0] = 255;
            }),
            getImageData: vi.fn(() => ({ data: pixels })),
            createImageData: vi.fn(() => ({
              data: new Uint8ClampedArray(pixels.length),
            })),
            putImageData: vi.fn(),
          };
          context = state;
          contexts.set(this, context);
        }
        return context as CanvasRenderingContext2D;
      },
    );
    vi.spyOn(HTMLCanvasElement.prototype, "toBlob").mockImplementation(
      (callback) => {
        callback({
          arrayBuffer: async () => new Uint8Array([137, 80, 78, 71]).buffer,
        } as Blob);
      },
    );
  });

  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
  });

  it("normalizes antialiased pixels into an opaque binary mask", () => {
    const pixels = new Uint8ClampedArray([127, 2, 3, 10, 128, 9, 8, 0]);
    expect(normalizeMaskPixels(pixels)).toBe(true);
    expect([...pixels]).toEqual([0, 0, 0, 255, 255, 255, 255, 255]);
    expect(normalizeMaskPixels(new Uint8ClampedArray([0, 0, 0, 0]))).toBe(
      false,
    );
  });

  it("renders saved binary masks as a red overlay with transparent unpainted pixels", async () => {
    vi.spyOn(HTMLCanvasElement.prototype, "toDataURL").mockReturnValue(
      "data:image/png;base64,overlay",
    );
    expect(await maskOverlayImage("source", "mask")).toBe(
      "data:image/png;base64,overlay",
    );
    const result = vi.mocked(HTMLCanvasElement.prototype.getContext).mock
      .results[0].value;
    const pixels = result.putImageData.mock.calls[0][0].data;
    expect([...pixels.slice(0, 8)]).toEqual([255, 40, 55, 255, 255, 40, 55, 0]);
  });

  it("rejects a saved thumbnail whose mask dimensions differ from its source", async () => {
    class MismatchedImage {
      naturalWidth = 4;
      naturalHeight = 4;
      onload: (() => void) | null = null;
      set src(value: string) {
        if (value === "mask") this.naturalWidth = 2;
        queueMicrotask(() => this.onload?.());
      }
    }
    vi.stubGlobal("Image", MismatchedImage);
    await expect(maskOverlayImage("source", "mask")).rejects.toThrow(
      "The mask dimensions do not match the source image.",
    );
  });

  it("supports keyboard painting, erasing, preview, clear, and saving settings", async () => {
    const onSaved = vi.fn();
    const onDirtyChange = vi.fn();
    render(
      <MaskEditor
        sourceSha256={"d".repeat(64)}
        initialMask={null}
        onSaved={onSaved}
        onDirtyChange={onDirtyChange}
        onAbandonedError={vi.fn()}
        onAbandonedMask={vi.fn()}
        onAbandonedSource={vi.fn()}
        onClose={vi.fn()}
      />,
    );
    const canvas = await screen.findByRole("application", {
      name: "Mask painting area",
    });
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Save mask" })).toBeEnabled(),
    );
    fireEvent.keyDown(canvas, { key: "ArrowRight" });
    fireEvent.keyDown(canvas, { key: " " });
    fireEvent.click(screen.getByRole("button", { name: "Erase" }));
    expect(screen.getByRole("button", { name: "Erase" })).toHaveAttribute(
      "aria-pressed",
      "true",
    );
    fireEvent.click(screen.getByRole("button", { name: "Hide mask preview" }));
    expect(
      screen.getByRole("button", { name: "Show mask preview" }),
    ).toBeVisible();
    fireEvent.click(screen.getByRole("button", { name: "Clear mask" }));
    fireEvent.click(screen.getByRole("button", { name: "Paint" }));
    fireEvent.keyDown(canvas, { key: "Enter" });
    fireEvent.change(screen.getByLabelText(/Feather \(/), {
      target: { value: "16" },
    });
    fireEvent.change(screen.getByLabelText("Feather placement"), {
      target: { value: "across_boundary" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Save mask" }));
    await waitFor(() =>
      expect(onSaved).toHaveBeenCalledWith({
        maskSha256: "e".repeat(64),
        feather: 16,
        placement: "across_boundary",
        area: "around_mask",
      }),
    );
    expect(onDirtyChange).toHaveBeenLastCalledWith(false);
    expect(saveGenerationMask).toHaveBeenCalledWith(
      "d".repeat(64),
      expect.any(Uint8Array),
    );
  });

  it("preserves draft strokes when output dimensions change and validates Save against the current crop", async () => {
    const onSaved = vi.fn();
    const callbacks = {
      onSaved,
      onDirtyChange: vi.fn(),
      onAbandonedError: vi.fn(),
      onAbandonedMask: vi.fn(),
      onAbandonedSource: vi.fn(),
      onClose: vi.fn(),
    };
    const props = { sourceSha256: "d".repeat(64), initialMask: null };
    const view = render(
      <MaskEditor {...props} {...callbacks} outputWidth={4} outputHeight={4} />,
    );
    const canvas = await screen.findByRole("application", {
      name: "Mask painting area",
    });
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Save mask" })).toBeEnabled(),
    );
    fireEvent.click(screen.getByRole("radio", { name: "Whole image" }));
    fireEvent.keyDown(canvas, { key: "Enter" });
    view.rerender(
      <MaskEditor {...props} {...callbacks} outputWidth={8} outputHeight={4} />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Save mask" }));
    await screen.findByText(/painted area is outside the output crop/i);
    expect(onSaved).not.toHaveBeenCalled();
    view.rerender(
      <MaskEditor {...props} {...callbacks} outputWidth={4} outputHeight={4} />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Save mask" }));
    await waitFor(() => expect(onSaved).toHaveBeenCalled());
    expect(getGenerationSourceImage).toHaveBeenCalledTimes(1);
  });

  it("previews the around-mask area and saves it without the output crop", async () => {
    const onSaved = vi.fn();
    render(
      <MaskEditor
        sourceSha256={"d".repeat(64)}
        initialMask={null}
        outputWidth={8}
        outputHeight={4}
        sizeRules={{
          nativeWidth: 512,
          nativeHeight: 512,
          multiple: 64,
          minWidth: 256,
          maxWidth: 2048,
          minHeight: 256,
          maxHeight: 2048,
        }}
        onSaved={onSaved}
        onDirtyChange={vi.fn()}
        onAbandonedError={vi.fn()}
        onAbandonedMask={vi.fn()}
        onAbandonedSource={vi.fn()}
        onClose={vi.fn()}
      />,
    );
    const canvas = await screen.findByRole("application", {
      name: "Mask painting area",
    });
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Save mask" })).toBeEnabled(),
    );
    expect(screen.getByRole("radio", { name: /Around mask/ })).toBeChecked();
    expect(
      screen.queryByRole("img", { name: /Output crop boundary/ }),
    ).not.toBeInTheDocument();
    fireEvent.keyDown(canvas, { key: "Enter" });
    expect(
      screen.getByRole("img", {
        name: "Generated area: 4 × 4 source pixels around the mask",
      }),
    ).toBeInTheDocument();
    expect(
      screen.getByText("Generates a 4 × 4 area at 512 × 512."),
    ).toBeInTheDocument();
    fireEvent.click(screen.getByRole("radio", { name: "Whole image" }));
    expect(
      screen.getByRole("img", { name: /Output crop boundary/ }),
    ).toBeInTheDocument();
    fireEvent.click(screen.getByRole("radio", { name: /Around mask/ }));
    fireEvent.click(screen.getByRole("button", { name: "Save mask" }));
    await waitFor(() =>
      expect(onSaved).toHaveBeenCalledWith(
        expect.objectContaining({ area: "around_mask" }),
      ),
    );
  });

  it("keeps a saved mask's whole-image area and skips the crop check for around-mask overlays", async () => {
    vi.spyOn(HTMLCanvasElement.prototype, "toDataURL").mockReturnValue(
      "data:image/png;base64,overlay",
    );
    // Around-mask overlays have no output crop; they only need a painted area.
    await expect(maskOverlayImage("source", "mask", null)).resolves.toBe(
      "data:image/png;base64,overlay",
    );
    render(
      <MaskEditor
        sourceSha256={"d".repeat(64)}
        initialMask={{
          maskSha256: "f".repeat(64),
          feather: 8,
          placement: "inside",
        }}
        onSaved={vi.fn()}
        onDirtyChange={vi.fn()}
        onAbandonedError={vi.fn()}
        onAbandonedMask={vi.fn()}
        onAbandonedSource={vi.fn()}
        onClose={vi.fn()}
      />,
    );
    expect(
      await screen.findByRole("radio", { name: "Whole image" }),
    ).toBeChecked();
  });

  it("reports a missing saved mask without substituting an empty mask", async () => {
    vi.mocked(getGenerationMask).mockRejectedValueOnce(
      new Error("The retained mask is missing."),
    );
    const onDirtyChange = vi.fn();
    render(
      <MaskEditor
        sourceSha256={"d".repeat(64)}
        initialMask={{
          maskSha256: "e".repeat(64),
          feather: 4,
          placement: "inside",
        }}
        onSaved={vi.fn()}
        onDirtyChange={onDirtyChange}
        onAbandonedError={vi.fn()}
        onAbandonedMask={vi.fn()}
        onAbandonedSource={vi.fn()}
        onClose={vi.fn()}
      />,
    );
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "The retained mask is missing.",
    );
    expect(onDirtyChange).toHaveBeenLastCalledWith(true);
    expect(screen.getByRole("button", { name: "Save mask" })).toBeDisabled();
  });

  it("does not reload and erase new strokes when the saved mask is reflected in props", async () => {
    const onSaved = vi.fn();
    const onDirtyChange = vi.fn();
    const callbacks = {
      onSaved,
      onDirtyChange,
      onAbandonedError: vi.fn(),
      onAbandonedMask: vi.fn(),
      onAbandonedSource: vi.fn(),
      onClose: vi.fn(),
    };
    const view = render(
      <MaskEditor
        sourceSha256={"d".repeat(64)}
        initialMask={null}
        {...callbacks}
      />,
    );
    const canvas = await screen.findByRole("application", {
      name: "Mask painting area",
    });
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Save mask" })).toBeEnabled(),
    );
    fireEvent.keyDown(canvas, { key: "Enter" });
    fireEvent.click(screen.getByRole("button", { name: "Save mask" }));
    await waitFor(() => expect(onSaved).toHaveBeenCalled());
    view.rerender(
      <MaskEditor
        sourceSha256={"d".repeat(64)}
        initialMask={{
          maskSha256: "e".repeat(64),
          feather: 8,
          placement: "inside",
        }}
        {...callbacks}
      />,
    );
    fireEvent.keyDown(canvas, { key: "Enter" });
    expect(onDirtyChange).toHaveBeenLastCalledWith(true);
    expect(screen.getByText("Mask changes are not saved.")).toBeVisible();
    expect(getGenerationMask).not.toHaveBeenCalled();
  });

  it("keeps feather changes local until Save and allows Close to discard the draft", async () => {
    const onSaved = vi.fn();
    const onClose = vi.fn();
    render(
      <MaskEditor
        sourceSha256={"d".repeat(64)}
        initialMask={{
          maskSha256: "e".repeat(64),
          feather: 8,
          placement: "inside",
        }}
        onSaved={onSaved}
        onClose={onClose}
        onDirtyChange={vi.fn()}
        onAbandonedError={vi.fn()}
        onAbandonedMask={vi.fn()}
        onAbandonedSource={vi.fn()}
      />,
    );
    await screen.findByRole("application", { name: "Mask painting area" });
    expect(screen.getByRole("dialog", { name: "Edit mask" })).toBeVisible();
    fireEvent.change(screen.getByLabelText(/Feather \(/), {
      target: { value: "22" },
    });
    expect(onSaved).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Close" }));
    expect(onClose).toHaveBeenCalledOnce();
    expect(onSaved).not.toHaveBeenCalled();
  });

  it("reports retained inputs that finish loading after the editor is removed", async () => {
    let finishMask!: (value: string) => void;
    let finishSource!: (value: string) => void;
    vi.mocked(getGenerationMask).mockReturnValueOnce(
      new Promise((resolve) => {
        finishMask = resolve;
      }),
    );
    vi.mocked(getGenerationSourceImage).mockReturnValueOnce(
      new Promise((resolve) => {
        finishSource = resolve;
      }),
    );
    const onAbandonedMask = vi.fn();
    const onAbandonedSource = vi.fn();
    const view = render(
      <MaskEditor
        sourceSha256={"d".repeat(64)}
        initialMask={{
          maskSha256: "e".repeat(64),
          feather: 4,
          placement: "inside",
        }}
        onSaved={vi.fn()}
        onDirtyChange={vi.fn()}
        onAbandonedError={vi.fn()}
        onAbandonedMask={onAbandonedMask}
        onAbandonedSource={onAbandonedSource}
        onClose={vi.fn()}
      />,
    );
    view.unmount();
    await act(async () => {
      finishMask("data:image/png;base64,mask");
      finishSource("data:image/png;base64,source");
      await Promise.resolve();
    });
    expect(onAbandonedMask).toHaveBeenCalledWith("e".repeat(64));
    expect(onAbandonedSource).toHaveBeenCalledWith("d".repeat(64));
  });
});
