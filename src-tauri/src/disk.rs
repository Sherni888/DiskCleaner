use serde::Serialize;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;
use windows::core::PCWSTR;
use windows::Win32::Storage::FileSystem::{
    GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW,
};

const DRIVE_REMOVABLE: u32 = 2;
const DRIVE_FIXED: u32 = 3;
const DRIVE_RAMDISK: u32 = 6;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DriveInfo {
    pub drive: String,
    pub root: String,
    pub label: String,
    pub filesystem: String,
    pub drive_type: String,
    pub is_system: bool,
    pub total_bytes: u64,
    pub free_bytes: u64,
    pub used_bytes: u64,
}

#[derive(Debug, Clone)]
pub struct DriveTarget {
    pub drive: String,
    pub root: PathBuf,
    pub root_str: String,
    pub is_system: bool,
}

impl From<&DriveInfo> for DriveTarget {
    fn from(info: &DriveInfo) -> Self {
        Self {
            drive: info.drive.clone(),
            root: PathBuf::from(&info.root),
            root_str: info.root.clone(),
            is_system: info.is_system,
        }
    }
}

fn to_wide_null(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

fn utf16_cstr_to_string(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end]).trim().to_string()
}

pub fn system_drive_letter() -> String {
    let raw = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
    normalize_drive_letter(&raw).unwrap_or_else(|_| "C:".into())
}

pub fn normalize_drive_letter(input: &str) -> Result<String, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() || trimmed.starts_with(r"\\") || trimmed.contains("..") {
        return Err(format!("Некорректный диск: {input}"));
    }
    let bytes = trimmed.as_bytes();
    let letter = match bytes.len() {
        1 if bytes[0].is_ascii_alphabetic() => bytes[0],
        2 if bytes[0].is_ascii_alphabetic() && bytes[1] == b':' => bytes[0],
        3 if bytes[0].is_ascii_alphabetic()
            && bytes[1] == b':'
            && (bytes[2] == b'\\' || bytes[2] == b'/') =>
        {
            bytes[0]
        }
        _ => return Err(format!("Некорректный диск: {input}")),
    };
    Ok(format!("{}:", (letter as char).to_ascii_uppercase()))
}

pub fn list_drives() -> Result<Vec<DriveInfo>, String> {
    let mask = unsafe { GetLogicalDrives() };
    let sys_drive = system_drive_letter();
    let mut drives = Vec::new();

    for bit in 0u32..26 {
        if (mask & (1u32 << bit)) == 0 {
            continue;
        }
        let letter = (b'A' + bit as u8) as char;
        let drive = format!("{letter}:");
        let root = format!("{drive}\\");
        let root_wide = to_wide_null(&root);

        let dtype = unsafe { GetDriveTypeW(PCWSTR(root_wide.as_ptr())) };
        let drive_type = match dtype {
            DRIVE_FIXED => "fixed",
            DRIVE_REMOVABLE => "removable",
            DRIVE_RAMDISK => "ramdisk",
            _ => continue,
        };

        let mut free_available = 0u64;
        let mut total = 0u64;
        let mut total_free = 0u64;
        let space_ok = unsafe {
            GetDiskFreeSpaceExW(
                PCWSTR(root_wide.as_ptr()),
                Some(&mut free_available),
                Some(&mut total),
                Some(&mut total_free),
            )
            .is_ok()
        };
        if !space_ok || total == 0 {
            continue;
        }

        let mut label_buf = [0u16; 261];
        let mut fs_buf = [0u16; 261];
        let info_ok = unsafe {
            GetVolumeInformationW(
                PCWSTR(root_wide.as_ptr()),
                Some(&mut label_buf),
                None,
                None,
                None,
                Some(&mut fs_buf),
            )
            .is_ok()
        };
        let (label, filesystem) = if info_ok {
            (utf16_cstr_to_string(&label_buf), utf16_cstr_to_string(&fs_buf))
        } else {
            (String::new(), String::new())
        };

        drives.push(DriveInfo {
            is_system: drive.eq_ignore_ascii_case(&sys_drive),
            drive,
            root,
            label,
            filesystem,
            drive_type: drive_type.to_string(),
            total_bytes: total,
            free_bytes: free_available,
            used_bytes: total.saturating_sub(free_available),
        });
    }

    let type_rank = |t: &str| match t {
        "fixed" => 0u8,
        "removable" => 1u8,
        _ => 2u8,
    };
    drives.sort_by(|a, b| {
        b.is_system
            .cmp(&a.is_system)
            .then_with(|| type_rank(&a.drive_type).cmp(&type_rank(&b.drive_type)))
            .then_with(|| a.drive.cmp(&b.drive))
    });

    Ok(drives)
}

pub fn resolve_drive(drive: Option<&str>) -> Result<DriveTarget, String> {
    let target_letter = match drive.map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => normalize_drive_letter(raw)?,
        None => system_drive_letter(),
    };
    let drives = list_drives()?;
    drives
        .iter()
        .find(|d| d.drive.eq_ignore_ascii_case(&target_letter))
        .map(DriveTarget::from)
        .ok_or_else(|| format!("Диск {target_letter} недоступен или не является локальным."))
}

pub fn resolve_fixed_drives() -> Result<Vec<DriveTarget>, String> {
    let drives = list_drives()?;
    let targets: Vec<DriveTarget> = drives
        .iter()
        .filter(|d| d.drive_type == "fixed")
        .map(DriveTarget::from)
        .collect();
    if targets.is_empty() {
        Err("Не найдено доступных локальных дисков.".into())
    } else {
        Ok(targets)
    }
}

pub fn drive_usage(drive: Option<&str>) -> Result<DriveInfo, String> {
    let target_letter = match drive.map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => normalize_drive_letter(raw)?,
        None => system_drive_letter(),
    };
    let drives = list_drives()?;
    drives
        .into_iter()
        .find(|d| d.drive.eq_ignore_ascii_case(&target_letter))
        .ok_or_else(|| format!("Не удалось получить сведения о диске {target_letter}."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_valid_drive_letters() {
        assert_eq!(normalize_drive_letter("c").unwrap(), "C:");
        assert_eq!(normalize_drive_letter("d:").unwrap(), "D:");
        assert_eq!(normalize_drive_letter(r"E:\").unwrap(), "E:");
        assert_eq!(normalize_drive_letter("f:/").unwrap(), "F:");
    }

    #[test]
    fn rejects_invalid_drive_inputs() {
        assert!(normalize_drive_letter("").is_err());
        assert!(normalize_drive_letter(r"\\server\share").is_err());
        assert!(normalize_drive_letter(r"C:\Windows").is_err());
        assert!(normalize_drive_letter("..").is_err());
    }
}
