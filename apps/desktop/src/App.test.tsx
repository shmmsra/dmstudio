import {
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
} from "./core";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(),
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
        case "get_core_status":
          return coreStatus;
        case "get_capabilities":
          return capabilities;
        case "get_hardware_fit":
          return hardwareFit;
        case "list_catalog_recipes":
          return catalog;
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
