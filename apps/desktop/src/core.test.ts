import { beforeEach, describe, expect, it, vi } from "vitest";
import { invoke } from "./diagnostics";
import {
  getCivitaiVersionExamples,
  prepareCivitaiExampleRerun,
  resolveCivitaiExampleRerun,
  type CivitaiExampleImage,
  type CivitaiModel,
  type CivitaiVersion,
  type GenerationModel,
} from "./core";

vi.mock("./diagnostics", () => ({ invoke: vi.fn() }));

const invokeMock = vi.mocked(invoke);
const checkpointSha = "a".repeat(64);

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

beforeEach(() => invokeMock.mockReset());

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
