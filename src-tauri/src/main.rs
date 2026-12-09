// 文件夹思维导图（Rust 版）
// 扫描指定文件夹，以思维导图形式展示，并自动同步变化。
// 本程序只读取文件夹，不会修改、移动或删除任何文件。
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde::{Deserialize, Serialize};
use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

// ---------- 设置 ----------
#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
struct Config {
    root: String,
    scan_interval_seconds: f64,
    ignore_names: Vec<String>,
    recent: Vec<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            root: String::new(),
            scan_interval_seconds: 2.0,
            ignore_names: [".cache", "desktop.ini", "Thumbs.db", ".DS_Store", "~$*"]
                .iter()
                .map(|s| s.to_string())
                .collect(),
            recent: vec![],
        }
    }
}

/// 设置文件优先放在 exe 旁边（settings.json），那里不可写时放到 %APPDATA%\FolderMindMap
fn config_path() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let p = dir.join("settings.json");
            if p.exists() {
                return p;
            }
            let probe = dir.join(".fmm_write_test");
            if fs::write(&probe, b"").is_ok() {
                let _ = fs::remove_file(&probe);
                return p;
            }
        }
    }
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("FolderMindMap");
    let _ = fs::create_dir_all(&base);
    base.join("settings.json")
}

fn load_config(p: &Path) -> Config {
    match fs::read_to_string(p) {
        Ok(s) => serde_json::from_str(s.trim_start_matches('\u{feff}')).unwrap_or_default(),
        Err(_) => {
            let c = Config::default();
            save_config(p, &c);
            c
        }
    }
}

fn save_config(p: &Path, c: &Config) {
    if let Ok(s) = serde_json::to_string_pretty(c) {
        let _ = fs::write(p, s);
    }
}

// ---------- 扫描 ----------
#[derive(Serialize)]
struct Node {
    n: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    d: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    c: Option<Vec<Node>>,
    s: u64,
    m: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    f: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    err: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    missing: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    root: Option<String>,
}

impl Node {
    fn dir(name: String) -> Self {
        Node { n: name, d: Some(1), c: Some(vec![]), s: 0, m: 0, f: Some(0), err: None, missing: None, root: None }
    }
}

fn secs(t: std::io::Result<SystemTime>) -> i64 {
    t.ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn now_secs() -> i64 {
    secs(Ok(SystemTime::now()))
}

fn is_ignored(name: &str, ign: &[String]) -> bool {
    ign.iter().any(|pat| match pat.strip_suffix('*') {
        Some(prefix) => name.starts_with(prefix),
        None => name == pat,
    })
}

fn display_name(path: &Path) -> String {
    path.file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned())
}

fn scan_dir(path: &Path, ign: &[String]) -> Node {
    let mut node = Node::dir(display_name(path));
    node.m = secs(fs::metadata(path).and_then(|m| m.modified()));
    let rd = match fs::read_dir(path) {
        Ok(r) => r,
        Err(_) => {
            node.err = Some(1);
            return node;
        }
    };
    let mut dirs = Vec::new();
    let mut files = Vec::new();
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if is_ignored(&name, ign) {
            continue;
        }
        let ft = match e.file_type() {
            Ok(t) => t,
            Err(_) => continue,
        };
        // 符号链接 / 目录联接不跟随，避免循环
        if ft.is_dir() {
            dirs.push(scan_dir(&e.path(), ign));
        } else if let Ok(md) = e.metadata() {
            files.push(Node {
                n: name,
                d: None,
                c: None,
                s: md.len(),
                m: secs(md.modified()),
                f: None,
                err: None,
                missing: None,
                root: None,
            });
        }
    }
    dirs.sort_by_cached_key(|x| x.n.to_lowercase());
    files.sort_by_cached_key(|x| x.n.to_lowercase());
    node.s = dirs.iter().map(|d| d.s).sum::<u64>() + files.iter().map(|f| f.s).sum::<u64>();
    node.f = Some(dirs.iter().map(|d| d.f.unwrap_or(0)).sum::<u64>() + files.len() as u64);
    dirs.extend(files);
    node.c = Some(dirs);
    node
}

type Flat = HashMap<String, (u8, i64, u64)>;

fn flatten(node: &Node, prefix: &str, out: &mut Flat) {
    if let Some(children) = &node.c {
        for ch in children {
            let p = if prefix.is_empty() { ch.n.clone() } else { format!("{}/{}", prefix, ch.n) };
            out.insert(p.clone(), (ch.d.unwrap_or(0), ch.m, ch.s));
            if ch.d.is_some() {
                flatten(ch, &p, out);
            }
        }
    }
}

// ---------- 状态 ----------
#[derive(Serialize, Clone)]
struct Change {
    id: u64,
    t: i64,
    kind: &'static str,
    path: String,
    dir: u8,
}

struct Inner {
    root: String,
    gen: u64,
    tree_json: String,
    version: String,
    flat: Flat,
    changes: Vec<Change>,
    seq: u64,
}

struct AppState {
    inner: Mutex<Inner>,
    cfg: Mutex<Config>,
    cfg_path: PathBuf,
}

fn top_only(paths: &[String]) -> Vec<String> {
    let set: HashSet<&str> = paths.iter().map(|s| s.as_str()).collect();
    paths
        .iter()
        .filter(|p| match p.rfind('/') {
            None => true,
            Some(k) => !set.contains(&p[..k]),
        })
        .cloned()
        .collect()
}

fn record_changes(i: &mut Inner, new: &Flat) {
    let now = now_secs();
    let mut events: Vec<(&'static str, String, u8)> = Vec::new();
    {
        let old = &i.flat;
        let mut added: Vec<String> = new.keys().filter(|p| !old.contains_key(*p)).cloned().collect();
        let mut removed: Vec<String> = old.keys().filter(|p| !new.contains_key(*p)).cloned().collect();
        let mut modified: Vec<String> = new
            .iter()
            .filter(|(p, v)| v.0 == 0 && old.get(*p).map_or(false, |o| (o.1, o.2) != (v.1, v.2)))
            .map(|(p, _)| p.clone())
            .collect();
        added.sort();
        removed.sort();
        modified.sort();
        let lists = [("added", top_only(&added)), ("removed", top_only(&removed)), ("modified", modified)];
        for (kind, paths) in lists {
            for p in paths {
                let dir = new.get(&p).or_else(|| old.get(&p)).map(|v| v.0).unwrap_or(0);
                events.push((kind, p, dir));
            }
        }
    }
    for (kind, path, dir) in events {
        i.seq += 1;
        let id = i.seq;
        i.changes.push(Change { id, t: now, kind, path, dir });
    }
    let n = i.changes.len();
    if n > 300 {
        i.changes.drain(..n - 300);
    }
}

impl AppState {
    /// 重新扫描；内容有变化时返回 true
    fn rescan(&self) -> bool {
        let (root, gen) = {
            let i = self.inner.lock().unwrap();
            (i.root.clone(), i.gen)
        };
        let ign = self.cfg.lock().unwrap().ignore_names.clone();
        let rp = PathBuf::from(&root);
        let mut tree = if !root.is_empty() && rp.is_dir() {
            scan_dir(&rp, &ign)
        } else {
            let mut t = Node::dir(display_name(&rp));
            t.missing = Some(1);
            t
        };
        tree.root = Some(root);
        let mut flat = Flat::new();
        flatten(&tree, "", &mut flat);
        let json = serde_json::to_string(&tree).unwrap_or_else(|_| "{}".into());
        let mut h = DefaultHasher::new();
        json.hash(&mut h);
        let ver = format!("{:016x}", h.finish());

        let mut i = self.inner.lock().unwrap();
        if i.gen != gen || i.version == ver {
            return false;
        }
        if !i.flat.is_empty() {
            record_changes(&mut i, &flat);
        }
        i.flat = flat;
        i.tree_json = json;
        i.version = ver;
        true
    }

    fn info(&self) -> Info {
        let c = self.cfg.lock().unwrap();
        Info {
            root: c.root.clone(),
            recent: c
                .recent
                .iter()
                .map(|p| Recent { path: p.clone(), exists: Path::new(p).is_dir() })
                .collect(),
        }
    }

    fn apply_root(&self, root: String) -> Info {
        {
            let mut c = self.cfg.lock().unwrap();
            c.root = root.clone();
            c.recent.retain(|r| !r.eq_ignore_ascii_case(&root));
            c.recent.insert(0, root.clone());
            c.recent.truncate(10);
            save_config(&self.cfg_path, &c);
        }
        {
            let mut i = self.inner.lock().unwrap();
            i.root = root;
            i.gen += 1;
            i.flat.clear();
            i.changes.clear();
            i.version.clear();
            i.tree_json.clear();
        }
        self.rescan();
        self.info()
    }
}

type St<'a> = State<'a, Arc<AppState>>;

#[derive(Serialize)]
struct Recent {
    path: String,
    exists: bool,
}

#[derive(Serialize)]
struct Info {
    root: String,
    recent: Vec<Recent>,
}

#[derive(Serialize)]
struct TreeResp {
    json: String,
    version: String,
}

#[derive(Serialize)]
struct VersionResp {
    version: String,
    changes: Vec<Change>,
}

fn normalize_root(raw: &str) -> Result<String, String> {
    let mut s = raw.trim().trim_matches('"').trim().replace('/', "\\");
    while s.len() > 3 && s.ends_with('\\') {
        s.pop();
    }
    if s.len() == 2 && s.ends_with(':') {
        s.push('\\');
    }
    if s.is_empty() || !Path::new(&s).is_dir() {
        return Err(format!("找不到文件夹：{}", raw.trim()));
    }
    Ok(s)
}

/// 把相对路径（用 / 分隔）转成绝对路径，并确保仍在根目录内
fn safe_path(root: &str, rel: &str) -> Result<PathBuf, String> {
    let mut p = PathBuf::from(root);
    for part in rel.split('/').filter(|s| !s.is_empty()) {
        if part == ".." || part == "." || part.contains('\\') || part.contains(':') {
            return Err("路径越界".into());
        }
        p.push(part);
    }
    if !p.exists() {
        return Err("文件不存在".into());
    }
    Ok(p)
}

fn current_root(state: &AppState) -> String {
    state.inner.lock().unwrap().root.clone()
}

// ---------- 前端调用的命令 ----------
#[tauri::command]
fn get_info(state: St<'_>) -> Info {
    state.info()
}

#[tauri::command]
fn get_tree(state: St<'_>) -> TreeResp {
    let i = state.inner.lock().unwrap();
    TreeResp { json: i.tree_json.clone(), version: i.version.clone() }
}

#[tauri::command]
fn get_version(state: St<'_>) -> VersionResp {
    let i = state.inner.lock().unwrap();
    let n = i.changes.len();
    VersionResp { version: i.version.clone(), changes: i.changes[n.saturating_sub(100)..].to_vec() }
}

#[tauri::command]
fn open_item(state: St<'_>, path: String) -> Result<(), String> {
    let full = safe_path(&current_root(&state), &path)?;
    tauri_plugin_opener::open_path(full, None::<&str>).map_err(|e| e.to_string())
}

#[tauri::command]
fn reveal_item(state: St<'_>, path: String) -> Result<(), String> {
    let full = safe_path(&current_root(&state), &path)?;
    tauri_plugin_opener::reveal_item_in_dir(full).map_err(|e| e.to_string())
}

#[tauri::command]
async fn set_root(state: St<'_>, root: String) -> Result<Info, String> {
    let r = normalize_root(&root)?;
    Ok(state.apply_root(r))
}

#[tauri::command]
fn forget_recent(state: St<'_>, root: String) -> Info {
    {
        let mut c = state.cfg.lock().unwrap();
        c.recent.retain(|r| r != &root);
        save_config(&state.cfg_path, &c);
    }
    state.info()
}

#[tauri::command]
async fn pick_folder(window: WebviewWindow, state: St<'_>) -> Result<Option<Info>, String> {
    let mut dlg = window.dialog().file().set_title("选择要显示的文件夹").set_parent(&window);
    let cur = current_root(&state);
    if !cur.is_empty() && Path::new(&cur).is_dir() {
        dlg = dlg.set_directory(&cur);
    }
    match dlg.blocking_pick_folder() {
        Some(fp) => {
            let p = fp.into_path().map_err(|e| e.to_string())?;
            let r = normalize_root(&p.to_string_lossy())?;
            Ok(Some(state.apply_root(r)))
        }
        None => Ok(None),
    }
}

fn main() {
    let cfg_path = config_path();
    let cfg = load_config(&cfg_path);
    let state = Arc::new(AppState {
        inner: Mutex::new(Inner {
            root: cfg.root.clone(),
            gen: 0,
            tree_json: String::new(),
            version: String::new(),
            flat: Flat::new(),
            changes: vec![],
            seq: 0,
        }),
        cfg: Mutex::new(cfg),
        cfg_path,
    });

    // 后台定时检查变化
    let watcher = state.clone();
    std::thread::spawn(move || loop {
        watcher.rescan();
        let iv = watcher.cfg.lock().unwrap().scan_interval_seconds.max(0.5);
        std::thread::sleep(Duration::from_secs_f64(iv));
    });

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(state)
        .invoke_handler(tauri::generate_handler![
            get_info,
            get_tree,
            get_version,
            open_item,
            reveal_item,
            set_root,
            forget_recent,
            pick_folder
        ])
        .run(tauri::generate_context!())
        .expect("启动失败");
}
