import { describe, expect, it } from "vitest";
import type { LocalImport, RemoteFileCompatibility } from "./core";
import {
  fileState,
  fileStatusLabel,
  isInpaintingOnlyCheck,
  remoteStatusLabel,
} from "./modelLabels";

const check = (
  usability: RemoteFileCompatibility["usability"],
): RemoteFileCompatibility => ({
  filePath: "model.safetensors",
  status: "detected",
  architecture: "stable-diffusion-1.5",
  role: "checkpoint",
  code: null,
  reason: null,
  usability,
});

it("requires a recognized inpainting variant before suppressing download warnings", () => {
  const variant = check({
    status: "variant_not_supported",
    architecture: "stable-diffusion-xl",
    requirementId: "sdxl-text-to-image-unet-input-v1",
  });
  expect(isInpaintingOnlyCheck(variant)).toBe(false);
  expect(isInpaintingOnlyCheck({ ...variant, inpaintingOnly: true })).toBe(
    true,
  );
  expect(isInpaintingOnlyCheck({ ...check(null), inpaintingOnly: true })).toBe(
    false,
  );
  expect(isInpaintingOnlyCheck(undefined)).toBe(false);
});

describe("local adapter labels", () => {
  const adapter: LocalImport = {
    displayName: "style.safetensors",
    architecture: "stable-diffusion-1.5",
    status: "detected",
    sourcePath: "/models/style.safetensors",
    sha256: "a".repeat(64),
    format: "safetensors",
    sizeBytes: 12,
    detectionJson: "{}",
    relativePath: null,
    role: "lora",
    confident: false,
    filePath: "/models/style.safetensors",
    available: true,
    usability: {
      status: "unrecognized",
      code: "adapter",
      reason: "not a checkpoint",
    },
  };

  it("distinguishes adapters and their family hints from missing files", () => {
    expect(fileState(adapter, [])).toBe("adapter");
    expect(fileStatusLabel(adapter, [])).toBe(
      "LoRA adapter · Stable Diffusion 1.5 family suggested",
    );
    expect(fileStatusLabel({ ...adapter, architecture: null }, [])).toBe(
      "LoRA adapter · family unknown",
    );
    expect(fileStatusLabel({ ...adapter, available: false }, [])).toBe(
      "File missing or changed",
    );
  });

  it("labels a dedicated inpainting checkpoint as inpainting-only", () => {
    const checkpoint: LocalImport = {
      ...adapter,
      role: "checkpoint",
      usability: {
        status: "variant_not_supported",
        architecture: "stable-diffusion-1.5",
        requirementId: "sd15-text-to-image-unet-input-v1",
      },
      inpaintingSupport: {
        supported: true,
        inpaintingOnly: true,
        reason: null,
      },
    };
    expect(fileState(checkpoint, [])).toBe("ready");
    expect(fileStatusLabel(checkpoint, [])).toBe(
      "Ready for inpainting only · Stable Diffusion 1.5 inpainting checkpoint",
    );
    expect(
      fileState(
        {
          ...checkpoint,
          inpaintingSupport: {
            ...checkpoint.inpaintingSupport!,
            supported: false,
          },
        },
        [],
      ),
    ).toBe("unusable");
  });
});

describe("remoteStatusLabel", () => {
  it("describes LoRA header results without claiming compatibility", () => {
    expect(
      remoteStatusLabel({ ...check(null), role: "lora" }, false).text,
    ).toMatch(/LoRA.*family.*not guaranteed/i);
    expect(
      remoteStatusLabel(
        {
          ...check(null),
          role: "lora",
          status: "unsupported",
          reason: "No LoRA tensors found.",
        },
        false,
      ).text,
    ).toContain("No LoRA tensors found");
  });

  it("calls a file compatible only when it will be ready to generate after download", () => {
    expect(
      remoteStatusLabel(
        check({
          status: "ready",
          architecture: "stable-diffusion-1.5",
          familyId: "stable-diffusion-1-5",
          familyRevision: 1,
        }),
        false,
      ),
    ).toEqual({
      tone: "ok",
      text: "Compatible · ready to generate after download (Stable Diffusion 1.5 checkpoint)",
    });
    expect(
      remoteStatusLabel(
        check({
          status: "incomplete",
          architecture: "stable-diffusion-1.5",
          role: "unknown",
        }),
        false,
      ),
    ).toEqual({
      tone: "warn",
      text: "Can't generate on its own · Stable Diffusion 1.5 part",
    });
    expect(
      remoteStatusLabel(
        check({
          status: "family_not_supported",
          architecture: "stable-diffusion-xl",
        }),
        false,
      ).text,
    ).toBe(
      "Not supported yet · Stable Diffusion XL generation isn't available.",
    );
    expect(
      remoteStatusLabel(
        check({
          status: "variant_not_supported",
          architecture: "stable-diffusion-1.5",
          requirementId: "sd15-text-to-image-unet-input-v1",
        }),
        false,
      ),
    ).toEqual({
      tone: "warn",
      text: "Not supported · Stable Diffusion 1.5 variant, such as an instruction-editing model.",
    });
    expect(
      remoteStatusLabel(
        {
          ...check({
            status: "variant_not_supported",
            architecture: "stable-diffusion-xl",
            requirementId: "sdxl-text-to-image-unet-input-v1",
          }),
          inpaintingOnly: true,
        },
        false,
      ),
    ).toEqual({
      tone: "ok",
      text: "Compatible · inpainting only after download (Stable Diffusion XL inpainting checkpoint). Use it with a source image and painted mask.",
    });
    expect(
      remoteStatusLabel(
        { ...check(null), status: "unchecked", reason: "offline" },
        false,
      ),
    ).toEqual({ tone: "muted", text: "Compatibility unknown · offline" });
  });
});
