use super::*;

pub(crate) const DENIED_SHELL_COMMANDS: &[&str] = &[
    // Windows
    "git",
    "rm",
    "del",
    "erase",
    "rmdir",
    "rd",
    "format",
    "diskpart",
    "bcdedit",
    "shutdown",
    "restart",
    "logoff",
    "net",
    "reg",
    "sc",
    "takeown",
    "icacls",
    "cacls",
    "cipher",
    "mountvol",
    "netsh",
    "schtasks",
    "msiexec",
    "regsvr32",
    // Unix equivalents (harmless no-ops on Windows, real protections elsewhere)
    "sudo",
    "doas",
    "su",
    "dd",
    "mkfs",
    "fdisk",
    "parted",
    "mount",
    "umount",
    "reboot",
    "halt",
    "poweroff",
    "init",
    "useradd",
    "userdel",
    "usermod",
    "groupadd",
    "groupdel",
    "passwd",
    "chpasswd",
    "chsh",
    "visudo",
    "iptables",
    "ip6tables",
    "nft",
    "insmod",
    "modprobe",
    "rmmod",
    "sysctl",
    "crontab",
    "launchctl",
    "systemctl",
    // Script interpreters and download/exec LOLBins — a denylist cannot be
    // complete, but these are the standard bypass vectors for prompt
    // injection reaching the run_command tool.
    "powershell",
    "pwsh",
    "cmd",
    "bash",
    "sh",
    "zsh",
    "wscript",
    "cscript",
    "mshta",
    "rundll32",
    "certutil",
    "bitsadmin",
    "curl",
    "wget",
    "invoke-expression",
    "iex",
];

/// Check a shell command against the denylist. Each `&&`/`||`/`;`/`|` segment
/// is checked on its first token so `echo ok && git push` is still caught.
pub fn check_shell_command_allowed(command: &str) -> Result<(), String> {
    let lower = command.to_lowercase();
    for segment in lower.split(|c| c == '&' || c == ';' || c == '|') {
        let seg = segment.trim_start();
        if seg.is_empty() {
            continue;
        }
        let first = seg.split_whitespace().next().unwrap_or("");
        let name = first
            .rsplit(['\\', '/'])
            .next()
            .unwrap_or(first)
            .trim_end_matches(".exe")
            .trim_end_matches(".bat")
            .trim_end_matches(".cmd")
            .trim_end_matches(".com");
        if DENIED_SHELL_COMMANDS.contains(&name) {
            return Err(format!(
                "Vous ne disposez pas des droits pour exécuter cette commande car elle est trop sensible: `{}`",
                first
            ));
        }
    }
    Ok(())
}

/// Maximum bytes of command output returned to the model.
pub(crate) const MAX_COMMAND_OUTPUT_BYTES: usize = 200_000;

/// Keep the tail of oversized output (errors usually appear at the end).
pub(crate) fn cap_command_output(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    if text.len() <= MAX_COMMAND_OUTPUT_BYTES {
        return text.to_string();
    }
    let mut start = text.len() - MAX_COMMAND_OUTPUT_BYTES;
    while !text.is_char_boundary(start) {
        start += 1;
    }
    format!(
        "[output truncated - showing last {} bytes]\n{}",
        MAX_COMMAND_OUTPUT_BYTES,
        &text[start..]
    )
}

/// Windows: keep console-subsystem children from flashing a console
/// window. The app is a GUI-subsystem process, but Windows still
/// allocates a console for console exes (llama-server, cmd, powershell,
/// nvidia-smi…) unless CREATE_NO_WINDOW is passed explicitly. No-op on
/// other platforms.
#[cfg(windows)]
pub(crate) fn no_console(cmd: &mut std::process::Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    cmd.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
pub(crate) fn no_console(_cmd: &mut std::process::Command) {}

/// Captured result of [`output_hidden_console`].
pub(crate) struct HiddenOutput {
    pub success: bool,
    pub code: u32,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

/// Like `Command::output`, but the child is given a HIDDEN console
/// (STARTF_USESHOWWINDOW + SW_HIDE) rather than no console at all.
/// Console-subsystem grandchildren then inherit that hidden console
/// instead of each allocating a visible one — `uv` spawns python
/// interpreters for discovery/builds, and CREATE_NO_WINDOW on uv alone
/// still pops a window per grandchild. No-op semantics elsewhere:
/// callers should prefer this over `no_console` + `output` whenever the
/// child may spawn its own console children.
#[cfg(windows)]
pub(crate) fn output_hidden_console(
    cmd: &mut std::process::Command,
) -> std::io::Result<HiddenOutput> {
    use std::ffi::{OsStr, OsString};
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::io::FromRawHandle;
    use std::ptr::null_mut;
    use windows::core::{PCWSTR, PWSTR};
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::Security::SECURITY_ATTRIBUTES;
    use windows::Win32::System::Pipes::CreatePipe;
    use windows::Win32::System::Threading::{
        CreateProcessW, GetExitCodeProcess, INFINITE, PROCESS_INFORMATION, STARTF_USESHOWWINDOW,
        STARTF_USESTDHANDLES, STARTUPINFOW, WaitForSingleObject,
    };

    fn wide(s: &OsStr) -> Vec<u16> {
        s.encode_wide().chain(std::iter::once(0)).collect()
    }
    fn quote(arg: &OsStr) -> String {
        let s = arg.to_string_lossy();
        if !s.is_empty() && !s.contains([' ', '\t', '"']) {
            return s.into_owned();
        }
        let mut out = String::with_capacity(s.len() + 2);
        out.push('"');
        let mut bs = 0usize;
        for c in s.chars() {
            match c {
                '\\' => bs += 1,
                '"' => {
                    out.push_str(&"\\".repeat(bs * 2 + 1));
                    out.push('"');
                    bs = 0;
                }
                _ => {
                    out.push_str(&"\\".repeat(bs));
                    out.push(c);
                    bs = 0;
                }
            }
        }
        out.push_str(&"\\".repeat(bs * 2));
        out.push('"');
        out
    }
    unsafe fn pipe() -> std::io::Result<(HANDLE, HANDLE)> {
        let sa = SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: null_mut(),
            bInheritHandle: true.into(),
        };
        let (mut r, mut w) = (HANDLE::default(), HANDLE::default());
        CreatePipe(&mut r, &mut w, Some(&sa), 0)
            .map_err(|e| std::io::Error::other(format!("CreatePipe: {e}")))?;
        Ok((r, w))
    }

    let (stdin_r, stdin_w) = unsafe { pipe()? };
    let (stdout_r, stdout_w) = unsafe { pipe()? };
    let (stderr_r, stderr_w) = unsafe { pipe()? };

    // lpCommandLine must be a mutable buffer; lpApplicationName stays NULL
    // so the usual search/quoting rules apply to the first token.
    let mut cmdline = OsString::from(quote(cmd.get_program()));
    for a in cmd.get_args() {
        cmdline.push(" ");
        cmdline.push(quote(a));
    }
    let mut cmdline_w = wide(&cmdline);
    let cwd_w = cmd.get_current_dir().map(|d| wide(d.as_os_str()));

    let mut si = STARTUPINFOW::default();
    si.cb = std::mem::size_of::<STARTUPINFOW>() as u32;
    si.dwFlags = STARTF_USESHOWWINDOW | STARTF_USESTDHANDLES;
    si.wShowWindow = 0; // SW_HIDE
    si.hStdInput = stdin_r;
    si.hStdOutput = stdout_w;
    si.hStdError = stderr_w;
    let mut pi = PROCESS_INFORMATION::default();

    unsafe {
        CreateProcessW(
            PCWSTR::null(),
            PWSTR(cmdline_w.as_mut_ptr()),
            None,
            None,
            true, // bInheritHandles: the std handles must reach the child
            windows::Win32::System::Threading::PROCESS_CREATION_FLAGS(0), // a console IS allocated, hidden via SW_HIDE
            None,  // inherit environment
            cwd_w.as_deref().map(|w| PCWSTR(w.as_ptr())).unwrap_or(PCWSTR::null()),
            &si,
            &mut pi,
        )
        .map_err(|e| std::io::Error::other(format!("CreateProcessW: {e}")))?;
        // Parent keeps only the read ends; the child owns its copies.
        let _ = CloseHandle(stdin_r);
        let _ = CloseHandle(stdout_w);
        let _ = CloseHandle(stderr_w);
        let _ = CloseHandle(stdin_w); // EOF on the child's stdin immediately
        let _ = CloseHandle(pi.hThread);

        let out_file = std::fs::File::from_raw_handle(stdout_r.0 as std::os::windows::io::RawHandle);
        let err_file = std::fs::File::from_raw_handle(stderr_r.0 as std::os::windows::io::RawHandle);
        let out_reader = std::thread::spawn(move || {
            use std::io::Read;
            let mut v = Vec::new();
            let mut f = out_file;
            let _ = f.read_to_end(&mut v);
            v
        });
        let err_reader = std::thread::spawn(move || {
            use std::io::Read;
            let mut v = Vec::new();
            let mut f = err_file;
            let _ = f.read_to_end(&mut v);
            v
        });

        WaitForSingleObject(pi.hProcess, INFINITE);
        let mut code = 0u32;
        let _ = GetExitCodeProcess(pi.hProcess, &mut code);
        let _ = CloseHandle(pi.hProcess);
        let stdout = out_reader.join().unwrap_or_default();
        let stderr = err_reader.join().unwrap_or_default();
        Ok(HiddenOutput {
            success: code == 0,
            code,
            stdout,
            stderr,
        })
    }
}

#[cfg(not(windows))]
pub(crate) fn output_hidden_console(
    cmd: &mut std::process::Command,
) -> std::io::Result<HiddenOutput> {
    let out = cmd.output()?;
    Ok(HiddenOutput {
        success: out.status.success(),
        code: out.status.code().unwrap_or(-1) as u32,
        stdout: out.stdout,
        stderr: out.stderr,
    })
}

/// Platform shell used for agent/user commands: `cmd /C` on Windows,
/// `/bin/sh -c` elsewhere.
#[cfg(windows)]
pub(crate) fn shell_command(command: &str) -> tokio::process::Command {
    use std::os::windows::process::CommandExt;
    let mut cmd = tokio::process::Command::new("cmd");
    no_console(cmd.as_std_mut());
    // Pass the script tail verbatim. Rust's default argument quoting
    // escapes inner quotes as `\"`, which cmd /C then strips or mangles
    // (cmd keeps only its own quote semantics). raw_arg hands cmd the
    // command line exactly as authored so quotes, %VARS% and & | ; work.
    cmd.as_std_mut().raw_arg("/C ").raw_arg(command);
    cmd
}

#[cfg(unix)]
pub(crate) fn shell_command(command: &str) -> tokio::process::Command {
    let mut cmd = tokio::process::Command::new("/bin/sh");
    cmd.arg("-c").arg(command);
    cmd
}

/// Run a shell command, capturing stdout/stderr incrementally.
/// On timeout the process is killed and partial output is still returned.
pub async fn run_shell_command(
    command: &str,
    work_dir: &std::path::Path,
    timeout_secs: u64,
) -> Result<String, String> {
    run_shell_command_env(command, work_dir, timeout_secs, &[]).await
}

/// `run_shell_command` with extra environment variables (plugin tools
/// receive their JSON arguments via `AURALYNE_TOOL_ARGS`).
pub async fn run_shell_command_env(
    command: &str,
    work_dir: &std::path::Path,
    timeout_secs: u64,
    env: &[(String, String)],
) -> Result<String, String> {
    use tokio::io::AsyncReadExt;

    let mut proc = shell_command(command);
    proc.current_dir(work_dir);
    for (k, v) in env {
        proc.env(k, v);
    }
    let mut child = proc
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| format!("Failed to spawn command: {}", e))?;

    let mut stdout_pipe = child
        .stdout
        .take()
        .ok_or_else(|| "Failed to capture stdout".to_string())?;
    let mut stderr_pipe = child
        .stderr
        .take()
        .ok_or_else(|| "Failed to capture stderr".to_string())?;

    let stdout_task = tokio::spawn(async move {
        let mut buf = Vec::new();
        let _ = stdout_pipe.read_to_end(&mut buf).await;
        buf
    });
    let stderr_task = tokio::spawn(async move {
        let mut buf = Vec::new();
        let _ = stderr_pipe.read_to_end(&mut buf).await;
        buf
    });

    let wait_result =
        tokio::time::timeout(tokio::time::Duration::from_secs(timeout_secs), child.wait()).await;

    let (status_line, timed_out) = match wait_result {
        Ok(Ok(status)) => (
            format!(
                "Exit code: {}",
                status
                    .code()
                    .map(|c| c.to_string())
                    .unwrap_or_else(|| "unknown".to_string())
            ),
            false,
        ),
        Ok(Err(e)) => return Err(format!("Command execution failed: {}", e)),
        Err(_) => {
            // Timed out: kill the process, then collect whatever was printed.
            let _ = child.kill().await;
            let _ = child.wait().await;
            (
                format!("Exit code: TIMEOUT (killed after {}s)", timeout_secs),
                true,
            )
        }
    };

    // After exit/kill the pipes reach EOF; give the readers a moment to flush.
    let stdout = tokio::time::timeout(tokio::time::Duration::from_secs(5), stdout_task)
        .await
        .ok()
        .and_then(|r| r.ok())
        .unwrap_or_default();
    let stderr = tokio::time::timeout(tokio::time::Duration::from_secs(5), stderr_task)
        .await
        .ok()
        .and_then(|r| r.ok())
        .unwrap_or_default();

    let mut out = format!(
        "{}\nStdout:\n{}\nStderr:\n{}",
        status_line,
        cap_command_output(&stdout),
        cap_command_output(&stderr)
    );
    if timed_out {
        out.push_str(&format!(
            "\n[command was still running and was killed after {}s - partial output above]",
            timeout_secs
        ));
    }
    Ok(out)
}

/// The user's latest request in a conversation, flattened and truncated —
/// used as the `reason` tag on file-safety backups so a restore can be
/// traced back to what the user asked for.
pub(crate) fn last_user_request(db: &Database, conv_id: i64) -> Option<String> {
    let content = db.last_user_message_content(conv_id).ok().flatten()?;
    let flat = content.split_whitespace().collect::<Vec<_>>().join(" ");
    let truncated: String = flat.chars().take(200).collect();
    if truncated.is_empty() {
        None
    } else {
        Some(truncated)
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    /// The hidden-console spawn must capture piped output and the exit
    /// code — and a console grandchild (cmd -> another console exe) must
    /// not break the pipes.
    #[test]
    fn hidden_console_captures_output() {
        let mut cmd = std::process::Command::new("cmd");
        cmd.args(["/c", "echo", "hello-ff", "&", "echo", "err-line", "1>&2"]);
        let out = output_hidden_console(&mut cmd).expect("spawn");
        assert!(out.success, "exit code {}", out.code);
        assert!(String::from_utf8_lossy(&out.stdout).contains("hello-ff"));
        assert!(String::from_utf8_lossy(&out.stderr).contains("err-line"));
    }

    #[test]
    fn hidden_console_reports_failure() {
        let mut cmd = std::process::Command::new("cmd");
        cmd.args(["/c", "exit", "3"]);
        let out = output_hidden_console(&mut cmd).expect("spawn");
        assert!(!out.success);
        assert_eq!(out.code, 3);
    }
}
