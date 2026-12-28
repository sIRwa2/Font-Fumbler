#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use ff_core::{formats, fumble, meta, scan, sort, themes, Collection, Family, Folder, Library, Loose, FONT_EXTENSIONS};
use serde::Serialize;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
use tauri_plugin_updater::UpdaterExt;

struct AppState {
    db_path: PathBuf,
    lib: Mutex<Library>,
    scanning: Mutex<HashSet<i64>>,
    /// Last font file read for the overview page, so clicking through
    /// glyphs does not fetch the file from the network again.
    last_file: Mutex<Option<(String, Arc<formats::Opened>)>>,
    /// Font files opened directly (Open with, or dropped on the window).
    /// They are readable even though they are not in the index.
    loose: Mutex<HashSet<String>>,
    /// File the app was started with, until the window asks for it.
    opened: Mutex<Option<String>>,
    /// Held while the system font folders are being read.
    installed_lock: Mutex<()>,
    /// Hands .fumble file contents to the thread that writes them.
    fumble_tx: Mutex<std::sync::mpsc::Sender<Vec<(PathBuf, String)>>>,
    /// Minimizing puts the main window in the system tray (a setting).
    tray: AtomicBool,
    /// The app's own data folder.
    data_dir: PathBuf,
    /// Where the .fumble files are kept (a setting).
    fumble_place: Mutex<FumblePlace>,
    /// Held while a .fumble file is written or the files are moved, so a
    /// write that was already queued cannot bring a removed file back.
    fumble_io: Mutex<()>,
}

/// Where the .fumble files are kept.
#[derive(Clone, PartialEq)]
enum FumblePlace {
    /// One in the root of each library folder, next to the fonts.
    Folders,
    /// All together in the app's own data folder.
    App,
    /// All together in a folder the user chose.
    Dir(PathBuf),
    /// Not kept at all.
    Off,
}

/// The setting, in the app's data folder. A file rather than a browser
/// setting, because the scan at startup reads and writes the .fumble files
/// before the window has loaded.
const FUMBLE_SETTING: &str = "fumble-place.json";

impl FumblePlace {
    fn load(data_dir: &Path) -> Self {
        let v: serde_json::Value = std::fs::read_to_string(data_dir.join(FUMBLE_SETTING))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        match (v["kind"].as_str(), v["dir"].as_str()) {
            (Some("app"), _) => Self::App,
            (Some("dir"), Some(d)) if !d.is_empty() => Self::Dir(PathBuf::from(d)),
            (Some("off"), _) => Self::Off,
            _ => Self::Folders,
        }
    }

    fn kind(&self) -> &'static str {
        match self {
            Self::Folders => "folders",
            Self::App => "app",
            Self::Dir(_) => "dir",
            Self::Off => "off",
        }
    }

    /// The one folder all the files are kept in, when that is the setting.
    fn central(&self, data_dir: &Path) -> Option<PathBuf> {
        match self {
            Self::App => Some(data_dir.join("fumble")),
            Self::Dir(d) => Some(d.clone()),
            _ => None,
        }
    }

    /// Where the file of a library folder is kept, given the place it has
    /// inside that folder (`fumble::path_in`). None: nowhere.
    fn file_for(&self, data_dir: &Path, in_folder: &Path) -> Option<PathBuf> {
        match self {
            Self::Folders => Some(in_folder.to_path_buf()),
            Self::Off => None,
            _ => self.central(data_dir).map(|dir| dir.join(central_name(in_folder.parent().unwrap_or(Path::new(""))))),
        }
    }
}

/// The name a library folder's file gets when all files share one folder:
/// the folder's own name for the reader, a hash of its whole path to keep
/// two folders with the same name apart.
fn central_name(folder: &Path) -> String {
    let hash = folder.to_string_lossy().bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3));
    let name: String = folder
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
        .chars()
        .map(|c| if c.is_alphanumeric() || " -_".contains(c) { c } else { '_' })
        .collect();
    format!("{}-{:08x}{}", if name.is_empty() { "folder" } else { name.as_str() }, hash as u32, fumble::FILE_NAME)
}

/// Reads a library folder's .fumble file from where the setting keeps it.
/// Ok(None): no file yet. Err: not readable now, so load and write nothing.
fn read_fumble(state: &AppState, root: &str) -> Result<Option<String>, ()> {
    let place = state.fumble_place.lock().unwrap().clone();
    if place.central(&state.data_dir).is_none() {
        return fumble::read_file(root).map_err(|_| ());
    }
    if !Path::new(root).is_dir() {
        return Err(());
    }
    let Some(file) = place.file_for(&state.data_dir, &fumble::path_in(root)) else { return Ok(None) };
    match std::fs::read_to_string(file) {
        Ok(text) => Ok(Some(text)),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err(()),
    }
}

#[derive(Serialize)]
struct FumbleSetting {
    kind: &'static str,
    /// The chosen folder, when there is one.
    dir: String,
    /// Where "the app's own folder" is.
    app_dir: String,
    removed: usize,
    /// Library folders whose old file could not be removed.
    failed: Vec<String>,
}

fn fumble_setting(state: &AppState, removed: usize, failed: Vec<String>) -> FumbleSetting {
    let place = state.fumble_place.lock().unwrap();
    FumbleSetting {
        kind: place.kind(),
        dir: if let FumblePlace::Dir(d) = &*place { d.to_string_lossy().into_owned() } else { String::new() },
        app_dir: FumblePlace::App.central(&state.data_dir).unwrap_or_default().to_string_lossy().into_owned(),
        removed,
        failed,
    }
}

#[tauri::command]
fn fumble_place(state: State<AppState>) -> FumbleSetting {
    fumble_setting(&state, 0, vec![])
}

/// Changes where the .fumble files are kept: writes them in the new place
/// and removes them from the old one. Taking them out of the font folders
/// asks first.
#[tauri::command]
async fn set_fumble_place(app: AppHandle, state: State<'_, AppState>, kind: String, dir: Option<String>) -> R<FumbleSetting> {
    let new = match (kind.as_str(), dir) {
        ("folders", _) => FumblePlace::Folders,
        ("app", _) => FumblePlace::App,
        ("off", _) => FumblePlace::Off,
        ("dir", Some(d)) if !d.trim().is_empty() => FumblePlace::Dir(PathBuf::from(d)),
        _ => return Err("Choose a folder first.".into()),
    };
    let old = state.fumble_place.lock().unwrap().clone();
    if new == old {
        return Ok(fumble_setting(&state, 0, vec![]));
    }
    let folders = state.lib.lock().unwrap().folders().map_err(e)?;
    let central = new.central(&state.data_dir);
    if old == FumblePlace::Folders {
        let from = match folders.len() {
            1 => "your library folder".to_string(),
            n => format!("all {n} library folders"),
        };
        let first = match &central {
            Some(dir) => format!("Move the .fumble files out of {from}?\n\nThey will be kept in {} instead.", dir.display()),
            None => format!("Remove the .fumble file from {from}?\n\nNo .fumble files are kept until you change this setting again."),
        };
        let text = format!(
            "{first}\n\n\
             These files keep your collections, OK marks, license notes and hand-set categories next to the fonts, \
             so they travel with the folder and reach everyone else who opens it.\n\n\
             Nothing is lost on this PC. But other people and other PCs that use these folders will no longer get them, \
             and the files in the font folders are deleted for good, not moved to the {}.",
            if cfg!(windows) { "Recycle Bin" } else { "Trash" }
        );
        let mut dialog = app
            .dialog()
            .message(text)
            .title(if central.is_some() { "Move .fumble files" } else { "Remove .fumble files" })
            .kind(MessageDialogKind::Warning)
            .buttons(MessageDialogButtons::OkCancelCustom(if central.is_some() { "Move" } else { "Remove" }.to_string(), "Cancel".to_string()));
        if let Some(win) = app.get_webview_window("main") {
            dialog = dialog.parent(&win);
        }
        if !dialog.blocking_show() {
            return Ok(fumble_setting(&state, 0, vec![]));
        }
    }
    if let Some(dir) = &central {
        std::fs::create_dir_all(dir).map_err(|err| format!("Could not use {}: {err}", dir.display()))?;
    }
    let saved = serde_json::json!({ "kind": new.kind(), "dir": if let FumblePlace::Dir(d) = &new { d.to_string_lossy().into_owned() } else { String::new() } });
    std::fs::write(state.data_dir.join(FUMBLE_SETTING), saved.to_string()).map_err(e)?;
    let (mut removed, mut failed) = (0, vec![]);
    {
        let _io = state.fumble_io.lock().unwrap();
        *state.fumble_place.lock().unwrap() = new.clone();
        for folder in &folders {
            let in_folder = fumble::path_in(&folder.path);
            let Some(old_file) = old.file_for(&state.data_dir, &in_folder) else { continue };
            if new.file_for(&state.data_dir, &in_folder).as_ref() == Some(&old_file) {
                continue;
            }
            match std::fs::remove_file(&old_file) {
                Ok(()) => removed += 1,
                // No file there. In a font folder that only counts when the folder itself can be reached.
                Err(err) if err.kind() == std::io::ErrorKind::NotFound && (old != FumblePlace::Folders || Path::new(&folder.path).is_dir()) => {}
                Err(_) => failed.push(folder.path.clone()),
            }
        }
    }
    // The index holds everything: write it out in the new place.
    save_fumble(&state);
    Ok(fumble_setting(&state, removed, failed))
}

/// Brings the main window back, from the tray or from the taskbar.
fn show_main(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
    }
}

/// Turns minimizing to the system tray on or off. The tray icon is only
/// there while the setting is on.
#[tauri::command]
fn set_tray(app: AppHandle, state: State<AppState>, on: bool) -> R<()> {
    state.tray.store(on, Ordering::Relaxed);
    if !on {
        app.remove_tray_by_id("main");
        // Never leave the window hidden with no icon to bring it back.
        if app.get_webview_window("main").map_or(false, |w| !w.is_visible().unwrap_or(true)) {
            show_main(&app);
        }
        return Ok(());
    }
    if app.tray_by_id("main").is_some() {
        return Ok(());
    }
    let show = MenuItem::with_id(&app, "show", "Show Font Fumbler", true, None::<&str>).map_err(e)?;
    let quit = MenuItem::with_id(&app, "quit", "Quit", true, None::<&str>).map_err(e)?;
    let menu = Menu::with_items(&app, &[&show, &quit]).map_err(e)?;
    let mut tray = TrayIconBuilder::with_id("main")
        .tooltip("Font Fumbler")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => show_main(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                show_main(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(&app).map_err(e)?;
    Ok(())
}

/// The minimize button, while minimizing to the tray is on.
#[tauri::command]
fn to_tray(app: AppHandle, state: State<AppState>) -> R<()> {
    let Some(win) = app.get_webview_window("main") else { return Ok(()) };
    if state.tray.load(Ordering::Relaxed) && app.tray_by_id("main").is_some() {
        win.hide().map_err(e)
    } else {
        win.minimize().map_err(e)
    }
}

/// Queues the .fumble files for writing after something they hold changed.
/// The writing happens on its own thread so a slow share never stalls the app.
fn save_fumble(state: &AppState) {
    if *state.fumble_place.lock().unwrap() == FumblePlace::Off {
        return;
    }
    if let Ok(docs) = state.lib.lock().unwrap().fumble_documents() {
        let _ = state.fumble_tx.lock().unwrap().send(docs);
    }
}

/// The command that opens a folder or link in the desktop's own program.
/// Not used on Windows.
#[cfg(not(target_os = "windows"))]
fn opener() -> &'static str {
    if cfg!(target_os = "macos") { "open" } else { "xdg-open" }
}

/// Where the system keeps installed fonts: for everyone, and for this user.
fn installed_font_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if cfg!(target_os = "windows") {
        if let Some(win) = std::env::var_os("WINDIR") {
            dirs.push(PathBuf::from(win).join("Fonts"));
        }
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            dirs.push(PathBuf::from(local).join("Microsoft").join("Windows").join("Fonts"));
        }
    } else if cfg!(target_os = "macos") {
        dirs.push(PathBuf::from("/System/Library/Fonts"));
        dirs.push(PathBuf::from("/Library/Fonts"));
        if let Some(home) = std::env::var_os("HOME") {
            dirs.push(PathBuf::from(home).join("Library").join("Fonts"));
        }
    } else {
        dirs.push(PathBuf::from("/usr/share/fonts"));
        dirs.push(PathBuf::from("/usr/local/share/fonts"));
        if let Some(home) = std::env::var_os("HOME") {
            dirs.push(PathBuf::from(&home).join(".fonts"));
            dirs.push(PathBuf::from(&home).join(".local").join("share").join("fonts"));
        }
    }
    dirs
}

fn spawn_fumble_writer(app: AppHandle) -> std::sync::mpsc::Sender<Vec<(PathBuf, String)>> {
    let (tx, rx) = std::sync::mpsc::channel::<Vec<(PathBuf, String)>>();
    std::thread::spawn(move || {
        let mut written: std::collections::HashMap<PathBuf, String> = Default::default();
        while let Ok(mut docs) = rx.recv() {
            while let Ok(newer) = rx.try_recv() {
                docs = newer;
            }
            let state = app.state::<AppState>();
            for (path, text) in docs {
                let _io = state.fumble_io.lock().unwrap();
                // Where the setting keeps it now, which may have changed since it was queued.
                let Some(target) = state.fumble_place.lock().unwrap().file_for(&state.data_dir, &path) else { break };
                // Also written again when the file has gone since: moved
                // with the setting, or removed by hand.
                if written.get(&target) == Some(&text) && target.exists() {
                    continue;
                }
                if target != path {
                    let _ = std::fs::create_dir_all(target.parent().unwrap_or(Path::new("")));
                }
                match fumble::write_file(&target, &text) {
                    Ok(()) => { written.insert(target, text); }
                    Err(err) => { let _ = app.emit("fumble-error", format!("Could not save {}: {err}", target.display())); }
                }
            }
        }
    });
    tx
}

fn is_font_file(path: &Path) -> bool {
    path.is_file()
        && path.extension().and_then(|x| x.to_str()).map_or(false, |x| FONT_EXTENSIONS.contains(&x.to_ascii_lowercase().as_str()))
}

/// The first command-line argument that is a font file, if any.
fn font_arg(args: impl Iterator<Item = String>) -> Option<String> {
    args.skip(1).find(|a| is_font_file(Path::new(a)))
}

fn readable(state: &AppState, path: &str) -> R<bool> {
    Ok(state.loose.lock().unwrap().contains(path) || state.lib.lock().unwrap().has_file(path).map_err(e)?)
}

type R<T> = Result<T, String>;

fn e<E: std::fmt::Display>(err: E) -> String {
    err.to_string()
}

#[derive(Serialize)]
struct LibraryData {
    folders: Vec<Folder>,
    collections: Vec<Collection>,
    families: Vec<Family>,
    scanning: Vec<i64>,
}

#[tauri::command]
fn get_library(state: State<AppState>) -> R<LibraryData> {
    let lib = state.lib.lock().unwrap();
    Ok(LibraryData {
        folders: lib.folders().map_err(e)?,
        collections: lib.collections().map_err(e)?,
        families: lib.families().map_err(e)?,
        scanning: state.scanning.lock().unwrap().iter().copied().collect(),
    })
}

fn start_scan(app: &AppHandle, folder_id: i64) -> R<()> {
    let state = app.state::<AppState>();
    let root = state.lib.lock().unwrap().folder_path(folder_id).map_err(e)?;
    if !state.scanning.lock().unwrap().insert(folder_id) {
        return Ok(()); // already running
    }
    let db_path = state.db_path.clone();
    let app = app.clone();
    std::thread::spawn(move || {
        // See which fonts are installed on this PC (quick after the first time).
        {
            let state = app.state::<AppState>();
            let _one_at_a_time = state.installed_lock.lock().unwrap();
            let _ = scan::scan_installed(&db_path, &installed_font_dirs());
        }
        // Pick up collections and approvals stored with the folder first.
        // The file is read before taking the lock, in case the share is slow.
        match read_fumble(&app.state::<AppState>(), &root) {
            Ok(text) => {
                if let Err(err) = app.state::<AppState>().lib.lock().unwrap().apply_fumble(folder_id, text.as_deref()) {
                    let _ = app.emit("fumble-error", err.to_string());
                }
            }
            Err(_) => {} // folder not reachable: leave its file alone this session
        }
        let progress = |p: scan::Progress| {
            let _ = app.emit("scan-progress", p);
        };
        let result = scan::scan_folder(&db_path, folder_id, Path::new(&root), &progress);
        app.state::<AppState>().scanning.lock().unwrap().remove(&folder_id);
        save_fumble(&app.state::<AppState>());
        let payload = match result {
            Ok(sum) => serde_json::json!({ "folder_id": folder_id, "summary": sum }),
            Err(err) => serde_json::json!({ "folder_id": folder_id, "error": err.to_string() }),
        };
        let _ = app.emit("scan-done", payload);
    });
    Ok(())
}

#[tauri::command]
async fn pick_folder(app: AppHandle) -> R<Option<String>> {
    Ok(app
        .dialog()
        .file()
        .set_title("Choose a font folder")
        .blocking_pick_folder()
        .and_then(|p| p.into_path().ok())
        .map(|p| p.to_string_lossy().into_owned()))
}

#[tauri::command]
fn add_folder(app: AppHandle, state: State<AppState>, path: String) -> R<i64> {
    let id = state.lib.lock().unwrap().add_folder(&path).map_err(e)?;
    start_scan(&app, id)?;
    Ok(id)
}

#[tauri::command]
fn remove_folder(state: State<AppState>, id: i64) -> R<()> {
    if state.scanning.lock().unwrap().contains(&id) {
        return Err("This folder is still being scanned. Try again when it finishes.".into());
    }
    state.lib.lock().unwrap().remove_folder(id).map_err(e)
}

#[tauri::command]
fn rescan(app: AppHandle, state: State<AppState>, folder_id: Option<i64>) -> R<()> {
    let ids: Vec<i64> = match folder_id {
        Some(id) => vec![id],
        None => state.lib.lock().unwrap().folders().map_err(e)?.into_iter().map(|f| f.id).collect(),
    };
    for id in ids {
        start_scan(&app, id)?;
    }
    Ok(())
}

#[tauri::command]
fn create_collection(state: State<AppState>, name: String) -> R<i64> {
    let id = state.lib.lock().unwrap().create_collection(&name).map_err(e)?;
    save_fumble(&state);
    Ok(id)
}

#[tauri::command]
fn rename_collection(state: State<AppState>, id: i64, name: String) -> R<()> {
    state.lib.lock().unwrap().rename_collection(id, &name).map_err(e)?;
    save_fumble(&state);
    Ok(())
}

#[tauri::command]
fn set_collection_font(state: State<AppState>, id: i64, font: String, style: String) -> R<()> {
    state.lib.lock().unwrap().set_collection_font(id, &font, &style).map_err(e)
}

#[tauri::command]
fn set_collection_color(state: State<AppState>, id: i64, color: String) -> R<()> {
    state.lib.lock().unwrap().set_collection_color(id, &color).map_err(e)
}

#[tauri::command]
fn reorder_collections(state: State<AppState>, ids: Vec<i64>) -> R<()> {
    state.lib.lock().unwrap().reorder_collections(&ids).map_err(e)?;
    save_fumble(&state);
    Ok(())
}

#[tauri::command]
fn delete_collection(state: State<AppState>, id: i64) -> R<()> {
    state.lib.lock().unwrap().delete_collection(id).map_err(e)?;
    save_fumble(&state);
    Ok(())
}

#[tauri::command]
fn tag(state: State<AppState>, collection_id: i64, keys: Vec<String>) -> R<usize> {
    let added = state.lib.lock().unwrap().tag(collection_id, &keys).map_err(e)?;
    save_fumble(&state);
    Ok(added)
}

#[tauri::command]
fn untag(state: State<AppState>, collection_id: i64, key: String) -> R<()> {
    state.lib.lock().unwrap().untag(collection_id, &key).map_err(e)?;
    save_fumble(&state);
    Ok(())
}

#[tauri::command]
fn set_category(state: State<AppState>, key: String, category: Option<String>) -> R<()> {
    state.lib.lock().unwrap().set_category(&key, category.as_deref()).map_err(e)?;
    save_fumble(&state);
    Ok(())
}

#[tauri::command]
fn set_approved(state: State<AppState>, key: String, approved: bool) -> R<()> {
    state.lib.lock().unwrap().set_approved(&key, approved).map_err(e)?;
    save_fumble(&state);
    Ok(())
}

#[tauri::command]
fn set_license(state: State<AppState>, key: String, license: String) -> R<()> {
    state.lib.lock().unwrap().set_license(&key, &license).map_err(e)?;
    save_fumble(&state);
    Ok(())
}

/// Puts faces in a family by hand, or (no name) back under automatic
/// grouping. Returns the key of the family the first face is in afterwards.
#[tauri::command]
fn set_face_family(state: State<AppState>, ids: Vec<i64>, name: Option<String>) -> R<Option<String>> {
    let key = state.lib.lock().unwrap().set_face_family(&ids, name.as_deref()).map_err(e)?;
    save_fumble(&state);
    Ok(key)
}

/// Joins the families with these keys into one named `name`. Returns its key.
#[tauri::command]
fn marry_families(state: State<AppState>, keys: Vec<String>, name: String) -> R<String> {
    let key = state.lib.lock().unwrap().marry(&keys, &name).map_err(e)?;
    save_fumble(&state);
    Ok(key)
}

#[tauri::command]
fn set_link(state: State<AppState>, key: String, link: String) -> R<()> {
    state.lib.lock().unwrap().set_link(&key, &link).map_err(e)?;
    save_fumble(&state);
    Ok(())
}

/// Remembers whether the preview could load faces: (face id, 1 | 2 | 3).
#[tauri::command]
fn set_load_states(state: State<AppState>, items: Vec<(i64, u8)>) -> R<()> {
    state.lib.lock().unwrap().set_load_states(&items).map_err(e)
}

fn themes_dir(app: &AppHandle) -> R<PathBuf> {
    let dir = data_root(app).map_err(e)?.join("themes");
    std::fs::create_dir_all(&dir).map_err(e)?;
    Ok(dir)
}

/// The terminal colour themes found in the themes folder.
#[tauri::command]
async fn terminal_themes(app: AppHandle) -> R<Vec<serde_json::Value>> {
    Ok(themes::load_themes(&themes_dir(&app)?))
}

/// Shows the themes folder in Explorer, so theme files can be dropped in.
#[tauri::command]
fn open_themes_folder(app: AppHandle) -> R<()> {
    let dir = themes_dir(&app)?;
    #[cfg(target_os = "windows")]
    std::process::Command::new("explorer").arg(&dir).spawn().map_err(e)?;
    #[cfg(not(target_os = "windows"))]
    std::process::Command::new(opener()).arg(&dir).spawn().map_err(e)?;
    Ok(())
}

/// Opens the terminal preview in a window of its own, which can be moved
/// anywhere (also to another screen) and stays on top of the app.
#[tauri::command]
async fn open_terminal_window(app: AppHandle) -> R<()> {
    if let Some(win) = app.get_webview_window("terminal") {
        let _ = win.unminimize();
        let _ = win.set_focus();
        let _ = app.emit("terminal-ready", ()); // have the main window send the current font again
        return Ok(());
    }
    let win = tauri::WebviewWindowBuilder::new(&app, "terminal", tauri::WebviewUrl::App("terminal.html".into()))
        .title("Font Fumbler terminal")
        .inner_size(680.0, 440.0)
        .min_inner_size(320.0, 160.0)
        .always_on_top(true)
        // No Windows title bar: the page draws its own, in the theme's
        // colours, with the window's close button in it.
        .decorations(false)
        .build()
        .map_err(e)?;
    let handle = app.clone();
    win.on_window_event(move |event| {
        if matches!(event, tauri::WindowEvent::Destroyed) {
            let _ = handle.emit("terminal-closed", ());
        }
    });
    Ok(())
}

/// Opens a font's page in a further window: the whole app again, with the
/// left pane folded away. Any number of these can be open side by side.
#[tauri::command]
async fn popout(app: AppHandle, key: String, face: Option<i64>) -> R<()> {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
    let label = format!("pop-{}", NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    let start = serde_json::json!({ "key": key, "face": face });
    tauri::WebviewWindowBuilder::new(&app, label, tauri::WebviewUrl::App("index.html".into()))
        .title("Font Fumbler")
        .inner_size(1300.0, 840.0)
        .min_inner_size(860.0, 520.0)
        .decorations(false)
        // Dragging fonts onto collections is done by the page itself.
        .disable_drag_drop_handler()
        // Tells the page which font to open, before its own script runs.
        .initialization_script(&format!("window.__FF_POP__ = {start};"))
        .build()
        .map_err(e)?;
    Ok(())
}

/// The portable copy: a file named "portable" (or "portable.txt") beside the
/// program makes it keep everything in a "data" folder next to itself, so the
/// whole folder can live on a USB stick and nothing is left on the computer.
fn portable_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    (dir.join("portable").is_file() || dir.join("portable.txt").is_file()).then(|| dir.join("data"))
}

/// Where the index, themes and settings are kept.
fn data_root(app: &AppHandle) -> tauri::Result<PathBuf> {
    match portable_dir() {
        Some(dir) => Ok(dir),
        None => app.path().app_data_dir(),
    }
}

/// True for the portable copy. It cannot update itself: an update is an
/// installer, which would install the app on the computer.
#[tauri::command]
fn is_portable() -> bool {
    portable_dir().is_some()
}

/// Looks for a newer release. Returns its version number, or nothing when
/// the app is up to date. Development builds never look.
#[tauri::command]
async fn check_update(app: AppHandle) -> R<Option<String>> {
    if cfg!(debug_assertions) {
        return Ok(None);
    }
    let update = app.updater().map_err(e)?.check().await.map_err(e)?;
    Ok(update.map(|u| u.version))
}

/// Downloads the newest release, installs it and starts the app again.
/// Sends "update-progress" (a percentage) while downloading.
#[tauri::command]
async fn install_update(app: AppHandle) -> R<()> {
    if portable_dir().is_some() {
        return Err("The portable copy cannot update itself. Download the new portable zip instead.".into());
    }
    let Some(update) = app.updater().map_err(e)?.check().await.map_err(e)? else {
        return Err("Font Fumbler is already up to date.".into());
    };
    let progress = app.clone();
    let mut got: u64 = 0;
    let mut last: u64 = 101;
    update
        .download_and_install(
            move |chunk, total| {
                got += chunk as u64;
                let pct = total.filter(|t| *t > 0).map_or(0, |t| (got * 100 / t).min(100));
                if pct != last {
                    last = pct;
                    let _ = progress.emit("update-progress", pct);
                }
            },
            || {},
        )
        .await
        .map_err(e)?;
    app.restart()
}

/// Opens a web page in the default browser.
#[tauri::command]
fn open_url(url: String) -> R<()> {
    if !(url.starts_with("https://") || url.starts_with("http://")) || url.chars().any(|c| c.is_control() || c == '"') {
        return Err("Only web links can be opened.".into());
    }
    #[cfg(target_os = "windows")]
    std::process::Command::new("rundll32").args(["url.dll,FileProtocolHandler", &url]).spawn().map_err(e)?;
    #[cfg(not(target_os = "windows"))]
    std::process::Command::new(opener()).arg(&url).spawn().map_err(e)?;
    Ok(())
}

/// Moves the files of the given families into `dest\<Family name>\`.
#[tauri::command]
async fn sort_families(state: State<'_, AppState>, keys: Vec<String>, dest: String) -> R<sort::SortResult> {
    if !state.scanning.lock().unwrap().is_empty() {
        return Err("A scan is running. Sort again when it has finished.".into());
    }
    let dest = PathBuf::from(dest.trim());
    if !dest.is_absolute() {
        return Err("Choose a destination folder first.".into());
    }
    std::fs::create_dir_all(&dest).map_err(|err| format!("Could not create {}: {err}", dest.display()))?;
    // Plan with the index locked, move with it free, then record.
    let (moves, mut result) = state.lib.lock().unwrap().plan_sort(&keys, &dest).map_err(e)?;
    let done = sort::run_moves(moves, &mut result);
    *state.last_file.lock().unwrap() = None;
    state.lib.lock().unwrap().record_moves(&done, &dest).map_err(e)?;
    save_fumble(&state);
    Ok(result)
}

#[derive(serde::Deserialize)]
struct Duplicate {
    path: String,
    kept: String,
}

#[derive(Serialize)]
struct Binned {
    binned: Vec<String>,
    failed: Vec<sort::Skipped>,
}

/// Moves duplicate font files to the Recycle Bin / Trash. Each one is
/// compared with the copy that stays once more, and only goes if the two
/// are still byte for byte the same.
#[tauri::command]
async fn bin_duplicates(state: State<'_, AppState>, items: Vec<Duplicate>) -> R<Binned> {
    if !state.scanning.lock().unwrap().is_empty() {
        return Err("A scan is running. Try again when it has finished.".into());
    }
    *state.last_file.lock().unwrap() = None;
    let mut out = Binned { binned: Vec::new(), failed: Vec::new() };
    for d in items {
        let (path, kept) = (Path::new(&d.path), Path::new(&d.kept));
        let same_file = match (path.canonicalize(), kept.canonicalize()) {
            (Ok(a), Ok(b)) => a == b,
            _ => true, // cannot tell them apart for certain: leave it
        };
        let problem = if !state.lib.lock().unwrap().has_file(&d.path).map_err(e)? {
            Some("This file is not in the font index.".to_string())
        } else if same_file || !sort::same_content(path, kept) {
            Some("The other copy is missing or no longer identical, so this file was left alone.".to_string())
        } else {
            trash::delete(path).err().map(|err| format!("Could not be moved to the bin: {err}"))
        };
        match problem {
            None => out.binned.push(d.path),
            Some(reason) => out.failed.push(sort::Skipped { path: d.path, reason, kept: Some(d.kept) }),
        }
    }
    state.lib.lock().unwrap().forget_files(&out.binned).map_err(e)?;
    save_fumble(&state);
    Ok(out)
}

/// Reads an indexed font file, reusing the last one read.
fn load_file(state: &AppState, path: &str) -> R<Arc<formats::Opened>> {
    if let Some((p, data)) = state.last_file.lock().unwrap().as_ref() {
        if p == path {
            return Ok(data.clone());
        }
    }
    if !readable(state, path)? {
        return Err("That file is not in the font index.".into());
    }
    let data = Arc::new(formats::read(Path::new(path)).map_err(e)?);
    *state.last_file.lock().unwrap() = Some((path.to_string(), data.clone()));
    Ok(data)
}

/// The stand-in font that draws a dash for characters a font lacks.
#[tauri::command]
fn placeholder_font(text: String) -> R<tauri::ipc::Response> {
    Ok(tauri::ipc::Response::new(ff_core::bdf::placeholder_font(&text).map_err(e)?))
}

/// Raw font data for the preview. Collection files are cut down to one face.
#[tauri::command]
async fn font_bytes(state: State<'_, AppState>, path: String, index: u32, repair: Option<bool>) -> R<tauri::ipc::Response> {
    if !readable(&state, &path)? {
        return Err("That file is not in the font index.".into());
    }
    // Web fonts are unpacked and bitmap fonts converted here, so the preview
    // always gets a plain font.
    let data = formats::read(Path::new(&path)).map_err(e)?.data;
    let out = match meta::extract_face(&data, index) {
        Some(std::borrow::Cow::Owned(v)) => v,
        Some(std::borrow::Cow::Borrowed(_)) => data,
        None => return Err("Could not read that face from the collection file.".into()),
    };
    // Second attempt after the preview refused the file: hand over a copy
    // with a rewritten character map.
    let out = if repair == Some(true) { meta::repair_cmap(&out).ok_or("This font could not be repaired for preview.")? } else { out };
    Ok(tauri::ipc::Response::new(out))
}

#[derive(Serialize)]
struct Details {
    #[serde(flatten)]
    details: meta::FaceDetails,
    file_size: u64,
}

#[tauri::command]
async fn face_details(state: State<'_, AppState>, path: String, index: u32) -> R<Details> {
    let font = load_file(&state, &path)?;
    let file_size = std::fs::metadata(&path).map_or(font.data.len() as u64, |m| m.len());
    Ok(Details { details: meta::read_details(&font.data, index, &font.source).map_err(e)?, file_size })
}

#[tauri::command]
async fn glyph_info(state: State<'_, AppState>, path: String, index: u32, cp: u32) -> R<Option<meta::GlyphInfo>> {
    let font = load_file(&state, &path)?;
    meta::glyph_info(&font.data, index, cp).map_err(e)
}

/// The font file the app was started with ("Open with"), handed over once.
#[tauri::command]
fn take_opened(state: State<AppState>) -> Option<String> {
    state.opened.lock().unwrap().take()
}

/// Reads a font file that is not (necessarily) in the library.
#[tauri::command]
async fn open_loose(state: State<'_, AppState>, path: String) -> R<Loose> {
    if !is_font_file(Path::new(&path)) {
        return Err("That is not a font file this app can open.".into());
    }
    let loose = state.lib.lock().unwrap().read_loose(&path).map_err(e)?;
    state.loose.lock().unwrap().insert(path);
    Ok(loose)
}

/// A file dropped on the window arrives as bytes, without its path. The body
/// is: one byte with the name length, the file name, then the file itself.
/// It is saved to the app's cache folder and opened from there.
#[tauri::command]
fn open_dropped(app: AppHandle, request: tauri::ipc::Request<'_>) -> R<String> {
    let tauri::ipc::InvokeBody::Raw(body) = request.body() else {
        return Err("Expected the dropped file's contents.".into());
    };
    let n = *body.first().ok_or("Empty drop.")? as usize;
    if body.len() < 1 + n {
        return Err("Malformed drop.".into());
    }
    let name: String = String::from_utf8_lossy(&body[1..1 + n])
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | ' ') { c } else { '_' })
        .collect();
    let ext_ok = Path::new(&name).extension().and_then(|x| x.to_str()).map_or(false, |x| FONT_EXTENSIONS.contains(&x.to_ascii_lowercase().as_str()));
    if !ext_ok {
        return Err("Drop a font file: .ttf, .otf, .ttc, .otc, .woff, .woff2 or .bdf.".into());
    }
    let dir = match portable_dir() {
        Some(data) => data.join("cache"),
        None => app.path().app_cache_dir().map_err(e)?,
    }
    .join("dropped");
    std::fs::create_dir_all(&dir).map_err(e)?;
    let path = dir.join(name);
    std::fs::write(&path, &body[1 + n..]).map_err(e)?;
    Ok(path.to_string_lossy().into_owned())
}

#[tauri::command]
fn reveal(path: String) -> R<()> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("explorer").raw_arg(format!("/select,\"{path}\"")).spawn().map_err(e)?;
    }
    #[cfg(not(target_os = "windows"))]
    {
        if cfg!(target_os = "macos") {
            // Finder can show the file itself, selected.
            std::process::Command::new("open").arg("-R").arg(&path).spawn().map_err(e)?;
        } else {
            let dir = Path::new(&path).parent().unwrap_or(Path::new("/"));
            std::process::Command::new(opener()).arg(dir).spawn().map_err(e)?;
        }
    }
    Ok(())
}

fn main() {
    // The portable copy keeps the web view's own files (the window settings
    // live there) beside the program too. Must be set before a window exists.
    if let Some(data) = portable_dir() {
        let _ = std::fs::create_dir_all(&data);
        std::env::set_var("WEBVIEW2_USER_DATA_FOLDER", data.join("webview"));
    }
    tauri::Builder::default()
        // A second launch (e.g. "Open with" while the app is running) hands
        // its file to the window that is already open instead of starting
        // another copy. Must be the first plugin.
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            if let Some(path) = font_arg(argv.into_iter()) {
                let _ = app.emit("open-file", path);
            }
            show_main(app);
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            let dir = data_root(app.handle())?;
            std::fs::create_dir_all(&dir)?;
            let db_path = dir.join("font-index.db");
            let lib = Library::open(&db_path)?;
            let folder_ids: Vec<i64> = lib.folders()?.into_iter().map(|f| f.id).collect();
            let fumble_tx = spawn_fumble_writer(app.handle().clone());
            app.manage(AppState {
                fumble_tx: Mutex::new(fumble_tx),
                installed_lock: Mutex::new(()),
                db_path,
                lib: Mutex::new(lib),
                scanning: Mutex::new(HashSet::new()),
                last_file: Mutex::new(None),
                loose: Mutex::new(HashSet::new()),
                opened: Mutex::new(font_arg(std::env::args())),
                tray: AtomicBool::new(false),
                fumble_place: Mutex::new(FumblePlace::load(&dir)),
                data_dir: dir.clone(),
                fumble_io: Mutex::new(()),
            });
            // Closing the main window ends the app, terminal window included.
            if let Some(main) = app.get_webview_window("main") {
                let handle = app.handle().clone();
                let win = main.clone();
                main.on_window_event(move |event| match event {
                    tauri::WindowEvent::Destroyed => handle.exit(0),
                    // Minimized from the taskbar or the keyboard: Windows says
                    // so with a resize. Elsewhere only the app's own button
                    // sends the window to the tray.
                    tauri::WindowEvent::Resized(_) if cfg!(windows) => {
                        let on = handle.state::<AppState>().tray.load(Ordering::Relaxed);
                        if on && handle.tray_by_id("main").is_some() && win.is_minimized().unwrap_or(false) {
                            let _ = win.hide();
                        }
                    }
                    _ => {}
                });
            }
            // Pick up anything that changed on the share since last time.
            for id in folder_ids {
                let _ = start_scan(app.handle(), id);
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_library,
            pick_folder,
            add_folder,
            remove_folder,
            rescan,
            create_collection,
            rename_collection,
            reorder_collections,
            set_collection_font,
            set_collection_color,
            delete_collection,
            tag,
            untag,
            set_category,
            set_approved,
            set_license,
            set_link,
            set_face_family,
            marry_families,
            set_load_states,
            open_url,
            check_update,
            install_update,
            is_portable,
            set_tray,
            fumble_place,
            set_fumble_place,
            to_tray,
            open_terminal_window,
            popout,
            terminal_themes,
            open_themes_folder,
            sort_families,
            bin_duplicates,
            font_bytes,
            placeholder_font,
            face_details,
            glyph_info,
            take_opened,
            open_loose,
            open_dropped,
            reveal
        ])
        .run(tauri::generate_context!())
        .expect("error while running Font Fumbler");
}
