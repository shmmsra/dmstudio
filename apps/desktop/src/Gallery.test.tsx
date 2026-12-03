import type { ReactNode } from "react";
import {
  act,
  cleanup,
  fireEvent,
  render as renderUI,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import Gallery from "./Gallery";
import ToastProvider from "./Toasts";
import type { GalleryImage, GenerationMetadata } from "./core";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(),
  isTauri: vi.fn(() => false),
}));

const queueListeners: ((event: { payload: unknown }) => void)[] = [];
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(
    async (_event: string, handler: (event: { payload: unknown }) => void) => {
      queueListeners.push(handler);
      return () => undefined;
    },
  ),
}));

const invokeMock = vi.mocked(invoke);
function render(ui: ReactNode) {
  return renderUI(ui, { wrapper: ToastProvider });
}

const pngBytes = new Uint8Array([137, 80, 78, 71, 13, 10, 26, 10]);
const SHA = "6ce0161689b3853acaa03779ec93eafe75a02f4ced659bee03f50797806fa2fa";

function metadata(
  overrides: Partial<GenerationMetadata> = {},
): GenerationMetadata {
  return {
    schema: "dmstudio.generation",
    version: 1,
    app: { name: "DM Studio", version: "0.1.0" },
    createdAtUnixMs: 1_793_456_000_000,
    jobId: "gen-1-1",
    model: {
      displayName: "Stable Diffusion 1.5",
      architecture: "stable-diffusion-1.5",
      components: [{ role: "checkpoint", sha256: SHA }],
    },
    settings: { kind: "setup", id: "stable-diffusion-1-5", revision: 2 },
    prompt: "a red paper kite",
    negativePrompt: "blurry",
    width: 768,
    height: 512,
    steps: 30,
    cfgScale: 6.5,
    sampler: "dpmpp2m",
    scheduler: "karras",
    seed: 1234,
    runtime: {
      name: "stable-diffusion.cpp",
      version: "e41fbcf455e0fbb45e08bd535b00d6cba865e921",
      backend: "metal",
      bridgeSha256: "b".repeat(64),
    },
    ...overrides,
  };
}

const kite: GalleryImage = {
  name: "gen-2-1.png",
  width: 768,
  height: 512,
  sizeBytes: 524_288,
  modifiedUnixMs: 1_793_456_000_000,
  metadata: { state: "recorded", metadata: metadata() },
};

const lighthouse: GalleryImage = {
  name: "gen-1-1.png",
  width: 512,
  height: 512,
  sizeBytes: 400_000,
  modifiedUnixMs: 1_793_000_000_000,
  metadata: {
    state: "recorded",
    metadata: metadata({ prompt: "a lighthouse at night", jobId: "gen-1-1" }),
  },
};

const legacy: GalleryImage = {
  name: "gen-0-1.png",
  width: 512,
  height: 512,
  sizeBytes: 300_000,
  modifiedUnixMs: 1_792_000_000_000,
  metadata: { state: "missing" },
};

const rerunRequest = {
  modelId: "setup:stable-diffusion-1-5",
  prompt: "a red paper kite",
  negativePrompt: "blurry",
  settings: {
    width: 768,
    height: 512,
    steps: 30,
    cfgScale: 6.5,
    sampler: "dpmpp2m",
    scheduler: "karras",
  },
  seed: 1234,
};

function rerunResponse(
  name: string,
  status: "ready" | "changed" | "blocked" = "ready",
) {
  const differences =
    status === "ready"
      ? []
      : status === "changed"
        ? [
            {
              code: "settings_changed",
              blocking: false,
              message:
                "This image used Stable Diffusion 1.5 settings revision 1; this device now has revision 2.",
            },
          ]
        : [
            {
              code: "model_missing",
              blocking: true,
              message:
                "The recorded model isn't ready and no model is available to create with.",
            },
          ];
  return {
    apiVersion: "1.0",
    name,
    status,
    differences,
    request: status === "blocked" ? null : rerunRequest,
  };
}

const completedJob = {
  id: "gen-2-1",
  updateSequence: 4,
  spec: {
    settings: { kind: "setup", id: "stable-diffusion-1-5", revision: 2 },
    modelDisplayName: "Stable Diffusion 1.5",
    architecture: "stable-diffusion-1.5",
    modelSha256: SHA,
    prompt: "a red paper kite",
    negativePrompt: "blurry",
    width: 768,
    height: 512,
    steps: 30,
    cfgScale: 6.5,
    sampler: "dpmpp2m",
    scheduler: "karras",
    seed: 1234,
  },
  status: "completed",
  step: 30,
  totalSteps: 30,
  previewStep: null,
  cancelRequested: false,
  outputPath: "/outputs/gen-2-1.png",
  failure: null,
  retryOf: null,
};

function mockCore(
  images: GalleryImage[] = [kite, lighthouse, legacy],
  overrides: Record<string, (args: Record<string, unknown>) => unknown> = {},
) {
  invokeMock.mockImplementation(async (command, args) => {
    const handler = overrides[command];
    if (handler) return handler((args ?? {}) as Record<string, unknown>);
    switch (command) {
      case "list_gallery_images":
        return { apiVersion: "1.0", images };
      case "get_gallery_image":
      case "get_gallery_thumbnail":
        return pngBytes.buffer;
      case "check_gallery_rerun":
        return rerunResponse((args as { name: string }).name);
      case "delete_gallery_image":
      case "reveal_gallery_image":
        return null;
      default:
        throw new Error(`unexpected command ${command}`);
    }
  });
}

function renderGallery() {
  const onRerun = vi.fn();
  const onOpenCreate = vi.fn();
  const view = render(
    <Gallery active onOpenCreate={onOpenCreate} onRerun={onRerun} />,
  );
  const setActive = (active: boolean) => {
    view.rerender(
      <Gallery active={active} onOpenCreate={onOpenCreate} onRerun={onRerun} />,
    );
  };
  return { onRerun, onOpenCreate, setActive };
}

function deferred<T>() {
  let resolve: (value: T) => void = () => {
    throw new Error("Promise resolver is unavailable.");
  };
  const promise = new Promise<T>((complete) => {
    resolve = complete;
  });
  return { promise, resolve };
}

describe("Gallery", () => {
  it("keeps filters and the image count outside the scrolling cards", async () => {
    mockCore(
      Array.from({ length: 49 }, (_, index) => ({
        ...legacy,
        name: `gen-${index}-1.png`,
      })),
    );
    renderGallery();
    const list = await screen.findByRole("list", { name: "Gallery images" });
    const scroller = list.closest(".gallery-list-scroll");
    expect(scroller).not.toBeNull();
    expect(scroller).toHaveClass("model-list-scroll");
    expect(scroller).not.toContainElement(
      screen.getByRole("group", { name: "Gallery filters and sorting" }),
    );
    expect(scroller).not.toContainElement(screen.getByText("49 of 49 images"));
    expect(scroller).toContainElement(
      screen.getByRole("button", { name: "Show more (1 more)" }),
    );
  });

  it("limits requests to three and drops queued hidden-tab work", async () => {
    const finish: (() => void)[] = [];
    const cards = Array.from({ length: 20 }, (_, index) => ({
      ...kite,
      name: `gen-${index}-1.png`,
    }));
    mockCore(cards, {
      get_gallery_thumbnail: () =>
        new Promise((resolve) => {
          finish.push(() => resolve(pngBytes.buffer));
        }),
    });
    const { setActive } = renderGallery();
    await screen.findByRole("list", { name: "Gallery images" });
    await waitFor(() => expect(finish).toHaveLength(3));
    setActive(false);
    await act(async () => finish.forEach((resolve) => resolve()));
    expect(finish).toHaveLength(3);
    expect(URL.revokeObjectURL).toHaveBeenCalled();
    setActive(true);
    await waitFor(() => expect(finish).toHaveLength(6));
  });

  it("prioritizes selected originals over queued thumbnail prefetches", async () => {
    const finish: (() => void)[] = [];
    mockCore(
      Array.from({ length: 10 }, (_, index) => ({
        ...kite,
        name: `gen-${index}-1.png`,
      })),
      {
        get_gallery_thumbnail: () =>
          new Promise((resolve) => {
            finish.push(() => resolve(pngBytes.buffer));
          }),
      },
    );
    renderGallery();
    const list = await screen.findByRole("list", { name: "Gallery images" });
    await waitFor(() => expect(finish).toHaveLength(3));
    const tile = within(list).getAllByRole("button")[0];
    fireEvent.click(tile);
    expect(invokeMock).not.toHaveBeenCalledWith(
      "get_gallery_image",
      expect.anything(),
    );
    await act(async () => finish[0]());
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("get_gallery_image", {
        name: "gen-9-1.png",
      }),
    );
    expect(
      await screen.findByRole("img", { name: "Saved image: a red paper kite" }),
    ).toHaveAttribute("src", expect.stringMatching(/^blob:/));
  });

  it("retains thumbnails within two viewport heights and releases them beyond the buffer", async () => {
    const intersections: ((visible: boolean) => void)[] = [];
    const margins: (string | undefined)[] = [];
    const roots: (Element | Document | null | undefined)[] = [];
    const disconnect = vi.fn();
    const resizes: (() => void)[] = [];
    const observeSize = vi.fn();
    const disconnectSize = vi.fn();
    vi.stubGlobal(
      "ResizeObserver",
      class {
        constructor(callback: () => void) {
          resizes.push(callback);
        }
        observe = observeSize;
        disconnect = disconnectSize;
      },
    );
    const paneHeight = vi
      .spyOn(HTMLElement.prototype, "clientHeight", "get")
      .mockReturnValue(600);
    vi.stubGlobal(
      "IntersectionObserver",
      class {
        constructor(
          callback: IntersectionObserverCallback,
          options?: IntersectionObserverInit,
        ) {
          margins.push(options?.rootMargin);
          roots.push(options?.root);
          intersections.push((visible) =>
            callback(
              [{ isIntersecting: visible } as IntersectionObserverEntry],
              this as unknown as IntersectionObserver,
            ),
          );
        }
        observe() {}
        disconnect = disconnect;
      },
    );
    mockCore();
    const { setActive } = renderGallery();
    await screen.findByRole("list", { name: "Gallery images" });
    const list = screen.getByRole("list", { name: "Gallery images" });
    const pane = list.closest(".gallery-list-scroll");
    expect(pane).not.toBeNull();
    expect(roots).toEqual(Array(3).fill(pane));
    expect(margins).toEqual(Array(3).fill("1200px 0px"));
    expect(observeSize).toHaveBeenCalledWith(pane);
    expect(invokeMock).not.toHaveBeenCalledWith(
      "get_gallery_thumbnail",
      expect.anything(),
    );
    await act(async () => intersections[0](true));
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("get_gallery_thumbnail", {
        name: kite.name,
      }),
    );
    const tile = within(
      screen.getByRole("list", { name: "Gallery images" }),
    ).getAllByRole("button")[0];
    await waitFor(() => expect(tile.querySelector("img")).not.toBeNull());
    const url = tile.querySelector("img")!.src;
    fireEvent.load(tile.querySelector("img")!);
    await act(async () => intersections[0](true));
    expect(tile.querySelector("img")).toHaveAttribute("src", url);
    expect(tile.querySelector("[aria-busy]")).toHaveAttribute(
      "aria-busy",
      "false",
    );
    expect(URL.revokeObjectURL).not.toHaveBeenCalledWith(url);
    const reads = invokeMock.mock.calls.filter(
      ([command]) => command === "get_gallery_thumbnail",
    ).length;
    paneHeight.mockReturnValue(800);
    fireEvent(window, new Event("resize"));
    expect(disconnect).toHaveBeenCalledTimes(3);
    expect(margins).toHaveLength(6);
    expect(margins.slice(3)).toEqual(Array(3).fill("1600px 0px"));
    await act(async () => intersections[3](true));
    expect(tile.querySelector("img")).toHaveAttribute("src", url);
    expect(
      invokeMock.mock.calls.filter(
        ([command]) => command === "get_gallery_thumbnail",
      ),
    ).toHaveLength(reads);
    await act(async () => intersections[3](false));
    expect(URL.revokeObjectURL).toHaveBeenCalledWith(url);
    expect(tile.querySelector("img")).toBeNull();
    paneHeight.mockReturnValue(500);
    await act(async () => resizes.forEach((resize) => resize()));
    expect(margins.slice(6)).toEqual(Array(3).fill("1000px 0px"));
    setActive(false);
    expect(disconnectSize).toHaveBeenCalledTimes(3);
  });

  it("keeps a card loading through decode and reports display failures locally", async () => {
    mockCore();
    renderGallery();
    const list = await screen.findByRole("list", { name: "Gallery images" });
    const tile = within(list).getAllByRole("button")[0];
    await waitFor(() => expect(tile.querySelector("img")).not.toBeNull());
    expect(tile.querySelector("[aria-busy]")).toHaveAttribute(
      "aria-busy",
      "true",
    );
    fireEvent.load(tile.querySelector("img")!);
    expect(tile.querySelector("[aria-busy]")).toHaveAttribute(
      "aria-busy",
      "false",
    );
    fireEvent.error(tile.querySelector("img")!);
    expect(within(tile).getByRole("status")).toHaveTextContent(
      "The saved image could not be displayed.",
    );
    expect(within(list).getAllByRole("button")).toHaveLength(3);
  });

  it("shows failed thumbnail reads without blocking other cards", async () => {
    mockCore(undefined, {
      get_gallery_thumbnail: ({ name }) => {
        if (name === kite.name) throw new Error("Cannot read this image");
        return pngBytes.buffer;
      },
    });
    renderGallery();
    expect(await screen.findByText("Cannot read this image")).toBeVisible();
    const list = screen.getByRole("list", { name: "Gallery images" });
    await waitFor(() => expect(list.querySelectorAll("img")).toHaveLength(2));
  });

  it("requests small thumbnails rather than originals for cards", async () => {
    mockCore();
    renderGallery();
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("get_gallery_thumbnail", {
        name: kite.name,
      }),
    );
    expect(invokeMock).not.toHaveBeenCalledWith(
      "get_gallery_image",
      expect.anything(),
    );
  });

  it("anchors the model popup to its button and constrains it within a resized toolbar", async () => {
    mockCore();
    renderGallery();
    const summary = await screen.findByText("Models · All");
    const dropdown = summary.closest("details")!;
    const toolbar = screen.getByRole("group", {
      name: "Gallery filters and sorting",
    });
    const menu = dropdown.querySelector<HTMLElement>(".gallery-model-options")!;
    const bounds = vi
      .spyOn(toolbar, "getBoundingClientRect")
      .mockReturnValue(new DOMRect(100, 100, 600, 48));
    vi.spyOn(dropdown, "getBoundingClientRect").mockReturnValue(
      new DOMRect(228, 113, 150, 30),
    );
    fireEvent.click(summary);
    fireEvent(dropdown, new Event("toggle"));
    expect(menu.style.width).toBe("300px");
    expect(menu.style.left).toBe("0px");
    fireEvent.click(
      screen.getByRole("checkbox", { name: "Stable Diffusion 1.5" }),
    );
    expect(summary).toHaveTextContent("Models · 1 selected");
    expect(menu.style.left).toBe("0px");
    bounds.mockReturnValue(new DOMRect(100, 100, 260, 96));
    fireEvent(window, new Event("resize"));
    expect(menu.style.width).toBe("236px");
    expect(menu.style.left).toBe("-116px");
  });
  it("closes the model dropdown with Escape and restores keyboard focus", async () => {
    mockCore();
    renderGallery();
    const summary = await screen.findByText("Models · All");
    fireEvent.click(summary);
    const model = screen.getByRole("checkbox", {
      name: "Stable Diffusion 1.5",
    });
    model.focus();
    fireEvent.keyDown(model, { key: "Escape" });
    expect(summary.closest("details")).not.toHaveAttribute("open");
    expect(summary).toHaveFocus();
    fireEvent.click(summary);
    fireEvent.pointerDown(document.body);
    expect(summary.closest("details")).not.toHaveAttribute("open");
  });
  it("defaults NSFW visibility from blurring and keeps an explicit choice across settings changes", async () => {
    mockCore([{ ...kite, contentRatingOverride: true }, legacy]);
    const view = render(
      <Gallery active onOpenCreate={vi.fn()} onRerun={vi.fn()} />,
    );
    const filter = await screen.findByRole("checkbox", {
      name: "Include NSFW",
    });
    expect(filter).not.toBeChecked();
    expect(
      screen.queryByRole("button", { name: "a red paper kite" }),
    ).toBeNull();
    expect(screen.getByText("1 of 2 images")).toBeVisible();
    view.rerender(
      <Gallery
        active
        blurMatureImages={false}
        onOpenCreate={vi.fn()}
        onRerun={vi.fn()}
      />,
    );
    expect(filter).toBeChecked();
    fireEvent.click(filter);
    view.rerender(<Gallery active onOpenCreate={vi.fn()} onRerun={vi.fn()} />);
    view.rerender(
      <Gallery
        active
        blurMatureImages={false}
        onOpenCreate={vi.fn()}
        onRerun={vi.fn()}
      />,
    );
    expect(filter).not.toBeChecked();
    fireEvent.click(screen.getByRole("button", { name: "Reset filters" }));
    expect(filter).toBeChecked();
  });
  it("filters multiple recorded models, includes Unknown model, and clears back to all", async () => {
    const flux = {
      ...lighthouse,
      metadata: {
        state: "recorded" as const,
        metadata: metadata({
          prompt: "a lighthouse at night",
          model: {
            displayName: "FLUX.1",
            architecture: "flux",
            components: [],
          },
        }),
      },
    };
    mockCore([kite, flux, legacy]);
    renderGallery();
    const dropdown = await screen.findByText("Models · All");
    fireEvent.click(dropdown);
    fireEvent.click(screen.getByRole("checkbox", { name: "FLUX.1" }));
    expect(
      screen.queryByRole("button", { name: "a red paper kite" }),
    ).toBeNull();
    expect(screen.getByText("1 of 3 images")).toBeVisible();
    fireEvent.click(screen.getByRole("checkbox", { name: "Unknown model" }));
    expect(screen.getByText("2 of 3 images")).toBeVisible();
    fireEvent.click(screen.getByRole("button", { name: "Clear all" }));
    expect(screen.getByText("3 of 3 images")).toBeVisible();
    expect(
      invokeMock.mock.calls.filter(
        ([command]) => command === "list_gallery_images",
      ),
    ).toHaveLength(1);
  });
  it("sorts the entire filtered collection before pagination and reverses each mode", async () => {
    const images = Array.from({ length: 50 }, (_, i) => ({
      ...kite,
      name: `image-${i}.png`,
      metadata: {
        state: "recorded" as const,
        metadata: metadata({
          prompt: `Image ${i}`,
          createdAtUnixMs: i,
          model: {
            displayName: i === 0 ? "A model" : "Z model",
            architecture: "sd15",
            components: [],
          },
        }),
      },
      contentRatingOverride: i === 0,
    }));
    mockCore(images);
    renderGallery();
    const include = await screen.findByRole("checkbox", {
      name: "Include NSFW",
    });
    const tiles = () =>
      within(screen.getByRole("list", { name: "Gallery images" })).getAllByRole(
        "button",
      );
    expect(tiles()[0]).toHaveAccessibleName("Image 49");
    expect(tiles()).toHaveLength(48);
    fireEvent.click(include);
    fireEvent.change(screen.getByRole("combobox", { name: "Sort by" }), {
      target: { value: "model" },
    });
    expect(tiles()[0]).toHaveAccessibleName("Image 0");
    fireEvent.click(screen.getByRole("button", { name: /Sort direction:/ }));
    expect(tiles()[0]).toHaveAccessibleName("Image 49");
    fireEvent.change(screen.getByRole("combobox", { name: "Sort by" }), {
      target: { value: "nsfw" },
    });
    expect(tiles()[0]).toHaveAccessibleName("Image 49");
    fireEvent.click(screen.getByRole("button", { name: /Sort direction:/ }));
    expect(tiles()[0]).toHaveAccessibleName("Image 0");
    fireEvent.change(screen.getByRole("combobox", { name: "Sort by" }), {
      target: { value: "date" },
    });
    fireEvent.click(screen.getByRole("button", { name: /Sort direction:/ }));
    expect(tiles()[0]).toHaveAccessibleName("Image 0");
    fireEvent.click(screen.getByRole("button", { name: "Show more (2 more)" }));
    expect(tiles()).toHaveLength(50);
    fireEvent.click(include);
    expect(tiles()).toHaveLength(48);
    expect(screen.queryByRole("button", { name: "Image 0" })).toBeNull();
  });
  it("keeps details open when a rating change removes the selected image from results", async () => {
    mockCore([kite], {
      set_gallery_image_content_rating: ({ flagged }) => ({
        apiVersion: "1.0",
        image: { ...kite, contentRatingOverride: flagged },
      }),
    });
    renderGallery();
    fireEvent.click(
      await screen.findByRole("button", { name: "a red paper kite" }),
    );
    fireEvent.click(
      screen.getByRole("checkbox", { name: "Mark image as NSFW" }),
    );
    expect(
      await screen.findByText("No images match your filters."),
    ).toBeVisible();
    expect(
      screen.getByRole("button", { name: "Re-run with these settings" }),
    ).toBeVisible();
    fireEvent.click(
      screen.getByRole("checkbox", { name: "Mark image as NSFW" }),
    );
    expect(
      await screen.findByRole("button", { name: "a red paper kite" }),
    ).toBeVisible();
  });
  it("re-runs from the saved image as an unmasked image-to-image source", async () => {
    const source = {
      sha256: "c".repeat(64),
      name: "kite.png",
      width: 512,
      height: 512,
      sizeBytes: 1024,
    };
    let fail = true;
    mockCore([kite], {
      check_gallery_rerun: ({ name }) => ({
        ...rerunResponse(name as string),
        request: {
          ...rerunRequest,
          imageToImage: { sourceSha256: "e".repeat(64), strength: 0.6 },
          inpainting: {
            maskSha256: "d".repeat(64),
            feather: 8,
            placement: "inside",
            area: "around_mask",
            content: "surroundings",
          },
        },
      }),
      use_gallery_image_as_source: () => {
        if (fail) throw "The saved image is missing.";
        return source;
      },
    });
    const { onRerun } = renderGallery();
    fireEvent.click(
      await screen.findByRole("button", { name: "a red paper kite" }),
    );
    const button = await screen.findByRole("button", {
      name: "Re-run from this image",
    });
    await waitFor(() => expect(button).toBeEnabled());
    fireEvent.click(button);
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "The saved image is missing.",
    );
    expect(onRerun).not.toHaveBeenCalled();
    fail = false;
    fireEvent.click(button);
    await waitFor(() => expect(onRerun).toHaveBeenCalledTimes(1));
    expect(invokeMock).toHaveBeenCalledWith("use_gallery_image_as_source", {
      name: kite.name,
    });
    const request = onRerun.mock.calls[0][0];
    expect(request).toMatchObject({
      imageName: kite.name,
      prompt: rerunRequest.prompt,
      imageToImage: { sourceSha256: source.sha256, strength: 0.6 },
      sourceImage: source,
    });
    expect(request).not.toHaveProperty("inpainting");
  });
  it("syncs external files explicitly, preserving results on failure and allowing retry", async () => {
    let fail = true;
    mockCore([kite], {
      sync_gallery_images: () => {
        if (fail) throw "Cannot sync folder";
        return { apiVersion: "1.0", images: [kite, legacy] };
      },
    });
    renderGallery();
    fireEvent.click(await screen.findByRole("button", { name: "Sync folder" }));
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Cannot sync folder",
    );
    expect(
      screen.getByRole("button", { name: "a red paper kite" }),
    ).toBeVisible();
    fail = false;
    fireEvent.click(screen.getByRole("button", { name: "Sync folder" }));
    expect(await screen.findByText("2 of 2 images")).toBeVisible();
  });
  it("allows folder synchronization when the gallery is empty", async () => {
    mockCore([], {
      sync_gallery_images: () => ({ apiVersion: "1.0", images: [legacy] }),
    });
    renderGallery();
    fireEvent.click(await screen.findByRole("button", { name: "Sync folder" }));
    expect(await screen.findByText("1 of 1 images")).toBeVisible();
  });
  it("does not let a stale gallery refresh undo a newer image label", async () => {
    const pending = deferred<unknown>();
    let listings = 0;
    mockCore([kite], {
      list_gallery_images: () =>
        ++listings === 2
          ? pending.promise
          : { apiVersion: "1.0", images: [kite] },
      set_gallery_image_content_rating: () => ({
        apiVersion: "1.0",
        image: { ...kite, contentRatingOverride: true },
      }),
    });
    const { setActive } = renderGallery();
    fireEvent.click(
      await screen.findByRole("checkbox", { name: "Include NSFW" }),
    );
    const tile = await screen.findByRole("button", {
      name: "a red paper kite",
    });
    setActive(false);
    setActive(true);
    await waitFor(() => expect(listings).toBe(2));
    fireEvent.click(tile);
    fireEvent.click(
      screen.getByRole("checkbox", { name: "Mark image as NSFW" }),
    );
    await waitFor(() => expect(tile).toHaveAttribute("data-blurred", "true"));
    await act(async () =>
      pending.resolve({ apiVersion: "1.0", images: [kite] }),
    );
    expect(tile).toHaveAttribute("data-blurred", "true");
    expect(
      screen.getByRole("checkbox", { name: "Mark image as NSFW" }),
    ).toBeChecked();
  });
  it("honors an explicit image unmark even when its embedded source label is mature", async () => {
    mockCore([
      {
        ...kite,
        contentRatingOverride: false,
        metadata: {
          state: "recorded",
          metadata: metadata({
            contentRating: { state: "potential_nsfw", source: "civitai" },
          }),
        },
      },
    ]);
    renderGallery();
    const tile = await screen.findByRole("button", {
      name: "a red paper kite",
    });
    expect(tile).toHaveAttribute("data-blurred", "false");
    fireEvent.click(tile);
    expect(
      screen.getByRole("checkbox", { name: "Mark image as NSFW" }),
    ).not.toBeChecked();
    expect(screen.queryByText(/Unmarked by you/)).toBeNull();
    expect(screen.queryByText("Potentially NSFW")).toBeNull();
  });
  it("persists an image-only mark and an explicit unmark overriding a source warning", async () => {
    mockCore([kite, lighthouse], {
      set_gallery_image_content_rating: (args) => ({
        apiVersion: "1.0",
        image: { ...kite, contentRatingOverride: args.flagged },
      }),
    });
    renderGallery();
    fireEvent.click(
      await screen.findByRole("checkbox", { name: "Include NSFW" }),
    );
    const tile = await screen.findByRole("button", {
      name: "a red paper kite",
    });
    fireEvent.click(tile);
    const mark = screen.getByRole("checkbox", { name: "Mark image as NSFW" });
    fireEvent.click(mark);
    await waitFor(() => expect(tile).toHaveAttribute("data-blurred", "true"));
    expect(
      screen.getByRole("button", { name: "a lighthouse at night" }),
    ).toHaveAttribute("data-blurred", "false");
    fireEvent.click(mark);
    await waitFor(() => expect(tile).toHaveAttribute("data-blurred", "false"));
    expect(mark).not.toBeChecked();
    expect(invokeMock).toHaveBeenCalledWith(
      "set_gallery_image_content_rating",
      { name: kite.name, flagged: false },
    );
  });
  it("keeps a failed mark unchanged and displays the failure", async () => {
    mockCore([kite], {
      set_gallery_image_content_rating: () => {
        throw new Error("Cannot save image label");
      },
    });
    renderGallery();
    const tile = await screen.findByRole("button", {
      name: "a red paper kite",
    });
    fireEvent.click(tile);
    fireEvent.click(
      screen.getByRole("checkbox", { name: "Mark image as NSFW" }),
    );
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Cannot save image label",
    );
    expect(tile).toHaveAttribute("data-blurred", "false");
  });
  it("blurs existing outputs using refreshed source evidence without claiming their PNG was changed", async () => {
    mockCore([
      {
        ...kite,
        sourceContentRating: { state: "potential_nsfw", source: "civitai" },
      },
    ]);
    renderGallery();
    fireEvent.click(
      await screen.findByRole("checkbox", { name: "Include NSFW" }),
    );
    const tile = await screen.findByRole("button", {
      name: "a red paper kite",
    });
    expect(tile).toHaveAttribute("data-blurred", "true");
    fireEvent.click(tile);
    expect(
      await screen.findByText(
        "Potentially NSFW — model or adapter flagged by CivitAI",
      ),
    ).toBeVisible();
    expect(
      screen.getByText(/Updated source evidence; the saved PNG is unchanged/),
    ).toBeVisible();
  });
  it("allows blurring to be disabled without changing the saved rating", async () => {
    mockCore([
      {
        ...kite,
        metadata: {
          state: "recorded",
          metadata: metadata({
            contentRating: { state: "potential_nsfw", source: "civitai" },
          }),
        },
      },
    ]);
    render(
      <Gallery
        active
        blurMatureImages={false}
        onRerun={vi.fn()}
        onOpenCreate={vi.fn()}
      />,
    );
    expect(
      await screen.findByRole("button", { name: "a red paper kite" }),
    ).toHaveAttribute("data-blurred", "false");
    expect(screen.getByText("Potentially NSFW")).toBeVisible();
  });
  it("blurs source-flagged thumbnails but not the selected preview", async () => {
    mockCore([
      {
        ...kite,
        metadata: {
          state: "recorded",
          metadata: metadata({
            contentRating: { state: "potential_nsfw", source: "civitai" },
          }),
        },
      },
    ]);
    renderGallery();
    fireEvent.click(
      await screen.findByRole("checkbox", { name: "Include NSFW" }),
    );
    const tile = await screen.findByRole("button", {
      name: "a red paper kite",
    });
    expect(tile).toHaveAttribute("data-blurred", "true");
    fireEvent.click(tile);
    expect(
      await screen.findByText(
        "Potentially NSFW — model or adapter flagged by CivitAI",
      ),
    ).toBeVisible();
    expect(
      await screen.findByRole("img", { name: "Saved image: a red paper kite" }),
    ).not.toHaveClass("gallery-thumbnail");
  });
  beforeEach(() => {
    invokeMock.mockReset();
  });
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
    queueListeners.length = 0;
  });

  it("invites the user to Create when there are no saved images", async () => {
    mockCore([]);
    const { onOpenCreate } = renderGallery();
    expect(
      await screen.findByRole("heading", {
        name: "Images you create appear here.",
      }),
    ).toBeVisible();
    fireEvent.click(screen.getByRole("button", { name: /Go to Create/ }));
    expect(onOpenCreate).toHaveBeenCalledOnce();
  });

  it("lists saved images newest first and shows the selected image's recorded settings", async () => {
    mockCore();
    renderGallery();
    const list = await screen.findByRole("list", { name: "Gallery images" });
    const tiles = within(list).getAllByRole("button");
    expect(tiles.map((tile) => tile.getAttribute("aria-label"))).toEqual([
      "a red paper kite",
      "a lighthouse at night",
      expect.stringMatching(/^Image saved /),
    ]);
    expect(
      screen.getByRole("heading", { name: "Choose an image" }),
    ).toBeVisible();

    fireEvent.click(tiles[0]);
    expect(tiles[0]).toHaveAttribute("aria-pressed", "true");
    const details = screen.getByRole("region", { name: "Image details" });
    expect(
      await within(details).findByRole("img", {
        name: "Saved image: a red paper kite",
      }),
    ).toHaveAttribute("src", expect.stringMatching(/^blob:/));
    fireEvent.click(
      within(details).getByRole("button", { name: "Open image details" }),
    );
    expect(
      await screen.findByRole("dialog", { name: "Saved image details" }),
    ).toBeVisible();
    expect(
      within(
        screen.getByRole("dialog", { name: "Saved image details" }),
      ).getByText("a red paper kite"),
    ).toBeVisible();
    fireEvent.click(
      screen.getByRole("button", { name: "Close image details" }),
    );
    const facts = within(details);
    expect(facts.getByText("Reference image").nextSibling).toHaveTextContent(
      "Not used",
    );
    expect(facts.getByText("Negative prompt").nextSibling).toHaveTextContent(
      "blurry",
    );
    expect(facts.getByText("768 × 512")).toBeVisible();
    expect(facts.getByText("1234")).toBeVisible();
    expect(
      facts.getByText("30 steps · CFG 6.5 · DPM++ 2M · Karras"),
    ).toBeVisible();
    expect(
      facts.getByText("Setup stable-diffusion-1-5, revision 2"),
    ).toBeVisible();
    expect(
      facts.getByText("stable-diffusion.cpp e41fbcf455e0 · METAL"),
    ).toBeVisible();
    const technical = facts.getByText("Technical details").closest("details");
    expect(technical).not.toHaveAttribute("open");
    expect(facts.getByText(SHA)).not.toBeVisible();
    fireEvent.click(facts.getByText("Technical details"));
    expect(technical).toHaveAttribute("open");
    expect(facts.getByText(SHA)).toBeVisible();
    expect(screen.queryByText(/Only this image is affected/)).toBeNull();
    expect(invokeMock).toHaveBeenCalledWith("check_gallery_rerun", {
      name: "gen-2-1.png",
    });
  });

  it("shows reference use in the side pane and the thumbnail in the zoom dialog", async () => {
    const sourceSha256 = "d".repeat(64);
    const imageToImage: GalleryImage = {
      ...kite,
      metadata: {
        state: "recorded",
        metadata: metadata({
          version: 3,
          imageToImage: { sourceSha256, strength: 0.75 },
        }),
      },
    };
    mockCore([imageToImage], {
      get_generation_source_image: () => pngBytes.buffer,
    });

    renderGallery();
    fireEvent.click(
      await screen.findByRole("button", { name: "a red paper kite" }),
    );

    const details = within(
      screen.getByRole("region", { name: "Image details" }),
    );
    expect(details.getByText("Reference image").nextSibling).toHaveTextContent(
      "Used · strength 0.75",
    );
    expect(details.getByText("Reference image").parentElement).not.toHaveClass(
      "gallery-fact-wide",
    );
    expect(details.getByText("Model").parentElement).not.toHaveClass(
      "gallery-fact-wide",
    );
    expect(details.getByText("Prompt").parentElement).toHaveClass(
      "gallery-fact-wide",
    );
    expect(
      details.queryByRole("img", {
        name: "Reference image used for this generation",
      }),
    ).toBeNull();
    expect(invokeMock).not.toHaveBeenCalledWith("get_generation_source_image", {
      sha256: sourceSha256,
    });
    fireEvent.click(
      details.getByRole("button", { name: "Open image details" }),
    );
    const dialog = within(
      await screen.findByRole("dialog", { name: "Saved image details" }),
    );
    expect(
      await dialog.findByRole("img", {
        name: "Reference image used for this generation",
      }),
    ).toHaveAttribute("src", expect.stringMatching(/^data:image\/png;base64,/));
    expect(invokeMock).toHaveBeenCalledWith("get_generation_source_image", {
      sha256: sourceSha256,
    });
  });

  it("shows a strengthless reference edit and its source preview", async () => {
    const sourceSha256 = "d".repeat(64);
    mockCore(
      [
        {
          ...kite,
          metadata: {
            state: "recorded",
            metadata: metadata({
              version: 9,
              referenceImage: { sourceSha256 },
            }),
          },
        },
      ],
      {
        get_generation_source_image: () => pngBytes.buffer,
      },
    );
    renderGallery();
    fireEvent.click(
      await screen.findByRole("button", { name: "a red paper kite" }),
    );
    const details = within(
      screen.getByRole("region", { name: "Image details" }),
    );
    expect(details.getByText("Reference image").nextSibling).toHaveTextContent(
      "Used",
    );
    expect(
      details.getByText("Reference image").nextSibling,
    ).not.toHaveTextContent("strength");
    fireEvent.click(
      details.getByRole("button", { name: "Open image details" }),
    );
    const dialog = within(
      await screen.findByRole("dialog", { name: "Saved image details" }),
    );
    expect(
      await dialog.findByRole("img", {
        name: "Reference image used for this generation",
      }),
    ).toBeVisible();
    expect(invokeMock).toHaveBeenCalledWith("get_generation_source_image", {
      sha256: sourceSha256,
    });
  });

  it("shows the recorded mask identity and feather placement", async () => {
    const masked: GalleryImage = {
      ...kite,
      metadata: {
        state: "recorded",
        metadata: metadata({
          version: 5,
          imageToImage: { sourceSha256: "d".repeat(64), strength: 0.75 },
          inpainting: {
            maskSha256: "e".repeat(64),
            feather: 12,
            placement: "across_boundary",
          },
        }),
      },
    };
    mockCore([masked]);
    renderGallery();
    fireEvent.click(
      await screen.findByRole("button", { name: "a red paper kite" }),
    );
    const details = within(
      screen.getByRole("region", { name: "Image details" }),
    );
    expect(details.getByText("Inpainting mask").nextSibling).toHaveTextContent(
      `${"e".repeat(12)} · feather 12 px · across boundary`,
    );
    fireEvent.click(details.getByText("Technical details"));
    expect(details.getByText("Mask SHA-256").nextSibling).toHaveTextContent(
      "e".repeat(64),
    );
  });

  it("shows the generated area of an around-mask image", async () => {
    mockCore([
      {
        ...kite,
        metadata: {
          state: "recorded",
          metadata: metadata({
            version: 6,
            imageToImage: { sourceSha256: "d".repeat(64), strength: 0.75 },
            inpainting: {
              maskSha256: "e".repeat(64),
              feather: 12,
              placement: "inside",
              area: "around_mask",
              contextBox: { x: 583, y: 56, width: 405, height: 405 },
              generationWidth: 512,
              generationHeight: 512,
            },
          }),
        },
      },
    ]);
    renderGallery();
    fireEvent.click(
      await screen.findByRole("button", { name: "a red paper kite" }),
    );
    const details = within(
      screen.getByRole("region", { name: "Image details" }),
    );
    expect(details.getByText("Inpainting mask").nextSibling).toHaveTextContent(
      "around mask (405 × 405 area generated at 512 × 512)",
    );
  });

  it("keeps the reference-use fact when its retained preview is unavailable", async () => {
    const imageToImage: GalleryImage = {
      ...kite,
      metadata: {
        state: "recorded",
        metadata: metadata({
          version: 3,
          imageToImage: { sourceSha256: "d".repeat(64), strength: 0.25 },
        }),
      },
    };
    mockCore([imageToImage], {
      get_generation_source_image: () => {
        throw new Error("The retained source image is no longer available.");
      },
    });
    renderGallery();
    fireEvent.click(
      await screen.findByRole("button", { name: "a red paper kite" }),
    );

    const details = within(
      screen.getByRole("region", { name: "Image details" }),
    );
    expect(details.getByText("Reference image").nextSibling).toHaveTextContent(
      "Used · strength 0.25",
    );
    expect(details.queryByText(/Preview unavailable/)).toBeNull();
    fireEvent.click(
      details.getByRole("button", { name: "Open image details" }),
    );
    const dialog = within(
      await screen.findByRole("dialog", { name: "Saved image details" }),
    );
    expect(
      await dialog.findByText(
        "Preview unavailable: The retained source image is no longer available.",
      ),
    ).toBeVisible();
  });

  it("shows recorded adapter names, weights, and explicit removal", async () => {
    const adapterImage: GalleryImage = {
      ...kite,
      metadata: {
        state: "recorded",
        metadata: metadata({
          version: 2,
          loras: [
            { displayName: "Ink style", sha256: "c".repeat(64), weight: -0.5 },
          ],
        }),
      },
    };
    const removedImage: GalleryImage = {
      ...kite,
      name: "removed.png",
      metadata: {
        state: "recorded",
        metadata: metadata({
          version: 2,
          prompt: "after removal",
          loras: [],
        }),
      },
    };
    mockCore([adapterImage, removedImage]);
    renderGallery();
    fireEvent.click(
      await screen.findByRole("button", { name: "a red paper kite" }),
    );
    expect(screen.getByText("LoRA adapters").nextSibling).toHaveTextContent(
      "Ink style · weight -0.5 · cccccccccccc",
    );
    fireEvent.click(
      await screen.findByRole("button", { name: "after removal" }),
    );
    expect(screen.getByText("LoRA adapters").nextSibling).toHaveTextContent(
      "None",
    );
  });

  it("shows and re-runs both reference and adapter details for combined outputs", async () => {
    const loras = [{ sha256: "c".repeat(64), weight: 0.75 }];
    const imageToImage = { sourceSha256: "d".repeat(64), strength: 0.65 };
    const combined: GalleryImage = {
      ...kite,
      metadata: {
        state: "recorded",
        metadata: metadata({
          version: 4,
          loras: [{ ...loras[0], displayName: "Ink style" }],
          imageToImage,
        }),
      },
    };
    const request = {
      ...rerunRequest,
      loras,
      imageToImage,
      loraRerun: {
        source: { kind: "gallery", id: kite.name, sha256: "e".repeat(64) },
        recordedLoras: loras,
      },
    };
    mockCore([combined], {
      check_gallery_rerun: () => ({
        apiVersion: "1.0",
        name: kite.name,
        status: "ready",
        differences: [],
        request,
      }),
    });
    const { onRerun } = renderGallery();
    fireEvent.click(
      await screen.findByRole("button", { name: "a red paper kite" }),
    );
    expect(screen.getByText("LoRA adapters").nextSibling).toHaveTextContent(
      "Ink style · weight 0.75",
    );
    expect(screen.getByText("Reference image").nextSibling).toHaveTextContent(
      "Used · strength 0.65",
    );
    const rerun = screen.getByRole("button", {
      name: "Re-run with these settings",
    });
    await waitFor(() => expect(rerun).toBeEnabled());
    fireEvent.click(rerun);
    expect(onRerun).toHaveBeenCalledWith({ ...request, imageName: kite.name });
  });

  it("lists every file of a multi-file model by role", async () => {
    const flux: GalleryImage = {
      ...kite,
      metadata: {
        state: "recorded",
        metadata: metadata({
          model: {
            displayName: "FLUX.1 schnell",
            architecture: "flux.1",
            components: [
              { role: "diffusion-model", sha256: "d".repeat(64) },
              { role: "text-encoder-clip-l", sha256: "c".repeat(64) },
              { role: "text-encoder-t5-xxl", sha256: "e".repeat(64) },
              { role: "vae", sha256: "f".repeat(64) },
            ],
          },
        }),
      },
    };
    mockCore([flux]);
    renderGallery();
    fireEvent.click(
      await screen.findByRole("button", { name: "a red paper kite" }),
    );
    const facts = within(screen.getByRole("region", { name: "Image details" }));
    for (const [label, digit] of [
      ["Diffusion model checksum", "d"],
      ["CLIP-L text encoder checksum", "c"],
      ["T5-XXL text encoder checksum", "e"],
      ["VAE checksum", "f"],
    ]) {
      expect(facts.getByText(label).nextSibling).toHaveTextContent(
        digit.repeat(64),
      );
    }
    expect(facts.queryByText("Model file checksum")).not.toBeInTheDocument();
  });

  it("re-runs with the exact recorded request when nothing changed", async () => {
    mockCore();
    const { onRerun } = renderGallery();
    fireEvent.click(
      await screen.findByRole("button", { name: "a red paper kite" }),
    );
    const rerun = screen.getByRole("button", {
      name: "Re-run with these settings",
    });
    await waitFor(() => expect(rerun).toBeEnabled());
    expect(
      screen.queryByRole("region", { name: "What's different now" }),
    ).not.toBeInTheDocument();
    fireEvent.click(rerun);
    expect(onRerun).toHaveBeenCalledWith({
      ...rerunRequest,
      imageName: kite.name,
    });
  });

  it("explains changes but still allows a re-run", async () => {
    mockCore(undefined, {
      check_gallery_rerun: ({ name }) =>
        rerunResponse(name as string, "changed"),
    });
    const { onRerun } = renderGallery();
    fireEvent.click(
      await screen.findByRole("button", { name: "a red paper kite" }),
    );
    const changes = await screen.findByRole("region", {
      name: "What's different now",
    });
    expect(within(changes).getByText(/revision 1/)).toBeVisible();
    const rerun = screen.getByRole("button", {
      name: "Re-run with these settings",
    });
    expect(rerun).toBeEnabled();
    fireEvent.click(rerun);
    expect(onRerun).toHaveBeenCalledWith({
      ...rerunRequest,
      imageName: kite.name,
    });
  });

  it("warns before re-running with an available replacement model", async () => {
    const replacement = {
      ...rerunRequest,
      modelId: "setup:flux-1-schnell",
      negativePrompt: "",
      settings: {
        width: 1024,
        height: 1024,
        steps: 4,
        cfgScale: 1,
        sampler: "euler",
        scheduler: "normal",
      },
    };
    mockCore(undefined, {
      check_gallery_rerun: ({ name }) => ({
        apiVersion: "1.0",
        name,
        status: "changed",
        differences: [
          {
            code: "model_replaced",
            blocking: false,
            message:
              "The recorded model is unavailable. Re-run will use FLUX.1 schnell; the new image may differ.",
          },
          {
            code: "settings_defaulted",
            blocking: false,
            message:
              "The saved settings aren't supported; using model defaults.",
          },
        ],
        request: replacement,
      }),
    });
    const { onRerun } = renderGallery();
    fireEvent.click(
      await screen.findByRole("button", { name: "a red paper kite" }),
    );
    const changes = await screen.findByRole("region", {
      name: "What's different now",
    });
    expect(within(changes).getByText(/FLUX\.1 schnell/)).toBeVisible();
    expect(within(changes).getByText(/using model defaults/)).toBeVisible();
    const rerun = screen.getByRole("button", {
      name: "Re-run with these settings",
    });
    expect(rerun).toBeEnabled();
    fireEvent.click(rerun);
    expect(onRerun).toHaveBeenCalledWith({
      ...replacement,
      imageName: kite.name,
    });
  });

  it("blocks a re-run when no model is ready and says why", async () => {
    mockCore(undefined, {
      check_gallery_rerun: ({ name }) =>
        rerunResponse(name as string, "blocked"),
    });
    const { onRerun } = renderGallery();
    fireEvent.click(
      await screen.findByRole("button", { name: "a red paper kite" }),
    );
    const reasons = await screen.findByRole("region", {
      name: "Why this image can't be re-run",
    });
    expect(within(reasons).getByText(/no model is available/)).toBeVisible();
    const rerun = screen.getByRole("button", {
      name: "Re-run with these settings",
    });
    expect(rerun).toBeDisabled();
    fireEvent.click(rerun);
    expect(onRerun).not.toHaveBeenCalled();
  });

  it("blocks the selected image when no model remains ready while Gallery is inactive", async () => {
    let status: "ready" | "blocked" = "ready";
    mockCore(undefined, {
      check_gallery_rerun: () => rerunResponse(kite.name, status),
    });
    const { onRerun, setActive } = renderGallery();
    const tile = await screen.findByRole("button", {
      name: "a red paper kite",
    });
    fireEvent.click(tile);
    const rerun = screen.getByRole("button", {
      name: "Re-run with these settings",
    });
    await waitFor(() => expect(rerun).toBeEnabled());

    setActive(false);
    status = "blocked";
    setActive(true);

    await waitFor(() => expect(rerun).toBeDisabled());
    expect(
      await screen.findByRole("region", {
        name: "Why this image can't be re-run",
      }),
    ).toHaveTextContent("no model is available");
    expect(tile).toHaveAttribute("aria-pressed", "true");
    fireEvent.click(rerun);
    expect(onRerun).not.toHaveBeenCalled();
    expect(
      invokeMock.mock.calls.filter(
        ([command]) => command === "check_gallery_rerun",
      ),
    ).toHaveLength(2);
  });

  it("refreshes a selected image to an available replacement after model removal", async () => {
    let replaced = false;
    const replacement = { ...rerunRequest, modelId: "setup:replacement" };
    mockCore(undefined, {
      check_gallery_rerun: () =>
        replaced
          ? {
              apiVersion: "1.0",
              name: kite.name,
              status: "changed",
              differences: [
                {
                  code: "model_replaced",
                  blocking: false,
                  message:
                    "The saved model is missing; a replacement will be used.",
                },
              ],
              request: replacement,
            }
          : rerunResponse(kite.name),
    });
    const { onRerun, setActive } = renderGallery();
    fireEvent.click(
      await screen.findByRole("button", { name: "a red paper kite" }),
    );
    const rerun = screen.getByRole("button", {
      name: "Re-run with these settings",
    });
    await waitFor(() => expect(rerun).toBeEnabled());
    setActive(false);
    replaced = true;
    setActive(true);
    expect(await screen.findByText(/a replacement will be used/)).toBeVisible();
    expect(rerun).toBeEnabled();
    fireEvent.click(rerun);
    expect(onRerun).toHaveBeenCalledWith({
      ...replacement,
      imageName: kite.name,
    });
  });

  it("enables the selected image after its model is re-imported while Gallery is inactive", async () => {
    let status: "ready" | "blocked" = "blocked";
    mockCore(undefined, {
      check_gallery_rerun: () => rerunResponse(kite.name, status),
    });
    const { onRerun, setActive } = renderGallery();
    fireEvent.click(
      await screen.findByRole("button", { name: "a red paper kite" }),
    );
    await screen.findByRole("region", {
      name: "Why this image can't be re-run",
    });

    setActive(false);
    status = "ready";
    setActive(true);

    const rerun = screen.getByRole("button", {
      name: "Re-run with these settings",
    });
    await waitFor(() => expect(rerun).toBeEnabled());
    expect(
      screen.queryByRole("region", {
        name: "Why this image can't be re-run",
      }),
    ).not.toBeInTheDocument();
    fireEvent.click(rerun);
    expect(onRerun).toHaveBeenCalledWith({
      ...rerunRequest,
      imageName: kite.name,
    });
  });

  it("disables a previously ready re-run while its new check is pending", async () => {
    const pending = deferred<ReturnType<typeof rerunResponse>>();
    let checks = 0;
    mockCore(undefined, {
      check_gallery_rerun: () => {
        checks += 1;
        return checks === 1 ? rerunResponse(kite.name) : pending.promise;
      },
    });
    const { onRerun, setActive } = renderGallery();
    fireEvent.click(
      await screen.findByRole("button", { name: "a red paper kite" }),
    );
    const rerun = screen.getByRole("button", {
      name: "Re-run with these settings",
    });
    await waitFor(() => expect(rerun).toBeEnabled());

    setActive(false);
    expect(checks).toBe(1);
    setActive(true);

    expect(checks).toBe(2);
    expect(rerun).toBeDisabled();
    expect(
      screen.getByText("Checking whether this image can be made again…"),
    ).toBeVisible();
    fireEvent.click(rerun);
    expect(onRerun).not.toHaveBeenCalled();
    await act(async () => {
      pending.resolve(rerunResponse(kite.name, "blocked"));
      await pending.promise;
    });
    expect(
      await screen.findByRole("region", {
        name: "Why this image can't be re-run",
      }),
    ).toBeVisible();
  });

  it("ignores an older check that resolves after a newer gallery visit", async () => {
    const older = deferred<ReturnType<typeof rerunResponse>>();
    const newer = deferred<ReturnType<typeof rerunResponse>>();
    let checks = 0;
    mockCore(undefined, {
      check_gallery_rerun: () => {
        checks += 1;
        return checks === 1 ? older.promise : newer.promise;
      },
    });
    const { onRerun, setActive } = renderGallery();
    fireEvent.click(
      await screen.findByRole("button", { name: "a red paper kite" }),
    );
    await waitFor(() => expect(checks).toBe(1));
    setActive(false);
    setActive(true);
    expect(checks).toBe(2);

    await act(async () => {
      newer.resolve(rerunResponse(kite.name, "blocked"));
      await newer.promise;
    });
    expect(
      await screen.findByRole("region", {
        name: "Why this image can't be re-run",
      }),
    ).toBeVisible();
    await act(async () => {
      older.resolve(rerunResponse(kite.name, "ready"));
      await older.promise;
    });
    const rerun = screen.getByRole("button", {
      name: "Re-run with these settings",
    });
    expect(rerun).toBeDisabled();
    fireEvent.click(rerun);
    expect(onRerun).not.toHaveBeenCalled();
  });

  it("reports a failed refresh and recovers on the next visit", async () => {
    let checks = 0;
    mockCore(undefined, {
      check_gallery_rerun: () => {
        checks += 1;
        if (checks === 2) throw new Error("Could not check the saved model.");
        return rerunResponse(kite.name);
      },
    });
    const { setActive } = renderGallery();
    fireEvent.click(
      await screen.findByRole("button", { name: "a red paper kite" }),
    );
    const rerun = screen.getByRole("button", {
      name: "Re-run with these settings",
    });
    await waitFor(() => expect(rerun).toBeEnabled());

    setActive(false);
    setActive(true);
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Could not check the saved model.",
    );
    expect(rerun).toBeDisabled();

    setActive(false);
    setActive(true);
    await waitFor(() => expect(rerun).toBeEnabled());
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("preserves the selected image and deletion confirmation across visits", async () => {
    mockCore();
    const { setActive } = renderGallery();
    const tile = await screen.findByRole("button", {
      name: "a red paper kite",
    });
    fireEvent.click(tile);
    await waitFor(() =>
      expect(
        screen.getByRole("button", { name: "Re-run with these settings" }),
      ).toBeEnabled(),
    );
    fireEvent.click(screen.getByRole("button", { name: "Delete image" }));
    setActive(false);
    setActive(true);

    expect(tile).toHaveAttribute("aria-pressed", "true");
    expect(
      screen.getByRole("region", { name: "Confirm image deletion" }),
    ).toBeVisible();
    expect(invokeMock).not.toHaveBeenCalledWith(
      "delete_gallery_image",
      expect.anything(),
    );
  });

  it("shows images without recorded settings but offers no re-run", async () => {
    mockCore();
    renderGallery();
    fireEvent.click(
      await screen.findByRole("button", { name: /^Image saved / }),
    );
    expect(
      screen.getByText(/didn't record how this image was made/),
    ).toBeVisible();
    expect(
      screen.queryByRole("button", { name: "Re-run with these settings" }),
    ).not.toBeInTheDocument();
    expect(invokeMock).not.toHaveBeenCalledWith(
      "check_gallery_rerun",
      expect.anything(),
    );
  });

  it("deletes an image only after confirmation", async () => {
    mockCore();
    renderGallery();
    fireEvent.click(
      await screen.findByRole("button", { name: "a red paper kite" }),
    );
    fireEvent.click(screen.getByRole("button", { name: "Delete image" }));
    const confirmation = screen.getByRole("region", {
      name: "Confirm image deletion",
    });
    expect(
      within(confirmation).getByText(/0.5 MiB will be permanently deleted/),
    ).toBeVisible();
    fireEvent.click(
      within(confirmation).getByRole("button", { name: "Keep image" }),
    );
    expect(invokeMock).not.toHaveBeenCalledWith(
      "delete_gallery_image",
      expect.anything(),
    );

    fireEvent.click(screen.getByRole("button", { name: "Delete image" }));
    fireEvent.click(screen.getByRole("button", { name: "Confirm deletion" }));
    expect(await screen.findByText("Image deleted.")).toBeVisible();
    expect(
      within(screen.getByRole("region", { name: "Notifications" })).getByRole(
        "status",
      ),
    ).toHaveTextContent("Image deleted.");
    expect(invokeMock).toHaveBeenCalledWith("delete_gallery_image", {
      name: "gen-2-1.png",
      confirmed: true,
    });
    expect(
      screen.queryByRole("button", { name: "a red paper kite" }),
    ).not.toBeInTheDocument();
    expect(
      screen.getByRole("heading", { name: "Choose an image" }),
    ).toBeVisible();
  });

  it("keeps the image and reports a failed deletion", async () => {
    mockCore(undefined, {
      delete_gallery_image: () => {
        throw "This image is no longer on this device.";
      },
    });
    renderGallery();
    fireEvent.click(
      await screen.findByRole("button", { name: "a red paper kite" }),
    );
    fireEvent.click(screen.getByRole("button", { name: "Delete image" }));
    fireEvent.click(screen.getByRole("button", { name: "Confirm deletion" }));
    expect(
      await screen.findByText("This image is no longer on this device."),
    ).toBeVisible();
    expect(
      screen.getByRole("button", { name: "a red paper kite" }),
    ).toBeVisible();
  });

  it("shows the image in the system file manager", async () => {
    mockCore();
    renderGallery();
    fireEvent.click(
      await screen.findByRole("button", { name: "a red paper kite" }),
    );
    fireEvent.click(
      screen.getByRole("button", { name: /Show in (Finder|file manager)/ }),
    );
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("reveal_gallery_image", {
        name: "gen-2-1.png",
      }),
    );
  });

  it("recovers from a listing error and refreshes when an image is finished", async () => {
    let fail = true;
    let images = [lighthouse];
    mockCore(undefined, {
      list_gallery_images: () => {
        if (fail) throw "The gallery couldn't be read: permission denied";
        return { apiVersion: "1.0", images };
      },
    });
    renderGallery();
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "permission denied",
    );
    fail = false;
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(
      await screen.findByRole("button", { name: "a lighthouse at night" }),
    ).toBeVisible();

    images = [kite, lighthouse];
    await waitFor(() => expect(queueListeners.length).toBeGreaterThan(0));
    act(() => {
      for (const listener of queueListeners)
        listener({ payload: completedJob });
    });
    expect(
      await screen.findByRole("button", { name: "a red paper kite" }),
    ).toBeVisible();
  });
});
