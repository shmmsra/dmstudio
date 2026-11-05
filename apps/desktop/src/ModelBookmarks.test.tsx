import {
  cleanup,
  fireEvent,
  render,
  screen,
  within,
} from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { BookmarkButton, ModelBookmarks, isBookmarked } from "./ModelBookmarks";
import type { ModelBookmark, ModelBookmarksResponse } from "./core";

afterEach(cleanup);

const hash = "a".repeat(64);
const local: ModelBookmark = {
  kind: "local",
  modelId: `sha256:${hash}`,
  displayName: "checkpoint.safetensors",
  creator: null,
  architecture: null,
  sourcePath: "/models/checkpoint.safetensors",
  mature: null,
  fileHashes: [],
};
const remote: ModelBookmark = {
  kind: "huggingface",
  modelId: "owner/model",
  displayName: "owner/model",
  creator: "owner",
  architecture: null,
  sourcePath: null,
  mature: null,
  fileHashes: [],
};
const snapshot: ModelBookmarksResponse = {
  apiVersion: "1.0",
  bookmarks: [remote],
  links: [{ kind: "huggingface", modelId: "owner/model", sha256: hash }],
  localStates: [{ sourcePath: local.sourcePath!, bookmarked: true }],
  hiddenCount: 0,
};

describe("model bookmarks", () => {
  it("bookmarks model pages without merging files or other model pages", () => {
    expect(isBookmarked(snapshot, local)).toBe(false);
    expect(isBookmarked(snapshot, remote)).toBe(true);
    expect(isBookmarked({ ...snapshot, links: [] }, remote)).toBe(true);
    expect(isBookmarked(snapshot, { ...remote, modelId: "other/model" })).toBe(
      false,
    );
  });

  it("shows Downloaded instead of Last saved and excludes legacy file bookmarks", () => {
    render(
      <ModelBookmarks
        controls={{
          snapshot: {
            ...snapshot,
            bookmarks: [remote, local],
            downloadedModels: [
              { kind: "huggingface", modelId: remote.modelId },
            ],
          },
          pending: false,
          onToggle: vi.fn(),
        }}
        isSelected={() => false}
        onOpenSettings={vi.fn()}
        onSelect={vi.fn()}
        showMature={false}
      />,
    );
    expect(screen.getByText("Downloaded")).toBeVisible();
    expect(screen.queryByText("Last saved")).toBeNull();
    expect(screen.queryByText(local.displayName)).toBeNull();
  });

  it("exposes a separate accessible star without changing state optimistically", () => {
    const onToggle = vi.fn();
    render(
      <BookmarkButton
        bookmark={remote}
        controls={{ snapshot, pending: false, onToggle }}
      />,
    );
    const button = screen.getByRole("button", {
      name: "Remove bookmark for owner/model",
    });
    expect(button).toHaveAttribute("aria-pressed", "true");
    expect(button.querySelector("svg")).toHaveAttribute("width", "20");
    expect(button.querySelector("svg")).toHaveAttribute("height", "20");
    fireEvent.click(button);
    expect(onToggle).toHaveBeenCalledWith(remote, false);
    expect(button).toHaveAttribute("aria-pressed", "true");
  });

  it("keeps mature bookmarks out of the list immediately when visibility is off", () => {
    const mature: ModelBookmark = {
      ...remote,
      kind: "civitai",
      modelId: "42",
      displayName: "Mature model",
      mature: true,
    };
    const onSelect = vi.fn();
    render(
      <ModelBookmarks
        controls={{
          snapshot: { ...snapshot, bookmarks: [remote, mature] },
          pending: false,
          onToggle: vi.fn(),
        }}
        isSelected={() => false}
        onOpenSettings={vi.fn()}
        onSelect={onSelect}
        showMature={false}
      />,
    );
    const region = screen.getByRole("region", { name: "Bookmarks" });
    expect(within(region).queryByText("Mature model")).toBeNull();
    expect(within(region).getByText(/1 bookmark.*hidden/i)).toBeVisible();
    fireEvent.click(
      within(region).getByRole("button", { name: "Open owner/model" }),
    );
    expect(onSelect).toHaveBeenCalledWith(
      remote,
      expect.any(HTMLButtonElement),
    );
  });
});
