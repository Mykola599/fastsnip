// Bitmap + DC с автоочисткой и захват всего виртуального экрана.

use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
};

pub struct Layer {
    pub dc: HDC,
    pub bmp: HBITMAP,
    pub old: HGDIOBJ,
}

impl Layer {
    pub unsafe fn new(w: i32, h: i32) -> Layer {
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(screen);
        let bmp = CreateCompatibleBitmap(screen, w, h);
        let old = SelectObject(dc, bmp);
        ReleaseDC(None, screen);
        Layer { dc, bmp, old }
    }
}

impl Drop for Layer {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bmp);
            let _ = DeleteDC(self.dc);
        }
    }
}

// снимок всех мониторов сразу; возвращает (слой, ширина, высота)
pub unsafe fn capture() -> (Layer, i32, i32) {
    let x = GetSystemMetrics(SM_XVIRTUALSCREEN);
    let y = GetSystemMetrics(SM_YVIRTUALSCREEN);
    let w = GetSystemMetrics(SM_CXVIRTUALSCREEN);
    let h = GetSystemMetrics(SM_CYVIRTUALSCREEN);
    let layer = Layer::new(w, h);
    let screen = GetDC(None);
    let _ = BitBlt(layer.dc, 0, 0, w, h, screen, x, y, SRCCOPY | CAPTUREBLT);
    ReleaseDC(None, screen);
    (layer, w, h)
}
