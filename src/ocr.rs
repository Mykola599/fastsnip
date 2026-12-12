// Копирование текста с экрана через встроенное в Windows распознавание (OCR).

use std::ffi::c_void;
use std::mem::size_of;

use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

use crate::clipboard;
use crate::layer::Layer;

// BGRA сверху вниз — формат, который ждёт Windows OCR
unsafe fn grab_bgra(src: &Layer, l: i32, t: i32, w: i32, h: i32) -> Vec<u8> {
    let crop = Layer::new(w, h);
    let _ = BitBlt(crop.dc, 0, 0, w, h, src.dc, l, t, SRCCOPY);
    SelectObject(crop.dc, crop.old);
    let mut buf = vec![0u8; (w * h * 4) as usize];
    let mut bi = BITMAPINFO::default();
    bi.bmiHeader = BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: w,
        biHeight: -h, // отрицательная = сверху вниз
        biPlanes: 1,
        biBitCount: 32,
        biCompression: 0,
        ..Default::default()
    };
    let screen = GetDC(None);
    GetDIBits(
        screen,
        crop.bmp,
        0,
        h as u32,
        Some(buf.as_mut_ptr() as *mut c_void),
        &mut bi,
        DIB_RGB_COLORS,
    );
    ReleaseDC(None, screen);
    for px in buf.chunks_exact_mut(4) {
        px[3] = 255;
    }
    buf
}

// захват делаем сразу, а само распознавание — в отдельном потоке
pub unsafe fn ocr_region(src: &Layer, l: i32, t: i32, w: i32, h: i32) {
    if w < 4 || h < 4 {
        return;
    }
    let buf = grab_bgra(src, l, t, w, h);
    std::thread::spawn(move || ocr_and_copy(buf, w, h));
}

fn ocr_and_copy(buf: Vec<u8>, w: i32, h: i32) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let text = (|| -> Option<String> {
        let writer = DataWriter::new().ok()?;
        writer.WriteBytes(&buf).ok()?;
        let ibuf = writer.DetachBuffer().ok()?;
        let bmp = SoftwareBitmap::CreateCopyFromBuffer(&ibuf, BitmapPixelFormat::Bgra8, w, h).ok()?;
        let engine = OcrEngine::TryCreateFromUserProfileLanguages().ok()?;
        let res = engine.RecognizeAsync(&bmp).ok()?.get().ok()?;
        Some(res.Text().ok()?.to_string())
    })();

    if let Some(t) = text {
        let t = t.trim().replace("\r\n", "\n").replace('\n', "\r\n");
        if !t.is_empty() {
            unsafe { clipboard::set_text(&t) };
        }
    }
}
