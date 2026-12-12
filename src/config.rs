// Настройки, которые можно менять руками. После правки: cargo build --release

pub const SAVE_PNG: bool = true; // сохранять ещё и файл PNG в Изображения\Screenshots
pub const DIM_ALPHA: u8 = 110; // затемнение вокруг выделения (0..255)
pub const BORDER_COLOR: u32 = 0x00FF_A34C; // BGR: голубая рамка и цвет активной кнопки
