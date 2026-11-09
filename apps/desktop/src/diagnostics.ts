import {
  invoke as nativeInvoke,
  isTauri,
  type InvokeArgs,
  type InvokeOptions,
} from "@tauri-apps/api/core";

type UiEvent =
  | "started"
  | "window_error"
  | "unhandled_rejection"
  | "request_completed"
  | "request_failed";
type Operation =
  "catalog" | "settings" | "gallery" | "generation" | "files" | "core";

function operationFor(command: string): Operation {
  if (/credential|settings/.test(command)) return "settings";
  if (/gallery/.test(command)) return "gallery";
  if (/generation/.test(command)) return "generation";
  if (/hugging_face|civitai|catalog/.test(command)) return "catalog";
  if (/file|import|download|dependency/.test(command)) return "files";
  return "core";
}

export async function reportDiagnostic(
  event: UiEvent,
  operation: Operation | null = null,
  durationMs: number | null = null,
): Promise<void> {
  if (!isTauri()) return;
  try {
    await nativeInvoke("record_ui_diagnostic", {
      event,
      operation,
      durationMs,
    });
  } catch {
    console.error("Local diagnostic logging failed.");
    window.dispatchEvent(new Event("dmstudio-diagnostics-error"));
  }
}

export async function invoke<T>(
  command: string,
  args?: InvokeArgs,
  options?: InvokeOptions,
): Promise<T> {
  const started = performance.now();
  try {
    const result = options
      ? await nativeInvoke<T>(command, args, options)
      : args === undefined
        ? await nativeInvoke<T>(command)
        : await nativeInvoke<T>(command, args);
    void reportDiagnostic(
      "request_completed",
      operationFor(command),
      Math.min(
        86_400_000,
        Math.max(0, Math.round(performance.now() - started)),
      ),
    );
    return result;
  } catch (error: unknown) {
    void reportDiagnostic(
      "request_failed",
      operationFor(command),
      Math.min(
        86_400_000,
        Math.max(0, Math.round(performance.now() - started)),
      ),
    );
    throw error;
  }
}

export function installDiagnostics(): () => void {
  const onError = () => {
    void reportDiagnostic("window_error");
  };
  const onRejection = () => {
    void reportDiagnostic("unhandled_rejection");
  };
  window.addEventListener("error", onError);
  window.addEventListener("unhandledrejection", onRejection);
  void reportDiagnostic("started");
  return () => {
    window.removeEventListener("error", onError);
    window.removeEventListener("unhandledrejection", onRejection);
  };
}
