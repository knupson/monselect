use crate::win32::Rect;
use std::hash::{Hash, Hasher};
#[derive(Clone, Debug, Eq)]
pub struct MonitorId(pub String);
impl PartialEq for MonitorId {
    fn eq(&self, other: &Self) -> bool {
        self.0.to_uppercase() == other.0.to_uppercase()
    }
}
impl Hash for MonitorId {
    fn hash<H: Hasher>(&self, h: &mut H) {
        self.0.to_uppercase().hash(h)
    }
}
impl std::fmt::Display for MonitorId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MonitorInfo {
    pub id: MonitorId,
    pub gdi_name: String,
    pub bounds: Rect,
    pub work_area: Rect,
    pub is_primary: bool,
}
pub trait MonitorSystem: Send + Sync {
    fn get_monitors(&self) -> Vec<MonitorInfo>;
    fn get_monitor_for_rect(&self, rect: Rect) -> Option<MonitorInfo>;
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum IfMissing {
    #[default]
    Skip,
    Primary,
    Nearest,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MonitorMatch {
    None,
    Exact,
    StableKey,
    Fallback,
}
#[derive(Clone, Debug)]
pub struct MonitorResolution {
    pub monitor: Option<MonitorInfo>,
    pub matched: MonitorMatch,
}
pub fn stable_key_of(path: Option<&str>) -> Option<String> {
    let parts: Vec<_> = path?.split('#').collect();
    if parts.len() < 3 || parts[1].trim().is_empty() {
        return None;
    }
    for token in parts[2].split('&') {
        if token.len() > 3
            && token
                .get(..3)
                .is_some_and(|prefix| prefix.eq_ignore_ascii_case("UID"))
            && token[3..].bytes().all(|b| b.is_ascii_digit())
        {
            return Some(format!("{}#UID{}", parts[1].to_uppercase(), &token[3..]));
        }
    }
    None
}
pub struct MonitorRegistry {
    pub system: std::sync::Arc<dyn MonitorSystem>,
}
impl MonitorRegistry {
    pub fn new(system: std::sync::Arc<dyn MonitorSystem>) -> Self {
        Self { system }
    }
    pub fn monitors(&self) -> Vec<MonitorInfo> {
        self.system.get_monitors()
    }
    pub fn primary(&self) -> Option<MonitorInfo> {
        self.monitors().into_iter().find(|m| m.is_primary)
    }
    pub fn resolve(&self, id: &MonitorId, policy: IfMissing, anchor: Rect) -> Option<MonitorInfo> {
        self.resolve_detailed(id, policy, anchor).monitor
    }
    pub fn resolve_detailed(
        &self,
        id: &MonitorId,
        policy: IfMissing,
        anchor: Rect,
    ) -> MonitorResolution {
        let monitors = self.monitors();
        if let Some(m) = monitors.iter().find(|m| m.id == *id) {
            return MonitorResolution {
                monitor: Some(m.clone()),
                matched: MonitorMatch::Exact,
            };
        }
        if let Some(key) = stable_key_of(Some(&id.0)) {
            let found: Vec<_> = monitors
                .iter()
                .filter(|m| stable_key_of(Some(&m.id.0)).as_ref() == Some(&key))
                .collect();
            if found.len() == 1 {
                return MonitorResolution {
                    monitor: Some(found[0].clone()),
                    matched: MonitorMatch::StableKey,
                };
            }
        }
        let monitor = match policy {
            IfMissing::Skip => None,
            IfMissing::Primary => self.primary(),
            IfMissing::Nearest => monitors
                .into_iter()
                .min_by(|a, b| distance(a.bounds, anchor).total_cmp(&distance(b.bounds, anchor))),
        };
        let matched = if monitor.is_some() {
            MonitorMatch::Fallback
        } else {
            MonitorMatch::None
        };
        MonitorResolution { monitor, matched }
    }
}
fn distance(a: Rect, b: Rect) -> f64 {
    let dx = (a.left as f64 + a.width() as f64 / 2.) - (b.left as f64 + b.width() as f64 / 2.);
    let dy = (a.top as f64 + a.height() as f64 / 2.) - (b.top as f64 + b.height() as f64 / 2.);
    dx * dx + dy * dy
}
#[cfg(windows)]
pub use crate::win32::Win32MonitorSystem;
