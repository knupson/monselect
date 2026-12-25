use super::*;
use yaml_rust2::Yaml;
mod node_tree;
#[derive(Clone, Debug, thiserror::Error)]
#[error("{0}")]
pub struct FormatError(pub String);
impl From<std::io::Error> for FormatError {
    fn from(e: std::io::Error) -> Self {
        Self(e.to_string())
    }
}
fn get<'a>(node: &'a Yaml, key: &str) -> Option<&'a Yaml> {
    node.as_hash()?
        .iter()
        .find(|(k, _)| k.as_str().is_some_and(|s| s.eq_ignore_ascii_case(key)))
        .map(|(_, v)| v)
}
fn scalar(v: &Yaml) -> Option<String> {
    match v {
        Yaml::String(s) => Some(s.clone()),
        Yaml::Integer(n) => Some(n.to_string()),
        Yaml::Boolean(b) => Some(b.to_string()),
        Yaml::Real(s) => Some(s.clone()),
        _ => None,
    }
}
fn text(v: &Yaml, key: &str) -> Option<String> {
    scalar(get(v, key)?).filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("null"))
}
fn ints(v: &Yaml, key: &str) -> Result<Option<Vec<i32>>, FormatError> {
    let Some(list) = get(v, key).and_then(Yaml::as_vec) else {
        return Ok(None);
    };
    list.iter()
        .filter_map(scalar)
        .map(|s| {
            s.trim()
                .parse()
                .map_err(|_| FormatError(format!("{key} tiene un valor no numérico: '{s}'.")))
        })
        .collect::<Result<Vec<_>, _>>()
        .map(Some)
}
fn invalid(raw: &str, field: &str, options: &str) -> FormatError {
    FormatError(format!(
        "'{raw}' no es un valor válido para {field}. Opciones: {options}."
    ))
}
fn missing(raw: &str) -> Result<IfMissing, FormatError> {
    match raw.trim().to_lowercase().as_str() {
        "skip" | "0" => Ok(IfMissing::Skip),
        "primary" | "1" => Ok(IfMissing::Primary),
        "nearest" | "2" => Ok(IfMissing::Nearest),
        _ => Err(invalid(raw, "if_missing", "skip, primary, nearest")),
    }
}
fn state(raw: &str) -> Result<WindowState, FormatError> {
    match raw.trim().to_lowercase().as_str() {
        "normal" | "0" => Ok(WindowState::Normal),
        "maximized" | "1" => Ok(WindowState::Maximized),
        "minimized" | "2" => Ok(WindowState::Minimized),
        "borderless" | "3" => Ok(WindowState::Borderless),
        _ => Err(invalid(
            raw,
            "state",
            "normal, maximized, minimized, borderless",
        )),
    }
}
fn apply(raw: &str) -> Result<ApplyMode, FormatError> {
    match raw.trim().to_lowercase().as_str() {
        "all" | "0" => Ok(ApplyMode::All),
        "first" | "1" => Ok(ApplyMode::First),
        "rotate" | "2" => Ok(ApplyMode::Rotate),
        _ => Err(invalid(raw, "apply", "all, first, rotate")),
    }
}
pub fn parse(input: &str) -> Result<RuleSet, FormatError> {
    let docs = node_tree::load(input.trim_start_matches('\u{feff}'))
        .map_err(|e| FormatError(format!("rules.yaml no es YAML válido: {e}")))?;
    let Some(root) = docs.first() else {
        return Ok(RuleSet::default());
    };
    if root.as_hash().is_none() {
        return Err(FormatError(
            "rules.yaml tiene que empezar con un mapa de claves.".into(),
        ));
    }
    let mut set = RuleSet {
        version: text(root, "version")
            .and_then(|s| s.trim().parse::<i64>().ok())
            .unwrap_or(1) as i32,
        ..RuleSet::default()
    };
    if let Some(monitors) = get(root, "monitors").and_then(Yaml::as_hash) {
        for (key, value) in monitors {
            let alias = scalar(key).unwrap_or_default();
            if value.as_hash().is_none() {
                return Err(FormatError(format!(
                    "El monitor '{alias}' tiene que ser un mapa con path y label."
                )));
            }
            let path = text(value, "path")
                .ok_or_else(|| FormatError(format!("El monitor '{alias}' no tiene path.")))?;
            let label = text(value, "label").unwrap_or_else(|| alias.clone());
            if let Some((_, v)) = set
                .monitors
                .iter_mut()
                .find(|(a, _)| monitor_alias_eq(a, &alias))
            {
                *v = MonitorAlias { path, label };
            } else {
                set.monitors.push((alias, MonitorAlias { path, label }));
            }
        }
    }
    let mut default_missing = IfMissing::Skip;
    let mut default_retry = DEFAULT_RETRY_MS.to_vec();
    if let Some(d) = get(root, "defaults").filter(|n| n.as_hash().is_some()) {
        if let Some(s) = text(d, "if_missing") {
            default_missing = missing(&s)?;
        }
        if let Some(s) = ints(d, "retry_ms")? {
            default_retry = s;
        }
    }
    if let Some(rules) = get(root, "rules") {
        let seq = rules
            .as_vec()
            .ok_or_else(|| FormatError("rules tiene que ser una lista.".into()))?;
        for entry in seq {
            if entry.as_hash().is_none() {
                return Err(FormatError("Cada regla tiene que ser un mapa.".into()));
            }
            let name =
                text(entry, "name").unwrap_or_else(|| format!("regla {}", set.rules.len() + 1));
            let criteria = if let Some(m) = get(entry, "match").filter(|n| n.as_hash().is_some()) {
                MatchCriteria {
                    exe: text(m, "exe"),
                    command_line: text(m, "cmdline"),
                    class_name: text(m, "class"),
                    title: text(m, "title"),
                    aumid: text(m, "aumid"),
                }
            } else {
                MatchCriteria::default()
            };
            let p = get(entry, "place")
                .filter(|n| n.as_hash().is_some())
                .ok_or_else(|| FormatError(format!("La regla '{name}' no tiene bloque place.")))?;
            let monitor = get(p, "monitor").ok_or_else(|| {
                FormatError(format!("La regla '{name}' no dice a qué monitor va."))
            })?;
            let aliases = if let Some(v) = scalar(monitor).filter(|s| !s.is_empty()) {
                vec![v]
            } else if let Some(seq) = monitor.as_vec() {
                seq.iter()
                    .filter_map(scalar)
                    .filter(|s| !s.is_empty())
                    .collect()
            } else {
                return Err(FormatError(format!(
                    "La regla '{name}' tiene un monitor que no es ni un alias ni una lista de alias."
                )));
            };
            let rect = if let Some(v) = ints(p, "rect")? {
                if v.len() != 4 {
                    return Err(FormatError("rect tiene que tener exactamente cuatro enteros: [left, top, right, bottom].".into()));
                }
                if v[2] <= v[0] || v[3] <= v[1] {
                    return Err(FormatError(format!(
                        "rect [{}, {}, {}, {}] no es válido: right tiene que ser mayor que left y bottom mayor que top.",
                        v[0], v[1], v[2], v[3]
                    )));
                }
                Some(Rect::new(v[0], v[1], v[2], v[3]))
            } else {
                None
            };
            let place = RulePlacement {
                monitor_aliases: aliases,
                state: state(&text(p, "state").unwrap_or_else(|| "normal".into()))?,
                rect,
            };
            let mut rule = Rule::new(name.clone(), criteria, place);
            rule.enabled = text(entry, "enabled").as_deref() != Some("false");
            rule.apply = apply(&text(entry, "apply").unwrap_or_else(|| "all".into()))?;
            rule.if_missing = if let Some(v) = text(entry, "if_missing") {
                missing(&v)?
            } else {
                default_missing
            };
            rule.retry_ms = Some(ints(entry, "retry_ms")?.unwrap_or_else(|| default_retry.clone()));
            rule.bleed=match text(entry,"bleed"){None=>None,Some(s) if s.eq_ignore_ascii_case("auto")=>None,Some(s)=>Some(s.trim().parse().map_err(|_|FormatError(format!("La regla '{name}' tiene un bleed inválido: '{s}'. Tiene que ser 'auto' o un número de píxeles.")))?)};
            if rule.apply == ApplyMode::Rotate && rule.place.monitor_aliases.len() < 2 {
                return Err(FormatError(format!(
                    "La regla '{name}' usa apply: rotate pero place.monitor no es una lista de dos o más alias."
                )));
            }
            set.rules.push(rule);
        }
    }
    Ok(set)
}
fn quote(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c < ' ' => out.push_str(&format!("\\x{:02x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}
fn list(v: &[i32]) -> String {
    v.iter().map(i32::to_string).collect::<Vec<_>>().join(", ")
}
pub fn render_rule(r: &Rule) -> String {
    let mut s = format!("  - name: {}\r\n", quote(&r.name));
    if !r.enabled {
        s.push_str("    enabled: false\r\n");
    }
    s.push_str("    match:\r\n");
    for (k, v) in [
        ("exe", &r.criteria.exe),
        ("cmdline", &r.criteria.command_line),
        ("class", &r.criteria.class_name),
        ("title", &r.criteria.title),
        ("aumid", &r.criteria.aumid),
    ] {
        if let Some(v) = v {
            s.push_str(&format!("      {k}: {}\r\n", quote(v)));
        }
    }
    s.push_str("    place:\r\n");
    let aliases = &r.place.monitor_aliases;
    let monitor = if aliases.len() == 1 {
        aliases[0].clone()
    } else {
        format!("[{}]", aliases.join(", "))
    };
    s.push_str(&format!(
        "      monitor: {monitor}\r\n      state: {}\r\n",
        format!("{:?}", r.place.state).to_lowercase()
    ));
    if let Some(r) = r.place.rect {
        s.push_str(&format!(
            "      rect: [{}, {}, {}, {}]\r\n",
            r.left, r.top, r.right, r.bottom
        ));
    }
    if r.apply != ApplyMode::All {
        s.push_str(&format!(
            "    apply: {}\r\n",
            format!("{:?}", r.apply).to_lowercase()
        ));
    }
    if r.if_missing != IfMissing::Skip {
        s.push_str(&format!(
            "    if_missing: {}\r\n",
            format!("{:?}", r.if_missing).to_lowercase()
        ));
    }
    if let Some(v) = &r.retry_ms {
        s.push_str(&format!("    retry_ms: [{}]\r\n", list(v)));
    }
    if let Some(v) = r.bleed {
        s.push_str(&format!("    bleed: {v}\r\n"));
    }
    s
}
pub fn render(set: &RuleSet) -> String {
    let mut s = format!("version: {}\r\n", set.version);
    if !set.monitors.is_empty() {
        s.push_str("\r\nmonitors:\r\n");
        for (alias, m) in &set.monitors {
            s.push_str(&format!(
                "  {alias}:\r\n    path: '{}'\r\n    label: {}\r\n",
                m.path,
                quote(&m.label)
            ));
        }
    }
    s.push_str(&format!(
        "\r\ndefaults:\r\n  if_missing: skip\r\n  retry_ms: [{}]\r\n\r\nrules:\r\n",
        list(&DEFAULT_RETRY_MS)
    ));
    for rule in &set.rules {
        s.push_str(&render_rule(rule));
    }
    s
}
pub fn load(path: &Path) -> Result<RuleSet, FormatError> {
    match std::fs::read_to_string(path) {
        Ok(text) => parse(&text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(RuleSet::default()),
        Err(e) => Err(e.into()),
    }
}
pub fn save(path: &Path, set: &RuleSet) -> Result<(), FormatError> {
    use crate::safe_file::{atomic_write, backup_path, read_for_backup, refuse_reparse};
    refuse_reparse(path)?;
    let backup = backup_path(path);
    refuse_reparse(&backup)?;
    if path.exists() {
        atomic_write(&backup, &read_for_backup(path)?)?;
    }
    atomic_write(path, render(set).as_bytes())?;
    Ok(())
}
pub fn update(
    path: &Path,
    mutate: impl FnOnce(&RuleSet) -> Result<Option<RuleSet>, FormatError>,
) -> Result<RuleSet, FormatError> {
    let _guard = crate::win32::FileMutex::acquire(path).map_err(|e| FormatError(e.to_string()))?;
    let current = if path.exists() {
        load(path)?
    } else {
        RuleSet::default()
    };
    if let Some(updated) = mutate(&current)? {
        save(path, &updated)?;
        Ok(updated)
    } else {
        Ok(current)
    }
}
