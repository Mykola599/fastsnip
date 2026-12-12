// Отрисовка островка: квадратные кнопки с иконками, подсветка, подпись под ним.

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;

use crate::config::BORDER_COLOR;
use crate::overlay::{Btn, Mode, Overlay};

const BG: u32 = 0x0030_2A2A; // фон островка (BGR)
const HOVER: u32 = 0x0055_4E4E; // кнопка под курсором
const WHITE: u32 = 0x00FF_FFFF;
const DARK: u32 = 0x0020_1810; // иконка на активной (голубой) кнопке
const GRAY: u32 = 0x0090_9090; // разделитель

fn sc(ov: &Overlay, v: f32) -> i32 {
    (v * ov.scale) as i32
}

// закрашенный прямоугольник с небольшим скруглением (radius = 0 — острые углы)
unsafe fn fill_rect(dc: HDC, r: RECT, color: u32, radius: i32) {
    let br = CreateSolidBrush(COLORREF(color));
    let old_brush = SelectObject(dc, br);
    let old_pen = SelectObject(dc, GetStockObject(NULL_PEN));
    let _ = RoundRect(dc, r.left, r.top, r.right, r.bottom, radius, radius);
    SelectObject(dc, old_pen);
    SelectObject(dc, old_brush);
    let _ = DeleteObject(br);
}

unsafe fn line(dc: HDC, x1: i32, y1: i32, x2: i32, y2: i32) {
    let _ = MoveToEx(dc, x1, y1, None);
    let _ = LineTo(dc, x2, y2);
}

unsafe fn draw_icon(dc: HDC, kind: Btn, rc: RECT, color: u32, ov: &Overlay) {
    let cx = (rc.left + rc.right) / 2;
    let cy = (rc.top + rc.bottom) / 2;
    let h = sc(ov, 10.0);
    let (l, r, t, b) = (cx - h, cx + h, cy - h, cy + h);

    // «Aa» рисуем шрифтом, остальное — линиями
    if let Btn::Mode(Mode::Text) = kind {
        SetTextColor(dc, COLORREF(color));
        let mut txt: Vec<u16> = "Aa".encode_utf16().collect();
        let mut rr = rc;
        DrawTextW(dc, &mut txt, &mut rr, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        return;
    }

    let pen = CreatePen(PS_SOLID, sc(ov, 2.0).max(1), COLORREF(color));
    let old_pen = SelectObject(dc, pen);
    let old_brush = SelectObject(dc, GetStockObject(NULL_BRUSH));

    match kind {
        // уголки выделения
        Btn::Mode(Mode::Region) => {
            let k = sc(ov, 7.0);
            let _ = MoveToEx(dc, l, t + k, None);
            let _ = LineTo(dc, l, t);
            let _ = LineTo(dc, l + k, t);
            let _ = MoveToEx(dc, r - k, t, None);
            let _ = LineTo(dc, r, t);
            let _ = LineTo(dc, r, t + k);
            let _ = MoveToEx(dc, l, b - k, None);
            let _ = LineTo(dc, l, b);
            let _ = LineTo(dc, l + k, b);
            let _ = MoveToEx(dc, r - k, b, None);
            let _ = LineTo(dc, r, b);
            let _ = LineTo(dc, r, b - k);
        }
        // окно с полосой заголовка
        Btn::Mode(Mode::Window) => {
            let top = t + sc(ov, 2.0);
            let _ = Rectangle(dc, l, top, r, b - sc(ov, 2.0));
            line(dc, l, top + sc(ov, 5.0), r, top + sc(ov, 5.0));
        }
        // монитор на подставке
        Btn::Mode(Mode::Screen) => {
            let _ = Rectangle(dc, l, t, r, b - sc(ov, 5.0));
            line(dc, cx, b - sc(ov, 5.0), cx, b - sc(ov, 1.0));
            line(dc, cx - sc(ov, 5.0), b - sc(ov, 1.0), cx + sc(ov, 5.0), b - sc(ov, 1.0));
        }
        // крестик
        Btn::Close => {
            let d = sc(ov, 2.0);
            line(dc, l + d, t + d, r - d, b - d);
            line(dc, r - d, t + d, l + d, b - d);
        }
        Btn::Mode(Mode::Text) => {}
    }

    SelectObject(dc, old_brush);
    SelectObject(dc, old_pen);
    let _ = DeleteObject(pen);
}

pub unsafe fn draw_island(ov: &Overlay, dc: HDC) {
    // фон островка — почти квадратный, скругление маленькое
    fill_rect(dc, ov.island, BG, sc(ov, 10.0));

    SetBkMode(dc, TRANSPARENT);
    let old_font = SelectObject(dc, ov.font);

    // кнопки
    for (i, b) in ov.buttons.iter().enumerate() {
        let active = b.kind == Btn::Mode(ov.mode);
        let hover = ov.hover_btn == Some(i);
        if active {
            fill_rect(dc, b.rc, BORDER_COLOR, sc(ov, 4.0));
        } else if hover {
            fill_rect(dc, b.rc, HOVER, sc(ov, 4.0));
        }
        draw_icon(dc, b.kind, b.rc, if active { DARK } else { WHITE }, ov);
    }

    // разделитель перед кнопкой закрытия
    let pen = CreatePen(PS_SOLID, 1, COLORREF(GRAY));
    let old_pen = SelectObject(dc, pen);
    line(
        dc,
        ov.sep_x,
        ov.island.top + sc(ov, 12.0),
        ov.sep_x,
        ov.island.bottom - sc(ov, 12.0),
    );
    SelectObject(dc, old_pen);
    let _ = DeleteObject(pen);

    // подпись под островком: кнопка под курсором или текущий режим
    let label = match ov.hover_btn {
        Some(i) => ov.buttons[i].label,
        None => ov
            .buttons
            .iter()
            .find(|b| b.kind == Btn::Mode(ov.mode))
            .map(|b| b.label)
            .unwrap_or(""),
    };
    fill_rect(dc, ov.caption, BG, sc(ov, 6.0));
    SetTextColor(dc, COLORREF(WHITE));
    let mut txt: Vec<u16> = label.encode_utf16().collect();
    let mut rc = ov.caption;
    DrawTextW(dc, &mut txt, &mut rc, DT_CENTER | DT_VCENTER | DT_SINGLELINE);

    SelectObject(dc, old_font);
}
