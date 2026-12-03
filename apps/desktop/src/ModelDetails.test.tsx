import { describe, expect, it } from "vitest";
import { recipeDescription } from "./ModelDetails";
import type { CatalogRecipe } from "./core";

const bundledRecipeIds = [
  "stable-diffusion-1-5",
  "stable-diffusion-xl",
  "flux-1-schnell",
  "moss-image-base",
  "moss-image-sft",
  "krea-2-raw",
  "krea-2-turbo",
  "qwen-image",
  "qwen-image-2-1",
  "qwen-image-2-1-turbo",
  "qwen-image-2-1-edit",
  "qwen-image-2-1-turbo-edit",
  "stable-diffusion-1-5-stickers",
  "stable-diffusion-xl-pixel-art",
  "stable-diffusion-xl-inpainting",
];

function recipe(id: string): CatalogRecipe {
  return {
    id,
    revision: 1,
    displayName: id,
    status: "experimental",
    architecture: id,
    licenseHint: null,
  };
}

describe("recipeDescription", () => {
  it.each(bundledRecipeIds)("includes prompt guidance for %s", (id) => {
    const description = recipeDescription(recipe(id));
    expect(description).toContain("Prompt tip:");
    expect(description).not.toContain(
      "Describe the subject and action, then add its setting",
    );
  });

  it("uses a general prompt tip for an unlisted setup", () => {
    expect(recipeDescription(recipe("custom-setup"))).toContain(
      "Prompt tip: Describe the subject and action",
    );
  });

  it("gives style-specific guidance for MOSS and custom styles", () => {
    for (const id of ["moss-image-base", "moss-image-sft"]) {
      expect(recipeDescription(recipe(id))).toContain("trigger is optional");
    }
    expect(
      recipeDescription(recipe("stable-diffusion-1-5-stickers")),
    ).toContain('"Stickers, Sticker"');
    expect(
      recipeDescription(recipe("stable-diffusion-xl-pixel-art")),
    ).toContain('"pixel art"');
  });

  it.each(["qwen-image-2-1-edit", "qwen-image-2-1-turbo-edit"])(
    "explains reference-edit prompting for %s",
    (id) => {
      expect(recipeDescription(recipe(id))).toContain(
        "what should stay unchanged",
      );
    },
  );

  it("explains masked-region prompting for SDXL inpainting", () => {
    expect(
      recipeDescription(recipe("stable-diffusion-xl-inpainting")),
    ).toContain("inside the mask");
  });
});
