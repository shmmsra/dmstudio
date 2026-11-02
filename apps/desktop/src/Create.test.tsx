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
import Create, { jobStatusLabel } from "./Create";
import type { GenerationJob } from "./core";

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
  schedulers: ["normal", "karras", "exponential", "sgm_uniform"],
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
  response = optionsResponse(),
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
) {
  render(
    <Create
      active
      onOpenModels={onOpenModels}
      preferredModelId={preferredModelId}
    />,
  );
  return onOpenModels;
}

describe("Create", () => {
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
  beforeEach(() => {
    invokeMock.mockReset();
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
      await screen.findByText(
        "Uses the Stable Diffusion 1.5 setup's settings.",
      ),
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

    emit(job({ status: "running", totalSteps: 20 }));
    expect(within(result).getByText("Loading model…")).toBeVisible();
    emit(job({ status: "running", step: 5, totalSteps: 20, previewStep: 5 }));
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

    emit(
      job({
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
    expect(within(result).getByText("1234")).toBeVisible();
    expect(
      within(result).queryByRole("button", { name: "Cancel" }),
    ).not.toBeInTheDocument();
  });

  it("sends advanced overrides, a chosen size, and a fixed seed", async () => {
    mockCore();
    renderCreate();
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
      await screen.findByText(
        "Uses the Stable Diffusion 1.5 default settings (revision 1).",
      ),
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
  });

  it("shows only ready files when no setup is ready", async () => {
    mockCore(
      {},
      optionsResponse({ readiness: "needs_files", files: [fileModel] }),
    );
    renderCreate();
    const select = await screen.findByLabelText("Model");
    expect(select).toHaveValue(fileModel.id);
    expect(
      within(select).queryByRole("group", { name: "Setups" }),
    ).not.toBeInTheDocument();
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
        job: { ...running, id: args.id as string, cancelRequested: true },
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
    emit({ ...running, status: "cancelled", cancelRequested: true });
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
    mockCore({}, optionsResponse({ files: [fileModel] }));
    const rerun = {
      nonce: 1,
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
    render(
      <Create
        active
        onOpenModels={vi.fn()}
        preferredModelId={null}
        rerun={rerun}
      />,
    );
    expect(
      await screen.findByText(/Settings loaded from a saved image/),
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

  it("never substitutes another model when a re-run's model is no longer ready", async () => {
    mockCore();
    render(
      <Create
        active
        onOpenModels={vi.fn()}
        preferredModelId={null}
        rerun={{
          nonce: 1,
          modelId: fileModel.id,
          prompt: "a lighthouse at night",
          negativePrompt: "",
          settings: sd15Options.defaults as never,
          seed: 7,
        }}
      />,
    );
    expect(
      await screen.findByText(
        "The model this image used is no longer ready to create with. Check it in Models.",
      ),
    ).toBeVisible();
    expect(screen.getByLabelText("Model")).toHaveValue(
      "setup:stable-diffusion-1-5",
    );
    expect(screen.getByLabelText("Prompt")).toHaveValue("");
    expect(
      screen.queryByText(/Settings loaded from a saved image/),
    ).not.toBeInTheDocument();
  });

  it("labels every job state plainly", () => {
    expect(jobStatusLabel(job())).toBe("Waiting in queue");
    expect(jobStatusLabel(job({ status: "running" }))).toBe("Loading model…");
    expect(
      jobStatusLabel(job({ status: "running", step: 2, totalSteps: 20 })),
    ).toBe("Step 2 of 20");
    expect(
      jobStatusLabel(job({ status: "running", cancelRequested: true })),
    ).toBe("Stopping…");
    expect(jobStatusLabel(job({ status: "completed" }))).toBe("Done");
    expect(jobStatusLabel(job({ status: "failed" }))).toBe("Failed");
    expect(jobStatusLabel(job({ status: "cancelled" }))).toBe("Cancelled");
  });
});
