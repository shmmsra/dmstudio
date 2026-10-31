import { describe, expect, it } from "vitest";
import type { RemoteFileCompatibility } from "./core";
import { remoteStatusLabel } from "./modelLabels";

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

describe("remoteStatusLabel", () => {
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
      text: "Not supported yet · Stable Diffusion 1.5 variant (for example inpainting).",
    });
    expect(
      remoteStatusLabel(
        { ...check(null), status: "unchecked", reason: "offline" },
        false,
      ),
    ).toEqual({ tone: "muted", text: "Compatibility unknown · offline" });
  });
});
