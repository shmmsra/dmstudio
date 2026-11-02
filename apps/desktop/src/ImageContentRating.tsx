import { useEffect, useState } from "react";
import {
  galleryContentRating,
  getGalleryImageDetails,
  onGalleryImageRatingChanged,
  setGalleryImageContentRating,
  type GalleryImage,
} from "./core";
import { errorMessage } from "./modelLabels";

export default function ImageContentRating({
  name,
  initialImage,
}: {
  name: string;
  initialImage?: GalleryImage;
}) {
  const [loaded, setLoaded] = useState<GalleryImage | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [retry, setRetry] = useState(0);
  const image = initialImage ?? loaded;

  useEffect(() => {
    if (initialImage) return;
    let active = true;
    void getGalleryImageDetails(name)
      .then(({ image }) => {
        if (active) setLoaded(image);
      })
      .catch((failure: unknown) => {
        if (active) setError(errorMessage(failure));
      });
    const stop = onGalleryImageRatingChanged((updated) => {
      if (updated.name === name) {
        active = false;
        setLoaded(updated);
        setError(null);
      }
    });
    return () => {
      active = false;
      stop();
    };
  }, [name, initialImage, retry]);

  const flagged =
    image && galleryContentRating(image).state === "potential_nsfw";
  return (
    <div className="image-content-rating">
      <label>
        <input
          type="checkbox"
          checked={Boolean(flagged)}
          disabled={!image || busy}
          onChange={(event) => {
            const checked = event.target.checked;
            setBusy(true);
            setError(null);
            void setGalleryImageContentRating(name, checked)
              .then(({ image }) => setLoaded(image))
              .catch((failure: unknown) => setError(errorMessage(failure)))
              .finally(() => setBusy(false));
          }}
        />
        Mark image as NSFW
      </label>
      {error && (
        <div className="dependency-error" role="alert">
          <p>{error}</p>
          {!image && (
            <button
              type="button"
              className="button-secondary button-small"
              onClick={() => {
                setError(null);
                setRetry((value) => value + 1);
              }}
            >
              Retry image label
            </button>
          )}
        </div>
      )}
    </div>
  );
}
