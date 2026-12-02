//! UI commands and background memory sync (see memsync.rs).

use crate::memsync::{self, Env, LocalProject};
use crate::{accounts, wrap, AppState};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};

static SYNCING: AtomicBool = AtomicBool::new(false);
static LAST_FINGERPRINT: AtomicU64 = AtomicU64::new(0);

pub fn env() -> Env {
    Env::default_for(&wrap::app_dir(), accounts::default_claude_dir().join("projects"))
}

/// Project folders from chats: folder name in ~/.claude/projects -> project path.
fn folder_cwd(state: &AppState) -> HashMap<String, String> {
    let cache = state.cache.lock().unwrap();
    let mut m = HashMap::new();
    for s in cache.all() {
        let Some(cwd) = s.cwd.clone() else { continue };
        if let Some(folder) = Path::new(&s.file).parent().and_then(|p| p.file_name()) {
            m.entry(folder.to_string_lossy().to_string()).or_insert(cwd);
        }
    }
    m
}

fn locals(state: &AppState) -> Vec<LocalProject> {
    memsync::discover(&env(), &folder_cwd(state))
}

#[derive(Serialize)]
pub struct ProjectRow {
    key: String,
    name: String,
    folder: Option<String>,
    cwd: Option<String>,
    files: usize,
    temporary: bool,
    enabled: bool,
    /// synced | pending | conflict | off | remote-only
    state: String,
}

#[derive(Serialize)]
pub struct ConflictRow {
    key: String,
    name: String,
    file: String,
    local_text: String,
    remote_text: String,
    remote_host: Option<String>,
}

#[derive(Serialize)]
pub struct MemoryStatus {
    connected: bool,
    repo_url: Option<String>,
    web_url: Option<String>,
    host: String,
    auto: bool,
    syncing: bool,
    last_sync_ms: u64,
    last_error: Option<String>,
    projects: Vec<ProjectRow>,
    conflicts: Vec<ConflictRow>,
}

fn status_inner(state: &AppState) -> MemoryStatus {
    let e = env();
    let cfg = e.load_cfg();
    let st = e.load_state();
    let ls = locals(state);
    let mapping = memsync::effective_mapping(&cfg, &ls);
    let conflict_keys: HashSet<&str> = st.conflicts.iter().map(|c| c.key.as_str()).collect();
    let name_of = |key: &str| -> String {
        ls.iter().find(|p| p.key == key).map(|p| p.name.clone()).unwrap_or_else(|| key.to_string())
    };
    let mut seen = HashSet::new();
    let mut projects = vec![];
    for p in &ls {
        if !seen.insert(p.key.clone()) {
            continue; // same memory in a folder whose path differs only in case — show it once
        }
        let on = memsync::enabled(&cfg, &p.key, p.temporary);
        let state = if !on {
            "off"
        } else if conflict_keys.contains(p.key.as_str()) {
            "conflict"
        } else if st.base.get(&p.key).map(|b| !b.is_empty()).unwrap_or(false) {
            "synced"
        } else {
            "pending"
        };
        projects.push(ProjectRow {
            key: p.key.clone(),
            name: p.name.clone(),
            folder: mapping.get(&p.key).cloned().or(Some(p.folder.clone())),
            cwd: p.cwd.clone(),
            files: p.files,
            temporary: p.temporary,
            enabled: on,
            state: state.into(),
        });
    }
    // in the repository but not mapped on this computer
    for k in &st.repo_keys {
        if seen.contains(k) {
            continue;
        }
        let mapped = mapping.get(k);
        projects.push(ProjectRow {
            key: k.clone(),
            name: k.rsplit('-').next().unwrap_or(k).to_string(),
            folder: mapped.cloned(),
            cwd: None,
            files: 0,
            temporary: false,
            enabled: mapped.is_some(),
            state: if mapped.is_some() { "synced".into() } else { "remote-only".into() },
        });
        seen.insert(k.clone());
    }
    MemoryStatus {
        connected: cfg.repo_url.is_some() && e.repo_dir.join(".git").is_dir(),
        web_url: cfg.repo_url.as_deref().and_then(memsync::parse_repo).map(|(h, p)| format!("https://{h}/{p}")),
        repo_url: cfg.repo_url.clone(),
        host: e.host.clone(),
        auto: cfg.auto,
        syncing: SYNCING.load(Ordering::SeqCst),
        last_sync_ms: st.last_sync_ms,
        last_error: st.last_error.clone(),
        conflicts: st
            .conflicts
            .iter()
            .map(|c| ConflictRow {
                key: c.key.clone(),
                name: name_of(&c.key),
                file: c.file.clone(),
                local_text: c.local_text.clone(),
                remote_text: c.remote_text.clone(),
                remote_host: c.remote_host.clone(),
            })
            .collect(),
        projects,
    }
}

#[tauri::command]
pub async fn memory_status(state: State<'_, AppState>) -> Result<MemoryStatus, String> {
    Ok(status_inner(&state))
}

#[tauri::command]
pub async fn memory_tools() -> Result<memsync::Tools, String> {
    Ok(tauri::async_runtime::spawn_blocking(memsync::tools).await.map_err(|e| e.to_string())?)
}

#[tauri::command]
pub async fn memory_check(url: String) -> Result<memsync::RepoCheck, String> {
    tauri::async_runtime::spawn_blocking(move || memsync::check_repo(&url)).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn memory_create_repo(tool: String, name: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || memsync::create_repo(&tool, &name))
        .await
        .map_err(|e| e.to_string())?
}

/// Connects the repository. A public one is never connected.
#[tauri::command]
pub async fn memory_connect(app: AppHandle, url: String) -> Result<MemoryStatus, String> {
    let u = url.trim().to_string();
    let check = {
        let u = u.clone();
        tauri::async_runtime::spawn_blocking(move || memsync::check_repo(&u)).await.map_err(|e| e.to_string())?
    };
    if check.private == Some(false) {
        return Err("This repository is public — memory can't be sent there. Make it private or create a new one.".into());
    }
    if !check.reachable {
        return Err(check.error.unwrap_or_else(|| "No access to the repository".into()));
    }
    let e = env();
    {
        let u = u.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let e = env();
            memsync::connect(&e, &u)
        })
        .await
        .map_err(|e| e.to_string())??;
    }
    let mut cfg = e.load_cfg();
    cfg.repo_url = Some(u);
    e.save_cfg(&cfg)?;
    // the first sync runs in the background; the UI learns about it from an event
    spawn_sync(app.clone(), true);
    Ok(status_inner(&app.state::<AppState>()))
}

#[tauri::command]
pub async fn memory_disconnect(state: State<'_, AppState>) -> Result<MemoryStatus, String> {
    memsync::disconnect(&env())?;
    Ok(status_inner(&state))
}

#[tauri::command]
pub async fn memory_sync(app: AppHandle) -> Result<(), String> {
    spawn_sync(app, true);
    Ok(())
}

/// Turns sync on or off for a project.
#[tauri::command]
pub async fn memory_set_project(state: State<'_, AppState>, key: String, enabled: bool, temporary: bool) -> Result<MemoryStatus, String> {
    let e = env();
    let mut cfg = e.load_cfg();
    cfg.excluded.retain(|k| *k != key);
    cfg.included.retain(|k| *k != key);
    if !enabled {
        cfg.excluded.push(key.clone());
        cfg.mapping.remove(&key);
    } else if temporary {
        cfg.included.push(key);
    }
    e.save_cfg(&cfg)?;
    Ok(status_inner(&state))
}

/// Maps a project from the repository to a project folder on this computer (the project path).
#[tauri::command]
pub async fn memory_map(app: AppHandle, key: String, project_path: String) -> Result<MemoryStatus, String> {
    let path = project_path.trim();
    if path.is_empty() || !Path::new(path).is_dir() {
        return Err("Project folder not found".into());
    }
    let folder = memsync::folder_for_path(path);
    let e = env();
    let mut cfg = e.load_cfg();
    cfg.excluded.retain(|k| *k != key);
    cfg.mapping.insert(key, folder);
    e.save_cfg(&cfg)?;
    spawn_sync(app.clone(), true);
    Ok(status_inner(&app.state::<AppState>()))
}

#[tauri::command]
pub async fn memory_resolve(app: AppHandle, key: String, file: String, choice: String) -> Result<(), String> {
    let state = app.state::<AppState>();
    let e = env();
    let cfg = e.load_cfg();
    let mapping = memsync::effective_mapping(&cfg, &locals(&state));
    let folder = mapping.get(&key).cloned().ok_or("This project isn't mapped to a folder on this computer")?;
    memsync::resolve(&e, &key, &file, &choice, &folder)?;
    spawn_sync(app.clone(), true);
    Ok(())
}

#[tauri::command]
pub async fn memory_set_auto(state: State<'_, AppState>, auto: bool) -> Result<MemoryStatus, String> {
    let e = env();
    let mut cfg = e.load_cfg();
    cfg.auto = auto;
    e.save_cfg(&cfg)?;
    Ok(status_inner(&state))
}

/// Starts a sync in the background (unless one is already running) and reports the result to the UI.
pub fn spawn_sync(app: AppHandle, manual: bool) {
    if SYNCING.swap(true, Ordering::SeqCst) {
        return;
    }
    let _ = app.emit("memory-status", "syncing");
    std::thread::spawn(move || {
        let state = app.state::<AppState>();
        let e = env();
        let ls = locals(&state);
        let res = memsync::sync(&e, &ls);
        SYNCING.store(false, Ordering::SeqCst);
        LAST_FINGERPRINT.store(fingerprint(&e, &ls), Ordering::SeqCst);
        match res {
            Ok(r) => {
                let _ = app.emit("memory-synced", (r, manual));
            }
            Err(err) => {
                let _ = app.emit("memory-error", (err, manual));
            }
        }
    });
}

/// Fingerprint of all synced memory folders: changes whenever something is edited.
fn fingerprint(e: &Env, ls: &[LocalProject]) -> u64 {
    let cfg = e.load_cfg();
    let mut h: u64 = 0;
    for (_, folder) in memsync::effective_mapping(&cfg, ls) {
        let dir = e.projects_root.join(&folder).join("memory");
        if let Ok(rd) = std::fs::read_dir(&dir) {
            for f in rd.flatten() {
                if let Ok(md) = f.metadata() {
                    let t = md.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as u64).unwrap_or(0);
                    h = h.wrapping_mul(31).wrapping_add(t ^ md.len());
                }
            }
        }
    }
    h
}

/// Background: on memory changes (checked every 30 s) and at least every 5 minutes.
pub fn start_background(app: AppHandle) {
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(20));
        loop {
            let e = env();
            let cfg = e.load_cfg();
            if cfg.repo_url.is_some() && cfg.auto && e.repo_dir.join(".git").is_dir() {
                let state = app.state::<AppState>();
                let ls = locals(&state);
                let fp = fingerprint(&e, &ls);
                let st = e.load_state();
                let stale = memsync::now_ms().saturating_sub(st.last_sync_ms) > 5 * 60 * 1000;
                if stale || fp != LAST_FINGERPRINT.load(Ordering::SeqCst) {
                    spawn_sync(app.clone(), false);
                }
            }
            std::thread::sleep(Duration::from_secs(30));
        }
    });
}

/// `ccdeck --sync-memory` — a single sync without a window (for Claude Code hooks).
pub fn cli_sync() -> i32 {
    let e = env();
    // project folders from chats — from the CC Deck session cache
    let cache = crate::sessions::Cache::load(wrap::app_dir().join("sessions-cache-v3.json"));
    let mut fc = HashMap::new();
    for s in cache.all() {
        if let (Some(cwd), Some(folder)) = (s.cwd.clone(), Path::new(&s.file).parent().and_then(|p| p.file_name())) {
            fc.entry(folder.to_string_lossy().to_string()).or_insert(cwd);
        }
    }
    let ls = memsync::discover(&e, &fc);
    match memsync::sync(&e, &ls) {
        Ok(r) => {
            if !r.pulled.is_empty() {
                println!("Memory: received changes from the other computer — {}.", r.pulled.join(", "));
            }
            if r.conflicts > 0 {
                println!("Memory: {} conflict(s) — resolve them in CC Deck.", r.conflicts);
            }
            0
        }
        Err(err) => {
            println!("Memory: {err}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    /// Manual check on real data: cargo test memcmd -- --ignored --nocapture
    #[test]
    #[ignore]
    fn real_projects_keys() {
        let e = super::env();
        let cache = crate::sessions::Cache::load(crate::wrap::app_dir().join("sessions-cache-v3.json"));
        let mut fc = std::collections::HashMap::new();
        for s in cache.all() {
            if let (Some(cwd), Some(folder)) = (s.cwd.clone(), std::path::Path::new(&s.file).parent().and_then(|p| p.file_name())) {
                fc.entry(folder.to_string_lossy().to_string()).or_insert(cwd);
            }
        }
        let ls = crate::memsync::discover(&e, &fc);
        let cfg = crate::memsync::MemoryCfg { auto: true, ..Default::default() };
        let map = crate::memsync::effective_mapping(&cfg, &ls);
        println!("projects with memory: {}, to sync: {}, temporary: {}", ls.len(), map.len(), ls.iter().filter(|p| p.temporary).count());
        for p in ls.iter().filter(|p| !p.temporary).take(40) {
            println!("  {:<38} {:>3} files  ← {}", p.key, p.files, p.name);
        }
    }
}
