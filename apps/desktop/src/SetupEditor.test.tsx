import type { ReactNode } from "react";
import {
  cleanup,
  fireEvent,
  render as renderUI,
  screen,
  waitFor,
} from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import SetupEditor from "./SetupEditor";
import ToastProvider from "./Toasts";
import {
  enqueueGeneration,
  getSetupEditor,
  saveCustomSetup,
  type CustomSetup,
  type GenerationOptions,
  type SavedSetup,
  type SetupTemplate,
} from "./core";

vi.mock("./core", () => ({
  enqueueGeneration: vi.fn(),
  getSetupEditor: vi.fn(),
  saveCustomSetup: vi.fn(),
}));

const hash = "a".repeat(64);
const options: GenerationOptions = {
  defaults: {
    width: 512,
    height: 512,
    steps: 20,
    cfgScale: 7,
    sampler: "euler_a",
    scheduler: "normal",
  },
  presets: [],
  dimensionMultiple: 64,
  width: { minimum: 256, maximum: 1024 },
  height: { minimum: 256, maximum: 1024 },
  steps: { minimum: 1, maximum: 100 },
  cfgScale: { minimum: 1, maximum: 20 },
  samplers: ["euler_a"],
  schedulers: ["normal"],
};
const configuration: CustomSetup = {
  name: "Portraits",
  profile: { kind: "family", id: "sd15", revision: 1 },
  files: [{ slot: "checkpoint", sha256: hash }],
  loras: [],
  defaults: options.defaults,
  prompts: [
    {
      name: "Portrait trial",
      prompt: "portrait in daylight",
      negativePrompt: "blur",
    },
  ],
};
const saved: SavedSetup = { id: "local", revision: 1, configuration };
const template: SetupTemplate = {
  modelId: `file:${hash}`,
  displayName: "Local checkpoint",
  inpaintingOnly: false,
  configuration,
  options,
  files: [
    {
      slot: "checkpoint",
      sha256: hash,
      displayName: "model.safetensors",
      available: true,
    },
  ],
  loras: [],
};
const onSaved = vi.fn(async () => {});

afterEach(cleanup);

function render(ui: ReactNode) {
  return renderUI(ui, { wrapper: ToastProvider });
}

function open() {
  return render(
    <SetupEditor
      initialModelId="custom:local:1"
      onClose={vi.fn()}
      onSaved={onSaved}
      onGenerated={vi.fn()}
      onOpenModels={vi.fn()}
    />,
  );
}

beforeEach(() => {
  vi.resetAllMocks();
  vi.mocked(getSetupEditor).mockResolvedValue({
    apiVersion: "1.0",
    setups: [saved],
    templates: [template],
  });
});

describe("reusable setup editor", () => {
  it("explicitly saves descriptive metadata using the sidebar submit button", async () => {
    vi.mocked(saveCustomSetup).mockImplementation(async (draft, existing) => ({
      id: existing?.id ?? "clone",
      revision: existing ? existing.revision + 1 : 1,
      configuration: draft,
    }));
    open();
    fireEvent.change(await screen.findByLabelText("Subtitle"), {
      target: { value: "Natural daylight portraits" },
    });
    fireEvent.change(screen.getByLabelText("Description"), {
      target: {
        value: "A reusable portrait stack with a saved lighting trial.",
      },
    });
    expect(saveCustomSetup).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Save setup" }));
    await waitFor(() =>
      expect(saveCustomSetup).toHaveBeenCalledWith(
        expect.objectContaining({
          subtitle: "Natural daylight portraits",
          description: "A reusable portrait stack with a saved lighting trial.",
        }),
        saved,
      ),
    );
    await waitFor(() => expect(onSaved).toHaveBeenCalled());
    expect(screen.getByRole("button", { name: "Save setup" })).toHaveAttribute(
      "form",
      screen.getByRole("form", { name: "Edit setup" }).id,
    );
    expect(screen.queryByRole("button", { name: "Clone setup" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Delete setup" })).toBeNull();
    expect(screen.queryByRole("button", { name: "New setup" })).toBeNull();
  });

  it("saves an explicit revision without changing the saved identity", async () => {
    vi.mocked(saveCustomSetup).mockImplementation(async (draft, existing) => ({
      id: existing?.id ?? "clone",
      revision: existing ? existing.revision + 1 : 1,
      configuration: draft,
    }));
    open();
    const name = await screen.findByLabelText("Setup name");
    fireEvent.change(name, { target: { value: "Evening portraits" } });
    expect(saveCustomSetup).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Save setup" }));
    await waitFor(() =>
      expect(saveCustomSetup).toHaveBeenCalledWith(
        { ...configuration, name: "Evening portraits" },
        saved,
      ),
    );
    await waitFor(() => expect(onSaved).toHaveBeenCalled());
  });

  it("starts a bundled draft with its purpose metadata and saves a new identity", async () => {
    vi.mocked(getSetupEditor).mockResolvedValue({
      apiVersion: "1.0",
      setups: [],
      templates: [
        {
          ...template,
          modelId: "setup:stable-diffusion-1-5",
          configuration: { ...configuration, subtitle: "", description: "" },
        },
      ],
    });
    vi.mocked(saveCustomSetup).mockImplementation(async (draft) => ({
      id: "new",
      revision: 1,
      configuration: draft,
    }));
    render(
      <SetupEditor
        initialModelId="setup:stable-diffusion-1-5"
        initialSubtitle="General-purpose images at 512 × 512"
        initialDescription="A general-purpose starting point."
        onClose={vi.fn()}
        onSaved={onSaved}
        onGenerated={vi.fn()}
        onOpenModels={vi.fn()}
      />,
    );
    expect(await screen.findByLabelText("Subtitle")).toHaveValue(
      "General-purpose images at 512 × 512",
    );
    expect(screen.getByLabelText("Description")).toHaveValue(
      "A general-purpose starting point.",
    );
    fireEvent.click(screen.getByRole("button", { name: "Save setup" }));
    await waitFor(() =>
      expect(saveCustomSetup).toHaveBeenCalledWith(
        {
          ...configuration,
          subtitle: "General-purpose images at 512 × 512",
          description: "A general-purpose starting point.",
        },
        null,
      ),
    );
  });

  it("keeps missing required files visible but unselectable and blocks quick trials", async () => {
    vi.mocked(getSetupEditor).mockResolvedValue({
      apiVersion: "1.0",
      setups: [saved],
      templates: [
        { ...template, files: [{ ...template.files[0], available: false }] },
      ],
    });
    open();
    expect(
      await screen.findByRole("option", { name: "Missing: model.safetensors" }),
    ).toBeDisabled();
    expect(
      screen.getByText("Checkpoint is missing or changed."),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: "Run Portrait trial" }),
    ).toBeDisabled();
    expect(
      screen.getByRole("button", {
        name: "Review files and downloads in Models",
      }),
    ).toBeEnabled();
  });

  it("runs a saved prompt through the queue and requires saving experimental edits first", async () => {
    vi.mocked(enqueueGeneration).mockRejectedValue(
      new Error("Runtime unavailable"),
    );
    open();
    fireEvent.click(
      await screen.findByRole("button", { name: "Run Portrait trial" }),
    );
    await waitFor(() =>
      expect(enqueueGeneration).toHaveBeenCalledWith({
        modelId: "custom:local:1",
        prompt: "portrait in daylight",
        negativePrompt: "blur",
        settings: configuration.defaults,
        loras: [],
        seed: null,
      }),
    );
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Runtime unavailable",
    );
    fireEvent.change(screen.getByLabelText("Steps"), {
      target: { value: "30" },
    });
    expect(
      screen.getByRole("button", { name: "Run Portrait trial" }),
    ).toBeDisabled();
    expect(saveCustomSetup).not.toHaveBeenCalled();
  });

  it("keeps stale-save failures visible", async () => {
    vi.mocked(saveCustomSetup).mockRejectedValue(
      new Error("This setup changed. Reload it."),
    );
    open();
    fireEvent.change(await screen.findByLabelText("Setup name"), {
      target: { value: "New name" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Save setup" }));
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "This setup changed",
    );
  });
});
