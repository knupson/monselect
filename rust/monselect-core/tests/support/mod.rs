#![allow(dead_code)]
pub use monselect_core::{engine::*, monitors::*, rules::*, win32::*, windows::*};
pub use std::sync::{Arc, Mutex};
pub fn primary() -> MonitorInfo {
    monitor("RDG3150", 256, 1, Rect::new(0, 0, 1920, 1080), true)
}
pub fn above() -> MonitorInfo {
    monitor("OOO2223", 260, 2, Rect::new(0, -1080, 1920, 0), false)
}
pub fn vertical() -> MonitorInfo {
    monitor("GSM57EE", 264, 3, Rect::new(1920, -842, 3000, 1078), false)
}
pub fn right() -> MonitorInfo {
    monitor("BNQ7820", 268, 4, Rect::new(3000, 0, 4920, 1080), false)
}
pub fn disconnected() -> MonitorInfo {
    monitor("NOPE0000", 999, 9, Rect::new(9000, 0, 10920, 1080), false)
}
fn monitor(panel: &str, uid: i32, display: i32, bounds: Rect, is_primary: bool) -> MonitorInfo {
    MonitorInfo {
        id: MonitorId(format!(r"\\?\DISPLAY#{panel}#1&aaaa&0&UID{uid}#{{guid}}")),
        gdi_name: format!(r"\\.\DISPLAY{display}"),
        bounds,
        work_area: Rect::new(bounds.left, bounds.top, bounds.right, bounds.bottom - 32),
        is_primary,
    }
}
#[derive(Clone)]
pub struct FakeMonitorSystem(pub Vec<MonitorInfo>);
impl Default for FakeMonitorSystem {
    fn default() -> Self {
        Self(vec![primary(), above(), vertical(), right()])
    }
}
impl MonitorSystem for FakeMonitorSystem {
    fn get_monitors(&self) -> Vec<MonitorInfo> {
        self.0.clone()
    }
    fn get_monitor_for_rect(&self, r: Rect) -> Option<MonitorInfo> {
        self.0
            .iter()
            .find(|m| {
                r.left < m.bounds.right
                    && r.right > m.bounds.left
                    && r.top < m.bounds.bottom
                    && r.bottom > m.bounds.top
            })
            .cloned()
    }
}
pub fn registry() -> MonitorRegistry {
    MonitorRegistry::new(Arc::new(FakeMonitorSystem::default()))
}
#[derive(Clone, Debug)]
pub struct FakeWindow {
    pub process_id: u32,
    pub process_start_ticks: i64,
    pub bounds: Rect,
    pub style: u32,
    pub show_cmd: ShowCommand,
    pub normal_position: Rect,
    pub frame_inset: i32,
    pub fights_back_to: Option<Rect>,
    pub fights_for_attempts: usize,
    pub content_inset: i32,
    pub visible: bool,
    pub owned: bool,
    pub ex_style: u32,
}
impl FakeWindow {
    fn settle(&mut self) {
        if self.fights_for_attempts > 0
            && let Some(r) = self.fights_back_to
        {
            self.fights_for_attempts -= 1;
            self.bounds = r;
        }
    }
}
#[derive(Default)]
pub struct FakeWindowSystem {
    pub windows: Mutex<std::collections::HashMap<isize, FakeWindow>>,
    pub calls: Mutex<Vec<String>>,
}
impl FakeWindowSystem {
    pub fn add(&self, h: isize, bounds: Rect, style: u32) {
        self.windows.lock().unwrap().insert(
            h,
            FakeWindow {
                process_id: 1,
                process_start_ticks: 1,
                bounds,
                style,
                show_cmd: ShowCommand::Normal,
                normal_position: bounds,
                frame_inset: 0,
                fights_back_to: None,
                fights_for_attempts: 0,
                content_inset: 0,
                visible: true,
                owned: false,
                ex_style: 0,
            },
        );
    }
    pub fn edit(&self, h: isize, mutate: impl FnOnce(&mut FakeWindow)) {
        mutate(self.windows.lock().unwrap().get_mut(&h).unwrap());
    }
    pub fn window(&self, h: isize) -> FakeWindow {
        self.windows.lock().unwrap()[&h].clone()
    }
    pub fn remove(&self, h: isize) {
        self.windows.lock().unwrap().remove(&h);
    }
    pub fn set_observed_bounds(&self, h: isize, r: Rect) {
        self.edit(h, |w| {
            w.bounds = r;
            w.settle();
        });
    }
    pub fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}
impl WindowSystem for FakeWindowSystem {
    fn process_id_of(&self, h: isize) -> u32 {
        self.window(h).process_id
    }
    fn start_ticks_of(&self, pid: u32) -> i64 {
        self.windows
            .lock()
            .unwrap()
            .values()
            .find(|w| w.process_id == pid)
            .map_or(0, |w| w.process_start_ticks)
    }
    fn is_window(&self, h: isize) -> bool {
        self.windows.lock().unwrap().contains_key(&h)
    }
    fn is_visible(&self, h: isize) -> bool {
        self.windows
            .lock()
            .unwrap()
            .get(&h)
            .is_some_and(|w| w.visible)
    }
    fn get_bounds(&self, h: isize) -> Rect {
        self.window(h).bounds
    }
    fn get_visible_bounds(&self, h: isize) -> Rect {
        let w = self.window(h);
        let r = w.bounds;
        let i = w.frame_inset;
        Rect::new(r.left + i, r.top, r.right - i, r.bottom - i)
    }
    fn set_square_corners(&self, h: isize) {
        self.calls
            .lock()
            .unwrap()
            .push(format!("SetSquareCorners({h})"));
    }
    fn get_style(&self, h: isize) -> u32 {
        self.window(h).style
    }
    fn get_ex_style(&self, h: isize) -> u32 {
        self.window(h).ex_style
    }
    fn has_owner(&self, h: isize) -> bool {
        self.window(h).owned
    }
    fn set_style(&self, h: isize, s: u32) -> Result<()> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("SetStyle({h},0x{s:08X})"));
        self.edit(h, |w| w.style = s);
        Ok(())
    }
    fn apply_frame_change(&self, h: isize) -> Result<()> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("ApplyFrameChange({h})"));
        Ok(())
    }
    fn set_placement(&self, h: isize, s: ShowCommand, r: Rect) -> Result<()> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("SetPlacement({h},{s:?},{r})"));
        self.edit(h, |w| {
            w.show_cmd = s;
            w.normal_position = r;
            if s == ShowCommand::Normal {
                w.bounds = r;
            }
            w.style &= !(style::MAXIMIZE | style::MINIMIZE);
            w.style |= match s {
                ShowCommand::Maximized => style::MAXIMIZE,
                ShowCommand::Minimized => style::MINIMIZE,
                _ => 0,
            };
            w.settle();
        });
        Ok(())
    }
    fn show(&self, h: isize, s: ShowCommand) -> Result<()> {
        self.calls.lock().unwrap().push(format!("Show({h},{s:?})"));
        self.edit(h, |w| w.show_cmd = s);
        Ok(())
    }
    fn measure_content_inset(&self, h: isize) -> i32 {
        self.window(h).content_inset
    }
}
#[derive(Default)]
pub struct FakeDelay {
    pub waited: Mutex<Vec<i32>>,
}
impl Delay for FakeDelay {
    fn wait(&self, ms: i32, _: &Cancellation) {
        self.waited.lock().unwrap().push(ms);
    }
}
pub const CURRENT: Rect = Rect::new(100, 100, 900, 700);
pub const OVERLAPPED: u32 = 0x00cf0000;
pub fn rule(name: &str) -> Rule {
    Rule::new(
        name,
        MatchCriteria::default(),
        RulePlacement {
            monitor_aliases: vec!["benq".into()],
            state: WindowState::Borderless,
            rect: None,
        },
    )
}
pub fn rustdesk() -> WindowInfo {
    WindowInfo {
        handle: 1234,
        process_id: 23340,
        exe_path: Some(r"C:\Program Files\RustDesk\rustdesk.exe".into()),
        command_line: Some(
            r#""C:\Program Files\RustDesk\rustdesk.exe" --connect 123456789"#.into(),
        ),
        class_name: "RustdeskMultiWindow".into(),
        title: "WK-EJEMPLO-01 - Remote Desktop - RustDesk".into(),
        bounds: right().bounds,
        current_state: WindowState::Maximized,
        ..Default::default()
    }
}
pub fn discord(version: &str) -> WindowInfo {
    WindowInfo {
        exe_path: Some(format!(
            r"C:\Users\KnuPwns\AppData\Local\Discord\app-{version}\Discord.exe"
        )),
        command_line: Some(format!(
            r#""C:\Users\KnuPwns\AppData\Local\Discord\app-{version}\Discord.exe" "#
        )),
        class_name: "Chrome_WidgetWin_1".into(),
        title: "Amigos - Discord".into(),
        ..rustdesk()
    }
}
pub fn set_with(r: Rule) -> RuleSet {
    RuleSet {
        version: 1,
        monitors: vec![
            (
                "benq".into(),
                MonitorAlias {
                    path: right().id.0,
                    label: "BenQ".into(),
                },
            ),
            (
                "vertical".into(),
                MonitorAlias {
                    path: vertical().id.0,
                    label: "LG".into(),
                },
            ),
        ],
        rules: vec![r],
    }
}

/// Los temporales de pruebas quedan dentro de rust/target.
pub fn tempdir() -> std::io::Result<tempfile::TempDir> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/test-data");
    std::fs::create_dir_all(&root)?;
    tempfile::tempdir_in(root)
}
