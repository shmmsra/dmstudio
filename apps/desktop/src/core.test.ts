import { beforeEach, describe, expect, it, vi } from "vitest";
import { invoke } from "./diagnostics";
import {
  getCivitaiVersionExamples,
  getCivitaiModel,
  checkGalleryRerun,
  listGalleryImages,
  getGalleryImageUrl,
  CivitaiVisibilityError,
  getHuggingFaceModel,
  getDependencyPlan,
  getSetupEditor,
  getGenerationOptions,
  listModelBookmarks,
  listDownloadJobs,
  prepareCivitaiExampleRerun,
  pickGenerationSourceImage,
  saveGenerationMask,
  resolveCivitaiExampleRerun,
  searchCivitaiModels,
  searchCivitaiLoras,
  searchHuggingFaceModels,
  setModelBookmark,
  syncGalleryImages,
  withSourceImage,
  MatureCatalogHiddenError,
  type CivitaiExampleImage,
  type CivitaiModel,
  type CivitaiVersion,
  type GenerationModel,
  type ModelBookmark,
} from "./core";

vi.mock("./diagnostics", () => ({ invoke: vi.fn() }));

const invokeMock = vi.mocked(invoke);
const checkpointSha = "a".repeat(64);

it("accepts older setups without descriptions and rejects malformed preview metadata", async () => {
  const configuration = {
    name: "Portraits",
    profile: { kind: "family", id: "sd15", revision: 1 },
    files: [{ slot: "checkpoint", sha256: checkpointSha }],
    loras: [],
    defaults: {
      width: 512,
      height: 512,
      steps: 20,
      cfgScale: 7,
      sampler: "euler_a",
      scheduler: "normal",
    },
    prompts: [],
  };
  const response = (metadata: Record<string, unknown>) => ({
    apiVersion: "1.0",
    templates: [],
    setups: [
      {
        id: "local",
        revision: 1,
        configuration: { ...configuration, ...metadata },
      },
    ],
  });
  invokeMock.mockResolvedValueOnce(response({}));
  expect((await getSetupEditor()).setups[0].configuration.name).toBe(
    "Portraits",
  );
  invokeMock.mockResolvedValueOnce(
    response({ subtitle: "Daylight", description: "Saved notes" }),
  );
  expect((await getSetupEditor()).setups[0].configuration.description).toBe(
    "Saved notes",
  );
  invokeMock.mockResolvedValueOnce(
    response({
      files: [
        { slot: "llm", sha256: "b".repeat(64) },
        { slot: "llm-vision", sha256: "c".repeat(64) },
        { slot: "tokenizer", sha256: "d".repeat(64) },
      ],
    }),
  );
  expect(
    (await getSetupEditor()).setups[0].configuration.files.map(
      (file) => file.slot,
    ),
  ).toEqual(["llm", "llm-vision", "tokenizer"]);
  for (const metadata of [
    { subtitle: 123 },
    { description: { html: "invalid" } },
  ]) {
    invokeMock.mockResolvedValueOnce(response(metadata));
    await expect(getSetupEditor()).rejects.toThrow();
  }
});

it("accepts setup plans with LLM, vision, and tokenizer components", async () => {
  invokeMock.mockResolvedValueOnce({
    apiVersion: "1.0",
    plan: {
      recipeId: "moss-image-base",
      recipeRevision: 1,
      architecture: "moss-image",
      status: "ready_to_download",
      components: ["text-encoder-llm", "vision-encoder-llm", "tokenizer"].map(
        (role, index) => ({
          requirementId: `component-${index}`,
          role,
          status: "downloadable",
          source: null,
          sizeBytes: null,
          localSha256: null,
          explanation: "Pinned file required.",
        }),
      ),
      unresolved: [],
    },
  });
  const plan = await getDependencyPlan("moss-image-base");
  expect(plan.plan.components.map((component) => component.role)).toEqual([
    "text-encoder-llm",
    "vision-encoder-llm",
    "tokenizer",
  ]);
});

describe("download source identity", () => {
  it("retains exact file identity and rejects malformed source contracts", async () => {
    const job = {
      id: "c".repeat(64),
      displayName: "model.safetensors",
      kind: "hugging_face_file",
      status: "downloading",
      receivedBytes: 128,
      totalBytes: 1024,
      error: null,
      source: {
        kind: "huggingface",
        modelId: "owner/model",
        revision: "b".repeat(40),
        filePath: "weights/model.safetensors",
        sha256: checkpointSha,
      },
    };
    invokeMock.mockResolvedValueOnce({ apiVersion: "1.0", jobs: [job] });
    expect((await listDownloadJobs()).jobs[0].source).toEqual(job.source);
    for (const source of [
      { ...job.source, revision: "main" },
      { ...job.source, sha256: "invalid" },
      {
        kind: "civitai",
        modelId: "42",
        versionId: 1,
        fileId: -1,
        sha256: checkpointSha,
      },
    ]) {
      invokeMock.mockResolvedValueOnce({
        apiVersion: "1.0",
        jobs: [{ ...job, source }],
      });
      await expect(listDownloadJobs()).rejects.toThrow();
    }
  });
});

describe("Gallery folder synchronization", () => {
  it("uses owned blob URLs for thumbnails and full-resolution previews", async () => {
    const bytes = new Uint8Array([137, 80, 78, 71]);
    invokeMock.mockResolvedValue(bytes.buffer);
    await expect(getGalleryImageUrl("saved.png", true)).resolves.toMatch(
      /^blob:/,
    );
    expect(invokeMock).toHaveBeenLastCalledWith("get_gallery_thumbnail", {
      name: "saved.png",
    });
    expect(URL.createObjectURL).toHaveBeenLastCalledWith(
      expect.objectContaining({ type: "image/jpeg", size: 4 }),
    );
    await getGalleryImageUrl("saved.png", false);
    expect(invokeMock).toHaveBeenLastCalledWith("get_gallery_image", {
      name: "saved.png",
    });
    expect(URL.createObjectURL).toHaveBeenLastCalledWith(
      expect.objectContaining({ type: "image/png", size: 4 }),
    );
  });

  it("uses PNG blob URLs for transparent thumbnails", async () => {
    invokeMock.mockResolvedValue(
      new Uint8Array([137, 80, 78, 71, 13, 10, 26, 10]).buffer,
    );
    await getGalleryImageUrl("transparent.png", true);
    expect(URL.createObjectURL).toHaveBeenLastCalledWith(
      expect.objectContaining({ type: "image/png", size: 8 }),
    );
  });

  it("surfaces preview read failures and invalid image responses", async () => {
    invokeMock.mockRejectedValueOnce("Cannot read saved image");
    await expect(getGalleryImageUrl("saved.png", true)).rejects.toThrow(
      "Cannot read saved image",
    );
    for (const response of [[], [300], {}, new ArrayBuffer(0)]) {
      invokeMock.mockResolvedValueOnce(response);
      await expect(getGalleryImageUrl("saved.png", true)).rejects.toThrow(
        "invalid image",
      );
    }
  });

  it("uses the typed synchronization command", async () => {
    invokeMock.mockResolvedValueOnce({ apiVersion: "1.0", images: [] });
    expect(await syncGalleryImages()).toEqual({
      apiVersion: "1.0",
      images: [],
    });
    expect(invokeMock).toHaveBeenCalledWith("sync_gallery_images", {});
  });
  it("rejects invalid responses and surfaces synchronization errors", async () => {
    invokeMock.mockResolvedValueOnce({ apiVersion: "1.0", images: [{}] });
    await expect(syncGalleryImages()).rejects.toThrow();
    invokeMock.mockRejectedValueOnce("Cannot read outputs directory");
    await expect(syncGalleryImages()).rejects.toThrow(
      "Cannot read outputs directory",
    );
  });

  it("rejects adapter re-runs without an intact, source-bound selection", async () => {
    const loras = [{ sha256: "c".repeat(64), weight: 1 }];
    const request = {
      modelId: "model",
      prompt: "kite",
      negativePrompt: "",
      settings: readyModel.options!.defaults,
      seed: 1,
      loras,
    };
    const response = {
      apiVersion: "1.0",
      name: "source.png",
      status: "ready",
      differences: [],
      request,
    };
    invokeMock.mockResolvedValueOnce(response);
    await expect(checkGalleryRerun("source.png")).rejects.toThrow();
    invokeMock.mockResolvedValueOnce({
      ...response,
      request: {
        ...request,
        loraRerun: {
          source: { kind: "gallery", id: "source.png", sha256: "d".repeat(64) },
          recordedLoras: loras,
        },
      },
    });
    await expect(checkGalleryRerun("source.png")).resolves.toMatchObject({
      request: { loras },
    });
  });

  it("accepts masked adapter re-runs only with the source and an intact adapter snapshot", async () => {
    const loras = [{ sha256: "c".repeat(64), weight: 0.75 }];
    const request = {
      modelId: "model",
      prompt: "kite",
      negativePrompt: "",
      settings: readyModel.options!.defaults,
      seed: 1,
      imageToImage: { sourceSha256: "d".repeat(64), strength: 0.65 },
      inpainting: {
        maskSha256: "e".repeat(64),
        feather: 12,
        placement: "inside",
      },
      loras,
      loraRerun: {
        source: { kind: "gallery", id: "source.png", sha256: "f".repeat(64) },
        recordedLoras: loras,
      },
    };
    const response = {
      apiVersion: "1.0",
      name: "source.png",
      status: "ready",
      differences: [],
      request,
    };
    invokeMock.mockResolvedValueOnce(response);
    await expect(checkGalleryRerun("source.png")).resolves.toMatchObject({
      request,
    });
    invokeMock.mockResolvedValueOnce({
      ...response,
      request: { ...request, imageToImage: undefined },
    });
    await expect(checkGalleryRerun("source.png")).rejects.toThrow();
    invokeMock.mockResolvedValueOnce({
      ...response,
      request: {
        ...request,
        loraRerun: { ...request.loraRerun, recordedLoras: [] },
      },
    });
    await expect(checkGalleryRerun("source.png")).rejects.toThrow();
  });

  it("accepts only consistent versioned recorded metadata", async () => {
    const metadata = {
      schema: "dmstudio.generation",
      version: 1,
      app: { name: "DM Studio", version: "0.1.0" },
      createdAtUnixMs: 1,
      jobId: "job",
      model: {
        displayName: "Model",
        architecture: "stable-diffusion-1.5",
        components: [],
      },
      settings: { kind: "family", id: "sd15", revision: 1 },
      prompt: "kite",
      negativePrompt: "",
      width: 512,
      height: 512,
      steps: 20,
      cfgScale: 7,
      sampler: "euler_a",
      scheduler: "normal",
      seed: 1,
      runtime: {
        name: "runtime",
        version: "pinned",
        backend: "metal",
        bridgeSha256: null,
      },
    };
    const response = (recorded: object) => ({
      apiVersion: "1.0",
      images: [
        {
          name: "image.png",
          width: 512,
          height: 512,
          sizeBytes: 123,
          modifiedUnixMs: 1,
          metadata: { state: "recorded", metadata: recorded },
        },
      ],
    });
    const imageToImage = { sourceSha256: "d".repeat(64), strength: 0.65 };
    const referenceImage = { sourceSha256: "d".repeat(64) };
    const inpainting = {
      maskSha256: "e".repeat(64),
      feather: 12,
      placement: "across_boundary",
    };
    const aroundMask = {
      ...inpainting,
      area: "around_mask",
      contextBox: { x: 583, y: 56, width: 405, height: 405 },
      generationWidth: 512,
      generationHeight: 512,
    };
    const filled = { ...inpainting, content: "surroundings" };
    for (const invalid of [
      { ...metadata, referenceImage },
      { ...metadata, version: 9, referenceImage: { sourceSha256: "bad" } },
      { ...metadata, version: 9, referenceImage, imageToImage },
      { ...metadata, version: 9, referenceImage, loras: [] },
      { ...metadata, version: 5, imageToImage, inpainting: aroundMask },
      { ...metadata, version: 5, imageToImage, inpainting: filled },
      {
        ...metadata,
        version: 6,
        imageToImage,
        inpainting: { ...aroundMask, content: "surroundings" },
      },
      { ...metadata, version: 7, imageToImage, inpainting },
      {
        ...metadata,
        version: 7,
        imageToImage,
        inpainting: { ...filled, content: "noise" },
      },
      {
        ...metadata,
        version: 6,
        imageToImage,
        inpainting,
      },
      {
        ...metadata,
        version: 6,
        imageToImage,
        inpainting: { ...aroundMask, generationWidth: 0 },
      },
      {
        ...metadata,
        version: 6,
        imageToImage,
        inpainting: { ...aroundMask, contextBox: undefined },
      },
      { ...metadata, loras: [] },
      { ...metadata, version: 2 },
      { ...metadata, version: 3, loras: [] },
      { ...metadata, version: 4, imageToImage },
      { ...metadata, version: 4, loras: [] },
      { ...metadata, version: 5, imageToImage },
      { ...metadata, version: 5, inpainting },
      { ...metadata, version: 3, imageToImage, inpainting },
      { ...metadata, version: 5, imageToImage, inpainting, loras: [] },
      { ...metadata, version: 8, imageToImage, inpainting },
      { ...metadata, version: 8, imageToImage, loras: [] },
      { ...metadata, version: 8, inpainting, loras: [] },
      {
        ...metadata,
        version: 8,
        imageToImage,
        inpainting: { ...aroundMask, generationWidth: 0 },
        loras: [],
      },
      {
        ...metadata,
        version: 5,
        imageToImage,
        inpainting: { ...inpainting, feather: 65 },
      },
      {
        ...metadata,
        version: 4,
        loras: [],
        imageToImage: { ...imageToImage, strength: 0 },
      },
    ]) {
      invokeMock.mockResolvedValueOnce(response(invalid));
      await expect(listGalleryImages()).rejects.toThrow();
    }
    for (const valid of [
      metadata,
      { ...metadata, version: 9, referenceImage },
      { ...metadata, version: 2, loras: [] },
      { ...metadata, version: 3, imageToImage },
      { ...metadata, version: 4, loras: [], imageToImage },
      { ...metadata, version: 5, imageToImage, inpainting },
      { ...metadata, version: 6, imageToImage, inpainting: aroundMask },
      { ...metadata, version: 7, imageToImage, inpainting: filled },
      {
        ...metadata,
        version: 7,
        imageToImage,
        inpainting: { ...aroundMask, content: "surroundings" },
      },
      { ...metadata, version: 8, imageToImage, inpainting, loras: [] },
      {
        ...metadata,
        version: 8,
        imageToImage,
        inpainting: aroundMask,
        loras: [{ displayName: "Style", sha256: "c".repeat(64), weight: 0.75 }],
      },
      {
        ...metadata,
        version: 8,
        imageToImage,
        inpainting: { ...aroundMask, content: "surroundings" },
        loras: [{ displayName: "Style", sha256: "c".repeat(64), weight: 0.75 }],
      },
      {
        ...metadata,
        version: 4,
        loras: [{ displayName: "Style", sha256: "c".repeat(64), weight: 0.75 }],
        imageToImage,
      },
    ]) {
      invokeMock.mockResolvedValueOnce(response(valid));
      await expect(listGalleryImages()).resolves.toMatchObject({
        images: [{ metadata: { state: "recorded" } }],
      });
    }
  });

  it("sends a mask as binary IPC with its source identity", async () => {
    const bytes = new Uint8Array([137, 80, 78, 71]);
    const sourceSha256 = "d".repeat(64);
    invokeMock.mockResolvedValueOnce({
      sha256: "e".repeat(64),
      width: 10,
      height: 12,
      sizeBytes: bytes.length,
    });
    await expect(
      saveGenerationMask(sourceSha256, bytes),
    ).resolves.toMatchObject({
      sha256: "e".repeat(64),
    });
    expect(invokeMock).toHaveBeenCalledWith("save_generation_mask", bytes, {
      headers: { "x-source-sha256": sourceSha256 },
    });
  });
});

describe("CivitAI LoRA search contract", () => {
  it("passes explicit OR types and all-types without changing legacy defaults", async () => {
    invokeMock.mockResolvedValue({
      apiVersion: "1.0",
      models: [{ ...model, kind: "vae" }],
      matureHidden: true,
    });
    await searchCivitaiModels("component", ["vae", "lora"]);
    expect(invokeMock).toHaveBeenLastCalledWith("search_civitai_models", {
      query: "component",
      modelTypes: ["vae", "lora"],
    });
    await searchCivitaiModels("component", []);
    expect(invokeMock).toHaveBeenLastCalledWith("search_civitai_models", {
      query: "component",
      modelTypes: [],
    });
    await searchCivitaiModels("component");
    expect(invokeMock).toHaveBeenLastCalledWith("search_civitai_models", {
      query: "component",
    });
    invokeMock.mockResolvedValue({ apiVersion: "1.0", models: [] });
    await searchHuggingFaceModels("style", ["lora"]);
    expect(invokeMock).toHaveBeenLastCalledWith("search_hugging_face_models", {
      query: "style",
      modelTypes: ["lora"],
    });
    await searchHuggingFaceModels("style");
    expect(invokeMock).toHaveBeenLastCalledWith("search_hugging_face_models", {
      query: "style",
    });
  });

  it("accepts only explicitly typed LoRA results", async () => {
    invokeMock.mockResolvedValueOnce({
      apiVersion: "1.0",
      models: [{ ...model, kind: "checkpoint" }],
      matureHidden: true,
    });
    await expect(searchCivitaiLoras("style")).rejects.toThrow();
    invokeMock.mockResolvedValueOnce({
      apiVersion: "1.0",
      models: [{ ...model, kind: "lora" }],
      matureHidden: true,
    });
    await expect(searchCivitaiLoras("style")).resolves.toMatchObject({
      models: [{ kind: "lora" }],
    });
  });
});

const model: CivitaiModel = {
  id: 12,
  name: "Example checkpoint",
  creator: "creator",
  description: null,
  nsfw: false,
  availability: "Public",
  commercialUse: ["Image"],
  versions: [],
};

const file = {
  id: 14,
  name: "example.safetensors",
  kind: "Model",
  format: "SafeTensor",
  precision: null,
  sizeVariant: null,
  sizeBytes: 100,
  sha256: checkpointSha,
  autoV2: "0123456789",
  primary: true,
  pickleScan: "Success",
  virusScan: "Success",
  blockedReason: null,
};

const version: CivitaiVersion = {
  id: 13,
  name: "Version one",
  baseModel: "SD 1.5",
  availability: "Public",
  files: [file],
};

const readyModel: GenerationModel = {
  id: `file:${checkpointSha}`,
  kind: "file",
  displayName: "Example checkpoint",
  architecture: "sd15",
  settings: { kind: "family", id: "stable-diffusion-1-5", revision: 1 },
  settingsName: "SD 1.5",
  modelSha256: checkpointSha,
  weightBytes: 100,
  readiness: "ready",
  message: null,
  imageToImageSupport: { supported: false, reason: null },
  options: {
    defaults: {
      width: 512,
      height: 512,
      steps: 20,
      cfgScale: 7,
      sampler: "euler",
      scheduler: "normal",
    },
    presets: [{ label: "512 × 512", width: 512, height: 512 }],
    steps: { minimum: 1, maximum: 50 },
    cfgScale: { minimum: 1, maximum: 20 },
    width: { minimum: 256, maximum: 768 },
    height: { minimum: 256, maximum: 768 },
    dimensionMultiple: 8,
    samplers: ["euler", "euler_a"],
    schedulers: ["normal", "karras"],
  },
};

it("validates authoritative capability statuses and rejects malformed or duplicate rows", async () => {
  const capabilities = [
    { id: "text-to-image", status: "supported", reason: null },
    {
      id: "image-to-image",
      status: "supported",
      reason: null,
      deviceReason: "Requires macOS with Metal.",
    },
    {
      id: "reference-editing",
      status: "unsupported",
      reason: "Not an edit setup.",
    },
    {
      id: "inpainting",
      status: "unknown",
      reason: "Checkpoint layout not inspected.",
    },
    {
      id: "lora",
      status: "unsupported",
      reason: "Not supported for this family.",
    },
  ];
  const response = (rows: unknown) => ({
    apiVersion: "1.0",
    runtime: { available: true, message: null, recovery: null },
    models: [{ ...readyModel, capabilities: rows }],
  });
  invokeMock.mockResolvedValueOnce(response(capabilities));
  expect((await getGenerationOptions()).models[0].capabilities).toEqual(
    capabilities,
  );
  for (const invalid of [
    [],
    [...capabilities, capabilities[0]],
    capabilities.slice(1),
    capabilities.map((row) => ({ ...row, status: "maybe" })),
    capabilities.map((row) => ({ ...row, status: "needs-setup" })),
    capabilities.map((row) => ({ ...row, deviceReason: 7 })),
    capabilities.map((row) => ({ ...row, reason: 7 })),
    capabilities.map((row) => ({ ...row, id: "made-up" })),
  ]) {
    invokeMock.mockResolvedValueOnce(response(invalid));
    await expect(getGenerationOptions()).rejects.toThrow();
  }
});

function example(
  overrides: Partial<CivitaiExampleImage["metadata"]> = {},
): CivitaiExampleImage {
  return {
    url: "https://image.civitai.com/images/example.jpeg",
    width: 1024,
    height: 768,
    nsfwLevel: 0,
    metadata: {
      prompt: "a landscape",
      negativePrompt: "blur",
      seed: 22,
      sampler: "Euler a",
      scheduler: "Karras",
      steps: 24,
      cfgScale: 8,
      model: "Example checkpoint",
      modelHash: "0123456789",
      version: "Version one",
      size: "512x512",
      resources: [
        { kind: "model", name: "Example checkpoint", hash: "0123456789" },
      ],
      warnings: [],
      ...overrides,
    },
  };
}

beforeEach(() => {
  invokeMock.mockReset();
});

describe("Reference image selection", () => {
  it("replaces a strengthless edit reference without creating an image-to-image request", () => {
    const request = {
      modelId: "setup:qwen-image-2-1-edit",
      prompt: "edit",
      negativePrompt: "",
      settings: readyModel.options!.defaults,
      seed: 1,
      referenceImage: { sourceSha256: "a".repeat(64) },
    };
    const updated = withSourceImage(request, {
      sha256: "b".repeat(64),
      name: "source.png",
      width: 1,
      height: 1,
      sizeBytes: 123,
    });
    expect(updated.referenceImage.sourceSha256).toBe("b".repeat(64));
    expect(updated).not.toHaveProperty("imageToImage");
  });
  it("accepts retained PNG details through 64 MiB and rejects larger responses", async () => {
    const source = {
      sha256: "d".repeat(64),
      name: "photo.jpg",
      width: 512,
      height: 512,
      sizeBytes: 64 * 1024 * 1024,
    };
    invokeMock.mockResolvedValueOnce(source);
    await expect(pickGenerationSourceImage()).resolves.toEqual(source);
    invokeMock.mockResolvedValueOnce({
      ...source,
      sizeBytes: 64 * 1024 * 1024 + 1,
    });
    await expect(pickGenerationSourceImage()).rejects.toThrow();
  });
});

describe("model bookmark contract", () => {
  const bookmark: ModelBookmark = {
    kind: "huggingface",
    modelId: "owner/model",
    displayName: "owner/model",
    creator: "owner",
    architecture: null,
    sourcePath: null,
    mature: null,
    fileHashes: [checkpointSha],
  };
  const snapshot = {
    apiVersion: "1.0",
    bookmarks: [bookmark],
    links: [
      { kind: "huggingface", modelId: "owner/model", sha256: checkpointSha },
    ],
    localStates: [
      { sourcePath: "/models/model.safetensors", bookmarked: true },
    ],
    hiddenCount: 0,
  };

  it("reads and writes versioned bookmark snapshots", async () => {
    invokeMock.mockResolvedValue(snapshot);
    await expect(listModelBookmarks()).resolves.toEqual(snapshot);
    expect(invokeMock).toHaveBeenCalledWith("list_model_bookmarks", {});
    await expect(setModelBookmark(bookmark, true)).resolves.toEqual(snapshot);
    expect(invokeMock).toHaveBeenCalledWith("set_model_bookmark", {
      bookmark,
      bookmarked: true,
    });
  });

  it.each([
    { ...snapshot, apiVersion: "2.0" },
    { ...snapshot, hiddenCount: -1 },
    {
      ...snapshot,
      bookmarks: [
        {
          ...bookmark,
          kind: "civitai",
          modelId: "9007199254740992",
          mature: false,
        },
      ],
    },
    { ...snapshot, bookmarks: [{ ...bookmark, fileHashes: ["not-a-hash"] }] },
    { ...snapshot, downloadedModels: [{ kind: "civitai", modelId: "0" }] },
    {
      ...snapshot,
      links: [{ kind: "recipe", modelId: "setup", sha256: checkpointSha }],
    },
    {
      ...snapshot,
      localStates: [{ sourcePath: "/models/model", bookmarked: "yes" }],
    },
  ])("rejects malformed or unsupported snapshots", async (response) => {
    invokeMock.mockResolvedValue(response);
    await expect(listModelBookmarks()).rejects.toThrow(
      "invalid dependency response",
    );
  });

  it("reports storage errors without pretending a bookmark was saved", async () => {
    invokeMock.mockRejectedValue("Registry is read-only");
    await expect(setModelBookmark(bookmark, true)).rejects.toThrow(
      "Registry is read-only",
    );
  });

  it("distinguishes hidden mature models from offline catalog failures", async () => {
    invokeMock.mockRejectedValue(
      "CIVITAI_MATURE_HIDDEN: CivitAI marks this model as mature.",
    );
    const failure = await getCivitaiModel(12).catch((error: unknown) => error);
    expect(failure).toBeInstanceOf(MatureCatalogHiddenError);
    expect(failure).toMatchObject({
      message: "CivitAI marks this model as mature.",
    });
  });

  it("distinguishes unknown CivitAI visibility from an offline catalog", async () => {
    invokeMock.mockRejectedValue(
      'CIVITAI_VISIBILITY_UNKNOWN: {"modelIds":[12],"message":"Cannot check model visibility: Registry unavailable."}',
    );
    const failure = await getCivitaiModel(12).catch((error: unknown) => error);
    expect(failure).toBeInstanceOf(CivitaiVisibilityError);
    expect(failure).toMatchObject({
      message: "Cannot check model visibility: Registry unavailable.",
      modelIds: [12],
    });
  });

  it("rejects invalid hidden CivitAI search identities", async () => {
    invokeMock.mockResolvedValue({
      apiVersion: "1.0",
      models: [],
      matureHidden: true,
      hiddenModelIds: [0],
    });
    await expect(searchCivitaiModels("model")).rejects.toThrow(
      "invalid dependency response",
    );
  });

  const huggingFace = {
    id: "owner/model",
    revision: null,
    downloads: null,
    likes: null,
    pipelineTag: null,
    gated: false,
    license: null,
    files: [],
  };
  const catalogResponses = [
    {
      name: "Hugging Face search",
      request: () => searchHuggingFaceModels("model"),
      response: { apiVersion: "1.0", models: [huggingFace] },
    },
    {
      name: "Hugging Face details",
      request: () => getHuggingFaceModel("owner/model"),
      response: {
        apiVersion: "1.0",
        model: huggingFace,
        credentialAvailable: false,
      },
    },
    {
      name: "CivitAI search",
      request: () => searchCivitaiModels("model"),
      response: { apiVersion: "1.0", models: [model], matureHidden: true },
    },
    {
      name: "CivitAI details",
      request: () => getCivitaiModel(12),
      response: { apiVersion: "1.0", model, credentialAvailable: false },
    },
  ];
  it.each(catalogResponses)(
    "validates optional bookmark warnings in $name responses",
    async ({ request, response }) => {
      invokeMock.mockResolvedValue({
        ...response,
        bookmarkWarning: "read-only",
      });
      await expect(request()).resolves.toMatchObject({
        bookmarkWarning: "read-only",
      });
      invokeMock.mockResolvedValue({ ...response, bookmarkWarning: null });
      await expect(request()).resolves.toMatchObject({ bookmarkWarning: null });
      invokeMock.mockResolvedValue(response);
      await expect(request()).resolves.toMatchObject(response);
      invokeMock.mockResolvedValue({ ...response, bookmarkWarning: 42 });
      await expect(request()).rejects.toThrow("invalid dependency response");
    },
  );
});

describe("CivitAI example contract", () => {
  it("accepts bounded image metadata from the version endpoint", async () => {
    invokeMock.mockResolvedValue({
      apiVersion: "1.0",
      examples: {
        modelId: 12,
        versionId: 13,
        images: [example()],
      },
    });

    await expect(getCivitaiVersionExamples(12, 13)).resolves.toMatchObject({
      examples: { modelId: 12, versionId: 13 },
    });
    expect(invokeMock).toHaveBeenCalledWith("get_civitai_version_examples", {
      modelId: 12,
      versionId: 13,
    });
  });

  it("rejects image URLs outside the approved host", async () => {
    const unsafe = example();
    unsafe.url = "https://example.com/image.jpeg";
    invokeMock.mockResolvedValue({
      apiVersion: "1.0",
      examples: { modelId: 12, versionId: 13, images: [unsafe] },
    });
    await expect(getCivitaiVersionExamples(12, 13)).rejects.toThrow(
      "invalid dependency response",
    );
  });

  it.each([16, 31])("accepts public CivitAI rating %i", async (nsfwLevel) => {
    invokeMock.mockResolvedValue({
      apiVersion: "1.0",
      examples: {
        modelId: 12,
        versionId: 13,
        images: [{ ...example(), nsfwLevel }],
      },
    });
    await expect(getCivitaiVersionExamples(12, 13)).resolves.toMatchObject({
      examples: { images: [{ nsfwLevel }] },
    });
  });

  it.each([32, 63])("rejects blocked CivitAI rating %i", async (nsfwLevel) => {
    invokeMock.mockResolvedValue({
      apiVersion: "1.0",
      examples: {
        modelId: 12,
        versionId: 13,
        images: [{ ...example(), nsfwLevel }],
      },
    });
    await expect(getCivitaiVersionExamples(12, 13)).rejects.toThrow(
      "invalid dependency response",
    );
  });

  it("accepts a source seed too large for local generation without losing its digits", async () => {
    invokeMock.mockResolvedValue({
      apiVersion: "1.0",
      examples: {
        modelId: 12,
        versionId: 13,
        images: [
          example({
            seed: "18446744073709551615",
            warnings: ["Unsupported seed."],
          }),
        ],
      },
    });
    await expect(getCivitaiVersionExamples(12, 13)).resolves.toMatchObject({
      examples: { images: [{ metadata: { seed: "18446744073709551615" } }] },
    });
  });
});

describe("prepareCivitaiExampleRerun", () => {
  it("does not automatically choose a reference-edit setup for a text example", () => {
    const edit = { ...readyModel, id: "edit", referenceImage: true };
    const text = { ...readyModel, id: "text" };
    expect(
      prepareCivitaiExampleRerun(example(), model, version, [edit, text])
        .modelId,
    ).toBe("text");
    expect(
      prepareCivitaiExampleRerun(example(), model, version, [edit]).modelId,
    ).toBeNull();
  });

  it("discloses a LoRA listing is not applied even without resource metadata", () => {
    const result = prepareCivitaiExampleRerun(
      example({ resources: [] }),
      { ...model, kind: "lora", name: "Example style" },
      version,
      [readyModel],
    );
    expect(result.prefill.modelSha256).toBeNull();
    expect(result.notices).toEqual(
      expect.arrayContaining([
        expect.stringMatching(/Example style.*not applied automatically/i),
      ]),
    );
    expect(
      resolveCivitaiExampleRerun(result.prefill, [readyModel]).notices,
    ).toEqual(
      expect.arrayContaining([
        expect.stringMatching(/Example style.*not applied automatically/i),
      ]),
    );
  });

  it("prefers the exact ready checkpoint and copies its compatible settings", () => {
    const result = prepareCivitaiExampleRerun(example(), model, version, [
      { ...readyModel, id: "fallback", modelSha256: "b".repeat(64) },
      readyModel,
    ]);

    expect(result).toMatchObject({
      modelId: readyModel.id,
      prefill: {
        modelSha256: checkpointSha,
        modelName: model.name,
        versionName: version.name,
        image: {
          url: example().url,
          width: example().width,
          height: example().height,
        },
      },
      prompt: "a landscape",
      negativePrompt: "blur",
      settings: {
        width: 512,
        height: 512,
        steps: 24,
        cfgScale: 8,
        sampler: "euler_a",
        scheduler: "karras",
      },
      seed: 22,
    });
  });

  it("uses the first ready fallback and defaults only incompatible parameters", () => {
    const fallback = {
      ...readyModel,
      id: "fallback",
      modelSha256: "b".repeat(64),
      displayName: "Local replacement",
    };
    expect(
      prepareCivitaiExampleRerun(
        example({
          steps: 100,
          size: "2048x2048",
          sampler: "Unsupported sampler",
          seed: "18446744073709551615",
          resources: [
            { kind: "model", name: "Example checkpoint", hash: "0123456789" },
            { kind: "lora", name: "adapter", hash: "f".repeat(10) },
          ],
          warnings: ["Seed is outside the local range."],
        }),
        model,
        version,
        [{ ...readyModel, readiness: "needs_files" }, fallback],
      ),
    ).toMatchObject({
      modelId: fallback.id,
      settings: {
        width: 512,
        height: 512,
        steps: 20,
        cfgScale: 8,
        sampler: "euler",
        scheduler: "karras",
      },
      seed: null,
      notices: expect.arrayContaining([
        expect.stringContaining("Local replacement"),
        expect.stringContaining("steps"),
        expect.stringContaining("dimensions"),
        expect.stringContaining("sampler"),
        expect.stringContaining("LoRA"),
        expect.stringContaining("random"),
      ]),
    });
  });

  it("keeps source metadata and text when no local model is ready", () => {
    expect(
      prepareCivitaiExampleRerun(example(), model, version, []),
    ).toMatchObject({
      modelId: null,
      settings: null,
      prompt: "a landscape",
      negativePrompt: "blur",
      seed: 22,
      prefill: { metadata: { steps: 24, size: "512x512" } },
      notices: expect.arrayContaining([
        expect.stringMatching(/no model is ready/i),
      ]),
    });
  });

  it("copies valid non-preset dimensions and recognizes combined sampling names", () => {
    expect(
      prepareCivitaiExampleRerun(
        example({
          size: "640x512",
          sampler: "Euler a Karras",
          scheduler: null,
        }),
        model,
        version,
        [readyModel],
      ),
    ).toMatchObject({
      settings: {
        width: 640,
        height: 512,
        sampler: "euler_a",
        scheduler: "karras",
      },
    });
  });

  it("leaves missing text blank and missing settings at the local defaults", () => {
    const result = prepareCivitaiExampleRerun(
      example({
        prompt: null,
        negativePrompt: null,
        seed: null,
        sampler: null,
        scheduler: null,
        steps: null,
        cfgScale: null,
        size: null,
      }),
      model,
      version,
      [readyModel],
    );

    expect(result).toMatchObject({
      prompt: "",
      negativePrompt: "",
      seed: null,
      settings: readyModel.options?.defaults,
      notices: expect.arrayContaining([
        expect.stringMatching(/prompt.*blank/i),
      ]),
    });
  });

  it("does not mistake an unsupported sampler variant for a supported algorithm", () => {
    const result = prepareCivitaiExampleRerun(
      example({ sampler: "DPM++ 2M SDE Karras", scheduler: null }),
      model,
      version,
      [readyModel],
    );
    expect(result.settings).toMatchObject({
      sampler: "euler",
      scheduler: "karras",
    });
    expect(result.notices).toContainEqual(
      expect.stringContaining("DPM++ 2M SDE Karras"),
    );
  });

  it("defaults invalid numeric controls independently while retaining supported values", () => {
    const result = prepareCivitaiExampleRerun(
      example({
        size: "641x512",
        cfgScale: 50,
        steps: 24,
        seed: -1,
        scheduler: "unsupported",
      }),
      model,
      version,
      [readyModel],
    );
    expect(result).toMatchObject({
      settings: {
        ...readyModel.options?.defaults,
        steps: 24,
        sampler: "euler_a",
      },
      seed: null,
    });
    expect(result.notices).toEqual(
      expect.arrayContaining([
        expect.stringContaining("dimensions"),
        expect.stringContaining("CFG"),
        expect.stringContaining("scheduler"),
        expect.stringContaining("random"),
      ]),
    );
  });

  it("retains raw source controls and re-resolves against current model capabilities", () => {
    const prepared = prepareCivitaiExampleRerun(example(), model, version, []);
    const replacement: GenerationModel = {
      ...readyModel,
      id: "replacement",
      modelSha256: "b".repeat(64),
      displayName: "Replacement",
      options: {
        ...readyModel.options!,
        steps: { minimum: 1, maximum: 8 },
        defaults: { ...readyModel.options!.defaults, steps: 4 },
      },
    };
    const mapped = resolveCivitaiExampleRerun(
      prepared.prefill,
      [readyModel, replacement],
      replacement.id,
    );
    expect(mapped).toMatchObject({
      modelId: replacement.id,
      settings: { steps: 4, cfgScale: 8 },
      seed: 22,
    });
    expect(mapped.prefill.metadata.steps).toBe(24);
    expect(mapped.notices).toContainEqual(
      expect.stringContaining("Replacement"),
    );
    expect(
      resolveCivitaiExampleRerun(prepared.prefill, [readyModel], "removed")
        .modelId,
    ).toBe(readyModel.id);
  });
});
