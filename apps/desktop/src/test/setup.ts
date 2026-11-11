import "@testing-library/jest-dom/vitest";
import { vi } from "vitest";

let objectUrlId = 0;
URL.createObjectURL = vi.fn(() => `blob:test-image-${++objectUrlId}`);
URL.revokeObjectURL = vi.fn();
