use crate::{
    monitors::{MonitorId, MonitorMatch, MonitorRegistry},
    rules::{self, ApplyMode, Rule, RuleSet},
    win32::{Rect, is_maximized},
    windows::{self, WindowDescriber, WindowPlacer, WindowState, WindowSystem},
};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, SystemTime},
};
#[derive(Clone, Default)]
pub struct Cancellation {
    state: Arc<(AtomicBool, Mutex<()>, Condvar)>,
}
impl Cancellation {
    pub fn cancel(&self) {
        let _guard = self.state.1.lock().unwrap();
        self.state.0.store(true, Ordering::SeqCst);
        self.state.2.notify_all();
    }
    pub fn is_cancelled(&self) -> bool {
        self.state.0.load(Ordering::SeqCst)
    }
}
pub trait Delay: Send + Sync {
    fn wait(&self, milliseconds: i32, cancel: &Cancellation);
}
pub struct RealDelay;
impl Delay for RealDelay {
    fn wait(&self, ms: i32, cancel: &Cancellation) {
        if ms > 0 {
            let guard = cancel.state.1.lock().unwrap();
            let _ =
                cancel
                    .state
                    .2
                    .wait_timeout_while(guard, Duration::from_millis(ms as u64), |_| {
                        !cancel.is_cancelled()
                    });
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RetryOutcome {
    pub settled: bool,
    pub attempts: usize,
    pub observed: Vec<Rect>,
}
pub struct RetryScheduler {
    pub system: Arc<dyn WindowSystem>,
    pub delay: Arc<dyn Delay>,
}
impl RetryScheduler {
    #[allow(clippy::too_many_arguments)] // Conserva la frontera de RetryScheduler.RunAsync.
    pub fn run(
        &self,
        h: isize,
        schedule: &[i32],
        expected: Rect,
        mut attempt: impl FnMut() -> windows::Result<()>,
        cancel: &Cancellation,
        state: WindowState,
        monitor: Rect,
    ) -> windows::Result<RetryOutcome> {
        let mut observed = Vec::new();
        if !self.system.is_window(h) {
            return Ok(RetryOutcome {
                settled: false,
                attempts: 0,
                observed,
            });
        }
        for (i, ms) in schedule.iter().enumerate() {
            if cancel.is_cancelled() {
                return Ok(RetryOutcome {
                    settled: false,
                    attempts: i,
                    observed,
                });
            }
            self.delay.wait(*ms, cancel);
            if cancel.is_cancelled() || !self.system.is_window(h) {
                return Ok(RetryOutcome {
                    settled: false,
                    attempts: i,
                    observed,
                });
            }
            attempt()?;
            if expected.is_empty() {
                return Ok(RetryOutcome {
                    settled: true,
                    attempts: i + 1,
                    observed,
                });
            }
            let actual = if state == WindowState::Normal {
                self.system.get_visible_bounds(h)
            } else {
                self.system.get_bounds(h)
            };
            observed.push(actual);
            if cancel.is_cancelled() {
                return Ok(RetryOutcome {
                    settled: false,
                    attempts: i + 1,
                    observed,
                });
            }
            let on_target = if state == WindowState::Maximized {
                is_maximized(self.system.get_style(h)) && monitor.contains_centre(actual)
            } else {
                actual == expected
            };
            let stable =
                observed.len() >= 2 && observed[observed.len() - 1] == observed[observed.len() - 2];
            if on_target && (stable || observed.len() == 1) {
                return Ok(RetryOutcome {
                    settled: true,
                    attempts: i + 1,
                    observed,
                });
            }
        }
        Ok(RetryOutcome {
            settled: false,
            attempts: schedule.len(),
            observed,
        })
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApplyResult {
    NoMatch,
    Skipped,
    Applied,
    Resisted,
    Ignored,
}
#[derive(Clone, Debug)]
pub struct ApplyEntry {
    pub at: SystemTime,
    pub handle: isize,
    pub title: String,
    pub rule_name: Option<String>,
    pub result: ApplyResult,
    pub attempts: usize,
    pub detail: Option<String>,
}
type LogListener = Arc<dyn Fn(&ApplyEntry) + Send + Sync>;
pub struct ApplyLog {
    capacity: usize,
    entries: Mutex<VecDeque<ApplyEntry>>,
    listeners: Mutex<Vec<LogListener>>,
}
impl Default for ApplyLog {
    fn default() -> Self {
        Self::new(200)
    }
}
impl ApplyLog {
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity,
            entries: Mutex::default(),
            listeners: Mutex::default(),
        }
    }
    pub fn subscribe(&self, callback: LogListener) {
        self.listeners.lock().unwrap().push(callback);
    }
    pub fn add(&self, entry: ApplyEntry) {
        {
            let mut list = self.entries.lock().unwrap();
            list.push_back(entry.clone());
            while list.len() > self.capacity {
                list.pop_front();
            }
        }
        let listeners = self.listeners.lock().unwrap().clone();
        for listener in listeners {
            listener(&entry);
        }
    }
    pub fn recent(&self) -> Vec<ApplyEntry> {
        self.entries.lock().unwrap().iter().cloned().collect()
    }
}
#[derive(Default)]
struct EngineState {
    set: Arc<RuleSet>,
    first_seen: HashSet<(String, u32, i64)>,
    rotation: HashMap<String, usize>,
    in_flight: HashSet<isize>,
    placed: HashSet<isize>,
}
pub struct RuleEngine {
    pub probe: Arc<dyn WindowDescriber>,
    pub monitors: MonitorRegistry,
    pub placer: WindowPlacer,
    pub retries: RetryScheduler,
    pub log: Arc<ApplyLog>,
    state: Mutex<EngineState>,
}
impl RuleEngine {
    pub fn new(
        probe: Arc<dyn WindowDescriber>,
        monitors: MonitorRegistry,
        placer: WindowPlacer,
        retries: RetryScheduler,
        log: Arc<ApplyLog>,
    ) -> Self {
        Self {
            probe,
            monitors,
            placer,
            retries,
            log,
            state: Mutex::default(),
        }
    }
    pub fn update_rules(&self, set: RuleSet) {
        let mut state = self.state.lock().unwrap();
        state.set = Arc::new(set);
        state.rotation.clear();
        state.placed.clear();
        state.first_seen.clear();
    }
    pub fn forget(&self, h: isize) {
        self.state.lock().unwrap().placed.remove(&h);
    }
    pub fn apply_all(&self, handles: impl IntoIterator<Item = isize>, cancel: &Cancellation) {
        for h in handles {
            if cancel.is_cancelled() {
                break;
            }
            self.handle(h, cancel, true);
        }
    }
    pub fn handle(&self, h: isize, cancel: &Cancellation, force: bool) -> ApplyResult {
        {
            let mut s = self.state.lock().unwrap();
            if !s.in_flight.insert(h) {
                return ApplyResult::Ignored;
            }
            if !force && s.placed.contains(&h) {
                s.in_flight.remove(&h);
                return ApplyResult::Ignored;
            }
        }
        let mut info = None;
        let mut rule = None;
        let result = (|| -> windows::Result<ApplyResult> {
            info = self.probe.describe(h)?;
            let Some(w) = info.as_ref() else {
                return Ok(ApplyResult::NoMatch);
            };
            if !w.is_application_window {
                return Ok(ApplyResult::Ignored);
            }
            let set = self.state.lock().unwrap().set.clone();
            rule = rules::first_match(&set.rules, w).cloned();
            let Some(r) = rule.as_ref() else {
                return Ok(self.record(w, None, ApplyResult::NoMatch, 0, None));
            };
            self.apply_to_window(w, r, &set, cancel)
        })();
        let result = match result {
            Ok(r) => r,
            Err(e) => {
                self.log.add(ApplyEntry {
                    at: SystemTime::now(),
                    handle: h,
                    title: info.map(|w| w.title).unwrap_or_default(),
                    rule_name: rule.map(|r| r.name),
                    result: ApplyResult::Resisted,
                    attempts: 0,
                    detail: Some(format!("error: {e}")),
                });
                ApplyResult::Resisted
            }
        };
        self.state.lock().unwrap().in_flight.remove(&h);
        result
    }
    pub fn apply_rule(
        &self,
        rule: &Rule,
        handles: impl IntoIterator<Item = isize>,
        cancel: &Cancellation,
    ) -> usize {
        let set = self.state.lock().unwrap().set.clone();
        let mut applied = 0;
        for h in handles {
            if cancel.is_cancelled() {
                break;
            }
            if !self.state.lock().unwrap().in_flight.insert(h) {
                continue;
            }
            let result = (|| -> windows::Result<ApplyResult> {
                let Some(w) = self.probe.describe(h)? else {
                    return Ok(ApplyResult::NoMatch);
                };
                if !w.is_application_window || !rules::matches(rule, &w) {
                    return Ok(ApplyResult::Ignored);
                }
                self.apply_to_window(&w, rule, &set, cancel)
            })();
            match result {
                Ok(ApplyResult::Applied) => applied += 1,
                Err(e) => self.log.add(ApplyEntry {
                    at: SystemTime::now(),
                    handle: h,
                    title: String::new(),
                    rule_name: Some(rule.name.clone()),
                    result: ApplyResult::Resisted,
                    attempts: 0,
                    detail: Some(format!("error: {e}")),
                }),
                _ => {}
            }
            self.state.lock().unwrap().in_flight.remove(&h);
        }
        applied
    }
    fn apply_to_window(
        &self,
        w: &windows::WindowInfo,
        r: &Rule,
        set: &RuleSet,
        cancel: &Cancellation,
    ) -> windows::Result<ApplyResult> {
        let ticks = self.probe.start_ticks_of(w.process_id);
        if r.apply == ApplyMode::First
            && !self
                .state
                .lock()
                .unwrap()
                .first_seen
                .insert((r.name.clone(), w.process_id, ticks))
        {
            return Ok(self.record(
                w,
                Some(r),
                ApplyResult::Ignored,
                0,
                Some("ya se colocó la primera ventana".into()),
            ));
        }
        let aliases = &r.place.monitor_aliases;
        let alias = if aliases.is_empty() {
            String::new()
        } else if r.apply != ApplyMode::Rotate {
            aliases[0].clone()
        } else {
            let mut s = self.state.lock().unwrap();
            let next = s.rotation.entry(r.name.clone()).or_default();
            let alias = aliases[*next].clone();
            *next = (*next + 1) % aliases.len();
            alias
        };
        let Some(declared) = set.monitor(&alias) else {
            return Ok(self.record(
                w,
                Some(r),
                ApplyResult::Skipped,
                0,
                Some(format!(
                    "el alias '{alias}' no está declarado en el bloque monitors"
                )),
            ));
        };
        let resolution = self.monitors.resolve_detailed(
            &MonitorId(declared.path.clone()),
            r.if_missing,
            w.bounds,
        );
        let Some(m) = resolution.monitor else {
            return Ok(self.record(
                w,
                Some(r),
                ApplyResult::Skipped,
                0,
                Some(format!(
                    "el monitor '{alias}' no está conectado y la política es {:?}",
                    r.if_missing
                )),
            ));
        };
        let target = windows::compute(&m, r.place.state, r.place.rect, w.bounds, set.rect_space());
        let bleed = r
            .bleed
            .unwrap_or_else(|| self.probe.measure_content_inset(w.handle));
        let expected = if r.place.state == WindowState::Normal {
            target.expected_bounds.expand(bleed)
        } else {
            target.expected_bounds
        };
        let outcome = self.retries.run(
            w.handle,
            r.effective_retry_ms(),
            expected,
            || {
                self.placer
                    .apply(w.handle, w.process_id, ticks, &target, bleed)
            },
            cancel,
            r.place.state,
            m.bounds,
        )?;
        let mut detail = format!("{} {:?}", m.gdi_name, r.place.state);
        if resolution.matched == MonitorMatch::StableKey {
            detail.push_str(&format!(
                "; resuelto por panel+UID, el path de '{alias}' quedó viejo"
            ));
        }
        if !outcome.settled
            && let Some(last) = outcome.observed.last()
        {
            detail.push_str(&format!("; último rect observado {last}"));
        }
        self.state.lock().unwrap().placed.insert(w.handle);
        Ok(self.record(
            w,
            Some(r),
            if outcome.settled {
                ApplyResult::Applied
            } else {
                ApplyResult::Resisted
            },
            outcome.attempts,
            Some(detail),
        ))
    }
    fn record(
        &self,
        w: &windows::WindowInfo,
        r: Option<&Rule>,
        result: ApplyResult,
        attempts: usize,
        detail: Option<String>,
    ) -> ApplyResult {
        self.log.add(ApplyEntry {
            at: SystemTime::now(),
            handle: w.handle,
            title: w.title.clone(),
            rule_name: r.map(|r| r.name.clone()),
            result,
            attempts,
            detail,
        });
        result
    }
}
#[cfg(windows)]
mod watcher;
#[cfg(windows)]
pub use watcher::WindowWatcher;
