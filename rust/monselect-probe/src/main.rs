mod configuration;
mod json;
mod recording;
#[cfg(test)]
mod tests;

use monselect_core::{
    engine::{ApplyLog, ApplyResult, Cancellation, Delay, RetryScheduler, RuleEngine},
    monitors::{MonitorRegistry, Win32MonitorSystem},
    rules,
    windows::{
        StyleStore, Win32WindowSystem, WindowDescriber, WindowInfo, WindowPlacer, WindowProbe,
    },
};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM},
        UI::WindowsAndMessaging::{EnumWindows, GetWindowTextLengthW, IsWindowVisible},
    },
    core::BOOL,
};

struct NoDelay;
impl Delay for NoDelay {
    fn wait(&self, _: i32, _: &Cancellation) {}
}

struct ObservingProbe {
    inner: WindowProbe,
    last: Mutex<Option<WindowInfo>>,
}
impl WindowDescriber for ObservingProbe {
    fn describe(&self, h: isize) -> monselect_core::windows::Result<Option<WindowInfo>> {
        let info = self.inner.describe(h)?;
        *self.last.lock().unwrap() = info.clone();
        Ok(info)
    }
    fn start_ticks_of(&self, pid: u32) -> i64 {
        self.inner.start_ticks_of(pid)
    }
    fn measure_content_inset(&self, h: isize) -> i32 {
        self.inner.measure_content_inset(h)
    }
}

// Únicamente enumera/consulta: mismo filtro y orden que TopLevelWindows de C#.
unsafe extern "system" fn collect(h: HWND, param: LPARAM) -> BOOL {
    unsafe {
        if IsWindowVisible(h).as_bool() && GetWindowTextLengthW(h) > 0 {
            (*(param.0 as *mut Vec<isize>)).push(h.0 as isize);
        }
    }
    BOOL(1)
}
fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() != Some("--plan") {
        return Err("Uso: --plan [rules.yaml]".into());
    }
    let app_dir = PathBuf::from(std::env::var_os("APPDATA").ok_or("No está definido APPDATA")?)
        .join("MonSelect");
    let path = args
        .next()
        .map(PathBuf::from)
        .unwrap_or_else(|| app_dir.join("rules.yaml"));
    if args.next().is_some() {
        return Err("Uso: --plan [rules.yaml]".into());
    }
    if !path.is_file() {
        return Err("No existe rules.yaml".into());
    }
    let set = rules::load(&path)?;
    let mut styles = StyleStore::read_only(app_dir.join("borderless.json"));
    styles.load()?;
    let styles = Arc::new(Mutex::new(styles));
    let system = Arc::new(recording::RecordingWindowSystem::new(Arc::new(
        Win32WindowSystem,
    )));
    let probe = Arc::new(ObservingProbe {
        inner: WindowProbe::new(system.clone(), Some(styles.clone())),
        last: Mutex::default(),
    });
    let log = Arc::new(ApplyLog::default());
    let registry = MonitorRegistry::new(Arc::new(Win32MonitorSystem));
    let set = configuration::prepare(set, &registry)?;
    let engine = RuleEngine::new(
        probe.clone(),
        registry,
        WindowPlacer {
            system: system.clone(),
            styles,
        },
        RetryScheduler {
            system: system.clone(),
            delay: Arc::new(NoDelay),
        },
        log.clone(),
    );
    engine.update_rules(set);
    let mut handles = Vec::<isize>::new();
    unsafe {
        EnumWindows(Some(collect), LPARAM(&mut handles as *mut _ as isize))?;
    }
    let cancel = Cancellation::default();
    let mut lines = Vec::new();
    for h in handles {
        *probe.last.lock().unwrap() = None;
        let start = system.calls().len();
        let result = engine.handle(h, &cancel, true);
        let info = probe.last.lock().unwrap().clone();
        let entry = log.recent().into_iter().rev().find(|e| e.handle == h);
        let reason = if info.is_none() {
            "window_unavailable"
        } else if info.as_ref().is_some_and(|w| !w.is_application_window) {
            "not_application_window"
        } else if entry
            .as_ref()
            .and_then(|e| e.detail.as_deref())
            .is_some_and(|s| s.starts_with("error:"))
        {
            "engine_error"
        } else {
            match result {
                ApplyResult::NoMatch => "no_match",
                ApplyResult::Ignored => "first_already_seen",
                ApplyResult::Skipped => {
                    if entry
                        .as_ref()
                        .and_then(|e| e.detail.as_deref())
                        .is_some_and(|s| s.contains("no está declarado"))
                    {
                        "alias_not_declared"
                    } else {
                        "monitor_missing"
                    }
                }
                _ => "",
            }
        };
        let calls = system.calls();
        debug_assert!(calls[start..].iter().all(|c| c.handle == h));
        let line = json::render(
            h,
            info.as_ref().and_then(|w| w.exe_path.as_deref()),
            info.as_ref().map(|w| w.class_name.as_str()).unwrap_or(""),
            entry.as_ref().and_then(|e| e.rule_name.as_deref()),
            &calls[start..],
            reason,
        );
        lines.push((h as usize, line));
    }
    lines.sort_by_key(|(h, _)| *h);
    for (_, line) in lines {
        println!("{line}");
    }
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("No se pudo calcular el plan: {e}");
        std::process::exit(1);
    }
}
