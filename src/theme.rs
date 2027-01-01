//! Чёрно-фиолетовая палитра и оформление egui.

use eframe::egui;

pub const BG: egui::Color32 = egui::Color32::from_rgb(12, 11, 22); // #0A0714
pub const BG_2: egui::Color32 = egui::Color32::from_rgb(25, 22, 42);
pub const SURFACE: egui::Color32 = egui::Color32::from_rgb(32, 29, 48);
pub const SURFACE_2: egui::Color32 = egui::Color32::from_rgb(46, 40, 67);
pub const SURFACE_3: egui::Color32 = egui::Color32::from_rgb(65, 53, 89);
pub const ACCENT: egui::Color32 = egui::Color32::from_rgb(160, 114, 255); // #8B5CF6
pub const ACCENT_BRIGHT: egui::Color32 = egui::Color32::from_rgb(204, 177, 255);
pub const ACCENT_DEEP: egui::Color32 = egui::Color32::from_rgb(91, 33, 182);
pub const TEXT: egui::Color32 = egui::Color32::from_rgb(249, 247, 255);
pub const TEXT_DIM: egui::Color32 = egui::Color32::from_rgb(191, 184, 209);
pub const TEXT_FAINT: egui::Color32 = egui::Color32::from_rgb(151, 145, 172);
pub const DANGER: egui::Color32 = egui::Color32::from_rgb(244, 63, 94);
pub const WAVE_DIM: egui::Color32 = egui::Color32::from_rgb(123, 111, 155);
pub const HL_FILL: egui::Color32 = egui::Color32::from_rgba_premultiplied(38, 27, 60, 60);

pub fn lerp_color(a: egui::Color32, b: egui::Color32, t: f32) -> egui::Color32 {
    let t = t.clamp(0.0, 1.0);
    egui::Color32::from_rgb(
        (a.r() as f32 + (b.r() as f32 - a.r() as f32) * t) as u8,
        (a.g() as f32 + (b.g() as f32 - a.g() as f32) * t) as u8,
        (a.b() as f32 + (b.b() as f32 - a.b() as f32) * t) as u8,
    )
}

pub fn apply(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "Sans".into(),
        egui::FontData::from_static(include_bytes!("../assets/OpenSans-Regular.ttf")).into(),
    );
    fonts.font_data.insert(
        "Bold".into(),
        egui::FontData::from_static(include_bytes!("../assets/OpenSans-Bold.ttf")).into(),
    );
    let regular = fonts
        .families
        .entry(egui::FontFamily::Proportional)
        .or_default();
    regular.insert(0, "Sans".into());
    let mut heavy = regular.clone();
    heavy.insert(0, "Bold".into());
    fonts
        .families
        .insert(egui::FontFamily::Name("Bold".into()), heavy);
    ctx.set_fonts(fonts);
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
    v.window_corner_radius = 20.into();
    v.window_stroke = egui::Stroke::new(1.0, white(42));
    v.menu_corner_radius = 10.into();
    v.widgets.noninteractive.corner_radius = 8.into();
    v.widgets.inactive.corner_radius = 8.into();
    v.widgets.hovered.corner_radius = 8.into();
    v.widgets.active.corner_radius = 8.into();
    v.widgets.open.corner_radius = 8.into();

    style.spacing.window_margin = egui::Margin::same(16);
    style.spacing.button_padding = egui::vec2(10.0, 6.0);
    // Labels не выделяются мышью: иначе egui показывает текстовый курсор
    // над любым текстом (и кнопками на базе Label).
    style.interaction.selectable_labels = false;
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style
        .text_styles
        .insert(egui::TextStyle::Body, egui::FontId::proportional(14.5));
    style
        .text_styles
        .insert(egui::TextStyle::Button, egui::FontId::proportional(14.0));
    style
        .text_styles
        .insert(egui::TextStyle::Small, egui::FontId::proportional(12.0));
    style
        .text_styles
        .insert(egui::TextStyle::Heading, egui::FontId::proportional(20.0));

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
pub fn glow(
    p: &egui::Painter,
    center: egui::Pos2,
    radius: f32,
    color: egui::Color32,
    layers: usize,
) {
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

use egui::{pos2, Color32, Painter, Rect, Stroke, TextureHandle, Vec2};

pub fn bold(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name("Bold".into()))
}

pub fn white(alpha: u8) -> Color32 {
    Color32::from_white_alpha(alpha)
}

/// Матовая подложка строится из того же пейзажа один раз при запуске.
/// Панели преломляют её разными участками UV, поверх ложится блик.
pub struct Art {
    pub dusk: TextureHandle,
    pub frost: TextureHandle,
    pub covers: TextureHandle,
}
impl Art {
    pub fn new(ctx: &egui::Context) -> Self {
        let texture = |name: &str, image: &image::DynamicImage| {
            let rgba = image.to_rgba8();
            ctx.load_texture(
                name,
                egui::ColorImage::from_rgba_unmultiplied(
                    [rgba.width() as usize, rgba.height() as usize],
                    &rgba,
                ),
                egui::TextureOptions::LINEAR,
            )
        };
        let dusk = image::load_from_memory(include_bytes!("../assets/dusk.png")).expect("dusk.png");
        let covers =
            image::load_from_memory(include_bytes!("../assets/covers.png")).expect("covers.png");
        Self {
            frost: texture("blur", &dusk.thumbnail(144, 48).blur(6.0)),
            dusk: texture("dusk", &dusk.thumbnail(1920, 640)),
            covers: texture("covers", &covers.thumbnail(540, 540)),
        }
    }

    pub fn panel(&self, ui: &egui::Ui, rect: Rect, horizontal: bool) {
        let pointer = ui.ctx().pointer_hover_pos();
        let uv = if horizontal {
            Rect::from_min_max(pos2(0.38, 0.28), pos2(1.0, 0.78))
        } else {
            Rect::from_min_max(pos2(0.5, 0.1), pos2(0.83, 1.0))
        };
        let offset = pointer.map_or(Vec2::ZERO, |pos| {
            let v = pos - rect.center();
            Vec2::new(
                (v.x / rect.width()).clamp(-1., 1.),
                (v.y / rect.height()).clamp(-1., 1.),
            ) * 0.025
        });
        let uv = uv.shrink(0.026).translate(offset);
        egui::Image::from_texture(&self.frost)
            .uv(uv)
            .corner_radius(24)
            .paint_at(ui, rect);
        glass(
            ui.painter(),
            rect,
            24,
            Color32::from_rgba_unmultiplied(15, 14, 31, if horizontal { 185 } else { 209 }),
        );
        rim(ui.painter(), rect, 24.0, pointer);
    }

    pub fn tile(&self, ui: &egui::Ui, r: Rect, index: u64) {
        let n = index.wrapping_sub(1) % 9;
        let uv = Rect::from_min_size(
            pos2((n % 3) as f32 / 3.0, (n / 3) as f32 / 3.0),
            Vec2::splat(1.0 / 3.0),
        )
        .shrink(0.004);
        egui::Image::from_texture(&self.covers)
            .uv(uv)
            .corner_radius(8)
            .paint_at(ui, r);
    }
}

pub fn glass(p: &Painter, r: Rect, radius: u8, fill: Color32) {
    p.rect_filled(r, radius, fill);
    p.rect_stroke(
        r,
        radius,
        Stroke::new(1.0, white(38)),
        egui::StrokeKind::Inside,
    );
    let mut top = r;
    top.max.y = r.top() + r.height() * 0.43;
    p.with_clip_rect(top.intersect(p.clip_rect())).rect_stroke(
        r,
        radius,
        Stroke::new(1.0, white(35)),
        egui::StrokeKind::Inside,
    );
    let edge = (radius as f32).min(r.width() * 0.45);
    p.line_segment(
        [
            r.left_top() + Vec2::new(edge, 1.0),
            r.right_top() + Vec2::new(-edge, 1.0),
        ],
        Stroke::new(1.0, white(22)),
    );
}

/// Свет на закруглённом крае. Вершины вдоль прямых участков нужны
/// для плавного отражения курсора даже на очень широких панелях.
fn rim(p: &Painter, r: Rect, radius: f32, pointer: Option<egui::Pos2>) {
    let inside = r.shrink(radius);
    let corners = [
        inside.right_top(),
        inside.right_bottom(),
        inside.left_bottom(),
        inside.left_top(),
    ];
    let mut mesh = egui::Mesh::default();
    let mut section = |origin: egui::Pos2, normal: Vec2| {
        let outer = origin + normal * radius;
        let proximity = pointer.map_or(0.0, |pt| (-pt.distance_sq(outer) / 20000.0).exp());
        let light = (-normal.y * 0.65 - normal.x * 0.35).abs();
        for (inset, opacity) in [(0.8, 62.0), (2.0, 13.0), (7.5, 0.0)] {
            let intensity = opacity * (light * light + 1.35 * proximity);
            mesh.colored_vertex(outer - normal * inset, white(intensity as u8));
        }
    };
    for (i, &center) in corners.iter().enumerate() {
        let next = corners[(i + 1) % 4];
        let normal = |t: f32| Vec2::angled((i as f32 - 1.0 + t) * std::f32::consts::FRAC_PI_2);
        for j in 0..=14 {
            section(center, normal(j as f32 / 14.0));
        }
        let n = (next.distance(center) / 40.0).ceil() as usize;
        for j in 1..n {
            section(center.lerp(next, j as f32 / n as f32), normal(1.0));
        }
    }
    let count = mesh.vertices.len() as u32;
    for i in (0..count).step_by(3) {
        let j = (i + 3) % count;
        for k in 0..2 {
            mesh.add_triangle(i + k, j + k, i + k + 1);
            mesh.add_triangle(i + k + 1, j + k, j + k + 1);
        }
    }
    p.add(egui::Shape::mesh(mesh));
}
