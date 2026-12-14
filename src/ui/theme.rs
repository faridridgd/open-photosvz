//! Fonts, colours and widget styling.

use crate::config::{Settings, ThemeChoice};
use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle,
    Theme, Visuals,
};
use std::sync::Arc;

// All fonts are licensed under the SIL Open Font License 1.1 (see assets/licenses).
static INTER: &[u8] = include_bytes!("../../assets/fonts/Inter-Regular.otf");
static NOTO_SANS: &[u8] = include_bytes!("../../assets/fonts/NotoSans-Regular.ttf");
static JETBRAINS_MONO: &[u8] = include_bytes!("../../assets/fonts/JetBrainsMono-Regular.ttf");
static NOTO_DEVANAGARI: &[u8] = include_bytes!("../../assets/fonts/NotoSansDevanagari-Regular.ttf");
static NOTO_SC: &[u8] = include_bytes!("../../assets/fonts/NotoSansSC-Subset-Regular.otf");

pub fn font_definitions() -> FontDefinitions {
    let mut fonts = FontDefinitions::empty();
    for (name, bytes) in [
        ("Inter", INTER),
        ("NotoSans", NOTO_SANS),
        ("JetBrainsMono", JETBRAINS_MONO),
        ("NotoSansDevanagari", NOTO_DEVANAGARI),
        ("NotoSansSC", NOTO_SC),
    ] {
        fonts
            .font_data
            .insert(name.to_owned(), Arc::new(FontData::from_static(bytes)));
    }
    // Interface font first, then multilingual fallbacks for scripts Inter lacks.
    fonts.families.insert(
        FontFamily::Proportional,
        ["Inter", "NotoSans", "NotoSansDevanagari", "NotoSansSC"]
            .iter()
            .map(|s| s.to_string())
            .collect(),
    );
    fonts.families.insert(
        FontFamily::Monospace,
        [
            "JetBrainsMono",
            "Inter",
            "NotoSans",
            "NotoSansDevanagari",
            "NotoSansSC",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect(),
    );
    fonts
}

pub fn accent_color(settings: &Settings) -> Color32 {
    Color32::from_rgb(settings.accent[0], settings.accent[1], settings.accent[2])
}

fn make_visuals(dark: bool, accent: Color32) -> Visuals {
    let mut v = if dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    let r = CornerRadius::same(8);
    v.widgets.noninteractive.corner_radius = r;
    v.widgets.inactive.corner_radius = r;
    v.widgets.hovered.corner_radius = r;
    v.widgets.active.corner_radius = r;
    v.widgets.open.corner_radius = r;
    v.window_corner_radius = CornerRadius::same(12);
    v.menu_corner_radius = CornerRadius::same(10);
    v.selection.bg_fill = accent.gamma_multiply(if dark { 0.55 } else { 0.35 });
    v.selection.stroke = Stroke::new(1.0, accent);
    v.hyperlink_color = accent;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, accent.gamma_multiply(0.8));
    v.widgets.active.bg_stroke = Stroke::new(1.0, accent);
    if dark {
        v.panel_fill = Color32::from_rgb(0x1b, 0x1d, 0x22);
        v.window_fill = Color32::from_rgb(0x23, 0x26, 0x2c);
        v.extreme_bg_color = Color32::from_rgb(0x12, 0x13, 0x16);
        v.faint_bg_color = Color32::from_rgb(0x22, 0x25, 0x2b);
        v.widgets.inactive.weak_bg_fill = Color32::from_rgb(0x2b, 0x2f, 0x37);
        v.widgets.hovered.weak_bg_fill = Color32::from_rgb(0x35, 0x3a, 0x44);
    } else {
        v.panel_fill = Color32::from_rgb(0xf4, 0xf5, 0xf7);
        v.window_fill = Color32::from_rgb(0xff, 0xff, 0xff);
        v.extreme_bg_color = Color32::from_rgb(0xff, 0xff, 0xff);
        v.faint_bg_color = Color32::from_rgb(0xea, 0xec, 0xf0);
        v.widgets.inactive.weak_bg_fill = Color32::from_rgb(0xe6, 0xe8, 0xed);
        v.widgets.hovered.weak_bg_fill = Color32::from_rgb(0xd9, 0xdd, 0xe5);
    }
    v
}

/// Colour of the area behind the image.
pub fn canvas_color(dark: bool) -> Color32 {
    if dark {
        Color32::from_rgb(0x10, 0x11, 0x14)
    } else {
        Color32::from_rgb(0xe9, 0xeb, 0xef)
    }
}

pub fn apply(ctx: &egui::Context, settings: &Settings) {
    let accent = accent_color(settings);
    ctx.set_visuals_of(Theme::Dark, make_visuals(true, accent));
    ctx.set_visuals_of(Theme::Light, make_visuals(false, accent));
    ctx.set_theme(match settings.theme {
        ThemeChoice::Light => egui::ThemePreference::Light,
        ThemeChoice::Dark => egui::ThemePreference::Dark,
        ThemeChoice::System => egui::ThemePreference::System,
    });
    ctx.set_zoom_factor(settings.ui_scale);
    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = egui::vec2(8.0, 6.0);
        style.spacing.button_padding = egui::vec2(10.0, 5.0);
        style.spacing.interact_size.y = 28.0;
        style.spacing.slider_width = 150.0;
        style.text_styles.insert(
            TextStyle::Heading,
            FontId::new(18.0, FontFamily::Proportional),
        );
        style
            .text_styles
            .insert(TextStyle::Body, FontId::new(14.0, FontFamily::Proportional));
        style.text_styles.insert(
            TextStyle::Button,
            FontId::new(14.0, FontFamily::Proportional),
        );
        style.text_styles.insert(
            TextStyle::Small,
            FontId::new(12.0, FontFamily::Proportional),
        );
        style.text_styles.insert(
            TextStyle::Monospace,
            FontId::new(13.0, FontFamily::Monospace),
        );
        style.animation_time = 0.08; // short, subtle transitions
    });
}

pub fn is_dark(ctx: &egui::Context) -> bool {
    ctx.theme() == Theme::Dark
}
