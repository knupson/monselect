use eframe::egui::IconData;
use tray_icon::Icon;

pub const ICON_WIDTH: u32 = 16;
pub const ICON_HEIGHT: u32 = 16;

/// Genera los píxeles RGBA 16x16 del ícono de monitor de MonSelect.
pub fn rgba_16x16() -> Vec<u8> {
    let mut rgba = vec![0u8; (ICON_WIDTH * ICON_HEIGHT * 4) as usize];

    let body = [14u8, 17, 22, 255]; // #0E1116 Ink
    let frame = [214u8, 220, 228, 255]; // #D6DCE4 Text
    let screen = [232u8, 163, 61, 255]; // #E8A33D Accent

    let mut set_px = |x: u32, y: u32, color: [u8; 4]| {
        if x < ICON_WIDTH && y < ICON_HEIGHT {
            let idx = ((y * ICON_WIDTH + x) * 4) as usize;
            rgba[idx..idx + 4].copy_from_slice(&color);
        }
    };

    // Marco y cuerpo del monitor: Rectangle(1, 1, 14, 10) -> x en 1..=14, y en 1..=10
    for y in 1..=10 {
        for x in 1..=14 {
            if x == 1 || x == 14 || y == 1 || y == 10 {
                set_px(x, y, frame);
            } else {
                set_px(x, y, body);
            }
        }
    }

    // Pantalla interior en color de acento: FillRectangle(3, 3, 10, 6) -> x en 3..13, y en 3..9
    for y in 3..9 {
        for x in 3..13 {
            set_px(x, y, screen);
        }
    }

    // Pie del monitor: línea vertical (8, 11)..=(8, 13) y base (5, 14)..=(11, 14)
    for y in 11..=13 {
        set_px(8, y, frame);
    }
    for x in 5..=11 {
        set_px(x, 14, frame);
    }

    rgba
}

pub fn create() -> Icon {
    Icon::from_rgba(rgba_16x16(), ICON_WIDTH, ICON_HEIGHT)
        .expect("el icono 16x16 de bandeja siempre es válido")
}

pub fn create_egui_icon() -> IconData {
    IconData {
        rgba: rgba_16x16(),
        width: ICON_WIDTH,
        height: ICON_HEIGHT,
    }
}
