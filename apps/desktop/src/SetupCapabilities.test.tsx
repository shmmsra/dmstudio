import { describe, expect, it } from "vitest";
import { render, screen, within } from "@testing-library/react";
import type { GenerationModel } from "./core";
import { setupCapabilities, SetupCapabilities } from "./SetupCapabilities";
import { supportsLoraArchitecture } from "./modelLabels";

function model(overrides: Partial<GenerationModel> = {}): GenerationModel {
  return {
    id: "setup:stable-diffusion-xl",
    kind: "setup",
    displayName: "Setup",
    architecture: "stable-diffusion-xl",
    settings: { kind: "setup", id: "stable-diffusion-xl", revision: 1 },
    settingsName: "Setup",
    modelSha256: null,
    weightBytes: null,
    readiness: "ready",
    message: null,
    options: null,
    imageToImageSupport: { supported: true, reason: null },
    inpaintingSupport: { supported: false, reason: "Not available." },
    ...overrides,
  };
}

function capability(
  modelValue: GenerationModel,
  id: string,
  recipeId?: string,
) {
  return setupCapabilities(modelValue, recipeId).find((item) => item.id === id);
}

describe("setupCapabilities", () => {
  it("uses the current model support flags for the standard capabilities", () => {
    const result = setupCapabilities(model());
    expect(result.map(({ id, status }) => [id, status])).toEqual([
      ["text-to-image", "available"],
      ["image-to-image", "available"],
      ["reference-editing", "unavailable"],
      ["inpainting", "unavailable"],
      ["lora", "available"],
    ]);
  });

  it("distinguishes reference editing from text-to-image", () => {
    const editModel = model({
      architecture: "qwen-image-2-1",
      referenceImage: true,
      imageToImageSupport: {
        supported: false,
        reason: "Not available.",
      },
    });

    expect(capability(editModel, "text-to-image")?.status).toBe("unavailable");
    expect(capability(editModel, "reference-editing")?.status).toBe(
      "available",
    );
    expect(capability(editModel, "lora")?.status).toBe("unavailable");
  });

  it("marks inpainting-only models as requiring an image and mask", () => {
    const inpaintingModel = model({
      inpaintingOnly: true,
      inpaintingSupport: { supported: true, reason: null },
    });

    expect(capability(inpaintingModel, "text-to-image")?.status).toBe(
      "unavailable",
    );
    expect(capability(inpaintingModel, "text-to-image")?.detail).toContain(
      "painted mask",
    );
    expect(capability(inpaintingModel, "inpainting")?.status).toBe("available");
  });

  it("marks supported capabilities as needing setup when files are missing", () => {
    const incomplete = model({ readiness: "needs_files" });
    expect(capability(incomplete, "text-to-image")?.status).toBe("needs-setup");
    expect(capability(incomplete, "text-to-image")?.detail).toContain(
      "required downloads or imports",
    );
  });

  it("distinguishes an unconfigured LoRA on a saved custom setup", () => {
    const custom = model({ id: "custom:my-setup:1" });
    expect(capability(custom, "lora")?.status).toBe("needs-setup");
    expect(capability(custom, "lora")?.detail).toContain(
      "No adapter is configured",
    );
    expect(
      capability(
        {
          ...custom,
          defaultLoras: [
            { sha256: "a".repeat(64), displayName: "Adapter", weight: 1 },
          ],
        },
        "lora",
      )?.status,
    ).toBe("available");
  });

  it("lists transparent output only for the supported Qwen 2.1 text-to-image setups", () => {
    expect(
      capability(model(), "transparent-output", "qwen-image-2-1")?.status,
    ).toBe("available");
    expect(
      capability(model(), "transparent-output", "qwen-image-2-1-edit"),
    ).toBeUndefined();
  });

  it("renders capabilities and statuses in separate table columns", () => {
    render(
      <SetupCapabilities model={model()} recipeId="stable-diffusion-xl" />,
    );
    expect(screen.getByRole("region", { name: "Capabilities" })).toBeVisible();
    const table = screen.getByRole("table", { name: "Setup capabilities" });
    expect(
      within(table).getByRole("columnheader", { name: "Capability" }),
    ).toBeVisible();
    expect(
      within(table).getByRole("columnheader", { name: "Status" }),
    ).toBeVisible();
    const row = within(table).getByRole("row", {
      name: "Image-to-image Available",
    });
    expect(within(row).getByRole("rowheader")).toHaveTextContent(
      "Image-to-image",
    );
    expect(within(row).getByRole("cell")).toHaveTextContent("Available");
  });
});

describe("supportsLoraArchitecture", () => {
  it.each([
    "stable-diffusion-1.5",
    "stable-diffusion-xl",
    "moss-image",
    "flux.1",
  ])("allows the %s family", (architecture) => {
    expect(supportsLoraArchitecture(architecture)).toBe(true);
  });

  it.each(["krea-2", "qwen-image", "qwen-image-2-1"])(
    "blocks the %s family",
    (architecture) => {
      expect(supportsLoraArchitecture(architecture)).toBe(false);
    },
  );
});
