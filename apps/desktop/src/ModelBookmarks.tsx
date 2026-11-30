import type {
  CatalogRecipe,
  CivitaiModel,
  HuggingFaceModel,
  ModelBookmark,
  ModelBookmarksResponse,
} from "./core";

export interface BookmarkControls {
  snapshot: ModelBookmarksResponse | null;
  pending: boolean;
  onToggle: (bookmark: ModelBookmark, bookmarked: boolean) => void;
}

export function recipeBookmark(recipe: CatalogRecipe): ModelBookmark {
  return {
    kind: "recipe",
    modelId: recipe.id,
    displayName: recipe.displayName,
    creator: null,
    architecture: recipe.architecture,
    sourcePath: null,
    mature: null,
    fileHashes: [],
  };
}

export function huggingFaceBookmark(model: HuggingFaceModel): ModelBookmark {
  return {
    kind: "huggingface",
    modelId: model.id,
    displayName: model.id,
    creator: model.id.split("/")[0],
    architecture: model.baseModel ?? null,
    sourcePath: null,
    mature: null,
    fileHashes: [
      ...new Set(
        model.files
          .filter((file) => /\.(safetensors|gguf)$/i.test(file.path))
          .flatMap((file) => (file.sha256 ? [file.sha256] : [])),
      ),
    ],
  };
}

export function civitaiBookmark(model: CivitaiModel): ModelBookmark {
  return {
    kind: "civitai",
    modelId: String(model.id),
    displayName: model.name,
    creator: model.creator,
    architecture: model.versions[0]?.baseModel ?? null,
    sourcePath: null,
    mature: model.nsfw,
    fileHashes: [
      ...new Set(
        model.versions.flatMap((version) =>
          version.files
            .filter((file) => /\.(safetensors|gguf)$/i.test(file.name))
            .flatMap((file) => (file.sha256 ? [file.sha256] : [])),
        ),
      ),
    ],
  };
}

export function isBookmarked(
  snapshot: ModelBookmarksResponse | null,
  bookmark: ModelBookmark,
): boolean {
  if (!snapshot) return false;
  return snapshot.bookmarks.some(
    (item) => item.kind === bookmark.kind && item.modelId === bookmark.modelId,
  );
}

export function BookmarkButton({
  bookmark,
  controls,
}: {
  bookmark: ModelBookmark;
  controls: BookmarkControls;
}) {
  const saved = isBookmarked(controls.snapshot, bookmark);
  const label = saved
    ? `Remove bookmark for ${bookmark.displayName}`
    : `Bookmark ${bookmark.displayName}`;
  return (
    <button
      aria-label={label}
      aria-pressed={saved}
      className="bookmark-button"
      disabled={!controls.snapshot || controls.pending}
      onClick={() => controls.onToggle(bookmark, !saved)}
      title={label}
      type="button"
    >
      <svg
        aria-hidden="true"
        width="20"
        height="20"
        viewBox="0 0 24 24"
        fill={saved ? "currentColor" : "none"}
        stroke="currentColor"
        strokeWidth="1.8"
        strokeLinejoin="round"
      >
        <path d="m12 3 2.8 5.7 6.3.9-4.6 4.5 1.1 6.2-5.6-3-5.6 3 1.1-6.2L2.9 9.6l6.3-.9Z" />
      </svg>
    </button>
  );
}

export function ModelBookmarks({
  controls,
  isSelected,
  onOpenSettings,
  onSelect,
  showMature,
  hiddenCivitaiIds,
  hideAllCivitai = false,
  unavailable = false,
}: {
  controls: BookmarkControls;
  isSelected: (bookmark: ModelBookmark) => boolean;
  onOpenSettings: () => void;
  onSelect: (bookmark: ModelBookmark, trigger: HTMLButtonElement) => void;
  showMature: boolean;
  hiddenCivitaiIds?: ReadonlySet<string>;
  hideAllCivitai?: boolean;
  unavailable?: boolean;
}) {
  const snapshot = controls.snapshot;
  const visible = snapshot?.bookmarks.filter(
    (bookmark) =>
      bookmark.kind !== "local" &&
      (bookmark.kind !== "civitai" ||
        showMature ||
        (!hideAllCivitai &&
          bookmark.mature === false &&
          !hiddenCivitaiIds?.has(bookmark.modelId))),
  );
  const hidden =
    (snapshot?.hiddenCount ?? 0) +
    (snapshot?.bookmarks.filter((bookmark) => bookmark.kind !== "local")
      .length ?? 0) -
    (visible?.length ?? 0);

  return (
    <section aria-label="Bookmarks" className="bookmarks-panel">
      <p className="muted-copy">
        Saved model pages on this device. Downloading a file also bookmarks its
        model page. A bookmark does not confirm compatibility.
      </p>
      <div className="model-list-scroll">
        {hidden > 0 && (
          <p className="muted-copy">
            {hidden} {hidden === 1 ? "bookmark is" : "bookmarks are"} hidden by
            your mature-content setting.{" "}
            <button
              className="button-link"
              onClick={onOpenSettings}
              type="button"
            >
              Change in Settings
            </button>
          </p>
        )}
        {!snapshot && (
          <p role={unavailable ? undefined : "status"}>
            {unavailable ? "Bookmarks are unavailable." : "Loading bookmarks…"}
          </p>
        )}
        {visible?.length === 0 && (
          <p className="catalog-empty">
            No visible bookmarks yet. Star a model page, or download a model
            file.
          </p>
        )}
        {visible && visible.length > 0 && (
          <ul className="library-list">
            {visible.map((bookmark) => {
              const downloaded = snapshot?.downloadedModels?.some(
                (model) =>
                  model.kind === bookmark.kind &&
                  model.modelId === bookmark.modelId,
              );
              const badge =
                bookmark.kind === "huggingface"
                  ? "Hugging Face"
                  : bookmark.kind === "civitai"
                    ? "CivitAI"
                    : bookmark.kind === "recipe"
                      ? "Setup"
                      : "Local file";
              return (
                <li
                  className="bookmark-row"
                  key={`${bookmark.kind}:${bookmark.modelId}`}
                >
                  <button
                    aria-label={`Open ${bookmark.displayName}`}
                    aria-pressed={isSelected(bookmark)}
                    className="library-row library-row-button"
                    onClick={(event) => onSelect(bookmark, event.currentTarget)}
                    type="button"
                  >
                    <span className="library-main">
                      <span
                        className="library-name"
                        title={bookmark.displayName}
                      >
                        {bookmark.displayName}
                      </span>
                      <span className="library-meta">
                        <span className="type-badge">{badge}</span>
                        {downloaded && (
                          <span className="type-badge">Downloaded</span>
                        )}
                        {bookmark.creator && (
                          <span className="library-status">
                            by {bookmark.creator}
                          </span>
                        )}
                      </span>
                    </span>
                    <span
                      aria-hidden="true"
                      className="library-actions library-chevron"
                    >
                      ›
                    </span>
                  </button>
                  <BookmarkButton bookmark={bookmark} controls={controls} />
                </li>
              );
            })}
          </ul>
        )}
      </div>
    </section>
  );
}
