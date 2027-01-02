//! Hardware profiling for media model selection.

use super::types::HardwareProfile;

/// Snapshot the machine the same way the rest of the app does:
/// GPU detection via `gpu::detection`, RAM/disk via sysinfo +
/// the downloader's free-space helper.
pub async fn detect_hardware(
    media_dir: &std::path::Path,
    llama_path: Option<&std::path::Path>,
) -> HardwareProfile {
    let mut hw = HardwareProfile::default();

    // GPU: reuse the shared detection stack (DXGI + vendor metrics).
    // `llama_path` enables ROCm build probing; media engines don't need
    // it, but passing it costs nothing and keeps behavior consistent.
    let devices = crate::gpu::detection::detect_devices(llama_path);
    if let Some(dev) = devices.iter().find(|d| !d.is_software) {
        hw.gpu_name = Some(dev.name.clone());
        hw.gpu_vendor = Some(dev.vendor.clone());
        hw.vram_total_mb = dev.vram_total_bytes / (1024 * 1024);
        hw.vram_free_mb = dev
            .vram_available_bytes
            .map(|b| b / (1024 * 1024))
            .unwrap_or(hw.vram_total_mb);
    } else if let Some(dev) = devices.first() {
        hw.gpu_name = Some(dev.name.clone());
        hw.gpu_vendor = Some(dev.vendor.clone());
    }
    hw.cpu_cores = std::thread::available_parallelism()
        .map(|n| n.get() as u32)
        .unwrap_or(4);

    // RAM.
    let mut sys = sysinfo::System::new();
    sys.refresh_memory();
    hw.ram_total_mb = sys.total_memory() / (1024 * 1024);
    hw.ram_free_mb = sys.available_memory() / (1024 * 1024);

    // Disk on the volume hosting the media dir.
    if let Some((avail, _mount)) = crate::core::free_space_for_path(media_dir) {
        hw.disk_free_mb = avail / (1024 * 1024);
    }

    // Apple Silicon unified memory: the GPU shares system RAM and can
    // typically use ~75% of it. When detection reports no discrete VRAM
    // (common on macOS), treat that budget as the usable GPU memory so
    // models score the Metal path instead of falling back to CPU.
    #[cfg(target_os = "macos")]
    if hw.vram_total_mb == 0 && hw.ram_total_mb > 0 {
        hw.vram_total_mb = hw.ram_total_mb * 3 / 4;
        hw.vram_free_mb = (hw.ram_free_mb * 3 / 4).min(hw.vram_total_mb);
    }

    // ROCm is only preferable when a HIP runtime is actually reachable —
    // the sd.cpp ROCm zip ships without hipblas/rocblas, so on hosts with
    // no ROCm SDK and no llama.cpp ROCm build Vulkan is the safe pick.
    let hip_available = !super::sdcpp::hip_runtime_dirs(
        llama_path,
        media_dir.parent().unwrap_or(media_dir),
    )
    .is_empty();
    hw.preferred_backend = preferred_backend(&hw, hip_available);
    hw.engine_supported = super::catalog::sdcpp_engine().is_some();
    hw
}

/// Live free RAM in MB with a fresh sysinfo refresh — used by the
/// early (pre-download) and post-yield resource gates.
pub fn ram_free_mb_now() -> u64 {
    let mut sys = sysinfo::System::new();
    sys.refresh_memory();
    sys.available_memory() / (1024 * 1024)
}

/// Resident memory of a process in MB (0 when the pid is gone).
pub fn process_rss_mb(pid: u32) -> u64 {
    let mut sys = sysinfo::System::new();
    sys.refresh_processes();
    sys.process(sysinfo::Pid::from_u32(pid))
        .map(|p| p.memory() / (1024 * 1024))
        .unwrap_or(0)
}

fn preferred_backend(hw: &HardwareProfile, hip_available: bool) -> Option<String> {
    let vendor = hw.gpu_vendor.as_deref().unwrap_or("").to_lowercase();
    let name = hw.gpu_name.as_deref().unwrap_or("").to_lowercase();
    if vendor.contains("nvidia")
        || name.contains("nvidia")
        || name.contains("geforce")
        || name.contains("rtx")
        || name.contains("gtx")
    {
        Some("cuda".into())
    } else if vendor.contains("amd") || name.contains("radeon") || name.contains("rx ") {
        // ROCm 10.1 covers RDNA3/RDNA4 (RX 7000/9000 series) and
        // Radeon Pro; older parts stay on Vulkan, which is the safer
        // default for everything else.
        let modern_amd = ["rx 7900", "rx 7800", "rx 7700", "rx 7600", "rx 7500",
                          "rx 6900", "rx 6800", "rx 6750", "rx 6700", "rx 6650",
                          "rx 6600", "rx 6500", "rx 6400", "rx 9070", "rx 9060",
                          "rx 9050", "radeon pro", "radeon vii", "mi100", "mi200", "mi300"]
            .iter()
            .any(|p| name.contains(p));
        if modern_amd && hip_available {
            Some("rocm".into())
        } else {
            Some("vulkan".into())
        }
    } else if cfg!(target_os = "macos") {
        Some("metal".into())
    } else if hw.vram_total_mb > 0 {
        Some("vulkan".into())
    } else {
        Some("cpu".into())
    }
}

/// Pick the sd.cpp EngineAsset matching this hardware's backend
/// preference, falling back to vulkan then cpu.
pub fn pick_engine_asset<'a>(
    engine: &'a super::types::EngineSpec,
    hw: &HardwareProfile,
) -> Option<&'a super::types::EngineAsset> {
    let pref = hw.preferred_backend.as_deref().unwrap_or("cpu");
    engine
        .assets
        .iter()
        .find(|a| a.backend == pref)
        .or_else(|| engine.assets.iter().find(|a| a.backend == "vulkan"))
        .or_else(|| engine.assets.iter().find(|a| a.backend == "cpu"))
        .or_else(|| engine.assets.first())
}
