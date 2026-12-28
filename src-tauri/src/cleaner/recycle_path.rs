use super::recycle::ComGuard;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use windows::core::PCWSTR;
use windows::Win32::UI::Shell::{
    SHFileOperationW, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_WANTNUKEWARNING, FO_DELETE,
    SHFILEOPSTRUCTW,
};

pub fn send_to_recycle_bin(path: &Path) -> Result<(), String> {
    let _com = ComGuard::init();
    let mut from: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .chain(Some(0))
        .collect();
    let mut op = SHFILEOPSTRUCTW {
        wFunc: FO_DELETE,
        pFrom: PCWSTR(from.as_mut_ptr()),
        fFlags: (FOF_ALLOWUNDO.0 | FOF_NOCONFIRMATION.0 | FOF_WANTNUKEWARNING.0) as u16,
        ..Default::default()
    };

    let result = unsafe { SHFileOperationW(&mut op) };
    if result != 0 || op.fAnyOperationsAborted.as_bool() {
        return Err("Не удалось переместить объект в корзину.".into());
    }
    Ok(())
}
