import { afterEach, expect, it, vi } from "vitest";
import { invoke as nativeInvoke } from "@tauri-apps/api/core";
import { installDiagnostics, invoke, reportDiagnostic } from "./diagnostics";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(),
  isTauri: () => true,
}));
afterEach(() => vi.resetAllMocks());

it("records only controlled operation names and timings, never arguments or results", async () => {
  vi.mocked(nativeInvoke).mockResolvedValue("private result");
  await expect(
    invoke("store_catalog_credential", { credential: "secret" }),
  ).resolves.toBe("private result");
  expect(nativeInvoke).toHaveBeenLastCalledWith("record_ui_diagnostic", {
    event: "request_completed",
    operation: "settings",
    durationMs: expect.any(Number),
  });
  expect(
    JSON.stringify(vi.mocked(nativeInvoke).mock.calls.at(-1)),
  ).not.toContain("secret");
});

it("preserves errors without recording their sensitive messages", async () => {
  vi.mocked(nativeInvoke).mockImplementation(async (command) => {
    if (command !== "record_ui_diagnostic")
      throw new Error("secret /private/path");
  });
  await expect(invoke("get_gallery_image")).rejects.toThrow(
    "secret /private/path",
  );
  expect(nativeInvoke).toHaveBeenLastCalledWith("record_ui_diagnostic", {
    event: "request_failed",
    operation: "gallery",
    durationMs: expect.any(Number),
  });
});

it("records unhandled browser errors without message or stack data", () => {
  vi.mocked(nativeInvoke).mockResolvedValue(undefined);
  const stop = installDiagnostics();
  window.dispatchEvent(
    new ErrorEvent("error", {
      message: "private prompt",
      filename: "/private/path",
    }),
  );
  expect(nativeInvoke).toHaveBeenLastCalledWith("record_ui_diagnostic", {
    event: "window_error",
    operation: null,
    durationMs: null,
  });
  stop();
});

it("surfaces logger failures without exposing their raw error", async () => {
  vi.mocked(nativeInvoke).mockRejectedValue(new Error("secret /private/path"));
  const listener = vi.fn();
  const consoleError = vi
    .spyOn(console, "error")
    .mockImplementation(() => undefined);
  window.addEventListener("dmstudio-diagnostics-error", listener);
  try {
    await reportDiagnostic("started");
    expect(listener).toHaveBeenCalledOnce();
    expect(consoleError).toHaveBeenCalledWith(
      "Local diagnostic logging failed.",
    );
  } finally {
    window.removeEventListener("dmstudio-diagnostics-error", listener);
    consoleError.mockRestore();
  }
});
