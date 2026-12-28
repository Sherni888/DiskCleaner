use super::paths::{dedup_on_drive, has_reparse_ancestor, program_files_dirs};
use std::fs;
use std::path::PathBuf;
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ};
use winreg::RegKey;

pub fn discover_steam_installs() -> Vec<PathBuf> {
    let mut installs = Vec::new();
    if let Ok(hkcu) = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(r"Software\Valve\Steam", KEY_READ)
        && let Ok(path) = hkcu.get_value::<String, _>("SteamPath")
    {
        installs.push(PathBuf::from(path.replace('/', "\\")));
    }
    if let Ok(hklm) = RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey_with_flags(r"SOFTWARE\WOW6432Node\Valve\Steam", KEY_READ)
        && let Ok(path) = hklm.get_value::<String, _>("InstallPath")
    {
        installs.push(PathBuf::from(path));
    }
    for pf in program_files_dirs() {
        installs.push(pf.join("Steam"));
    }
    installs
}

pub fn parse_libraryfolders_vdf(text: &str) -> Vec<PathBuf> {
    let mut libs = Vec::new();
    for line in text.lines() {
        if line.trim_start().starts_with("//") {
            continue;
        }
        let mut quoted = Vec::new();
        let mut rest = line;
        while let Some(start) = rest.find('"') {
            rest = &rest[start + 1..];
            let mut value = String::new();
            let mut chars = rest.char_indices();
            let mut closed_at = None;
            while let Some((idx, ch)) = chars.next() {
                if ch == '\\'
                    && let Some((_, next_ch)) = chars.next()
                {
                    value.push(next_ch);
                    continue;
                }
                if ch == '"' {
                    closed_at = Some(idx + 1);
                    break;
                }
                value.push(ch);
            }
            if let Some(end) = closed_at {
                quoted.push(value);
                rest = &rest[end..];
            } else {
                break;
            }
        }
        if let Some(pos) = quoted.iter().position(|q| q.eq_ignore_ascii_case("path"))
            && let Some(val) = quoted.get(pos + 1).filter(|s| !s.is_empty())
        {
            libs.push(PathBuf::from(val));
        }
    }
    libs
}

pub fn steam_installs_on_drive(drive: &str) -> Vec<PathBuf> {
    let mut candidates = discover_steam_installs();
    let root = PathBuf::from(format!("{drive}\\"));
    for rel in ["Steam", "steam", r"Games\Steam"] {
        candidates.push(root.join(rel));
    }
    dedup_on_drive(candidates, drive)
        .into_iter()
        .filter(|p| !has_reparse_ancestor(p) && p.is_dir())
        .collect()
}

pub fn steam_libraries_on_drive(drive: &str) -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    for install in discover_steam_installs() {
        let vdf = install.join("steamapps").join("libraryfolders.vdf");
        if !has_reparse_ancestor(&vdf)
            && let Ok(meta) = fs::symlink_metadata(&vdf)
            && meta.is_file()
            && meta.len() <= 2 * 1024 * 1024
            && let Ok(text) = fs::read_to_string(&vdf)
        {
            candidates.extend(parse_libraryfolders_vdf(&text));
        }
        candidates.push(install);
    }
    let root = PathBuf::from(format!("{drive}\\"));
    for rel in [
        "SteamLibrary",
        r"Games\SteamLibrary",
        "Steam",
        "steam",
        r"Games\Steam",
    ] {
        candidates.push(root.join(rel));
    }
    dedup_on_drive(candidates, drive)
        .into_iter()
        .filter(|p| !has_reparse_ancestor(p) && p.is_dir())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_escaped_library_paths() {
        let vdf = r#"
        "libraryfolders"
        {
            "0" { "path" "C:\\Program Files (x86)\\Steam" }
            "1" { "path" "D:\\SteamLibrary" }
        }"#;
        let libs = parse_libraryfolders_vdf(vdf);
        assert_eq!(libs.len(), 2);
        assert_eq!(libs[0], PathBuf::from(r"C:\Program Files (x86)\Steam"));
        assert_eq!(libs[1], PathBuf::from(r"D:\SteamLibrary"));
    }

    #[test]
    fn parse_libraryfolders_vdf_edge_cases() {
        let vdf = r#"
        // "path" "X:\\Commented"
        "libraryfolders"
        {
            "0" { "path" "D:\\Games\\Steam\\" "label" "Main" }
            "1"
            {
                "PATH" "E:\\Lib"
                "apppath" "Z:\\Ignored"
            }
            "2" { "path" "" }
            "3" { "path" "F:\\Unclosed
        }"#;
        let libs = parse_libraryfolders_vdf(vdf);
        assert_eq!(
            libs,
            vec![
                PathBuf::from(r"D:\Games\Steam\"),
                PathBuf::from(r"E:\Lib"),
            ]
        );
    }
}
