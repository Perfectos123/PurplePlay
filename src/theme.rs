//! Чёрно-фиолетовая палитра и оформление egui.

use eframe::egui;

pub const BG: egui::Color32 = egui::Color32::from_rgb(10, 7, 20); // #0A0714
pub const BG_2: egui::Color32 = egui::Color32::from_rgb(15, 10, 28);
pub const SURFACE: egui::Color32 = egui::Color32::from_rgb(22, 15, 42);
pub const SURFACE_2: egui::Color32 = egui::Color32::from_rgb(31, 21, 58);
pub const SURFACE_3: egui::Color32 = egui::Color32::from_rgb(44, 30, 82);
pub const ACCENT: egui::Color32 = egui::Color32::from_rgb(139, 92, 246); // #8B5CF6
pub const ACCENT_BRIGHT: egui::Color32 = egui::Color32::from_rgb(196, 165, 250);
pub const ACCENT_DEEP: egui::Color32 = egui::Color32::from_rgb(91, 33, 182);
pub const TEXT: egui::Color32 = egui::Color32::from_rgb(237, 233, 247);
pub const TEXT_DIM: egui::Color32 = egui::Color32::from_rgb(152, 140, 184);
pub const TEXT_FAINT: egui::Color32 = egui::Color32::from_rgb(106, 96, 134);
pub const DANGER: egui::Color32 = egui::Color32::from_rgb(244, 63, 94);
pub const WAVE_DIM: egui::Color32 = egui::Color32::from_rgb(87, 62, 152);
pub const HL_FILL: egui::Color32 = egui::Color32::from_rgba_premultiplied(139, 92, 246, 30);

pub fn lerp_color(a: egui::Color32, b: egui::Color32, t: f32) -> egui::Color32 {
    let t = t.clamp(0.0, 1.0);
    egui::Color32::from_rgb(
        (a.r() as f32 + (b.r() as f32 - a.r() as f32) * t) as u8,
        (a.g() as f32 + (b.g() as f32 - a.g() as f32) * t) as u8,
        (a.b() as f32 + (b.b() as f32 - a.b() as f32) * t) as u8,
    )
}

pub fn apply(ctx: &egui::Context) {
    let mut style = egui::Style::default();
    let v = &mut style.visuals;
    v.dark_mode = true;
    v.panel_fill = BG;
    v.window_fill = BG_2;
    v.extreme_bg_color = BG;
    v.faint_bg_color = SURFACE;
    v.hyperlink_color = ACCENT_BRIGHT;
    v.override_text_color = Some(TEXT);
    v.selection.bg_fill = ACCENT_DEEP;
    v.selection.stroke = egui::Stroke::new(1.0, ACCENT_BRIGHT);
    v.widgets.noninteractive.bg_fill = SURFACE;
    v.widgets.noninteractive.weak_bg_fill = egui::Color32::TRANSPARENT;
    v.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0, TEXT_DIM);
    v.widgets.noninteractive.bg_stroke = egui::Stroke::NONE;
    v.widgets.inactive.weak_bg_fill = SURFACE_2;
    v.widgets.inactive.bg_fill = SURFACE_2;
    v.widgets.inactive.fg_stroke = egui::Stroke::new(1.0, TEXT);
    v.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, SURFACE_3);
    v.widgets.hovered.weak_bg_fill = SURFACE_3;
    v.widgets.hovered.bg_fill = SURFACE_3;
    v.widgets.hovered.fg_stroke = egui::Stroke::new(1.0, ACCENT_BRIGHT);
    v.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, ACCENT);
    v.widgets.active.weak_bg_fill = ACCENT;
    v.widgets.active.bg_fill = ACCENT;
    v.widgets.active.fg_stroke = egui::Stroke::new(1.0, egui::Color32::WHITE);
    v.widgets.open.weak_bg_fill = SURFACE_3;
    v.window_corner_radius = 12.into();
    v.menu_corner_radius = 10.into();
    v.widgets.noninteractive.corner_radius = 8.into();
    v.widgets.inactive.corner_radius = 8.into();
    v.widgets.hovered.corner_radius = 8.into();
    v.widgets.active.corner_radius = 8.into();
    v.widgets.open.corner_radius = 8.into();

    style.spacing.button_padding = egui::vec2(10.0, 6.0);
    // Labels не выделяются мышью: иначе egui показывает текстовый курсор
    // над любым текстом (и кнопками на базе Label).
    style.interaction.selectable_labels = false;
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.text_styles.insert(egui::TextStyle::Body, egui::FontId::proportional(14.5));
    style.text_styles.insert(egui::TextStyle::Button, egui::FontId::proportional(14.0));
    style.text_styles.insert(egui::TextStyle::Small, egui::FontId::proportional(12.0));
    style.text_styles.insert(egui::TextStyle::Heading, egui::FontId::proportional(20.0));

    ctx.set_style_of(egui::Theme::Dark, style.clone());
    ctx.set_style_of(egui::Theme::Light, style);
}

/// Вертикальный градиент.
pub fn v_gradient(p: &egui::Painter, rect: egui::Rect, top: egui::Color32, bottom: egui::Color32) {
    if rect.height() <= 0.0 || rect.width() <= 0.0 {
        return;
    }
    p.add(egui::Shape::gradient_rect(
        rect,
        egui::Direction::TopDown,
        [top, bottom],
    ));
}

/// Мягкое «свечение» — несколько полупрозрачных кругов.
pub fn glow(p: &egui::Painter, center: egui::Pos2, radius: f32, color: egui::Color32, layers: usize) {
    for i in (1..=layers.max(1)).rev() {
        let t = i as f32 / layers.max(1) as f32;
        let c = egui::Color32::from_rgba_unmultiplied(
            color.r(),
            color.g(),
            color.b(),
            (color.a() as f32 * (1.0 - t) * 0.16) as u8,
        );
        p.add(egui::Shape::circle_filled(center, radius * t, c));
    }
}

pub fn fmt_time(s: f32) -> String {
    let s = s.max(0.0) as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, (s % 3600) / 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}
