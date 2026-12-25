use crate::{apply_log_file::ApplyLogFile, config_paths::ConfigPaths};
use monselect_core::{
    engine::{ApplyLog, Cancellation, Delay, RealDelay, RetryScheduler, RuleEngine, WindowWatcher},
    monitors::{MonitorRegistry, MonitorSystem, Win32MonitorSystem},
    rules::{self, MonitorHealField, RuleSet},
    windows::{
        BoundedWindowSystem, StyleStore, Win32WindowSystem, WindowDescriber, WindowPlacer,
        WindowProbe, WindowSystem,
    },
};
use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::{
    fs,
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

pub const WINDOW_CALL_BUDGET: Duration = Duration::from_secs(1);

#[derive(Default)]
struct BootstrapState {
    current_rule_set: RuleSet,
    last_config_error: Option<String>,
}

type ConfigChangedCallback = Arc<dyn Fn() + Send + Sync>;

pub struct Bootstrap {
    paths: ConfigPaths,
    monitor_system: Arc<dyn MonitorSystem>,
    window_system: Arc<dyn WindowSystem>,
    watcher: Mutex<Option<WindowWatcher>>,
    cancel: Cancellation,
    file: Arc<ApplyLogFile>,
    placer: WindowPlacer,
    monitor_registry: MonitorRegistry,
    probe: Arc<dyn WindowDescriber>,
    engine: Arc<RuleEngine>,
    log: Arc<ApplyLog>,
    state: Mutex<BootstrapState>,
    config_changed: Mutex<Vec<(u64, ConfigChangedCallback)>>,
    next_listener_id: AtomicU64,
    config_watcher: Mutex<Option<RecommendedWatcher>>,
    debounce_generation: Arc<AtomicU64>,
    log_subscribed: AtomicBool,
    shutting_down: AtomicBool,
    notifications: Mutex<Vec<String>>,
}

impl Bootstrap {
    pub fn new() -> Self {
        Self::with_paths(ConfigPaths::default_paths())
    }

    pub fn with_paths(paths: ConfigPaths) -> Self {
        let monitor_system: Arc<dyn MonitorSystem> = Arc::new(Win32MonitorSystem);
        let window_system: Arc<dyn WindowSystem> = Arc::new(BoundedWindowSystem::new(
            Arc::new(Win32WindowSystem),
            WINDOW_CALL_BUDGET,
        ));
        let (styles, style_error) = load_styles_with_retry(&paths.borderless());
        let styles = Arc::new(Mutex::new(styles));
        let probe: Arc<dyn WindowDescriber> = Arc::new(WindowProbe::new(
            window_system.clone(),
            Some(styles.clone()),
        ));
        let bootstrap = Self::with_dependencies(
            paths,
            monitor_system,
            window_system,
            styles,
            probe,
            Arc::new(RealDelay),
        );
        if let Some(error) = style_error {
            bootstrap.report_error(error);
        }
        bootstrap
    }

    pub fn with_dependencies(
        paths: ConfigPaths,
        monitor_system: Arc<dyn MonitorSystem>,
        window_system: Arc<dyn WindowSystem>,
        styles: Arc<Mutex<StyleStore>>,
        probe: Arc<dyn WindowDescriber>,
        delay: Arc<dyn Delay>,
    ) -> Self {
        let placer = WindowPlacer {
            system: window_system.clone(),
            styles: styles.clone(),
        };
        let monitor_registry = MonitorRegistry::new(monitor_system.clone());
        let log = Arc::new(ApplyLog::default());
        let engine = Arc::new(RuleEngine::new(
            probe.clone(),
            MonitorRegistry::new(monitor_system.clone()),
            WindowPlacer {
                system: window_system.clone(),
                styles,
            },
            RetryScheduler {
                system: window_system.clone(),
                delay,
            },
            log.clone(),
        ));
        let file = Arc::new(ApplyLogFile::new(paths.log_directory(), 7));

        Self {
            paths,
            monitor_system,
            window_system,
            watcher: Mutex::new(None),
            cancel: Cancellation::default(),
            file,
            placer,
            monitor_registry,
            probe,
            engine,
            log,
            state: Mutex::new(BootstrapState::default()),
            config_changed: Mutex::new(Vec::new()),
            next_listener_id: AtomicU64::new(1),
            config_watcher: Mutex::new(None),
            debounce_generation: Arc::new(AtomicU64::new(0)),
            log_subscribed: AtomicBool::new(false),
            shutting_down: AtomicBool::new(false),
            notifications: Mutex::new(Vec::new()),
        }
    }

    pub fn paths(&self) -> &ConfigPaths {
        &self.paths
    }

    pub fn engine(&self) -> &Arc<RuleEngine> {
        &self.engine
    }

    pub fn log(&self) -> &Arc<ApplyLog> {
        &self.log
    }

    pub fn log_file(&self) -> &Arc<ApplyLogFile> {
        &self.file
    }

    pub fn window_system(&self) -> &Arc<dyn WindowSystem> {
        &self.window_system
    }

    pub fn monitors(&self) -> &MonitorRegistry {
        &self.monitor_registry
    }

    pub fn monitor_system(&self) -> &Arc<dyn MonitorSystem> {
        &self.monitor_system
    }

    pub fn probe(&self) -> &Arc<dyn WindowDescriber> {
        &self.probe
    }

    pub fn current_rule_set(&self) -> RuleSet {
        self.state.lock().unwrap().current_rule_set.clone()
    }

    pub fn last_config_error(&self) -> Option<String> {
        self.state.lock().unwrap().last_config_error.clone()
    }

    pub fn cancellation(&self) -> &Cancellation {
        &self.cancel
    }

    pub fn take_notifications(&self) -> Vec<String> {
        std::mem::take(&mut *self.notifications.lock().unwrap())
    }

    fn report_error(&self, error: String) {
        self.file.write_note(&error);
        self.notifications.lock().unwrap().push(error);
        self.notify_changed();
    }

    pub fn subscribe_config_changed(&self, cb: ConfigChangedCallback) -> u64 {
        let id = self.next_listener_id.fetch_add(1, Ordering::SeqCst);
        self.config_changed.lock().unwrap().push((id, cb));
        id
    }

    pub fn unsubscribe_config_changed(&self, id: u64) {
        self.config_changed
            .lock()
            .unwrap()
            .retain(|(entry_id, _)| *entry_id != id);
    }

    fn attach_log_sink(&self) {
        if !self.log_subscribed.swap(true, Ordering::SeqCst) {
            let file = self.file.clone();
            self.log.subscribe(Arc::new(move |entry| {
                file.write(entry);
            }));
        }
    }

    pub fn start_for_one_shot(&self) {
        self.attach_log_sink();
        self.ensure_config_exists();
        self.reload_config();
    }

    pub fn start(self: &Arc<Self>) -> monselect_core::windows::Result<()> {
        self.ensure_config_exists();
        self.reload_config();
        self.watch_config();
        self.file.prune();
        self.attach_log_sink();

        let engine_appeared = self.engine.clone();
        let cancel_appeared = self.cancel.clone();
        let appeared = Arc::new(move |hwnd: isize| {
            if !cancel_appeared.is_cancelled() {
                let _ = engine_appeared.handle(hwnd, &cancel_appeared, false);
            }
        });

        let engine_destroyed = self.engine.clone();
        let destroyed = Arc::new(move |hwnd: isize| {
            engine_destroyed.forget(hwnd);
        });

        let watcher = WindowWatcher::start(appeared, destroyed)?;
        *self.watcher.lock().unwrap() = Some(watcher);
        Ok(())
    }

    pub fn post(&self, work: impl FnOnce() + Send + 'static) {
        if let Some(watcher) = self.watcher.lock().unwrap().as_ref() {
            let cancel = self.cancel.clone();
            let _ = watcher.post(move || {
                if !cancel.is_cancelled() {
                    work();
                }
            });
        }
    }

    pub fn revert_all_borderless(&self) -> usize {
        self.placer.revert_all().unwrap_or(0)
    }

    pub fn ensure_config_exists(&self) {
        let rules_path = self.paths.rules();
        if rules_path.exists() {
            return;
        }
        let seeded = rules::seed(&self.monitor_system.get_monitors());
        let _ = rules::save(&rules_path, &seeded);
    }

    pub fn reload_config(&self) {
        self.heal_monitor_paths();
        self.migrate_rect_space();

        match load_rules_with_retry(&self.paths.rules()) {
            Ok(set) => {
                self.engine.update_rules(set.clone());
                let mut state = self.state.lock().unwrap();
                state.current_rule_set = set;
                state.last_config_error = None;
            }
            Err(err) => {
                self.state.lock().unwrap().last_config_error = Some(err);
            }
        }

        self.notify_changed();
    }

    fn notify_changed(&self) {
        let listeners: Vec<ConfigChangedCallback> = self
            .config_changed
            .lock()
            .unwrap()
            .iter()
            .map(|(_, cb)| cb.clone())
            .collect();
        for listener in listeners {
            listener();
        }
    }

    pub fn heal_monitor_paths(&self) {
        if let Ok(heals) = rules::heal(&self.paths.rules(), self.monitor_system.clone()) {
            for heal in heals {
                let reason = match heal.field {
                    MonitorHealField::Path => "el path cambió de enumeración (driver de video)",
                    MonitorHealField::Label => {
                        "el label quedó viejo (Windows renumeró los DISPLAYn)"
                    }
                };
                self.file.write_note(&format!(
                    "monitor '{}': {}. {} -> {}",
                    heal.alias, reason, heal.old_value, heal.new_value
                ));
            }
        }
    }

    pub fn migrate_rect_space(&self) {
        if let Ok(result) = rules::migrate(&self.paths.rules(), self.monitor_system.clone()) {
            if !result.applied {
                return;
            }
            self.file.write_note(&format!(
                "rules.yaml migrado a version {}: los rect ahora son relativos al monitor de cada regla, así que sobreviven a que Windows reacomode las pantallas",
                rules::MONITOR_RELATIVE_RECT_VERSION
            ));
            for rect in result.rects {
                self.file.write_note(&format!(
                    "regla '{}': rect {} -> {}",
                    rect.rule_name, rect.old_rect, rect.new_rect
                ));
            }
        }
    }

    pub(crate) fn watch_config(self: &Arc<Self>) {
        if let Err(error) = fs::create_dir_all(self.paths.root()) {
            self.report_error(format!(
                "No se pudo preparar la vigilancia de rules.yaml: {error}"
            ));
            return;
        }
        let weak = Arc::downgrade(self);
        let result = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
            if let Some(this) = weak.upgrade() {
                this.handle_config_event(res);
            }
        });
        let mut watcher = match result {
            Ok(watcher) => watcher,
            Err(error) => {
                self.report_error(format!(
                    "No se pudo crear la vigilancia de rules.yaml: {error}"
                ));
                return;
            }
        };

        match watcher.watch(self.paths.root(), RecursiveMode::NonRecursive) {
            Ok(()) => *self.config_watcher.lock().unwrap() = Some(watcher),
            Err(error) => self.report_error(format!(
                "No se pudo registrar la vigilancia de rules.yaml: {error}"
            )),
        }
    }

    pub(crate) fn handle_config_event(self: &Arc<Self>, result: notify::Result<notify::Event>) {
        if self.cancel.is_cancelled() {
            return;
        }
        let event = match result {
            Ok(event) => event,
            Err(error) => {
                self.report_error(format!("Falló la vigilancia de rules.yaml: {error}"));
                return;
            }
        };
        let is_relevant_kind = matches!(
            event.kind,
            EventKind::Create(_) | EventKind::Modify(_) | EventKind::Remove(_) | EventKind::Any
        );
        let touches_rules = event.paths.iter().any(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.eq_ignore_ascii_case("rules.yaml"))
        });
        if is_relevant_kind && touches_rules {
            self.debounced_reload();
        }
    }

    fn debounced_reload(self: &Arc<Self>) {
        let generation = self.debounce_generation.fetch_add(1, Ordering::SeqCst) + 1;
        let weak = Arc::downgrade(self);
        let cancel = self.cancel.clone();
        let gen_ref = self.debounce_generation.clone();
        let _ = thread::Builder::new()
            .name("MonSelect.ConfigReloadDebounce".into())
            .spawn(move || {
                RealDelay.wait(300, &cancel);
                if cancel.is_cancelled() || gen_ref.load(Ordering::SeqCst) != generation {
                    return;
                }
                if let Some(this) = weak.upgrade() {
                    this.reload_config();
                }
            });
    }

    pub fn shutdown(&self) {
        if self.shutting_down.swap(true, Ordering::SeqCst) {
            return;
        }
        self.cancel.cancel();
        self.debounce_generation.fetch_add(1, Ordering::SeqCst);
        // La barrera espera los trabajos de colocación ya encolados, sin retener el mutex.
        let completed = self.watcher.lock().unwrap().as_ref().map(|watcher| {
            let (done, completed) = mpsc::channel();
            let _ = watcher.post(move || {
                let _ = done.send(());
            });
            completed
        });
        if completed.is_some_and(|done| done.recv_timeout(Duration::from_secs(2)).is_err()) {
            self.file
                .write_note("Cierre: terminó la espera acotada de las colocaciones.");
        }
        *self.config_watcher.lock().unwrap() = None;
        if let Some(mut watcher) = self.watcher.lock().unwrap().take() {
            watcher.stop();
        }
        self.file.flush();
    }
}

impl Default for Bootstrap {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Bootstrap {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn load_rules_with_retry(path: &Path) -> Result<RuleSet, String> {
    match fs::read_to_string(path) {
        Ok(text) => rules::parse(&text).map_err(|e| e.to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(RuleSet::default()),
        Err(_) => {
            thread::sleep(Duration::from_millis(50));
            rules::load(path).map_err(|e| e.to_string())
        }
    }
}

pub(crate) fn load_styles_with_retry(path: &Path) -> (StyleStore, Option<String>) {
    let mut styles = StyleStore::new(path);
    if styles.load().is_ok() {
        return (styles, None);
    }
    thread::sleep(Duration::from_millis(50));
    match styles.load() {
        Ok(()) => (styles, None),
        Err(error) => (
            StyleStore::read_only(path),
            Some(format!(
                "No se pudo leer borderless.json: {error}. No se guardará el historial de bordes durante esta sesión."
            )),
        ),
    }
}
