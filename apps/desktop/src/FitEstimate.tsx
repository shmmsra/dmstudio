import { useEffect, useState } from "react";
import {
  estimateModelFit,
  type FitEstimate,
  type FitEstimateQuery,
  type FitEstimateStatus,
} from "./core";

export function fitEstimateLabel(status: FitEstimateStatus): string {
  switch (status) {
    case "likely_fits":
      return "Likely fits";
    case "tight":
      return "Tight";
    case "likely_too_large":
      return "Likely too large";
    case "unknown":
      return "Can't estimate";
  }
}

function gib(bytes: number): string {
  return `${(bytes / 1024 ** 3).toFixed(1)} GiB`;
}

export function describeFitEstimate(estimate: FitEstimate): string | null {
  if (estimate.requiredBytes === null) return null;
  const size = `${estimate.width} × ${estimate.height}`;
  if (estimate.availableBytes === null) {
    return `Needs about ${gib(estimate.requiredBytes)} at ${size}.`;
  }
  const spill =
    estimate.systemSpillBytes === null
      ? ""
      : ` GPU memory, plus ${gib(estimate.systemSpillBytes)} system memory`;
  return `Needs about ${gib(estimate.requiredBytes)} at ${size}; ${gib(estimate.availableBytes)}${spill} available now.`;
}

/**
 * Fetches advisory estimates for a batch of queries. Returns `null` while
 * loading or if the estimate request fails; estimates never gate actions.
 */
export function useFitEstimates(
  queries: FitEstimateQuery[],
): (FitEstimate | undefined)[] | null {
  const key = JSON.stringify(queries);
  const [result, setResult] = useState<{
    key: string;
    estimates: FitEstimate[];
  } | null>(null);
  useEffect(() => {
    let current = true;
    const parsed = JSON.parse(key) as FitEstimateQuery[];
    estimateModelFit(parsed)
      .then((estimates) => {
        if (current) setResult({ key, estimates });
      })
      .catch(() => {
        if (current) setResult(null);
      });
    return () => {
      current = false;
    };
  }, [key]);
  if (result?.key !== key) return null;
  return queries.map((_, index) => result.estimates[index]);
}

export function FitEstimateBadge({ estimate }: { estimate: FitEstimate }) {
  const description = describeFitEstimate(estimate);
  return (
    <span
      className={`fit-badge estimate-${estimate.status}`}
      title={description ?? undefined}
    >
      {fitEstimateLabel(estimate.status)}
      <span className="visually-hidden"> (estimate)</span>
    </span>
  );
}

export function FitEstimateSummary({
  estimate,
  heading = "Memory estimate",
}: {
  estimate: FitEstimate;
  heading?: string;
}) {
  const description = describeFitEstimate(estimate);
  return (
    <section aria-label={heading} className="fit-estimate">
      <div className="fit-estimate-heading">
        <h3>{heading}</h3>
        <FitEstimateBadge estimate={estimate} />
        <span className="fit-estimate-tag">Estimate</span>
      </div>
      {description && <p>{description}</p>}
      <details className="fit-details">
        <summary>How this is estimated</summary>
        <ul>
          {estimate.notes.map((note) => (
            <li key={note}>{note}</li>
          ))}
          <li>This is guidance only; it never blocks downloads or images.</li>
        </ul>
      </details>
    </section>
  );
}
