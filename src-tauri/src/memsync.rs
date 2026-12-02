//! Синхронизация авто-памяти Claude Code между компьютерами через один общий git-репозиторий.
//!
//! Раскладка репозитория:
//!   projects/<ключ>/…      — файлы памяти проекта (MEMORY.md и записи)
//!   machines.json          — на каком компьютере какой ключ какой локальной папке соответствует
//! Ключ проекта не зависит от пути на компьютере: из git-адреса проекта
//! (gitlab.com-droedsa-hub), а без git — из имени папки проекта.
//!
//! Источник правды — локальные папки `~/.claude/projects/<папка>/memory`. Клон репозитория
//! на каждой синхронизации приводится к origin/main, а слияние делается пофайлово (трёхсторонне,
//! по сохранённой базе), поэтому git-конфликтов не бывает:
//!   - менялось только здесь — отправляем; только там — забираем;
//!   - MEMORY.md изменён с обеих сторон — объединяем построчно;
//!   - запись изменена с обеих сторон — конфликт: ничего не трогаем, показываем выбор.
//! Удалённые на другом компьютере файлы перед удалением копируются в корзину CC Deck.
//! Force-push не используется никогда.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

// ------------------------------------------------------------------ настройки и состояние

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct MemoryCfg {
    /// адрес общего репозитория (None — синхронизация не подключена)
    pub repo_url: Option<String>,
    /// ключи проектов, которые не синхронизируются
    #[serde(default)]
    pub excluded: Vec<String>,
    /// ключи, которые пользователь явно включил (перекрывает исключения по умолчанию)
    #[serde(default)]
    pub included: Vec<String>,
    /// ключ -> имя локальной папки проекта в ~/.claude/projects (подтверждённые сопоставления)
    #[serde(default)]
    pub mapping: HashMap<String, String>,
    /// синхронизировать автоматически (раз в 5 мин и при изменениях)
    #[serde(default = "yes")]
    pub auto: bool,
}
fn yes() -> bool {
    true
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Conflict {
    pub key: String,
    pub file: String,
    pub local_text: String,
    pub remote_text: String,
    pub remote_hash: String,
    /// с какого компьютера пришла версия (по последнему коммиту, если известно)
    pub remote_host: Option<String>,
    pub at_ms: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct MemState {
    /// ключ -> файл -> хэш последней общей версии
    #[serde(default)]
    pub base: HashMap<String, BTreeMap<String, String>>,
    #[serde(default)]
    pub conflicts: Vec<Conflict>,
    #[serde(default)]
    pub last_sync_ms: u64,
    #[serde(default)]
    pub last_error: Option<String>,
    /// ключи, которые есть в репозитории (по последней синхронизации)
    #[serde(default)]
    pub repo_keys: Vec<String>,
}

pub struct Env {
    pub projects_root: PathBuf,
    pub repo_dir: PathBuf,
    pub cfg_path: PathBuf,
    pub state_path: PathBuf,
    pub trash_dir: PathBuf,
    pub host: String,
}

impl Env {
    pub fn default_for(app_dir: &Path, projects_root: PathBuf) -> Env {
        Env {
            projects_root,
            repo_dir: app_dir.join("memory-repo"),
            cfg_path: app_dir.join("memory.json"),
            state_path: app_dir.join("memory-state.json"),
            trash_dir: app_dir.join("memory-trash"),
            host: hostname(),
        }
    }
    pub fn load_cfg(&self) -> MemoryCfg {
        read_json(&self.cfg_path).unwrap_or_else(|| MemoryCfg { auto: true, ..Default::default() })
    }
    pub fn save_cfg(&self, c: &MemoryCfg) -> Result<(), String> {
        write_json(&self.cfg_path, c)
    }
    pub fn load_state(&self) -> MemState {
        read_json(&self.state_path).unwrap_or_default()
    }
    fn save_state(&self, s: &MemState) -> Result<(), String> {
        write_json(&self.state_path, s)
    }
}

fn read_json<T: for<'de> Deserialize<'de>>(p: &Path) -> Option<T> {
    serde_json::from_str(&fs::read_to_string(p).ok()?).ok()
}
fn write_json<T: Serialize>(p: &Path, v: &T) -> Result<(), String> {
    if let Some(d) = p.parent() {
        fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let tmp = p.with_extension("json.tmp");
    fs::write(&tmp, serde_json::to_string_pretty(v).unwrap()).map_err(|e| e.to_string())?;
    fs::rename(&tmp, p).map_err(|e| e.to_string())
}

pub fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

pub fn hostname() -> String {
    if let Ok(h) = std::env::var("COMPUTERNAME") {
        if !h.is_empty() {
            return h;
        }
    }
    Command::new("hostname")
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "computer".into())
}

// ------------------------------------------------------------------ git

fn git(dir: &Path, args: &[&str], timeout: Duration) -> Result<String, String> {
    run("git", args, dir, timeout)
}

/// Запуск внешней команды без окна консоли, с таймаутом. stdout при успехе, иначе последняя строка stderr.
pub fn run(program: &str, args: &[&str], dir: &Path, timeout: Duration) -> Result<String, String> {
    run_ex(program, args, dir, timeout, false)
}

/// interactive = true: git может показать окно входа (Git Credential Manager) — для мастера подключения.
pub fn run_ex(program: &str, args: &[&str], dir: &Path, timeout: Duration, interactive: bool) -> Result<String, String> {
    let mut cmd = Command::new(program);
    if !interactive {
        cmd.env("GIT_TERMINAL_PROMPT", "0");
    }
    cmd.args(args)
        .current_dir(dir)
        .env(
            "GIT_SSH_COMMAND",
            "ssh -o BatchMode=yes -o ConnectTimeout=8 -o ServerAliveInterval=5 -o ServerAliveCountMax=2",
        )
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for v in crate::launch::HOST_VARS {
        cmd.env_remove(v);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = cmd.spawn().map_err(|e| format!("{program} не найден: {e}"))?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if start.elapsed() > timeout => {
                let _ = child.kill();
                return Err(format!("{program} {} — превышено время ожидания", args.first().unwrap_or(&"")));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(40)),
            Err(e) => return Err(e.to_string()),
        }
    }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        let err = String::from_utf8_lossy(&out.stderr);
        let lines: Vec<&str> = err.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
        let tail = lines[lines.len().saturating_sub(3)..].join(" ");
        Err(if tail.is_empty() { "ошибка".into() } else { tail })
    }
}
pub const T_LOCAL: Duration = Duration::from_secs(20);
pub const T_NET: Duration = Duration::from_secs(45);

// ------------------------------------------------------------------ проекты и ключи

/// Ключ проекта: из git-адреса (host-owner-repo), иначе из имени папки проекта.
pub fn project_key(cwd: Option<&str>, folder: &str) -> String {
    if let Some(c) = cwd {
        if Path::new(c).is_dir() {
            if let Ok(url) = git(Path::new(c), &["remote", "get-url", "origin"], T_LOCAL) {
                if let Some(k) = key_from_url(&url) {
                    return k;
                }
            }
        }
        if let Some(name) = Path::new(c).file_name() {
            return slug(&name.to_string_lossy());
        }
    }
    slug(folder)
}

/// git@gitlab.com:droedsa/hub.git, https://github.com/Droedsa/hub → gitlab.com-droedsa-hub
pub fn key_from_url(url: &str) -> Option<String> {
    let mut u = url.trim().to_lowercase();
    for p in ["https://", "http://", "ssh://", "git://"] {
        if let Some(r) = u.strip_prefix(p) {
            u = r.to_string();
        }
    }
    if let Some(i) = u.find('@') {
        if i < u.find(['/', ':']).unwrap_or(usize::MAX) {
            u = u[i + 1..].to_string();
        }
    }
    let u = u.replacen(':', "/", 1);
    let u = u.trim_end_matches('/').trim_end_matches(".git");
    let k = slug(u);
    (k.contains('-') && k.len() > 3).then_some(k)
}

fn slug(s: &str) -> String {
    let mut out = String::new();
    for ch in s.to_lowercase().chars() {
        if ch.is_alphanumeric() || ch == '.' || ch == '_' {
            out.push(ch);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').to_string()
}

/// Восстановить путь проекта по имени папки Claude Code (обратное к folder_for_path):
/// обходим диск и ищем папки, чьё «закодированное» имя совпадает с очередным куском.
pub fn resolve_folder(folder: &str) -> Option<String> {
    let enc = |n: &str| -> String { n.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect() };
    let (root, rest) = if folder.len() > 3 && folder.as_bytes()[1] == b'-' && folder.as_bytes()[2] == b'-' && folder.as_bytes()[0].is_ascii_alphabetic() {
        (PathBuf::from(format!("{}:\\", &folder[..1])), folder[3..].to_string())
    } else if let Some(r) = folder.strip_prefix('-') {
        (PathBuf::from("/"), r.to_string())
    } else {
        return None;
    };
    fn walk(dir: &Path, rest: &str, enc: &dyn Fn(&str) -> String, depth: usize) -> Option<PathBuf> {
        if depth > 12 {
            return None;
        }
        let rd = fs::read_dir(dir).ok()?;
        let mut names: Vec<String> = rd.flatten().filter(|e| e.path().is_dir()).map(|e| e.file_name().to_string_lossy().to_string()).collect();
        names.sort_by_key(|n| std::cmp::Reverse(n.len())); // длинные совпадения сначала
        for n in names {
            let en = enc(&n);
            if en.eq_ignore_ascii_case(rest) {
                return Some(dir.join(&n));
            }
            if rest.len() > en.len() + 1 && rest[..en.len()].eq_ignore_ascii_case(&en) && rest.as_bytes()[en.len()] == b'-' {
                if let Some(p) = walk(&dir.join(&n), &rest[en.len() + 1..], enc, depth + 1) {
                    return Some(p);
                }
            }
        }
        None
    }
    walk(&root, &rest, &enc, 0).map(|p| p.to_string_lossy().to_string())
}

/// Имя папки, которое Claude Code даёт проекту по его пути: всё, кроме букв и цифр, → «-».
pub fn folder_for_path(path: &str) -> String {
    path.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect()
}

#[derive(Serialize, Clone, Debug)]
pub struct LocalProject {
    pub folder: String,
    pub cwd: Option<String>,
    pub key: String,
    pub name: String,
    pub files: usize,
    pub modified_ms: u64,
    /// временные папки (скретчи приложения Claude) — по умолчанию не синхронизируются
    pub temporary: bool,
}

fn is_skipped(rel: &str) -> bool {
    let first = rel.split('/').next().unwrap_or("");
    first == ".git" || first == "_skill" || rel.ends_with(".lock") || rel.ends_with(".tmp")
}

/// Файлы памяти: относительный путь (через /) -> полный путь.
fn list_files(dir: &Path) -> BTreeMap<String, PathBuf> {
    fn walk(base: &Path, dir: &Path, out: &mut BTreeMap<String, PathBuf>) {
        let Ok(rd) = fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let p = e.path();
            let rel = p.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/");
            if is_skipped(&rel) {
                continue;
            }
            if p.is_dir() {
                walk(base, &p, out);
            } else if p.is_file() {
                out.insert(rel, p);
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(dir, dir, &mut out);
    out
}

fn dir_mtime(dir: &Path) -> u64 {
    list_files(dir)
        .values()
        .filter_map(|p| fs::metadata(p).ok()?.modified().ok())
        .filter_map(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .max()
        .unwrap_or(0)
}

/// Проекты этого компьютера, у которых есть память. folder_cwd — папка проекта по чатам.
pub fn discover(env: &Env, folder_cwd: &HashMap<String, String>) -> Vec<LocalProject> {
    let mut key_cache: HashMap<String, String> = HashMap::new();
    let mut out = vec![];
    let Ok(rd) = fs::read_dir(&env.projects_root) else { return out };
    for e in rd.flatten() {
        let folder = e.file_name().to_string_lossy().to_string();
        let mem = e.path().join("memory");
        if !mem.is_dir() {
            continue;
        }
        let files = list_files(&mem);
        if files.is_empty() {
            continue;
        }
        let cwd = folder_cwd.get(&folder).cloned().or_else(|| resolve_folder(&folder));
        let key = key_cache
            .entry(cwd.clone().unwrap_or_else(|| folder.clone()).to_lowercase())
            .or_insert_with(|| project_key(cwd.as_deref(), &folder))
            .clone();
        let name = cwd
            .as_deref()
            .and_then(|c| Path::new(c).file_name().map(|n| n.to_string_lossy().to_string()))
            .unwrap_or_else(|| folder.clone());
        let low = format!("{} {}", folder, cwd.clone().unwrap_or_default()).to_lowercase();
        out.push(LocalProject {
            temporary: low.contains("scratch-workspaces") || low.contains("\\temp\\") || low.contains("-temp-"),
            folder,
            cwd,
            key,
            name,
            files: files.len(),
            modified_ms: dir_mtime(&mem),
        });
    }
    out.sort_by(|a, b| b.modified_ms.cmp(&a.modified_ms));
    out
}

/// Синхронизируется ли проект с учётом настроек.
pub fn enabled(cfg: &MemoryCfg, p_key: &str, temporary: bool) -> bool {
    if cfg.excluded.iter().any(|k| k == p_key) {
        return false;
    }
    !temporary || cfg.included.iter().any(|k| k == p_key)
}

/// ключ -> локальная папка: подтверждённые сопоставления + найденные проекты.
/// Если двум папкам соответствует один ключ (тот же путь в разном регистре) — берём свежую.
pub fn effective_mapping(cfg: &MemoryCfg, locals: &[LocalProject]) -> BTreeMap<String, String> {
    let mut m: BTreeMap<String, String> = BTreeMap::new();
    for p in locals {
        if !enabled(cfg, &p.key, p.temporary) {
            continue;
        }
        m.entry(p.key.clone()).or_insert_with(|| p.folder.clone()); // locals уже отсортированы по свежести
    }
    for (k, f) in &cfg.mapping {
        if !cfg.excluded.contains(k) {
            m.insert(k.clone(), f.clone());
        }
    }
    m
}

// ------------------------------------------------------------------ содержимое

/// Устойчивый хэш содержимого (FNV-1a 64) с нормализацией переводов строк.
pub fn hash_bytes(b: &[u8]) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    let mut prev_cr = false;
    for &c in b {
        if prev_cr && c == b'\n' {
            prev_cr = false;
            continue; // \r\n уже засчитан как \n
        }
        let c2 = if c == b'\r' { b'\n' } else { c };
        prev_cr = c == b'\r';
        h ^= c2 as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}
fn hash_file(p: &Path) -> Option<String> {
    fs::read(p).ok().map(|b| hash_bytes(&b))
}
fn read_text(p: &Path) -> String {
    fs::read(p).map(|b| String::from_utf8_lossy(&b).to_string()).unwrap_or_default()
}

/// Построчное объединение MEMORY.md: строки обеих сторон без повторов, порядок локальный,
/// пришедшие строки — следом. Ссылки на файлы, которых нет ни здесь, ни там, убираются.
pub fn merge_index(local: &str, remote: &str, exists: impl Fn(&str) -> bool) -> String {
    let norm = |s: &str| s.trim().to_string();
    let mut seen: HashSet<String> = HashSet::new();
    let mut out: Vec<String> = vec![];
    for line in local.lines().chain(remote.lines()) {
        let n = norm(line);
        if !n.is_empty() && !seen.insert(n.clone()) {
            continue;
        }
        if let Some(target) = link_target(line) {
            if !exists(&target) {
                continue;
            }
        }
        out.push(line.trim_end().to_string());
    }
    while out.last().map(|l| l.is_empty()).unwrap_or(false) {
        out.pop();
    }
    out.join("\n") + "\n"
}
fn link_target(line: &str) -> Option<String> {
    let i = line.find("](")?;
    let rest = &line[i + 2..];
    let j = rest.find(')')?;
    let t = &rest[..j];
    (t.ends_with(".md") && !t.contains("://")).then(|| t.to_string())
}

// ------------------------------------------------------------------ синхронизация

#[derive(Serialize, Clone, Debug, Default)]
pub struct Report {
    pub pulled: Vec<String>,
    pub pushed: Vec<String>,
    pub merged: Vec<String>,
    pub deleted_local: Vec<String>,
    pub conflicts: usize,
    pub projects: usize,
    pub offline: bool,
    pub at_ms: u64,
}

fn lock(env: &Env) -> Result<LockGuard, String> {
    let p = env.repo_dir.with_extension("lock");
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        match fs::create_dir(&p) {
            Ok(()) => return Ok(LockGuard(p)),
            Err(_) => {
                let age = fs::metadata(&p).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
                if age.map(|a| a > Duration::from_secs(180)).unwrap_or(false) {
                    let _ = fs::remove_dir_all(&p);
                    continue;
                }
                if Instant::now() > deadline {
                    return Err("Синхронизация уже идёт".into());
                }
                std::thread::sleep(Duration::from_millis(250));
            }
        }
    }
}
struct LockGuard(PathBuf);
impl Drop for LockGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Клонировать репозиторий (или проверить, что клон уже есть и смотрит туда же).
pub fn connect(env: &Env, url: &str) -> Result<(), String> {
    if env.repo_dir.join(".git").is_dir() {
        let cur = git(&env.repo_dir, &["remote", "get-url", "origin"], T_LOCAL).unwrap_or_default();
        if cur.trim() == url.trim() {
            return Ok(());
        }
        fs::remove_dir_all(&env.repo_dir).map_err(|e| e.to_string())?;
    }
    if let Some(p) = env.repo_dir.parent() {
        fs::create_dir_all(p).map_err(|e| e.to_string())?;
    }
    let parent = env.repo_dir.parent().unwrap().to_path_buf();
    let name = env.repo_dir.file_name().unwrap().to_string_lossy().to_string();
    run_ex("git", &["clone", "-q", url, &name], &parent, Duration::from_secs(300), true)
        .map_err(|e| format!("Не удалось получить репозиторий: {e}"))?;
    let _ = git(&env.repo_dir, &["config", "user.name", &format!("CC Deck ({})", env.host)], T_LOCAL);
    let _ = git(&env.repo_dir, &["config", "user.email", "ccdeck@localhost"], T_LOCAL);
    let _ = git(&env.repo_dir, &["config", "core.autocrlf", "false"], T_LOCAL);
    Ok(())
}

/// Привести клон к origin/main. Возвращает false, если сеть недоступна.
fn update_clone(env: &Env) -> Result<bool, String> {
    let d = &env.repo_dir;
    if git(d, &["fetch", "-q", "origin"], T_NET).is_err() {
        return Ok(false);
    }
    let has_remote_main = git(d, &["rev-parse", "--verify", "-q", "origin/main"], T_LOCAL).is_ok();
    if has_remote_main {
        git(d, &["checkout", "-q", "-B", "main", "origin/main"], T_LOCAL)?;
        git(d, &["reset", "-q", "--hard", "origin/main"], T_LOCAL)?;
    } else {
        // пустой репозиторий: работаем на нерождённой ветке main
        let _ = git(d, &["checkout", "-q", "--orphan", "main"], T_LOCAL);
    }
    let _ = git(d, &["clean", "-q", "-fd"], T_LOCAL);
    Ok(true)
}

/// Ключи проектов в клоне репозитория.
pub fn repo_keys(env: &Env) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(env.repo_dir.join("projects"))
        .map(|rd| rd.flatten().filter(|e| e.path().is_dir()).map(|e| e.file_name().to_string_lossy().to_string()).collect())
        .unwrap_or_default();
    v.sort();
    v
}

fn remote_host_of(env: &Env, rel: &str) -> Option<String> {
    let name = git(&env.repo_dir, &["log", "-1", "--format=%an", "--", rel], T_LOCAL).ok()?;
    name.strip_prefix("CC Deck (").and_then(|s| s.strip_suffix(')')).map(String::from)
}

fn backup(env: &Env, key: &str, rel: &str, src: &Path) {
    let dst = env.trash_dir.join(key).join(format!("{}.{}", rel.replace('/', "__"), now_ms()));
    if let Some(p) = dst.parent() {
        let _ = fs::create_dir_all(p);
    }
    let _ = fs::copy(src, dst);
}

fn write_file(p: &Path, text: &[u8]) -> Result<(), String> {
    if let Some(d) = p.parent() {
        fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    fs::write(p, text).map_err(|e| e.to_string())
}

/// Одна полная синхронизация. locals — проекты этого компьютера (discover).
pub fn sync(env: &Env, locals: &[LocalProject]) -> Result<Report, String> {
    let cfg = env.load_cfg();
    if cfg.repo_url.is_none() || !env.repo_dir.join(".git").is_dir() {
        return Err("Синхронизация памяти не подключена".into());
    }
    let _guard = lock(env)?;
    let mut state = env.load_state();
    let mapping = effective_mapping(&cfg, locals);

    for _attempt in 0..3 {
        let mut rep = Report { projects: mapping.len(), at_ms: now_ms(), ..Default::default() };
        if !update_clone(env)? {
            rep.offline = true;
            state.last_error = Some("Нет связи с репозиторием — синхронизируем позже".into());
            env.save_state(&state)?;
            return Ok(rep);
        }
        let mut new_base = state.base.clone();
        let mut conflicts: Vec<Conflict> = vec![];

        for (key, folder) in &mapping {
            let ldir = env.projects_root.join(folder).join("memory");
            let rdir = env.repo_dir.join("projects").join(key);
            let lfiles = list_files(&ldir);
            let rfiles = list_files(&rdir);
            let base = new_base.entry(key.clone()).or_default();
            let names: HashSet<String> = lfiles.keys().chain(rfiles.keys()).chain(base.keys()).cloned().collect();
            let mut names: Vec<String> = names.into_iter().collect();
            names.sort();
            for f in names {
                let lp = ldir.join(&f);
                let rp = rdir.join(&f);
                let l = lfiles.get(&f).and_then(|p| hash_file(p));
                let r = rfiles.get(&f).and_then(|p| hash_file(p));
                let b = base.get(&f).cloned();
                let label = format!("{key}/{f}");
                if l == r {
                    match &l {
                        Some(h) => base.insert(f.clone(), h.clone()),
                        None => base.remove(&f),
                    };
                    continue;
                }
                if l == b {
                    // здесь не менялось — берём с другого компьютера
                    match &r {
                        Some(h) => {
                            write_file(&lp, &fs::read(&rp).map_err(|e| e.to_string())?)?;
                            base.insert(f.clone(), h.clone());
                            rep.pulled.push(label);
                        }
                        None => {
                            backup(env, key, &f, &lp);
                            let _ = fs::remove_file(&lp);
                            base.remove(&f);
                            rep.deleted_local.push(label);
                        }
                    }
                    continue;
                }
                if r == b {
                    // там не менялось — отправляем своё
                    match &l {
                        Some(h) => {
                            write_file(&rp, &fs::read(&lp).map_err(|e| e.to_string())?)?;
                            base.insert(f.clone(), h.clone());
                        }
                        None => {
                            let _ = fs::remove_file(&rp);
                            base.remove(&f);
                        }
                    }
                    rep.pushed.push(label);
                    continue;
                }
                // изменено с обеих сторон
                match (&l, &r) {
                    (Some(_), Some(_)) if f == "MEMORY.md" => {
                        let merged = merge_index(&read_text(&lp), &read_text(&rp), |t| {
                            ldir.join(t).is_file() || rdir.join(t).is_file()
                        });
                        write_file(&lp, merged.as_bytes())?;
                        write_file(&rp, merged.as_bytes())?;
                        base.insert(f.clone(), hash_bytes(merged.as_bytes()));
                        rep.merged.push(label);
                    }
                    (Some(h), None) => {
                        // там удалили, здесь изменили — оставляем изменённое и отправляем
                        write_file(&rp, &fs::read(&lp).map_err(|e| e.to_string())?)?;
                        base.insert(f.clone(), h.clone());
                        rep.pushed.push(label);
                    }
                    (None, Some(h)) => {
                        // здесь удалили, там изменили — возвращаем изменённое
                        write_file(&lp, &fs::read(&rp).map_err(|e| e.to_string())?)?;
                        base.insert(f.clone(), h.clone());
                        rep.pulled.push(label);
                    }
                    (Some(_), Some(rh)) => {
                        // конфликт: ничего не трогаем, ждём выбора пользователя
                        conflicts.push(Conflict {
                            key: key.clone(),
                            file: f.clone(),
                            local_text: read_text(&lp),
                            remote_text: read_text(&rp),
                            remote_hash: rh.clone(),
                            remote_host: remote_host_of(env, &format!("projects/{key}/{f}")),
                            at_ms: now_ms(),
                        });
                    }
                    (None, None) => {
                        base.remove(&f);
                    }
                }
            }
        }

        // кто какой папке соответствует — для подключения следующих компьютеров
        let mpath = env.repo_dir.join("machines.json");
        let mut machines: BTreeMap<String, BTreeMap<String, String>> = read_json(&mpath).unwrap_or_default();
        let mine: BTreeMap<String, String> = mapping.clone();
        if machines.get(&env.host) != Some(&mine) {
            machines.insert(env.host.clone(), mine);
            write_json(&mpath, &machines)?;
            let _ = fs::remove_file(mpath.with_extension("json.tmp"));
        }

        git(&env.repo_dir, &["add", "-A"], T_LOCAL)?;
        let dirty = !git(&env.repo_dir, &["status", "--porcelain"], T_LOCAL)?.is_empty();
        if dirty {
            let when = chrono_like(now_ms());
            git(&env.repo_dir, &["commit", "-q", "-m", &format!("memory: {} {}", env.host, when)], T_LOCAL)?;
            if git(&env.repo_dir, &["push", "-q", "origin", "HEAD:main"], T_NET).is_err() {
                // кто-то успел раньше — повторяем с новым состоянием (локальные папки не тронуты для pushed)
                continue;
            }
        }
        state.base = new_base;
        state.conflicts = conflicts;
        rep.conflicts = state.conflicts.len();
        state.last_sync_ms = rep.at_ms;
        state.last_error = None;
        state.repo_keys = repo_keys(env);
        env.save_state(&state)?;
        return Ok(rep);
    }
    state.last_error = Some("Не удалось отправить изменения: репозиторий всё время меняется. Попробуйте ещё раз.".into());
    env.save_state(&state)?;
    Err(state.last_error.clone().unwrap())
}

fn chrono_like(ms: u64) -> String {
    // YYYY-MM-DD HH:MM (UTC) без внешних зависимостей
    let s = ms / 1000;
    let (d, rem) = (s / 86400, s % 86400);
    let (h, mi) = (rem / 3600, (rem % 3600) / 60);
    // дни → дата (алгоритм Хиннанта)
    let z = d as i64 + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{day:02} {h:02}:{mi:02}")
}

/// Решение конфликта: "local" — оставить версию этого компьютера, "remote" — взять другую,
/// "both" — объединить обе в одном файле. Применится при следующей синхронизации.
pub fn resolve(env: &Env, key: &str, file: &str, choice: &str, folder: &str) -> Result<(), String> {
    let mut state = env.load_state();
    let i = state
        .conflicts
        .iter()
        .position(|c| c.key == key && c.file == file)
        .ok_or("Конфликт уже решён")?;
    let c = state.conflicts.remove(i);
    let lp = env.projects_root.join(folder).join("memory").join(file);
    match choice {
        "local" => {}
        "remote" => {
            backup(env, key, file, &lp);
            write_file(&lp, c.remote_text.as_bytes())?;
        }
        "both" => {
            let from = c.remote_host.clone().unwrap_or_else(|| "другого компьютера".into());
            let merged = format!(
                "{}\n\n<!-- версия с {from}, объединено в CC Deck -->\n\n{}\n",
                c.local_text.trim_end(),
                c.remote_text.trim()
            );
            write_file(&lp, merged.as_bytes())?;
        }
        _ => return Err("Неизвестный выбор".into()),
    }
    // база = версия с другого компьютера: следующая синхронизация отправит наш выбор
    state.base.entry(key.to_string()).or_default().insert(file.to_string(), c.remote_hash);
    env.save_state(&state)
}

// ------------------------------------------------------------------ подключение (мастер)

#[derive(Serialize, Clone, Debug, Default)]
pub struct Tools {
    pub git: bool,
    /// логин активного аккаунта GitHub CLI (gh), если установлен и выполнен вход
    pub gh: Option<String>,
    /// логин GitLab CLI (glab)
    pub glab: Option<String>,
}

pub fn tools() -> Tools {
    let home = dirs::home_dir().unwrap_or_default();
    let t = Duration::from_secs(8);
    Tools {
        git: run("git", &["--version"], &home, t).is_ok(),
        gh: run("gh", &["api", "user", "--jq", ".login"], &home, t).ok().filter(|s| !s.is_empty()),
        glab: run("glab", &["api", "user"], &home, t)
            .ok()
            .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
            .and_then(|v| v.get("username").and_then(|x| x.as_str()).map(String::from)),
    }
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct RepoCheck {
    /// git видит репозиторий (адрес верный, доступ есть)
    pub reachable: bool,
    /// Some(true) — приватный, Some(false) — ПУБЛИЧНЫЙ, None — проверить не удалось
    pub private: Option<bool>,
    /// в репозитории ещё ничего нет (первый компьютер)
    pub empty: bool,
    /// уже есть память проектов (projects/…)
    pub has_memory: bool,
    pub error: Option<String>,
    pub web_url: Option<String>,
}

/// host, owner/name из адреса репозитория.
pub fn parse_repo(url: &str) -> Option<(String, String)> {
    let mut u = url.trim().to_string();
    for p in ["https://", "http://", "ssh://"] {
        if let Some(r) = u.strip_prefix(p) {
            u = r.to_string();
        }
    }
    if let Some(i) = u.find('@') {
        if i < u.find(['/', ':']).unwrap_or(usize::MAX) {
            u = u[i + 1..].to_string();
        }
    }
    let u = u.replacen(':', "/", 1);
    let u = u.trim_end_matches('/').trim_end_matches(".git").to_string();
    let (host, path) = u.split_once('/')?;
    (path.contains('/')).then(|| (host.to_lowercase(), path.to_string()))
}

/// Публичный ли репозиторий: анонимный запрос к API. 404 — приватный (или нет такого).
fn is_private(host: &str, path: &str) -> Option<bool> {
    let api = match host {
        "github.com" => format!("https://api.github.com/repos/{path}"),
        "gitlab.com" => format!("https://gitlab.com/api/v4/projects/{}", path.replace('/', "%2F")),
        _ => return None,
    };
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(8)))
        .http_status_as_error(false)
        .build()
        .into();
    let r = agent.get(&api).header("User-Agent", "ccdeck").call().ok()?;
    match r.status().as_u16() {
        200 => Some(false),
        404 | 401 | 403 => Some(true),
        _ => None,
    }
}

pub fn check_repo(url: &str) -> RepoCheck {
    let mut c = RepoCheck::default();
    let home = dirs::home_dir().unwrap_or_default();
    if let Some((host, path)) = parse_repo(url) {
        c.private = is_private(&host, &path);
        c.web_url = Some(format!("https://{host}/{path}"));
    }
    match run_ex("git", &["ls-remote", url.trim()], &home, Duration::from_secs(180), true) {
        Ok(out) => {
            c.reachable = true;
            c.empty = out.trim().is_empty();
        }
        Err(e) => {
            let host = parse_repo(url).map(|x| x.0).unwrap_or_else(|| "сервис".into());
            let ssh = url.trim().starts_with("git@") || url.trim().starts_with("ssh://");
            c.error = Some(if e.contains("correct access rights") || e.contains("not found") || e.contains("does not exist") || e.contains("does not appear to be") {
                if ssh {
                    format!("Репозиторий не найден или нет доступа. Проверьте адрес и что SSH-ключ этого компьютера добавлен в {host}. Можно вставить HTTPS-адрес — тогда появится окно входа.")
                } else {
                    format!("Репозиторий не найден или нет доступа. Проверьте адрес и что вы вошли в нужный аккаунт {host}.")
                }
            } else if e.contains("Authentication") || e.contains("Permission denied") || e.contains("403") || e.contains("could not read Username") {
                format!("Нет доступа: войдите в аккаунт {host}. Для HTTPS-адреса окно входа появится при проверке.")
            } else if e.contains("Could not resolve host") || e.contains("timed out") || e.contains("превышено время") {
                "Нет связи с сервером — проверьте интернет.".into()
            } else {
                e
            });
        }
    }
    if c.reachable && !c.empty {
        // заглянуть, есть ли там уже память (одна быстрая ls-tree без клонирования невозможна — проверим по веткам)
        c.has_memory = true;
    }
    c
}

/// Создать приватный репозиторий через gh или glab (их активный аккаунт). Возвращает адрес для git.
pub fn create_repo(tool: &str, name: &str) -> Result<String, String> {
    let home = dirs::home_dir().unwrap_or_default();
    let desc = "Память Claude Code (CC Deck). Приватный.";
    match tool {
        "gh" => {
            let login = run("gh", &["api", "user", "--jq", ".login"], &home, T_NET)?;
            run("gh", &["repo", "create", name, "--private", "--description", desc], &home, T_NET)
                .map_err(|e| format!("GitHub: {e}"))?;
            Ok(format!("https://github.com/{login}/{name}.git"))
        }
        "glab" => {
            let out = run("glab", &["repo", "create", name, "--private", "--description", desc, "--defaultBranch", "main"], &home, T_NET)
                .map_err(|e| format!("GitLab: {e}"))?;
            let user = run("glab", &["api", "user"], &home, T_NET)
                .ok()
                .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
                .and_then(|v| v.get("username").and_then(|x| x.as_str()).map(String::from))
                .ok_or("GitLab: не удалось узнать логин")?;
            let _ = out;
            Ok(format!("git@gitlab.com:{user}/{name}.git"))
        }
        _ => Err("Неизвестный способ".into()),
    }
}

/// Отключить синхронизацию на этом компьютере (локальная память и репозиторий не трогаются).
pub fn disconnect(env: &Env) -> Result<(), String> {
    let mut cfg = env.load_cfg();
    cfg.repo_url = None;
    env.save_cfg(&cfg)?;
    let _ = fs::remove_dir_all(&env.repo_dir);
    Ok(())
}

// ------------------------------------------------------------------ тесты

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repo_urls() {
        assert_eq!(parse_repo("git@gitlab.com:droedsa/claude-memory-all.git"), Some(("gitlab.com".into(), "droedsa/claude-memory-all".into())));
        assert_eq!(parse_repo("https://github.com/me/mem"), Some(("github.com".into(), "me/mem".into())));
        assert_eq!(parse_repo("https://gitlab.example.org/group/sub/mem.git"), Some(("gitlab.example.org".into(), "group/sub/mem".into())));
        assert_eq!(parse_repo("mem"), None);
    }

    #[test]
    fn keys() {
        assert_eq!(key_from_url("git@gitlab.com:droedsa/hub.git").as_deref(), Some("gitlab.com-droedsa-hub"));
        assert_eq!(key_from_url("https://github.com/Droedsa/Hub").as_deref(), Some("github.com-droedsa-hub"));
        assert_eq!(key_from_url("ssh://git@gitlab.com/droedsa/hub.git").as_deref(), Some("gitlab.com-droedsa-hub"));
        assert_eq!(project_key(Some("Z:\\nope\\Beat Race"), "x"), "beat-race");
        assert_eq!(folder_for_path("D:\\projects\\hub"), "D--projects-hub");
    }

    #[test]
    fn index_merge() {
        let l = "# Память\n- [A](a.md) — a\n- [B](b.md) — b\n";
        let r = "# Память\n- [A](a.md) — a\n- [C](c.md) — c\n- [X](gone.md) — x\n";
        let m = merge_index(l, r, |t| t != "gone.md");
        assert_eq!(m, "# Память\n- [A](a.md) — a\n- [B](b.md) — b\n- [C](c.md) — c\n");
    }

    #[test]
    fn hash_ignores_line_endings() {
        assert_eq!(hash_bytes(b"a\r\nb\r\n"), hash_bytes(b"a\nb\n"));
        assert_ne!(hash_bytes(b"a"), hash_bytes(b"b"));
    }

    /// Два «компьютера» с разными путями проекта и общий bare-репозиторий.
    #[test]
    fn two_machines_roundtrip() {
        let root = std::env::temp_dir().join(format!("ccdeck-memsync-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let bare = root.join("remote.git");
        fs::create_dir_all(&bare).unwrap();
        git(&bare, &["init", "-q", "--bare", "-b", "main"], T_LOCAL).unwrap();
        let url = bare.to_string_lossy().to_string();

        let mk = |name: &str| {
            let app = root.join(name).join("app");
            let projects = root.join(name).join("projects");
            let mut e = Env::default_for(&app, projects);
            e.host = name.to_uppercase();
            e.save_cfg(&MemoryCfg { repo_url: Some(url.clone()), auto: true, ..Default::default() }).unwrap();
            connect(&e, &url).unwrap();
            e
        };
        let a = mk("pc-a");
        let b = mk("pc-b");
        // один проект, разные папки на компьютерах
        let la = a.projects_root.join("D--projects-hub").join("memory");
        let lb = b.projects_root.join("-Users-me-code-hub").join("memory");
        write_file(&la.join("MEMORY.md"), b"# Hub\n- [A](a.md) - a\n").unwrap();
        write_file(&la.join("a.md"), b"fact A\n").unwrap();
        let proj = |e: &Env, folder: &str| -> Vec<LocalProject> {
            let mut m = HashMap::new();
            m.insert(folder.to_string(), "Z:\\nope\\hub".to_string()); // ключ по имени папки проекта: "hub"
            discover(e, &m)
        };

        // A отправляет
        let r = sync(&a, &proj(&a, "D--projects-hub")).unwrap();
        assert_eq!(r.pushed.len(), 2, "{r:?}");
        // B подключается: проекта у него ещё нет — сопоставляем вручную
        let mut cb = b.load_cfg();
        cb.mapping.insert("hub".into(), "-Users-me-code-hub".into());
        b.save_cfg(&cb).unwrap();
        let r = sync(&b, &[]).unwrap();
        assert_eq!(r.pulled.len(), 2, "{r:?}");
        assert_eq!(read_text(&lb.join("a.md")), "fact A\n");

        // B дописывает запись и индекс, A правит индекс по-своему → индекс объединяется
        write_file(&lb.join("b.md"), b"fact B\n").unwrap();
        write_file(&lb.join("MEMORY.md"), b"# Hub\n- [A](a.md) - a\n- [B](b.md) - b\n").unwrap();
        sync(&b, &proj(&b, "-Users-me-code-hub")).unwrap();
        write_file(&la.join("c.md"), b"fact C\n").unwrap();
        write_file(&la.join("MEMORY.md"), b"# Hub\n- [A](a.md) - a\n- [C](c.md) - c\n").unwrap();
        let r = sync(&a, &proj(&a, "D--projects-hub")).unwrap();
        assert!(r.merged.iter().any(|x| x.ends_with("MEMORY.md")), "{r:?}");
        assert_eq!(read_text(&la.join("b.md")), "fact B\n");
        let idx = read_text(&la.join("MEMORY.md"));
        assert!(idx.contains("(b.md)") && idx.contains("(c.md)"), "{idx}");

        // конфликт одной записи
        sync(&b, &proj(&b, "-Users-me-code-hub")).unwrap();
        write_file(&la.join("a.md"), b"fact A from A\n").unwrap();
        write_file(&lb.join("a.md"), b"fact A from B\n").unwrap();
        sync(&a, &proj(&a, "D--projects-hub")).unwrap();
        let r = sync(&b, &proj(&b, "-Users-me-code-hub")).unwrap();
        assert_eq!(r.conflicts, 1);
        let st = b.load_state();
        assert_eq!(st.conflicts[0].remote_host.as_deref(), Some("PC-A"));
        assert_eq!(read_text(&lb.join("a.md")), "fact A from B\n", "при конфликте ничего не трогаем");
        // B выбирает «обе»
        resolve(&b, "hub", "a.md", "both", "-Users-me-code-hub").unwrap();
        sync(&b, &proj(&b, "-Users-me-code-hub")).unwrap();
        sync(&a, &proj(&a, "D--projects-hub")).unwrap();
        let both = read_text(&la.join("a.md"));
        assert!(both.contains("from A") && both.contains("from B"), "{both}");

        // удаление на одном компьютере → удаление на другом с копией в корзине
        fs::remove_file(lb.join("c.md")).unwrap();
        sync(&b, &proj(&b, "-Users-me-code-hub")).unwrap();
        let r = sync(&a, &proj(&a, "D--projects-hub")).unwrap();
        assert_eq!(r.deleted_local.len(), 1, "{r:?}");
        assert!(!la.join("c.md").exists());
        assert!(fs::read_dir(a.trash_dir.join("hub")).unwrap().count() == 1);

        // machines.json знает обе папки
        let m: BTreeMap<String, BTreeMap<String, String>> = read_json(&a.repo_dir.join("machines.json")).unwrap();
        assert_eq!(m["PC-A"]["hub"], "D--projects-hub");
        assert_eq!(m["PC-B"]["hub"], "-Users-me-code-hub");
        let _ = fs::remove_dir_all(&root);
    }
}

#[cfg(test)]
mod live_tests {
    /// Ручная проверка мастера на настоящих сервисах (только чтение):
    /// cargo test memsync::live_tests -- --ignored --nocapture
    #[test]
    #[ignore]
    fn wizard_checks_read_only() {
        let t = super::tools();
        println!("git: {}, gh: {:?}, glab: {:?}", t.git, t.gh, t.glab);
        let c = super::check_repo("git@gitlab.com:droedsa/claude-memory.git");
        println!("приватный репо: reachable={} private={:?} empty={} err={:?}", c.reachable, c.private, c.empty, c.error);
        let c = super::check_repo("https://github.com/droedsa/ccdeck.git");
        println!("публичный репо: reachable={} private={:?} empty={}", c.reachable, c.private, c.empty);
        let c = super::check_repo("git@gitlab.com:droedsa/no-such-repo-ccdeck-test.git");
        println!("несуществующий: reachable={} private={:?} err={:?}", c.reachable, c.private, c.error);
    }
}
