// Hardware / platform profile used by the asset compatibility engine.
// Pro-level detection: full GPU inventory (discrete vs integrated), NVIDIA
// driver version + compute capability via nvidia-smi, official CUDA
// driver-floor tables, machine fingerprint for change detection.
use serde::{Deserialize, Serialize};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GpuInfo {
    pub name: String,
    /// "nvidia" | "amd" | "intel" | "apple" | "other"
    pub vendor: String,
    pub is_software: bool,
    /// Heuristic: integrated GPU (Intel iGPU, AMD APU, NVIDIA Tegra).
    /// Integrated GPUs are excluded from backend selection when a discrete
    /// GPU exists — CUDA cannot use them anyway and Vulkan may split badly.
    #[serde(default)]
    pub is_integrated: bool,
    #[serde(default)]
    pub vram_bytes: Option<u64>,
    /// NVIDIA driver version string when detectable ("580.65.06").
    #[serde(default)]
    pub driver_version: Option<String>,
    /// NVIDIA compute capability ("8.6" → sm_86), from nvidia-smi.
    /// Gates CUDA major selection: CUDA 13 dropped Pascal/Volta (sm_75+).
    #[serde(default)]
    pub compute_capability: Option<(u32, u32)>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HardwareProfile {
    pub platform: String,     // "windows" | "linux" | "macos"
    pub architecture: String, // "x64" | "arm64"
    /// Primary (first non-software) GPU vendor, kept for simple consumers.
    pub gpu_vendor: Option<String>,
    /// Full GPU inventory.
    #[serde(default)]
    pub gpus: Vec<GpuInfo>,
    /// Best (highest) NVIDIA driver version as (major, minor), e.g.
    /// (580, 65). None when no NVIDIA driver info is available.
    #[serde(default)]
    pub nvidia_driver: Option<(u32, u32)>,
    /// Stable fingerprint of (platform, arch, sorted GPU vendor+name set,
    /// NVIDIA driver version). Order-independent; changes trigger runtime
    /// re-evaluation. A driver update changes it on purpose — CUDA
    /// compatibility depends on the driver, not just the hardware.
    #[serde(default)]
    pub fingerprint: String,
    /// Backend preference ordered best-first for this machine.
    pub preferred_backends: Vec<String>,
}

pub fn current_platform() -> &'static str {
    if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    }
}

/// Normalize Rust target arch names to the vocabulary used by asset names.
pub fn current_arch() -> &'static str {
    match std::env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        other => other,
    }
}

fn normalize_vendor(raw: &str) -> &'static str {
    let v = raw.to_lowercase();
    if v.contains("nvidia") || v.contains("geforce") || v.contains("quadro") || v.contains("tesla") {
        "nvidia"
    } else if v.contains("amd") || v.contains("ati ") || v.contains("advanced micro") || v.contains("radeon") {
        "amd"
    } else if v.contains("intel") || v.contains("uhd graphics") || v.contains("iris") {
        "intel"
    } else if v.contains("apple") {
        "apple"
    } else {
        "other"
    }
}

/// Heuristic integrated-GPU detection from name + vendor + dedicated VRAM.
/// Conservative: only flags clear iGPU cases; a misclassified discrete GPU
/// would only lose backend preference, never break anything.
fn is_integrated(name: &str, vendor: &str, vram_bytes: Option<u64>) -> bool {
    let n = name.to_lowercase();
    match vendor {
        // Intel consumer dGPUs (Arc/A770) are rare; treat all Intel as iGPU.
        "intel" => true,
        "amd" => {
            // Discrete markers: "RX ", "Radeon HD", "R9 ", "R7 ", "FirePro",
            // "Instinct", "Radeon VII". Everything else with little/no
            // dedicated VRAM is an APU.
            let discrete_marker = n.contains("rx ")
                || n.contains("radeon hd")
                || n.contains("radeon r9")
                || n.contains("radeon r7")
                || n.contains("firepro")
                || n.contains("instinct")
                || n.contains("radeon vii")
                || n.contains("radeon pro");
            if discrete_marker {
                return false;
            }
            // No dedicated VRAM or a small carve-out (≤512 MiB, typical APU
            // allocation) → integrated. No modern discrete GPU is that small.
            vram_bytes.map(|v| v <= 512 * 1024 * 1024).unwrap_or(true)
        }
        "nvidia" => n.contains("tegra") || n.contains("shield"),
        _ => false,
    }
}

// ---------- nvidia-smi enrichment (all platforms) ----------

struct SmiGpu {
    name: String,
    driver_raw: Option<String>,
    cc: Option<(u32, u32)>,
    vram_mib: Option<u64>,
}

fn parse_version_tuple(s: &str) -> Option<(u32, u32)> {
    let mut it = s.trim().split(|c: char| c == '.' || c == '-' || c == ' ');
    let maj = it.next()?.parse::<u32>().ok()?;
    let min = it.next().and_then(|t| t.parse::<u32>().ok()).unwrap_or(0);
    Some((maj, min))
}

fn parse_cc(s: &str) -> Option<(u32, u32)> {
    parse_version_tuple(s)
}

/// Query `nvidia-smi --query-gpu=name,driver_version,compute_cap,memory.total`.
/// Works identically on Windows and Linux — gives driver + compute
/// capability that DXGI/sysfs cannot provide.
fn nvidia_smi_inventory() -> Vec<SmiGpu> {
    let mut cmd = std::process::Command::new("nvidia-smi");
    cmd.args([
        "--query-gpu=name,driver_version,compute_cap,memory.total",
        "--format=csv,noheader,nounits",
    ]);
    crate::core::shell::no_console(&mut cmd);
    let out = match cmd.output() {
        Ok(o) if o.status.success() => o,
        _ => return Vec::new(),
    };
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|line| {
            let cols: Vec<&str> = line.split(',').map(|s| s.trim()).collect();
            if cols.len() < 4 || cols[0].is_empty() {
                return None;
            }
            Some(SmiGpu {
                name: cols[0].to_string(),
                driver_raw: Some(cols[1].to_string()),
                cc: parse_cc(cols[2]),
                vram_mib: cols[3].parse::<u64>().ok(),
            })
        })
        .collect()
}

fn smi_name_matches(gpu_name: &str, smi_name: &str) -> bool {
    let a = gpu_name.to_lowercase();
    let b = smi_name.to_lowercase();
    a == b || a.contains(&b) || b.contains(&a)
}

/// Merge nvidia-smi rows into the DXGI/sysfs GPU list: fills driver,
/// compute capability and VRAM for NVIDIA GPUs, appends NVIDIA GPUs that
/// the OS-level enumeration missed.
fn enrich_with_smi(mut gpus: Vec<GpuInfo>) -> Vec<GpuInfo> {
    let smi = nvidia_smi_inventory();
    if smi.is_empty() {
        return gpus;
    }
    let mut used = vec![false; smi.len()];
    for g in gpus.iter_mut().filter(|g| g.vendor == "nvidia") {
        if let Some((i, row)) = smi
            .iter()
            .enumerate()
            .find(|(i, r)| !used[*i] && smi_name_matches(&g.name, &r.name))
        {
            used[i] = true;
            if g.driver_version.is_none() {
                g.driver_version = row.driver_raw.clone();
            }
            if g.compute_capability.is_none() {
                g.compute_capability = row.cc;
            }
            if g.vram_bytes.is_none() {
                g.vram_bytes = row.vram_mib.map(|m| m * 1024 * 1024);
            }
        }
    }
    // NVIDIA GPUs visible to nvidia-smi but missed by OS enumeration.
    for (i, row) in smi.iter().enumerate() {
        if used[i] {
            continue;
        }
        gpus.push(GpuInfo {
            name: row.name.clone(),
            vendor: "nvidia".to_string(),
            is_software: false,
            is_integrated: false,
            vram_bytes: row.vram_mib.map(|m| m * 1024 * 1024),
            driver_version: row.driver_raw.clone(),
            compute_capability: row.cc,
        });
    }
    gpus
}

// ---------- GPU detection ----------

#[cfg(windows)]
fn detect_gpus_windows() -> Vec<GpuInfo> {
    let mut gpus: Vec<GpuInfo> = crate::gpu::detection::detect_devices(None)
        .into_iter()
        .filter(|d| !d.is_software)
        .map(|d| {
            let vendor = normalize_vendor(&d.vendor).to_string();
            GpuInfo {
                is_integrated: is_integrated(&d.name, vendor.as_str(), Some(d.vram_total_bytes)),
                name: d.name,
                vendor,
                is_software: false,
                vram_bytes: Some(d.vram_total_bytes),
                driver_version: d.driver_version,
                compute_capability: None,
            }
        })
        .collect();
    gpus = enrich_with_smi(gpus);
    gpus
}

#[cfg(target_os = "linux")]
fn detect_gpus_linux() -> Vec<GpuInfo> {
    let mut gpus = Vec::new();
    // NVIDIA via nvidia-smi (name, memory, driver, compute capability).
    if let Ok(out) = std::process::Command::new("nvidia-smi")
        .args([
            "--query-gpu=name,memory.total,driver_version,compute_cap",
            "--format=csv,noheader,nounits",
        ])
        .output()
    {
        if out.status.success() {
            for line in String::from_utf8_lossy(&out.stdout).lines() {
                let cols: Vec<&str> = line.split(',').map(|s| s.trim()).collect();
                if cols.len() >= 4 {
                    let vram = cols[1].parse::<u64>().ok().map(|mib| mib * 1024 * 1024);
                    gpus.push(GpuInfo {
                        name: cols[0].to_string(),
                        vendor: "nvidia".to_string(),
                        is_software: false,
                        is_integrated: false,
                        vram_bytes: vram,
                        driver_version: Some(cols[2].to_string()),
                        compute_capability: parse_cc(cols[3]),
                    });
                }
            }
        }
    }
    // AMD/Intel via sysfs DRM vendor IDs (0x1002=AMD, 0x8086=Intel).
    if let Ok(entries) = std::fs::read_dir("/sys/class/drm") {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if !(name.starts_with("card") && !name.contains('-')) {
                continue;
            }
            let vendor_file = e.path().join("device/vendor");
            let Ok(v) = std::fs::read_to_string(&vendor_file) else { continue };
            let (vendor, integrated) = match v.trim() {
                "0x1002" | "0x1022" => ("amd", false),
                "0x8086" => ("intel", true),
                _ => continue,
            };
            let dev_name = std::fs::read_to_string(e.path().join("device/uevent"))
                .ok()
                .and_then(|u| {
                    u.lines()
                        .find(|l| l.starts_with("DRIVER="))
                        .map(|l| l[7..].to_string())
                })
                .unwrap_or_else(|| name.clone());
            if gpus.iter().any(|g| g.name == dev_name) {
                continue;
            }
            gpus.push(GpuInfo {
                name: dev_name,
                vendor: vendor.to_string(),
                is_software: false,
                is_integrated: integrated,
                vram_bytes: None,
                driver_version: None,
                compute_capability: None,
            });
        }
    }
    gpus
}

#[cfg(target_os = "macos")]
fn detect_gpus_macos() -> Vec<GpuInfo> {
    if let Ok(out) = std::process::Command::new("system_profiler")
        .args(["SPDisplaysDataType", "-json"])
        .output()
    {
        if out.status.success() {
            if let Ok(json) = serde_json::from_slice::<serde_json::Value>(&out.stdout) {
                let mut gpus = Vec::new();
                if let Some(list) = json["SPDisplaysDataType"].as_array() {
                    for item in list {
                        let name = item["sppci_model"]
                            .as_str()
                            .or_else(|| item["_name"].as_str())
                            .unwrap_or("Apple GPU")
                            .to_string();
                        gpus.push(GpuInfo {
                            name,
                            vendor: "apple".to_string(),
                            is_software: false,
                            is_integrated: false,
                            vram_bytes: item["spdisplays_vram"]
                                .as_str()
                                .and_then(|s| s.split_whitespace().next()?.parse::<u64>().ok())
                                .map(|v| v * 1024 * 1024),
                            driver_version: None,
                            compute_capability: None,
                        });
                    }
                }
                if !gpus.is_empty() {
                    return gpus;
                }
            }
        }
    }
    vec![GpuInfo {
        name: "Apple GPU".to_string(),
        vendor: "apple".to_string(),
        is_software: false,
        is_integrated: false,
        vram_bytes: None,
        driver_version: None,
        compute_capability: None,
    }]
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
fn detect_gpus_other() -> Vec<GpuInfo> {
    Vec::new()
}

pub fn detect_gpus() -> Vec<GpuInfo> {
    #[cfg(windows)]
    {
        detect_gpus_windows()
    }
    #[cfg(target_os = "linux")]
    {
        detect_gpus_linux()
    }
    #[cfg(target_os = "macos")]
    {
        detect_gpus_macos()
    }
    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
    {
        detect_gpus_other()
    }
}

/// Best (max) NVIDIA driver version across the inventory — detection data,
/// used both for the profile and by the asset compatibility engine.
pub(crate) fn best_nvidia_driver(gpus: &[GpuInfo]) -> Option<(u32, u32)> {
    gpus.iter()
        .filter(|g| g.vendor == "nvidia")
        .filter_map(|g| g.driver_version.as_deref().and_then(parse_version_tuple))
        .max()
}

// ---------- Backend preference (machine characterization) ----------

/// Best-effort check for whether the host has the companion ROCm/HIP
/// runtime libraries needed by non-self-contained `llama.cpp` ROCm builds.
/// - Windows: `ggml-org`'s `win-rocm-*.zip` omits `hipblas.dll`/`rocblas.dll`,
///   so check `HIP_PATH`, `ROCM_PATH`, `C:\Program Files\AMD\ROCm\*\bin`, or `PATH`.
/// - Linux: check `/dev/kfd` (ROCm kernel driver node).
pub fn has_rocm_runtime() -> bool {
    #[cfg(windows)]
    {
        for var in ["HIP_PATH", "ROCM_PATH"] {
            if let Ok(val) = std::env::var(var) {
                let p = std::path::Path::new(&val).join("bin").join("hipblas.dll");
                if p.is_file() {
                    return true;
                }
            }
        }
        if let Ok(entries) = std::fs::read_dir(r"C:\Program Files\AMD\ROCm") {
            for e in entries.flatten() {
                if e.path().join("bin").join("hipblas.dll").is_file() {
                    return true;
                }
            }
        }
        if let Ok(path_env) = std::env::var("PATH") {
            for dir in std::env::split_paths(&path_env) {
                if dir.join("hipblas.dll").is_file() {
                    return true;
                }
            }
        }
        false
    }
    #[cfg(target_os = "linux")]
    {
        std::path::Path::new("/dev/kfd").exists()
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        false
    }
}

/// Ordered backend preference from the GPU inventory:
/// - macOS → Metal (native) then CPU.
/// - No usable GPU → CPU only.
/// - The "usable" pool is discrete GPUs first; integrated GPUs are only
///   considered when no discrete GPU exists (hybrid laptops: an Intel iGPU
///   must not veto CUDA on the NVIDIA dGPU).
/// - All-NVIDIA pool → CUDA (driver/CC gated per asset), Vulkan, CPU.
/// - Discrete AMD pool → ROCm (when the host ROCm/HIP runtime is available,
///   gated by smoke test), Vulkan, CPU.
/// - Mixed vendors, AMD APUs, or Intel → Vulkan, CPU.
pub fn backend_preferences(profile: &HardwareProfile) -> Vec<String> {
    backend_preferences_with_rocm(profile, has_rocm_runtime())
}

pub(crate) fn backend_preferences_with_rocm(
    profile: &HardwareProfile,
    rocm_available: bool,
) -> Vec<String> {
    let physical: Vec<&GpuInfo> = profile.gpus.iter().filter(|g| !g.is_software).collect();
    match profile.platform.as_str() {
        "macos" => return vec!["metal".into(), "cpu".into()],
        _ => {}
    }
    if physical.is_empty() {
        return vec!["cpu".into()];
    }
    let discrete: Vec<&&GpuInfo> = physical.iter().filter(|g| !g.is_integrated).collect();
    let has_discrete = !discrete.is_empty();
    let pool: Vec<&&GpuInfo> = if !has_discrete {
        physical.iter().collect()
    } else {
        discrete
    };
    let vendors: std::collections::HashSet<&str> =
        pool.iter().map(|g| g.vendor.as_str()).collect();
    let has_nvidia = vendors.contains("nvidia");
    let has_amd = vendors.contains("amd");
    let has_other = vendors.iter().any(|v| *v != "nvidia" && *v != "amd" && *v != "other");
    let has_discrete_amd = has_discrete && has_amd;
    if has_nvidia && !has_amd && !has_other {
        vec!["cuda".into(), "vulkan".into(), "cpu".into()]
    } else if has_discrete_amd && !has_nvidia && !has_other && rocm_available {
        // Discrete AMD GPUs prefer ROCm/HIP when the host has the ROCm/HIP
        // runtime libraries AND the release passes the smoke test; otherwise
        // fall back automatically to Vulkan, then CPU.
        vec!["rocm".into(), "vulkan".into(), "cpu".into()]
    } else {
        vec!["vulkan".into(), "cpu".into()]
    }
}

/// Fingerprint covers platform + arch + the *set* of GPUs (vendor+name,
/// sorted → enumeration order irrelevant) + the NVIDIA driver version.
/// Driver updates change CUDA compatibility, so they must re-trigger
/// runtime re-evaluation and fingerprint-scoped asset rejections.
pub(crate) fn fingerprint(
    platform: &str,
    arch: &str,
    gpus: &[GpuInfo],
    nvidia_driver: Option<(u32, u32)>,
) -> String {
    let mut entries: Vec<String> = gpus
        .iter()
        .map(|g| format!("{}|{}", g.vendor, g.name))
        .collect();
    entries.sort();
    let mut h = DefaultHasher::new();
    (platform, arch, entries, nvidia_driver).hash(&mut h);
    format!("{:016x}", h.finish())
}

pub fn current_profile() -> HardwareProfile {
    let platform = current_platform().to_string();
    let architecture = current_arch().to_string();
    let gpus = detect_gpus();
    let gpu_vendor = gpus
        .iter()
        .find(|g| !g.is_software)
        .map(|g| g.vendor.clone());
    let nvidia_driver = best_nvidia_driver(&gpus);
    let mut profile = HardwareProfile {
        platform,
        architecture,
        gpu_vendor,
        gpus,
        nvidia_driver,
        fingerprint: String::new(),
        preferred_backends: Vec::new(),
    };
    profile.fingerprint = fingerprint(
        &profile.platform,
        &profile.architecture,
        &profile.gpus,
        profile.nvidia_driver,
    );
    profile.preferred_backends = backend_preferences(&profile);
    profile
}

// ---------- glibc gate (Linux) ----------

/// Minimum glibc required by official llama.cpp Linux binaries.
#[allow(dead_code)] // only referenced inside the linux cfg block
const MIN_GLIBC: (u32, u32) = (2, 35);

/// Parse `ldd --version` output → (major, minor).
#[cfg(target_os = "linux")]
fn parse_glibc(output: &str) -> Option<(u32, u32)> {
    for line in output.lines().take(4) {
        let mut nums = line.split_whitespace().filter_map(|t| {
            let t = t.trim_end_matches(|c: char| !c.is_ascii_digit() && c != '.');
            let mut it = t.split('.');
            match (it.next(), it.next()) {
                (Some(a), Some(b)) => a.parse::<u32>().ok().zip(b.parse::<u32>().ok()),
                _ => None,
            }
        });
        if let Some(v) = nums.next() {
            if v.0 >= 2 && v.1 < 100 {
                return Some(v);
            }
        }
    }
    None
}

/// On Linux, verify the system glibc meets the minimum required by the
/// official binaries. Non-Linux platforms always pass.
pub fn platform_compat_check() -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        let out = std::process::Command::new("ldd")
            .arg("--version")
            .output()
            .map_err(|e| format!("cannot run ldd --version: {}", e))?;
        let text = String::from_utf8_lossy(&out.stdout);
        let glibc = parse_glibc(&text).ok_or_else(|| {
            "could not determine glibc version (non-glibc system?)".to_string()
        })?;
        if glibc < MIN_GLIBC {
            return Err(format!(
                "glibc {}.{} is too old — llama.cpp binaries require >= {}.{}",
                glibc.0, glibc.1, MIN_GLIBC.0, MIN_GLIBC.1
            ));
        }
        crate::logging::log_info_backend(&format!(
            "[Runtime] platform check OK: linux glibc {}.{}",
            glibc.0, glibc.1
        ));
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = ();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gpu(vendor: &str, name: &str, integrated: bool, driver: Option<&str>, cc: Option<(u32, u32)>) -> GpuInfo {
        GpuInfo {
            name: name.into(),
            vendor: vendor.into(),
            is_software: false,
            is_integrated: integrated,
            vram_bytes: None,
            driver_version: driver.map(|s| s.to_string()),
            compute_capability: cc,
        }
    }

    fn prof(platform: &str, gpus: Vec<GpuInfo>) -> HardwareProfile {
        let nvidia_driver = best_nvidia_driver(&gpus);
        let mut p = HardwareProfile {
            platform: platform.into(),
            architecture: "x64".into(),
            gpu_vendor: gpus.first().map(|g| g.vendor.clone()),
            gpus,
            nvidia_driver,
            fingerprint: String::new(),
            preferred_backends: Vec::new(),
        };
        p.preferred_backends = backend_preferences(&p);
        p
    }

    #[test]
    fn backend_pref_all_nvidia_discrete() {
        let p = prof("windows", vec![
            gpu("nvidia", "RTX 4090", false, Some("580.65"), Some((8, 9))),
            gpu("nvidia", "RTX 3060", false, Some("580.65"), Some((8, 6))),
        ]);
        assert_eq!(p.preferred_backends[0], "cuda");
    }

    #[test]
    fn backend_pref_hybrid_igpu_plus_nvidia_dgpu() {
        // Laptop: Intel iGPU + NVIDIA dGPU → discrete pool = {nvidia} → cuda.
        let p = prof("windows", vec![
            gpu("intel", "Intel UHD Graphics", true, None, None),
            gpu("nvidia", "RTX 4060 Laptop", false, Some("581.57"), Some((8, 9))),
        ]);
        assert_eq!(p.preferred_backends[0], "cuda", "{:?}", p.preferred_backends);
    }

    #[test]
    fn backend_pref_mixed_discrete() {
        // NVIDIA dGPU + AMD dGPU → Vulkan is the only common backend.
        let p = prof("windows", vec![
            gpu("nvidia", "RTX 4070", false, Some("580.65"), Some((8, 9))),
            gpu("amd", "Radeon RX 7800 XT", false, None, None),
        ]);
        assert_eq!(p.preferred_backends[0], "vulkan");
    }

    #[test]
    fn backend_pref_integrated_only() {
        let p = prof("linux", vec![gpu("intel", "UHD 620", true, None, None)]);
        assert_eq!(p.preferred_backends[0], "vulkan");
    }

    #[test]
    fn backend_pref_no_gpu() {
        let p = prof("linux", Vec::new());
        assert_eq!(p.preferred_backends, vec!["cpu".to_string()]);
    }

    #[test]
    fn backend_pref_amd_apu_only() {
        // AMD APU "Radeon Graphics" with no discrete marker → integrated.
        let p = prof("windows", vec![gpu("amd", "AMD Radeon Graphics", true, None, None)]);
        assert_eq!(p.preferred_backends[0], "vulkan");
    }

    #[test]
    fn backend_pref_amd_discrete_prefers_rocm() {
        let p = prof(
            "windows",
            vec![gpu("amd", "AMD Radeon RX 9060 XT", false, None, None)],
        );
        assert_eq!(
            backend_preferences_with_rocm(&p, true),
            vec!["rocm".to_string(), "vulkan".to_string(), "cpu".to_string()]
        );
        assert_eq!(
            backend_preferences_with_rocm(&p, false),
            vec!["vulkan".to_string(), "cpu".to_string()]
        );
    }

    #[test]
    fn integrated_heuristic() {
        assert!(is_integrated("Intel UHD Graphics 620", "intel", Some(128 * 1024 * 1024)));
        assert!(is_integrated("AMD Radeon(TM) Graphics", "amd", Some(512 * 1024 * 1024)));
        assert!(!is_integrated("AMD Radeon RX 7900 XTX", "amd", Some(24 * 1024 * 1024 * 1024)));
        assert!(!is_integrated("NVIDIA GeForce RTX 4090", "nvidia", Some(24 * 1024 * 1024 * 1024)));
        assert!(is_integrated("NVIDIA Shield", "nvidia", None));
    }

    #[test]
    fn fingerprint_stability_and_semantics() {
        let g1 = gpu("nvidia", "RTX 4090", false, Some("580.65"), Some((8, 9)));
        let g2 = gpu("amd", "RX 7900 XTX", false, None, None);
        let drv = Some((580, 65));

        // Same inputs → identical fingerprint across calls (stable).
        assert_eq!(
            fingerprint("windows", "x64", &[g1.clone(), g2.clone()], drv),
            fingerprint("windows", "x64", &[g1.clone(), g2.clone()], drv)
        );
        // Enumeration ORDER must not matter (sorted internally).
        assert_eq!(
            fingerprint("windows", "x64", &[g1.clone(), g2.clone()], drv),
            fingerprint("windows", "x64", &[g2.clone(), g1.clone()], drv)
        );
        // GPU added → different.
        let g3 = gpu("intel", "UHD 770", true, None, None);
        assert_ne!(
            fingerprint("windows", "x64", &[g1.clone(), g2.clone()], drv),
            fingerprint("windows", "x64", &[g1.clone(), g2.clone(), g3], drv)
        );
        // GPU removed → different.
        assert_ne!(
            fingerprint("windows", "x64", &[g1.clone(), g2.clone()], drv),
            fingerprint("windows", "x64", &[g1.clone()], drv)
        );
        // Driver update → different (re-evaluation + rejection retry).
        assert_ne!(
            fingerprint("windows", "x64", &[g1.clone(), g2.clone()], drv),
            fingerprint("windows", "x64", &[g1.clone(), g2.clone()], Some((581, 57)))
        );
        // OS change → different.
        assert_ne!(
            fingerprint("windows", "x64", &[g1.clone(), g2.clone()], drv),
            fingerprint("linux", "x64", &[g1, g2], drv)
        );
    }
}
