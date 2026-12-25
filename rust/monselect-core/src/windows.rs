mod json_syntax;
use crate::{
    monitors::MonitorInfo,
    win32::{self, Rect, ShowCommand},
};
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    System(String),
    #[error("{0}: la ventana no respondió dentro del plazo")]
    Unresponsive(String),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}
pub type Result<T> = std::result::Result<T, Error>;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WindowState {
    #[default]
    Normal,
    Maximized,
    Minimized,
    Borderless,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RectSpace {
    #[default]
    Desktop,
    Monitor,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowInfo {
    pub handle: isize,
    pub process_id: u32,
    pub exe_path: Option<String>,
    pub command_line: Option<String>,
    pub class_name: String,
    pub title: String,
    pub aumid: Option<String>,
    pub bounds: Rect,
    pub current_state: WindowState,
    pub is_visible: bool,
    pub is_application_window: bool,
}
impl Default for WindowInfo {
    fn default() -> Self {
        Self {
            handle: 0,
            process_id: 0,
            exe_path: None,
            command_line: None,
            class_name: String::new(),
            title: String::new(),
            aumid: None,
            bounds: Rect::default(),
            current_state: WindowState::Normal,
            is_visible: true,
            is_application_window: true,
        }
    }
}
pub trait WindowSystem: Send + Sync {
    fn process_id_of(&self, handle: isize) -> u32;
    fn start_ticks_of(&self, pid: u32) -> i64;
    fn is_window(&self, handle: isize) -> bool;
    fn is_visible(&self, handle: isize) -> bool;
    fn get_bounds(&self, handle: isize) -> Rect;
    fn get_visible_bounds(&self, handle: isize) -> Rect;
    fn set_square_corners(&self, handle: isize);
    fn get_style(&self, handle: isize) -> u32;
    fn get_ex_style(&self, handle: isize) -> u32;
    fn has_owner(&self, handle: isize) -> bool;
    fn set_style(&self, handle: isize, style: u32) -> Result<()>;
    fn apply_frame_change(&self, handle: isize) -> Result<()>;
    fn set_placement(&self, handle: isize, show: ShowCommand, position: Rect) -> Result<()>;
    fn show(&self, handle: isize, show: ShowCommand) -> Result<()>;
    fn measure_content_inset(&self, handle: isize) -> i32;
}
pub trait WindowDescriber: Send + Sync {
    fn describe(&self, handle: isize) -> Result<Option<WindowInfo>>;
    fn start_ticks_of(&self, pid: u32) -> i64;
    fn measure_content_inset(&self, handle: isize) -> i32;
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TargetPlacement {
    pub show_cmd: ShowCommand,
    pub normal_position: Rect,
    pub strip_borders: bool,
    pub expected_bounds: Rect,
}
pub const WORKSPACE_OFFSET_APPLIES: bool = false;
pub fn compute(
    m: &MonitorInfo,
    state: WindowState,
    explicit: Option<Rect>,
    current: Rect,
    space: RectSpace,
) -> TargetPlacement {
    let explicit = explicit.map(|r| {
        if space == RectSpace::Monitor {
            r.translate(m.bounds.left, m.bounds.top)
        } else {
            r
        }
    });
    let w = current.width().min(m.work_area.width());
    let h = current.height().min(m.work_area.height());
    let x = m
        .work_area
        .left
        .wrapping_add(m.work_area.width().wrapping_sub(w) / 2);
    let y = m
        .work_area
        .top
        .wrapping_add(m.work_area.height().wrapping_sub(h) / 2);
    let centre = Rect::new(x, y, x.wrapping_add(w), y.wrapping_add(h));
    let (show_cmd, normal_position, strip_borders, expected_bounds) = match state {
        WindowState::Normal => {
            let r = explicit.unwrap_or(centre);
            (ShowCommand::Normal, r, false, r)
        }
        WindowState::Maximized => (ShowCommand::Maximized, centre, false, m.work_area),
        WindowState::Borderless => (ShowCommand::Maximized, centre, true, m.bounds),
        WindowState::Minimized => (ShowCommand::Minimized, centre, false, Rect::default()),
    };
    TargetPlacement {
        show_cmd,
        normal_position,
        strip_borders,
        expected_bounds,
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BorderlessRecord {
    pub handle: isize,
    pub process_id: u32,
    pub process_start_ticks: i64,
    pub original_style: u32,
}
pub struct StyleStore {
    pub path: PathBuf,
    records: HashMap<isize, BorderlessRecord>,
    read_only: bool,
}
impl StyleStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            records: HashMap::new(),
            read_only: false,
        }
    }
    /// Store para diagnósticos: carga el historial real, pero nunca lo persiste.
    pub fn read_only(path: impl Into<PathBuf>) -> Self {
        Self {
            read_only: true,
            ..Self::new(path)
        }
    }
    pub fn remember(&mut self, r: BorderlessRecord) {
        self.records.entry(r.handle).or_insert(r);
    }
    pub fn get(&self, h: isize) -> Option<&BorderlessRecord> {
        self.records.get(&h)
    }
    pub fn forget(&mut self, h: isize) -> Option<BorderlessRecord> {
        self.records.remove(&h)
    }
    pub fn all(&self) -> Vec<BorderlessRecord> {
        self.records.values().cloned().collect()
    }
    pub fn save(&self) {
        if self.read_only {
            return;
        }
        let text = format!(
            "[{}]",
            self.records
                .values()
                .map(|r| format!(
                    r#"{{"Handle":{},"ProcessId":{},"ProcessStartTicks":{},"OriginalStyle":{}}}"#,
                    r.handle, r.process_id, r.process_start_ticks, r.original_style
                ))
                .collect::<Vec<_>>()
                .join(",")
        );
        if let Err(e) = crate::safe_file::atomic_write(&self.path, text.as_bytes()) {
            eprintln!("No se pudieron guardar los estilos: {e}");
        }
    }
    pub fn load(&mut self) -> Result<()> {
        self.records.clear();
        let bytes = match std::fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(error.into()),
        };
        let text = String::from_utf8_lossy(&bytes);
        let text = text.trim_start_matches('\u{feff}');
        // JSON numérico es un subconjunto de YAML; el esquema coincide con System.Text.Json.
        let parsed = (|| {
            if !json_syntax::valid(text) {
                return None;
            }
            let docs = yaml_rust2::YamlLoader::load_from_str(text).ok()?;
            let list = docs.first()?.as_vec()?;
            let mut records = HashMap::new();
            for v in list {
                let field = |k: &str| {
                    if v[k] == yaml_rust2::Yaml::BadValue {
                        Some(0)
                    } else {
                        v[k].as_i64()
                    }
                };
                let r = BorderlessRecord {
                    handle: field("Handle")?.try_into().ok()?,
                    process_id: field("ProcessId")?.try_into().ok()?,
                    process_start_ticks: field("ProcessStartTicks")?,
                    original_style: field("OriginalStyle")?.try_into().ok()?,
                };
                records.insert(r.handle, r);
            }
            Some(records)
        })();
        if let Some(records) = parsed {
            self.records = records;
        }
        Ok(())
    }
}
pub struct WindowPlacer {
    pub system: Arc<dyn WindowSystem>,
    pub styles: Arc<Mutex<StyleStore>>,
}
impl WindowPlacer {
    pub fn apply(
        &self,
        h: isize,
        pid: u32,
        ticks: i64,
        t: &TargetPlacement,
        bleed: i32,
    ) -> Result<()> {
        if !self.system.is_window(h) || !self.system.is_visible(h) {
            return Ok(());
        }
        if t.strip_borders {
            let s = self.system.get_style(h);
            if !win32::is_borderless(s) {
                let mut store = self.styles.lock().unwrap();
                store.remember(BorderlessRecord {
                    handle: h,
                    process_id: pid,
                    process_start_ticks: ticks,
                    original_style: s,
                });
                store.save();
            }
            self.system.set_style(h, win32::strip_borders(s))?;
            self.system.apply_frame_change(h)?;
        }
        if t.show_cmd == ShowCommand::Normal {
            self.system.set_square_corners(h);
        }
        let mut wanted = t.normal_position.expand(bleed);
        let outer = self.system.get_bounds(h);
        let visible = self.system.get_visible_bounds(h);
        if !outer.is_empty() && !visible.is_empty() {
            wanted = Rect::new(
                wanted
                    .left
                    .wrapping_sub(visible.left.wrapping_sub(outer.left)),
                wanted.top.wrapping_sub(visible.top.wrapping_sub(outer.top)),
                wanted
                    .right
                    .wrapping_add(outer.right.wrapping_sub(visible.right)),
                wanted
                    .bottom
                    .wrapping_add(outer.bottom.wrapping_sub(visible.bottom)),
            );
        }
        if t.show_cmd == ShowCommand::Maximized
            && win32::is_maximized(self.system.get_style(h))
            && !t.expected_bounds.contains_centre(self.system.get_bounds(h))
        {
            self.system.set_placement(h, ShowCommand::Normal, wanted)?;
        }
        self.system.set_placement(h, t.show_cmd, wanted)
    }
    pub fn revert(&self, h: isize) -> Result<bool> {
        if !self.system.is_window(h) {
            return Ok(false);
        }
        let Some(r) = self.styles.lock().unwrap().forget(h) else {
            return Ok(false);
        };
        let pid = self.system.process_id_of(h);
        if pid == 0
            || pid != r.process_id
            || r.process_start_ticks == 0
            || self.system.start_ticks_of(pid) != r.process_start_ticks
        {
            return Ok(false);
        }
        let mask = win32::BORDERLESS_STYLE_MASK;
        let restored = (self.system.get_style(h) & !mask) | (r.original_style & mask);
        self.system.set_style(h, restored)?;
        self.system.apply_frame_change(h)?;
        Ok(true)
    }
    pub fn revert_all(&self) -> Result<usize> {
        let records = self.styles.lock().unwrap().all();
        let mut restored = 0;
        let changed = !records.is_empty();
        for r in records {
            if self.revert(r.handle)? {
                restored += 1;
            } else if !self.system.is_window(r.handle) {
                self.styles.lock().unwrap().forget(r.handle);
            }
        }
        if changed {
            self.styles.lock().unwrap().save();
        }
        Ok(restored)
    }
}
pub struct BoundedWindowSystem {
    inner: Arc<dyn WindowSystem>,
    budget: Duration,
    in_flight: Arc<Mutex<HashSet<isize>>>,
}
impl BoundedWindowSystem {
    pub fn new(inner: Arc<dyn WindowSystem>, budget: Duration) -> Self {
        Self {
            inner,
            budget,
            in_flight: Arc::default(),
        }
    }
    fn run(
        &self,
        h: isize,
        op: &str,
        call: impl FnOnce(Arc<dyn WindowSystem>) -> Result<()> + Send + 'static,
    ) -> Result<()> {
        if !self.in_flight.lock().unwrap().insert(h) {
            return Err(Error::Unresponsive(format!(
                "{op}: otra llamada sigue en curso"
            )));
        }
        let inner = self.inner.clone();
        let flight = self.in_flight.clone();
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        let worker = std::thread::Builder::new()
            .name("MonSelect.BoundedWin32Call".into())
            .spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| call(inner)));
                flight.lock().unwrap().remove(&h);
                let _ = tx.send(result);
            });
        if let Err(e) = worker {
            self.in_flight.lock().unwrap().remove(&h);
            return Err(e.into());
        }
        match rx.recv_timeout(self.budget) {
            Ok(Ok(r)) => r,
            Ok(Err(p)) => std::panic::resume_unwind(p),
            Err(_) => Err(Error::Unresponsive(op.into())),
        }
    }
}
impl WindowSystem for BoundedWindowSystem {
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
    fn set_square_corners(&self, h: isize) {
        self.inner.set_square_corners(h)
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
    fn set_style(&self, h: isize, s: u32) -> Result<()> {
        self.run(h, "SetStyle", move |w| w.set_style(h, s))
    }
    fn apply_frame_change(&self, h: isize) -> Result<()> {
        self.run(h, "ApplyFrameChange", move |w| w.apply_frame_change(h))
    }
    fn set_placement(&self, h: isize, s: ShowCommand, r: Rect) -> Result<()> {
        self.run(h, "SetPlacement", move |w| w.set_placement(h, s, r))
    }
    fn show(&self, h: isize, s: ShowCommand) -> Result<()> {
        self.run(h, "Show", move |w| w.show(h, s))
    }
}
#[cfg(windows)]
pub use crate::win32::{Win32WindowSystem, WindowProbe};
