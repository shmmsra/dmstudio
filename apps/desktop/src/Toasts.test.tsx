import { useState } from "react";
import {
  act,
  cleanup,
  fireEvent,
  render,
  screen,
  within,
} from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import ToastProvider, { useToast } from "./Toasts";
import ImageDetailDialog from "./ImageDetailDialog";

function Demo() {
  const notify = useToast();
  const [tab, setTab] = useState("Models");
  const [dialog, setDialog] = useState(false);
  return (
    <main id="main-content" tabIndex={-1}>
      <button onClick={() => notify("Setup saved.")}>Save</button>
      <button onClick={() => setTab("Create")}>Switch tab</button>
      <button onClick={() => setDialog(true)}>Open dialog</button>
      <p>{tab}</p>
      {dialog && (
        <ImageDetailDialog
          title="Setup editor"
          stage={<p>Editing</p>}
          onClose={() => setDialog(false)}
        >
          <button onClick={() => notify("Dialog saved.")}>
            Save in dialog
          </button>
        </ImageDetailDialog>
      )}
    </main>
  );
}

function open() {
  render(
    <ToastProvider>
      <Demo />
    </ToastProvider>,
  );
}

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

describe("app-wide notifications", () => {
  it("survives navigation and auto-dismisses after six seconds", () => {
    vi.useFakeTimers();
    open();
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    fireEvent.click(screen.getByRole("button", { name: "Switch tab" }));
    expect(screen.getByText("Create")).toBeVisible();
    expect(screen.getByRole("status")).toHaveTextContent("Setup saved.");
    act(() => vi.advanceTimersByTime(5999));
    expect(screen.getByRole("status")).toBeVisible();
    act(() => vi.advanceTimersByTime(1));
    expect(screen.queryByRole("status")).toBeNull();
  });

  it("pauses while hovered or focused and resumes the remaining duration", () => {
    vi.useFakeTimers();
    open();
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    act(() => vi.advanceTimersByTime(2000));
    const toast = screen.getByRole("status").parentElement!;
    fireEvent.mouseEnter(toast);
    const close = screen.getByRole("button", {
      name: "Dismiss notification: Setup saved.",
    });
    act(() => close.focus());
    fireEvent.mouseLeave(toast);
    act(() => vi.advanceTimersByTime(10000));
    expect(screen.getByRole("status")).toBeVisible();
    act(() => screen.getByRole("button", { name: "Switch tab" }).focus());
    act(() => vi.advanceTimersByTime(3999));
    expect(screen.getByRole("status")).toBeVisible();
    act(() => vi.advanceTimersByTime(1));
    expect(screen.queryByRole("status")).toBeNull();
  });

  it("bounds repeated notices and supports manual dismissal", () => {
    open();
    for (let index = 0; index < 5; index++)
      fireEvent.click(screen.getByRole("button", { name: "Save" }));
    expect(screen.getAllByRole("status")).toHaveLength(3);
    fireEvent.click(
      screen.getAllByRole("button", {
        name: "Dismiss notification: Setup saved.",
      })[0],
    );
    expect(screen.getAllByRole("status")).toHaveLength(2);
  });

  it("keeps notices and their Close buttons within an active dialog and preserves them on close", () => {
    open();
    fireEvent.click(screen.getByRole("button", { name: "Open dialog" }));
    const dialog = screen.getByRole("dialog");
    fireEvent.click(
      within(dialog).getByRole("button", { name: "Save in dialog" }),
    );
    expect(within(dialog).getByRole("status")).toHaveTextContent(
      "Dialog saved.",
    );
    const close = within(dialog).getByRole("button", {
      name: "Dismiss notification: Dialog saved.",
    });
    act(() => close.focus());
    fireEvent.keyDown(close, { key: "Tab" });
    expect(
      within(dialog).getByRole("button", { name: "Close image details" }),
    ).toHaveFocus();
    act(() => close.focus());
    fireEvent.click(close);
    expect(
      within(dialog).getByRole("button", { name: "Close image details" }),
    ).toHaveFocus();
    fireEvent.click(
      within(dialog).getByRole("button", { name: "Save in dialog" }),
    );
    fireEvent.click(
      within(dialog).getByRole("button", { name: "Close image details" }),
    );
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(screen.getByRole("status")).toHaveTextContent("Dialog saved.");
  });
});
