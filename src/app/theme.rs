use eframe::egui::{self, Color32, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle};

pub(super) const PAPER: Color32 = Color32::from_rgb(249, 247, 242);
pub(super) const SIDEBAR: Color32 = Color32::from_rgb(238, 235, 228);
pub(super) const LINE: Color32 = Color32::from_rgb(219, 214, 204);
pub(super) const INCOME: Color32 = Color32::from_rgb(33, 98, 77);
pub(super) const EXPENSE: Color32 = Color32::from_rgb(144, 70, 51);
const INK: Color32 = Color32::from_rgb(43, 42, 37);
const MUTED: Color32 = Color32::from_rgb(99, 95, 85);
const HIGHLIGHT: Color32 = Color32::from_rgb(222, 235, 226);

pub(super) fn install(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Light);
    let mut fonts = FontDefinitions::default();
    for (family, name, file) in [
        (FontFamily::Proportional, "SF Pro", "SFNS.ttf"),
        (FontFamily::Monospace, "Menlo", "Menlo.ttc"),
    ] {
        if let Ok(bytes) = std::fs::read(format!("/System/Library/Fonts/{file}")) {
            fonts
                .font_data
                .insert(name.into(), FontData::from_owned(bytes).into());
            fonts.families.get_mut(&family).unwrap().insert(0, name.into());
        }
    }
    ctx.set_fonts(fonts);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(8.0, 5.0);
    style.spacing.interact_size.y = 24.0;
    style.text_styles.extend([
        (TextStyle::Body, FontId::proportional(14.0)),
        (TextStyle::Button, FontId::proportional(14.0)),
        (TextStyle::Heading, FontId::proportional(17.0)),
        (TextStyle::Monospace, FontId::monospace(13.0)),
        (TextStyle::Small, FontId::proportional(12.0)),
    ]);
    let mut visuals = egui::Visuals::light();
    visuals.panel_fill = PAPER;
    visuals.window_fill = PAPER;
    visuals.extreme_bg_color = Color32::WHITE;
    visuals.faint_bg_color = Color32::from_rgb(244, 241, 234);
    visuals.selection.bg_fill = HIGHLIGHT;
    visuals.selection.stroke = Stroke::new(1.0, INCOME);
    visuals.error_fg_color = EXPENSE;
    visuals.weak_text_color = Some(MUTED);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
    visuals.widgets.noninteractive.fg_stroke.color = INK;
    for (widget, fill, border) in [
        (&mut visuals.widgets.inactive, Color32::WHITE, LINE),
        (&mut visuals.widgets.hovered, HIGHLIGHT, INCOME),
        (&mut visuals.widgets.active, HIGHLIGHT, INCOME),
        (&mut visuals.widgets.open, HIGHLIGHT, INCOME),
    ] {
        widget.bg_fill = fill;
        widget.weak_bg_fill = fill;
        widget.bg_stroke = Stroke::new(1.0, border);
        widget.fg_stroke.color = INK;
        widget.corner_radius = 5.into();
    }
    style.visuals = visuals;
    ctx.set_style(style);
}

pub(super) fn primary(ui: &mut egui::Ui, label: &str) -> egui::Response {
    ui.scope(|ui| {
        let widgets = &mut ui.visuals_mut().widgets;
        for (widget, fill) in [
            (&mut widgets.inactive, INCOME),
            (&mut widgets.hovered, Color32::from_rgb(28, 82, 65)),
            (&mut widgets.active, Color32::from_rgb(22, 66, 52)),
        ] {
            widget.weak_bg_fill = fill;
            widget.bg_stroke = Stroke::new(1.0, fill);
            widget.fg_stroke.color = Color32::WHITE;
        }
        ui.button(label)
    })
    .inner
}
