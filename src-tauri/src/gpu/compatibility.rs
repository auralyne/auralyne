// RuntimeCompatibilityService — maps physical GPUs to the runtimes
// llama.cpp can actually use on this machine, and resolves a user-facing
// DXGI placement into concrete `--device` names.
//
// Source of truth: `llama-server --list-devices` output, already probed by
// detection::query_llama_devices and merged into GpuDevice.runtimes.
use crate::gpu::types::{GpuDevice, GpuPlacement, PlacementMode, SplitMode};
use std::path::Path;

/// Pick the best llama.cpp device name for a physical GPU.
/// Preference: CUDA for NVIDIA, Vulkan for AMD/Intel, then first supported.
pub fn preferred_device_name(gpu: &GpuDevice) -> Option<String> {
    let usable: Vec<&crate::gpu::types::RuntimeSupport> = gpu
        .runtimes
        .iter()
        .filter(|r| r.supported && r.device_name.is_some())
        .collect();
    if usable.is_empty() {
        return None;
    }
    let vendor = gpu.vendor.to_lowercase();
    let want = if vendor.contains("nvidia") {
        "CUDA"
    } else if vendor.contains("amd") || vendor.contains("intel") {
        "Vulkan"
    } else {
        ""
    };
    if !want.is_empty() {
        if let Some(r) = usable.iter().find(|r| r.backend.eq_ignore_ascii_case(want)) {
            return r.device_name.clone();
        }
    }
    // fallback: first non-CPU runtime
    usable
        .iter()
        .find(|r| !r.backend.eq_ignore_ascii_case("CPU"))
        .or_else(|| usable.first())
        .and_then(|r| r.device_name.clone())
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
