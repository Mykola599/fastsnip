// Вырезание области, буфер обмена, PNG-файл, Ctrl+PrtScr (весь монитор).

use std::ffi::c_void;
use std::fs::File;
use std::io::BufWriter;
use std::mem::size_of;
use std::path::PathBuf;

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::clipboard;
use crate::config::SAVE_PNG;
use crate::geometry::contains;
use crate::layer::{capture, Layer};
use crate::monitors::monitors_screen;

// вырезать (l,t,w,h) из слоя -> буфер обмена (+ PNG в отдельном потоке)
pub unsafe fn emit(src: &Layer, l: i32, t: i32, w: i32, h: i32) {
    if w < 1 || h < 1 {
        return;
    }
    let crop = Layer::new(w, h);
    let _ = BitBlt(crop.dc, 0, 0, w, h, src.dc, l, t, SRCCOPY);
    // GetDIBits требует, чтобы bitmap не был выбран в DC
    SelectObject(crop.dc, crop.old);

    let stride = ((w * 3 + 3) / 4 * 4) as usize;
    let mut pixels = vec![0u8; stride * h as usize];
    let mut bi = BITMAPINFO::default();
    bi.bmiHeader = BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: w,
        biHeight: h, // положительная высота = снизу вверх (как ждёт CF_DIB)
        biPlanes: 1,
        biBitCount: 24,
        biCompression: 0, // BI_RGB
        biSizeImage: pixels.len() as u32,
        ..Default::default()
    };
    let screen = GetDC(None);
    GetDIBits(
        screen,
        crop.bmp,
        0,
        h as u32,
        Some(pixels.as_mut_ptr() as *mut c_void),
        &mut bi,
        DIB_RGB_COLORS,
    );
    ReleaseDC(None, screen);
    drop(crop);

    clipboard::set_image(&bi.bmiHeader, &pixels);

    if SAVE_PNG {
        let (uw, uh) = (w as u32, h as u32);
        std::thread::spawn(move || save_png(pixels, uw, uh, stride));
    }
}

fn save_png(px: Vec<u8>, w: u32, h: u32, stride: usize) {
    let Some(base) = std::env::var_os("USERPROFILE") else {
        return;
    };
    let dir = PathBuf::from(base).join("Pictures").join("Screenshots");
    let _ = std::fs::create_dir_all(&dir);
    let t = unsafe { GetLocalTime() };
    let name = format!(
        "snip_{:04}{:02}{:02}_{:02}{:02}{:02}.png",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
    );
    let Ok(file) = File::create(dir.join(name)) else {
        return;
    };
    let mut enc = png::Encoder::new(BufWriter::new(file), w, h);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    enc.set_compression(png::Compression::Fast);
    let Ok(mut writer) = enc.write_header() else {
        return;
    };
    // BGR снизу вверх -> RGB сверху вниз
    let mut rgb = Vec::with_capacity((w * h * 3) as usize);
    for row in (0..h as usize).rev() {
        let line = &px[row * stride..row * stride + w as usize * 3];
        for p in line.chunks_exact(3) {
            rgb.extend_from_slice(&[p[2], p[1], p[0]]);
        }
    }
    let _ = writer.write_image_data(&rgb);
}

// Ctrl+PrtScr: монитор под курсором целиком
pub unsafe fn full_screen() {
    let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
    let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
    let (layer, w, h) = capture();
    let mut cur = POINT::default();
    let _ = GetCursorPos(&mut cur);
    let mons = monitors_screen();
    match mons.iter().find(|r| contains(r, cur.x, cur.y)) {
        Some(m) => emit(&layer, m.left - vx, m.top - vy, m.right - m.left, m.bottom - m.top),
        None => emit(&layer, 0, 0, w, h),
    }
}
