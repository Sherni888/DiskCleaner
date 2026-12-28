use super::walk::OpStats;
use std::os::windows::ffi::OsStrExt;
use windows::core::PCWSTR;
use windows::Win32::System::Com::{
    CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
};
use windows::Win32::UI::Shell::{
    SHEmptyRecycleBinW, SHQueryRecycleBinW, SHQUERYRBINFO, SHERB_NOCONFIRMATION,
    SHERB_NOPROGRESSUI, SHERB_NOSOUND,
};

pub(crate) struct ComGuard(bool);

impl ComGuard {
    pub(crate) fn init() -> Self {
        let hr = unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE)
        };
        Self(hr.is_ok())
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.0 {
            unsafe {
                CoUninitialize();
            }
        }
    }
}

fn wide_root(drive_root: &str) -> Vec<u16> {
    std::ffi::OsStr::new(drive_root)
        .encode_wide()
        .chain(Some(0))
        .collect()
}

pub fn scan_recycle_bin_for(drive_root: &str) -> Result<OpStats, String> {
    let _com = ComGuard::init();
    let root = wide_root(drive_root);
    let mut info = SHQUERYRBINFO {
        cbSize: std::mem::size_of::<SHQUERYRBINFO>() as u32,
        i64Size: 0,
        i64NumItems: 0,
    };

    unsafe {
        SHQueryRecycleBinW(PCWSTR(root.as_ptr()), &mut info)
            .map_err(|e| format!("Не удалось прочитать корзину {drive_root}: {e}"))?;
    }

    Ok(OpStats {
        bytes: info.i64Size.max(0) as u64,
        files: info.i64NumItems.max(0) as u64,
        ..OpStats::default()
    })
}

pub fn empty_recycle_bin_for(drive_root: &str) -> Result<OpStats, String> {
    let _com = ComGuard::init();
    let before = scan_recycle_bin_for(drive_root)?;
    if before.files == 0 && before.bytes == 0 {
        return Ok(before);
    }

    let root = wide_root(drive_root);
    let flags = SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND;

    unsafe {
        SHEmptyRecycleBinW(None, PCWSTR(root.as_ptr()), flags)
            .map_err(|e| format!("Не удалось очистить корзину {drive_root}: {e}"))?;
    }

    Ok(before)
}
