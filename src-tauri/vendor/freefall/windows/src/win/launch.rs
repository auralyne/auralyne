//! `open "Name"`: launch apps, folders, files and URLs through the shell.
//! `cmd /c start` resolves app names (App Paths/PATH), directories, files
//! and URLs the same way Explorer does; CREATE_NO_WINDOW keeps the cmd
//! helper invisible (the app it launches is a normal visible process).

use freefall_client_core::backend::Launcher;
use std::os::windows::process::CommandExt;
use std::process::Command;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub struct WinLauncher;

impl Launcher for WinLauncher {
    fn open(&mut self, target: &str) -> Result<&'static str, String> {
        // `start "" target`: the empty arg is the window title start would
        // otherwise steal from the target. Args go unquoted on purpose —
        // Rust quotes them for us only when they need it (spaces), and cmd
        // does not understand the backslash-escaped quotes Rust would emit
        // for literal quote characters. A `"` in the target would break out
        // of that quoting and run the rest as a command: refuse it.
        if target.contains('"') {
            return Err("bad_command: open target cannot contain a double quote".into());
        }
        let status = Command::new("cmd")
            .args(["/c", "start", "", target])
            .creation_flags(CREATE_NO_WINDOW)
            .status()
            .map_err(|e| format!("launch failed: {e}"))?;
        if !status.success() {
            return Err(format!("launch failed: cmd exited {status}"));
        }
        Ok("shell-start")
    }
}
