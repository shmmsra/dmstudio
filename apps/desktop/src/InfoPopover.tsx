import { useState, type ReactNode } from "react";

export default function InfoPopover({
  id,
  label,
  guidanceLabel,
  children,
}: {
  id: string;
  label: string;
  guidanceLabel: string;
  children: (dismiss: () => void) => ReactNode;
}) {
  const [open, setOpen] = useState(false);
  return (
    <span
      className="create-info"
      onMouseEnter={() => setOpen(true)}
      onMouseLeave={(event) => {
        if (!event.currentTarget.contains(document.activeElement))
          setOpen(false);
      }}
      onFocus={() => setOpen(true)}
      onBlur={(event) => {
        if (!event.currentTarget.contains(event.relatedTarget)) setOpen(false);
      }}
      onKeyDown={(event) => {
        if (event.key === "Escape") {
          setOpen(false);
          event.stopPropagation();
        }
      }}
    >
      <button
        className="create-info-button"
        type="button"
        aria-label={label}
        aria-expanded={open}
        aria-controls={id}
        onClick={() => setOpen(true)}
      >
        <svg aria-hidden="true" viewBox="0 0 24 24">
          <circle cx="12" cy="12" r="9" />
          <path d="M12 11v6M12 7h.01" />
        </svg>
      </button>
      {open && (
        <span
          id={id}
          className="create-info-overlay"
          role="region"
          aria-label={guidanceLabel}
        >
          {children(() => setOpen(false))}
        </span>
      )}
    </span>
  );
}
