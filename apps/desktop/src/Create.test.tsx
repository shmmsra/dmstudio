import {
  act,
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { readFileSync } from "node:fs";
import Create, { jobStatusLabel, setupLoras, switchedLoras } from "./Create";
import {
  isGenerationJob,
  type CivitaiExampleRerunPrefill,
  type CustomSetup,
  type GalleryRerunResponse,
  type GenerationJob,
} from "./core";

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

const sd15Options = {
  defaults: {
    width: 512,
    height: 512,
    steps: 20,
    cfgScale: 7,
    sampler: "euler_a",
    scheduler: "normal",
  },
  presets: [
    { label: "Square", width: 512, height: 512 },
    { label: "Portrait", width: 512, height: 768 },
    { label: "Landscape", width: 768, height: 512 },
  ],
  steps: { minimum: 1, maximum: 100 },
  cfgScale: { minimum: 1, maximum: 20 },
  width: { minimum: 256, maximum: 1024 },
  height: { minimum: 256, maximum: 1024 },
  dimensionMultiple: 64,
  samplers: ["euler_a", "euler", "heun", "dpmpp2m"],
  schedulers: ["normal", "karras", "exponential", "sgm_uniform", "flux"],
};

const setupModel = (readiness: string) => ({
  id: "setup:stable-diffusion-1-5",
  kind: "setup",
  displayName: "Stable Diffusion 1.5",
  architecture: "stable-diffusion-1.5",
  settings: { kind: "setup", id: "stable-diffusion-1-5", revision: 2 },
  settingsName: "Stable Diffusion 1.5",
  modelSha256: readiness === "ready" ? "a".repeat(64) : null,
  weightBytes: 4_265_146_304,
  readiness,
  message:
    readiness === "ready"
      ? null
      : "Download this setup's files in Models before creating images.",
  imageToImageSupport: { supported: true, reason: null },
  options: sd15Options,
});

const fileModel = {
  id: `file:${"b".repeat(64)}`,
  kind: "file",
  displayName: "realisticVision.safetensors",
  architecture: "stable-diffusion-1.5",
  settings: { kind: "family", id: "stable-diffusion-1-5", revision: 1 },
  settingsName: "Stable Diffusion 1.5",
  modelSha256: "b".repeat(64),
  weightBytes: 2_132_625_894,
  readiness: "ready",
  message: null,
  imageToImageSupport: {
    supported: false,
    reason: "Image-to-image is enabled only for supported model families.",
  },
  options: sd15Options,
};

const fluxModel = {
  id: "setup:flux-1-schnell",
  kind: "setup",
  displayName: "FLUX.1 schnell",
  architecture: "flux.1",
  settings: { kind: "setup", id: "flux-1-schnell", revision: 1 },
  settingsName: "FLUX.1 schnell",
  modelSha256: "d".repeat(64),
  weightBytes: 23_171_010_812,
  readiness: "ready",
  message: null,
  imageToImageSupport: {
    supported: false,
    reason: "Image-to-image is enabled only for supported model families.",
  },
  options: {
    defaults: {
      width: 1024,
      height: 1024,
      steps: 4,
      cfgScale: 1,
      sampler: "euler",
      scheduler: "normal",
    },
    presets: [{ label: "Square", width: 1024, height: 1024 }],
    steps: { minimum: 1, maximum: 8 },
    cfgScale: { minimum: 1, maximum: 1 },
    width: { minimum: 512, maximum: 1536 },
    height: { minimum: 512, maximum: 1536 },
    dimensionMultiple: 64,
    samplers: ["euler"],
    schedulers: ["normal"],
  },
};

function optionsResponse({
  runtime = true,
  readiness = "ready",
  files = [],
}: { runtime?: boolean; readiness?: string; files?: unknown[] } = {}) {
  return {
    apiVersion: "1.0",
    runtime: runtime
      ? { available: true, message: null, recovery: null }
      : {
          available: false,
          message: "The image engine isn't installed on this device yet.",
          recovery: "Build the local inference worker, then restart.",
        },
    models: [setupModel(readiness), ...files],
  };
}

function job(overrides: Partial<GenerationJob> = {}): GenerationJob {
  return {
    id: "gen-1",
    updateSequence: 0,
    spec: {
      settings: { kind: "setup", id: "stable-diffusion-1-5", revision: 2 },
      modelDisplayName: "Stable Diffusion 1.5",
      architecture: "stable-diffusion-1.5",
      modelSha256: "a".repeat(64),
      prompt: "a red paper kite",
      negativePrompt: "",
      width: 512,
      height: 512,
      steps: 20,
      cfgScale: 7,
      sampler: "euler_a",
      scheduler: "discrete",
      seed: 1234,
    },
    status: "queued",
    step: 0,
    totalSteps: 0,
    previewStep: null,
    cancelRequested: false,
    outputPath: null,
    failure: null,
    retryOf: null,
    ...overrides,
  };
}

const pngBytes = new Uint8Array([137, 80, 78, 71, 13, 10, 26, 10]);

function emit(payload: GenerationJob) {
  act(() => {
    for (const listener of queueListeners) listener({ payload });
  });
}

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason: unknown) => void;
  const promise = new Promise<T>((settle, fail) => {
    resolve = settle;
    reject = fail;
  });
  return { promise, resolve, reject };
}

function sequencedJob(
  updateSequence: number,
  overrides: Partial<GenerationJob> = {},
) {
  return { ...job(overrides), updateSequence };
}

function fitEstimate(
  { width, height }: { width: number; height: number },
  status = "likely_fits",
) {
  return {
    status,
    requiredBytes: 5 * 1024 ** 3,
    availableBytes: 32 * 1024 ** 3,
    systemSpillBytes: null,
    usesSystemMemory: false,
    width,
    height,
    notes: ["Estimate based on file sizes."],
  };
}

function mockCore(
  overrides: Record<string, (args: Record<string, unknown>) => unknown> = {},
  response: ReturnType<typeof optionsResponse> & {
    loras?: unknown[];
  } = optionsResponse(),
) {
  invokeMock.mockImplementation(async (command, args) => {
    const handler = overrides[command];
    if (handler) return handler((args ?? {}) as Record<string, unknown>);
    switch (command) {
      case "get_generation_options":
        return response;
      case "list_generation_jobs":
        return { apiVersion: "1.0", jobs: [] };
      case "enqueue_generation":
        return { apiVersion: "1.0", job: job() };
      case "get_generation_image":
      case "get_gallery_image":
      case "get_generation_source_image":
        return pngBytes.buffer;
      case "get_gallery_image_details":
        return {
          apiVersion: "1.0",
          image: {
            name: (args as { name: string }).name,
            width: 512,
            height: 512,
            sizeBytes: 123,
            modifiedUnixMs: 1,
            metadata: { state: "missing" },
          },
        };
      case "estimate_model_fit":
        return {
          apiVersion: "1.0",
          estimates: (
            args as { queries: { width: number; height: number }[] }
          ).queries.map((query) => fitEstimate(query)),
        };
      default:
        throw new Error(`unexpected command ${command}`);
    }
  });
}

function renderCreate(
  onOpenModels = vi.fn(),
  preferredModelId: string | null = null,
  examplePrefill:
    (CivitaiExampleRerunPrefill & { nonce: number }) | null = null,
) {
  render(
    <Create
      active
      onOpenModels={onOpenModels}
      preferredModelId={preferredModelId}
      examplePrefill={examplePrefill}
    />,
  );
  return onOpenModels;
}

function civitaiPrefill(): CivitaiExampleRerunPrefill & { nonce: number } {
  return {
    modelSha256: "a".repeat(64),
    modelName: "DreamShaper",
    versionName: "8",
    metadata: {
      prompt: "a red paper kite",
      negativePrompt: "blur",
      size: "640x512",
      steps: 24,
      cfgScale: 7.25,
      sampler: "Euler a Karras",
      scheduler: null,
      seed: 42,
      model: "DreamShaper",
      modelHash: null,
      version: "8",
      resources: [],
      warnings: [],
    },
    nonce: 1,
  };
}

function openAdvanced() {
  const summary = screen.getByText("Advanced");
  if (!summary.closest("details")!.open) fireEvent.click(summary);
}

async function chooseSourceImage() {
  const button = await screen.findByRole("button", {
    name: "Choose source image",
  });
  // Model options load asynchronously; the button stays disabled until then.
  await waitFor(() => expect(button).toBeEnabled());
  fireEvent.click(button);
}

function addLora(sha256: string) {
  openAdvanced();
  fireEvent.change(
    screen.getByRole("combobox", { name: "LoRA adapter to add" }),
    { target: { value: sha256 } },
  );
}

async function openNotes() {
  const summary = await screen.findByText(/^Notes \(/);
  if (!summary.closest("details")!.open) fireEvent.click(summary);
}

describe("Create", () => {
  const imageRerun = {
    nonce: 1,
    imageName: "saved.png",
    modelId: setupModel("ready").id,
    prompt: "a lighthouse at night",
    negativePrompt: "blurry",
    settings: {
      ...sd15Options.defaults,
      sampler: "euler_a" as const,
      scheduler: "normal" as const,
    },
    seed: 42,
    imageToImage: { sourceSha256: "f".repeat(64), strength: 0.65 },
  };
  const imageCheck = {
    apiVersion: "1.0",
    name: imageRerun.imageName,
    status: "ready",
    differences: [],
    request: imageRerun,
  };

  it("restores a reference-edit Gallery re-run and keeps a replacement chosen during rechecking", async () => {
    const check = deferred<unknown>();
    const edit = {
      ...setupModel("ready"),
      id: "setup:qwen-image-2-1-edit",
      architecture: "qwen-image-2-1",
      referenceImage: true,
      imageToImageSupport: { supported: false, reason: "Not available" },
    };
    const request = {
      ...imageRerun,
      modelId: edit.id,
      imageToImage: undefined,
      referenceImage: { sourceSha256: "f".repeat(64) },
    };
    const replacement = {
      sha256: "e".repeat(64),
      name: "replacement.png",
      width: 512,
      height: 512,
      sizeBytes: 123,
    };
    mockCore(
      {
        check_gallery_rerun: () => check.promise,
        get_generation_source_image: () => pngBytes.buffer,
        pick_generation_source_image: () => replacement,
      },
      optionsResponse({ readiness: "needs_files", files: [edit] }),
    );
    render(
      <Create
        active
        preferredModelId={null}
        onOpenModels={vi.fn()}
        rerun={request}
      />,
    );
    await screen.findByAltText("Source image for generation");
    fireEvent.click(
      screen.getByRole("button", { name: "Replace source image" }),
    );
    await screen.findByText(/replacement\.png/);
    await act(async () => {
      check.resolve({ ...imageCheck, request });
      await check.promise;
    });
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Generate" })).toBeEnabled(),
    );
    expect(screen.queryByLabelText(/Denoising strength/)).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Generate" }));
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith(
        "enqueue_generation",
        expect.objectContaining({
          input: expect.objectContaining({
            referenceImage: { sourceSha256: replacement.sha256 },
          }),
        }),
      ),
    );
  });

  it("renders the saved form and reference while the re-run check is pending, preserving edits", async () => {
    const check = deferred<unknown>();
    const source = deferred<unknown>();
    mockCore({
      check_gallery_rerun: () => check.promise,
      get_generation_source_image: () => source.promise,
    });
    render(
      <Create
        active
        preferredModelId={null}
        onOpenModels={vi.fn()}
        rerun={imageRerun}
      />,
    );
    expect(await screen.findByLabelText("Prompt")).toHaveValue(
      imageRerun.prompt,
    );
    expect(screen.getByLabelText("Negative prompt")).toHaveValue("blurry");
    expect(screen.getByLabelText("Seed")).toHaveValue("42");
    expect(screen.getByLabelText(/Denoising strength/)).toHaveValue("0.65");
    expect(screen.getByText("Loading source image…")).toBeVisible();
    expect(screen.getByRole("button", { name: "Generate" })).toBeDisabled();
    fireEvent.change(screen.getByLabelText("Prompt"), {
      target: { value: "my edited prompt" },
    });
    fireEvent.change(screen.getByLabelText("Seed"), {
      target: { value: "99" },
    });
    fireEvent.change(screen.getByLabelText(/Denoising strength/), {
      target: { value: "0.4" },
    });
    await act(async () => {
      source.resolve(pngBytes.buffer);
      await source.promise;
    });
    expect(screen.getByRole("button", { name: "Generate" })).toBeDisabled();
    await act(async () => {
      check.resolve(imageCheck);
      await check.promise;
    });
    expect(screen.getByLabelText("Prompt")).toHaveValue("my edited prompt");
    expect(screen.getByLabelText("Seed")).toHaveValue("99");
    expect(screen.getByLabelText(/Denoising strength/)).toHaveValue("0.4");
    expect(screen.getByRole("button", { name: "Generate" })).toBeEnabled();
  });

  it("keeps the saved image as the source when its re-run check returns the original source", async () => {
    const saved = {
      sha256: "a".repeat(64),
      name: "saved.png",
      width: 512,
      height: 512,
      sizeBytes: 2048,
    };
    mockCore({
      check_gallery_rerun: () => imageCheck,
      get_generation_source_image: () => pngBytes.buffer,
    });
    render(
      <Create
        active
        preferredModelId={null}
        onOpenModels={vi.fn()}
        rerun={{
          ...imageRerun,
          imageToImage: { sourceSha256: saved.sha256, strength: 0.65 },
          sourceImage: saved,
        }}
      />,
    );
    expect(await screen.findByLabelText("Prompt")).toHaveValue(
      imageRerun.prompt,
    );
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Generate" })).toBeEnabled(),
    );
    expect(screen.getByText("saved.png · 512 × 512")).toBeVisible();
    expect(screen.getByLabelText(/Denoising strength/)).toHaveValue("0.65");
    expect(invokeMock).toHaveBeenCalledWith("get_generation_source_image", {
      sha256: saved.sha256,
    });
    expect(invokeMock).not.toHaveBeenCalledWith("get_generation_source_image", {
      sha256: imageRerun.imageToImage.sourceSha256,
    });
  });

  it("keeps Generate disabled until the reference validates without hiding the form", async () => {
    const source = deferred<unknown>();
    mockCore({
      check_gallery_rerun: () => imageCheck,
      get_generation_source_image: () => source.promise,
    });
    render(
      <Create
        active
        preferredModelId={null}
        onOpenModels={vi.fn()}
        rerun={imageRerun}
      />,
    );
    expect(await screen.findByLabelText("Prompt")).toHaveValue(
      imageRerun.prompt,
    );
    expect(screen.getByText("Loading source image…")).toBeVisible();
    expect(screen.getByRole("button", { name: "Generate" })).toBeDisabled();
    await act(async () => {
      source.resolve(pngBytes.buffer);
      await source.promise;
    });
    expect(
      await screen.findByAltText("Source image for generation"),
    ).toBeVisible();
    expect(screen.getByRole("button", { name: "Generate" })).toBeEnabled();
    fireEvent.error(screen.getByAltText("Source image for generation"));
    expect(screen.getByRole("button", { name: "Generate" })).toBeDisabled();
    expect(screen.getByLabelText(/Denoising strength/)).toHaveValue("0.65");
  });

  it("preserves a different model, settings, and explicit source removal while checking", async () => {
    const check = deferred<unknown>();
    mockCore(
      {
        check_gallery_rerun: () => check.promise,
        release_generation_source_image: () => undefined,
      },
      optionsResponse({ files: [fileModel] }),
    );
    render(
      <Create
        active
        preferredModelId={null}
        onOpenModels={vi.fn()}
        rerun={imageRerun}
      />,
    );
    await screen.findByLabelText("Prompt");
    fireEvent.change(screen.getByLabelText("Model"), {
      target: { value: fileModel.id },
    });
    fireEvent.change(screen.getByLabelText("Steps"), {
      target: { value: "32" },
    });
    fireEvent.click(
      screen.getByRole("button", { name: "Remove source image" }),
    );
    expect(screen.getByRole("button", { name: "Generate" })).toBeDisabled();
    await act(async () => {
      check.resolve(imageCheck);
      await check.promise;
    });
    expect(screen.getByLabelText("Model")).toHaveValue(fileModel.id);
    expect(screen.getByLabelText("Steps")).toHaveValue(32);
    expect(screen.queryByLabelText(/Denoising strength/)).toBeNull();
    expect(screen.getByRole("button", { name: "Generate" })).toBeEnabled();
  });

  it("retains the form without a premature error while a replacement model is checked", async () => {
    const check = deferred<unknown>();
    mockCore(
      {
        check_gallery_rerun: () => check.promise,
      },
      optionsResponse({
        readiness: "needs_files",
        files: [
          {
            ...fluxModel,
            imageToImageSupport: { supported: true, reason: null },
          },
        ],
      }),
    );
    render(
      <Create
        active
        preferredModelId={null}
        onOpenModels={vi.fn()}
        rerun={imageRerun}
      />,
    );
    expect(await screen.findByLabelText("Prompt")).toHaveValue(
      imageRerun.prompt,
    );
    expect(screen.queryByText(/Models changed while this image/)).toBeNull();
    expect(
      screen.queryByText(/Saved settings could not be verified/),
    ).toBeNull();
    expect(screen.getByRole("button", { name: "Generate" })).toBeDisabled();
    await act(async () => {
      check.resolve({
        ...imageCheck,
        status: "changed",
        request: {
          ...imageRerun,
          modelId: fluxModel.id,
          negativePrompt: "",
          settings: {
            ...fluxModel.options.defaults,
            sampler: "euler",
            scheduler: "normal",
          },
        },
      });
      await check.promise;
    });
    expect(screen.getByLabelText("Model")).toHaveValue(fluxModel.id);
    expect(screen.getByLabelText("Steps")).toHaveValue(4);
    expect(screen.getByRole("button", { name: "Generate" })).toBeEnabled();
  });

  it("can replace a failed reference with the same restored PNG", async () => {
    let restored = false;
    mockCore({
      check_gallery_rerun: () => imageCheck,
      get_generation_source_image: () => {
        if (!restored)
          throw new Error("The retained source image is no longer available.");
        return pngBytes.buffer;
      },
      pick_generation_source_image: () => ({
        sha256: imageRerun.imageToImage.sourceSha256,
        name: "restored.png",
        width: 512,
        height: 512,
        sizeBytes: 123,
      }),
    });
    render(
      <Create
        active
        preferredModelId={null}
        onOpenModels={vi.fn()}
        rerun={imageRerun}
      />,
    );
    await screen.findByText(
      "The retained source image is no longer available.",
    );
    restored = true;
    fireEvent.click(
      screen.getByRole("button", { name: "Replace source image" }),
    );
    expect(
      await screen.findByAltText("Source image for generation"),
    ).toBeVisible();
    expect(screen.getByRole("button", { name: "Generate" })).toBeEnabled();
  });

  it("revalidates the same source for a new Gallery handoff", async () => {
    let missing = false;
    mockCore({
      check_gallery_rerun: () => imageCheck,
      get_generation_source_image: () => {
        if (missing)
          throw new Error("The retained source image is no longer available.");
        return pngBytes.buffer;
      },
    });
    const props = {
      active: true,
      preferredModelId: null,
      onOpenModels: vi.fn(),
    };
    const view = render(<Create {...props} rerun={imageRerun} />);
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Generate" })).toBeEnabled(),
    );
    missing = true;
    view.rerender(<Create {...props} rerun={{ ...imageRerun, nonce: 2 }} />);
    expect(
      await screen.findByText(
        "The retained source image is no longer available.",
      ),
    ).toBeVisible();
    expect(screen.getByLabelText(/Denoising strength/)).toHaveValue("0.65");
    expect(screen.getByRole("button", { name: "Generate" })).toBeDisabled();
  });

  it("keeps the form and edits on check failure and retry", async () => {
    let failed = true;
    mockCore({
      check_gallery_rerun: () => {
        if (failed) throw new Error("Saved metadata is busy.");
        return imageCheck;
      },
    });
    render(
      <Create
        active
        preferredModelId={null}
        onOpenModels={vi.fn()}
        rerun={imageRerun}
      />,
    );
    expect(await screen.findByText("Saved metadata is busy.")).toBeVisible();
    expect(screen.getByLabelText("Prompt")).toHaveValue(imageRerun.prompt);
    expect(screen.getByRole("button", { name: "Generate" })).toBeDisabled();
    fireEvent.change(screen.getByLabelText("Prompt"), {
      target: { value: "edited after failure" },
    });
    failed = false;
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Generate" })).toBeEnabled(),
    );
    expect(screen.getByLabelText("Prompt")).toHaveValue("edited after failure");
  });

  it("preserves combined re-run edits while the saved-image check completes", async () => {
    const adapter = {
      sha256: "c".repeat(64),
      displayName: "Style",
      family: "stable-diffusion-1.5",
      sizeBytes: 123,
      available: true,
    };
    const loras = [{ sha256: adapter.sha256, weight: 1 }];
    const request = {
      ...imageRerun,
      loras,
      loraRerun: {
        source: {
          kind: "gallery" as const,
          id: imageRerun.imageName,
          sha256: "d".repeat(64),
        },
        recordedLoras: loras,
      },
    };
    const check = deferred<unknown>();
    mockCore(
      { check_gallery_rerun: () => check.promise },
      {
        ...optionsResponse(),
        models: [{ ...setupModel("ready"), components: [] }],
        loras: [adapter],
      },
    );
    render(
      <Create
        active
        preferredModelId={null}
        onOpenModels={vi.fn()}
        rerun={request}
      />,
    );
    await screen.findByAltText("Source image for generation");
    const weight = await screen.findByLabelText("Weight for Style");
    fireEvent.change(weight, { target: { value: "0.5" } });
    expect(screen.getByRole("button", { name: "Generate" })).toBeDisabled();
    await act(async () => {
      check.resolve({ ...imageCheck, request });
      await check.promise;
    });
    expect(weight).toHaveValue(0.5);
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Generate" })).toBeEnabled(),
    );
    fireEvent.click(screen.getByRole("button", { name: "Generate" }));
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith(
        "enqueue_generation",
        expect.objectContaining({
          input: expect.objectContaining({
            imageToImage: imageRerun.imageToImage,
            loras: [{ sha256: adapter.sha256, weight: 0.5 }],
            loraRerun: expect.objectContaining({
              source: request.loraRerun.source,
              recordedLoras: loras,
              confirmation: expect.objectContaining({
                loras: [{ sha256: adapter.sha256, weight: 0.5 }],
              }),
            }),
          }),
        }),
      ),
    );
  });

  it("does not apply a failed old check to a new session", async () => {
    const check = deferred<unknown>();
    mockCore({
      check_gallery_rerun: () => check.promise,
      release_generation_source_image: () => undefined,
    });
    render(
      <Create
        active
        preferredModelId={null}
        onOpenModels={vi.fn()}
        rerun={imageRerun}
      />,
    );
    await screen.findByLabelText("Prompt");
    fireEvent.click(screen.getByRole("button", { name: "+ New Session" }));
    fireEvent.change(screen.getByLabelText("Prompt"), {
      target: { value: "a fresh request" },
    });
    await act(async () => {
      check.reject(new Error("Old metadata failed."));
      await check.promise.catch(() => undefined);
    });
    expect(screen.queryByText("Old metadata failed.")).toBeNull();
    expect(screen.getByLabelText("Prompt")).toHaveValue("a fresh request");
    expect(screen.getByRole("button", { name: "Generate" })).toBeEnabled();
  });

  it("keeps a missing reference and settings visible until explicitly removed", async () => {
    mockCore({
      check_gallery_rerun: () => imageCheck,
      get_generation_source_image: () => {
        throw new Error("The retained source image is no longer available.");
      },
      release_generation_source_image: () => undefined,
    });
    render(
      <Create
        active
        preferredModelId={null}
        onOpenModels={vi.fn()}
        rerun={imageRerun}
      />,
    );
    expect(
      await screen.findByText(
        "The retained source image is no longer available.",
      ),
    ).toBeVisible();
    expect(screen.getByLabelText("Prompt")).toHaveValue(imageRerun.prompt);
    expect(screen.getByLabelText(/Denoising strength/)).toHaveValue("0.65");
    expect(screen.getByRole("button", { name: "Generate" })).toBeDisabled();
    fireEvent.change(screen.getByLabelText("Prompt"), {
      target: { value: "changed prompt" },
    });
    expect(screen.getByRole("button", { name: "Generate" })).toBeDisabled();
    expect(invokeMock).not.toHaveBeenCalledWith(
      "enqueue_generation",
      expect.anything(),
    );
    fireEvent.click(
      screen.getByRole("button", { name: "Remove source image" }),
    );
    expect(screen.getByRole("button", { name: "Generate" })).toBeEnabled();
    fireEvent.click(screen.getByRole("button", { name: "Generate" }));
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("enqueue_generation", {
        input: {
          modelId: imageRerun.modelId,
          prompt: "changed prompt",
          negativePrompt: "blurry",
          settings: imageRerun.settings,
          seed: 42,
        },
      }),
    );
  });

  it("ignores a late reference response after the source is removed", async () => {
    const source = deferred<unknown>();
    mockCore({
      check_gallery_rerun: () => imageCheck,
      get_generation_source_image: () => source.promise,
      release_generation_source_image: () => undefined,
    });
    render(
      <Create
        active
        preferredModelId={null}
        onOpenModels={vi.fn()}
        rerun={imageRerun}
      />,
    );
    await screen.findByText("Loading source image…");
    await waitFor(() =>
      expect(
        screen.queryByText("Checking the saved image and available models…"),
      ).toBeNull(),
    );
    fireEvent.click(
      screen.getByRole("button", { name: "Remove source image" }),
    );
    await act(async () => {
      source.resolve(pngBytes.buffer);
      await source.promise;
    });
    expect(screen.queryByAltText("Source image for generation")).toBeNull();
    expect(screen.getByRole("button", { name: "Generate" })).toBeEnabled();
  });

  it("uses a selected opaque PNG and denoising strength when generating", async () => {
    const source = {
      sha256: "f".repeat(64),
      name: "source.png",
      width: 512,
      height: 512,
      sizeBytes: 123,
    };
    mockCore({
      pick_generation_source_image: () => source,
    });
    renderCreate();
    fireEvent.change(await screen.findByLabelText("Prompt"), {
      target: { value: "a red paper kite" },
    });
    await chooseSourceImage();
    expect(
      await screen.findByAltText(/source image for generation/i),
    ).toBeVisible();
    const remove = screen.getByRole("button", { name: "Remove source image" });
    expect(remove.querySelector("svg")).not.toBeNull();
    expect(remove).toHaveTextContent("");
    expect(remove.parentElement).toHaveClass("create-source-preview");
    expect(screen.getByText(/source\.png.*512 × 512/i)).toBeVisible();
    fireEvent.change(screen.getByLabelText(/Denoising strength/), {
      target: { value: "0.6" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Generate" }));
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith(
        "enqueue_generation",
        expect.objectContaining({
          input: expect.objectContaining({
            imageToImage: {
              sourceSha256: source.sha256,
              strength: 0.6,
            },
          }),
        }),
      ),
    );
  });

  it("requires a strengthless reference image for a reference-edit setup", async () => {
    const source = {
      sha256: "f".repeat(64),
      name: "source.png",
      width: 512,
      height: 512,
      sizeBytes: 123,
    };
    const edit = {
      ...setupModel("ready"),
      id: "setup:qwen-image-2-1-turbo-edit",
      architecture: "qwen-image-2-1",
      displayName: "Qwen-Image 2.1 Turbo Edit",
      referenceImage: true,
      imageToImageSupport: { supported: false, reason: "Not available" },
    };
    mockCore(
      { pick_generation_source_image: () => source },
      optionsResponse({
        readiness: "needs_files",
        files: [edit],
      }),
    );
    renderCreate();
    fireEvent.change(await screen.findByLabelText("Prompt"), {
      target: { value: "Change the kite to blue" },
    });
    expect(screen.getByRole("button", { name: "Generate" })).toBeDisabled();
    await chooseSourceImage();
    await screen.findByAltText(/source image for generation/i);
    expect(screen.queryByLabelText(/Denoising strength/)).toBeNull();
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Generate" })).toBeEnabled(),
    );
    fireEvent.click(screen.getByRole("button", { name: "Generate" }));
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith(
        "enqueue_generation",
        expect.objectContaining({
          input: expect.objectContaining({
            referenceImage: { sourceSha256: source.sha256 },
          }),
        }),
      ),
    );
    const call = invokeMock.mock.calls.find(
      ([command]) => command === "enqueue_generation",
    );
    expect((call?.[1] as { input: object }).input).not.toHaveProperty(
      "imageToImage",
    );
  });

  describe("inpainting", () => {
    const source = {
      sha256: "f".repeat(64),
      name: "source.png",
      width: 4,
      height: 4,
      sizeBytes: 123,
    };
    const mask = {
      maskSha256: "e".repeat(64),
      feather: 8,
      placement: "inside" as const,
    };
    const supported = {
      ...setupModel("ready"),
      components: [],
      inpaintingSupport: { supported: true, reason: null },
    };
    const sdxlInpainting = {
      ...supported,
      id: "setup:stable-diffusion-xl-inpainting",
      displayName: "SDXL Inpainting 0.1",
      architecture: "stable-diffusion-xl",
      settings: {
        kind: "setup",
        id: "stable-diffusion-xl-inpainting",
        revision: 1,
      },
      settingsName: "SDXL Inpainting 0.1",
      weightBytes: 6_938_069_944,
      imageToImageSupport: { supported: false, reason: "Requires a mask." },
      inpaintingOnly: true,
      options: {
        ...sd15Options,
        defaults: { ...sd15Options.defaults, width: 832, height: 1216 },
        width: { minimum: 512, maximum: 1536 },
        height: { minimum: 512, maximum: 1536 },
      },
    };
    let paintedPixel = 40;

    beforeEach(() => {
      paintedPixel = 40;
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
                pixels[paintedPixel] = state.fillStyle === "#fff" ? 255 : 0;
              }),
              drawImage: vi.fn(() => {
                pixels[paintedPixel] = 255;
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
            arrayBuffer: async () => pngBytes.buffer,
          } as Blob);
        },
      );
      vi.spyOn(HTMLCanvasElement.prototype, "toDataURL").mockReturnValue(
        "data:image/png;base64,overlay",
      );
    });

    afterEach(() => {
      vi.restoreAllMocks();
      vi.unstubAllGlobals();
    });

    function setup(
      overrides: Record<
        string,
        (args: Record<string, unknown>) => unknown
      > = {},
      models: unknown[] = [supported],
      loras: unknown[] = [],
    ) {
      mockCore(
        {
          pick_generation_source_image: () => source,
          get_generation_mask: () => pngBytes.buffer,
          save_generation_mask: () => ({
            sha256: mask.maskSha256,
            width: 4,
            height: 4,
            sizeBytes: pngBytes.length,
          }),
          release_generation_mask: () => null,
          release_generation_source_image: () => null,
          ...overrides,
        },
        { ...optionsResponse(), models, loras },
      );
    }

    async function chooseAndPaint() {
      await chooseSourceImage();
      await screen.findByAltText("Source image for generation");
      fireEvent.click(screen.getByRole("button", { name: "Paint a mask" }));
      const canvas = await screen.findByRole("application", {
        name: "Mask painting area",
      });
      await waitFor(() =>
        expect(screen.getByRole("button", { name: "Save mask" })).toBeEnabled(),
      );
      fireEvent.keyDown(canvas, { key: "Enter" });
      return canvas;
    }

    it("keeps a painted mask visible for removal when switching to reference editing", async () => {
      const edit = {
        ...supported,
        id: "setup:qwen-image-2-1-edit",
        architecture: "qwen-image-2-1",
        referenceImage: true,
        imageToImageSupport: { supported: false, reason: "Not available" },
        inpaintingSupport: { supported: false, reason: "Not available" },
      };
      setup({}, [supported, edit]);
      renderCreate();
      await chooseAndPaint();
      fireEvent.click(screen.getByRole("button", { name: "Save mask" }));
      await waitFor(() =>
        expect(
          screen.getByRole("button", { name: "Remove mask" }),
        ).toBeVisible(),
      );
      fireEvent.change(screen.getByLabelText("Model"), {
        target: { value: edit.id },
      });
      expect(screen.getByRole("button", { name: "Generate" })).toBeDisabled();
      expect(screen.getByRole("button", { name: "Remove mask" })).toBeVisible();
      fireEvent.click(screen.getByRole("button", { name: "Remove mask" }));
      await waitFor(() =>
        expect(screen.getByRole("button", { name: "Generate" })).toBeEnabled(),
      );
    });

    it("requires a saved mask for an inpainting-only checkpoint and submits its settings", async () => {
      const dedicated = {
        ...fileModel,
        inpaintingOnly: true,
        inpaintingSupport: {
          supported: true,
          reason: null,
          inpaintingOnly: true,
        },
      };
      setup({}, [dedicated]);
      renderCreate();
      fireEvent.change(await screen.findByLabelText("Prompt"), {
        target: { value: "replace the hat" },
      });

      expect(
        screen.getByText(/inpainting only/i, { selector: "option" }),
      ).toBeInTheDocument();
      expect(screen.getByRole("button", { name: "Generate" })).toBeDisabled();
      await chooseAndPaint();
      fireEvent.change(screen.getByLabelText(/Feather \(/), {
        target: { value: "12" },
      });
      fireEvent.change(screen.getByLabelText("Feather placement"), {
        target: { value: "across_boundary" },
      });
      expect(screen.getByLabelText("Masked content")).toHaveValue("original");
      fireEvent.change(screen.getByLabelText("Masked content"), {
        target: { value: "surroundings" },
      });
      expect(
        screen.getByText(/describe only the background in the prompt/i),
      ).toBeVisible();
      expect(screen.getByRole("button", { name: "Generate" })).toBeDisabled();
      fireEvent.click(screen.getByRole("button", { name: "Save mask" }));
      await waitFor(() =>
        expect(screen.getByRole("button", { name: "Generate" })).toBeEnabled(),
      );
      fireEvent.click(screen.getByRole("button", { name: "Generate" }));
      await waitFor(() =>
        expect(invokeMock).toHaveBeenCalledWith(
          "enqueue_generation",
          expect.objectContaining({
            input: expect.objectContaining({
              imageToImage: { sourceSha256: source.sha256, strength: 0.75 },
              inpainting: {
                ...mask,
                feather: 12,
                placement: "across_boundary",
                area: "around_mask",
                content: "surroundings",
              },
            }),
          }),
        ),
      );
      expect(screen.queryByLabelText("Width")).toBeNull();
      expect(
        screen.getByText(/the result keeps the source size/i),
      ).toBeVisible();
      expect(screen.queryByRole("dialog")).toBeNull();
      expect(screen.getByAltText("Saved mask preview")).toBeVisible();
      expect(
        screen.getByRole("button", { name: "Edit mask" }).parentElement,
      ).toBe(screen.getByRole("button", { name: "Remove mask" }).parentElement);
      fireEvent.click(screen.getByRole("button", { name: "Edit mask" }));
      const canvas = await screen.findByRole("application", {
        name: "Mask painting area",
      });
      fireEvent.keyDown(canvas, { key: "Enter" });
      expect(screen.getByRole("button", { name: "Generate" })).toBeDisabled();
    });

    it("uses the model size around a mask while retaining whole-image dimensions", async () => {
      setup({}, [supported, sdxlInpainting]);
      renderCreate();
      fireEvent.change(await screen.findByLabelText("Prompt"), {
        target: { value: "a black dress" },
      });
      fireEvent.change(screen.getByLabelText("Width"), {
        target: { value: "384" },
      });
      fireEvent.change(screen.getByLabelText("Height"), {
        target: { value: "448" },
      });
      await chooseAndPaint();
      fireEvent.click(screen.getByRole("button", { name: "Save mask" }));
      await waitFor(() =>
        expect(screen.getByRole("button", { name: "Generate" })).toBeEnabled(),
      );
      fireEvent.change(screen.getByLabelText("Model"), {
        target: { value: sdxlInpainting.id },
      });
      expect(screen.queryByLabelText("Width")).toBeNull();
      expect(screen.queryByLabelText("Height")).toBeNull();
      expect(screen.queryByText(/Update these settings/)).toBeNull();
      expect(screen.getByRole("button", { name: "Generate" })).toBeEnabled();

      fireEvent.click(screen.getByText("Advanced"));
      fireEvent.change(screen.getByLabelText("Steps"), {
        target: { value: "101" },
      });
      expect(
        screen.getByText(
          "Update these settings for SDXL Inpainting 0.1: Steps.",
        ),
      ).toBeVisible();
      expect(screen.getByRole("button", { name: "Generate" })).toBeDisabled();
      fireEvent.change(screen.getByLabelText("Steps"), {
        target: { value: "20" },
      });
      await waitFor(() =>
        expect(invokeMock).toHaveBeenCalledWith("estimate_model_fit", {
          queries: [
            {
              architecture: "stable-diffusion-xl",
              weightBytes: 6_938_069_944,
              width: 832,
              height: 1216,
            },
          ],
        }),
      );
      expect(
        screen.getByText(/around-mask dimensions vary with the painted area/i),
      ).toBeVisible();
      fireEvent.click(screen.getByRole("button", { name: "Generate" }));
      await waitFor(() =>
        expect(invokeMock).toHaveBeenCalledWith(
          "enqueue_generation",
          expect.objectContaining({
            input: expect.objectContaining({
              modelId: sdxlInpainting.id,
              settings: expect.objectContaining({
                width: 832,
                height: 1216,
                steps: 20,
              }),
              inpainting: expect.objectContaining({ area: "around_mask" }),
            }),
          }),
        ),
      );

      fireEvent.click(screen.getByRole("button", { name: "Edit mask" }));
      await screen.findByRole("application", { name: "Mask painting area" });
      await waitFor(() =>
        expect(
          screen.getByRole("button", { name: "Clear mask" }),
        ).toBeEnabled(),
      );
      fireEvent.click(screen.getByRole("radio", { name: "Whole image" }));
      fireEvent.click(screen.getByRole("button", { name: "Save mask" }));
      await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
      expect(screen.getByLabelText("Width")).toHaveValue(384);
      expect(screen.getByLabelText("Height")).toHaveValue(448);
      expect(
        screen.getByText(
          "Update these settings for SDXL Inpainting 0.1: Width, Height.",
        ),
      ).toBeVisible();
      expect(screen.getByRole("button", { name: "Generate" })).toBeDisabled();
      fireEvent.change(screen.getByLabelText("Width"), {
        target: { value: "512" },
      });
      fireEvent.change(screen.getByLabelText("Height"), {
        target: { value: "512" },
      });
      await waitFor(() =>
        expect(screen.getByRole("button", { name: "Generate" })).toBeEnabled(),
      );
    });

    it.each(["-64", "383.5"])(
      "does not send an invalid hidden width of %s to the worker",
      async (width) => {
        setup({}, [supported, sdxlInpainting]);
        renderCreate();
        fireEvent.change(await screen.findByLabelText("Prompt"), {
          target: { value: "a black dress" },
        });
        fireEvent.change(screen.getByLabelText("Width"), {
          target: { value: width },
        });
        await chooseAndPaint();
        fireEvent.click(screen.getByRole("button", { name: "Save mask" }));
        fireEvent.change(screen.getByLabelText("Model"), {
          target: { value: sdxlInpainting.id },
        });
        await waitFor(() =>
          expect(
            screen.getByRole("button", { name: "Generate" }),
          ).toBeEnabled(),
        );
        fireEvent.click(screen.getByRole("button", { name: "Generate" }));
        await waitFor(() =>
          expect(invokeMock).toHaveBeenCalledWith(
            "enqueue_generation",
            expect.objectContaining({
              input: expect.objectContaining({
                settings: expect.objectContaining({ width: 832, height: 1216 }),
              }),
            }),
          ),
        );
      },
    );

    it("revalidates saved masks for changed output dimensions and recovers without repainting", async () => {
      paintedPixel = 0;
      setup();
      renderCreate();
      fireEvent.change(await screen.findByLabelText("Prompt"), {
        target: { value: "yellow leaf" },
      });
      await chooseAndPaint();
      fireEvent.click(screen.getByRole("radio", { name: "Whole image" }));
      fireEvent.click(screen.getByRole("button", { name: "Save mask" }));
      await waitFor(() =>
        expect(screen.getByRole("button", { name: "Generate" })).toBeEnabled(),
      );
      fireEvent.change(screen.getByLabelText("Width"), {
        target: { value: "768" },
      });
      expect(screen.getByRole("button", { name: "Generate" })).toBeDisabled();
      await screen.findAllByText(/painted area is outside the output crop/i);
      fireEvent.click(screen.getByRole("button", { name: "Edit mask" }));
      await screen.findByRole("application", { name: "Mask painting area" });
      fireEvent.click(
        screen.getByRole("button", { name: "Close mask editor" }),
      );
      fireEvent.change(screen.getByLabelText("Width"), {
        target: { value: "512" },
      });
      await waitFor(() =>
        expect(screen.getByRole("button", { name: "Generate" })).toBeEnabled(),
      );
      expect(screen.getByAltText("Saved mask preview")).toBeVisible();
      expect(
        invokeMock.mock.calls.filter(
          ([name]) => name === "save_generation_mask",
        ),
      ).toHaveLength(1);
      fireEvent.change(screen.getByLabelText(/Denoising strength/), {
        target: { value: "0.2" },
      });
      fireEvent.click(
        screen.getByRole("button", { name: "About denoising strength" }),
      );
      expect(screen.getByText(/Low strength mainly preserves/)).toBeVisible();
    });

    it("rejects cropped-away drafts before retaining a mask", async () => {
      paintedPixel = 0;
      setup();
      renderCreate();
      await screen.findByLabelText("Prompt");
      fireEvent.change(await screen.findByLabelText("Width"), {
        target: { value: "768" },
      });
      await chooseAndPaint();
      fireEvent.click(screen.getByRole("radio", { name: "Whole image" }));
      expect(
        screen.getByRole("img", { name: /Output crop boundary/ }),
      ).toBeVisible();
      fireEvent.click(screen.getByRole("button", { name: "Save mask" }));
      await screen.findByText(/painted area is outside the output crop/i);
      expect(screen.getByRole("dialog")).toBeVisible();
      expect(
        invokeMock.mock.calls.filter(
          ([name]) => name === "save_generation_mask",
        ),
      ).toHaveLength(0);
    });

    it("labels masked intermediate previews as approximate without relabeling unmasked previews", async () => {
      const masked = job({
        status: "running",
        step: 1,
        totalSteps: 20,
        previewStep: 1,
        spec: {
          ...job().spec,
          imageToImage: { sourceSha256: source.sha256, strength: 0.65 },
          inpainting: mask,
        },
      });
      setup({
        list_generation_jobs: () => ({ apiVersion: "1.0", jobs: [masked] }),
      });
      renderCreate();
      await screen.findByText(/approximate masked preview/);
      emit({ ...masked, updateSequence: 1, spec: job().spec });
      await waitFor(() =>
        expect(screen.queryByText(/approximate masked preview/)).toBeNull(),
      );
      expect(
        screen.getByRole("region", { name: "Generation details" }),
      ).toHaveTextContent("Step 1 of 20 · preview");
    });

    it("allows compatible LoRAs with a mask, blocks unsupported models, and removes the mask when the source changes", async () => {
      const adapter = {
        sha256: "c".repeat(64),
        displayName: "Style",
        family: "stable-diffusion-1.5",
        sizeBytes: 123,
        available: true,
      };
      const replacement = {
        ...source,
        sha256: "a".repeat(64),
        name: "other.png",
      };
      let chosen = source;
      setup(
        { pick_generation_source_image: () => chosen },
        [supported, fileModel],
        [adapter],
      );
      renderCreate();
      fireEvent.change(await screen.findByLabelText("Prompt"), {
        target: { value: "replace the hat" },
      });
      await chooseAndPaint();
      fireEvent.click(screen.getByRole("button", { name: "Save mask" }));
      await waitFor(() =>
        expect(screen.getByRole("button", { name: "Generate" })).toBeEnabled(),
      );
      fireEvent.change(screen.getByLabelText("Model"), {
        target: { value: fileModel.id },
      });
      expect(screen.getByRole("button", { name: "Generate" })).toBeDisabled();
      fireEvent.change(screen.getByLabelText("Model"), {
        target: { value: supported.id },
      });
      addLora(adapter.sha256);
      expect(screen.getByRole("button", { name: "Generate" })).toBeEnabled();
      fireEvent.click(screen.getByRole("button", { name: "Generate" }));
      await waitFor(() =>
        expect(invokeMock).toHaveBeenCalledWith(
          "enqueue_generation",
          expect.objectContaining({
            input: expect.objectContaining({
              imageToImage: expect.objectContaining({
                sourceSha256: source.sha256,
              }),
              inpainting: expect.objectContaining({
                maskSha256: mask.maskSha256,
              }),
              loras: [{ sha256: adapter.sha256, weight: 1 }],
            }),
          }),
        ),
      );
      fireEvent.click(screen.getByRole("button", { name: "Remove Style" }));
      expect(screen.getByRole("button", { name: "Generate" })).toBeEnabled();
      chosen = replacement;
      fireEvent.click(
        screen.getByRole("button", { name: "Replace source image" }),
      );
      await screen.findByText(/other\.png/);
      expect(screen.queryByRole("region", { name: "Mask editor" })).toBeNull();
      await waitFor(() =>
        expect(invokeMock).toHaveBeenCalledWith("release_generation_mask", {
          sha256: mask.maskSha256,
        }),
      );
    });

    it.each(["default", "removed"])(
      "preserves a %s setup adapter selection with a mask",
      async (selection) => {
        const adapter = {
          sha256: "c".repeat(64),
          displayName: "Style",
          family: "stable-diffusion-1.5",
          sizeBytes: 123,
          available: true,
        };
        setup(
          {},
          [
            {
              ...supported,
              defaultLoras: [
                { sha256: adapter.sha256, displayName: "Style", weight: 0.75 },
              ],
            },
          ],
          [adapter],
        );
        renderCreate();
        fireEvent.change(await screen.findByLabelText("Prompt"), {
          target: { value: "replace the hat" },
        });
        await chooseAndPaint();
        fireEvent.click(screen.getByRole("button", { name: "Save mask" }));
        await waitFor(() =>
          expect(
            screen.getByRole("button", { name: "Generate" }),
          ).toBeEnabled(),
        );
        if (selection === "removed") {
          fireEvent.click(screen.getByRole("button", { name: "Remove Style" }));
        }
        fireEvent.click(screen.getByRole("button", { name: "Generate" }));
        await waitFor(() =>
          expect(invokeMock).toHaveBeenCalledWith(
            "enqueue_generation",
            expect.objectContaining({
              input: expect.objectContaining({
                imageToImage: expect.objectContaining({
                  sourceSha256: source.sha256,
                }),
                inpainting: expect.objectContaining({
                  maskSha256: mask.maskSha256,
                }),
                loras:
                  selection === "default"
                    ? [{ sha256: adapter.sha256, weight: 0.75 }]
                    : [],
              }),
            }),
          ),
        );
      },
    );

    it("keeps a mask and source when a missing recorded adapter is removed", async () => {
      const recorded = [{ sha256: "c".repeat(64), weight: 1 }];
      const request = {
        ...imageRerun,
        inpainting: mask,
        loras: recorded,
        loraRerun: {
          source: {
            kind: "gallery" as const,
            id: imageRerun.imageName,
            sha256: "d".repeat(64),
          },
          recordedLoras: recorded,
        },
      };
      setup({ check_gallery_rerun: () => ({ ...imageCheck, request }) });
      render(
        <Create
          active
          preferredModelId={null}
          onOpenModels={vi.fn()}
          rerun={request}
        />,
      );
      const remove = await screen.findByRole("button", {
        name: "Remove Missing adapter cccccccccccc",
      });
      expect(screen.getByRole("button", { name: "Generate" })).toBeDisabled();
      fireEvent.click(remove);
      await waitFor(() =>
        expect(screen.getByRole("button", { name: "Generate" })).toBeEnabled(),
      );
      fireEvent.click(screen.getByRole("button", { name: "Generate" }));
      await waitFor(() =>
        expect(invokeMock).toHaveBeenCalledWith(
          "enqueue_generation",
          expect.objectContaining({
            input: expect.objectContaining({
              imageToImage: imageRerun.imageToImage,
              inpainting: mask,
              loras: [],
              loraRerun: expect.objectContaining({
                recordedLoras: recorded,
                confirmation: expect.objectContaining({ loras: [] }),
              }),
            }),
          }),
        ),
      );
    });

    it("does not restore setup defaults over an explicitly empty masked rerun", async () => {
      const adapter = {
        sha256: "c".repeat(64),
        displayName: "Style",
        family: "stable-diffusion-1.5",
        sizeBytes: 123,
        available: true,
      };
      const request = {
        ...imageRerun,
        inpainting: mask,
        loras: [],
        loraRerun: {
          source: {
            kind: "gallery" as const,
            id: imageRerun.imageName,
            sha256: "d".repeat(64),
          },
          recordedLoras: [],
        },
      };
      setup(
        { check_gallery_rerun: () => ({ ...imageCheck, request }) },
        [
          {
            ...supported,
            defaultLoras: [
              { sha256: adapter.sha256, displayName: "Style", weight: 1 },
            ],
          },
        ],
        [adapter],
      );
      render(
        <Create
          active
          preferredModelId={null}
          onOpenModels={vi.fn()}
          rerun={request}
        />,
      );
      await waitFor(() =>
        expect(screen.getByRole("button", { name: "Generate" })).toBeEnabled(),
      );
      expect(screen.queryByRole("button", { name: "Remove Style" })).toBeNull();
      fireEvent.click(screen.getByRole("button", { name: "Generate" }));
      await waitFor(() =>
        expect(invokeMock).toHaveBeenCalledWith(
          "enqueue_generation",
          expect.objectContaining({
            input: expect.objectContaining({
              imageToImage: imageRerun.imageToImage,
              inpainting: mask,
              loras: [],
              loraRerun: expect.objectContaining({ recordedLoras: [] }),
            }),
          }),
        ),
      );
    });

    it("keeps a missing saved mask blocked instead of generating without it", async () => {
      const request = { ...imageRerun, inpainting: mask };
      setup({
        check_gallery_rerun: () => ({ ...imageCheck, request }),
        get_generation_mask: () => {
          throw new Error("The retained mask is missing or changed.");
        },
      });
      render(
        <Create
          active
          preferredModelId={null}
          onOpenModels={vi.fn()}
          rerun={request}
        />,
      );
      expect(
        (
          await screen.findAllByText("The retained mask is missing or changed.")
        )[0],
      ).toBeVisible();
      expect(screen.getByRole("button", { name: "Generate" })).toBeDisabled();
      expect(invokeMock).not.toHaveBeenCalledWith(
        "enqueue_generation",
        expect.anything(),
      );
    });

    it("restores a history mask and its feather settings without dropping the mask", async () => {
      const imageToImage = { sourceSha256: source.sha256, strength: 0.65 };
      const recorded = job({
        spec: { ...job().spec, imageToImage, inpainting: mask },
      });
      setup({
        list_generation_jobs: () => ({ apiVersion: "1.0", jobs: [recorded] }),
      });
      renderCreate();
      fireEvent.click(
        await screen.findByRole("button", {
          name: /a red paper kite.*Waiting/,
        }),
      );
      await waitFor(() =>
        expect(screen.getByRole("button", { name: "Generate" })).toBeEnabled(),
      );
      expect(screen.queryByRole("dialog")).toBeNull();
      expect(screen.getByAltText("Saved mask preview")).toBeVisible();
      fireEvent.click(screen.getByRole("button", { name: "Generate" }));
      await waitFor(() =>
        expect(invokeMock).toHaveBeenCalledWith(
          "enqueue_generation",
          expect.objectContaining({
            input: expect.objectContaining({ imageToImage, inpainting: mask }),
          }),
        ),
      );
    });

    it("preserves feather edits while a Gallery rerun check is pending", async () => {
      const request = { ...imageRerun, inpainting: mask };
      const check = deferred<unknown>();
      setup({ check_gallery_rerun: () => check.promise });
      render(
        <Create
          active
          preferredModelId={null}
          onOpenModels={vi.fn()}
          rerun={request}
        />,
      );
      fireEvent.click(await screen.findByRole("button", { name: "Edit mask" }));
      await screen.findByLabelText(/Feather \(/);
      await waitFor(() =>
        expect(screen.getByText("Mask saved.")).toBeVisible(),
      );
      fireEvent.change(screen.getByLabelText(/Feather \(/), {
        target: { value: "22" },
      });
      fireEvent.change(screen.getByLabelText("Feather placement"), {
        target: { value: "across_boundary" },
      });
      await act(async () => {
        check.resolve({ ...imageCheck, request });
        await check.promise;
      });
      expect(screen.getByLabelText(/Feather \(/)).toHaveValue("22");
      expect(screen.getByLabelText("Feather placement")).toHaveValue(
        "across_boundary",
      );
      expect(screen.getByRole("dialog", { name: "Edit mask" })).toBeVisible();
      fireEvent.click(screen.getByRole("button", { name: "Save mask" }));
      await waitFor(() =>
        expect(screen.getByRole("button", { name: "Generate" })).toBeEnabled(),
      );
      fireEvent.click(screen.getByRole("button", { name: "Generate" }));
      await waitFor(() =>
        expect(invokeMock).toHaveBeenCalledWith(
          "enqueue_generation",
          expect.objectContaining({
            input: expect.objectContaining({
              inpainting: {
                ...mask,
                feather: 22,
                placement: "across_boundary",
                area: "whole_image",
              },
            }),
          }),
        ),
      );
    });

    it("only substitutes an inpainting-supported model for an unfinished history job", async () => {
      const recorded = job({
        spec: {
          ...job().spec,
          modelSha256: "9".repeat(64),
          imageToImage: { sourceSha256: source.sha256, strength: 0.65 },
          inpainting: mask,
        },
      });
      setup(
        {
          list_generation_jobs: () => ({ apiVersion: "1.0", jobs: [recorded] }),
        },
        [fileModel, supported],
      );
      renderCreate();
      fireEvent.click(
        await screen.findByRole("button", {
          name: /a red paper kite.*Waiting/,
        }),
      );
      await waitFor(() =>
        expect(screen.getByLabelText("Model")).toHaveValue(supported.id),
      );
      await waitFor(() =>
        expect(screen.getByRole("button", { name: "Generate" })).toBeEnabled(),
      );
      expect(
        screen.getByText(/original model\/settings are unavailable/i),
      ).toBeInTheDocument();
    });

    it("discards new masks on Close and restores saved settings on Escape", async () => {
      setup();
      renderCreate();
      fireEvent.change(await screen.findByLabelText("Prompt"), {
        target: { value: "replace the hat" },
      });
      await chooseAndPaint();
      fireEvent.click(screen.getByRole("button", { name: "Close" }));
      expect(screen.queryByRole("dialog")).toBeNull();
      expect(screen.queryByRole("button", { name: "Remove mask" })).toBeNull();
      expect(screen.getByRole("button", { name: "Generate" })).toBeEnabled();
      fireEvent.click(screen.getByRole("button", { name: "Paint a mask" }));
      const canvas = await screen.findByRole("application", {
        name: "Mask painting area",
      });
      await waitFor(() =>
        expect(screen.getByRole("button", { name: "Save mask" })).toBeEnabled(),
      );
      fireEvent.keyDown(canvas, { key: "Enter" });
      fireEvent.click(screen.getByRole("button", { name: "Save mask" }));
      await screen.findByAltText("Saved mask preview");
      screen.getByRole("button", { name: "Edit mask" }).focus();
      fireEvent.click(screen.getByRole("button", { name: "Edit mask" }));
      await screen.findByRole("application", { name: "Mask painting area" });
      fireEvent.change(screen.getByLabelText(/Feather \(/), {
        target: { value: "22" },
      });
      fireEvent.keyDown(document, { key: "Escape" });
      expect(screen.queryByRole("dialog")).toBeNull();
      expect(screen.getByRole("button", { name: "Edit mask" })).toHaveFocus();
      expect(screen.getByRole("button", { name: "Generate" })).toBeEnabled();
      fireEvent.click(screen.getByRole("button", { name: "Generate" }));
      await waitFor(() =>
        expect(invokeMock).toHaveBeenCalledWith(
          "enqueue_generation",
          expect.objectContaining({
            input: expect.objectContaining({
              inpainting: { ...mask, area: "around_mask" },
            }),
          }),
        ),
      );
      fireEvent.click(screen.getByRole("button", { name: "Remove mask" }));
      expect(screen.queryByAltText("Saved mask preview")).toBeNull();
      expect(
        screen.getByRole("button", { name: "Paint a mask" }),
      ).toBeVisible();
    });

    it("releases a save completed after Close instead of silently committing it", async () => {
      const save = deferred<unknown>();
      setup({ save_generation_mask: () => save.promise });
      renderCreate();
      await screen.findByLabelText("Prompt");
      await chooseAndPaint();
      fireEvent.click(screen.getByRole("button", { name: "Save mask" }));
      await waitFor(() =>
        expect(screen.getByLabelText("Feather placement")).toBeDisabled(),
      );
      fireEvent.click(screen.getByRole("button", { name: "Close" }));
      await act(async () => {
        save.resolve({
          sha256: mask.maskSha256,
          width: 4,
          height: 4,
          sizeBytes: pngBytes.length,
        });
        await save.promise;
      });
      expect(screen.queryByRole("button", { name: "Remove mask" })).toBeNull();
      await waitFor(() =>
        expect(invokeMock).toHaveBeenCalledWith("release_generation_mask", {
          sha256: mask.maskSha256,
        }),
      );
    });
    it("releases a completed save after its source has been removed", async () => {
      const save = deferred<unknown>();
      setup({ save_generation_mask: () => save.promise });
      renderCreate();
      fireEvent.change(await screen.findByLabelText("Prompt"), {
        target: { value: "replace the hat" },
      });
      await chooseAndPaint();
      fireEvent.click(screen.getByRole("button", { name: "Save mask" }));
      await waitFor(() =>
        expect(screen.getByLabelText("Feather placement")).toBeDisabled(),
      );
      fireEvent.click(
        screen.getByRole("button", { name: "Remove source image" }),
      );
      await act(async () => {
        save.resolve({
          sha256: mask.maskSha256,
          width: 4,
          height: 4,
          sizeBytes: pngBytes.length,
        });
        await save.promise;
      });
      expect(screen.queryByRole("region", { name: "Mask editor" })).toBeNull();
      await waitFor(() =>
        expect(invokeMock).toHaveBeenCalledWith("release_generation_mask", {
          sha256: mask.maskSha256,
        }),
      );
    });
  });

  it.each(["reference.jpg", "reference.jpeg", "reference.bmp"])(
    "selects %s as a reference and uses its normalized identity",
    async (name) => {
      const source = {
        sha256: "f".repeat(64),
        name,
        width: 512,
        height: 512,
        sizeBytes: 20 * 1024 * 1024,
      };
      mockCore({ pick_generation_source_image: () => source });
      renderCreate();
      fireEvent.change(await screen.findByLabelText("Prompt"), {
        target: { value: "a red paper kite" },
      });
      await chooseSourceImage();
      expect(
        await screen.findByAltText("Source image for generation"),
      ).toBeVisible();
      expect(
        screen.getByText(new RegExp(name.replace(".", "\\."))),
      ).toBeVisible();
      fireEvent.click(screen.getByRole("button", { name: "Generate" }));
      await waitFor(() =>
        expect(invokeMock).toHaveBeenCalledWith(
          "enqueue_generation",
          expect.objectContaining({
            input: expect.objectContaining({
              imageToImage: { sourceSha256: source.sha256, strength: 0.75 },
            }),
          }),
        ),
      );
    },
  );

  it("generates with a source PNG and a setup's default LoRA", async () => {
    const adapter = {
      sha256: "e".repeat(64),
      displayName: "Stickers.safetensors",
      family: "stable-diffusion-1.5",
      sizeBytes: 123,
      available: true,
    };
    const source = {
      sha256: "f".repeat(64),
      name: "source.png",
      width: 512,
      height: 512,
      sizeBytes: 123,
    };
    mockCore(
      { pick_generation_source_image: () => source },
      {
        ...optionsResponse(),
        models: [
          {
            ...setupModel("ready"),
            components: [],
            defaultLoras: [
              { sha256: adapter.sha256, displayName: "Stickers", weight: 1 },
            ],
          },
        ],
        loras: [adapter],
      },
    );
    renderCreate();
    fireEvent.change(await screen.findByLabelText("Prompt"), {
      target: { value: "a fox" },
    });
    await chooseSourceImage();
    await screen.findByAltText("Source image for generation");
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Generate" })).toBeEnabled(),
    );
    fireEvent.click(screen.getByRole("button", { name: "Generate" }));
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith(
        "enqueue_generation",
        expect.objectContaining({
          input: expect.objectContaining({
            loras: [{ sha256: adapter.sha256, weight: 1 }],
            imageToImage: { sourceSha256: source.sha256, strength: 0.75 },
          }),
        }),
      ),
    );
  });

  it("keeps text-to-image available for unverified models", async () => {
    mockCore({}, optionsResponse({ files: [fileModel] }));
    renderCreate();
    fireEvent.change(await screen.findByLabelText("Prompt"), {
      target: { value: "a red paper kite" },
    });
    fireEvent.change(screen.getByLabelText("Model"), {
      target: { value: fileModel.id },
    });
    expect(
      screen.getByRole("button", { name: "Choose source image" }),
    ).toBeDisabled();
    expect(
      screen.getByText(/enabled only for supported model families/i),
    ).toBeVisible();
    expect(screen.getByRole("button", { name: "Generate" })).toBeEnabled();
  });

  it("replaces a selected source through an accessible image action", async () => {
    mockCore({
      check_gallery_rerun: () => imageCheck,
      pick_generation_source_image: () => null,
    });
    render(
      <Create
        active
        preferredModelId={null}
        onOpenModels={vi.fn()}
        rerun={imageRerun}
      />,
    );
    await screen.findByAltText("Source image for generation");
    expect(
      screen.queryByRole("button", { name: "Choose source image" }),
    ).toBeNull();
    expect(screen.queryByText("Saved PNG source")).toBeNull();
    const replace = screen.getByRole("button", {
      name: "Replace source image",
    });
    expect(replace).toBeEnabled();
    fireEvent.click(replace);
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("pick_generation_source_image"),
    );
    expect(screen.getByAltText("Source image for generation")).toBeVisible();
    expect(screen.getByRole("button", { name: "Generate" })).toBeEnabled();
  });

  it("keeps strength and inpainting guidance in accessible info overlays", async () => {
    mockCore();
    render(
      <Create
        active
        preferredModelId={null}
        onOpenModels={vi.fn()}
        rerun={imageRerun}
      />,
    );
    const strength = await screen.findByRole("button", {
      name: "About denoising strength",
    });
    expect(screen.queryByText(/For stronger replacements, try/)).toBeNull();
    fireEvent.click(strength);
    expect(
      screen.getByRole("region", { name: "Denoising strength guidance" }),
    ).toHaveTextContent(/approximate, blocky latent projections/);
    fireEvent.keyDown(strength, { key: "Escape" });
    expect(strength).toHaveAttribute("aria-expanded", "false");
    const inpainting = screen.getByRole("button", { name: "About inpainting" });
    fireEvent.focus(inpainting);
    expect(
      screen.getByRole("region", { name: "Inpainting guidance" }),
    ).toHaveTextContent("Paint a mask to edit only part of the source image.");
  });

  it("keeps source PNG guidance in an accessible info overlay", async () => {
    mockCore();
    renderCreate();
    const info = await screen.findByRole("button", {
      name: "About source images",
    });
    expect(screen.queryByText(/Start from an opaque PNG/)).toBeNull();
    fireEvent.mouseEnter(info.parentElement!);
    expect(
      screen.getByRole("region", { name: "Source image guidance" }),
    ).toHaveTextContent(
      /center-cropped and resized.*Transparent images are not supported/,
    );
    fireEvent.mouseLeave(info.parentElement!);
    expect(
      screen.queryByRole("region", { name: "Source image guidance" }),
    ).toBeNull();
    fireEvent.focus(info);
    expect(info).toHaveAttribute("aria-expanded", "true");
    fireEvent.keyDown(info, { key: "Escape" });
    expect(info).toHaveAttribute("aria-expanded", "false");
    fireEvent.click(info);
    expect(
      screen.getByRole("region", { name: "Source image guidance" }),
    ).toBeVisible();
  });

  it("describes the model family rather than the settings profile", async () => {
    mockCore({
      get_generation_options: () => ({
        ...optionsResponse(),
        models: [
          { ...setupModel("ready"), settingsName: "A recipe profile" },
          fluxModel,
        ],
      }),
    });
    renderCreate();
    expect(
      await screen.findByText("Model family: Stable Diffusion 1.5"),
    ).toBeVisible();
    expect(screen.queryByText(/Settings profile:/)).toBeNull();
    expect(screen.queryByText(/A recipe profile/)).toBeNull();
    fireEvent.change(screen.getByLabelText("Model"), {
      target: { value: fluxModel.id },
    });
    expect(screen.getByText("Model family: FLUX.1")).toBeVisible();
  });

  it("caps only the controls source preview and positions its removal overlay", () => {
    const style = document.createElement("style");
    style.textContent = readFileSync("src/styles.css", "utf8");
    const source = document.createElement("div");
    source.className = "create-source-preview";
    const frame = document.createElement("div");
    frame.className = "create-image-frame";
    const image = document.createElement("img");
    image.className = "create-image";
    frame.append(image);
    const remove = document.createElement("button");
    remove.className = "create-source-remove";
    const replace = document.createElement("button");
    replace.className = "create-source-replace";
    source.append(frame, remove, replace);
    const result = document.createElement("div");
    result.className = "create-result-preview";
    const resultFrame = frame.cloneNode(true) as HTMLDivElement;
    result.append(resultFrame);
    document.head.append(style);
    document.body.append(source, result);
    try {
      expect(getComputedStyle(image).maxHeight).toBe("200px");
      expect(getComputedStyle(image).objectFit).toBe("contain");
      expect(getComputedStyle(remove).position).toBe("absolute");
      expect(getComputedStyle(remove).top).toBe("6px");
      expect(getComputedStyle(remove).right).toBe("6px");
      expect(getComputedStyle(remove).opacity).toBe("0");
      expect(getComputedStyle(remove).pointerEvents).toBe("none");
      expect(getComputedStyle(replace).position).toBe("absolute");
      expect(getComputedStyle(replace).right).toBe("40px");
      expect(getComputedStyle(replace).opacity).toBe("0");
      expect(style.textContent).toContain(
        ".create-source-preview:focus-within .create-source-replace",
      );
      expect(style.textContent).toContain(
        ".create-source-preview:hover .create-source-remove",
      );
      expect(style.textContent).toContain(
        ".create-source-preview:focus-within .create-source-remove",
      );
      expect(
        getComputedStyle(resultFrame.querySelector("img")!).maxHeight,
      ).toBe("none");
    } finally {
      source.remove();
      result.remove();
      style.remove();
    }
  });

  it("sizes source guidance against the panel rather than its narrow legend", () => {
    const style = document.createElement("style");
    style.textContent = readFileSync("src/styles.css", "utf8");
    const panel = document.createElement("fieldset");
    panel.className = "create-image-to-image";
    const legend = document.createElement("legend");
    const overlay = document.createElement("span");
    overlay.className = "create-info-overlay";
    legend.append(overlay);
    panel.append(legend);
    document.head.append(style);
    document.body.append(panel);
    try {
      expect(getComputedStyle(panel).position).toBe("relative");
      expect(getComputedStyle(legend).position).toBe("static");
      expect(getComputedStyle(overlay).width).toBe("auto");
      expect(getComputedStyle(overlay).maxWidth).toBe("300px");
      expect(getComputedStyle(overlay).left).toBe("12px");
      expect(getComputedStyle(overlay).right).toBe("12px");
    } finally {
      panel.remove();
      style.remove();
    }
  });

  it("keeps optional LoRA controls inside the collapsed Advanced section", async () => {
    mockCore();
    renderCreate();
    await screen.findByText(/Model family:/);
    const advanced = screen.getByText("Advanced").closest("details")!;
    const adapters = screen
      .getByText(/LoRA adapters \(up to 8\)/)
      .closest("fieldset")!;
    expect(advanced).toContainElement(adapters);
    expect(advanced).not.toHaveAttribute("open");
    expect(adapters).not.toBeVisible();
    openAdvanced();
    expect(adapters).toBeVisible();
  });

  it("shows compact LoRA guidance on hover and keyboard focus with a Help action", async () => {
    mockCore();
    const onOpenLoraHelp = vi.fn();
    render(
      <Create
        active
        preferredModelId={null}
        onOpenModels={vi.fn()}
        onOpenLoraHelp={onOpenLoraHelp}
      />,
    );
    await screen.findByText("Advanced");
    openAdvanced();
    const info = await screen.findByRole("button", {
      name: "About LoRA adapters",
    });
    expect(
      screen.queryByRole("region", { name: "LoRA adapter guidance" }),
    ).toBeNull();
    fireEvent.mouseEnter(info.parentElement!);
    expect(
      screen.getByRole("region", { name: "LoRA adapter guidance" }),
    ).toHaveTextContent("default 1; 0 has no effect");
    fireEvent.mouseLeave(info.parentElement!);
    expect(
      screen.queryByRole("region", { name: "LoRA adapter guidance" }),
    ).toBeNull();
    fireEvent.focus(info);
    expect(info).toHaveAttribute("aria-expanded", "true");
    fireEvent.keyDown(info, { key: "Escape" });
    expect(info).toHaveAttribute("aria-expanded", "false");
    fireEvent.click(info);
    fireEvent.click(
      screen.getByRole("button", { name: "More about LoRAs in Help" }),
    );
    expect(onOpenLoraHelp).toHaveBeenCalledOnce();
  });

  it("uses the adapter layout independently of the system color scheme", () => {
    const style = document.createElement("style");
    const adapters = document.createElement("fieldset");
    const legend = document.createElement("legend");
    const adapter = document.createElement("div");
    style.textContent = readFileSync("src/styles.css", "utf8");
    adapters.className = "create-loras";
    adapter.className = "create-lora";
    adapters.append(legend, adapter);
    document.head.append(style);
    document.body.append(adapters);
    try {
      expect(getComputedStyle(adapters).display).toBe("grid");
      expect(getComputedStyle(adapters).padding).toBe("12px");
      expect(getComputedStyle(adapters).marginBottom).toBe("12px");
      expect(getComputedStyle(adapters).minWidth).toBe("0px");
      expect(getComputedStyle(adapters).overflowWrap).toBe("anywhere");
      expect(getComputedStyle(legend).width).toBe("fit-content");
      expect(getComputedStyle(legend).maxWidth).toBe("100%");
      expect(getComputedStyle(adapter).minWidth).toBe("0px");
    } finally {
      adapters.remove();
      style.remove();
    }
  });

  it("swaps a setup's default LoRAs in and out unless the user edited them", () => {
    const sticker = { sha256: "e".repeat(64), displayName: "s", weight: 1 };
    const stickers = { defaultLoras: [sticker] };
    const plain = { defaultLoras: [] };
    expect(setupLoras(stickers)).toEqual([
      { sha256: sticker.sha256, weight: 1 },
    ]);
    expect(setupLoras(plain)).toBeNull();
    expect(switchedLoras(null, plain, stickers)).toEqual([
      { sha256: sticker.sha256, weight: 1 },
    ]);
    expect(
      switchedLoras([{ sha256: sticker.sha256, weight: 1 }], stickers, plain),
    ).toBeNull();
    const edited = [{ sha256: sticker.sha256, weight: 0.4 }];
    expect(switchedLoras(edited, stickers, plain)).toBe(edited);
    const removed: typeof edited = [];
    expect(switchedLoras(removed, stickers, plain)).toBe(removed);
    expect(switchedLoras(removed, plain, stickers)).toBe(removed);
  });

  it("opens a setup's sample prompt with its default LoRA without generating", async () => {
    const adapter = {
      sha256: "e".repeat(64),
      displayName: "Stickers.safetensors",
      family: "stable-diffusion-1.5",
      sizeBytes: 123,
      available: true,
    };
    mockCore(
      {},
      {
        ...optionsResponse(),
        models: [
          {
            ...setupModel("ready"),
            components: [],
            defaultLoras: [
              { sha256: adapter.sha256, displayName: "Stickers", weight: 1 },
            ],
          },
        ],
        loras: [adapter],
      },
    );
    render(
      <Create
        active
        onOpenModels={vi.fn()}
        preferredModelId="setup:stable-diffusion-1-5"
        samplePrompt={{
          modelId: "setup:stable-diffusion-1-5",
          prompt: "Stickers, a fox",
          negativePrompt: "blurry",
          nonce: 1,
        }}
      />,
    );
    await waitFor(() => {
      expect(screen.getByLabelText("Prompt")).toHaveValue("Stickers, a fox");
      expect(screen.getByLabelText("Negative prompt")).toHaveValue("blurry");
      expect(
        screen.getByLabelText("Weight for Stickers.safetensors"),
      ).toBeVisible();
      expect(
        screen.getByLabelText("Weight for Stickers.safetensors"),
      ).toHaveValue(1);
      expect(screen.getByText("Advanced").closest("details")).toHaveAttribute(
        "open",
      );
    });
    expect(invokeMock).not.toHaveBeenCalledWith(
      "enqueue_generation",
      expect.anything(),
    );
  });

  it("opens Advanced for setup defaults and again when starting a new session", async () => {
    const adapter = {
      sha256: "e".repeat(64),
      displayName: "Stickers.safetensors",
      family: "stable-diffusion-1.5",
      sizeBytes: 123,
      available: true,
    };
    mockCore(
      {},
      {
        ...optionsResponse(),
        models: [
          {
            ...setupModel("ready"),
            components: [],
            defaultLoras: [
              { sha256: adapter.sha256, displayName: "Stickers", weight: 1 },
            ],
          },
        ],
        loras: [adapter],
      },
    );
    renderCreate();
    const summary = await screen.findByText("Advanced");
    const advanced = summary.closest("details")!;
    await waitFor(() => expect(advanced).toHaveAttribute("open"));
    expect(
      screen.getByLabelText("Weight for Stickers.safetensors"),
    ).toBeVisible();
    fireEvent.click(summary);
    fireEvent.change(screen.getByLabelText("Prompt"), {
      target: { value: "a fox" },
    });
    expect(advanced).not.toHaveAttribute("open");
    fireEvent.click(screen.getByRole("button", { name: "+ New Session" }));
    await waitFor(() => expect(advanced).toHaveAttribute("open"));
    expect(
      screen.getByLabelText("Weight for Stickers.safetensors"),
    ).toBeVisible();
  });

  it("opens Advanced when switching to a setup with a default LoRA", async () => {
    const adapter = {
      sha256: "e".repeat(64),
      displayName: "Stickers.safetensors",
      family: "stable-diffusion-1.5",
      sizeBytes: 123,
      available: true,
    };
    const stickers = {
      ...setupModel("ready"),
      id: "setup:stickers",
      displayName: "Stickers",
      components: [],
      defaultLoras: [
        { sha256: adapter.sha256, displayName: "Stickers", weight: 1 },
      ],
    };
    mockCore(
      {},
      {
        ...optionsResponse(),
        models: [{ ...setupModel("ready"), components: [] }, stickers],
        loras: [adapter],
      },
    );
    renderCreate();
    const model = await screen.findByLabelText("Model");
    const advanced = (await screen.findByText("Advanced")).closest("details")!;
    expect(advanced).not.toHaveAttribute("open");
    fireEvent.change(model, { target: { value: stickers.id } });
    await waitFor(() => expect(advanced).toHaveAttribute("open"));
    expect(
      screen.getByLabelText("Weight for Stickers.safetensors"),
    ).toBeVisible();
  });

  it("requires renewed confirmation when an unknown LoRA's weight changes", async () => {
    const adapter = {
      sha256: "c".repeat(64),
      displayName: "Uncertain style",
      family: null,
      sizeBytes: 123,
      available: true,
    };
    const response = {
      ...optionsResponse(),
      models: [{ ...setupModel("ready"), components: [] }],
      loras: [adapter],
    };
    mockCore({}, response);
    renderCreate();
    fireEvent.change(await screen.findByLabelText("Prompt"), {
      target: { value: "a kite" },
    });
    await screen.findByText("Advanced");
    addLora(adapter.sha256);
    const confirm = screen.getByRole("checkbox", {
      name: /confirm unknown LoRA compatibility/i,
    });
    const generate = screen.getByRole("button", { name: "Generate" });
    expect(generate).toBeDisabled();
    fireEvent.click(screen.getByText("Advanced"));
    expect(screen.getByText("Advanced").closest("details")).not.toHaveAttribute(
      "open",
    );
    fireEvent.click(
      screen.getByRole("button", { name: "Review LoRA settings in Advanced" }),
    );
    expect(screen.getByText("Advanced")).toHaveFocus();
    expect(confirm).toBeVisible();
    fireEvent.click(confirm);
    expect(generate).toBeEnabled();
    fireEvent.change(screen.getByLabelText("Weight for Uncertain style"), {
      target: { value: "0.5" },
    });
    expect(generate).toBeDisabled();
    fireEvent.click(confirm);
    fireEvent.click(generate);
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith(
        "enqueue_generation",
        expect.objectContaining({
          input: expect.objectContaining({
            loras: [{ sha256: adapter.sha256, weight: 0.5 }],
            loraConfirmation: {
              modelSha256: "a".repeat(64),
              components: [],
              loras: [{ sha256: adapter.sha256, weight: 0.5 }],
            },
          }),
        }),
      ),
    );
    expect(screen.getByText(/base model only/i)).toBeInTheDocument();
  });

  it("requires unknown LoRA confirmation when a source PNG is selected", async () => {
    const adapter = {
      sha256: "c".repeat(64),
      displayName: "Uncertain style",
      family: null,
      sizeBytes: 123,
      available: true,
    };
    const source = {
      sha256: "f".repeat(64),
      name: "source.png",
      width: 512,
      height: 512,
      sizeBytes: 123,
    };
    mockCore(
      { pick_generation_source_image: () => source },
      {
        ...optionsResponse(),
        models: [{ ...setupModel("ready"), components: [] }],
        loras: [adapter],
      },
    );
    renderCreate();
    fireEvent.change(await screen.findByLabelText("Prompt"), {
      target: { value: "a kite" },
    });
    await chooseSourceImage();
    await screen.findByAltText("Source image for generation");
    openAdvanced();
    addLora(adapter.sha256);
    const generate = screen.getByRole("button", { name: "Generate" });
    expect(generate).toBeDisabled();
    fireEvent.click(
      screen.getByRole("checkbox", {
        name: /confirm unknown LoRA compatibility/i,
      }),
    );
    expect(generate).toBeEnabled();
    fireEvent.click(generate);
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith(
        "enqueue_generation",
        expect.objectContaining({
          input: expect.objectContaining({
            imageToImage: { sourceSha256: source.sha256, strength: 0.75 },
            loras: [{ sha256: adapter.sha256, weight: 1 }],
            loraConfirmation: expect.objectContaining({
              loras: [{ sha256: adapter.sha256, weight: 1 }],
            }),
          }),
        }),
      ),
    );
  });

  it.each(["moss-image-base", "moss-image-sft"])(
    "requires confirmation before generating with an unknown LoRA on %s",
    async (recipeId) => {
      const adapter = {
        sha256: "b".repeat(64),
        displayName: "MOSS style",
        family: null,
        sizeBytes: 123,
        available: true,
      };
      const components = [
        { slot: "diffusion_model", sha256: "a".repeat(64) },
        { slot: "llm", sha256: "c".repeat(64) },
        { slot: "vae", sha256: "d".repeat(64) },
        { slot: "tokenizer", sha256: "e".repeat(64) },
      ];
      mockCore(
        {},
        {
          ...optionsResponse(),
          models: [
            {
              ...setupModel("ready"),
              id: `setup:${recipeId}`,
              architecture: "moss-image",
              components,
              settings: { kind: "setup", id: recipeId, revision: 2 },
            },
          ],
          loras: [adapter],
        },
      );
      renderCreate();
      fireEvent.change(await screen.findByLabelText("Prompt"), {
        target: { value: "an astronaut" },
      });
      openAdvanced();
      expect(
        screen.getByRole("combobox", { name: "LoRA adapter to add" }),
      ).toBeEnabled();
      addLora(adapter.sha256);
      const confirm = screen.getByRole("checkbox", {
        name: /confirm unknown LoRA compatibility/i,
      });
      const generate = screen.getByRole("button", { name: "Generate" });
      expect(generate).toBeDisabled();
      fireEvent.click(confirm);
      expect(generate).toBeEnabled();
      fireEvent.click(generate);
      await waitFor(() =>
        expect(invokeMock).toHaveBeenCalledWith(
          "enqueue_generation",
          expect.objectContaining({
            input: expect.objectContaining({
              loras: [{ sha256: adapter.sha256, weight: 1 }],
              loraConfirmation: expect.objectContaining({
                modelSha256: "a".repeat(64),
                components,
                loras: [{ sha256: adapter.sha256, weight: 1 }],
              }),
            }),
          }),
        ),
      );
    },
  );

  it("re-runs a MOSS LoRA image after confirming unknown compatibility", async () => {
    const adapter = {
      sha256: "b".repeat(64),
      displayName: "MOSS style",
      family: null,
      sizeBytes: 123,
      available: true,
    };
    const loras = [{ sha256: adapter.sha256, weight: 1 }];
    const request: NonNullable<GalleryRerunResponse["request"]> = {
      modelId: "setup:moss-image-sft",
      prompt: "an astronaut",
      negativePrompt: "",
      settings: {
        ...sd15Options.defaults,
        sampler: "euler_a",
        scheduler: "normal",
      },
      seed: 42,
      loras,
      loraRerun: {
        source: { kind: "gallery", id: "moss.png", sha256: "d".repeat(64) },
        recordedLoras: loras,
      },
    };
    mockCore(
      {
        check_gallery_rerun: () => ({
          apiVersion: "1.0",
          name: "moss.png",
          status: "ready",
          differences: [],
          request,
        }),
      },
      {
        ...optionsResponse(),
        models: [
          {
            ...setupModel("ready"),
            id: request.modelId,
            architecture: "moss-image",
            components: [],
          },
        ],
        loras: [adapter],
      },
    );
    render(
      <Create
        active
        preferredModelId={null}
        onOpenModels={vi.fn()}
        rerun={{ ...request, imageName: "moss.png", nonce: 1 }}
      />,
    );
    const confirm = await screen.findByRole("checkbox", {
      name: /confirm unknown LoRA compatibility/i,
    });
    const generate = screen.getByRole("button", { name: "Generate" });
    expect(generate).toBeDisabled();
    fireEvent.click(confirm);
    await waitFor(() => expect(generate).toBeEnabled());
    fireEvent.click(generate);
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith(
        "enqueue_generation",
        expect.objectContaining({
          input: expect.objectContaining({
            loras,
            loraConfirmation: expect.objectContaining({ loras }),
            loraRerun: expect.objectContaining({
              source: request.loraRerun?.source,
              recordedLoras: loras,
            }),
          }),
        }),
      ),
    );
  });

  it.each(["krea-2", "qwen-image", "qwen-image-2-1"])(
    "disables unverified LoRAs for %s",
    async (architecture) => {
      mockCore(
        {},
        {
          ...optionsResponse(),
          models: [
            {
              ...setupModel("ready"),
              architecture,
              components: [],
            },
          ],
          loras: [
            {
              sha256: "b".repeat(64),
              displayName: "Style",
              family: null,
              sizeBytes: 123,
              available: true,
            },
          ],
        },
      );
      renderCreate();
      await screen.findByText("Advanced");
      openAdvanced();
      expect(
        screen.getByText(
          /LoRA adapters are not yet supported for this model family/,
        ),
      ).toBeVisible();
      expect(
        screen.getByRole("combobox", { name: "LoRA adapter to add" }),
      ).toBeDisabled();
    },
  );

  it("adds LoRAs from a picker that hides added and greys unusable adapters", async () => {
    const adapters = Array.from({ length: 11 }, (_, index) => ({
      sha256: index.toString(16).repeat(64),
      displayName: `Style ${index}`,
      family: "stable-diffusion-1.5",
      sizeBytes: 123,
      available: true,
    }));
    const mismatch = {
      ...adapters[9],
      displayName: "XL style",
      family: "stable-diffusion-xl",
    };
    const missing = { ...adapters[10], displayName: "Gone", available: false };
    mockCore(
      {},
      {
        ...optionsResponse(),
        models: [{ ...setupModel("ready"), components: [] }],
        loras: [mismatch, missing, ...adapters.slice(0, 9)],
      },
    );
    renderCreate();
    await screen.findByText("Advanced");
    openAdvanced();
    const picker = await screen.findByRole("combobox", {
      name: "LoRA adapter to add",
    });
    await waitFor(() =>
      expect(
        (screen.getByRole("option", { name: "XL style" }) as HTMLOptionElement)
          .disabled,
      ).toBe(true),
    );
    expect(screen.queryByRole("button", { name: "Add" })).toBeNull();
    expect(picker).toBeEnabled();
    const option = (name: RegExp) =>
      screen.getByRole("option", { name }) as HTMLOptionElement;
    expect(option(/^XL style$/).disabled).toBe(true);
    expect(option(/^Gone$/).disabled).toBe(true);
    const labels = Array.from(
      (picker as HTMLSelectElement).options,
      (entry) => entry.text,
    );
    expect(labels.indexOf("Style 0")).toBeLessThan(labels.indexOf("XL style"));
    fireEvent.change(picker, { target: { value: mismatch.sha256 } });
    expect(screen.getByText("0 / 8")).toBeInTheDocument();
    fireEvent.change(picker, { target: { value: missing.sha256 } });
    expect(screen.getByText("0 / 8")).toBeInTheDocument();

    addLora(adapters[0].sha256);
    expect(screen.queryByRole("option", { name: "Style 0" })).toBeNull();
    expect(screen.getByLabelText("Weight for Style 0")).toHaveValue(1);
    expect(screen.getByText("1 / 8")).toBeInTheDocument();
    expect(picker).toHaveValue("");
    addLora(adapters[0].sha256);
    expect(screen.getByText("1 / 8")).toBeInTheDocument();
    for (const adapter of adapters.slice(1, 8)) addLora(adapter.sha256);
    expect(screen.getByText("8 / 8")).toBeInTheDocument();
    expect(picker).toBeDisabled();
    addLora(adapters[8].sha256);
    expect(screen.getByText("8 / 8")).toBeInTheDocument();
    expect(screen.queryByLabelText("Weight for Style 8")).toBeNull();

    fireEvent.click(screen.getByRole("button", { name: "Remove Style 3" }));
    expect(screen.getByRole("option", { name: "Style 3" })).toBeInTheDocument();
    expect(screen.getByText("7 / 8")).toBeInTheDocument();
    expect(picker).toBeEnabled();
    addLora(adapters[3].sha256);
    expect(screen.getByLabelText("Weight for Style 3")).toHaveValue(1);
    expect(screen.getByText("8 / 8")).toBeInTheDocument();
  });

  it("omits adapter metadata when a normal selection is fully deselected", async () => {
    const adapter = {
      sha256: "c".repeat(64),
      displayName: "Style",
      family: "stable-diffusion-1.5",
      sizeBytes: 123,
      available: true,
    };
    mockCore(
      {},
      {
        ...optionsResponse(),
        models: [{ ...setupModel("ready"), components: [] }],
        loras: [adapter],
      },
    );
    renderCreate();
    await screen.findByText("Advanced");
    openAdvanced();
    await screen.findByRole("combobox", { name: "LoRA adapter to add" });
    addLora(adapter.sha256);
    fireEvent.click(screen.getByRole("button", { name: "Remove Style" }));
    fireEvent.change(screen.getByLabelText("Prompt"), {
      target: { value: "kite" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Generate" }));
    await waitFor(() => {
      const call = invokeMock.mock.calls.find(
        ([command]) => command === "enqueue_generation",
      );
      expect(call).toBeDefined();
      expect((call![1] as { input: object }).input).not.toHaveProperty("loras");
    });
  });

  it.each(["missing", "mismatch"])(
    "disables a %s recorded LoRA but allows confirmed removal",
    async (state) => {
      const recorded = [{ sha256: "c".repeat(64), weight: 1 }];
      const request: NonNullable<GalleryRerunResponse["request"]> = {
        modelId: "setup:stable-diffusion-1-5",
        prompt: "a kite",
        negativePrompt: "",
        settings: {
          ...sd15Options.defaults,
          sampler: "euler_a",
          scheduler: "normal",
        },
        seed: 42,
        loras: recorded,
        loraRerun: {
          source: {
            kind: "gallery" as const,
            id: "source.png",
            sha256: "d".repeat(64),
          },
          recordedLoras: recorded,
        },
      };
      mockCore(
        {
          check_gallery_rerun: () => ({
            apiVersion: "1.0",
            name: "source.png",
            status: "changed",
            differences: [],
            request,
          }),
        },
        {
          ...optionsResponse(),
          models: [{ ...setupModel("ready"), components: [] }],
          loras:
            state === "missing"
              ? []
              : [
                  {
                    sha256: recorded[0].sha256,
                    displayName: "A very long XL adapter name.safetensors",
                    family: "stable-diffusion-xl",
                    sizeBytes: 123,
                    available: true,
                  },
                ],
        },
      );
      render(
        <Create
          active
          preferredModelId={null}
          onOpenModels={vi.fn()}
          rerun={{ ...request, imageName: "source.png", nonce: 1 }}
        />,
      );
      const displayName =
        state === "missing"
          ? "Missing adapter cccccccccccc"
          : "A very long XL adapter name.safetensors";
      const missing = await screen.findByRole("button", {
        name: `Remove ${displayName}`,
      });
      expect(screen.getByText("Advanced").closest("details")).toHaveAttribute(
        "open",
      );
      expect(missing).toBeEnabled();
      const warning = await screen.findByText(
        state === "missing"
          ? "(missing or changed)"
          : "(different model family)",
      );
      expect(warning).toHaveClass("create-lora-status");
      expect(screen.getByLabelText(`Weight for ${displayName}`)).toBeDisabled();
      expect(screen.getByText(displayName)).toHaveAttribute(
        "title",
        displayName,
      );
      expect(screen.getByText(displayName)).toHaveClass("create-lora-disabled");
      const generate = screen.getByRole("button", { name: "Generate" });
      expect(generate).toBeDisabled();
      fireEvent.click(missing);
      expect(
        screen.queryByRole("checkbox", {
          name: /confirm changes to recorded LoRAs/i,
        }),
      ).not.toBeInTheDocument();
      await waitFor(() => expect(generate).toBeEnabled());
      fireEvent.click(generate);
      await waitFor(() =>
        expect(invokeMock).toHaveBeenCalledWith(
          "enqueue_generation",
          expect.objectContaining({
            input: expect.objectContaining({
              loras: [],
              loraRerun: expect.objectContaining({
                source: {
                  kind: "gallery",
                  id: "source.png",
                  sha256: "d".repeat(64),
                },
                recordedLoras: recorded,
                confirmation: expect.objectContaining({ loras: [] }),
              }),
            }),
          }),
        ),
      );
    },
  );

  it("keeps the reference when a missing recorded LoRA is explicitly removed", async () => {
    const loras = [{ sha256: "c".repeat(64), weight: 1 }];
    const imageToImage = { sourceSha256: "f".repeat(64), strength: 0.65 };
    const request = {
      ...imageRerun,
      loras,
      imageToImage,
      loraRerun: {
        source: {
          kind: "gallery" as const,
          id: imageRerun.imageName,
          sha256: "d".repeat(64),
        },
        recordedLoras: loras,
      },
    };
    mockCore(
      { check_gallery_rerun: () => ({ ...imageCheck, request }) },
      {
        ...optionsResponse(),
        models: [{ ...setupModel("ready"), components: [] }],
        loras: [],
      },
    );
    render(
      <Create
        active
        preferredModelId={null}
        onOpenModels={vi.fn()}
        rerun={request}
      />,
    );
    const remove = await screen.findByRole("button", {
      name: "Remove Missing adapter cccccccccccc",
    });
    await screen.findByAltText("Source image for generation");
    expect(screen.getByRole("button", { name: "Generate" })).toBeDisabled();
    fireEvent.click(remove);
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Generate" })).toBeEnabled(),
    );
    fireEvent.click(screen.getByRole("button", { name: "Generate" }));
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith(
        "enqueue_generation",
        expect.objectContaining({
          input: expect.objectContaining({
            imageToImage,
            loras: [],
            loraRerun: expect.objectContaining({
              recordedLoras: loras,
              confirmation: expect.objectContaining({ loras: [] }),
            }),
          }),
        }),
      ),
    );
  });

  it("keeps a recorded LoRA when a missing reference is explicitly removed", async () => {
    const adapter = {
      sha256: "c".repeat(64),
      displayName: "Style",
      family: "stable-diffusion-1.5",
      sizeBytes: 123,
      available: true,
    };
    const loras = [{ sha256: adapter.sha256, weight: 1 }];
    const request = {
      ...imageRerun,
      loras,
      loraRerun: {
        source: {
          kind: "gallery" as const,
          id: imageRerun.imageName,
          sha256: "d".repeat(64),
        },
        recordedLoras: loras,
      },
    };
    mockCore(
      {
        check_gallery_rerun: () => ({ ...imageCheck, request }),
        get_generation_source_image: () => {
          throw new Error("The retained source image is no longer available.");
        },
        release_generation_source_image: () => undefined,
      },
      {
        ...optionsResponse(),
        models: [{ ...setupModel("ready"), components: [] }],
        loras: [adapter],
      },
    );
    render(
      <Create
        active
        preferredModelId={null}
        onOpenModels={vi.fn()}
        rerun={request}
      />,
    );
    await screen.findByText(
      "The retained source image is no longer available.",
    );
    expect(screen.getByLabelText("Weight for Style")).toHaveValue(1);
    const generate = screen.getByRole("button", { name: "Generate" });
    expect(generate).toBeDisabled();
    fireEvent.click(
      screen.getByRole("button", { name: "Remove source image" }),
    );
    await waitFor(() => expect(generate).toBeEnabled());
    fireEvent.click(generate);
    await waitFor(() => {
      const call = invokeMock.mock.calls.find(
        ([command]) => command === "enqueue_generation",
      );
      expect(call).toBeDefined();
      const input = (call![1] as { input: Record<string, unknown> }).input;
      expect(input).not.toHaveProperty("imageToImage");
      expect(input).toMatchObject({
        loras,
        loraRerun: { recordedLoras: loras },
      });
    });
  });

  it("synchronizes three size presets with custom dimension inputs and rejects invalid sizes", async () => {
    mockCore();
    renderCreate();
    const width = await screen.findByLabelText("Width");
    const height = screen.getByLabelText("Height");
    expect(screen.getAllByRole("radio")).toHaveLength(3);
    const sizeGroup = screen.getByRole("group", { name: "Size" });
    const presetGrid = sizeGroup.querySelector(":scope > .create-presets-grid");
    expect(presetGrid).not.toBeNull();
    for (const radio of screen.getAllByRole("radio")) {
      expect(presetGrid).toContainElement(radio);
    }
    fireEvent.click(screen.getByRole("radio", { name: /Portrait/ }));
    expect(width).toHaveValue(512);
    expect(height).toHaveValue(768);
    fireEvent.change(width, { target: { value: "640" } });
    expect(
      screen
        .getAllByRole("radio")
        .every((radio) => !(radio as HTMLInputElement).checked),
    ).toBe(true);
    fireEvent.change(height, { target: { value: "960" } });
    fireEvent.click(screen.getByRole("button", { name: "Generate" }));
    expect(screen.getByRole("alert")).toHaveTextContent("Describe the image");
    fireEvent.change(screen.getByLabelText("Prompt"), {
      target: { value: "a landscape" },
    });
    fireEvent.change(width, { target: { value: "641" } });
    expect(width).toBeInvalid();
    fireEvent.click(screen.getByRole("button", { name: "Generate" }));
    expect(invokeMock).not.toHaveBeenCalledWith(
      "enqueue_generation",
      expect.anything(),
    );
    fireEvent.change(width, { target: { value: "640" } });
    fireEvent.click(screen.getByRole("button", { name: "Generate" }));
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("enqueue_generation", {
        input: expect.objectContaining({
          settings: expect.objectContaining({ width: 640, height: 960 }),
        }),
      }),
    );
    fireEvent.click(screen.getByRole("radio", { name: /Square/ }));
    expect(width).toHaveValue(512);
    expect(height).toHaveValue(512);
  });

  it("starts preparation notes collapsed while keeping a short source status visible", async () => {
    mockCore();
    renderCreate(vi.fn(), null, {
      ...civitaiPrefill(),
      modelSha256: "f".repeat(64),
    });
    const notes = await screen.findByText(/^Notes \(/);
    const details = notes.closest("details")!;
    expect(details).not.toHaveAttribute("open");
    expect(screen.getByText(/Using Stable Diffusion/)).not.toBeVisible();
    expect(screen.getByText(/Remote CivitAI example prepared/)).toBeVisible();
    fireEvent.click(notes);
    expect(screen.getByText(/Using Stable Diffusion/)).toBeVisible();
  });

  it("separates history and preview from the controls scroll area and Generate footer", async () => {
    mockCore();
    renderCreate();
    const form = await screen.findByRole("form", { name: "Image settings" });
    const footer = form.querySelector(".create-controls-footer")!;
    expect(footer).toContainElement(
      screen.getByRole("button", { name: "Generate" }),
    );
    expect(form.querySelector(".create-controls-scroll")).toContainElement(
      screen.getByLabelText("Prompt"),
    );
    expect(
      screen.getByRole("region", { name: "Generation queue" }).parentElement,
    ).toBe(form.parentElement);
    expect(screen.getByRole("region", { name: "Result" }).parentElement).toBe(
      form.parentElement,
    );
    const queue = screen.getByRole("region", { name: "Generation queue" });
    const newSession = screen.getByRole("button", { name: "+ New Session" });
    expect(queue.querySelector(".create-queue-header")).toContainElement(
      newSession,
    );
    expect(queue.querySelector(".create-queue-scroll")).not.toContainElement(
      newSession,
    );
  });

  it("starts a default session without losing history or restoring a consumed example", async () => {
    mockCore(
      {
        list_generation_jobs: () => ({
          apiVersion: "1.0",
          jobs: [job({ status: "running", step: 5, totalSteps: 20 })],
        }),
      },
      optionsResponse({ files: [fileModel] }),
    );
    const source = { ...civitaiPrefill(), modelSha256: "b".repeat(64) };
    const props = {
      active: true,
      preferredModelId: fileModel.id,
      examplePrefill: source,
      onOpenModels: vi.fn(),
    };
    const { rerender } = render(<Create {...props} />);
    await waitFor(() =>
      expect(screen.getByLabelText("Model")).toHaveValue(fileModel.id),
    );
    await openNotes();
    fireEvent.click(screen.getByRole("button", { name: "+ New Session" }));
    expect(screen.getByLabelText("Model")).toHaveValue(setupModel("ready").id);
    expect(screen.getByLabelText("Prompt")).toHaveValue("");
    expect(screen.getByLabelText("Negative prompt")).toHaveValue("");
    expect(screen.getByLabelText("Width")).toHaveValue(512);
    expect(screen.getByLabelText("Height")).toHaveValue(512);
    expect(screen.getByLabelText("Steps")).toHaveValue(20);
    expect(screen.getByLabelText("Guidance (CFG)")).toHaveValue(7);
    expect(screen.getByLabelText("Random seed")).toBeChecked();
    expect(screen.getByText("Advanced").closest("details")).not.toHaveAttribute(
      "open",
    );
    expect(screen.queryByText(/^Notes \(/)).not.toBeInTheDocument();
    const result = screen.getByRole("region", { name: "Result" });
    expect(
      within(result).getByText("Every image starts with an idea"),
    ).toBeVisible();
    emit(sequencedJob(1, { status: "running", step: 6, totalSteps: 20 }));
    expect(within(result).queryByText("Step 6 of 20")).not.toBeInTheDocument();
    const history = screen.getByRole("region", { name: "Generation queue" });
    const previous = within(history).getByRole("button", {
      name: /a red paper kite.*Step 6 of 20/,
    });
    expect(previous).toHaveAttribute("aria-pressed", "false");
    rerender(<Create {...props} active={false} />);
    rerender(<Create {...props} />);
    await waitFor(() =>
      expect(
        invokeMock.mock.calls.filter(
          ([name]) => name === "get_generation_options",
        ),
      ).toHaveLength(2),
    );
    expect(screen.getByLabelText("Prompt")).toHaveValue("");
    expect(screen.getByLabelText("Model")).toHaveValue(setupModel("ready").id);
    fireEvent.click(previous);
    expect(within(result).getByText("Step 6 of 20")).toBeVisible();
    expect(invokeMock).not.toHaveBeenCalledWith(
      "cancel_generation",
      expect.anything(),
    );
    expect(invokeMock).not.toHaveBeenCalledWith(
      "enqueue_generation",
      expect.anything(),
    );
    fireEvent.click(screen.getByRole("button", { name: "+ New Session" }));
    fireEvent.change(screen.getByLabelText("Prompt"), {
      target: { value: "a fresh generation" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Generate" }));
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("enqueue_generation", {
        input: {
          modelId: setupModel("ready").id,
          prompt: "a fresh generation",
          negativePrompt: "",
          settings: sd15Options.defaults,
          seed: null,
        },
      }),
    );
    expect(within(result).getByText("Step 6 of 20")).toBeVisible();
  });
  it("lets a completed image be marked and unmarked without affecting the model", async () => {
    mockCore({
      list_generation_jobs: () => ({
        apiVersion: "1.0",
        jobs: [job({ status: "completed", outputPath: "/outputs/gen-1.png" })],
      }),
      set_gallery_image_content_rating: (args) => ({
        apiVersion: "1.0",
        image: {
          name: args.name,
          width: 512,
          height: 512,
          sizeBytes: 123,
          modifiedUnixMs: 1,
          metadata: { state: "missing" },
          contentRatingOverride: args.flagged,
        },
      }),
    });

    renderCreate();
    const mark = await screen.findByRole("checkbox", {
      name: "Mark image as NSFW",
    });
    await waitFor(() => expect(mark).toBeEnabled());
    expect(mark).not.toBeChecked();
    fireEvent.click(mark);
    await waitFor(() => expect(mark).toBeChecked());
    expect(invokeMock).toHaveBeenCalledWith(
      "set_gallery_image_content_rating",
      { name: "gen-1.png", flagged: true },
    );
    fireEvent.click(mark);
    await waitFor(() => expect(mark).not.toBeChecked());
    expect(invokeMock).toHaveBeenCalledWith(
      "set_gallery_image_content_rating",
      { name: "gen-1.png", flagged: false },
    );
  });

  it.each(["queued", "running", "failed", "cancelled"] as const)(
    "restores recorded parameters when selecting a %s history item",
    async (status) => {
      const recorded = job({
        status,
        spec: {
          ...job().spec,
          prompt: "a portrait of a bird",
          negativePrompt: "blur",
          width: 640,
          height: 960,
          steps: 30,
          cfgScale: 5.5,
          sampler: "dpmpp2m",
          scheduler: "sgm_uniform",
          seed: 99,
        },
      });
      mockCore({
        list_generation_jobs: () => ({ apiVersion: "1.0", jobs: [recorded] }),
      });
      renderCreate();
      fireEvent.change(await screen.findByLabelText("Prompt"), {
        target: { value: "unrelated draft" },
      });
      fireEvent.click(
        screen.getByRole("button", { name: /a portrait of a bird/ }),
      );
      expect(screen.getByLabelText("Prompt")).toHaveValue(recorded.spec.prompt);
      expect(screen.getByLabelText("Negative prompt")).toHaveValue("blur");
      expect(screen.getByLabelText("Width")).toHaveValue(640);
      expect(screen.getByLabelText("Height")).toHaveValue(960);
      expect(screen.getByLabelText("Steps")).toHaveValue(30);
      expect(screen.getByLabelText("Guidance (CFG)")).toHaveValue(5.5);
      expect(screen.getByLabelText("Sampler")).toHaveValue("dpmpp2m");
      expect(screen.getByLabelText("Scheduler")).toHaveValue("sgm_uniform");
      expect(screen.getByLabelText("Random seed")).not.toBeChecked();
      expect(screen.getByLabelText("Seed")).toHaveValue("99");
      expect(screen.getByText("Advanced").closest("details")).toHaveAttribute(
        "open",
      );
      expect(screen.getByRole("button", { name: "Generate" })).toBeEnabled();
      expect(invokeMock).not.toHaveBeenCalledWith(
        "enqueue_generation",
        expect.anything(),
      );
    },
  );

  it("restores an unfinished reference edit only with a reference-capable setup", async () => {
    const edit = {
      ...setupModel("ready"),
      id: "setup:qwen-image-2-1-edit",
      architecture: "qwen-image-2-1",
      referenceImage: true,
      imageToImageSupport: { supported: false, reason: "Not available" },
    };
    const recorded = job({
      status: "failed",
      spec: {
        ...job().spec,
        architecture: edit.architecture,
        prompt: "make the kite blue",
        referenceImage: { sourceSha256: "f".repeat(64) },
      },
    });
    mockCore(
      { list_generation_jobs: () => ({ apiVersion: "1.0", jobs: [recorded] }) },
      optionsResponse({ files: [edit] }),
    );
    renderCreate();
    fireEvent.click(
      await screen.findByRole("button", { name: /make the kite blue/ }),
    );
    await waitFor(() =>
      expect(screen.getByLabelText("Model")).toHaveValue(edit.id),
    );
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Generate" })).toBeEnabled(),
    );
    expect(screen.queryByLabelText(/Denoising strength/)).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Generate" }));
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith(
        "enqueue_generation",
        expect.objectContaining({
          input: expect.objectContaining({
            referenceImage: recorded.spec.referenceImage,
          }),
        }),
      ),
    );
  });

  it("uses Gallery's refreshed fallback settings when selecting a completed history item", async () => {
    const recorded = job({
      status: "completed",
      outputPath: "/outputs/gen-1.png",
    });
    const request = {
      modelId: fileModel.id,
      prompt: recorded.spec.prompt,
      negativePrompt: "blur",
      settings: { ...sd15Options.defaults, height: 768, scheduler: "karras" },
      seed: 55,
    };
    mockCore(
      {
        list_generation_jobs: () => ({ apiVersion: "1.0", jobs: [recorded] }),
        check_gallery_rerun: () => ({
          apiVersion: "1.0",
          name: "gen-1.png",
          status: "changed",
          differences: [
            {
              code: "model_changed",
              blocking: false,
              message: "Using a replacement local checkpoint.",
            },
          ],
          request,
        }),
      },
      optionsResponse({ files: [fileModel] }),
    );
    renderCreate();
    fireEvent.click(
      await screen.findByRole("button", { name: /a red paper kite.*Done/ }),
    );
    await waitFor(() =>
      expect(screen.getByLabelText("Model")).toHaveValue(fileModel.id),
    );
    expect(invokeMock).toHaveBeenCalledWith("check_gallery_rerun", {
      name: "gen-1.png",
    });
    expect(screen.getByLabelText("Prompt")).toHaveValue(request.prompt);
    expect(screen.getByLabelText("Negative prompt")).toHaveValue("blur");
    expect(screen.getByLabelText("Height")).toHaveValue(768);
    expect(screen.getByLabelText("Scheduler")).toHaveValue("karras");
    expect(screen.getByLabelText("Seed")).toHaveValue("55");
    await openNotes();
    expect(
      screen.getByText("Using a replacement local checkpoint."),
    ).toBeVisible();
    fireEvent.change(screen.getByLabelText("Model"), {
      target: { value: setupModel("ready").id },
    });
    expect(screen.getByLabelText("Prompt")).toHaveValue(request.prompt);
    expect(screen.getByLabelText("Negative prompt")).toHaveValue("blur");
    expect(screen.getByLabelText("Height")).toHaveValue(768);
    expect(screen.getByLabelText("Scheduler")).toHaveValue("karras");
    expect(screen.getByLabelText("Seed")).toHaveValue("55");
  });

  it("preserves compatible settings for an unfinished history item and explains the replacement model", async () => {
    const recorded = job({
      spec: { ...job().spec, modelSha256: "e".repeat(64), height: 768 },
    });
    mockCore({
      list_generation_jobs: () => ({ apiVersion: "1.0", jobs: [recorded] }),
    });
    renderCreate();
    fireEvent.click(
      await screen.findByRole("button", {
        name: /a red paper kite.*Waiting/,
      }),
    );
    expect(screen.getByLabelText("Prompt")).toHaveValue(recorded.spec.prompt);
    expect(screen.getByLabelText("Height")).toHaveValue(768);
    expect(screen.getByLabelText("Seed")).toHaveValue("1234");
    await openNotes();
    expect(
      screen.getByText(/original model\/settings are unavailable/),
    ).toBeVisible();
  });

  it("defaults unsupported recorded history settings and explains why", async () => {
    mockCore({
      list_generation_jobs: () => ({
        apiVersion: "1.0",
        jobs: [job({ spec: { ...job().spec, width: 2048 } })],
      }),
    });
    renderCreate();
    fireEvent.click(
      await screen.findByRole("button", {
        name: /a red paper kite.*Waiting/,
      }),
    );
    expect(screen.getByLabelText("Width")).toHaveValue(512);
    expect(screen.getByLabelText("Seed")).toHaveValue("1234");
    await openNotes();
    expect(
      screen.getByText(/recorded settings are no longer supported/),
    ).toBeVisible();
  });

  it.each(["gallery", "civitai"] as const)(
    "shows the %s re-run source instead of the previous generation, then replaces it only on Generate",
    async (kind) => {
      const old = job({
        status: "completed",
        outputPath: "/outputs/gen-1.png",
      });
      const request = {
        modelId: setupModel("ready").id,
        prompt: "the source prompt",
        negativePrompt: "",
        settings: {
          ...sd15Options.defaults,
          sampler: "euler_a" as const,
          scheduler: "normal" as const,
        },
        seed: 42,
      };
      mockCore({
        list_generation_jobs: () => ({ apiVersion: "1.0", jobs: [old] }),
        check_gallery_rerun: ({ name }) => ({
          apiVersion: "1.0",
          name,
          status: "ready",
          differences: [],
          request,
        }),
        enqueue_generation: () => ({
          apiVersion: "1.0",
          job: job({ id: "gen-2" }),
        }),
      });
      const props = {
        active: true,
        preferredModelId: null,
        onOpenModels: vi.fn(),
      };
      const { rerender } = render(<Create {...props} />);
      expect(
        await screen.findByAltText("Generated image: a red paper kite"),
      ).toBeVisible();
      const handoff =
        kind === "gallery"
          ? {
              rerun: { ...request, imageName: "source.png", nonce: 1 },
            }
          : {
              examplePrefill: {
                ...civitaiPrefill(),
                metadata: {
                  ...civitaiPrefill().metadata,
                  prompt: request.prompt,
                },
                image: {
                  url: "https://image.civitai.com/source.jpeg",
                  width: 512,
                  height: 512,
                },
              },
            };
      rerender(<Create {...props} {...handoff} />);
      const source = await screen.findByAltText(
        "Source image for re-run: the source prompt",
      );
      expect(source).toBeVisible();
      expect(
        screen.queryByAltText("Generated image: a red paper kite"),
      ).not.toBeInTheDocument();
      expect(screen.getByLabelText("Prompt")).toHaveValue(request.prompt);
      if (kind === "civitai")
        expect(source).toHaveAttribute(
          "src",
          handoff.examplePrefill!.image.url,
        );
      else
        expect(invokeMock).toHaveBeenCalledWith("get_gallery_image", {
          name: "source.png",
        });
      expect(invokeMock).not.toHaveBeenCalledWith(
        "enqueue_generation",
        expect.anything(),
      );
      rerender(<Create {...props} {...handoff} active={false} />);
      rerender(<Create {...props} {...handoff} />);
      expect(source).toBeVisible();
      fireEvent.click(screen.getByRole("button", { name: "Generate" }));
      await waitFor(() =>
        expect(
          screen.queryByAltText("Source image for re-run: the source prompt"),
        ).not.toBeInTheDocument(),
      );
      const result = screen.getByRole("region", { name: "Result" });
      expect(within(result).getByText("Waiting in queue")).toBeVisible();
      fireEvent.click(screen.getByRole("button", { name: "+ New Session" }));
      expect(
        within(result).getByText("Every image starts with an idea"),
      ).toBeVisible();
    },
  );

  it.each(["new-session", "another-history"] as const)(
    "ignores a late history check after choosing %s",
    async (next) => {
      const response = deferred<unknown>();
      const old = job({
        status: "completed",
        outputPath: "/outputs/gen-1.png",
      });
      const other = job({
        id: "gen-2",
        spec: { ...job().spec, prompt: "another image" },
      });
      mockCore({
        list_generation_jobs: () => ({
          apiVersion: "1.0",
          jobs: [old, other],
        }),
        check_gallery_rerun: () => response.promise,
      });
      renderCreate();
      fireEvent.click(
        await screen.findByRole("button", { name: /a red paper kite.*Done/ }),
      );
      expect(screen.getByRole("button", { name: "Generate" })).toBeDisabled();
      fireEvent.click(
        screen.getByRole("button", {
          name:
            next === "new-session" ? "+ New Session" : /another image.*Waiting/,
        }),
      );
      await act(async () => {
        response.resolve({
          apiVersion: "1.0",
          name: "gen-1.png",
          status: "ready",
          differences: [],
          request: {
            modelId: setupModel("ready").id,
            prompt: "stale prompt",
            negativePrompt: "",
            settings: sd15Options.defaults,
            seed: 999,
          },
        });
        await response.promise;
      });
      expect(screen.getByLabelText("Prompt")).toHaveValue(
        next === "new-session" ? "" : "another image",
      );
      expect(screen.getByRole("button", { name: "Generate" })).toBeEnabled();
    },
  );

  it("reports a history check failure instead of allowing an unrelated draft to generate", async () => {
    mockCore({
      list_generation_jobs: () => ({
        apiVersion: "1.0",
        jobs: [job({ status: "completed", outputPath: "/outputs/gen-1.png" })],
      }),
      check_gallery_rerun: () => {
        throw new Error("Saved metadata could not be read.");
      },
    });
    renderCreate();
    fireEvent.click(
      await screen.findByRole("button", { name: /a red paper kite.*Done/ }),
    );
    expect(
      await screen.findByText("Saved metadata could not be read."),
    ).toBeVisible();
    expect(screen.getByRole("button", { name: "Generate" })).toBeDisabled();
  });

  it("preserves the source and LoRA snapshot when re-running an unfinished history job", async () => {
    const adapter = {
      sha256: "c".repeat(64),
      displayName: "Style",
      family: "stable-diffusion-1.5",
      sizeBytes: 123,
      available: true,
    };
    const imageToImage = { sourceSha256: "f".repeat(64), strength: 0.65 };
    const recorded = job({
      spec: {
        ...job().spec,
        loras: [{ sha256: adapter.sha256, displayName: "Style", weight: 1 }],
        imageToImage,
      },
    });
    mockCore(
      { list_generation_jobs: () => ({ apiVersion: "1.0", jobs: [recorded] }) },
      {
        ...optionsResponse(),
        models: [{ ...setupModel("ready"), components: [] }],
        loras: [adapter],
      },
    );
    renderCreate();
    fireEvent.click(
      await screen.findByRole("button", { name: /a red paper kite.*Waiting/ }),
    );
    expect(
      await screen.findByAltText("Source image for generation"),
    ).toBeVisible();
    expect(screen.getByLabelText(/Denoising strength/)).toHaveValue("0.65");
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Generate" })).toBeEnabled(),
    );
    fireEvent.click(screen.getByRole("button", { name: "Generate" }));
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith(
        "enqueue_generation",
        expect.objectContaining({
          input: expect.objectContaining({
            imageToImage,
            loras: [{ sha256: adapter.sha256, weight: 1 }],
            loraRerun: {
              source: { kind: "history", id: recorded.id },
              recordedLoras: [{ sha256: adapter.sha256, weight: 1 }],
            },
          }),
        }),
      ),
    );
  });

  it("blocks a completed LoRA history item that has no saved-image path", async () => {
    const adapter = {
      sha256: "c".repeat(64),
      displayName: "Style",
      family: "stable-diffusion-1.5",
      sizeBytes: 123,
      available: true,
    };
    const recorded = job({
      status: "completed",
      outputPath: null,
      spec: {
        ...job().spec,
        loras: [{ sha256: adapter.sha256, displayName: "Style", weight: 1 }],
      },
    });
    mockCore(
      { list_generation_jobs: () => ({ apiVersion: "1.0", jobs: [recorded] }) },
      {
        ...optionsResponse(),
        models: [{ ...setupModel("ready"), components: [] }],
        loras: [adapter],
      },
    );
    renderCreate();
    fireEvent.click(
      await screen.findByRole("button", { name: /a red paper kite.*Done/ }),
    );
    expect(
      await screen.findByText("The saved image is unavailable."),
    ).toBeVisible();
    fireEvent.change(screen.getByLabelText("Prompt"), {
      target: { value: "edited" },
    });
    expect(screen.getByRole("button", { name: "Generate" })).toBeDisabled();
    fireEvent.click(screen.getByRole("button", { name: "+ New Session" }));
    expect(screen.getByRole("button", { name: "Generate" })).toBeEnabled();
  });

  it.each(["blocked", "failed"] as const)(
    "keeps a %s LoRA history check blocked through edits until a new session",
    async (outcome) => {
      const recorded = job({
        status: "completed",
        outputPath: "/outputs/gen-1.png",
        spec: {
          ...job().spec,
          loras: [{ sha256: "c".repeat(64), displayName: "Style", weight: 1 }],
        },
      });
      mockCore(
        {
          list_generation_jobs: () => ({ apiVersion: "1.0", jobs: [recorded] }),
          check_gallery_rerun: () => {
            if (outcome === "failed")
              throw new Error("Cannot read saved image.");
            return {
              apiVersion: "1.0",
              name: "gen-1.png",
              status: "blocked",
              differences: [
                {
                  code: "model_missing",
                  blocking: true,
                  message: "Recorded model is unavailable.",
                },
              ],
              request: null,
            };
          },
        },
        optionsResponse({ files: [fileModel] }),
      );
      const props = {
        active: true,
        onOpenModels: vi.fn(),
        preferredModelId: null,
      };
      const view = render(<Create {...props} />);
      fireEvent.click(
        await screen.findByRole("button", { name: /a red paper kite.*Done/ }),
      );
      await screen.findByText(
        outcome === "failed"
          ? "Cannot read saved image."
          : "Recorded model is unavailable.",
      );
      fireEvent.change(screen.getByLabelText("Prompt"), {
        target: { value: "edited" },
      });
      expect(screen.getByRole("button", { name: "Generate" })).toBeDisabled();
      fireEvent.change(screen.getByLabelText("Model"), {
        target: { value: fileModel.id },
      });
      expect(screen.getByRole("button", { name: "Generate" })).toBeDisabled();
      view.rerender(<Create {...props} preferredModelId={fileModel.id} />);
      expect(screen.getByRole("button", { name: "Generate" })).toBeDisabled();
      expect(invokeMock).not.toHaveBeenCalledWith(
        "enqueue_generation",
        expect.anything(),
      );
      fireEvent.click(screen.getByRole("button", { name: "+ New Session" }));
      expect(screen.getByRole("button", { name: "Generate" })).toBeEnabled();
      expect(screen.getByLabelText("Prompt")).toHaveValue("");
    },
  );

  it("surfaces a source image failure without restoring the old generation preview", async () => {
    const source = {
      ...civitaiPrefill(),
      image: {
        url: "https://image.civitai.com/unavailable.jpeg",
        width: 512,
        height: 512,
      },
    };
    mockCore({
      list_generation_jobs: () => ({
        apiVersion: "1.0",
        jobs: [job({ status: "completed", outputPath: "/outputs/gen-1.png" })],
      }),
    });
    renderCreate(vi.fn(), null, source);
    const image = await screen.findByAltText(
      "Source image for re-run: a red paper kite",
    );
    fireEvent.error(image);
    expect(
      screen.getByText("The source image could not be displayed."),
    ).toBeVisible();
    expect(
      screen.queryByAltText("Generated image: a red paper kite"),
    ).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Generate" })).toBeEnabled();
    fireEvent.click(screen.getByRole("button", { name: "+ New Session" }));
    expect(
      screen.queryByText("The source image could not be displayed."),
    ).not.toBeInTheDocument();
  });
  it("opens a completed output in the shared image details dialog", async () => {
    mockCore({
      list_generation_jobs: () => ({
        apiVersion: "1.0",
        jobs: [job({ status: "completed", outputPath: "/outputs/gen-1.png" })],
      }),
    });
    renderCreate();
    expect(
      await screen.findByRole("img", {
        name: "Generated image: a red paper kite",
      }),
    ).toBeVisible();
    fireEvent.click(screen.getByRole("button", { name: "Open image details" }));
    expect(
      await screen.findByRole("dialog", { name: "Generated image" }),
    ).toBeVisible();
    expect(
      within(screen.getByRole("dialog", { name: "Generated image" })).getByRole(
        "img",
        { name: "Generated image: a red paper kite" },
      ),
    ).toBeVisible();
  });
  it("rechecks a CivitAI prefill and waits for explicit Generate", async () => {
    const examplePrefill = civitaiPrefill();
    examplePrefill.metadata.seed = "18446744073709551615";
    mockCore();
    renderCreate(vi.fn(), null, examplePrefill);
    expect(await screen.findByLabelText("Prompt")).toHaveValue(
      "a red paper kite",
    );
    expect(screen.getByLabelText("Negative prompt")).toHaveValue("blur");
    expect(screen.getByLabelText(/Random seed/)).toBeChecked();
    expect(screen.getByLabelText("Steps")).toHaveValue(24);
    expect(screen.getByLabelText("Scheduler")).toHaveValue("karras");
    expect(screen.getByLabelText("Width")).toHaveValue(640);
    expect(screen.getByLabelText("Height")).toHaveValue(512);
    expect(screen.getByLabelText("Guidance (CFG)")).toBeValid();
    expect(
      await screen.findByText(/Remote CivitAI example prepared/),
    ).toBeVisible();
    expect(screen.getByRole("button", { name: "Generate" })).toBeEnabled();
    expect(invokeMock).not.toHaveBeenCalledWith(
      "enqueue_generation",
      expect.anything(),
    );
    expect(invokeMock).not.toHaveBeenCalledWith(
      "enqueue_civitai_download",
      expect.anything(),
    );
  });

  it("warns and uses the first ready model if the exact model is absent", async () => {
    mockCore();
    const source = { ...civitaiPrefill(), modelSha256: "f".repeat(64) };
    renderCreate(vi.fn(), null, source);
    await openNotes();
    expect(
      await screen.findByText(
        /Using Stable Diffusion 1.5 instead of the original DreamShaper/i,
      ),
    ).toBeVisible();
    expect(screen.getByLabelText("Prompt")).toHaveValue("a red paper kite");
    expect(screen.getByRole("button", { name: "Generate" })).toBeEnabled();
    expect(invokeMock).not.toHaveBeenCalledWith(
      "enqueue_generation",
      expect.anything(),
    );
  });

  it("preserves example settings on model changes and requires incompatible values to be corrected", async () => {
    mockCore({}, optionsResponse({ files: [fluxModel] }));
    renderCreate(vi.fn(), null, civitaiPrefill());
    await screen.findByText(/Remote CivitAI example prepared/);
    fireEvent.change(screen.getByLabelText("Prompt"), {
      target: { value: "edited prompt" },
    });
    fireEvent.change(screen.getByLabelText("Model"), {
      target: { value: fluxModel.id },
    });
    expect(screen.getByLabelText("Prompt")).toHaveValue("edited prompt");
    expect(screen.getByLabelText("Width")).toHaveValue(640);
    expect(screen.getByLabelText("Height")).toHaveValue(512);
    expect(screen.getByLabelText("Steps")).toHaveValue(24);
    expect(screen.getByLabelText("Guidance (CFG)")).toHaveValue(7.25);
    expect(screen.getByLabelText("Guidance (CFG)")).not.toHaveAttribute(
      "readonly",
    );
    expect(screen.getByLabelText("Sampler")).toHaveValue("euler_a");
    expect(
      screen.getByRole("option", { name: "Euler a (not supported)" }),
    ).toBeDisabled();
    expect(screen.getByLabelText("Scheduler")).toHaveValue("karras");
    expect(
      screen.getByRole("option", { name: "Karras (not supported)" }),
    ).toBeDisabled();
    expect(screen.getByLabelText("Negative prompt")).toBeDisabled();
    expect(screen.getByLabelText("Seed")).toHaveValue("42");
    expect(
      screen.getByText(
        /Update these settings for FLUX\.1 schnell: Steps, Guidance \(CFG\), Sampler, Scheduler/,
      ),
    ).toBeVisible();
    expect(screen.getByRole("button", { name: "Generate" })).toBeDisabled();

    fireEvent.change(screen.getByLabelText("Steps"), {
      target: { value: "4" },
    });
    fireEvent.change(screen.getByLabelText("Guidance (CFG)"), {
      target: { value: "1" },
    });
    fireEvent.change(screen.getByLabelText("Sampler"), {
      target: { value: "euler" },
    });
    fireEvent.change(screen.getByLabelText("Scheduler"), {
      target: { value: "normal" },
    });
    expect(screen.getByLabelText("Guidance (CFG)")).toHaveAttribute("readonly");
    expect(screen.getByRole("button", { name: "Generate" })).toBeEnabled();
    fireEvent.click(screen.getByRole("button", { name: "Generate" }));
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith(
        "enqueue_generation",
        expect.objectContaining({
          input: expect.objectContaining({
            modelId: fluxModel.id,
            prompt: "edited prompt",
            negativePrompt: "",
            settings: {
              width: 640,
              height: 512,
              steps: 4,
              cfgScale: 1,
              sampler: "euler",
              scheduler: "normal",
            },
            seed: 42,
          }),
        }),
      ),
    );
  });

  it.each([false, true])(
    "loads complete recommended settings for a Models action without dropping inputs (Turbo: %s)",
    async (turbo) => {
      const sigmas = [
        1, 0.978453, 0.95418, 0.926626, 0.89508, 0.845148, 0.704534, 0.414568,
        0,
      ];
      const defaults = {
        width: 512,
        height: 512,
        steps: turbo ? 8 : 20,
        cfgScale: turbo ? 1 : 6,
        sampler: "euler",
        scheduler: "flux",
        ...(turbo ? { sigmas } : {}),
      };
      const target = {
        ...setupModel("ready"),
        id: `setup:qwen-image-2-1${turbo ? "-turbo" : ""}-edit`,
        displayName: "Qwen-Image 2.1",
        architecture: "qwen-image-2-1",
        referenceImage: true,
        imageToImageSupport: { supported: false, reason: null },
        options: {
          ...sd15Options,
          defaults,
          samplers: ["euler"],
          schedulers: ["flux"],
        },
      };
      const source = {
        sha256: "f".repeat(64),
        name: "kite.png",
        width: 512,
        height: 512,
        sizeBytes: 123,
      };
      mockCore(
        { pick_generation_source_image: () => source },
        {
          ...optionsResponse(),
          models: [
            {
              ...setupModel("ready"),
              options: {
                ...sd15Options,
                defaults: {
                  ...sd15Options.defaults,
                  width: 768,
                  height: 768,
                  steps: 2,
                  scheduler: "karras",
                  flowShift: 5,
                  sigmas: [1, 0.5, 0],
                },
                flowShift: { minimum: 1, maximum: 10 },
              },
            },
            target,
          ],
        },
      );
      const props = { active: true, onOpenModels: vi.fn() };
      const view = render(<Create {...props} preferredModelId={null} />);
      fireEvent.change(await screen.findByLabelText("Prompt"), {
        target: { value: "make the kite blue" },
      });
      openAdvanced();
      fireEvent.change(screen.getByLabelText("Negative prompt"), {
        target: { value: "blur" },
      });
      fireEvent.click(screen.getByLabelText("Random seed"));
      fireEvent.change(screen.getByLabelText("Seed"), {
        target: { value: "42" },
      });
      await chooseSourceImage();
      await screen.findByRole("button", { name: "Remove source image" });

      view.rerender(<Create {...props} preferredModelId={target.id} />);

      expect(screen.getByLabelText("Model")).toHaveValue(target.id);
      expect(screen.getByLabelText("Width")).toHaveValue(defaults.width);
      expect(screen.getByLabelText("Height")).toHaveValue(defaults.height);
      expect(screen.getByLabelText("Steps")).toHaveValue(defaults.steps);
      if (turbo) expect(screen.getByLabelText("Steps")).toBeDisabled();
      else expect(screen.getByLabelText("Steps")).toBeEnabled();
      expect(screen.getByLabelText("Guidance (CFG)")).toHaveValue(
        defaults.cfgScale,
      );
      expect(screen.getByLabelText("Sampler")).toHaveValue(defaults.sampler);
      expect(screen.getByLabelText("Scheduler")).toHaveValue(
        defaults.scheduler,
      );
      expect(screen.queryByLabelText("Flow shift")).not.toBeInTheDocument();
      expect(screen.getByLabelText("Prompt")).toHaveValue("make the kite blue");
      expect(screen.getByLabelText("Negative prompt")).toHaveValue("blur");
      expect(screen.getByLabelText("Random seed")).not.toBeChecked();
      expect(screen.getByLabelText("Seed")).toHaveValue("42");
      await waitFor(() =>
        expect(screen.getByRole("button", { name: "Generate" })).toBeEnabled(),
      );
      expect(invokeMock).not.toHaveBeenCalledWith(
        "enqueue_generation",
        expect.anything(),
      );
      fireEvent.click(screen.getByRole("button", { name: "Generate" }));
      await waitFor(() =>
        expect(invokeMock).toHaveBeenCalledWith(
          "enqueue_generation",
          expect.objectContaining({
            input: expect.objectContaining({
              modelId: target.id,
              prompt: "make the kite blue",
              settings: defaults,
              seed: 42,
              referenceImage: { sourceSha256: source.sha256 },
            }),
          }),
        ),
      );
    },
  );

  it("keeps all edited parameters when switching between compatible models", async () => {
    const alternate = {
      ...fileModel,
      options: {
        ...sd15Options,
        defaults: { ...sd15Options.defaults, height: 768, steps: 40 },
      },
    };
    mockCore({}, optionsResponse({ files: [alternate] }));
    renderCreate();
    fireEvent.change(await screen.findByLabelText("Prompt"), {
      target: { value: "my prompt" },
    });
    fireEvent.click(screen.getByRole("radio", { name: /Landscape/ }));
    fireEvent.click(screen.getByText("Advanced"));
    fireEvent.change(screen.getByLabelText("Negative prompt"), {
      target: { value: "blur" },
    });
    fireEvent.change(screen.getByLabelText("Steps"), {
      target: { value: "31" },
    });
    fireEvent.change(screen.getByLabelText("Guidance (CFG)"), {
      target: { value: "5.5" },
    });
    fireEvent.change(screen.getByLabelText("Sampler"), {
      target: { value: "dpmpp2m" },
    });
    fireEvent.change(screen.getByLabelText("Scheduler"), {
      target: { value: "karras" },
    });
    fireEvent.click(screen.getByLabelText("Random seed"));
    fireEvent.change(screen.getByLabelText("Seed"), {
      target: { value: "42" },
    });
    fireEvent.change(screen.getByLabelText("Model"), {
      target: { value: alternate.id },
    });
    expect(screen.getByLabelText("Prompt")).toHaveValue("my prompt");
    expect(screen.getByLabelText("Negative prompt")).toHaveValue("blur");
    expect(screen.getByLabelText("Width")).toHaveValue(768);
    expect(screen.getByLabelText("Height")).toHaveValue(512);
    expect(screen.getByLabelText("Steps")).toHaveValue(31);
    expect(screen.getByLabelText("Guidance (CFG)")).toHaveValue(5.5);
    expect(screen.getByLabelText("Sampler")).toHaveValue("dpmpp2m");
    expect(screen.getByLabelText("Scheduler")).toHaveValue("karras");
    expect(screen.getByLabelText("Random seed")).not.toBeChecked();
    expect(screen.getByLabelText("Seed")).toHaveValue("42");
    expect(screen.getByRole("button", { name: "Generate" })).toBeEnabled();
  });

  it("preserves unsupported dimensions and requires correcting them before generation", async () => {
    const larger = {
      ...fileModel,
      options: {
        ...sd15Options,
        width: { minimum: 768, maximum: 1024 },
        height: { minimum: 768, maximum: 1024 },
      },
    };
    mockCore({}, optionsResponse({ files: [larger] }));
    renderCreate();
    await screen.findByRole("option", { name: larger.displayName });
    fireEvent.change(screen.getByLabelText("Model"), {
      target: { value: larger.id },
    });
    expect(screen.getByLabelText("Width")).toHaveValue(512);
    expect(screen.getByLabelText("Height")).toHaveValue(512);
    expect(
      screen.getByText(/Update these settings.*Width, Height/),
    ).toBeVisible();
    expect(screen.getByRole("button", { name: "Generate" })).toBeDisabled();
    fireEvent.change(screen.getByLabelText("Width"), {
      target: { value: "768" },
    });
    fireEvent.change(screen.getByLabelText("Height"), {
      target: { value: "768" },
    });
    expect(screen.getByRole("button", { name: "Generate" })).toBeEnabled();
    expect(invokeMock).not.toHaveBeenCalledWith(
      "enqueue_generation",
      expect.anything(),
    );
  });

  it("preserves a selection made as soon as the model options appear", async () => {
    const larger = {
      ...fileModel,
      options: {
        ...sd15Options,
        width: { minimum: 768, maximum: 1024 },
        height: { minimum: 768, maximum: 1024 },
      },
    };
    mockCore({}, optionsResponse({ files: [larger] }));
    const selection = new Promise<void>((resolve) => {
      const observer = new MutationObserver(() => {
        const select =
          document.querySelector<HTMLSelectElement>("#create-model");
        if (
          !select ||
          ![...select.options].some((option) => option.value === larger.id)
        )
          return;
        observer.disconnect();
        fireEvent.change(select, { target: { value: larger.id } });
        resolve();
      });
      observer.observe(document.body, { childList: true, subtree: true });
    });
    renderCreate();
    await selection;
    await waitFor(() =>
      expect(screen.getByLabelText("Model")).toHaveValue(larger.id),
    );
    expect(
      screen.getByText(/Update these settings.*Width, Height/),
    ).toBeVisible();
  });

  it("retains a no-model prefill and applies it when a model becomes ready", async () => {
    let response = optionsResponse({ readiness: "needs_files" });
    mockCore({ get_generation_options: () => response });
    const source = civitaiPrefill();
    const props = {
      onOpenModels: vi.fn(),
      preferredModelId: null,
      examplePrefill: source,
    };
    const { rerender } = render(<Create {...props} active />);
    expect(await screen.findByLabelText("Prompt")).toHaveValue(
      "a red paper kite",
    );
    expect(screen.getByLabelText("Negative prompt")).toHaveValue("blur");
    expect(screen.getByLabelText("Model")).toBeDisabled();
    expect(screen.getByRole("button", { name: "Generate" })).toBeDisabled();
    expect(screen.getByText(/Seed: 42/)).toBeVisible();
    fireEvent.change(screen.getByLabelText("Prompt"), {
      target: { value: "edited while waiting" },
    });
    rerender(<Create {...props} active={false} />);
    response = optionsResponse();
    rerender(<Create {...props} active />);
    expect(await screen.findByLabelText("Steps")).toHaveValue(24);
    expect(screen.getByLabelText("Prompt")).toHaveValue("edited while waiting");
    expect(screen.getByLabelText("Seed")).toHaveValue("42");
    expect(screen.getByRole("button", { name: "Generate" })).toBeEnabled();
    expect(invokeMock).not.toHaveBeenCalledWith(
      "enqueue_generation",
      expect.anything(),
    );
  });

  it("keeps reviewed controls on re-entry but remaps when capabilities change", async () => {
    let response = optionsResponse();
    mockCore({ get_generation_options: () => response });
    const props = {
      onOpenModels: vi.fn(),
      preferredModelId: null,
      examplePrefill: civitaiPrefill(),
    };
    const { rerender } = render(<Create {...props} active />);
    await screen.findByText(/Remote CivitAI example prepared/);
    fireEvent.change(screen.getByLabelText("Steps"), {
      target: { value: "30" },
    });
    rerender(<Create {...props} active={false} />);
    rerender(<Create {...props} active />);
    await waitFor(() =>
      expect(
        invokeMock.mock.calls.filter(
          ([command]) => command === "get_generation_options",
        ),
      ).toHaveLength(2),
    );
    expect(screen.getByLabelText("Steps")).toHaveValue(30);
    rerender(<Create {...props} active={false} />);
    response = {
      ...optionsResponse(),
      models: [
        {
          ...setupModel("ready"),
          options: {
            ...sd15Options,
            steps: { minimum: 1, maximum: 8 },
            defaults: { ...sd15Options.defaults, steps: 4 },
          },
        },
      ],
    };
    rerender(<Create {...props} active />);
    await waitFor(() => expect(screen.getByLabelText("Steps")).toHaveValue(4));
    await openNotes();
    expect(screen.getByText(/unsupported source steps/i)).toBeVisible();
  });

  it.each([false, true])(
    "prefers a newly ready exact model unless a replacement was explicitly selected (%s)",
    async (explicit) => {
      let response = optionsResponse({ files: [fileModel] });
      mockCore({ get_generation_options: () => response });
      const source = { ...civitaiPrefill(), modelSha256: "f".repeat(64) };
      const props = {
        onOpenModels: vi.fn(),
        preferredModelId: null,
        examplePrefill: source,
      };
      const { rerender } = render(<Create {...props} active />);
      await screen.findByText(/Remote CivitAI example prepared/);
      if (explicit) {
        fireEvent.change(screen.getByLabelText("Model"), {
          target: { value: fileModel.id },
        });
      }
      rerender(<Create {...props} active={false} />);
      const exact = {
        ...fileModel,
        id: "file:exact",
        modelSha256: source.modelSha256,
        displayName: "DreamShaper",
      };
      response = optionsResponse({ files: [fileModel, exact] });
      rerender(<Create {...props} active />);
      await waitFor(() =>
        expect(screen.getByLabelText("Model")).toHaveValue(
          explicit ? fileModel.id : exact.id,
        ),
      );
      expect(invokeMock).not.toHaveBeenCalledWith(
        "enqueue_generation",
        expect.anything(),
      );
    },
  );
  beforeEach(() => {
    invokeMock.mockReset();
    vi.mocked(listen).mockClear();
    queueListeners.length = 0;
  });
  afterEach(cleanup);

  it("shows an advisory memory estimate for the chosen size without blocking Generate", async () => {
    mockCore({
      estimate_model_fit: (args) => ({
        apiVersion: "1.0",
        estimates: (
          args as { queries: { width: number; height: number }[] }
        ).queries.map((query) => fitEstimate(query, "likely_too_large")),
      }),
    });
    renderCreate();
    expect(await screen.findByText("Likely too large")).toBeVisible();
    expect(screen.getByText("Estimate")).toBeVisible();
    expect(screen.getByText(/Needs about 5\.0 GiB at 512 × 512/)).toBeVisible();
    expect(screen.getByRole("button", { name: "Generate" })).toBeEnabled();
    expect(invokeMock).toHaveBeenCalledWith("estimate_model_fit", {
      queries: [
        {
          architecture: "stable-diffusion-1.5",
          weightBytes: 4_265_146_304,
          width: 512,
          height: 512,
        },
      ],
    });

    fireEvent.click(screen.getByRole("radio", { name: /Portrait/ }));
    expect(
      await screen.findByText(/Needs about 5\.0 GiB at 512 × 768/),
    ).toBeVisible();
    expect(screen.getByRole("button", { name: "Generate" })).toBeEnabled();
  });

  it("starts from recipe defaults with advanced settings collapsed", async () => {
    mockCore();
    renderCreate();
    expect(await screen.findByLabelText("Model")).toHaveValue(
      "setup:stable-diffusion-1-5",
    );
    expect(
      await screen.findByText("Model family: Stable Diffusion 1.5"),
    ).toBeVisible();
    expect(await screen.findByRole("radio", { name: /Square/ })).toBeChecked();
    const advanced = screen.getByText("Advanced").closest("details")!;
    expect(advanced).not.toHaveAttribute("open");
    expect(screen.getByLabelText("Steps")).toHaveValue(20);
    expect(screen.getByLabelText("Guidance (CFG)")).toHaveValue(7);
    expect(screen.getByLabelText("Sampler")).toHaveValue("euler_a");
    expect(screen.getByLabelText("Scheduler")).toHaveValue("normal");
    expect(screen.getByLabelText("Random seed")).toBeChecked();
    expect(screen.getByRole("button", { name: "Generate" })).toBeEnabled();
  });

  it("queues a job, streams progress and previews, then shows the saved image", async () => {
    mockCore();
    renderCreate();
    fireEvent.change(await screen.findByLabelText("Prompt"), {
      target: { value: "a red paper kite" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Generate" }));
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("enqueue_generation", {
        input: {
          modelId: "setup:stable-diffusion-1-5",
          prompt: "a red paper kite",
          negativePrompt: "",
          settings: sd15Options.defaults,
          seed: null,
        },
      }),
    );
    const result = screen.getByRole("region", { name: "Result" });
    expect(await within(result).findByText("Waiting in queue")).toBeVisible();

    emit(sequencedJob(1, { status: "running", totalSteps: 20 }));
    expect(within(result).getByText("Preparing image…")).toBeVisible();
    emit(
      sequencedJob(2, {
        status: "running",
        step: 5,
        totalSteps: 20,
        previewStep: 5,
      }),
    );
    expect(within(result).getByText("Step 5 of 20")).toBeVisible();
    expect(
      within(result).getByRole("progressbar", { name: "Generation progress" }),
    ).toHaveAttribute("value", "5");
    expect(
      await within(result).findByAltText("Preview at step 5: a red paper kite"),
    ).toHaveAttribute("src", expect.stringMatching(/^data:image\/png;base64,/));
    expect(invokeMock).toHaveBeenCalledWith("get_generation_image", {
      id: "gen-1",
      kind: "preview",
    });
    expect(
      within(result).queryByRole("button", { name: "Open image details" }),
    ).not.toBeInTheDocument();

    emit(
      sequencedJob(3, {
        status: "completed",
        step: 20,
        totalSteps: 20,
        previewStep: 20,
        outputPath: "/outputs/gen-1.png",
      }),
    );
    expect(
      await within(result).findByAltText("Generated image: a red paper kite"),
    ).toBeVisible();
    expect(invokeMock).toHaveBeenCalledWith("get_generation_image", {
      id: "gen-1",
      kind: "output",
    });
    expect(within(result).getByText("Done")).toBeVisible();
    expect(
      within(result).getByRole("button", { name: "Open image details" }),
    ).toBeEnabled();
    expect(within(result).getByText("1234")).toBeVisible();
    expect(
      within(result).queryByRole("button", { name: "Cancel" }),
    ).not.toBeInTheDocument();
  });

  it("does not replace a running event with a delayed enqueue response", async () => {
    const response = deferred<{ apiVersion: string; job: GenerationJob }>();
    mockCore({ enqueue_generation: () => response.promise });
    renderCreate();
    fireEvent.change(await screen.findByLabelText("Prompt"), {
      target: { value: "a red paper kite" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Generate" }));
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith(
        "enqueue_generation",
        expect.anything(),
      ),
    );

    emit(sequencedJob(1, { status: "running", totalSteps: 20 }));
    const result = screen.getByRole("region", { name: "Result" });
    expect(within(result).getByText("Preparing image…")).toBeVisible();
    await act(async () => {
      response.resolve({ apiVersion: "1.0", job: sequencedJob(0) });
      await response.promise;
    });
    expect(within(result).getByText("Preparing image…")).toBeVisible();
    expect(
      within(result).queryByText("Waiting in queue"),
    ).not.toBeInTheDocument();
  });

  it("does not replace a running event with a delayed queue listing", async () => {
    const response = deferred<{ apiVersion: string; jobs: GenerationJob[] }>();
    mockCore({ list_generation_jobs: () => response.promise });
    renderCreate();
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("list_generation_jobs", {}),
    );
    emit(sequencedJob(1, { status: "running", totalSteps: 20 }));
    await act(async () => {
      response.resolve({ apiVersion: "1.0", jobs: [sequencedJob(0)] });
      await response.promise;
    });
    const result = await screen.findByRole("region", { name: "Result" });
    expect(within(result).getByText("Preparing image…")).toBeVisible();
    expect(
      within(result).queryByText("Waiting in queue"),
    ).not.toBeInTheDocument();
  });

  it("removes jobs pruned from a refreshed listing while preserving later updates", async () => {
    const makeJob = (
      id: string,
      prompt: string,
      sequence: number,
      overrides: Partial<GenerationJob> = {},
    ) => ({
      ...sequencedJob(sequence, overrides),
      id,
      spec: { ...job().spec, prompt },
    });
    const old = makeJob("old", "old finished job", 2, {
      status: "completed",
      totalSteps: 20,
      step: 20,
      outputPath: "/outputs/old.png",
    });
    const running = makeJob("running", "running job", 1, {
      status: "running",
      totalSteps: 20,
    });
    const response = deferred<{ apiVersion: string; jobs: GenerationJob[] }>();
    const list = vi
      .fn()
      .mockResolvedValueOnce({ apiVersion: "1.0", jobs: [old, running] })
      .mockImplementationOnce(() => response.promise);
    mockCore({ list_generation_jobs: list });
    const onOpenModels = vi.fn();
    const view = render(
      <Create active onOpenModels={onOpenModels} preferredModelId={null} />,
    );
    const queue = await screen.findByRole("region", {
      name: "Generation queue",
    });
    expect(
      within(queue).getByRole("button", { name: /old finished job/ }),
    ).toBeVisible();
    view.rerender(
      <Create
        active={false}
        onOpenModels={onOpenModels}
        preferredModelId={null}
      />,
    );
    view.rerender(
      <Create active onOpenModels={onOpenModels} preferredModelId={null} />,
    );
    await waitFor(() => expect(list).toHaveBeenCalledTimes(2));
    emit({ ...running, updateSequence: 2, step: 5 });
    emit(makeJob("new", "new queued job", 0));
    await act(async () => {
      response.resolve({ apiVersion: "1.0", jobs: [running] });
      await response.promise;
    });
    await waitFor(() =>
      expect(
        within(queue).queryByRole("button", { name: /old finished job/ }),
      ).not.toBeInTheDocument(),
    );
    expect(
      within(queue).getByRole("button", { name: /running job.*Step 5 of 20/ }),
    ).toBeVisible();
    expect(
      within(queue).getByRole("button", { name: /new queued job/ }),
    ).toBeVisible();
    emit({ ...old, updateSequence: 1, status: "running" });
    expect(
      within(queue).queryByRole("button", { name: /old finished job/ }),
    ).not.toBeInTheDocument();
  });

  it("keeps newer progress and completion when older events arrive late", async () => {
    mockCore({
      list_generation_jobs: () => ({
        apiVersion: "1.0",
        jobs: [sequencedJob(1, { status: "running", totalSteps: 20 })],
      }),
    });
    renderCreate();
    const result = await screen.findByRole("region", { name: "Result" });
    expect(await within(result).findByText("Preparing image…")).toBeVisible();
    emit(sequencedJob(3, { status: "running", step: 5, totalSteps: 20 }));
    emit(sequencedJob(2, { status: "running", step: 3, totalSteps: 20 }));
    emit(sequencedJob(3, { status: "running", step: 2, totalSteps: 20 }));
    expect(within(result).getByText("Step 5 of 20")).toBeVisible();

    emit(
      sequencedJob(4, {
        status: "completed",
        step: 20,
        totalSteps: 20,
        outputPath: "/outputs/gen-1.png",
      }),
    );
    emit(sequencedJob(3, { status: "running", step: 5, totalSteps: 20 }));
    expect(within(result).getByText("Done")).toBeVisible();
  });

  it("requires a safe nonnegative update sequence on every job snapshot", () => {
    expect(isGenerationJob(sequencedJob(0))).toBe(true);
    expect(isGenerationJob({ ...job(), updateSequence: undefined })).toBe(
      false,
    );
    for (const updateSequence of [-1, 0.5, Number.MAX_SAFE_INTEGER + 1, NaN]) {
      expect(isGenerationJob({ ...job(), updateSequence })).toBe(false);
    }
  });

  it("reports an invalid queue event and recovers after retry", async () => {
    const consoleError = vi
      .spyOn(console, "error")
      .mockImplementation(() => {});
    try {
      const response = deferred<{
        apiVersion: string;
        jobs: GenerationJob[];
      }>();
      mockCore({ list_generation_jobs: () => response.promise });
      renderCreate();
      await waitFor(() =>
        expect(invokeMock).toHaveBeenCalledWith("list_generation_jobs", {}),
      );
      act(() => {
        for (const listener of queueListeners) {
          listener({ payload: { ...job(), updateSequence: -1 } });
        }
      });
      expect(await screen.findByRole("alert")).toHaveTextContent(
        "The desktop core returned an invalid generation queue update.",
      );
      expect(consoleError).toHaveBeenCalledWith(
        "The desktop core returned an invalid generation queue update.",
      );
      await act(async () => {
        response.resolve({ apiVersion: "1.0", jobs: [] });
        await response.promise;
      });
      expect(screen.getByRole("alert")).toHaveTextContent(
        "The desktop core returned an invalid generation queue update.",
      );
      const registration = deferred<void>();
      const originalListen = vi.mocked(listen).getMockImplementation();
      if (!originalListen) throw new Error("expected the queue listener mock");
      vi.mocked(listen).mockImplementationOnce(
        async (event, handler, options) => {
          await registration.promise;
          return originalListen(event, handler, options);
        },
      );
      fireEvent.click(screen.getByRole("button", { name: "Try again" }));
      expect(
        screen.getByText("Loading models you can create with…"),
      ).toBeVisible();
      expect(screen.queryByLabelText("Prompt")).not.toBeInTheDocument();
      await act(async () => {
        registration.resolve();
        await registration.promise;
      });
      expect(await screen.findByLabelText("Prompt")).toBeVisible();
    } finally {
      consoleError.mockRestore();
    }
  });

  it("reports a failed queue subscription and retries it", async () => {
    vi.mocked(listen).mockRejectedValueOnce(
      new Error("Queue listener failed."),
    );
    mockCore();
    renderCreate();
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Queue listener failed.",
    );
    expect(invokeMock).not.toHaveBeenCalledWith("list_generation_jobs", {});
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(await screen.findByLabelText("Prompt")).toBeVisible();
    expect(listen).toHaveBeenCalledTimes(2);
  });

  it("subscribes before taking the initial queue snapshot", async () => {
    const registration = deferred<void>();
    const originalListen = vi.mocked(listen).getMockImplementation();
    if (!originalListen) throw new Error("expected the queue listener mock");
    vi.mocked(listen).mockImplementationOnce(
      async (event, handler, options) => {
        await registration.promise;
        return originalListen(event, handler, options);
      },
    );
    let snapshot = sequencedJob(0);
    mockCore({
      list_generation_jobs: () => ({ apiVersion: "1.0", jobs: [snapshot] }),
    });
    renderCreate();
    await waitFor(() => expect(listen).toHaveBeenCalledTimes(1));
    expect(invokeMock).not.toHaveBeenCalledWith("list_generation_jobs", {});

    snapshot = sequencedJob(1, { status: "running", totalSteps: 20 });
    await act(async () => {
      registration.resolve();
      await registration.promise;
    });
    const result = await screen.findByRole("region", { name: "Result" });
    expect(await within(result).findByText("Preparing image…")).toBeVisible();
  });

  it("does not replace a finished job with a delayed cancellation response", async () => {
    const response = deferred<{ apiVersion: string; job: GenerationJob }>();
    const running = sequencedJob(1, {
      status: "running",
      step: 3,
      totalSteps: 20,
    });
    mockCore({
      list_generation_jobs: () => ({ apiVersion: "1.0", jobs: [running] }),
      cancel_generation: () => response.promise,
    });
    renderCreate();
    const result = await screen.findByRole("region", { name: "Result" });
    fireEvent.click(
      await within(result).findByRole("button", { name: "Cancel" }),
    );
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("cancel_generation", {
        id: "gen-1",
      }),
    );
    emit(
      sequencedJob(3, {
        status: "cancelled",
        step: 3,
        totalSteps: 20,
        cancelRequested: true,
      }),
    );
    expect(within(result).getByText("Cancelled")).toBeVisible();
    await act(async () => {
      response.resolve({
        apiVersion: "1.0",
        job: sequencedJob(2, {
          status: "running",
          step: 3,
          totalSteps: 20,
          cancelRequested: true,
        }),
      });
      await response.promise;
    });
    expect(within(result).getByText("Cancelled")).toBeVisible();
  });

  it("does not replace a running retry with its delayed queued response", async () => {
    const response = deferred<{ apiVersion: string; job: GenerationJob }>();
    const failed = sequencedJob(2, { status: "failed" });
    mockCore({
      list_generation_jobs: () => ({ apiVersion: "1.0", jobs: [failed] }),
      retry_generation: () => response.promise,
    });
    renderCreate();
    const result = await screen.findByRole("region", { name: "Result" });
    fireEvent.click(
      await within(result).findByRole("button", {
        name: "Retry with the same settings",
      }),
    );
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("retry_generation", {
        id: "gen-1",
      }),
    );
    emit(
      sequencedJob(1, {
        id: "gen-2",
        retryOf: "gen-1",
        status: "running",
        totalSteps: 20,
      }),
    );
    await act(async () => {
      response.resolve({
        apiVersion: "1.0",
        job: sequencedJob(0, { id: "gen-2", retryOf: "gen-1" }),
      });
      await response.promise;
    });
    expect(within(result).getByText("Preparing image…")).toBeVisible();
  });

  it("sends advanced overrides, a chosen size, and a fixed seed", async () => {
    mockCore();
    renderCreate();
    expect(
      await screen.findByRole("option", { name: "Flux" }),
    ).toBeInTheDocument();
    fireEvent.change(await screen.findByLabelText("Prompt"), {
      target: { value: "  harbor at dusk " },
    });

    fireEvent.click(screen.getByRole("radio", { name: /Portrait/ }));
    fireEvent.click(screen.getByText("Advanced"));
    fireEvent.change(screen.getByLabelText("Negative prompt"), {
      target: { value: "blurry" },
    });
    fireEvent.change(screen.getByLabelText("Steps"), {
      target: { value: "30" },
    });
    fireEvent.change(screen.getByLabelText("Guidance (CFG)"), {
      target: { value: "5.5" },
    });
    fireEvent.change(screen.getByLabelText("Sampler"), {
      target: { value: "dpmpp2m" },
    });
    fireEvent.change(screen.getByLabelText("Scheduler"), {
      target: { value: "karras" },
    });
    fireEvent.click(screen.getByLabelText("Random seed"));
    fireEvent.change(screen.getByLabelText("Seed"), {
      target: { value: "42" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Generate" }));
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("enqueue_generation", {
        input: {
          modelId: "setup:stable-diffusion-1-5",
          prompt: "  harbor at dusk ",
          negativePrompt: "blurry",
          settings: {
            width: 512,
            height: 768,
            steps: 30,
            cfgScale: 5.5,
            sampler: "dpmpp2m",
            scheduler: "karras",
          },
          seed: 42,
        },
      }),
    );

    fireEvent.click(screen.getByText("Reset to recommended settings"));
    expect(screen.getByLabelText("Steps")).toHaveValue(20);
    expect(screen.getByLabelText("Random seed")).toBeChecked();
    expect(screen.getByRole("radio", { name: /Square/ })).toBeChecked();
  });

  it("preserves model-provided flow shift and fixed sigma schedules", async () => {
    const sigmas = [
      1.0, 0.978453, 0.95418, 0.926626, 0.89508, 0.845148, 0.704534, 0.414568,
      0.0,
    ];
    const options = {
      ...sd15Options,
      defaults: {
        ...sd15Options.defaults,
        steps: 8,
        flowShift: 5,
        sigmas,
      },
      flowShift: { minimum: 1, maximum: 10 },
      steps: { minimum: 8, maximum: 8 },
    };
    const model = { ...setupModel("ready"), options };
    mockCore({}, { ...optionsResponse(), models: [model] });
    renderCreate();

    fireEvent.click(await screen.findByText("Advanced"));
    expect(await screen.findByLabelText("Flow shift")).toHaveValue(5);
    expect(screen.getByLabelText("Steps")).toBeDisabled();
    expect(screen.getByText(/fixed 8-step sigma schedule/)).toBeVisible();
    fireEvent.change(screen.getByLabelText("Prompt"), {
      target: { value: "a red kite" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Generate" }));
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith(
        "enqueue_generation",
        expect.objectContaining({
          input: expect.objectContaining({
            settings: expect.objectContaining({
              steps: 8,
              flowShift: 5,
              sigmas,
            }),
          }),
        }),
      ),
    );
  });

  it("offers recognized files with their family defaults and preselects a requested file", async () => {
    mockCore({}, optionsResponse({ files: [fileModel] }));
    renderCreate(vi.fn(), fileModel.id);
    const select = await screen.findByLabelText("Model");
    await waitFor(() => expect(select).toHaveValue(fileModel.id));
    expect(
      within(select).getByRole("group", { name: "Setups" }),
    ).toBeInTheDocument();
    expect(
      within(
        within(select).getByRole("group", { name: "Your files" }),
      ).getByRole("option", { name: "realisticVision.safetensors" }),
    ).toBeInTheDocument();
    expect(
      await screen.findByText("Model family: Stable Diffusion 1.5"),
    ).toBeVisible();
    expect(await screen.findByRole("radio", { name: /Square/ })).toBeChecked();
    fireEvent.change(screen.getByLabelText("Prompt"), {
      target: { value: "a lighthouse" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Generate" }));
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("enqueue_generation", {
        input: {
          modelId: fileModel.id,
          prompt: "a lighthouse",
          negativePrompt: "",
          settings: sd15Options.defaults,
          seed: null,
        },
      }),
    );
    expect(invokeMock).toHaveBeenCalledWith("estimate_model_fit", {
      queries: [
        {
          architecture: "stable-diffusion-1.5",
          weightBytes: 2_132_625_894,
          width: 512,
          height: 512,
        },
      ],
    });
  });

  it("fixes guidance and skips the negative prompt for models without guidance", async () => {
    mockCore({}, optionsResponse({ files: [fluxModel] }));
    renderCreate(vi.fn(), fluxModel.id);
    const select = await screen.findByLabelText("Model");
    await waitFor(() => expect(select).toHaveValue(fluxModel.id));
    fireEvent.click(screen.getByText("Advanced"));
    const guidance = screen.getByLabelText("Guidance (CFG)");
    await waitFor(() => expect(guidance).toHaveValue(1));
    expect(guidance).toHaveAttribute("readonly");
    expect(screen.getByText("Fixed at 1 for this model.")).toBeVisible();
    expect(screen.getByLabelText("Negative prompt")).toBeDisabled();
    expect(
      screen.getByText("This model doesn't use a negative prompt."),
    ).toBeVisible();

    fireEvent.change(screen.getByLabelText("Prompt"), {
      target: { value: "a lighthouse" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Generate" }));
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("enqueue_generation", {
        input: {
          modelId: fluxModel.id,
          prompt: "a lighthouse",
          negativePrompt: "",
          settings: fluxModel.options.defaults,
          seed: null,
        },
      }),
    );
  });

  it("keeps a typed negative prompt out of models that ignore it", async () => {
    mockCore({}, optionsResponse({ files: [fluxModel] }));
    renderCreate();
    fireEvent.click(await screen.findByText("Advanced"));
    fireEvent.change(screen.getByLabelText("Negative prompt"), {
      target: { value: "blurry" },
    });
    fireEvent.change(screen.getByLabelText("Model"), {
      target: { value: fluxModel.id },
    });
    expect(screen.getByLabelText("Negative prompt")).toBeDisabled();
    expect(screen.getByRole("button", { name: "Generate" })).toBeDisabled();
    fireEvent.change(screen.getByLabelText("Steps"), {
      target: { value: "4" },
    });
    fireEvent.change(screen.getByLabelText("Guidance (CFG)"), {
      target: { value: "1" },
    });
    fireEvent.change(screen.getByLabelText("Sampler"), {
      target: { value: "euler" },
    });
    fireEvent.change(screen.getByLabelText("Prompt"), {
      target: { value: "a lighthouse" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Generate" }));
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith(
        "enqueue_generation",
        expect.objectContaining({
          input: expect.objectContaining({ negativePrompt: "" }),
        }),
      ),
    );
    fireEvent.change(screen.getByLabelText("Model"), {
      target: { value: setupModel("ready").id },
    });
    expect(screen.getByLabelText("Negative prompt")).toHaveValue("blurry");
  });

  it("starts with a ready file and keeps missing setups visible with generation blocked", async () => {
    mockCore(
      {},
      optionsResponse({ readiness: "needs_files", files: [fileModel] }),
    );
    renderCreate();
    const select = await screen.findByLabelText("Model");
    expect(select).toHaveValue(fileModel.id);
    expect(
      within(select).getByRole("group", { name: "Setups" }),
    ).toBeInTheDocument();
    fireEvent.change(select, {
      target: { value: setupModel("needs_files").id },
    });
    expect(
      screen.getByText(
        "Download this setup's files in Models before creating images.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Generate" })).toBeDisabled();
    expect(screen.queryByRole("button", { name: "Manage setups" })).toBeNull();
  });

  it("activates a saved setup revision and restores its defaults without saving temporary overrides", async () => {
    const adapter = {
      sha256: "c".repeat(64),
      displayName: "Portrait LoRA",
      family: "stable-diffusion-1.5",
      sizeBytes: 1024,
      available: true,
    };
    const configuration: CustomSetup = {
      name: "Portrait setup",
      profile: { kind: "family", id: "stable-diffusion-1-5", revision: 1 },
      files: [{ slot: "checkpoint", sha256: "b".repeat(64) }],
      loras: [{ sha256: adapter.sha256, weight: 0.8 }],
      defaults: {
        ...sd15Options.defaults,
        sampler: "euler_a",
        scheduler: "normal",
      },
      prompts: [],
    };
    const updated = {
      ...configuration,
      defaults: { ...configuration.defaults, steps: 32 },
    };
    const revision = 2;
    const customModel = () => ({
      ...setupModel("ready"),
      id: `custom:portraits:${revision}`,
      displayName: configuration.name,
      settings: { kind: "setup", id: "custom:portraits", revision },
      components: [],
      defaultLoras: [
        { ...configuration.loras[0], displayName: adapter.displayName },
      ],
      options: {
        ...sd15Options,
        defaults: updated.defaults,
      },
    });
    mockCore({
      get_generation_options: () => ({
        ...optionsResponse(),
        models: [setupModel("ready"), customModel()],
        loras: [adapter],
      }),
    });
    const onOpenModels = vi.fn();
    renderCreate(onOpenModels, "custom:portraits:2");
    const model = await screen.findByLabelText("Model");
    await waitFor(() => expect(model).toHaveValue("custom:portraits:2"));
    expect(screen.queryByRole("button", { name: "Manage setups" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Portrait setup" }));
    expect(onOpenModels).toHaveBeenCalledWith("custom:portraits:2");
    openAdvanced();
    expect(screen.getByLabelText("Steps")).toHaveValue(32);
    fireEvent.change(screen.getByLabelText("Steps"), {
      target: { value: "40" },
    });
    expect(
      screen.queryByRole("button", { name: "Use saved defaults" }),
    ).toBeNull();
    const weight = screen.getByLabelText("Weight for Portrait LoRA");
    fireEvent.change(weight, { target: { value: "0.3" } });
    fireEvent.click(
      screen.getByRole("button", { name: "Reset to recommended settings" }),
    );
    expect(screen.getByLabelText("Steps")).toHaveValue(32);
    expect(weight).toHaveValue(0.8);
    expect(
      invokeMock.mock.calls.filter(
        ([command]) => command === "save_custom_setup",
      ),
    ).toHaveLength(0);
    fireEvent.change(screen.getByLabelText("Prompt"), {
      target: { value: "portrait in daylight" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Generate" }));
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("enqueue_generation", {
        input: expect.objectContaining({
          modelId: "custom:portraits:2",
          settings: updated.defaults,
          loras: configuration.loras,
        }),
      }),
    );
  });

  it("blocks a setup edited in Models until a current revision is explicitly selected", async () => {
    let revision = 1;
    mockCore({
      get_generation_options: () => ({
        ...optionsResponse(),
        models: [
          setupModel("ready"),
          {
            ...setupModel("ready"),
            id: `custom:portraits:${revision}`,
            displayName: "Portrait setup",
            settings: { kind: "setup", id: "custom:portraits", revision },
            options: {
              ...sd15Options,
              defaults: {
                ...sd15Options.defaults,
                steps: revision === 1 ? 20 : 32,
              },
            },
          },
        ],
      }),
    });
    const props = {
      preferredModelId: "custom:portraits:1",
      onOpenModels: vi.fn(),
    };
    const view = render(<Create {...props} active />);
    await waitFor(() =>
      expect(screen.getByLabelText("Model")).toHaveValue("custom:portraits:1"),
    );
    fireEvent.change(screen.getByLabelText("Prompt"), {
      target: { value: "portrait in daylight" },
    });
    view.rerender(<Create {...props} active={false} />);
    revision = 2;
    view.rerender(<Create {...props} active />);
    expect(
      await screen.findByText(
        "This saved setup changed or was deleted. Select a current setup before generating.",
      ),
    ).toBeVisible();
    expect(screen.getByLabelText("Model")).toHaveValue("custom:portraits:1");
    expect(screen.getByRole("button", { name: "Generate" })).toBeDisabled();
    fireEvent.change(screen.getByLabelText("Model"), {
      target: { value: "custom:portraits:2" },
    });
    expect(screen.getByRole("button", { name: "Generate" })).toBeEnabled();
    openAdvanced();
    expect(screen.getByLabelText("Steps")).toHaveValue(32);
  });

  it("records trials queued from Models while Create is inactive", async () => {
    const trial = job({
      id: "setup-trial",
      status: "queued",
      spec: { ...job().spec, prompt: "portrait trial from Models" },
    });
    mockCore({
      list_generation_jobs: () => ({ apiVersion: "1.0", jobs: [trial] }),
    });
    const props = { preferredModelId: null, onOpenModels: vi.fn() };
    const view = render(<Create {...props} active={false} />);
    view.rerender(
      <Create {...props} active={false} queuedSetupTrial={trial} />,
    );
    view.rerender(<Create {...props} active queuedSetupTrial={trial} />);
    expect(
      await screen.findByRole("button", {
        name: /portrait trial from Models.*Waiting in queue/,
      }),
    ).toHaveAttribute("aria-pressed", "true");
  });

  it("explains a model file that fails to load and keeps it retryable", async () => {
    mockCore({}, optionsResponse({ files: [fileModel] }));
    renderCreate();
    await screen.findByLabelText("Model");
    emit(
      job({
        id: "gen-load",
        status: "failed",
        spec: {
          ...job().spec,
          settings: { kind: "family", id: "stable-diffusion-1-5", revision: 1 },
          modelDisplayName: "realisticVision.safetensors",
        },
        failure: {
          code: "model_load_failed",
          message: "DM Studio couldn't load this model file.",
          recovery:
            "The file may be damaged, incomplete, or a variant the image engine doesn't support. Choose another model, or remove the file in Models and download or import it again.",
          details: "model_load_failed: new_sd_ctx failed",
        },
      }),
    );
    const result = screen.getByRole("region", { name: "Result" });
    expect(
      within(result).getByText("DM Studio couldn't load this model file."),
    ).toBeVisible();
    expect(within(result).getByText(/Choose another model/)).toBeVisible();
    expect(
      within(result).getByRole("button", {
        name: "Retry with the same settings",
      }),
    ).toBeEnabled();
    expect(screen.getByLabelText("Model")).toBeEnabled();
  });

  it("validates the prompt and seed before calling the core", async () => {
    mockCore();
    renderCreate();
    const generate = await screen.findByRole("button", { name: "Generate" });
    await waitFor(() => expect(generate).toBeEnabled());
    fireEvent.click(generate);
    expect(
      screen.getByText("Describe the image you want to create."),
    ).toBeVisible();
    fireEvent.change(screen.getByLabelText("Prompt"), {
      target: { value: "kite" },
    });
    fireEvent.click(screen.getByLabelText("Random seed"));
    fireEvent.change(screen.getByLabelText("Seed"), {
      target: { value: "-1" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Generate" }));
    expect(
      screen.getByText(/Seed must be a whole number from 0 to 4294967295/),
    ).toBeVisible();
    expect(screen.getByText("Advanced").closest("details")).toHaveAttribute(
      "open",
    );
    expect(invokeMock).not.toHaveBeenCalledWith(
      "enqueue_generation",
      expect.anything(),
    );
  });

  it("shows core rejections next to Generate", async () => {
    mockCore({
      enqueue_generation: () => {
        throw "Image size must be 256–1024 pixels.";
      },
    });
    renderCreate();
    fireEvent.change(await screen.findByLabelText("Prompt"), {
      target: { value: "kite" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Generate" }));
    expect(
      await screen.findByText("Image size must be 256–1024 pixels."),
    ).toBeVisible();
  });

  it("blocks Generate beside the action when the runtime is unavailable", async () => {
    mockCore({}, optionsResponse({ runtime: false }));
    renderCreate();
    const blocker = await screen.findByRole("alert");
    expect(blocker).toHaveTextContent(
      "The image engine isn't installed on this device yet.",
    );
    expect(blocker).toHaveTextContent("Build the local inference worker");
    expect(screen.getByRole("button", { name: "Generate" })).toBeDisabled();
  });

  it("points to Models when no setup is ready", async () => {
    mockCore({}, optionsResponse({ readiness: "needs_files" }));
    const onOpenModels = renderCreate();
    expect(
      await screen.findByText("No model is ready to create with yet."),
    ).toBeVisible();
    expect(
      screen.getByText(/Download the Stable Diffusion 1\.5 setup's files/),
    ).toBeVisible();
    expect(screen.queryByLabelText("Prompt")).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: /Go to Models/ }));
    expect(onOpenModels).toHaveBeenCalled();
  });

  it("cancels running jobs and shows the stopping state", async () => {
    const running = job({ status: "running", step: 3, totalSteps: 20 });
    mockCore({
      list_generation_jobs: () => ({ apiVersion: "1.0", jobs: [running] }),
      cancel_generation: (args) => ({
        apiVersion: "1.0",
        job: {
          ...running,
          id: args.id as string,
          updateSequence: 1,
          cancelRequested: true,
        },
      }),
    });
    renderCreate();
    const result = await screen.findByRole("region", { name: "Result" });
    fireEvent.click(
      await within(result).findByRole("button", { name: "Cancel" }),
    );
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("cancel_generation", {
        id: "gen-1",
      }),
    );
    expect(await within(result).findByText("Stopping…")).toBeVisible();
    expect(
      within(result).getByRole("button", { name: "Cancel" }),
    ).toBeDisabled();
    emit({
      ...running,
      updateSequence: 2,
      status: "cancelled",
      cancelRequested: true,
    });
    expect(within(result).getByText("Cancelled")).toBeVisible();
    expect(
      within(result).getByRole("button", {
        name: "Retry with the same settings",
      }),
    ).toBeEnabled();
  });

  it("explains worker failures with recovery steps and retries them", async () => {
    const failed = job({
      status: "failed",
      step: 1,
      totalSteps: 20,
      failure: {
        code: "worker_crashed",
        message: "The image engine stopped unexpectedly.",
        recovery: "Retry — DM Studio restarts the engine automatically.",
        details: "worker exited unexpectedly with status 9",
      },
    });
    mockCore({
      list_generation_jobs: () => ({ apiVersion: "1.0", jobs: [failed] }),
      retry_generation: () => ({
        apiVersion: "1.0",
        job: job({ id: "gen-2", retryOf: "gen-1" }),
      }),
    });
    renderCreate();
    const result = await screen.findByRole("region", { name: "Result" });
    const alert = await within(result).findByRole("alert");
    expect(alert).toHaveTextContent("The image engine stopped unexpectedly.");
    expect(alert).toHaveTextContent("Retry — DM Studio restarts the engine");
    expect(within(alert).getByText("Technical details")).toBeVisible();
    fireEvent.click(
      within(result).getByRole("button", {
        name: "Retry with the same settings",
      }),
    );
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("retry_generation", {
        id: "gen-1",
      }),
    );
    expect(await within(result).findByText("Waiting in queue")).toBeVisible();
    const queue = screen.getByRole("region", { name: "Generation queue" });
    expect(within(queue).getAllByRole("listitem")).toHaveLength(2);
  });

  it("reuses a finished job's seed and lets the queue select earlier jobs", async () => {
    const first = job({
      status: "completed",
      outputPath: "/outputs/gen-1.png",
    });
    const second = job({
      id: "gen-2",
      status: "queued",
      spec: { ...job().spec, prompt: "second idea", seed: 99 },
    });
    mockCore({
      list_generation_jobs: () => ({
        apiVersion: "1.0",
        jobs: [first, second],
      }),
    });
    renderCreate();
    const result = await screen.findByRole("region", { name: "Result" });
    expect(await within(result).findByText("Waiting in queue")).toBeVisible();
    const queue = screen.getByRole("region", { name: "Generation queue" });
    fireEvent.click(
      within(queue).getByRole("button", { name: /a red paper kite/ }),
    );
    expect(
      await within(result).findByAltText("Generated image: a red paper kite"),
    ).toBeVisible();
    fireEvent.click(within(result).getByRole("button", { name: "Reuse seed" }));
    expect(screen.getByLabelText("Random seed")).not.toBeChecked();
    expect(screen.getByLabelText("Seed")).toHaveValue("1234");
  });

  it("offers a retry when settings cannot be loaded", async () => {
    let fail = true;
    mockCore({
      get_generation_options: () => {
        if (fail) throw "The desktop core is busy.";
        return optionsResponse();
      },
    });
    renderCreate();
    expect(await screen.findByText("The desktop core is busy.")).toBeVisible();
    fail = false;
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(await screen.findByLabelText("Prompt")).toBeVisible();
  });

  it("loads a gallery re-run into the form with its seed and waits for Generate", async () => {
    const request = {
      modelId: fileModel.id,
      prompt: "a lighthouse at night",
      negativePrompt: "blurry",
      settings: {
        width: 768,
        height: 512,
        steps: 30,
        cfgScale: 6.5,
        sampler: "dpmpp2m" as const,
        scheduler: "karras" as const,
      },
      seed: 4321,
    };
    const rerun = { ...request, imageName: "gen-2-1.png", nonce: 1 };
    mockCore(
      {
        check_gallery_rerun: () => ({
          apiVersion: "1.0",
          name: rerun.imageName,
          status: "ready",
          differences: [],
          request,
        }),
      },
      optionsResponse({ files: [fileModel] }),
    );
    render(
      <Create
        active
        onOpenModels={vi.fn()}
        preferredModelId={null}
        rerun={rerun}
      />,
    );
    await openNotes();
    expect(
      screen.getByText(/Settings loaded from a saved image/),
    ).toBeVisible();
    expect(screen.getByLabelText("Model")).toHaveValue(fileModel.id);
    expect(screen.getByLabelText("Prompt")).toHaveValue(
      "a lighthouse at night",
    );
    expect(screen.getByLabelText("Negative prompt")).toHaveValue("blurry");
    expect(screen.getByLabelText("Steps")).toHaveValue(30);
    expect(screen.getByLabelText("Guidance (CFG)")).toHaveValue(6.5);
    expect(screen.getByLabelText("Sampler")).toHaveValue("dpmpp2m");
    expect(screen.getByLabelText("Scheduler")).toHaveValue("karras");
    expect(screen.getByLabelText("Random seed")).not.toBeChecked();
    expect(screen.getByLabelText("Seed")).toHaveValue("4321");
    expect(screen.getByRole("radio", { name: /Landscape/ })).toBeChecked();
    expect(screen.getByText("Advanced").closest("details")).toHaveAttribute(
      "open",
    );
    expect(invokeMock).toHaveBeenCalledWith("check_gallery_rerun", {
      name: rerun.imageName,
    });
    expect(invokeMock).not.toHaveBeenCalledWith(
      "enqueue_generation",
      expect.anything(),
    );

    fireEvent.click(screen.getByRole("button", { name: "Generate" }));
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("enqueue_generation", {
        input: {
          modelId: fileModel.id,
          prompt: "a lighthouse at night",
          negativePrompt: "blurry",
          settings: rerun.settings,
          seed: 4321,
        },
      }),
    );
    expect(
      screen.queryByText(/Settings loaded from a saved image/),
    ).not.toBeInTheDocument();
  });

  it("refreshes a re-run and warns when the available model changed after Gallery", async () => {
    const recorded = {
      modelId: fileModel.id,
      prompt: "a lighthouse at night",
      negativePrompt: "blurry",
      settings: {
        width: 768,
        height: 512,
        steps: 30,
        cfgScale: 6.5,
        sampler: "dpmpp2m" as const,
        scheduler: "karras" as const,
      },
      seed: 7,
    };
    const rerun = { ...recorded, imageName: "gen-3.png", nonce: 1 };
    const replacement = {
      ...recorded,
      modelId: fluxModel.id,
      negativePrompt: "",
      settings: {
        ...fluxModel.options.defaults,
        sampler: "euler" as const,
        scheduler: "normal" as const,
      },
    };
    mockCore(
      {
        check_gallery_rerun: () => ({
          apiVersion: "1.0",
          name: rerun.imageName,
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
            {
              code: "negative_prompt_unavailable",
              blocking: false,
              message: "The saved negative prompt won't be used.",
            },
          ],
          request: replacement,
        }),
      },
      optionsResponse({ readiness: "needs_files", files: [fluxModel] }),
    );
    render(
      <Create
        active
        onOpenModels={vi.fn()}
        preferredModelId={null}
        rerun={rerun}
      />,
    );
    await openNotes();
    expect(screen.getByText(/Re-run will use FLUX\.1 schnell/)).toBeVisible();
    expect(screen.getByText(/using model defaults/)).toBeVisible();
    expect(
      screen.getByText(/saved negative prompt won't be used/),
    ).toBeVisible();
    expect(screen.getByLabelText("Model")).toHaveValue(fluxModel.id);
    expect(screen.getByLabelText("Prompt")).toHaveValue(
      "a lighthouse at night",
    );
    expect(screen.getByLabelText("Steps")).toHaveValue(4);
    expect(screen.getByLabelText("Guidance (CFG)")).toHaveValue(1);
    expect(screen.getByLabelText("Negative prompt")).toBeDisabled();
    expect(screen.getByLabelText("Seed")).toHaveValue("7");
    expect(invokeMock).toHaveBeenCalledWith("check_gallery_rerun", {
      name: rerun.imageName,
    });
    expect(invokeMock).not.toHaveBeenCalledWith(
      "enqueue_generation",
      expect.anything(),
    );
  });

  it("surfaces a re-run that becomes blocked before Create loads it", async () => {
    const rerun = {
      nonce: 1,
      imageName: "gen-3.png",
      modelId: fileModel.id,
      prompt: "a lighthouse at night",
      negativePrompt: "",
      settings: {
        ...sd15Options.defaults,
        sampler: "euler_a" as const,
        scheduler: "normal" as const,
      },
      seed: 7,
    };
    mockCore({
      check_gallery_rerun: () => ({
        apiVersion: "1.0",
        name: rerun.imageName,
        status: "blocked",
        differences: [
          {
            code: "model_missing",
            blocking: true,
            message: "No model is ready; return to Models and try again.",
          },
        ],
        request: null,
      }),
    });
    render(
      <Create
        active
        onOpenModels={vi.fn()}
        preferredModelId={null}
        rerun={rerun}
      />,
    );
    expect(await screen.findByText(/No model is ready/)).toBeVisible();
    expect(screen.getByLabelText("Prompt")).toHaveValue(
      "a lighthouse at night",
    );
    expect(
      screen.queryByText(/Settings loaded from a saved image/),
    ).not.toBeInTheDocument();
  });

  it("does not silently use a different model when returning to Create", async () => {
    let fileReady = true;
    const request = {
      modelId: fileModel.id,
      prompt: "a lighthouse at night",
      negativePrompt: "",
      settings: {
        ...sd15Options.defaults,
        sampler: "euler_a" as const,
        scheduler: "normal" as const,
      },
      seed: 7,
    };
    const rerun = { ...request, imageName: "gen-3.png", nonce: 1 };
    mockCore({
      get_generation_options: () =>
        optionsResponse({ files: fileReady ? [fileModel] : [] }),
      check_gallery_rerun: () => ({
        apiVersion: "1.0",
        name: rerun.imageName,
        status: "ready",
        differences: [],
        request,
      }),
    });
    const onOpenModels = vi.fn();
    const view = render(
      <Create
        active
        onOpenModels={onOpenModels}
        preferredModelId={null}
        rerun={rerun}
      />,
    );
    await openNotes();
    expect(
      screen.getByText(/Settings loaded from a saved image/),
    ).toBeVisible();
    expect(screen.getByLabelText("Model")).toHaveValue(fileModel.id);

    view.rerender(
      <Create
        active={false}
        onOpenModels={onOpenModels}
        preferredModelId={null}
        rerun={rerun}
      />,
    );
    fileReady = false;
    view.rerender(
      <Create
        active
        onOpenModels={onOpenModels}
        preferredModelId={null}
        rerun={rerun}
      />,
    );
    expect(
      await screen.findByText(/model loaded from Gallery is no longer ready/),
    ).toBeVisible();
    expect(screen.getByRole("button", { name: "Generate" })).toBeDisabled();
    expect(screen.getByLabelText("Prompt")).toHaveValue(
      "a lighthouse at night",
    );
    fireEvent.change(screen.getByLabelText("Prompt"), {
      target: { value: "a different request" },
    });
    expect(screen.getByRole("button", { name: "Generate" })).toBeEnabled();
  });

  it("blocks when the refreshed check and available model list disagree", async () => {
    const request = {
      modelId: fileModel.id,
      prompt: "a lighthouse at night",
      negativePrompt: "",
      settings: {
        ...sd15Options.defaults,
        sampler: "euler_a" as const,
        scheduler: "normal" as const,
      },
      seed: 7,
    };
    const rerun = { ...request, imageName: "gen-3.png", nonce: 1 };
    mockCore({
      check_gallery_rerun: () => ({
        apiVersion: "1.0",
        name: rerun.imageName,
        status: "ready",
        differences: [],
        request,
      }),
    });
    render(
      <Create
        active
        onOpenModels={vi.fn()}
        preferredModelId={null}
        rerun={rerun}
      />,
    );
    expect(
      await screen.findByText(/Models changed while this image/),
    ).toBeVisible();
    expect(screen.getByRole("button", { name: "Generate" })).toBeDisabled();
    expect(invokeMock).not.toHaveBeenCalledWith(
      "enqueue_generation",
      expect.anything(),
    );
  });

  it("requires a new session after an unverified Gallery re-run", async () => {
    const request = {
      modelId: fileModel.id,
      prompt: "a lighthouse at night",
      negativePrompt: "",
      settings: {
        ...sd15Options.defaults,
        sampler: "euler_a" as const,
        scheduler: "normal" as const,
      },
      seed: 7,
    };
    const rerun = { ...request, imageName: "gen-3.png", nonce: 1 };
    mockCore({
      check_gallery_rerun: () => ({
        apiVersion: "1.0",
        name: rerun.imageName,
        status: "blocked",
        differences: [
          {
            code: "model_missing",
            blocking: true,
            message: "No model was ready during the re-run check.",
          },
        ],
        request: null,
      }),
    });
    const onOpenModels = vi.fn();
    const view = render(
      <Create
        active
        onOpenModels={onOpenModels}
        preferredModelId={null}
        rerun={rerun}
      />,
    );
    expect(await screen.findByText(/No model was ready/)).toBeVisible();
    expect(screen.getByRole("button", { name: "Generate" })).toBeDisabled();
    view.rerender(
      <Create
        active
        onOpenModels={onOpenModels}
        preferredModelId="setup:stable-diffusion-1-5"
        rerun={rerun}
      />,
    );
    expect(screen.getByRole("button", { name: "Generate" })).toBeDisabled();
    expect(
      screen.getByText(/start a New Session before generating/),
    ).toBeVisible();
    fireEvent.click(screen.getByRole("button", { name: "+ New Session" }));
    expect(screen.getByRole("button", { name: "Generate" })).toBeEnabled();
    expect(screen.queryByText(/No model was ready/)).not.toBeInTheDocument();
  });

  it("ignores an older pending re-run check after a newer image is selected", async () => {
    const pending = deferred<unknown>();
    const settings = {
      ...sd15Options.defaults,
      sampler: "euler_a" as const,
      scheduler: "normal" as const,
    };
    const first = {
      nonce: 1,
      imageName: "old.png",
      modelId: "setup:stable-diffusion-1-5",
      prompt: "old image",
      negativePrompt: "",
      settings,
      seed: 1,
    };
    const second = {
      ...first,
      nonce: 2,
      imageName: "new.png",
      prompt: "new image",
      seed: 2,
    };
    const result = (imageName: string, prompt: string, seed: number) => ({
      apiVersion: "1.0",
      name: imageName,
      status: "ready",
      differences: [],
      request: {
        modelId: first.modelId,
        prompt,
        negativePrompt: "",
        settings,
        seed,
      },
    });
    mockCore({
      check_gallery_rerun: ({ name }) =>
        name === first.imageName
          ? pending.promise
          : result(second.imageName, second.prompt, second.seed),
    });
    const onOpenModels = vi.fn();
    const view = render(
      <Create
        active
        onOpenModels={onOpenModels}
        preferredModelId={null}
        rerun={first}
      />,
    );
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("check_gallery_rerun", {
        name: first.imageName,
      }),
    );
    const generateWhilePending = screen.queryByRole("button", {
      name: "Generate",
    });
    if (generateWhilePending) expect(generateWhilePending).toBeDisabled();

    view.rerender(
      <Create
        active
        onOpenModels={onOpenModels}
        preferredModelId={null}
        rerun={second}
      />,
    );
    await waitFor(() =>
      expect(screen.getByLabelText("Prompt")).toHaveValue("new image"),
    );
    await act(async () => {
      pending.resolve(result(first.imageName, first.prompt, first.seed));
      await pending.promise;
    });
    expect(screen.getByLabelText("Prompt")).toHaveValue("new image");
    expect(screen.getByLabelText("Seed")).toHaveValue("2");
  });

  it("labels every job state plainly", () => {
    expect(jobStatusLabel(job())).toBe("Waiting in queue");
    expect(jobStatusLabel(job({ status: "running" }))).toBe("Preparing image…");
    expect(
      jobStatusLabel(job({ status: "running", stage: "checking_model" })),
    ).toBe("Checking model file…");
    expect(
      jobStatusLabel(job({ status: "running", stage: "loading_model" })),
    ).toBe("Loading model…");
    expect(jobStatusLabel(job({ status: "running", stage: "preparing" }))).toBe(
      "Preparing image…",
    );
    expect(
      jobStatusLabel(job({ status: "running", step: 2, totalSteps: 20 })),
    ).toBe("Step 2 of 20");
    expect(
      jobStatusLabel(job({ status: "running", step: 20, totalSteps: 20 })),
    ).toBe("Finishing image…");
    expect(
      jobStatusLabel(job({ status: "running", cancelRequested: true })),
    ).toBe("Stopping…");
    expect(jobStatusLabel(job({ status: "completed" }))).toBe("Done");
    expect(jobStatusLabel(job({ status: "failed" }))).toBe("Failed");
    expect(jobStatusLabel(job({ status: "cancelled" }))).toBe("Cancelled");
  });
});
