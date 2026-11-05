#[cfg(any(test, target_os = "macos", target_os = "windows"))]
use dmstudio_resolver::GpuMemoryKind;
use dmstudio_resolver::{GpuMemory, HardwareSnapshot};
use serde::Serialize;
use sysinfo::System;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HardwareReport {
    pub api_version: &'static str,
    pub snapshot: HardwareSnapshot,
    pub warnings: Vec<String>,
}

pub fn detect_hardware() -> HardwareReport {
    let mut system = System::new();
    system.refresh_memory();
    let system_total_bytes = nonzero(system.total_memory());
    let system_available_bytes = system_total_bytes.map(|_| system.available_memory());
    let system_used_bytes = system_total_bytes
        .zip(system_available_bytes)
        .map(|(total, available)| total.saturating_sub(available));
    let mut warnings = Vec::new();

    if system_total_bytes.is_none() {
        warnings.push("System memory capacity could not be detected.".to_owned());
    }
    if system_available_bytes.is_none() {
        warnings.push("Currently available system memory could not be detected.".to_owned());
    }
    if std::env::consts::OS == "macos" && system_available_bytes.is_some() {
        warnings.push(
            "Unified-memory availability accounts for system-wide use, including other apps; per-app attribution is unavailable.".to_owned(),
        );
    }

    let gpu = detect_gpu(&mut warnings);
    if gpu.is_none() {
        warnings.push(
            "GPU details are unavailable; fit results requiring GPU memory remain unknown."
                .to_owned(),
        );
    }
    let hardware_key = gpu.as_ref().and_then(|gpu| {
        let vendor = gpu.vendor.as_deref()?;
        let model = gpu.model.as_deref()?;
        Some(format!(
            "{}:{}:{}",
            std::env::consts::OS,
            vendor.trim().to_ascii_lowercase(),
            model.trim().to_ascii_lowercase()
        ))
    });

    HardwareReport {
        api_version: "1.0",
        snapshot: HardwareSnapshot {
            hardware_key,
            system_total_bytes,
            system_used_bytes,
            system_available_bytes,
            gpu,
        },
        warnings,
    }
}

fn nonzero(value: u64) -> Option<u64> {
    (value > 0).then_some(value)
}

#[cfg(target_os = "macos")]
fn detect_gpu(warnings: &mut Vec<String>) -> Option<GpuMemory> {
    let Some(device) = metal::Device::system_default() else {
        warnings.push("Metal did not report a default GPU device.".to_owned());
        return None;
    };
    let working_set_limit_bytes = nonzero(device.recommended_max_working_set_size());
    if working_set_limit_bytes.is_none() {
        warnings.push("Metal did not report a GPU working-set limit.".to_owned());
    }
    Some(GpuMemory {
        vendor: Some("Apple".to_owned()),
        model: Some(device.name().to_owned()),
        kind: GpuMemoryKind::Unified,
        total_bytes: None,
        available_bytes: None,
        working_set_limit_bytes,
    })
}

#[cfg(target_os = "windows")]
fn nvidia_smi_command(program: impl AsRef<std::ffi::OsStr>) -> std::process::Command {
    use std::os::windows::process::CommandExt;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut command = std::process::Command::new(program);
    command.creation_flags(CREATE_NO_WINDOW);
    command
}

#[cfg(target_os = "windows")]
fn detect_gpu(warnings: &mut Vec<String>) -> Option<GpuMemory> {
    let output = match nvidia_smi_command("nvidia-smi")
        .args([
            "--query-gpu=name,memory.total,memory.free",
            "--format=csv,noheader,nounits",
        ])
        .output()
    {
        Ok(output) if output.status.success() => output,
        Ok(_) => {
            warnings.push("nvidia-smi did not report a supported NVIDIA GPU.".to_owned());
            return None;
        }
        Err(error) => {
            warnings.push(format!("Could not run nvidia-smi: {error}"));
            return None;
        }
    };

    parse_nvidia_smi(&String::from_utf8_lossy(&output.stdout)).or_else(|| {
        warnings.push("nvidia-smi returned incomplete GPU memory data.".to_owned());
        None
    })
}

#[cfg(any(test, target_os = "windows"))]
fn parse_nvidia_smi(output: &str) -> Option<GpuMemory> {
    let mut devices = output.lines().filter(|line| !line.trim().is_empty());
    let first_device = devices.next()?;
    if devices.next().is_some() {
        return None;
    }
    let mut fields = first_device.split(',').map(str::trim);
    let model = fields.next()?;
    let total_mib = fields.next()?.parse::<u64>().ok()?;
    let available_mib = fields.next()?.parse::<u64>().ok()?;
    if model.is_empty() || total_mib == 0 {
        return None;
    }
    Some(GpuMemory {
        vendor: Some("NVIDIA".to_owned()),
        model: Some(model.to_owned()),
        kind: GpuMemoryKind::DiscreteVram,
        total_bytes: total_mib.checked_mul(1024 * 1024),
        available_bytes: available_mib.checked_mul(1024 * 1024),
        working_set_limit_bytes: None,
    })
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn detect_gpu(warnings: &mut Vec<String>) -> Option<GpuMemory> {
    warnings.push(format!(
        "GPU memory detection is not implemented for {}.",
        std::env::consts::OS
    ));
    None
}

#[cfg(test)]
mod tests {
    use super::parse_nvidia_smi;
    use dmstudio_resolver::GpuMemoryKind;

    #[cfg(target_os = "windows")]
    #[test]
    fn gpu_probe_does_not_create_a_console_window() {
        #[link(name = "kernel32")]
        extern "system" {
            fn FreeConsole() -> i32;
            fn GetConsoleCP() -> u32;
            fn GetConsoleWindow() -> *mut std::ffi::c_void;
        }

        const STAGE_ENV: &str = "DMS_GPU_CONSOLE_PROBE_STAGE";
        const PARENT_MARKER: &str = "gpu-console-probe-parent";
        const CHILD_MARKER: &str = "gpu-console-probe-child";
        let stage = std::env::var(STAGE_ENV).ok();

        if stage.as_deref() == Some("child") {
            println!("{CHILD_MARKER}");
            // SAFETY: GetConsoleWindow takes no arguments and returns a borrowed handle.
            let console = unsafe { GetConsoleWindow() };
            assert!(console.is_null(), "GPU probe has a console window");
            return;
        }

        let is_parent = stage.as_deref() == Some("parent");
        assert!(
            stage.is_none() || is_parent,
            "unexpected console probe stage"
        );
        if is_parent {
            // SAFETY: This dedicated subprocess has piped standard I/O.
            let code_page = unsafe {
                FreeConsole();
                GetConsoleCP()
            };
            assert_eq!(code_page, 0, "detach the probe's console");
            println!("{PARENT_MARKER}");
        }

        let executable = std::env::current_exe().unwrap();
        let mut command = if is_parent {
            super::nvidia_smi_command(executable)
        } else {
            std::process::Command::new(executable)
        };
        let output = command
            .args([
                "--exact",
                "hardware::tests::gpu_probe_does_not_create_a_console_window",
                "--nocapture",
            ])
            .env(STAGE_ENV, if is_parent { "child" } else { "parent" })
            .output()
            .expect("run GPU console probe");
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            stdout.contains(if is_parent {
                CHILD_MARKER
            } else {
                PARENT_MARKER
            }) && output.status.success(),
            "GPU console probe failed:\n{stdout}\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    #[test]
    fn parses_complete_nvidia_device_memory_data() {
        let gpu = parse_nvidia_smi("NVIDIA RTX A1000 Laptop GPU, 4096, 3072\n").unwrap();

        assert_eq!(gpu.vendor.as_deref(), Some("NVIDIA"));
        assert_eq!(gpu.model.as_deref(), Some("NVIDIA RTX A1000 Laptop GPU"));
        assert_eq!(gpu.kind, GpuMemoryKind::DiscreteVram);
        assert_eq!(gpu.total_bytes, Some(4_294_967_296));
        assert_eq!(gpu.available_bytes, Some(3_221_225_472));
    }

    #[test]
    fn rejects_incomplete_nvidia_device_memory_data() {
        assert!(parse_nvidia_smi("NVIDIA RTX A1000, N/A, 3072").is_none());
    }

    #[test]
    fn abstains_when_multiple_nvidia_devices_make_selection_ambiguous() {
        assert!(
            parse_nvidia_smi("NVIDIA RTX A1000, 4096, 3072\nNVIDIA RTX 4090, 24576, 22000\n")
                .is_none()
        );
    }
}
