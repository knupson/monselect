use crate::open_window_row::file_name_of_path;
use monselect_core::{
    rules::{self, Rule},
    windows::WindowInfo,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuleRow {
    pub rule: Rule,
    pub match_summary: String,
    pub destination: String,
    pub state_label: String,
    pub match_count: usize,
}

impl RuleRow {
    pub fn accessible_name(&self, number: usize) -> String {
        format!(
            "Regla {number}: {} — {} — {} — {}",
            self.rule.name,
            self.destination,
            self.state_label,
            self.match_count_label()
        )
    }

    pub fn match_count_label(&self) -> String {
        if self.match_count == 0 {
            "0 — no matchea ninguna".to_owned()
        } else {
            self.match_count.to_string()
        }
    }

    pub fn from(rule: Rule, open_windows: Option<&[WindowInfo]>) -> Self {
        let mut parts = Vec::new();
        if let Some(exe) = &rule.criteria.exe {
            parts.push(format!("exe: {}", exe_label(exe)));
        }
        if let Some(cls) = &rule.criteria.class_name {
            parts.push(format!("class: {cls}"));
        }
        if let Some(cmd) = &rule.criteria.command_line {
            parts.push(format!("cmdline: {cmd}"));
        }
        if let Some(title) = &rule.criteria.title {
            parts.push(format!("title: {title}"));
        }
        if let Some(aumid) = &rule.criteria.aumid {
            parts.push(format!("aumid: {aumid}"));
        }

        let match_summary = if parts.is_empty() {
            "(cualquier ventana)".to_owned()
        } else {
            parts.join("  ·  ")
        };
        let destination = if rule.place.monitor_aliases.is_empty() {
            "(sin monitor)".to_owned()
        } else {
            rule.place.monitor_aliases.join(" → ")
        };
        let state_label = format!("{:?}", rule.place.state);
        let match_count = open_windows
            .map(|windows| count_matches(&rule, windows))
            .unwrap_or(0);

        Self {
            rule,
            match_summary,
            destination,
            state_label,
            match_count,
        }
    }
}

fn count_matches(rule: &Rule, open_windows: &[WindowInfo]) -> usize {
    open_windows
        .iter()
        .filter(|w| rules::matches(rule, w))
        .count()
}

/// Un exe entre barras es una regex: mostrar el nombre de archivo de un patrón
/// da vacío (termina en '/'), así que se muestra el patrón completo.
fn exe_label(exe: &str) -> &str {
    if exe.len() > 2 && exe.starts_with('/') && exe.ends_with('/') {
        exe
    } else {
        file_name_of_path(exe)
    }
}

#[cfg(test)]
mod exe_label_tests {
    use super::exe_label;

    #[test]
    fn a_path_shows_its_file_name() {
        assert_eq!(
            "chrome.exe",
            exe_label("C:/Program Files/Google/Chrome/Application/chrome.exe")
        );
    }

    #[test]
    fn a_regex_shows_the_whole_pattern() {
        let pattern = r"/^C:\\Program Files\\WindowsApps\\Claude_[\d.]+_x64__pzs8sxrjxfjjc\\app\\claude\.exe$/";
        assert_eq!(pattern, exe_label(pattern));
    }
}
