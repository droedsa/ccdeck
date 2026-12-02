//! Where to find `claude`.
//!
//! 1. The installed CLI: PATH and standard folders (native installer, npm, WinGet, Homebrew).
//!    GUI apps often get a trimmed PATH (especially on macOS), so the folders are checked explicitly.
//! 2. If there's no CLI, the `claude` bundled with the Claude Code extension for VS Code / Cursor.
//! 3. Otherwise not found: the UI offers to install Claude Code.

use serde::Serialize;
use std::fs;
use std::path::PathBuf;

#[derive(Serialize, Clone, Debug)]
pub struct ClaudeBin {
    pub path: PathBuf,
    /// "cli" is the installed Claude Code, "vscode" is from the editor extension
    pub source: &'static str,
}

#[cfg(windows)]
const NAMES: &[&str] = &["claude.exe", "claude.cmd"];
#[cfg(unix)]
const NAMES: &[&str] = &["claude"];

fn candidate_dirs() -> Vec<PathBuf> {
    let mut dirs_: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    let home = dirs::home_dir().unwrap_or_default();
    dirs_.push(home.join(".local").join("bin"));
    #[cfg(windows)]
    {
        if let Some(a) = dirs::data_dir() {
            dirs_.push(a.join("npm"));
        }
        if let Some(l) = dirs::data_local_dir() {
            dirs_.push(l.join("Microsoft").join("WinGet").join("Links"));
        }
    }
    #[cfg(unix)]
    {
        dirs_.push(PathBuf::from("/opt/homebrew/bin"));
        dirs_.push(PathBuf::from("/usr/local/bin"));
        dirs_.push(home.join(".npm-global").join("bin"));
        dirs_.push(home.join(".claude").join("local"));
    }
    dirs_
}

fn find_cli() -> Option<PathBuf> {
    for d in candidate_dirs() {
        for n in NAMES {
            let p = d.join(n);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

fn platform_dir() -> String {
    let os = if cfg!(windows) { "win32" } else if cfg!(target_os = "macos") { "darwin" } else { "linux" };
    let arch = if cfg!(target_arch = "aarch64") { "arm64" } else { "x64" };
    format!("{os}-{arch}")
}

/// `claude` from the newest installed version of the extension.
fn find_in_extensions() -> Option<PathBuf> {
    let home = dirs::home_dir()?;
    let exe = if cfg!(windows) { "claude.exe" } else { "claude" };
    let plat = platform_dir();
    let mut found: Vec<(std::time::SystemTime, PathBuf)> = vec![];
    for ext_root in [".vscode", ".vscode-insiders", ".cursor"] {
        let Ok(rd) = fs::read_dir(home.join(ext_root).join("extensions")) else { continue };
        for e in rd.flatten() {
            if !e.file_name().to_string_lossy().to_lowercase().starts_with("anthropic.claude-code") {
                continue;
            }
            // platform-specific extension build: resources/native-binary/claude(.exe);
            // universal build: resources/native-binaries/<os-arch>/claude(.exe)
            let res = e.path().join("resources");
            for p in [res.join("native-binary").join(exe), res.join("native-binaries").join(&plat).join(exe)] {
                if p.is_file() {
                    let t = fs::metadata(e.path()).and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH);
                    found.push((t, p));
                    break;
                }
            }
        }
    }
    found.sort_by(|a, b| b.0.cmp(&a.0));
    found.into_iter().next().map(|(_, p)| p)
}

pub fn find() -> Option<ClaudeBin> {
    if let Some(p) = find_cli() {
        return Some(ClaudeBin { path: p, source: "cli" });
    }
    find_in_extensions().map(|p| ClaudeBin { path: p, source: "vscode" })
}

pub fn require() -> Result<ClaudeBin, String> {
    find().ok_or_else(|| {
        "Claude Code isn't installed. Click “Install Claude Code” at the top of CC Deck.".to_string()
    })
}

/// The official install command for this OS's terminal.
pub fn install_command() -> &'static str {
    if cfg!(windows) {
        "irm https://claude.ai/install.ps1 | iex"
    } else {
        "curl -fsSL https://claude.ai/install.sh | bash"
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn finds_claude_on_this_machine() {
        let b = super::find();
        println!("claude: {b:?}");
        assert!(b.is_some(), "claude is installed on the developer machine");
        // fallback: claude from the VS Code extension (if installed)
        let ext = super::find_in_extensions();
        println!("from extension: {ext:?}");
        if let Some(p) = ext {
            let out = std::process::Command::new(&p).arg("--version").output().unwrap();
            let v = String::from_utf8_lossy(&out.stdout);
            println!("version: {v}");
            assert!(v.contains("Claude Code"));
        }
    }
}
