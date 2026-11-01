import { isTauri } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { isColorScheme, type ColorScheme } from "./core";

const colorSchemeCacheKey = "dmstudio.colorScheme";

/** The last applied choice, used before saved settings load to avoid a flash. */
export function readCachedColorScheme(): ColorScheme {
  try {
    const cached = localStorage.getItem(colorSchemeCacheKey);
    return isColorScheme(cached) ? cached : "system";
  } catch {
    return "system";
  }
}

/**
 * Applies a theme to the interface and the native window. "system" clears the
 * override so both keep following the OS appearance as it changes.
 */
export function applyColorScheme(scheme: ColorScheme): void {
  document.documentElement.dataset.theme = scheme;
  try {
    localStorage.setItem(colorSchemeCacheKey, scheme);
  } catch {
    // The saved setting remains the source of truth.
  }
  if (isTauri()) {
    void getCurrentWindow()
      .setTheme(scheme === "system" ? null : scheme)
      .catch(() => undefined);
  }
}

/** macOS uses an overlay title bar (tauri.macos.conf.json) with an app-drawn centered title. */
export function usesOverlayTitleBar(): boolean {
  return isTauri() && /Macintosh|Mac OS X/.test(navigator.userAgent);
}
