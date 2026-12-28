mod cleaner;
mod disk;
mod privilege;

use cleaner::{
    progress_event, AnalyzeOptions, CleanOptions, CleanReport, DiskAnalysis, InstalledApp,
    MaintenanceResult, ScanReport,
};
use disk::DriveInfo;
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::Emitter;

struct AppState {
    busy: AtomicBool,
}

struct BusyGuard<'a> {
    flag: &'a AtomicBool,
}

impl Drop for BusyGuard<'_> {
    fn drop(&mut self) {
        self.flag.store(false, Ordering::SeqCst);
    }
}

fn acquire(state: &AppState) -> Result<BusyGuard<'_>, String> {
    if state
        .busy
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Err("Дождитесь окончания текущей операции.".into());
    }
    Ok(BusyGuard { flag: &state.busy })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PrivilegeState {
    elevated: bool,
}

#[tauri::command]
fn privilege_state() -> PrivilegeState {
    PrivilegeState {
        elevated: privilege::is_elevated(),
    }
}

#[tauri::command]
async fn list_drives() -> Result<Vec<DriveInfo>, String> {
    tauri::async_runtime::spawn_blocking(disk::list_drives)
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn disk_usage(drive: Option<String>) -> Result<DriveInfo, String> {
    tauri::async_runtime::spawn_blocking(move || disk::drive_usage(drive.as_deref()))
        .await
        .map_err(|e| e.to_string())?
}

fn emit_progress(app: &tauri::AppHandle, phase: &str, id: &str, title: &str, current: u32, total: u32) {
    let _ = app.emit("op-progress", progress_event(phase, id, title, current, total));
}

#[tauri::command]
async fn scan(
    app: tauri::AppHandle,
    drive: Option<String>,
    options: Option<CleanOptions>,
    state: tauri::State<'_, AppState>,
) -> Result<ScanReport, String> {
    let _guard = acquire(&state)?;
    let opts = options.unwrap_or_default();
    tauri::async_runtime::spawn_blocking(move || {
        cleaner::scan_with_progress(drive.as_deref(), opts, |id, title, current, total| {
            emit_progress(&app, "scan", id, title, current, total);
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn clean(
    app: tauri::AppHandle,
    category_ids: Vec<String>,
    drive: Option<String>,
    options: Option<CleanOptions>,
    state: tauri::State<'_, AppState>,
) -> Result<CleanReport, String> {
    let _guard = acquire(&state)?;
    let opts = options.unwrap_or_default();
    tauri::async_runtime::spawn_blocking(move || {
        cleaner::clean_with_progress(&category_ids, drive.as_deref(), opts, |id, title, current, total| {
            emit_progress(&app, "clean", id, title, current, total);
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn analyze_disk(
    app: tauri::AppHandle,
    drive: Option<String>,
    options: Option<AnalyzeOptions>,
    state: tauri::State<'_, AppState>,
) -> Result<DiskAnalysis, String> {
    let _guard = acquire(&state)?;
    let opts = options.unwrap_or_default();
    tauri::async_runtime::spawn_blocking(move || {
        cleaner::analyze_with_progress(drive.as_deref(), opts, |id, title, current, total| {
            emit_progress(&app, "analyze", id, title, current, total);
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn recycle_analyzed_folder(
    path: String,
    state: tauri::State<'_, AppState>,
) -> Result<cleaner::FolderEntry, String> {
    let _guard = acquire(&state)?;
    tauri::async_runtime::spawn_blocking(move || cleaner::recycle_folder(&path))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
fn open_folder(path: String) -> Result<(), String> {
    cleaner::open_in_explorer(&path)
}

#[tauri::command]
fn validate_custom_path(path: String, drive: Option<String>) -> Result<String, String> {
    cleaner::validate_custom_path(&path, drive.as_deref()).map(|p| p.display().to_string())
}

#[tauri::command]
async fn run_component_cleanup(state: tauri::State<'_, AppState>) -> Result<MaintenanceResult, String> {
    let _guard = acquire(&state)?;
    tauri::async_runtime::spawn_blocking(cleaner::run_component_cleanup)
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn list_apps() -> Result<Vec<InstalledApp>, String> {
    tauri::async_runtime::spawn_blocking(cleaner::list_installed)
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn uninstall_app(app_id: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || cleaner::uninstall(&app_id))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn app_leftovers(app_name: String) -> Result<Vec<cleaner::FolderEntry>, String> {
    tauri::async_runtime::spawn_blocking(move || cleaner::find_leftovers(&app_name))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn recycle_leftover_folder(
    path: String,
    state: tauri::State<'_, AppState>,
) -> Result<(), String> {
    let _guard = acquire(&state)?;
    tauri::async_runtime::spawn_blocking(move || cleaner::recycle_leftover(&path))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
fn toggle_maximize(window: tauri::Window) -> Result<bool, String> {
    if window.is_maximized().map_err(|e| e.to_string())? {
        window.unmaximize().map_err(|e| e.to_string())?;
    } else {
        window.maximize().map_err(|e| e.to_string())?;
    }
    window.is_maximized().map_err(|e| e.to_string())
}

#[tauri::command]
fn window_maximized(window: tauri::Window) -> Result<bool, String> {
    window.is_maximized().map_err(|e| e.to_string())
}

#[tauri::command]
fn relaunch_elevated(app: tauri::AppHandle) -> Result<(), String> {
    privilege::relaunch_as_admin()?;
    app.exit(0);
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(AppState {
            busy: AtomicBool::new(false),
        })
        .invoke_handler(tauri::generate_handler![
            privilege_state,
            list_drives,
            disk_usage,
            scan,
            clean,
            analyze_disk,
            recycle_analyzed_folder,
            open_folder,
            validate_custom_path,
            run_component_cleanup,
            list_apps,
            uninstall_app,
            app_leftovers,
            recycle_leftover_folder,
            toggle_maximize,
            window_maximized,
            relaunch_elevated
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
