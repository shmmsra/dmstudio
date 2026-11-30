import { describe, expect, it } from "vitest";
import { sortEntries, type SortableEntry } from "./librarySort";

const entries: SortableEntry[] = [
  { name: "beta", sizeBytes: 20, addedAt: "2026-01-02", rank: 1, order: 0 },
  { name: "Alpha", sizeBytes: null, addedAt: undefined, rank: 0, order: 1 },
  { name: "gamma", sizeBytes: 5, addedAt: "2026-01-03", rank: 1, order: 2 },
  { name: "delta 10", sizeBytes: 30, addedAt: "2026-01-01", order: 3 },
];
const names = (sort: Parameters<typeof sortEntries>[1]) =>
  sortEntries(entries, sort).map((entry) => entry.name);

describe("sortEntries", () => {
  it("keeps entries without a date or size last in both directions", () => {
    expect(names("newest")).toEqual(["gamma", "beta", "delta 10", "Alpha"]);
    expect(names("oldest")).toEqual(["delta 10", "beta", "gamma", "Alpha"]);
    expect(names("largest")).toEqual(["delta 10", "beta", "gamma", "Alpha"]);
    expect(names("smallest")).toEqual(["gamma", "beta", "delta 10", "Alpha"]);
  });

  it("sorts names case-insensitively and keeps the default order", () => {
    expect(names("name")).toEqual(["Alpha", "beta", "delta 10", "gamma"]);
    expect(names("default")).toEqual(["beta", "Alpha", "gamma", "delta 10"]);
  });

  it("groups by rank with newest first within a source and unranked last", () => {
    expect(names("source")).toEqual(["Alpha", "gamma", "beta", "delta 10"]);
    expect(names("ready")).toEqual(["Alpha", "beta", "gamma", "delta 10"]);
  });
});
