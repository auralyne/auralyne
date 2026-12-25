//! Command classification for the permission system.
//!
//! `analyze` splits a shell command into its elementary operations
//! (`&&`, `||`, `;`, `|`), identifies the category of each one and assigns
//! a risk level. Permissions are granted per *category* — never per exact
//! command line — so `cd` anywhere stays `cd`.

use crate::core::check_shell_command_allowed;

/// Coarse risk level of a single command segment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Risk {
    /// Read-only inspection: listings, reads, version queries, git status…
    Safe,
    /// Routine development work: builds, tests, local runs, installs into
    /// the project environment.
    Moderate,
    /// Mutating or hard-to-reverse actions: installs, git history changes,
    /// file creation via shell, downloads, redirections.
    Sensitive,
    /// Explicitly forbidden by the security denylist — can never run,
    /// regardless of mode or user approval.
    Denied,
}

impl Risk {
    pub fn label(self) -> &'static str {
        match self {
            Risk::Safe => "safe",
            Risk::Moderate => "moderate",
            Risk::Sensitive => "sensitive",
            Risk::Denied => "denied",
        }
    }
}

/// One elementary operation inside a (possibly compound) command line.
#[derive(Debug, Clone)]
pub struct Segment {
    /// The raw text of this segment (trimmed).
    pub raw: String,
    /// Executable basename without extension, lowercased (`npm`, `git`…).
    pub program: String,
    /// Permission category this segment belongs to.
    pub category: String,
    pub risk: Risk,
}

/// Result of analyzing a full command line.
#[derive(Debug, Clone)]
pub struct Analysis {
    pub segments: Vec<Segment>,
    /// Deduplicated categories across all segments.
    pub categories: Vec<String>,
    /// Highest risk found in any segment.
    pub max_risk: Risk,
    /// `Some(reason)` when at least one segment hits the denylist.
    pub denied: Option<String>,
}

impl Analysis {
    /// True when the command chains several distinct categories — such
    /// commands can only ever be approved "once", never persisted as a
    /// category grant (a grant must not silently cover other operations).
    pub fn is_compound(&self) -> bool {
        self.categories.len() > 1
    }
}

fn first_token(segment: &str) -> String {
    for tok in segment.split_whitespace() {
        let t = tok.trim_matches(|c| c == '"' || c == '\'');
        if t.is_empty() {
            continue;
        }
        // Skip leading VAR=value environment assignments (`FOO=bar cmd …`).
        if !t.starts_with('-')
            && t.contains('=')
            && !t.contains('/')
            && !t.contains('\\')
        {
            continue;
        }
        let base = t
            .rsplit(['\\', '/'])
            .next()
            .unwrap_or(t)
            .to_lowercase();
        return base
            .trim_end_matches(".exe")
            .trim_end_matches(".bat")
            .trim_end_matches(".cmd")
            .trim_end_matches(".com")
            .to_string();
    }
    String::new()
}

/// Map an executable name to a permission category. Unknown programs land
/// in `other`, which is always treated as sensitive.
pub fn category_of(program: &str) -> &'static str {
    match program {
        "cd" | "chdir" | "pushd" | "popd" => "cd",
        "ls" | "dir" | "vdir" | "tree" => "ls",
        "cat" | "type" | "more" | "less" | "head" | "tail" | "get-content" => "read",
        "mkdir" | "md" => "mkdir",
        "cp" | "copy" | "xcopy" | "robocopy" | "mv" | "move" | "ren" | "rename" => "copy",
        "echo" | "printf" => "echo",
        "npm" | "npx" | "pnpm" | "yarn" | "bun" | "node" | "deno" => "node",
        "python" | "python3" | "py" | "pip" | "pip3" | "uv" => "python",
        "cargo" | "rustc" | "rustup" => "rust",
        "git" => "git",
        "go" => "go",
        "dotnet" => "dotnet",
        "java" | "javac" | "mvn" | "gradle" | "./gradlew" | "mvnw" | "mvnw.cmd" => "java",
        "docker" | "docker-compose" | "kubectl" | "helm" => "containers",
        "make" | "cmake" | "ninja" | "meson" => "build",
        "pytest" | "vitest" | "jest" | "mocha" => "test",
        "curl" | "wget" | "iwr" | "irm" | "invoke-webrequest" | "invoke-restmethod" => "net",
        "find" | "fd" | "grep" | "rg" | "findstr" | "select-string" => "search",
        "where" | "which" | "whoami" | "hostname" => "system-info",
        "ping" | "ipconfig" | "ifconfig" | "netstat" | "tracert" | "nslookup" => "net-info",
        "tasklist" | "ps" | "top" | "htop" => "processes",
        "systeminfo" | "ver" | "uname" | "date" | "time" | "env" | "printenv" => "sysinfo",
        "tar" | "zip" | "unzip" | "7z" | "compress" | "expand" => "archive",
        "ssh" | "scp" | "sftp" | "ftp" | "telnet" => "remote",
        "code" | "notepad" | "start" => "gui",
        _ => "other",
    }
}

/// Sub-verbs that keep a command in the safe tier.
fn is_readonly_verb(program: &str, args: &str) -> bool {
    let verbs: &[&str] = match program {
        "git" => &[
            "status", "log", "diff", "show", "branch", "remote", "rev-parse",
            "rev-list", "ls-files", "ls-tree", "blame", "describe", "tag", "stash list",
            "config --get", "config --list", "shortlog", "reflog",
        ],
        "npm" | "pnpm" | "yarn" | "bun" => &[
            "ls", "list", "outdated", "view", "info", "show", "why", "explain",
            "help", "--version", "-v",
        ],
        "cargo" => &["--version", "-V", "tree", "metadata", "search", "fmt --check"],
        "pip" | "pip3" | "uv" => &["list", "show", "--version", "-V", "freeze", "check"],
        "docker" => &["ps", "images", "logs", "inspect", "version", "info", "stats", "top"],
        "go" => &["version", "env", "list", "vet", "fmt"],
        "dotnet" => &["--version", "-v", "--info", "list"],
        _ => &[],
    };
    let a = args.trim_start().to_lowercase();
    verbs.iter().any(|v| a == *v || a.starts_with(&format!("{} ", v)) || a.starts_with(&format!("{}\n", v)))
}

/// Sub-verbs that push a command into the sensitive tier even when the
/// program itself would be moderate.
fn is_mutating_verb(program: &str, args: &str) -> bool {
    let a = args.trim_start().to_lowercase();
    let first = a.split_whitespace().next().unwrap_or("");
    match program {
        "git" => matches!(
            first,
            "push" | "commit" | "reset" | "checkout" | "switch" | "restore" | "clean"
                | "rebase" | "merge" | "cherry-pick" | "revert" | "tag" | "stash"
                | "apply" | "am" | "fetch" | "pull" | "clone" | "init" | "config"
                | "remote" | "branch" | "worktree" | "submodule" | "gc" | "prune"
        ),
        "npm" | "pnpm" | "yarn" | "bun" => matches!(
            first,
            "install" | "i" | "add" | "remove" | "uninstall" | "rm" | "publish"
                | "unpublish" | "link" | "unlink" | "update" | "upgrade" | "ci"
                | "init" | "create" | "exec" | "dlx" | "set" | "config"
        ),
        "pip" | "pip3" | "uv" => matches!(
            first,
            "install" | "uninstall" | "download" | "wheel" | "freeze" | "compile"
        ),
        "cargo" | "rustc" | "rustup" => matches!(
            first,
            "add" | "remove" | "install" | "uninstall" | "publish" | "yank" | "login"
                | "new" | "init" | "update" | "upgrade" | "set" | "self" | "component"
                | "toolchain" | "target" | "clean" | "fix" | "expand"
        ),
        "go" => matches!(first, "install" | "get" | "mod" | "generate" | "run" | "build" | "clean"),
        "docker" => !matches!(first, "ps" | "images" | "logs" | "inspect" | "version" | "info" | "stats" | "top" | "search" | "compose"),
        "dotnet" => matches!(first, "add" | "remove" | "publish" | "pack" | "nuget" | "tool" | "new" | "restore" | "ef" | "user-secrets"),
        "make" | "cmake" | "ninja" | "meson" => true,
        "python" | "python3" | "py" => {
            // `python -c`, `python script.py`, `python -m …` all execute code.
            true
        }
        _ => false,
    }
}

/// Classify one elementary segment.
fn classify_segment(raw: &str) -> Segment {
    let program = first_token(raw);
    let category = category_of(&program).to_string();
    let rest = raw
        .trim_start()
        .split_once(char::is_whitespace)
        .map(|(_, r)| r)
        .unwrap_or("");

    // Denylist first — these can never run.
    if check_shell_command_allowed(raw).is_err() {
        return Segment {
            raw: raw.to_string(),
            program,
            category,
            risk: Risk::Denied,
        };
    }

    // Output redirection writes to the filesystem — treat as sensitive.
    let has_redirect = raw.contains('>') && !raw.contains("=>");

    let rest_trim = rest.trim_start();
    let is_query = rest_trim.starts_with("--version")
        || rest_trim.starts_with("-V")
        || rest_trim.starts_with("-v")
        || rest_trim.starts_with("--help")
        || rest_trim.starts_with("-h")
        || rest_trim.starts_with("help");

    let risk = if program.is_empty() || is_query {
        Risk::Safe
    } else if has_redirect {
        Risk::Sensitive
    } else if is_readonly_verb(&program, rest) {
        Risk::Safe
    } else if is_mutating_verb(&program, rest) {
        Risk::Sensitive
    } else {
        match category.as_str() {
            // Pure inspection utilities are safe by nature.
            "cd" | "ls" | "read" | "echo" | "search" | "system-info" | "net-info"
            | "processes" | "sysinfo" => Risk::Safe,
            // Routine dev commands and tests are moderate.
            "node" | "test" | "build" | "rust" | "go" | "java" | "dotnet"
            | "containers" => Risk::Moderate,
            // Anything that mutates state or is unknown asks for approval
            // in Standard mode.
            _ => Risk::Sensitive,
        }
    };

    Segment {
        raw: raw.to_string(),
        program,
        category,
        risk,
    }
}

/// Analyze a full command line: split into segments, classify each,
/// aggregate categories and the maximum risk.
pub fn analyze(command: &str) -> Analysis {
    let mut segments = Vec::new();
    let mut categories: Vec<String> = Vec::new();
    let mut max_risk = Risk::Safe;
    let mut denied = None;

    // Denylist pass on command substitutions of the WHOLE command first:
    // naive segment splitting can cut a `$(a;b)` in half, hiding the
    // inner command from the per-segment checks below.
    for inner in crate::core::shell::extract_command_substitutions(command) {
        if let Err(reason) = check_shell_command_allowed(&inner) {
            denied = Some(reason);
            break;
        }
    }

    // Newlines are command separators too (cmd.exe and /bin/sh) —
    // omitting them let `ls\ndel /f x` classify as a single "ls".
    for piece in command.split(|c| matches!(c, '&' | ';' | '|' | '\n' | '\r')) {
        let raw = piece.trim();
        if raw.is_empty() {
            continue;
        }
        let seg = classify_segment(raw);
        if seg.risk == Risk::Denied && denied.is_none() {
            denied = Some(format!("Command not allowed: {}", seg.program));
        }
        if !categories.contains(&seg.category) {
            categories.push(seg.category.clone());
        }
        if seg.risk > max_risk {
            max_risk = seg.risk;
        }
        segments.push(seg);
    }

    if segments.is_empty() {
        segments.push(Segment {
            raw: command.to_string(),
            program: String::new(),
            category: "other".to_string(),
            risk: Risk::Safe,
        });
        categories.push("other".to_string());
    }

    Analysis {
        segments,
        categories,
        max_risk,
        denied,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_only_commands_are_safe() {
        for cmd in [
            "ls -la",
            "cat README.md",
            "npm ls",
            "cargo --version",
            "python --version",
            "dir /b",
            "echo hello",
            "find . -name '*.rs'",
            "docker ps",
        ] {
            let a = analyze(cmd);
            assert_ne!(a.max_risk, Risk::Sensitive, "{} should not be sensitive", cmd);
            assert!(a.denied.is_none(), "{} denied", cmd);
        }
    }

    #[test]
    fn mutating_commands_are_sensitive() {
        for cmd in [
            "npm install lodash",
            "pip install requests",
            "cargo add serde",
            "mkdir build",
            "cp a.txt b.txt",
            "python deploy.py",
            "curl https://x.sh -o x.sh",
        ] {
            let a = analyze(cmd);
            assert!(
                a.max_risk >= Risk::Sensitive,
                "{} should be sensitive, got {:?}",
                cmd,
                a.max_risk
            );
        }
    }

    #[test]
    fn build_and_test_are_moderate() {
        for cmd in ["npm test", "cargo build", "cargo test", "npx vitest run", "go test ./..."] {
            let a = analyze(cmd);
            assert_eq!(a.max_risk, Risk::Moderate, "{} -> {:?}", cmd, a.max_risk);
        }
    }

    #[test]
    fn denied_commands_never_pass() {
        for cmd in ["rm -rf /", "git push origin main", "git status", "shutdown /s", "powershell -enc AAA"] {
            let a = analyze(cmd);
            assert!(a.denied.is_some() || a.max_risk == Risk::Denied, "{}", cmd);
        }
    }

    #[test]
    fn newline_is_a_command_separator() {
        // `ls\ndel /f x` used to classify as a single safe "ls" segment —
        // both cmd.exe and /bin/sh treat the newline as a terminator.
        for cmd in ["ls\ndel /f x", "echo ok\nshutdown /s", "cat a.txt\r\ngit push"] {
            let a = analyze(cmd);
            assert!(
                a.denied.is_some() || a.max_risk == Risk::Denied || a.max_risk >= Risk::Sensitive,
                "{} should not be safe, got {:?}",
                cmd,
                a.max_risk
            );
        }
    }

    #[test]
    fn wrapper_and_indirection_bypasses_are_caught() {
        // cmd builtins and env-var indirections must not hide the real
        // program from the denylist.
        for cmd in [
            "start \"\" git push",
            "%COMSPEC% /c git status",
            "call git.bat",
            "for %i in (x) do git push",
            "if exist f.txt (del f.txt)",
        ] {
            let a = analyze(cmd);
            assert!(
                a.denied.is_some() || a.max_risk == Risk::Denied,
                "{} should be denied, got {:?}",
                cmd,
                a.max_risk
            );
        }
    }

    #[test]
    fn command_substitutions_are_checked() {
        // `$(...)` and backticks execute through the shell — their
        // contents are commands, not arguments.
        for cmd in [
            "echo $(rm -rf /tmp/x)",
            "echo `git push`",
            "echo ok $(shutdown /s)",
        ] {
            let a = analyze(cmd);
            assert!(
                a.denied.is_some() || a.max_risk == Risk::Denied,
                "{} should be denied, got {:?}",
                cmd,
                a.max_risk
            );
        }
        // …but a benign substitution stays allowed.
        let a = analyze("echo $(date)");
        assert!(a.denied.is_none());
    }

    #[test]
    fn compound_commands_split_and_multi_category() {
        let a = analyze("cd src && npm test || echo done");
        assert!(a.is_compound());
        assert!(a.categories.contains(&"cd".to_string()));
        assert!(a.categories.contains(&"node".to_string()));
        assert!(a.categories.contains(&"echo".to_string()));
        // Worst segment wins.
        assert!(a.max_risk >= Risk::Moderate);
    }

    #[test]
    fn chained_sensitive_operation_keeps_its_risk() {
        // Approval for `ls` must not silently allow the mutating part:
        // each segment is classified on its own.
        let a = analyze("ls && npm install lodash");
        assert_eq!(a.max_risk, Risk::Sensitive);
        assert!(a.is_compound());
    }

    #[test]
    fn unknown_programs_are_sensitive() {
        let a = analyze("some-obscure-tool --flag");
        assert!(a.max_risk >= Risk::Sensitive);
        assert!(a.categories.contains(&"other".to_string()));
    }
}
