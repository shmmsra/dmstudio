import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { createPortal } from "react-dom";

type Toast = {
  id: number;
  message: string;
  hovered: boolean;
  focused: boolean;
};

type ToastContextValue = {
  notify: (message: string) => void;
  registerOutlet: (element: HTMLElement) => () => void;
};

const ToastContext = createContext<ToastContextValue | null>(null);

export function useToast() {
  const context = useContext(ToastContext);
  if (!context) throw new Error("Notifications require a ToastProvider.");
  return context.notify;
}

function ToastTimer({
  id,
  paused,
  dismiss,
}: {
  id: number;
  paused: boolean;
  dismiss: (id: number) => void;
}) {
  const remaining = useRef(6000);
  useEffect(() => {
    if (paused) return;
    const started = Date.now();
    const timer = window.setTimeout(() => dismiss(id), remaining.current);
    return () => {
      window.clearTimeout(timer);
      remaining.current = Math.max(
        0,
        remaining.current - (Date.now() - started),
      );
    };
  }, [id, paused, dismiss]);
  return null;
}

export default function ToastProvider({ children }: { children: ReactNode }) {
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [outlets, setOutlets] = useState<HTMLElement[]>([]);
  const nextId = useRef(0);
  const notify = useCallback((message: string) => {
    const toast: Toast = {
      id: ++nextId.current,
      message,
      hovered: false,
      focused: false,
    };
    setToasts((current) => [...current, toast].slice(-3));
  }, []);
  const dismiss = useCallback((id: number) => {
    setToasts((current) => current.filter((toast) => toast.id !== id));
  }, []);
  const pause = (id: number, reason: "hovered" | "focused", value: boolean) => {
    setToasts((current) =>
      current.map((toast) =>
        toast.id === id ? { ...toast, [reason]: value } : toast,
      ),
    );
  };
  const registerOutlet = useCallback((element: HTMLElement) => {
    const resetInteraction = () =>
      setToasts((current) =>
        current.map((toast) => ({
          ...toast,
          hovered: false,
          focused: false,
        })),
      );
    setOutlets((current) => [...current, element]);
    resetInteraction();
    return () => {
      setOutlets((current) => current.filter((outlet) => outlet !== element));
      resetInteraction();
    };
  }, []);
  const context = useMemo(
    () => ({ notify, registerOutlet }),
    [notify, registerOutlet],
  );
  return (
    <ToastContext value={context}>
      {children}
      {toasts.map((toast) => (
        <ToastTimer
          key={toast.id}
          id={toast.id}
          paused={toast.hovered || toast.focused}
          dismiss={dismiss}
        />
      ))}
      {createPortal(
        <section className="toast-viewport" aria-label="Notifications">
          {toasts.map((toast) => (
            <div
              className="toast"
              key={toast.id}
              onMouseEnter={() => pause(toast.id, "hovered", true)}
              onMouseLeave={() => pause(toast.id, "hovered", false)}
              onFocus={() => pause(toast.id, "focused", true)}
              onBlur={(event) => {
                if (!event.currentTarget.contains(event.relatedTarget))
                  pause(toast.id, "focused", false);
              }}
            >
              <span role="status" aria-live="polite" aria-atomic="true">
                {toast.message}
              </span>
              <button
                type="button"
                className="toast-close"
                aria-label={`Dismiss notification: ${toast.message}`}
                onClick={(event) => {
                  const focused =
                    event.currentTarget === document.activeElement;
                  const dialog = event.currentTarget.closest('[role="dialog"]');
                  dismiss(toast.id);
                  if (focused) {
                    const target =
                      dialog?.querySelector<HTMLButtonElement>(
                        "button:not([disabled])",
                      ) ?? document.getElementById("main-content");
                    target?.focus();
                  }
                }}
              >
                <svg aria-hidden="true" viewBox="0 0 20 20">
                  <path d="m5 5 10 10M15 5 5 15" />
                </svg>
              </button>
            </div>
          ))}
        </section>,
        outlets.at(-1) ?? document.body,
      )}
    </ToastContext>
  );
}

// Keep dialog notifications inside the modal's accessible focus boundary.
export function ToastOutlet() {
  const registerOutlet = useContext(ToastContext)?.registerOutlet;
  const attach = useCallback(
    (element: HTMLDivElement | null) => {
      if (element && registerOutlet) return registerOutlet(element);
    },
    [registerOutlet],
  );
  return registerOutlet ? <div className="toast-outlet" ref={attach} /> : null;
}
