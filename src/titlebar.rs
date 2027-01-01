use crate::{app::App, icons, theme::*};
use eframe::egui::{ResizeDirection as D, ViewportCommand as Cmd, *};

pub fn show(app: &mut App, ui: &mut Ui, screen: Rect) {
    let r = screen.with_max_y(screen.top() + 46.);
    let p = ui.painter_at(r);
    Image::from_texture(&app.art.frost)
        .tint(white(55))
        .paint_at(ui, r);
    p.hline(r.x_range(), r.bottom() - 0.5, Stroke::new(1., white(30)));
    let logo = Rect::from_center_size(r.left_center() + vec2(30., 0.), Vec2::splat(28.));
    glass(&p, logo, 10, ACCENT);
    icons::bolt(&p, logo, TEXT);
    p.text(
        r.left_center() + vec2(54., 0.),
        Align2::LEFT_CENTER,
        "PurplePlay",
        bold(17.),
        TEXT,
    );
    if let Some(t) = app.now_playing.and_then(|id| app.lib.track(id)) {
        let name = if t.artist.is_empty() {
            t.title.clone()
        } else {
            format!("{}  ·  {}", t.artist, t.title)
        };
        crate::ui::draw_truncated(
            &p,
            r.center(),
            Align2::CENTER_CENTER,
            &name,
            FontId::proportional(13.),
            TEXT_DIM,
            r.width() - 360.,
        );
    }
    let max = ui.input(|i| i.viewport().maximized.unwrap_or(false));
    let drag = ui.interact(
        r.shrink(5.).with_max_x(r.right() - 148.),
        Id::unique("caption"),
        Sense::click_and_drag(),
    );
    if drag.double_clicked() {
        ui.ctx().send_viewport_cmd(Cmd::Maximized(!max));
    } else if drag.drag_started_by(PointerButton::Primary) {
        ui.ctx().send_viewport_cmd(Cmd::StartDrag);
    }
    for (i, (name, tip, cmd)) in [
        ("minimize", "Свернуть", Cmd::Minimized(true)),
        (
            "maximize",
            if max {
                "Восстановить"
            } else {
                "Развернуть"
            },
            Cmd::Maximized(!max),
        ),
        ("close", "Закрыть", Cmd::Close),
    ]
    .into_iter()
    .enumerate()
    {
        let b = Rect::from_center_size(
            r.right_center() - vec2(119. - 44. * i as f32, 0.),
            vec2(39., 30.),
        );
        let resp = ui
            .interact(b, Id::unique(name), Sense::click())
            .on_hover_text(tip);
        app.probe(name, b);
        if resp.hovered() {
            glass(&p, b, 10, if i == 2 { DANGER } else { white(25) });
        }
        let icon = Rect::from_center_size(b.center(), Vec2::splat(12.));
        let st = Stroke::new(1.5, TEXT);
        match i {
            0 => {
                p.hline(icon.x_range(), icon.center().y, st);
            }
            1 => {
                if max {
                    p.rect_stroke(icon.translate(vec2(2., -2.)), 2, st, StrokeKind::Inside);
                    p.rect_filled(icon, 2, BG_2);
                }
                p.rect_stroke(icon, 2, st, StrokeKind::Inside);
            }
            _ => {
                p.line_segment([icon.left_top(), icon.right_bottom()], st);
                p.line_segment([icon.left_bottom(), icon.right_top()], st);
            }
        }
        if resp.clicked() {
            ui.ctx().send_viewport_cmd(cmd);
        }
    }
    if max {
        return;
    }
    let Some(pt) = ui.ctx().pointer_hover_pos() else {
        return;
    };
    if screen.shrink(5.).contains(pt) {
        return;
    }
    let (dir, cursor) = match (
        pt.x < screen.left() + 12.,
        pt.x > screen.right() - 12.,
        pt.y < screen.top() + 12.,
        pt.y > screen.bottom() - 12.,
    ) {
        (true, _, true, _) => (D::NorthWest, CursorIcon::ResizeNwSe),
        (_, true, _, true) => (D::SouthEast, CursorIcon::ResizeNwSe),
        (true, _, _, true) => (D::SouthWest, CursorIcon::ResizeNeSw),
        (_, true, true, _) => (D::NorthEast, CursorIcon::ResizeNeSw),
        (true, ..) => (D::West, CursorIcon::ResizeHorizontal),
        (_, true, ..) => (D::East, CursorIcon::ResizeHorizontal),
        (_, _, true, _) => (D::North, CursorIcon::ResizeVertical),
        _ => (D::South, CursorIcon::ResizeVertical),
    };
    ui.ctx().set_cursor_icon(cursor);
    if ui.input(|i| i.pointer.primary_pressed()) {
        ui.ctx().send_viewport_cmd(Cmd::BeginResize(dir));
    }
}
