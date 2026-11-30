export type FileSort =
  "newest" | "oldest" | "name" | "largest" | "smallest" | "source";

export type SetupSort = "default" | "name" | "largest" | "smallest" | "ready";

export const fileSortOptions: { value: FileSort; label: string }[] = [
  { value: "newest", label: "Newest added" },
  { value: "oldest", label: "Oldest added" },
  { value: "name", label: "Name A–Z" },
  { value: "largest", label: "Largest" },
  { value: "smallest", label: "Smallest" },
  { value: "source", label: "Source" },
];

export const setupSortOptions: { value: SetupSort; label: string }[] = [
  { value: "default", label: "Custom first" },
  { value: "name", label: "Name A–Z" },
  { value: "largest", label: "Largest" },
  { value: "smallest", label: "Smallest" },
  { value: "ready", label: "Ready first" },
];

export interface SortableEntry {
  name: string;
  sizeBytes: number | null;
  /** ISO timestamp; entries without one sort last by date. */
  addedAt?: string;
  /** Lower ranks sort first for Source and Ready first. */
  rank?: number;
  /** Original position, used as the default order and final tiebreak. */
  order: number;
}

const byName = (left: SortableEntry, right: SortableEntry) =>
  left.name.localeCompare(right.name, undefined, {
    numeric: true,
    sensitivity: "base",
  });

function missingLast<T>(
  left: T | null | undefined,
  right: T | null | undefined,
  compare: (left: T, right: T) => number,
): number {
  const leftMissing = left === null || left === undefined || left === "";
  const rightMissing = right === null || right === undefined || right === "";
  if (leftMissing || rightMissing)
    return Number(leftMissing) - Number(rightMissing);
  return compare(left, right);
}

/**
 * Returns a sorted copy. Source ties use newest first; other ties fall back to
 * name, then original order.
 */
export function sortEntries<T extends SortableEntry>(
  entries: T[],
  sort: FileSort | SetupSort,
): T[] {
  const primary = (left: T, right: T): number => {
    switch (sort) {
      case "newest":
        return missingLast(left.addedAt, right.addedAt, (a, b) =>
          b.localeCompare(a),
        );
      case "oldest":
        return missingLast(left.addedAt, right.addedAt, (a, b) =>
          a.localeCompare(b),
        );
      case "largest":
        return missingLast(left.sizeBytes, right.sizeBytes, (a, b) => b - a);
      case "smallest":
        return missingLast(left.sizeBytes, right.sizeBytes, (a, b) => a - b);
      case "source":
      case "ready":
        return (left.rank ?? Infinity) - (right.rank ?? Infinity);
      case "name":
      case "default":
        return 0;
    }
  };
  return [...entries].sort(
    (left, right) =>
      primary(left, right) ||
      (sort === "source"
        ? missingLast(left.addedAt, right.addedAt, (a, b) => b.localeCompare(a))
        : 0) ||
      (sort === "default" ? 0 : byName(left, right)) ||
      left.order - right.order,
  );
}
