import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import ImageDetailDialog from "./ImageDetailDialog";

afterEach(cleanup);

describe("ImageDetailDialog", () => {
  it("supports an interactive image stage and separately labeled controls", () => {
    const onClose = vi.fn();
    render(
      <ImageDetailDialog
        stage={<canvas aria-label="Paint image" tabIndex={0} />}
        title="Paint a mask"
        onClose={onClose}
        closeLabel="Close mask editor"
        infoLabel="Mask controls"
      >
        <button type="button">Save mask</button>
      </ImageDetailDialog>,
    );
    expect(screen.getByRole("dialog", { name: "Paint a mask" })).toBeVisible();
    expect(
      screen.getByRole("complementary", { name: "Mask controls" }),
    ).toContainElement(screen.getByRole("button", { name: "Save mask" }));
    expect(screen.queryByRole("img")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Close mask editor" }));
    expect(onClose).toHaveBeenCalledOnce();
  });
  it("escapes background scroll panes and restores document scrolling on close", () => {
    const bodyOverflow = document.body.style.overflow;
    const rootOverflow = document.documentElement.style.overflow;
    document.body.style.overflow = "auto";
    document.documentElement.style.overflow = "scroll";
    try {
      const { unmount } = render(
        <div data-testid="background-scroll-pane">
          <ImageDetailDialog
            alt="Portrait"
            onClose={vi.fn()}
            src="data:image/png;base64,AA=="
            title="Portrait details"
          >
            <p>Scrollable information</p>
          </ImageDetailDialog>
        </div>,
      );
      expect(screen.getByTestId("background-scroll-pane")).not.toContainElement(
        screen.getByRole("dialog"),
      );
      expect(document.body.style.overflow).toBe("hidden");
      expect(document.documentElement.style.overflow).toBe("hidden");
      unmount();
      expect(document.body.style.overflow).toBe("auto");
      expect(document.documentElement.style.overflow).toBe("scroll");
    } finally {
      cleanup();
      document.body.style.overflow = bodyOverflow;
      document.documentElement.style.overflow = rootOverflow;
    }
  });

  it("contains focus, closes with Escape, and restores focus to its opener", () => {
    const opener = document.createElement("button");
    document.body.append(opener);
    opener.focus();
    const onClose = vi.fn();
    render(
      <ImageDetailDialog
        alt="A sample image"
        onClose={onClose}
        src="https://image.civitai.com/example.jpeg"
        title="Example"
      >
        <button type="button">Re-run</button>
      </ImageDetailDialog>,
    );

    const close = screen.getByRole("button", { name: "Close image details" });
    expect(close).not.toHaveTextContent("Close");
    fireEvent.click(close);
    expect(onClose).toHaveBeenCalledOnce();
    onClose.mockClear();
    const rerun = screen.getByRole("button", { name: "Re-run" });
    expect(close).toHaveFocus();
    fireEvent.keyDown(document, { key: "Tab", shiftKey: true });
    expect(rerun).toHaveFocus();
    fireEvent.keyDown(document, { key: "Escape" });
    expect(onClose).toHaveBeenCalledOnce();

    cleanup();
    expect(opener).toHaveFocus();
    opener.remove();
  });

  it("labels its image and reports load failures", () => {
    const { rerender } = render(
      <ImageDetailDialog
        alt="Generated landscape"
        onClose={vi.fn()}
        src="https://image.civitai.com/example.jpeg"
        title="Example details"
      >
        <p>Source metadata</p>
      </ImageDetailDialog>,
    );
    const image = screen.getByRole("img", { name: "Generated landscape" });
    expect(image).toHaveAttribute("referrerpolicy", "no-referrer");
    expect(screen.getByText("Source metadata")).toBeVisible();
    fireEvent.error(image);
    expect(screen.getByRole("alert")).toHaveTextContent(
      "This image could not be loaded.",
    );
    rerender(
      <ImageDetailDialog
        alt="Generated landscape"
        onClose={vi.fn()}
        src="https://image.civitai.com/another.jpeg"
        title="Example details"
      >
        <p>Source metadata</p>
      </ImageDetailDialog>,
    );
    expect(
      screen.getByRole("img", { name: "Generated landscape" }),
    ).toHaveAttribute("src", "https://image.civitai.com/another.jpeg");
  });
});
