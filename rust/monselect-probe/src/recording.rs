use monselect_core::{
    win32::{Rect, ShowCommand},
    windows::{Result, WindowSystem},
};
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug)]
pub struct Call {
    pub handle: isize,
    pub op: &'static str,
    pub args: String,
}
pub struct RecordingWindowSystem {
    inner: Arc<dyn WindowSystem>,
    calls: Mutex<Vec<Call>>,
}
impl RecordingWindowSystem {
    pub fn new(inner: Arc<dyn WindowSystem>) -> Self {
        Self {
            inner,
            calls: Mutex::default(),
        }
    }
    pub fn calls(&self) -> Vec<Call> {
        self.calls.lock().unwrap().clone()
    }
    fn record(&self, handle: isize, op: &'static str, args: String) {
        self.calls.lock().unwrap().push(Call { handle, op, args });
    }
}
impl WindowSystem for RecordingWindowSystem {
    fn process_id_of(&self, h: isize) -> u32 {
        self.inner.process_id_of(h)
    }
    fn start_ticks_of(&self, pid: u32) -> i64 {
        self.inner.start_ticks_of(pid)
    }
    fn is_window(&self, h: isize) -> bool {
        self.inner.is_window(h)
    }
    fn is_visible(&self, h: isize) -> bool {
        self.inner.is_visible(h)
    }
    fn get_bounds(&self, h: isize) -> Rect {
        self.inner.get_bounds(h)
    }
    fn get_visible_bounds(&self, h: isize) -> Rect {
        self.inner.get_visible_bounds(h)
    }
    fn get_style(&self, h: isize) -> u32 {
        self.inner.get_style(h)
    }
    fn get_ex_style(&self, h: isize) -> u32 {
        self.inner.get_ex_style(h)
    }
    fn has_owner(&self, h: isize) -> bool {
        self.inner.has_owner(h)
    }
    fn measure_content_inset(&self, h: isize) -> i32 {
        self.inner.measure_content_inset(h)
    }
    fn set_square_corners(&self, h: isize) {
        self.record(h, "set_square_corners", "{}".into());
    }
    fn set_style(&self, h: isize, style: u32) -> Result<()> {
        self.record(h, "set_style", format!(r#"{{"style":{style}}}"#));
        Ok(())
    }
    fn apply_frame_change(&self, h: isize) -> Result<()> {
        self.record(h, "apply_frame_change", "{}".into());
        Ok(())
    }
    fn set_placement(&self, h: isize, show: ShowCommand, r: Rect) -> Result<()> {
        self.record(
            h,
            "set_placement",
            format!(
                r#"{{"show_cmd":{},"left":{},"top":{},"right":{},"bottom":{}}}"#,
                show as i32, r.left, r.top, r.right, r.bottom
            ),
        );
        Ok(())
    }
    fn show(&self, h: isize, show: ShowCommand) -> Result<()> {
        self.record(h, "show", format!(r#"{{"show_cmd":{}}}"#, show as i32));
        Ok(())
    }
}
