use dmstudio_resolver::{estimate_fit, FitProfile, FitQuery, FitResult};
use dmstudio_worker::backend::Backend;
use dmstudio_worker::supervisor::{WorkerConfig, WorkerSupervisor};
use serde::Serialize;
use std::path::PathBuf;
use std::time::Duration;
use tauri::{Manager, State};

mod hardware;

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

fn core_status(worker_available: bool) -> CoreStatus {
    CoreStatus {
        api_version: API_VERSION,
        core: ServiceHealth {
            state: ServiceState::Available,
            message: None,
            recovery: None,
        },
        worker: ServiceHealth {
            state: if worker_available {
                ServiceState::Available
            } else {
                ServiceState::Unavailable
            },
            message: if worker_available {
                Some("The local inference worker is configured.")
            } else {
                Some("The local inference worker is not installed or configured.")
            },
            recovery: if worker_available {
                None
            } else {
                Some("Configure the local worker and native bridge to enable generation.")
            },
        },
    }
}

fn core_capabilities() -> CoreCapabilities {
    CoreCapabilities {
        api_version: API_VERSION,
        capabilities: vec!["core.health", "core.capabilities", "hardware.fit"],
    }
}

#[tauri::command]
fn get_core_status(worker: State<'_, WorkerSupervisor>) -> CoreStatus {
    core_status(worker.is_configured())
}

#[tauri::command]
fn get_capabilities() -> CoreCapabilities {
    core_capabilities()
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct HardwareFitResponse {
    api_version: &'static str,
    hardware: hardware::HardwareReport,
    fit: FitResult,
}

#[tauri::command]
fn get_hardware_fit(query: FitQuery) -> HardwareFitResponse {
    let hardware = hardware::detect_hardware();
    let fit = estimate_fit(&query, &hardware.snapshot, measured_fit_profiles());
    HardwareFitResponse {
        api_version: API_VERSION,
        hardware,
        fit,
    }
}

fn measured_fit_profiles() -> &'static [FitProfile] {
    &[]
}

pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let resource_dir = app.path().resource_dir()?;
            let executable_name = if cfg!(windows) {
                "dmstudio-inference-worker.exe"
            } else {
                "dmstudio-inference-worker"
            };
            let executable = if cfg!(debug_assertions) {
                std::env::current_exe()?.with_file_name(executable_name)
            } else {
                resource_dir.join(executable_name)
            };
            let bridge_name = if cfg!(target_os = "macos") {
                "libdmstudio-sdcpp-bridge.dylib"
            } else if cfg!(windows) {
                "dmstudio-sdcpp-bridge.dll"
            } else {
                "libdmstudio-sdcpp-bridge.so"
            };
            let bridge_library = std::env::var_os("DMS_SD_BRIDGE")
                .map(PathBuf::from)
                .or_else(|| Some(resource_dir.join(bridge_name)));
            let backend = Backend::for_current_platform().unwrap_or(Backend::Metal);
            app.manage(WorkerSupervisor::new(WorkerConfig {
                executable,
                arguments: Vec::new(),
                environment: Vec::new(),
                bridge_library,
                backend,
                startup_timeout: Duration::from_secs(10),
                request_timeout: Duration::from_secs(60 * 60),
                idle_ttl: Duration::from_secs(10 * 60),
            }));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_core_status,
            get_capabilities,
            get_hardware_fit
        ])
        .run(tauri::generate_context!())
        .expect("error while running DM Studio");
}

#[cfg(test)]
mod tests {
    use super::{core_capabilities, core_status, ServiceState, API_VERSION};

    #[test]
    fn reports_core_health_and_unavailable_worker_with_recovery_guidance() {
        let status = core_status(false);

        assert_eq!(status.api_version, API_VERSION);
        assert_eq!(status.core.state, ServiceState::Available);
        assert_eq!(status.worker.state, ServiceState::Unavailable);
        assert!(status.worker.message.is_some());
        assert!(status.worker.recovery.is_some());
    }

    #[test]
    fn reports_a_configured_worker_without_claiming_generation_capabilities() {
        let status = core_status(true);

        assert_eq!(status.worker.state, ServiceState::Available);
        assert_eq!(
            status.worker.message,
            Some("The local inference worker is configured.")
        );
        assert_eq!(status.worker.recovery, None);
    }

    #[test]
    fn advertises_implemented_core_and_hardware_capabilities() {
        let capabilities = core_capabilities();

        assert_eq!(capabilities.api_version, API_VERSION);
        assert_eq!(
            capabilities.capabilities,
            ["core.health", "core.capabilities", "hardware.fit"]
        );
    }

    #[test]
    fn reports_unknown_fit_until_a_measured_profile_is_registered() {
        let response = super::get_hardware_fit(dmstudio_resolver::FitQuery {
            recipe_id: "stable-diffusion-1-5".to_owned(),
            quantization: None,
            width: 512,
            height: 512,
        });

        assert_eq!(response.api_version, API_VERSION);
        assert_eq!(response.fit.status, dmstudio_resolver::FitStatus::Unknown);
        assert!(response.fit.peak_memory.is_none());
    }
}
