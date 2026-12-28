use super::analyzer::FolderEntry;
use super::paths::{
    drive_of, has_reparse_ancestor, is_protected_path, is_reparse_or_cloud, local_app_data,
    program_data, roaming_app_data,
};
use super::recycle_path::send_to_recycle_bin;
use super::walk::measure_dir;
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ};
use winreg::RegKey;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledApp {
    pub id: String,
    pub name: String,
    pub publisher: String,
    pub version: String,
    pub size_bytes: u64,
    #[serde(skip_serializing)]
    pub uninstall_string: String,
}

fn enumerate_raw_installed() -> Vec<InstalledApp> {
    let mut apps = Vec::new();
    let roots = [
        ("HKLM", HKEY_LOCAL_MACHINE, r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall"),
        (
            "HKLM",
            HKEY_LOCAL_MACHINE,
            r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
        ),
        ("HKCU", HKEY_CURRENT_USER, r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall"),
    ];

    for (hive_label, hive, path) in roots {
        let root = RegKey::predef(hive);
        let Ok(key) = root.open_subkey_with_flags(path, KEY_READ) else {
            continue;
        };
        for sub in key.enum_keys().flatten() {
            let Ok(item) = key.open_subkey_with_flags(&sub, KEY_READ) else {
                continue;
            };
            let name: String = item.get_value("DisplayName").unwrap_or_default();
            let uninstall: String = item.get_value("UninstallString").unwrap_or_default();
            let system: u32 = item.get_value("SystemComponent").unwrap_or(0);
            let release: String = item.get_value("ReleaseType").unwrap_or_default();
            if name.trim().is_empty() || uninstall.trim().is_empty() || system == 1 {
                continue;
            }
            if matches!(
                release.as_str(),
                "Security Update" | "Update Rollup" | "Hotfix" | "Update"
            ) {
                continue;
            }
            let size_kb: u32 = item.get_value("EstimatedSize").unwrap_or(0);
            apps.push(InstalledApp {
                id: format!("{hive_label}\\{path}\\{sub}"),
                name,
                publisher: item.get_value("Publisher").unwrap_or_default(),
                version: item.get_value("DisplayVersion").unwrap_or_default(),
                size_bytes: u64::from(size_kb) * 1024,
                uninstall_string: uninstall,
            });
        }
    }
    apps
}

pub fn list_installed() -> Result<Vec<InstalledApp>, String> {
    let mut apps = enumerate_raw_installed();
    apps.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.version.to_lowercase().cmp(&b.version.to_lowercase()))
    });
    apps.dedup_by(|a, b| {
        a.name.eq_ignore_ascii_case(&b.name) && a.version.eq_ignore_ascii_case(&b.version)
    });
    Ok(apps)
}

pub fn uninstall(app_id: &str) -> Result<(), String> {
    if crate::privilege::is_elevated() && app_id.starts_with("HKCU\\") {
        return Err(
            "Из соображений безопасности удаление программ текущего пользователя (HKCU) запускается без прав администратора."
                .into(),
        );
    }
    let apps = enumerate_raw_installed();
    let Some(app) = apps.into_iter().find(|item| item.id == app_id) else {
        return Err("Программа не найдена в списке установленных.".into());
    };
    let (exe, args) = split_command(&app.uninstall_string)
        .ok_or_else(|| "Не удалось разобрать команду удаления.".to_string())?;
    if is_dangerous_launcher(&exe, &args) {
        return Err("Команда удаления выглядит небезопасной и не будет запущена.".into());
    }
    let mut cmd = if exe.to_ascii_lowercase().ends_with(".msi") {
        let mut c = std::process::Command::new(super::paths::windows_dir().join("System32").join("msiexec.exe"));
        c.arg("/x").arg(&exe).args(&args);
        c
    } else {
        let mut c = std::process::Command::new(&exe);
        c.args(&args);
        c
    };
    cmd.spawn().map_err(|e| {
        if e.raw_os_error() == Some(740) {
            "Этот деинсталлятор требует прав администратора. Перезапустите DiskCleaner от имени администратора."
                .to_string()
        } else {
            format!("Не удалось запустить удаление: {e}")
        }
    })?;
    Ok(())
}

pub fn find_leftovers(app_name: &str) -> Result<Vec<FolderEntry>, String> {
    let tokens = name_tokens(app_name);
    if tokens.is_empty() {
        return Ok(Vec::new());
    }

    let mut found = Vec::new();
    for root in [local_app_data(), roaming_app_data(), program_data()]
        .into_iter()
        .flatten()
    {
        if has_reparse_ancestor(&root) {
            continue;
        }
        let Ok(entries) = fs::read_dir(&root) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() || is_reparse_or_cloud(&path) {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            let lower = name.to_lowercase();
            if !tokens.iter().any(|token| lower.contains(token)) {
                continue;
            }
            collect_safe_subdirs(&path, &mut found);
        }
    }

    found.sort_by_key(|a| std::cmp::Reverse(a.bytes));
    found.truncate(25);
    Ok(found)
}

pub fn recycle_leftover(path: &str) -> Result<(), String> {
    let raw = PathBuf::from(path.trim().trim_matches('"'));
    if !raw.is_absolute() || super::paths::has_unsafe_components(&raw) {
        return Err("Некорректный путь папки.".into());
    }
    let meta = fs::symlink_metadata(&raw).map_err(|_| "Папка не найдена или недоступна.".to_string())?;
    if !meta.is_dir() || is_reparse_or_cloud(&raw) || has_reparse_ancestor(&raw) {
        return Err("Нельзя удалять выбранный путь.".into());
    }
    let canon = fs::canonicalize(&raw).map_err(|e| format!("Не удалось проверить путь: {e}"))?;
    let clean = PathBuf::from(super::paths::strip_verbatim(&canon.to_string_lossy()));
    let drive = drive_of(&clean).ok_or_else(|| "Не удалось определить диск.".to_string())?;
    crate::disk::resolve_drive(Some(&drive))?;

    if super::paths::is_drive_root(&clean) || is_protected_path(&clean) {
        return Err("Этот каталог защищён.".into());
    }
    let allowed = [local_app_data(), roaming_app_data(), program_data()]
        .into_iter()
        .flatten()
        .any(|root| {
            if !super::paths::is_strict_child(&clean, &root) {
                return false;
            }
            if let Ok(rel) = super::paths::normalize(&clean).strip_prefix(super::paths::normalize(&root)) {
                let depth = rel.components().count();
                (2..=3).contains(&depth)
            } else {
                false
            }
        });
    if !allowed {
        return Err("Можно удалять только кэш и логи в AppData/ProgramData.".into());
    }
    let Some(name) = clean.file_name().and_then(|n| n.to_str()) else {
        return Err("Некорректный путь.".into());
    };
    if !is_cache_or_log_name(name) {
        return Err("Из остатков можно удалять только временные папки cache, logs и temp.".into());
    }
    send_to_recycle_bin(&clean)
}

fn collect_safe_subdirs(app_dir: &Path, out: &mut Vec<FolderEntry>) {
    let Ok(entries) = fs::read_dir(app_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() || is_reparse_or_cloud(&path) || is_protected_path(&path) {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if !is_cache_or_log_name(&name) {
            continue;
        }
        let (bytes, files) = measure_dir(&path, &[]);
        if bytes == 0 {
            continue;
        }
        let path_text = path.display().to_string();
        out.push(FolderEntry {
            id: path_text.clone(),
            name,
            parent_label: app_dir
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            drive: drive_of(&path).unwrap_or_default(),
            path: path_text,
            bytes,
            files,
            protected: false,
        });
    }
}

fn is_cache_or_log_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "cache"
            | "caches"
            | "code cache"
            | "gpucache"
            | "grshadercache"
            | "cacheddata"
            | "logs"
            | "log"
            | "temp"
            | "tmp"
            | "crashdumps"
            | "crashpad"
            | "webcache"
    )
}

fn name_tokens(name: &str) -> Vec<String> {
    let skip = [
        "microsoft", "windows", "app", "x64", "x86", "64", "32", "bit", "the", "for", "and",
        "corporation", "inc", "llc", "ltd", "setup", "runtime", "redistributable", "version",
    ];
    name.split(|c: char| !c.is_alphanumeric())
        .map(|s| s.to_lowercase())
        .filter(|s| s.len() >= 4 && !skip.contains(&s.as_str()))
        .collect()
}

fn split_command(raw: &str) -> Option<(String, Vec<String>)> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !trimmed.starts_with('"') {
        let lower = trimmed.to_ascii_lowercase();
        for ext in [".exe", ".msi"] {
            let mut search_from = 0;
            while let Some(pos) = lower[search_from..].find(ext) {
                let end = search_from + pos + ext.len();
                let boundary_ok = end == trimmed.len()
                    || trimmed.as_bytes()[end] == b' '
                    || trimmed.as_bytes()[end] == b'\t';
                if boundary_ok {
                    let candidate = trimmed[..end].trim();
                    if Path::new(candidate).is_file() {
                        let rest = trimmed[end..].trim();
                        let args = parse_args(rest);
                        return Some((candidate.to_string(), args));
                    }
                }
                search_from = end;
            }
        }
    }
    let mut parts = parse_args(trimmed);
    if parts.is_empty() {
        return None;
    }
    let exe = parts.remove(0);
    Some((exe, parts))
}

fn parse_args(raw: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    for ch in raw.chars() {
        match ch {
            '"' => in_quotes = !in_quotes,
            ' ' | '\t' if !in_quotes => {
                if !current.is_empty() {
                    parts.push(std::mem::take(&mut current));
                }
            }
            _ => current.push(ch),
        }
    }
    if !current.is_empty() {
        parts.push(current);
    }
    parts
}

fn is_dangerous_launcher(exe: &str, args: &[String]) -> bool {
    let file_name = Path::new(exe)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(exe)
        .to_ascii_lowercase();
    if matches!(
        file_name.as_str(),
        "cmd"
            | "powershell"
            | "pwsh"
            | "wscript"
            | "cscript"
            | "mshta"
            | "rundll32"
            | "regsvr32"
            | "certutil"
            | "bash"
    ) {
        return true;
    }
    let joined = args.join(" ").to_ascii_lowercase();
    for bad in [
        "format ",
        "rmdir /s",
        "rd /s",
        "del /s",
        "erase /s",
        "remove-item",
    ] {
        if joined.contains(bad) {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn split_command_and_parse_args() {
        assert!(split_command("   ").is_none());

        let (exe, args) = split_command(r#""C:\Program Files\My App\uninstall.exe" /S --quiet"#).unwrap();
        assert_eq!(exe, r"C:\Program Files\My App\uninstall.exe");
        assert_eq!(args, vec!["/S", "--quiet"]);

        let (msi_exe, msi_args) = split_command("MsiExec.exe /X{1234-5678}").unwrap();
        assert_eq!(msi_exe, "MsiExec.exe");
        assert_eq!(msi_args, vec!["/X{1234-5678}"]);

        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("dc app space {stamp}"));
        fs::create_dir_all(&dir).unwrap();
        let fake_exe = dir.join("unins 000.exe");
        fs::write(&fake_exe, b"").unwrap();
        let cmdline = format!("{} /SILENT", fake_exe.display());
        let (parsed_exe, parsed_args) = split_command(&cmdline).unwrap();
        assert_eq!(parsed_exe, fake_exe.display().to_string());
        assert_eq!(parsed_args, vec!["/SILENT"]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn is_dangerous_launcher_blocks_shells_and_destructive_flags() {
        assert!(is_dangerous_launcher("cmd.exe", &[]));
        assert!(is_dangerous_launcher(r"C:\Windows\System32\cmd.exe", &[]));
        assert!(is_dangerous_launcher("powershell", &[]));
        assert!(is_dangerous_launcher("pwsh.exe", &[]));
        assert!(is_dangerous_launcher("mshta.exe", &[]));
        assert!(is_dangerous_launcher("rundll32.exe", &[]));
        assert!(is_dangerous_launcher("unins000.exe", &["rmdir".into(), "/s".into()]));
        assert!(is_dangerous_launcher("unins000.exe", &["Remove-Item".into()]));

        assert!(!is_dangerous_launcher("unins000.exe", &["/SILENT".into()]));
        assert!(!is_dangerous_launcher("msiexec.exe", &["/X{1234}".into()]));
    }

    #[test]
    fn name_tokens_and_safe_cache_names() {
        assert_eq!(name_tokens("Microsoft Visual Studio 2022 x64"), vec!["visual", "studio", "2022"]);
        assert_eq!(name_tokens("7-Zip"), Vec::<String>::new());
        assert!(is_cache_or_log_name("Cache"));
        assert!(is_cache_or_log_name("logs"));
        assert!(is_cache_or_log_name("GPUCache"));
        assert!(!is_cache_or_log_name("Saves"));
        assert!(!is_cache_or_log_name("Profiles"));
    }
}
