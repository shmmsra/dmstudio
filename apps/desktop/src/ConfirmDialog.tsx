import { useId, useRef, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { ToastOutlet } from "./Toasts";
import { useModalDialog } from "./useModalDialog";

/** Modal confirmation; focus starts on the safe (cancel) action. */
export default function ConfirmDialog({
  title,
  children,
  cancelLabel,
  confirmLabel,
  busy,
  confirmVariant = "destructive",
  confirmDisabled = false,
  onCancel,
  onConfirm,
}: {
  title: string;
  children: ReactNode;
  cancelLabel: string;
  confirmLabel: string;
  busy: boolean;
  confirmVariant?: "destructive" | "primary";
  confirmDisabled?: boolean;
  onCancel: () => void;
  onConfirm: () => void;
}) {
  const titleId = useId();
  const dialog = useRef<HTMLElement>(null);
  const cancel = useRef<HTMLButtonElement>(null);
  useModalDialog(dialog, cancel, () => {
    if (!busy) onCancel();
  });
  return createPortal(
    <div className="image-detail-backdrop">
      <section
        aria-labelledby={titleId}
        aria-modal="true"
        className="confirm-dialog"
        ref={dialog}
        role="dialog"
        tabIndex={-1}
      >
        <h2 id={titleId}>{title}</h2>
        {children}
        <div className="confirm-dialog-actions">
          <button
            className="button-secondary"
            disabled={busy}
            onClick={onCancel}
            ref={cancel}
            type="button"
          >
            {cancelLabel}
          </button>
          <button
            className={
              confirmVariant === "primary"
                ? "button-primary"
                : "button-secondary button-destructive"
            }
            disabled={busy || confirmDisabled}
            onClick={onConfirm}
            type="button"
          >
            {confirmLabel}
          </button>
        </div>
        <ToastOutlet />
      </section>
    </div>,
    document.body,
  );
}
