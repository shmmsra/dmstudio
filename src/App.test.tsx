import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import App from "./App";

describe("application shell", () => {
  it("shows the DM Studio application name", () => {
    render(<App />);

    expect(
      screen.getByRole("heading", { name: "DM Studio" }),
    ).toBeInTheDocument();
  });
});
