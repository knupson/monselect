use std::fmt;
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}
impl Rect {
    pub const fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }
    pub fn width(self) -> i32 {
        self.right.wrapping_sub(self.left)
    }
    pub fn height(self) -> i32 {
        self.bottom.wrapping_sub(self.top)
    }
    pub fn is_empty(self) -> bool {
        self.width() <= 0 || self.height() <= 0
    }
    pub fn translate(self, x: i32, y: i32) -> Self {
        Self::new(
            self.left.wrapping_add(x),
            self.top.wrapping_add(y),
            self.right.wrapping_add(x),
            self.bottom.wrapping_add(y),
        )
    }
    pub fn expand(self, n: i32) -> Self {
        Self::new(
            self.left.wrapping_sub(n),
            self.top.wrapping_sub(n),
            self.right.wrapping_add(n),
            self.bottom.wrapping_add(n),
        )
    }
    pub fn contains_centre(self, r: Self) -> bool {
        let x = r.left.wrapping_add(r.width() / 2);
        let y = r.top.wrapping_add(r.height() / 2);
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }
}
impl fmt::Display for Rect {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "({},{})-({},{}) {}x{}",
            self.left,
            self.top,
            self.right,
            self.bottom,
            self.width(),
            self.height()
        )
    }
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}
pub mod style {
    pub const POPUP: u32 = 0x80000000;
    pub const CHILD: u32 = 0x40000000;
    pub const MINIMIZE: u32 = 0x20000000;
    pub const VISIBLE: u32 = 0x10000000;
    pub const CLIP_SIBLINGS: u32 = 0x04000000;
    pub const MAXIMIZE: u32 = 0x01000000;
    pub const CAPTION: u32 = 0x00c00000;
    pub const BORDER: u32 = 0x00800000;
    pub const DLG_FRAME: u32 = 0x00400000;
    pub const SYS_MENU: u32 = 0x00080000;
    pub const THICK_FRAME: u32 = 0x00040000;
    pub const MINIMIZE_BOX: u32 = 0x00020000;
    pub const MAXIMIZE_BOX: u32 = 0x00010000;
}
pub mod ex_style {
    pub const TOOL_WINDOW: u32 = 0x80;
    pub const APP_WINDOW: u32 = 0x40000;
}
pub const BORDERLESS_STYLE_MASK: u32 = style::CAPTION | style::THICK_FRAME;
pub fn strip_borders(s: u32) -> u32 {
    s & !BORDERLESS_STYLE_MASK
}
pub fn is_borderless(s: u32) -> bool {
    s & (style::CAPTION | style::THICK_FRAME) == 0
}
pub fn is_maximized(s: u32) -> bool {
    s & style::MAXIMIZE != 0 && s & style::MINIMIZE == 0
}
pub fn is_application_window(visible: bool, has_owner: bool, s: u32, ex: u32) -> bool {
    if !visible || s & style::CHILD != 0 {
        return false;
    }
    if ex & ex_style::APP_WINDOW != 0 {
        return true;
    }
    if s & style::POPUP != 0 && s & style::CAPTION != style::CAPTION {
        return false;
    }
    ex & ex_style::TOOL_WINDOW == 0 && !has_owner
}
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShowCommand {
    Hide = 0,
    Normal = 1,
    Minimized = 2,
    Maximized = 3,
    Restore = 9,
}
#[cfg(windows)]
mod native;
#[cfg(windows)]
pub use native::*;
