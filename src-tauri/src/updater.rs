// Auralyne self-updater.
//
// On every startup (release builds only) we query the GitHub releases API
// for `auralyne/auralyne`. When a release carries a newer semver than the
// running build AND a Windows installer asset, the NSIS setup.exe is
// downloaded silently into the app-data update dir. Once downloaded, a
// `pending.json` marker is written: the next launch — or an explicit
// "Restart to install" from the UI — runs the installer with /S and
// relaunches the app.
//
// User data is never touched: the database, models, runtime and settings
// all live under `%LOCALAPPDATA%\Auralyne\data`, outside the install dir.
// Before installing, the current binaries are copied to a dated backup
// folder so the previous version can be restored manually.
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tauri::{AppHandle, Manager};

/// Releases live in the public auralyne/auralyne repo. Several assets may
/// ship per release (Windows exe + Linux packages) — pick_windows_asset
/// filters strictly for the Windows installer.
const UPDATE_REPO: &str = "auralyne/auralyne";
const EVENT: &str = "auralyne-update";

#[derive(Clone, Debug, Serialize)]
struct UpdateState {
    stage: &'static str, // checking | available | downloading | ready | uptodate | error | dismissed
    #[serde(skip_serializing_if = "Option::is_none")]
    version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tag: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    size: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    downloaded: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    total: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct PendingUpdate {
    version: String,
    tag: String,
    setup_path: PathBuf,
}

fn update_dir() -> Option<PathBuf> {
    dirs::data_local_dir().map(|d| d.join("Auralyne").join("update"))
}

fn state_path() -> Option<PathBuf> {
    update_dir().map(|d| d.join("state.json"))
}

fn pending_path() -> Option<PathBuf> {
    update_dir().map(|d| d.join("pending.json"))
}

fn repo() -> String {
    std::env::var("AURALYNE_UPDATE_REPO").unwrap_or_else(|_| UPDATE_REPO.to_string())
}

fn emit(app: &AppHandle, state: UpdateState) {
    if let Some(sp) = state_path() {
        let _ = std::fs::write(sp, serde_json::to_string(&state).unwrap_or_default());
    }
    let _ = app.emit_all(EVENT, &state);
}

/// Only genuine app releases may trigger a self-update. Content
/// channels share the repository (`models-*`, `mcps-*`, `skills-*`…)
/// and can carry semver-looking suffixes — they must never be picked
/// up as app updates. Accepted shapes: `vX.Y.Z`, `X.Y.Z`,
/// `app-vX.Y.Z`, `auralyne-vX.Y.Z`, `release-X.Y.Z`, plus the release
/// family prefixes `app-release-*` / `auralyne-release-*` (versioned
/// releases under one naming scheme — the app picks the highest
/// semver), plus the evergreen tags `auralyne`, `auralyne-release`
/// and `app` (no semver in the tag — the version is then read from
/// the installer asset name, the release title, or the publish date).
fn is_app_tag(tag: &str) -> bool {
    let t = tag.trim();
    if matches!(t, "auralyne" | "auralyne-release" | "app" | "app-release") {
        return true;
    }
    let mut rest = t
        .strip_prefix("app-")
        .or_else(|| t.strip_prefix("auralyne-"))
        .unwrap_or(t);
    // `auralyne-release-0.1.30` / `app-release-1.2.3` — the "release-"
    // infix is part of the naming scheme, not the version.
    if let Some(r) = rest.strip_prefix("release-") {
        rest = r;
    }
    let looks_semver = |s: &str| {
        s.starts_with(|c: char| c.is_ascii_digit())
            && s[1..].chars().next().map(|c| c == '.' || c.is_ascii_digit()).unwrap_or(false)
    };
    (rest.starts_with('v') && rest[1..].starts_with(|c: char| c.is_ascii_digit()))
        || looks_semver(rest)
}

fn parse_version(tag: &str) -> Option<(u64, u64, u64)> {
    // Tags may look like "v0.1.19", "auralyne-0.1.19" or "release-1.2.3" —
    // scan every digit run and return the first complete X.Y.Z triple.
    let b = tag.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if !b[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        // Parse "N(.N){2,}" starting here.
        let mut nums: Vec<u64> = Vec::new();
        let mut j = i;
        loop {
            let start = j;
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
            }
            if j == start {
                break;
            }
            let Ok(n) = tag[start..j].parse::<u64>() else { break };
            nums.push(n);
            if j < b.len() && b[j] == b'.' {
                j += 1;
                continue;
            }
            break;
        }
        if nums.len() >= 3 {
            return Some((nums[0], nums[1], nums[2]));
        }
        i = j.max(i + 1);
    }
    None
}

/// Strictly pick the Windows NSIS installer among release assets.
/// Linux/macOS assets (.AppImage, .deb, .rpm, .dmg, .tar.gz) and non-exe
/// files are rejected; MSI is accepted as a fallback but NSIS
/// (*-setup.exe) is preferred because it installs per-user and silent.
#[cfg(target_os = "windows")]
fn pick_windows_asset<'a>(
    assets: &'a [crate::runtime::github::GithubAsset],
) -> Option<&'a crate::runtime::github::GithubAsset> {
    let is_linux_or_mac = |n: &str| {
        let l = n.to_lowercase();
        l.contains("linux")
            || l.contains("appimage")
            || l.contains(".deb")
            || l.contains(".rpm")
            || l.contains(".dmg")
            || l.contains(".tar.gz")
            || l.contains("macos")
            || l.contains("mac-")
    };
    let is_win = |n: &str| {
        let l = n.to_lowercase();
        l.ends_with(".exe") && !is_linux_or_mac(&l)
    };
    // Prefer the NSIS setup bundle ("Auralyne_0.1.20_x64-setup.exe"),
    // and among setup candidates prefer the VERSIONED name over the
    // evergreen alias ("Auralyne-Setup.exe"): the versioned name feeds
    // parse_version fallbacks and — more importantly — gives each
    // release a unique download dest, so a stale .part can never be
    // resumed into a different build's installer.
    let is_setup = |a: &&crate::runtime::github::GithubAsset| {
        is_win(&a.name) && a.name.to_lowercase().contains("setup")
    };
    // Releases ship both x64 and ARM64 installers — never hand an
    // aarch64 binary to an x64 machine (it cannot run) or vice versa.
    let arch_ok = |n: &str| {
        let l = n.to_lowercase();
        if cfg!(target_arch = "aarch64") {
            l.contains("arm64") || l.contains("aarch64")
        } else {
            !l.contains("arm64") && !l.contains("aarch64")
        }
    };
    assets
        .iter()
        .filter(|a| is_setup(a) && arch_ok(&a.name))
        .find(|a| parse_version(&a.name).is_some())
        .or_else(|| assets.iter().find(|a| is_setup(a) && arch_ok(&a.name)))
        .or_else(|| {
            assets
                .iter()
                .find(|a| is_win(&a.name) && a.name.to_lowercase().contains("x64") && arch_ok(&a.name))
        })
        .or_else(|| assets.iter().find(|a| is_win(&a.name) && arch_ok(&a.name)))
}

fn current_version() -> (u64, u64, u64) {
    parse_version(env!("CARGO_PKG_VERSION")).unwrap_or((0, 0, 0))
}

// ---------- Linux install detection ----------

/// How the running app was installed on Linux — decides which release
/// asset can actually be applied without root.
#[cfg(target_os = "linux")]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum LinuxInstall {
    /// Running from an AppImage ($APPIMAGE set) — in-place file swap.
    AppImage,
    /// Running from a dpkg-owned .deb — needs pkexec + apt-get.
    Deb,
}

/// Single-quote a path for POSIX shell embedding.
#[cfg(target_os = "linux")]
fn sq(p: &std::path::Path) -> String {
    format!("'{}'", p.display().to_string().replace('\'', "'\\''"))
}

/// Probe the install context once per check. AppImage wins; otherwise a
/// dpkg-owned binary with pkexec available gets the .deb path. Sandboxed
/// or unpackaged installs (Flatpak, Snap, tarball, cargo run) return
/// None — no silent self-update is possible there.
#[cfg(target_os = "linux")]
fn linux_install_kind() -> Option<LinuxInstall> {
    if std::env::var_os("FLATPAK_ID").is_some() || std::env::var_os("SNAP").is_some() {
        return None;
    }
    if let Ok(img) = std::env::var("APPIMAGE") {
        if !img.is_empty() {
            return Some(LinuxInstall::AppImage);
        }
    }
    // dpkg-owned executable + polkit helper → deb self-update.
    let exe = std::env::current_exe().ok()?;
    let owned = std::process::Command::new("dpkg-query")
        .args(["-S"])
        .arg(&exe)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    let pkexec = ["/usr/bin/pkexec", "/bin/pkexec"]
        .iter()
        .any(|p| std::path::Path::new(p).exists());
    if owned && pkexec {
        return Some(LinuxInstall::Deb);
    }
    None
}

/// Pick the Linux asset matching the install kind: AppImage preferred
/// for AppImage installs, amd64 .deb for package installs.
#[cfg(target_os = "linux")]
fn pick_linux_asset<'a>(
    assets: &'a [crate::runtime::github::GithubAsset],
) -> Option<&'a crate::runtime::github::GithubAsset> {
    let kind = linux_install_kind()?;
    // Same arch guard as Windows: releases carry both x86_64 and
    // arm64/aarch64 packages — match the running architecture.
    let arch_ok = |n: &str| {
        let l = n.to_lowercase();
        if cfg!(target_arch = "aarch64") {
            l.contains("arm64") || l.contains("aarch64")
        } else {
            l.contains("x86_64") || l.contains("amd64") || l.contains("x64")
        }
    };
    match kind {
        LinuxInstall::AppImage => assets
            .iter()
            .filter(|a| {
                let l = a.name.to_lowercase();
                l.ends_with(".appimage") && arch_ok(&l)
            })
            .max_by_key(|a| a.size),
        LinuxInstall::Deb => assets
            .iter()
            .filter(|a| {
                let l = a.name.to_lowercase();
                l.ends_with(".deb") && arch_ok(&l)
            })
            .max_by_key(|a| a.size),
    }
}

/// Platform dispatch: Windows picks the NSIS installer, Linux picks
/// AppImage or .deb depending on how the app is installed, macOS picks
/// the zipped .app bundle.
#[cfg(target_os = "linux")]
fn pick_platform_asset<'a>(
    assets: &'a [crate::runtime::github::GithubAsset],
) -> Option<&'a crate::runtime::github::GithubAsset> {
    pick_linux_asset(assets)
}

#[cfg(target_os = "windows")]
fn pick_platform_asset<'a>(
    assets: &'a [crate::runtime::github::GithubAsset],
) -> Option<&'a crate::runtime::github::GithubAsset> {
    pick_windows_asset(assets)
}

/// macOS: the release ships `Auralyne_X.Y.Z_aarch64.app.zip` (zipped
/// .app bundle — directly applicable) next to a `.dmg` for manual
/// installs. The .zip is preferred because it can be swapped in place;
/// a .dmg would need hdiutil attach + drag-install and cannot be
/// applied silently.
#[cfg(target_os = "macos")]
fn pick_macos_asset<'a>(
    assets: &'a [crate::runtime::github::GithubAsset],
) -> Option<&'a crate::runtime::github::GithubAsset> {
    let l = |a: &&crate::runtime::github::GithubAsset| a.name.to_lowercase();
    // Releases are arm64-only for now — an x86_64 Mac must not be
    // offered an Apple-Silicon bundle it cannot run.
    let arch_ok = |n: &str| {
        let l = n.to_lowercase();
        if cfg!(target_arch = "aarch64") {
            l.contains("aarch64") || l.contains("arm64") || !l.contains("x86_64")
        } else {
            l.contains("x86_64") || l.contains("amd64") || l.contains("x64") || l.contains("universal")
        }
    };
    // Zipped .app is the only self-applicable payload.
    assets
        .iter()
        .filter(|a| l(a).ends_with(".app.zip") && arch_ok(&a.name))
        .max_by_key(|a| a.size)
        .or_else(|| {
            assets.iter().filter(|a| {
                let n = l(a);
                n.ends_with(".zip")
                    && arch_ok(&a.name)
                    && (n.contains("macos")
                        || n.contains("mac-os")
                        || n.contains("darwin")
                        || n.contains("aarch64")
                        || n.contains("arm64"))
            })
            .max_by_key(|a| a.size)
        })
}

#[cfg(target_os = "macos")]
fn pick_platform_asset<'a>(
    assets: &'a [crate::runtime::github::GithubAsset],
) -> Option<&'a crate::runtime::github::GithubAsset> {
    pick_macos_asset(assets)
}

#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
fn pick_platform_asset<'a>(
    _assets: &'a [crate::runtime::github::GithubAsset],
) -> Option<&'a crate::runtime::github::GithubAsset> {
    None
}

// ---------- Linux apply ----------

/// AppImage swap: copy the downloaded image next to the running one,
/// chmod +x, atomically rename over it (Linux lets you rename over a
/// running executable — the process keeps the old inode), then a
/// detached shell waits for our pid to die and execs the new image.
#[cfg(target_os = "linux")]
fn apply_appimage(new_image: &std::path::Path) -> Result<(), String> {
    if std::env::var_os("FLATPAK_ID").is_some() || std::env::var_os("SNAP").is_some() {
        return Err("self-update is not supported inside Flatpak/Snap".to_string());
    }
    let target = std::env::var_os("APPIMAGE")
        .map(std::path::PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or("not running from an AppImage ($APPIMAGE unset)")?;
    if !target.is_file() {
        return Err(format!("AppImage path missing: {}", target.display()));
    }
    // Refuse system/sandbox locations — a user-writable path is required.
    let ts = target.to_string_lossy();
    for prefix in ["/usr/", "/bin/", "/sbin/", "/lib/", "/lib64/", "/snap/", "/var/lib/flatpak/", "/run/"] {
        if ts.starts_with(prefix) {
            return Err(format!("refusing to replace system path {}", prefix));
        }
    }
    // A symlink would be replaced itself, not its target — refuse.
    if target
        .symlink_metadata()
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false)
    {
        return Err("AppImage path is a symlink — resolve it first".to_string());
    }
    let parent = target.parent().ok_or("AppImage has no parent dir")?;
    // Writability probe: the swap writes a sibling temp file.
    let probe = parent.join(format!(".auralyne-write-test-{}", std::process::id()));
    std::fs::write(&probe, b"").map_err(|e| {
        format!(
            "cannot write next to the AppImage (move it to a writable folder, e.g. ~/Applications): {}",
            e
        )
    })?;
    let _ = std::fs::remove_file(&probe);

    // Backup the previous image BEFORE the swap: a hard link keeps the
    // old inode reachable after the rename (free on the same fs).
    if let Some(local) = dirs::data_local_dir() {
        if let Some(fname) = target.file_name().map(|n| n.to_os_string()) {
            let backup = local
                .join("Auralyne")
                .join("backup")
                .join(env!("CARGO_PKG_VERSION"))
                .join(fname);
            if let Some(dir) = backup.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            if !backup.exists() {
                if std::fs::hard_link(&target, &backup).is_err() {
                    // Different filesystem — fall back to a real copy.
                    let _ = std::fs::copy(&target, &backup);
                }
            }
        }
    }

    // Stage the new image beside the target (same filesystem → atomic
    // rename), then swap.
    let staged = parent.join(format!(
        ".{}.new-{}",
        target
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "auralyne".to_string()),
        std::process::id()
    ));
    std::fs::copy(new_image, &staged).map_err(|e| format!("stage copy: {}", e))?;
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o755));
    }
    if let Err(e) = std::fs::rename(&staged, &target) {
        let _ = std::fs::remove_file(&staged);
        return Err(format!("replace AppImage: {}", e));
    }

    // Detached relauncher: wait for this pid to exit, then exec the new
    // AppImage. Orphaned to init when we exit — no setsid needed.
    let pid = std::process::id();
    let script = format!(
        "while kill -0 {} 2>/dev/null; do sleep 0.2; done; exec {}",
        pid,
        sq(&target)
    );
    std::process::Command::new("/bin/sh")
        .args(["-c", &script])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("relauncher spawn: {}", e))?;
    Ok(())
}

/// deb install: hand the package to pkexec/apt-get (polkit password
/// prompt), then relaunch the installed binary once we exit.
#[cfg(target_os = "linux")]
fn apply_deb(deb: &std::path::Path) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let pid = std::process::id();
    // Wait for exit → apt-get install the deb → relaunch (old or new
    // binary, whichever is on disk). `|| true` keeps the relaunch alive
    // when the user cancels the polkit prompt.
    let script = format!(
        "while kill -0 {} 2>/dev/null; do sleep 0.2; done; pkexec apt-get install -y --allow-downgrades {} || true; exec {}",
        pid,
        sq(deb),
        sq(&exe)
    );
    std::process::Command::new("/bin/sh")
        .args(["-c", &script])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("installer spawn: {}", e))?;
    Ok(())
}

/// Dispatch the pending payload to the right Linux installer.
#[cfg(target_os = "linux")]
fn apply_linux(pending: &PendingUpdate) -> Result<(), String> {
    let name = pending
        .setup_path
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if name.ends_with(".appimage") {
        apply_appimage(&pending.setup_path)
    } else if name.ends_with(".deb") {
        apply_deb(&pending.setup_path)
    } else {
        Err(format!("unsupported Linux package: {}", name))
    }
}

/// Hand off to the platform installer. Returns Err when the swap could
/// not be staged — caller must NOT exit in that case.
#[cfg(target_os = "linux")]
fn handoff_pending(pending: &PendingUpdate) -> Result<(), String> {
    let r = apply_linux(pending);
    if r.is_ok() {
        // Consume the marker only after a successful handoff — a failed
        // swap must not loop relaunches on every startup.
        if let Some(pp) = pending_path() {
            let _ = std::fs::remove_file(pp);
        }
    }
    r
}

#[cfg(target_os = "windows")]
fn handoff_pending(pending: &PendingUpdate) -> Result<(), String> {
    backup_install();
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    spawn_update_helper(&pending.setup_path, &exe)?;
    // Consume the marker: the detached helper owns the install now.
    // Leaving it re-triggers this handoff on EVERY launch — the app
    // exits, the helper relaunches it, pending is seen again, exit…
    // an infinite update loop that looks like a crash.
    if let Some(pp) = pending_path() {
        let _ = std::fs::remove_file(pp);
    }
    Ok(())
}

/// Recursively copy `src` into `dest` — the update fallback must be a
/// complete restore point, not just the top-level binaries. `skip` is
/// never copied (the backup dir itself can live inside the install dir
/// for per-user installs — recursing into it would never terminate).
// ---------- macOS apply ----------

/// Single-quote a path for POSIX shell embedding (macOS update script).
#[cfg(target_os = "macos")]
fn sq(p: &std::path::Path) -> String {
    format!("'{}'", p.display().to_string().replace('\'', "'\\''"))
}

/// Locate the `.app` bundle containing the running executable:
/// `…/Auralyne.app/Contents/MacOS/<bin>` → `…/Auralyne.app`.
#[cfg(target_os = "macos")]
fn current_app_bundle() -> Result<std::path::PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut dir = exe.parent();
    while let Some(d) = dir {
        if d.extension().map(|e| e == "app").unwrap_or(false) {
            return Ok(d.to_path_buf());
        }
        dir = d.parent();
    }
    Err("running executable is not inside a .app bundle".to_string())
}

/// macOS update: the payload is a zip containing `Auralyne.app`. A
/// detached shell waits for this process to exit, extracts the bundle
/// with `ditto`, swaps it next to the old one (kept as `.bak` for
/// manual restore), strips the quarantine xattr and relaunches with
/// `open`. The swap runs AFTER our exit — APFS happily renames a
/// running .app, but the new bundle must not be opened while the old
/// binary is still mapped.
#[cfg(target_os = "macos")]
fn apply_macos_app_zip(zip: &std::path::Path) -> Result<(), String> {
    let app = current_app_bundle()?;
    let pid = std::process::id();
    let zip = sq(zip);
    let app = sq(&app);
    let script = format!(
        "while kill -0 {pid} 2>/dev/null; do sleep 0.2; done; \
         TMP=$(mktemp -d /tmp/auralyne-update.XXXXXX) || exit 1; \
         ditto -x -k {zip} \"$TMP\" 2>/dev/null; \
         NEW=\"$TMP/Auralyne.app\"; \
         if [ -d \"$NEW\" ]; then \
           xattr -dr com.apple.quarantine \"$NEW\" 2>/dev/null; \
           BAK={app}.bak; \
           rm -rf \"$BAK\"; \
           if mv {app} \"$BAK\" 2>/dev/null; then \
             mv \"$NEW\" {app} 2>/dev/null || mv \"$BAK\" {app}; \
           fi; \
           if [ -d {app} ]; then open {app}; fi; \
         fi; \
         rm -rf \"$TMP\""
    );
    std::process::Command::new("/bin/sh")
        .args(["-c", &script])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("update script spawn: {}", e))?;
    Ok(())
}

/// Hand off to the macOS .app swap, then consume the pending marker —
/// same contract as the Linux/Windows handoffs.
#[cfg(target_os = "macos")]
fn handoff_pending(pending: &PendingUpdate) -> Result<(), String> {
    let r = apply_macos_app_zip(&pending.setup_path);
    if r.is_ok() {
        if let Some(pp) = pending_path() {
            let _ = std::fs::remove_file(pp);
        }
    }
    r
}

#[cfg(target_os = "windows")]
fn copy_dir_all(src: &std::path::Path, dest: &std::path::Path, skip: Option<&std::path::Path>) {
    let _ = std::fs::create_dir_all(dest);
    let Ok(entries) = std::fs::read_dir(src) else { return };
    for e in entries.flatten() {
        let p = e.path();
        if skip.map(|s| p == s).unwrap_or(false) {
            continue;
        }
        let target = dest.join(e.file_name());
        if p.is_dir() {
            copy_dir_all(&p, &target, skip);
        } else if p.is_file() {
            let _ = std::fs::copy(&p, &target);
        }
    }
}

/// Copy the running install's payload into a dated backup dir before an
/// update overwrites it — a fallback the user can restore by hand.
///
/// CRITICAL: only the installer payload is copied. For packaged builds
/// the install dir IS %LOCALAPPDATA%\Auralyne — it contains `data/`
/// (models, runtime, database — hundreds of GB), `update/` and `backup/`
/// itself. Recursing into those copied the user's entire model library
/// on every update (~100 GB, minutes of dead time that looked like a
/// crash) and nested old backups inside new ones. `tools/` holds
/// provisioned runtimes (ghidra/jdk/node/rea — ~1.6 GB) that the NSIS
/// installer never ships or touches: same skip, the copy must stay
/// small enough to finish before the window exits.
#[cfg(target_os = "windows")]
fn backup_install() {
    /// Top-level dirs that are NOT install payload.
    const SKIP_DIRS: [&str; 4] = ["data", "update", "backup", "tools"];

    let Ok(exe) = std::env::current_exe() else { return };
    let Some(install_dir) = exe.parent() else { return };
    let Some(local) = dirs::data_local_dir() else { return };
    let version = env!("CARGO_PKG_VERSION");
    let backup = local.join("Auralyne").join("backup").join(version);
    if backup.exists() {
        return;
    }
    let _ = std::fs::create_dir_all(&backup);
    let Ok(entries) = std::fs::read_dir(install_dir) else { return };
    for e in entries.flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().to_lowercase();
        let target = backup.join(e.file_name());
        if p.is_dir() {
            if SKIP_DIRS.contains(&name.as_str()) {
                continue;
            }
            copy_dir_all(&p, &target, None);
        } else if p.is_file() {
            let _ = std::fs::copy(&p, &target);
        }
    }
    crate::logging::log_info_backend(&format!(
        "[UPDATER] Backed up {} install to {:?}",
        version, backup
    ));
}

/// `current_exe()` can return a `\\?\` verbatim path that `cmd start`
/// and ShellExecute cannot parse (surfaces as a "cannot find //"
/// dialog). Strip the prefix — safe for ordinary local paths.
#[cfg(target_os = "windows")]
fn display_path(p: &std::path::Path) -> String {
    let s = p.display().to_string();
    if let Some(unc) = s.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{}", unc)
    } else {
        s.strip_prefix(r"\\?\").map(str::to_string).unwrap_or(s)
    }
}

/// Per-machine installs live under Program Files — the NSIS installer
/// needs elevation to overwrite binaries there, otherwise /S uninstalls
/// the old version and then fails to write the new one.
#[cfg(target_os = "windows")]
fn is_per_machine_install(exe: &str) -> bool {
    let l = exe.to_lowercase().replace('/', "\\");
    l.starts_with(r"c:\program files\") || l.starts_with(r"c:\program files (x86)\")
}

/// Launch the NSIS installer and get out of the way. The installer owns
/// the whole handoff: in silent mode it finds and kills a still-running
/// Auralyne.exe itself (CheckIfAppIsRunning → KillProcessCurrentUser),
/// installs, then .onInstSuccess sees /R and RunAsUser-relaunches the
/// NEW binary. Same contract as tauri-plugin-updater — no helper
/// script, no sleeps, no tasklist races (the old .bat failed because
/// `timeout` does not wait without a console and fixed delays race
/// process teardown).
#[cfg(target_os = "windows")]
fn spawn_update_helper(setup: &std::path::Path, exe: &std::path::Path) -> Result<(), String> {
    let setup = display_path(setup).replace('"', "");
    let exe = display_path(exe).replace('"', "");
    if is_per_machine_install(&exe) {
        // Elevated silent install via UAC prompt; /R relaunches the app.
        // If the user declines UAC the installer never runs and the old
        // install stays on disk.
        let ps_setup = setup.replace('\'', "''");
        let script = format!(
            "Start-Process -FilePath '{}' -ArgumentList '/S','/R' -Verb RunAs",
            ps_setup
        );
        std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", &script])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map_err(|e| format!("failed to spawn update helper: {}", e))?;
        return Ok(());
    }
    // Visible handoff: a small console window tells the user an update is
    // running while the app exits — previously the silent /S /R handoff
    // looked like a crash (frozen window, then nothing). `start /wait`
    // keeps the window open until the installer actually exits, so the
    // user sees the real end of the install; the setup process itself is
    // GUI-subsystem and detached, so closing this window early cannot
    // kill the install. /S still kills Auralyne.exe itself and /R
    // relaunches the new binary once done.
    let bat = std::env::temp_dir().join(format!("auralyne-update-{}.bat", std::process::id()));
    let script = format!(
        "@echo off\r\n\
         title Auralyne - mise a jour\r\n\
         echo Installation de la mise a jour Auralyne...\r\n\
         echo L'application va redemarrer automatiquement une fois terminee.\r\n\
         start \"\" /wait \"{}\" /S /R\r\n\
         (goto) 2>nul & del \"%~f0\"\r\n",
        setup
    );
    if let Err(e) = std::fs::write(&bat, script) {
        return Err(format!("failed to write update helper script: {}", e));
    }
    std::process::Command::new("cmd")
        .args(["/c", &display_path(&bat)])
        .spawn()
        .map_err(|e| format!("failed to spawn update helper: {}", e))?;
    Ok(())
}

/// Called at the very top of main(): if a downloaded update is pending,
/// back up the current binaries and hand off to the installer helper,
/// then exit before any UI or backend work starts.
pub fn maybe_apply_pending_update() {
    // Dev builds never self-update; the check is runtime (not cfg!) so the
    // whole update path still compiles — and stays warning-free — in debug.
    if cfg!(debug_assertions) {
        return;
    }
    {
        let Some(pending_file) = pending_path() else { return };
        let Ok(raw) = std::fs::read_to_string(&pending_file) else { return };
        let Ok(pending) = serde_json::from_str::<PendingUpdate>(&raw) else {
            let _ = std::fs::remove_file(&pending_file);
            return;
        };
        if !pending.setup_path.is_file() {
            let _ = std::fs::remove_file(&pending_file);
            return;
        }
        match handoff_pending(&pending) {
            Ok(()) => {
                // process::exit skips every Drop and the graceful
                // shutdown_llama_server path: a running llama-server
                // would survive as an orphan on :8080 running the OLD
                // runtime/API key. The next launch health-checks OK
                // against the zombie, then flaps into "llama.cpp
                // unreachable"/401 errors. Kill it by image name first —
                // same sweep stop_server uses.
                kill_llama_server_for_update();
                std::process::exit(0);
            }
            Err(e) => {
                crate::logging::log_error_backend(&format!("[UPDATER] pending update failed: {}", e));
                let _ = std::fs::remove_file(&pending_file);
            }
        }
    }
}

/// Image-name kill of llama-server — used before the update handoff
/// exits AND at startup to sweep orphans left by crashes or older
/// builds whose handoff skipped the graceful shutdown. Equivalent to
/// the fallback inside `LlamaClient::stop_server`.
pub(crate) fn kill_llama_server_for_update() {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        let _ = std::process::Command::new("taskkill")
            .args([
                "/F",
                "/IM",
                crate::core::llama_server_binary_name(),
                "/T",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
    }
    #[cfg(unix)]
    {
        let _ = std::process::Command::new("pkill")
            .args(["-x", crate::core::llama_server_binary_name()])
            .output();
    }
}

/// Kick off the startup update check in the background. Emits
/// `auralyne-update` events the frontend turns into the popup.
pub fn start_update_check(app: AppHandle) {
    if cfg!(debug_assertions) {
        return;
    }
    {
        tauri::async_runtime::spawn(async move {
            let dir = match update_dir() {
                Some(d) => d,
                None => return,
            };
            let _ = std::fs::create_dir_all(&dir);

            // Already downloaded and waiting? Surface it immediately.
            if let Some(p) = pending_path() {
                if let Ok(raw) = std::fs::read_to_string(&p) {
                    if let Ok(pending) = serde_json::from_str::<PendingUpdate>(&raw) {
                        if pending.setup_path.is_file() {
                            emit(
                                &app,
                                UpdateState {
                                    stage: "ready",
                                    version: Some(pending.version),
                                    tag: Some(pending.tag),
                                    size: std::fs::metadata(&pending.setup_path)
                                        .ok()
                                        .map(|m| m.len()),
                                    downloaded: None,
                                    total: None,
                                    error: None,
                                },
                            );
                            return;
                        }
                    }
                }
                let _ = std::fs::remove_file(&p);
            }

            emit(
                &app,
                UpdateState {
                    stage: "checking",
                    version: None,
                    tag: None,
                    size: None,
                    downloaded: None,
                    total: None,
                    error: None,
                },
            );

            let client = reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(20))
                .user_agent("Auralyne-Updater")
                .build()
                .unwrap_or_else(|_| reqwest::Client::new());

            // Several releases may be published at once — scan the recent
            // list and take the highest semver that beats this build.
            let url = format!(
                "https://api.github.com/repos/{}/releases?per_page=10",
                repo()
            );
            let resp = match client
                .get(&url)
                .header("Accept", "application/vnd.github+json")
                .header("X-GitHub-Api-Version", "2022-11-28")
                .send()
                .await
            {
                Ok(r) => r,
                Err(e) => {
                    emit(&app, UpdateState { stage: "error", version: None, tag: None, size: None, downloaded: None, total: None, error: Some(format!("update check: {}", e)) });
                    return;
                }
            };
            if !resp.status().is_success() {
                emit(&app, UpdateState { stage: "error", version: None, tag: None, size: None, downloaded: None, total: None, error: Some(format!("github status {}", resp.status())) });
                return;
            }
            let releases: Vec<crate::runtime::github::GithubRelease> = match resp.json().await {
                Ok(r) => r,
                Err(e) => {
                    emit(&app, UpdateState { stage: "error", version: None, tag: None, size: None, downloaded: None, total: None, error: Some(format!("release parse: {}", e)) });
                    return;
                }
            };

            let cur = current_version();
            let mut best: Option<(crate::runtime::github::GithubRelease, (u64, u64, u64))> = None;
            // Evergreen releases (`auralyne-release`, `auralyne`…) may
            // carry no semver at all — tag, asset names and title all
            // bare. Their publish date is the only freshness signal:
            // keep the newest one as a fallback candidate.
            let mut dateless: Option<(crate::runtime::github::GithubRelease, String)> = None;
            for rel in releases.into_iter().filter(|r| !r.draft && is_app_tag(&r.tag_name)) {
                // Version source order: tag ("v0.1.30"), then the
                // platform installer asset name (Tauri builds it as
                // "Auralyne_0.1.30_x64-setup.exe"), then the release
                // title — the last two cover evergreen tags like
                // `auralyne` that carry no semver themselves.
                let v = parse_version(&rel.tag_name)
                    .or_else(|| {
                        pick_platform_asset(&rel.assets)
                            .and_then(|a| parse_version(&a.name))
                    })
                    .or_else(|| rel.name.as_deref().and_then(parse_version));
                match v {
                    Some(v) => {
                        if v <= cur {
                            continue;
                        }
                        if best.as_ref().map(|(_, bv)| v > *bv).unwrap_or(true) {
                            best = Some((rel, v));
                        }
                    }
                    None => {
                        if let Some(ts) = rel.published_at.clone() {
                            if dateless
                                .as_ref()
                                .map(|(_, bt)| ts > *bt)
                                .unwrap_or(true)
                            {
                                dateless = Some((rel, ts));
                            }
                        }
                    }
                }
            }
            // Semver releases win. Otherwise fall back to the publish
            // date: a release edited after the marker we wrote last
            // time is a new build even without a version bump.
            let (release, version_label, dateless_ts) = match best {
                Some((rel, v)) => (
                    rel,
                    format!("v{}.{}.{}", v.0, v.1, v.2),
                    None,
                ),
                None => match dateless {
                    Some((rel, ts)) => {
                        (rel, ts.chars().take(10).collect::<String>(), Some(ts))
                    }
                    None => {
                        emit(&app, UpdateState { stage: "uptodate", version: None, tag: None, size: None, downloaded: None, total: None, error: None });
                        return;
                    }
                },
            };
            let Some(asset) = pick_platform_asset(&release.assets) else {
                emit(&app, UpdateState { stage: "uptodate", version: None, tag: None, size: None, downloaded: None, total: None, error: None });
                return;
            };
            if let Some(ts) = dateless_ts {
                // One prompt per release edit: mark as seen BEFORE
                // offering so a dismiss does not re-prompt every launch.
                // The next release edit bumps published_at and re-arms.
                let seen_path = dir.join("dateless_seen.txt");
                let seen = std::fs::read_to_string(&seen_path).unwrap_or_default();
                if ts.as_str() <= seen.trim() {
                    emit(&app, UpdateState { stage: "uptodate", version: None, tag: None, size: None, downloaded: None, total: None, error: None });
                    return;
                }
                let _ = std::fs::write(&seen_path, &ts);
            }

            emit(
                &app,
                UpdateState {
                    stage: "available",
                    version: Some(version_label.clone()),
                    tag: Some(release.tag_name.clone()),
                    size: Some(asset.size),
                    downloaded: None,
                    total: None,
                    error: None,
                },
            );

            // Versioned dest name: a leftover `.part` from a previous
            // release can never be Range-resumed into THIS build's
            // installer (the old shared "Auralyne-Setup.exe" name made
            // that corruption possible — size check alone wouldn't
            // catch a mid-file splice).
            let dest = dir.join(format!(
                "{}-{}",
                version_label.trim_start_matches('v'),
                asset.name
            ));
            let asset_url = asset.browser_download_url.clone();
            let asset_size = asset.size;
            let asset_digest = asset.digest.clone();
            let app_dl = app.clone();
            let tag_name = release.tag_name.clone();
            let dl_version = version_label.clone();
            let dl_tag = tag_name.clone();
            let result = crate::runtime::download::download_archive(
                &asset_url,
                &dest,
                asset_size,
                move |done, total| {
                    emit(
                        &app_dl,
                        UpdateState {
                            stage: "downloading",
                            version: Some(dl_version.clone()),
                            tag: Some(dl_tag.clone()),
                            size: Some(total),
                            downloaded: Some(done),
                            total: Some(total),
                            error: None,
                        },
                    );
                },
            )
            .await;

            match result {
                Ok(outcome) => {
                    // Cryptographic check when GitHub publishes a digest —
                    // the size check inside download_archive cannot detect
                    // a spliced/corrupt payload.
                    if let Err(e) =
                        crate::runtime::download::verify_digest(&outcome.path, asset_digest.as_deref())
                    {
                        let _ = std::fs::remove_file(&outcome.path);
                        emit(&app, UpdateState { stage: "error", version: None, tag: None, size: None, downloaded: None, total: None, error: Some(format!("integrity: {}", e)) });
                        return;
                    }
                    crate::logging::log_info_backend(&format!(
                        "[UPDATER] downloaded {} -> {} bytes, sha256 {}",
                        outcome.path.display(),
                        outcome.bytes,
                        outcome.sha256
                    ));
                    // Drop installers/partials left by previous releases —
                    // each version now owns a unique dest name.
                    if let Ok(rd) = std::fs::read_dir(&dir) {
                        for e in rd.flatten() {
                            let p = e.path();
                            if p == dest {
                                continue;
                            }
                            let ext = p.extension().map(|x| x.to_string_lossy().to_lowercase());
                            if matches!(ext.as_deref(), Some("exe") | Some("part") | Some("msi") | Some("zip") | Some("dmg")) {
                                let _ = std::fs::remove_file(&p);
                            }
                        }
                    }
                    // Persist the pending marker: next launch installs even
                    // if the user dismisses the popup.
                    if let Some(pp) = pending_path() {
                        let pending = PendingUpdate {
                            version: version_label.clone(),
                            tag: tag_name.clone(),
                            setup_path: dest.clone(),
                        };
                        let _ = std::fs::write(
                            &pp,
                            serde_json::to_string(&pending).unwrap_or_default(),
                        );
                    }
                    emit(
                        &app,
                        UpdateState {
                            stage: "ready",
                            version: Some(version_label),
                            tag: None,
                            size: Some(asset_size),
                            downloaded: None,
                            total: None,
                            error: None,
                        },
                    );
                }
                Err(e) => {
                    emit(&app, UpdateState { stage: "error", version: None, tag: None, size: None, downloaded: None, total: None, error: Some(e) });
                }
            }
        });
    }
}

/// UI command: current persisted update state (for late-joining frontend).
#[tauri::command]
pub fn app_update_status() -> serde_json::Value {
    if cfg!(debug_assertions) {
        return serde_json::json!({ "stage": "uptodate" });
    }
    {
        match state_path().and_then(|p| std::fs::read_to_string(p).ok()) {
            Some(raw) => serde_json::from_str::<serde_json::Value>(&raw)
                .unwrap_or_else(|_| serde_json::json!({ "stage": "uptodate" })),
            None => serde_json::json!({ "stage": "uptodate" }),
        }
    }
}

/// UI command: user chose "Restart to install" — hand off to the silent
/// installer now and exit.
#[tauri::command]
pub fn app_update_restart(app: AppHandle) -> Result<(), String> {
    if cfg!(debug_assertions) {
        return Err("updates are disabled in dev builds".to_string());
    }
    {
        let pending_file = pending_path().ok_or("no update dir")?;
        let raw = std::fs::read_to_string(&pending_file).map_err(|e| e.to_string())?;
        let pending: PendingUpdate = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
        if !pending.setup_path.is_file() {
            return Err("downloaded installer missing".to_string());
        }
        handoff_pending(&pending)?;
        // Give the helper a moment to spawn, then quit.
        std::thread::sleep(std::time::Duration::from_millis(300));
        app.exit(0);
        Ok(())
    }
}

/// UI command: user dismissed the popup. The pending marker stays, so the
/// update still applies on next launch.
#[tauri::command]
pub fn app_update_dismiss(app: AppHandle) {
    emit(
        &app,
        UpdateState {
            stage: "dismissed",
            version: None,
            tag: None,
            size: None,
            downloaded: None,
            total: None,
            error: None,
        },
    );
}
