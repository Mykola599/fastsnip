// FastSnip v3 — мгновенный скриншотер для Windows 11.
//
//  PrtScr / Win+Shift+S  -> оверлей с островком режимов:
//        Область · Окно · Экран · Текст (OCR) · Закрыть
//  Ctrl+PrtScr           -> весь монитор под курсором сразу
//  Esc / ПКМ             -> отмена
//
// main.rs только подключает модули и запускает программу.

#![windows_subsystem = "windows"] // без консольного окна

mod clipboard;
mod config;
mod geometry;
mod hook;
mod layer;
mod monitors;
mod ocr;
mod output;
mod overlay;
mod state;
mod tray;
mod ui;

use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::state::*;

// скрытое главное окно: принимает сообщения от хука и из трея
unsafe extern "system" fn main_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_REGION => {
            overlay::start_region();
            LRESULT(0)
        }
        WM_FULL => {
            output::full_screen();
            LRESULT(0)
        }
        WM_CANCEL => {
            overlay::finish_overlay(None, false);
            LRESULT(0)
        }
        WM_TRAY => {
            if (lp.0 as u32 & 0xFFFF) == WM_RBUTTONUP {
                tray::show_menu(hwnd);
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

fn main() {
    unsafe { run() }
}

unsafe fn run() {
    // один экземпляр
    let _mutex = CreateMutexW(None, true, w!("Local\\FastSnipRsMutex"));
    if GetLastError() == ERROR_ALREADY_EXISTS {
        return;
    }

    // координаты в реальных пикселях на мониторах с масштабом 125/150%
    let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);

    let hinst: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();

    let main_class = WNDCLASSW {
        lpfnWndProc: Some(main_proc),
        hInstance: hinst,
        lpszClassName: w!("FastSnipMain"),
        ..Default::default()
    };
    RegisterClassW(&main_class);

    let overlay_class = WNDCLASSW {
        lpfnWndProc: Some(overlay::overlay_proc),
        hInstance: hinst,
        hCursor: LoadCursorW(None, IDC_CROSS).unwrap_or_default(),
        lpszClassName: w!("FastSnipOverlay"),
        ..Default::default()
    };
    RegisterClassW(&overlay_class);

    let hwnd = match CreateWindowExW(
        WINDOW_EX_STYLE(0),
        w!("FastSnipMain"),
        w!("FastSnip"),
        WINDOW_STYLE(0),
        0,
        0,
        0,
        0,
        None,
        None,
        hinst,
        None,
    ) {
        Ok(h) => h,
        Err(_) => return,
    };
    MAIN.with(|m| m.set(hwnd));

    tray::add_icon(hwnd);

    // перехват клавиш
    let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook::kb_hook), hinst, 0);

    let mut msg = MSG::default();
    while GetMessageW(&mut msg, None, 0, 0).as_bool() {
        let _ = TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }

    if let Ok(h) = hook {
        let _ = UnhookWindowsHookEx(h);
    }
}
