//! Интерактивная форма волны.
//!
//! «Лучшая часть» задаётся только вручную:
//!   • Shift + перетаскивание — выделить часть прямо на волне;
//!   • перетаскивание ручек-маркеров — подстроить границы;
//!   • ПКМ по волне — меню (начало/конец здесь, убрать);
//!   • клик/перетаскивание — перемотка.

use crate::theme::*;
use eframe::egui::{self, Align2, CornerRadius, FontId, Pos2, Rect, Sense, Shape, Stroke, Vec2};

impl Default for WaveOut {
    fn default() -> Self {
        Self {
            seek: None,
            highlight: None,
            highlight_live: None,
            set_start: None,
            set_end: None,
            clear: false,
            rect: Rect::ZERO,
        }
    }
}

pub struct WaveOut {
    /// Запрошен seek (абсолютная позиция, сек).
    pub seek: Option<f32>,
    /// Зафиксированное изменение «лучшей части» (после отпускания).
    pub highlight: Option<(f32, f32)>,
    /// Изменение в процессе перетаскивания — для живого отображения.
    pub highlight_live: Option<(f32, f32)>,
    /// ПКМ-меню: задать начало части на позиции.
    pub set_start: Option<f32>,
    /// ПКМ-меню: задать конец части на позиции.
    pub set_end: Option<f32>,
    /// ПКМ-меню: убрать часть.
    pub clear: bool,
    /// Прямоугольник волны (для тестов).
    pub rect: Rect,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum DragMode {
    None,
    /// Перетаскивание границы части.
    HlStart,
    HlEnd,
    /// Shift+перетаскивание — выделение новой части.
    HlNew,
}

/// Состояние перетаскивания волны (живёт в App между кадрами).
pub struct WaveDrag {
    pub mode: DragMode,
    /// Начало выделения при Shift+перетаскивании (сек).
    pub anchor: Option<f32>,
}

impl WaveDrag {
    pub fn new() -> Self {
        Self {
            mode: DragMode::None,
            anchor: None,
        }
    }
}

impl Default for WaveDrag {
    fn default() -> Self {
        Self::new()
    }
}

#[allow(clippy::too_many_arguments)]
pub fn show(
    ui: &mut egui::Ui,
    peaks: &[f32],
    duration: f32,
    pos_abs: f32,
    highlight: Option<(f32, f32)>,
    width: f32,
    height: f32,
    drag: &mut WaveDrag,
    menu_pos: &mut Option<f32>,
) -> WaveOut {
    let mut out = WaveOut::default();
    let (rect, resp) = ui.allocate_exact_size(
        Vec2::new(width.max(10.0), height),
        Sense::click_and_drag(),
    );
    out.rect = rect;
    let p = ui.painter_at(rect);
    p.add(Shape::rect_filled(rect, CornerRadius::same(8), SURFACE));

    if duration <= 0.05 {
        return out;
    }
    let inner = rect.shrink2(Vec2::new(8.0, 6.0));
    let w = inner.width();
    let h = inner.height();
    let to_x = |t: f32| inner.left() + (t / duration).clamp(0.0, 1.0) * w;
    let to_t = |x: f32| ((x - inner.left()) / w).clamp(0.0, 1.0) * duration;

    // --- Бары волны ---
    let bar_w = 2.4;
    let gap = 1.6;
    let n = ((w / (bar_w + gap)) as usize).max(8);
    let cy = inner.center().y;
    for i in 0..n {
        let frac = (i as f32 + 0.5) / n as f32;
        let t = frac * duration;
        let x = inner.left() + frac * w - bar_w / 2.0;
        let v = if peaks.is_empty() {
            0.08 + 0.05 * ((i * 37) % 13) as f32 / 13.0
        } else {
            let idx = (frac * peaks.len() as f32) as usize;
            peaks[idx.min(peaks.len() - 1)]
        };
        let bh = (v * h * 0.94).max(1.5);
        let color = if t <= pos_abs {
            lerp_color(ACCENT, ACCENT_BRIGHT, frac)
        } else {
            WAVE_DIM
        };
        p.add(Shape::rect_filled(
            Rect::from_center_size(Pos2::new(x, cy), Vec2::new(bar_w, bh)),
            CornerRadius::same(1),
            color,
        ));
    }

    // --- Область «лучшей части» ---
    let mut hl = highlight;
    if let Some((s, e)) = hl {
        if e > s + 0.2 {
            let x0 = to_x(s);
            let x1 = to_x(e);
            p.add(Shape::rect_filled(
                Rect::from_min_max(Pos2::new(x0, inner.top()), Pos2::new(x1, inner.bottom())),
                CornerRadius::same(3),
                HL_FILL,
            ));
            let st = Stroke::new(1.5, ACCENT_BRIGHT);
            p.line_segment([Pos2::new(x0, inner.top()), Pos2::new(x0, inner.bottom())], st);
            p.line_segment([Pos2::new(x1, inner.top()), Pos2::new(x1, inner.bottom())], st);
            // «ручки» — маркеры, за которые можно тянуть
            for hx in [x0, x1] {
                p.add(Shape::rect_filled(
                    Rect::from_center_size(Pos2::new(hx, inner.top()), Vec2::new(7.0, 12.0)),
                    CornerRadius::same(3),
                    ACCENT_BRIGHT,
                ));
            }
            // ⚡ и время
            let bolt_r = Rect::from_min_size(Pos2::new(x0 + 6.0, inner.top() + 5.0), Vec2::splat(11.0));
            crate::icons::bolt(&p, bolt_r, ACCENT_BRIGHT);
            p.text(
                Pos2::new(x0 + 20.0, inner.top() + 4.0),
                Align2::LEFT_TOP,
                fmt_time(s),
                FontId::proportional(10.5),
                TEXT,
            );
            p.text(
                Pos2::new(x1 - 12.0, inner.top() + 4.0),
                Align2::RIGHT_TOP,
                fmt_time(e),
                FontId::proportional(10.5),
                TEXT,
            );
        } else {
            hl = None;
        }
    }

    // --- Курсор ---
    let cx = to_x(pos_abs);
    p.line_segment(
        [Pos2::new(cx, inner.top()), Pos2::new(cx, inner.bottom())],
        Stroke::new(1.6, TEXT),
    );
    p.add(Shape::circle_filled(Pos2::new(cx, cy), 3.0, TEXT));

    // --- Взаимодействие ---
    let near = |x: f32, target: f32| (x - target).abs() < 8.0;
    let pointer_x = resp.interact_pointer_pos().map(|pos| pos.x);
    let shift = ui.input(|i| i.modifiers.shift);
    if let Some(x) = pointer_x {
        let on_handle = hl.map(|(s, e)| near(x, to_x(s)) || near(x, to_x(e))).unwrap_or(false);
        if on_handle || shift {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        }
    }

    if resp.dragged() {
        let Some(x) = pointer_x else { return out };
        let t = to_t(x);
        if drag.mode == DragMode::None {
            if shift {
                drag.mode = DragMode::HlNew;
                // Якорь — точка НАЖАТИЯ кнопки (а не текущая позиция):
                // при быстром рывке курсор уже далеко от места нажатия.
                let origin = ui.input(|i| i.pointer.press_origin()).map(|p| to_t(p.x));
                drag.anchor = Some(origin.unwrap_or(t));
            } else {
                drag.mode = match hl {
                    Some((s, _)) if near(x, to_x(s)) => DragMode::HlStart,
                    Some((_, e)) if near(x, to_x(e)) => DragMode::HlEnd,
                    _ => {
                        // обычное перетаскивание = перемотка (seek на отпускании)
                        DragMode::None
                    }
                };
            }
        }
        match drag.mode {
            DragMode::HlStart => {
                if let Some((_, e)) = hl {
                    let s = t.clamp(0.0, (e - 2.0).max(0.0));
                    out.highlight_live = Some((s, e));
                }
            }
            DragMode::HlEnd => {
                if let Some((s, _)) = hl {
                    let e = t.clamp((s + 2.0).min(duration), duration);
                    out.highlight_live = Some((s, e));
                }
            }
            DragMode::HlNew => {
                let a = drag.anchor.unwrap_or(t);
                out.highlight_live = Some((a.min(t).max(0.0), a.max(t).min(duration)));
            }
            DragMode::None => {}
        }
    }

    if resp.drag_stopped() {
        match drag.mode {
            DragMode::HlStart | DragMode::HlEnd => {
                out.highlight = out.highlight_live.or(hl);
            }
            DragMode::HlNew => {
                // слишком короткое выделение (случайный Shift+клик) игнорируем
                if let Some((s, e)) = out.highlight_live {
                    if e - s >= 1.0 {
                        out.highlight = Some((s, e));
                    }
                }
            }
            DragMode::None => {
                let x = pointer_x
                    .or(resp.hover_pos().map(|pos| pos.x))
                    .unwrap_or(0.0);
                out.seek = Some(to_t(x));
            }
        }
        drag.mode = DragMode::None;
        drag.anchor = None;
    }

    if resp.clicked() && drag.mode == DragMode::None && !shift {
        if let Some(x) = resp.interact_pointer_pos().map(|pos| pos.x) {
            out.seek = Some(to_t(x));
        }
    }

    // --- ПКМ-меню ---
    if resp.secondary_clicked() {
        if let Some(x) = resp.interact_pointer_pos().map(|pos| pos.x) {
            *menu_pos = Some(to_t(x));
        }
    }
    let menu_t = *menu_pos;
    let mut act = (None::<f32>, None::<f32>, false);
    resp.context_menu(|ui| {
        let t = menu_t.unwrap_or(pos_abs);
        if ui
            .button(format!("⚡ Начало части здесь ({})", fmt_time(t)))
            .clicked()
        {
            act.0 = Some(t);
            ui.close();
        }
        if ui
            .button(format!("⚡ Конец части здесь ({})", fmt_time(t)))
            .clicked()
        {
            act.1 = Some(t);
            ui.close();
        }
        if hl.is_some() && ui.button("Убрать лучшую часть").clicked() {
            act.2 = true;
            ui.close();
        }
        ui.separator();
        ui.label(
            egui::RichText::new("Shift + перетащить по волне — выделить часть")
                .size(11.0)
                .color(TEXT_FAINT),
        );
    });
    if !resp.context_menu_opened() {
        *menu_pos = None;
    }
    out.set_start = act.0;
    out.set_end = act.1;
    out.clear = act.2;

    let _ = resp.on_hover_text(if hl.is_some() {
        "Клик — перемотка · ручки — границы части · ПКМ — меню"
    } else {
        "Клик — перемотка · Shift + перетащить — выделить лучшую часть · ПКМ — меню"
    });

    out
}
