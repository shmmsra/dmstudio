import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import ModelDescription from "./ModelDescription";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(),
  isTauri: vi.fn(() => false),
}));
afterEach(() => {
  cleanup();
  vi.resetAllMocks();
});

it("renders in the pane without an extra title and skips absent descriptions", () => {
  const { container, rerender } = render(<ModelDescription text="# Guide" />);
  expect(
    screen.queryByRole("heading", { name: "About this model" }),
  ).toBeNull();
  expect(container.querySelector("iframe")).toBeNull();
  expect(screen.getByRole("heading", { name: "Guide" })).toBeVisible();
  rerender(<ModelDescription text={null} />);
  expect(container).toBeEmptyDOMElement();
});

it("keeps loaded image nodes and failed-image state across parent rerenders and link errors", async () => {
  vi.mocked(invoke).mockRejectedValue(new Error("Cannot open link"));
  const text =
    "![Example](https://example.com/image.png)\n\n![Unavailable](https://example.com/missing.png)\n\n[Guide](https://example.com/guide)";
  const { rerender } = render(<ModelDescription text={text} />);
  const image = screen.getByRole("img", { name: "Example" });
  fireEvent.error(screen.getByRole("img", { name: "Unavailable" }));
  rerender(<ModelDescription text={text} />);
  expect(screen.getByRole("img", { name: "Example" })).toBe(image);
  expect(screen.queryByRole("img", { name: "Unavailable" })).toBeNull();
  fireEvent.click(screen.getByRole("link", { name: "Guide" }));
  expect(await screen.findByRole("alert")).toHaveTextContent(
    "Cannot open link",
  );
  expect(screen.getByRole("img", { name: "Example" })).toBe(image);
  expect(screen.getByText("Image unavailable: Unavailable")).toBeVisible();
});

it("preserves supplied illustration dimensions to reserve space while loading", () => {
  render(
    <ModelDescription
      html
      text={
        '<img src="https://example.com/image.png" width="640" height="360" alt="Example">'
      }
    />,
  );
  expect(screen.getByRole("img", { name: "Example" })).toHaveAttribute(
    "width",
    "640",
  );
  expect(screen.getByRole("img", { name: "Example" })).toHaveAttribute(
    "height",
    "360",
  );
});

it("renders Markdown, HTML tables, and automatic images relative to the pinned card", () => {
  render(
    <ModelDescription
      baseUrl="https://huggingface.co/owner/model/resolve/abc/README.md"
      text={
        "---\nlicense: mit\n---\n# Guide\n\n- Twenty steps\n\n```text\nmodel.gguf\n```\n\n<table><tr><th>Variant</th></tr><tr><td>Q8</td></tr></table>\n\n![Example](images/example.webp)\n\n[Guide](https://example.com/guide)"
      }
    />,
  );
  expect(screen.getByRole("heading", { name: "Guide" })).toBeVisible();
  expect(screen.getByRole("listitem")).toHaveTextContent("Twenty steps");
  expect(screen.getByRole("cell", { name: "Q8" })).toBeVisible();
  expect(screen.getByText("model.gguf").tagName).toBe("CODE");
  const image = screen.getByRole("img", { name: "Example" });
  expect(image).toHaveAttribute(
    "src",
    "https://huggingface.co/owner/model/resolve/abc/images/example.webp",
  );
  expect(image).toHaveAttribute("referrerpolicy", "no-referrer");
  expect(image).toHaveAttribute("loading", "lazy");
  expect(screen.queryByText("license: mit")).toBeNull();
});

it("removes scripts, handlers, embeds, unsafe URLs and credentials without losing safe formatting", () => {
  const { container } = render(
    <ModelDescription
      html
      text={
        '<h2>Settings</h2><p onclick="bad()">Safe <strong>words</strong></p><script>bad()</script><iframe src="https://example.com"></iframe><style>body{display:none}</style><img alt="Unsafe" src="file:///private/model"><a href="javascript:bad()">Bad link</a><img alt="Credential" src="https://token@example.com/image.png"><img alt="Local" src="https://127.0.0.1/image.png">'
      }
    />,
  );
  expect(screen.getByRole("heading", { name: "Settings" })).toBeVisible();
  expect(screen.getByText("words").tagName).toBe("STRONG");
  expect(
    container.querySelector("script,iframe,style,[onclick],img"),
  ).toBeNull();
  expect(screen.queryByRole("link", { name: "Bad link" })).toBeNull();
  expect(screen.queryByText("bad()")).toBeNull();
  expect(screen.queryByText("body{display:none}")).toBeNull();
});

it("opens safe description links through the native opener and surfaces failures", async () => {
  vi.mocked(invoke).mockRejectedValue(new Error("Cannot open link"));
  render(<ModelDescription text="[Source guide](https://example.com/guide)" />);
  fireEvent.click(screen.getByRole("link", { name: "Source guide" }));
  await waitFor(() =>
    expect(invoke).toHaveBeenCalledWith("open_model_description_link", {
      url: "https://example.com/guide",
    }),
  );
  expect(await screen.findByRole("alert")).toHaveTextContent(
    "Cannot open link",
  );
});

it("replaces a failed image with a readable placeholder", () => {
  render(<ModelDescription text="![Example](https://example.com/image.png)" />);
  fireEvent.error(screen.getByRole("img", { name: "Example" }));
  expect(screen.getByText("Image unavailable: Example")).toBeVisible();
});

it("reports oversized descriptions instead of parsing unbounded catalog HTML", () => {
  const { container } = render(
    <ModelDescription html text={"a".repeat(256 * 1024 + 1)} />,
  );
  expect(screen.getByRole("alert")).toHaveTextContent("too large to preview");
  expect(container.querySelector(".model-description")).toBeNull();
});
