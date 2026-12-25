use crate::{open_window_row::OpenWindowRow, tokens};
use eframe::egui::{
    self, Align2, Color32, FontFamily, FontId, Pos2, Rect as EguiRect, Sense, Stroke, StrokeKind,
    Vec2,
};
use monselect_core::{monitors::MonitorInfo, rules::RuleSet};
use std::collections::{HashMap, HashSet};

pub const PADDING: f64 = 18.0;
pub const LABEL_FONT_SIZE: f64 = 10.5;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MapBox {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl MapBox {
    pub fn area(self) -> f64 {
        self.w.max(0.0) * self.h.max(0.0)
    }

    pub fn to_egui_rect(self, origin: Pos2) -> EguiRect {
        let min = Pos2::new(origin.x + self.x as f32, origin.y + self.y as f32);
        let max = Pos2::new(min.x + self.w as f32, min.y + self.h as f32);
        EguiRect::from_min_max(min, max)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct MonitorChipLayout {
    pub box_rect: MapBox,
    pub text: String,
    pub text_pos: (f64, f64),
}

#[derive(Clone, Debug, PartialEq)]
pub struct WindowLayout {
    pub handle: isize,
    pub title: String,
    pub accessible_name: String,
    pub matched_rule: String,
    pub box_rect: MapBox,
    pub selected: bool,
    pub show_label: bool,
    pub label_text: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MapLayout {
    pub monitor_boxes: Vec<MapBox>,
    pub monitor_chips: Vec<MonitorChipLayout>,
    pub windows: Vec<WindowLayout>,
}

pub fn measure_width(text: &str) -> f64 {
    text.chars().count() as f64 * LABEL_FONT_SIZE * 0.56
}

pub fn overlaps_any(placed: &[MapBox], candidate: MapBox) -> bool {
    for p in placed {
        let ix = ((candidate.x + candidate.w).min(p.x + p.w) - candidate.x.max(p.x)).max(0.0);
        let iy = ((candidate.y + candidate.h).min(p.y + p.h) - candidate.y.max(p.y)).max(0.0);
        let overlap = ix * iy;

        if candidate.area() > 0.0 && overlap / candidate.area() > 0.3 {
            return true;
        }
    }
    false
}

pub fn compute_layout(
    canvas_width: f64,
    canvas_height: f64,
    monitors: &[MonitorInfo],
    windows: &[OpenWindowRow],
    rule_set: &RuleSet,
    selected_handle: Option<isize>,
) -> MapLayout {
    let width = if canvas_width > 0.0 {
        canvas_width
    } else {
        900.0
    };
    let height = if canvas_height > 0.0 {
        canvas_height
    } else {
        420.0
    };

    if monitors.is_empty() {
        return MapLayout::default();
    }

    let min_x = monitors.iter().map(|m| m.bounds.left).min().unwrap_or(0);
    let min_y = monitors.iter().map(|m| m.bounds.top).min().unwrap_or(0);
    let max_x = monitors.iter().map(|m| m.bounds.right).max().unwrap_or(1);
    let max_y = monitors.iter().map(|m| m.bounds.bottom).max().unwrap_or(1);

    let total_w = (max_x - min_x).max(1) as f64;
    let total_h = (max_y - min_y).max(1) as f64;

    let mut scale = ((width - PADDING * 2.0) / total_w).min((height - PADDING * 2.0) / total_h);
    if !(scale > 0.0 && scale.is_finite()) {
        scale = 0.05;
    }

    let used_w = total_w * scale;
    let used_h = total_h * scale;
    let offset_x = PADDING + ((width - PADDING * 2.0 - used_w) / 2.0).max(0.0);
    let offset_y = PADDING + ((height - PADDING * 2.0 - used_h) / 2.0).max(0.0);

    let to_canvas = |x: i32, y: i32| -> (f64, f64) {
        (
            offset_x + (x - min_x) as f64 * scale,
            offset_y + (y - min_y) as f64 * scale,
        )
    };

    let monitor_boxes = monitors
        .iter()
        .map(|m| {
            let top_left = to_canvas(m.bounds.left, m.bounds.top);
            let bottom_right = to_canvas(m.bounds.right, m.bounds.bottom);
            MapBox {
                x: top_left.0,
                y: top_left.1,
                w: (bottom_right.0 - top_left.0).max(1.0),
                h: (bottom_right.1 - top_left.1).max(1.0),
            }
        })
        .collect();

    let mut geometry = HashMap::with_capacity(windows.len());
    for w in windows {
        let top_left = to_canvas(w.visible_bounds.left, w.visible_bounds.top);
        geometry.insert(
            w.handle,
            MapBox {
                x: top_left.0,
                y: top_left.1,
                w: (w.visible_bounds.width() as f64 * scale).max(2.0),
                h: (w.visible_bounds.height() as f64 * scale).max(2.0),
            },
        );
    }

    // Pass 1: decidir qué ventana se gana la etiqueta.
    let mut pass1: Vec<&OpenWindowRow> = windows.iter().collect();
    pass1.sort_by(|a, b| {
        let sel_a = if Some(a.handle) == selected_handle {
            0
        } else {
            1
        };
        let sel_b = if Some(b.handle) == selected_handle {
            0
        } else {
            1
        };
        sel_a.cmp(&sel_b).then_with(|| {
            geometry[&a.handle]
                .area()
                .total_cmp(&geometry[&b.handle].area())
        })
    });

    let mut labelled = HashSet::new();
    let mut placed_labels = Vec::new();

    for window in pass1 {
        let b = geometry[&window.handle];
        if b.w <= 34.0 || b.h <= 14.0 {
            continue;
        }
        let text = if !window.matched_rule.is_empty() {
            &window.matched_rule
        } else {
            &window.title
        };
        let label_box = MapBox {
            x: b.x + 3.0,
            y: b.y + 2.0,
            w: (b.w - 6.0).min(measure_width(text)),
            h: 14.0,
        };
        if overlaps_any(&placed_labels, label_box) {
            continue;
        }
        labelled.insert(window.handle);
        placed_labels.push(label_box);
    }

    // Pass 2: orden de dibujo (las más grandes atrás; las más chicas y la seleccionada arriba).
    let mut pass2: Vec<&OpenWindowRow> = windows.iter().collect();
    pass2.sort_by(|a, b| {
        geometry[&b.handle]
            .area()
            .total_cmp(&geometry[&a.handle].area())
            .then_with(|| {
                let sel_a = if Some(a.handle) == selected_handle {
                    1
                } else {
                    0
                };
                let sel_b = if Some(b.handle) == selected_handle {
                    1
                } else {
                    0
                };
                sel_a.cmp(&sel_b)
            })
    });

    let window_layouts = pass2
        .into_iter()
        .map(|w| {
            let label_text = if !w.matched_rule.is_empty() {
                w.matched_rule.clone()
            } else {
                w.title.clone()
            };
            WindowLayout {
                handle: w.handle,
                title: w.title.clone(),
                accessible_name: w.map_accessible_name(),
                matched_rule: w.matched_rule.clone(),
                box_rect: geometry[&w.handle],
                selected: Some(w.handle) == selected_handle,
                show_label: labelled.contains(&w.handle),
                label_text,
            }
        })
        .collect();

    let monitor_chips = monitors
        .iter()
        .map(|m| {
            let top_right = to_canvas(m.bounds.right, m.bounds.top);
            let alias = rule_set.alias_for(&m.id).unwrap_or(&m.gdi_name);
            let text = format!(
                "{alias}  {}×{}{}",
                m.bounds.width(),
                m.bounds.height(),
                if m.is_primary { "  ppal." } else { "" }
            );
            let chip_w = measure_width(&text) + 12.0;
            MonitorChipLayout {
                box_rect: MapBox {
                    x: top_right.0 - chip_w - 4.0,
                    y: top_right.1 + 4.0,
                    w: chip_w,
                    h: 18.0,
                },
                text,
                text_pos: (top_right.0 - chip_w + 2.0, top_right.1 + 7.0),
            }
        })
        .collect();

    MapLayout {
        monitor_boxes,
        monitor_chips,
        windows: window_layouts,
    }
}

#[allow(clippy::too_many_arguments)]
pub fn render(
    ui: &mut egui::Ui,
    size: Vec2,
    background: Color32,
    monitors: &[MonitorInfo],
    windows: &[OpenWindowRow],
    rule_set: &RuleSet,
    selected_handle: Option<isize>,
    mut on_window_clicked: impl FnMut(isize),
) {
    let (canvas_rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter_at(canvas_rect);

    painter.rect(
        canvas_rect,
        0.0,
        background,
        Stroke::new(1.0, tokens::LINE),
        StrokeKind::Inside,
    );

    if monitors.is_empty() {
        painter.text(
            Pos2::new(canvas_rect.left() + 8.0, canvas_rect.top() + 8.0),
            Align2::LEFT_TOP,
            "Sin monitores detectados.",
            FontId::new(12.0, FontFamily::Proportional),
            tokens::MUTED,
        );
        return;
    }

    let layout = compute_layout(
        f64::from(canvas_rect.width()),
        f64::from(canvas_rect.height()),
        monitors,
        windows,
        rule_set,
        selected_handle,
    );
    let origin = canvas_rect.min;

    for mon in &layout.monitor_boxes {
        let r = mon.to_egui_rect(origin);
        painter.rect(
            r,
            0.0,
            tokens::PANEL,
            Stroke::new(1.0, tokens::LINE),
            StrokeKind::Inside,
        );
    }

    let badges: Vec<_> = layout
        .monitor_chips
        .iter()
        .map(|chip| chip.box_rect.to_egui_rect(origin))
        .collect();
    for win in &layout.windows {
        let r = win.box_rect.to_egui_rect(origin);
        let response = ui.interact(
            r.intersect(canvas_rect),
            ui.scope_id().with(("map_window", win.handle)),
            Sense::click(),
        );
        crate::gui_window::accessible_selection(
            &response,
            egui::Role::ListBoxOption,
            win.selected,
            &win.accessible_name,
        );
        if response.clicked() {
            on_window_clicked(win.handle);
        }
        response
            .on_hover_text(&win.title)
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let has_rule = !win.matched_rule.is_empty();
        let stroke_color = if has_rule {
            tokens::ACCENT
        } else {
            tokens::LINE
        };

        if win.selected {
            let glow = EguiRect::from_min_max(
                Pos2::new(r.min.x - 3.0, r.min.y - 3.0),
                Pos2::new(r.max.x + 3.0, r.max.y + 3.0),
            );
            draw_dashed_rect(&painter, glow, Stroke::new(1.0, tokens::ACCENT), 2.0, 2.0);
        }

        let fill = if has_rule {
            tokens::ACCENT_FILL
        } else {
            Color32::TRANSPARENT
        };
        let thickness = if win.selected {
            2.5
        } else if has_rule {
            1.6
        } else {
            1.0
        };
        painter.rect(
            r,
            0.0,
            fill,
            Stroke::new(thickness, stroke_color),
            StrokeKind::Inside,
        );

        if win.show_label
            && let Some(text_rect) = window_title_rect(r, &badges)
        {
            let clipped = painter.with_clip_rect(text_rect.intersect(canvas_rect));
            let text = ellipsize_for_width(&win.label_text, f64::from(text_rect.width()));
            clipped.text(
                text_rect.min,
                Align2::LEFT_TOP,
                text,
                FontId::new(LABEL_FONT_SIZE as f32, FontFamily::Proportional),
                if has_rule {
                    tokens::ACCENT
                } else {
                    tokens::MUTED
                },
            );
        }
    }

    for chip in &layout.monitor_chips {
        let r = chip.box_rect.to_egui_rect(origin);
        painter.rect(
            r,
            0.0,
            tokens::PANEL,
            Stroke::new(1.0, tokens::LINE),
            StrokeKind::Inside,
        );
        painter.text(
            Pos2::new(
                origin.x + chip.text_pos.0 as f32,
                origin.y + chip.text_pos.1 as f32 - 2.0,
            ),
            Align2::LEFT_TOP,
            &chip.text,
            FontId::new(10.0, FontFamily::Monospace),
            tokens::MUTED,
        );
    }
}

/// Reserva el espacio a la izquierda de las chapitas que cruzan el título.
/// Si no queda ancho, omite el título en vez de pintarlo debajo de una chapita.
pub fn window_title_rect(window: EguiRect, badges: &[EguiRect]) -> Option<EguiRect> {
    let mut title = EguiRect::from_min_max(
        window.min + Vec2::new(3.0, 2.0),
        Pos2::new(window.right() - 3.0, window.top() + 18.0),
    );
    for badge in badges {
        if title.intersects(*badge) {
            title.max.x = title.max.x.min(badge.left() - 2.0);
        }
    }
    (title.width() > 0.0).then_some(title)
}

fn ellipsize_for_width(text: &str, max_width: f64) -> String {
    if measure_width(text) <= max_width {
        return text.to_owned();
    }
    let char_width = LABEL_FONT_SIZE * 0.56;
    let max_chars = (max_width / char_width).floor() as usize;
    if max_chars <= 1 {
        return "…".to_owned();
    }
    let prefix: String = text.chars().take(max_chars - 1).collect();
    format!("{prefix}…")
}

fn draw_dashed_rect(painter: &egui::Painter, rect: EguiRect, stroke: Stroke, dash: f32, gap: f32) {
    draw_dashed_line(
        painter,
        Pos2::new(rect.left(), rect.top()),
        Pos2::new(rect.right(), rect.top()),
        stroke,
        dash,
        gap,
    );
    draw_dashed_line(
        painter,
        Pos2::new(rect.right(), rect.top()),
        Pos2::new(rect.right(), rect.bottom()),
        stroke,
        dash,
        gap,
    );
    draw_dashed_line(
        painter,
        Pos2::new(rect.right(), rect.bottom()),
        Pos2::new(rect.left(), rect.bottom()),
        stroke,
        dash,
        gap,
    );
    draw_dashed_line(
        painter,
        Pos2::new(rect.left(), rect.bottom()),
        Pos2::new(rect.left(), rect.top()),
        stroke,
        dash,
        gap,
    );
}

fn draw_dashed_line(
    painter: &egui::Painter,
    from: Pos2,
    to: Pos2,
    stroke: Stroke,
    dash: f32,
    gap: f32,
) {
    let delta = to - from;
    let len = delta.length();
    if len <= 0.0 {
        return;
    }
    let dir = delta / len;
    let step = (dash + gap).max(1.0);
    let mut t = 0.0;
    while t < len {
        let end = (t + dash).min(len);
        painter.line_segment([from + dir * t, from + dir * end], stroke);
        t += step;
    }
}

#[cfg(test)]
mod title_layout_tests {
    use super::*;

    #[test]
    fn titles_avoid_badges_and_preserve_their_original_rect_elsewhere() {
        let window = EguiRect::from_min_size(Pos2::ZERO, Vec2::new(300.0, 100.0));
        let original = window_title_rect(window, &[]).unwrap();
        let badge = EguiRect::from_min_size(Pos2::new(180.0, 4.0), Vec2::new(116.0, 18.0));
        let title = window_title_rect(window, &[badge]).unwrap();
        assert!(!title.intersects(badge));
        assert_eq!(title.min, original.min);
        assert_eq!(title.right(), badge.left() - 2.0);
        let below = window.translate(Vec2::new(0.0, 40.0));
        assert_eq!(
            window_title_rect(below, &[badge]),
            window_title_rect(below, &[])
        );
        let covering = badge.translate(Vec2::new(-180.0, 0.0));
        assert!(window_title_rect(window, &[covering]).is_none());
        assert!(ellipsize_for_width("Título de ventana muy largo", 40.0).ends_with('…'));
    }
}
