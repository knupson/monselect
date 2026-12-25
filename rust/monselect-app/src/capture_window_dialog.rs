use crate::{
    bootstrap::Bootstrap,
    desktop_map,
    gui_window::{self, accent_button, regular_button},
    open_window_row::{self, OpenWindowRow},
    tokens,
};
use eframe::egui::{
    self, Color32, FontFamily, FontId, Frame, Layout, Margin, RichText, Stroke, Vec2,
    ViewportBuilder, ViewportId,
};
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CaptureDialogOutcome {
    Open,
    Cancelled,
    Confirmed(Box<OpenWindowRow>),
}

pub struct CaptureWindowDialogState {
    pub handle: isize,
    pub title: String,
    pub instruction_text: String,
    pub live_status_text: String,
    pub confirm_enabled: bool,
    pub stopped: bool,
    pub rows: Vec<OpenWindowRow>,
    pub(crate) last_refresh: Instant,
}

impl CaptureWindowDialogState {
    pub fn new(bootstrap: &Bootstrap, handle: isize, title: String) -> Self {
        let instruction_text = format!(
            "Acomodá \"{title}\" donde la querés dejar — movela, cambiale el tamaño o maximizala — y hacé clic en \"Confirmar posición\" cuando esté lista. MonSelect no la va a tocar mientras tanto."
        );
        let mut state = Self {
            handle,
            title,
            instruction_text,
            live_status_text: String::new(),
            confirm_enabled: false,
            stopped: false,
            rows: Vec::new(),
            last_refresh: Instant::now() - Duration::from_secs(1),
        };
        state.refresh(bootstrap);
        state
    }

    pub fn refresh(&mut self, bootstrap: &Bootstrap) {
        let is_win = bootstrap.window_system().is_window(self.handle);
        let rows = if is_win {
            open_window_row::build(bootstrap)
        } else {
            Vec::new()
        };
        self.refresh_with(is_win, rows);
        self.last_refresh = Instant::now();
    }

    pub fn refresh_with(&mut self, is_window: bool, rows: Vec<OpenWindowRow>) {
        if !is_window {
            self.stopped = true;
            self.live_status_text = "La ventana se cerró. Cancelá y elegí otra.".to_owned();
            self.confirm_enabled = false;
            return;
        }

        self.rows = rows;
        if let Some(row) = self.rows.iter().find(|r| r.handle == self.handle) {
            self.live_status_text = format!(
                "Monitor: {}   ·   Estado: {}   ·   Rect visible: {}",
                row.monitor_label, row.state_label, row.visible_bounds
            );
            self.confirm_enabled = true;
        } else {
            self.live_status_text =
                "No se puede leer esta ventana ahora mismo (¿se ocultó o minimizó a la bandeja?)."
                    .to_owned();
            self.confirm_enabled = false;
        }
    }

    pub fn show(&mut self, ctx: &egui::Context, bootstrap: &Bootstrap) -> CaptureDialogOutcome {
        if !self.stopped && self.last_refresh.elapsed() >= Duration::from_millis(200) {
            self.refresh(bootstrap);
        }
        if !self.stopped {
            ctx.request_repaint_after(Duration::from_millis(200));
        }

        let mut outcome = CaptureDialogOutcome::Open;
        let viewport_id = ViewportId::from_hash_of("MonSelect.CaptureWindowDialog");
        let builder = ViewportBuilder::default()
            .with_title("Capturar posición de la ventana")
            .with_inner_size([820.0, 640.0])
            .with_min_inner_size([620.0, 480.0]);

        ctx.show_viewport_immediate(viewport_id, builder, |vui, _class| {
            gui_window::apply_theme(vui.ctx());
            if vui.input(|i| i.viewport().close_requested()) {
                outcome = CaptureDialogOutcome::Cancelled;
                return;
            }

            egui::CentralPanel::default()
                .frame(Frame::NONE.fill(tokens::INK).inner_margin(Margin::same(20)))
                .show(vui, |ui| {
                    ui.label(
                        RichText::new("Capturar posición de la ventana")
                            .size(16.0)
                            .strong()
                            .color(tokens::TEXT),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(&self.instruction_text)
                            .size(13.0)
                            .color(tokens::ACCENT),
                    );
                    ui.add_space(14.0);

                    let bottom_reserved = 120.0;
                    let map_height = (ui.available_height() - bottom_reserved).max(200.0);
                    let map_size = Vec2::new(ui.available_width(), map_height);
                    let monitors = bootstrap.monitors().monitors();
                    let rule_set = bootstrap.current_rule_set();
                    desktop_map::render(
                        ui,
                        map_size,
                        tokens::PANEL,
                        &monitors,
                        &self.rows,
                        &rule_set,
                        Some(self.handle),
                        |_| {},
                    );

                    ui.add_space(10.0);
                    Frame::NONE
                        .fill(tokens::PANEL)
                        .stroke(Stroke::new(1.0, tokens::LINE))
                        .inner_margin(Margin::same(12))
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.label(
                                RichText::new(&self.live_status_text)
                                    .font(FontId::new(13.0, FontFamily::Monospace))
                                    .color(tokens::TEXT),
                            );
                        });

                    ui.add_space(16.0);
                    ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                        if accent_button(ui, "Confirmar posición", self.confirm_enabled).clicked()
                        {
                            if let Some(row) =
                                self.rows.iter().find(|r| r.handle == self.handle).cloned()
                            {
                                outcome = CaptureDialogOutcome::Confirmed(Box::new(row));
                            } else {
                                gui_window::show_warning_box(
                                    "MonSelect",
                                    "No se pudo leer la ventana; probá de nuevo.",
                                );
                            }
                        }
                        ui.add_space(8.0);
                        if regular_button(ui, "Cancelar", [14.0, 7.0]).clicked() {
                            outcome = CaptureDialogOutcome::Cancelled;
                        }
                    });
                });
        });

        let _ = Color32::TRANSPARENT;
        outcome
    }
}
