mod analyzer;
mod apps;
mod categories;
mod paths;
mod recycle;
mod recycle_path;
mod steam;
mod walk;

pub use analyzer::{analyze_with_progress, open_in_explorer, recycle_folder, AnalyzeOptions, DiskAnalysis, FolderEntry};
pub use apps::{find_leftovers, list_installed, recycle_leftover, uninstall, InstalledApp};
pub use categories::CleanOptions;
pub use paths::validate_custom_path;

use crate::disk::{resolve_drive, resolve_fixed_drives, DriveTarget};
use crate::privilege::is_elevated;
use categories::{category_enabled_by_options, definitions, resolve_roots, CategoryDef, CategoryKind, CategoryScope};
use paths::{is_excluded_normalized, is_on_drive, validate_root, windows_dir};
use recycle::{empty_recycle_bin_for, scan_recycle_bin_for};
use serde::Serialize;
use std::collections::BTreeSet;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use walk::{clean_root_spec, scan_root_spec, OpStats};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CategoryScan {
    pub id: String,
    pub title: String,
    pub description: String,
    pub group: String,
    pub safety: String,
    pub drives: Vec<String>,
    pub default_on: bool,
    pub requires_admin: bool,
    pub available: bool,
    pub needs_admin: bool,
    pub bytes: u64,
    pub files: u64,
    pub status: String,
    pub detail: String,
    pub roots: Vec<String>,
    pub skipped_locked: u64,
    pub skipped_denied: u64,
    pub skipped_recent: u64,
    pub skipped_reparse: u64,
    pub skipped_excluded: u64,
    pub skipped_other: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpProgress {
    pub phase: String,
    pub category_id: String,
    pub category_title: String,
    pub current: u32,
    pub total: u32,
    pub fraction: f64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanReport {
    pub elevated: bool,
    pub drive: String,
    pub is_system_drive: bool,
    pub categories: Vec<CategoryScan>,
    pub total_bytes: u64,
    pub total_files: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CategoryClean {
    pub id: String,
    pub title: String,
    pub deleted_bytes: u64,
    pub deleted_files: u64,
    pub skipped_locked: u64,
    pub skipped_denied: u64,
    pub skipped_recent: u64,
    pub skipped_reparse: u64,
    pub skipped_excluded: u64,
    pub skipped_other: u64,
    pub status: String,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanReport {
    pub elevated: bool,
    pub drive: String,
    pub categories: Vec<CategoryClean>,
    pub deleted_bytes: u64,
    pub deleted_files: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MaintenanceResult {
    pub ok: bool,
    pub message: String,
    pub freed_bytes: u64,
}

pub fn progress_event(phase: &str, id: &str, title: &str, current: u32, total: u32) -> OpProgress {
    let fraction = if total == 0 {
        1.0
    } else {
        (current as f64 / total as f64).clamp(0.0, 1.0)
    };
    OpProgress {
        phase: phase.into(),
        category_id: id.into(),
        category_title: title.into(),
        current,
        total,
        fraction,
    }
}

fn resolve_targets(drive: Option<&str>) -> Result<(String, bool, Vec<DriveTarget>), String> {
    if let Some(raw) = drive.map(str::trim)
        && raw.eq_ignore_ascii_case("ALL")
    {
        let targets = resolve_fixed_drives()?;
        return Ok(("ALL".into(), targets.iter().any(|t| t.is_system), targets));
    }
    let target = resolve_drive(drive)?;
    let label = target.drive.clone();
    let is_sys = target.is_system;
    Ok((label, is_sys, vec![target]))
}

pub fn scan_with_progress<F>(
    drive: Option<&str>,
    options: CleanOptions,
    mut on_progress: F,
) -> Result<ScanReport, String>
where
    F: FnMut(&str, &str, u32, u32),
{
    let elevated = is_elevated();
    let (drive_label, is_system_drive, targets) = resolve_targets(drive)?;
    let single_non_system = targets.len() == 1 && !targets[0].is_system;
    let excluded = options.excluded_pathbufs();

    let defs: Vec<CategoryDef> = definitions()
        .into_iter()
        .filter(|def| category_enabled_by_options(def, &options))
        .filter(|def| !(single_non_system && def.scope == CategoryScope::SystemDriveOnly))
        .collect();

    let total = defs.len() as u32;
    let mut categories = Vec::new();
    let mut total_bytes = 0u64;
    let mut total_files = 0u64;

    for (index, def) in defs.iter().enumerate() {
        on_progress(def.id, def.title, index as u32 + 1, total);
        let item = scan_category(def, &targets, elevated, &options, &excluded);
        // On a secondary drive, omit EnvAndProfile categories that have zero roots on that drive
        if single_non_system
            && def.scope == CategoryScope::EnvAndProfile
            && item.roots.is_empty()
            && item.status == "missing"
        {
            continue;
        }
        if item.available && !item.needs_admin {
            total_bytes = total_bytes.saturating_add(item.bytes);
            total_files = total_files.saturating_add(item.files);
        }
        categories.push(item);
    }

    Ok(ScanReport {
        elevated,
        drive: drive_label,
        is_system_drive,
        categories,
        total_bytes,
        total_files,
    })
}

pub fn clean_with_progress<F>(
    category_ids: &[String],
    drive: Option<&str>,
    options: CleanOptions,
    mut on_progress: F,
) -> Result<CleanReport, String>
where
    F: FnMut(&str, &str, u32, u32),
{
    let elevated = is_elevated();
    let (drive_label, _, targets) = resolve_targets(drive)?;
    let single_non_system = targets.len() == 1 && !targets[0].is_system;
    let excluded = options.excluded_pathbufs();
    let defs: Vec<CategoryDef> = definitions()
        .into_iter()
        .filter(|def| category_ids.iter().any(|id| id == def.id))
        .filter(|def| category_enabled_by_options(def, &options))
        .filter(|def| !(single_non_system && def.scope == CategoryScope::SystemDriveOnly))
        .collect();

    let total = defs.len() as u32;
    let mut categories = Vec::new();
    let mut deleted_bytes = 0u64;
    let mut deleted_files = 0u64;

    for (index, def) in defs.iter().enumerate() {
        on_progress(def.id, def.title, index as u32 + 1, total);
        let item = clean_category(def, &targets, elevated, &options, &excluded);
        deleted_bytes = deleted_bytes.saturating_add(item.deleted_bytes);
        deleted_files = deleted_files.saturating_add(item.deleted_files);
        categories.push(item);
    }

    Ok(CleanReport {
        elevated,
        drive: drive_label,
        categories,
        deleted_bytes,
        deleted_files,
    })
}

fn scan_category(
    def: &CategoryDef,
    targets: &[DriveTarget],
    elevated: bool,
    options: &CleanOptions,
    excluded: &[PathBuf],
) -> CategoryScan {
    let mut item = CategoryScan {
        id: def.id.into(),
        title: def.title.into(),
        description: def.description.into(),
        group: def.group.into(),
        safety: def.safety.as_str().into(),
        drives: Vec::new(),
        default_on: def.default_on,
        requires_admin: def.requires_admin,
        available: true,
        needs_admin: def.requires_admin && !elevated,
        bytes: 0,
        files: 0,
        status: "ok".into(),
        detail: String::new(),
        roots: Vec::new(),
        skipped_locked: 0,
        skipped_denied: 0,
        skipped_recent: 0,
        skipped_reparse: 0,
        skipped_excluded: 0,
        skipped_other: 0,
    };

    if item.needs_admin {
        item.available = false;
        item.status = "needs_admin".into();
        item.detail = "Запустите DiskCleaner от имени администратора.".into();
        return item;
    }

    match def.kind {
        CategoryKind::RecycleBin => {
            let mut stats = OpStats::default();
            let mut ok_count = 0usize;
            let mut last_err = String::new();
            let mut found_drives = BTreeSet::new();
            for target in targets {
                match scan_recycle_bin_for(&target.root_str) {
                    Ok(s) => {
                        ok_count += 1;
                        stats.add(&s);
                        found_drives.insert(target.drive.clone());
                        item.roots.push(format!("Корзина {}", target.root_str));
                    }
                    Err(e) => {
                        last_err = e;
                    }
                }
            }
            if ok_count == 0 {
                item.available = false;
                item.status = "missing".into();
                item.detail = if last_err.is_empty() {
                    "Корзина недоступна на выбранном диске.".into()
                } else {
                    last_err
                };
            } else {
                item.drives = found_drives.into_iter().collect();
                apply_stats(&mut item, &stats);
                if !last_err.is_empty() {
                    item.status = "partial".into();
                    item.detail = last_err;
                }
            }
        }
        CategoryKind::Walk => {
            let outcome = collect_stats(def.id, def.scope, targets, options, excluded, false);
            item.roots = outcome.listed_roots;
            item.drives = outcome.found_drives;
            item.skipped_reparse = outcome.stats.skipped_reparse;
            item.skipped_denied = outcome.stats.skipped_denied;
            item.skipped_excluded = outcome.stats.skipped_excluded;
            item.skipped_other = outcome.stats.skipped_other;
            if item.roots.is_empty() {
                if outcome.had_reparse && !outcome.had_denied {
                    item.available = false;
                    item.status = "blocked".into();
                    item.detail = "Путь является symlink/junction и пропущен.".into();
                } else if outcome.had_denied {
                    item.available = false;
                    item.status = "denied".into();
                    item.detail = "Нет доступа к папке.".into();
                } else if outcome.had_other_err {
                    item.available = false;
                    item.status = "error".into();
                    item.detail = "Ошибка доступа при проверке папки.".into();
                } else if outcome.missing_only {
                    item.available = false;
                    item.status = "missing".into();
                    item.detail = "Папка не найдена.".into();
                } else if outcome.stats.skipped_excluded > 0 {
                    item.status = "ok".into();
                    item.detail = "Все пути категории исключены пользователем.".into();
                }
            } else {
                apply_stats(&mut item, &outcome.stats);
            }
        }
    }

    item
}

fn clean_category(
    def: &CategoryDef,
    targets: &[DriveTarget],
    elevated: bool,
    options: &CleanOptions,
    excluded: &[PathBuf],
) -> CategoryClean {
    let mut item = CategoryClean {
        id: def.id.into(),
        title: def.title.into(),
        deleted_bytes: 0,
        deleted_files: 0,
        skipped_locked: 0,
        skipped_denied: 0,
        skipped_recent: 0,
        skipped_reparse: 0,
        skipped_excluded: 0,
        skipped_other: 0,
        status: "ok".into(),
        detail: String::new(),
    };

    if def.requires_admin && !elevated {
        item.status = "needs_admin".into();
        item.detail = "Нужны права администратора.".into();
        return item;
    }

    match def.kind {
        CategoryKind::RecycleBin => {
            let mut stats = OpStats::default();
            let mut ok_count = 0usize;
            let mut last_err = String::new();
            for target in targets {
                match empty_recycle_bin_for(&target.root_str) {
                    Ok(s) => {
                        ok_count += 1;
                        stats.add(&s);
                    }
                    Err(e) => {
                        last_err = e;
                    }
                }
            }
            if ok_count == 0 {
                item.status = "error".into();
                item.detail = last_err;
            } else {
                apply_clean_stats(&mut item, &stats);
                if !last_err.is_empty() {
                    item.status = "partial".into();
                    item.detail = last_err;
                }
            }
        }
        CategoryKind::Walk => {
            let outcome = collect_stats(def.id, def.scope, targets, options, excluded, true);
            apply_clean_stats(&mut item, &outcome.stats);
            if outcome.listed_roots.is_empty() && outcome.had_reparse && !outcome.had_denied {
                item.status = "blocked".into();
                item.detail = "Путь пропущен как symlink/junction.".into();
            } else if outcome.listed_roots.is_empty() && outcome.had_denied {
                item.status = "denied".into();
                item.detail = "Нет доступа к папке.".into();
            } else if outcome.listed_roots.is_empty() && outcome.had_other_err {
                item.status = "error".into();
                item.detail = "Ошибка доступа при очистке.".into();
            } else if outcome.listed_roots.is_empty() && outcome.missing_only {
                item.status = "missing".into();
                item.detail = "Папка не найдена.".into();
            }
        }
    }

    item
}

struct CollectOutcome {
    stats: OpStats,
    listed_roots: Vec<String>,
    found_drives: Vec<String>,
    missing_only: bool,
    had_denied: bool,
    had_reparse: bool,
    had_other_err: bool,
}

fn collect_stats(
    id: &str,
    scope: CategoryScope,
    targets: &[DriveTarget],
    options: &CleanOptions,
    excluded: &[PathBuf],
    delete: bool,
) -> CollectOutcome {
    let mut stats = OpStats::default();
    let mut listed_roots = Vec::new();
    let mut found_drives = BTreeSet::new();
    let mut had_any_valid = false;
    let mut had_denied = false;
    let mut had_reparse = false;
    let mut had_other_err = false;
    let mut had_excluded = false;

    for target in targets {
        if !target.is_system && scope == CategoryScope::SystemDriveOnly {
            continue;
        }
        for spec in resolve_roots(id, target, options) {
            if !is_on_drive(&spec.path, &target.drive) {
                continue;
            }
            if is_excluded_normalized(&spec.path, excluded) {
                had_excluded = true;
                stats.skipped_excluded += 1;
                continue;
            }
            match validate_root(&spec.path, None) {
                Ok(_) => {
                    had_any_valid = true;
                    listed_roots.push(spec.path.display().to_string());
                    found_drives.insert(target.drive.clone());
                    let op = if delete {
                        clean_root_spec(&spec, excluded)
                    } else {
                        scan_root_spec(&spec, excluded)
                    };
                    stats.add(&op);
                }
                Err(code) if code == "missing" => continue,
                Err(code) if code == "reparse" || code == "blocked" => {
                    had_reparse = true;
                    stats.skipped_reparse += 1;
                }
                Err(code) if code == "denied" => {
                    had_denied = true;
                    stats.skipped_denied += 1;
                }
                Err(_) => {
                    had_other_err = true;
                    stats.skipped_other += 1;
                }
            }
        }
    }

    let missing_only =
        !had_any_valid && !had_denied && !had_reparse && !had_other_err && !had_excluded;
    CollectOutcome {
        stats,
        listed_roots,
        found_drives: found_drives.into_iter().collect(),
        missing_only,
        had_denied,
        had_reparse,
        had_other_err,
    }
}

fn apply_stats(item: &mut CategoryScan, stats: &OpStats) {
    item.bytes = stats.bytes;
    item.files = stats.files;
    item.skipped_locked = stats.skipped_locked;
    item.skipped_denied = stats.skipped_denied;
    item.skipped_recent = stats.skipped_recent;
    item.skipped_reparse = stats.skipped_reparse;
    item.skipped_excluded = stats.skipped_excluded;
    item.skipped_other = stats.skipped_other;
    if stats.skipped_denied > 0 || stats.skipped_locked > 0 || stats.skipped_reparse > 0 {
        item.status = "partial".into();
    }
}

fn apply_clean_stats(item: &mut CategoryClean, stats: &OpStats) {
    item.deleted_bytes = stats.bytes;
    item.deleted_files = stats.files;
    item.skipped_locked = stats.skipped_locked;
    item.skipped_denied = stats.skipped_denied;
    item.skipped_recent = stats.skipped_recent;
    item.skipped_reparse = stats.skipped_reparse;
    item.skipped_excluded = stats.skipped_excluded;
    item.skipped_other = stats.skipped_other;
    if stats.skipped_denied > 0 || stats.skipped_locked > 0 || stats.skipped_reparse > 0 {
        item.status = "partial".into();
    }
}

pub fn run_component_cleanup() -> Result<MaintenanceResult, String> {
    if !is_elevated() {
        return Err("Очистка хранилища компонентов WinSxS требует запуска от имени администратора.".into());
    }
    let before = crate::disk::drive_usage(None).map(|d| d.free_bytes).unwrap_or(0);
    let dism_path = windows_dir().join("System32").join("dism.exe");
    let output = Command::new(dism_path)
        .args(["/Online", "/Cleanup-Image", "/StartComponentCleanup"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("Не удалось запустить DISM: {e}"))?;
    let after = crate::disk::drive_usage(None).map(|d| d.free_bytes).unwrap_or(before);
    let freed_bytes = after.saturating_sub(before);

    let code = output.status.code();
    if output.status.success() {
        Ok(MaintenanceResult {
            ok: true,
            message: "Очистка хранилища компонентов Windows (WinSxS) завершена.".into(),
            freed_bytes,
        })
    } else if code == Some(3010) {
        Ok(MaintenanceResult {
            ok: true,
            message:
                "Очистка хранилища компонентов Windows (WinSxS) выполнена. Перезагрузите Windows для завершения."
                    .into(),
            freed_bytes,
        })
    } else {
        Err(format!("DISM завершился с кодом {}.", code.unwrap_or(-1)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_event_bounds() {
        assert_eq!(progress_event("scan", "temp", "Temp", 0, 0).fraction, 1.0);
        assert_eq!(progress_event("scan", "temp", "Temp", 5, 3).fraction, 1.0);
        assert_eq!(progress_event("scan", "temp", "Temp", 1, 4).fraction, 0.25);
    }
}
