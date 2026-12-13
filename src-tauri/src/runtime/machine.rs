// Machine profile persistence: data/runtime/metadata/machine.json records
// the PC characteristics (OS, arch, GPU inventory, backend preference) the
// first time the app runs. Comparing the stored fingerprint with the live
// one detects hardware changes (GPU swap, driver upgrade) so the runtime
// manager re-selects the appropriate llama.cpp backend.
use super::hardware::HardwareProfile;
use super::paths::RuntimePaths;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MachineInfo {
    pub profile: HardwareProfile,
    /// RFC3339 timestamp of the last successful detection.
    pub detected_at: String,
    /// Fingerprint at the time the currently-installed runtime was selected.
    /// Lets us tell "hardware changed since install" apart from "same PC".
    #[serde(default)]
    pub runtime_fingerprint: Option<String>,
    /// Backend of the runtime selected for `runtime_fingerprint`
    /// ("cuda" | "vulkan" | "metal" | "cpu").
    #[serde(default)]
    pub runtime_backend: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MachineChange {
    /// No machine.json yet — first launch on this machine.
    FirstRun,
    /// Same platform/arch/GPU set.
    Same,
    /// GPU set or platform changed since last detection.
    Changed,
}

pub fn machine_file(paths: &RuntimePaths) -> std::path::PathBuf {
    paths.metadata.join("machine.json")
}

pub fn load(paths: &RuntimePaths) -> Option<MachineInfo> {
    std::fs::read_to_string(machine_file(paths))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
}

pub fn save(paths: &RuntimePaths, info: &MachineInfo) -> std::io::Result<()> {
    std::fs::create_dir_all(&paths.metadata)?;
    std::fs::write(machine_file(paths), serde_json::to_string_pretty(info)?)
}

/// Compare a freshly-detected profile against the stored one.
pub fn detect_change(paths: &RuntimePaths, current: &HardwareProfile) -> MachineChange {
    match load(paths) {
        None => MachineChange::FirstRun,
        Some(prev) => {
            if prev.profile.fingerprint == current.fingerprint
                && prev.profile.platform == current.platform
                && prev.profile.architecture == current.architecture
            {
                MachineChange::Same
            } else {
                MachineChange::Changed
            }
        }
    }
}

/// Pinpoint WHICH component changed, for accurate diagnostics — a driver
/// update is NOT a hardware change and must not be logged as one.
pub fn change_reason(prev: &HardwareProfile, current: &HardwareProfile) -> &'static str {
    if prev.platform != current.platform {
        "operating system"
    } else if prev.architecture != current.architecture {
        "CPU architecture"
    } else {
        let gpu_set = |p: &HardwareProfile| {
            let mut v: Vec<String> = p
                .gpus
                .iter()
                .map(|g| format!("{}|{}", g.vendor, g.name))
                .collect();
            v.sort();
            v
        };
        if gpu_set(prev) != gpu_set(current) {
            "GPU inventory"
        } else if prev.nvidia_driver != current.nvidia_driver {
            "NVIDIA driver"
        } else {
            "hardware fingerprint"
        }
    }
}

/// Persist the current profile. `runtime_fingerprint` is preserved from the
/// previous record so it keeps describing the *installed* runtime's machine,
/// not just the latest detection.
pub fn record_detection(paths: &RuntimePaths, profile: &HardwareProfile) -> std::io::Result<()> {
    let prev = load(paths);
    let info = MachineInfo {
        profile: profile.clone(),
        detected_at: chrono::Utc::now().to_rfc3339(),
        runtime_fingerprint: prev.as_ref().and_then(|p| p.runtime_fingerprint.clone()),
        runtime_backend: prev.and_then(|p| p.runtime_backend),
    };
    save(paths, &info)
}

/// Mark that the runtime selected for `profile` has been staged —
/// the stored fingerprint/backend now describes the machine the pending
/// runtime targets.
pub fn mark_runtime_for(paths: &RuntimePaths, profile: &HardwareProfile, backend: &str) {
    if let Some(mut info) = load(paths) {
        info.runtime_fingerprint = Some(profile.fingerprint.clone());
        info.runtime_backend = Some(backend.to_string());
        let _ = save(paths, &info);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_paths(tag: &str) -> (RuntimePaths, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "auralyne_machine_test_{}_{}",
            tag,
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        (RuntimePaths::new(&dir), dir)
    }

    fn profile_with(platform: &str, arch: &str, gpus: &[(&str, &str)]) -> HardwareProfile {
        let gpus: Vec<super::super::hardware::GpuInfo> = gpus
            .iter()
            .map(|(v, n)| super::super::hardware::GpuInfo {
                name: n.to_string(),
                vendor: v.to_string(),
                is_software: false,
                is_integrated: false,
                vram_bytes: None,
                driver_version: None,
                compute_capability: None,
            })
            .collect();
        let mut p = super::super::hardware::HardwareProfile {
            platform: platform.into(),
            architecture: arch.into(),
            gpu_vendor: gpus.first().map(|g| g.vendor.clone()),
            nvidia_driver: None,
            gpus,
            fingerprint: String::new(),
            preferred_backends: vec!["cpu".into()],
        };
        p.fingerprint = super::super::hardware::fingerprint(
            &p.platform,
            &p.architecture,
            &p.gpus,
            p.nvidia_driver,
        );
        p
    }

    #[test]
    fn detect_change_lifecycle() {
        let (paths, dir) = test_paths("lifecycle");
        let p1 = profile_with("windows", "x64", &[("nvidia", "RTX 4090")]);

        // First run → FirstRun, then Same on identical hardware.
        assert_eq!(detect_change(&paths, &p1), MachineChange::FirstRun);
        record_detection(&paths, &p1).unwrap();
        assert_eq!(detect_change(&paths, &p1), MachineChange::Same);

        // GPU swapped → Changed.
        let p2 = profile_with("windows", "x64", &[("amd", "RX 7900 XTX")]);
        assert_eq!(detect_change(&paths, &p2), MachineChange::Changed);
        record_detection(&paths, &p2).unwrap();
        assert_eq!(detect_change(&paths, &p2), MachineChange::Same);

        // GPU added → Changed (fingerprint covers the whole set).
        let p3 = profile_with(
            "windows",
            "x64",
            &[("amd", "RX 7900 XTX"), ("nvidia", "RTX 3060")],
        );
        assert_eq!(detect_change(&paths, &p3), MachineChange::Changed);

        // OS change → Changed even with same GPUs.
        let p4 = profile_with("linux", "x64", &[("amd", "RX 7900 XTX"), ("nvidia", "RTX 3060")]);
        assert_eq!(detect_change(&paths, &p4), MachineChange::Changed);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn runtime_marks_survive_detection() {
        let (paths, dir) = test_paths("marks");
        let p = profile_with("windows", "x64", &[("nvidia", "RTX 4090")]);
        record_detection(&paths, &p).unwrap();
        mark_runtime_for(&paths, &p, "cuda");
        // A new detection must not wipe the runtime fingerprint/backend.
        record_detection(&paths, &p).unwrap();
        let info = load(&paths).unwrap();
        assert_eq!(info.runtime_backend.as_deref(), Some("cuda"));
        assert_eq!(info.runtime_fingerprint.as_deref(), Some(p.fingerprint.as_str()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn change_reason_distinguishes_driver_from_hardware() {
        let gpus: Vec<super::super::hardware::GpuInfo> = vec![
            ("nvidia", "RTX 4090"),
            ("intel", "UHD 770"),
        ]
        .into_iter()
        .map(|(v, n)| super::super::hardware::GpuInfo {
            name: n.to_string(),
            vendor: v.to_string(),
            is_software: false,
            is_integrated: v == "intel",
            vram_bytes: None,
            driver_version: None,
            compute_capability: None,
        })
        .collect();
        let mk = |drv: Option<(u32, u32)>| {
            let mut p = super::super::hardware::HardwareProfile {
                platform: "windows".into(),
                architecture: "x64".into(),
                gpu_vendor: Some("nvidia".into()),
                nvidia_driver: drv,
                gpus: gpus.clone(),
                fingerprint: String::new(),
                preferred_backends: vec!["cuda".into()],
            };
            p.fingerprint = super::super::hardware::fingerprint(
                &p.platform, &p.architecture, &p.gpus, p.nvidia_driver,
            );
            p
        };
        // Driver-only update → "NVIDIA driver", NOT "GPU inventory".
        assert_eq!(
            change_reason(&mk(Some((580, 65))), &mk(Some((581, 57)))),
            "NVIDIA driver"
        );
        // GPU swap → "GPU inventory".
        let mut p_gpu = mk(Some((581, 57)));
        p_gpu.gpus = vec![super::super::hardware::GpuInfo {
            name: "RX 7900 XTX".into(),
            vendor: "amd".into(),
            is_software: false,
            is_integrated: false,
            vram_bytes: None,
            driver_version: None,
            compute_capability: None,
        }];
        p_gpu.fingerprint = super::super::hardware::fingerprint(
            &p_gpu.platform, &p_gpu.architecture, &p_gpu.gpus, p_gpu.nvidia_driver,
        );
        assert_eq!(
            change_reason(&mk(Some((581, 57))), &p_gpu),
            "GPU inventory"
        );
    }
}
