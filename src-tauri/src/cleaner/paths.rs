use std::collections::HashSet;
use std::fs;
use std::io::ErrorKind;
use std::os::windows::fs::MetadataExt;
use std::path::{Component, Path, Prefix, PathBuf};
use windows::Win32::UI::Shell::{
    FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_LocalAppData,
    FOLDERID_LocalAppDataLow, FOLDERID_Music, FOLDERID_Pictures, FOLDERID_Profile,
    FOLDERID_ProgramData, FOLDERID_ProgramFiles, FOLDERID_ProgramFilesX86, FOLDERID_RoamingAppData,
    FOLDERID_SavedGames, FOLDERID_Videos, SHGetKnownFolderPath, KF_FLAG_DEFAULT,
};

const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0000_0400;
const FILE_ATTRIBUTE_OFFLINE: u32 = 0x0000_1000;
const FILE_ATTRIBUTE_RECALL_ON_OPEN: u32 = 0x0004_0000;
const FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS: u32 = 0x0040_0000;

const BLOCKED_ATTRS: u32 = FILE_ATTRIBUTE_REPARSE_POINT
    | FILE_ATTRIBUTE_OFFLINE
    | FILE_ATTRIBUTE_RECALL_ON_OPEN
    | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS;

fn known_folder(id: &windows::core::GUID, fallback_env: Option<&str>, label: &str) -> Result<PathBuf, String> {
    unsafe {
        match SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None) {
            Ok(pwstr) => {
                let res = pwstr.to_string().map_err(|e| e.to_string());
                windows::Win32::System::Com::CoTaskMemFree(Some(pwstr.0 as *const _));
                res.map(PathBuf::from)
            }
            Err(_) => {
                if let Some(env_name) = fallback_env
                    && let Some(val) = std::env::var_os(env_name)
                {
                    return Ok(PathBuf::from(val));
                }
                Err(format!("Не найден каталог {label}."))
            }
        }
    }
}

pub fn local_app_data() -> Result<PathBuf, String> {
    known_folder(&FOLDERID_LocalAppData, Some("LOCALAPPDATA"), "LocalAppData")
}

pub fn local_app_data_low() -> Result<PathBuf, String> {
    if let Ok(path) = known_folder(&FOLDERID_LocalAppDataLow, None, "LocalAppDataLow") {
        return Ok(path);
    }
    user_profile().map(|home| home.join("AppData").join("LocalLow"))
}

pub fn roaming_app_data() -> Result<PathBuf, String> {
    known_folder(&FOLDERID_RoamingAppData, Some("APPDATA"), "AppData")
}

pub fn user_profile() -> Result<PathBuf, String> {
    known_folder(&FOLDERID_Profile, Some("USERPROFILE"), "профиля пользователя")
}

pub fn program_data() -> Result<PathBuf, String> {
    known_folder(&FOLDERID_ProgramData, Some("PROGRAMDATA"), "ProgramData")
}

pub fn downloads_dir() -> Result<PathBuf, String> {
    if let Ok(path) = known_folder(&FOLDERID_Downloads, None, "Downloads") {
        return Ok(path);
    }
    user_profile().map(|home| home.join("Downloads"))
}

pub fn program_files_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(pf) = known_folder(&FOLDERID_ProgramFiles, Some("ProgramFiles"), "Program Files") {
        dirs.push(pf);
    }
    if let Ok(pf86) =
        known_folder(&FOLDERID_ProgramFilesX86, Some("ProgramFiles(x86)"), "Program Files (x86)")
    {
        dirs.push(pf86);
    }
    if dirs.is_empty() {
        let sys = system_drive_root();
        dirs.push(PathBuf::from(format!("{sys}Program Files")));
        dirs.push(PathBuf::from(format!("{sys}Program Files (x86)")));
    }
    dirs
}

pub fn protected_user_known_folders() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    for (guid, label) in [
        (&FOLDERID_Documents, "Documents"),
        (&FOLDERID_Desktop, "Desktop"),
        (&FOLDERID_Downloads, "Downloads"),
        (&FOLDERID_Pictures, "Pictures"),
        (&FOLDERID_Videos, "Videos"),
        (&FOLDERID_Music, "Music"),
        (&FOLDERID_SavedGames, "SavedGames"),
    ] {
        if let Ok(path) = known_folder(guid, None, label) {
            dirs.push(path);
        }
    }
    if let Ok(home) = user_profile() {
        for name in [
            "Documents",
            "Desktop",
            "Downloads",
            "Pictures",
            "Videos",
            "Music",
            "Saved Games",
            "OneDrive",
        ] {
            dirs.push(home.join(name));
        }
    }
    dirs
}

pub fn windows_dir() -> PathBuf {
    std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
}

pub fn system_drive_root() -> String {
    let drive = crate::disk::system_drive_letter();
    format!("{drive}\\")
}

pub fn strip_verbatim(raw: &str) -> String {
    let mut s = raw.replace('/', "\\");
    if s.as_bytes()
        .get(..8)
        .is_some_and(|p| p.eq_ignore_ascii_case(br"\\?\unc\"))
    {
        return s;
    }
    if let Some(stripped) = s.strip_prefix(r"\\?\") {
        s = stripped.to_string();
    }
    while s.ends_with('\\') && s.len() > 3 {
        s.pop();
    }
    s
}

pub fn normalize(path: &Path) -> PathBuf {
    PathBuf::from(strip_verbatim(&path.to_string_lossy()).to_lowercase())
}

pub fn has_unsafe_components(path: &Path) -> bool {
    let raw = path.to_string_lossy();
    let trimmed = raw.strip_prefix(r"\\?\").unwrap_or(&raw);
    if trimmed.starts_with(r"\\") || trimmed.starts_with("//") {
        return true;
    }
    if trimmed.len() >= 2
        && trimmed.as_bytes()[0].is_ascii_alphabetic()
        && trimmed.as_bytes()[1] == b':'
        && trimmed[2..].contains(':')
    {
        return true; // Reject NTFS Alternate Data Streams
    }
    for comp in path.components() {
        match comp {
            Component::ParentDir | Component::CurDir => return true,
            Component::Normal(n) if n == ".." || n == "." => return true,
            Component::Prefix(prefix) => match prefix.kind() {
                Prefix::UNC(_, _) | Prefix::VerbatimUNC(_, _) | Prefix::DeviceNS(_) | Prefix::Verbatim(_) => {
                    return true;
                }
                _ => {}
            },
            _ => {}
        }
    }
    false
}

pub fn drive_of(path: &Path) -> Option<String> {
    let norm = normalize(path);
    let s = norm.to_string_lossy();
    let b = s.as_bytes();
    if b.len() >= 2
        && b[0].is_ascii_alphabetic()
        && b[1] == b':'
        && (b.len() == 2 || b[2] == b'\\')
    {
        Some(format!("{}:", (b[0] as char).to_ascii_uppercase()))
    } else {
        None
    }
}

pub fn is_on_drive(path: &Path, drive: &str) -> bool {
    drive_of(path).is_some_and(|d| d.eq_ignore_ascii_case(drive))
}

pub fn is_drive_root(path: &Path) -> bool {
    let norm = normalize(path);
    let s = norm.to_string_lossy();
    let b = s.as_bytes();
    (b.len() == 2 || (b.len() == 3 && b[2] == b'\\'))
        && b[0].is_ascii_alphabetic()
        && b[1] == b':'
}

pub fn dedup_on_drive(paths: Vec<PathBuf>, drive: &str) -> Vec<PathBuf> {
    let mut seen = HashSet::new();
    paths
        .into_iter()
        .filter(|p| !has_unsafe_components(p) && is_on_drive(p, drive))
        .filter(|p| seen.insert(normalize(p)))
        .collect()
}

pub fn is_strict_child(path: &Path, root: &Path) -> bool {
    if has_unsafe_components(path) || has_unsafe_components(root) {
        return false;
    }
    let path = normalize(path);
    let root = normalize(root);
    if path == root {
        return false;
    }

    let mut path_comps = path.components();
    for root_comp in root.components() {
        match (path_comps.next(), root_comp) {
            (Some(Component::Prefix(a)), Component::Prefix(b)) if a.as_os_str() == b.as_os_str() => {}
            (Some(Component::RootDir), Component::RootDir) => {}
            (Some(Component::Normal(a)), Component::Normal(b)) if a == b => {}
            _ => return false,
        }
    }
    path_comps.next().is_some()
}

pub fn has_blocked_attrs(attrs: u32) -> bool {
    (attrs & BLOCKED_ATTRS) != 0
}

pub fn is_reparse_or_cloud(path: &Path) -> bool {
    match fs::symlink_metadata(path) {
        Ok(meta) => has_blocked_attrs(meta.file_attributes()),
        Err(_) => true, // Fail-closed on unreadable metadata
    }
}

pub fn has_reparse_ancestor(path: &Path) -> bool {
    let mut current = Some(path);
    while let Some(node) = current {
        if is_drive_root(node) {
            break;
        }
        match fs::symlink_metadata(node) {
            Ok(meta) => {
                if (meta.file_attributes() & BLOCKED_ATTRS) != 0 {
                    return true;
                }
            }
            Err(err) if err.kind() == ErrorKind::NotFound => {}
            Err(_) => return true, // Fail-closed
        }
        current = node.parent();
    }
    false
}

pub fn validate_root(root: &Path, allowed_parent: Option<&Path>) -> Result<PathBuf, String> {
    if has_unsafe_components(root) {
        return Err("blocked".into());
    }
    let meta = match fs::symlink_metadata(root) {
        Ok(meta) => meta,
        Err(err) if err.kind() == ErrorKind::NotFound => return Err("missing".into()),
        Err(err) if err.kind() == ErrorKind::PermissionDenied || err.raw_os_error() == Some(5) => {
            return Err("denied".into());
        }
        Err(_) => return Err("error".into()),
    };
    if (meta.file_attributes() & BLOCKED_ATTRS) != 0 || has_reparse_ancestor(root) {
        return Err("reparse".into());
    }
    if let Some(parent) = allowed_parent
        && !is_strict_child(root, parent)
        && normalize(root) != normalize(parent)
    {
        return Err("outside".into());
    }
    Ok(root.to_path_buf())
}

pub fn is_excluded_normalized(path: &Path, normalized_excluded: &[PathBuf]) -> bool {
    if normalized_excluded.is_empty() {
        return false;
    }
    let norm = normalize(path);
    normalized_excluded
        .iter()
        .any(|ex| norm == *ex || is_strict_child(&norm, ex))
}

#[cfg(test)]
pub fn is_excluded(path: &Path, excluded: &[PathBuf]) -> bool {
    if excluded.is_empty() {
        return false;
    }
    let normalized: Vec<PathBuf> = excluded.iter().map(|item| normalize(item)).collect();
    is_excluded_normalized(path, &normalized)
}

pub fn overlaps_sensitive(path: &Path) -> bool {
    let normalized = normalize(path);
    if is_drive_root(&normalized) {
        return true;
    }
    sensitive_roots().into_iter().any(|item| {
        let item = normalize(&item);
        normalized == item || is_strict_child(&normalized, &item) || is_strict_child(&item, &normalized)
    })
}

pub fn is_protected_path(path: &Path) -> bool {
    if has_unsafe_components(path) {
        return true;
    }
    let normalized = normalize(path);
    if is_drive_root(&normalized) {
        return true;
    }

    if protected_roots()
        .into_iter()
        .any(|item| normalize(&item) == normalized)
    {
        return true;
    }

    // Protect OS and MSI critical trees
    let mut protected_trees = vec![
        windows_dir(),
        windows_dir().join("Installer"),
    ];
    protected_trees.extend(program_files_dirs());
    if let Ok(pd) = program_data() {
        protected_trees.push(pd.join("Package Cache"));
        protected_trees.push(pd.join("Microsoft").join("Windows Defender").join("Quarantine"));
    }
    if protected_trees.iter().any(|item| {
        let item = normalize(item);
        normalized == item || is_strict_child(&normalized, &item)
    }) {
        return true;
    }

    // Protect top-level OS/personal folders on ANY drive (e.g. D:\Documents, D:\$Recycle.Bin)
    // Note: "users", "programdata", "windows", "program files*" are intentionally NOT descendant-blocked here
    // so AppData/ProgramData caches on C: remain cleanable; their exact roots live in protected_roots().
    if let Some(drive) = drive_of(&normalized) {
        let drive_root = PathBuf::from(format!("{drive}\\"));
        let rel = normalized.strip_prefix(normalize(&drive_root)).ok();
        if let Some(rel_path) = rel {
            let mut comps = rel_path.components();
            if let Some(Component::Normal(first)) = comps.next() {
                let first_lower = first.to_string_lossy().to_lowercase();
                let is_container_root = matches!(
                    first_lower.as_str(),
                    "users" | "programdata" | "program files" | "program files (x86)" | "windows"
                );
                if is_container_root && comps.next().is_none() {
                    return true;
                }
                let protected_top = matches!(
                    first_lower.as_str(),
                    "$recycle.bin"
                        | "system volume information"
                        | "recovery"
                        | "boot"
                        | "efi"
                        | "windowsapps"
                        | "wpsystem"
                        | "config.msi"
                        | "msocache"
                        | "documents"
                        | "документы"
                        | "desktop"
                        | "рабочий стол"
                        | "downloads"
                        | "загрузки"
                        | "pictures"
                        | "photos"
                        | "фото"
                        | "videos"
                        | "видео"
                        | "music"
                        | "музыка"
                        | "saved games"
                        | "onedrive"
                        | "backups"
                );
                if protected_top {
                    return true;
                }
            }
        }
    }

    // Protect all resolved user Known Folders (even when relocated to D:\)
    for item in protected_user_known_folders() {
        let norm_item = normalize(&item);
        if normalized == norm_item || is_strict_child(&normalized, &norm_item) {
            return true;
        }
    }

    // Protect sensitive developer/game/messenger folders anywhere
    let norm_str = normalized.to_string_lossy();
    for marker in [
        r"\.ssh",
        r"\.gnupg",
        r"\.aws",
        r"\.kube",
        r"\steam\userdata",
        r"\steamapps\common",
        r"\steamapps\workshop",
        r"\spotify\storage",
        r"\windows defender\quarantine",
    ] {
        if norm_str.ends_with(marker) || norm_str.contains(&format!("{marker}\\")) {
            return true;
        }
    }

    false
}

pub fn validate_custom_path(raw: &str, drive: Option<&str>) -> Result<PathBuf, String> {
    let trimmed = raw.trim().trim_matches('"');
    if trimmed.is_empty() {
        return Err("Укажите путь к папке.".into());
    }
    let path = PathBuf::from(trimmed);
    if !path.is_absolute() || has_unsafe_components(&path) {
        return Err("Укажите абсолютный локальный путь без '..' и сетевых адресов.".into());
    }
    let meta = fs::symlink_metadata(&path).map_err(|_| "Папка не найдена или недоступна.".to_string())?;
    if !meta.is_dir() {
        return Err("Указанный путь не является папкой.".into());
    }
    if (meta.file_attributes() & BLOCKED_ATTRS) != 0 || has_reparse_ancestor(&path) {
        return Err("Нельзя добавлять symlink, junction или облачные папки OneDrive.".into());
    }

    let canon = fs::canonicalize(&path).map_err(|e| format!("Не удалось проверить путь: {e}"))?;
    let clean = PathBuf::from(strip_verbatim(&canon.to_string_lossy()));
    if is_reparse_or_cloud(&clean) {
        return Err("Нельзя добавлять symlink, junction или облачные папки OneDrive.".into());
    }

    let path_drive = drive_of(&clean).ok_or_else(|| "Не удалось определить диск для пути.".to_string())?;
    crate::disk::resolve_drive(Some(&path_drive))?;

    if let Some(expected_drive) = drive {
        let norm_expected = crate::disk::normalize_drive_letter(expected_drive)?;
        if !path_drive.eq_ignore_ascii_case(&norm_expected) {
            return Err(format!("Путь должен находиться на диске {norm_expected}."));
        }
    }
    if is_drive_root(&clean) {
        return Err("Нельзя добавлять корень диска целиком.".into());
    }
    if is_protected_path(&clean) || overlaps_sensitive(&clean) {
        return Err("Этот путь защищён и не может быть добавлен в очистку.".into());
    }
    Ok(clean)
}

fn sensitive_roots() -> Vec<PathBuf> {
    let mut roots = vec![
        windows_dir(),
        windows_dir().join("System32"),
        windows_dir().join("Installer"),
    ];
    roots.extend(program_files_dirs());
    roots.extend(protected_user_known_folders());
    if let Ok(pd) = program_data() {
        roots.push(pd.join("Package Cache"));
        roots.push(pd.join(r"Microsoft\Windows Defender\Quarantine"));
    }
    roots.extend(super::steam::discover_steam_installs());
    for d in crate::disk::resolve_fixed_drives().unwrap_or_default() {
        roots.extend(super::steam::steam_libraries_on_drive(&d.drive));
    }
    if let Ok(home) = user_profile() {
        roots.push(home.join(".ssh"));
        roots.push(home.join(".gnupg"));
        roots.push(home.join(".aws"));
        roots.push(home.join(".kube"));
    }
    roots
}

fn protected_roots() -> Vec<PathBuf> {
    let mut roots = vec![windows_dir()];
    roots.extend(program_files_dirs());
    if let Ok(home) = user_profile() {
        roots.push(home.clone());
        roots.push(home.join("AppData"));
    }
    if let Ok(local) = local_app_data() {
        roots.push(local);
    }
    if let Ok(low) = local_app_data_low() {
        roots.push(low);
    }
    if let Ok(roaming) = roaming_app_data() {
        roots.push(roaming);
    }
    if let Ok(pd) = program_data() {
        roots.push(pd);
    }
    roots
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_prefix_collision_and_traversal() {
        assert!(!is_strict_child(
            Path::new(r"C:\Windows\Temp2\a.txt"),
            Path::new(r"C:\Windows\Temp")
        ));
        assert!(is_strict_child(
            Path::new(r"C:\Windows\Temp\a.txt"),
            Path::new(r"C:\Windows\Temp")
        ));
        assert!(!is_strict_child(
            Path::new(r"C:\Users\X\AppData\Local\Cache\..\..\Documents"),
            Path::new(r"C:\Users\X\AppData\Local")
        ));
        assert!(has_unsafe_components(Path::new(r"\\server\share\cache")));
    }

    #[test]
    fn drive_helpers_work() {
        assert_eq!(drive_of(Path::new(r"\\?\D:\Games\Cache")), Some("D:".into()));
        assert!(is_on_drive(Path::new(r"d:\temp"), "D:"));
        assert!(is_drive_root(Path::new(r"D:\")));
        assert!(!is_drive_root(Path::new(r"D:\Temp")));
    }

    #[test]
    fn protects_secondary_drive_system_and_user_dirs() {
        assert!(is_protected_path(Path::new(r"D:\")));
        assert!(is_protected_path(Path::new(r"D:\$Recycle.Bin")));
        assert!(is_protected_path(Path::new(r"D:\System Volume Information")));
        assert!(is_protected_path(Path::new(r"D:\Documents\Work")));
        assert!(is_protected_path(Path::new(r"D:\Steam\steamapps\common\Game")));
        assert!(is_protected_path(Path::new(r"C:\Users")));
        assert!(is_protected_path(Path::new(r"C:\ProgramData")));
        assert!(is_protected_path(Path::new(r"C:\Windows\Installer")));
        assert!(!is_protected_path(Path::new(r"C:\Users\TestUser\AppData\Local\Temp")));
        assert!(!is_protected_path(Path::new(r"C:\Users\TestUser\AppData\Local\NVIDIA\DXCache")));
        assert!(!is_protected_path(Path::new(r"C:\ProgramData\GOG.com\Galaxy\webcache")));
        assert!(!is_protected_path(Path::new(r"D:\SteamLibrary\steamapps\shadercache")));
    }

    #[test]
    fn rejects_drive_relative_and_ads() {
        assert_eq!(drive_of(Path::new("c:foo")), None);
        assert!(has_unsafe_components(Path::new(r"C:\Temp\a.txt:stream")));
    }

    #[test]
    fn strip_verbatim_cyrillic_multibyte() {
        assert_eq!(strip_verbatim(r"D:\Игры"), r"D:\Игры");
        assert_eq!(strip_verbatim(r"D:\Видео\"), r"D:\Видео");
        assert_eq!(strip_verbatim(r"C:\Папка"), r"C:\Папка");
        assert_eq!(strip_verbatim(r"\\?\C:\Игры\"), r"C:\Игры");
        assert_eq!(strip_verbatim(r"\\?\UNC\srv\share"), r"\\?\UNC\srv\share");
        assert_eq!(normalize(Path::new(r"D:\Игры\")), PathBuf::from(r"d:\игры"));
    }

    #[test]
    fn validate_custom_path_rules() {
        use std::time::{SystemTime, UNIX_EPOCH};
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("dc-custom-test-{stamp}"));
        let file = dir.join("sample.txt");
        fs::create_dir_all(&dir).unwrap();
        fs::write(&file, b"ok").unwrap();

        let dir_drive = drive_of(&dir).unwrap();
        let with_slash = format!("{}\\", dir.display());
        let ok = validate_custom_path(&with_slash, Some(&dir_drive)).unwrap();
        assert!(!ok.to_string_lossy().ends_with('\\'));

        assert!(validate_custom_path("", None).is_err());
        assert!(validate_custom_path(r"relative\dir", None).is_err());
        assert!(validate_custom_path(r"C:\Temp\..\Windows", None).is_err());
        assert!(validate_custom_path(r"\\server\share\dir", None).is_err());
        assert!(validate_custom_path(r"C:\Temp\file:stream", None).is_err());
        assert!(validate_custom_path(&format!(r"{dir_drive}\dc-nonexistent-{stamp}"), None).is_err());
        assert!(validate_custom_path(&file.to_string_lossy(), None).is_err());
        assert!(validate_custom_path(r"C:\", None).is_err());
        assert!(validate_custom_path(r"C:\Windows", None).is_err());
        let wrong_drive = if dir_drive.eq_ignore_ascii_case("C:") { "Z:" } else { "C:" };
        assert!(validate_custom_path(&dir.to_string_lossy(), Some(wrong_drive)).is_err());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn is_excluded_matching() {
        let excluded = vec![PathBuf::from(r"C:\Cache\"), PathBuf::from(r"D:\Игры\Кэш")];
        assert!(is_excluded(Path::new(r"c:\cache"), &excluded));
        assert!(is_excluded(Path::new(r"C:\CACHE\sub\file.bin"), &excluded));
        assert!(is_excluded(Path::new(r"d:\игры\кэш\data.bin"), &excluded));
        assert!(!is_excluded(Path::new(r"C:\Cache2\file.bin"), &excluded));
        assert!(!is_excluded(Path::new(r"D:\Игры\Кэш2\data.bin"), &excluded));
    }
}
