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
import App from "./App";
import {
  confirmDependencyDownload,
  getCapabilities,
  getCoreStatus,
  getDependencyPlan,
  getHardwareFit,
  type DownloadJob,
  type DownloadJobResponse,
  type DownloadJobsResponse,
  type LocalImportsResponse,
  type CivitaiVersionExamplesResponse,
  type ModelBookmark,
  type CustomSetup,
  type GenerationOptions,
  type GenerationModel,
  type SavedSetup,
} from "./core";
import { usesOverlayTitleBar } from "./desktopWindow";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(),
  isTauri: vi.fn(() => false),
}));

vi.mock("./desktopWindow", async (importOriginal) => ({
  ...(await importOriginal<typeof import("./desktopWindow")>()),
  usesOverlayTitleBar: vi.fn(() => false),
}));

const progressListeners: ((event: { payload: unknown }) => void)[] = [];
const unlistenMock = vi.fn();

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(
    async (_event: string, handler: (event: { payload: unknown }) => void) => {
      progressListeners.push(handler);
      return unlistenMock;
    },
  ),
}));

const invokeMock = vi.mocked(invoke);

function downloadJob(
  id: string,
  overrides: Partial<DownloadJob> = {},
): DownloadJob {
  return {
    id: id.repeat(64),
    displayName: `model-${id}.safetensors`,
    kind: "hugging_face_file",
    status: "queued",
    receivedBytes: 0,
    totalBytes: 1024,
    error: null,
    ...overrides,
  };
}

function emitDownloadJob(job: DownloadJob) {
  const listener = vi
    .mocked(listen)
    .mock.calls.filter(([event]) => event === "download-queue-changed")
    .at(-1)?.[1];
  if (!listener) throw new Error("Download listener is not registered.");
  act(() => listener({ event: "download-queue-changed", id: 0, payload: job }));
}

function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((settle) => {
    resolve = settle;
  });
  return { promise, resolve };
}

const coreStatus = {
  apiVersion: "1.0",
  core: { state: "available", message: null, recovery: null },
  worker: {
    state: "unavailable",
    message: "The local inference worker is not installed or configured.",
    recovery:
      "Configure the local worker and native bridge to enable generation.",
  },
};

const capabilities = {
  apiVersion: "1.0",
  capabilities: [
    "core.health",
    "core.capabilities",
    "hardware.fit",
    "settings.read",
    "settings.write",
    "catalog.credentials",
    "data.recovery",
    "model.catalog.list",
    "model.dependencies.plan",
    "model.dependencies.download",
  ],
};

const hardwareFit = {
  apiVersion: "1.0",
  reference: {
    recipeId: "stable-diffusion-1-5",
    quantization: null,
    width: 512,
    height: 512,
    workload: {
      modelSha256: "a".repeat(64),
      bridgeSha256: "b".repeat(64),
      executionPolicy: "test-policy",
      backend: "metal",
      steps: 20,
      prompt: "a red paper kite in a blue sky",
    },
  },
  hardware: {
    apiVersion: "1.0",
    snapshot: {
      hardwareKey: "macos:apple:apple m3 max",
      systemTotalBytes: 48 * 1024 ** 3,
      systemUsedBytes: 24 * 1024 ** 3,
      systemAvailableBytes: 24 * 1024 ** 3,
      gpu: {
        vendor: "Apple",
        model: "Apple M3 Max",
        kind: "unified",
        totalBytes: null,
        availableBytes: null,
        workingSetLimitBytes: 36 * 1024 ** 3,
      },
    },
    warnings: [],
  },
  fit: {
    status: "unknown",
    peakMemory: null,
    evidence: [],
    limitations: [
      "No exact measured profile exists for this hardware, recipe, quantization, and resolution.",
    ],
  },
};

const catalog = {
  apiVersion: "1.0",
  recipes: [
    {
      id: "stable-diffusion-1-5",
      revision: 1,
      displayName: "Stable Diffusion 1.5",
      status: "experimental",
      architecture: "stable-diffusion-1.5",
      licenseHint: "creativeml-openrail-m",
    },
  ],
};

const localImports: LocalImportsResponse = {
  apiVersion: "1.0",
  imports: [
    {
      displayName: "local-checkpoint.safetensors",
      architecture: "stable-diffusion-1.5",
      status: "detected",
      sourcePath: "/models/local-checkpoint.safetensors",
      sha256: "c".repeat(64),
      format: "safetensors",
      sizeBytes: 1200,
      detectionJson: '{"status":"detected"}',
      relativePath: null,
      role: "checkpoint",
      confident: true,
      filePath: "/models/local-checkpoint.safetensors",
      available: true,
      usability: {
        status: "ready",
        architecture: "stable-diffusion-1.5",
        familyId: "stable-diffusion-1-5",
        familyRevision: 1,
      },
    },
    {
      displayName: "unknown.safetensors",
      architecture: null,
      status: "ambiguous",
      sourcePath: "/models/unknown.safetensors",
      sha256: null,
      format: null,
      sizeBytes: 100,
      detectionJson: '{"status":"ambiguous"}',
      relativePath: null,
      role: null,
      confident: false,
      filePath: "/models/unknown.safetensors",
      available: true,
      usability: {
        status: "ambiguous",
        reason: "Conflicting recipe architecture signatures were found.",
      },
    },
  ],
};

const huggingFaceModel = {
  id: "owner/sdxl-model",
  revision: "b".repeat(40),
  downloads: 100,
  likes: 4,
  pipelineTag: "text-to-image",
  gated: true,
  license: "cc-by-nc-4.0",
  files: [
    {
      path: "model.safetensors",
      sizeBytes: 4096,
      sha256: "d".repeat(64),
    },
    {
      path: "README.md",
      sizeBytes: 64,
      sha256: "e".repeat(64),
    },
  ],
};

function fitEstimatesFor(args: unknown) {
  const { queries } = args as {
    queries: { architecture: string | null; weightBytes: number | null }[];
  };
  return {
    apiVersion: "1.0",
    estimates: queries.map(({ architecture, weightBytes }) => ({
      status:
        weightBytes === null
          ? "unknown"
          : weightBytes > 8 * 1024 ** 3
            ? "likely_too_large"
            : "likely_fits",
      requiredBytes: weightBytes === null ? null : weightBytes + 1024 ** 3,
      availableBytes: weightBytes === null ? null : 32 * 1024 ** 3,
      systemSpillBytes: null,
      usesSystemMemory: false,
      width: 512,
      height: 512,
      notes: [`Estimate for ${architecture ?? "an unknown model type"}.`],
    })),
  };
}

function checkpointPlan(status: "downloadable" | "cached") {
  return {
    recipeId: "stable-diffusion-1-5",
    recipeRevision: 1,
    architecture: "stable-diffusion-1.5",
    status: status === "cached" ? "complete" : "ready_to_download",
    components: [
      {
        requirementId: "sd15-checkpoint",
        role: "checkpoint",
        status,
        source: {
          kind: "hugging_face",
          repo_id: "stable-diffusion-v1-5/stable-diffusion-v1-5",
          file: "v1-5-pruned-emaonly.safetensors",
          revision: "451f4fe16113bff5a5d2269ed5ad43b0592e9a14",
          sha256:
            "6ce0161689b3853acaa03779ec93eafe75a02f4ced659bee03f50797806fa2fa",
        },
        sizeBytes: 4265146304,
        localSha256:
          status === "cached"
            ? "6ce0161689b3853acaa03779ec93eafe75a02f4ced659bee03f50797806fa2fa"
            : null,
        explanation: "Planned component.",
      },
    ],
    unresolved: [],
  };
}

const setupRowName = /^Stable Diffusion 1\.5, Setup/;

async function openSearch() {
  fireEvent.click(await screen.findByRole("button", { name: "Find a model" }));
}

async function showSetups() {
  fireEvent.click(await screen.findByRole("button", { name: "Setups" }));
}

async function findPageBookmark() {
  await openSearch();
  fireEvent.click(screen.getByRole("button", { name: "Search" }));
  return screen.findByRole("button", { name: "Bookmark owner/sdxl-model" });
}

async function openSetup() {
  await showSetups();
  fireEvent.click(await screen.findByRole("button", { name: setupRowName }));
}

const savedSettings = {
  colorScheme: "system",
  defaultModelId: "stable-diffusion-1-5",
  outputDirectory: null,
};

const mcpConnectionSettings = {
  apiVersion: "1.0",
  enabled: false,
  running: false,
  url: "http://127.0.0.1:39127/mcp",
  accessToken: null,
};

const civitaiFile = (
  id: number,
  name: string,
  overrides: Record<string, unknown> = {},
) => ({
  id,
  name,
  kind: "Model",
  format: "SafeTensor",
  precision: "fp16",
  sizeVariant: "pruned",
  sizeBytes: 2_132_625_894,
  sha256: "e".repeat(64),
  autoV2: "0123456789",
  primary: true,
  pickleScan: "Success",
  virusScan: "Success",
  blockedReason: null,
  ...overrides,
});

const civitaiModel = {
  id: 4384,
  name: "DreamShaper",
  creator: "Lykon",
  nsfw: false,
  availability: "Public",
  commercialUse: [],
  versions: [
    {
      id: 128713,
      name: "8",
      baseModel: "SD 1.5",
      availability: "Public",
      files: [
        civitaiFile(93211, "dreamshaper_8.safetensors"),
        civitaiFile(93212, "dreamshaper_8.ckpt", {
          format: "PickleTensor",
          sha256: "f".repeat(64),
          blockedReason: "Only SafeTensors and GGUF files can be downloaded.",
        }),
      ],
    },
    {
      id: 128000,
      name: "7",
      baseModel: "SD 1.5",
      availability: "EarlyAccess",
      files: [civitaiFile(90000, "dreamshaper_7.safetensors")],
    },
  ],
};

function civitaiCommands(command: string, rawArgs: unknown): unknown {
  const args =
    rawArgs && typeof rawArgs === "object" && !Array.isArray(rawArgs)
      ? (rawArgs as Record<string, unknown>)
      : undefined;
  if (command === "search_civitai_models")
    return { apiVersion: "1.0", models: [civitaiModel], matureHidden: true };
  if (command === "get_civitai_model")
    return {
      apiVersion: "1.0",
      model: civitaiModel,
      credentialAvailable: false,
    };
  if (command === "get_civitai_version_examples")
    return {
      apiVersion: "1.0",
      examples: {
        modelId: args?.modelId,
        versionId: args?.versionId,
        images: [
          {
            url: "https://image.civitai.com/images/example.jpeg",
            width: 1024,
            height: 768,
            nsfwLevel: 2,
            metadata: {
              prompt: "a red paper kite",
              negativePrompt: "blur",
              seed: 22,
              sampler: "Euler a",
              scheduler: "Karras",
              steps: 24,
              cfgScale: 8,
              model: "DreamShaper",
              modelHash: "0123456789",
              version: "8",
              size: "512x512",
              resources: [
                {
                  kind: "model",
                  name: "DreamShaper",
                  hash: "0123456789",
                },
              ],
              warnings: [],
            },
          },
        ],
      },
    };
  if (command === "check_civitai_files") {
    const fileIds = Array.isArray(args?.fileIds)
      ? (args.fileIds as number[])
      : [];
    return {
      apiVersion: "1.0",
      checks: fileIds.map((id) => ({
        filePath: String(id),
        status: "detected",
        architecture: "stable-diffusion-1.5",
        role: "checkpoint",
        code: null,
        reason: null,
        usability: {
          status: "ready",
          architecture: "stable-diffusion-1.5",
          familyId: "stable-diffusion-1-5",
          familyRevision: 1,
        },
      })),
    };
  }
  if (command === "enqueue_civitai_download")
    return {
      apiVersion: "1.0",
      job: {
        id: "c".repeat(64),
        displayName: String(args?.fileName),
        kind: "civitai_file",
        status: "queued",
        receivedBytes: 0,
        totalBytes: null,
        error: null,
      },
    };
  if (command === "open_civitai_model_page") return undefined;
  return null;
}

function loadedModels(
  models: { key: string; modelId: string | null; displayName: string }[],
  maxLoadedModels: number | null = null,
) {
  return {
    apiVersion: "1.0",
    models: models.map((model) => ({ ...model, offloadToCpu: false })),
    busy: false,
    maxLoadedModels,
    defaultMaxLoadedModels: 2,
    maxLoadedModelChoices: [1, 2, 3],
    idleUnloadMinutes: 10,
  };
}

describe("application shell", () => {
  afterEach(() => {
    cleanup();
    progressListeners.length = 0;
    unlistenMock.mockReset();
    vi.mocked(usesOverlayTitleBar).mockReturnValue(false);
    delete document.documentElement.dataset.theme;
    localStorage.clear();
  });

  beforeEach(() => {
    invokeMock.mockReset();
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "get_core_status") {
        return coreStatus;
      }

      if (command === "get_capabilities") {
        return capabilities;
      }

      if (command === "get_hardware_fit") {
        return hardwareFit;
      }

      if (command === "get_user_settings") {
        return savedSettings;
      }
      if (command === "get_mcp_connection_settings") {
        return mcpConnectionSettings;
      }
      if (command === "set_mcp_server_enabled") {
        const enabled = Boolean(args && "enabled" in args && args.enabled);
        return {
          ...mcpConnectionSettings,
          enabled,
          running: enabled,
          accessToken: enabled ? "a".repeat(64) : null,
        };
      }
      if (command === "rotate_mcp_access_token") {
        return {
          ...mcpConnectionSettings,
          enabled: true,
          running: true,
          accessToken: "b".repeat(64),
        };
      }
      if (command === "get_loaded_models") {
        return loadedModels([]);
      }
      if (command === "get_logging_status") {
        return {
          directory: "/test/logs",
          maxFileBytes: 2097152,
          retainedFiles: 3,
        };
      }
      if (command === "get_hugging_face_description") {
        return {
          apiVersion: "1.0",
          text: "# Creator notes\nA model for landscape illustrations.",
        };
      }
      if (command === "set_user_settings") {
        return undefined;
      }

      if (command === "estimate_model_fit") {
        return fitEstimatesFor(args);
      }

      if (command === "list_catalog_recipes") {
        return catalog;
      }

      if (command === "list_local_imports") {
        return localImports;
      }
      if (command === "list_model_bookmarks") {
        return {
          apiVersion: "1.0",
          bookmarks: [],
          links: [],
          localStates: [],
          hiddenCount: 0,
        };
      }
      if (command === "get_generation_options") {
        return {
          apiVersion: "1.0",
          runtime: {
            available: false,
            message: "No local worker.",
            recovery: "Build the worker.",
          },
          models: [],
        };
      }
      if (command === "get_setup_editor") {
        return { apiVersion: "1.0", setups: [], templates: [] };
      }
      if (command === "list_generation_jobs") {
        return { apiVersion: "1.0", jobs: [] };
      }
      if (command === "list_download_jobs") {
        return { apiVersion: "1.0", jobs: [] };
      }
      if (command === "list_partial_downloads") {
        return { apiVersion: "1.0", downloads: [] };
      }

      if (command === "search_hugging_face_models") {
        return { apiVersion: "1.0", models: [huggingFaceModel] };
      }

      if (command === "search_civitai_models") {
        return { apiVersion: "1.0", models: [], matureHidden: true };
      }

      if (command === "get_hugging_face_model") {
        return {
          apiVersion: "1.0",
          model: {
            ...huggingFaceModel,
            files: [...huggingFaceModel.files].reverse(),
          },
          credentialAvailable: false,
        };
      }

      if (command === "get_dependency_plan") {
        return { apiVersion: "1.0", plan: checkpointPlan("cached") };
      }

      if (command === "check_hugging_face_files") {
        const filePaths =
          args && "filePaths" in args && Array.isArray(args.filePaths)
            ? (args.filePaths as string[])
            : [];
        return {
          apiVersion: "1.0",
          checks: filePaths.map((filePath) => ({
            filePath,
            status: "detected",
            architecture: "stable-diffusion-xl",
            role: "diffusion-model",
            code: null,
            reason: null,
            usability: {
              status: "incomplete",
              architecture: "stable-diffusion-xl",
              role: "diffusion-model",
            },
          })),
        };
      }

      if (command === "store_catalog_credential") {
        return undefined;
      }
      if (command === "get_catalog_credential_status") {
        return { apiVersion: "1.0", available: false };
      }
      if (
        command === "remove_catalog_credential" ||
        command === "open_hugging_face_model_page"
      ) {
        return undefined;
      }

      if (command === "enqueue_hugging_face_download") {
        const filePath =
          args && "filePath" in args && typeof args.filePath === "string"
            ? args.filePath
            : "model.safetensors";
        return {
          apiVersion: "1.0",
          job: {
            id: "a".repeat(64),
            displayName: filePath.split("/").at(-1),
            kind: "hugging_face_file",
            status: "queued",
            receivedBytes: 0,
            totalBytes: null,
            error: null,
          },
        };
      }
      if (command === "confirm_dependency_download") {
        return {
          apiVersion: "1.0",
          job: {
            id: "b".repeat(64),
            displayName: "Stable Diffusion 1.5",
            kind: "recipe",
            status: "queued",
            receivedBytes: 0,
            totalBytes: null,
            error: null,
          },
        };
      }

      throw new Error(`Unexpected command: ${command}`);
    });
  });

  it("does not offer setup bookmarks but keeps earlier ones removable", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    let bookmarks: Record<string, unknown>[] = [
      {
        kind: "recipe",
        modelId: "stable-diffusion-1-5",
        displayName: "Stable Diffusion 1.5",
        creator: null,
        architecture: "sd15",
        sourcePath: null,
        mature: null,
        fileHashes: [],
      },
    ];
    const snapshot = () => ({
      apiVersion: "1.0",
      bookmarks,
      links: [],
      localStates: [],
      hiddenCount: 0,
    });
    invokeMock.mockImplementation(async (command, rawArgs) => {
      if (command === "list_model_bookmarks") return snapshot();
      if (command === "set_model_bookmark") {
        const { bookmark, bookmarked } = rawArgs as {
          bookmark: Record<string, unknown>;
          bookmarked: boolean;
        };
        bookmarks = bookmarked ? [bookmark] : [];
        return snapshot();
      }
      return defaultInvoke(command, rawArgs);
    });

    render(<App />);
    await openSetup();
    const detail = screen.getByRole("region", { name: "Model details" });
    await within(detail).findByRole("heading", {
      name: "Stable Diffusion 1.5",
      level: 2,
    });
    expect(
      screen.queryByRole("button", {
        name: /bookmark.*Stable Diffusion 1\.5/i,
      }),
    ).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Bookmarks" }));
    fireEvent.click(
      within(screen.getByRole("region", { name: "Bookmarks" })).getByRole(
        "button",
        { name: "Remove bookmark for Stable Diffusion 1.5" },
      ),
    );
    expect(await screen.findByText(/No visible bookmarks yet/)).toBeVisible();
    expect(invokeMock).toHaveBeenCalledWith(
      "set_model_bookmark",
      expect.objectContaining({ bookmarked: false }),
    );
  });

  it("counts shared local files on every matching model page", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    const checkpoint = localImports.imports[0];
    const encoder = {
      ...checkpoint,
      sha256: "d".repeat(64),
      displayName: "clip-l.safetensors",
      sourcePath: "/models/clip-l.safetensors",
      filePath: "/models/clip-l.safetensors",
    };
    const page: ModelBookmark = {
      kind: "huggingface",
      modelId: "owner/sdxl",
      displayName: "owner/sdxl",
      creator: "owner",
      architecture: null,
      sourcePath: null,
      mature: null,
      fileHashes: [checkpoint.sha256!, encoder.sha256],
    };
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "list_local_imports")
        return { apiVersion: "1.0", imports: [checkpoint, encoder] };
      if (command === "list_model_bookmarks")
        return {
          apiVersion: "1.0",
          bookmarks: [],
          downloadedPages: [
            page,
            {
              ...page,
              modelId: "owner/flux",
              displayName: "owner/flux",
              fileHashes: [encoder.sha256],
            },
          ],
          links: [
            {
              kind: page.kind,
              modelId: page.modelId,
              sha256: checkpoint.sha256,
            },
          ],
          localStates: [],
          hiddenCount: 0,
        };
      if (command === "get_hugging_face_model")
        throw new Error("Catalog offline");
      return defaultInvoke(command, args);
    });
    render(<App />);
    const files = await screen.findByRole("region", { name: "Files" });
    expect(
      await within(files).findByRole("button", { name: /^owner\/sdxl,/ }),
    ).toHaveTextContent("2 local files");
    expect(
      within(files).getByRole("button", { name: /^owner\/flux,/ }),
    ).toHaveTextContent("1 local file");
    expect(within(files).queryByText(encoder.displayName)).toBeNull();
    fireEvent.click(
      within(files).getByRole("button", { name: /^owner\/sdxl,/ }),
    );
    const details = screen.getByRole("region", { name: "Model details" });
    const expand = await within(details).findByLabelText(
      `Local file details for ${encoder.displayName}`,
    );
    fireEvent.click(expand);
    expect(await within(details).findByText(encoder.filePath)).toBeVisible();
  });

  it("groups downloaded files under unstarred source pages with expandable inline details", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    const item = localImports.imports[0];
    const page: ModelBookmark = {
      kind: "huggingface",
      modelId: huggingFaceModel.id,
      displayName: huggingFaceModel.id,
      creator: "owner",
      architecture: null,
      sourcePath: null,
      mature: null,
      fileHashes: [],
    };
    const second = {
      ...item,
      displayName: "second.safetensors",
      sourcePath: "/models/second.safetensors",
      filePath: "/models/second.safetensors",
      sha256: "d".repeat(64),
    };
    const duplicate = {
      ...item,
      sourcePath: "/models/another-copy.safetensors",
      filePath: "/models/another-copy.safetensors",
    };
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "list_local_imports")
        return {
          apiVersion: "1.0",
          imports: [item, second, duplicate, localImports.imports[1]],
        };
      if (command === "list_model_bookmarks")
        return {
          apiVersion: "1.0",
          bookmarks: [],
          downloadedPages: [page],
          links: [item, second].map((file) => ({
            kind: page.kind,
            modelId: page.modelId,
            sha256: file.sha256,
          })),
          localStates: [],
          hiddenCount: 0,
        };
      if (command === "get_hugging_face_model")
        return {
          apiVersion: "1.0",
          credentialAvailable: false,
          model: {
            ...huggingFaceModel,
            files: [
              {
                path: "checkpoint.safetensors",
                sha256: item.sha256,
                sizeBytes: item.sizeBytes,
              },
              {
                path: "second.safetensors",
                sha256: second.sha256,
                sizeBytes: second.sizeBytes,
              },
              huggingFaceModel.files[1],
            ],
          },
        };
      return defaultInvoke(command, args);
    });
    render(<App />);
    const files = await screen.findByRole("region", { name: "Files" });
    fireEvent.click(
      await within(files).findByRole("button", { name: /^owner\/sdxl-model,/ }),
    );
    expect(within(files).queryByText(item.displayName)).toBeNull();
    expect(within(files).getByText("unknown.safetensors")).toBeVisible();
    const detail = screen.getByRole("region", { name: "Model details" });
    const [expand, duplicateDetails] = await within(detail).findAllByText(
      "Local file details",
      {
        selector: "summary",
      },
    );
    fireEvent.click(expand);
    await waitFor(() => expect(expand.parentElement).toHaveAttribute("open"));
    expect(await within(detail).findByText(item.filePath)).toBeVisible();
    expect(
      within(detail).getByRole("button", { name: "Create with this file" }),
    ).toBeVisible();
    fireEvent.click(duplicateDetails);
    expect(await within(detail).findByText(duplicate.filePath)).toBeVisible();
    const fileList = within(detail).getByRole("list", { name: "Files" });
    const description = await within(detail).findByText(
      "A model for landscape illustrations.",
    );
    expect(
      fileList.compareDocumentPosition(description) &
        Node.DOCUMENT_POSITION_FOLLOWING,
    ).toBeTruthy();
    const link = within(detail).getByRole("link", {
      name: "View on Hugging Face",
    });
    expect(link.nextElementSibling).toHaveAttribute(
      "aria-label",
      "Close details",
    );
    expect(link).not.toHaveTextContent("View on");
  });

  it.each(["huggingface", "civitai"] as const)(
    "keeps local actions on an unstarred %s source page available offline and after confirmed removal",
    async (kind) => {
      const defaultInvoke = invokeMock.getMockImplementation()!;
      let items = [...localImports.imports];
      const item = items[0];
      const page: ModelBookmark = {
        kind,
        modelId: kind === "huggingface" ? "owner/offline" : "42",
        displayName: "owner/offline",
        creator: "owner",
        architecture: null,
        sourcePath: null,
        mature: kind === "civitai" ? false : null,
        fileHashes: [],
      };
      const review = {
        sourcePath: item.sourcePath,
        filePath: item.filePath,
        sha256: item.sha256,
        sizeBytes: item.sizeBytes,
        managed: false,
        affectedModels: [],
        affectedRecipes: [],
      };
      invokeMock.mockImplementation(async (command, args) => {
        if (command === "list_local_imports")
          return { apiVersion: "1.0", imports: items };
        if (command === "list_model_bookmarks")
          return {
            apiVersion: "1.0",
            bookmarks: [],
            downloadedPages: [page],
            links: [
              { kind: page.kind, modelId: page.modelId, sha256: item.sha256 },
            ],
            localStates: [],
            hiddenCount: 0,
          };
        if (
          command === "get_hugging_face_model" ||
          command === "get_civitai_model"
        )
          throw new Error("Catalog offline");
        if (command === "reveal_local_model_file") return undefined;
        if (command === "review_local_file_removal")
          return { apiVersion: "1.0", review };
        if (command === "remove_local_file") {
          items = items.slice(1);
          return undefined;
        }
        return defaultInvoke(command, args);
      });
      render(<App />);
      fireEvent.click(
        await screen.findByRole("button", { name: /^owner\/offline,/ }),
      );
      const detail = screen.getByRole("region", { name: "Model details" });
      expect(await within(detail).findByRole("alert")).toHaveTextContent(
        "Catalog offline",
      );
      fireEvent.click(
        await within(detail).findByText("Local file details", {
          selector: "summary",
        }),
      );
      const reveal = await within(detail).findByRole("button", {
        name: /Show in (Finder|file manager)/,
      });
      fireEvent.click(reveal);
      await waitFor(() =>
        expect(invokeMock).toHaveBeenCalledWith("reveal_local_model_file", {
          sourcePath: item.sourcePath,
        }),
      );
      fireEvent.click(
        within(detail).getByRole("button", { name: "Remove from list" }),
      );
      const dialog = await screen.findByRole("dialog", {
        name: "Remove this file from the list?",
      });
      expect(invokeMock).not.toHaveBeenCalledWith(
        "remove_local_file",
        expect.anything(),
      );
      fireEvent.click(
        within(dialog).getByRole("button", { name: "Confirm removal" }),
      );
      await waitFor(() =>
        expect(within(detail).queryByText(item.displayName)).toBeNull(),
      );
      expect(
        within(detail).getByRole("heading", { name: page.displayName }),
      ).toBeVisible();
      expect(invokeMock).toHaveBeenCalledWith("remove_local_file", {
        approved: review,
        confirmed: true,
      });
    },
  );

  it("shows exact-file transfer events and retry/cancel in place without matching duplicate names", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    const model = { ...huggingFaceModel, gated: false };
    const source = {
      kind: "huggingface" as const,
      modelId: model.id,
      revision: model.revision,
      filePath: model.files[0].path,
      sha256: model.files[0].sha256,
    };
    let job = downloadJob("a", { displayName: "model.safetensors", source });
    const unrelated = downloadJob("b", {
      displayName: job.displayName,
      status: "downloading",
      source: { ...source, modelId: "another/model" },
    });
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "list_download_jobs")
        return { apiVersion: "1.0", jobs: [unrelated, job] };
      if (command === "get_hugging_face_model")
        return { apiVersion: "1.0", model, credentialAvailable: false };
      if (command === "cancel_download_job") {
        job = { ...job, status: "cancelled" };
        return { apiVersion: "1.0", job };
      }
      if (command === "retry_download_job") {
        job = { ...job, status: "queued", error: null };
        return { apiVersion: "1.0", job };
      }
      return defaultInvoke(command, args);
    });
    render(<App />);
    await openSearch();
    fireEvent.click(screen.getByRole("button", { name: "Search" }));
    fireEvent.click(
      await screen.findByRole("button", { name: /^owner\/sdxl-model/ }),
    );
    const detail = screen.getByRole("region", { name: "Model details" });
    await within(detail).findByRole("button", { name: "Remove from queue" });
    expect(within(detail).queryByRole("progressbar")).toBeNull();
    job = { ...job, status: "downloading", receivedBytes: 512 };
    emitDownloadJob(job);
    expect(within(detail).getByRole("progressbar")).toHaveAttribute(
      "value",
      "512",
    );
    expect(
      within(detail).getByRole("checkbox", {
        name: "Select model.safetensors for download",
      }),
    ).toBeDisabled();
    job = { ...job, status: "failed", error: "Connection lost" };
    emitDownloadJob(job);
    expect(within(detail).getByRole("alert")).toHaveTextContent(
      "Connection lost",
    );
    fireEvent.click(within(detail).getByRole("button", { name: "Retry" }));
    await within(detail).findByRole("button", { name: "Remove from queue" });
    fireEvent.click(
      within(detail).getByRole("button", { name: "Remove from queue" }),
    );
    await waitFor(() =>
      expect(
        within(detail).queryByRole("button", { name: "Remove from queue" }),
      ).toBeNull(),
    );
    expect(
      within(detail).getByRole("checkbox", {
        name: "Select model.safetensors for download",
      }),
    ).toBeEnabled();
    expect(invokeMock).toHaveBeenCalledWith("retry_download_job", {
      id: job.id,
    });
    expect(invokeMock).toHaveBeenCalledWith("cancel_download_job", {
      id: job.id,
    });
  });

  it("keeps bookmarks on model pages without individual-file stars", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    const hash = localImports.imports[0].sha256!;
    const model = {
      ...huggingFaceModel,
      files: [{ ...huggingFaceModel.files[0], sha256: hash }],
    };
    const remote: ModelBookmark = {
      kind: "huggingface",
      modelId: model.id,
      displayName: model.id,
      creator: "owner",
      architecture: null,
      sourcePath: null,
      mature: null,
      fileHashes: [],
    };
    let saved = false;
    const snapshot = () => ({
      apiVersion: "1.0",
      bookmarks: saved ? [remote] : [],
      links: [{ kind: "huggingface", modelId: model.id, sha256: hash }],
      localStates: [
        { sourcePath: localImports.imports[0].sourcePath, bookmarked: saved },
      ],
      hiddenCount: 0,
    });
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "list_model_bookmarks") return snapshot();
      if (command === "set_model_bookmark") {
        saved = (args as { bookmarked: boolean }).bookmarked;
        return snapshot();
      }
      if (command === "search_hugging_face_models")
        return { apiVersion: "1.0", models: [model] };
      if (command === "get_hugging_face_model")
        return { apiVersion: "1.0", model, credentialAvailable: false };
      return defaultInvoke(command, args);
    });

    render(<App />);
    await openSearch();
    fireEvent.click(screen.getByRole("button", { name: "Search" }));
    fireEvent.click(
      await screen.findByRole("button", { name: "Bookmark owner/sdxl-model" }),
    );
    await screen.findByRole("button", {
      name: "Remove bookmark for owner/sdxl-model",
    });
    fireEvent.click(screen.getByRole("button", { name: "My models" }));
    const files = screen.getByRole("region", { name: "Files" });
    expect(
      within(files).queryByRole("button", {
        name: /bookmark/i,
      }),
    ).toBeNull();
    fireEvent.click(
      within(files).getByRole("button", {
        name: /^local-checkpoint\.safetensors, Imported/,
      }),
    );
    const detail = screen.getByRole("region", { name: "Model details" });
    expect(
      within(detail).queryByRole("button", { name: /bookmark/i }),
    ).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Bookmarks" }));
    fireEvent.click(
      within(screen.getByRole("region", { name: "Bookmarks" })).getByRole(
        "button",
        { name: "Remove bookmark for owner/sdxl-model" },
      ),
    );
    await waitFor(() => expect(saved).toBe(false));
    fireEvent.click(screen.getByRole("button", { name: "Find a model" }));
    expect(
      screen.getByRole("button", { name: "Bookmark owner/sdxl-model" }),
    ).toHaveAttribute("aria-pressed", "false");
    expect(invokeMock).not.toHaveBeenCalledWith(
      "remove_local_file",
      expect.anything(),
    );
  });

  it("keeps load and save failures visible without optimistic state, and retries", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    let loadFails = true;
    let saveFails = true;
    let saved: ModelBookmark[] = [];
    const snapshot = () => ({
      apiVersion: "1.0",
      bookmarks: saved,
      links: [],
      localStates: [],
      hiddenCount: 0,
    });
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "list_model_bookmarks") {
        if (loadFails) throw "Registry cannot be read";
        return snapshot();
      }
      if (command === "set_model_bookmark") {
        if (saveFails) throw "Registry is read-only";
        const { bookmark, bookmarked } = args as {
          bookmark: ModelBookmark;
          bookmarked: boolean;
        };
        saved = bookmarked ? [bookmark] : [];
        return snapshot();
      }
      return defaultInvoke(command, args);
    });
    render(<App />);
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Registry cannot be read",
    );
    const star = await findPageBookmark();
    expect(star).toBeDisabled();
    loadFails = false;
    fireEvent.click(screen.getByRole("button", { name: "Retry bookmarks" }));
    await waitFor(() => expect(star).toBeEnabled());
    fireEvent.click(star);
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Registry is read-only",
    );
    expect(star).toHaveAttribute("aria-pressed", "false");
    fireEvent(window, new Event("focus"));
    await waitFor(() =>
      expect(
        invokeMock.mock.calls.filter(
          ([command]) => command === "list_model_bookmarks",
        ).length,
      ).toBeGreaterThanOrEqual(3),
    );
    expect(screen.getByRole("alert")).toHaveTextContent(
      "Registry is read-only",
    );
    saveFails = false;
    fireEvent.click(
      screen.getByRole("button", { name: "Retry saving bookmark" }),
    );
    expect(
      await screen.findByRole("button", {
        name: "Remove bookmark for owner/sdxl-model",
      }),
    ).toHaveAttribute("aria-pressed", "true");
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("keeps catalog results available while showing a bookmark refresh warning", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "search_hugging_face_models")
        return {
          apiVersion: "1.0",
          models: [huggingFaceModel],
          bookmarkWarning: "Registry is read-only",
        };
      return defaultInvoke(command, args);
    });
    render(<App />);
    await openSearch();
    fireEvent.click(screen.getByRole("button", { name: "Search" }));
    expect(await screen.findByText("owner/sdxl-model")).toBeVisible();
    expect(screen.getByRole("alert")).toHaveTextContent(
      "Registry is read-only",
    );
    expect(screen.getByRole("alert")).toHaveTextContent(/bookmark matching/i);
  });

  it.each([
    {
      label: "Hugging Face",
      command: "get_hugging_face_model",
      model: huggingFaceModel,
      row: /^owner\/sdxl-model/,
    },
    {
      label: "CivitAI",
      command: "get_civitai_model",
      model: civitaiModel,
      row: /^DreamShaper/,
    },
  ])(
    "keeps $label details usable when bookmark observation fails",
    async ({ command, model, row }) => {
      const defaultInvoke = invokeMock.getMockImplementation()!;
      invokeMock.mockImplementation(async (requested, args) => {
        if (requested === command)
          return {
            apiVersion: "1.0",
            model,
            credentialAvailable: false,
            bookmarkWarning: "Registry is read-only",
          };
        if (
          requested === "search_civitai_models" ||
          requested === "get_civitai_version_examples"
        )
          return civitaiCommands(requested, args);
        return defaultInvoke(requested, args);
      });
      render(<App />);
      await openSearch();
      fireEvent.click(screen.getByRole("button", { name: "Search" }));
      fireEvent.click(await screen.findByRole("button", { name: row }));
      expect(
        await screen.findByText(/Bookmark matching could not be refreshed/i),
      ).toHaveTextContent("Registry is read-only");
      const count = invokeMock.mock.calls.filter(
        ([name]) => name === "list_model_bookmarks",
      ).length;
      fireEvent.focus(window);
      await waitFor(() =>
        expect(
          invokeMock.mock.calls.filter(
            ([name]) => name === "list_model_bookmarks",
          ).length,
        ).toBeGreaterThan(count),
      );
      expect(
        screen.getByText(/Bookmark matching could not be refreshed/i),
      ).toBeVisible();
      expect(
        screen.getByRole("region", { name: "Model details" }),
      ).toHaveTextContent(
        model.id === 4384 ? "DreamShaper" : "owner/sdxl-model",
      );
    },
  );

  it("does not let an older bookmark load overwrite a later successful save", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    let resolveStale: (value: unknown) => void = () => {
      throw new Error("The stale read did not start");
    };
    const stale = new Promise((resolve) => {
      resolveStale = resolve;
    });
    let loads = 0;
    let staleLoad = Number.POSITIVE_INFINITY;
    let saved: ModelBookmark[] = [];
    const snapshot = () => ({
      apiVersion: "1.0",
      bookmarks: saved,
      links: [],
      localStates: [],
      hiddenCount: 0,
    });
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "list_model_bookmarks") {
        loads += 1;
        return loads === staleLoad ? stale : snapshot();
      }
      if (command === "set_model_bookmark") {
        saved = [(args as { bookmark: ModelBookmark }).bookmark];
        return snapshot();
      }
      return defaultInvoke(command, args);
    });
    render(<App />);
    const star = await findPageBookmark();
    await waitFor(() => expect(star).toBeEnabled());
    staleLoad = loads + 1;
    fireEvent(window, new Event("focus"));
    await waitFor(() => expect(loads).toBe(staleLoad));
    fireEvent.click(star);
    await screen.findByRole("button", {
      name: "Remove bookmark for owner/sdxl-model",
    });
    await act(async () => {
      resolveStale({ ...snapshot(), bookmarks: [] });
      await stale;
    });
    expect(
      screen.getByRole("button", {
        name: "Remove bookmark for owner/sdxl-model",
      }),
    ).toHaveAttribute("aria-pressed", "true");
  });

  it("waits for an in-flight bookmark save before refreshing the snapshot", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    let resolveSave: (value: unknown) => void = () => {
      throw new Error("Bookmark save did not start");
    };
    const saving = new Promise((resolve) => {
      resolveSave = resolve;
    });
    let saved: ModelBookmark[] = [];
    let loads = 0;
    const snapshot = () => ({
      apiVersion: "1.0",
      bookmarks: saved,
      links: [],
      localStates: [],
      hiddenCount: 0,
    });
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "list_model_bookmarks") {
        loads += 1;
        return snapshot();
      }
      if (command === "set_model_bookmark") {
        saved = [(args as { bookmark: ModelBookmark }).bookmark];
        return saving;
      }
      return defaultInvoke(command, args);
    });
    render(<App />);
    const star = await findPageBookmark();
    await waitFor(() => expect(star).toBeEnabled());
    const loadsBeforeSave = loads;
    fireEvent.click(star);
    expect(star).toBeDisabled();
    fireEvent(window, new Event("focus"));
    expect(loads).toBe(loadsBeforeSave);
    await act(async () => {
      resolveSave(snapshot());
      await saving;
    });
    await waitFor(() => expect(loads).toBe(loadsBeforeSave + 1));
    expect(
      await screen.findByRole("button", {
        name: "Remove bookmark for owner/sdxl-model",
      }),
    ).toHaveAttribute("aria-pressed", "true");
  });

  it("browses cached model pages offline without listing legacy file bookmarks", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    const saved: ModelBookmark[] = [
      {
        kind: "civitai",
        modelId: "4384",
        displayName: "DreamShaper",
        creator: "Lykon",
        architecture: "SD 1.5",
        sourcePath: null,
        mature: false,
        fileHashes: [],
      },
      {
        kind: "local",
        modelId: `sha256:${"f".repeat(64)}`,
        displayName: "missing.safetensors",
        creator: null,
        architecture: "SD 1.5",
        sourcePath: "/models/missing.safetensors",
        mature: null,
        fileHashes: [],
      },
    ];
    const snapshot = {
      apiVersion: "1.0",
      bookmarks: saved,
      links: [],
      localStates: [],
      hiddenCount: 0,
    };
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "list_model_bookmarks") return snapshot;
      if (command === "get_civitai_model") throw "CivitAI is offline";
      return defaultInvoke(command, args);
    });

    render(<App />);
    fireEvent.click(await screen.findByRole("button", { name: "Bookmarks" }));
    const list = screen.getByRole("region", { name: "Bookmarks" });
    expect(await within(list).findByText("DreamShaper")).toBeVisible();
    expect(within(list).getByText("by Lykon")).toBeVisible();
    expect(within(list).queryByText("missing.safetensors")).toBeNull();
    fireEvent.click(
      within(list).getByRole("button", { name: "Open DreamShaper" }),
    );
    const detail = screen.getByRole("region", { name: "Model details" });
    expect(await within(detail).findByRole("alert")).toHaveTextContent(
      "CivitAI is offline",
    );
    expect(
      await within(detail).findByRole("heading", { name: "DreamShaper" }),
    ).toBeVisible();
    expect(
      within(detail).getByText(/availability may have changed/i),
    ).toBeVisible();
    expect(
      within(detail).getByRole("button", { name: "Retry model details" }),
    ).toBeVisible();
    expect(invokeMock).not.toHaveBeenCalledWith(
      "remove_local_file",
      expect.anything(),
    );
  });

  it("immediately hides mature results and rejects a pending detail after the setting is disabled", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    const model = { ...civitaiModel, id: 77, name: "Mature model", nsfw: true };
    const saved: ModelBookmark = {
      kind: "civitai",
      modelId: "77",
      displayName: model.name,
      creator: model.creator,
      architecture: "SD 1.5",
      sourcePath: null,
      mature: true,
      fileHashes: [],
    };
    let settings = { ...savedSettings, showMatureCatalogResults: true };
    let resolveDetail: (value: unknown) => void = () => {
      throw new Error("Model details did not start");
    };
    const detailResponse = new Promise((resolve) => {
      resolveDetail = resolve;
    });
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "get_user_settings") return settings;
      if (command === "set_user_settings") {
        settings = (args as { settings: typeof settings }).settings;
        return undefined;
      }
      if (command === "list_model_bookmarks")
        return {
          apiVersion: "1.0",
          bookmarks: settings.showMatureCatalogResults ? [saved] : [],
          links: [],
          localStates: [],
          hiddenCount: settings.showMatureCatalogResults ? 0 : 1,
        };
      if (command === "search_civitai_models")
        return { apiVersion: "1.0", models: [model], matureHidden: false };
      if (command === "get_civitai_model") return detailResponse;
      return defaultInvoke(command, args);
    });
    render(<App />);
    await openSearch();
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("get_user_settings"),
    );
    fireEvent.click(screen.getByRole("button", { name: "Search" }));
    fireEvent.click(
      await screen.findByRole("button", { name: /^Mature model/ }),
    );
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("get_civitai_model", {
        modelId: 77,
      }),
    );
    fireEvent.click(screen.getByRole("button", { name: "Settings" }));
    const mature = await screen.findByRole("checkbox", {
      name: "Show models CivitAI marks as mature (NSFW)",
    });
    await waitFor(() => expect(mature).toBeChecked());
    fireEvent.click(mature);
    await waitFor(() => expect(settings.showMatureCatalogResults).toBe(false));
    fireEvent.click(screen.getByRole("button", { name: "Models" }));
    await act(async () => {
      resolveDetail({ apiVersion: "1.0", model, credentialAvailable: false });
      await detailResponse;
    });
    expect(screen.queryByText("Mature model")).toBeNull();
    expect(
      screen.getByText(/hidden by your mature-content setting/i),
    ).toBeVisible();
    fireEvent.click(screen.getByRole("button", { name: "Bookmarks" }));
    expect(screen.queryByText("Mature model")).toBeNull();
    expect(screen.getByText(/1 bookmark.*hidden/i)).toBeVisible();
  });

  it("does not reveal cached CivitAI details when an online refresh finds they are mature", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    const saved: ModelBookmark = {
      kind: "civitai",
      modelId: "4384",
      displayName: "DreamShaper",
      creator: "Lykon",
      architecture: "SD 1.5",
      sourcePath: null,
      mature: false,
      fileHashes: [],
    };
    let discoveredMature = false;
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "list_model_bookmarks")
        return {
          apiVersion: "1.0",
          bookmarks: discoveredMature ? [] : [saved],
          links: [],
          localStates: [],
          hiddenCount: discoveredMature ? 1 : 0,
        };
      if (command === "get_civitai_model") {
        discoveredMature = true;
        throw "CIVITAI_MATURE_HIDDEN: CivitAI marks this model as mature. Turn on mature CivitAI models in Settings to view it.";
      }
      return defaultInvoke(command, args);
    });
    render(<App />);
    fireEvent.click(await screen.findByRole("button", { name: "Bookmarks" }));
    fireEvent.click(
      await screen.findByRole("button", { name: "Open DreamShaper" }),
    );
    const detail = screen.getByRole("region", { name: "Model details" });
    expect(await within(detail).findByRole("alert")).toHaveTextContent(
      /marks this model as mature/i,
    );
    await screen.findByText(/1 bookmark.*hidden/i);
    expect(within(detail).queryByText("DreamShaper")).toBeNull();
    expect(within(detail).queryByText(/Lykon/)).toBeNull();
    expect(
      within(detail).queryByRole("button", {
        name: /bookmark for DreamShaper/i,
      }),
    ).toBeNull();
  });

  it("fails closed for a newly mature model even if its cached bookmark cannot be updated", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    const saved: ModelBookmark = {
      kind: "civitai",
      modelId: "4384",
      displayName: "DreamShaper",
      creator: "Lykon",
      architecture: "SD 1.5",
      sourcePath: null,
      mature: false,
      fileHashes: [],
    };
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "list_model_bookmarks")
        return {
          apiVersion: "1.0",
          bookmarks: [saved],
          links: [],
          localStates: [],
          hiddenCount: 0,
        };
      if (command === "search_civitai_models")
        return {
          apiVersion: "1.0",
          models: [civitaiModel],
          matureHidden: true,
        };
      if (command === "get_civitai_model")
        throw "CIVITAI_MATURE_HIDDEN: CivitAI marks this model as mature. Cannot refresh model bookmarks: Registry is read-only.";
      return defaultInvoke(command, args);
    });
    render(<App />);
    fireEvent.click(await screen.findByRole("button", { name: "Bookmarks" }));
    fireEvent.click(
      await screen.findByRole("button", { name: "Open DreamShaper" }),
    );
    expect(await screen.findByRole("alert")).toHaveTextContent(
      /marks this model as mature/i,
    );
    expect(screen.queryByText("DreamShaper")).toBeNull();
    expect(screen.queryByText(/Lykon/)).toBeNull();
    expect(screen.getByText(/1 bookmark.*hidden/i)).toBeVisible();
    expect(screen.getByRole("alert")).toHaveTextContent(
      "Registry is read-only",
    );
    fireEvent.click(screen.getByRole("button", { name: "Find a model" }));
    fireEvent.click(screen.getByRole("button", { name: "Search" }));
    await screen.findByText("owner/sdxl-model");
    expect(screen.queryByText("DreamShaper")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Bookmarks" }));
    expect(screen.getByText(/1 bookmark.*hidden/i)).toBeVisible();
  });

  it("fails closed when the visibility of cached CivitAI details cannot be checked", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    const saved: ModelBookmark = {
      kind: "civitai",
      modelId: "4384",
      displayName: "DreamShaper",
      creator: "Lykon",
      architecture: "SD 1.5",
      sourcePath: null,
      mature: false,
      fileHashes: [],
    };
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "list_model_bookmarks")
        return {
          apiVersion: "1.0",
          bookmarks: [saved],
          links: [],
          localStates: [],
          hiddenCount: 0,
        };
      if (command === "get_civitai_model")
        throw 'CIVITAI_VISIBILITY_UNKNOWN: {"modelIds":[4384],"message":"Cannot check model visibility: Registry unavailable."}';
      return defaultInvoke(command, args);
    });
    render(<App />);
    fireEvent.click(await screen.findByRole("button", { name: "Bookmarks" }));
    fireEvent.click(
      await screen.findByRole("button", { name: "Open DreamShaper" }),
    );
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Cannot check model visibility: Registry unavailable",
    );
    expect(screen.queryByText("DreamShaper")).toBeNull();
    expect(screen.queryByText(/Lykon/)).toBeNull();
    expect(screen.getByText(/1 bookmark.*hidden/i)).toBeVisible();
  });

  it.each([
    {
      name: "filtered mature results cannot be saved",
      search: {
        apiVersion: "1.0",
        models: [],
        matureHidden: true,
        hiddenModelIds: [4384],
        bookmarkWarning: "Registry is read-only",
      },
      error: false,
    },
    {
      name: "search cannot check model visibility",
      search:
        'CIVITAI_VISIBILITY_UNKNOWN: {"modelIds":[4384],"message":"Cannot check model visibility: Registry unavailable."}',
      error: true,
    },
    {
      name: "the visibility error cannot identify affected models",
      search: "CIVITAI_VISIBILITY_UNKNOWN: invalid",
      error: true,
    },
  ])(
    "hides stale cached CivitAI details when $name",
    async ({ search, error }) => {
      const defaultInvoke = invokeMock.getMockImplementation()!;
      const saved: ModelBookmark = {
        kind: "civitai",
        modelId: "4384",
        displayName: "DreamShaper",
        creator: "Lykon",
        architecture: "SD 1.5",
        sourcePath: null,
        mature: false,
        fileHashes: [],
      };
      invokeMock.mockImplementation(async (command, args) => {
        if (command === "list_model_bookmarks")
          return {
            apiVersion: "1.0",
            bookmarks: [saved],
            links: [],
            localStates: [],
            hiddenCount: 0,
          };
        if (command === "search_civitai_models") {
          if (error) throw search;
          return search;
        }
        return defaultInvoke(command, args);
      });
      render(<App />);
      fireEvent.click(
        await screen.findByRole("button", { name: "Find a model" }),
      );
      fireEvent.click(screen.getByRole("button", { name: "Search" }));
      expect(await screen.findByRole("alert")).toHaveTextContent(
        error ? "Cannot check model visibility" : "Registry is read-only",
      );
      fireEvent.click(screen.getByRole("button", { name: "Bookmarks" }));
      expect(screen.queryByText("DreamShaper")).toBeNull();
      expect(screen.queryByText(/Lykon/)).toBeNull();
      expect(screen.getByText(/1 bookmark.*hidden/i)).toBeVisible();
    },
  );

  it("keeps a visibility failure after the user closes the pending detail", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    const saved: ModelBookmark = {
      kind: "civitai",
      modelId: "4384",
      displayName: "DreamShaper",
      creator: "Lykon",
      architecture: "SD 1.5",
      sourcePath: null,
      mature: false,
      fileHashes: [],
    };
    let rejectDetail: (failure: string) => void = () => {
      throw new Error("The detail request did not start");
    };
    const detail = new Promise((_resolve, reject) => {
      rejectDetail = reject;
    });
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "list_model_bookmarks")
        return {
          apiVersion: "1.0",
          bookmarks: [saved],
          links: [],
          localStates: [],
          hiddenCount: 0,
        };
      if (command === "get_civitai_model") return detail;
      return defaultInvoke(command, args);
    });
    render(<App />);
    fireEvent.click(await screen.findByRole("button", { name: "Bookmarks" }));
    fireEvent.click(
      await screen.findByRole("button", { name: "Open DreamShaper" }),
    );
    fireEvent.click(screen.getByRole("button", { name: "Close details" }));
    await act(async () => {
      rejectDetail(
        'CIVITAI_VISIBILITY_UNKNOWN: {"modelIds":[4384],"message":"Cannot check model visibility: Registry unavailable."}',
      );
      await detail.catch(() => undefined);
    });
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Registry unavailable",
    );
    expect(screen.queryByText("DreamShaper")).toBeNull();
    expect(screen.getByText(/1 bookmark.*hidden/i)).toBeVisible();
  });

  it("does not let an older safe detail clear a newer unsaved mature observation", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    const saved: ModelBookmark = {
      kind: "civitai",
      modelId: "4384",
      displayName: "DreamShaper",
      creator: "Lykon",
      architecture: "SD 1.5",
      sourcePath: null,
      mature: false,
      fileHashes: [],
    };
    let settings = { ...savedSettings, showMatureCatalogResults: true };
    let resolveDetail: (response: unknown) => void = () => {
      throw new Error("The earlier detail did not start");
    };
    const earlierDetail = new Promise((resolve) => {
      resolveDetail = resolve;
    });
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "get_user_settings") return settings;
      if (command === "set_user_settings") {
        settings = (args as { settings: typeof settings }).settings;
        return undefined;
      }
      if (command === "list_model_bookmarks")
        return {
          apiVersion: "1.0",
          bookmarks: [saved],
          links: [],
          localStates: [],
          hiddenCount: 0,
        };
      if (command === "get_civitai_model") return earlierDetail;
      if (command === "search_civitai_models")
        return {
          apiVersion: "1.0",
          models: [{ ...civitaiModel, nsfw: true }],
          matureHidden: false,
          bookmarkWarning: "Registry is read-only",
        };
      if (command === "get_civitai_version_examples")
        return civitaiCommands(command, args);
      return defaultInvoke(command, args);
    });
    render(<App />);
    fireEvent.click(await screen.findByRole("button", { name: "Bookmarks" }));
    fireEvent.click(
      await screen.findByRole("button", { name: "Open DreamShaper" }),
    );
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("get_civitai_model", {
        modelId: 4384,
      }),
    );
    fireEvent.click(screen.getByRole("button", { name: "Find a model" }));
    fireEvent.click(screen.getByRole("button", { name: "Search" }));
    await screen.findByText(/Bookmark matching could not be refreshed/i);
    await act(async () => {
      resolveDetail({
        apiVersion: "1.0",
        model: civitaiModel,
        credentialAvailable: false,
      });
      await earlierDetail;
    });
    fireEvent.click(screen.getByRole("button", { name: "Settings" }));
    const mature = await screen.findByRole("checkbox", {
      name: "Show models CivitAI marks as mature (NSFW)",
    });
    await waitFor(() => expect(mature).toBeChecked());
    fireEvent.click(mature);
    await waitFor(() => expect(settings.showMatureCatalogResults).toBe(false));
    fireEvent.click(screen.getByRole("button", { name: "Models" }));
    fireEvent.click(screen.getByRole("button", { name: "Bookmarks" }));
    const list = screen.getByRole("region", { name: "Bookmarks" });
    expect(within(list).queryByText("DreamShaper")).toBeNull();
    expect(within(list).getByText(/1 bookmark.*hidden/i)).toBeVisible();
  });

  it.each([
    {
      label: "allows a later successfully observed safe model to reappear",
      warning: null,
      visible: true,
    },
    {
      label: "keeps a model hidden if its safe observation could not be saved",
      warning: "Registry is read-only",
      visible: false,
    },
  ])("$label", async ({ warning, visible }) => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    const saved: ModelBookmark = {
      kind: "civitai",
      modelId: "4384",
      displayName: "DreamShaper",
      creator: "Lykon",
      architecture: "SD 1.5",
      sourcePath: null,
      mature: false,
      fileHashes: [],
    };
    let settings = { ...savedSettings, showMatureCatalogResults: false };
    let detailCalls = 0;
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "get_user_settings") return settings;
      if (command === "set_user_settings") {
        settings = (args as { settings: typeof settings }).settings;
        return undefined;
      }
      if (command === "list_model_bookmarks")
        return {
          apiVersion: "1.0",
          bookmarks: [saved],
          links: [],
          localStates: [],
          hiddenCount: 0,
        };
      if (command === "get_civitai_model") {
        detailCalls += 1;
        if (detailCalls === 1)
          throw "CIVITAI_MATURE_HIDDEN: CivitAI marks this model as mature.";
        return {
          apiVersion: "1.0",
          model: civitaiModel,
          credentialAvailable: false,
          bookmarkWarning: warning,
        };
      }
      if (command === "get_civitai_version_examples")
        return civitaiCommands(command, args);
      return defaultInvoke(command, args);
    });
    render(<App />);
    fireEvent.click(await screen.findByRole("button", { name: "Bookmarks" }));
    fireEvent.click(
      await screen.findByRole("button", { name: "Open DreamShaper" }),
    );
    expect(await screen.findByRole("alert")).toHaveTextContent(
      /marks this model as mature/i,
    );
    fireEvent.click(screen.getByRole("button", { name: "Settings" }));
    const mature = await screen.findByRole("checkbox", {
      name: "Show models CivitAI marks as mature (NSFW)",
    });
    fireEvent.click(mature);
    await waitFor(() => expect(detailCalls).toBeGreaterThanOrEqual(2));
    await waitFor(() => expect(settings.showMatureCatalogResults).toBe(true));
    fireEvent.click(mature);
    await waitFor(() => expect(settings.showMatureCatalogResults).toBe(false));
    fireEvent.click(screen.getByRole("button", { name: "Models" }));
    if (visible) {
      expect(
        await screen.findByRole("button", { name: "Open DreamShaper" }),
      ).toBeVisible();
    } else {
      expect(
        screen.queryByRole("button", { name: "Open DreamShaper" }),
      ).toBeNull();
      expect(screen.getByText(/1 bookmark.*hidden/i)).toBeVisible();
      expect(
        screen.getByText(/Bookmark matching could not be refreshed/i),
      ).toHaveTextContent("Registry is read-only");
    }
  });

  it("lists loaded models, unloads them, limits them, and links to My models", async () => {
    const flux = {
      key: "flux",
      modelId: "setup:flux-schnell",
      displayName: "FLUX.1 schnell",
    };
    const unknown = {
      key: "other",
      modelId: null,
      displayName: "other.safetensors",
    };
    let resident = [flux, unknown];
    let limit: number | null = null;
    const defaultInvoke = invokeMock.getMockImplementation()!;
    invokeMock.mockImplementation(async (command, invokeArgs) => {
      const args = invokeArgs as Record<string, unknown> | undefined;
      if (command === "get_loaded_models") return loadedModels(resident, limit);
      if (command === "unload_loaded_model") {
        resident = resident.filter((model) => model.key !== args?.key);
        return loadedModels(resident, limit);
      }
      if (command === "unload_all_loaded_models") {
        resident = [];
        return loadedModels(resident, limit);
      }
      if (command === "set_max_loaded_models") {
        limit = (args?.maxLoadedModels as number | null) ?? null;
        return loadedModels(resident, limit);
      }
      return defaultInvoke(command, invokeArgs);
    });
    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: "Settings" }));
    const card = await screen.findByRole("region", { name: "Loaded models" });
    await within(card).findByRole("button", { name: "FLUX.1 schnell" });
    const maximum = within(card).getByLabelText("Maximum loaded models");
    expect(maximum).toHaveValue("2");
    expect(
      within(maximum)
        .getAllByRole("option")
        .map((option) => option.textContent),
    ).toEqual(["1", "2", "3"]);
    expect(within(card).getByText("other.safetensors")).toBeVisible();
    expect(
      within(card).queryByRole("button", { name: "other.safetensors" }),
    ).toBeNull();

    fireEvent.click(
      within(card).getByRole("button", { name: "Unload other.safetensors" }),
    );
    await waitFor(() =>
      expect(within(card).queryByText("other.safetensors")).toBeNull(),
    );
    fireEvent.change(within(card).getByLabelText("Maximum loaded models"), {
      target: { value: "1" },
    });
    await waitFor(() => expect(limit).toBe(1));
    await waitFor(() => expect(maximum).toBeEnabled());
    fireEvent.change(maximum, { target: { value: "2" } });
    await waitFor(() => expect(maximum).toHaveValue("2"));
    expect(limit).toBeNull();

    fireEvent.click(
      within(card).getByRole("button", { name: "FLUX.1 schnell" }),
    );
    expect(await screen.findByRole("region", { name: "Setups" })).toBeVisible();

    fireEvent.click(screen.getByRole("button", { name: "Settings" }));
    const reopened = await screen.findByRole("region", {
      name: "Loaded models",
    });
    fireEvent.click(
      await within(reopened).findByRole("button", { name: "Unload all" }),
    );
    expect(
      await within(reopened).findByText("No models are loaded."),
    ).toBeVisible();
  });

  it("keeps saved secrets locked until replacement and clears cancelled drafts", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    invokeMock.mockImplementation(async (command, args) =>
      command === "get_catalog_credential_status"
        ? { apiVersion: "1.0", available: true }
        : defaultInvoke(command, args),
    );
    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: "Settings" }));
    await screen.findByText("API key saved locally on this device");
    expect(
      screen.getAllByText(
        /not protected by Keychain or another OS credential manager/i,
      ),
    ).toHaveLength(2);
    expect(
      screen.getAllByText(/not migrated; enter them again here/i),
    ).toHaveLength(2);
    const key = screen.getByLabelText(
      "CivitAI API key for sign-in-required downloads",
    );
    const token = screen.getByLabelText(
      "Hugging Face access token for approved gated downloads",
    );
    expect(key).toBeDisabled();
    expect(token).toBeDisabled();
    expect(key).toHaveValue("");
    expect(
      screen.queryByRole("button", { name: "Save API key" }),
    ).not.toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: "Save token" }),
    ).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Replace API key" }));
    expect(key).toBeEnabled();
    expect(screen.getByRole("button", { name: "Save API key" })).toBeVisible();
    expect(
      screen.queryByRole("button", { name: "Remove API key" }),
    ).not.toBeInTheDocument();
    fireEvent.change(key, { target: { value: "discarded-secret" } });
    fireEvent.click(screen.getByRole("button", { name: "Cancel replacement" }));
    expect(key).toBeDisabled();
    expect(key).toHaveValue("");
    expect(
      screen.queryByRole("button", { name: "Save API key" }),
    ).not.toBeInTheDocument();
    expect(
      invokeMock.mock.calls.some(
        ([command]) => command === "store_catalog_credential",
      ),
    ).toBe(false);
    fireEvent.click(screen.getByRole("button", { name: "Replace token" }));
    fireEvent.change(token, { target: { value: "replacement-secret" } });
    fireEvent.click(screen.getByRole("button", { name: "Save token" }));
    await screen.findByText(
      "Hugging Face access was saved locally in DM Studio app data.",
    );
    expect(token).toBeDisabled();
    expect(token).toHaveValue("");
  });

  it("opens the LoRA Help topic from the Create info overlay", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "get_generation_options")
        return {
          apiVersion: "1.0",
          runtime: { available: true, message: null, recovery: null },
          models: [
            {
              id: "setup:stable-diffusion-1-5",
              kind: "setup",
              displayName: "Stable Diffusion 1.5",
              architecture: "stable-diffusion-1.5",
              settings: {
                kind: "setup",
                id: "stable-diffusion-1-5",
                revision: 2,
              },
              settingsName: "Stable Diffusion 1.5",
              modelSha256: "a".repeat(64),
              weightBytes: 4265146304,
              readiness: "ready",
              message: null,
              imageToImageSupport: { supported: false, reason: null },
              options: {
                defaults: {
                  width: 512,
                  height: 512,
                  steps: 20,
                  cfgScale: 7,
                  sampler: "euler_a",
                  scheduler: "normal",
                },
                presets: [{ label: "Square", width: 512, height: 512 }],
                steps: { minimum: 1, maximum: 100 },
                cfgScale: { minimum: 1, maximum: 20 },
                width: { minimum: 256, maximum: 1024 },
                height: { minimum: 256, maximum: 1024 },
                dimensionMultiple: 64,
                samplers: ["euler_a"],
                schedulers: ["normal"],
              },
            },
          ],
        };
      return defaultInvoke(command, args);
    });
    render(<App />);
    fireEvent.click(await screen.findByRole("button", { name: "Create" }));
    fireEvent.click(await screen.findByText("Advanced"));
    const info = await screen.findByRole("button", {
      name: "About LoRA adapters",
    });
    fireEvent.click(info);
    fireEvent.click(
      screen.getByRole("button", { name: "More about LoRAs in Help" }),
    );
    expect(screen.getByRole("heading", { name: "LoRA" })).toHaveFocus();
  });

  it("offers offline Help even if the desktop core is unavailable", async () => {
    invokeMock.mockRejectedValue(new Error("offline"));
    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: "Help" }));
    expect(
      screen.getByRole("heading", { name: "Quick reference" }),
    ).toBeVisible();
    fireEvent.click(screen.getByRole("button", { name: /Inference controls/ }));
    expect(screen.getByRole("heading", { name: "Seed" })).toBeVisible();
    await screen.findByRole("alert", { name: "Core connection error" });
  });

  it("persists gallery blurring independently of mature catalog discovery", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    let settings = {
      ...savedSettings,
      blurMatureGalleryImages: true,
      showMatureCatalogResults: true,
    };
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "get_user_settings") return settings;
      if (command === "set_user_settings") {
        settings = (args as { settings: typeof settings }).settings;
        return;
      }
      return defaultInvoke(command, args);
    });
    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: "Settings" }));
    const blur = screen.getByRole("checkbox", {
      name: "Blur potentially NSFW thumbnails",
    });
    expect(blur).toBeChecked();
    fireEvent.click(blur);
    await waitFor(() => expect(blur).not.toBeChecked());
    expect(settings.showMatureCatalogResults).toBe(true);
    cleanup();
    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: "Settings" }));
    await waitFor(() =>
      expect(
        screen.getByRole("checkbox", {
          name: "Blur potentially NSFW thumbnails",
        }),
      ).not.toBeChecked(),
    );
  });

  it("uses Gallery settings for initial NSFW visibility and preserves the local filter across navigation", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    let settings = { ...savedSettings, blurMatureGalleryImages: false };
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "get_user_settings") return settings;
      if (command === "set_user_settings") {
        settings = (args as { settings: typeof settings }).settings;
        return;
      }
      if (command === "list_gallery_images")
        return {
          apiVersion: "1.0",
          images: [
            {
              name: "marked.png",
              width: 1,
              height: 1,
              sizeBytes: 70,
              modifiedUnixMs: 1,
              metadata: { state: "missing" },
              contentRatingOverride: true,
            },
          ],
        };
      if (
        command === "get_gallery_image" ||
        command === "get_gallery_thumbnail"
      )
        return new Uint8Array([137, 80, 78, 71]).buffer;
      return defaultInvoke(command, args);
    });
    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: "Settings" }));
    await waitFor(() =>
      expect(
        screen.getByRole("checkbox", {
          name: "Blur potentially NSFW thumbnails",
        }),
      ).not.toBeChecked(),
    );
    fireEvent.click(screen.getByRole("button", { name: "Gallery" }));
    const include = await screen.findByRole("checkbox", {
      name: "Include NSFW",
    });
    expect(include).toBeChecked();
    expect(screen.getByText("1 of 1 images")).toBeVisible();
    fireEvent.click(include);
    expect(screen.getByText("0 of 1 images")).toBeVisible();
    fireEvent.click(screen.getByRole("button", { name: "Settings" }));
    fireEvent.click(
      screen.getByRole("checkbox", {
        name: "Blur potentially NSFW thumbnails",
      }),
    );
    await waitFor(() => expect(settings.blurMatureGalleryImages).toBe(true));
    fireEvent.click(screen.getByRole("button", { name: "Gallery" }));
    expect(
      screen.getByRole("checkbox", { name: "Include NSFW" }),
    ).not.toBeChecked();
    fireEvent.click(screen.getByRole("button", { name: "Reset filters" }));
    expect(include).not.toBeChecked();
  });

  it("checks only selected Hub files and publishes each result before the next finishes", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    const model = {
      ...huggingFaceModel,
      gated: false,
      files: [
        huggingFaceModel.files[0],
        { path: "second.gguf", sha256: "f".repeat(64), sizeBytes: 123 },
        {
          path: "unselected.safetensors",
          sha256: "a".repeat(64),
          sizeBytes: 123,
        },
      ],
    };
    let resolveSecond: (value: unknown) => void = () => {
      throw new Error("Second check not started");
    };
    const second = new Promise((resolve) => {
      resolveSecond = resolve;
    });
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "get_hugging_face_model")
        return { apiVersion: "1.0", model, credentialAvailable: false };
      if (
        command === "check_hugging_face_files" &&
        (args as { filePaths: string[] }).filePaths[0] === "second.gguf"
      )
        return second;
      return defaultInvoke(command, args);
    });
    render(<App />);
    await openSearch();
    fireEvent.click(screen.getByRole("button", { name: "Search" }));
    fireEvent.click(
      await screen.findByRole("button", { name: /^owner\/sdxl-model/ }),
    );
    const first = await screen.findByRole("checkbox", {
      name: "Select model.safetensors for download",
    });
    expect(
      screen.getByRole("button", { name: "Check compatibility" }),
    ).toBeDisabled();
    fireEvent.click(first);
    fireEvent.click(
      screen.getByRole("checkbox", { name: "Select second.gguf for download" }),
    );
    fireEvent.click(
      screen.getByRole("button", { name: "Check compatibility" }),
    );
    expect(
      await screen.findByRole("button", {
        name: "Checked 1 of 2 selected files",
      }),
    ).toBeDisabled();
    expect(screen.queryByText("Checking…")).toBeNull();
    expect(
      screen.getByText(
        "Can't generate on its own · Stable Diffusion XL diffusion model",
      ),
    ).toBeVisible();
    const calls = invokeMock.mock.calls.filter(
      ([command]) => command === "check_hugging_face_files",
    );
    expect(
      calls.map(([, args]) => (args as { filePaths: string[] }).filePaths),
    ).toEqual([["model.safetensors"], ["second.gguf"]]);
    await act(async () => {
      resolveSecond({
        apiVersion: "1.0",
        checks: [
          {
            filePath: "second.gguf",
            status: "unchecked",
            architecture: null,
            role: null,
            code: null,
            reason: "Source temporarily unavailable",
            usability: null,
          },
        ],
      });
    });
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Check again" })).toBeEnabled(),
    );
    expect(screen.getByText(/Source temporarily unavailable/)).toBeVisible();
    const unselected = screen
      .getByText("unselected.safetensors")
      .closest("label")!;
    expect(
      within(unselected).getByText("Compatibility not checked"),
    ).toBeVisible();
  });

  it("discards CivitAI checks when the selected version changes", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    let finish: (value: unknown) => void = () => {
      throw new Error("Check not started");
    };
    const pending = new Promise((resolve) => {
      finish = resolve;
    });
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "check_civitai_files") return pending;
      const handled = civitaiCommands(command, args);
      return handled === null ? defaultInvoke(command, args) : handled;
    });
    render(<App />);
    await openSearch();
    fireEvent.click(screen.getByRole("button", { name: "Search" }));
    fireEvent.click(
      await screen.findByRole("button", { name: /^DreamShaper/ }),
    );
    fireEvent.click(
      await screen.findByRole("checkbox", {
        name: "Select dreamshaper_8.safetensors for download",
      }),
    );
    fireEvent.click(
      screen.getByRole("button", { name: "Check compatibility" }),
    );
    expect(
      screen.getByRole("button", { name: "Checked 0 of 1 selected files" }),
    ).toBeDisabled();
    fireEvent.change(screen.getByRole("combobox", { name: "Version" }), {
      target: { value: "128000" },
    });
    await screen.findByText("dreamshaper_7.safetensors");
    await act(async () => {
      finish({
        apiVersion: "1.0",
        checks: [
          {
            filePath: "93211",
            status: "unchecked",
            architecture: null,
            role: null,
            code: null,
            reason: "Stale result",
            usability: null,
          },
        ],
      });
    });
    expect(screen.queryByText("Stale result")).not.toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: "Check compatibility" }),
    ).toBeDisabled();
    expect(screen.getByText("Compatibility not checked")).toBeVisible();
  });

  it("formats CivitAI descriptions with safe automatic images and no active content", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "get_civitai_model")
        return {
          apiVersion: "1.0",
          credentialAvailable: false,
          model: {
            ...civitaiModel,
            description:
              "<p>Creator's recommended settings</p><script>doBadThings()</script><img src='https://invalid.example/private' onerror='doBadThings()'><iframe src='https://invalid.example'></iframe>",
          },
        };
      const handled = civitaiCommands(command, args);
      return handled === null ? defaultInvoke(command, args) : handled;
    });
    render(<App />);
    await openSearch();
    fireEvent.click(screen.getByRole("button", { name: "Search" }));
    fireEvent.click(
      await screen.findByRole("button", { name: /^DreamShaper/ }),
    );
    expect(
      await screen.findByText("Creator's recommended settings"),
    ).toBeVisible();
    const detail = screen.getByRole("region", { name: "Model details" });
    expect(detail.querySelector("script,iframe")).toBeNull();
    expect(detail.querySelector("img")).toHaveAttribute(
      "src",
      "https://invalid.example/private",
    );
    expect(detail.querySelector("img")).not.toHaveAttribute("onerror");
    expect(within(detail).queryByText("doBadThings()")).toBeNull();
  });

  it("reveals Hub files before the model description settles", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    let finish: (value: unknown) => void = () => {
      throw new Error("Description not requested");
    };
    const pending = new Promise((resolve) => {
      finish = resolve;
    });
    invokeMock.mockImplementation(async (command, args) =>
      command === "get_hugging_face_description"
        ? pending
        : defaultInvoke(command, args),
    );
    render(<App />);
    await openSearch();
    fireEvent.click(screen.getByRole("button", { name: "Search" }));
    fireEvent.click(
      await screen.findByRole("button", { name: /^owner\/sdxl-model/ }),
    );
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith(
        "get_hugging_face_description",
        expect.anything(),
      ),
    );
    expect(screen.getByRole("heading", { name: "Files" })).toBeVisible();
    expect(
      screen.getByText("Loading model details and description…"),
    ).toBeVisible();
    await act(async () =>
      finish({ apiVersion: "1.0", text: "# Creator guide\nUse twenty steps." }),
    );
    expect(
      await screen.findByRole("heading", { name: "Creator guide" }),
    ).toBeVisible();
    expect(screen.getByRole("heading", { name: "Files" })).toBeVisible();
  });

  it("still reveals Hub files when the model card fails", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "get_hugging_face_description")
        throw new Error("Card unavailable");
      return defaultInvoke(command, args);
    });
    render(<App />);
    await openSearch();
    fireEvent.click(screen.getByRole("button", { name: "Search" }));
    fireEvent.click(
      await screen.findByRole("button", { name: /^owner\/sdxl-model/ }),
    );
    expect(await screen.findByRole("heading", { name: "Files" })).toBeVisible();
    expect(
      screen.getByText(/Model description unavailable: Card unavailable/),
    ).toBeVisible();
  });

  it("opens on Models with a single page heading and accessible navigation", () => {
    render(<App />);

    expect(
      screen.getByRole("heading", { name: "Models", level: 1 }),
    ).toBeInTheDocument();
    expect(screen.getAllByRole("heading", { level: 1 })).toHaveLength(1);
    expect(screen.queryByRole("banner")).not.toBeInTheDocument();
    expect(screen.getByText("DM Studio")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Models" })).toHaveAttribute(
      "aria-current",
      "page",
    );
    expect(
      screen.getByRole("link", { name: "Skip to content" }),
    ).toHaveAttribute("href", "#main-content");
  });

  it("scopes the fixed-height Models layout to the active Models tab", async () => {
    render(<App />);
    const main = screen.getByRole("main");
    expect(main).toHaveClass("main-content-models");
    expect(screen.getByRole("region", { name: "Model workspace" })).toHaveClass(
      "models-workspace-panel",
    );
    fireEvent.click(screen.getByRole("button", { name: "Settings" }));
    expect(main).not.toHaveClass("main-content-models");
    fireEvent.click(screen.getByRole("button", { name: "Models" }));
    expect(main).toHaveClass("main-content-models");
    await screen.findByRole("button", { name: "My models" });
  });

  it("keeps Models controls outside each tab's scrolling results", async () => {
    render(<App />);
    const sources = await screen.findByRole("group", { name: "Model sources" });
    expect(sources.closest(".model-list-scroll")).toBeNull();

    const library = await screen.findByRole("region", { name: "My models" });
    expect(
      within(library)
        .getByRole("button", { name: "Import files…" })
        .closest(".model-list-scroll"),
    ).toBeNull();
    expect(
      within(library)
        .getByRole("heading", { name: "Files" })
        .closest(".model-list-scroll"),
    ).not.toBeNull();

    await showSetups();
    const setups = screen.getByRole("region", { name: "Setups" });
    expect(
      within(setups)
        .getByRole("button", { name: "New setup" })
        .closest(".model-list-scroll"),
    ).toBeNull();
    expect(
      within(setups)
        .getByRole("heading", { name: "All setups" })
        .closest(".model-list-scroll"),
    ).not.toBeNull();

    await openSearch();
    const search = screen.getByRole("region", { name: "Find a model" });
    expect(
      within(search)
        .getByRole("textbox", { name: "Search models" })
        .closest(".model-list-scroll"),
    ).toBeNull();
    fireEvent.click(within(search).getByRole("button", { name: "Search" }));
    const result = await within(search).findByRole("button", {
      name: /^owner\/sdxl-model/,
    });
    expect(result.closest(".model-list-scroll")).not.toBeNull();

    fireEvent.click(screen.getByRole("button", { name: "Bookmarks" }));
    const bookmarks = screen.getByRole("region", { name: "Bookmarks" });
    expect(
      within(bookmarks)
        .getByText(/Saved model pages on this device/)
        .closest(".model-list-scroll"),
    ).toBeNull();
    expect(bookmarks.querySelector(".model-list-scroll")).not.toBeNull();
  });

  it("shows persisted queue jobs in My models without blocking catalog search", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "list_download_jobs") {
        return {
          apiVersion: "1.0",
          jobs: [
            {
              id: "f".repeat(64),
              displayName: "model.safetensors",
              kind: "hugging_face_file",
              status: "downloading",
              receivedBytes: 512,
              totalBytes: 1024,
              error: null,
            },
          ],
        };
      }
      return defaultInvoke(command, args);
    });

    render(<App />);

    const library = await screen.findByRole("region", { name: "My models" });
    const downloads = await within(library).findByRole("region", {
      name: "Downloads",
    });
    expect(await within(downloads).findByText("Downloading 50%")).toBeVisible();
    await openSearch();
    expect(
      screen.getByRole("textbox", { name: "Search models" }),
    ).toBeEnabled();
    expect(screen.getByRole("button", { name: "Search" })).toBeEnabled();
  });

  it("cancels queued jobs and retries failed jobs from My models", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    let jobs = [
      {
        id: "1".repeat(64),
        displayName: "queued-model.safetensors",
        kind: "hugging_face_file",
        status: "queued",
        receivedBytes: 0,
        totalBytes: null,
        error: null,
      },
      {
        id: "2".repeat(64),
        displayName: "failed-model.safetensors",
        kind: "hugging_face_file",
        status: "failed",
        receivedBytes: 0,
        totalBytes: null,
        error: "Network unavailable.",
      },
    ];
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "list_download_jobs") {
        return { apiVersion: "1.0", jobs };
      }
      if (
        command === "cancel_download_job" ||
        command === "retry_download_job"
      ) {
        if (
          !args ||
          Array.isArray(args) ||
          !("id" in args) ||
          typeof args.id !== "string"
        ) {
          throw new Error("Missing job id");
        }
        const job = jobs.find((item) => item.id === args.id);
        if (!job) throw new Error("Unknown job");
        const updated = {
          ...job,
          status: command === "cancel_download_job" ? "cancelled" : "queued",
          error: null,
        };
        jobs = jobs.map((item) => (item.id === updated.id ? updated : item));
        return { apiVersion: "1.0", job: updated };
      }
      return defaultInvoke(command, args);
    });

    render(<App />);
    const library = await screen.findByRole("region", { name: "My models" });
    const queued = await within(library).findByText("queued-model.safetensors");
    const queuedRow = queued.closest("li")!;
    fireEvent.click(
      within(queuedRow).getByRole("button", { name: "Remove from queue" }),
    );
    await waitFor(() =>
      expect(
        within(library).queryByText("queued-model.safetensors"),
      ).toBeNull(),
    );

    const failed = within(library).getByText("failed-model.safetensors");
    const failedRow = failed.closest("li")!;
    fireEvent.click(within(failedRow).getByRole("button", { name: "Retry" }));
    expect(await within(failedRow).findByText("Queued")).toBeVisible();
    expect(
      within(failedRow).queryByRole("button", { name: "Retry" }),
    ).not.toBeInTheDocument();
  });

  it.each(["failed", "interrupted"] as const)(
    "offers Cancel alongside Retry for a %s download without deleting files",
    async (status) => {
      const defaultInvoke = invokeMock.getMockImplementation()!;
      let job = downloadJob("1", {
        status,
        kind: "recipe",
        displayName: "Krea 2 Turbo",
        error:
          "The dependency plan changed; review the current plan before retrying downloads.",
      });
      invokeMock.mockImplementation(async (command, args) => {
        if (command === "list_download_jobs")
          return { apiVersion: "1.0", jobs: [job] };
        if (command === "cancel_download_job") {
          job = { ...job, status: "cancelled", error: null };
          return { apiVersion: "1.0", job };
        }
        return defaultInvoke(command, args);
      });
      render(<App />);
      const downloads = await screen.findByRole("region", {
        name: "Downloads",
      });
      expect(
        within(downloads).getByRole("button", { name: "Retry" }),
      ).toBeEnabled();
      fireEvent.click(
        within(downloads).getByRole("button", { name: "Cancel" }),
      );
      await waitFor(() =>
        expect(
          screen.queryByRole("region", { name: "Downloads" }),
        ).not.toBeInTheDocument(),
      );
      expect(invokeMock).toHaveBeenCalledWith("cancel_download_job", {
        id: job.id,
      });
      expect(
        invokeMock.mock.calls.some(([command]) =>
          [
            "remove_partial_download",
            "remove_local_model",
            "retry_download_job",
          ].includes(command),
        ),
      ).toBe(false);
    },
  );

  it("keeps download rows in place across progress events and queue refreshes", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    const first = downloadJob("1", { status: "failed" });
    const second = downloadJob("2");
    let jobs = [first, second];
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "list_download_jobs") {
        return { apiVersion: "1.0", jobs };
      }
      return defaultInvoke(command, args);
    });
    render(<App />);
    const downloads = await screen.findByRole("region", { name: "Downloads" });
    const rows = () => within(downloads).getAllByRole("listitem");
    expect(rows()[0]).toHaveTextContent(first.displayName);
    const progress = {
      ...second,
      status: "downloading" as const,
      receivedBytes: 256,
    };
    jobs = [first, progress];
    emitDownloadJob(progress);
    expect(rows()[0]).toHaveTextContent(first.displayName);
    expect(rows()[1]).toHaveTextContent("Downloading 25%");
    jobs = [first, { ...progress, receivedBytes: 512 }];
    fireEvent(window, new Event("focus"));
    expect(await within(downloads).findByText("Downloading 50%")).toBeVisible();
    expect(rows()[0]).toHaveTextContent(first.displayName);
    expect(rows()[1]).toHaveTextContent(second.displayName);
  });

  it("preserves newer download events when an older queue snapshot finishes", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    const first = downloadJob("1", {
      status: "downloading",
      receivedBytes: 256,
    });
    const second = downloadJob("2");
    const third = downloadJob("3");
    const recovered = downloadJob("4", { status: "interrupted" });
    const stale = deferred<DownloadJobsResponse>();
    let jobs = [first, second];
    let listings = 0;
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "list_download_jobs") {
        listings += 1;
        if (listings === 2) return stale.promise;
        return { apiVersion: "1.0", jobs };
      }
      return defaultInvoke(command, args);
    });
    render(<App />);
    const downloads = await screen.findByRole("region", { name: "Downloads" });
    fireEvent(window, new Event("focus"));
    await waitFor(() => expect(listings).toBe(2));
    const progress = { ...first, receivedBytes: 768 };
    const cancelled = { ...second, status: "cancelled" as const };
    jobs = [progress, cancelled, third, recovered];
    emitDownloadJob(progress);
    emitDownloadJob(cancelled);
    emitDownloadJob(third);
    await act(async () => {
      stale.resolve({ apiVersion: "1.0", jobs: [first, second, recovered] });
    });
    expect(within(downloads).getByText("Downloading 75%")).toBeVisible();
    expect(within(downloads).queryByText(second.displayName)).toBeNull();
    expect(within(downloads).getByText(third.displayName)).toBeVisible();
    expect(within(downloads).getByText(recovered.displayName)).toBeVisible();
  });

  it("hides cancelled downloads but keeps cancellation visible until cleanup finishes", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    const active = downloadJob("1", { status: "downloading" });
    const cancelled = downloadJob("2", { status: "cancelled" });
    let jobs = [active, cancelled];
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "list_download_jobs") return { apiVersion: "1.0", jobs };
      if (command === "cancel_download_job") {
        const cancelling = { ...active, status: "cancelling" as const };
        jobs = [cancelling, cancelled];
        return { apiVersion: "1.0", job: cancelling };
      }
      return defaultInvoke(command, args);
    });
    render(<App />);
    const downloads = await screen.findByRole("region", { name: "Downloads" });
    expect(within(downloads).queryByText(cancelled.displayName)).toBeNull();
    fireEvent.click(within(downloads).getByRole("button", { name: "Cancel" }));
    expect(await within(downloads).findByText("Cancelling")).toBeVisible();
    jobs = [{ ...active, status: "cancelled" }, cancelled];
    emitDownloadJob(jobs[0]);
    expect(screen.queryByRole("region", { name: "Downloads" })).toBeNull();
  });

  it.each(["cancel", "retry"] as const)(
    "ignores a late %s response after a newer download event",
    async (action) => {
      const defaultInvoke = invokeMock.getMockImplementation()!;
      const initial = downloadJob("1", {
        status: action === "cancel" ? "downloading" : "failed",
        receivedBytes: 256,
      });
      let job = initial;
      const response = deferred<DownloadJobResponse>();
      invokeMock.mockImplementation(async (command, args) => {
        if (command === "list_download_jobs")
          return { apiVersion: "1.0", jobs: [job] };
        if (command === `${action}_download_job`) return response.promise;
        return defaultInvoke(command, args);
      });
      render(<App />);
      const downloads = await screen.findByRole("region", {
        name: "Downloads",
      });
      fireEvent.click(
        within(downloads).getByRole("button", {
          name: action === "cancel" ? "Cancel" : "Retry",
        }),
      );
      await waitFor(() =>
        expect(invokeMock).toHaveBeenCalledWith(`${action}_download_job`, {
          id: initial.id,
        }),
      );
      job = {
        ...initial,
        status: action === "cancel" ? "cancelled" : "downloading",
        receivedBytes: 768,
      };
      emitDownloadJob(job);
      await act(async () => {
        response.resolve({
          apiVersion: "1.0",
          job: {
            ...initial,
            status: action === "cancel" ? "cancelling" : "queued",
          },
        });
      });
      if (action === "cancel") {
        expect(screen.queryByText(initial.displayName)).toBeNull();
      } else {
        expect(within(downloads).getByText("Downloading 75%")).toBeVisible();
        expect(within(downloads).queryByText("Queued")).toBeNull();
      }
    },
  );

  it.each(["cancel", "retry"] as const)(
    "ignores a late %s response after a newer download snapshot",
    async (action) => {
      const defaultInvoke = invokeMock.getMockImplementation()!;
      const initial = downloadJob("1", {
        status: action === "cancel" ? "downloading" : "failed",
        receivedBytes: 256,
      });
      let job = initial;
      const response = deferred<DownloadJobResponse>();
      invokeMock.mockImplementation(async (command, args) => {
        if (command === "list_download_jobs")
          return { apiVersion: "1.0", jobs: [job] };
        if (command === `${action}_download_job`) return response.promise;
        return defaultInvoke(command, args);
      });
      render(<App />);
      const downloads = await screen.findByRole("region", {
        name: "Downloads",
      });
      fireEvent.click(
        within(downloads).getByRole("button", {
          name: action === "cancel" ? "Cancel" : "Retry",
        }),
      );
      await waitFor(() =>
        expect(invokeMock).toHaveBeenCalledWith(`${action}_download_job`, {
          id: initial.id,
        }),
      );
      job = {
        ...initial,
        status: action === "cancel" ? "cancelled" : "downloading",
        receivedBytes: 768,
      };
      fireEvent(window, new Event("focus"));
      if (action === "cancel") {
        await waitFor(() =>
          expect(screen.queryByText(initial.displayName)).toBeNull(),
        );
      } else {
        expect(
          await within(downloads).findByText("Downloading 75%"),
        ).toBeVisible();
      }
      await act(async () => {
        response.resolve({
          apiVersion: "1.0",
          job: {
            ...initial,
            status: action === "cancel" ? "cancelling" : "queued",
          },
        });
      });
      if (action === "cancel") {
        expect(screen.queryByText(initial.displayName)).toBeNull();
      } else {
        expect(within(downloads).getByText("Downloading 75%")).toBeVisible();
        expect(within(downloads).queryByText("Queued")).toBeNull();
      }
    },
  );

  it("applies a cancellation response after an unchanged queue snapshot", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    const initial = downloadJob("1", { status: "queued" });
    const response = deferred<DownloadJobResponse>();
    let listings = 0;
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "list_download_jobs") {
        listings += 1;
        return { apiVersion: "1.0", jobs: [initial] };
      }
      if (command === "cancel_download_job") return response.promise;
      return defaultInvoke(command, args);
    });
    render(<App />);
    const downloads = await screen.findByRole("region", { name: "Downloads" });
    fireEvent.click(
      within(downloads).getByRole("button", { name: "Remove from queue" }),
    );
    fireEvent(window, new Event("focus"));
    await waitFor(() => expect(listings).toBeGreaterThanOrEqual(2));
    await act(async () => {
      response.resolve({
        apiVersion: "1.0",
        job: { ...initial, status: "cancelled" },
      });
    });
    expect(screen.queryByText(initial.displayName)).toBeNull();
  });

  it("preserves download progress that arrives before its enqueue response", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    const queued = downloadJob("1", { displayName: "model.safetensors" });
    const response = deferred<DownloadJobResponse>();
    const refreshed = deferred<DownloadJobsResponse>();
    let jobs: DownloadJob[] = [];
    let listings = 0;
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "list_download_jobs") {
        listings += 1;
        if (listings > 1) return refreshed.promise;
        return { apiVersion: "1.0", jobs };
      }
      if (command === "get_hugging_face_model")
        return {
          apiVersion: "1.0",
          model: { ...huggingFaceModel, gated: false },
          credentialAvailable: false,
        };
      if (command === "enqueue_hugging_face_download") return response.promise;
      return defaultInvoke(command, args);
    });
    render(<App />);
    await openSearch();
    fireEvent.click(screen.getByRole("button", { name: "Search" }));
    fireEvent.click(
      await screen.findByRole("button", { name: /^owner\/sdxl-model/ }),
    );
    fireEvent.click(
      await screen.findByRole("checkbox", {
        name: "Select model.safetensors for download",
      }),
    );
    fireEvent.click(
      screen.getByRole("button", { name: "Download selected files" }),
    );
    fireEvent.click(
      screen.getByRole("checkbox", {
        name: /I reviewed the license and want to download the selected files/,
      }),
    );
    fireEvent.click(
      screen.getByRole("button", { name: "Add 1 file to queue" }),
    );
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith(
        "enqueue_hugging_face_download",
        expect.anything(),
      ),
    );
    jobs = [{ ...queued, status: "downloading", receivedBytes: 768 }];
    emitDownloadJob(jobs[0]);
    await act(async () => {
      response.resolve({ apiVersion: "1.0", job: queued });
    });
    fireEvent.click(screen.getByRole("button", { name: "My models" }));
    const downloads = await screen.findByRole("region", { name: "Downloads" });
    expect(within(downloads).getByText("Downloading 75%")).toBeVisible();
    expect(within(downloads).queryByText("Queued")).toBeNull();
    await act(async () => {
      refreshed.resolve({ apiVersion: "1.0", jobs });
    });
  });

  it("shows imported file status and searches Hugging Face without claiming support", async () => {
    render(<App />);

    const files = await screen.findByRole("region", { name: "Files" });
    expect(
      await within(files).findByRole("button", {
        name: /^local-checkpoint\.safetensors, Imported, Ready to generate · Stable Diffusion 1\.5 checkpoint/,
      }),
    ).toBeVisible();
    expect(
      within(files).getByRole("button", {
        name: /^unknown\.safetensors, Imported, Couldn't identify/,
      }),
    ).toBeVisible();
    await openSearch();
    const search = screen.getByRole("textbox", { name: "Search models" });
    expect(search).toHaveAttribute("autocomplete", "off");
    expect(search).toHaveAttribute("autocorrect", "off");
    expect(search).toHaveAttribute("autocapitalize", "off");
    expect(search).toHaveAttribute("spellcheck", "false");
    fireEvent.change(search, { target: { value: "sdxl" } });
    fireEvent.click(screen.getByRole("button", { name: "Search" }));

    expect(await screen.findByText("owner/sdxl-model")).toBeInTheDocument();
    expect(
      screen.queryByText("Non-commercial license terms"),
    ).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: /^owner\/sdxl-model/ }));
    expect(
      await screen.findByText(
        "Access is gated. Sign in with an account approved for this model.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByText("model.safetensors")).toBeInTheDocument();
    expect(
      screen.getByText("Not a model file DM Studio can use"),
    ).toBeInTheDocument();
    expect(screen.getByText("Compatibility not checked")).toBeVisible();
    expect(
      invokeMock.mock.calls.some(
        ([command]) => command === "check_hugging_face_files",
      ),
    ).toBe(false);
    expect(
      screen.getByRole("button", { name: "Check compatibility" }),
    ).toBeDisabled();
    const fileSelectionButtons = screen.getAllByRole("checkbox", {
      name: /Select .* for download/,
    });
    expect(
      screen.getByRole("button", { name: "Download selected files" }),
    ).toBeDisabled();
    expect(fileSelectionButtons).toHaveLength(2);
    expect(fileSelectionButtons[0]).toBeDisabled();
    expect(fileSelectionButtons[1]).toBeDisabled();
    fireEvent.click(
      screen.getByRole("button", { name: "Manage access in Settings" }),
    );
    await screen.findByText("No token saved");
    fireEvent.change(
      screen.getByLabelText(
        "Hugging Face access token for approved gated downloads",
      ),
      { target: { value: "test-secret" } },
    );
    fireEvent.click(screen.getByRole("button", { name: "Save token" }));
    expect(
      await screen.findByText(
        "Hugging Face access was saved locally in DM Studio app data.",
      ),
    ).toBeInTheDocument();
    expect(invokeMock).toHaveBeenCalledWith("store_catalog_credential", {
      provider: "huggingface",
      credential: "test-secret",
    });
    fireEvent.click(screen.getByRole("button", { name: "Models" }));
    fireEvent.click(
      screen.getByRole("checkbox", {
        name: "Select model.safetensors for download",
      }),
    );
    fireEvent.click(
      screen.getByRole("button", { name: "Check compatibility" }),
    );
    expect(
      await screen.findByText(
        "Can't generate on its own · Stable Diffusion XL diffusion model",
      ),
    ).toBeVisible();
    expect(screen.getByRole("button", { name: "Check again" })).toBeEnabled();
    expect(invokeMock).toHaveBeenCalledWith("check_hugging_face_files", {
      repoId: "owner/sdxl-model",
      revision: "b".repeat(40),
      filePaths: ["model.safetensors"],
    });
    expect(
      screen.getByRole("checkbox", { name: "Select README.md for download" }),
    ).toBeDisabled();
    const openDownload = screen.getByRole("button", {
      name: "Download selected files",
    });
    expect(openDownload.parentElement).toBe(
      screen.getByRole("button", { name: "Check again" }).parentElement,
    );
    expect(screen.queryByRole("checkbox", { name: /I reviewed/ })).toBeNull();
    fireEvent.click(openDownload);
    const downloadDialog = screen.getByRole("dialog", {
      name: "Download selected files?",
    });
    expect(
      within(downloadDialog).getByText(/License: cc-by-nc-4.0/),
    ).toBeVisible();
    expect(within(downloadDialog).getByText(/model.safetensors/)).toBeVisible();
    expect(
      within(downloadDialog).getByRole("button", { name: "Cancel" }),
    ).toHaveFocus();
    fireEvent.click(
      within(downloadDialog).getByRole("checkbox", { name: /I reviewed/ }),
    );
    fireEvent.keyDown(downloadDialog, { key: "Escape" });
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(invokeMock).not.toHaveBeenCalledWith(
      "enqueue_hugging_face_download",
      expect.anything(),
    );
    fireEvent.click(openDownload);
    const downloadButton = screen.getByRole("button", {
      name: "Add 1 file to queue",
    });
    expect(downloadButton).toBeDisabled();
    fireEvent.click(
      screen.getByRole("checkbox", {
        name: /I reviewed the license and want to download the selected files/,
      }),
    );
    fireEvent.click(downloadButton);
    expect(
      await screen.findByText(
        "Added 1 file to the download queue. Track progress in My models; you can keep searching.",
      ),
    ).toBeInTheDocument();
    expect(invokeMock).toHaveBeenCalledWith("enqueue_hugging_face_download", {
      repoId: "owner/sdxl-model",
      filePath: "model.safetensors",
      revision: "b".repeat(40),
      sha256: "d".repeat(64),
      confirmed: true,
    });

    fireEvent.click(screen.getByRole("button", { name: "My models" }));
    await openSetup();
    expect(
      await screen.findByText("All required files are stored on this device."),
    ).toBeInTheDocument();
    expect(invokeMock).toHaveBeenCalledWith("get_dependency_plan", {
      recipeId: "stable-diffusion-1-5",
      detection: null,
    });
  });

  it("searches LoRAs across both providers and combines selected types with OR", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "search_civitai_models")
        return {
          apiVersion: "1.0",
          models: [{ ...civitaiModel, name: "Example style", kind: "lora" }],
          matureHidden: true,
        };
      return defaultInvoke(command, args);
    });
    render(<App />);
    await openSearch();
    fireEvent.click(screen.getByText("File types: All"));
    fireEvent.click(screen.getByRole("checkbox", { name: "LoRA" }));
    fireEvent.click(screen.getByRole("checkbox", { name: "VAE" }));
    fireEvent.change(screen.getByRole("textbox", { name: "Search models" }), {
      target: { value: "style" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Search" }));
    expect(await screen.findByText("Example style")).toBeVisible();
    expect(invokeMock).toHaveBeenCalledWith("search_civitai_models", {
      query: "style",
      modelTypes: ["lora", "vae"],
    });
    expect(invokeMock).toHaveBeenCalledWith("search_hugging_face_models", {
      query: "style",
      modelTypes: ["lora", "vae"],
    });
    fireEvent.click(screen.getByRole("button", { name: "Clear" }));
    expect(screen.getByRole("checkbox", { name: "LoRA" })).not.toBeChecked();
    expect(screen.getByRole("checkbox", { name: "VAE" })).not.toBeChecked();
    expect(screen.queryByText("Example style")).not.toBeInTheDocument();
    expect(screen.getByText("File types: All")).toBeVisible();
    fireEvent.click(screen.getByRole("button", { name: "Search" }));
    await screen.findByText("Example style");
    expect(invokeMock).toHaveBeenCalledWith("search_hugging_face_models", {
      query: "style",
      modelTypes: [],
    });
    expect(invokeMock).toHaveBeenCalledWith("search_civitai_models", {
      query: "style",
      modelTypes: [],
    });
  });

  it("dismisses the file-type dropdown with Escape or an outside click", async () => {
    render(<App />);
    await openSearch();
    const summary = screen.getByText("File types: All").closest("summary")!;
    const dropdown = summary.closest("details")!;
    fireEvent.click(summary);
    expect(dropdown).toHaveAttribute("open");
    fireEvent.keyDown(screen.getByRole("checkbox", { name: "VAE" }), {
      key: "Escape",
    });
    expect(dropdown).not.toHaveAttribute("open");
    expect(summary).toHaveFocus();
    fireEvent.click(summary);
    fireEvent.pointerDown(
      screen.getByRole("textbox", { name: "Search models" }),
    );
    expect(dropdown).not.toHaveAttribute("open");
  });

  it("keeps catalog coverage compact and accessible on hover, focus and dismissal", async () => {
    render(<App />);
    await openSearch();
    const info = screen.getByRole("button", {
      name: "Catalog coverage and limitations",
    });
    expect(
      screen.queryByRole("region", {
        name: "Catalog coverage and limitations",
      }),
    ).toBeNull();
    fireEvent.mouseEnter(info.parentElement!);
    expect(
      screen.getByRole("region", {
        name: "Catalog coverage and limitations",
      }),
    ).toHaveTextContent("12 bounded metadata/header reads");
    fireEvent.mouseLeave(info.parentElement!);
    expect(info).toHaveAttribute("aria-expanded", "false");
    fireEvent.focus(info);
    expect(info).toHaveAttribute("aria-expanded", "true");
    fireEvent.keyDown(info, { key: "Escape" });
    expect(info).toHaveAttribute("aria-expanded", "false");
    fireEvent.click(info);
    expect(info).toHaveAttribute("aria-expanded", "true");
    expect(
      screen.queryByRole("button", { name: "Dismiss catalog information" }),
    ).not.toBeInTheDocument();
  });

  it("keeps Hugging Face LoRA discovery when CivitAI is unavailable", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "search_civitai_models") throw new Error("Offline");
      return defaultInvoke(command, args);
    });
    render(<App />);
    await openSearch();
    fireEvent.click(screen.getByText("File types: All"));
    fireEvent.click(screen.getByRole("checkbox", { name: "LoRA" }));
    fireEvent.change(screen.getByRole("textbox", { name: "Search models" }), {
      target: { value: "style" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Search" }));
    expect(
      await screen.findByRole("button", { name: /^owner\/sdxl-model/ }),
    ).toBeVisible();
    expect(screen.getByText("CivitAI: Offline")).toBeVisible();
    expect(invokeMock).toHaveBeenCalledWith("search_hugging_face_models", {
      query: "style",
      modelTypes: ["lora"],
    });
  });

  it("reviews and queues a SafeTensors LoRA while blocking GGUF and unscanned files", async () => {
    const adapter = {
      ...civitaiModel,
      name: "Example style",
      kind: "lora",
      versions: [
        {
          ...civitaiModel.versions[0],
          files: [
            civitaiFile(93211, "style.safetensors"),
            civitaiFile(93212, "style.gguf", {
              format: "GGUF",
              blockedReason:
                "Only SafeTensors LoRA adapters can be downloaded.",
            }),
            civitaiFile(93213, "unscanned.safetensors", {
              blockedReason: "CivitAI has not reported clean security scans.",
            }),
          ],
        },
      ],
    };
    const defaultInvoke = invokeMock.getMockImplementation()!;
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "search_civitai_models")
        return { apiVersion: "1.0", models: [adapter], matureHidden: true };
      if (command === "get_civitai_model")
        return {
          apiVersion: "1.0",
          model: adapter,
          credentialAvailable: false,
        };
      if (command === "check_civitai_files")
        return {
          apiVersion: "1.0",
          checks: [
            {
              filePath: "93211",
              status: "detected",
              architecture: "stable-diffusion-1.5",
              role: "lora",
              code: null,
              reason: null,
              usability: null,
            },
          ],
        };
      const handled = civitaiCommands(command, args);
      return handled === null ? defaultInvoke(command, args) : handled;
    });
    render(<App />);
    await openSearch();
    fireEvent.click(screen.getByText("File types: All"));
    fireEvent.click(screen.getByRole("checkbox", { name: "LoRA" }));
    fireEvent.change(screen.getByRole("textbox", { name: "Search models" }), {
      target: { value: "style" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Search" }));
    fireEvent.click(
      await screen.findByRole("button", { name: /^Example style/ }),
    );
    expect(await screen.findByText("LoRA adapter")).toBeVisible();
    expect(
      screen.getByText(/detected family is a hint, not a guarantee/),
    ).toBeVisible();
    expect(
      screen.getByRole("checkbox", { name: "Select style.gguf for download" }),
    ).toBeDisabled();
    expect(
      screen.getByRole("checkbox", {
        name: "Select unscanned.safetensors for download",
      }),
    ).toBeDisabled();
    fireEvent.click(
      screen.getByRole("checkbox", {
        name: "Select style.safetensors for download",
      }),
    );
    fireEvent.click(
      screen.getByRole("button", { name: "Check compatibility" }),
    );
    expect(
      await screen.findByText(/LoRA.*family.*not guaranteed/i),
    ).toBeVisible();
    fireEvent.click(
      screen.getByRole("button", { name: "Download selected files" }),
    );
    const add = screen.getByRole("button", { name: "Add 1 file to queue" });
    expect(add).toBeDisabled();
    fireEvent.click(
      screen.getByRole("checkbox", {
        name: /I reviewed the creator's permissions/,
      }),
    );
    fireEvent.click(add);
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("enqueue_civitai_download", {
        modelId: 4384,
        versionId: 128713,
        fileId: 93211,
        fileName: "style.safetensors",
        sha256: "e".repeat(64),
        confirmed: true,
      }),
    );
  });

  it("discloses a LoRA example is not applied in both its details and Create", async () => {
    const adapter = { ...civitaiModel, name: "Example style", kind: "lora" };
    const defaultInvoke = invokeMock.getMockImplementation()!;
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "search_civitai_models")
        return { apiVersion: "1.0", models: [adapter], matureHidden: true };
      if (command === "get_civitai_model")
        return {
          apiVersion: "1.0",
          model: adapter,
          credentialAvailable: false,
        };
      const handled = civitaiCommands(command, args);
      if (command === "get_civitai_version_examples") {
        const response = handled as CivitaiVersionExamplesResponse;
        const image = response.examples.images[0];
        return {
          ...response,
          examples: {
            ...response.examples,
            images: [
              { ...image, metadata: { ...image.metadata, resources: [] } },
            ],
          },
        };
      }
      return handled === null ? defaultInvoke(command, args) : handled;
    });
    render(<App />);
    await openSearch();
    fireEvent.click(screen.getByText("File types: All"));
    fireEvent.click(screen.getByRole("checkbox", { name: "LoRA" }));
    fireEvent.click(screen.getByRole("button", { name: "Search" }));
    fireEvent.click(
      await screen.findByRole("button", { name: /^Example style/ }),
    );
    fireEvent.click(
      await screen.findByRole("button", { name: "Open example 1 of 1" }),
    );
    const dialog = await screen.findByRole("dialog", { name: "Example 1 · 8" });
    const prepare = within(dialog).getByRole("button", {
      name: "Prepare re-run in Create",
    });
    await waitFor(() => expect(prepare).toBeEnabled());
    expect(
      within(dialog).getByText(/Example style is not applied automatically/),
    ).toBeVisible();
    fireEvent.click(prepare);
    await screen.findByText(/Remote CivitAI example prepared/);
    const notes = screen.getByText(/^Notes \(/);
    if (!notes.closest("details")!.open) fireEvent.click(notes);
    expect(
      screen.getByText(/Example style is not applied automatically/),
    ).toBeVisible();
    expect(invokeMock).not.toHaveBeenCalledWith(
      "enqueue_generation",
      expect.anything(),
    );
  });

  it("searches CivitAI alongside Hugging Face and queues a pinned, reviewed file", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    invokeMock.mockImplementation(async (command, args) => {
      const handled = civitaiCommands(command, args);
      return handled === null ? defaultInvoke(command, args) : handled;
    });
    render(<App />);
    await openSearch();
    fireEvent.change(screen.getByRole("textbox", { name: "Search models" }), {
      target: { value: "dreamshaper" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Search" }));

    expect(await screen.findByText("DreamShaper")).toBeVisible();
    expect(screen.getByText("owner/sdxl-model")).toBeVisible();
    expect(screen.getByText("2 results returned")).toBeVisible();
    expect(screen.getByText("CivitAI")).toBeVisible();
    expect(
      screen.queryByText("No commercial use permitted"),
    ).not.toBeInTheDocument();
    expect(
      screen.getByText(/Models CivitAI marks as mature are hidden/),
    ).toBeVisible();
    expect(invokeMock).toHaveBeenCalledWith("search_civitai_models", {
      query: "dreamshaper",
      modelTypes: [],
    });

    fireEvent.click(screen.getByRole("button", { name: /^DreamShaper/ }));
    const providerLink = await screen.findByRole("link", {
      name: "View on CivitAI",
    });
    expect(providerLink).toBeVisible();
    expect(providerLink.nextElementSibling).toHaveAttribute(
      "aria-label",
      "Close details",
    );
    expect(screen.getByText("Not permitted by the creator")).toBeVisible();
    const fileList = screen.getByRole("list", { name: "Files" });
    const showcase = screen.getByRole("region", {
      name: "CivitAI example images",
    });
    expect(
      fileList.compareDocumentPosition(showcase) &
        Node.DOCUMENT_POSITION_FOLLOWING,
    ).toBeTruthy();
    const example = await screen.findByRole("button", {
      name: "Open example 1 of 1",
    });
    expect(example).toHaveAttribute("data-blurred", "false");
    fireEvent.click(example);
    const exampleDialog = await screen.findByRole("dialog", {
      name: "Example 1 · 8",
    });
    expect(
      within(exampleDialog).getByText(
        /Not flagged as NSFW — CivitAI image rating 2/,
      ),
    ).toBeVisible();
    await waitFor(() =>
      expect(
        within(exampleDialog).getByRole("button", {
          name: "Prepare re-run in Create",
        }),
      ).toBeEnabled(),
    );
    fireEvent.click(
      within(exampleDialog).getByRole("button", {
        name: "Close image details",
      }),
    );
    expect(
      screen.getByText("Only SafeTensors and GGUF files can be downloaded."),
    ).toBeVisible();
    expect(
      screen.getByRole("checkbox", {
        name: "Select dreamshaper_8.ckpt for download",
      }),
    ).toBeDisabled();
    expect(
      screen.getByRole("button", { name: "Download selected files" }),
    ).toBeDisabled();

    expect(
      screen.getByRole("button", { name: "Check compatibility" }),
    ).toBeDisabled();
    fireEvent.click(
      screen.getByRole("checkbox", {
        name: "Select dreamshaper_8.safetensors for download",
      }),
    );
    fireEvent.click(
      screen.getByRole("button", { name: "Check compatibility" }),
    );
    expect(
      await screen.findByText(/Compatible · ready to generate after download/),
    ).toBeVisible();
    expect(invokeMock).toHaveBeenCalledWith("check_civitai_files", {
      modelId: 4384,
      versionId: 128713,
      fileIds: [93211],
    });

    const openDownload = screen.getByRole("button", {
      name: "Download selected files",
    });
    expect(openDownload.parentElement).toBe(
      screen.getByRole("button", { name: "Check again" }).parentElement,
    );
    expect(screen.queryByRole("checkbox", { name: /I reviewed/ })).toBeNull();
    fireEvent.click(openDownload);
    const downloadDialog = screen.getByRole("dialog", {
      name: "Download selected files?",
    });
    expect(
      within(downloadDialog).getByText(
        /pinned to CivitAI version 8 \(128713\)/,
      ),
    ).toBeVisible();
    expect(
      within(downloadDialog).getByText(
        /Commercial use: Not permitted by the creator/,
      ),
    ).toBeVisible();
    expect(
      within(downloadDialog).getByRole("button", { name: "Cancel" }),
    ).toHaveFocus();
    fireEvent.click(
      within(downloadDialog).getByRole("button", { name: "Cancel" }),
    );
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(invokeMock).not.toHaveBeenCalledWith(
      "enqueue_civitai_download",
      expect.anything(),
    );
    fireEvent.click(openDownload);
    const add = screen.getByRole("button", { name: "Add 1 file to queue" });
    expect(add).toBeDisabled();
    fireEvent.click(
      screen.getByRole("checkbox", {
        name: /I reviewed the creator's permissions/,
      }),
    );
    fireEvent.click(add);
    expect(
      await screen.findByText(/Added 1 file to the download queue/),
    ).toBeVisible();
    expect(invokeMock).toHaveBeenCalledWith("enqueue_civitai_download", {
      modelId: 4384,
      versionId: 128713,
      fileId: 93211,
      fileName: "dreamshaper_8.safetensors",
      sha256: "e".repeat(64),
      confirmed: true,
    });

    fireEvent.change(screen.getByRole("combobox", { name: "Version" }), {
      target: { value: "128000" },
    });
    expect(screen.getByText(/This version is in early access/)).toBeVisible();
    expect(screen.getByText("dreamshaper_7.safetensors")).toBeVisible();
  });

  it("downloads a CivitAI example as the Create source image", async () => {
    const source = {
      sha256: "b".repeat(64),
      name: "example.jpeg",
      width: 512,
      height: 512,
      sizeBytes: 4096,
    };
    let fail = true;
    const defaultInvoke = invokeMock.getMockImplementation()!;
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "use_civitai_example_as_source") {
        if (fail) throw "This example is served as image/webp.";
        return source;
      }
      if (command === "get_generation_source_image")
        return new Uint8Array([137, 80, 78, 71]).buffer;
      const handled = civitaiCommands(command, args);
      return handled === null ? defaultInvoke(command, args) : handled;
    });
    render(<App />);
    await openSearch();
    fireEvent.click(screen.getByRole("button", { name: "Search" }));
    fireEvent.click(
      await screen.findByRole("button", { name: /^DreamShaper/ }),
    );
    fireEvent.click(
      await screen.findByRole("button", { name: "Open example 1 of 1" }),
    );
    const dialog = await screen.findByRole("dialog", { name: "Example 1 · 8" });
    const fromImage = within(dialog).getByRole("button", {
      name: "Re-run from this image",
    });
    await waitFor(() => expect(fromImage).toBeEnabled());
    fireEvent.click(fromImage);
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(
      "This example is served as image/webp.",
    );
    fail = false;
    fireEvent.click(fromImage);
    await screen.findByText(/Remote CivitAI example prepared/);
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(invokeMock).toHaveBeenCalledWith("use_civitai_example_as_source", {
      url: expect.stringMatching(/^https:\/\/image\.civitai\.com\//),
    });
    expect(await screen.findByText("example.jpeg · 512 × 512")).toBeVisible();
    expect(screen.getByLabelText(/Denoising strength/)).toHaveValue("0.75");
    expect(invokeMock).not.toHaveBeenCalledWith(
      "enqueue_generation",
      expect.anything(),
    );
  });

  it("shows a continuous example strip and opens the clicked image without paging controls", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    invokeMock.mockImplementation(async (command, args) => {
      const handled = civitaiCommands(command, args);
      if (command === "get_civitai_version_examples") {
        const response = handled as CivitaiVersionExamplesResponse;
        const first = response.examples.images[0];
        return {
          ...response,
          examples: {
            ...response.examples,
            images: [
              first,
              {
                ...first,
                url: "https://image.civitai.com/images/portrait.jpeg",
                width: 768,
                height: 1304,
                nsfwLevel: 3,
                metadata: {
                  ...first.metadata,
                  seed: "18446744073709551615",
                  warnings: [
                    "CivitAI supplied a seed outside the supported local range.",
                  ],
                },
              },
            ],
          },
        };
      }
      return handled === null ? defaultInvoke(command, args) : handled;
    });
    render(<App />);
    await openSearch();
    fireEvent.click(screen.getByRole("button", { name: "Search" }));
    fireEvent.click(
      await screen.findByRole("button", { name: /^DreamShaper/ }),
    );
    const examples = await screen.findByRole("region", {
      name: "CivitAI example images",
    });
    expect(
      await within(examples).findByRole("button", {
        name: "Open example 1 of 2",
      }),
    ).toBeVisible();
    const second = within(examples).getByRole("button", {
      name: "Open example 2 of 2",
    });
    expect(second).toHaveAttribute("data-blurred", "true");
    expect(
      within(second).getByText("Potentially NSFW · CivitAI rating 3"),
    ).toBeVisible();
    expect(
      within(examples).queryByRole("button", { name: "Next example" }),
    ).toBeNull();
    expect(
      within(examples).queryByRole("button", { name: "Previous example" }),
    ).toBeNull();
    fireEvent.keyDown(
      within(examples).getByRole("button", { name: "Open example 1 of 2" }),
      { key: "ArrowRight" },
    );
    expect(second).toHaveFocus();
    fireEvent.click(second);
    const dialog = await screen.findByRole("dialog", { name: "Example 2 · 8" });
    expect(within(dialog).getByRole("img")).toHaveAttribute(
      "src",
      "https://image.civitai.com/images/portrait.jpeg",
    );
    expect(
      within(dialog).getByText(/Potentially NSFW — CivitAI image rating 3/),
    ).toBeVisible();
    expect(within(dialog).getByText("18446744073709551615")).toBeVisible();
    expect(
      within(dialog).getByText(/outside the supported local range/),
    ).toBeVisible();
    const prepare = within(dialog).getByRole("button", {
      name: "Prepare re-run in Create",
    });
    await waitFor(() => expect(prepare).toBeEnabled());
    fireEvent.click(prepare);
    expect(
      await screen.findByText(/Remote CivitAI example prepared/),
    ).toBeVisible();
    expect(
      await screen.findByAltText("Source image for re-run: a red paper kite"),
    ).toHaveAttribute("src", "https://image.civitai.com/images/portrait.jpeg");
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(screen.getByRole("button", { name: "Generate" })).toBeDisabled();
    expect(screen.getByLabelText("Model")).toBeDisabled();
    expect(invokeMock).not.toHaveBeenCalledWith(
      "enqueue_generation",
      expect.anything(),
    );
    expect(invokeMock).not.toHaveBeenCalledWith(
      "enqueue_civitai_download",
      expect.anything(),
    );
  });

  it("discards CivitAI examples returned for a version that is no longer selected", async () => {
    let resolveOldExamples!: (value: unknown) => void;
    const oldExamples = new Promise((resolve) => {
      resolveOldExamples = resolve;
    });
    const defaultInvoke = invokeMock.getMockImplementation()!;
    invokeMock.mockImplementation(async (command, rawArgs) => {
      const args =
        rawArgs && typeof rawArgs === "object" && !Array.isArray(rawArgs)
          ? (rawArgs as Record<string, unknown>)
          : undefined;
      if (
        command === "get_civitai_version_examples" &&
        args?.versionId === 128713
      ) {
        return oldExamples;
      }
      const handled = civitaiCommands(command, rawArgs);
      return handled === null ? defaultInvoke(command, rawArgs) : handled;
    });
    render(<App />);
    await openSearch();
    fireEvent.click(screen.getByRole("button", { name: "Search" }));
    fireEvent.click(
      await screen.findByRole("button", { name: /^DreamShaper/ }),
    );
    expect(await screen.findByText("Loading examples for 8…")).toBeVisible();

    fireEvent.change(screen.getByRole("combobox", { name: "Version" }), {
      target: { value: "128000" },
    });
    fireEvent.click(
      await screen.findByRole("button", { name: "Open example 1 of 1" }),
    );
    expect(
      await screen.findByRole("dialog", { name: "Example 1 · 7" }),
    ).toBeVisible();

    await act(async () => {
      resolveOldExamples({
        apiVersion: "1.0",
        examples: {
          modelId: 4384,
          versionId: 128713,
          images: [],
        },
      });
    });
    expect(screen.getByRole("dialog", { name: "Example 1 · 7" })).toBeVisible();
    expect(
      within(screen.getByRole("dialog", { name: "Example 1 · 7" })).getByRole(
        "img",
        { name: "CivitAI example 1 for DreamShaper, version 7" },
      ),
    ).toBeVisible();
  });

  it("keeps results from one catalog when the other search fails", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "search_civitai_models")
        throw "CivitAI is limiting requests. Wait a minute, then retry.";
      return defaultInvoke(command, args);
    });
    render(<App />);
    await openSearch();
    fireEvent.click(screen.getByRole("button", { name: "Search" }));
    expect(await screen.findByText("owner/sdxl-model")).toBeVisible();
    expect(screen.getByRole("alert")).toHaveTextContent(
      "CivitAI: CivitAI is limiting requests. Wait a minute, then retry.",
    );
  });

  it("stores a CivitAI API key and keeps mature models hidden until enabled", async () => {
    render(<App />);
    fireEvent.click(await screen.findByRole("button", { name: "Settings" }));
    const mature = await screen.findByRole("checkbox", {
      name: "Show models CivitAI marks as mature (NSFW)",
    });
    await waitFor(() => expect(mature).toBeEnabled());
    expect(mature).not.toBeChecked();

    fireEvent.change(
      screen.getByLabelText("CivitAI API key for sign-in-required downloads"),
      { target: { value: "civitai-secret" } },
    );
    fireEvent.click(screen.getByRole("button", { name: "Save API key" }));
    expect(
      await screen.findByText(
        "CivitAI access was saved locally in DM Studio app data.",
      ),
    ).toBeVisible();
    expect(invokeMock).toHaveBeenCalledWith("store_catalog_credential", {
      provider: "civitai",
      credential: "civitai-secret",
    });
    expect(screen.queryByDisplayValue("civitai-secret")).toBeNull();

    fireEvent.click(mature);
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("set_user_settings", {
        settings: { ...savedSettings, showMatureCatalogResults: true },
      }),
    );
    expect(mature).toBeChecked();
  });

  it.each(["hugging_face", "civitai"])(
    "does not call supported %s inpainting-only downloads unusable",
    async (provider) => {
      const defaultInvoke = invokeMock.getMockImplementation()!;
      invokeMock.mockImplementation(async (command, args) => {
        if (command === `check_${provider}_files`)
          return {
            apiVersion: "1.0",
            checks: [
              {
                filePath:
                  provider === "civitai" ? "93211" : "model.safetensors",
                fileId: 93211,
                status: "detected",
                architecture: "stable-diffusion-xl",
                role: "checkpoint",
                code: null,
                reason: null,
                inpaintingOnly: true,
                usability: {
                  status: "variant_not_supported",
                  architecture: "stable-diffusion-xl",
                  requirementId: "sdxl-text-to-image-unet-input-v1",
                },
              },
            ],
          };
        if (provider === "civitai") {
          const handled = civitaiCommands(command, args);
          if (handled !== null) return handled;
        }
        return defaultInvoke(command, args);
      });
      render(<App />);
      await openSearch();
      fireEvent.click(screen.getByRole("button", { name: "Search" }));
      fireEvent.click(
        await screen.findByRole("button", {
          name:
            provider === "hugging_face" ? /^owner\/sdxl-model/ : /^DreamShaper/,
        }),
      );
      fireEvent.click(
        await screen.findByRole("checkbox", {
          name:
            provider === "hugging_face"
              ? "Select model.safetensors for download"
              : "Select dreamshaper_8.safetensors for download",
        }),
      );
      fireEvent.click(
        screen.getByRole("button", { name: "Check compatibility" }),
      );
      expect(
        await screen.findByText(/Compatible · inpainting only after download/),
      ).toBeVisible();
      expect(
        screen.queryByText(
          /won't be ready to generate in DM Studio after download/,
        ),
      ).toBeNull();
    },
  );

  it("warns before downloading files whose headers DM Studio cannot use", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "get_hugging_face_model")
        return {
          apiVersion: "1.0",
          model: { ...huggingFaceModel, gated: false },
          credentialAvailable: false,
        };
      if (command === "check_hugging_face_files")
        return {
          apiVersion: "1.0",
          checks: [
            {
              filePath: "model.safetensors",
              status: "unsupported",
              architecture: null,
              role: null,
              code: "unknown_architecture",
              reason: "No configured recipe detection rule matched.",
              usability: {
                status: "unrecognized",
                code: "unknown_architecture",
                reason: "No configured recipe detection rule matched.",
              },
            },
          ],
        };
      return defaultInvoke(command, args);
    });
    render(<App />);
    await openSearch();
    fireEvent.click(screen.getByRole("button", { name: "Search" }));
    fireEvent.click(
      await screen.findByRole("button", { name: /^owner\/sdxl-model/ }),
    );
    fireEvent.click(
      await screen.findByRole("checkbox", {
        name: "Select model.safetensors for download",
      }),
    );
    fireEvent.click(
      screen.getByRole("button", { name: "Download selected files" }),
    );
    expect(
      screen.getByText(
        "Check compatibility to see whether DM Studio can use the selected files.",
      ),
    ).toBeVisible();
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    fireEvent.click(
      screen.getByRole("button", { name: "Check compatibility" }),
    );
    expect(
      await screen.findByText(
        "Not supported · It isn't an image model type DM Studio supports.",
      ),
    ).toBeVisible();
    fireEvent.click(
      screen.getByRole("button", { name: "Download selected files" }),
    );
    expect(
      screen.getByText(
        "1 selected file won't be ready to generate in DM Studio after download.",
      ),
    ).toBeVisible();
  });

  it("opens the selected platform page in the system browser", async () => {
    render(<App />);
    await openSearch();
    fireEvent.click(screen.getByRole("button", { name: "Search" }));
    fireEvent.click(
      await screen.findByRole("button", { name: /^owner\/sdxl-model/ }),
    );
    const link = await screen.findByRole("link", {
      name: "View on Hugging Face",
    });
    expect(link).toHaveAttribute(
      "href",
      "https://huggingface.co/owner/sdxl-model",
    );
    fireEvent.click(link);
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("open_hugging_face_model_page", {
        repoId: "owner/sdxl-model",
      }),
    );
    const defaultInvoke = invokeMock.getMockImplementation()!;
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "open_hugging_face_model_page") {
        throw new Error("Could not open the model page.");
      }
      return defaultInvoke(command, args);
    });
    fireEvent.click(link);
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Could not open the model page.",
    );
  });

  it("imports picked files only after asking where to keep them", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    const added = {
      ...localImports.imports[0],
      displayName: "new.safetensors",
      sourcePath: "/models/new.safetensors",
      filePath: "/models/new.safetensors",
    };
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "pick_local_model_paths")
        return args && "folder" in args && args.folder
          ? ["/models/folder"]
          : ["/models/new.safetensors"];
      if (command === "import_local_models")
        return {
          apiVersion: "1.0",
          imports: [...localImports.imports, added],
        };
      return defaultInvoke(command, args);
    });
    render(<App />);
    fireEvent.click(
      await screen.findByRole("button", { name: "Import folder…" }),
    );
    expect(await screen.findByText("folder")).toBeVisible();
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(
      screen.queryByRole("region", { name: "Import local models" }),
    ).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Import files…" }));
    const prompt = await screen.findByRole("region", {
      name: "Import local models",
    });
    expect(within(prompt).getByText("new.safetensors")).toBeVisible();
    expect(
      invokeMock.mock.calls.some(
        ([command]) => command === "import_local_models",
      ),
    ).toBe(false);
    expect(
      within(prompt).getByRole("radio", { name: /Keep files where they are/ }),
    ).toBeChecked();
    fireEvent.click(
      within(prompt).getByRole("radio", {
        name: /Copy into DM Studio storage/,
      }),
    );
    fireEvent.click(within(prompt).getByRole("button", { name: "Import" }));
    expect(
      await screen.findByText(
        "Added 1 file: 1 ready to generate, 0 can't generate. Select a file to see details.",
      ),
    ).toBeVisible();
    expect(invokeMock).toHaveBeenCalledWith("import_local_models", {
      paths: ["/models/new.safetensors"],
      copyIntoStore: true,
    });
    expect(invokeMock).toHaveBeenCalledWith("pick_local_model_paths", {
      folder: true,
    });
  });

  it("lists My models files newest-added first and sorts them on request", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    const file = (name: string, addedAt: string, sizeBytes = 100) => ({
      ...localImports.imports[0],
      sizeBytes,
      displayName: name,
      sourcePath: `/models/${name}`,
      filePath: `/models/${name}`,
      addedAt,
    });
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "list_local_imports")
        return {
          apiVersion: "1.0",
          imports: [
            file("a-old.safetensors", "2026-01-01T00:00:00.000Z", 300),
            file("m-newest.safetensors", "2026-03-01T00:00:00.000Z", 100),
            file("z-middle.safetensors", "2026-02-01T00:00:00.000Z", 200),
          ],
        };
      return defaultInvoke(command, args);
    });
    render(<App />);
    await screen.findByRole("button", { name: /^a-old\.safetensors,/ });
    const names = () =>
      screen
        .getAllByRole("button", { name: /^[amz]-\w+\.safetensors,/ })
        .map(
          (button) => button.getAttribute("aria-label") ?? button.textContent,
        )
        .map((label) => label!.split(",")[0].trim());
    expect(names()).toEqual([
      "m-newest.safetensors",
      "z-middle.safetensors",
      "a-old.safetensors",
    ]);
    expect(screen.getByRole("button", { name: "Import files…" })).toBeVisible();
    expect(
      screen.queryByRole("button", { name: "New setup" }),
    ).not.toBeInTheDocument();
    fireEvent.change(screen.getByRole("combobox", { name: "Sort files" }), {
      target: { value: "largest" },
    });
    expect(names()).toEqual([
      "a-old.safetensors",
      "z-middle.safetensors",
      "m-newest.safetensors",
    ]);

    await showSetups();
    expect(screen.getByRole("button", { name: "New setup" })).toBeVisible();
    expect(screen.getByRole("combobox", { name: "Sort setups" })).toBeVisible();
    expect(
      screen.queryByRole("button", { name: "Import files…" }),
    ).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "My models" }));
    expect(screen.getByRole("combobox", { name: "Sort files" })).toHaveValue(
      "largest",
    );
  });

  it("shows downloaded file details with their location and prevents selecting downloaded bytes", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    const downloaded = {
      ...localImports.imports[0],
      displayName: "model.safetensors",
      sha256: huggingFaceModel.files[0].sha256,
      sourcePath: "/store/sha256/downloaded-model",
      filePath: "/store/sha256/downloaded-model",
      relativePath: "sha256/downloaded-model",
    };
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "list_local_imports")
        return { apiVersion: "1.0", imports: [downloaded] };
      if (command === "get_hugging_face_model")
        return {
          apiVersion: "1.0",
          model: { ...huggingFaceModel, gated: false },
          credentialAvailable: false,
        };
      if (command === "reveal_local_model_file") return undefined;
      return defaultInvoke(command, args);
    });
    const first = render(<App />);
    fireEvent.click(
      await screen.findByRole("button", {
        name: /^model\.safetensors, Downloaded, Ready to generate/,
      }),
    );
    const details = screen.getByRole("region", { name: "Model details" });
    expect(await within(details).findByText(downloaded.filePath)).toBeVisible();
    expect(within(details).getByText("DM Studio storage")).toBeVisible();
    fireEvent.click(within(details).getByRole("button", { name: /Show in/ }));
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("reveal_local_model_file", {
        sourcePath: downloaded.sourcePath,
      }),
    );
    first.unmount();
    render(<App />);
    await openSearch();
    fireEvent.click(screen.getByRole("button", { name: "Search" }));
    fireEvent.click(
      await screen.findByRole("button", { name: /^owner\/sdxl-model/ }),
    );
    expect(
      await screen.findByRole("checkbox", {
        name: "Select model.safetensors for download",
      }),
    ).toBeDisabled();
    expect(
      within(screen.getByRole("region", { name: "Model details" })).getByText(
        "Downloaded",
        { selector: ".model-file-metadata" },
      ),
    ).toBeVisible();
  });

  it("opens each locally available required file on its source page with its details expanded", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    const files = ["clip-l.safetensors", "t5-xxl.safetensors"].map(
      (name, index) => ({
        ...localImports.imports[0],
        displayName: name,
        sourcePath: `/models/${name}`,
        filePath: `/models/${name}`,
        sha256: (index === 0 ? "c" : "d").repeat(64),
        role: "text-encoder",
      }),
    );
    const component = checkpointPlan("cached").components[0];
    const plan = {
      ...checkpointPlan("cached"),
      status: "ready_to_download",
      components: [
        ...files.map((file, index) => ({
          ...component,
          requirementId: `encoder-${index}`,
          role: "text-encoder",
          localSha256: index === 0 ? file.sha256.toUpperCase() : file.sha256,
          source: { ...component.source, file: file.displayName },
        })),
        {
          ...component,
          requirementId: "missing-vae",
          role: "vae",
          status: "downloadable",
          localSha256: null,
          source: { ...component.source, file: "missing-vae.safetensors" },
        },
      ],
    };
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "list_local_imports")
        return { apiVersion: "1.0", imports: files };
      if (command === "get_dependency_plan") return { apiVersion: "1.0", plan };
      if (command === "get_hugging_face_model")
        return {
          apiVersion: "1.0",
          credentialAvailable: false,
          model: {
            ...huggingFaceModel,
            id: component.source.repo_id,
            files: files.map((file) => ({
              path: file.displayName,
              sha256: file.sha256,
              sizeBytes: file.sizeBytes,
            })),
          },
        };
      return defaultInvoke(command, args);
    });

    const scrollIntoView = vi.fn();
    Element.prototype.scrollIntoView = scrollIntoView;
    render(<App />);
    await showSetups();
    const setup = await screen.findByRole("button", { name: setupRowName });
    fireEvent.click(setup);
    expect(scrollIntoView).not.toHaveBeenCalled();
    const required = await screen.findByRole("region", {
      name: "Required files",
    });
    const clip = await within(required).findByRole("button", {
      name: "View clip-l.safetensors in My models",
    });
    expect(clip).toHaveTextContent("clip-l.safetensors");
    expect(
      within(required).queryByRole("button", {
        name: "View missing-vae.safetensors in My models",
      }),
    ).not.toBeInTheDocument();
    fireEvent.click(clip);
    expect(screen.getByRole("button", { name: "My models" })).toHaveAttribute(
      "aria-pressed",
      "true",
    );
    const revealedRows = () =>
      (scrollIntoView.mock.contexts as HTMLElement[]).filter((element) =>
        element.classList.contains("library-row-button"),
      );
    await waitFor(() => expect(revealedRows()).toHaveLength(1));
    const revealed = revealedRows()[0];
    expect(revealed).toHaveAttribute("aria-pressed", "true");
    expect(
      within(screen.getByRole("region", { name: "Model list" })).getByRole(
        "button",
        { name: revealed.getAttribute("aria-label")! },
      ),
    ).toBe(revealed);
    const details = screen.getByRole("region", { name: "Model details" });
    await within(details).findByRole("heading", {
      name: component.source.repo_id,
    });
    expect(invokeMock).toHaveBeenCalledWith("get_hugging_face_model", {
      repoId: component.source.repo_id,
    });
    expect(
      await within(details).findByText("/models/clip-l.safetensors"),
    ).toBeVisible();
    const clipDetails = within(details).getByLabelText(
      "Local file details for clip-l.safetensors",
    );
    await waitFor(() => expect(clipDetails).toHaveFocus());
    expect(clipDetails.parentElement).toHaveAttribute("open");
    expect(
      within(details).getByLabelText(
        "Local file details for t5-xxl.safetensors",
      ).parentElement,
    ).not.toHaveAttribute("open");
    fireEvent.click(
      within(details).getByRole("button", { name: "Close details" }),
    );
    expect(screen.getByRole("button", { name: "My models" })).toHaveFocus();

    fireEvent.click(screen.getByRole("button", { name: "Setups" }));
    fireEvent.click(await screen.findByRole("button", { name: setupRowName }));
    fireEvent.click(
      await within(
        screen.getByRole("region", { name: "Required files" }),
      ).findByRole("button", {
        name: "View t5-xxl.safetensors in My models",
      }),
    );
    expect(
      await within(details).findByText("/models/t5-xxl.safetensors"),
    ).toBeVisible();
    await waitFor(() => expect(revealedRows()).toHaveLength(2));
    expect(revealedRows()[1]).toHaveAccessibleName(/^t5-xxl\.safetensors,/);
    expect(revealedRows()[1]).toHaveAttribute("aria-pressed", "true");
    await waitFor(() =>
      expect(
        within(details).getByLabelText(
          "Local file details for t5-xxl.safetensors",
        ),
      ).toHaveFocus(),
    );
    delete (Element.prototype as Partial<Element>).scrollIntoView;
  });

  it("does not link required files with no available matching library entry", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    const component = checkpointPlan("cached").components[0];
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "list_local_imports")
        return {
          apiVersion: "1.0",
          imports: [
            {
              ...localImports.imports[0],
              sha256: component.localSha256,
              available: false,
            },
          ],
        };
      return defaultInvoke(command, args);
    });
    render(<App />);
    await openSetup();
    const required = await screen.findByRole("region", {
      name: "Required files",
    });
    await within(required).findByText(/v1-5-pruned-emaonly\.safetensors/);
    expect(
      within(required).queryByRole("button", { name: /in My models/ }),
    ).not.toBeInTheDocument();
  });

  it("keeps queued files distinct from locally verified downloads", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    let available = false;
    let jobs: {
      id: string;
      displayName: string;
      kind: "hugging_face_file";
      status: "queued" | "completed";
      receivedBytes: number;
      totalBytes: number | null;
      error: string | null;
    }[] = [];
    const downloaded = {
      ...localImports.imports[0],
      displayName: "model.safetensors",
      sha256: huggingFaceModel.files[0].sha256,
      sourcePath: "/store/model",
      filePath: "/store/model",
      relativePath: "sha256/model",
    };
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "list_local_imports")
        return { apiVersion: "1.0", imports: [{ ...downloaded, available }] };
      if (command === "list_download_jobs")
        return { apiVersion: "1.0", jobs: [...jobs] };
      if (command === "get_hugging_face_model")
        return {
          apiVersion: "1.0",
          model: { ...huggingFaceModel, gated: false },
          credentialAvailable: false,
        };
      if (command === "enqueue_hugging_face_download") {
        const job = {
          id: "c".repeat(64),
          displayName: "model.safetensors",
          kind: "hugging_face_file" as const,
          status: "queued" as const,
          receivedBytes: 0,
          totalBytes: 4096,
          error: null,
        };
        jobs = [job];
        return { apiVersion: "1.0", job };
      }
      if (command === "reveal_local_model_file")
        throw new Error("Cannot open the system file manager.");
      return defaultInvoke(command, args);
    });
    render(<App />);
    expect(await screen.findByText("File missing or changed")).toBeVisible();
    await openSearch();
    fireEvent.click(screen.getByRole("button", { name: "Search" }));
    fireEvent.click(
      await screen.findByRole("button", { name: /^owner\/sdxl-model/ }),
    );
    const file = await screen.findByRole("checkbox", {
      name: "Select model.safetensors for download",
    });
    expect(file).toBeEnabled();
    fireEvent.click(file);
    fireEvent.click(
      screen.getByRole("button", { name: "Download selected files" }),
    );
    fireEvent.click(
      screen.getByRole("checkbox", { name: /I reviewed the license/ }),
    );
    fireEvent.click(
      screen.getByRole("button", { name: "Add 1 file to queue" }),
    );
    expect(
      await screen.findByText(/Added 1 file to the download queue/),
    ).toBeVisible();
    expect(file).toBeEnabled();
    fireEvent.click(screen.getByRole("button", { name: "My models" }));
    expect(await screen.findByText("Queued")).toBeVisible();
    jobs = [
      {
        ...jobs[0],
        status: "completed",
        receivedBytes: 4096,
      },
    ];
    available = true;
    fireEvent.click(screen.getByRole("button", { name: "Refresh" }));
    await waitFor(() => expect(file).toBeDisabled());
    expect(screen.queryByText("Queued")).not.toBeInTheDocument();
    fireEvent.click(
      await screen.findByRole("button", {
        name: /^model\.safetensors, Downloaded, Ready to generate/,
      }),
    );
    fireEvent.click(await screen.findByRole("button", { name: /Show in/ }));
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Cannot open the system file manager.",
    );
    available = false;
    fireEvent.click(screen.getByRole("button", { name: "Refresh" }));
    expect(
      await screen.findByRole("button", {
        name: /^model\.safetensors, Downloaded, File missing or changed/,
      }),
    ).toBeVisible();
  });

  it("shows retained partial downloads across remount and requires confirmation before discarding them", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    let downloads = [
      {
        id: "a".repeat(64),
        displayName: "partial.safetensors",
        filePath: "/store/.downloads/partial.part",
        receivedBytes: 1024 ** 2,
        totalBytes: 2 * 1024 ** 2,
        state: "partial",
        warning: null,
      },
    ];
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "list_partial_downloads")
        return { apiVersion: "1.0", downloads: [...downloads] };
      if (command === "remove_partial_download") {
        downloads = [];
        return undefined;
      }
      return defaultInvoke(command, args);
    });
    const first = render(<App />);
    expect(await screen.findByText("partial.safetensors")).toBeVisible();
    expect(screen.getByText("Incomplete data kept")).toBeVisible();
    first.unmount();
    render(<App />);
    fireEvent.click(
      await screen.findByRole("button", { name: "Delete partial download" }),
    );
    expect(
      invokeMock.mock.calls.some(
        ([command]) => command === "remove_partial_download",
      ),
    ).toBe(false);
    fireEvent.click(screen.getByRole("button", { name: "Keep" }));
    fireEvent.click(
      screen.getByRole("button", { name: "Delete partial download" }),
    );
    fireEvent.click(screen.getByRole("button", { name: "Confirm delete" }));
    await waitFor(() =>
      expect(screen.queryByText("partial.safetensors")).not.toBeInTheDocument(),
    );
    expect(await screen.findByText("Partial download deleted.")).toBeVisible();
    expect(invokeMock).toHaveBeenCalledWith("remove_partial_download", {
      id: "a".repeat(64),
      confirmed: true,
    });
  });

  it("confirms shared managed-file deletion and removes originals from the list without deleting their bytes", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    let imports = [...localImports.imports];
    let managed = true;
    const review = () => ({
      sourcePath: imports[0].sourcePath,
      filePath: imports[0].filePath,
      sha256: imports[0].sha256,
      sizeBytes: imports[0].sizeBytes,
      managed,
      affectedModels: ["Shared model"],
      affectedRecipes: managed ? ["test-recipe@1"] : [],
    });
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "list_local_imports")
        return { apiVersion: "1.0", imports: [...imports] };
      if (command === "review_local_file_removal")
        return { apiVersion: "1.0", review: review() };
      if (command === "remove_local_file") {
        imports = imports.slice(1);
        return undefined;
      }
      return defaultInvoke(command, args);
    });
    imports[0] = { ...imports[0], relativePath: "sha256/stored" };
    render(<App />);
    fireEvent.click(
      await screen.findByRole("button", { name: /^local-checkpoint/ }),
    );
    fireEvent.click(await screen.findByRole("button", { name: "Delete file" }));
    const dialog = await screen.findByRole("dialog", {
      name: "Delete this file from DM Studio storage?",
    });
    expect(within(dialog).getByText("test-recipe@1")).toBeVisible();
    fireEvent.keyDown(document, { key: "Escape" });
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    fireEvent.click(screen.getByRole("button", { name: "Delete file" }));
    const approved = review();
    fireEvent.click(
      within(
        await screen.findByRole("dialog", {
          name: "Delete this file from DM Studio storage?",
        }),
      ).getByRole("button", { name: "Confirm deletion" }),
    );
    expect(
      await screen.findByText(
        "Downloaded file deleted. Setups that used it will need it again.",
      ),
    ).toBeVisible();
    await waitFor(() =>
      expect(
        screen.queryByText("local-checkpoint.safetensors"),
      ).not.toBeInTheDocument(),
    );
    expect(invokeMock).toHaveBeenCalledWith("remove_local_file", {
      approved,
      confirmed: true,
    });
    managed = false;
    fireEvent.click(screen.getByRole("button", { name: /^unknown/ }));
    expect(
      await screen.findByText(/DM Studio couldn't identify it confidently/),
    ).toBeVisible();
    fireEvent.click(screen.getByRole("button", { name: "Remove from list" }));
    expect(
      within(
        await screen.findByRole("dialog", {
          name: "Remove this file from the list?",
        }),
      ).getByText(/The original file will not be deleted/),
    ).toBeVisible();
    fireEvent.click(screen.getByRole("button", { name: "Confirm removal" }));
    await waitFor(() =>
      expect(screen.queryByText("unknown.safetensors")).not.toBeInTheDocument(),
    );
  });

  it.each([false, true])(
    "deletes a setup's files after review, including shared files only when chosen (%s)",
    async (includeShared) => {
      const defaultInvoke = invokeMock.getMockImplementation()!;
      const gib = 1024 ** 3;
      const files = [
        { name: "own.safetensors", sha: "a", managed: true, size: 4 * gib },
        { name: "shared.safetensors", sha: "b", managed: true, size: 2 * gib },
        { name: "original.safetensors", sha: "c", managed: false, size: gib },
      ].map((file) => ({
        ...localImports.imports[0],
        displayName: file.name,
        sourcePath: `/models/${file.name}`,
        filePath: `/models/${file.name}`,
        sha256: file.sha.repeat(64),
        sizeBytes: file.size,
        relativePath: file.managed ? `sha256/${file.sha}` : null,
      }));
      const component = checkpointPlan("cached").components[0];
      const plan = {
        ...checkpointPlan("cached"),
        components: files.map((file, index) => ({
          ...component,
          requirementId: `part-${index}`,
          localSha256: file.sha256,
          sizeBytes: file.sizeBytes,
          source: { ...component.source, file: file.displayName },
        })),
      };
      const review = (sourcePath: string) => {
        const file = files.find((item) => item.sourcePath === sourcePath)!;
        const managed = file.relativePath !== null;
        return {
          sourcePath,
          filePath: file.filePath,
          sha256: file.sha256,
          sizeBytes: file.sizeBytes,
          managed,
          affectedModels: [file.displayName],
          affectedRecipes: !managed
            ? []
            : file.displayName === "shared.safetensors"
              ? ["stable-diffusion-1-5@1", "other-setup@2"]
              : ["stable-diffusion-1-5@1"],
        };
      };
      invokeMock.mockImplementation(async (command, args) => {
        if (command === "list_local_imports")
          return { apiVersion: "1.0", imports: files };
        if (
          command === "get_dependency_plan" &&
          (args as { recipeId: string }).recipeId === "stable-diffusion-1-5"
        )
          return { apiVersion: "1.0", plan };
        if (command === "review_local_file_removal")
          return {
            apiVersion: "1.0",
            review: review((args as { sourcePath: string }).sourcePath),
          };
        if (command === "remove_local_file") return undefined;
        return defaultInvoke(command, args);
      });
      render(<App />);
      await openSetup();
      const required = await screen.findByRole("region", {
        name: "Required files",
      });
      await within(required).findByRole("button", {
        name: "View own.safetensors in My models",
      });
      const deleteFiles = within(required).getByRole("button", {
        name: "Delete setup files",
      });
      expect(deleteFiles.parentElement).toBe(
        within(required).getByRole("button", { name: "Check again" })
          .parentElement,
      );
      fireEvent.click(deleteFiles);
      const confirmation = await screen.findByRole("dialog", {
        name: "Delete the files for Stable Diffusion 1.5?",
      });
      expect(required).not.toContainElement(confirmation);
      expect(
        within(confirmation).getByRole("button", { name: "Keep files" }),
      ).toHaveFocus();
      expect(
        within(confirmation).getByText(/4\.00 GiB will be permanently deleted/),
      ).toBeVisible();
      expect(within(confirmation).getByText("other-setup")).toBeVisible();
      expect(
        within(confirmation).getByText(/original\.safetensors/),
      ).toBeVisible();
      const shared = within(confirmation).getByRole("checkbox", {
        name: /Also delete shared files/,
      });
      expect(shared).not.toBeChecked();
      if (includeShared) {
        fireEvent.click(shared);
        expect(
          within(confirmation).getByText(
            /6\.00 GiB will be permanently deleted/,
          ),
        ).toBeVisible();
      }
      expect(
        invokeMock.mock.calls.some(
          ([command]) => command === "remove_local_file",
        ),
      ).toBe(false);
      fireEvent.click(
        within(confirmation).getByRole("button", { name: "Delete files" }),
      );
      await waitFor(() =>
        expect(
          screen.queryByRole("dialog", {
            name: "Delete the files for Stable Diffusion 1.5?",
          }),
        ).not.toBeInTheDocument(),
      );
      const removed = invokeMock.mock.calls
        .filter(([command]) => command === "remove_local_file")
        .map(
          ([, args]) =>
            (args as { approved: { sourcePath: string } }).approved.sourcePath,
        );
      expect(removed).toEqual(
        includeShared
          ? [
              "/models/own.safetensors",
              "/models/shared.safetensors",
              "/models/original.safetensors",
            ]
          : ["/models/own.safetensors", "/models/original.safetensors"],
      );
      expect(invokeMock).toHaveBeenCalledWith("remove_local_file", {
        approved: review("/models/own.safetensors"),
        confirmed: true,
      });
      expect(
        await screen.findByText(
          includeShared
            ? /Deleted 2 setup files \(6\.00 GiB freed\)/
            : /Deleted 1 setup file \(4\.00 GiB freed\)/,
        ),
      ).toBeVisible();
    },
  );

  it("surfaces cancellation failures without hiding the active download", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "list_download_jobs")
        return {
          apiVersion: "1.0",
          jobs: [
            {
              id: "b".repeat(64),
              displayName: "active.gguf",
              kind: "hugging_face_file",
              status: "downloading",
              receivedBytes: 1024,
              totalBytes: null,
              error: null,
            },
          ],
        };
      if (command === "cancel_download_job")
        throw new Error("Cannot stop this transfer.");
      return defaultInvoke(command, args);
    });
    render(<App />);
    expect(await screen.findByText("active.gguf")).toBeVisible();
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Cannot stop this transfer.",
    );
    expect(screen.getByText("active.gguf")).toBeVisible();
  });

  it("queues selected files independently and lets a failed enqueue be retried", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    const files = ["model.safetensors", "second.gguf", "third.safetensors"].map(
      (path, index) => ({
        path,
        sizeBytes: 1024 ** 2,
        sha256: String(index + 1).repeat(64),
      }),
    );
    const calls: string[] = [];
    const jobs: {
      id: string;
      displayName: string;
      kind: "hugging_face_file";
      status: "queued";
      receivedBytes: number;
      totalBytes: number | null;
      error: string | null;
    }[] = [];
    let failSecond = true;
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "list_local_imports")
        return { apiVersion: "1.0", imports: [] };
      if (command === "list_download_jobs")
        return { apiVersion: "1.0", jobs: [...jobs] };
      if (command === "get_hugging_face_model") {
        return {
          apiVersion: "1.0",
          model: { ...huggingFaceModel, gated: false, files },
          credentialAvailable: false,
        };
      }
      if (command === "enqueue_hugging_face_download") {
        if (!args || !("filePath" in args) || typeof args.filePath !== "string")
          throw new Error("Missing file path");
        calls.push(args.filePath);
        if (args.filePath === "second.gguf" && failSecond) {
          failSecond = false;
          throw new Error("Download interrupted.");
        }
        const job = {
          id: String(jobs.length + 1).repeat(64),
          displayName: args.filePath.split("/").at(-1) ?? args.filePath,
          kind: "hugging_face_file" as const,
          status: "queued" as const,
          receivedBytes: 0,
          totalBytes: 1024 ** 2,
          error: null,
        };
        jobs.push(job);
        return { apiVersion: "1.0", job };
      }
      return defaultInvoke(command, args);
    });
    render(<App />);
    await openSearch();
    fireEvent.click(screen.getByRole("button", { name: "Search" }));
    fireEvent.click(
      await screen.findByRole("button", { name: /^owner\/sdxl-model/ }),
    );
    for (const file of files) {
      fireEvent.click(
        await screen.findByRole("checkbox", {
          name: `Select ${file.path} for download`,
        }),
      );
    }
    fireEvent.click(
      screen.getByRole("button", { name: "Download selected files" }),
    );
    expect(screen.getByText("3 files selected · 3.0 MiB")).toBeVisible();
    const download = screen.getByRole("button", {
      name: "Add 3 files to queue",
    });
    expect(download).toBeDisabled();
    fireEvent.click(
      screen.getByRole("checkbox", { name: /I reviewed the license/ }),
    );
    fireEvent.click(download);
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "second.gguf: Download interrupted.",
    );
    expect(calls).toEqual([
      "model.safetensors",
      "second.gguf",
      "third.safetensors",
    ]);
    expect(
      screen.getByRole("checkbox", {
        name: "Select model.safetensors for download",
      }),
    ).not.toBeChecked();
    expect(
      screen.getByRole("checkbox", { name: "Select second.gguf for download" }),
    ).toBeChecked();
    expect(
      screen.getByRole("checkbox", {
        name: "Select third.safetensors for download",
      }),
    ).not.toBeChecked();
    fireEvent.click(
      screen.getByRole("button", { name: "Download selected files" }),
    );
    expect(
      screen.getByRole("button", { name: "Add 1 file to queue" }),
    ).toBeDisabled();
    fireEvent.click(
      screen.getByRole("checkbox", { name: /I reviewed the license/ }),
    );
    fireEvent.click(
      screen.getByRole("button", { name: "Add 1 file to queue" }),
    );
    expect(calls).toEqual([
      "model.safetensors",
      "second.gguf",
      "third.safetensors",
      "second.gguf",
    ]);
    await waitFor(() => expect(jobs).toHaveLength(3));
    fireEvent.click(screen.getByRole("button", { name: "My models" }));
    await waitFor(() => expect(screen.getAllByText("Queued")).toHaveLength(3));
  });

  it("manages saved catalog access in Settings without displaying stored secrets", async () => {
    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: "Settings" }));
    expect(await screen.findByText("No token saved")).toBeVisible();
    fireEvent.change(
      screen.getByLabelText(
        "Hugging Face access token for approved gated downloads",
      ),
      { target: { value: "test-secret" } },
    );
    fireEvent.click(screen.getByRole("button", { name: "Save token" }));
    expect(
      await screen.findByText("Token saved locally on this device"),
    ).toBeVisible();
    const defaultInvoke = invokeMock.getMockImplementation()!;
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "remove_catalog_credential") {
        throw new Error("Credential store unavailable.");
      }
      return defaultInvoke(command, args);
    });
    fireEvent.click(screen.getByRole("button", { name: "Remove token" }));
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Credential store unavailable.",
    );
    expect(
      screen.getByText("Token saved locally on this device"),
    ).toBeVisible();
    invokeMock.mockImplementation(defaultInvoke);
    fireEvent.click(screen.getByRole("button", { name: "Remove token" }));
    expect(
      await screen.findByText(
        "Hugging Face access was removed from this device.",
      ),
    ).toBeVisible();
    expect(invokeMock).toHaveBeenCalledWith("remove_catalog_credential", {
      provider: "huggingface",
    });
    expect(screen.getByText("No token saved")).toBeVisible();
  });

  it("keeps selected model details beside the results with a close action", async () => {
    render(<App />);
    await openSearch();
    fireEvent.change(screen.getByRole("textbox", { name: "Search models" }), {
      target: { value: "sdxl" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Search" }));
    const result = await screen.findByRole("button", {
      name: /^owner\/sdxl-model/,
    });
    fireEvent.click(result);
    const details = screen.getByRole("region", { name: "Model details" });
    await within(details).findByText("model.safetensors");
    const list = screen.getByRole("region", { name: "Model list" });
    expect(list.parentElement).toBe(details.parentElement);
    expect(result).toHaveAttribute("aria-pressed", "true");
    expect(
      within(list).queryByText("model.safetensors"),
    ).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Close details" }));
    expect(
      within(details).queryByText("model.safetensors"),
    ).not.toBeInTheDocument();
    expect(result).toHaveAttribute("aria-pressed", "false");
    expect(result).toHaveFocus();
  });

  it("does not reopen details when a request finishes after closing them", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    let resolveDetails: (response: unknown) => void = () => {
      throw new Error("Detail request was not initialized");
    };
    const response = new Promise((resolve) => {
      resolveDetails = resolve;
    });
    invokeMock.mockImplementation(async (command, args) =>
      command === "get_hugging_face_model"
        ? response
        : defaultInvoke(command, args),
    );
    render(<App />);
    await openSearch();
    fireEvent.click(screen.getByRole("button", { name: "Search" }));
    fireEvent.click(
      await screen.findByRole("button", { name: /^owner\/sdxl-model/ }),
    );
    expect(
      screen.getByText("Loading model details and description…"),
    ).toBeVisible();
    fireEvent.click(screen.getByRole("button", { name: "Close details" }));
    await act(async () => {
      resolveDetails({
        apiVersion: "1.0",
        model: huggingFaceModel,
        credentialAvailable: false,
      });
    });
    expect(
      screen.getByRole("heading", { name: "Choose a model or file" }),
    ).toBeVisible();
    expect(screen.queryByText("model.safetensors")).not.toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: /^owner\/sdxl-model/ }),
    ).toHaveAttribute("aria-pressed", "false");
  });

  it("shows library loading errors in My models", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "list_local_imports") {
        throw new Error("Local import registry unavailable.");
      }
      return defaultInvoke(command, args);
    });
    render(<App />);
    const error = await screen.findByRole("alert");
    expect(error).toHaveTextContent("Local import registry unavailable.");
    expect(error).toBeVisible();
  });

  it("explains setups and files without exposing roadmap tickets", async () => {
    render(<App />);

    expect(
      await screen.findByText(
        /Downloads are grouped by their source model page/,
      ),
    ).toBeVisible();
    await openSetup();
    expect(await screen.findAllByText(/creativeml-openrail-m/)).toHaveLength(1);
    expect(screen.queryByText(/DMS-0\d\d/)).not.toBeInTheDocument();
  });

  it("opens setups in the shared detail pane and closes back to the list", async () => {
    render(<App />);
    await showSetups();

    const setup = await screen.findByRole("button", {
      name: /^Stable Diffusion 1\.5, Setup, Ready to generate/,
    });
    fireEvent.click(setup);
    const details = screen.getByRole("region", { name: "Model details" });
    expect(
      await within(details).findByRole("heading", {
        name: "Stable Diffusion 1.5",
        level: 2,
      }),
    ).toBeVisible();
    expect(setup).toHaveAttribute("aria-pressed", "true");
    fireEvent.click(screen.getByRole("button", { name: "Close details" }));
    expect(
      within(details).queryByRole("heading", { name: "Stable Diffusion 1.5" }),
    ).not.toBeInTheDocument();
    expect(setup).toHaveFocus();
  });

  it("shows required setup files immediately and can check them again", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    invokeMock.mockImplementation(async (command, args) =>
      command === "get_dependency_plan"
        ? { apiVersion: "1.0", plan: checkpointPlan("downloadable") }
        : defaultInvoke(command, args),
    );
    render(<App />);
    await showSetups();
    expect(
      await screen.findByRole("button", {
        name: /^Stable Diffusion 1\.5, Setup, Needs 3\.97 GiB download/,
      }),
    ).toBeVisible();
    await openSetup();
    expect(await screen.findByText("Needs download")).toBeInTheDocument();
    const before = invokeMock.mock.calls.filter(
      ([command]) => command === "get_dependency_plan",
    ).length;
    fireEvent.click(screen.getByRole("button", { name: "Check again" }));
    expect(await screen.findByText("Needs download")).toBeInTheDocument();
    expect(
      invokeMock.mock.calls.filter(
        ([command]) => command === "get_dependency_plan",
      ),
    ).toHaveLength(before + 1);
  });

  it("links a gated setup to its license page and Settings", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    const guidance =
      "Review and accept the Example License and request access at https://huggingface.co/example/Official-Model; save an authorized Hugging Face token in Settings.";
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "list_catalog_recipes") {
        return {
          ...catalog,
          recipes: [
            {
              ...catalog.recipes[0],
              gatedAccess: {
                licenseName: "Example License",
                repoId: "example/Official-Model",
              },
            },
          ],
        };
      }
      if (command === "get_dependency_plan") {
        return {
          apiVersion: "1.0",
          plan: {
            ...checkpointPlan("downloadable"),
            status: "needs_resolution",
            unresolved: [guidance],
          },
        };
      }
      return defaultInvoke(command, args);
    });
    render(<App />);
    await openSetup();
    expect(await screen.findByText(guidance)).toBeInTheDocument();
    const preview = screen.getByRole("region", { name: "Model details" });
    const accept = within(preview).getAllByRole("button", {
      name: "Accept Example License and request access",
    });
    expect(accept).toHaveLength(1);
    fireEvent.click(accept[0]);
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("open_hugging_face_model_page", {
        repoId: "example/Official-Model",
      }),
    );
    fireEvent.click(
      within(preview).getByRole("button", {
        name: "Manage access in Settings",
      }),
    );
    expect(await screen.findByText("No token saved")).toBeInTheDocument();
  });

  it("removes gated access actions after Check again succeeds while keeping license review", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    let accessGranted = false;
    const guidance = "Accept the Example License and save an authorized token.";
    const license = "Example License: deployment restrictions apply.";
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "list_catalog_recipes") {
        return {
          ...catalog,
          recipes: [
            {
              ...catalog.recipes[0],
              licenseHint: license,
              gatedAccess: {
                licenseName: "Example License",
                repoId: "example/Official-Model",
              },
            },
          ],
        };
      }
      if (command === "get_dependency_plan") {
        return {
          apiVersion: "1.0",
          plan: {
            ...checkpointPlan("downloadable"),
            status: accessGranted ? "ready_to_download" : "needs_resolution",
            unresolved: accessGranted ? [] : [guidance],
          },
        };
      }
      return defaultInvoke(command, args);
    });
    render(<App />);
    await openSetup();
    expect(await screen.findByText(guidance)).toBeInTheDocument();
    accessGranted = true;
    fireEvent.click(screen.getByRole("button", { name: "Check again" }));
    fireEvent.click(
      await screen.findByRole("button", { name: "Download setup files" }),
    );
    const dialog = await screen.findByRole("dialog", {
      name: "Download Stable Diffusion 1.5?",
    });
    expect(
      within(dialog).getByRole("button", { name: "Add to download queue" }),
    ).toBeDisabled();
    expect(screen.queryByText(guidance)).toBeNull();
    expect(
      screen.queryByRole("button", { name: /request access$/ }),
    ).toBeNull();
    expect(
      screen.queryByRole("button", { name: "Manage access in Settings" }),
    ).toBeNull();
    expect(within(dialog).getByText(`License: ${license}`)).toBeInTheDocument();
    fireEvent.click(
      within(dialog).getByRole("checkbox", {
        name: /I reviewed these files and the license/,
      }),
    );
    expect(
      within(dialog).getByRole("button", { name: "Add to download queue" }),
    ).toBeEnabled();
  });

  it("does not offer a license page for ungated setups", async () => {
    render(<App />);
    await openSetup();
    expect(
      await screen.findByText("creativeml-openrail-m"),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: /request access$/ }),
    ).toBeNull();
  });

  it("requests versioned core health and explains the runtime in Settings diagnostics", async () => {
    render(<App />);

    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("get_core_status");
      expect(invokeMock).toHaveBeenCalledWith("get_capabilities");
      expect(invokeMock).toHaveBeenCalledWith("get_hardware_fit", {
        query: null,
      });
    });
    await screen.findByRole("region", { name: "My models" });
    expect(screen.queryByText(/Generation runtime/)).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Settings" }));
    fireEvent.click(screen.getByText("Advanced diagnostics"));
    expect(
      screen.getByRole("heading", { name: /Generation runtime/ }),
    ).toBeVisible();
    expect(
      screen.getByText(
        /local inference worker is not installed or configured/i,
      ),
    ).toBeVisible();
    expect(
      screen.getByText(/configure the local worker and native bridge/i),
    ).toBeVisible();
  });

  it.each([false, true])(
    "links the selected Create model back to My models (grouped: %s)",
    async (grouped) => {
      const defaultInvoke = invokeMock.getMockImplementation()!;
      const page: ModelBookmark = {
        kind: "huggingface",
        modelId: huggingFaceModel.id,
        displayName: huggingFaceModel.id,
        creator: "owner",
        architecture: null,
        sourcePath: null,
        mature: null,
        fileHashes: ["c".repeat(64)],
      };
      const options = {
        defaults: {
          width: 512,
          height: 512,
          steps: 20,
          cfgScale: 7,
          sampler: "euler_a",
          scheduler: "normal",
        },
        presets: [{ label: "Square", width: 512, height: 512 }],
        steps: { minimum: 1, maximum: 100 },
        cfgScale: { minimum: 1, maximum: 20 },
        width: { minimum: 256, maximum: 1024 },
        height: { minimum: 256, maximum: 1024 },
        dimensionMultiple: 64,
        samplers: ["euler_a"],
        schedulers: ["normal"],
      };
      invokeMock.mockImplementation(async (command, args) => {
        if (grouped && command === "list_model_bookmarks") {
          return {
            apiVersion: "1.0",
            bookmarks: [],
            downloadedPages: [page],
            links: [],
            localStates: [],
            hiddenCount: 0,
          };
        }
        if (command === "get_generation_options") {
          return {
            apiVersion: "1.0",
            runtime: { available: true, message: null, recovery: null },
            models: [
              {
                id: "setup:stable-diffusion-1-5",
                kind: "setup",
                displayName: "Stable Diffusion 1.5",
                architecture: "stable-diffusion-1.5",
                settings: {
                  kind: "setup",
                  id: "stable-diffusion-1-5",
                  revision: 2,
                },
                settingsName: "Stable Diffusion 1.5",
                modelSha256: "a".repeat(64),
                weightBytes: 4265146304,
                readiness: "ready",
                message: null,
                imageToImageSupport: { supported: false, reason: null },
                options,
              },
              {
                id: `file:${"c".repeat(64)}`,
                kind: "file",
                displayName: "local-checkpoint.safetensors",
                architecture: "stable-diffusion-1.5",
                settings: {
                  kind: "family",
                  id: "stable-diffusion-1-5",
                  revision: 1,
                },
                settingsName: "Stable Diffusion 1.5",
                modelSha256: "c".repeat(64),
                weightBytes: 1200,
                readiness: "ready",
                message: null,
                imageToImageSupport: { supported: false, reason: null },
                options,
              },
            ],
          };
        }
        if (command === "list_generation_jobs") {
          return { apiVersion: "1.0", jobs: [] };
        }
        return defaultInvoke(command, args);
      });
      render(<App />);
      const files = await screen.findByRole("region", { name: "Files" });
      fireEvent.click(
        await within(files).findByRole("button", {
          name: grouped
            ? /^owner\/sdxl-model,/
            : /^local-checkpoint\.safetensors/,
        }),
      );
      const details = screen.getByRole("region", { name: "Model details" });
      if (grouped) {
        fireEvent.click(
          await within(details).findByLabelText(
            "Local file details for local-checkpoint.safetensors",
          ),
        );
      }
      if (!grouped) {
        expect(
          within(details).getByText(
            /recognized this as a complete Stable Diffusion 1\.5 checkpoint\. Create images with it using the Stable Diffusion 1\.5 default settings\./,
          ),
        ).toBeVisible();
      }
      expect(
        within(details).queryByRole("button", { name: /Open .* setup/ }),
      ).not.toBeInTheDocument();
      fireEvent.click(
        await within(details).findByRole("button", {
          name: "Create with this file",
        }),
      );
      expect(
        screen.getByRole("heading", { name: "Create", level: 1 }),
      ).toBeVisible();
      const model = await screen.findByLabelText("Model");
      await waitFor(() => expect(model).toHaveValue(`file:${"c".repeat(64)}`));
      expect(
        await screen.findByText("Model family: Stable Diffusion 1.5"),
      ).toBeVisible();
      fireEvent.click(screen.getByRole("button", { name: "Models" }));
      fireEvent.click(screen.getByRole("button", { name: "Bookmarks" }));
      fireEvent.click(screen.getByRole("button", { name: "Create" }));
      fireEvent.click(
        screen.getByRole("button", { name: "local-checkpoint.safetensors" }),
      );
      expect(screen.getByRole("button", { name: "My models" })).toHaveAttribute(
        "aria-pressed",
        "true",
      );
      expect(
        screen.getByRole("heading", { name: "Models", level: 1 }),
      ).toBeVisible();
      expect(
        within(screen.getByRole("region", { name: "Files" })).getByRole(
          "button",
          {
            name: grouped
              ? /^owner\/sdxl-model,/
              : /^local-checkpoint\.safetensors/,
          },
        ),
      ).toHaveAttribute("aria-pressed", "true");
      expect(
        await within(details).findByText(
          "/models/local-checkpoint.safetensors",
        ),
      ).toBeVisible();
      fireEvent.click(screen.getByRole("button", { name: "Create" }));
      fireEvent.change(model, {
        target: { value: "setup:stable-diffusion-1-5" },
      });
      const nameLink = screen.getByRole("button", {
        name: "Stable Diffusion 1.5",
      });
      fireEvent.click(nameLink);
      const setups = screen.getByRole("region", { name: "Setups" });
      expect(
        within(setups).getByRole("button", { name: /^Stable Diffusion 1\.5,/ }),
      ).toHaveAttribute("aria-pressed", "true");
      fireEvent.click(screen.getByRole("button", { name: "Close details" }));
      fireEvent.click(screen.getByRole("button", { name: "Create" }));
      fireEvent.click(nameLink);
      expect(
        within(setups).getByRole("button", { name: /^Stable Diffusion 1\.5,/ }),
      ).toHaveAttribute("aria-pressed", "true");
    },
  );

  it("states why a recognized file cannot generate", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    const base = localImports.imports[0];
    const imports = [
      {
        ...base,
        displayName: "unet.safetensors",
        sourcePath: "/models/unet.safetensors",
        filePath: "/models/unet.safetensors",
        sha256: "d".repeat(64),
        usability: {
          status: "incomplete",
          architecture: "stable-diffusion-1.5",
          role: "diffusion-model",
        },
      },
      {
        ...base,
        displayName: "sdxl.safetensors",
        architecture: "stable-diffusion-xl",
        sourcePath: "/models/sdxl.safetensors",
        filePath: "/models/sdxl.safetensors",
        sha256: "e".repeat(64),
        usability: {
          status: "family_not_supported",
          architecture: "stable-diffusion-xl",
        },
      },
    ];
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "list_local_imports")
        return { apiVersion: "1.0", imports };
      return defaultInvoke(command, args);
    });
    render(<App />);
    const files = await screen.findByRole("region", { name: "Files" });
    fireEvent.click(
      await within(files).findByRole("button", {
        name: /^unet\.safetensors, Imported, Can't generate on its own · Stable Diffusion 1\.5 diffusion model/,
      }),
    );
    let details = screen.getByRole("region", { name: "Model details" });
    expect(
      within(details).getByText(/Only complete single-file checkpoints/),
    ).toBeVisible();
    expect(
      within(details).queryByRole("button", { name: "Create with this file" }),
    ).not.toBeInTheDocument();
    fireEvent.click(
      within(files).getByRole("button", {
        name: /^sdxl\.safetensors, Imported, Stable Diffusion XL · generation not supported yet/,
      }),
    );
    details = screen.getByRole("region", { name: "Model details" });
    expect(
      within(details).getByText(
        "This is a Stable Diffusion XL checkpoint. Creating images with Stable Diffusion XL isn't supported yet.",
      ),
    ).toBeVisible();
  });

  it("keeps raw capabilities in Settings behind an explicit disclosure", async () => {
    render(<App />);
    await screen.findByRole("region", { name: "My models" });
    expect(screen.queryByText(/core\.health/)).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Settings" }));
    const diagnostics = screen.getByText("Advanced diagnostics");
    const disclosure = diagnostics.closest("details")!;
    expect(disclosure).not.toHaveAttribute("open");
    fireEvent.click(diagnostics);
    expect(disclosure).toHaveAttribute("open");
    expect(within(disclosure).getByText(/core\.health/)).toBeVisible();
    expect(within(disclosure).getByText(/Core: available/)).toBeVisible();
  });

  it("opens Create with a ready setup and shows runtime blockers beside Generate", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "get_generation_options") {
        return {
          apiVersion: "1.0",
          runtime: {
            available: false,
            message: "The image engine isn't installed on this device yet.",
            recovery: "Build the local inference worker and native bridge.",
          },
          models: [
            {
              id: "setup:stable-diffusion-1-5",
              kind: "setup",
              displayName: "Stable Diffusion 1.5",
              architecture: "stable-diffusion-1.5",
              settings: {
                kind: "setup",
                id: "stable-diffusion-1-5",
                revision: 2,
              },
              settingsName: "Stable Diffusion 1.5",
              modelSha256: "a".repeat(64),
              weightBytes: 4265146304,
              readiness: "ready",
              message: null,
              imageToImageSupport: { supported: false, reason: null },
              options: {
                defaults: {
                  width: 512,
                  height: 512,
                  steps: 20,
                  cfgScale: 7,
                  sampler: "euler_a",
                  scheduler: "normal",
                },
                presets: [{ label: "Square", width: 512, height: 512 }],
                steps: { minimum: 1, maximum: 100 },
                cfgScale: { minimum: 1, maximum: 20 },
                width: { minimum: 256, maximum: 1024 },
                height: { minimum: 256, maximum: 1024 },
                dimensionMultiple: 64,
                samplers: ["euler_a"],
                schedulers: ["normal"],
              },
            },
          ],
        };
      }
      if (command === "list_generation_jobs") {
        return { apiVersion: "1.0", jobs: [] };
      }
      return defaultInvoke(command, args);
    });
    render(<App />);
    expect(invokeMock).not.toHaveBeenCalledWith("get_generation_options", {});
    await openSetup();
    fireEvent.click(
      await screen.findByRole("button", { name: /Create with this model/ }),
    );
    expect(
      screen.getByRole("heading", { name: "Create", level: 1 }),
    ).toBeVisible();
    expect(screen.getByRole("main")).toHaveFocus();
    expect(await screen.findByLabelText("Model")).toHaveValue(
      "setup:stable-diffusion-1-5",
    );
    expect(
      screen.getByText("The image engine isn't installed on this device yet."),
    ).toBeVisible();
    expect(screen.getByRole("button", { name: "Generate" })).toBeDisabled();
  });

  it("reapplies model defaults on every Models action but not ordinary tab navigation", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    const defaults = {
      width: 512,
      height: 512,
      steps: 20,
      cfgScale: 7,
      sampler: "euler_a",
      scheduler: "normal",
    };
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "get_generation_options") {
        return {
          apiVersion: "1.0",
          runtime: { available: true, message: null, recovery: null },
          models: [
            {
              id: "setup:stable-diffusion-1-5",
              kind: "setup",
              displayName: "Stable Diffusion 1.5",
              architecture: "stable-diffusion-1.5",
              settings: {
                kind: "setup",
                id: "stable-diffusion-1-5",
                revision: 2,
              },
              settingsName: "Stable Diffusion 1.5",
              modelSha256: "a".repeat(64),
              weightBytes: 4265146304,
              readiness: "ready",
              message: null,
              imageToImageSupport: { supported: false, reason: null },
              options: {
                defaults,
                presets: [{ label: "Square", width: 512, height: 512 }],
                steps: { minimum: 1, maximum: 100 },
                cfgScale: { minimum: 1, maximum: 20 },
                width: { minimum: 256, maximum: 1024 },
                height: { minimum: 256, maximum: 1024 },
                dimensionMultiple: 64,
                samplers: ["euler_a"],
                schedulers: ["normal"],
              },
            },
          ],
        };
      }
      return defaultInvoke(command, args);
    });
    render(<App />);
    await openSetup();
    fireEvent.click(
      await screen.findByRole("button", { name: /Create with this model/ }),
    );
    fireEvent.change(await screen.findByLabelText("Prompt"), {
      target: { value: "keep my prompt" },
    });
    fireEvent.click(screen.getByText("Advanced"));
    fireEvent.change(screen.getByLabelText("Steps"), {
      target: { value: "31" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Models" }));
    fireEvent.click(screen.getByRole("button", { name: "Create" }));
    expect(await screen.findByLabelText("Steps")).toHaveValue(31);

    fireEvent.click(screen.getByRole("button", { name: "Models" }));
    fireEvent.click(
      await screen.findByRole("button", { name: /Create with this model/ }),
    );
    await waitFor(() =>
      expect(screen.getByLabelText("Steps")).toHaveValue(defaults.steps),
    );
    expect(screen.getByLabelText("Prompt")).toHaveValue("keep my prompt");
    expect(invokeMock).not.toHaveBeenCalledWith(
      "enqueue_generation",
      expect.anything(),
    );
  });

  it.each([
    "Check again",
    "Refresh",
    "download completion",
    "download recovery",
  ])(
    "reuses capability snapshots on reopening and invalidates on %s",
    async (trigger) => {
      const defaultInvoke = invokeMock.getMockImplementation()!;
      let fileMissing = false;
      invokeMock.mockImplementation(async (command, args) => {
        if (command === "list_download_jobs" && trigger === "download recovery")
          return {
            apiVersion: "1.0",
            jobs: [
              downloadJob("c", {
                status: fileMissing ? "completed" : "downloading",
              }),
            ],
          };
        if (command === "get_generation_options") {
          const model: GenerationModel = {
            id: "setup:stable-diffusion-1-5",
            kind: "setup",
            displayName: "Stable Diffusion 1.5",
            architecture: "stable-diffusion-1.5",
            settings: {
              kind: "setup",
              id: "stable-diffusion-1-5",
              revision: 1,
            },
            settingsName: "Stable Diffusion 1.5",
            modelSha256: fileMissing ? null : "a".repeat(64),
            weightBytes: null,
            readiness: fileMissing ? "needs_files" : "ready",
            message: fileMissing ? "Required model file is missing." : null,
            options: null,
            imageToImageSupport: { supported: false, reason: null },
            capabilities: [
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
                status: "supported",
                reason: null,
                deviceReason: "Requires Apple silicon with Metal.",
              },
              { id: "lora", status: "supported", reason: null },
            ],
          };
          return {
            apiVersion: "1.0",
            runtime: { available: true, message: null, recovery: null },
            models: [model],
          };
        }
        return defaultInvoke(command, args);
      });
      const requests = () =>
        invokeMock.mock.calls.filter(
          ([name]) => name === "get_generation_options",
        ).length;
      render(<App />);
      await openSetup();
      await screen.findByRole("row", { name: "Text-to-image Supported" });
      expect(requests()).toBe(1);
      fireEvent.click(screen.getByRole("button", { name: "Close details" }));
      await openSetup();
      expect(
        screen.getByRole("row", { name: "Text-to-image Supported" }),
      ).toBeVisible();
      expect(requests()).toBe(1);
      fileMissing = true;
      if (trigger === "download completion") {
        emitDownloadJob(downloadJob("c", { status: "completed" }));
      } else if (trigger !== "download recovery") {
        fireEvent.click(screen.getByRole("button", { name: trigger }));
      }
      expect(
        await screen.findByText(
          "Required model file is missing.",
          {},
          { timeout: 3000 },
        ),
      ).toBeVisible();
      // Missing files change readiness, never the setup's capabilities.
      expect(
        screen.getByRole("row", { name: "Text-to-image Supported" }),
      ).toBeVisible();
      expect(requests()).toBe(2);
    },
  );

  it("loads capabilities only after opening a setup and never blocks the saved setup list", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    const capabilityResponse = deferred<unknown>();
    invokeMock.mockImplementation((command, args) => {
      if (command === "get_generation_options")
        return capabilityResponse.promise;
      return defaultInvoke(command, args);
    });
    render(<App />);
    await showSetups();
    expect(
      await screen.findByRole("button", { name: setupRowName }),
    ).toBeVisible();
    expect(invokeMock).not.toHaveBeenCalledWith("get_generation_options", {});

    fireEvent.click(screen.getByRole("button", { name: setupRowName }));
    expect(await screen.findByText("Loading capabilities…")).toBeVisible();
    expect(invokeMock).toHaveBeenCalledWith("get_generation_options", {});
    expect(screen.getByRole("button", { name: setupRowName })).toBeVisible();

    capabilityResponse.resolve({
      apiVersion: "1.0",
      runtime: { available: true, message: null, recovery: null },
      models: [],
    });
    expect(
      await screen.findByText(
        "No capability data is available for this setup.",
      ),
    ).toBeVisible();
  });

  it("does not invalidate the capability snapshot when the window regains focus", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "get_generation_options") {
        return {
          apiVersion: "1.0",
          runtime: { available: true, message: null, recovery: null },
          models: [],
        };
      }
      return defaultInvoke(command, args);
    });
    render(<App />);
    await openSetup();
    await screen.findByText("No capability data is available for this setup.");
    expect(
      invokeMock.mock.calls.filter(
        ([name]) => name === "get_generation_options",
      ),
    ).toHaveLength(1);

    fireEvent(window, new Event("focus"));
    await screen.findByRole("button", { name: setupRowName });
    expect(
      invokeMock.mock.calls.filter(
        ([name]) => name === "get_generation_options",
      ),
    ).toHaveLength(1);
  });

  it("opens the experimental SDXL inpainting setup but blocks generation without a mask", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    const id = "stable-diffusion-xl-inpainting";
    const displayName = "SDXL Inpainting 0.1";
    let setupReady = false;
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "list_catalog_recipes") {
        return {
          ...catalog,
          recipes: [
            {
              ...catalog.recipes[0],
              id,
              displayName,
              architecture: "stable-diffusion-xl",
              licenseHint: "openrail++",
              samplePrompts: [
                { prompt: "a black dress", negativePrompt: null },
              ],
            },
          ],
        };
      }
      if (command === "get_dependency_plan") {
        return {
          apiVersion: "1.0",
          plan: {
            ...checkpointPlan("cached"),
            recipeId: id,
            architecture: "stable-diffusion-xl",
          },
        };
      }
      if (command === "get_generation_options") {
        return {
          apiVersion: "1.0",
          runtime: { available: true, message: null, recovery: null },
          models: [
            {
              id: `setup:${id}`,
              kind: "setup",
              displayName,
              architecture: "stable-diffusion-xl",
              settings: { kind: "setup", id, revision: 1 },
              settingsName: displayName,
              modelSha256: "a".repeat(64),
              components: [],
              weightBytes: 6938069944,
              readiness: setupReady ? "ready" : "unavailable",
              message: setupReady
                ? "Requires a source image and painted mask."
                : "Inpainting requires Apple silicon with Metal.",
              inpaintingOnly: true,
              imageToImageSupport: {
                supported: false,
                reason: "Requires a painted mask.",
              },
              inpaintingSupport: { supported: true, reason: null },
              options: {
                defaults: {
                  width: 832,
                  height: 1216,
                  steps: 20,
                  cfgScale: 7,
                  sampler: "euler_a",
                  scheduler: "normal",
                },
                presets: [{ label: "Portrait", width: 832, height: 1216 }],
                steps: { minimum: 1, maximum: 100 },
                cfgScale: { minimum: 1, maximum: 20 },
                width: { minimum: 512, maximum: 1536 },
                height: { minimum: 512, maximum: 1536 },
                dimensionMultiple: 64,
                samplers: ["euler_a"],
                schedulers: ["normal"],
              },
            },
          ],
        };
      }
      return defaultInvoke(command, args);
    });
    render(<App />);
    await showSetups();
    fireEvent.click(
      await screen.findByRole("button", {
        name: /^SDXL Inpainting 0\.1, Setup/,
      }),
    );
    expect(await screen.findByText(/openrail\+\+/i)).toBeVisible();
    expect(screen.getAllByText(/experimental/i).length).toBeGreaterThan(0);
    const unavailableCreate = await screen.findByRole("button", {
      name: /Create with this model/,
    });
    expect(unavailableCreate).toBeDisabled();
    expect(
      screen.getByRole("button", { name: "Use in Create: a black dress" }),
    ).toBeDisabled();
    expect(
      screen.getByText("Inpainting requires Apple silicon with Metal."),
    ).toBeVisible();
    fireEvent.click(unavailableCreate);
    expect(
      screen.getByRole("button", { name: /Create with this model/ }),
    ).toBeDisabled();

    setupReady = true;
    fireEvent.click(screen.getByRole("button", { name: "Refresh" }));
    await waitFor(() =>
      expect(
        screen.getByRole("button", { name: /Create with this model/ }),
      ).toBeEnabled(),
    );
    fireEvent.click(
      screen.getByRole("button", { name: /Create with this model/ }),
    );
    expect(await screen.findByLabelText("Model")).toHaveValue(`setup:${id}`);
    expect(
      screen.getByText(/inpainting only/i, { selector: "option" }),
    ).toBeVisible();
    fireEvent.change(screen.getByLabelText("Prompt"), {
      target: { value: "a black dress" },
    });
    expect(
      screen.getByText("This model requires a source image and a saved mask."),
    ).toBeVisible();
    expect(
      screen.getByRole("button", { name: "Choose source image" }),
    ).toBeEnabled();
    expect(screen.getByRole("button", { name: "Generate" })).toBeDisabled();
    expect(invokeMock).not.toHaveBeenCalledWith(
      "enqueue_generation",
      expect.anything(),
    );
  });

  it("manages custom setups from Models and previews saved metadata, defaults and prompts", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    const options: GenerationOptions = {
      defaults: {
        width: 512,
        height: 512,
        steps: 20,
        cfgScale: 7,
        sampler: "euler_a",
        scheduler: "normal",
      },
      presets: [{ label: "Square", width: 512, height: 512 }],
      steps: { minimum: 1, maximum: 100 },
      cfgScale: { minimum: 1, maximum: 20 },
      width: { minimum: 256, maximum: 1024 },
      height: { minimum: 256, maximum: 1024 },
      dimensionMultiple: 64,
      samplers: ["euler_a"],
      schedulers: ["normal"],
    };
    const configuration: CustomSetup = {
      name: "Portrait setup",
      subtitle: "Natural daylight portraits",
      description: "A reusable portrait stack.",
      profile: { kind: "family", id: "stable-diffusion-1-5", revision: 1 },
      files: [{ slot: "checkpoint", sha256: "a".repeat(64) }],
      loras: [],
      defaults: options.defaults,
      prompts: [
        {
          name: "Lighting trial",
          prompt: "portrait in daylight",
          negativePrompt: "blur",
        },
      ],
    };
    let setups: SavedSetup[] = [
      { id: "portraits", revision: 1, configuration },
    ];
    let failCopyDeletion = true;
    let setupReady = false;
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "get_setup_editor")
        return {
          apiVersion: "1.0",
          setups,
          templates: [
            {
              modelId: "file:" + "a".repeat(64),
              displayName: "Local portrait checkpoint",
              inpaintingOnly: false,
              configuration,
              options,
              files: [
                {
                  ...configuration.files[0],
                  displayName: "portrait.safetensors",
                  available: true,
                },
              ],
              loras: [],
            },
          ],
        };
      if (command === "get_generation_options") {
        const models: GenerationModel[] = setups.map((saved) => ({
          id: `custom:${saved.id}:${saved.revision}`,
          kind: "setup",
          displayName: saved.configuration.name,
          architecture: "stable-diffusion-1.5",
          settings: {
            kind: "setup",
            id: `custom:${saved.id}`,
            revision: saved.revision,
          },
          settingsName: saved.configuration.name,
          modelSha256: "a".repeat(64),
          weightBytes: 1024,
          readiness: setupReady ? "ready" : "unavailable",
          message: setupReady
            ? null
            : "This setup is unavailable on this device.",
          imageToImageSupport: { supported: false, reason: null },
          capabilities: [
            {
              id: "text-to-image",
              status: "supported",
              reason: `Setup revision ${saved.revision}.`,
            },
            { id: "image-to-image", status: "unsupported", reason: null },
            { id: "reference-editing", status: "unsupported", reason: null },
            { id: "inpainting", status: "unsupported", reason: null },
            {
              id: "lora",
              status: "unsupported",
              reason: "No adapter is configured.",
            },
          ],
          options: { ...options, defaults: saved.configuration.defaults },
        }));
        return {
          apiVersion: "1.0",
          models,
          runtime: { available: true, message: null, recovery: null },
        };
      }
      if (command === "save_custom_setup") {
        if (args && "id" in args && args.id === null) {
          const cloned = {
            ...setups[0].configuration,
            name: "Portrait setup copy",
          };
          expect(args).toEqual({
            id: null,
            revision: null,
            configuration: cloned,
          });
          const result = {
            id: "portraits-copy",
            revision: 1,
            configuration: cloned,
          };
          setups = [...setups, result];
          return result;
        }
        const updated = {
          ...configuration,
          description: "Updated portrait notes.",
          defaults: { ...configuration.defaults, steps: 32 },
        };
        expect(args).toEqual({
          id: "portraits",
          revision: 1,
          configuration: updated,
        });
        setups = [
          {
            id: "portraits",
            revision: 2,
            configuration: updated,
          },
        ];
        return setups[0];
      }
      if (command === "delete_custom_setup") {
        if (!args || !("id" in args))
          throw new Error("Missing setup deletion identity");
        const id = args.id;
        if (id === "portraits-copy" && failCopyDeletion) {
          failCopyDeletion = false;
          throw new Error("Setup storage unavailable");
        }
        setups = setups.filter((saved) => saved.id !== id);
        return null;
      }
      return defaultInvoke(command, args);
    });
    render(<App />);
    await showSetups();
    fireEvent.click(
      await screen.findByRole("button", { name: /^Portrait setup, Custom/ }),
    );
    const preview = screen.getByRole("region", { name: "Model details" });
    expect(await within(preview).findByText("Setup revision 1.")).toBeVisible();
    expect(
      within(preview).getByText("Natural daylight portraits"),
    ).toBeVisible();
    expect(
      within(preview).getByText("A reusable portrait stack."),
    ).toBeVisible();
    expect(within(preview).getByText("Lighting trial")).toBeVisible();
    expect(
      within(preview).getByRole("button", {
        name: "Create with this setup",
      }),
    ).toBeDisabled();
    expect(
      within(preview).getByRole("button", {
        name: "Use in Create: portrait in daylight",
      }),
    ).toBeDisabled();
    expect(
      within(preview).getByText("This setup is unavailable on this device."),
    ).toBeVisible();
    expect(
      within(preview)
        .getByText(/Negative prompt:/)
        .closest(".setup-prompt-text"),
    ).toHaveTextContent("blur");
    expect(
      within(preview).getByRole("region", { name: "Generation defaults" }),
    ).toHaveTextContent("20");
    expect(within(preview).queryByText("Setup", { exact: true })).toBeNull();
    expect(
      within(preview).getByRole("region", { name: "Description" }),
    ).toHaveTextContent("A reusable portrait stack.");
    expect(
      within(preview).queryByRole("heading", { name: "Description" }),
    ).toBeNull();
    const promptRow = within(preview).getByRole("button", {
      name: "Use in Create: portrait in daylight",
    });
    expect(promptRow).toHaveTextContent("Lighting trial");
    expect(
      promptRow.compareDocumentPosition(
        within(preview).getByRole("region", { name: "Required files" }),
      ) & Node.DOCUMENT_POSITION_FOLLOWING,
    ).toBeTruthy();
    fireEvent.click(
      within(preview).getByRole("button", { name: "Manage setups" }),
    );
    const editor = await screen.findByRole("dialog");
    fireEvent.change(await within(editor).findByLabelText("Description"), {
      target: { value: "Updated portrait notes." },
    });
    fireEvent.change(within(editor).getByLabelText("Steps"), {
      target: { value: "32" },
    });
    setupReady = true;
    fireEvent.click(within(editor).getByRole("button", { name: "Save setup" }));
    await within(editor).findByText(/Setup saved/);
    fireEvent.click(
      within(editor).getByRole("button", { name: "Close setup editor" }),
    );
    const notifications = screen.getByRole("region", { name: "Notifications" });
    expect(within(notifications).getByText("Setup saved.")).toBeVisible();
    expect(within(preview).queryByText("Setup saved.")).toBeNull();
    expect(
      await within(preview).findByText("Updated portrait notes."),
    ).toBeVisible();
    expect(await within(preview).findByText("Setup revision 2.")).toBeVisible();
    expect(
      within(preview).queryByText("Setup revision 1."),
    ).not.toBeInTheDocument();
    await waitFor(() =>
      expect(
        within(preview).getByRole("button", { name: "Manage setups" }),
      ).toHaveFocus(),
    );
    fireEvent.click(
      within(preview).getByRole("button", { name: "Create with this setup" }),
    );
    await waitFor(() =>
      expect(screen.getByLabelText("Model")).toHaveValue("custom:portraits:2"),
    );
    expect(within(notifications).getByText("Setup saved.")).toBeVisible();
    expect(screen.queryByRole("button", { name: "Manage setups" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Portrait setup" }));
    const clone = await screen.findByRole("button", {
      name: "Clone Portrait setup",
    });
    const savesBeforeClone = invokeMock.mock.calls.filter(
      ([command]) => command === "save_custom_setup",
    ).length;
    fireEvent.click(clone);
    expect(
      invokeMock.mock.calls.filter(
        ([command]) => command === "save_custom_setup",
      ),
    ).toHaveLength(savesBeforeClone);
    const cloneConfirmation = screen.getByRole("group", {
      name: "Confirm setup cloning",
    });
    fireEvent.click(
      within(cloneConfirmation).getByRole("button", { name: "Cancel" }),
    );
    expect(clone).toHaveFocus();
    fireEvent.click(clone);
    fireEvent.click(
      screen.getByRole("button", { name: "Confirm clone setup" }),
    );
    expect(
      await screen.findByRole("button", {
        name: /^Portrait setup copy, Custom/,
      }),
    ).toBeVisible();
    expect(
      screen.getByRole("button", { name: /^Portrait setup, Custom/ }),
    ).toBeVisible();
    expect(
      within(preview).getByRole("region", { name: "Description" }),
    ).toHaveTextContent("Updated portrait notes.");
    fireEvent.click(
      screen.getByRole("button", { name: "Delete Portrait setup copy" }),
    );
    fireEvent.click(
      screen.getByRole("button", { name: "Confirm delete setup" }),
    );
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Setup storage unavailable",
    );
    expect(
      screen.getByRole("button", { name: /^Portrait setup copy, Custom/ }),
    ).toBeVisible();
    fireEvent.click(
      screen.getByRole("button", { name: "Confirm delete setup" }),
    );
    await waitFor(() =>
      expect(
        screen.queryByRole("button", { name: /^Portrait setup copy, Custom/ }),
      ).toBeNull(),
    );
    fireEvent.click(
      screen.getByRole("button", { name: "Delete Portrait setup" }),
    );
    expect(invokeMock).not.toHaveBeenCalledWith("delete_custom_setup", {
      id: "portraits",
      revision: 2,
    });
    fireEvent.click(
      within(
        screen.getByRole("group", { name: "Confirm setup deletion" }),
      ).getByRole("button", { name: "Cancel" }),
    );
    fireEvent.click(
      screen.getByRole("button", { name: "Delete Portrait setup" }),
    );
    fireEvent.click(
      screen.getByRole("button", { name: "Confirm delete setup" }),
    );
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("delete_custom_setup", {
        id: "portraits",
        revision: 2,
      }),
    );
    await waitFor(() =>
      expect(
        screen.queryByRole("button", { name: /^Portrait setup, Custom/ }),
      ).toBeNull(),
    );
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "New setup" })).toHaveFocus(),
    );
  });

  it("opens a setup's sample prompt in Create with its LoRA", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    const lora = { sha256: "e".repeat(64), displayName: "Stickers", weight: 1 };
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "list_catalog_recipes") {
        return {
          ...catalog,
          recipes: [
            {
              ...catalog.recipes[0],
              loras: [lora],
              samplePrompts: [
                { prompt: "Stickers, a fox", negativePrompt: "blurry" },
              ],
            },
          ],
        };
      }
      if (command === "get_generation_options") {
        return {
          apiVersion: "1.0",
          runtime: { available: true, message: null, recovery: null },
          models: [
            {
              id: "setup:stable-diffusion-1-5",
              kind: "setup",
              displayName: "Stable Diffusion 1.5",
              architecture: "stable-diffusion-1.5",
              settings: {
                kind: "setup",
                id: "stable-diffusion-1-5",
                revision: 2,
              },
              settingsName: "Stable Diffusion 1.5",
              modelSha256: "a".repeat(64),
              components: [],
              weightBytes: 4265146304,
              readiness: "ready",
              message: null,
              imageToImageSupport: { supported: false, reason: null },
              defaultLoras: [lora],
              options: {
                defaults: {
                  width: 512,
                  height: 512,
                  steps: 20,
                  cfgScale: 7,
                  sampler: "euler_a",
                  scheduler: "normal",
                },
                presets: [{ label: "Square", width: 512, height: 512 }],
                steps: { minimum: 1, maximum: 100 },
                cfgScale: { minimum: 1, maximum: 20 },
                width: { minimum: 256, maximum: 1024 },
                height: { minimum: 256, maximum: 1024 },
                dimensionMultiple: 64,
                samplers: ["euler_a"],
                schedulers: ["normal"],
              },
            },
          ],
          loras: [
            {
              sha256: lora.sha256,
              displayName: "Stickers.safetensors",
              family: "stable-diffusion-1.5",
              sizeBytes: 1,
              available: true,
            },
          ],
        };
      }
      if (command === "list_generation_jobs") {
        return { apiVersion: "1.0", jobs: [] };
      }
      return defaultInvoke(command, args);
    });
    render(<App />);
    await openSetup();
    const preview = screen.getByRole("region", { name: "Model details" });
    expect(
      within(preview).getByRole("button", { name: "Manage setups" }),
    ).toBeEnabled();
    expect(within(preview).queryByText("Setup", { exact: true })).toBeNull();
    expect(await screen.findByText("Stickers at weight 1")).toBeInTheDocument();
    fireEvent.click(
      await screen.findByRole("button", {
        name: "Use in Create: Stickers, a fox",
      }),
    );
    await waitFor(() => {
      expect(screen.getByLabelText("Model")).toHaveValue(
        "setup:stable-diffusion-1-5",
      );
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

  it("shows catalog loading, empty and recoverable error states explicitly", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    let finishCatalog: (value: unknown) => void = () => undefined;
    const catalogResponse = new Promise((resolve) => {
      finishCatalog = resolve;
    });
    invokeMock.mockImplementation(async (command, args) =>
      command === "list_catalog_recipes"
        ? catalogResponse
        : defaultInvoke(command, args),
    );
    render(<App />);
    await showSetups();
    expect(await screen.findByText("Loading bundled models…")).toBeVisible();
    finishCatalog({ apiVersion: "1.0", recipes: [] });
    expect(
      await screen.findByText(
        "No bundled models are available. You can still import or find one.",
      ),
    ).toBeVisible();
    cleanup();

    invokeMock.mockImplementation(async (command, args) =>
      command === "list_catalog_recipes"
        ? Promise.reject(new Error("Catalog is unavailable."))
        : defaultInvoke(command, args),
    );
    render(<App />);
    await showSetups();
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Catalog is unavailable.",
    );
    invokeMock.mockImplementation(defaultInvoke);
    fireEvent.click(screen.getByRole("button", { name: "Retry model list" }));
    expect(
      await screen.findByRole("button", { name: setupRowName }),
    ).toBeVisible();
  });

  it("keeps device facts in Settings without duplicating recipe-fit details", async () => {
    render(<App />);

    expect(
      screen.queryByRole("heading", { name: "Device profile" }),
    ).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Settings" }));
    expect(
      await screen.findByRole("heading", { name: "Device profile" }),
    ).toBeInTheDocument();
    fireEvent.click(screen.getByText("Hardware details"));
    expect(
      screen.getByText("Unified memory (shared with system)"),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: "Reference fit details" }),
    ).not.toBeInTheDocument();
  });

  it("shows an advisory estimate in setup detail and measured evidence only when it applies", async () => {
    render(<App />);

    await showSetups();
    fireEvent.click(await screen.findByRole("button", { name: setupRowName }));
    const estimate = await screen.findByRole("region", {
      name: "Memory estimate",
    });
    expect(within(estimate).getByText("Likely fits")).toBeVisible();
    expect(within(estimate).getByText("Estimate")).toBeVisible();
    expect(
      within(estimate).getByText(
        /Needs about 5\.0 GiB at 512 × 512; 32\.0 GiB available now/,
      ),
    ).toBeVisible();
    expect(invokeMock).toHaveBeenCalledWith("estimate_model_fit", {
      queries: [
        {
          architecture: "stable-diffusion-1.5",
          weightBytes: 4265146304,
          width: null,
          height: null,
        },
      ],
    });
    expect(
      screen.queryByRole("heading", {
        name: "Measured on this device (optional)",
      }),
    ).not.toBeInTheDocument();

    const defaultImplementation = invokeMock.getMockImplementation()!;
    const measured = {
      ...hardwareFit,
      fit: {
        status: "fits",
        peakMemory: { gpuBytes: 0, systemBytes: 0, sharedBudgetBytes: 1 },
        evidence: [],
        limitations: [],
      },
    };
    for (const [recipeId, shown] of [
      ["stable-diffusion-1-5", true],
      ["another-model", false],
    ] as const) {
      invokeMock.mockImplementation(async (command, args) =>
        command === "get_hardware_fit"
          ? { ...measured, reference: { ...measured.reference, recipeId } }
          : defaultImplementation(command, args),
      );
      cleanup();
      render(<App />);
      await showSetups();
      fireEvent.click(
        await screen.findByRole("button", { name: setupRowName }),
      );
      await screen.findByRole("region", { name: "Memory estimate" });
      expect(
        screen.queryByRole("heading", {
          name: "Measured on this device (optional)",
        }) !== null,
      ).toBe(shown);
    }
  });

  it("keeps estimates in file details rather than compact search cards", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    invokeMock.mockImplementation(async (command, args) =>
      command === "get_hugging_face_model"
        ? {
            apiVersion: "1.0",
            model: huggingFaceModel,
            credentialAvailable: true,
          }
        : defaultInvoke(command, args),
    );
    render(<App />);
    fireEvent.click(
      await screen.findByRole("button", {
        name: /^local-checkpoint\.safetensors/,
      }),
    );
    const localEstimate = await screen.findByRole("region", {
      name: "Memory estimate",
    });
    expect(
      within(localEstimate).getByText(/Estimate for stable-diffusion-1\.5/),
    ).toBeInTheDocument();

    await openSearch();
    fireEvent.change(screen.getByRole("textbox", { name: "Search models" }), {
      target: { value: "sdxl" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Search" }));
    const result = await screen.findByRole("button", {
      name: /^owner\/sdxl-model/,
    });
    expect(within(result).queryByText("Likely fits")).not.toBeInTheDocument();
    fireEvent.click(result);
    const row = (await screen.findByText("model.safetensors")).closest(
      "label",
    )!;
    expect(await within(row).findByText("Likely fits")).toBeVisible();
    const readme = screen.getByText("README.md").closest("label")!;
    expect(within(readme).queryByText("Likely fits")).not.toBeInTheDocument();
    fireEvent.click(
      screen.getByRole("checkbox", {
        name: "Select model.safetensors for download",
      }),
    );
    fireEvent.click(
      screen.getByRole("button", { name: "Check compatibility" }),
    );
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("estimate_model_fit", {
        queries: [
          {
            architecture: "stable-diffusion-xl",
            weightBytes: 4096,
            width: null,
            height: null,
          },
        ],
      }),
    );
  });

  it("labels estimates without blocking and explains when they can't be made", async () => {
    const defaultImplementation = invokeMock.getMockImplementation()!;
    invokeMock.mockImplementation(async (command, args) =>
      command === "get_dependency_plan"
        ? {
            apiVersion: "1.0",
            plan: {
              ...checkpointPlan("downloadable"),
              components: checkpointPlan("downloadable").components.map(
                (component) => ({ ...component, sizeBytes: null }),
              ),
            },
          }
        : defaultImplementation(command, args),
    );
    render(<App />);
    await showSetups();
    fireEvent.click(await screen.findByRole("button", { name: setupRowName }));
    const estimate = await screen.findByRole("region", {
      name: "Memory estimate",
    });
    expect(within(estimate).getByText("Can't estimate")).toBeVisible();
    fireEvent.click(within(estimate).getByText("How this is estimated"));
    expect(
      within(estimate).getByText(/never blocks downloads or images/),
    ).toBeVisible();
    expect(
      screen.getByRole("button", { name: "Download setup files" }),
    ).toBeInTheDocument();
  });

  it("shows measured evidence and memory estimates when available", async () => {
    invokeMock.mockImplementation(async (command) => {
      if (command === "get_core_status") {
        return coreStatus;
      }

      if (command === "get_capabilities") {
        return capabilities;
      }

      if (command === "get_hardware_fit") {
        return {
          ...hardwareFit,
          fit: {
            status: "fits",
            peakMemory: {
              gpuBytes: 1024 ** 3,
              systemBytes: 2 * 1024 ** 3,
              sharedBudgetBytes: null,
            },
            evidence: ["Native M3 Max run series, five samples"],
            limitations: [],
          },
        };
      }

      if (command === "list_catalog_recipes") {
        return catalog;
      }

      throw new Error(`Unexpected command: ${command}`);
    });

    render(<App />);

    await showSetups();
    fireEvent.click(await screen.findByRole("button", { name: setupRowName }));
    await screen.findByText("Measured reference details");
    fireEvent.click(screen.getByText("Measured reference details"));
    expect(screen.getByText("Evidence")).toBeVisible();
    expect(
      screen.getByText("Native M3 Max run series, five samples"),
    ).toBeInTheDocument();
    expect(
      screen.getByText(/Measured peak: GPU 1.0 GiB, system 2.0 GiB/),
    ).toBeInTheDocument();
  });

  it("refreshes a selected Gallery image across navigation before re-running it", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    let modelReady = true;
    let fallbackReady = false;
    let checkBlocked = false;
    let checkDelay: Promise<void> | null = null;
    const fallbackModelId = `file:${"b".repeat(64)}`;
    const settings = {
      width: 512,
      height: 512,
      steps: 20,
      cfgScale: 7,
      sampler: "euler_a",
      scheduler: "normal",
    };
    invokeMock.mockImplementation(async (command, args) => {
      switch (command) {
        case "list_gallery_images":
          return {
            apiVersion: "1.0",
            images: [
              {
                name: "gen-1-1.png",
                width: 512,
                height: 512,
                sizeBytes: 1000,
                modifiedUnixMs: 1,
                metadata: {
                  state: "recorded",
                  metadata: {
                    schema: "dmstudio.generation",
                    version: 1,
                    app: { name: "DM Studio", version: "0.1.0" },
                    createdAtUnixMs: 1,
                    jobId: "gen-1-1",
                    model: {
                      displayName: "Stable Diffusion 1.5",
                      architecture: "stable-diffusion-1.5",
                      components: [
                        { role: "checkpoint", sha256: "a".repeat(64) },
                      ],
                    },
                    settings: {
                      kind: "setup",
                      id: "stable-diffusion-1-5",
                      revision: 2,
                    },
                    prompt: "a red paper kite",
                    negativePrompt: "",
                    ...settings,
                    sampler: "euler_a",
                    scheduler: "discrete",
                    seed: 99,
                    runtime: {
                      name: "stable-diffusion.cpp",
                      version: "e41fbcf455e0fbb45e08bd535b00d6cba865e921",
                      backend: "metal",
                      bridgeSha256: null,
                    },
                  },
                },
              },
            ],
          };
        case "get_gallery_image":
        case "get_gallery_thumbnail":
          return new Uint8Array([137, 80, 78, 71]).buffer;
        case "check_gallery_rerun":
          if (checkDelay) await checkDelay;
          if (checkBlocked) {
            return {
              apiVersion: "1.0",
              name: "gen-1-1.png",
              status: "blocked",
              differences: [
                {
                  code: "model_missing",
                  blocking: true,
                  message: "The image could not be rechecked.",
                },
              ],
              request: null,
            };
          } else if (!modelReady && fallbackReady) {
            return {
              apiVersion: "1.0",
              name: "gen-1-1.png",
              status: "changed",
              differences: [
                {
                  code: "model_replaced",
                  blocking: false,
                  message:
                    "The saved model is unavailable. Re-run will use another checkpoint; the image may be different.",
                },
              ],
              request: {
                modelId: fallbackModelId,
                prompt: "a red paper kite",
                negativePrompt: "",
                settings,
                seed: 99,
              },
            };
          } else if (!modelReady) {
            return {
              apiVersion: "1.0",
              name: "gen-1-1.png",
              status: "blocked",
              differences: [
                {
                  code: "model_missing",
                  blocking: true,
                  message: "The recorded model is no longer ready.",
                },
              ],
              request: null,
            };
          }
          return {
            apiVersion: "1.0",
            name: "gen-1-1.png",
            status: "ready",
            differences: [],
            request: {
              modelId: "setup:stable-diffusion-1-5",
              prompt: "a red paper kite",
              negativePrompt: "",
              settings,
              seed: 99,
            },
          };
        case "get_generation_options": {
          const recordedModel = {
            id: "setup:stable-diffusion-1-5",
            kind: "setup",
            displayName: "Stable Diffusion 1.5",
            architecture: "stable-diffusion-1.5",
            settings: {
              kind: "setup",
              id: "stable-diffusion-1-5",
              revision: 2,
            },
            settingsName: "Stable Diffusion 1.5",
            modelSha256: modelReady ? "a".repeat(64) : null,
            weightBytes: 4265146304,
            readiness: modelReady ? "ready" : "needs_files",
            message: null,
            imageToImageSupport: { supported: false, reason: null },
            options: {
              defaults: settings,
              presets: [{ label: "Square", width: 512, height: 512 }],
              steps: { minimum: 1, maximum: 100 },
              cfgScale: { minimum: 1, maximum: 20 },
              width: { minimum: 256, maximum: 1024 },
              height: { minimum: 256, maximum: 1024 },
              dimensionMultiple: 64,
              samplers: ["euler_a"],
              schedulers: ["normal"],
            },
          };
          return {
            apiVersion: "1.0",
            runtime: { available: true, message: null, recovery: null },
            models: [
              recordedModel,
              ...(fallbackReady
                ? [
                    {
                      ...recordedModel,
                      id: fallbackModelId,
                      kind: "file",
                      displayName: "replacement.safetensors",
                      settings: {
                        kind: "family",
                        id: "stable-diffusion-1-5",
                        revision: 1,
                      },
                      modelSha256: "b".repeat(64),
                      readiness: "ready",
                    },
                  ]
                : []),
            ],
          };
        }
        case "list_generation_jobs":
          return { apiVersion: "1.0", jobs: [] };
        default:
          return defaultInvoke(command, args);
      }
    });
    render(<App />);
    expect(invokeMock).not.toHaveBeenCalledWith("list_gallery_images", {});
    await openSetup();
    fireEvent.click(
      await screen.findByRole("button", { name: /Create with this model/ }),
    );
    expect(await screen.findByLabelText("Model")).toHaveValue(
      "setup:stable-diffusion-1-5",
    );
    fireEvent.click(screen.getByRole("button", { name: "Gallery" }));
    expect(
      screen.getByRole("heading", { name: "Gallery", level: 1 }),
    ).toBeVisible();
    fireEvent.click(
      await screen.findByRole("button", { name: "a red paper kite" }),
    );
    const rerun = screen.getByRole("button", {
      name: "Re-run with these settings",
    });
    await waitFor(() => expect(rerun).toBeEnabled());

    checkBlocked = true;
    const delay = deferred<void>();
    checkDelay = delay.promise;
    fireEvent.click(rerun);
    expect(await screen.findByLabelText("Prompt")).toHaveValue(
      "a red paper kite",
    );
    expect(screen.getByLabelText("Seed")).toHaveValue("99");
    expect(
      screen.getByText("Checking the saved image and available models…"),
    ).toBeVisible();
    expect(screen.getByRole("button", { name: "Generate" })).toBeDisabled();
    await act(async () => {
      delay.resolve();
      await delay.promise;
    });
    checkDelay = null;
    expect(
      await screen.findByText("The image could not be rechecked."),
    ).toBeVisible();
    expect(screen.getByRole("button", { name: "Generate" })).toBeDisabled();
    fireEvent.click(screen.getByRole("button", { name: "Models" }));
    checkBlocked = false;
    fireEvent.click(
      await screen.findByRole("button", { name: /Create with this model/ }),
    );
    expect(screen.getByRole("button", { name: "Generate" })).toBeDisabled();
    expect(
      screen.getByText(/start a New Session before generating/),
    ).toBeVisible();
    fireEvent.click(screen.getByRole("button", { name: "+ New Session" }));
    expect(screen.getByRole("button", { name: "Generate" })).toBeEnabled();
    expect(
      screen.queryByText("The image could not be rechecked."),
    ).not.toBeInTheDocument();
    expect(screen.getByLabelText("Prompt")).toHaveValue("");

    fireEvent.click(screen.getByRole("button", { name: "Models" }));
    modelReady = false;
    fireEvent.click(screen.getByRole("button", { name: "Gallery" }));
    await waitFor(() => expect(rerun).toBeDisabled());
    expect(
      await screen.findByText("The recorded model is no longer ready."),
    ).toBeVisible();

    fireEvent.click(screen.getByRole("button", { name: "Models" }));
    modelReady = true;
    fireEvent.click(screen.getByRole("button", { name: "Gallery" }));
    await waitFor(() => expect(rerun).toBeEnabled());
    fireEvent.click(rerun);

    expect(
      screen.getByRole("heading", { name: "Create", level: 1 }),
    ).toBeVisible();
    expect(screen.getByRole("main")).toHaveFocus();
    await waitFor(() =>
      expect(screen.getByLabelText("Prompt")).toHaveValue("a red paper kite"),
    );
    expect(screen.getByLabelText("Seed")).toHaveValue("99");
    expect(screen.getByLabelText("Random seed")).not.toBeChecked();

    fireEvent.click(screen.getByRole("button", { name: "Models" }));
    modelReady = false;
    fallbackReady = true;
    fireEvent.click(screen.getByRole("button", { name: "Gallery" }));
    const changes = await screen.findByRole("region", {
      name: "What's different now",
    });
    expect(within(changes).getByText(/another checkpoint/)).toBeVisible();
    expect(rerun).toBeEnabled();
    fireEvent.click(rerun);
    await waitFor(() =>
      expect(screen.getByLabelText("Model")).toHaveValue(fallbackModelId),
    );
    const create = screen.getByRole("region", { name: "Create workspace" });
    fireEvent.click(within(create).getByText(/^Notes \(/));
    expect(within(create).getByText(/another checkpoint/)).toBeVisible();
    expect(screen.getByLabelText("Prompt")).toHaveValue("a red paper kite");
    expect(screen.getByLabelText("Seed")).toHaveValue("99");
    expect(invokeMock).not.toHaveBeenCalledWith(
      "enqueue_generation",
      expect.anything(),
    );
  });

  it("supports navigation to workspace settings", async () => {
    render(<App />);

    fireEvent.click(screen.getByRole("button", { name: "Settings" }));

    expect(
      await screen.findByRole("heading", { name: "Settings" }),
    ).toBeInTheDocument();
  });

  it("identifies each page only to assistive technology, without repeated titles or intro copy", async () => {
    render(<App />);
    await screen.findByRole("region", { name: "My models" });

    for (const [label, hiddenCopy] of [
      ["Models", "A good image starts with the right model."],
      ["Create", "A space for your next idea."],
      ["Gallery", "Everything you've made, and how you made it."],
      ["Settings", "Your workspace and what powers it."],
    ] as const) {
      fireEvent.click(screen.getByRole("button", { name: label }));
      const heading = screen.getByRole("heading", { name: label, level: 1 });
      expect(heading).toHaveClass("visually-hidden");
      expect(screen.getAllByRole("heading", { level: 1 })).toHaveLength(1);
      expect(screen.queryByText(hiddenCopy)).not.toBeInTheDocument();
    }
    expect(screen.queryByText("Local image studio")).not.toBeInTheDocument();
  });

  it("shows a centered, draggable window title only with the macOS overlay title bar", () => {
    const { unmount } = render(<App />);
    expect(screen.queryByTestId("window-title-bar")).not.toBeInTheDocument();
    unmount();

    vi.mocked(usesOverlayTitleBar).mockReturnValue(true);
    render(<App />);
    const titleBar = screen.getByTestId("window-title-bar");
    expect(titleBar).toHaveAttribute("data-tauri-drag-region");
    expect(titleBar).toHaveAttribute("aria-hidden", "true");
    expect(titleBar).toHaveTextContent("DM Studio");
    expect(document.querySelector(".app-shell")).toHaveAttribute(
      "data-title-bar",
      "overlay",
    );
  });

  it("organizes Settings into appearance, catalogs, device, and collapsed diagnostics", async () => {
    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: "Settings" }));
    await screen.findByRole("heading", { name: "Device profile" });

    const headings = screen
      .getAllByRole("heading", { level: 2 })
      .map((heading) => heading.textContent);
    expect(headings).toEqual([
      "Appearance",
      "Gallery",
      "Loaded models",
      "AI agent access (MCP)",
      "Connected catalogs",
      "Device profile",
    ]);
    expect(
      screen.getByText("Advanced diagnostics").closest("details"),
    ).not.toHaveAttribute("open");
    expect(
      screen.queryByText("At home on your desktop."),
    ).not.toBeInTheDocument();
    expect(
      screen.queryByText(/not available in this version/),
    ).not.toBeInTheDocument();
  });

  it("enables the opt-in MCP server and rotates its bearer token from Settings", async () => {
    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: "Settings" }));

    const enabled = await screen.findByRole("checkbox", {
      name: "Enable the local MCP server",
    });
    expect(enabled).not.toBeChecked();
    expect(screen.getByLabelText("Server URL")).toHaveValue(
      "http://127.0.0.1:39127/mcp",
    );

    fireEvent.click(enabled);
    await waitFor(() => expect(enabled).toBeChecked());
    expect(
      screen.getByLabelText("Bearer token", { selector: "input" }),
    ).toHaveValue("a".repeat(64));
    expect(screen.getByText("Server running")).toBeInTheDocument();

    fireEvent.click(
      screen.getByRole("button", { name: "Rotate access token" }),
    );
    await waitFor(() =>
      expect(
        screen.getByLabelText("Bearer token", { selector: "input" }),
      ).toHaveValue("b".repeat(64)),
    );
    expect(invokeMock).toHaveBeenCalledWith("set_mcp_server_enabled", {
      enabled: true,
    });
    expect(invokeMock).toHaveBeenCalledWith("rotate_mcp_access_token");
  });

  it("applies the saved appearance at startup and persists a new theme choice", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    invokeMock.mockImplementation(async (command, args) =>
      command === "get_user_settings"
        ? { ...savedSettings, colorScheme: "dark" }
        : defaultInvoke(command, args),
    );
    render(<App />);

    await waitFor(() =>
      expect(document.documentElement.dataset.theme).toBe("dark"),
    );
    fireEvent.click(screen.getByRole("button", { name: "Settings" }));
    const theme = screen.getByRole("radiogroup", { name: "Theme" });
    expect(within(theme).getByRole("radio", { name: "Dark" })).toBeChecked();
    expect(
      within(theme)
        .getAllByRole("radio")
        .map((radio) => radio.getAttribute("value")),
    ).toEqual(["system", "light", "dark"]);

    fireEvent.click(within(theme).getByRole("radio", { name: "Light" }));

    expect(document.documentElement.dataset.theme).toBe("light");
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("set_user_settings", {
        settings: { ...savedSettings, colorScheme: "light" },
      }),
    );
    expect(localStorage.getItem("dmstudio.colorScheme")).toBe("light");
    await waitFor(() =>
      expect(within(theme).getByRole("radio", { name: "Light" })).toBeEnabled(),
    );

    fireEvent.click(within(theme).getByRole("radio", { name: "System" }));
    expect(document.documentElement.dataset.theme).toBe("system");
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("set_user_settings", {
        settings: { ...savedSettings, colorScheme: "system" },
      }),
    );
  });

  it("restores the previous theme and explains when a choice cannot be saved", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "set_user_settings") throw "database is locked";
      return defaultInvoke(command, args);
    });
    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: "Settings" }));
    const theme = screen.getByRole("radiogroup", { name: "Theme" });
    await waitFor(() =>
      expect(document.documentElement.dataset.theme).toBe("system"),
    );

    fireEvent.click(within(theme).getByRole("radio", { name: "Dark" }));

    expect(await screen.findByRole("alert")).toHaveTextContent(
      /appearance could not be saved/i,
    );
    expect(within(theme).getByRole("radio", { name: "System" })).toBeChecked();
    await waitFor(() =>
      expect(document.documentElement.dataset.theme).toBe("system"),
    );
  });

  it("starts with the last applied theme when saved settings are unreadable", async () => {
    localStorage.setItem("dmstudio.colorScheme", "light");
    const defaultInvoke = invokeMock.getMockImplementation()!;
    invokeMock.mockImplementation(async (command, args) =>
      command === "get_user_settings"
        ? { colorScheme: "sepia" }
        : defaultInvoke(command, args),
    );
    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: "Settings" }));

    expect(
      await screen.findByText(/saved appearance could not be read/i),
    ).toBeInTheDocument();
    expect(document.documentElement.dataset.theme).toBe("light");
    expect(screen.getByRole("radio", { name: "Light" })).toBeChecked();
  });

  it("labels the conservative shared budget separately from GPU measurements and exposes exact identity", async () => {
    invokeMock.mockImplementation(async (command) =>
      command === "get_hardware_fit"
        ? {
            ...hardwareFit,
            fit: {
              status: "fits",
              peakMemory: {
                gpuBytes: 0,
                systemBytes: 0,
                sharedBudgetBytes: 7 * 1024 ** 3,
              },
              evidence: [],
              limitations: [
                "Reference memory forecast only: no local model has been selected or verified by this panel.",
              ],
            },
          }
        : command === "get_core_status"
          ? coreStatus
          : command === "list_catalog_recipes"
            ? catalog
            : capabilities,
    );
    render(<App />);
    await showSetups();
    fireEvent.click(await screen.findByRole("button", { name: setupRowName }));
    await screen.findByText("Measured reference details");
    fireEvent.click(screen.getByText("Measured reference details"));
    expect(
      await screen.findByText(/Conservative shared-memory budget: 7.0 GiB/),
    ).toBeVisible();
    expect(screen.queryByText(/Measured peak: GPU/)).not.toBeInTheDocument();
    expect(screen.getByText(/not measured GPU allocation/)).toBeInTheDocument();
    expect(
      screen.getByText(/no local model has been selected/),
    ).toBeInTheDocument();
    fireEvent.click(screen.getByText("Exact reference workload"));
    expect(screen.getByText("a".repeat(64))).toBeInTheDocument();
    expect(
      screen.getByText(/a red paper kite in a blue sky/),
    ).toBeInTheDocument();
  });

  it("rejects malformed workload identities and ambiguous shared-memory IPC budgets", async () => {
    for (const response of [
      {
        ...hardwareFit,
        fit: { ...hardwareFit.fit, status: "fits", peakMemory: null },
      },
      {
        ...hardwareFit,
        reference: {
          ...hardwareFit.reference,
          workload: {
            ...hardwareFit.reference.workload,
            modelSha256: "invalid",
          },
        },
      },
      {
        ...hardwareFit,
        fit: {
          ...hardwareFit.fit,
          peakMemory: { gpuBytes: 1, systemBytes: 1, sharedBudgetBytes: 7 },
        },
      },
    ]) {
      invokeMock.mockResolvedValueOnce(response);
      await expect(getHardwareFit()).rejects.toMatchObject({
        code: "CONTRACT_VERSION_UNSUPPORTED",
      });
    }
  });

  it("shows a recoverable error and retries when the core cannot be reached", async () => {
    invokeMock.mockRejectedValueOnce(new Error("core disconnected"));

    render(<App />);

    expect(await screen.findByRole("alert")).toHaveTextContent(
      /desktop core could not be reached/i,
    );

    fireEvent.click(screen.getByRole("button", { name: "Retry connection" }));

    await waitFor(() => {
      expect(
        invokeMock.mock.calls.filter(([command]) =>
          ["get_core_status", "get_capabilities", "get_hardware_fit"].includes(
            command,
          ),
        ),
      ).toHaveLength(6);
    });
    expect(
      await screen.findByRole("region", { name: "My models" }),
    ).toBeVisible();
  });

  it("rejects incompatible IPC contract versions", async () => {
    invokeMock.mockResolvedValue({
      ...coreStatus,
      apiVersion: "2.0",
    });

    await expect(getCoreStatus()).rejects.toMatchObject({
      code: "CONTRACT_VERSION_UNSUPPORTED",
      recoverable: false,
    });
  });

  it("uses the stable Tauri command names for the frontend contract", async () => {
    await getCoreStatus();
    await getCapabilities();

    expect(invokeMock).toHaveBeenNthCalledWith(1, "get_core_status");
    expect(invokeMock).toHaveBeenNthCalledWith(2, "get_capabilities");
  });

  it("uses the versioned dependency plan and explicit download confirmation contracts", async () => {
    const detection = {
      status: "detected" as const,
      details: {
        architecture: "stable-diffusion-1.5",
        component_role: "diffusion-model",
        format: "safetensors",
        precision: "float16",
        quantization: null,
        confidence: "high",
        evidence: [],
        warnings: [],
      },
    };
    const plan = {
      recipeId: "stable-diffusion-1-5",
      recipeRevision: 1,
      architecture: "stable-diffusion-1.5",
      status: "ready_to_download" as const,
      components: [
        {
          requirementId: "base-model",
          role: "diffusion-model" as const,
          status: "downloadable" as const,
          source: {
            kind: "hugging_face" as const,
            repo_id: "owner/model",
            file: "model.safetensors",
            revision: "0123456789abcdef0123456789abcdef01234567",
            sha256: null,
          },
          sizeBytes: 100,
          localSha256: null,
          explanation: "A declared source can be fetched after confirmation.",
        },
      ],
      unresolved: [],
    };
    invokeMock.mockImplementation(async (command) => {
      if (command === "get_dependency_plan") {
        return { apiVersion: "1.0", plan };
      }
      if (command === "confirm_dependency_download") {
        return {
          apiVersion: "1.0",
          job: {
            id: "a".repeat(64),
            displayName: "Stable Diffusion 1.5",
            kind: "recipe",
            status: "queued",
            receivedBytes: 0,
            totalBytes: 100,
            error: null,
          },
        };
      }
      throw new Error(`Unexpected command: ${command}`);
    });

    const result = await getDependencyPlan("stable-diffusion-1-5", detection);
    await confirmDependencyDownload(
      "stable-diffusion-1-5",
      result.plan,
      detection,
    );

    expect(invokeMock).toHaveBeenNthCalledWith(1, "get_dependency_plan", {
      recipeId: "stable-diffusion-1-5",
      detection,
    });
    expect(invokeMock).toHaveBeenNthCalledWith(
      2,
      "confirm_dependency_download",
      {
        recipeId: "stable-diffusion-1-5",
        detection,
        approvedPlan: plan,
        confirmed: true,
      },
    );
  });

  it("reviews a catalog plan, requires confirmation, and adds a recipe job to My models", async () => {
    let jobs: {
      id: string;
      displayName: string;
      kind: "recipe";
      status: "queued";
      receivedBytes: number;
      totalBytes: number | null;
      error: string | null;
    }[] = [];
    invokeMock.mockImplementation(async (command, args) => {
      switch (command) {
        case "get_core_status":
          return coreStatus;
        case "get_capabilities":
          return capabilities;
        case "get_hardware_fit":
          return hardwareFit;
        case "list_catalog_recipes":
          return catalog;
        case "list_local_imports":
          return localImports;
        case "list_partial_downloads":
          return { apiVersion: "1.0", downloads: [] };
        case "list_download_jobs":
          return { apiVersion: "1.0", jobs: [...jobs] };
        case "get_dependency_plan":
          expect(args).toEqual({
            recipeId: "stable-diffusion-1-5",
            detection: null,
          });
          return {
            apiVersion: "1.0",
            plan: checkpointPlan("downloadable"),
          };
        case "confirm_dependency_download":
          expect(args).toMatchObject({ confirmed: true, detection: null });
          jobs = [
            {
              id: "d".repeat(64),
              displayName: "Stable Diffusion 1.5",
              kind: "recipe",
              status: "queued",
              receivedBytes: 0,
              totalBytes: 4265146304,
              error: null,
            },
          ];
          return { apiVersion: "1.0", job: jobs[0] };
        default:
          throw new Error(`Unexpected command: ${command}`);
      }
    });

    render(<App />);
    await showSetups();
    fireEvent.click(await screen.findByRole("button", { name: setupRowName }));
    expect(await screen.findByText("Needs download")).toBeInTheDocument();
    const required = screen.getByRole("region", { name: "Required files" });
    const openDownload = within(required).getByRole("button", {
      name: "Download setup files",
    });
    expect(openDownload.parentElement).toBe(
      within(required).getByRole("button", { name: "Check again" })
        .parentElement,
    );
    expect(within(required).queryByText(/^License:/)).toBeNull();
    fireEvent.click(openDownload);
    const dialog = await screen.findByRole("dialog", {
      name: "Download Stable Diffusion 1.5?",
    });
    expect(
      within(dialog).getByRole("button", { name: "Cancel" }),
    ).toHaveFocus();
    const downloadButton = within(dialog).getByRole("button", {
      name: "Add to download queue",
    });
    expect(downloadButton).toBeDisabled();
    expect(
      within(dialog).getByText("License: creativeml-openrail-m"),
    ).toBeVisible();
    expect(
      invokeMock.mock.calls.some(
        ([command]) => command === "confirm_dependency_download",
      ),
    ).toBe(false);

    fireEvent.click(
      within(dialog).getByRole("checkbox", { name: /3\.97 GiB/ }),
    );
    fireEvent.click(downloadButton);
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    expect(
      await screen.findByText(
        "Added Stable Diffusion 1.5 to the download queue. Track it in My models.",
      ),
    ).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "My models" }));
    const downloads = await screen.findByRole("region", { name: "Downloads" });
    expect(within(downloads).getByText("Queued")).toBeVisible();
    expect(screen.getByRole("button", { name: "Find a model" })).toBeEnabled();
  });

  it("surfaces queue listener failures without blocking download enqueue", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    invokeMock.mockImplementation(async (command, args) =>
      command === "get_dependency_plan"
        ? { apiVersion: "1.0", plan: checkpointPlan("downloadable") }
        : defaultInvoke(command, args),
    );
    vi.mocked(listen).mockRejectedValueOnce(
      new Error("Cannot subscribe to download queue updates."),
    );
    render(<App />);
    await showSetups();
    fireEvent.click(await screen.findByRole("button", { name: setupRowName }));
    fireEvent.click(
      await screen.findByRole("button", { name: "Download setup files" }),
    );
    fireEvent.click(await screen.findByRole("checkbox"));
    fireEvent.click(
      screen.getByRole("button", { name: "Add to download queue" }),
    );
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Cannot subscribe to download queue updates.",
    );
    expect(
      invokeMock.mock.calls.some(
        ([command]) => command === "confirm_dependency_download",
      ),
    ).toBe(true);
  });

  it("shows explicit download failures such as gated sources", async () => {
    invokeMock.mockImplementation(async (command) => {
      switch (command) {
        case "get_setup_editor":
          return { apiVersion: "1.0", setups: [], templates: [] };
        case "list_partial_downloads":
          return { apiVersion: "1.0", downloads: [] };
        case "list_download_jobs":
          return { apiVersion: "1.0", jobs: [] };
        case "get_core_status":
          return coreStatus;
        case "get_capabilities":
          return capabilities;
        case "get_hardware_fit":
          return hardwareFit;
        case "get_generation_options":
          return {
            apiVersion: "1.0",
            runtime: { available: true, message: null, recovery: null },
            models: [],
            loras: [],
          };
        case "list_catalog_recipes":
          return catalog;
        case "list_local_imports":
          return localImports;
        case "list_model_bookmarks":
          return {
            apiVersion: "1.0",
            bookmarks: [],
            links: [],
            localStates: [],
            hiddenCount: 0,
          };
        case "get_dependency_plan":
          return { apiVersion: "1.0", plan: checkpointPlan("downloadable") };
        case "confirm_dependency_download":
          throw "sd15-checkpoint: Source requires authentication or access approval (HTTP 401)";
        default:
          throw new Error(`Unexpected command: ${command}`);
      }
    });
    render(<App />);
    await showSetups();
    fireEvent.click(await screen.findByRole("button", { name: setupRowName }));
    fireEvent.click(
      await screen.findByRole("button", { name: "Download setup files" }),
    );
    fireEvent.click(await screen.findByRole("checkbox"));
    fireEvent.click(
      screen.getByRole("button", { name: "Add to download queue" }),
    );

    expect(await screen.findByRole("alert")).toHaveTextContent(
      /requires authentication/,
    );
  });
});
