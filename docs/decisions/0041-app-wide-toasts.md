# ADR-041: App-Wide Transient Notifications

**Date**: 2026-11-29
**Status**: Accepted direction; owner said "lgtm for now", detailed walkthrough not reported
**Decider**: Owner-approved notification and preview refinement plan

## Context

Completion messages inserted into individual pages shift content and disappear
or become hidden during navigation. The owner requested a reusable bottom-center
toast overlay with automatic dismissal, manual Close and cross-tab visibility.
Errors and compatibility guidance still need persistent, actionable context.

## Decision

Use a dependency-free React `ToastProvider` around the app workspace and a
`useToast()` callback available to descendant components. Each plain-text
notification is transient app-memory state, rendered in a bottom-center portal.
Keep at most three messages; when full, replace the oldest. Each expires after
six seconds of unpaused time, with hover/focus pausing and manual Close available.
Timers belong to the provider, not the portal location or individual tab.

`ImageDetailDialog` registers an outlet for the active modal. Notifications move
inside that modal's accessible/focus boundary and return to the body on close,
without restarting their lifetime. The outlet does not participate in grid
layout. Opening a toast does not move focus; manually dismissing a focused toast
returns focus to the modal close control or the app's main-content landmark.
Messages are announced through polite status regions.

Migrate existing transient action-success notices in Models, setup editing,
download queuing, Gallery sync/deletion and Settings copy/catalog access changes.
Blocking errors, readiness, progress, compatibility warnings and unresolved
navigation problems remain inline. Only emit completion messages after the
corresponding operation succeeds; never include copied credentials or rich HTML.
Toasts are neither confirmation dialogs nor a durable activity log.

## Rationale

One app-owned provider preserves lifetime across component/tab changes without
a global mutable event bus or additional package. Modal outlets preserve keyboard
and assistive-technology access without broadening the focus trap outside a
dialog. Keeping persistent problems inline prevents automatic dismissal from
hiding a blocker.

## Alternatives rejected

- **Per-page toast state**: navigation can hide messages or restart their timers.
- **External notification library**: unnecessary dependency for this small,
  bounded feature.
- **Toasts outside the active modal only**: the manual Close control can become
  inaccessible to modal keyboard/assistive-technology users.
- **Auto-expiring all errors and warnings**: conceals actionable failures.
- **Persist notifications in SQLite**: not requested; completion toasts are
  ephemeral and may become misleading after restart.

## Consequences

Components emitting notifications must be below the provider; isolated UI tests
wrap those components in it. Dialogs that need notifications register an outlet.
Focused/hovered messages may remain indefinitely until interaction ends or the
user closes them; bursts replace older messages, so this is not history storage.
No backend, inference, storage-schema or recipe-lock change is required.
