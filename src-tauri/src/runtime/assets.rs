// Asset classification + compatibility engine.
// Classifies release asset names into (platform, arch, backend) without any
// hardcoded version list, then selects the best match for the machine.
use super::github::GithubAsset;
use super::hardware::HardwareProfile;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetClass {
    pub platform: String,  // windows | linux | macos
    pub arch: String,      // x64 | arm64
    pub backend: String,   // cpu | vulkan | cuda | metal | ...
    /// CUDA major.minor family when applicable ("13.1"), empty otherwise.
    pub backend_version: String,
}

/// Backends explicitly out of scope per spec.
const EXCLUDED_BACKENDS: &[&str] = &[
    "opencl", "sycl", "openvino", "musa", "cuda-arm",
];

fn norm_arch(tok: &str) -> Option<&'static str> {
    match tok {
        "x64" | "x86_64" | "amd64" | "win64" => Some("x64"),
        "arm64" | "aarch64" => Some("arm64"),
        _ => None,
    }
}

fn norm_os(tok: &str) -> Option<&'static str> {
    match tok {
        "win" | "windows" | "win64" | "win32" => Some("windows"),
        "linux" | "ubuntu" | "debian" | "fedora" | "opensuse" | "openeuler" => Some("linux"),
        "macos" | "osx" | "darwin" => Some("macos"),
        _ => None,
    }
}

/// Classify an asset filename. Returns None for sources, docs, non-runtime
/// files, excluded backends, or names we cannot classify reliably.
pub fn classify_asset(name: &str) -> Option<AssetClass> {
    let lower = name.to_lowercase();
    // Only archives are runtime distributions.
    if !(lower.ends_with(".zip") || lower.ends_with(".tar.gz") || lower.ends_with(".tgz")) {
        return None;
    }
    // Skip obvious non-runtime artifacts.
    if lower.contains("src") || lower.contains("source") {
        return None;
    }

    // Tokenize on '-' and '_' — release names look like
    // llama-b1234-bin-win-cuda-13.1-x64.zip.
    let stem = lower
        .trim_end_matches(".zip")
        .trim_end_matches(".tar.gz")
        .trim_end_matches(".tgz");
    // Keep '.' inside tokens so "cuda-13.1" survives as one version token.
    let tokens: Vec<&str> = stem.split(|c: char| c == '-' || c == '_').collect();

    let mut platform = None;
    let mut arch = None;
    let mut backend = None;
    let mut backend_version = String::new();
    let mut i = 0;
    while i < tokens.len() {
        let t = tokens[i];
        if platform.is_none() {
            if let Some(os) = norm_os(t) {
                platform = Some(os.to_string());
                i += 1;
                continue;
            }
        }
        if arch.is_none() {
            if let Some(a) = norm_arch(t) {
                arch = Some(a.to_string());
                i += 1;
                continue;
            }
        }
        match t {
            "cuda" => {
                backend = Some("cuda".to_string());
                // cuda-13.1 / cuda-13 / cuda12 style version capture
                if i + 1 < tokens.len() {
                    let nxt = tokens[i + 1];
                    if nxt.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false) {
                        backend_version = nxt.to_string();
                        i += 1;
                    }
                } else if t == "cuda" && tokens.get(i + 1) == Some(&"12") {
                    // handled above via digit check
                }
            }
            "rocm" | "hip" => {
                backend = Some("rocm".to_string());
                if i + 1 < tokens.len() {
                    let nxt = tokens[i + 1];
                    if nxt.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false) {
                        backend_version = nxt.to_string();
                        i += 1;
                    }
                }
            }
            "vulkan" | "metal" | "cpu" | "opencl" | "sycl" | "musa"
            | "openvino" | "android" | "ios" => {
                backend = Some(t.to_string());
            }
            _ => {}
        }
        i += 1;
    }

    // android/ios appear as OS tokens we don't map → platform stays None → rejected.
    let platform = platform?;
    let arch = arch?;
    let backend = backend.unwrap_or_else(|| "cpu".to_string());

    // Excluded backends and mobile platforms never match.
    if EXCLUDED_BACKENDS.contains(&backend.as_str()) {
        return None;
    }
    if platform == "linux" && name.to_lowercase().contains("openeuler") {
        return None;
    }

    // macOS assets typically have no explicit backend token → cpu is wrong;
    // llama.cpp macOS builds are Metal-capable. Treat bare macos archives as metal.
    let backend = if platform == "macos" && backend == "cpu" && !name.to_lowercase().contains("cpu") {
        "metal".to_string()
    } else {
        backend
    };

    Some(AssetClass {
        platform,
        arch,
        backend,
        backend_version,
    })
}

/// Score an asset class against the hardware profile. Higher is better.
/// Returns None when fundamentally incompatible (wrong OS/arch/backend scope).
// ---------- CUDA compatibility (official NVIDIA rules) ----------
//
// Model: each CUDA major family has a MINIMUM driver version; newer drivers
// run older CUDA (backward compatibility). Sources: CUDA Toolkit Release
// Notes, "Minimum Required Driver Version for CUDA Minor Version
// Compatibility". There is no CUDA 14 yet (latest family is 13.x, driver
// branches R580–R620); unknown majors are rejected, never guessed.
//
// Compute capability is evaluated PER GPU: a CUDA build is viable when at
// least one NVIDIA GPU meets the family's floor — llama.cpp enumerates
// devices itself and simply won't schedule work on incompatible ones.
// Floors: CUDA 11 → sm_35+, CUDA 12 → sm_50+ (Pascal), CUDA 13 → sm_75+
// (Turing; Pascal/Volta dropped).

/// (linux_min, windows_min) driver versions as (major, minor).
fn cuda_driver_floor(major: u32) -> Option<((u32, u32), (u32, u32))> {
    match major {
        11 => Some(((450, 80), (452, 39))),
        12 => Some(((525, 60), (527, 41))),
        13 => Some(((580, 0), (580, 0))),
        _ => None,
    }
}

fn cuda_cc_floor(major: u32) -> Option<(u32, u32)> {
    match major {
        11 => Some((3, 5)),
        12 => Some((5, 0)),
        13 => Some((7, 5)),
        _ => None,
    }
}

/// Can this machine run a llama.cpp CUDA build of the given major family?
/// `major == 0` means the asset name carried no version — treated as the
/// CUDA 12 floor (most conservative family llama.cpp still ships).
///
/// Rules:
/// - CUDA major must exist in the official table (no CUDA 14 yet).
/// - The best NVIDIA driver must meet the platform-specific minimum.
/// - AT LEAST ONE NVIDIA GPU with a known compute capability must meet the
///   family's floor. GPUs with unknown CC are ignored (not blocking); if
///   every NVIDIA GPU has unknown CC the driver floor alone decides and
///   the activation smoke test is the backstop.
pub(crate) fn cuda_family_supported(profile: &HardwareProfile, major: u32) -> bool {
    let major = if major == 0 { 12 } else { major };
    let Some((linux_min, win_min)) = cuda_driver_floor(major) else {
        return false;
    };
    let Some(cc_floor) = cuda_cc_floor(major) else {
        return false;
    };
    let driver = profile
        .nvidia_driver
        .or_else(|| super::hardware::best_nvidia_driver(&profile.gpus));
    let Some(driver) = driver else {
        return false; // NVIDIA GPU but driver unknown → CUDA unsafe.
    };
    let min = if profile.platform == "windows" { win_min } else { linux_min };
    if driver < min {
        return false;
    }
    // Per-GPU compute capability: viable if ANY NVIDIA GPU qualifies.
    let nvidia: Vec<&super::hardware::GpuInfo> = profile
        .gpus
        .iter()
        .filter(|g| g.vendor == "nvidia" && !g.is_software)
        .collect();
    let known_cc: Vec<(u32, u32)> = nvidia
        .iter()
        .filter_map(|g| g.compute_capability)
        .collect();
    if known_cc.is_empty() {
        return true; // no CC data → driver floor already passed.
    }
    known_cc.iter().any(|cc| *cc >= cc_floor)
}

fn score(class: &AssetClass, profile: &HardwareProfile) -> Option<u32> {
    if class.platform != profile.platform {
        return None;
    }
    if class.arch != profile.architecture {
        return None;
    }
    let pos = profile
        .preferred_backends
        .iter()
        .position(|b| backend_family(b) == backend_family(&class.backend))?;
    // CUDA assets are gated on official NVIDIA compatibility rules:
    // driver floor per CUDA major (platform-aware) + compute capability
    // floor (CUDA 13 dropped Pascal/Volta). Never select on name alone.
    if class.backend == "cuda" {
        let major = class
            .backend_version
            .split('.')
            .next()
            .and_then(|m| m.parse::<u32>().ok())
            .unwrap_or(0);
        if !cuda_family_supported(profile, major) {
            return None;
        }
    }
    // Base score: earlier preference = higher. Newer CUDA/ROCm family wins ties.
    let mut score = 1000u32.saturating_sub(pos as u32 * 100);
    if class.backend == "cuda" || class.backend == "rocm" {
        // Prefer the newest CUDA/ROCm major.minor available.
        score += cuda_version_score(&class.backend_version);
    }
    Some(score)
}

pub(crate) fn backend_family(b: &str) -> &str {
    match b {
        "cuda" => "cuda",
        "rocm" | "hip" => "rocm",
        "vulkan" => "vulkan",
        "metal" => "metal",
        _ => "cpu",
    }
}

fn cuda_version_score(v: &str) -> u32 {
    // "13.1" -> 1301-ish ordering by numeric parts.
    let mut n = 0u32;
    for part in v.split('.') {
        if let Ok(x) = part.parse::<u32>() {
            n = n * 100 + x.min(99);
        }
    }
    n
}

#[derive(Clone, Debug)]
pub struct SelectedAsset {
    pub asset: GithubAsset,
    pub class: AssetClass,
    pub score: u32,
}

/// cudart-* archives are CUDA runtime companions, not standalone runtimes.
fn is_cudart(name: &str) -> bool {
    name.to_lowercase().starts_with("cudart-")
}

/// Pick the best compatible asset from a release. Returns Err when no
/// compatible asset exists — caller keeps the current runtime.
/// cudart companions are excluded here; `find_companion` resolves them.
/// `rejected` holds asset ids that already failed the activation smoke
/// test on this machine — they are never re-downloaded.
pub fn select_asset<'a>(
    assets: &'a [GithubAsset],
    profile: &HardwareProfile,
    rejected: &std::collections::HashSet<u64>,
) -> Result<SelectedAsset, String> {
    let mut best: Option<SelectedAsset> = None;
    let mut saw_classified = false;
    for a in assets {
        if is_cudart(&a.name) || rejected.contains(&a.id) {
            continue;
        }
        // Sanity: a runtime archive must be a llama.cpp distribution.
        if !a.name.to_lowercase().contains("llama") {
            continue;
        }
        let Some(class) = classify_asset(&a.name) else { continue };
        saw_classified = true;
        if let Some(s) = score(&class, profile) {
            let cand = SelectedAsset {
                asset: a.clone(),
                class,
                score: s,
            };
            if best.as_ref().map(|b| cand.score > b.score).unwrap_or(true) {
                best = Some(cand);
            }
        }
    }
    best.ok_or_else(|| {
        if saw_classified {
            format!(
                "no compatible llama.cpp asset for {}/{}",
                profile.platform, profile.architecture
            )
        } else {
            "release contains no classifiable runtime assets".to_string()
        }
    })
}

/// Find the cudart companion archive matching a selected CUDA asset
/// (same platform/arch, same CUDA major version when specified).
/// Returns None for non-CUDA selections — no companion needed.
pub fn find_companion<'a>(
    assets: &'a [GithubAsset],
    selected: &SelectedAsset,
) -> Option<&'a GithubAsset> {
    if selected.class.backend != "cuda" {
        return None;
    }
    let want_major = selected
        .class
        .backend_version
        .split('.')
        .next()
        .unwrap_or("")
        .to_string();
    assets.iter().find(|a| {
        if !is_cudart(&a.name) {
            return false;
        }
        let Some(c) = classify_asset(&a.name) else { return false };
        if c.platform != selected.class.platform || c.arch != selected.class.arch {
            return false;
        }
        if want_major.is_empty() {
            return true;
        }
        c.backend_version
            .split('.')
            .next()
            .map(|m| m == want_major)
            .unwrap_or(false)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asset(name: &str) -> GithubAsset {
        GithubAsset {
            id: 1,
            name: name.to_string(),
            size: 0,
            digest: None,
            browser_download_url: String::new(),
        }
    }

    #[test]
    fn classify_common_names() {
        let c = classify_asset("llama-b7000-bin-win-vulkan-x64.zip").unwrap();
        assert_eq!(c.platform, "windows");
        assert_eq!(c.arch, "x64");
        assert_eq!(c.backend, "vulkan");

        let c = classify_asset("llama-b7000-bin-win-cuda-13.1-x64.zip").unwrap();
        assert_eq!(c.backend, "cuda");
        assert_eq!(c.backend_version, "13.1");

        let c = classify_asset("llama-b7000-bin-macos-arm64.zip").unwrap();
        assert_eq!(c.platform, "macos");
        assert_eq!(c.arch, "arm64");
        assert_eq!(c.backend, "metal");

        let c = classify_asset("llama-b7000-bin-ubuntu-x64.zip").unwrap();
        assert_eq!(c.platform, "linux");
        assert_eq!(c.backend, "cpu");

        let c = classify_asset("llama-b7000-bin-ubuntu-rocm-7.2-x64.zip").unwrap();
        assert_eq!(c.platform, "linux");
        assert_eq!(c.arch, "x64");
        assert_eq!(c.backend, "rocm");
        assert_eq!(c.backend_version, "7.2");

        let c = classify_asset("llama-b13801-bin-win-rocm-10.0-x64.zip").unwrap();
        assert_eq!(c.platform, "windows");
        assert_eq!(c.arch, "x64");
        assert_eq!(c.backend, "rocm");
        assert_eq!(c.backend_version, "10.0");

        assert!(classify_asset("llama-b7000-src.zip").is_none());
        assert!(classify_asset("llama-b7000-bin-android-arm64.zip").is_none());
    }

    fn gpu(vendor: &str, name: &str, driver: Option<&str>, cc: Option<(u32, u32)>) -> super::super::hardware::GpuInfo {
        super::super::hardware::GpuInfo {
            name: name.into(),
            vendor: vendor.into(),
            is_software: false,
            is_integrated: false,
            vram_bytes: None,
            driver_version: driver.map(|s| s.to_string()),
            compute_capability: cc,
        }
    }

    fn profile(platform: &str, arch: &str, backends: &[&str], gpus: Vec<super::super::hardware::GpuInfo>) -> HardwareProfile {
        HardwareProfile {
            platform: platform.into(),
            architecture: arch.into(),
            gpu_vendor: gpus.first().map(|g| g.vendor.clone()),
            nvidia_driver: super::super::hardware::best_nvidia_driver(&gpus),
            gpus,
            fingerprint: String::new(),
            preferred_backends: backends.iter().map(|s| s.to_string()).collect(),
        }
    }

    #[test]
    fn selects_best_backend() {
        let p = profile(
            "windows", "x64", &["cuda", "vulkan", "cpu"],
            vec![gpu("nvidia", "RTX 4090", Some("580.65.06"), Some((8, 9)))],
        );
        let assets = vec![
            asset("llama-b1-bin-win-cpu-x64.zip"),
            asset("llama-b1-bin-win-vulkan-x64.zip"),
            asset("llama-b1-bin-win-cuda-12.4-x64.zip"),
            asset("llama-b1-bin-win-cuda-13.1-x64.zip"),
            asset("llama-b1-bin-macos-arm64.zip"), // wrong OS
        ];
        let sel = select_asset(&assets, &p, &Default::default()).unwrap();
        assert!(sel.asset.name.contains("cuda-13.1"));
    }

    #[test]
    fn cuda_driver_floor_per_family() {
        // Driver 535 → CUDA 12 OK (Win min 527.41, Linux min 525.60),
        // CUDA 13 rejected (< 580).
        let p = profile(
            "windows", "x64", &["cuda", "vulkan", "cpu"],
            vec![gpu("nvidia", "GTX 1660", Some("535.104.05"), Some((7, 5)))],
        );
        let assets = vec![
            asset("llama-b1-bin-win-vulkan-x64.zip"),
            asset("llama-b1-bin-win-cuda-12.4-x64.zip"),
            asset("llama-b1-bin-win-cuda-13.1-x64.zip"),
        ];
        let sel = select_asset(&assets, &p, &Default::default()).unwrap();
        assert!(sel.asset.name.contains("cuda-12.4"), "got {}", sel.asset.name);

        // Windows driver exactly at the CUDA 12 floor is accepted.
        let p_floor = profile(
            "windows", "x64", &["cuda", "vulkan", "cpu"],
            vec![gpu("nvidia", "GTX 1060", Some("527.41"), Some((6, 1)))],
        );
        assert!(cuda_family_supported(&p_floor, 12));
        // …but one minor below is not.
        let p_below = profile(
            "windows", "x64", &["cuda", "vulkan", "cpu"],
            vec![gpu("nvidia", "GTX 1060", Some("527.40"), Some((6, 1)))],
        );
        assert!(!cuda_family_supported(&p_below, 12));
        // Linux floor differs: 525.60 works, 525.59 doesn't.
        let p_linux = profile(
            "linux", "x64", &["cuda", "vulkan", "cpu"],
            vec![gpu("nvidia", "GTX 1060", Some("525.60.13"), Some((6, 1)))],
        );
        assert!(cuda_family_supported(&p_linux, 12));
    }

    #[test]
    fn cuda13_requires_turing_plus() {
        // Pascal GPU (sm_61) + driver 580 → CUDA 13 must be rejected even
        // though the driver floor is met; Vulkan wins.
        let p = profile(
            "windows", "x64", &["cuda", "vulkan", "cpu"],
            vec![gpu("nvidia", "GTX 1080", Some("581.57"), Some((6, 1)))],
        );
        let assets = vec![
            asset("llama-b1-bin-win-vulkan-x64.zip"),
            asset("llama-b1-bin-win-cuda-12.4-x64.zip"),
            asset("llama-b1-bin-win-cuda-13.1-x64.zip"),
        ];
        let sel = select_asset(&assets, &p, &Default::default()).unwrap();
        // CUDA 12 still OK on Pascal → picks cuda-12.4 over vulkan.
        assert!(sel.asset.name.contains("cuda-12.4"), "got {}", sel.asset.name);

        // Turing (sm_75) + driver 580 → CUDA 13 allowed.
        let p2 = profile(
            "windows", "x64", &["cuda", "vulkan", "cpu"],
            vec![gpu("nvidia", "RTX 2060", Some("581.57"), Some((7, 5)))],
        );
        assert!(cuda_family_supported(&p2, 13));
        assert!(!cuda_family_supported(&p2, 14)); // no CUDA 14
    }

    #[test]
    fn unknown_driver_rejects_cuda() {
        let p = profile(
            "windows", "x64", &["cuda", "vulkan", "cpu"],
            vec![gpu("nvidia", "RTX 3060", None, None)],
        );
        let assets = vec![
            asset("llama-b1-bin-win-vulkan-x64.zip"),
            asset("llama-b1-bin-win-cuda-13.1-x64.zip"),
        ];
        let sel = select_asset(&assets, &p, &Default::default()).unwrap();
        assert!(sel.asset.name.contains("vulkan"), "got {}", sel.asset.name);
    }

    #[test]
    fn rejected_assets_are_skipped() {
        let p = profile(
            "windows", "x64", &["cuda", "vulkan", "cpu"],
            vec![gpu("nvidia", "RTX 4090", Some("580.65"), Some((8, 9)))],
        );
        let assets = vec![
            asset("llama-b1-bin-win-vulkan-x64.zip"),
            asset("llama-b1-bin-win-cuda-13.1-x64.zip"),
        ];
        // asset() gives id=1 to every asset — give distinct ids.
        let mut a1 = assets[0].clone();
        a1.id = 11;
        let mut a2 = assets[1].clone();
        a2.id = 22;
        let rejected: std::collections::HashSet<u64> = [22].into_iter().collect();
        let sel = select_asset(&[a1, a2], &p, &rejected).unwrap();
        assert!(sel.asset.name.contains("vulkan"), "got {}", sel.asset.name);
    }

    #[test]
    fn cuda_family_matrix() {
        // Windows driver floors.
        let mk = |drv: &str, cc: Option<(u32, u32)>| {
            profile("windows", "x64", &["cuda", "vulkan", "cpu"],
                vec![gpu("nvidia", "GPU", Some(drv), cc)])
        };
        assert!(cuda_family_supported(&mk("527.41", Some((6, 1))), 12));
        assert!(!cuda_family_supported(&mk("527.40", Some((6, 1))), 12));
        assert!(cuda_family_supported(&mk("580.65", Some((7, 5))), 13));
        assert!(!cuda_family_supported(&mk("579.99", Some((7, 5))), 13));
        // Pascal + CUDA 13 → rejected on compute capability.
        assert!(!cuda_family_supported(&mk("581.0", Some((6, 1))), 13));
        // Volta sm_70 also below Turing floor.
        assert!(!cuda_family_supported(&mk("581.0", Some((7, 0))), 13));
        // Unknown CC → driver floor alone decides.
        assert!(cuda_family_supported(&mk("581.0", None), 13));
        // CUDA 14 does not exist → always rejected.
        assert!(!cuda_family_supported(&mk("999.0", Some((12, 0))), 14));
        // Driver 620 (CUDA 13.5 branch) still cannot select a "cuda-14".
        assert!(cuda_family_supported(&mk("620.0", Some((12, 0))), 13));
        // No driver info → rejected.
        let p = profile("windows", "x64", &["cuda", "vulkan", "cpu"],
            vec![gpu("nvidia", "GPU", None, None)]);
        assert!(!cuda_family_supported(&p, 12));
        // Linux floor differs from Windows.
        let pl = profile("linux", "x64", &["cuda", "vulkan", "cpu"],
            vec![gpu("nvidia", "GPU", Some("525.60.13"), Some((6, 1)))]);
        assert!(cuda_family_supported(&pl, 12));
    }

    #[test]
    fn cuda_eval_per_gpu_not_all() {
        // Mixed NVIDIA generation: Pascal + Ada. CUDA 13 is viable because
        // the Ada GPU qualifies — llama.cpp schedules only compatible
        // devices. Requiring ALL GPUs would wrongly reject this machine.
        let p = profile("windows", "x64", &["cuda", "vulkan", "cpu"], vec![
            gpu("nvidia", "GTX 1080", Some("581.0"), Some((6, 1))),
            gpu("nvidia", "RTX 4090", Some("581.0"), Some((8, 9))),
        ]);
        assert!(cuda_family_supported(&p, 13));
        // …but with ONLY the Pascal GPU it is not.
        let p2 = profile("windows", "x64", &["cuda", "vulkan", "cpu"], vec![
            gpu("nvidia", "GTX 1080", Some("581.0"), Some((6, 1))),
        ]);
        assert!(!cuda_family_supported(&p2, 13));
    }

    #[test]
    fn falls_back_to_cpu() {
        let p = profile("linux", "arm64", &["vulkan", "cpu"], Vec::new());
        let assets = vec![asset("llama-b1-bin-ubuntu-x64.zip")]; // wrong arch
        assert!(select_asset(&assets, &p, &Default::default()).is_err());
    }
}
