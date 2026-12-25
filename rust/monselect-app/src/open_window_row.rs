use crate::{bootstrap::Bootstrap, top_level_windows};
use monselect_core::{
    monitors::MonitorSystem,
    rules::{self, RuleSet},
    win32::{self, Rect},
    windows::{WindowDescriber, WindowInfo, WindowSystem},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenWindowRow {
    pub handle: isize,
    pub title: String,
    pub process: String,
    pub exe_path: String,
    pub class_name: String,
    pub command_line: String,
    pub monitor_label: String,
    pub state_label: String,
    pub matched_rule: String,
    pub info: WindowInfo,
    pub visible_bounds: Rect,
}

impl OpenWindowRow {
    pub fn accessible_name(&self) -> String {
        format!(
            "{} — {} — {} — {}",
            self.title, self.process, self.monitor_label, self.state_label
        )
    }

    pub fn map_accessible_name(&self) -> String {
        format!("{} en {}", self.title, self.monitor_label)
    }
}

pub fn build(bootstrap: &Bootstrap) -> Vec<OpenWindowRow> {
    let set = bootstrap.current_rule_set();
    build_from(
        top_level_windows::enumerate(),
        bootstrap.probe().as_ref(),
        bootstrap.window_system().as_ref(),
        bootstrap.monitor_system().as_ref(),
        &set,
    )
}

pub fn build_from(
    handles: impl IntoIterator<Item = isize>,
    probe: &dyn WindowDescriber,
    window_system: &dyn WindowSystem,
    monitor_system: &dyn MonitorSystem,
    set: &RuleSet,
) -> Vec<OpenWindowRow> {
    let mut rows = Vec::new();

    for handle in handles {
        let Ok(Some(info)) = probe.describe(handle) else {
            continue;
        };
        if info.title.is_empty() {
            continue;
        }

        let visible = window_system.get_visible_bounds(handle);
        let monitor = monitor_system.get_monitor_for_rect(info.bounds);
        let monitor_label = match monitor {
            None => "?".to_owned(),
            Some(m) => set
                .alias_for(&m.id)
                .map(str::to_owned)
                .unwrap_or(m.gdi_name),
        };
        let matched = rules::first_match(&set.rules, &info)
            .map(|r| r.name.clone())
            .unwrap_or_default();

        rows.push(OpenWindowRow {
            handle,
            title: info.title.clone(),
            process: process_name(&info),
            exe_path: info
                .exe_path
                .clone()
                .unwrap_or_else(|| "(sin acceso)".to_owned()),
            class_name: info.class_name.clone(),
            command_line: info
                .command_line
                .clone()
                .unwrap_or_else(|| "(sin acceso)".to_owned()),
            monitor_label,
            state_label: format!("{:?}", info.current_state),
            matched_rule: matched,
            info,
            visible_bounds: visible,
        });
    }

    rows.sort_by(|a, b| {
        a.title
            .to_lowercase()
            .cmp(&b.title.to_lowercase())
            .then_with(|| a.title.cmp(&b.title))
    });
    rows
}

pub fn process_name(info: &WindowInfo) -> String {
    if let Some(exe) = info.exe_path.as_deref() {
        return file_stem_of_path(exe).to_owned();
    }
    if info.process_id != 0
        && let Some(exe) = win32::exe_path(info.process_id)
    {
        return file_stem_of_path(&exe).to_owned();
    }
    String::new()
}

pub fn process_name_or_question(info: &WindowInfo) -> String {
    let name = process_name(info);
    if name.is_empty() {
        "?".to_owned()
    } else {
        name
    }
}

pub fn file_stem_of_path(path: &str) -> &str {
    let file_name = file_name_of_path(path);
    match file_name.rfind('.') {
        Some(dot) if dot > 0 => &file_name[..dot],
        _ => file_name,
    }
}

pub fn file_name_of_path(path: &str) -> &str {
    path.rsplit(['\\', '/', ':']).next().unwrap_or(path)
}
