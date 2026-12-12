// Список мониторов и видимых окон (в координатах виртуального экрана).

use std::ffi::c_void;
use std::mem::size_of;

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{
    DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS,
};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::*;

unsafe extern "system" fn mon_cb(_m: HMONITOR, _dc: HDC, r: *mut RECT, lp: LPARAM) -> BOOL {
    let v = &mut *(lp.0 as *mut Vec<RECT>);
    v.push(*r);
    BOOL(1)
}

pub unsafe fn monitors_screen() -> Vec<RECT> {
    let mut v: Vec<RECT> = Vec::new();
    let _ = EnumDisplayMonitors(None, None, Some(mon_cb), LPARAM(&mut v as *mut Vec<RECT> as isize));
    v
}

unsafe extern "system" fn win_cb(hwnd: HWND, lp: LPARAM) -> BOOL {
    let v = &mut *(lp.0 as *mut Vec<RECT>);
    if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
        return BOOL(1);
    }
    let mut cloaked = 0u32;
    let _ = DwmGetWindowAttribute(
        hwnd,
        DWMWA_CLOAKED,
        &mut cloaked as *mut u32 as *mut c_void,
        size_of::<u32>() as u32,
    );
    if cloaked != 0 {
        return BOOL(1);
    }
    let mut r = RECT::default();
    if DwmGetWindowAttribute(
        hwnd,
        DWMWA_EXTENDED_FRAME_BOUNDS,
        &mut r as *mut RECT as *mut c_void,
        size_of::<RECT>() as u32,
    )
    .is_err()
    {
        return BOOL(1);
    }
    if r.right - r.left < 40 || r.bottom - r.top < 40 {
        return BOOL(1);
    }
    v.push(r);
    BOOL(1)
}

// окна сверху вниз (по z-порядку)
pub unsafe fn windows_screen() -> Vec<RECT> {
    let mut v: Vec<RECT> = Vec::new();
    let _ = EnumWindows(Some(win_cb), LPARAM(&mut v as *mut Vec<RECT> as isize));
    v
}
