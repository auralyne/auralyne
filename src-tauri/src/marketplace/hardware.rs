// Hardware snapshot for the compatibility engine.
// Wraps the existing system::detect_hardware() and maps its data into
// the marketplace's serializable HardwareSnapshot. No duplicated
// detection logic — partial detection stays partial (Option fields).

use crate::marketplace::types::{GpuInfo as MpGpu, HardwareSnapshot};
use crate::system::{self, GpuInfo as SysGpu};

pub fn snapshot() -> HardwareSnapshot {
    let profile = system::hardware::detect_hardware();
    HardwareSnapshot {
        os: profile.os,
        arch: profile.arch,
        cpu_name: if profile.cpu_name.is_empty() || profile.cpu_name == "Unknown CPU" {
            None
        } else {
            Some(profile.cpu_name)
        },
        cpu_threads: profile.cpu_threads as usize,
        total_ram_bytes: profile.total_ram_bytes,
        available_ram_bytes: profile.available_ram_bytes,
        gpus: profile.gpus.iter()
            .map(|g| map_gpu(g, profile.total_ram_bytes))
            .collect(),
        gpu_backend: detect_backend_hint(&profile.gpus),
    }
}

fn map_gpu(g: &SysGpu, total_ram: u64) -> MpGpu {
    MpGpu {
        name: g.name.clone(),
        vendor: g.vendor.clone(),
        dedicated_vram_bytes: g.dedicated_memory_bytes,
        shared_memory_bytes: g.shared_memory_bytes,
        usable_vram_bytes: effective_vram_bytes(g, total_ram),
    }
}

/// iGPU/APU detection: DXGI reports only the small BIOS carve-out as
/// "dedicated" VRAM for integrated graphics, while the GPU can also
/// address shared system memory. Covers the AMD Ryzen AI Max+ 395
/// (Radeon 8060S) mini-PCs — GMKtec EVO-X2, Minisforum MS-S1 MAX,
/// Corsair AI Workstation — as well as Intel Iris/Xe/Arc iGPUs and
/// AMD RDNA APU graphics (780M/890M…).
fn looks_integrated(name: &str, vendor: &str) -> bool {
    let n = name.to_lowercase();
    // Discrete markers win: "Radeon RX 7900", "Arc A770", GeForce…
    // are never integrated, whatever else the name contains.
    const DISCRETE: &[&str] = &[
        "geforce", "rtx", "gtx", "quadro", "nvidia",
        "radeon rx", "radeon pro", "radeon vii", "radeon hd",
        "instinct", "firepro", "radeon pro w",
        "arc a", "arc pro",
    ];
    if vendor.eq_ignore_ascii_case("nvidia") || DISCRETE.iter().any(|k| n.contains(k)) {
        return false;
    }
    const INTEGRATED: &[&str] = &[
        "graphics", "iris", "uhd", "hd graphics",
        "radeon(tm)", "radeon graphics",
        "8060s", "8050s", "890m", "880m", "780m", "760m", "740m",
        "660m", "610m", "570m", "560m", "550m", "530m",
        "vega", "adreno", "mali", "powervr", "apple gpu",
    ];
    INTEGRATED.iter().any(|k| n.contains(k))
}

/// VRAM usable for inference on this adapter.
/// Discrete GPUs → dedicated VRAM only.
/// iGPUs/APUs → dedicated + shared system memory, capped at total RAM
/// minus a ~4 GB reserve (the OS and apps still need memory).
fn effective_vram_bytes(g: &SysGpu, total_ram: u64) -> u64 {
    let ded = g.dedicated_memory_bytes;
    if g.is_software {
        return ded;
    }
    // Sanity cap: real iGPU carve-outs are small. If "dedicated" is
    // already large the adapter behaves like a discrete GPU.
    if ded > 16_000_000_000
        || !looks_integrated(&g.name, &g.vendor)
        || g.shared_memory_bytes <= ded
    {
        return ded;
    }
    ded.saturating_add(g.shared_memory_bytes)
        .min(total_ram.saturating_sub(4_000_000_000))
        .max(ded)
}

/// Best-effort backend hint. We can only say "cuda"/"metal"/"vulkan"
/// when the vendor is known; otherwise "unknown" — never invent.
fn detect_backend_hint(gpus: &[SysGpu]) -> String {
    let real: Vec<&SysGpu> = gpus.iter().filter(|g| !g.is_software).collect();
    if real.is_empty() {
        return "cpu".to_string();
    }
    let has_nvidia = real.iter().any(|g| g.vendor == "NVIDIA");
    let has_amd = real.iter().any(|g| g.vendor == "AMD");
    let has_intel = real.iter().any(|g| g.vendor == "Intel");
    #[cfg(target_os = "macos")]
    {
        let _ = (has_nvidia, has_amd, has_intel);
        return "metal".to_string();
    }
    #[cfg(target_os = "windows")]
    {
        if has_nvidia { return "cuda".to_string(); }
        if has_amd || has_intel { return "vulkan".to_string(); }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if has_nvidia { return "cuda".to_string(); }
        if has_amd { return "rocm".to_string(); }
        if has_intel { return "vulkan".to_string(); }
    }
    "unknown".to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::system::gpu::GpuInfo as SysGpu;

    fn sys_gpu(name: &str, vendor: &str, ded_gb: u64, shared_gb: u64) -> SysGpu {
        SysGpu {
            name: name.into(), vendor: vendor.into(),
            vendor_id: 0, device_id: 0, index: 0, is_software: false,
            dedicated_memory_bytes: ded_gb * 1_000_000_000,
            dedicated_system_memory_bytes: 0,
            shared_memory_bytes: shared_gb * 1_000_000_000,
        }
    }

    #[test]
    fn igpu_names_classified() {
        // Strix Halo mini-PCs (GMKtec EVO-X2, MS-S1 MAX, Corsair AI WS)
        assert!(looks_integrated("AMD Radeon 8060S Graphics", "AMD"));
        assert!(looks_integrated("AMD Radeon 8050S Graphics", "AMD"));
        assert!(looks_integrated("AMD Radeon(TM) Graphics", "AMD"));
        assert!(looks_integrated("AMD Radeon 890M", "AMD"));
        assert!(looks_integrated("Intel(R) Iris(R) Xe Graphics", "Intel"));
        assert!(looks_integrated("Intel(R) UHD Graphics 770", "Intel"));
        // Discrete GPUs must NOT be folded with shared memory
        assert!(!looks_integrated("AMD Radeon RX 7900 XTX", "AMD"));
        assert!(!looks_integrated("AMD Radeon PRO W7900", "AMD"));
        assert!(!looks_integrated("Intel Arc A770 Graphics", "Intel"));
        assert!(!looks_integrated("NVIDIA GeForce RTX 4070", "NVIDIA"));
        assert!(!looks_integrated("NVIDIA GeForce RTX 5060 Ti", "NVIDIA"));
    }

    #[test]
    fn strix_halo_usable_vram() {
        // 128 GB unified memory: ~2 GB carve-out + ~64 GB shared
        let g = sys_gpu("AMD Radeon 8060S Graphics", "AMD", 2, 64);
        assert_eq!(effective_vram_bytes(&g, 128 * 1_000_000_000), 66_000_000_000);
        // 64 GB machine: shared is smaller
        let g = sys_gpu("AMD Radeon 8060S Graphics", "AMD", 2, 32);
        assert_eq!(effective_vram_bytes(&g, 64 * 1_000_000_000), 34_000_000_000);
    }

    #[test]
    fn discrete_gpu_keeps_dedicated() {
        let g = sys_gpu("NVIDIA GeForce RTX 4070", "NVIDIA", 12, 32);
        assert_eq!(effective_vram_bytes(&g, 64 * 1_000_000_000), 12_000_000_000);
        let g = sys_gpu("AMD Radeon RX 7900 XTX", "AMD", 24, 32);
        assert_eq!(effective_vram_bytes(&g, 64 * 1_000_000_000), 24_000_000_000);
    }

    #[test]
    fn igpu_without_shared_falls_back() {
        // iGPU name but no shared memory reported → keep dedicated
        let g = sys_gpu("Intel(R) Iris(R) Xe Graphics", "Intel", 2, 0);
        assert_eq!(effective_vram_bytes(&g, 16 * 1_000_000_000), 2_000_000_000);
    }
}
