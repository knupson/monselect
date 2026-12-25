use crate::{
    gui_window::{self, accent_button, regular_button},
    open_window_row::OpenWindowRow,
    tokens,
};
use eframe::egui::{
    self, FontFamily, FontId, Frame, Layout, Margin, RichText, ScrollArea, Stroke, TextEdit,
    ViewportBuilder, ViewportId,
};
use monselect_core::{
    monitors::MonitorInfo,
    rules::{self, CaptureOptions, Rule},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CreateRuleDialogOutcome {
    Open,
    Cancelled,
    Saved(Box<Rule>),
}

pub struct CreateRuleDialogState {
    pub row: OpenWindowRow,
    pub monitor: MonitorInfo,
    pub monitor_alias: String,
    pub include_command_line: bool,
    pub include_title: bool,
    pub bleed: i32,
    pub name_box: String,
    pub title_box: String,
    pub title_hint: String,
    pub cmdline_box: String,
    pub cmdline_hint: String,
    pub yaml_preview: String,
    pub result: Option<Rule>,
}

impl CreateRuleDialogState {
    pub fn new(
        row: OpenWindowRow,
        monitor: MonitorInfo,
        monitor_alias: String,
        include_command_line: bool,
        include_title: bool,
        bleed: i32,
    ) -> Self {
        let name_box = default_name(&row);
        let (title_box, title_hint) = if include_title {
            let suggested = rules::default_title_regex(&row.info.title);
            let hint = if suggested.is_empty() {
                "El título no empieza con una letra: no hay una parte estable para sugerir. Escribí un patrón a mano, o dejá esto vacío para no incluir título en la regla.".to_owned()
            } else {
                "Coincide como substring en cualquier parte del título — no está anclado, así que sobrevive a que le cambien un contador o un banner alrededor. Editalo si hace falta.".to_owned()
            };
            (suggested, hint)
        } else {
            (String::new(), String::new())
        };

        let (cmdline_box, cmdline_hint) = if include_command_line {
            match rules::arguments_only(row.info.command_line.as_deref()) {
                None => (
                    String::new(),
                    "Esta ventana no tiene argumentos de línea de comando; no se va a agregar cmdline a la regla.".to_owned(),
                ),
                Some(args) => (
                    args,
                    "Sólo los argumentos — el ejecutable ya lo identifica match.exe. Editalo si hace falta.".to_owned(),
                ),
            }
        } else {
            (String::new(), String::new())
        };

        let mut state = Self {
            row,
            monitor,
            monitor_alias,
            include_command_line,
            include_title,
            bleed,
            name_box,
            title_box,
            title_hint,
            cmdline_box,
            cmdline_hint,
            yaml_preview: String::new(),
            result: None,
        };
        state.update_preview();
        state
    }

    pub fn update_preview(&mut self) {
        let name = if self.name_box.trim().is_empty() {
            "(sin nombre)"
        } else {
            self.name_box.trim()
        };

        let title_override = if self.include_title && !self.title_box.trim().is_empty() {
            Some(self.title_box.trim().to_owned())
        } else {
            None
        };
        let cmdline_override = if self.include_command_line && !self.cmdline_box.trim().is_empty() {
            Some(self.cmdline_box.trim().to_owned())
        } else {
            None
        };
        let include_title = title_override.is_some();
        let include_command_line = cmdline_override.is_some();

        match rules::window_to_rule(
            &self.row.info,
            self.row.visible_bounds,
            self.monitor.bounds,
            &self.monitor_alias,
            name,
            CaptureOptions {
                include_command_line,
                include_title,
                title_regex: title_override,
                command_line_arguments: cmdline_override,
                bleed: self.bleed,
                literal_exe: false,
            },
        ) {
            Ok(rule) => {
                self.yaml_preview = rules::render_rule(&rule);
                self.result = Some(rule);
            }
            Err(ex) => {
                self.result = None;
                self.yaml_preview = format!("# no se puede armar la regla: {ex}");
            }
        }
    }

    pub fn show(&mut self, ctx: &egui::Context) -> CreateRuleDialogOutcome {
        let mut outcome = CreateRuleDialogOutcome::Open;
        let viewport_id = ViewportId::from_hash_of("MonSelect.CreateRuleDialog");
        let builder = ViewportBuilder::default()
            .with_title("Crear regla desde esta ventana")
            .with_inner_size([640.0, 620.0])
            .with_resizable(false);

        ctx.show_viewport_immediate(viewport_id, builder, |vui, _class| {
            gui_window::apply_theme(vui.ctx());
            if vui.input(|i| i.viewport().close_requested()) {
                outcome = CreateRuleDialogOutcome::Cancelled;
                return;
            }

            egui::CentralPanel::default()
                .frame(Frame::NONE.fill(tokens::INK).inner_margin(Margin::same(20)))
                .show(vui, |ui| {
                    let mut changed = false;

                    ui.label(
                        RichText::new("Crear regla desde esta ventana")
                            .size(16.0)
                            .strong()
                            .color(tokens::TEXT),
                    );
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(
                            "Reproduce la ventana exactamente donde está ahora: mismo monitor, mismo estado, mismo rect visible.",
                        )
                        .size(11.0)
                        .color(tokens::MUTED),
                    );
                    ui.add_space(16.0);

                    ui.label(
                        RichText::new("NOMBRE DE LA REGLA")
                            .size(11.0)
                            .color(tokens::MUTED),
                    );
                    ui.add_space(4.0);
                    if ui
                        .add(
                            TextEdit::singleline(&mut self.name_box)
                                .desired_width(f32::INFINITY)
                                .font(FontId::new(14.0, FontFamily::Proportional)),
                        )
                        .changed()
                    {
                        changed = true;
                    }
                    ui.add_space(10.0);

                    if self.include_title {
                        ui.label(
                            RichText::new("TÍTULO (SUBSTRING/REGEX, SIN ANCLAR)")
                                .size(11.0)
                                .color(tokens::MUTED),
                        );
                        ui.add_space(4.0);
                        if ui
                            .add(
                                TextEdit::singleline(&mut self.title_box)
                                    .desired_width(f32::INFINITY)
                                    .font(FontId::new(13.0, FontFamily::Proportional)),
                            )
                            .changed()
                        {
                            changed = true;
                        }
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(&self.title_hint)
                                .size(11.0)
                                .color(tokens::MUTED),
                        );
                        ui.add_space(10.0);
                    }

                    if self.include_command_line {
                        ui.label(
                            RichText::new("ARGUMENTOS DE LÍNEA DE COMANDO")
                                .size(11.0)
                                .color(tokens::MUTED),
                        );
                        ui.add_space(4.0);
                        if ui
                            .add(
                                TextEdit::singleline(&mut self.cmdline_box)
                                    .desired_width(f32::INFINITY)
                                    .font(FontId::new(13.0, FontFamily::Proportional)),
                            )
                            .changed()
                        {
                            changed = true;
                        }
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(&self.cmdline_hint)
                                .size(11.0)
                                .color(tokens::MUTED),
                        );
                        ui.add_space(10.0);
                    }

                    if changed {
                        self.update_preview();
                    }

                    ui.label(
                        RichText::new("LO QUE SE VA A ESCRIBIR EN RULES.YAML")
                            .size(11.0)
                            .color(tokens::MUTED),
                    );
                    ui.add_space(6.0);
                    let preview_height = (ui.available_height() - 56.0).clamp(100.0, 240.0);
                    Frame::NONE
                        .fill(tokens::PANEL)
                        .stroke(Stroke::new(1.0, tokens::LINE))
                        .inner_margin(Margin::same(12))
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ScrollArea::both().max_height(preview_height).show(ui, |ui| {
                                ui.label(
                                    RichText::new(&self.yaml_preview)
                                        .font(FontId::new(12.0, FontFamily::Monospace))
                                        .color(tokens::TEXT),
                                );
                            });
                        });

                    ui.add_space(16.0);
                    ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                        if accent_button(ui, "Guardar regla", true).clicked() {
                            if self.name_box.trim().is_empty() {
                                gui_window::show_warning_box(
                                    "MonSelect",
                                    "La regla necesita un nombre.",
                                );
                            } else {
                                self.update_preview();
                                if let Some(rule) = self.result.clone() {
                                    outcome = CreateRuleDialogOutcome::Saved(Box::new(rule));
                                }
                            }
                        }
                        ui.add_space(8.0);
                        if regular_button(ui, "Cancelar", [14.0, 7.0]).clicked() {
                            outcome = CreateRuleDialogOutcome::Cancelled;
                        }
                    });
                });
        });

        outcome
    }
}

pub fn default_name(row: &OpenWindowRow) -> String {
    if row.process.trim().is_empty() {
        row.title.clone()
    } else {
        row.process.clone()
    }
}
