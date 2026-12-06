import { afterEach, describe, expect, it, vi } from "vitest";
import {
  act,
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import type {
  GenerationCapability,
  GenerationModel,
  GenerationOptionsResponse,
} from "./core";
import {
  CachedSetupCapabilities,
  setupCapabilities,
  SetupCapabilities,
} from "./SetupCapabilities";
import { SetupCapabilityCache } from "./setupCapabilityCache";
import { supportsLoraArchitecture } from "./modelLabels";

afterEach(cleanup);

function model(overrides: Partial<GenerationModel> = {}): GenerationModel {
  return {
    id: "setup:stable-diffusion-xl",
    kind: "setup",
    displayName: "Setup",
    architecture: "stable-diffusion-xl",
    settings: { kind: "setup", id: "stable-diffusion-xl", revision: 1 },
    settingsName: "Setup",
    modelSha256: "a".repeat(64),
    weightBytes: null,
    readiness: "ready",
    message: null,
    options: null,
    imageToImageSupport: { supported: true, reason: null },
    inpaintingSupport: { supported: false, reason: "Not available." },
    capabilities: [
      { id: "text-to-image", status: "supported", reason: null },
      { id: "image-to-image", status: "supported", reason: null },
      {
        id: "reference-editing",
        status: "unsupported",
        reason: "Not a reference-edit setup.",
      },
      {
        id: "inpainting",
        status: "unsupported",
        reason: "Not supported for this setup.",
      },
      { id: "lora", status: "supported", reason: "Compatible adapters only." },
    ],
    ...overrides,
  };
}

function response(models = [model()]): GenerationOptionsResponse {
  return {
    apiVersion: "1.0",
    runtime: { available: true, message: null, recovery: null },
    models,
  };
}

describe("setupCapabilities", () => {
  it("maps setup-pinned support and keeps device limits separate", () => {
    const checkpoint = model({
      readiness: "needs_files",
      capabilities: [
        { id: "text-to-image", status: "supported", reason: null },
        {
          id: "inpainting",
          status: "supported",
          reason: "Requires a source image and painted mask.",
          deviceReason: "Requires an Apple silicon Mac with Metal.",
        },
        {
          id: "lora",
          status: "unsupported",
          reason: "Not supported for this model family.",
        },
      ],
    });
    expect(setupCapabilities(checkpoint)).toEqual([
      {
        id: "text-to-image",
        label: "Text-to-image",
        status: "supported",
        detail: undefined,
        deviceDetail: undefined,
      },
      {
        id: "inpainting",
        label: "Inpainting",
        status: "supported",
        detail: "Requires a source image and painted mask.",
        deviceDetail: "Requires an Apple silicon Mac with Metal.",
      },
      {
        id: "lora",
        label: "LoRA",
        status: "unsupported",
        detail: "Not supported for this model family.",
        deviceDetail: undefined,
      },
    ]);
  });

  it("does not claim capabilities when an older response lacks support metadata", () => {
    const rows = setupCapabilities(model({ capabilities: undefined }));
    expect(rows).toHaveLength(5);
    expect(rows.every((row) => row.status === "unknown")).toBe(true);
    expect(rows[0].detail).toContain("Restart or update");
  });

  it("renders a Supported column, before download, with device notes", () => {
    render(
      <SetupCapabilities
        model={model({
          readiness: "needs_files",
          capabilities: [
            { id: "image-to-image", status: "supported", reason: null },
            {
              id: "inpainting",
              status: "supported",
              reason: null,
              deviceReason: "Requires an Apple silicon Mac with Metal.",
            },
            {
              id: "reference-editing",
              status: "unsupported",
              reason: "Not an edit setup.",
            },
          ],
        })}
      />,
    );
    const table = screen.getByRole("table", { name: "Setup capabilities" });
    expect(
      within(table).getByRole("columnheader", { name: "Supported" }),
    ).toBeVisible();
    expect(
      within(table).getByRole("row", { name: /^Image-to-image.*Supported$/ }),
    ).toBeVisible();
    expect(
      within(table).getByText(
        "Not available on this device: Requires an Apple silicon Mac with Metal.",
      ),
    ).toBeVisible();
    expect(
      within(table).getByRole("cell", { name: "Not supported" }),
    ).toBeVisible();
    expect(screen.queryByText(/Needs setup|Not verified/)).toBeNull();
  });
});

describe("cached setup capabilities", () => {
  it("renders a revisited setup synchronously without another request and refreshes after invalidation", async () => {
    const updated = model({
      capabilities: model().capabilities?.map((row): GenerationCapability =>
        row.id === "text-to-image"
          ? { ...row, status: "unsupported", reason: "Setup changed." }
          : row,
      ),
    });
    const load = vi
      .fn()
      .mockResolvedValueOnce(response())
      .mockResolvedValueOnce(response([updated]));
    const cache = new SetupCapabilityCache(load);
    const initial = render(
      <CachedSetupCapabilities modelId={model().id} cache={cache} />,
    );
    await screen.findByRole("row", { name: "Text-to-image Supported" });
    initial.unmount();
    render(<CachedSetupCapabilities modelId={model().id} cache={cache} />);
    expect(
      screen.getByRole("row", { name: "Text-to-image Supported" }),
    ).toBeVisible();
    expect(load).toHaveBeenCalledTimes(1);
    act(() => cache.invalidate());
    expect(
      screen.queryByRole("row", { name: "Text-to-image Supported" }),
    ).not.toBeInTheDocument();
    expect(await screen.findByText("Setup changed.")).toBeVisible();
    expect(load).toHaveBeenCalledTimes(2);
  });

  it("shares a snapshot across bundled and custom setups and does not display a deleted revision", async () => {
    const custom = model({ id: "custom:portrait:1" });
    const load = vi.fn().mockResolvedValue(response([model(), custom]));
    const cache = new SetupCapabilityCache(load);
    const view = render(
      <CachedSetupCapabilities modelId={model().id} cache={cache} />,
    );
    await screen.findByRole("table");
    view.rerender(
      <CachedSetupCapabilities modelId={custom.id} cache={cache} />,
    );
    expect(screen.getByRole("table")).toBeVisible();
    view.rerender(
      <CachedSetupCapabilities modelId="custom:portrait:2" cache={cache} />,
    );
    expect(screen.queryByRole("table")).not.toBeInTheDocument();
    expect(
      screen.getByText("No capability data is available for this setup."),
    ).toBeVisible();
    expect(load).toHaveBeenCalledTimes(1);
  });

  it("shows failed loads and retries instead of displaying cached successes", async () => {
    const load = vi
      .fn()
      .mockRejectedValueOnce(new Error("Cannot inspect model files"))
      .mockResolvedValueOnce(response());
    const cache = new SetupCapabilityCache(load);
    render(<CachedSetupCapabilities modelId={model().id} cache={cache} />);
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Cannot inspect model files",
    );
    fireEvent.click(screen.getByRole("button", { name: "Retry capabilities" }));
    await waitFor(() =>
      expect(screen.queryByRole("alert")).not.toBeInTheDocument(),
    );
    expect(screen.getByRole("table")).toBeVisible();
    expect(load).toHaveBeenCalledTimes(2);
  });
});

describe("supportsLoraArchitecture", () => {
  it.each([
    "stable-diffusion-1.5",
    "stable-diffusion-xl",
    "moss-image",
    "flux.1",
  ])("allows the %s family", (architecture) =>
    expect(supportsLoraArchitecture(architecture)).toBe(true),
  );
  it.each(["krea-2", "qwen-image", "qwen-image-2-1"])(
    "blocks the %s family",
    (architecture) =>
      expect(supportsLoraArchitecture(architecture)).toBe(false),
  );
});
