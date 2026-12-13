// Runtime paths module
use std::path::PathBuf;

/// `std::fs::canonicalize` yields `\\?\` verbatim paths on Windows, which
/// this toolchain's `std::fs` metadata/open calls reject (os error 123).
/// Strip the prefix for fs operations — safe for normal-length paths —
/// and map `\\?\UNC\server\share` back to `\server\share`.
pub(crate) fn fs_friendly(path: &std::path::Path) -> PathBuf {
    let s = path.as_os_str().to_string_lossy();
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\{}", rest))
    } else if let Some(rest) = s.strip_prefix(r"\\?\") {
        PathBuf::from(rest)
    } else {
        path.to_path_buf()
    }
}
