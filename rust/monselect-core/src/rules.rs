use crate::{
    monitors::{IfMissing, MonitorId, MonitorInfo, MonitorMatch, MonitorRegistry, MonitorSystem},
    win32::Rect,
    windows::{RectSpace, WindowInfo, WindowState},
};
use std::{path::Path, sync::Arc};
mod yaml_store;
pub use yaml_store::*;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ApplyMode {
    #[default]
    All,
    First,
    Rotate,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MatchCriteria {
    pub exe: Option<String>,
    pub command_line: Option<String>,
    pub class_name: Option<String>,
    pub title: Option<String>,
    pub aumid: Option<String>,
}
impl MatchCriteria {
    pub fn is_empty(&self) -> bool {
        self.exe.is_none()
            && self.command_line.is_none()
            && self.class_name.is_none()
            && self.title.is_none()
            && self.aumid.is_none()
    }
}
pub const MONITOR_RELATIVE_RECT_VERSION: i32 = 2;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RulePlacement {
    pub monitor_aliases: Vec<String>,
    pub state: WindowState,
    pub rect: Option<Rect>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rule {
    pub name: String,
    pub criteria: MatchCriteria,
    pub place: RulePlacement,
    pub enabled: bool,
    pub apply: ApplyMode,
    pub if_missing: IfMissing,
    pub retry_ms: Option<Vec<i32>>,
    pub bleed: Option<i32>,
}
pub const DEFAULT_RETRY_MS: [i32; 4] = [0, 150, 400, 800];
impl Rule {
    pub fn new(name: impl Into<String>, criteria: MatchCriteria, place: RulePlacement) -> Self {
        Self {
            name: name.into(),
            criteria,
            place,
            enabled: true,
            apply: ApplyMode::All,
            if_missing: IfMissing::Skip,
            retry_ms: None,
            bleed: None,
        }
    }
    pub fn effective_retry_ms(&self) -> &[i32] {
        self.retry_ms.as_deref().unwrap_or(&DEFAULT_RETRY_MS)
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MonitorAlias {
    pub path: String,
    pub label: String,
}
/// Orden de inserción preservado; la búsqueda de alias ignora mayúsculas.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuleSet {
    pub version: i32,
    pub monitors: Vec<(String, MonitorAlias)>,
    pub rules: Vec<Rule>,
}
impl Default for RuleSet {
    fn default() -> Self {
        Self {
            version: 1,
            monitors: Vec::new(),
            rules: Vec::new(),
        }
    }
}
impl RuleSet {
    pub fn rect_space(&self) -> RectSpace {
        if self.version >= 2 {
            RectSpace::Monitor
        } else {
            RectSpace::Desktop
        }
    }
    pub fn monitor(&self, alias: &str) -> Option<&MonitorAlias> {
        self.monitors
            .iter()
            .find(|(k, _)| monitor_alias_eq(k, alias))
            .map(|(_, v)| v)
    }
    pub fn alias_for(&self, id: &MonitorId) -> Option<&str> {
        self.monitors
            .iter()
            .find(|(_, m)| MonitorId(m.path.clone()) == *id)
            .map(|(a, _)| a.as_str())
    }
}
fn wrapped(p: &str) -> Option<&str> {
    if p.len() > 2 && p.starts_with('/') && p.ends_with('/') {
        Some(&p[1..p.len() - 1])
    } else {
        None
    }
}
fn monitor_alias_eq(a: &str, b: &str) -> bool {
    a.to_uppercase() == b.to_uppercase()
}

// Sustituto acotado del timeout de 100 ms de .NET: pasos, no tiempo de reloj.
const REGEX_BACKTRACK_LIMIT: usize = 1_000_000;

fn compile_regex(
    pattern: &str,
    ignore_case: bool,
) -> Result<fancy_regex::Regex, fancy_regex::Error> {
    fancy_regex::RegexBuilder::new(&dotnet_dollar(pattern))
        .case_insensitive(ignore_case)
        .backtrack_limit(REGEX_BACKTRACK_LIMIT)
        .build()
}

// Conserva el sujeto completo para lookaround y backreferences. La rama `$`
// mantiene las opciones (?m) del usuario; la otra agrega el LF final de .NET.
fn dotnet_dollar(pattern: &str) -> String {
    let mut out = String::with_capacity(pattern.len());
    let mut chars = pattern.chars().peekable();
    let mut in_class = false;
    let mut class_first = false;
    let mut class_can_negate = false;
    let mut verbose = false;
    let mut scopes = Vec::new();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                out.push(c);
                if let Some(next) = chars.next() {
                    out.push(next);
                }
                class_first = false;
            }
            '[' if !in_class => {
                in_class = true;
                class_first = true;
                class_can_negate = true;
                out.push(c);
            }
            '^' if in_class && class_first && class_can_negate => {
                class_can_negate = false;
                out.push(c);
            }
            ']' if in_class && !class_first => {
                in_class = false;
                out.push(c);
            }
            '$' if !in_class => out.push_str(r"(?:$|(?=\n\z))"),
            '(' if !in_class && chars.clone().take(2).eq(['?', '#']) => {
                out.push_str("(?#");
                chars.next();
                chars.next();
                for next in chars.by_ref() {
                    out.push(next);
                    if next == ')' {
                        break;
                    }
                }
            }
            '#' if !in_class && verbose => {
                out.push(c);
                for next in chars.by_ref() {
                    out.push(next);
                    if next == '\n' {
                        break;
                    }
                }
            }
            '(' if !in_class => {
                let mut probe = chars.clone();
                if probe.next() == Some('?') {
                    let mut flags = String::new();
                    while probe.peek().is_some_and(|c| "imsxUuRn-".contains(*c)) {
                        flags.push(probe.next().unwrap());
                    }
                    if !flags.is_empty()
                        && let Some(end @ (':' | ')')) = probe.next()
                    {
                        if end == ':' {
                            scopes.push(verbose);
                        }
                        let mut enabled = true;
                        for flag in flags.chars() {
                            match flag {
                                '-' => enabled = false,
                                'x' => verbose = enabled,
                                _ => (),
                            }
                        }
                        out.push_str("(?");
                        out.push_str(&flags);
                        out.push(end);
                        chars = probe;
                        continue;
                    }
                }
                scopes.push(verbose);
                out.push(c);
            }
            ')' if !in_class => {
                if let Some(previous) = scopes.pop() {
                    verbose = previous;
                }
                out.push(c);
            }
            _ => {
                class_first = false;
                out.push(c);
            }
        }
    }
    out
}

fn regex_matches(p: &str, a: &str, ignore_case: bool) -> bool {
    compile_regex(p, ignore_case).is_ok_and(|r| r.is_match(a).unwrap_or(false))
}

pub fn matches(rule: &Rule, w: &WindowInfo) -> bool {
    if !rule.enabled {
        return false;
    }
    let c = &rule.criteria;
    if let Some(p) = &c.exe {
        let Some(a) = &w.exe_path else {
            return false;
        };
        if !wrapped(p)
            .map(|r| regex_matches(r, a, true))
            .unwrap_or_else(|| {
                p.replace('/', "\\").trim_end_matches('\\').to_uppercase()
                    == a.replace('/', "\\").trim_end_matches('\\').to_uppercase()
            })
        {
            return false;
        }
    }
    if let Some(p) = &c.command_line {
        let Some(a) = &w.command_line else {
            return false;
        };
        if !wrapped(p)
            .map(|r| regex_matches(r, a, false))
            .unwrap_or_else(|| a.to_uppercase().contains(&p.to_uppercase()))
        {
            return false;
        }
    }
    if c.class_name.as_ref().is_some_and(|p| p != &w.class_name) {
        return false;
    }
    if c.title
        .as_ref()
        .is_some_and(|p| !regex_matches(p, &w.title, false))
    {
        return false;
    }
    if c.aumid
        .as_ref()
        .is_some_and(|p| Some(p) != w.aumid.as_ref())
    {
        return false;
    }
    true
}
pub fn first_match<'a>(rules: &'a [Rule], w: &WindowInfo) -> Option<&'a Rule> {
    rules.iter().find(|r| matches(r, w))
}
pub fn validate(rule: &Rule, set: &RuleSet) -> Vec<String> {
    let mut errors = Vec::new();
    if rule.name.trim().is_empty() {
        errors.push("La regla necesita un nombre.".into());
    }
    if rule.place.monitor_aliases.is_empty() {
        errors.push(format!(
            "La regla '{}' no dice a qué monitor va.",
            rule.name
        ));
    }
    for alias in &rule.place.monitor_aliases {
        if set.monitor(alias).is_none() {
            errors.push(format!(
                "el alias '{alias}' no está declarado en el bloque monitors"
            ));
        }
    }
    if let Some(t) = &rule.criteria.title
        && let Err(e) = compile_regex(t, false)
    {
        errors.push(format!("el regex de título no es válido: {e}"));
    }
    let mut probe = set.clone();
    probe.rules = vec![rule.clone()];
    if let Err(e) = parse(&render(&probe)) {
        errors.push(e.to_string());
    }
    errors
}
fn escape(text: &str) -> String {
    let mut s = String::new();
    for c in text.chars() {
        if "\\^$.|?*+()[]{}".contains(c) {
            s.push('\\');
        }
        s.push(c);
    }
    s
}
pub fn version_agnostic_exe(path: Option<&str>) -> Option<String> {
    let path = path?;
    let squirrel = regex::Regex::new(r"(?i)^(app-)\d+(?:\.\d+)*$").unwrap();
    let store = regex::Regex::new(r"^([^_]+_)\d+(?:\.\d+)+(_.+)$").unwrap();
    let mut wildcarded = false;
    let parts = path
        .split('\\')
        .map(|part| {
            if let Some(c) = squirrel.captures(part) {
                wildcarded = true;
                format!("{}[\\d.]+", escape(&c[1]))
            } else if let Some(c) = store.captures(part) {
                wildcarded = true;
                format!("{}[\\d.]+{}", escape(&c[1]), escape(&c[2]))
            } else {
                escape(part)
            }
        })
        .collect::<Vec<_>>();
    Some(if wildcarded {
        format!("/^{}$/", parts.join(r"\\"))
    } else {
        path.to_owned()
    })
}
pub fn suggested_title_substring(title: &str) -> String {
    let letters = regex::Regex::new(r"^\p{L}*").unwrap();
    letters
        .find(title)
        .unwrap()
        .as_str()
        .chars()
        .take_while(|c| c.len_utf16() == 1)
        .collect()
}
pub fn default_title_regex(title: &str) -> String {
    escape(&suggested_title_substring(title))
}
pub fn arguments_only(command: Option<&str>) -> Option<String> {
    let command = command?;
    if command.trim().is_empty() {
        return None;
    }
    let end = if let Some(rest) = command.strip_prefix('"') {
        rest.find('"').map(|n| n + 2).unwrap_or(command.len())
    } else {
        command.find(' ').unwrap_or(command.len())
    };
    let args = command[end..].trim_start();
    if args.is_empty() {
        None
    } else {
        Some(args.to_owned())
    }
}
#[derive(Default)]
pub struct CaptureOptions {
    pub include_command_line: bool,
    pub include_title: bool,
    pub title_regex: Option<String>,
    pub command_line_arguments: Option<String>,
    pub bleed: i32,
    pub literal_exe: bool,
}
pub fn window_to_rule(
    window: &WindowInfo,
    visible: Rect,
    monitor: Rect,
    alias: &str,
    name: &str,
    options: CaptureOptions,
) -> Result<Rule, FormatError> {
    if alias.trim().is_empty() {
        return Err(FormatError(
            "La ventana no tiene un alias de monitor resuelto contra el bloque monitors:.".into(),
        ));
    }
    let criteria = MatchCriteria {
        exe: if options.literal_exe {
            window.exe_path.clone()
        } else {
            version_agnostic_exe(window.exe_path.as_deref())
        },
        command_line: if options.include_command_line {
            options
                .command_line_arguments
                .or_else(|| arguments_only(window.command_line.as_deref()))
        } else {
            None
        },
        class_name: Some(window.class_name.clone()),
        title: if options.include_title {
            Some(
                options
                    .title_regex
                    .unwrap_or_else(|| default_title_regex(&window.title)),
            )
        } else {
            None
        },
        aumid: None,
    };
    let rect = if window.current_state == WindowState::Normal {
        Some(
            visible
                .expand(options.bleed.wrapping_neg())
                .translate(monitor.left.wrapping_neg(), monitor.top.wrapping_neg()),
        )
    } else {
        None
    };
    let mut rule = Rule::new(
        name,
        criteria,
        RulePlacement {
            monitor_aliases: vec![alias.to_owned()],
            state: window.current_state,
            rect,
        },
    );
    rule.bleed = Some(options.bleed);
    Ok(rule)
}
pub fn monitor_label(m: &MonitorInfo) -> String {
    format!(
        "{} {}x{}{}",
        m.gdi_name.trim_start_matches(['\\', '.']),
        m.bounds.width(),
        m.bounds.height(),
        if m.is_primary { " (principal)" } else { "" }
    )
}
pub fn seed(monitors: &[MonitorInfo]) -> RuleSet {
    let mut set = RuleSet {
        version: 2,
        ..RuleSet::default()
    };
    for m in monitors {
        let digits = m
            .gdi_name
            .chars()
            .filter(|c| c.is_ascii_digit())
            .collect::<String>();
        let base = if m.is_primary {
            "primary".into()
        } else if digits.is_empty() {
            "monitor".into()
        } else {
            format!("display{digits}")
        };
        let mut alias = base.clone();
        let mut i = 2;
        while set.monitor(&alias).is_some() {
            alias = format!("{base}{i}");
            i += 1;
        }
        set.monitors.push((
            alias,
            MonitorAlias {
                path: m.id.0.clone(),
                label: monitor_label(m),
            },
        ));
    }
    set
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RectMigration {
    pub rule_name: String,
    pub old_rect: Rect,
    pub new_rect: Rect,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RectSpaceMigrationResult {
    pub applied: bool,
    pub rects: Vec<RectMigration>,
}
pub fn migrate(
    path: &Path,
    monitors: Arc<dyn MonitorSystem>,
) -> Result<RectSpaceMigrationResult, FormatError> {
    if !path.exists() {
        return Ok(RectSpaceMigrationResult::default());
    }
    let registry = MonitorRegistry::new(monitors);
    let mut result = RectSpaceMigrationResult::default();
    update(path, |set| {
        if set.version >= 2 {
            return Ok(None);
        }
        let mut rects = Vec::new();
        for r in &set.rules {
            if let Some(rect) = r.place.rect {
                let Some(alias) = r.place.monitor_aliases.first().and_then(|a| set.monitor(a))
                else {
                    return Ok(None);
                };
                let Some(m) = registry.resolve(
                    &MonitorId(alias.path.clone()),
                    IfMissing::Skip,
                    Rect::default(),
                ) else {
                    return Ok(None);
                };
                rects.push(RectMigration {
                    rule_name: r.name.clone(),
                    old_rect: rect,
                    new_rect: rect
                        .translate(m.bounds.left.wrapping_neg(), m.bounds.top.wrapping_neg()),
                });
            }
        }
        let mut names = std::collections::HashSet::new();
        if rects.iter().any(|r| !names.insert(&r.rule_name)) {
            return Err(FormatError(
                "No se pueden migrar reglas con rect y nombre duplicado".into(),
            ));
        }
        let mut next = set.clone();
        next.version = 2;
        for r in &mut next.rules {
            if let Some(m) = rects.iter().find(|m| m.rule_name == r.name) {
                r.place.rect = Some(m.new_rect);
            }
        }
        result = RectSpaceMigrationResult {
            applied: true,
            rects,
        };
        Ok(Some(next))
    })?;
    Ok(result)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MonitorHealField {
    Path,
    Label,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MonitorHeal {
    pub alias: String,
    pub field: MonitorHealField,
    pub old_value: String,
    pub new_value: String,
}
pub fn heal(
    path: &Path,
    monitors: Arc<dyn MonitorSystem>,
) -> Result<Vec<MonitorHeal>, FormatError> {
    if !path.exists() {
        return Ok(Vec::new());
    }
    let registry = MonitorRegistry::new(monitors);
    let mut heals = Vec::new();
    let generated = regex::Regex::new(r"(?i)^DISPLAY\d+ \d+x\d+( \(principal\))?$").unwrap();
    update(path, |set| {
        let mut next = set.clone();
        for (alias, declared) in &mut next.monitors {
            let resolution = registry.resolve_detailed(
                &MonitorId(declared.path.clone()),
                IfMissing::Skip,
                Rect::default(),
            );
            let Some(m) = resolution.monitor else {
                continue;
            };
            if resolution.matched == MonitorMatch::StableKey {
                heals.push(MonitorHeal {
                    alias: alias.clone(),
                    field: MonitorHealField::Path,
                    old_value: declared.path.clone(),
                    new_value: m.id.0.clone(),
                });
                declared.path = m.id.0.clone();
            }
            let label = monitor_label(&m);
            if generated.is_match(&declared.label) && declared.label != label {
                heals.push(MonitorHeal {
                    alias: alias.clone(),
                    field: MonitorHealField::Label,
                    old_value: declared.label.clone(),
                    new_value: label.clone(),
                });
                declared.label = label;
            }
        }
        Ok(if heals.is_empty() { None } else { Some(next) })
    })?;
    Ok(heals)
}

#[cfg(test)]
mod regex_budget_tests {
    use super::*;

    #[test]
    fn exhausted_backtracking_budget_is_a_no_match() {
        let pattern = r"^(a+)+\1$";
        let title = format!("{}!", "a".repeat(100));
        assert!(matches!(
            compile_regex(pattern, false).unwrap().is_match(&title),
            Err(fancy_regex::Error::RuntimeError(
                fancy_regex::RuntimeError::BacktrackLimitExceeded
            ))
        ));
        assert!(!regex_matches(pattern, &title, false));
    }
}
