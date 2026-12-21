pub mod analysis;
pub mod analyzer;
pub mod riot;
pub mod saver;
pub mod settings;
pub mod storage;

use std::sync::{Arc, Mutex};

use analyzer::{Analyzer, DeathReport, HeadToHead};
use analysis::MatchAnalysis;
use riot::{LiveMatch, LiveTracker, Phase, Status, Watcher};
use saver::{SaveStatus, Saver};
use serde::Serialize;
use settings::Settings;
use storage::{SavedMatch, Store};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};
use tauri_plugin_opener::OpenerExt;
use tokio::sync::{Notify, watch};

struct AppState {
    status: watch::Receiver<Status>,
    live: watch::Receiver<Option<LiveMatch>>,
    tracker: LiveTracker,
    store: Arc<Store>,
    save_status: watch::Receiver<SaveStatus>,
    sync_now: Arc<Notify>,
    settings: Mutex<Settings>,
    analyzer: Arc<Analyzer>,
}

/// The account whose matches are shown: signed in, else the last one used.
fn owner(state: &AppState) -> Result<Option<String>, String> {
    match state.status.borrow().me.as_ref() {
        Some(me) => Ok(Some(me.puuid.clone())),
        None => state.store.last_owner().map_err(|e| e.to_string()),
    }
}

/// Scoreboard, duels, kills with positions and death insights for one saved match.
#[tauri::command]
async fn get_match_analysis(state: tauri::State<'_, AppState>, match_id: String) -> Result<MatchAnalysis, String> {
    let owner = owner(&state)?.ok_or("No saved matches yet.")?;
    let analyzer = state.analyzer.clone();
    tauri::async_runtime::spawn_blocking(move || analyzer.analysis(&owner, &match_id).map(|a| (*a).clone()))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

/// Your deaths and kills across recent saved matches.
#[tauri::command]
async fn get_death_report(
    state: tauri::State<'_, AppState>,
    map_id: Option<String>,
    queue: Option<String>,
    limit: Option<usize>,
) -> Result<DeathReport, String> {
    let owner = owner(&state)?.ok_or("No saved matches yet.")?;
    let analyzer = state.analyzer.clone();
    tauri::async_runtime::spawn_blocking(move || {
        analyzer.report(&owner, map_id.as_deref(), queue.as_deref(), limit.unwrap_or(50))
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

/// Your record against these players in earlier saved matches.
#[tauri::command]
async fn get_head_to_head(
    state: tauri::State<'_, AppState>,
    puuids: Vec<String>,
    exclude_match: Option<String>,
) -> Result<Vec<HeadToHead>, String> {
    let Some(owner) = owner(&state)? else { return Ok(Vec::new()) };
    let analyzer = state.analyzer.clone();
    tauri::async_runtime::spawn_blocking(move || analyzer.head_to_head(&owner, &puuids, exclude_match.as_deref()))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

const LIVE_WINDOW: &str = "live";

/// Opens (or shows) the live match window. `focus` is false when a match starts, so
/// the window never pulls you out of the game.
fn open_live_window(app: &AppHandle, focus: bool) -> tauri::Result<()> {
    if let Some(w) = app.get_webview_window(LIVE_WINDOW) {
        w.show()?;
        if focus {
            w.unminimize()?;
            w.set_focus()?;
        }
        return Ok(());
    }
    WebviewWindowBuilder::new(app, LIVE_WINDOW, WebviewUrl::App("index.html".into()))
        .title("ValTrack · Live match")
        .inner_size(1060.0, 780.0)
        .min_inner_size(760.0, 560.0)
        .focused(focus)
        .build()?;
    Ok(())
}

#[tauri::command]
fn show_live_window(app: AppHandle) -> Result<(), String> {
    open_live_window(&app, true).map_err(|e| e.to_string())
}

#[tauri::command]
fn set_live_window_auto(app: AppHandle, state: tauri::State<'_, AppState>, enabled: bool) -> Result<SettingsView, String> {
    {
        let mut s = state.settings.lock().unwrap();
        s.live_window = enabled;
        s.save().map_err(|e| e.to_string())?;
    }
    Ok(settings_view(&app, &state))
}

/// Opens the live window when you go from anything else into a match.
fn auto_open_live_window(app: AppHandle, mut rx: watch::Receiver<Status>) {
    tauri::async_runtime::spawn(async move {
        let mut last = rx.borrow().phase;
        while rx.changed().await.is_ok() {
            let phase = rx.borrow_and_update().phase;
            if phase == Phase::InGame && last != Phase::InGame {
                let enabled = app.try_state::<AppState>().is_some_and(|s| s.settings.lock().unwrap().live_window);
                if enabled {
                    let _ = open_live_window(&app, false);
                }
            }
            last = phase;
        }
    });
}

#[derive(Serialize)]
struct SettingsView {
    settings: Settings,
    autostart: bool,
    data_dir: String,
    default_data_dir: String,
}

fn settings_view(app: &AppHandle, state: &AppState) -> SettingsView {
    SettingsView {
        settings: state.settings.lock().unwrap().clone(),
        autostart: app.autolaunch().is_enabled().unwrap_or(false),
        data_dir: state.store.dir().display().to_string(),
        default_data_dir: Store::default_dir().display().to_string(),
    }
}

#[tauri::command]
fn get_settings(app: AppHandle, state: tauri::State<'_, AppState>) -> SettingsView {
    settings_view(&app, &state)
}

/// Changes where matches are saved (None = default folder), optionally moving saved matches.
#[tauri::command]
fn set_data_dir(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    path: Option<String>,
    move_existing: bool,
) -> Result<SettingsView, String> {
    let new_dir = path.as_ref().map(std::path::PathBuf::from).unwrap_or_else(Store::default_dir);
    state.store.relocate(&new_dir, move_existing).map_err(|e| e.to_string())?;
    {
        let mut s = state.settings.lock().unwrap();
        s.data_dir = path;
        s.save().map_err(|e| e.to_string())?;
    }
    let _ = app.emit("matches-changed", u64::MAX);
    state.sync_now.notify_one();
    Ok(settings_view(&app, &state))
}

#[tauri::command]
fn set_autostart(app: AppHandle, state: tauri::State<'_, AppState>, enabled: bool) -> Result<SettingsView, String> {
    let launcher = app.autolaunch();
    if enabled { launcher.enable() } else { launcher.disable() }.map_err(|e| e.to_string())?;
    Ok(settings_view(&app, &state))
}

#[tauri::command]
fn set_tray_options(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    start_minimized: bool,
    close_to_tray: bool,
) -> Result<SettingsView, String> {
    {
        let mut s = state.settings.lock().unwrap();
        s.start_minimized = start_minimized;
        s.close_to_tray = close_to_tray;
        s.save().map_err(|e| e.to_string())?;
    }
    Ok(settings_view(&app, &state))
}

#[tauri::command]
fn quit_app(app: AppHandle) {
    app.exit(0);
}

fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

/// Your saved matches, newest first (the signed-in account, or the last one used).
#[tauri::command]
fn list_saved_matches(state: tauri::State<'_, AppState>) -> Result<Vec<SavedMatch>, String> {
    match owner(&state)? {
        Some(o) => state.store.list(&o).map_err(|e| e.to_string()),
        None => Ok(Vec::new()),
    }
}

#[tauri::command]
fn get_save_status(state: tauri::State<'_, AppState>) -> SaveStatus {
    state.save_status.borrow().clone()
}

/// Checks Riot for matches that aren't saved yet.
#[tauri::command]
fn sync_matches(state: tauri::State<'_, AppState>) {
    state.sync_now.notify_one();
}

/// Opens the folder with the saved matches in Explorer.
#[tauri::command]
fn open_data_dir(app: tauri::AppHandle, state: tauri::State<'_, AppState>) -> Result<(), String> {
    let dir = state.store.dir().display().to_string();
    app.opener().open_path(dir, None::<&str>).map_err(|e| e.to_string())
}

/// Current game status (the frontend also receives `status` events on every change).
#[tauri::command]
fn get_status(state: tauri::State<'_, AppState>) -> Status {
    state.status.borrow().clone()
}

/// Current live match, if any (the frontend also receives `live` events).
#[tauri::command]
fn get_live(state: tauri::State<'_, AppState>) -> Option<LiveMatch> {
    state.live.borrow().clone()
}

/// Loads your last match into the Live tab (only when not in a match).
#[tauri::command]
async fn preview_last_match(state: tauri::State<'_, AppState>) -> Result<(), String> {
    state.tracker.start_preview()
}

/// A player's profile (you, or a player in the current match who shows their name).
#[tauri::command]
async fn get_profile(state: tauri::State<'_, AppState>, puuid: String) -> Result<riot::profile::Profile, String> {
    state.tracker.profile(&puuid).await
}

/// Forwards every change on a watch channel to the frontend as an event.
fn forward<T: Clone + serde::Serialize + Send + Sync + 'static>(
    handle: tauri::AppHandle,
    mut rx: watch::Receiver<T>,
    event: &'static str,
) {
    tauri::async_runtime::spawn(async move {
        while rx.changed().await.is_ok() {
            let value = rx.borrow_and_update().clone();
            let _ = handle.emit(event, value);
        }
    });
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // Starting the app again just brings the running one to the front.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| show_main(app)))
        .plugin(tauri_plugin_autostart::init(MacosLauncher::LaunchAgent, Some(vec!["--minimized"])))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .setup(|app| {
            let settings = Settings::load();
            let (status_tx, status_rx) = watch::channel(Status::default());
            let (clients_tx, clients_rx) = watch::channel(None);
            tauri::async_runtime::spawn(Watcher::default().with_clients(clients_tx).run(status_tx));

            let (tracker, live_rx) = LiveTracker::new(clients_rx.clone());
            tauri::async_runtime::spawn(tracker.clone().run(status_rx.clone()));

            // Fall back to the default folder if the chosen one is gone (e.g. unplugged drive).
            let store = Store::open(&settings.data_dir())
                .or_else(|_| Store::open(&Store::default_dir()))
                .map_err(|e| e.to_string())?;
            let store = Arc::new(store);
            let (saver, handles) = Saver::new(store.clone(), clients_rx.clone(), status_rx.clone());
            tauri::async_runtime::spawn(saver.run());

            forward(app.handle().clone(), status_rx.clone(), "status");
            forward(app.handle().clone(), live_rx.clone(), "live");
            forward(app.handle().clone(), handles.status.clone(), "save-status");
            forward(app.handle().clone(), handles.changed.clone(), "matches-changed");
            auto_open_live_window(app.handle().clone(), status_rx.clone());

            app.manage(AppState {
                status: status_rx,
                live: live_rx,
                tracker,
                store: store.clone(),
                save_status: handles.status,
                sync_now: handles.sync_now,
                settings: Mutex::new(settings.clone()),
                analyzer: Arc::new(Analyzer::new(store.clone())),
            });

            // Tray icon: left click opens the window, right click shows the menu.
            let open = MenuItem::with_id(app, "open", "Open ValTrack", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open, &quit])?;
            TrayIconBuilder::with_id("main")
                .icon(app.default_window_icon().cloned().ok_or("no app icon")?)
                .tooltip("ValTrack")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, e| match e.id().as_ref() {
                    "open" => show_main(app),
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, e| {
                    if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                        show_main(tray.app_handle());
                    }
                })
                .build(app)?;

            // Started with Windows (--minimized): stay in the tray if the user wants that.
            let launched_minimized = std::env::args().any(|a| a == "--minimized");
            if !(launched_minimized && settings.start_minimized) {
                show_main(app.handle());
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            // Only the main window goes to the tray; the live window just closes.
            if let WindowEvent::CloseRequested { api, .. } = event
                && window.label() == "main"
            {
                let to_tray = window.app_handle().state::<AppState>().settings.lock().unwrap().close_to_tray;
                if to_tray {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_status,
            get_live,
            preview_last_match,
            get_profile,
            list_saved_matches,
            get_save_status,
            sync_matches,
            open_data_dir,
            get_settings,
            set_data_dir,
            set_autostart,
            set_tray_options,
            quit_app,
            get_match_analysis,
            get_death_report,
            get_head_to_head,
            show_live_window,
            set_live_window_auto
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
