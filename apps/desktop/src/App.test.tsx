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
  type LocalImport,
  type LocalImportsResponse,
} from "./core";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(),
  isTauri: vi.fn(() => false),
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

describe("application shell", () => {
  afterEach(() => {
    cleanup();
    progressListeners.length = 0;
    unlistenMock.mockReset();
  });

  beforeEach(() => {
    invokeMock.mockReset();
    invokeMock.mockImplementation(async (command) => {
      if (command === "get_core_status") {
        return coreStatus;
      }

      if (command === "get_capabilities") {
        return capabilities;
      }

      if (command === "get_hardware_fit") {
        return hardwareFit;
      }

      if (command === "list_catalog_recipes") {
        return catalog;
      }

      if (command === "list_local_imports") {
        return localImports;
      }
      if (command === "list_partial_downloads") {
        return { apiVersion: "1.0", downloads: [] };
      }

      if (command === "search_hugging_face_models") {
        return { apiVersion: "1.0", models: [huggingFaceModel] };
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

      if (command === "download_hugging_face_file") {
        return { apiVersion: "1.0", imported: localImports.imports[0] };
      }

      throw new Error(`Unexpected command: ${command}`);
    });
  });

  it("opens on Models with a single page heading and accessible navigation", () => {
    render(<App />);

    expect(
      screen.getByRole("heading", { name: "Models", level: 1 }),
    ).toBeInTheDocument();
    expect(screen.getAllByRole("heading", { level: 1 })).toHaveLength(1);
    expect(screen.getByText("DM Studio")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Models" })).toHaveAttribute(
      "aria-current",
      "page",
    );
    expect(
      screen.getByRole("link", { name: "Skip to content" }),
    ).toHaveAttribute("href", "#main-content");
  });

  it("shows imported file status and searches Hugging Face without claiming support", async () => {
    render(<App />);

    fireEvent.click(await screen.findByText("Import local models"));
    expect(
      await screen.findByText("Detected stable-diffusion-1.5"),
    ).toBeInTheDocument();
    expect(
      screen.getByText("Could not identify model confidently"),
    ).toBeInTheDocument();
    fireEvent.change(screen.getByRole("textbox", { name: "Search models" }), {
      target: { value: "sdxl" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Search" }));

    expect(await screen.findByText("owner/sdxl-model")).toBeInTheDocument();
    expect(
      screen.getByText("Non-commercial license terms"),
    ).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: /owner\/sdxl-model/ }));
    expect(
      await screen.findByText(
        "Fit: Unknown. Repository metadata is not a hardware measurement.",
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "Access is gated. Sign in with an account approved for this model.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByText("model.safetensors")).toBeInTheDocument();
    expect(
      screen.getByText("Only SafeTensors and GGUF downloads are supported."),
    ).toBeInTheDocument();
    const fileSelectionButtons = screen.getAllByRole("checkbox", {
      name: /Select .* for download/,
    });
    expect(fileSelectionButtons).toHaveLength(2);
    expect(fileSelectionButtons[0]).toBeDisabled();
    expect(fileSelectionButtons[1]).toBeDisabled();
    expect(
      screen.queryByLabelText("Hugging Face access token"),
    ).not.toBeInTheDocument();
    fireEvent.click(
      screen.getByRole("button", { name: "Manage access in Settings" }),
    );
    fireEvent.change(
      screen.getByLabelText(
        "Hugging Face access token for approved gated downloads",
      ),
      { target: { value: "test-secret" } },
    );
    fireEvent.click(
      screen.getByRole("button", { name: "Save token securely" }),
    );
    expect(
      await screen.findByText(
        "Hugging Face access was saved to the device credential store.",
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByLabelText(
        "Hugging Face access token for approved gated downloads",
      ),
    ).toHaveValue("");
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
    expect(
      screen.getByRole("checkbox", { name: "Select README.md for download" }),
    ).toBeDisabled();
    const downloadButton = screen.getByRole("button", {
      name: "Download 1 file",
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
        "Downloaded and inspected local-checkpoint.safetensors. Detected stable-diffusion-1.5.",
      ),
    ).toBeInTheDocument();
    expect(invokeMock).toHaveBeenCalledWith("download_hugging_face_file", {
      repoId: "owner/sdxl-model",
      filePath: "model.safetensors",
      revision: "b".repeat(40),
      sha256: "d".repeat(64),
      confirmed: true,
    });

    fireEvent.click(
      screen.getByRole("button", {
        name: "Review Stable Diffusion 1.5 files",
      }),
    );
    fireEvent.click(
      await screen.findByRole("button", { name: "Review files" }),
    );
    expect(
      await screen.findByText("All required components are stored locally."),
    ).toBeInTheDocument();
    expect(invokeMock).toHaveBeenCalledWith("get_dependency_plan", {
      recipeId: "stable-diffusion-1-5",
      detection: null,
    });
  });

  it("opens the selected platform page in the system browser", async () => {
    render(<App />);
    fireEvent.click(await screen.findByRole("button", { name: "Search" }));
    fireEvent.click(
      await screen.findByRole("button", { name: /owner\/sdxl-model/ }),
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

  it("prioritizes unified search and keeps local import behind a disclosure", async () => {
    render(<App />);
    const search = await screen.findByRole("textbox", {
      name: "Search models",
    });
    expect(search).toHaveAttribute("autocomplete", "off");
    expect(search).toHaveAttribute("autocorrect", "off");
    expect(search).toHaveAttribute("autocapitalize", "off");
    expect(search).toHaveAttribute("spellcheck", "false");
    expect(screen.getByText("Connected source: Hugging Face")).toBeVisible();
    const importAction = screen.getByText("Import local models");
    expect(importAction.closest("details")).not.toHaveAttribute("open");
    fireEvent.click(importAction);
    expect(importAction.closest("details")).toHaveAttribute("open");
    expect(
      await screen.findByText("Detected stable-diffusion-1.5"),
    ).toBeVisible();
  });

  it("shows persisted downloads outside import controls and prevents selecting downloaded bytes", async () => {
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
    const library = await screen.findByRole("region", {
      name: "Downloaded & imported files",
    });
    expect(await within(library).findByText("model.safetensors")).toBeVisible();
    expect(within(library).getByText(downloaded.filePath)).toBeVisible();
    fireEvent.click(within(library).getByRole("button", { name: /Show in/ }));
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("reveal_local_model_file", {
        sourcePath: downloaded.sourcePath,
      }),
    );
    first.unmount();
    render(<App />);
    fireEvent.click(await screen.findByRole("button", { name: "Search" }));
    fireEvent.click(
      await screen.findByRole("button", { name: /owner\/sdxl-model/ }),
    );
    expect(
      await screen.findByRole("checkbox", {
        name: "Select model.safetensors for download",
      }),
    ).toBeDisabled();
    expect(screen.getByText("Downloaded")).toBeVisible();
    expect(
      screen.getByRole("link", { name: "View local files and locations" }),
    ).toHaveAttribute("href", "#local-library-title");
  });

  it("marks completed downloads immediately and offers missing files for download again", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    let available = false;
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
      if (command === "get_hugging_face_model")
        return {
          apiVersion: "1.0",
          model: { ...huggingFaceModel, gated: false },
          credentialAvailable: false,
        };
      if (command === "download_hugging_face_file") {
        available = true;
        return {
          apiVersion: "1.0",
          imported: { ...downloaded, available },
        };
      }
      if (command === "reveal_local_model_file")
        throw new Error("Cannot open the system file manager.");
      return defaultInvoke(command, args);
    });
    render(<App />);
    expect(
      await screen.findByText("File missing or size changed"),
    ).toBeVisible();
    fireEvent.click(await screen.findByRole("button", { name: "Search" }));
    fireEvent.click(
      await screen.findByRole("button", { name: /owner\/sdxl-model/ }),
    );
    const file = await screen.findByRole("checkbox", {
      name: "Select model.safetensors for download",
    });
    expect(file).toBeEnabled();
    fireEvent.click(file);
    fireEvent.click(
      screen.getByRole("checkbox", { name: /I reviewed the license/ }),
    );
    fireEvent.click(screen.getByRole("button", { name: "Download 1 file" }));
    await waitFor(() => expect(file).toBeDisabled());
    expect(await screen.findByText("Downloaded")).toBeVisible();
    fireEvent.click(screen.getByRole("button", { name: /Show in/ }));
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Cannot open the system file manager.",
    );
    available = false;
    fireEvent.click(screen.getByRole("button", { name: "Refresh files" }));
    await waitFor(() => expect(file).toBeEnabled());
    expect(screen.queryByText("Downloaded")).not.toBeInTheDocument();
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
    expect(screen.getByText("Partial / interrupted")).toBeVisible();
    first.unmount();
    render(<App />);
    fireEvent.click(
      await screen.findByRole("button", { name: "Delete partial download" }),
    );
    expect(
      screen.getByRole("region", { name: "Confirm file removal" }),
    ).toHaveTextContent("1.0 MiB");
    expect(
      invokeMock.mock.calls.some(
        ([command]) => command === "remove_partial_download",
      ),
    ).toBe(false);
    fireEvent.click(screen.getByRole("button", { name: "Keep file" }));
    expect(
      screen.queryByRole("region", { name: "Confirm file removal" }),
    ).not.toBeInTheDocument();
    fireEvent.click(
      screen.getByRole("button", { name: "Delete partial download" }),
    );
    fireEvent.click(screen.getByRole("button", { name: "Confirm deletion" }));
    await waitFor(() =>
      expect(screen.queryByText("partial.safetensors")).not.toBeInTheDocument(),
    );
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
      await screen.findByRole("button", { name: "Delete downloaded file" }),
    );
    expect(await screen.findByText("test-recipe@1")).toBeVisible();
    expect(
      screen.getByText("Affected library entries: Shared model"),
    ).toBeVisible();
    const approved = review();
    fireEvent.click(screen.getByRole("button", { name: "Confirm deletion" }));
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
    fireEvent.click(screen.getByRole("button", { name: "Remove from list" }));
    expect(
      await screen.findByText(/The original file will not be deleted/),
    ).toBeVisible();
    fireEvent.click(screen.getByRole("button", { name: "Confirm removal" }));
    await waitFor(() =>
      expect(screen.queryByText("unknown.safetensors")).not.toBeInTheDocument(),
    );
  });

  it("shows active downloads and surfaces cancellation or deletion failures without hiding files", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "list_partial_downloads")
        return {
          apiVersion: "1.0",
          downloads: [
            {
              id: "b".repeat(64),
              displayName: "active.gguf",
              filePath: "/store/active.part",
              receivedBytes: 1024,
              totalBytes: null,
              state: "downloading",
              warning: null,
            },
          ],
        };
      if (command === "remove_partial_download")
        throw new Error("Cannot stop this transfer.");
      return defaultInvoke(command, args);
    });
    render(<App />);
    expect(await screen.findByText("active.gguf")).toBeVisible();
    fireEvent.click(screen.getByRole("button", { name: "Cancel and delete" }));
    fireEvent.click(screen.getByRole("button", { name: "Confirm deletion" }));
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Cannot stop this transfer.",
    );
    expect(screen.getByText("active.gguf")).toBeVisible();
  });

  it("downloads selected files sequentially and retries only failed and unattempted files", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    const files = ["model.safetensors", "second.gguf", "third.safetensors"].map(
      (path, index) => ({
        path,
        sizeBytes: 1024 ** 2,
        sha256: String(index + 1).repeat(64),
      }),
    );
    const calls: string[] = [];
    const completedImports: LocalImport[] = [];
    let failSecond = true;
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "list_local_imports")
        return { apiVersion: "1.0", imports: [...completedImports] };
      if (command === "get_hugging_face_model") {
        return {
          apiVersion: "1.0",
          model: { ...huggingFaceModel, gated: false, files },
          credentialAvailable: false,
        };
      }
      if (command === "download_hugging_face_file") {
        if (!args || !("filePath" in args) || typeof args.filePath !== "string")
          throw new Error("Missing file path");
        calls.push(args.filePath);
        if (args.filePath === "second.gguf" && failSecond) {
          failSecond = false;
          throw new Error("Download interrupted.");
        }
        const imported: LocalImport = {
          ...localImports.imports[0],
          status: "detected",
          displayName: args.filePath,
          sourcePath: "/models/" + args.filePath,
          filePath: "/models/" + args.filePath,
          sha256: files.find((file) => file.path === args.filePath)!.sha256,
          relativePath: "sha256/" + args.filePath,
        };
        completedImports.push(imported);
        return { apiVersion: "1.0", imported };
      }
      return defaultInvoke(command, args);
    });
    render(<App />);
    fireEvent.click(await screen.findByRole("button", { name: "Search" }));
    fireEvent.click(
      await screen.findByRole("button", { name: /owner\/sdxl-model/ }),
    );
    for (const file of files) {
      fireEvent.click(
        await screen.findByRole("checkbox", {
          name: `Select ${file.path} for download`,
        }),
      );
    }
    expect(screen.getByText("3 files selected · 3.0 MiB")).toBeVisible();
    const download = screen.getByRole("button", { name: "Download 3 files" });
    expect(download).toBeDisabled();
    fireEvent.click(
      screen.getByRole("checkbox", { name: /I reviewed the license/ }),
    );
    fireEvent.click(download);
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "second.gguf: Download interrupted.",
    );
    expect(calls).toEqual(["model.safetensors", "second.gguf"]);
    expect(
      screen.getByRole("checkbox", {
        name: "Select model.safetensors for download",
      }),
    ).not.toBeChecked();
    expect(
      screen.getByRole("checkbox", {
        name: "Select model.safetensors for download",
      }),
    ).toBeDisabled();
    expect(
      screen.getByRole("checkbox", { name: "Select second.gguf for download" }),
    ).toBeChecked();
    expect(
      screen.getByRole("checkbox", {
        name: "Select third.safetensors for download",
      }),
    ).toBeChecked();
    expect(
      screen.getByRole("button", { name: "Download 2 files" }),
    ).toBeDisabled();
    fireEvent.click(
      screen.getByRole("checkbox", { name: /I reviewed the license/ }),
    );
    fireEvent.click(screen.getByRole("button", { name: "Download 2 files" }));
    await screen.findByText(
      "Downloaded and inspected third.safetensors. Detected stable-diffusion-1.5.",
    );
    expect(calls).toEqual([
      "model.safetensors",
      "second.gguf",
      "second.gguf",
      "third.safetensors",
    ]);
    expect(
      screen.queryByRole("button", { name: /Download \d files?/ }),
    ).not.toBeInTheDocument();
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
    fireEvent.click(
      screen.getByRole("button", { name: "Save token securely" }),
    );
    expect(await screen.findByText("Token saved on this device")).toBeVisible();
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
    expect(screen.getByText("Token saved on this device")).toBeVisible();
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

  it("keeps selected model details beside the results with an explicit return action", async () => {
    render(<App />);
    fireEvent.change(
      await screen.findByRole("textbox", { name: "Search models" }),
      {
        target: { value: "sdxl" },
      },
    );
    fireEvent.click(screen.getByRole("button", { name: "Search" }));
    const result = await screen.findByRole("button", {
      name: /owner\/sdxl-model/,
    });
    fireEvent.click(result);
    const details = screen.getByRole("region", { name: "Model details" });
    await within(details).findByText("model.safetensors");
    expect(within(details).getAllByRole("listitem")[0]).toHaveTextContent(
      "model.safetensors",
    );
    const results = screen.getByRole("region", { name: "Search results" });
    expect(results.parentElement).toBe(details.parentElement);
    expect(result).toHaveAttribute("aria-pressed", "true");
    expect(
      within(results).queryByText("model.safetensors"),
    ).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Back to results" }));
    expect(
      within(details).queryByText("model.safetensors"),
    ).not.toBeInTheDocument();
    expect(result).toHaveAttribute("aria-pressed", "false");
    expect(result).toHaveFocus();
  });

  it("does not reopen details when a request finishes after returning to results", async () => {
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
    fireEvent.click(await screen.findByRole("button", { name: "Search" }));
    fireEvent.click(
      await screen.findByRole("button", { name: /owner\/sdxl-model/ }),
    );
    expect(screen.getByText("Loading model details…")).toBeVisible();
    fireEvent.click(screen.getByRole("button", { name: "Back to results" }));
    await act(async () => {
      resolveDetails({
        apiVersion: "1.0",
        model: huggingFaceModel,
        credentialAvailable: false,
      });
    });
    expect(
      screen.getByRole("heading", { name: "Choose a model" }),
    ).toBeVisible();
    expect(screen.queryByText("model.safetensors")).not.toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: /owner\/sdxl-model/ }),
    ).toHaveAttribute("aria-pressed", "false");
  });

  it("shows library loading errors outside the closed import disclosure", async () => {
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
    expect(
      screen.getByText("Import local models").closest("details"),
    ).not.toHaveAttribute("open");
  });

  it("explains download review without exposing roadmap tickets", async () => {
    render(<App />);

    expect(
      await screen.findByRole("heading", {
        name: "Available models",
      }),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        /Choose a model to review its files before downloading/i,
      ),
    ).toBeInTheDocument();
    fireEvent.click(
      await screen.findByRole("button", { name: "View Stable Diffusion 1.5" }),
    );
    expect(await screen.findAllByText(/creativeml-openrail-m/)).toHaveLength(2);
    expect(screen.queryByText(/DMS-013/)).not.toBeInTheDocument();
  });

  it("uses an explicit model detail view with a return path to the model list", async () => {
    render(<App />);

    await screen.findByRole("button", { name: "View Stable Diffusion 1.5" });
    expect(
      screen.queryByRole("button", { name: "Review files" }),
    ).not.toBeInTheDocument();

    fireEvent.click(
      screen.getByRole("button", { name: "View Stable Diffusion 1.5" }),
    );
    expect(
      await screen.findByRole("heading", {
        name: "Stable Diffusion 1.5",
        level: 2,
      }),
    ).toBeVisible();
    fireEvent.click(screen.getByRole("button", { name: "Back to models" }));
    expect(
      screen.getByRole("button", { name: "View Stable Diffusion 1.5" }),
    ).toBeVisible();
  });

  it("lets file review collapse independently from refreshing the dependency plan", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    invokeMock.mockImplementation(async (command, args) =>
      command === "get_dependency_plan"
        ? { apiVersion: "1.0", plan: checkpointPlan("downloadable") }
        : defaultInvoke(command, args),
    );
    render(<App />);
    fireEvent.click(
      await screen.findByRole("button", { name: "View Stable Diffusion 1.5" }),
    );
    fireEvent.click(screen.getByRole("button", { name: "Review files" }));
    expect(await screen.findByText(/Needs download/)).toBeInTheDocument();

    fireEvent.click(
      screen.getByRole("button", { name: "Hide required files" }),
    );
    expect(screen.queryByText(/Needs download/)).not.toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: "Show required files" }),
    ).toBeVisible();

    fireEvent.click(screen.getByRole("button", { name: "Review again" }));
    expect(await screen.findByText(/Needs download/)).toBeInTheDocument();
    expect(
      invokeMock.mock.calls.filter(
        ([command]) => command === "get_dependency_plan",
      ),
    ).toHaveLength(2);
  });

  it("requests versioned core health and capabilities", async () => {
    render(<App />);

    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("get_core_status");
      expect(invokeMock).toHaveBeenCalledWith("get_capabilities");
      expect(invokeMock).toHaveBeenCalledWith("get_hardware_fit", {
        query: null,
      });
    });

    fireEvent.click(await screen.findByText("Generation setup details"));
    expect(
      screen.getByText(
        /local inference worker is not installed or configured/i,
      ),
    ).toBeVisible();
    expect(
      screen.getByText(/configure the local worker and native bridge/i),
    ).toBeVisible();
  });

  it("keeps raw capabilities in Settings behind an explicit disclosure", async () => {
    render(<App />);
    await screen.findByRole("heading", { name: "Available models" });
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

  it("keeps Create honest even when the generation worker is configured", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    invokeMock.mockImplementation(async (command, args) =>
      command === "get_core_status"
        ? {
            ...coreStatus,
            worker: { state: "available", message: null, recovery: null },
          }
        : defaultInvoke(command, args),
    );
    render(<App />);
    await screen.findByRole("heading", { name: "Available models" });
    fireEvent.click(screen.getByRole("button", { name: "Create" }));
    expect(
      screen.getByRole("heading", { name: "Create", level: 1 }),
    ).toBeVisible();
    expect(
      screen.getByText(/Image creation isn't available in this version yet/),
    ).toBeVisible();
    expect(screen.queryByRole("textbox")).not.toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: /generate/i }),
    ).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Explore models" }));
    expect(
      screen.getByRole("heading", { name: "Models", level: 1 }),
    ).toBeVisible();
    expect(screen.getByRole("main")).toHaveFocus();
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
    expect(await screen.findByText("Loading models…")).toBeVisible();
    finishCatalog({ apiVersion: "1.0", recipes: [] });
    expect(
      await screen.findByText("No bundled models are available."),
    ).toBeVisible();
    expect(
      screen.getByText(
        "There are no bundled recipes to review. You can still import a local model or search connected catalogs above.",
      ),
    ).toBeVisible();
    cleanup();

    invokeMock.mockImplementation(async (command, args) =>
      command === "list_catalog_recipes"
        ? Promise.reject(new Error("Catalog is unavailable."))
        : defaultInvoke(command, args),
    );
    render(<App />);
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Catalog is unavailable.",
    );
    invokeMock.mockImplementation(defaultInvoke);
    fireEvent.click(screen.getByRole("button", { name: "Retry model list" }));
    expect(
      await screen.findByRole("heading", { name: "Stable Diffusion 1.5" }),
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

  it("shows reference fit in model detail only when the recipe matches", async () => {
    render(<App />);

    fireEvent.click(
      await screen.findByRole("button", { name: "View Stable Diffusion 1.5" }),
    );
    expect(
      screen.getByRole("heading", {
        name: "Reference fit for Stable Diffusion 1.5",
      }),
    ).toBeVisible();
    expect(screen.getByText(/Reference workload: 512 × 512/)).toBeVisible();
    fireEvent.click(screen.getByText("Reference fit details"));
    expect(
      screen.getByText(
        /no exact measured profile exists for this hardware, recipe, quantization, and resolution/i,
      ),
    ).toBeVisible();
    fireEvent.click(screen.getByRole("button", { name: "Settings" }));
    expect(
      screen.queryByRole("heading", {
        name: "Reference fit for Stable Diffusion 1.5",
      }),
    ).not.toBeInTheDocument();

    const defaultImplementation = invokeMock.getMockImplementation()!;
    invokeMock.mockImplementation(async (command, args) =>
      command === "get_hardware_fit"
        ? {
            ...hardwareFit,
            reference: { ...hardwareFit.reference, recipeId: "another-model" },
          }
        : defaultImplementation(command, args),
    );
    cleanup();
    render(<App />);
    fireEvent.click(
      await screen.findByRole("button", { name: "View Stable Diffusion 1.5" }),
    );
    expect(
      screen.queryByRole("heading", {
        name: "Reference fit for Stable Diffusion 1.5",
      }),
    ).not.toBeInTheDocument();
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

    fireEvent.click(
      await screen.findByRole("button", { name: "View Stable Diffusion 1.5" }),
    );
    await screen.findByText("Reference fit details");
    fireEvent.click(screen.getByText("Reference fit details"));
    expect(screen.getByText("Evidence")).toBeVisible();
    expect(
      screen.getByText("Native M3 Max run series, five samples"),
    ).toBeInTheDocument();
    expect(
      screen.getByText(/Measured peak: GPU 1.0 GiB, system 2.0 GiB/),
    ).toBeInTheDocument();
  });

  it("supports navigation to workspace settings", async () => {
    render(<App />);

    fireEvent.click(screen.getByRole("button", { name: "Settings" }));

    expect(
      await screen.findByRole("heading", { name: "Settings" }),
    ).toBeInTheDocument();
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
    fireEvent.click(
      await screen.findByRole("button", { name: "View Stable Diffusion 1.5" }),
    );
    await screen.findByText("Reference fit details");
    fireEvent.click(screen.getByText("Reference fit details"));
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
      await screen.findByText(
        /local inference worker is not installed or configured/i,
      ),
    ).toBeInTheDocument();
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
        return { apiVersion: "1.0", downloaded: [] };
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

  it("reviews a catalog plan, requires confirmation, shows progress, and then reports it cached", async () => {
    let downloaded = false;
    let finishDownload: (value: unknown) => void = () => undefined;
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
        case "get_dependency_plan":
          expect(args).toEqual({
            recipeId: "stable-diffusion-1-5",
            detection: null,
          });
          return {
            apiVersion: "1.0",
            plan: checkpointPlan(downloaded ? "cached" : "downloadable"),
          };
        case "confirm_dependency_download":
          expect(args).toMatchObject({ confirmed: true, detection: null });
          return new Promise((resolve) => {
            finishDownload = resolve;
          });
        default:
          throw new Error(`Unexpected command: ${command}`);
      }
    });

    render(<App />);
    fireEvent.click(
      await screen.findByRole("button", { name: "View Stable Diffusion 1.5" }),
    );
    fireEvent.click(
      await screen.findByRole("button", { name: "Review files" }),
    );
    expect(await screen.findByText(/Needs download/)).toBeInTheDocument();
    const downloadButton = screen.getByRole("button", { name: "Download" });
    expect(downloadButton).toBeDisabled();
    expect(
      invokeMock.mock.calls.some(
        ([command]) => command === "confirm_dependency_download",
      ),
    ).toBe(false);

    fireEvent.click(screen.getByRole("checkbox", { name: /3\.97 GiB/ }));
    fireEvent.click(downloadButton);
    await waitFor(() => expect(progressListeners).toHaveLength(1));
    fireEvent.click(screen.getByRole("button", { name: "Settings" }));
    fireEvent.click(screen.getByRole("button", { name: "Models" }));
    expect(screen.getByRole("button", { name: "Downloading…" })).toBeDisabled();
    fireEvent.click(screen.getByRole("button", { name: "Back to models" }));
    fireEvent.click(
      screen.getByRole("button", { name: "View Stable Diffusion 1.5" }),
    );
    expect(screen.getByRole("button", { name: "Downloading…" })).toBeDisabled();
    expect(progressListeners).toHaveLength(1);
    expect(unlistenMock).not.toHaveBeenCalled();
    progressListeners[0]({
      payload: {
        requirementId: "sd15-checkpoint",
        phase: "downloading",
        receivedBytes: 2132573152,
        totalBytes: 4265146304,
      },
    });
    expect(await screen.findByText("1.99 GiB of 3.97 GiB")).toBeInTheDocument();

    progressListeners[0]({
      payload: {
        requirementId: "sd15-checkpoint",
        phase: "verifying",
        receivedBytes: 2132573152,
        totalBytes: 4265146304,
      },
    });
    expect(
      await screen.findByRole("button", { name: "Verifying…" }),
    ).toBeDisabled();
    expect(
      screen.getByRole("progressbar", { name: "Verification progress" }),
    ).toHaveAttribute("value", "50");
    expect(
      screen.getByText(/Download complete. Checking SHA-256/),
    ).toBeInTheDocument();

    progressListeners[0]({
      payload: {
        requirementId: "sd15-checkpoint",
        phase: "saving",
        receivedBytes: 4265146304,
        totalBytes: 4265146304,
      },
    });
    expect(
      await screen.findByRole("button", { name: "Saving…" }),
    ).toBeDisabled();
    expect(
      screen.queryByText("Downloaded and verified 1 component."),
    ).not.toBeInTheDocument();

    downloaded = true;
    finishDownload({
      apiVersion: "1.0",
      downloaded: [
        {
          sha256:
            "6ce0161689b3853acaa03779ec93eafe75a02f4ced659bee03f50797806fa2fa",
          sizeBytes: 4265146304,
          path: "/store/component",
        },
      ],
    });
    expect(
      await screen.findByText("Downloaded and verified 1 component."),
    ).toBeInTheDocument();
    expect(
      await screen.findByText("All required components are stored locally."),
    ).toBeInTheDocument();
    expect(screen.getByText(/Stored locally/)).toBeInTheDocument();
    expect(unlistenMock).toHaveBeenCalled();
  });

  it("reports listener setup failures and allows retry without starting a download", async () => {
    const defaultInvoke = invokeMock.getMockImplementation()!;
    invokeMock.mockImplementation(async (command, args) =>
      command === "get_dependency_plan"
        ? { apiVersion: "1.0", plan: checkpointPlan("downloadable") }
        : defaultInvoke(command, args),
    );
    vi.mocked(listen).mockRejectedValueOnce(
      new Error("Cannot subscribe to download progress."),
    );
    render(<App />);
    fireEvent.click(
      await screen.findByRole("button", { name: "View Stable Diffusion 1.5" }),
    );
    fireEvent.click(
      await screen.findByRole("button", { name: "Review files" }),
    );
    fireEvent.click(await screen.findByRole("checkbox"));
    fireEvent.click(screen.getByRole("button", { name: "Download" }));
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Cannot subscribe",
    );
    expect(screen.getByRole("button", { name: "Download" })).toBeDisabled();
    fireEvent.click(screen.getByRole("checkbox"));
    expect(screen.getByRole("button", { name: "Download" })).toBeEnabled();
    expect(
      invokeMock.mock.calls.some(
        ([command]) => command === "confirm_dependency_download",
      ),
    ).toBe(false);
  });

  it("shows explicit download failures such as gated sources", async () => {
    invokeMock.mockImplementation(async (command) => {
      switch (command) {
        case "list_partial_downloads":
          return { apiVersion: "1.0", downloads: [] };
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
        case "get_dependency_plan":
          return { apiVersion: "1.0", plan: checkpointPlan("downloadable") };
        case "confirm_dependency_download":
          throw "sd15-checkpoint: Source requires authentication or access approval (HTTP 401)";
        default:
          throw new Error(`Unexpected command: ${command}`);
      }
    });
    render(<App />);
    fireEvent.click(
      await screen.findByRole("button", { name: "View Stable Diffusion 1.5" }),
    );
    fireEvent.click(
      await screen.findByRole("button", { name: "Review files" }),
    );
    fireEvent.click(await screen.findByRole("checkbox"));
    fireEvent.click(screen.getByRole("button", { name: "Download" }));

    expect(await screen.findByRole("alert")).toHaveTextContent(
      /requires authentication/,
    );
  });
});
