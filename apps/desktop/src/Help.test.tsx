import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, it } from "vitest";
import Help from "./Help";

afterEach(cleanup);

it("explains capability prerequisites, checksum checks and lazy cache refreshes offline", () => {
  render(<Help initialTopic="Setup capabilities" />);
  const explanation = screen.getByRole("region", {
    name: "Concept explanation",
  });
  expect(explanation).toHaveTextContent("before downloading");
  expect(explanation).toHaveTextContent("never changes them");
  expect(explanation).toHaveTextContent("Not available on this device");
  expect(explanation).toHaveTextContent("SDXL Inpainting 0.1");
  expect(explanation).toHaveTextContent("Apple silicon Mac with Metal");
  expect(explanation).toHaveTextContent("in memory");
  expect(explanation).toHaveTextContent("expected sizes");
  expect(explanation).toHaveTextContent("when you open a setup detail");
  expect(explanation).toHaveTextContent(
    "Returning focus to the app alone does not",
  );
  expect(explanation).toHaveTextContent("checksums before loading files");
  expect(explanation).toHaveTextContent("Retry capabilities");
});

it("explains why unavailable setup prompts and Create actions stay disabled", () => {
  render(<Help initialTopic="Setup sample prompts" />);
  const explanation = screen.getByRole("region", {
    name: "Concept explanation",
  });
  expect(explanation).toHaveTextContent("available on this device");
  expect(explanation).toHaveTextContent("remain visible but disabled");
  expect(explanation).toHaveTextContent("does not open Create");
});

it("explains catalog download review dialogs offline", () => {
  render(<Help initialTopic="Compatibility, licenses, and access" />);
  const explanation = screen.getByRole("region", {
    name: "Concept explanation",
  });
  expect(explanation).toHaveTextContent(
    "Download selected files beside Check compatibility",
  );
  expect(explanation).toHaveTextContent("license or creator permissions");
  expect(explanation).toHaveTextContent("Cancel queues nothing");
});

it("explains toast lifetime, cross-tab visibility and persistent inline errors offline", () => {
  render(<Help initialTopic="Notifications" />);
  const explanation = screen.getByRole("region", {
    name: "Concept explanation",
  });
  expect(explanation).toHaveTextContent("bottom-center toast");
  expect(explanation).toHaveTextContent("switch tabs");
  expect(explanation).toHaveTextContent("six seconds of unpaused time");
  expect(explanation).toHaveTextContent("Close button");
  expect(explanation).toHaveTextContent("Blocking errors");
  expect(explanation).toHaveTextContent("stay inline");
});

it("explains explicit setup saves, exact-stack compatibility and immutable history offline", () => {
  render(<Help initialTopic="Reusable generation setups" />);
  const explanation = screen.getByRole("region", {
    name: "Concept explanation",
  });
  expect(explanation).toHaveTextContent("Manage setups");
  expect(explanation).toHaveTextContent("In Models, open the Setups tab");
  expect(explanation).toHaveTextContent("Sort by orders files");
  expect(explanation).toHaveTextContent("Optional subtitle and description");
  expect(explanation).toHaveTextContent("does not host the setup editor");
  expect(explanation).toHaveTextContent("matching family names");
  expect(explanation).toHaveTextContent("Changes in Create are temporary");
  expect(explanation).toHaveTextContent("normal generation queue");
  expect(explanation).toHaveTextContent("cannot mutate an already queued job");
  expect(explanation).toHaveTextContent("never deletes shared model files");
  expect(explanation).toHaveTextContent(
    "files other setups also use are kept unless you select Also delete shared files",
  );
  expect(explanation).toHaveTextContent("Both require explicit confirmation");
  expect(explanation).toHaveTextContent("one Save setup button on the right");
  expect(explanation).toHaveTextContent("clickable sample prompt rows");
  expect(explanation).toHaveTextContent("without a redundant heading");
  expect(explanation).toHaveTextContent("Reset to recommended settings");
  expect(explanation).toHaveTextContent(
    "saved generation settings and LoRA weights",
  );
});

it("makes provider category limitations searchable without claiming compatibility", () => {
  render(<Help initialTopic="Model search filters" />);
  const explanation = screen.getByRole("region", {
    name: "Concept explanation",
  });
  expect(explanation).toHaveTextContent(
    "Multiple selections match any selected category",
  );
  expect(explanation).toHaveTextContent("no separate supported category");
  expect(explanation).toHaveTextContent("Clear removes all selections");
  expect(explanation).toHaveTextContent("Catalog coverage and limitations");
  expect(explanation).toHaveTextContent("Hover, focus or click");
  expect(explanation).toHaveTextContent("info icon");
  expect(explanation).toHaveTextContent("12 additional range reads");
  expect(explanation).toHaveTextContent("can omit valid repositories");
  expect(explanation).toHaveTextContent(
    "not a guarantee of runtime compatibility",
  );
});

it("explains source-page grouping and expandable local controls offline", () => {
  render(<Help initialTopic="Checkpoints and companion files" />);
  const explanation = screen.getByRole("region", {
    name: "Concept explanation",
  });
  expect(explanation).toHaveTextContent(
    "independently of whether that page is bookmarked",
  );
  expect(explanation).toHaveTextContent("Expand Local file details");
  expect(explanation).toHaveTextContent("files first");
  expect(explanation).toHaveTextContent(
    "link-out icon immediately before Close",
  );
  expect(explanation).toHaveTextContent("catalog error");
  expect(explanation).toHaveTextContent("shared file counts toward each page");
  expect(explanation).toHaveTextContent("local details expanded");
});

it("explains the limits on local tokenizer JSON imports", () => {
  render(<Help initialTopic="Tokenizer files" />);
  const explanation = screen.getByRole("region", {
    name: "Concept explanation",
  });
  expect(explanation).toHaveTextContent("exact checksum");
  expect(explanation).toHaveTextContent("not a standalone model");
  expect(explanation).toHaveTextContent("same pinned tokenizer");
});

it("distinguishes new family recognition from runnable setups", () => {
  render(<Help initialTopic="MOSS-Image, Krea 2 and Qwen-Image" />);
  const explanation = screen.getByRole("region", {
    name: "Concept explanation",
  });
  expect(explanation).toHaveTextContent("Experimental MOSS-Image Base and SFT");
  expect(explanation).toHaveTextContent(
    "The pinned MOSS stacks support image-to-image and inpainting",
  );
  expect(explanation).toHaveTextContent(
    "MOSS-Image Base and SFT support compatible LoRAs",
  );
  expect(explanation).toHaveTextContent(
    "Krea 2 and Qwen-Image LoRAs are not yet supported",
  );
  expect(explanation).toHaveTextContent("Krea 2 Community License");
  expect(explanation).toHaveTextContent("authorized Hugging Face token");
  expect(explanation).toHaveTextContent(
    "Accept Krea 2 Community License and request access",
  );
  expect(explanation).toHaveTextContent("on Hugging Face, not in DM Studio");
  expect(explanation).toHaveTextContent("only while access is blocked");
  expect(explanation).toHaveTextContent("License restrictions remain visible");
  expect(explanation).toHaveTextContent(
    "experimental original Qwen-Image setup",
  );
  expect(explanation).toHaveTextContent("fixed eight-step schedule");
  expect(explanation).toHaveTextContent("Qwen-Image 2.1 Edit and Turbo Edit");
  expect(explanation).toHaveTextContent("no denoising strength");
  expect(explanation).toHaveTextContent("cannot combine");
  expect(explanation).toHaveTextContent("fit is unknown");
  expect(explanation).toHaveTextContent(
    "only non-commercial research and evaluation",
  );
  expect(explanation).toHaveTextContent("does not establish");
});

it("explains compact source actions and inpainting-only downloads offline", () => {
  render(<Help initialTopic="Inpainting" />);
  const explanation = screen.getByRole("region", {
    name: "Concept explanation",
  });
  expect(explanation).toHaveTextContent(
    "Edit mask and Remove mask share a row",
  );
  expect(explanation).toHaveTextContent("not text-to-image readiness");
  fireEvent.change(screen.getByRole("searchbox"), {
    target: { value: "Replace source image" },
  });
  expect(
    screen.getByRole("region", { name: "Concept explanation" }),
  ).toHaveTextContent("hover or keyboard focus");
});

it("opens and focuses the requested LoRA reference topic", () => {
  render(<Help initialTopic="LoRA" />);
  expect(screen.getByRole("heading", { name: "LoRA" })).toHaveFocus();
  expect(screen.getByRole("button", { name: /Model files/ })).toHaveAttribute(
    "aria-pressed",
    "true",
  );
});

it("explains download cancellation cleanup and retry behavior offline", () => {
  render(<Help initialTopic="Downloads" />);
  expect(screen.getByRole("heading", { name: "Downloads" })).toHaveFocus();
  const explanation = screen.getByRole("region", {
    name: "Concept explanation",
  });
  expect(explanation).toHaveTextContent(/one transfer at a time/i);
  expect(explanation).toHaveTextContent(/cancelled jobs disappear/i);
  expect(explanation).toHaveTextContent(/cleanup finishes/i);
  expect(explanation).toHaveTextContent(
    /failed or interrupted jobs offer Retry and Cancel/i,
  );
  expect(explanation).toHaveTextContent(
    /preserves completed files and retained partials/i,
  );
  expect(explanation).toHaveTextContent(
    /dependency plan changed.*confirm a new download plan/i,
  );
  expect(explanation).toHaveTextContent(/model page.*queue/i);
  expect(explanation).toHaveTextContent(/source and.*connection/i);
});

it("explains gallery filters, sort direction, explicit sync, and portable metadata offline", () => {
  render(<Help />);
  fireEvent.change(screen.getByRole("searchbox"), {
    target: { value: "Sync folder" },
  });
  const explanation = screen.getByRole("region", {
    name: "Concept explanation",
  });
  expect(explanation).toHaveTextContent("Include NSFW");
  expect(explanation).toHaveTextContent("Clear all");
  expect(explanation).toHaveTextContent("Unknown model");
  expect(explanation).toHaveTextContent("direction button");
  expect(explanation).toHaveTextContent("before Show more");
  expect(explanation).toHaveTextContent("never image bytes");
  expect(explanation).toHaveTextContent(
    "embedded generation information intact",
  );
  expect(explanation).toHaveTextContent("app restarts do not scan");
});

it("explains opt-in local MCP access and its security boundary offline", () => {
  render(<Help initialTopic="AI agent access (MCP)" />);
  expect(
    screen.getByRole("heading", { name: "AI agent access (MCP)" }),
  ).toHaveFocus();
  const explanation = screen.getByRole("region", {
    name: "Concept explanation",
  });
  expect(explanation).toHaveTextContent("off by default");
  expect(explanation).toHaveTextContent("127.0.0.1:39127/mcp");
  expect(explanation).toHaveTextContent("Authorization header");
  expect(explanation).toHaveTextContent("rotation immediately invalidates");
  expect(explanation).toHaveTextContent("arbitrary Tauri commands");
  expect(explanation).toHaveTextContent("app must remain open");
});

it("distinguishes Windows checksum verification from Unix reuse", () => {
  render(<Help initialTopic="Loaded models" />);
  const explanation = screen.getByRole("region", {
    name: "Concept explanation",
  });
  expect(explanation).toHaveTextContent(/Windows.*full checksum/i);
  expect(explanation).toHaveTextContent(/macOS.*reuse.*unchanged/i);
});

it("groups the offline reference into chapters with complete concept subsections", () => {
  render(<Help />);
  expect(screen.getAllByRole("button")).toHaveLength(7);
  expect(
    screen.getByRole("heading", { name: "Stable Diffusion" }),
  ).toBeVisible();
  fireEvent.click(screen.getByRole("button", { name: /Model families/ }));
  for (const name of ["SDXL", "FLUX", "Model families and fine-tunes"]) {
    expect(screen.getByRole("heading", { name })).toBeVisible();
  }
  fireEvent.click(screen.getByRole("button", { name: /Inference controls/ }));
  for (const name of ["Seed", "Sampler", "Scheduler"]) {
    expect(screen.getByRole("heading", { name })).toBeVisible();
  }
  expect(
    screen.getByRole("region", { name: "Concept explanation" }),
  ).toHaveTextContent("How the noise levels are spaced");
});

it("filters the reference by concept and explains an empty search", () => {
  render(<Help />);
  fireEvent.change(screen.getByRole("searchbox"), {
    target: { value: "scheduler" },
  });
  expect(
    screen.getByRole("button", { name: /Inference controls/ }),
  ).toHaveAttribute("aria-pressed", "true");
  expect(screen.getByRole("heading", { name: "Scheduler" })).toBeVisible();
  expect(screen.getByRole("heading", { name: "Seed" })).toBeVisible();
  expect(screen.queryByRole("heading", { name: "SDXL" })).toBeNull();
  fireEvent.change(screen.getByRole("searchbox"), {
    target: { value: "zzzzzz" },
  });
  expect(
    screen.getByText("No matching chapters. Try another term."),
  ).toBeVisible();
  expect(screen.queryByRole("heading", { name: "Scheduler" })).toBeNull();
});

it("keeps a selected chapter while filtering its concept text", () => {
  render(<Help />);
  fireEvent.click(screen.getByRole("button", { name: /Inference controls/ }));
  fireEvent.change(screen.getByRole("searchbox"), {
    target: { value: "seed" },
  });
  expect(
    screen.getByRole("button", { name: /Inference controls/ }),
  ).toHaveAttribute("aria-pressed", "true");
  expect(screen.getByRole("heading", { name: "Seed" })).toBeVisible();
});

it("explains that runtime updates can change a fixed-seed re-run", () => {
  render(<Help />);
  fireEvent.change(screen.getByRole("searchbox"), {
    target: { value: "seed" },
  });
  fireEvent.click(screen.getByRole("button", { name: /Inference controls/ }));
  expect(
    screen.getByText(/runtime updates can change a re-run/i),
  ).toBeVisible();
});

it("discloses image-to-image input, model, platform, and retention limits", () => {
  render(<Help initialTopic="Image-to-image" />);
  const explanation = screen.getByRole("region", {
    name: "Concept explanation",
  });
  expect(explanation).toHaveTextContent(/opaque PNG, JPEG\/JPG, or BMP/i);
  expect(explanation).toHaveTextContent(/64 MiB.*16 megapixels/i);
  expect(explanation).toHaveTextContent(/16,777,216 pixels/);
  expect(explanation).toHaveTextContent(/JPEG.*orientation/i);
  expect(explanation).toHaveTextContent(/color profiles.*not color-managed/i);
  expect(explanation).toHaveTextContent(/converted.*PNG.*metadata/i);
  expect(explanation).toHaveTextContent(/older.*16 MiB/i);
  expect(explanation).toHaveTextContent(/0\.05 to 1\.00/i);
  expect(explanation).toHaveTextContent(/lower values usually preserve more/i);
  expect(explanation).toHaveTextContent(
    /SSIM.*compares the output with the source/i,
  );
  expect(explanation).toHaveTextContent(/test-only measurements, not ratings/i);
  expect(explanation).toHaveTextContent(/0\.626.*0\.382/i);
  expect(explanation).toHaveTextContent(/standard SD 1\.5, SDXL, and FLUX\.1/i);
  expect(explanation).toHaveTextContent(/macOS with Metal/i);
  expect(explanation).toHaveTextContent(/with or without LoRAs/i);
  expect(explanation).toHaveTextContent(
    /FLUX\.1 Schnell's default four steps.*0\.75.*same.*text-to-image/i,
  );
  expect(explanation).toHaveTextContent(/try a lower strength/i);
  expect(explanation).toHaveTextContent(/not individually validated/i);
  expect(explanation).toHaveTextContent(
    /Gallery image details show whether a reference was used and its strength/i,
  );
  expect(explanation).toHaveTextContent(
    /View larger dialog previews the retained source/i,
  );
  expect(explanation).toHaveTextContent(
    /not that every model produces good results/i,
  );
  expect(explanation).toHaveTextContent(
    /not the original path or image bytes/i,
  );
  expect(explanation).toHaveTextContent(/Generate is blocked/i);
  expect(explanation).toHaveTextContent(
    /replace or explicitly remove the source/i,
  );
});

it("explains modal mask drafts, previews, readiness scope, and safe re-runs offline", () => {
  render(<Help initialTopic="Inpainting" />);
  expect(screen.getByRole("heading", { name: "Inpainting" })).toHaveFocus();
  const explanation = screen.getByRole("region", {
    name: "Concept explanation",
  });
  expect(explanation).toHaveTextContent(/Paint, Erase, Clear mask/i);
  expect(explanation).toHaveTextContent(/arrow keys.*Space or Enter/i);
  expect(explanation).toHaveTextContent(/Save mask before generating/i);
  expect(explanation).toHaveTextContent(/center-cropped together/i);
  expect(explanation).toHaveTextContent(
    /Around mask.*context box around the painted area.*keeps the source size/i,
  );
  expect(explanation).toHaveTextContent(
    /Around mask ignores retained Width and Height.*Whole image.*review and correct/i,
  );
  expect(explanation).toHaveTextContent(
    /memory estimate.*default size.*actual.*depends on the painted area/i,
  );
  expect(explanation).toHaveTextContent(
    /outlined output crop.*shaded areas are excluded/i,
  );
  expect(explanation).toHaveTextContent(
    /changing output dimensions rechecks the saved mask/i,
  );
  expect(explanation).toHaveTextContent(
    /reduce feathering or paint a larger area/i,
  );
  expect(explanation).toHaveTextContent(/0\.20.*reconstruct.*0\.65-0\.85/i);
  expect(explanation).toHaveTextContent(/0 to 64 output pixels/i);
  expect(explanation).toHaveTextContent(
    /Inside.*preserves every unpainted pixel/i,
  );
  expect(explanation).toHaveTextContent(
    /Across boundary.*surrounding feather halo/i,
  );
  expect(explanation).toHaveTextContent(
    /post-generation blends.*not soft-mask denoising/i,
  );
  expect(explanation).toHaveTextContent(
    /Apple silicon Macs with Metal.*ready standard SD 1\.5 and SDXL.*FLUX\.1/i,
  );
  expect(explanation).toHaveTextContent(
    /Close or Escape discards unsaved strokes and feather changes/i,
  );
  expect(explanation).toHaveTextContent(
    /source thumbnail shows the saved red mask preview/i,
  );
  expect(explanation).toHaveTextContent(
    /Intermediate step previews.*resized and blended/i,
  );
  expect(explanation).toHaveTextContent(
    /Individual checkpoints and component sets are not all tested/i,
  );
  expect(explanation).toHaveTextContent(/Realistic Vision V5\.1/i);
  expect(explanation).toHaveTextContent(
    /SDXL Inpainting 0\.1.*experimental.*6\.46 GiB.*not lightweight/i,
  );
  expect(explanation).toHaveTextContent(
    /does not guarantee.*anatomy.*pose.*identity/i,
  );
  expect(explanation).toHaveTextContent(
    /Dedicated SD 1\.5 and SDXL inpainting checkpoints.*mask and masked image as extra inputs.*inpainting only/i,
  );
  expect(explanation).toHaveTextContent(
    /Instruct-edit variants and other platforms remain unsupported/i,
  );
  expect(explanation).toHaveTextContent(
    /Selected or setup-default LoRAs can be used with a painted mask/i,
  );
  expect(explanation).toHaveTextContent(
    /model and adapter combinations have not all been tested/i,
  );
  expect(explanation).toHaveTextContent(
    /Fill from surroundings.*remove an object.*not content-aware fill/i,
  );
  expect(explanation).toHaveTextContent(
    /missing, changed, empty, corrupt, or mismatched mask/i,
  );
  expect(explanation).toHaveTextContent(
    /not the original path or image or mask bytes/i,
  );
});

it("distinguishes denoising strength from LoRA weight and explains controlled comparisons", () => {
  render(<Help initialTopic="Denoising strength and LoRA weight" />);
  expect(
    screen.getByRole("heading", {
      name: "Denoising strength and LoRA weight",
    }),
  ).toHaveFocus();
  const explanation = screen.getByRole("region", {
    name: "Concept explanation",
  });
  expect(explanation).toHaveTextContent(
    /Denoising strength controls how much the source image can change/i,
  );
  expect(explanation).toHaveTextContent(
    /LoRA weight controls how strongly an adapter modifies the base model/i,
  );
  expect(explanation).toHaveTextContent(/independent controls/i);
  expect(explanation).toHaveTextContent(/change one control at a time/i);
  expect(explanation).toHaveTextContent(
    /same source, prompt, seed, model, size, and sampling settings/i,
  );
  expect(explanation).toHaveTextContent(/creator's recommended weight/i);
});

it("explains progressive Gallery re-run preparation", () => {
  render(<Help initialTopic="Create workspace" />);
  const explanation = screen.getByRole("region", {
    name: "Concept explanation",
  });
  expect(explanation).toHaveTextContent(/saved settings are rechecked inline/i);
  expect(explanation).toHaveTextContent(
    /source loads and validates separately/i,
  );
  expect(explanation).toHaveTextContent(
    /Generate stays disabled until the required checks pass/i,
  );
  expect(explanation).toHaveTextContent(
    /Edits made during these checks are preserved/i,
  );
  expect(explanation).toHaveTextContent(
    /Model family.*architecture, not its settings-profile revision/i,
  );
  expect(explanation).toHaveTextContent(
    /source image guidance is in the info icon/i,
  );
  expect(explanation).toHaveTextContent(
    /capped at 200px high without distorting the image/i,
  );
  expect(explanation).toHaveTextContent(
    /top-right X removes the source, including during loading or an error/i,
  );
  expect(explanation).toHaveTextContent(/available panel width, up to 300px/i);
  expect(explanation).toHaveTextContent(
    /X appears on source hover or keyboard focus/i,
  );
});

it("discloses local catalog-key storage and the one-time re-entry after upgrade", () => {
  render(<Help />);
  fireEvent.change(screen.getByRole("searchbox"), {
    target: { value: "catalog key" },
  });
  const explanation = screen.getByRole("region", {
    name: "Concept explanation",
  });
  expect(explanation).toHaveTextContent(
    /stored locally in DM Studio's app data/i,
  );
  expect(explanation).toHaveTextContent(/not protected by Keychain/i);
  expect(explanation).toHaveTextContent(/must be entered again/i);
});

it("explains local bookmarks, identity, offline access, and visibility limits", () => {
  render(<Help />);
  fireEvent.change(screen.getByRole("searchbox"), {
    target: { value: "bookmark" },
  });
  expect(
    screen.getByRole("heading", { name: "Model bookmarks" }),
  ).toBeVisible();
  const explanation = screen.getByRole("region", {
    name: "Concept explanation",
  });
  expect(explanation).toHaveTextContent(/star/i);
  expect(explanation).toHaveTextContent(/local.*app data/i);
  expect(explanation).toHaveTextContent(/newest first/i);
  expect(explanation).toHaveTextContent(/all.*versions/i);
  expect(explanation).toHaveTextContent(/verified download provenance/i);
  expect(explanation).toHaveTextContent(/automatically bookmarks.*model page/i);
  expect(explanation).toHaveTextContent(/Downloaded means/i);
  expect(explanation).toHaveTextContent(/offline/i);
  expect(explanation).toHaveTextContent(/never deletes.*files/i);
  expect(explanation).toHaveTextContent(/mature.*hidden/i);
  expect(explanation).toHaveTextContent(/compatibility/i);
});

it("explains LoRA selection, compatibility, and the current validation limits", () => {
  render(<Help />);
  fireEvent.change(screen.getByRole("searchbox"), {
    target: { value: "LoRA" },
  });
  fireEvent.click(screen.getByRole("button", { name: /Model files/ }));
  const explanation = screen.getByRole("region", {
    name: "Concept explanation",
  });
  expect(explanation).toHaveTextContent(/SafeTensors/i);
  expect(explanation).toHaveTextContent(/Create.*Advanced.*dropdown/i);
  expect(explanation).toHaveTextContent(/Advanced.*automatically.*preselect/i);
  expect(explanation).toHaveTextContent(/up to eight/i);
  expect(explanation).toHaveTextContent(/-2.*2/i);
  expect(explanation).toHaveTextContent(
    /compatibility unknown.*can still be used/i,
  );
  expect(explanation).toHaveTextContent(/validation.*macOS/i);
});

it("explains bounded Create panes, custom dimensions, and collapsed preparation notes", () => {
  render(<Help />);
  fireEvent.click(screen.getByRole("button", { name: /Inference controls/ }));
  const explanation = screen.getByRole("region", {
    name: "Concept explanation",
  });
  expect(explanation).toHaveTextContent(/session history is on the left/i);
  expect(explanation).toHaveTextContent(/controls are on the right/i);
  expect(explanation).toHaveTextContent(/Each pane scrolls independently/i);
  expect(explanation).toHaveTextContent(/Generate stays at the bottom/i);
  expect(explanation).toHaveTextContent(
    /Changing the model in Create's dropdown keeps the current parameters/i,
  );
  expect(explanation).toHaveTextContent(
    /Create with this model.*recommended generation settings.*same model again/i,
  );
  expect(explanation).toHaveTextContent(
    /preserves your prompt, negative prompt, seed and source inputs/i,
  );
  expect(explanation).toHaveTextContent(
    /adjust any settings that the new model does not support/i,
  );
  expect(explanation).toHaveTextContent(/collapsed under Notes/i);
  expect(explanation).toHaveTextContent(/Width and Height fields/i);
  expect(explanation).toHaveTextContent(/displayed pixel multiple/i);
});

it("explains the warning and defaults when a saved model is unavailable", () => {
  render(<Help />);
  fireEvent.change(screen.getByRole("searchbox"), {
    target: { value: "re-run" },
  });
  fireEvent.click(screen.getByRole("button", { name: /Gallery/ }));
  const explanation = screen.getByRole("region", {
    name: "Concept explanation",
  });
  expect(explanation).toHaveTextContent(/first available model/i);
  expect(explanation).toHaveTextContent(/saved settings.*defaults/i);
  expect(explanation).toHaveTextContent(/prompt and seed/i);
  expect(explanation).toHaveTextContent(/may.*different/i);
});

it("explains CivitAI example ratings and the explicit Create handoff", () => {
  render(<Help />);
  fireEvent.change(screen.getByRole("searchbox"), {
    target: { value: "CivitAI example" },
  });
  expect(
    screen.getByRole("heading", { name: "CivitAI example images" }),
  ).toBeVisible();
  const explanation = screen.getByRole("region", {
    name: "Concept explanation",
  });
  expect(explanation).toHaveTextContent(/rating greater than 2/i);
  expect(explanation).toHaveTextContent(/0 through 2 are not flagged/i);
  expect(explanation).toHaveTextContent(/missing rating remains Unknown/i);
  expect(explanation).toHaveTextContent(/continuous image strip/i);
  expect(explanation).toHaveTextContent(/background cannot scroll/i);
  expect(explanation).toHaveTextContent(/dialog shows warnings/i);
  expect(explanation).toHaveTextContent(
    /even if the original model is not installed/i,
  );
  expect(explanation).toHaveTextContent(/otherwise the first ready model/i);
  expect(explanation).toHaveTextContent(/parameters are copied individually/i);
  expect(explanation).toHaveTextContent(
    /Choosing another local model preserves your current parameters/i,
  );
  expect(explanation).toHaveTextContent(/Generate stays disabled/i);
  expect(explanation).toHaveTextContent(/LoRAs.*not applied/i);
  expect(explanation).toHaveTextContent(/shown unchanged, not rounded/i);
  expect(explanation).toHaveTextContent(/fills Create for review/i);
  expect(explanation).toHaveTextContent(
    /Neither action downloads a model or starts generation/i,
  );
  expect(explanation).toHaveTextContent(
    /Re-run from this image.*downloads the example image.*source at strength 0\.75/i,
  );
});

it("finds a family by its subsection name", () => {
  render(<Help />);
  fireEvent.change(screen.getByRole("searchbox"), {
    target: { value: "SDXL" },
  });
  expect(screen.getByRole("button", { name: /Model families/ })).toBeVisible();
  expect(screen.getByRole("heading", { name: "SDXL" })).toBeVisible();
});

it("starts a newly selected chapter at the top of the reading pane", () => {
  render(<Help />);
  fireEvent.click(screen.getByRole("button", { name: /Inference controls/ }));
  const preview = screen.getByRole("region", { name: "Concept explanation" });
  preview.scrollTop = 500;
  fireEvent.click(screen.getByRole("button", { name: /Model families/ }));
  expect(preview.scrollTop).toBe(0);
});
