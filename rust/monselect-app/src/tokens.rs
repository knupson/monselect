use eframe::egui::Color32;

pub const INK_HEX: &str = "#0E1116";
pub const PANEL_HEX: &str = "#161B22";
pub const LINE_HEX: &str = "#2A313B";
pub const TEXT_HEX: &str = "#D6DCE4";
pub const MUTED_HEX: &str = "#7C8899";
pub const ACCENT_HEX: &str = "#E8A33D";
pub const MATCH_HEX: &str = "#5FBF8F";
pub const ALARM_HEX: &str = "#D2635A";

pub const INK: Color32 = Color32::from_rgb(0x0E, 0x11, 0x16);
pub const PANEL: Color32 = Color32::from_rgb(0x16, 0x1B, 0x22);
pub const LINE: Color32 = Color32::from_rgb(0x2A, 0x31, 0x3B);
pub const TEXT: Color32 = Color32::from_rgb(0xD6, 0xDC, 0xE4);
pub const MUTED: Color32 = Color32::from_rgb(0x7C, 0x88, 0x99);
pub const ACCENT: Color32 = Color32::from_rgb(0xE8, 0xA3, 0x3D);
pub const MATCH: Color32 = Color32::from_rgb(0x5F, 0xBF, 0x8F);
pub const ALARM: Color32 = Color32::from_rgb(0xD2, 0x63, 0x5A);
pub const ERROR_BG: Color32 = Color32::from_rgb(0x24, 0x14, 0x16);

/// Relleno tenue del acento (`#33E8A33D`) para el interior de una ventana con regla y selección activa.
pub const ACCENT_FILL: Color32 = Color32::from_rgba_unmultiplied(0xE8, 0xA3, 0x3D, 0x33);

/// Hover tenue (`#14E8A33D`) para filas de grillas.
pub const ROW_HOVER: Color32 = Color32::from_rgba_unmultiplied(0xE8, 0xA3, 0x3D, 0x14);

pub const UI_FONT: &str = "Segoe UI Variable, Segoe UI";
pub const MONO_FONT: &str = "Cascadia Mono, Consolas";
