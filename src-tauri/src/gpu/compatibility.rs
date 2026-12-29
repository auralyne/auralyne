// RuntimeCompatibilityService — maps physical GPUs to the runtimes
// llama.cpp can actually use on this machine, and resolves a user-facing
// DXGI placement into concrete `--device` names.
//
// Source of truth: `llama-server --list-devices` output, already probed by
// detection::query_llama_devices and merged into GpuDevice.runtimes.
use crate::gpu::types::{GpuDevice, GpuPlacement, PlacementMode, SplitMode};
use std::path::Path;

/// Relative backend preference for a GPU vendor. Lower = higher priority.
/// Only backends actually reported by `llama-server --list-devices` are
/// ever considered — this never assumes a backend is installed.
fn backend_priority(vendor: &str, backend: &str) -> u8 {
    let v = vendor.to_lowercase();
    let b = backend.to_lowercase();
    if v.contains("nvidia") {
        match b.as_str() {
            "cuda" => 0,
            "vulkan" => 1,
            _ => 2,
        }
    } else if v.contains("amd") || v.contains("advanced micro") {
        match b.as_str() {
            "rocm" | "hip" => 0,
            "vulkan" => 1,
            _ => 2,
        }
    } else if v.contains("intel") {
        match b.as_str() {
            "sycl" => 0,
            "vulkan" => 1,
            _ => 2,
        }
    } else if b == "metal" {
        0
    } else if b == "vulkan" {
        1
    } else {
        2
    }
}

/// All supported non-CPU llama.cpp device names for a physical GPU,
/// ordered by vendor preference (e.g. `["ROCm0", "Vulkan0"]` on AMD when
/// both runtimes are actually detected by `llama-server --list-devices`).
pub fn candidate_device_names(gpu: &GpuDevice) -> Vec<String> {
    let mut usable: Vec<&crate::gpu::types::RuntimeSupport> = gpu
        .runtimes
        .iter()
        .filter(|r| {
            r.supported
                && r.device_name.is_some()
                && !r.backend.eq_ignore_ascii_case("CPU")
        })
        .collect();
    if usable.is_empty() {
        return Vec::new();
    }
    usable.sort_by_key(|r| backend_priority(&gpu.vendor, &r.backend));
    let mut out = Vec::with_capacity(usable.len());
    for r in usable {
        if let Some(name) = &r.device_name {
            if !out.iter().any(|existing: &String| existing.eq_ignore_ascii_case(name)) {
                out.push(name.clone());
            }
        }
    }
    out
}

/// Pick the best llama.cpp device name for a physical GPU.
/// Preference (only among actually detected runtimes):
///   - NVIDIA: CUDA → Vulkan
///   - AMD: ROCm/HIP → Vulkan (with runtime fallback via `fallback_device_name`)
///   - Intel: SYCL → Vulkan
pub fn preferred_device_name(gpu: &GpuDevice) -> Option<String> {
    candidate_device_names(gpu).into_iter().next()
}

/// Return the next fallback device name for the same physical GPU if
/// `current_device` fails to initialize or start (e.g. `ROCm0` → `Vulkan0`).
pub fn fallback_device_name(current_device: &str, devices: &[GpuDevice]) -> Option<String> {
    for gpu in devices {
        if gpu.is_software {
            continue;
        }
        let candidates = candidate_device_names(gpu);
        if let Some(pos) = candidates
            .iter()
            .position(|name| name.eq_ignore_ascii_case(current_device))
        {
            if let Some(next) = candidates.get(pos + 1) {
                return Some(next.clone());
            }
        }
    }
    None
}

/// Resolve placement.devices (DXGI indices) into ordered llama.cpp device
/// names. Returns (names in --device order, main position, errors).
pub fn resolve_devices(
    placement: &GpuPlacement,
    devices: &[GpuDevice],
) -> (Vec<String>, Option<usize>, Vec<String>) {
    let mut errors = Vec::new();
    let mut names = Vec::new();
    let mut main_pos: Option<usize> = None;

    let ordered = match placement.mode {
        PlacementMode::CpuOnly | PlacementMode::Auto => Vec::new(),
        PlacementMode::Devices => placement.effective_devices(),
    };

    // Reorder so the main GPU comes first in --device order.
    let mut ordered = ordered;
    if let Some(main) = placement.main_gpu {
        if let Some(pos) = ordered.iter().position(|&d| d == main) {
            let v = ordered.remove(pos);
            ordered.insert(0, v);
        }
    }

    for dxgi in &ordered {
        let Some(gpu) = devices.iter().find(|d| d.dxgi_index == *dxgi) else {
            errors.push(format!("GPU DXGI:{} not found", dxgi));
            continue;
        };
        if gpu.is_software {
            errors.push(format!("{} is a software adapter — cannot offload", gpu.name));
            continue;
        }
        match preferred_device_name(gpu) {
            Some(name) => {
                if placement.main_gpu == Some(*dxgi) || (placement.main_gpu.is_none() && names.is_empty()) {
                    main_pos = Some(names.len());
                }
                names.push(name);
            }
            None => {
                errors.push(format!(
                    "{} has no llama.cpp backend (install CUDA/Vulkan/ROCm runtime or pick another GPU)",
                    gpu.name
                ));
            }
        }
    }

    // main_gpu pointing outside devices list
    if let Some(main) = placement.main_gpu {
        if !ordered.contains(&main) && placement.mode == PlacementMode::Devices {
            errors.push(format!("Main GPU DXGI:{} is not in the selected devices", main));
        }
    }

    (names, main_pos, errors)
}

/// All llama.cpp devices currently usable, with DXGI mapping.
/// Used by validation and the frontend device picker.
pub fn usable_devices(devices: &[GpuDevice]) -> Vec<(u32, String)> {
    let mut out = Vec::new();
    for gpu in devices {
        if gpu.is_software {
            continue;
        }
        if let Some(name) = preferred_device_name(gpu) {
            out.push((gpu.dxgi_index, name));
        }
    }
    out
}

/// Whether the given split mode needs more than one device.
pub fn split_mode_needs_multi(mode: SplitMode) -> bool {
    !matches!(mode, SplitMode::None)
}

/// Probe llama.cpp runtime devices for a llama dir (thin wrapper so callers
/// don't depend on detection internals).
pub fn probe_llama_devices(llama_dir: &Path) -> Vec<crate::gpu::LlamaDevice> {
    crate::gpu::detection::find_llama_server(llama_dir)
        .map(|p| crate::gpu::detection::query_llama_devices(&p))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpu::types::RuntimeSupport;

    fn mock_gpu(vendor: &str, runtimes: Vec<(&str, &str, bool)>) -> GpuDevice {
        GpuDevice {
            id: "dxgi:0".into(),
            dxgi_index: 0,
            name: "Mock GPU".into(),
            vendor: vendor.into(),
            vendor_id: 0,
            device_id: 0,
            is_software: false,
            vram_total_bytes: 16 * 1024 * 1024 * 1024,
            dedicated_system_memory_bytes: 0,
            shared_memory_bytes: 0,
            vram_used_bytes: Some(0),
            vram_available_bytes: None,
            vram_budget_bytes: None,
            temperature_celsius: None,
            utilization_percent: None,
            power_watts: None,
            fan_percent: None,
            driver_version: None,
            runtimes: runtimes
                .into_iter()
                .map(|(backend, dev, supported)| RuntimeSupport {
                    backend: backend.into(),
                    device_name: if dev.is_empty() {
                        None
                    } else {
                        Some(dev.into())
                    },
                    supported,
                    detail: String::new(),
                })
                .collect(),
            status: "ready".into(),
        }
    }

    #[test]
    fn amd_prefers_rocm_with_vulkan_fallback() {
        let gpu = mock_gpu(
            "AMD",
            vec![
                ("CPU", "", true),
                ("Vulkan", "Vulkan0", true),
                ("ROCm", "ROCm0", true),
            ],
        );
        assert_eq!(
            candidate_device_names(&gpu),
            vec!["ROCm0".to_string(), "Vulkan0".to_string()]
        );
        assert_eq!(preferred_device_name(&gpu).as_deref(), Some("ROCm0"));
        assert_eq!(
            fallback_device_name("ROCm0", &[gpu]).as_deref(),
            Some("Vulkan0")
        );
    }

    #[test]
    fn amd_falls_back_to_vulkan_when_rocm_absent() {
        let gpu = mock_gpu(
            "AMD",
            vec![("CPU", "", true), ("Vulkan", "Vulkan0", true)],
        );
        assert_eq!(preferred_device_name(&gpu).as_deref(), Some("Vulkan0"));
        assert_eq!(fallback_device_name("Vulkan0", &[gpu]), None);
    }

    #[test]
    fn amd_supports_hip_alias_with_vulkan_fallback() {
        let gpu = mock_gpu(
            "Advanced Micro Devices",
            vec![
                ("Vulkan", "Vulkan0", true),
                ("HIP", "HIP0", true),
            ],
        );
        assert_eq!(preferred_device_name(&gpu).as_deref(), Some("HIP0"));
        assert_eq!(
            fallback_device_name("HIP0", &[gpu]).as_deref(),
            Some("Vulkan0")
        );
    }

    #[test]
    fn nvidia_prefers_cuda_with_vulkan_fallback() {
        let gpu = mock_gpu(
            "NVIDIA",
            vec![
                ("Vulkan", "Vulkan0", true),
                ("CUDA", "CUDA0", true),
            ],
        );
        assert_eq!(preferred_device_name(&gpu).as_deref(), Some("CUDA0"));
        assert_eq!(
            fallback_device_name("CUDA0", &[gpu]).as_deref(),
            Some("Vulkan0")
        );
    }

    #[test]
    fn intel_prefers_sycl_with_vulkan_fallback() {
        let gpu = mock_gpu(
            "Intel",
            vec![
                ("Vulkan", "Vulkan0", true),
                ("SYCL", "SYCL0", true),
            ],
        );
        assert_eq!(preferred_device_name(&gpu).as_deref(), Some("SYCL0"));
        assert_eq!(
            fallback_device_name("SYCL0", &[gpu]).as_deref(),
            Some("Vulkan0")
        );
    }

    #[test]
    fn cpu_only_gpu_returns_no_preferred_device() {
        let gpu = mock_gpu("AMD", vec![("CPU", "", true)]);
        assert_eq!(preferred_device_name(&gpu), None);
        assert!(candidate_device_names(&gpu).is_empty());
    }
}
