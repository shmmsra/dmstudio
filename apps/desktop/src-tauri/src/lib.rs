use serde::Serialize;

const API_VERSION: &str = "1.0";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ServiceHealth {
    state: ServiceState,
    message: Option<&'static str>,
    recovery: Option<&'static str>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
enum ServiceState {
    Available,
    Unavailable,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct CoreStatus {
    api_version: &'static str,
    core: ServiceHealth,
    worker: ServiceHealth,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct CoreCapabilities {
    api_version: &'static str,
    capabilities: Vec<&'static str>,
}

fn core_status() -> CoreStatus {
    CoreStatus {
        api_version: API_VERSION,
        core: ServiceHealth {
            state: ServiceState::Available,
            message: None,
            recovery: None,
        },
        worker: ServiceHealth {
            state: ServiceState::Unavailable,
            message: Some("The inference worker is not connected."),
            recovery: Some("Generation will be available after worker support is installed."),
        },
    }
}

fn core_capabilities() -> CoreCapabilities {
    CoreCapabilities {
        api_version: API_VERSION,
        capabilities: vec!["core.health", "core.capabilities"],
    }
}

#[tauri::command]
fn get_core_status() -> CoreStatus {
    core_status()
}

#[tauri::command]
fn get_capabilities() -> CoreCapabilities {
    core_capabilities()
}

pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![get_core_status, get_capabilities])
        .run(tauri::generate_context!())
        .expect("error while running DM Studio");
}

#[cfg(test)]
mod tests {
    use super::{core_capabilities, core_status, ServiceState, API_VERSION};

    #[test]
    fn reports_core_health_and_unavailable_worker_with_recovery_guidance() {
        let status = core_status();

        assert_eq!(status.api_version, API_VERSION);
        assert_eq!(status.core.state, ServiceState::Available);
        assert_eq!(status.worker.state, ServiceState::Unavailable);
        assert!(status.worker.message.is_some());
        assert!(status.worker.recovery.is_some());
    }

    #[test]
    fn advertises_only_the_implemented_core_capabilities() {
        let capabilities = core_capabilities();

        assert_eq!(capabilities.api_version, API_VERSION);
        assert_eq!(
            capabilities.capabilities,
            ["core.health", "core.capabilities"]
        );
    }
}
