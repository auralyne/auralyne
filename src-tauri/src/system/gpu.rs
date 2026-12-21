// GPU detection module for Windows
// Primary method: DXGI (IDXGIFactory1/EnumAdapters1 + IDXGIAdapter3::QueryVideoMemoryInfo).
// Win32_VideoController.AdapterRAM is intentionally NOT used: it is limited to 32 bits
// and reports wrong values for GPUs with more than ~4 GB of VRAM.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GpuInfo {
    pub name: String,
    pub vendor: String,
    pub vendor_id: u32,
    pub device_id: u32,
    /// DXGI enumeration index (stable within a session, used for memory queries)
    pub index: u32,
    /// True for software rasterizers (e.g. "Microsoft Basic Render Driver")
    pub is_software: bool,
    pub dedicated_memory_bytes: u64,
    pub dedicated_system_memory_bytes: u64,
    pub shared_memory_bytes: u64,
}

/// Dynamic per-adapter memory counters from IDXGIAdapter3::QueryVideoMemoryInfo.
/// All fields are Option: unavailable values are never invented.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GpuMemorySnapshot {
    pub gpu_index: u32,
    pub gpu_name: Option<String>,
    /// Budget mémoire alloué par Windows à ce GPU (peut dépasser la VRAM physique)
    pub budget_bytes: Option<u64>,
    /// Mémoire actuellement utilisée par TOUT le système sur cet adaptateur
    pub current_usage_bytes: Option<u64>,
    /// Mémoire disponible pour réservation
    pub available_for_reservation_bytes: Option<u64>,
    /// Mémoire actuellement réservée par les processus
    pub current_reservation_bytes: Option<u64>,
}

pub fn vendor_from_id(vendor_id: u32) -> &'static str {
    match vendor_id {
        0x10DE => "NVIDIA",
        0x1002 | 0x1022 => "AMD",
        0x8086 => "Intel",
        0x1414 => "Microsoft",
        _ => "Unknown",
    }
}

fn utf16_to_string(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

#[cfg(windows)]
pub fn detect_gpus() -> Vec<GpuInfo> {
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1};

    let mut gpus = Vec::new();

    unsafe {
        let factory: IDXGIFactory1 = match CreateDXGIFactory1() {
            Ok(f) => f,
            Err(_) => return gpus,
        };

        let mut adapter_index = 0u32;
        loop {
            let adapter = match factory.EnumAdapters1(adapter_index) {
                Ok(a) => a,
                Err(_) => break,
            };

            if let Ok(desc) = adapter.GetDesc1() {
                let name = utf16_to_string(&desc.Description);
                let vendor_id = desc.VendorId;
                let is_software = vendor_id == 0x1414
                    || name.to_lowercase().contains("basic render")
                    || name.to_lowercase().contains("microsoft basic");

                gpus.push(GpuInfo {
                    name,
                    vendor: vendor_from_id(vendor_id).to_string(),
                    vendor_id,
                    device_id: desc.DeviceId,
                    index: adapter_index,
                    is_software,
                    dedicated_memory_bytes: desc.DedicatedVideoMemory as u64,
                    dedicated_system_memory_bytes: desc.DedicatedSystemMemory as u64,
                    shared_memory_bytes: desc.SharedSystemMemory as u64,
                });
            }

            adapter_index += 1;
        }
    }

    gpus
}

/// Query per-adapter memory budgets for every DXGI adapter.
/// Returns one snapshot per enumerated adapter (matching `detect_gpus` order).
#[cfg(windows)]
pub fn query_gpu_memory() -> Vec<GpuMemorySnapshot> {
    use windows::core::Interface;
    use windows::Win32::Graphics::Dxgi::{
        CreateDXGIFactory1, IDXGIAdapter3, IDXGIFactory1, DXGI_MEMORY_SEGMENT_GROUP_LOCAL,
        DXGI_QUERY_VIDEO_MEMORY_INFO,
    };

    let mut snapshots = Vec::new();

    unsafe {
        let factory: IDXGIFactory1 = match CreateDXGIFactory1() {
            Ok(f) => f,
            Err(_) => return snapshots,
        };

        let mut adapter_index = 0u32;
        loop {
            let adapter = match factory.EnumAdapters1(adapter_index) {
                Ok(a) => a,
                Err(_) => break,
            };

            let gpu_name = adapter
                .GetDesc1()
                .ok()
                .map(|d| utf16_to_string(&d.Description));

            // IDXGIAdapter1 -> IDXGIAdapter3 via QueryInterface
            let mut snapshot = GpuMemorySnapshot {
                gpu_index: adapter_index,
                gpu_name,
                budget_bytes: None,
                current_usage_bytes: None,
                available_for_reservation_bytes: None,
                current_reservation_bytes: None,
            };

            if let Ok(adapter3) = adapter.cast::<IDXGIAdapter3>() {
                let mut info = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
                if adapter3
                    .QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &mut info)
                    .is_ok()
                {
                    snapshot.budget_bytes = Some(info.Budget as u64);
                    snapshot.current_usage_bytes = Some(info.CurrentUsage as u64);
                    snapshot.available_for_reservation_bytes =
                        Some(info.AvailableForReservation as u64);
                    snapshot.current_reservation_bytes = Some(info.CurrentReservation as u64);
                }
            }

            snapshots.push(snapshot);
            adapter_index += 1;
        }
    }

    snapshots
}

/// Try to match a device name reported by llama.cpp logs (e.g. "NVIDIA GeForce RTX 4070")
/// against DXGI-detected GPUs. Returns the DXGI adapter index when confident.
///
/// Matching rules (most to least confident):
/// 1. Exact case-insensitive name equality.
/// 2. One name fully contains the other (handles "NVIDIA GeForce RTX 4070" vs
///    "NVIDIA GeForce RTX 4070 12GB").
/// 3. All significant tokens of the shorter name appear in the longer one.
pub fn match_gpu_by_name(device_name: &str, gpus: &[GpuInfo]) -> Option<u32> {
    let needle = device_name.trim().to_lowercase();
    if needle.is_empty() {
        return None;
    }

    // Software adapters are never a valid llama.cpp target
    let candidates: Vec<&GpuInfo> = gpus.iter().filter(|g| !g.is_software).collect();
    if candidates.is_empty() {
        return None;
    }

    // 1. Exact match
    for gpu in &candidates {
        if gpu.name.trim().to_lowercase() == needle {
            return Some(gpu.index);
        }
    }

    // 2/3. Token-based containment
    let needle_tokens: Vec<&str> = needle
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| t.len() > 1)
        .collect();
    if needle_tokens.is_empty() {
        return None;
    }

    let mut best: Option<(&GpuInfo, usize)> = None;
    for gpu in &candidates {
        let hay = gpu.name.trim().to_lowercase();
        let hay_tokens: Vec<&str> = hay
            .split(|c: char| !c.is_alphanumeric())
            .filter(|t| t.len() > 1)
            .collect();

        let contained = needle_tokens
            .iter()
            .all(|t| hay_tokens.iter().any(|h| h == t) || hay.contains(*t));
        let reverse = hay_tokens
            .iter()
            .all(|t| needle_tokens.iter().any(|n| n == t) || needle.contains(*t));

        if contained || reverse {
            let score = needle_tokens.len().min(hay_tokens.len());
            if best.map_or(true, |(_, s)| score > s) {
                best = Some((gpu, score));
            }
        }
    }

    best.map(|(gpu, _)| gpu.index)
}

/// macOS: read a sysctl value as a trimmed string.
#[cfg(target_os = "macos")]
fn sysctl_string(key: &str) -> Option<String> {
    let out = std::process::Command::new("sysctl")
        .args(["-n", key]).output().ok()?;
    if !out.status.success() { return None; }
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if s.is_empty() { None } else { Some(s) }
}

#[cfg(target_os = "macos")]
fn sysctl_u64(key: &str) -> Option<u64> {
    sysctl_string(key)?.parse().ok()
}

/// Apple Silicon uses unified memory: the whole RAM pool is usable as
/// GPU memory (Metal). We report a single GPU whose dedicated VRAM
/// equals total RAM so the compatibility engine treats the Mac like a
/// PC with that much VRAM.
#[cfg(target_os = "macos")]
pub fn detect_gpus() -> Vec<GpuInfo> {
    let ram = sysctl_u64("hw.memsize").unwrap_or(0);
    if ram == 0 { return Vec::new(); }
    let chip = sysctl_string("machdep.cpu.brand_string")
        .or_else(|| sysctl_string("hw.model"))
        .unwrap_or_else(|| "Apple Silicon".to_string());
    vec![GpuInfo {
        name: format!("{} GPU", chip),
        vendor: "Apple".to_string(),
        vendor_id: 0,
        device_id: 0,
        index: 0,
        is_software: false,
        dedicated_memory_bytes: ram,
        dedicated_system_memory_bytes: 0,
        shared_memory_bytes: ram / 4,
    }]
}

/// Linux/BSD: run a command and return stdout as String on success.
#[cfg(all(unix, not(target_os = "macos")))]
fn run_stdout(program: &str, args: &[&str]) -> Option<String> {
    let out = std::process::Command::new(program).args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout);
    if s.trim().is_empty() { None } else { Some(s.into_owned()) }
}

/// NVIDIA GPUs via nvidia-smi — covers DGX Spark (GB10 Grace Blackwell,
/// aarch64 + CUDA) and regular CUDA Linux boxes. memory.total is
/// reported in MiB (nounits).
#[cfg(all(unix, not(target_os = "macos")))]
fn detect_nvidia_smi_gpus() -> Vec<GpuInfo> {
    let out = match run_stdout("nvidia-smi", &[
        "--query-gpu=name,memory.total",
        "--format=csv,noheader,nounits",
    ]) {
        Some(o) => o,
        None => return Vec::new(),
    };
    let mut gpus = Vec::new();
    for (i, line) in out.lines().enumerate() {
        let mut it = line.splitn(2, ',');
        let name = it.next().unwrap_or("").trim().to_string();
        let mem_mib: u64 = it.next()
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(0);
        if name.is_empty() {
            continue;
        }
        gpus.push(GpuInfo {
            name,
            vendor: "NVIDIA".to_string(),
            vendor_id: 0x10DE,
            device_id: 0,
            index: i as u32,
            is_software: false,
            dedicated_memory_bytes: mem_mib * 1_048_576,
            dedicated_system_memory_bytes: 0,
            shared_memory_bytes: 0,
        });
    }
    gpus
}

/// Best-effort sysfs DRM fallback (amdgpu/i915/nouveau…): name from
/// product_name when exposed, VRAM from mem_info_vram_total (amdgpu).
#[cfg(all(unix, not(target_os = "macos")))]
fn detect_drm_gpus() -> Vec<GpuInfo> {
    let mut gpus = Vec::new();
    let rd = match std::fs::read_dir("/sys/class/drm") {
        Ok(r) => r,
        Err(_) => return gpus,
    };
    let mut cards: Vec<String> = rd
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|n| n.starts_with("card") && !n.contains('-'))
        .collect();
    cards.sort();

    for card in cards {
        let dev = format!("/sys/class/drm/{}/device", card);
        let uevent = std::fs::read_to_string(format!("{}/uevent", dev)).unwrap_or_default();
        let driver = uevent.lines()
            .find_map(|l| l.strip_prefix("DRIVER="))
            .unwrap_or("").trim().to_string();
        let pci = uevent.lines()
            .find_map(|l| l.strip_prefix("PCI_ID="))
            .unwrap_or("").trim().to_string();
        if driver.is_empty() {
            continue;
        }
        let vendor_id = u32::from_str_radix(pci.split(':').next().unwrap_or("0"), 16)
            .unwrap_or(0);
        let name = std::fs::read_to_string(format!("{}/product_name", dev))
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("GPU ({})", driver));
        let vram = std::fs::read_to_string(format!("{}/mem_info_vram_total", dev))
            .ok()
            .and_then(|s| s.trim().parse::<u64>().ok())
            .unwrap_or(0);
        gpus.push(GpuInfo {
            name,
            vendor: vendor_from_id(vendor_id).to_string(),
            vendor_id,
            device_id: 0,
            index: gpus.len() as u32,
            is_software: driver == "vesa" || driver == "simpledrm",
            dedicated_memory_bytes: vram,
            dedicated_system_memory_bytes: 0,
            shared_memory_bytes: 0,
        });
    }
    gpus
}

/// Linux/BSD GPU detection. nvidia-smi first (DGX Spark GB10, CUDA
/// boxes), sysfs DRM as a best-effort fallback.
#[cfg(all(unix, not(target_os = "macos")))]
pub fn detect_gpus() -> Vec<GpuInfo> {
    let gpus = detect_nvidia_smi_gpus();
    if !gpus.is_empty() {
        return gpus;
    }
    detect_drm_gpus()
}

#[cfg(all(not(windows), not(target_os = "macos"), not(unix)))]
pub fn detect_gpus() -> Vec<GpuInfo> {
    // Fallback for exotic non-Windows, non-macOS, non-unix systems
    Vec::new()
}

/// Per-adapter memory budgets on Linux via nvidia-smi
/// (memory.total → budget, memory.used → current usage). Indices match
/// `detect_nvidia_smi_gpus` enumeration order.
#[cfg(all(unix, not(target_os = "macos")))]
pub fn query_gpu_memory() -> Vec<GpuMemorySnapshot> {
    let out = match run_stdout("nvidia-smi", &[
        "--query-gpu=name,memory.total,memory.used",
        "--format=csv,noheader,nounits",
    ]) {
        Some(o) => o,
        None => return Vec::new(),
    };
    out.lines().enumerate().filter_map(|(i, line)| {
        let mut it = line.split(',');
        let name = it.next()?.trim().to_string();
        let total_mib: u64 = it.next()?.trim().parse().ok()?;
        let used_mib: u64 = it.next().and_then(|v| v.trim().parse().ok()).unwrap_or(0);
        if name.is_empty() {
            return None;
        }
        Some(GpuMemorySnapshot {
            gpu_index: i as u32,
            gpu_name: Some(name),
            budget_bytes: Some(total_mib * 1_048_576),
            current_usage_bytes: Some(used_mib * 1_048_576),
            available_for_reservation_bytes: None,
            current_reservation_bytes: None,
        })
    }).collect()
}

/// macOS / Apple Silicon: unified memory means the whole RAM pool is
/// the GPU budget (same convention as `detect_gpus` above). There is
/// no public per-adapter VRAM counter — dynamic fields stay None
/// rather than invented values.
#[cfg(target_os = "macos")]
pub fn query_gpu_memory() -> Vec<GpuMemorySnapshot> {
    let ram = sysctl_u64("hw.memsize").unwrap_or(0);
    if ram == 0 {
        return Vec::new();
    }
    vec![GpuMemorySnapshot {
        gpu_index: 0,
        gpu_name: None,
        budget_bytes: Some(ram),
        current_usage_bytes: None,
        available_for_reservation_bytes: None,
        current_reservation_bytes: None,
    }]
}

#[cfg(all(not(windows), not(target_os = "macos"), not(unix)))]
pub fn query_gpu_memory() -> Vec<GpuMemorySnapshot> {
    Vec::new()
}
