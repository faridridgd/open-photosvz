//! Small reusable widgets.

use super::icon_list::Icon;
use super::icons::IconSet;
use eframe::egui::{self, Color32, CornerRadius, Response, Sense, Ui, vec2};

/// Rounded square icon button. `selected` highlights it with the accent colour.
pub fn icon_button(
    icons: &IconSet,
    ui: &mut Ui,
    icon: Icon,
    tip: &str,
    enabled: bool,
    selected: bool,
    accent: Color32,
) -> Response {
    let size = vec2(32.0, 32.0);
    let (rect, resp) = ui.allocate_exact_size(
        size,
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    if ui.is_rect_visible(rect) {
        let visuals = ui.style().interact(&resp);
        let fill = if selected {
            accent.gamma_multiply(0.28)
        } else if resp.hovered() && enabled {
            visuals.weak_bg_fill
        } else {
            Color32::TRANSPARENT
        };
        ui.painter().rect_filled(rect, CornerRadius::same(8), fill);
        if resp.has_focus() {
            ui.painter().rect_stroke(
                rect,
                CornerRadius::same(8),
                egui::Stroke::new(1.5, accent),
                egui::StrokeKind::Inside,
            );
        }
        let color = if !enabled {
            ui.visuals()
                .widgets
                .noninteractive
                .fg_stroke
                .color
                .gamma_multiply(0.45)
        } else if selected {
            accent
        } else {
            ui.visuals().widgets.inactive.fg_stroke.color
        };
        icons.paint(ui.painter(), icon, rect.shrink(6.5), color);
    }
    resp.on_hover_text(tip)
}

/// Button with an icon and a text label.
pub fn icon_text_button(
    icons: &IconSet,
    ui: &mut Ui,
    icon: Icon,
    text: &str,
    enabled: bool,
) -> Response {
    let galley = ui.painter().layout_no_wrap(
        text.to_owned(),
        egui::TextStyle::Button.resolve(ui.style()),
        ui.visuals().text_color(),
    );
    let size = vec2(12.0 + 18.0 + 6.0 + galley.size().x + 12.0, 30.0);
    let (rect, resp) = ui.allocate_exact_size(
        size,
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    if ui.is_rect_visible(rect) {
        let v = ui.style().interact(&resp);
        ui.painter()
            .rect_filled(rect, CornerRadius::same(8), v.weak_bg_fill);
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(8),
            v.bg_stroke,
            egui::StrokeKind::Inside,
        );
        let color = if enabled {
            v.fg_stroke.color
        } else {
            ui.visuals()
                .widgets
                .noninteractive
                .fg_stroke
                .color
                .gamma_multiply(0.5)
        };
        icons.paint(
            ui.painter(),
            icon,
            egui::Rect::from_center_size(
                egui::pos2(rect.min.x + 12.0 + 9.0, rect.center().y),
                vec2(18.0, 18.0),
            ),
            color,
        );
        ui.painter().text(
            egui::pos2(rect.min.x + 12.0 + 18.0 + 6.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            text,
            egui::TextStyle::Button.resolve(ui.style()),
            color,
        );
    }
    resp
}

pub fn separator_v(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(1.0, 22.0), Sense::hover());
    ui.painter().rect_filled(
        rect,
        0.0,
        ui.visuals().widgets.noninteractive.bg_stroke.color,
    );
}

/// A section title used in side panels.
pub fn section_title(ui: &mut Ui, text: &str) {
    ui.add_space(4.0);
    ui.label(egui::RichText::new(text).strong());
}

/// Compact 22 px icon button for table rows.
pub fn small_icon_button(icons: &IconSet, ui: &mut Ui, icon: Icon, tip: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::click());
    if ui.is_rect_visible(rect) {
        if resp.hovered() {
            ui.painter().rect_filled(
                rect,
                CornerRadius::same(6),
                ui.visuals().widgets.hovered.weak_bg_fill,
            );
        }
        let color = if resp.hovered() {
            ui.visuals().widgets.hovered.fg_stroke.color
        } else {
            ui.visuals()
                .widgets
                .noninteractive
                .fg_stroke
                .color
                .gamma_multiply(0.8)
        };
        icons.paint(ui.painter(), icon, rect.shrink(4.5), color);
    }
    resp.on_hover_text(tip)
}
