//! Editors installed on the computer: the VS Code family, Zed, JetBrains IDEs.
//! CC Deck opens projects in them. For VS Code the wrapper picks the account (see vscode.rs);
//! other editors are launched with the project account's CLAUDE_CONFIG_DIR. This works
//! when the editor starts a new process (if it's already running, the window joins the old process).

use serde::Serialize;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Serialize, Clone, Debug)]
pub struct EditorApp {
    /// stable id: vscode, cursor, zed, webstorm, intellij-idea, …
    pub id: String,
    pub name: String,
    /// vscode | zed | jetbrains
    pub kind: String,
    pub exe: String,
    /// whether it's running now (if so, the CC Deck account won't apply to it)
    pub running: bool,
}

const JETBRAINS: &[(&str, &str)] = &[
    ("webstorm", "WebStorm"),
    ("intellij-idea", "IntelliJ IDEA"),
    ("pycharm", "PyCharm"),
    ("phpstorm", "PhpStorm"),
    ("goland", "GoLand"),
    ("rider", "Rider"),
    ("clion", "CLion"),
    ("rustrover", "RustRover"),
    ("rubymine", "RubyMine"),
    ("datagrip", "DataGrip"),
    ("android-studio", "Android Studio"),
];

/// Name of the main JetBrains IDE exe (in the bin folder).
fn exe_stem(id: &str) -> &'static str {
    match id {
        "webstorm" => "webstorm64",
        "intellij-idea" => "idea64",
        "pycharm" => "pycharm64",
        "phpstorm" => "phpstorm64",
        "goland" => "goland64",
        "rider" => "rider64",
        "clion" => "clion64",
        "rustrover" => "rustrover64",
        "rubymine" => "rubymine64",
        "datagrip" => "datagrip64",
        "android-studio" => "studio64",
        _ => "",
    }
}

fn jb_match(folder: &str) -> Option<(&'static str, &'static str)> {
    let f = folder.to_lowercase();
    JETBRAINS.iter().copied().find(|(_, name)| f.starts_with(&name.to_lowercase()))
}

fn slug(s: &str) -> String {
    s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|x| !x.is_empty()).collect::<Vec<_>>().join("-")
}

/// Names of running processes (lowercase).
fn running_names() -> HashSet<String> {
    use sysinfo::{ProcessesToUpdate, System};
    let Ok(mut sys) = System::new() else { return HashSet::new() };
    sys.refresh_processes(ProcessesToUpdate::All, true);
    sys.processes().values().map(|p| p.name().to_string_lossy().to_lowercase()).collect()
}

pub fn detect() -> Vec<EditorApp> {
    let mut out: Vec<EditorApp> = vec![];
    let running = running_names();
    let is_running = |exe: &Path| -> bool {
        exe.file_name().map(|n| running.contains(&n.to_string_lossy().to_lowercase())).unwrap_or(false)
    };

    // VS Code family: reuse the existing lookup
    for (id, name) in [("vscode", "VS Code"), ("vscode-insiders", "VS Code Insiders"), ("cursor", "Cursor")] {
        if let Some(exe) = crate::vscode::exe(name) {
            out.push(EditorApp { id: id.into(), name: name.into(), kind: "vscode".into(), running: is_running(&exe), exe: exe.to_string_lossy().into() });
        }
    }

    #[cfg(windows)]
    {
        let local = dirs::data_local_dir().unwrap_or_default();
        // Zed
        for p in [local.join("Programs").join("Zed").join("Zed.exe")] {
            if p.is_file() {
                let running = is_running(&p);
                out.push(EditorApp { id: "zed".into(), name: "Zed".into(), kind: "zed".into(), running, exe: p.to_string_lossy().into() });
                break;
            }
        }
        // JetBrains: standalone installs and Toolbox (newer versions install to %LOCALAPPDATA%\Programs)
        let mut roots = vec![local.join("Programs")];
        for v in ["ProgramFiles", "ProgramFiles(x86)"] {
            if let Some(p) = std::env::var_os(v) {
                let base = PathBuf::from(p);
                roots.push(base.join("JetBrains"));
                roots.push(base.join("Android"));
            }
        }
        let mut found: Vec<(String, String, PathBuf, String)> = vec![]; // id, name, exe, folder (for the version)
        for root in roots {
            let Ok(rd) = fs::read_dir(&root) else { continue };
            for e in rd.flatten() {
                let folder = e.file_name().to_string_lossy().to_string();
                let Some((id, name)) = jb_match(&folder) else { continue };
                let bin = e.path().join("bin");
                let want = exe_stem(id);
                let exe = Some(bin.join(format!("{want}.exe"))).filter(|p| p.is_file());
                if let Some(exe) = exe {
                    found.push((id.into(), name.into(), exe, folder));
                }
            }
        }
        // one entry per product: the newest version
        found.sort_by(|a, b| b.3.cmp(&a.3));
        let mut seen = HashSet::new();
        for (id, name, exe, _) in found {
            if seen.insert(id.clone()) {
                let running = is_running(&exe);
                out.push(EditorApp { running, id, name, kind: "jetbrains".into(), exe: exe.to_string_lossy().into() });
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        let mut apps = vec![PathBuf::from("/Applications")];
        if let Some(h) = dirs::home_dir() {
            apps.push(h.join("Applications"));
            apps.push(h.join("Applications").join("JetBrains Toolbox"));
        }
        let mut seen = HashSet::new();
        for root in apps {
            let Ok(rd) = fs::read_dir(&root) else { continue };
            let mut entries: Vec<_> = rd.flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
            entries.sort();
            entries.reverse();
            for app in entries {
                let Some(stem) = app.strip_suffix(".app") else { continue };
                let (id, name, kind) = if stem == "Zed" {
                    ("zed".to_string(), "Zed".to_string(), "zed")
                } else if let Some((id, name)) = jb_match(stem) {
                    (id.to_string(), name.to_string(), "jetbrains")
                } else {
                    continue;
                };
                if seen.insert(id.clone()) {
                    let exe = root.join(&app);
                    out.push(EditorApp { running: running.contains(&stem.to_lowercase()), id, name, kind: kind.into(), exe: exe.to_string_lossy().into() });
                }
            }
        }
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        for (bin, id, name, kind) in [("zed", "zed", "Zed", "zed"), ("webstorm", "webstorm", "WebStorm", "jetbrains"), ("idea", "intellij-idea", "IntelliJ IDEA", "jetbrains"), ("pycharm", "pycharm", "PyCharm", "jetbrains")] {
            for d in ["/usr/bin", "/usr/local/bin", "/snap/bin"] {
                let p = Path::new(d).join(bin);
                if p.is_file() {
                    out.push(EditorApp { id: id.into(), name: name.into(), kind: kind.into(), running: is_running(&p), exe: p.to_string_lossy().into() });
                    break;
                }
            }
        }
        let _ = slug("");
    }
    out
}

/// Open a folder in an editor. config_dir: Some is the Claude account for this editor
/// (CLAUDE_CONFIG_DIR), None is the default account; not set for VS Code (the wrapper picks there).
pub fn open(app: &EditorApp, folder: &Path, config_dir: Option<Option<&Path>>) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    let mut cmd = if app.exe.ends_with(".app") {
        let mut c = Command::new("open");
        c.args(["-na", &app.exe, "--args"]).arg(folder);
        c
    } else {
        let mut c = Command::new(&app.exe);
        c.arg(folder);
        c
    };
    #[cfg(not(target_os = "macos"))]
    let mut cmd = {
        let mut c = Command::new(&app.exe);
        c.arg(folder);
        c
    };
    for v in crate::launch::HOST_VARS {
        cmd.env_remove(v);
    }
    match config_dir {
        Some(Some(d)) => {
            cmd.env("CLAUDE_CONFIG_DIR", d);
        }
        _ => {
            cmd.env_remove("CLAUDE_CONFIG_DIR");
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0000_0008 | 0x0800_0000); // DETACHED_PROCESS | CREATE_NO_WINDOW
    }
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    cmd.spawn().map(|_| ()).map_err(|e| format!("Couldn't start {}: {e}", app.name))
}

#[cfg(test)]
mod tests {
    #[test]
    fn detects_editors_here() {
        for e in super::detect() {
            println!("{:<16} {:<10} running={} {}", e.name, e.kind, e.running, e.exe);
        }
        assert_eq!(super::jb_match("WebStorm 2026.1.4").map(|x| x.0), Some("webstorm"));
        assert_eq!(super::jb_match("IntelliJ IDEA Community Edition 2025.2").map(|x| x.0), Some("intellij-idea"));
        assert_eq!(super::jb_match("Zed"), None);
    }
}
