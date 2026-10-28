import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import App from "./App";
import { getCapabilities, getCoreStatus } from "./core";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(),
}));

const invokeMock = vi.mocked(invoke);

const coreStatus = {
  apiVersion: "1.0",
  core: { state: "available", message: null, recovery: null },
  worker: {
    state: "unavailable",
    message: "The local inference worker is not installed or configured.",
    recovery:
      "Configure the local worker and native bridge to enable generation.",
  },
};

const capabilities = {
  apiVersion: "1.0",
  capabilities: ["core.health", "core.capabilities"],
};

describe("application shell", () => {
  afterEach(cleanup);

  beforeEach(() => {
    invokeMock.mockReset();
    invokeMock.mockImplementation(async (command) => {
      if (command === "get_core_status") {
        return coreStatus;
      }

      if (command === "get_capabilities") {
        return capabilities;
      }

      throw new Error(`Unexpected command: ${command}`);
    });
  });

  it("shows the DM Studio application name", () => {
    render(<App />);

    expect(
      screen.getByRole("heading", { name: "DM Studio" }),
    ).toBeInTheDocument();
  });

  it("requests versioned core health and capabilities", async () => {
    render(<App />);

    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("get_core_status");
      expect(invokeMock).toHaveBeenCalledWith("get_capabilities");
    });

    expect(
      await screen.findByText(
        /local inference worker is not installed or configured/i,
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        /configure the local worker and native bridge to enable generation/i,
      ),
    ).toBeInTheDocument();
  });

  it("supports navigation among the planned app areas", async () => {
    render(<App />);

    fireEvent.click(screen.getByRole("button", { name: "Settings" }));

    expect(
      await screen.findByRole("heading", { name: "Settings" }),
    ).toBeInTheDocument();
  });

  it("shows a recoverable error and retries when the core cannot be reached", async () => {
    invokeMock
      .mockRejectedValueOnce(new Error("core disconnected"))
      .mockResolvedValueOnce(capabilities)
      .mockResolvedValueOnce(coreStatus)
      .mockResolvedValueOnce(capabilities);

    render(<App />);

    expect(await screen.findByRole("alert")).toHaveTextContent(
      /desktop core could not be reached/i,
    );

    fireEvent.click(screen.getByRole("button", { name: "Retry connection" }));

    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledTimes(4);
    });
    expect(
      await screen.findByText(
        /local inference worker is not installed or configured/i,
      ),
    ).toBeInTheDocument();
  });

  it("rejects incompatible IPC contract versions", async () => {
    invokeMock.mockResolvedValue({
      ...coreStatus,
      apiVersion: "2.0",
    });

    await expect(getCoreStatus()).rejects.toMatchObject({
      code: "CONTRACT_VERSION_UNSUPPORTED",
      recoverable: false,
    });
  });

  it("uses the stable Tauri command names for the frontend contract", async () => {
    await getCoreStatus();
    await getCapabilities();

    expect(invokeMock).toHaveBeenNthCalledWith(1, "get_core_status");
    expect(invokeMock).toHaveBeenNthCalledWith(2, "get_capabilities");
  });
});
