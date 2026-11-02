use serde::{Deserialize, Serialize};
use std::time::Instant;
use tauri::{AppHandle, Manager};
use tauri_plugin_log::{RotationStrategy, Target, TargetKind};

const TARGET: &str = "dmstudio::diagnostics";
const MAX_FILE_BYTES: u128 = 2 * 1024 * 1024;
const RETAINED_FILES: usize = 3;

pub fn plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri_plugin_log::Builder::new()
        .level(log::LevelFilter::Info)
        // Only deliberate structured events reach disk, not dependency messages.
        .filter(|metadata| allowed_target(metadata.target()))
        .targets([Target::new(TargetKind::LogDir {
            file_name: Some("dmstudio".into()),
        })])
        .max_file_size(MAX_FILE_BYTES)
        .rotation_strategy(RotationStrategy::KeepSome(RETAINED_FILES))
        .build()
}

fn allowed_target(target: &str) -> bool {
    target == TARGET
}

pub fn event(event: &'static str) {
    log::info!(target: TARGET, "event={event}");
}

pub fn elapsed(event: &'static str, started: Instant, success: bool) {
    log::info!(target: TARGET, "event={event} success={success} duration_ms={}", started.elapsed().as_millis());
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum UiEvent {
    Started,
    WindowError,
    UnhandledRejection,
    RequestCompleted,
    RequestFailed,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum UiOperation {
    Catalog,
    Settings,
    Gallery,
    Generation,
    Files,
    Core,
}

#[tauri::command]
pub fn record_ui_diagnostic(
    event: UiEvent,
    operation: Option<UiOperation>,
    duration_ms: Option<u32>,
) -> Result<(), String> {
    if duration_ms.is_some_and(|duration| duration > 86_400_000) {
        return Err("Diagnostic duration exceeds one day.".into());
    }
    log::info!(target: TARGET, "ui_event={event:?} operation={operation:?} duration_ms={duration_ms:?}");
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoggingStatus {
    directory: String,
    max_file_bytes: u128,
    retained_files: usize,
}

#[tauri::command]
pub fn get_logging_status(app: AppHandle) -> Result<LoggingStatus, String> {
    Ok(LoggingStatus {
        directory: app
            .path()
            .app_log_dir()
            .map_err(|error| error.to_string())?
            .to_string_lossy()
            .into_owned(),
        max_file_bytes: MAX_FILE_BYTES,
        retained_files: RETAINED_FILES,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_arbitrary_ui_payloads_and_dependency_log_targets() {
        assert!(serde_json::from_str::<UiEvent>("\"secret-token\"").is_err());
        assert!(serde_json::from_str::<UiOperation>("\"/private/model\"").is_err());
        assert!(!allowed_target("reqwest"));
        assert!(!allowed_target("webview"));
        assert!(allowed_target(TARGET));
        assert!(record_ui_diagnostic(UiEvent::Started, None, Some(86_400_001)).is_err());
    }
}
