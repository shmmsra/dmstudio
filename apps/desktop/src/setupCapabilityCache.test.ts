import { describe, expect, it, vi } from "vitest";
import type { GenerationOptionsResponse } from "./core";
import { SetupCapabilityCache } from "./setupCapabilityCache";

function response(available = true): GenerationOptionsResponse {
  return {
    apiVersion: "1.0",
    runtime: { available, message: null, recovery: null },
    models: [],
  };
}

function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((settle) => {
    resolve = settle;
  });
  return { promise, resolve };
}

describe("SetupCapabilityCache", () => {
  it("shares an in-flight snapshot and reuses it without another backend call", async () => {
    const pending = deferred<GenerationOptionsResponse>();
    const load = vi.fn(() => pending.promise);
    const cache = new SetupCapabilityCache(load);
    const first = cache.load();
    const second = cache.load();
    expect(load).toHaveBeenCalledTimes(1);
    pending.resolve(response());
    await Promise.all([first, second]);
    const snapshot = cache.getSnapshot();
    await cache.load();
    expect(cache.getSnapshot()).toBe(snapshot);
    expect(snapshot.response).toEqual(response());
    expect(load).toHaveBeenCalledTimes(1);
  });

  it("clears invalidated results immediately and rejects late responses from the previous revision", async () => {
    const older = deferred<GenerationOptionsResponse>();
    const newer = deferred<GenerationOptionsResponse>();
    const load = vi
      .fn()
      .mockReturnValueOnce(older.promise)
      .mockReturnValueOnce(newer.promise);
    const cache = new SetupCapabilityCache(load);
    const observe = vi.fn();
    const unsubscribe = cache.subscribe(observe);
    const oldRequest = cache.load();
    cache.invalidate();
    expect(cache.getSnapshot().response).toBeUndefined();
    const newRequest = cache.load();
    older.resolve(response(true));
    await oldRequest;
    expect(cache.getSnapshot().response).toBeUndefined();
    expect(cache.getSnapshot().loading).toBe(true);
    newer.resolve(response(false));
    await newRequest;
    expect(cache.getSnapshot().response?.runtime.available).toBe(false);
    const calls = observe.mock.calls.length;
    unsubscribe();
    cache.invalidate();
    expect(observe).toHaveBeenCalledTimes(calls);
  });

  it("reports failed refreshes without retaining a success and allows retry", async () => {
    const load = vi
      .fn()
      .mockResolvedValueOnce(response())
      .mockRejectedValueOnce(new Error("Cannot inspect model files"))
      .mockResolvedValueOnce(response(false));
    const cache = new SetupCapabilityCache(load);
    await cache.load();
    cache.invalidate();
    await cache.load();
    expect(cache.getSnapshot().response).toBeUndefined();
    expect(cache.getSnapshot().error).toBe("Cannot inspect model files");
    await cache.load();
    expect(cache.getSnapshot().error).toBeUndefined();
    expect(cache.getSnapshot().response?.runtime.available).toBe(false);
  });
});
