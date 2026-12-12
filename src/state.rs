// Общее состояние, которое нужно сразу нескольким модулям.

use std::cell::Cell;
use std::sync::atomic::{AtomicBool, AtomicU8};

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::WM_APP;

// внутренние сообщения главного окна
pub const WM_REGION: u32 = WM_APP + 1;
pub const WM_FULL: u32 = WM_APP + 2;
pub const WM_TRAY: u32 = WM_APP + 3;
pub const WM_CANCEL: u32 = WM_APP + 4;

pub static OVERLAY_ACTIVE: AtomicBool = AtomicBool::new(false);
pub static S_SWALLOWED: AtomicBool = AtomicBool::new(false);
pub static LAST_MODE: AtomicU8 = AtomicU8::new(0);

thread_local! {
    pub static MAIN: Cell<HWND> = Cell::new(HWND::default());
}
