//! Top-level windows and process identity, pure: the real backend reads the
//! raw values with EnumWindows, GetWindowThreadProcessId, IsWindowVisible,
//! IsIconic, DwmGetWindowAttribute (DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS),
//! GetClassNameW, EnumChildWindows (Store app frames only) and the process
//! image path, and hands them here. Process identity is pid plus creation
//! time (GetProcessTimes); a process counts as alive only while a zero-timeout
//! wait on its handle times out (win/probe.rs), never from its exit time.

use freefall_client_core::privacy::{TargetBinding, WindowInfo};

/// Which monitor streams a re-enumerated layout invalidates (#748), pure:
/// a stream (keyed by -(display index + 1)) survives only when its monitor
/// still exists at the same index with the same handle and rect. Handles
/// and rects arrive as plain values so this runs on any OS; the Windows
/// backend maps its HMONITOR/RECT pairs in and drops the returned keys.
pub fn stale_monitor_keys(old: &[(isize, [i32; 4])], new: &[(isize, [i32; 4])]) -> Vec<isize> {
    let mut stale = Vec::new();
    for (i, (handle, rect)) in old.iter().enumerate() {
        let survives = new.get(i).is_some_and(|(h, r)| h == handle && r == rect);
        if !survives {
            stale.push(-((i as isize) + 1));
        }
    }
    stale
}

/// A FILETIME (100 ns ticks since 1601) as one number: the process creation
/// time that pins a pid to one process instance.
pub fn filetime(low: u32, high: u32) -> u64 {
    ((high as u64) << 32) | low as u64
}

/// One top-level window as EnumWindows reports it, in z-order (topmost first).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RawWindow {
    /// HWND as an integer, so this stays OS-neutral.
    pub hwnd: isize,
    pub pid: u32,
    pub visible: bool,
    /// DWMWA_CLOAKED: on another virtual desktop, or a suspended UWP frame.
    pub cloaked: bool,
    pub iconic: bool,
    /// WS_EX_TOOLWINDOW without WS_EX_APPWINDOW (tooltips, floating palettes
    /// still count: they are the app's pixels; only invisible ones are dropped).
    pub tool: bool,
    /// DWMWA_EXTENDED_FRAME_BOUNDS: `[left, top, right, bottom]` in physical
    /// pixels, without the invisible resize borders.
    pub bounds: [i32; 4],
    /// GetClassNameW.
    pub class: String,
    /// A Store app frame's child windows as (class, pid, hwnd); empty otherwise.
    pub hosted: Vec<(String, u32, isize)>,
    /// The window's own process image is ApplicationFrameHost.exe (read only
    /// for windows of FRAME_HOST_CLASS).
    pub frame_host: bool,
}

/// The frame every Store (UWP) app is drawn in. It belongs to
/// ApplicationFrameHost.exe, which all Store apps share.
pub const FRAME_HOST_CLASS: &str = "ApplicationFrameWindow";
/// The Store app's own window inside that frame, owned by the app's process.
pub const CORE_WINDOW_CLASS: &str = "Windows.UI.Core.CoreWindow";
/// The process that draws every Store app frame.
pub const FRAME_HOST_IMAGE: &str = "ApplicationFrameHost.exe";

/// Top-level windows of the Windows shell that explorer.exe owns besides its
/// folder windows: the desktop (Progman, WorkerW), the taskbars, and the
/// desktop window's own class.
pub const SHELL_CLASSES: [&str; 5] = [
    "Progman",
    "WorkerW",
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
    "#32769",
];

/// The window class is one of the shell's desktop or taskbar windows.
pub fn is_shell_window(class: &str) -> bool {
    SHELL_CLASSES.contains(&class)
}

/// Window classes of a File Explorer folder window.
pub const FOLDER_CLASSES: [&str; 2] = ["CabinetWClass", "ExploreWClass"];

/// The windows UI Automation reads for a target, from its windows as
/// (hwnd, class) in the order given. File Explorer owns the desktop and the
/// taskbars too; reading those returns the desktop icons instead of the open
/// folder, so while the target has a folder window the shell's windows (and
/// any window whose class could not be read) are left out. Without a folder
/// window nothing changes, for File Explorer and every other app.
pub fn ax_windows(windows: &[(isize, &str)]) -> Vec<isize> {
    let folder = windows.iter().any(|(_, class)| FOLDER_CLASSES.contains(class));
    windows
        .iter()
        .filter(|(_, class)| !folder || !(class.is_empty() || is_shell_window(class)))
        .map(|(h, _)| *h)
        .collect()
}

/// The image path names the Store frame host (any folder, any case).
pub fn is_frame_host_image(image_path: &str) -> bool {
    image_path
        .rsplit(['\\', '/'])
        .next()
        .is_some_and(|f| f.eq_ignore_ascii_case(FRAME_HOST_IMAGE))
}

/// The app process a top-level window belongs to, and the window UI
/// Automation starts from. A Store app frame is attributed to the app's own
/// process through its CoreWindow child, so binding Calculator never binds
/// the frame host that draws every Store app. Only a window whose class is
/// the frame's *and* whose process is ApplicationFrameHost.exe is
/// re-attributed: any other program can register that class name. A frame
/// without that child (the app is suspended) stays with the frame host and
/// never matches a Store app target. (From public #75 by Kaviraj19.)
pub fn owner(w: &RawWindow) -> (u32, isize) {
    if w.class == FRAME_HOST_CLASS
        && w.frame_host
        && let Some((_, pid, hwnd)) = w
            .hosted
            .iter()
            .find(|(class, pid, _)| class == CORE_WINDOW_CLASS && *pid != w.pid)
    {
        return (*pid, *hwnd);
    }
    (w.pid, w.hwnd)
}

impl RawWindow {
    pub fn on_screen(&self) -> bool {
        self.visible
            && !self.cloaked
            && !self.iconic
            && self.bounds[2] > self.bounds[0]
            && self.bounds[3] > self.bounds[1]
    }
    pub fn rect(&self) -> [f64; 4] {
        let [l, t, r, b] = self.bounds;
        [l as f64, t as f64, (r - l) as f64, (b - t) as f64]
    }
}

/// Visible windows (not cloaked, not minimized) with their owning app
/// instance; windows whose process start time cannot be read are left out
/// (they can never match a binding). Order kept: topmost first.
pub fn window_infos(raws: &[RawWindow], start_time: &dyn Fn(u32) -> Option<u64>) -> Vec<(isize, WindowInfo)> {
    raws.iter()
        .filter(|w| w.visible)
        .filter_map(|w| {
            let (pid, _) = owner(w);
            let start_time = start_time(pid)?;
            Some((
                w.hwnd,
                WindowInfo {
                    owner: TargetBinding { pid, start_time },
                    rect: w.rect(),
                    on_screen: w.on_screen(),
                },
            ))
        })
        .collect()
}

/// The target's windows to capture in Private mode, bottom first (paint
/// order), so where two of its windows overlap the upper one wins.
pub fn paint_order(windows: &[(isize, WindowInfo)], binding: TargetBinding) -> Vec<(isize, [f64; 4])> {
    windows
        .iter()
        .rev()
        .filter(|(_, w)| w.owner == binding && w.on_screen)
        .map(|(h, w)| (*h, w.rect))
        .collect()
}

/// The first non-null window of `candidates` (focus, caret, active), else
/// `fallback` (the target's topmost window). Background keys go there.
pub fn first_window(candidates: &[isize], fallback: isize) -> isize {
    candidates.iter().copied().find(|h| *h != 0).unwrap_or(fallback)
}

/// `--private NAME`: the executable's file stem, case-insensitive
/// (`notepad`, `Notepad.exe` and a full path all match notepad.exe).
pub fn exe_matches(image_path: &str, name: &str) -> bool {
    let file = image_path.rsplit(['\\', '/']).next().unwrap_or(image_path);
    let stem = file
        .strip_suffix(".exe")
        .or_else(|| file.strip_suffix(".EXE"))
        .unwrap_or(file);
    let want = name.rsplit(['\\', '/']).next().unwrap_or(name);
    let want = want
        .strip_suffix(".exe")
        .or_else(|| want.strip_suffix(".EXE"))
        .unwrap_or(want);
    !want.is_empty() && stem.eq_ignore_ascii_case(want)
}

/// Pick the app instance for `--private NAME`: the process of the topmost
/// visible window whose executable matches. `image` answers the image path
/// of a pid (QueryFullProcessImageNameW).
pub fn find_target(
    windows: &[(isize, WindowInfo)],
    name: &str,
    image: &dyn Fn(u32) -> Option<String>,
) -> Result<TargetBinding, String> {
    if let Some(refused) = refusal(name) {
        return Err(refused);
    }
    windows
        .iter()
        .filter(|(_, w)| w.on_screen)
        .find(|(_, w)| image(w.owner.pid).is_some_and(|p| exe_matches(&p, name)))
        .map(|(_, w)| w.owner)
        .ok_or_else(|| {
            let missing = format!("no visible window of an app named {name:?}; start it first");
            // Windows Terminal draws cmd, PowerShell and every other console
            // program it hosts, so those have no window of their own and
            // `--private cmd` finds nothing (public #919). Binding Windows
            // Terminal instead would share every Terminal window and every
            // tab, other programs' included, so Private mode never does that
            // and the hint does not suggest it.
            let terminal = windows
                .iter()
                .any(|(_, w)| w.on_screen && image(w.owner.pid).is_some_and(|p| exe_matches(&p, TERMINAL)));
            if terminal && !exe_matches(name, TERMINAL) {
                let stem = name.rsplit(['\\', '/']).next().unwrap_or(name);
                format!(
                    "{missing}. If it runs in Windows Terminal, Private mode cannot share it: Windows \
                     Terminal shows it inside a window whose tabs can hold other programs. Start it in \
                     a console window of its own (conhost.exe {stem}) and try again"
                )
            } else {
                missing
            }
        })
}

/// The executable that hosts console programs on Windows 11 (public #919).
const TERMINAL: &str = "WindowsTerminal";

/// Names Private mode never binds, whatever is on screen: each one draws
/// windows that belong to other programs.
fn refusal(name: &str) -> Option<String> {
    // Windows Terminal holds many tabs, each running its own program, so
    // binding it could show or type into the wrong tab (public #919).
    if exe_matches(name, TERMINAL) {
        return Some(
            "Private mode cannot share Windows Terminal: its tabs can hold other programs, so \
             the agent could see or type into the wrong one. Start the shell in a console window \
             of its own (for example conhost.exe powershell) and name the shell instead (--private \
             powershell)"
                .to_string(),
        );
    }
    // ApplicationFrameHost draws the frame of every Store app. A frame whose
    // app cannot be read (suspended, starting) stays with it, so binding it
    // could share another Store app's window (public #1240).
    if exe_matches(name, FRAME_HOST_IMAGE) {
        return Some(
            "Private mode cannot share ApplicationFrameHost: it draws the frame of every Store \
             app, so the agent could see another app. Name the Store app itself instead (for \
             example Notepad or CalculatorApp)"
                .to_string(),
        );
    }
    None
}

/// The most windows a no-match report lists.
const MAX_CONSIDERED: usize = 40;
/// The most characters of a window title a no-match report shows.
const MAX_TITLE: usize = 60;

/// [`find_target`] over the raw window list. When no window matches, the
/// error lists the visible top-level windows that were considered (title,
/// process file name, and why each does not count), so a user can report
/// what Freefall saw (public #1240, #863). `title` reads a window's title
/// (GetWindowTextW); it is only called on that failure path.
pub fn find_target_in(
    raws: &[RawWindow],
    name: &str,
    start_time: &dyn Fn(u32) -> Option<u64>,
    image: &dyn Fn(u32) -> Option<String>,
    title: &dyn Fn(isize) -> String,
) -> Result<TargetBinding, String> {
    if let Some(refused) = refusal(name) {
        return Err(refused);
    }
    find_target(&window_infos(raws, start_time), name, image).map_err(|missing| {
        let lines = considered(raws, start_time, image, title);
        if lines.is_empty() {
            return format!("{missing}. No visible window was found at all");
        }
        format!(
            "{missing}. Windows considered (titles can name your files; edit them before sharing \
             this):\n{}",
            lines.join("\n")
        )
    })
}

/// One line per visible top-level window, topmost first: title, process
/// file name (never the folder), pid, and why it counts or not.
fn considered(
    raws: &[RawWindow],
    start_time: &dyn Fn(u32) -> Option<u64>,
    image: &dyn Fn(u32) -> Option<String>,
    title: &dyn Fn(isize) -> String,
) -> Vec<String> {
    let visible: Vec<&RawWindow> = raws.iter().filter(|w| w.visible).collect();
    let mut lines: Vec<String> = visible
        .iter()
        .take(MAX_CONSIDERED)
        .map(|w| {
            let (pid, _) = owner(w);
            let path = image(pid);
            let file = path
                .as_deref()
                .map(|p| p.rsplit(['\\', '/']).next().unwrap_or(p).to_string())
                .unwrap_or_else(|| "(process not readable)".to_string());
            let state = if start_time(pid).is_none() {
                "process not readable, so never matched"
            } else if w.class == FRAME_HOST_CLASS && w.frame_host && pid == w.pid {
                "Store app frame whose app was not found (suspended or starting)"
            } else if w.cloaked {
                "cloaked (another desktop, or a suspended Store app)"
            } else if w.iconic {
                "minimized"
            } else if !w.on_screen() {
                "zero size"
            } else {
                "on screen"
            };
            let t = title(w.hwnd);
            let mut shown: String = t.chars().take(MAX_TITLE).collect();
            if t.chars().count() > MAX_TITLE {
                shown.push('…');
            }
            format!("  {shown:?} {file} (pid {pid}): {state}")
        })
        .collect();
    if visible.len() > MAX_CONSIDERED {
        lines.push(format!("  … and {} more", visible.len() - MAX_CONSIDERED));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(hwnd: isize, pid: u32, bounds: [i32; 4]) -> RawWindow {
        RawWindow {
            hwnd,
            pid,
            visible: true,
            bounds,
            ..Default::default()
        }
    }

    #[test]
    fn filetime_joins_the_halves() {
        assert_eq!(filetime(0x0000_0001, 0x01DB_0000), 0x01DB_0000_0000_0001);
    }

    #[test]
    fn lists_visible_uncloaked_windows_with_their_instance() {
        let mut cloaked = raw(3, 20, [0, 0, 100, 100]);
        cloaked.cloaked = true;
        let mut minimized = raw(4, 10, [0, 0, 100, 100]);
        minimized.iconic = true;
        let mut hidden = raw(5, 10, [0, 0, 100, 100]);
        hidden.visible = false;
        let raws = [
            raw(1, 10, [100, 50, 500, 350]),
            raw(2, 99, [0, 0, 10, 10]),
            cloaked,
            minimized,
            hidden,
        ];
        let start = |pid: u32| (pid != 99).then_some(pid as u64 * 1000);
        let list = window_infos(&raws, &start);
        assert_eq!(list.len(), 3, "hidden and unreadable processes dropped: {list:?}");
        assert_eq!(
            list[0].1,
            WindowInfo {
                owner: TargetBinding {
                    pid: 10,
                    start_time: 10000
                },
                rect: [100.0, 50.0, 400.0, 300.0],
                on_screen: true
            }
        );
        assert!(!list[1].1.on_screen, "cloaked is not on screen");
        assert!(!list[2].1.on_screen, "minimized is not on screen");
    }

    #[test]
    fn a_store_app_frame_belongs_to_the_app_not_the_frame_host() {
        let mut frame = raw(1, 500, [0, 0, 300, 400]);
        frame.class = FRAME_HOST_CLASS.into();
        frame.frame_host = true;
        frame.hosted = vec![
            ("ApplicationFrameTitleBarWindow".into(), 500, 11),
            (CORE_WINDOW_CLASS.into(), 42, 12),
        ];
        assert_eq!(owner(&frame), (42, 12), "the app's process, read from its CoreWindow");
        // The class name alone is not enough: any program can register it.
        let mut imposter = frame.clone();
        imposter.frame_host = false;
        assert_eq!(
            owner(&imposter),
            (500, 1),
            "not ApplicationFrameHost.exe: never re-attributed"
        );
        let list = window_infos(&[frame.clone()], &|pid| Some(pid as u64));
        assert_eq!(
            (list[0].0, list[0].1.owner.pid),
            (1, 42),
            "the frame is listed (captured) as the app's window"
        );
        // Suspended: the CoreWindow is gone, the frame stays with the host.
        frame.hosted.truncate(1);
        assert_eq!(owner(&frame), (500, 1));
        // Only the frame class is re-attributed, never an ordinary window.
        let mut other = raw(2, 7, [0, 0, 1, 1]);
        other.hosted = vec![(CORE_WINDOW_CLASS.into(), 42, 12)];
        assert_eq!(owner(&other), (7, 2));
    }

    #[test]
    fn names_the_frame_host_image_in_any_folder_and_case() {
        assert!(is_frame_host_image(r"C:\Windows\System32\ApplicationFrameHost.exe"));
        assert!(is_frame_host_image(r"C:\WINDOWS\system32\applicationframehost.EXE"));
        // A look-alike name in a writable folder (not a user profile path, which the leak scan refuses).
        assert!(!is_frame_host_image(r"C:\Windows\Temp\ApplicationFrameHost.exe.evil"));
        assert!(!is_frame_host_image(r"C:\x\NotApplicationFrameHost.exe"));
        assert!(!is_frame_host_image(""));
    }

    #[test]
    fn binding_one_store_app_never_captures_another() {
        let frame = |hwnd, app_pid, core| RawWindow {
            class: FRAME_HOST_CLASS.into(),
            frame_host: true,
            hosted: vec![(CORE_WINDOW_CLASS.into(), app_pid, core)],
            ..raw(hwnd, 500, [0, 0, 100, 100])
        };
        let list = window_infos(&[frame(1, 42, 11), frame(2, 43, 12)], &|pid| Some(pid as u64));
        let calculator = TargetBinding {
            pid: 42,
            start_time: 42,
        };
        let order = paint_order(&list, calculator);
        assert_eq!(
            order.iter().map(|(h, _)| *h).collect::<Vec<_>>(),
            vec![1],
            "only Calculator's frame, not every Store app"
        );
        let host = TargetBinding {
            pid: 500,
            start_time: 500,
        };
        assert!(
            paint_order(&list, host).is_empty(),
            "the frame host owns no attributed frame"
        );
    }

    /// The desktop from public #1240: Store Notepad and Store Calculator,
    /// both drawn in frames that belong to ApplicationFrameHost (pid 500),
    /// a frame whose app is suspended, and a program that registers the
    /// frame's class name to pass for a Store app.
    fn store_desktop() -> Vec<RawWindow> {
        let frame = |hwnd, hosted: Vec<(String, u32, isize)>| RawWindow {
            class: FRAME_HOST_CLASS.into(),
            frame_host: true,
            hosted,
            ..raw(hwnd, 500, [0, 0, 400, 300])
        };
        let title_bar = ("ApplicationFrameTitleBarWindow".to_string(), 500, 90);
        vec![
            frame(1, vec![title_bar.clone(), (CORE_WINDOW_CLASS.into(), 42, 11)]),
            frame(2, vec![title_bar.clone(), (CORE_WINDOW_CLASS.into(), 43, 12)]),
            frame(3, vec![title_bar]),
            RawWindow {
                class: FRAME_HOST_CLASS.into(),
                hosted: vec![(CORE_WINDOW_CLASS.into(), 42, 11)],
                ..raw(4, 600, [0, 0, 400, 300])
            },
        ]
    }

    fn store_image(pid: u32) -> Option<String> {
        Some(
            match pid {
                500 => r"C:\Windows\System32\ApplicationFrameHost.exe",
                42 => r"C:\Program Files\WindowsApps\Microsoft.WindowsNotepad_8wekyb3d8bbwe\Notepad\Notepad.exe",
                43 => r"C:\Program Files\WindowsApps\Microsoft.WindowsCalculator_8wekyb3d8bbwe\CalculatorApp.exe",
                600 => r"C:\Tools\lookalike.exe",
                _ => return None,
            }
            .to_string(),
        )
    }

    #[test]
    fn store_notepad_is_found_through_the_frame_host_and_shares_only_its_frame() {
        let raws = store_desktop();
        let start = |pid: u32| Some(pid as u64 * 10);
        let notitle = |_| String::new();
        let notepad = find_target_in(&raws, "Notepad", &start, &store_image, &notitle).unwrap();
        assert_eq!(
            notepad,
            TargetBinding {
                pid: 42,
                start_time: 420
            },
            "the app, not the frame host"
        );
        // What Private mode captures: Notepad's frame only. Calculator's
        // frame, the suspended frame and the look-alike all belong to other
        // processes, although the look-alike hosts a CoreWindow of pid 42.
        let list = window_infos(&raws, &start);
        let shared: Vec<isize> = paint_order(&list, notepad).iter().map(|(h, _)| *h).collect();
        assert_eq!(shared, vec![1]);
        let calculator = find_target_in(&raws, "calculatorapp.exe", &start, &store_image, &notitle).unwrap();
        assert_eq!(calculator.pid, 43);
        let shared: Vec<isize> = paint_order(&list, calculator).iter().map(|(h, _)| *h).collect();
        assert_eq!(shared, vec![2]);
    }

    #[test]
    fn the_frame_host_itself_is_never_bound() {
        // Binding ApplicationFrameHost would share every frame it still
        // owns, such as another Store app's suspended or starting frame
        // (here window 3). Refused in any spelling, on screen or not.
        let raws = store_desktop();
        let start = |pid: u32| Some(pid as u64);
        for name in [
            "ApplicationFrameHost",
            "applicationframehost.EXE",
            r"C:\Windows\System32\ApplicationFrameHost.exe",
        ] {
            let e = find_target_in(&raws, name, &start, &store_image, &|_| String::new()).unwrap_err();
            assert!(e.contains("cannot share ApplicationFrameHost"), "{name}: {e}");
            assert!(!e.contains("Windows considered"), "a refusal lists nothing: {e}");
            let e = find_target(&window_infos(&raws, &start), name, &store_image).unwrap_err();
            assert!(e.contains("cannot share ApplicationFrameHost"), "{name}: {e}");
        }
    }

    #[test]
    fn no_match_lists_the_windows_considered() {
        let mut minimized = raw(5, 42, [0, 0, 400, 300]);
        minimized.iconic = true;
        let mut elsewhere = raw(6, 43, [0, 0, 400, 300]);
        elsewhere.cloaked = true;
        let mut hidden = raw(7, 44, [0, 0, 400, 300]);
        hidden.visible = false;
        let mut raws = store_desktop();
        raws.extend([minimized, elsewhere, hidden, raw(8, 77, [0, 0, 400, 300])]);
        // pid 77 (an elevated app, say) cannot be opened.
        let start = |pid: u32| (pid != 77).then_some(pid as u64);
        let title = |h: isize| match h {
            1 => "Untitled - Notepad".to_string(),
            5 => "notes.txt - Notepad".to_string(),
            8 => "x".repeat(100),
            _ => format!("window {h}"),
        };
        let e = find_target_in(&raws, "Word", &start, &store_image, &title).unwrap_err();
        assert!(
            e.starts_with("no visible window of an app named \"Word\"; start it first."),
            "{e}"
        );
        for line in [
            "  \"Untitled - Notepad\" Notepad.exe (pid 42): on screen",
            "  \"window 2\" CalculatorApp.exe (pid 43): on screen",
            "  \"window 3\" ApplicationFrameHost.exe (pid 500): Store app frame whose app was not found",
            "  \"window 4\" lookalike.exe (pid 600): on screen",
            "  \"notes.txt - Notepad\" Notepad.exe (pid 42): minimized",
            "  \"window 6\" CalculatorApp.exe (pid 43): cloaked",
        ] {
            assert!(e.contains(line), "missing {line:?} in:\n{e}");
        }
        assert!(!e.contains("window 7"), "hidden windows are not listed: {e}");
        assert!(
            e.contains(&format!(
                "  \"{}…\" (process not readable) (pid 77): process not readable",
                "x".repeat(60)
            )),
            "{e}"
        );
        assert!(!e.contains("WindowsApps"), "file names only, never folders: {e}");
        // Long lists are cut.
        let many: Vec<RawWindow> = (1..=50).map(|h| raw(h, 9, [0, 0, 1, 1])).collect();
        let e = find_target_in(&many, "Word", &start, &|_| None, &|_| String::new()).unwrap_err();
        assert_eq!(e.lines().count(), 1 + MAX_CONSIDERED + 1, "{e}");
        assert!(e.ends_with("  … and 10 more"), "{e}");
        let e = find_target_in(&[], "Word", &start, &store_image, &title).unwrap_err();
        assert!(e.ends_with("No visible window was found at all"), "{e}");
    }

    #[test]
    fn private_mode_paints_only_the_target_bottom_first() {
        let me = TargetBinding { pid: 10, start_time: 1 };
        let other = TargetBinding { pid: 11, start_time: 1 };
        let reused = TargetBinding { pid: 10, start_time: 2 };
        let w = |owner, x| WindowInfo {
            owner,
            rect: [x, 0.0, 10.0, 10.0],
            on_screen: true,
        };
        let list = vec![
            (1, w(me, 1.0)),
            (2, w(other, 2.0)),
            (3, w(reused, 3.0)),
            (4, w(me, 4.0)),
        ];
        assert_eq!(
            paint_order(&list, me),
            vec![(4, [4.0, 0.0, 10.0, 10.0]), (1, [1.0, 0.0, 10.0, 10.0])]
        );
    }

    #[test]
    fn keys_go_to_the_focus_then_caret_then_active_window() {
        assert_eq!(first_window(&[7, 8, 9], 1), 7);
        assert_eq!(
            first_window(&[0, 8, 9], 1),
            8,
            "no focus (app in the background): the caret's window"
        );
        assert_eq!(first_window(&[0, 0, 9], 1), 9);
        assert_eq!(first_window(&[0, 0, 0], 1), 1, "the topmost window last");
    }

    #[test]
    fn finds_the_target_by_executable_name() {
        assert!(exe_matches(r"C:\Windows\System32\notepad.exe", "Notepad"));
        assert!(exe_matches(r"C:\x\freefall-fixture.exe", "freefall-fixture.exe"));
        assert!(!exe_matches(r"C:\x\notepad++.exe", "notepad"));
        assert!(!exe_matches(r"C:\x\a.exe", ""));
        let a = TargetBinding { pid: 1, start_time: 5 };
        let b = TargetBinding { pid: 2, start_time: 6 };
        let w = |owner, on_screen| WindowInfo {
            owner,
            rect: [0.0, 0.0, 1.0, 1.0],
            on_screen,
        };
        let list = vec![(1, w(a, false)), (2, w(b, true)), (3, w(a, true))];
        let image = |pid: u32| {
            Some(if pid == 1 {
                r"C:\a\notepad.exe".to_string()
            } else {
                r"C:\b\calc.exe".to_string()
            })
        };
        assert_eq!(find_target(&list, "notepad", &image).unwrap(), a);
        assert!(
            find_target(&list, "word", &image)
                .unwrap_err()
                .ends_with("start it first")
        );
    }

    #[test]
    fn a_console_program_in_windows_terminal_is_never_bound_to_the_terminal() {
        // public #919, Windows 11: `--private cmd` and `--private powershell`
        // found nothing while both ran, because Windows Terminal owns their
        // windows. Private mode must never fall back to the Terminal (it
        // would share every Terminal window and every tab), and the hint
        // must not tell the user to bind it either.
        let terminal = TargetBinding { pid: 1, start_time: 5 };
        let w = |on_screen| WindowInfo {
            owner: terminal,
            rect: [0.0, 0.0, 1.0, 1.0],
            on_screen,
        };
        let list = vec![(1, w(true)), (2, w(true))];
        let image = |_| Some(r"C:\Program Files\WindowsApps\Terminal\WindowsTerminal.exe".to_string());
        for (name, stem) in [
            ("cmd", "cmd"),
            ("powershell.exe", "powershell.exe"),
            (r"C:\x\pwsh", "pwsh"),
        ] {
            let e = find_target(&list, name, &image).unwrap_err();
            assert!(e.contains("Private mode cannot share it"), "{e}");
            assert!(e.contains(&format!("(conhost.exe {stem})")), "{e}");
            assert!(!e.contains("--private"), "never points at the Terminal: {e}");
        }
        // Naming the Terminal itself is refused (see the test below).
        assert!(find_target(&list, "windowsterminal", &image).is_err());
        // No Terminal on screen: the plain message.
        let hidden = vec![(1, w(false))];
        assert!(
            find_target(&hidden, "cmd", &image)
                .unwrap_err()
                .ends_with("start it first")
        );
    }

    #[test]
    fn windows_terminal_itself_is_refused_in_any_case() {
        // Windows Terminal holds many tabs, so binding it could show or type
        // into the wrong one: `--private WindowsTerminal` is refused even
        // when a Terminal window is on screen, and no window is bound.
        let terminal = TargetBinding { pid: 1, start_time: 5 };
        let w = WindowInfo {
            owner: terminal,
            rect: [0.0, 0.0, 1.0, 1.0],
            on_screen: true,
        };
        let list = vec![(1, w.clone())];
        let image = |_| Some(r"C:\Program Files\WindowsApps\Terminal\WindowsTerminal.exe".to_string());
        for name in [
            "WindowsTerminal",
            "windowsterminal",
            "WINDOWSTERMINAL",
            "WindowsTerminal.exe",
            "windowsterminal.EXE",
            r"C:\Program Files\WindowsApps\Terminal\WindowsTerminal.exe",
        ] {
            let e = find_target(&list, name, &image).unwrap_err();
            assert!(e.contains("cannot share Windows Terminal"), "{name}: {e}");
            assert!(e.contains("console window of its own"), "{name}: {e}");
            assert!(!e.contains("--private WindowsTerminal"), "{name}: {e}");
        }
        // Refused with no Terminal on screen too.
        assert!(
            find_target(&[], "WindowsTerminal", &image)
                .unwrap_err()
                .contains("cannot share Windows Terminal")
        );
        // The shell's own console window (conhost) is still accepted.
        let shell = TargetBinding { pid: 2, start_time: 7 };
        let list = vec![(1, w.clone()), (2, WindowInfo { owner: shell, ..w })];
        let image = |pid: u32| {
            Some(if pid == 1 {
                r"C:\Program Files\WindowsApps\Terminal\WindowsTerminal.exe".to_string()
            } else {
                r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe".to_string()
            })
        };
        assert_eq!(find_target(&list, "powershell", &image).unwrap(), shell);
        assert_eq!(find_target(&list, "PowerShell.exe", &image).unwrap(), shell);
    }
}

#[cfg(test)]
mod shell_tests {
    use super::{ax_windows, is_shell_window};

    #[test]
    fn desktop_taskbar_and_desktop_window_classes_are_the_shell() {
        for class in [
            "Progman",
            "WorkerW",
            "Shell_TrayWnd",
            "Shell_SecondaryTrayWnd",
            "#32769",
        ] {
            assert!(is_shell_window(class), "{class}");
        }
        for class in [
            "CabinetWClass",
            "ExploreWClass",
            "Notepad",
            "Chrome_WidgetWin_1",
            "progman",
            "",
        ] {
            assert!(!is_shell_window(class), "{class}");
        }
    }

    #[test]
    fn file_explorer_reads_its_folder_window_not_the_desktop_icons() {
        // explorer.exe owns the desktop and the taskbars as well as the open
        // folder; the element table must come from the folder window.
        let explorer = [
            (1, "Progman"),
            (2, "Shell_TrayWnd"),
            (3, "CabinetWClass"),
            (4, "WorkerW"),
            (5, "Shell_SecondaryTrayWnd"),
            (6, "CabinetWClass"),
        ];
        assert_eq!(ax_windows(&explorer), vec![3, 6]);
    }

    #[test]
    fn without_a_folder_window_explorer_keeps_every_window() {
        // Windows 11 explorer.exe also owns XAML helper windows; with no folder
        // open, the desktop is still the thing to read, not a helper window.
        let no_folder = [
            (1, "Progman"),
            (2, "Shell_TrayWnd"),
            (3, "XamlExplorerHostIslandWindow"),
        ];
        assert_eq!(ax_windows(&no_folder), vec![1, 2, 3]);
    }

    #[test]
    fn with_a_folder_window_an_unnamed_window_is_left_out_too() {
        // A class that could not be read may be one of the shell's windows.
        let explorer = [(1, "Progman"), (2, ""), (3, "CabinetWClass"), (4, "ExploreWClass")];
        assert_eq!(ax_windows(&explorer), vec![3, 4]);
    }

    #[test]
    fn other_apps_and_a_shell_only_target_are_unchanged() {
        let notepad = [(7, "Notepad"), (8, "#32770")];
        assert_eq!(ax_windows(&notepad), vec![7, 8]);
        // Nothing but the desktop: still read it rather than nothing.
        let desktop = [(1, "Progman"), (2, "Shell_TrayWnd")];
        assert_eq!(ax_windows(&desktop), vec![1, 2]);
        assert!(ax_windows(&[]).is_empty());
    }
}

#[cfg(test)]
mod layout_tests {
    use super::stale_monitor_keys;

    fn m(handle: isize, rect: [i32; 4]) -> (isize, [i32; 4]) {
        (handle, rect)
    }

    #[test]
    fn unchanged_layout_keeps_every_stream() {
        let a = vec![m(1, [0, 0, 100, 100]), m(2, [100, 0, 100, 100])];
        assert!(stale_monitor_keys(&a, &a).is_empty());
    }

    #[test]
    fn moved_monitor_drops_only_its_stream() {
        let old = vec![m(1, [0, 0, 100, 100]), m(2, [100, 156, 200, 200])];
        let new = vec![m(1, [0, 0, 100, 100]), m(2, [100, 0, 200, 200])];
        assert_eq!(stale_monitor_keys(&old, &new), vec![-2]);
    }

    #[test]
    fn replugged_or_reordered_monitors_drop_their_streams() {
        let old = vec![m(1, [0, 0, 100, 100]), m(2, [100, 0, 100, 100])];
        let new = vec![m(7, [0, 0, 100, 100]), m(8, [100, 0, 100, 100])];
        assert_eq!(stale_monitor_keys(&old, &new), vec![-1, -2]);
        let shorter = vec![m(1, [0, 0, 100, 100])];
        assert_eq!(stale_monitor_keys(&old, &shorter), vec![-2]);
    }
}
