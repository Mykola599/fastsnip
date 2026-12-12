// Запись картинки и текста в буфер обмена.

use std::mem::size_of;

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::BITMAPINFOHEADER;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;

use crate::state::MAIN;

// картинка в формате CF_DIB: заголовок + пиксели (24 бита, снизу вверх)
pub unsafe fn set_image(hdr: &BITMAPINFOHEADER, pixels: &[u8]) {
    let hdr_size = size_of::<BITMAPINFOHEADER>();
    if let Ok(hmem) = GlobalAlloc(GMEM_MOVEABLE, hdr_size + pixels.len()) {
        let p = GlobalLock(hmem) as *mut u8;
        if p.is_null() {
            let _ = GlobalFree(hmem);
            return;
        }
        std::ptr::copy_nonoverlapping(hdr as *const BITMAPINFOHEADER as *const u8, p, hdr_size);
        std::ptr::copy_nonoverlapping(pixels.as_ptr(), p.add(hdr_size), pixels.len());
        let _ = GlobalUnlock(hmem);
        let owner = MAIN.with(|m| m.get());
        if OpenClipboard(owner).is_ok() {
            let _ = EmptyClipboard();
            // 8 = CF_DIB
            if SetClipboardData(8, HANDLE(hmem.0 as _)).is_err() {
                let _ = GlobalFree(hmem);
            }
            let _ = CloseClipboard();
        } else {
            let _ = GlobalFree(hmem);
        }
    }
}

pub unsafe fn set_text(s: &str) {
    let wide: Vec<u16> = s.encode_utf16().chain(std::iter::once(0)).collect();
    if let Ok(hmem) = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2) {
        let p = GlobalLock(hmem) as *mut u16;
        if p.is_null() {
            let _ = GlobalFree(hmem);
            return;
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr(), p, wide.len());
        let _ = GlobalUnlock(hmem);
        if OpenClipboard(None).is_ok() {
            let _ = EmptyClipboard();
            // 13 = CF_UNICODETEXT
            if SetClipboardData(13, HANDLE(hmem.0 as _)).is_err() {
                let _ = GlobalFree(hmem);
            }
            let _ = CloseClipboard();
        } else {
            let _ = GlobalFree(hmem);
        }
    }
}
