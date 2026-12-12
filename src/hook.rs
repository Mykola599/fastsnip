// Глобальный перехват клавиш: PrtScr, Ctrl+PrtScr, Win+Shift+S и Esc во время выделения.

use std::sync::atomic::Ordering;

use windows::Win32::Foundation::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::state::*;

unsafe fn key_down(vk: VIRTUAL_KEY) -> bool {
    (GetAsyncKeyState(vk.0 as i32) as u16 & 0x8000) != 0
}

pub unsafe extern "system" fn kb_hook(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let k = &*(lp.0 as *const KBDLLHOOKSTRUCT);
        if k.flags.0 & LLKHF_INJECTED.0 == 0 {
            let m = wp.0 as u32;
            let down = m == WM_KEYDOWN || m == WM_SYSKEYDOWN;
            let up = m == WM_KEYUP || m == WM_SYSKEYUP;
            let vk = k.vkCode;
            let main = MAIN.with(|c| c.get());

            // Esc во время выделения
            if OVERLAY_ACTIVE.load(Ordering::SeqCst) && vk == VK_ESCAPE.0 as u32 {
                if down {
                    let _ = PostMessageW(main, WM_CANCEL, WPARAM(0), LPARAM(0));
                }
                return LRESULT(1);
            }

            // PrtScr
            if vk == VK_SNAPSHOT.0 as u32 {
                if down {
                    let msg = if key_down(VK_CONTROL) { WM_FULL } else { WM_REGION };
                    let _ = PostMessageW(main, msg, WPARAM(0), LPARAM(0));
                }
                return LRESULT(1);
            }

            // Win+Shift+S
            if vk == 'S' as u32 {
                if down && key_down(VK_SHIFT) && (key_down(VK_LWIN) || key_down(VK_RWIN)) {
                    S_SWALLOWED.store(true, Ordering::SeqCst);
                    let _ = PostMessageW(main, WM_REGION, WPARAM(0), LPARAM(0));
                    return LRESULT(1);
                }
                if up && S_SWALLOWED.swap(false, Ordering::SeqCst) {
                    return LRESULT(1);
                }
                if down && S_SWALLOWED.load(Ordering::SeqCst) {
                    return LRESULT(1); // автоповтор
                }
            }
        }
    }
    CallNextHookEx(None, code, wp, lp)
}
