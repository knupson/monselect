use crate::{
    bootstrap::Bootstrap,
    gui_window::{self, accent_button, regular_button},
    open_window_row::process_name_or_question,
    tokens, top_level_windows,
};
use eframe::egui::{
    self, Color32, ComboBox, FontFamily, FontId, Frame, Layout, Margin, RichText, ScrollArea,
    Stroke, TextEdit, ViewportBuilder, ViewportId,
};
use monselect_core::{
    monitors::IfMissing,
    rules::{self, ApplyMode, MatchCriteria, Rule, RulePlacement, RuleSet},
    win32::Rect,
    windows::{WindowInfo, WindowState, WindowSystem},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BleedChoice {
    Auto,
    Never,
    Fixed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RuleEditorOutcome {
    Open,
    Cancelled,
    Saved {
        original_name: String,
        edited: Box<Rule>,
    },
}

pub struct RuleEditorDialogState {
    pub original_name: String,
    pub title_text: String,
    pub known_aliases_text: String,
    pub name_box: String,
    pub enabled_check: bool,
    pub exe_check: bool,
    pub exe_box: String,
    pub cmdline_check: bool,
    pub cmdline_box: String,
    pub class_check: bool,
    pub class_box: String,
    pub title_check: bool,
    pub title_box: String,
    pub aumid_check: bool,
    pub aumid_box: String,
    pub monitors_box: String,
    pub state_combo: WindowState,
    pub if_missing_combo: IfMissing,
    pub apply_combo: ApplyMode,
    pub retry_box: String,
    pub rect_left_box: String,
    pub rect_top_box: String,
    pub rect_right_box: String,
    pub rect_bottom_box: String,
    pub bleed_choice: BleedChoice,
    pub bleed_fixed_box: String,
    pub bleed_measured_text: String,
    pub matches_header: String,
    pub matches_count: usize,
    pub matched_items: Vec<String>,
    pub errors: Vec<String>,
    pub yaml_preview: String,
    pub result: Option<Rule>,
}

impl RuleEditorDialogState {
    pub fn new(bootstrap: &Bootstrap, rule: &Rule) -> Self {
        let rule_set = bootstrap.current_rule_set();
        let open_windows = describe_open_windows(bootstrap);
        Self::new_with(
            rule,
            &rule_set,
            &open_windows,
            bootstrap.window_system().as_ref(),
        )
    }

    pub fn new_with(
        rule: &Rule,
        rule_set: &RuleSet,
        open_windows: &[WindowInfo],
        window_system: &dyn WindowSystem,
    ) -> Self {
        let aliases: Vec<&str> = rule_set.monitors.iter().map(|(k, _)| k.as_str()).collect();
        let known_aliases_text = if !aliases.is_empty() {
            format!(
                "Alias declarados: {}. Varios, separados por coma y en orden, si apply es rotate.",
                aliases.join(", ")
            )
        } else {
            "No hay monitores declarados en el bloque monitors: de rules.yaml.".to_owned()
        };

        let (bleed_choice, bleed_fixed_box) = match rule.bleed {
            None => (BleedChoice::Auto, String::new()),
            Some(0) => (BleedChoice::Never, String::new()),
            Some(v) => (BleedChoice::Fixed, v.to_string()),
        };

        let rect = rule.place.rect;
        let retry_box = rule
            .effective_retry_ms()
            .iter()
            .map(i32::to_string)
            .collect::<Vec<_>>()
            .join(", ");

        let mut state = Self {
            original_name: rule.name.clone(),
            title_text: format!("Editar regla — {}", rule.name),
            known_aliases_text,
            name_box: rule.name.clone(),
            enabled_check: rule.enabled,
            exe_check: rule.criteria.exe.is_some(),
            exe_box: rule.criteria.exe.clone().unwrap_or_default(),
            cmdline_check: rule.criteria.command_line.is_some(),
            cmdline_box: rule.criteria.command_line.clone().unwrap_or_default(),
            class_check: rule.criteria.class_name.is_some(),
            class_box: rule.criteria.class_name.clone().unwrap_or_default(),
            title_check: rule.criteria.title.is_some(),
            title_box: rule.criteria.title.clone().unwrap_or_default(),
            aumid_check: rule.criteria.aumid.is_some(),
            aumid_box: rule.criteria.aumid.clone().unwrap_or_default(),
            monitors_box: rule.place.monitor_aliases.join(", "),
            state_combo: rule.place.state,
            if_missing_combo: rule.if_missing,
            apply_combo: rule.apply,
            retry_box,
            rect_left_box: rect.map(|r| r.left.to_string()).unwrap_or_default(),
            rect_top_box: rect.map(|r| r.top.to_string()).unwrap_or_default(),
            rect_right_box: rect.map(|r| r.right.to_string()).unwrap_or_default(),
            rect_bottom_box: rect.map(|r| r.bottom.to_string()).unwrap_or_default(),
            bleed_choice,
            bleed_fixed_box,
            bleed_measured_text: String::new(),
            matches_header: String::new(),
            matches_count: 0,
            matched_items: Vec::new(),
            errors: Vec::new(),
            yaml_preview: String::new(),
            result: None,
        };
        state.update_preview_with(rule_set, open_windows, window_system);
        state
    }

    pub fn build(&self, parse_errors: &mut Vec<String>) -> Rule {
        let name = self.name_box.trim().to_owned();
        let criteria = MatchCriteria {
            exe: optional_field(self.exe_check, &self.exe_box),
            command_line: optional_field(self.cmdline_check, &self.cmdline_box),
            class_name: optional_field(self.class_check, &self.class_box),
            title: optional_field(self.title_check, &self.title_box),
            aumid: optional_field(self.aumid_check, &self.aumid_box),
        };

        let aliases: Vec<String> = self
            .monitors_box
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect();

        let rect = if self.state_combo == WindowState::Normal {
            self.parse_rect(parse_errors)
        } else {
            None
        };

        let retry_ms = parse_int_list(&self.retry_box, "reintentos", parse_errors);
        let bleed = self.parse_bleed(parse_errors);

        Rule {
            name,
            criteria,
            place: RulePlacement {
                monitor_aliases: aliases,
                state: self.state_combo,
                rect,
            },
            enabled: self.enabled_check,
            apply: self.apply_combo,
            if_missing: self.if_missing_combo,
            retry_ms,
            bleed,
        }
    }

    pub fn parse_rect(&self, parse_errors: &mut Vec<String>) -> Option<Rect> {
        let texts = [
            &self.rect_left_box,
            &self.rect_top_box,
            &self.rect_right_box,
            &self.rect_bottom_box,
        ];
        if texts.iter().all(|s| s.trim().is_empty()) {
            return None;
        }

        let mut values = [0i32; 4];
        for (i, text) in texts.iter().enumerate() {
            let Ok(v) = text.trim().parse::<i32>() else {
                parse_errors.push("El rect tiene un valor que no es un número entero.".to_owned());
                return None;
            };
            values[i] = v;
        }

        Some(Rect::new(values[0], values[1], values[2], values[3]))
    }

    pub fn parse_bleed(&self, parse_errors: &mut Vec<String>) -> Option<i32> {
        match self.bleed_choice {
            BleedChoice::Auto => None,
            BleedChoice::Never => Some(0),
            BleedChoice::Fixed => match self.bleed_fixed_box.trim().parse::<i32>() {
                Ok(v) => Some(v),
                Err(_) => {
                    parse_errors.push(
                        "El bleed fijo tiene que ser un número entero de píxeles.".to_owned(),
                    );
                    None
                }
            },
        }
    }

    pub fn update_preview(&mut self, bootstrap: &Bootstrap) {
        let rule_set = bootstrap.current_rule_set();
        let open_windows = describe_open_windows(bootstrap);
        self.update_preview_with(&rule_set, &open_windows, bootstrap.window_system().as_ref());
    }

    pub fn update_preview_with(
        &mut self,
        rule_set: &RuleSet,
        open_windows: &[WindowInfo],
        window_system: &dyn WindowSystem,
    ) {
        let mut parse_errors = Vec::new();
        let candidate = self.build(&mut parse_errors);
        self.result = Some(candidate.clone());

        let mut errors = parse_errors;
        errors.extend(rules::validate(&candidate, rule_set));
        self.errors = errors;

        let matches: Vec<&WindowInfo> = open_windows
            .iter()
            .filter(|info| !info.title.is_empty() && rules::matches(&candidate, info))
            .collect();

        self.matches_count = matches.len();
        self.matches_header = if matches.is_empty() {
            "Ninguna ventana abierta matchea esta regla ahora mismo.".to_owned()
        } else {
            format!("{} ventana(s) abierta(s) matchean ahora:", matches.len())
        };
        self.matched_items = matches
            .iter()
            .map(|info| format!("· {}  ({})", info.title, process_name_or_question(info)))
            .collect();

        if let Some(sample) = matches.first() {
            let measured = window_system.measure_content_inset(sample.handle);
            self.bleed_measured_text = if measured > 0 {
                format!(
                    "Medido ahora contra \"{}\": la app dibuja su propio borde de {}px.",
                    sample.title, measured
                )
            } else {
                format!(
                    "Medido ahora contra \"{}\": no se detecta borde propio (0px).",
                    sample.title
                )
            };
        } else {
            self.bleed_measured_text =
                "Sin ventana abierta que matchee: no se puede medir el borde ahora.".to_owned();
        }

        if !self.errors.is_empty() {
            self.yaml_preview = "# corregí lo de arriba antes de guardar".to_owned();
        } else {
            self.yaml_preview = rules::render_rule(&candidate);
        }
    }

    pub fn save_enabled(&self) -> bool {
        self.errors.is_empty()
    }

    pub fn show(&mut self, ctx: &egui::Context, bootstrap: &Bootstrap) -> RuleEditorOutcome {
        let mut outcome = RuleEditorOutcome::Open;
        let viewport_id = ViewportId::from_hash_of("MonSelect.RuleEditorDialog");
        let builder = ViewportBuilder::default()
            .with_title("Editar regla")
            .with_inner_size([1040.0, 760.0])
            .with_min_inner_size([860.0, 600.0]);

        ctx.show_viewport_immediate(viewport_id, builder, |vui, _class| {
            gui_window::apply_theme(vui.ctx());
            if vui.input(|i| i.viewport().close_requested()) {
                outcome = RuleEditorOutcome::Cancelled;
                return;
            }

            egui::CentralPanel::default()
                .frame(Frame::NONE.fill(tokens::INK).inner_margin(Margin::same(20)))
                .show(vui, |ui| {
                    let mut changed = false;

                    ui.label(
                        RichText::new(&self.title_text)
                            .size(16.0)
                            .strong()
                            .color(tokens::TEXT),
                    );
                    ui.add_space(14.0);

                    let body_height = (ui.available_height() - 52.0).max(300.0);
                    ui.allocate_ui(egui::Vec2::new(ui.available_width(), body_height), |ui| {
                        let total_w = ui.available_width();
                        let left_w = ((total_w - 16.0) * (1.15 / 2.15)).max(360.0);
                        let right_w = (total_w - 16.0 - left_w).max(280.0);

                        ui.horizontal_top(|ui| {
                            ui.allocate_ui_with_layout(
                                egui::Vec2::new(left_w, body_height),
                                Layout::top_down(egui::Align::Min),
                                |ui| {
                                    ScrollArea::vertical()
                                        .id_salt("rule_editor_left")
                                        .max_height(body_height)
                                        .show(ui, |ui| {
                                            changed |= self.render_left_column(ui);
                                        });
                                },
                            );

                            ui.add_space(16.0);

                            ui.allocate_ui_with_layout(
                                egui::Vec2::new(right_w, body_height),
                                Layout::top_down(egui::Align::Min),
                                |ui| {
                                    self.render_right_column(ui, body_height);
                                },
                            );
                        });
                    });

                    if changed {
                        self.update_preview(bootstrap);
                    }

                    ui.add_space(16.0);
                    ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                        if accent_button(ui, "Guardar cambios", self.save_enabled()).clicked() {
                            self.update_preview(bootstrap);
                            if let Some(edited) = self.result.clone()
                                && self.save_enabled()
                            {
                                outcome = RuleEditorOutcome::Saved {
                                    original_name: self.original_name.clone(),
                                    edited: Box::new(edited),
                                };
                            } else {
                                gui_window::show_warning_box(
                                    "MonSelect",
                                    "Corregí los problemas marcados en rojo antes de guardar.",
                                );
                            }
                        }
                        ui.add_space(8.0);
                        if regular_button(ui, "Cancelar", [14.0, 7.0]).clicked() {
                            outcome = RuleEditorOutcome::Cancelled;
                        }
                    });
                });
        });

        outcome
    }

    fn render_left_column(&mut self, ui: &mut egui::Ui) -> bool {
        let mut changed = false;

        field_label(ui, "NOMBRE");
        changed |= ui
            .add(TextEdit::singleline(&mut self.name_box).desired_width(f32::INFINITY))
            .changed();

        ui.add_space(8.0);
        changed |= ui
            .checkbox(&mut self.enabled_check, "Regla habilitada")
            .changed();

        ui.add_space(8.0);
        field_label(ui, "CRITERIOS DE MATCH (se combinan con Y)");
        Frame::NONE
            .fill(tokens::PANEL)
            .stroke(Stroke::new(1.0, tokens::LINE))
            .inner_margin(Margin::same(10))
            .show(ui, |ui| {
                changed |= criterion_row(ui, "Exe", &mut self.exe_check, &mut self.exe_box);
                ui.add_space(6.0);
                changed |=
                    criterion_row(ui, "Cmdline", &mut self.cmdline_check, &mut self.cmdline_box);
                ui.add_space(6.0);
                changed |= criterion_row(ui, "Clase", &mut self.class_check, &mut self.class_box);
                ui.add_space(6.0);
                changed |= criterion_row(ui, "Título", &mut self.title_check, &mut self.title_box);
                ui.horizontal(|ui| {
                    ui.add_space(84.0);
                    ui.label(
                        RichText::new(
                            "El título es un regex (.NET). Se ancla con ^ y $ para que no matchee de más.",
                        )
                        .size(10.0)
                        .color(tokens::MUTED),
                    );
                });
                ui.add_space(6.0);
                changed |= criterion_row(ui, "AUMID", &mut self.aumid_check, &mut self.aumid_box);
            });

        ui.add_space(8.0);
        field_label(ui, "MONITOR DE DESTINO");
        changed |= ui
            .add(TextEdit::singleline(&mut self.monitors_box).desired_width(f32::INFINITY))
            .changed();
        ui.label(
            RichText::new(&self.known_aliases_text)
                .size(10.0)
                .color(tokens::MUTED),
        );

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.set_width(220.0);
                field_label(ui, "ESTADO");
                ComboBox::from_id_salt("state_combo")
                    .width(220.0)
                    .selected_text(format!("{:?}", self.state_combo))
                    .show_ui(ui, |ui| {
                        for val in [
                            WindowState::Normal,
                            WindowState::Maximized,
                            WindowState::Minimized,
                            WindowState::Borderless,
                        ] {
                            if ui
                                .selectable_value(&mut self.state_combo, val, format!("{val:?}"))
                                .changed()
                            {
                                changed = true;
                            }
                        }
                    });
            });
            ui.add_space(16.0);
            ui.vertical(|ui| {
                ui.set_width(220.0);
                field_label(ui, "SI EL MONITOR NO ESTÁ");
                ComboBox::from_id_salt("if_missing_combo")
                    .width(220.0)
                    .selected_text(format!("{:?}", self.if_missing_combo))
                    .show_ui(ui, |ui| {
                        for val in [IfMissing::Skip, IfMissing::Primary, IfMissing::Nearest] {
                            if ui
                                .selectable_value(
                                    &mut self.if_missing_combo,
                                    val,
                                    format!("{val:?}"),
                                )
                                .changed()
                            {
                                changed = true;
                            }
                        }
                    });
            });
        });

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.set_width(220.0);
                field_label(ui, "CUÁNDO SE APLICA (varias ventanas)");
                ComboBox::from_id_salt("apply_combo")
                    .width(220.0)
                    .selected_text(format!("{:?}", self.apply_combo))
                    .show_ui(ui, |ui| {
                        for val in [ApplyMode::All, ApplyMode::First, ApplyMode::Rotate] {
                            if ui
                                .selectable_value(&mut self.apply_combo, val, format!("{val:?}"))
                                .changed()
                            {
                                changed = true;
                            }
                        }
                    });
            });
            ui.add_space(16.0);
            ui.vertical(|ui| {
                ui.set_width(220.0);
                field_label(ui, "REINTENTOS (ms, separados por coma)");
                changed |= ui
                    .add(TextEdit::singleline(&mut self.retry_box).desired_width(220.0))
                    .changed();
            });
        });

        ui.add_space(8.0);
        field_label(
            ui,
            "RECT — RELATIVO AL MONITOR DE LA REGLA (sólo si el estado es normal)",
        );
        let is_normal = self.state_combo == WindowState::Normal;
        ui.add_enabled_ui(is_normal, |ui| {
            ui.horizontal(|ui| {
                for (label, val) in [
                    ("left", &mut self.rect_left_box),
                    ("top", &mut self.rect_top_box),
                    ("right", &mut self.rect_right_box),
                    ("bottom", &mut self.rect_bottom_box),
                ] {
                    ui.vertical(|ui| {
                        ui.set_width(100.0);
                        ui.label(RichText::new(label).size(11.0).color(tokens::MUTED));
                        changed |= ui
                            .add(TextEdit::singleline(val).desired_width(100.0))
                            .changed();
                    });
                    ui.add_space(6.0);
                }
            });
        });

        ui.add_space(8.0);
        field_label(ui, "BORDE PROPIO DE LA APP (bleed)");
        Frame::NONE
            .fill(tokens::PANEL)
            .stroke(Stroke::new(1.0, tokens::LINE))
            .inner_margin(Margin::same(10))
            .show(ui, |ui| {
                if ui
                    .radio_value(
                        &mut self.bleed_choice,
                        BleedChoice::Auto,
                        "Automático — MonSelect mide si la app dibuja su propio borde",
                    )
                    .changed()
                {
                    changed = true;
                }
                if ui
                    .radio_value(
                        &mut self.bleed_choice,
                        BleedChoice::Never,
                        "Nunca — la app no dibuja borde propio, no compensar",
                    )
                    .changed()
                {
                    changed = true;
                }
                ui.horizontal(|ui| {
                    if ui
                        .radio_value(&mut self.bleed_choice, BleedChoice::Fixed, "Fijo:")
                        .changed()
                    {
                        changed = true;
                    }
                    let is_fixed = self.bleed_choice == BleedChoice::Fixed;
                    ui.add_enabled_ui(is_fixed, |ui| {
                        if ui
                            .add(
                                TextEdit::singleline(&mut self.bleed_fixed_box).desired_width(60.0),
                            )
                            .changed()
                        {
                            changed = true;
                        }
                    });
                    ui.label(RichText::new("px").color(tokens::MUTED));
                });
                ui.add_space(6.0);
                ui.label(
                    RichText::new(&self.bleed_measured_text)
                        .size(11.0)
                        .color(tokens::MUTED),
                );
            });

        changed
    }

    fn render_right_column(&self, ui: &mut egui::Ui, body_height: f32) {
        let has_errors = !self.errors.is_empty();
        let matches_h = if has_errors {
            (body_height * 0.34).max(140.0)
        } else {
            (body_height * 0.48).max(160.0)
        };
        let errors_h = if has_errors {
            (body_height * 0.24).max(90.0)
        } else {
            0.0
        };

        field_label(ui, "VENTANAS ABIERTAS QUE MATCHEAN AHORA");
        Frame::NONE
            .fill(tokens::PANEL)
            .stroke(Stroke::new(1.0, tokens::LINE))
            .inner_margin(Margin::same(8))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ScrollArea::vertical()
                    .id_salt("rule_editor_matches")
                    .max_height(matches_h)
                    .show(ui, |ui| {
                        let header_color = if self.matches_count == 0 {
                            tokens::MUTED
                        } else {
                            tokens::MATCH
                        };
                        ui.label(
                            RichText::new(&self.matches_header)
                                .size(12.0)
                                .color(header_color),
                        );
                        ui.add_space(4.0);
                        for item in &self.matched_items {
                            ui.label(
                                RichText::new(item)
                                    .size(12.0)
                                    .color(Color32::from_rgb(211, 211, 211)),
                            );
                        }
                    });
            });

        if has_errors {
            ui.add_space(10.0);
            field_label(ui, "PROBLEMAS");
            Frame::NONE
                .fill(tokens::ERROR_BG)
                .stroke(Stroke::new(1.0, tokens::ALARM))
                .inner_margin(Margin::same(8))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ScrollArea::vertical()
                        .id_salt("rule_editor_errors")
                        .max_height(errors_h)
                        .show(ui, |ui| {
                            for err in &self.errors {
                                ui.label(
                                    RichText::new(format!("• {err}"))
                                        .size(12.0)
                                        .color(tokens::ALARM),
                                );
                            }
                        });
                });
        }

        ui.add_space(10.0);
        field_label(ui, "LO QUE VA A QUEDAR EN RULES.YAML");
        let yaml_h = (ui.available_height() - 10.0).max(120.0);
        Frame::NONE
            .fill(tokens::PANEL)
            .stroke(Stroke::new(1.0, tokens::LINE))
            .inner_margin(Margin::same(10))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ScrollArea::both()
                    .id_salt("rule_editor_yaml")
                    .max_height(yaml_h)
                    .show(ui, |ui| {
                        // Sin cortar líneas: como el TextBlock del C# dentro de un
                        // ScrollViewer horizontal.
                        ui.add(
                            egui::Label::new(
                                RichText::new(&self.yaml_preview)
                                    .font(FontId::new(11.5, FontFamily::Monospace))
                                    .color(tokens::TEXT),
                            )
                            .wrap_mode(egui::TextWrapMode::Extend),
                        );
                    });
            });
    }
}

fn field_label(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).size(11.0).color(tokens::MUTED));
    ui.add_space(3.0);
}

fn criterion_row(ui: &mut egui::Ui, label: &str, checked: &mut bool, value: &mut String) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            egui::Vec2::new(80.0, 22.0),
            Layout::left_to_right(egui::Align::Center),
            |ui| {
                // Ancho fijo para que todos los cuadros arranquen alineados.
                ui.set_min_width(80.0);
                if ui.checkbox(checked, label).changed() {
                    changed = true;
                }
            },
        );
        let enabled = *checked;
        ui.add_enabled_ui(enabled, |ui| {
            if ui
                .add(TextEdit::singleline(value).desired_width(ui.available_width().min(380.0)))
                .changed()
            {
                changed = true;
            }
        });
    });
    changed
}

fn optional_field(check: bool, text: &str) -> Option<String> {
    if check && !text.trim().is_empty() {
        Some(text.trim().to_owned())
    } else {
        None
    }
}

pub fn parse_int_list(text: &str, field: &str, parse_errors: &mut Vec<String>) -> Option<Vec<i32>> {
    if text.trim().is_empty() {
        return None;
    }

    let parts: Vec<&str> = text
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    let mut values = Vec::with_capacity(parts.len());
    for part in parts {
        let Ok(value) = part.parse::<i32>() else {
            parse_errors.push(format!(
                "El campo de {field} tiene un valor que no es un número entero: '{part}'."
            ));
            return None;
        };
        values.push(value);
    }
    Some(values)
}

fn describe_open_windows(bootstrap: &Bootstrap) -> Vec<WindowInfo> {
    top_level_windows::enumerate()
        .into_iter()
        .filter_map(|h| bootstrap.probe().describe(h).ok().flatten())
        .filter(|info| !info.title.is_empty())
        .collect()
}
