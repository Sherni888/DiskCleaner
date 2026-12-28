use super::paths::{
    downloads_dir, drive_of, has_reparse_ancestor, has_unsafe_components, is_drive_root,
    is_excluded_normalized, is_on_drive, is_protected_path, is_reparse_or_cloud, local_app_data,
    local_app_data_low, normalize, program_data, roaming_app_data, strip_verbatim, user_profile,
    windows_dir,
};
use super::recycle_path::send_to_recycle_bin;
use super::steam::steam_libraries_on_drive;
use super::walk::{measure_dir, measure_dir_normalized};
use crate::disk::resolve_drive;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AnalyzeOptions {
    pub min_size_bytes: u64,
    pub max_results: usize,
    pub expand_containers: bool,
    pub excluded_paths: Vec<String>,
}

impl Default for AnalyzeOptions {
    fn default() -> Self {
        Self {
            min_size_bytes: 10 * 1024 * 1024,
            max_results: 60,
            expand_containers: true,
            excluded_paths: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderEntry {
    pub id: String,
    pub path: String,
    pub name: String,
    pub parent_label: String,
    pub drive: String,
    pub bytes: u64,
    pub files: u64,
    pub protected: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiskAnalysis {
    pub drive: String,
    pub is_system_drive: bool,
    pub folders: Vec<FolderEntry>,
    pub scanned_roots: Vec<String>,
}

struct WorkItem {
    path: PathBuf,
    parent_label: String,
    drive: String,
}

fn is_container_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "games"
            | "steam"
            | "steamlibrary"
            | "epic games"
            | "dev"
            | "projects"
            | "workspace"
            | "workspaces"
            | "ai"
            | "comfyui"
            | "models"
            | "cache"
            | "caches"
            | ".cache"
            | "temp"
            | "tmp"
            | "video"
            | "software"
            | "apps"
            | "tools"
    ) || lower.starts_with("ue_")
}

fn should_skip_top_os(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "$recycle.bin"
            | "system volume information"
            | "recovery"
            | "config.msi"
            | "msocache"
            | "windowsapps"
            | "wpsystem"
            | "wudownloadcache"
            | "boot"
            | "efi"
            | "perflogs"
            | "documents and settings"
    )
}

pub fn analyze_with_progress<F>(
    drive: Option<&str>,
    options: AnalyzeOptions,
    mut on_progress: F,
) -> Result<DiskAnalysis, String>
where
    F: FnMut(&str, &str, u32, u32) + Send,
{
    let target = resolve_drive(drive)?;
    let excluded: Vec<PathBuf> = options
        .excluded_paths
        .iter()
        .map(|s| s.trim().trim_matches('"'))
        .filter(|s| !s.is_empty())
        .map(|s| normalize(&PathBuf::from(s)))
        .collect();
    let steam_libs = if !target.is_system && options.expand_containers {
        steam_libraries_on_drive(&target.drive)
    } else {
        Vec::new()
    };
    let steam_lib_norms: HashSet<PathBuf> = steam_libs.iter().map(|p| normalize(p)).collect();

    let mut work = Vec::new();
    let mut seen_paths = HashSet::new();
    let mut scanned_roots = Vec::new();

    let mut push_children = |root: &Path, label: &str, skip_appdata: bool, expand: bool| {
        if !root.is_dir() || has_reparse_ancestor(root) || !is_on_drive(root, &target.drive) {
            return;
        }
        scanned_roots.push(root.display().to_string());
        let Ok(entries) = fs::read_dir(root) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if is_excluded_normalized(&path, &excluded) || is_reparse_or_cloud(&path) {
                continue;
            }
            let Ok(meta) = fs::symlink_metadata(&path) else {
                continue;
            };
            if !meta.is_dir() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if skip_appdata && name.eq_ignore_ascii_case("AppData") {
                continue;
            }
            if is_drive_root(root) && should_skip_top_os(&name) {
                continue;
            }
            if target.is_system
                && is_drive_root(root)
                && matches!(
                    name.to_ascii_lowercase().as_str(),
                    "windows" | "program files" | "program files (x86)" | "users" | "programdata"
                )
            {
                continue;
            }

            let is_steam_lib_root = steam_lib_norms.contains(&normalize(&path));
            if expand && is_container_name(&name) && !is_protected_path(&path) {
                let mut added_sub = false;
                if let Ok(sub_entries) = fs::read_dir(&path) {
                    for sub in sub_entries.flatten() {
                        let sub_path = sub.path();
                        if is_excluded_normalized(&sub_path, &excluded)
                            || !sub_path.is_dir()
                            || is_reparse_or_cloud(&sub_path)
                        {
                            continue;
                        }
                        if is_steam_lib_root
                            && sub
                                .file_name()
                                .to_string_lossy()
                                .eq_ignore_ascii_case("steamapps")
                        {
                            continue;
                        }
                        if seen_paths.insert(normalize(&sub_path)) {
                            work.push(WorkItem {
                                path: sub_path,
                                parent_label: name.clone(),
                                drive: target.drive.clone(),
                            });
                            added_sub = true;
                        }
                    }
                }
                if added_sub || is_steam_lib_root {
                    continue;
                }
            }

            if seen_paths.insert(normalize(&path)) {
                work.push(WorkItem {
                    path,
                    parent_label: label.to_string(),
                    drive: target.drive.clone(),
                });
            }
        }
    };

    if target.is_system {
        if let Ok(profile) = user_profile() {
            push_children(&profile, "Профиль", true, false);
        }
        if let Ok(local) = local_app_data() {
            push_children(&local, "AppData\\Local", false, false);
        }
        if let Ok(roaming) = roaming_app_data() {
            push_children(&roaming, "AppData\\Roaming", false, false);
        }
        if let Ok(low) = local_app_data_low() {
            push_children(&low, "AppData\\LocalLow", false, false);
        }
        if let Ok(pd) = program_data() {
            push_children(&pd, "ProgramData", false, false);
        }
        push_children(&target.root, &target.root_str, false, options.expand_containers);
    } else {
        push_children(&target.root, &target.root_str, false, options.expand_containers);
        if let Ok(dl) = downloads_dir()
            && is_on_drive(&dl, &target.drive)
        {
            push_children(&dl, "Downloads", false, false);
        }
        if options.expand_containers {
            for lib in &steam_libs {
                for sub in [r"steamapps\common", r"steamapps\shadercache", r"steamapps\workshop\content"] {
                    let steam_dir = lib.join(sub);
                    if steam_dir.is_dir() && !has_reparse_ancestor(&steam_dir) {
                        push_children(&steam_dir, sub, false, false);
                    }
                }
            }
        }
    }

    let total = work.len() as u32;
    let next_idx = AtomicUsize::new(0);
    let done_count = AtomicUsize::new(0);
    let results = Mutex::new(Vec::<FolderEntry>::new());
    if total == 0 {
        on_progress("analyze", "", 0, 0);
    }

    let progress_lock = Mutex::new(&mut on_progress);
    let workers = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .clamp(2, 8);
    let worker_count = workers.min(work.len().max(1));

    let last_emitted = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..worker_count {
            scope.spawn(|| loop {
                let idx = next_idx.fetch_add(1, Ordering::Relaxed);
                if idx >= work.len() {
                    break;
                }
                let item = &work[idx];
                let (bytes, files) = measure_dir_normalized(&item.path, &excluded);
                let completed = done_count.fetch_add(1, Ordering::Relaxed) + 1;
                let name = item
                    .path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| item.path.display().to_string());
                if (completed as u32 == total || completed.is_multiple_of(4))
                    && let Ok(mut cb) = progress_lock.lock()
                {
                    let prev = last_emitted.load(Ordering::Relaxed);
                    if completed >= prev {
                        last_emitted.store(completed, Ordering::Relaxed);
                        cb("analyze", &name, completed as u32, total);
                    }
                }
                if bytes >= options.min_size_bytes {
                    let path_text = item.path.display().to_string();
                    let protected = is_protected_path(&item.path) || !can_recycle_from_analyzer(&item.path);
                    let entry = FolderEntry {
                        id: path_text.clone(),
                        path: path_text,
                        name,
                        parent_label: item.parent_label.clone(),
                        drive: item.drive.clone(),
                        bytes,
                        files,
                        protected,
                    };
                    if let Ok(mut list) = results.lock() {
                        list.push(entry);
                    }
                }
            });
        }
    });

    let mut folders = results.into_inner().unwrap_or_default();
    folders.sort_by_key(|a| std::cmp::Reverse(a.bytes));
    let limit = options.max_results.clamp(10, 200);
    folders.truncate(limit);

    Ok(DiskAnalysis {
        drive: target.drive,
        is_system_drive: target.is_system,
        folders,
        scanned_roots,
    })
}

pub fn recycle_folder(path: &str) -> Result<FolderEntry, String> {
    let raw = PathBuf::from(path.trim().trim_matches('"'));
    if !raw.is_absolute() || has_unsafe_components(&raw) {
        return Err("Некорректный путь папки.".into());
    }
    let meta = fs::symlink_metadata(&raw).map_err(|_| "Папка не найдена.".to_string())?;
    if !meta.is_dir() {
        return Err("Указанный путь не является папкой.".into());
    }
    if is_reparse_or_cloud(&raw) || has_reparse_ancestor(&raw) {
        return Err("Нельзя удалять junction, symlink или облачные папки.".into());
    }
    let canon = fs::canonicalize(&raw).map_err(|e| format!("Не удалось проверить путь: {e}"))?;
    let clean = PathBuf::from(strip_verbatim(&canon.to_string_lossy()));
    let drive = drive_of(&clean).ok_or_else(|| "Не удалось определить диск.".to_string())?;
    resolve_drive(Some(&drive))?;

    if is_drive_root(&clean) || is_protected_path(&clean) {
        return Err("Эта папка защищена и не может быть удалена.".into());
    }
    if !can_recycle_from_analyzer(&clean) {
        return Err("Из анализа можно убирать только кэш, Temp, логи и похожие служебные папки.".into());
    }

    let (bytes, files) = measure_dir(&clean, &[]);
    send_to_recycle_bin(&clean)?;
    let path_text = clean.display().to_string();
    Ok(FolderEntry {
        id: path_text.clone(),
        name: clean
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| path_text.clone()),
        path: path_text,
        parent_label: clean
            .parent()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| drive.clone()),
        drive,
        bytes,
        files,
        protected: false,
    })
}

pub fn open_in_explorer(path: &str) -> Result<(), String> {
    let raw = PathBuf::from(path.trim().trim_matches('"'));
    if !raw.is_absolute() || has_unsafe_components(&raw) {
        return Err("Некорректный путь.".into());
    }
    let meta = fs::symlink_metadata(&raw).map_err(|_| "Путь не найден.".to_string())?;
    if !meta.is_dir() {
        return Err("Путь не является папкой.".into());
    }
    if is_reparse_or_cloud(&raw) || has_reparse_ancestor(&raw) {
        return Err("Нельзя открывать symlink или junction.".into());
    }
    let canon = fs::canonicalize(&raw).map_err(|e| format!("Не удалось проверить путь: {e}"))?;
    let clean = PathBuf::from(strip_verbatim(&canon.to_string_lossy()));
    let drive = drive_of(&clean).ok_or_else(|| "Не удалось определить диск.".to_string())?;
    resolve_drive(Some(&drive))?;

    std::process::Command::new(windows_dir().join("explorer.exe"))
        .arg(clean)
        .spawn()
        .map_err(|e| format!("Не удалось открыть проводник: {e}"))?;
    Ok(())
}

fn can_recycle_from_analyzer(path: &Path) -> bool {
    if is_protected_path(path) {
        return false;
    }
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    let lower = name.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "cache"
            | "caches"
            | "code cache"
            | "gpucache"
            | "grshadercache"
            | "cacheddata"
            | "cache2"
            | "htmlcache"
            | "webcache"
            | "media cache"
            | "media cache files"
            | "shadercache"
            | "dxcache"
            | "dxccache"
            | "glcache"
            | "vkcache"
            | "optixcache"
            | "d3dscache"
            | "nv_cache"
            | "deriveddatacache"
            | "logs"
            | "log"
            | "crashdumps"
            | "crashpad"
            | "dumps"
            | "tmp"
            | "npm-cache"
            | "pnpm-cache"
            | "go-build"
            | "startupcache"
            | "shader-cache"
    ) {
        return true;
    }
    if lower == "temp" {
        return path.components().count() >= 4;
    }
    lower.ends_with("_cache")
        || lower.ends_with("-cache")
        || lower.ends_with("_logs")
        || lower.ends_with("-logs")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn can_recycle_from_analyzer_rules() {
        assert!(can_recycle_from_analyzer(Path::new(r"D:\Apps\MyApp\Cache")));
        assert!(can_recycle_from_analyzer(Path::new(r"D:\Apps\MyApp\GPUCache")));
        assert!(can_recycle_from_analyzer(Path::new(r"D:\Apps\MyApp\logs")));
        assert!(can_recycle_from_analyzer(Path::new(r"D:\Apps\MyApp\foo_cache")));
        assert!(can_recycle_from_analyzer(Path::new(r"C:\App\Sub\Temp")));

        assert!(!can_recycle_from_analyzer(Path::new(r"D:\Temp")));
        assert!(!can_recycle_from_analyzer(Path::new(r"D:\Documents\Cache")));
        assert!(!can_recycle_from_analyzer(Path::new(r"D:\Steam\steamapps\common\Game\cache")));
        assert!(!can_recycle_from_analyzer(Path::new(r"D:\Projects\MySite")));
    }

    #[test]
    fn measure_dir_respects_exclusions() {
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let root = std::env::temp_dir().join(format!("dc-analyzer-test-{stamp}"));
        fs::create_dir_all(root.join("keep")).unwrap();
        fs::create_dir_all(root.join("skip")).unwrap();
        fs::write(root.join("keep").join("a.bin"), vec![0u8; 100]).unwrap();
        fs::write(root.join("skip").join("b.bin"), vec![0u8; 500]).unwrap();

        let (bytes, files) = measure_dir(&root, &[root.join("skip")]);
        assert_eq!(bytes, 100);
        assert_eq!(files, 1);

        let _ = fs::remove_dir_all(&root);
    }
}
