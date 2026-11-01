# ADR-024: Native Window Chrome, Window Sizing, and Explicit Theme Choice

**Date**: 2026-11-01
**Status**: Accepted
**Decider**: Shivam Mishra + Copilot (DMS-046)

## Context

DMS-046 asks for a desktop shell that follows each OS's window conventions,
opens maximized with a usable minimum size, uses the tilted "D" brand mark as
the app icon, and lets users choose Light, Dark, or System appearance.
[ADR-014](0014-creative-first-desktop-experience.md) set system-following
themes; DMS-046 extends that with an explicit choice.

macOS 26 left-aligns the title in standard window title bars, and AppKit has
no setting to center it again. The previous window used Tauri's default
native title bar, so its title was left-aligned on the macOS baseline. Windows
places titles on the left with controls on the right. On Linux, the window
manager decides.

`UserSettings.colorScheme` (`system`, `light`, `dark`) was already stored by
`dmstudio-data` (ADR-011), but the interface did not use it.

## Decision

- **Title bar**: `src-tauri/tauri.macos.conf.json`, which Tauri merges only on
  macOS, sets `titleBarStyle: "Overlay"` and `hiddenTitle: true`. Native
  traffic lights, resizing, and the OS window title (used by Mission Control,
  the Window menu, and assistive technology) remain. The interface draws a
  28 px strip with "DM Studio" centered. The strip is a Tauri drag region, so
  dragging moves the window and double-clicking zooms it. Windows and Linux
  keep native decorations unchanged.
- **Window size**: the main window opens maximized (on macOS, zoomed to fill
  the screen, not full screen). Its restore size is 1200×800 logical pixels,
  and the minimum is **960×640**. At that minimum, navigation keeps its full
  labels, and every tab fits without clipping or horizontal scrolling.
- **Icon**: `icons/icon.svg` is the sidebar's tilted "D" mark on Apple's
  rounded-square grid. All icon sizes are generated from it with
  `npx tauri icon`, which is already in the toolchain. `bundle.icon` lists
  `icon.png` first, because Tauri uses the first PNG as the window/taskbar
  icon, and the `.icns` file sets the macOS Dock icon in development.
- **Theme**: Settings → Appearance offers System, Light, and Dark, stored in
  `UserSettings.colorScheme`. The interface sets `data-theme` on `<html>` and
  the native window theme (`setTheme`, or `null` for System). CSS applies the
  explicit palettes; System keeps following OS changes live through
  `prefers-color-scheme`. Saving reads the current settings and changes only
  `colorScheme`; a failed save restores the previous choice and shows an
  error. The last applied choice is cached in `localStorage`, applied before
  the first render to avoid a flash of the wrong theme. Saved settings remain
  the source of truth.
- Tauri capability `default` adds `core:window:allow-start-dragging` and
  `core:window:allow-set-theme`, and nothing else.

## Rationale

- An overlay title bar keeps native window controls and behavior while
  centering the title, and changes only macOS.
- A fully custom title bar (`decorations: false`) would have to rebuild window
  controls, snapping, and accessibility on every platform.
- Mirroring the theme in the native window keeps the title bar and
  window-level dialogs matched with the interface.

## Alternatives rejected

- **Native title with no change**: does not meet the macOS 26 requirement.
- **Frameless windows with custom controls on every OS**: more code, loses
  native behavior, and conflicts with Windows/Linux conventions.
- **Theme in `localStorage` only**: would bypass the existing typed settings
  store (ADR-011).
- **A new OS plugin for platform detection**: an unnecessary dependency. The
  overlay is used only in Tauri on macOS, which the WebKit user agent
  identifies.

## Consequences

- Tauri replaces arrays when it merges platform configuration, so
  `tauri.macos.conf.json` must repeat every shared window setting. A Rust test
  enforces that the macOS window equals the shared window plus the overlay
  fields. The same tests check the maximized start, minimum size, icon list,
  and capabilities.
- In `npm run tauri dev`, macOS labels the Dock with the bare executable name
  (`dmstudio`). Cargo binary names can't contain spaces, and Tauri's
  `mainBinaryName` applies only to builds. The packaged app's `CFBundleName`
  is `productName` ("DM Studio"), which is what users see.
- The overlay height assumes the standard 28 px macOS title bar. If a future
  macOS release moves the traffic lights, adjust `--title-bar-height`.
- Windows and Linux verification of title placement, icons, maximized start,
  and minimum size is pending native-device results.
