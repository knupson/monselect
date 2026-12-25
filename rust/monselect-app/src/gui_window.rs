use crate::{
    bootstrap::Bootstrap,
    capture_window_dialog::{CaptureDialogOutcome, CaptureWindowDialogState},
    converters::{DEFAULT_TAIL_TRUNCATE_MAX, index_plus_one, tail_truncate},
    create_rule_dialog::{CreateRuleDialogOutcome, CreateRuleDialogState},
    desktop_map,
    open_window_row::{self, OpenWindowRow},
    rule_editor_dialog::{RuleEditorDialogState, RuleEditorOutcome},
    rule_row::RuleRow,
    tokens, top_level_windows,
    tray_host::TrayHost,
};
use eframe::egui::{
    self, Align, Button, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Frame, Layout,
    Margin, Pos2, Rect as EguiRect, RichText, ScrollArea, Sense, Stroke, StrokeKind, Vec2,
    ViewportCommand,
};
use monselect_core::{
    rules::{self, Rule, RuleSet},
    windows::WindowInfo,
};
use std::{
    os::windows::ffi::OsStrExt,
    sync::{Arc, mpsc},
};
use windows::{
    Win32::{
        Foundation::HWND,
        System::Threading::{GetCurrentProcessId, GetCurrentThreadId},
        UI::WindowsAndMessaging::{
            FindWindowW, GetWindowThreadProcessId, IDYES, MB_ICONERROR, MB_ICONINFORMATION,
            MB_ICONQUESTION, MB_ICONWARNING, MB_OK, MB_SETFOREGROUND, MB_TASKMODAL, MB_YESNO,
            MESSAGEBOX_RESULT, MESSAGEBOX_STYLE, MessageBoxW,
        },
    },
    core::{PCWSTR, w},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActiveTab {
    OpenWindows,
    Rules,
}

pub(crate) enum ActiveDialog {
    None,
    Capture(CaptureWindowDialogState),
    CreateRule(CreateRuleDialogState),
    EditRule(RuleEditorDialogState),
}

impl ActiveDialog {
    pub(crate) fn allows_main_actions(&self) -> bool {
        matches!(self, Self::None)
    }

    pub(crate) fn try_open(&mut self, dialog: Self) -> bool {
        if !self.allows_main_actions() {
            return false;
        }
        *self = dialog;
        true
    }
}

enum RowAction {
    ToggleEnabled(String),
    MoveUp(String),
    MoveDown(String),
    Edit(Rule),
    Apply(Rule),
    Delete(String),
}

pub struct GuiApp {
    bootstrap: Arc<Bootstrap>,
    tray_host: TrayHost,
    config_listener_id: u64,
    config_dirty_rx: mpsc::Receiver<()>,
    apply_done_tx: mpsc::Sender<(String, usize)>,
    apply_done_rx: mpsc::Receiver<(String, usize)>,
    active_tab: ActiveTab,
    open_window_rows: Vec<OpenWindowRow>,
    rule_rows: Vec<RuleRow>,
    selected_handle: Option<isize>,
    selected_rule_name: Option<String>,
    include_cmdline: bool,
    include_title: bool,
    active_dialog: ActiveDialog,
}

impl GuiApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        bootstrap: Arc<Bootstrap>,
        tray_host: TrayHost,
    ) -> Self {
        apply_theme(&cc.egui_ctx);
        tray_host.controller().set_egui_context(cc.egui_ctx.clone());

        let (config_dirty_tx, config_dirty_rx) = mpsc::channel();
        let egui_ctx = cc.egui_ctx.clone();
        let config_listener_id = bootstrap.subscribe_config_changed(Arc::new(move || {
            let _ = config_dirty_tx.send(());
            egui_ctx.request_repaint();
        }));

        let (apply_done_tx, apply_done_rx) = mpsc::channel();

        let mut app = Self {
            bootstrap,
            tray_host,
            config_listener_id,
            config_dirty_rx,
            apply_done_tx,
            apply_done_rx,
            active_tab: ActiveTab::OpenWindows,
            open_window_rows: Vec::new(),
            rule_rows: Vec::new(),
            selected_handle: None,
            selected_rule_name: None,
            include_cmdline: false,
            include_title: false,
            active_dialog: ActiveDialog::None,
        };
        app.refresh_all();
        app
    }

    pub fn refresh_all(&mut self) {
        self.refresh_open_windows();
        self.refresh_rules();
    }

    pub fn refresh_open_windows(&mut self) {
        let previously_selected = self.selected_handle;
        self.open_window_rows = open_window_row::build(&self.bootstrap);
        self.selected_handle = previously_selected.and_then(|h| {
            self.open_window_rows
                .iter()
                .find(|r| r.handle == h)
                .map(|r| r.handle)
        });
    }

    pub fn refresh_rules(&mut self) {
        let set = self.bootstrap.current_rule_set();
        let open_windows = self.describe_open_windows();
        self.rule_rows = set
            .rules
            .into_iter()
            .map(|r| RuleRow::from(r, Some(&open_windows)))
            .collect();
    }

    fn describe_open_windows(&self) -> Vec<WindowInfo> {
        top_level_windows::enumerate()
            .into_iter()
            .filter_map(|h| self.bootstrap.probe().describe(h).ok().flatten())
            .filter(|info| !info.title.is_empty())
            .collect()
    }

    fn selected_open_window(&self) -> Option<&OpenWindowRow> {
        let h = self.selected_handle?;
        self.open_window_rows.iter().find(|r| r.handle == h)
    }

    fn start_create_rule_flow(&mut self) {
        if !self.active_dialog.allows_main_actions() {
            return;
        }
        let Some(selected) = self.selected_open_window().cloned() else {
            return;
        };
        let state = CaptureWindowDialogState::new(&self.bootstrap, selected.handle, selected.title);
        self.active_dialog.try_open(ActiveDialog::Capture(state));
    }

    fn on_capture_confirmed(&mut self, row: OpenWindowRow) {
        let set = self.bootstrap.current_rule_set();
        let monitor = self
            .bootstrap
            .monitor_system()
            .get_monitor_for_rect(row.info.bounds);
        let alias = monitor
            .as_ref()
            .and_then(|m| set.alias_for(&m.id).map(str::to_owned));

        let (Some(monitor), Some(alias)) = (monitor, alias) else {
            show_warning_box(
                "No se puede crear la regla",
                "El monitor donde quedó esta ventana no tiene alias en el bloque monitors: de rules.yaml. Reiniciá MonSelect para que lo genere, o agregalo a mano.",
            );
            return;
        };

        let bleed = self
            .bootstrap
            .window_system()
            .measure_content_inset(row.handle);
        let create_dialog = CreateRuleDialogState::new(
            row,
            monitor,
            alias,
            self.include_cmdline,
            self.include_title,
            bleed,
        );
        self.active_dialog = ActiveDialog::CreateRule(create_dialog);
    }

    fn on_create_rule_saved(&mut self, rule: Rule) {
        let rules_path = self.bootstrap.paths().rules();
        let rule_name = rule.name.clone();
        match rules::update(&rules_path, |current| {
            let mut next = current.clone();
            next.rules.push(rule);
            Ok(Some(next))
        }) {
            Ok(_) => {
                self.bootstrap.reload_config();
                self.refresh_all();
                show_info_box(
                    "MonSelect",
                    &format!("Regla '{rule_name}' agregada a rules.yaml."),
                );
            }
            Err(ex) => {
                show_error_box("Error", &format!("No se pudo guardar rules.yaml: {ex}"));
            }
        }
    }

    fn on_rule_edited(&mut self, original_name: String, edited: Rule) {
        let rules_path = self.bootstrap.paths().rules();
        let mut missing = false;
        match rules::update(&rules_path, |current| {
            let (updated, found) = replace_rule(current, &original_name, edited);
            if !found {
                missing = true;
            }
            Ok(updated)
        }) {
            Ok(_) => {
                if missing {
                    show_warning_box(
                        "MonSelect",
                        "La regla ya no está en rules.yaml (¿la borró o renombró otra ventana?); no se guardó el cambio.",
                    );
                    return;
                }
                self.bootstrap.reload_config();
                self.refresh_all();
            }
            Err(ex) => {
                show_error_box("Error", &format!("No se pudo guardar rules.yaml: {ex}"));
            }
        }
    }

    fn update_rules(&mut self, mutate: impl FnOnce(&RuleSet) -> Option<RuleSet>) {
        let rules_path = self.bootstrap.paths().rules();
        match rules::update(&rules_path, |current| Ok(mutate(current))) {
            Ok(_) => {
                self.bootstrap.reload_config();
                self.refresh_all();
            }
            Err(ex) => {
                show_error_box("Error", &format!("No se pudo guardar rules.yaml: {ex}"));
            }
        }
    }

    fn handle_row_action(&mut self, action: RowAction) {
        if !self.active_dialog.allows_main_actions() {
            return;
        }
        match action {
            RowAction::ToggleEnabled(name) => {
                self.update_rules(|current| toggle_rule_enabled(current, &name));
            }
            RowAction::MoveUp(name) => {
                self.update_rules(|current| move_rule(current, &name, -1));
            }
            RowAction::MoveDown(name) => {
                self.update_rules(|current| move_rule(current, &name, 1));
            }
            RowAction::Edit(rule) => {
                let state = RuleEditorDialogState::new(&self.bootstrap, &rule);
                self.active_dialog.try_open(ActiveDialog::EditRule(state));
            }
            RowAction::Apply(rule) => {
                let boot = self.bootstrap.clone();
                let tx = self.apply_done_tx.clone();
                self.bootstrap.post(move || {
                    let handles = top_level_windows::enumerate();
                    let applied = boot
                        .engine()
                        .apply_rule(&rule, handles, boot.cancellation());
                    let _ = tx.send((rule.name, applied));
                });
            }
            RowAction::Delete(name) => {
                if ask_yes_no_box(
                    "Confirmar",
                    &format!("¿Eliminar la regla '{name}'? Esto no se puede deshacer."),
                ) {
                    self.update_rules(|current| delete_rule(current, &name));
                }
            }
        }
    }

    fn render_error_banner(&self, ui: &mut egui::Ui) {
        let Some(error) = self.bootstrap.last_config_error() else {
            return;
        };
        Frame::NONE
            .fill(tokens::ERROR_BG)
            .stroke(Stroke::new(1.0, tokens::ALARM))
            .inner_margin(Margin::symmetric(14, 10))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(
                    RichText::new(
                        "rules.yaml no se pudo leer — se siguen usando las reglas anteriores, las que ves abajo.",
                    )
                    .size(13.0)
                    .strong()
                    .color(tokens::ALARM),
                );
                ui.add_space(4.0);
                ui.label(
                    RichText::new(error)
                        .font(FontId::new(12.0, FontFamily::Monospace))
                        .color(tokens::ALARM),
                );
            });
    }

    fn render_tab_bar(&mut self, ui: &mut egui::Ui) {
        let switched_tab = render_tabs(ui, self.active_tab);

        if let Some(tab) = switched_tab {
            self.active_tab = tab;
            self.refresh_all();
        }
    }

    fn render_open_windows_tab(&mut self, ui: &mut egui::Ui) {
        Frame::NONE
            .fill(tokens::INK)
            .inner_margin(Margin::same(16))
            .show(ui, |ui| {
                // Row 0: status + Actualizar
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(open_windows_status(self.open_window_rows.len()))
                            .size(12.0)
                            .color(tokens::MUTED),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if regular_button(ui, "Actualizar", [10.0, 5.0]).clicked() {
                            self.refresh_all();
                        }
                    });
                });
                ui.add_space(10.0);

                let remaining_h = ui.available_height();
                let bottom_bar_h = 54.0;
                let caption_h = 28.0;
                let body_h = (remaining_h - bottom_bar_h - caption_h - 10.0).max(380.0);
                let map_h = (body_h * (1.15 / 2.15)).max(220.0);
                let grid_h = (body_h - map_h).max(160.0);

                // Row 1: DesktopMap
                let monitors = self.bootstrap.monitors().monitors();
                let rule_set = self.bootstrap.current_rule_set();
                let mut clicked_handle = None;
                desktop_map::render(
                    ui,
                    Vec2::new(ui.available_width(), map_h),
                    tokens::INK,
                    &monitors,
                    &self.open_window_rows,
                    &rule_set,
                    self.selected_handle,
                    |h| clicked_handle = Some(h),
                );
                if let Some(h) = clicked_handle {
                    self.selected_handle = Some(h);
                }

                // Row 2: SelectedWindowCaption
                ui.add_space(6.0);
                let caption = selected_window_caption(self.selected_open_window());
                ui.label(RichText::new(caption).size(12.0).color(tokens::MUTED));
                ui.add_space(6.0);

                // Row 3: OpenWindowsGrid
                self.render_open_windows_grid(ui, grid_h);

                // Row 4: Bottom action bar
                ui.add_space(10.0);
                Frame::NONE
                    .fill(tokens::PANEL)
                    .stroke(Stroke::new(1.0, tokens::LINE))
                    .inner_margin(Margin::same(12))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.checkbox(&mut self.include_cmdline, "Incluir command line");
                            ui.add_space(12.0);
                            ui.checkbox(&mut self.include_title, "Incluir título (regex)");
                            ui.add_space(12.0);

                            let can_capture = self.selected_open_window().is_some();
                            let btn = accent_button(
                                ui,
                                "Capturar posición de esta ventana",
                                can_capture,
                            )
                            .on_hover_text(
                                "Acomodá la ventana a mano y confirmá: la regla se arma desde donde quede, no desde donde está ahora.",
                            );
                            if btn.clicked() && can_capture {
                                self.start_create_rule_flow();
                            }

                            ui.add_space(12.0);
                            let hint = open_windows_hint(self.selected_open_window());
                            ui.label(RichText::new(hint).size(11.0).color(tokens::MUTED));
                        });
                    });
            });
    }

    fn render_open_windows_grid(&mut self, ui: &mut egui::Ui, height: f32) {
        let total_w = ui.available_width().max(600.0);
        // Pesos de GuiWindow.xaml: 1.3, 0.7, 1.1, 0.75, 1.1, 0.55, 0.55, 0.9 (suma = 6.95)
        let weights = [1.3, 0.7, 1.1, 0.75, 1.1, 0.55, 0.55, 0.9];
        let headers = [
            "TÍTULO",
            "PROCESO",
            "EXE",
            "CLASE",
            "COMMAND LINE",
            "MONITOR",
            "ESTADO",
            "REGLA QUE MATCHEA",
        ];
        let weight_sum: f32 = weights.iter().sum();
        let col_widths: Vec<f32> = weights
            .iter()
            .map(|w| ((total_w - 16.0) * (w / weight_sum)).max(40.0))
            .collect();

        Frame::NONE
            .fill(tokens::INK)
            .stroke(Stroke::new(1.0, tokens::LINE))
            .show(ui, |ui| {
                ui.set_width(total_w);
                ui.set_height(height);

                // Header row
                draw_table_header(ui, &headers, &col_widths);

                let body_h = (height - 30.0).max(60.0);
                ScrollArea::vertical()
                    .id_salt("open_windows_grid_scroll")
                    .max_height(body_h)
                    .show(ui, |ui| {
                        let mut newly_selected = None;
                        for (idx, row) in self.open_window_rows.iter().enumerate() {
                            let is_selected = self.selected_handle == Some(row.handle);
                            let row_h = 26.0;
                            let (row_rect, response) =
                                ui.allocate_exact_size(Vec2::new(total_w, row_h), Sense::click());
                            accessible_selection(
                                &response,
                                egui::Role::ListBoxOption,
                                is_selected,
                                &row.accessible_name(),
                            );

                            let bg = if is_selected {
                                tokens::ACCENT_FILL
                            } else if response.hovered() {
                                tokens::ROW_HOVER
                            } else if idx % 2 == 1 {
                                tokens::PANEL
                            } else {
                                tokens::INK
                            };

                            let painter = ui.painter_at(row_rect);
                            painter.rect_filled(row_rect, 0.0, bg);
                            painter.line_segment(
                                [
                                    Pos2::new(row_rect.left(), row_rect.bottom()),
                                    Pos2::new(row_rect.right(), row_rect.bottom()),
                                ],
                                Stroke::new(1.0, tokens::LINE),
                            );

                            let exe_short = tail_truncate(&row.exe_path, DEFAULT_TAIL_TRUNCATE_MAX);
                            let cmd_short =
                                tail_truncate(&row.command_line, DEFAULT_TAIL_TRUNCATE_MAX);
                            let cells: [(&str, bool); 8] = [
                                (&row.title, false),
                                (&row.process, false),
                                (&exe_short, true),
                                (&row.class_name, true),
                                (&cmd_short, true),
                                (&row.monitor_label, false),
                                (&row.state_label, false),
                                (&row.matched_rule, false),
                            ];

                            let mut x = row_rect.left() + 8.0;
                            for (c_idx, (text, is_mono)) in cells.iter().enumerate() {
                                let w = col_widths[c_idx];
                                let cell_rect = EguiRect::from_min_max(
                                    Pos2::new(x, row_rect.top()),
                                    Pos2::new((x + w - 8.0).max(x), row_rect.bottom()),
                                );
                                let font = if *is_mono {
                                    FontId::new(13.0, FontFamily::Monospace)
                                } else {
                                    FontId::new(13.0, FontFamily::Proportional)
                                };
                                painter.with_clip_rect(cell_rect).text(
                                    Pos2::new(x, row_rect.center().y),
                                    eframe::egui::Align2::LEFT_CENTER,
                                    *text,
                                    font,
                                    tokens::TEXT,
                                );
                                x += w;
                            }

                            if let Some(hover_pos) = response.hover_pos() {
                                let exe_x_start =
                                    row_rect.left() + 8.0 + col_widths[0] + col_widths[1];
                                let exe_x_end = exe_x_start + col_widths[2];
                                let cmd_x_start = exe_x_end + col_widths[3];
                                let cmd_x_end = cmd_x_start + col_widths[4];
                                if hover_pos.x >= exe_x_start && hover_pos.x < exe_x_end {
                                    response.clone().on_hover_text(&row.exe_path);
                                } else if hover_pos.x >= cmd_x_start && hover_pos.x < cmd_x_end {
                                    response.clone().on_hover_text(&row.command_line);
                                }
                            }

                            if response.clicked() {
                                newly_selected = Some(row.handle);
                            }
                        }

                        if let Some(h) = newly_selected {
                            self.selected_handle = Some(h);
                        }
                    });
            });
    }

    fn render_rules_tab(&mut self, ui: &mut egui::Ui) {
        Frame::NONE
            .fill(tokens::INK)
            .inner_margin(Margin::same(16))
            .show(ui, |ui| {
                let set = self.bootstrap.current_rule_set();
                // Row 0: status + Actualizar
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        let status = rules_status(&set.rules);
                        if !status.is_empty() {
                            ui.label(RichText::new(status).size(12.0).color(tokens::MUTED));
                            ui.add_space(3.0);
                        }
                        ui.label(
                            RichText::new(
                                "El orden es la prioridad: gana la primera regla que matchea. Usá ↑/↓ para reordenar.",
                            )
                            .size(11.0)
                            .color(tokens::MUTED),
                        );
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if regular_button(ui, "Actualizar", [10.0, 5.0]).clicked() {
                            self.refresh_all();
                        }
                    });
                });
                ui.add_space(10.0);

                // Row 1: RulesGrid (MaxHeight 440)
                self.render_rules_grid(ui);

                // Row 2: RulesEmptyHint
                if self.rule_rows.is_empty() {
                    ui.add_space(20.0);
                    ui.set_max_width(480.0);
                    ui.label(
                        RichText::new(
                            "Todavía no hay reglas. Andá a 'Ventanas abiertas', acomodá una ventana a mano y capturala con 'Crear regla desde esta ventana'.",
                        )
                        .size(14.0)
                        .color(tokens::MUTED),
                    );
                }
            });
    }

    fn render_rules_grid(&mut self, ui: &mut egui::Ui) {
        let total_w = ui.available_width().max(640.0);
        let fixed_hash = 28.0;
        let fixed_on = 32.0;
        let fixed_actions = 256.0;
        let flex_total = (total_w - fixed_hash - fixed_on - fixed_actions - 16.0).max(300.0);
        // Pesos de GuiWindow.xaml: 1.0, 1.5, 0.85, 0.75, 0.9 (suma = 5.0)
        let col_widths = [
            fixed_hash,
            fixed_on,
            flex_total * (1.0 / 5.0),
            flex_total * (1.5 / 5.0),
            flex_total * (0.85 / 5.0),
            flex_total * (0.75 / 5.0),
            flex_total * (0.9 / 5.0),
            fixed_actions,
        ];
        let headers = [
            "#",
            "ON",
            "NOMBRE",
            "MATCHEA",
            "DESTINO",
            "ESTADO",
            "VENTANAS ABIERTAS QUE MATCHEAN",
            "",
        ];

        let mut pending_action: Option<RowAction> = None;

        Frame::NONE
            .fill(tokens::INK)
            .stroke(Stroke::new(1.0, tokens::LINE))
            .show(ui, |ui| {
                ui.set_width(total_w);

                draw_table_header(ui, &headers, &col_widths);

                ScrollArea::vertical()
                    .id_salt("rules_grid_scroll")
                    .max_height(440.0)
                    .show(ui, |ui| {
                        for (idx, row) in self.rule_rows.iter().enumerate() {
                            let is_selected =
                                self.selected_rule_name.as_deref() == Some(row.rule.name.as_str());
                            let text_color = if row.rule.enabled {
                                tokens::TEXT
                            } else {
                                tokens::MUTED
                            };
                            let row_h = 30.0;
                            let (row_rect, row_response) = ui
                                .allocate_exact_size(Vec2::new(total_w, row_h), Sense::click());
                            accessible_selection(&row_response, egui::Role::ListBoxOption, is_selected, &row.accessible_name(idx + 1));

                            let bg = if is_selected {
                                tokens::ACCENT_FILL
                            } else if row_response.hovered() {
                                tokens::ROW_HOVER
                            } else if idx % 2 == 1 {
                                tokens::PANEL
                            } else {
                                tokens::INK
                            };

                            let painter = ui.painter_at(row_rect);
                            painter.rect_filled(row_rect, 0.0, bg);
                            painter.line_segment(
                                [
                                    Pos2::new(row_rect.left(), row_rect.bottom()),
                                    Pos2::new(row_rect.right(), row_rect.bottom()),
                                ],
                                Stroke::new(1.0, tokens::LINE),
                            );

                            let mut x = row_rect.left() + 8.0;

                            // Col 0: #
                            painter.text(
                                Pos2::new(x, row_rect.center().y),
                                eframe::egui::Align2::LEFT_CENTER,
                                index_plus_one(idx),
                                FontId::new(13.0, FontFamily::Proportional),
                                tokens::MUTED,
                            );
                            x += col_widths[0];

                            // Col 1: ON checkbox
                            let on_rect = EguiRect::from_min_max(
                                Pos2::new(x, row_rect.top()),
                                Pos2::new(x + col_widths[1], row_rect.bottom()),
                            );
                            let mut enabled_val = row.rule.enabled;
                            let mut child_ui = ui.new_child(
                                egui::UiBuilder::new()
                                    .max_rect(on_rect)
                                    .layout(Layout::centered_and_justified(egui::Direction::LeftToRight)),
                            );
                            let chk = child_ui
                                .checkbox(&mut enabled_val, "")
                                .on_hover_text("Habilitar o deshabilitar esta regla");
                            if chk.changed() {
                                pending_action = Some(RowAction::ToggleEnabled(row.rule.name.clone()));
                            }
                            x += col_widths[1];

                            // Col 2..=5: NOMBRE, MATCHEA, DESTINO, ESTADO
                            for (c_idx, (text, is_mono)) in [
                                (row.rule.name.as_str(), false),
                                (row.match_summary.as_str(), true),
                                (row.destination.as_str(), false),
                                (row.state_label.as_str(), false),
                            ]
                            .into_iter()
                            .enumerate()
                            {
                                let w = col_widths[c_idx + 2];
                                let cell_rect = EguiRect::from_min_max(
                                    Pos2::new(x, row_rect.top()),
                                    Pos2::new((x + w - 8.0).max(x), row_rect.bottom()),
                                );
                                let font = if is_mono {
                                    FontId::new(13.0, FontFamily::Monospace)
                                } else {
                                    FontId::new(13.0, FontFamily::Proportional)
                                };
                                painter.with_clip_rect(cell_rect).text(
                                    Pos2::new(x, row_rect.center().y),
                                    eframe::egui::Align2::LEFT_CENTER,
                                    text,
                                    font,
                                    text_color,
                                );
                                x += w;
                            }

                            // Col 6: VENTANAS ABIERTAS QUE MATCHEAN
                            let w_match = col_widths[6];
                            let match_rect = EguiRect::from_min_max(
                                Pos2::new(x, row_rect.top()),
                                Pos2::new((x + w_match - 8.0).max(x), row_rect.bottom()),
                            );
                            let match_color = if !row.rule.enabled {
                                tokens::MUTED
                            } else if row.match_count == 0 {
                                tokens::ALARM
                            } else {
                                tokens::MATCH
                            };
                            painter.with_clip_rect(match_rect).text(
                                Pos2::new(x, row_rect.center().y),
                                eframe::egui::Align2::LEFT_CENTER,
                                row.match_count_label(),
                                FontId::new(13.0, FontFamily::Proportional),
                                match_color,
                            );
                            if let Some(pos) = row_response.hover_pos()
                                && match_rect.contains(pos)
                            {
                                row_response.clone().on_hover_text(
                                    "Ventanas abiertas ahora mismo cuyos criterios coinciden con esta regla.",
                                );
                            }
                            x += w_match;

                            // Col 7: Action buttons
                            let actions_rect = EguiRect::from_min_max(
                                Pos2::new(x, row_rect.top() + 2.0),
                                Pos2::new(row_rect.right() - 4.0, row_rect.bottom() - 2.0),
                            );
                            let mut act_ui = ui.new_child(
                                egui::UiBuilder::new()
                                    .max_rect(actions_rect)
                                    .layout(Layout::left_to_right(Align::Center)),
                            );
                            act_ui.spacing_mut().item_spacing.x = 2.0;
                            if rule_button(&mut act_ui, "↑", &format!("Subir prioridad de regla {}", row.rule.name))
                                .on_hover_text("Subir prioridad")
                                .clicked()
                            {
                                pending_action = Some(RowAction::MoveUp(row.rule.name.clone()));
                            }
                            if rule_button(&mut act_ui, "↓", &format!("Bajar prioridad de regla {}", row.rule.name))
                                .on_hover_text("Bajar prioridad")
                                .clicked()
                            {
                                pending_action = Some(RowAction::MoveDown(row.rule.name.clone()));
                            }
                            if rule_button(&mut act_ui, "Editar", &format!("Editar regla {}", row.rule.name))
                                .on_hover_text("Editar todos los campos de esta regla")
                                .clicked()
                            {
                                pending_action = Some(RowAction::Edit(row.rule.clone()));
                            }
                            if rule_button(&mut act_ui, "Probar", &format!("Probar regla {}", row.rule.name))
                                .on_hover_text(
                                    "Aplicar esta regla a las ventanas abiertas que matcheen",
                                )
                                .clicked()
                            {
                                pending_action = Some(RowAction::Apply(row.rule.clone()));
                            }
                            if rule_button(&mut act_ui, "Eliminar", &format!("Eliminar regla {}", row.rule.name)).clicked() {
                                pending_action = Some(RowAction::Delete(row.rule.name.clone()));
                            }

                            if row_response.clicked() {
                                self.selected_rule_name = Some(row.rule.name.clone());
                            }
                            if row_response.double_clicked() {
                                pending_action = Some(RowAction::Edit(row.rule.clone()));
                            }
                        }
                    });
            });

        if let Some(action) = pending_action {
            self.handle_row_action(action);
        }
    }

    fn process_dialogs(&mut self, ctx: &egui::Context) {
        let mut next_dialog: Option<ActiveDialog> = None;
        let mut captured_row: Option<OpenWindowRow> = None;
        let mut saved_new_rule: Option<Rule> = None;
        let mut edited_rule: Option<(String, Rule)> = None;

        match &mut self.active_dialog {
            ActiveDialog::None => {}
            ActiveDialog::Capture(state) => match state.show(ctx, &self.bootstrap) {
                CaptureDialogOutcome::Open => {}
                CaptureDialogOutcome::Cancelled => {
                    next_dialog = Some(ActiveDialog::None);
                }
                CaptureDialogOutcome::Confirmed(row) => {
                    next_dialog = Some(ActiveDialog::None);
                    captured_row = Some(*row);
                }
            },
            ActiveDialog::CreateRule(state) => match state.show(ctx) {
                CreateRuleDialogOutcome::Open => {}
                CreateRuleDialogOutcome::Cancelled => {
                    next_dialog = Some(ActiveDialog::None);
                }
                CreateRuleDialogOutcome::Saved(rule) => {
                    next_dialog = Some(ActiveDialog::None);
                    saved_new_rule = Some(*rule);
                }
            },
            ActiveDialog::EditRule(state) => match state.show(ctx, &self.bootstrap) {
                RuleEditorOutcome::Open => {}
                RuleEditorOutcome::Cancelled => {
                    next_dialog = Some(ActiveDialog::None);
                }
                RuleEditorOutcome::Saved {
                    original_name,
                    edited,
                } => {
                    next_dialog = Some(ActiveDialog::None);
                    edited_rule = Some((original_name, *edited));
                }
            },
        }

        if let Some(d) = next_dialog {
            self.active_dialog = d;
        }
        if let Some(row) = captured_row {
            self.on_capture_confirmed(row);
        }
        if let Some(rule) = saved_new_rule {
            self.on_create_rule_saved(rule);
        }
        if let Some((orig, edited)) = edited_rule {
            self.on_rule_edited(orig, edited);
        }
    }
}

impl Drop for GuiApp {
    fn drop(&mut self) {
        self.bootstrap
            .unsubscribe_config_changed(self.config_listener_id);
    }
}

impl eframe::App for GuiApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.tray_host.controller().gui_hwnd() == 0
            && let Some(hwnd) = find_own_main_hwnd()
        {
            self.tray_host.controller().set_gui_hwnd(hwnd);
        }

        let mut reopen = false;
        if self.tray_host.drain_commands(|| reopen = true) {
            ctx.send_viewport_cmd(ViewportCommand::Close);
            return;
        }
        if reopen {
            ctx.send_viewport_cmd(ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(ViewportCommand::Focus);
            self.refresh_all();
        }

        let mut config_changed = false;
        while self.config_dirty_rx.try_recv().is_ok() {
            config_changed = true;
        }
        if config_changed {
            self.refresh_all();
        }

        while let Ok((rule_name, applied)) = self.apply_done_rx.try_recv() {
            show_info_box(
                "MonSelect",
                &format!("Regla '{rule_name}' aplicada a {applied} ventana(s)."),
            );
        }

        if ctx.input(|i| i.viewport().close_requested())
            && !self.tray_host.controller().is_quitting()
        {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            if !self.active_dialog.allows_main_actions() {
                return;
            }
            self.tray_host.controller().hide_gui_window();
            ctx.send_viewport_cmd(ViewportCommand::Visible(false));
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        egui::CentralPanel::default()
            .frame(Frame::NONE.fill(tokens::INK))
            .show(ui, |ui| {
                if !self.active_dialog.allows_main_actions() {
                    ui.disable();
                }
                self.render_error_banner(ui);
                self.render_tab_bar(ui);
                match self.active_tab {
                    ActiveTab::OpenWindows => self.render_open_windows_tab(ui),
                    ActiveTab::Rules => self.render_rules_tab(ui),
                }
            });

        self.process_dialogs(&ctx);
    }
}

fn render_tabs(ui: &mut egui::Ui, active_tab: ActiveTab) -> Option<ActiveTab> {
    let mut switched_tab = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        for (tab, label) in [
            (ActiveTab::OpenWindows, "Ventanas abiertas"),
            (ActiveTab::Rules, "Reglas"),
        ] {
            let selected = active_tab == tab;
            let text_color = if selected {
                tokens::TEXT
            } else {
                tokens::MUTED
            };
            let response = Frame::NONE
                .fill(tokens::INK)
                .inner_margin(Margin::symmetric(14, 8))
                .show(ui, |ui| {
                    ui.label(RichText::new(label).size(13.0).color(text_color))
                })
                .response
                .interact(Sense::click());

            accessible_selection(&response, egui::Role::Tab, selected, label);
            if selected {
                let rect = response.rect;
                ui.painter().line_segment(
                    [
                        Pos2::new(rect.left(), rect.bottom()),
                        Pos2::new(rect.right(), rect.bottom()),
                    ],
                    Stroke::new(2.0, tokens::ACCENT),
                );
            }
            if response.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            if response.clicked() && !selected {
                switched_tab = Some(tab);
            }
        }
    });

    switched_tab
}

pub(crate) fn accessible_selection(
    response: &egui::Response,
    role: egui::Role,
    selected: bool,
    name: &str,
) {
    response.widget_info(|| egui::WidgetInfo::selected(role, response.enabled(), selected, name));
    response
        .ctx
        .accesskit_node_builder(response.id, |node| node.set_selected(selected));
}

fn rule_button(ui: &mut egui::Ui, label: &str, name: &str) -> egui::Response {
    let response = regular_button(ui, label, [6.0, 2.0]);
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, response.enabled(), name));
    response
}

fn draw_table_header(ui: &mut egui::Ui, headers: &[&str], col_widths: &[f32]) {
    let total_w = ui.available_width();
    let header_h = 28.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(total_w, header_h), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, tokens::PANEL);
    painter.line_segment(
        [
            Pos2::new(rect.left(), rect.bottom()),
            Pos2::new(rect.right(), rect.bottom()),
        ],
        Stroke::new(1.0, tokens::LINE),
    );

    let mut x = rect.left() + 8.0;
    for (idx, title) in headers.iter().enumerate() {
        let w = col_widths[idx];
        let cell_rect = EguiRect::from_min_max(
            Pos2::new(x, rect.top()),
            Pos2::new((x + w - 6.0).max(x), rect.bottom()),
        );
        painter.with_clip_rect(cell_rect).text(
            Pos2::new(x, rect.center().y),
            eframe::egui::Align2::LEFT_CENTER,
            *title,
            FontId::new(11.0, FontFamily::Proportional),
            tokens::MUTED,
        );
        x += w;
    }
}

pub fn apply_theme(ctx: &egui::Context) {
    let mut style = (*ctx.style_of(egui::Theme::Dark)).clone();
    let mut visuals = egui::Visuals::dark();

    visuals.panel_fill = tokens::INK;
    visuals.window_fill = tokens::INK;
    visuals.extreme_bg_color = tokens::PANEL;
    visuals.faint_bg_color = tokens::PANEL;
    visuals.override_text_color = Some(tokens::TEXT);
    visuals.window_stroke = Stroke::new(1.0, tokens::LINE);
    visuals.selection.bg_fill = tokens::ACCENT_FILL;
    visuals.selection.stroke = Stroke::new(1.0, tokens::TEXT);

    for widget in [
        &mut visuals.widgets.noninteractive,
        &mut visuals.widgets.inactive,
    ] {
        widget.bg_fill = tokens::PANEL;
        widget.weak_bg_fill = tokens::PANEL;
        widget.bg_stroke = Stroke::new(1.0, tokens::LINE);
        widget.fg_stroke = Stroke::new(1.0, tokens::TEXT);
        widget.corner_radius = CornerRadius::ZERO;
    }

    visuals.widgets.hovered.bg_fill = tokens::PANEL;
    visuals.widgets.hovered.weak_bg_fill = tokens::PANEL;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, tokens::ACCENT);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, tokens::TEXT);
    visuals.widgets.hovered.corner_radius = CornerRadius::ZERO;

    visuals.widgets.active.bg_fill = tokens::ACCENT_FILL;
    visuals.widgets.active.weak_bg_fill = tokens::ACCENT_FILL;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, tokens::ACCENT);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, tokens::TEXT);
    visuals.widgets.active.corner_radius = CornerRadius::ZERO;

    visuals.widgets.open.bg_fill = tokens::PANEL;
    visuals.widgets.open.weak_bg_fill = tokens::PANEL;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0, tokens::ACCENT);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0, tokens::TEXT);
    visuals.widgets.open.corner_radius = CornerRadius::ZERO;

    style.visuals = visuals;
    let style = Arc::new(style);
    ctx.set_style_of(egui::Theme::Dark, style.clone());
    ctx.set_style_of(egui::Theme::Light, style);
}

pub fn regular_button(ui: &mut egui::Ui, label: &str, padding: [f32; 2]) -> egui::Response {
    let prev = ui.spacing().button_padding;
    ui.spacing_mut().button_padding = Vec2::from(padding);
    let resp = ui.add(
        Button::new(RichText::new(label).size(13.0).color(tokens::TEXT))
            .fill(tokens::PANEL)
            .stroke(Stroke::new(1.0, tokens::LINE))
            .corner_radius(CornerRadius::ZERO),
    );
    ui.spacing_mut().button_padding = prev;
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    resp
}

pub fn accent_button(ui: &mut egui::Ui, label: &str, enabled: bool) -> egui::Response {
    let prev = ui.spacing().button_padding;
    ui.spacing_mut().button_padding = Vec2::new(14.0, 7.0);
    let resp = if enabled {
        ui.add(
            Button::new(RichText::new(label).size(13.0).strong().color(tokens::INK))
                .fill(tokens::ACCENT)
                .stroke(Stroke::new(1.0, tokens::ACCENT))
                .corner_radius(CornerRadius::ZERO),
        )
    } else {
        ui.add_enabled(
            false,
            Button::new(RichText::new(label).size(13.0).color(tokens::MUTED))
                .fill(tokens::PANEL)
                .stroke(Stroke::new(1.0, tokens::LINE))
                .corner_radius(CornerRadius::ZERO),
        )
    };
    ui.spacing_mut().button_padding = prev;
    if enabled && resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let _ = (Color32::TRANSPARENT, StrokeKind::Inside);
    resp
}

pub fn open_windows_status(count: usize) -> String {
    format!("{count} ventana(s) visible(s).")
}

pub fn open_windows_hint(selected: Option<&OpenWindowRow>) -> &'static str {
    match selected {
        None => "Seleccioná una ventana, arriba en la tabla o en el mapa.",
        Some(row) if row.info.exe_path.is_none() => {
            "Esta ventana no tiene exe accesible (proceso elevado o de otro usuario); la regla no podrá matchear por exe."
        }
        Some(_) => "Lista para capturar.",
    }
}

pub fn selected_window_caption(selected: Option<&OpenWindowRow>) -> String {
    match selected {
        None => String::new(),
        Some(row) => {
            let mut s = format!(
                "{}   ·   {}   ·   {}   ·   {}",
                row.title, row.process, row.monitor_label, row.state_label
            );
            if !row.matched_rule.is_empty() {
                s.push_str(&format!("   ·   regla: {}", row.matched_rule));
            }
            s
        }
    }
}

pub fn rules_status(rules: &[Rule]) -> String {
    if rules.is_empty() {
        String::new()
    } else {
        let enabled = rules.iter().filter(|r| r.enabled).count();
        format!(
            "{} regla(s), {} habilitada(s). El orden de arriba hacia abajo es la prioridad.",
            rules.len(),
            enabled
        )
    }
}

pub fn move_rule(set: &RuleSet, rule_name: &str, delta: isize) -> Option<RuleSet> {
    let index = set.rules.iter().position(|r| r.name == rule_name)?;
    let target = index as isize + delta;
    if target < 0 || target as usize >= set.rules.len() {
        return None;
    }
    let mut next = set.clone();
    next.rules.swap(index, target as usize);
    Some(next)
}

pub fn toggle_rule_enabled(set: &RuleSet, rule_name: &str) -> Option<RuleSet> {
    let index = set.rules.iter().position(|r| r.name == rule_name)?;
    let mut next = set.clone();
    next.rules[index].enabled = !next.rules[index].enabled;
    Some(next)
}

pub fn delete_rule(set: &RuleSet, rule_name: &str) -> Option<RuleSet> {
    let mut next = set.clone();
    let before = next.rules.len();
    next.rules.retain(|r| r.name != rule_name);
    if next.rules.len() == before {
        None
    } else {
        Some(next)
    }
}

pub fn replace_rule(set: &RuleSet, original_name: &str, edited: Rule) -> (Option<RuleSet>, bool) {
    let Some(index) = set.rules.iter().position(|r| r.name == original_name) else {
        return (None, false);
    };
    let mut next = set.clone();
    next.rules[index] = edited;
    (Some(next), true)
}

fn find_own_main_hwnd() -> Option<isize> {
    unsafe {
        let hwnd = FindWindowW(None, w!("MonSelect")).ok()?;
        if hwnd.is_invalid() {
            return None;
        }
        let mut pid = 0u32;
        let tid = GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == GetCurrentProcessId() && tid == GetCurrentThreadId() {
            Some(hwnd.0 as isize)
        } else {
            None
        }
    }
}

fn to_wide(s: &str) -> Vec<u16> {
    std::ffi::OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

// Sin dueño y con MB_TASKMODAL, Windows deshabilita todas las ventanas de este
// hilo mientras el cuadro está abierto. Si no, un clic hecho durante el cuadro
// queda en cola y egui lo procesa al cerrarlo, con las filas ya corridas.
pub(crate) fn modal_box_style(base: MESSAGEBOX_STYLE) -> MESSAGEBOX_STYLE {
    base | MB_TASKMODAL | MB_SETFOREGROUND
}

fn message_box(title: &str, text: &str, base: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT {
    let t = to_wide(title);
    let m = to_wide(text);
    unsafe {
        MessageBoxW(
            Some(HWND::default()),
            PCWSTR(m.as_ptr()),
            PCWSTR(t.as_ptr()),
            modal_box_style(base),
        )
    }
}

pub fn show_info_box(title: &str, text: &str) {
    message_box(title, text, MB_OK | MB_ICONINFORMATION);
}

pub fn show_warning_box(title: &str, text: &str) {
    message_box(title, text, MB_OK | MB_ICONWARNING);
}

pub fn show_error_box(title: &str, text: &str) {
    message_box(title, text, MB_OK | MB_ICONERROR);
}

pub fn ask_yes_no_box(title: &str, text: &str) -> bool {
    message_box(title, text, MB_YESNO | MB_ICONQUESTION) == IDYES
}

#[cfg(test)]
mod accessibility_tests {
    use super::*;
    use egui::accesskit::{Action, ActionRequest};

    fn click(target: egui::accesskit::NodeId) -> egui::RawInput {
        egui::RawInput {
            events: vec![egui::Event::AccessKitActionRequest(ActionRequest {
                action: Action::Click,
                target_tree: egui::accesskit::TreeId::ROOT,
                target_node: target,
                data: None,
            })],
            ..Default::default()
        }
    }

    #[test]
    fn tabs_expose_names_selection_and_accept_accessibility_clicks() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut active = ActiveTab::OpenWindows;
        let mut frame = |input| {
            let mut output = ctx.run_ui(input, |root| {
                egui::CentralPanel::default().show(root, |ui| {
                    if let Some(tab) = render_tabs(ui, active) {
                        active = tab;
                    }
                });
            });
            output.textures_delta.clear();
            output
        };
        let output = frame(egui::RawInput::default());
        let update = output.platform_output.accesskit_update.unwrap();
        let tabs: Vec<_> = update
            .nodes
            .iter()
            .filter(|(_, node)| node.role() == egui::Role::Tab)
            .collect();
        assert_eq!(tabs.len(), 2);
        let (_, windows) = tabs
            .iter()
            .find(|(_, node)| node.label() == Some("Ventanas abiertas"))
            .unwrap();
        assert_eq!(windows.is_selected(), Some(true));
        let (rules_id, rules) = tabs
            .iter()
            .find(|(_, node)| node.label() == Some("Reglas"))
            .unwrap();
        assert_eq!(rules.is_selected(), Some(false));
        assert!(rules.supports_action(Action::Click));
        let _ = frame(click(*rules_id));
        let output = frame(egui::RawInput::default());
        let update = output.platform_output.accesskit_update.unwrap();
        let rules = update
            .nodes
            .iter()
            .find(|(_, node)| node.role() == egui::Role::Tab && node.label() == Some("Reglas"))
            .unwrap();
        assert_eq!(rules.1.is_selected(), Some(true));
        assert_eq!(active, ActiveTab::Rules);
    }

    #[test]
    fn selectable_rows_accept_accessibility_clicks_and_buttons_name_the_rule() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut clicked = false;
        let mut frame = |input| {
            let mut output = ctx.run_ui(input, |root| {
                egui::CentralPanel::default().show(root, |ui| {
                    let (_, response) =
                        ui.allocate_exact_size(Vec2::new(400.0, 26.0), Sense::click());
                    accessible_selection(
                        &response,
                        egui::Role::ListBoxOption,
                        false,
                        "Ventana — proceso — primary — Normal",
                    );
                    clicked |= response.clicked();
                    rule_button(ui, "Eliminar", "Eliminar regla Serein");
                });
            });
            output.textures_delta.clear();
            output
        };
        let output = frame(egui::RawInput::default());
        let update = output.platform_output.accesskit_update.unwrap();
        let (row_id, row) = update
            .nodes
            .iter()
            .find(|(_, node)| node.role() == egui::Role::ListBoxOption)
            .unwrap();
        assert_eq!(row.label(), Some("Ventana — proceso — primary — Normal"));
        assert_eq!(row.is_selected(), Some(false));
        assert!(
            update
                .nodes
                .iter()
                .any(|(_, node)| node.role() == egui::Role::Button
                    && node.label() == Some("Eliminar regla Serein"))
        );
        let _ = frame(click(*row_id));
        assert!(clicked);
    }
}
