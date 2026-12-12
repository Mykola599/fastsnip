// Оверлей выделения: затемнённый снимок экрана, островок режимов, мышь.

use std::cell::RefCell;
use std::sync::atomic::Ordering;

use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::config::{BORDER_COLOR, DIM_ALPHA};
use crate::geometry::{clip, contains, expand, merge, offset, same};
use crate::layer::{capture, Layer};
use crate::monitors::{monitors_screen, windows_screen};
use crate::ocr::ocr_region;
use crate::output::emit;
use crate::state::{LAST_MODE, OVERLAY_ACTIVE};
use crate::ui::draw_island;

// ---------- режимы и кнопки ----------
#[derive(Clone, Copy, PartialEq)]
pub enum Mode {
    Region = 0,
    Window = 1,
    Screen = 2,
    Text = 3,
}

impl Mode {
    fn from_u8(v: u8) -> Mode {
        match v {
            1 => Mode::Window,
            2 => Mode::Screen,
            3 => Mode::Text,
            _ => Mode::Region,
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Btn {
    Mode(Mode),
    Close,
}

pub struct Button {
    pub rc: RECT,
    pub kind: Btn,
    pub label: &'static str,
}

enum Act {
    Nothing,
    Drag,
    Pick(Option<RECT>),
    Button(Btn),
}

pub struct Overlay {
    pub w: i32,
    pub h: i32,
    pub orig: Layer, // чистый снимок экрана
    pub dim: Layer,  // затемнённая копия
    pub back: Layer, // буфер для отрисовки без мерцания
    pub hwnd: HWND,
    pub mode: Mode,
    pub start: (i32, i32),
    pub bounds: RECT, // монитор, в пределах которого идёт выделение
    pub sel: Option<RECT>,
    pub dragging: bool,
    pub monitors: Vec<RECT>, // в координатах оверлея
    pub windows: Vec<RECT>,  // окна сверху вниз, в координатах оверлея
    pub island: RECT,
    pub caption: RECT, // подпись под островком
    pub sep_x: i32,
    pub buttons: Vec<Button>,
    pub font: HFONT,
    pub scale: f32,
    pub hover_island: bool,
    pub hover_btn: Option<usize>,
}

impl Drop for Overlay {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteObject(self.font);
        }
    }
}

thread_local! {
    static OVERLAY: RefCell<Option<Overlay>> = RefCell::new(None);
}

fn with_ov<R>(f: impl FnOnce(&mut Overlay) -> R) -> Option<R> {
    OVERLAY.with(|o| {
        let mut g = o.try_borrow_mut().ok()?;
        let ov = g.as_mut()?;
        Some(f(ov))
    })
}

// ---------- запуск оверлея ----------
pub unsafe fn start_region() {
    if OVERLAY_ACTIVE.swap(true, Ordering::SeqCst) {
        return;
    }
    let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
    let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
    let (orig, w, h) = capture();

    // затемнённая копия
    let dim = Layer::new(w, h);
    let _ = BitBlt(dim.dc, 0, 0, w, h, orig.dc, 0, 0, SRCCOPY);
    let black = Layer::new(1, 1);
    let _ = PatBlt(black.dc, 0, 0, 1, 1, BLACKNESS);
    let bf = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: DIM_ALPHA,
        AlphaFormat: 0,
    };
    let _ = AlphaBlend(dim.dc, 0, 0, w, h, black.dc, 0, 0, 1, 1, bf);
    drop(black);

    let back = Layer::new(w, h);
    let _ = BitBlt(back.dc, 0, 0, w, h, dim.dc, 0, 0, SRCCOPY);

    // мониторы и окна (в координатах оверлея)
    let monitors: Vec<RECT> = monitors_screen()
        .into_iter()
        .map(|r| offset(r, -vx, -vy))
        .collect();
    let windows: Vec<RECT> = windows_screen()
        .into_iter()
        .map(|r| offset(r, -vx, -vy))
        .collect();

    // монитор под курсором — туда ставим островок
    let mut cur = POINT::default();
    let _ = GetCursorPos(&mut cur);
    let (cx, cy) = (cur.x - vx, cur.y - vy);
    let home = monitors
        .iter()
        .find(|r| contains(r, cx, cy))
        .copied()
        .unwrap_or(RECT { left: 0, top: 0, right: w, bottom: h });

    let hmon = MonitorFromPoint(cur, MONITOR_DEFAULTTONEAREST);
    let (mut dpi_x, mut dpi_y) = (96u32, 96u32);
    let _ = GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y);
    let scale = dpi_x as f32 / 96.0;
    let s = |v: f32| (v * scale) as i32;

    // раскладка островка: 4 квадратные кнопки режимов, разделитель, кнопка закрытия
    let bsz = s(44.0);
    let pad = s(6.0);
    let gap = s(4.0);
    let sepw = s(14.0);
    let total_w = pad * 2 + bsz * 5 + gap * 3 + sepw;
    let total_h = pad * 2 + bsz;
    let il = home.left + (home.right - home.left - total_w) / 2;
    let it = home.top + s(24.0);
    let island = RECT { left: il, top: it, right: il + total_w, bottom: it + total_h };

    let cw = s(110.0);
    let ch = s(28.0);
    let cl = il + (total_w - cw) / 2;
    let ct = island.bottom + s(8.0);
    let caption = RECT { left: cl, top: ct, right: cl + cw, bottom: ct + ch };

    let items: [(&'static str, Btn); 5] = [
        ("Область", Btn::Mode(Mode::Region)),
        ("Окно", Btn::Mode(Mode::Window)),
        ("Экран", Btn::Mode(Mode::Screen)),
        ("Текст", Btn::Mode(Mode::Text)),
        ("Закрыть", Btn::Close),
    ];
    let mut buttons = Vec::new();
    let mut sep_x = 0;
    let mut x = il + pad;
    for (i, (label, kind)) in items.into_iter().enumerate() {
        if i == 4 {
            x -= gap;
            sep_x = x + sepw / 2;
            x += sepw;
        }
        buttons.push(Button {
            rc: RECT { left: x, top: it + pad, right: x + bsz, bottom: it + pad + bsz },
            kind,
            label,
        });
        x += bsz + gap;
    }

    let font = CreateFontW(-s(16.0), 0, 0, 0, 600, 0, 0, 0, 1, 0, 0, 5, 0, w!("Segoe UI"));

    let hinst: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
    let hwnd = match CreateWindowExW(
        WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
        w!("FastSnipOverlay"),
        w!(""),
        WS_POPUP,
        vx,
        vy,
        w,
        h,
        None,
        None,
        hinst,
        None,
    ) {
        Ok(hw) => hw,
        Err(_) => {
            OVERLAY_ACTIVE.store(false, Ordering::SeqCst);
            return;
        }
    };

    OVERLAY.with(|o| {
        *o.borrow_mut() = Some(Overlay {
            w,
            h,
            orig,
            dim,
            back,
            hwnd,
            mode: Mode::from_u8(LAST_MODE.load(Ordering::SeqCst)),
            start: (0, 0),
            bounds: RECT { left: 0, top: 0, right: w, bottom: h },
            sel: None,
            dragging: false,
            monitors,
            windows,
            island,
            caption,
            sep_x,
            buttons,
            font,
            scale,
            hover_island: false,
            hover_btn: None,
        })
    });

    let _ = ShowWindow(hwnd, SW_SHOW);
    let _ = SetForegroundWindow(hwnd);
}

// закрыть оверлей; если есть выделение — снять его (картинка или OCR)
pub unsafe fn finish_overlay(sel: Option<RECT>, ocr: bool) {
    let ov = OVERLAY.with(|o| o.borrow_mut().take());
    OVERLAY_ACTIVE.store(false, Ordering::SeqCst);
    if let Some(ov) = ov {
        let _ = DestroyWindow(ov.hwnd); // сразу убираем затемнение
        if let Some(r) = sel {
            let (l, t, w, h) = (r.left, r.top, r.right - r.left, r.bottom - r.top);
            if ocr {
                ocr_region(&ov.orig, l, t, w, h);
            } else {
                emit(&ov.orig, l, t, w, h);
            }
        }
    }
}

// ---------- отрисовка ----------
fn xy(lp: LPARAM) -> (i32, i32) {
    (
        (lp.0 & 0xFFFF) as i16 as i32,
        ((lp.0 >> 16) & 0xFFFF) as i16 as i32,
    )
}

unsafe fn paint(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let hdc = BeginPaint(hwnd, &mut ps);
    let r = ps.rcPaint;
    let (rw, rh) = (r.right - r.left, r.bottom - r.top);
    if rw > 0 && rh > 0 {
        OVERLAY.with(|o| {
            let Ok(g) = o.try_borrow() else { return };
            let Some(ov) = g.as_ref() else { return };
            let back = ov.back.dc;
            let _ = BitBlt(back, r.left, r.top, rw, rh, ov.dim.dc, r.left, r.top, SRCCOPY);
            IntersectClipRect(back, r.left, r.top, r.right, r.bottom);
            if let Some(s) = ov.sel {
                let il = s.left.max(r.left);
                let it = s.top.max(r.top);
                let ir = s.right.min(r.right);
                let ib = s.bottom.min(r.bottom);
                if il < ir && it < ib {
                    let _ = BitBlt(back, il, it, ir - il, ib - it, ov.orig.dc, il, it, SRCCOPY);
                }
                let pen = CreatePen(PS_SOLID, 2, COLORREF(BORDER_COLOR));
                let old_pen = SelectObject(back, pen);
                let old_brush = SelectObject(back, GetStockObject(NULL_BRUSH));
                let _ = Rectangle(back, s.left, s.top, s.right, s.bottom);
                SelectObject(back, old_brush);
                SelectObject(back, old_pen);
                let _ = DeleteObject(pen);
            }
            draw_island(ov, back);
            SelectClipRgn(back, None);
            let _ = BitBlt(hdc, r.left, r.top, rw, rh, back, r.left, r.top, SRCCOPY);
        });
    }
    let _ = EndPaint(hwnd, &ps);
}

// ---------- оконная процедура оверлея ----------
pub unsafe extern "system" fn overlay_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            paint(hwnd);
            LRESULT(0)
        }
        WM_SETCURSOR => {
            let on_island = with_ov(|ov| ov.hover_island).unwrap_or(false);
            if on_island {
                if let Ok(c) = LoadCursorW(None, IDC_ARROW) {
                    SetCursor(c);
                }
                LRESULT(1)
            } else {
                DefWindowProcW(hwnd, msg, wp, lp)
            }
        }
        WM_LBUTTONDOWN => {
            let (x, y) = xy(lp);
            let act = with_ov(|ov| {
                if contains(&ov.island, x, y) {
                    for b in &ov.buttons {
                        if contains(&b.rc, x, y) {
                            return Act::Button(b.kind);
                        }
                    }
                    return Act::Nothing;
                }
                match ov.mode {
                    Mode::Region | Mode::Text => {
                        // выделение живёт только на том мониторе, где нажали
                        let b = ov
                            .monitors
                            .iter()
                            .find(|r| contains(r, x, y))
                            .copied()
                            .unwrap_or(RECT { left: 0, top: 0, right: ov.w, bottom: ov.h });
                        ov.bounds = b;
                        ov.start = (x.clamp(b.left, b.right), y.clamp(b.top, b.bottom));
                        ov.dragging = true;
                        ov.sel = None;
                        Act::Drag
                    }
                    Mode::Window => Act::Pick(
                        ov.windows
                            .iter()
                            .find(|r| contains(r, x, y))
                            .map(|r| clip(*r, ov.w, ov.h)),
                    ),
                    Mode::Screen => Act::Pick(ov.monitors.iter().find(|r| contains(r, x, y)).copied()),
                }
            })
            .unwrap_or(Act::Nothing);

            match act {
                Act::Drag => {
                    let _ = SetCapture(hwnd);
                }
                Act::Pick(Some(r)) => finish_overlay(Some(r), false),
                Act::Button(Btn::Close) => finish_overlay(None, false),
                Act::Button(Btn::Mode(m)) => {
                    LAST_MODE.store(m as u8, Ordering::SeqCst);
                    with_ov(|ov| {
                        ov.mode = m;
                        ov.sel = None;
                        ov.dragging = false;
                    });
                    let _ = InvalidateRect(hwnd, None, BOOL(0));
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let (x, y) = xy(lp);
            let mut cursor_changed = false;
            let mut ui_dirty: Option<RECT> = None;
            let dirty = with_ov(|ov| {
                let on_island = contains(&ov.island, x, y);
                if on_island != ov.hover_island {
                    ov.hover_island = on_island;
                    cursor_changed = true;
                }
                // какая кнопка островка под курсором
                let hb = if on_island {
                    ov.buttons.iter().position(|b| contains(&b.rc, x, y))
                } else {
                    None
                };
                if hb != ov.hover_btn {
                    ov.hover_btn = hb;
                    ui_dirty = Some(expand(merge(ov.island, ov.caption), 2));
                }

                let new: Option<RECT> = match ov.mode {
                    Mode::Region | Mode::Text => {
                        if !ov.dragging {
                            return None;
                        }
                        let b = ov.bounds;
                        let (sx, sy) = ov.start;
                        let x = x.clamp(b.left, b.right);
                        let y = y.clamp(b.top, b.bottom);
                        Some(RECT {
                            left: sx.min(x),
                            top: sy.min(y),
                            right: sx.max(x),
                            bottom: sy.max(y),
                        })
                    }
                    Mode::Window => {
                        if on_island {
                            return None;
                        }
                        ov.windows
                            .iter()
                            .find(|r| contains(r, x, y))
                            .map(|r| clip(*r, ov.w, ov.h))
                    }
                    Mode::Screen => {
                        if on_island {
                            return None;
                        }
                        ov.monitors.iter().find(|r| contains(r, x, y)).copied()
                    }
                };
                let old = ov.sel;
                ov.sel = new;
                match (old, new) {
                    (None, None) => None,
                    (Some(a), Some(b)) if same(a, b) => None,
                    (Some(a), None) | (None, Some(a)) => Some(expand(a, 4)),
                    (Some(a), Some(b)) => Some(expand(merge(a, b), 4)),
                }
            })
            .flatten();
            if let Some(r) = dirty {
                let _ = InvalidateRect(hwnd, Some(&r), BOOL(0));
            }
            if let Some(r) = ui_dirty {
                let _ = InvalidateRect(hwnd, Some(&r), BOOL(0));
            }
            if cursor_changed {
                let _ = SendMessageW(hwnd, WM_SETCURSOR, WPARAM(hwnd.0 as _), LPARAM(1));
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let _ = ReleaseCapture();
            let state = with_ov(|ov| {
                let was = ov.dragging;
                ov.dragging = false;
                (was, ov.sel, ov.mode)
            });
            if let Some((true, sel, mode)) = state {
                match sel {
                    Some(r) if r.right - r.left >= 3 && r.bottom - r.top >= 3 => {
                        finish_overlay(Some(r), mode == Mode::Text)
                    }
                    _ => {
                        // случайный клик — просто сбрасываем рамку, оверлей остаётся
                        with_ov(|ov| ov.sel = None);
                        let _ = InvalidateRect(hwnd, None, BOOL(0));
                    }
                }
            }
            LRESULT(0)
        }
        WM_RBUTTONDOWN => {
            let _ = ReleaseCapture();
            finish_overlay(None, false);
            LRESULT(0)
        }
        WM_KEYDOWN if wp.0 as u32 == VK_ESCAPE.0 as u32 => {
            finish_overlay(None, false);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}
