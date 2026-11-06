import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, it } from "vitest";
import Help from "./Help";

afterEach(cleanup);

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
  expect(explanation).toHaveTextContent(/failed or interrupted.*Retry/i);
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

it("groups the offline reference into chapters with complete concept subsections", () => {
  render(<Help />);
  expect(screen.getAllByRole("button")).toHaveLength(6);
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
  expect(
    screen.getByText(/runtime updates can change a re-run/i),
  ).toBeVisible();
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
  expect(explanation).toHaveTextContent(/unknown compatibility.*confirm/i);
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
    /Changing the model keeps the current parameters/i,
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
    /never downloads a model or starts generation/i,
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
