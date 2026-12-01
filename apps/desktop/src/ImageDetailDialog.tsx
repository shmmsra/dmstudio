import { useId, useRef, useState, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { ToastOutlet } from "./Toasts";
import { useModalDialog } from "./useModalDialog";

export default function ImageDetailDialog({
  alt,
  children,
  onClose,
  src,
  title,
  stage,
  closeLabel = "Close image details",
  infoLabel = "Image information",
  className = "",
}: {
  children: ReactNode;
  onClose: () => void;
  title: string;
  closeLabel?: string;
  infoLabel?: string;
  className?: string;
} & (
  | { src: string; alt: string; stage?: never }
  | { stage: ReactNode; src?: never; alt?: never }
)) {
  const titleId = useId();
  const dialog = useRef<HTMLElement>(null);
  const closeButton = useRef<HTMLButtonElement>(null);
  const [failedImageSrc, setFailedImageSrc] = useState<string | null>(null);
  useModalDialog(dialog, closeButton, onClose);

  return createPortal(
    <div className="image-detail-backdrop">
      <section
        aria-labelledby={titleId}
        aria-modal="true"
        className={`image-detail-dialog ${className}`.trim()}
        ref={dialog}
        role="dialog"
        tabIndex={-1}
      >
        <button
          aria-label={closeLabel}
          className="image-detail-close"
          onClick={onClose}
          ref={closeButton}
          type="button"
        >
          <svg
            aria-hidden="true"
            width="16"
            height="16"
            viewBox="0 0 16 16"
            fill="none"
          >
            <path
              d="m4 4 8 8M12 4l-8 8"
              stroke="currentColor"
              strokeWidth="1.5"
              strokeLinecap="round"
            />
          </svg>
        </button>
        <div className="image-detail-stage">
          {stage !== undefined ? (
            stage
          ) : failedImageSrc === src ? (
            <p className="dependency-error" role="alert">
              This image could not be loaded.
            </p>
          ) : (
            <img
              alt={alt}
              onError={() => setFailedImageSrc(src ?? null)}
              referrerPolicy="no-referrer"
              src={src}
            />
          )}
        </div>
        <aside aria-label={infoLabel} className="image-detail-info">
          <h2 id={titleId}>{title}</h2>
          {children}
        </aside>
        <ToastOutlet />
      </section>
    </div>,
    document.body,
  );
}
