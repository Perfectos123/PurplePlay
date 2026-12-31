//! Векторные иконки (рисуются Shape-примитивами, без шрифтов).

use eframe::egui::{Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, Vec2};

fn shrink(r: Rect, p: f32) -> Rect {
    Rect::from_min_max(r.min + Vec2::splat(p), r.max - Vec2::splat(p))
}

pub fn play(p: &Painter, r: Rect, c: Color32) {
    let r = shrink(r, r.width() * 0.16);
    let cx = r.center().x;
    let cy = r.center().y;
    let h = r.height();
    let w = h * 0.8;
    p.add(Shape::convex_polygon(
        vec![
            Pos2::new(cx - w * 0.42, cy - h * 0.48),
            Pos2::new(cx - w * 0.42, cy + h * 0.48),
            Pos2::new(cx + w * 0.58, cy),
        ],
        c,
        Stroke::NONE,
    ));
}

pub fn pause(p: &Painter, r: Rect, c: Color32) {
    let r = shrink(r, r.width() * 0.2);
    let bw = r.width() * 0.22;
    let gap = r.width() * 0.16;
    let x0 = r.center().x - (bw * 2.0 + gap) / 2.0;
    for i in 0..2 {
        let x = x0 + i as f32 * (bw + gap);
        p.add(Shape::rect_filled(
            Rect::from_min_max(Pos2::new(x, r.top()), Pos2::new(x + bw, r.bottom())),
            CornerRadius::same(2),
            c,
        ));
    }
}

pub fn skip(p: &Painter, r: Rect, c: Color32, forward: bool) {
    let r = shrink(r, r.width() * 0.2);
    let bar_w = r.width() * 0.14;
    let _tri_h = r.height();
    let tri_w = (r.width() - bar_w - r.width() * 0.1).max(1.0);
    let (tri, bar_x) = if forward {
        (Rect::from_min_max(r.left_top(), Pos2::new(r.left() + tri_w, r.bottom())), r.right() - bar_w)
    } else {
        (
            Rect::from_min_max(Pos2::new(r.right() - tri_w, r.top()), r.right_bottom()),
            r.left(),
        )
    };
    let (a, b, tip) = if forward {
        (
            Pos2::new(tri.left(), tri.top()),
            Pos2::new(tri.left(), tri.bottom()),
            Pos2::new(tri.right(), tri.center().y),
        )
    } else {
        (
            Pos2::new(tri.right(), tri.top()),
            Pos2::new(tri.right(), tri.bottom()),
            Pos2::new(tri.left(), tri.center().y),
        )
    };
    p.add(Shape::convex_polygon(vec![a, b, tip], c, Stroke::NONE));
    p.add(Shape::rect_filled(
        Rect::from_min_max(Pos2::new(bar_x, r.top() + r.height() * 0.1), Pos2::new(bar_x + bar_w, r.bottom() - r.height() * 0.1)),
        CornerRadius::same(1),
        c,
    ));
}

fn arrow_head(p: &Painter, from: Pos2, to: Pos2, c: Color32, size: f32) {
    let dir = (to - from).normalized();
    let perp = Vec2::new(-dir.y, dir.x);
    let a = to - dir * size + perp * size * 0.6;
    let b = to - dir * size - perp * size * 0.6;
    p.add(Shape::convex_polygon(vec![to, a, b], c, Stroke::NONE));
}

pub fn shuffle(p: &Painter, r: Rect, c: Color32) {
    let r = shrink(r, r.width() * 0.22);
    let m = r.height() * 0.28;
    let l1a = Pos2::new(r.left(), r.bottom() - m);
    let l1b = Pos2::new(r.right() - m * 0.6, r.top() + m);
    let l2a = Pos2::new(r.left(), r.top() + m);
    let l2b = Pos2::new(r.right() - m * 0.6, r.bottom() - m);
    let st = Stroke::new(1.8, c);
    p.line_segment([l1a, l1b], st);
    p.line_segment([l2a, l2b], st);
    arrow_head(p, l1b, Pos2::new(r.right(), r.top()), c, r.width() * 0.3);
    arrow_head(p, l2b, Pos2::new(r.right(), r.bottom()), c, r.width() * 0.3);
}

pub fn repeat(p: &Painter, r: Rect, c: Color32, one: bool) {
    // Классический значок повтора: скруглённый «прямоугольник»-цикл
    // со стрелками по направлению движения (верхняя — вправо у правого
    // края, нижняя — влево у левого края). Repeat-one — с цифрой «1».
    let rr = shrink(r, r.width() * 0.18);
    let st = Stroke::new(1.8, c);
    p.rect_stroke(
        rr,
        CornerRadius::same((rr.height() * 0.24) as u8),
        st,
        eframe::egui::StrokeKind::Middle,
    );
    // стрелка на верхней грани, у правого конца — вправо
    let ay = rr.top();
    let ax = rr.right() - rr.width() * 0.16;
    let ah = rr.height() * 0.30; // полу-высота треугольника
    let aw = rr.width() * 0.28; // длина
    p.add(Shape::convex_polygon(
        vec![
            Pos2::new(ax - aw * 0.45, ay - ah),
            Pos2::new(ax - aw * 0.45, ay + ah),
            Pos2::new(ax + aw * 0.55, ay),
        ],
        c,
        Stroke::NONE,
    ));
    // стрелка на нижней грани, у левого конца — влево
    let by = rr.bottom();
    let bx = rr.left() + rr.width() * 0.16;
    p.add(Shape::convex_polygon(
        vec![
            Pos2::new(bx + aw * 0.45, by - ah),
            Pos2::new(bx + aw * 0.45, by + ah),
            Pos2::new(bx - aw * 0.55, by),
        ],
        c,
        Stroke::NONE,
    ));
    if one {
        let ctr = rr.center();
        let font = eframe::egui::FontId::proportional(rr.height() * 0.66);
        p.text(ctr, eframe::egui::Align2::CENTER_CENTER, "1", font.clone(), c);
        p.text(
            Pos2::new(ctr.x + 0.5, ctr.y),
            eframe::egui::Align2::CENTER_CENTER,
            "1",
            font,
            c,
        );
    }
}

pub fn heart(p: &Painter, r: Rect, c: Color32, filled: bool) {
    // Обычное «эмодзи-сердце»: две округлые доли, неглубокий вырез сверху
    // и острый низ (контур взят по форме стандартного ❤, а не по
    // параметрической «фигурной» кривой). Иконка чуть меньше своей зоны,
    // чтобы не наезжать на подпись/соседние элементы.
    let side = r.width().min(r.height()) * 0.84;
    let scale = side / 20.0; // исходный контур: 20 × 18.35
    let left = r.center().x - 10.0 * scale;
    let top = r.center().y - 18.35 * scale * 0.5;
    let map = |x: f32, y: f32| Pos2::new(left + (x - 2.0) * scale, top + (y - 3.0) * scale);

    let mut pts: Vec<Pos2> = Vec::with_capacity(72);
    // Сначала нижняя точка: заливка веером из неё корректна, потому что
    // сердце звездообразно относительно острия.
    pts.push(map(12.0, 21.35));
    pts.push(map(10.55, 20.03));
    // (кубическая кривая: c1, c2, конец) — обход по часовой стрелке.
    let curves: [[(f32, f32); 3]; 6] = [
        [(5.4, 15.36), (2.0, 12.28), (2.0, 8.5)],
        [(2.0, 5.42), (4.42, 3.0), (7.5, 3.0)],
        [(9.24, 3.0), (10.91, 3.81), (12.0, 5.09)],
        [(13.09, 3.81), (14.76, 3.0), (16.5, 3.0)],
        [(19.58, 3.0), (22.0, 5.42), (22.0, 8.5)],
        [(22.0, 12.28), (18.6, 15.36), (13.45, 20.04)],
    ];
    let mut from = (10.55_f32, 20.03_f32);
    for [c1, c2, to] in curves {
        const N: usize = 10;
        for i in 1..=N {
            let t = i as f32 / N as f32;
            let u = 1.0 - t;
            let x = u * u * u * from.0
                + 3.0 * u * u * t * c1.0
                + 3.0 * u * t * t * c2.0
                + t * t * t * to.0;
            let y = u * u * u * from.1
                + 3.0 * u * u * t * c1.1
                + 3.0 * u * t * t * c2.1
                + t * t * t * to.1;
            pts.push(map(x, y));
        }
        from = to;
    }
    if filled {
        p.add(Shape::convex_polygon(pts, c, Stroke::NONE));
    } else {
        p.add(Shape::Path(
            eframe::egui::epaint::PathShape::closed_line(pts, Stroke::new(1.7, c)),
        ));
    }
}

pub fn bolt(p: &Painter, r: Rect, c: Color32) {
    let r = shrink(r, r.width() * 0.14);
    // Молния — вогнутый многоугольник. egui заливает `convex_polygon`
    // веером из первой вершины, поэтому порядок важен: из точки (0.5, 0.42)
    // весь контур виден (сердцевина звезды), и веер не выходит за фигуру.
    // Прежний порядок (старт с (0.62, 0.0)) заливал лишний треугольник —
    // молния выглядела «перекрытой»/раздутой.
    let pts: Vec<Pos2> = [
        (0.5, 0.42),
        (0.78, 0.0),
        (0.62, 0.0),
        (0.18, 0.56),
        (0.47, 0.56),
        (0.34, 1.0),
        (0.82, 0.42),
    ]
    .iter()
    .map(|&(x, y)| Pos2::new(r.left() + x * r.width(), r.top() + y * r.height()))
    .collect();
    p.add(Shape::convex_polygon(pts, c, Stroke::NONE));
}

fn arc(p: &Painter, center: Pos2, radius: f32, a0: f32, a1: f32, st: Stroke) {
    let n = 9;
    let pts: Vec<Pos2> = (0..=n)
        .map(|i| {
            let a = a0 + (a1 - a0) * i as f32 / n as f32;
            Pos2::new(center.x + radius * a.cos(), center.y + radius * a.sin())
        })
        .collect();
    p.add(Shape::Path(eframe::egui::epaint::PathShape::line(pts, st)));
}

pub fn volume(p: &Painter, r: Rect, c: Color32, level: u8) {
    let r = shrink(r, r.width() * 0.2);
    // динамик
    let m = r.height() * 0.18;
    let body = vec![
        Pos2::new(r.left(), r.center().y - m),
        Pos2::new(r.left() + r.width() * 0.2, r.center().y - m),
        Pos2::new(r.left() + r.width() * 0.42, r.top() + m),
        Pos2::new(r.left() + r.width() * 0.42, r.bottom() - m),
        Pos2::new(r.left() + r.width() * 0.2, r.center().y + m),
        Pos2::new(r.left(), r.center().y + m),
    ];
    p.add(Shape::convex_polygon(body, c, Stroke::NONE));
    let x0 = r.left() + r.width() * 0.5;
    let st = Stroke::new(1.6, c);
    if level >= 1 {
        arc(p, Pos2::new(x0, r.center().y), r.height() * 0.28, -0.7, 0.7, st);
    }
    if level >= 2 {
        arc(p, Pos2::new(x0, r.center().y), r.height() * 0.52, -0.65, 0.65, st);
    }
    if level == 0 {
        // крестик
        let cx = r.right();
        let cy = r.center().y;
        let d = r.height() * 0.2;
        p.line_segment([Pos2::new(cx - d, cy - d), Pos2::new(cx + d, cy + d)], st);
        p.line_segment([Pos2::new(cx - d, cy + d), Pos2::new(cx + d, cy - d)], st);
    }
}

pub fn plus(p: &Painter, r: Rect, c: Color32) {
    let r = shrink(r, r.width() * 0.28);
    let w = r.width().max(2.0) * 0.5;
    let st = Stroke::new(2.0, c);
    p.line_segment([Pos2::new(r.center().x - w, r.center().y), Pos2::new(r.center().x + w, r.center().y)], st);
    p.line_segment([Pos2::new(r.center().x, r.center().y - w), Pos2::new(r.center().x, r.center().y + w)], st);
}

pub fn search(p: &Painter, r: Rect, c: Color32) {
    let r = shrink(r, r.width() * 0.2);
    let cx = r.left() + r.width() * 0.38;
    let cy = r.top() + r.height() * 0.38;
    p.circle_stroke(Pos2::new(cx, cy), r.width() * 0.32, Stroke::new(1.8, c));
    p.line_segment(
        [Pos2::new(cx + r.width() * 0.24, cy + r.width() * 0.24), r.right_bottom()],
        Stroke::new(1.8, c),
    );
}

pub fn dots(p: &Painter, r: Rect, c: Color32) {
    let cx = r.center().x;
    let cy = r.center().y;
    let d = r.width() * 0.18;
    for dx in [-d, 0.0, d] {
        p.add(Shape::circle_filled(Pos2::new(cx + dx, cy), r.width() * 0.09, c));
    }
}

pub fn list(p: &Painter, r: Rect, c: Color32) {
    let r = shrink(r, r.width() * 0.2);
    let st = Stroke::new(1.8, c);
    let n = 3;
    for i in 0..n {
        let y = r.top() + r.height() * (i as f32 + 0.5) / n as f32;
        p.line_segment(
            [Pos2::new(r.left(), y), Pos2::new(r.left() + r.width() * 0.72, y)],
            st,
        );
        p.add(Shape::circle_filled(
            Pos2::new(r.right(), y),
            r.height() * 0.075,
            c,
        ));
    }
}

pub fn music_note(p: &Painter, r: Rect, c: Color32) {
    let r = shrink(r, r.width() * 0.16);
    let rad = r.width() * 0.22;
    let nc = Pos2::new(r.left() + rad, r.bottom() - rad);
    let top = Pos2::new(r.left() + rad * 2.0, r.top() + r.height() * 0.08);
    p.add(Shape::circle_filled(nc, rad, c));
    p.line_segment([Pos2::new(nc.x + rad * 0.6, nc.y - rad * 0.4), top], Stroke::new(1.9, c));
    p.line_segment(
        [top, Pos2::new(r.right(), top.y + r.height() * 0.14)],
        Stroke::new(1.9, c),
    );
}

#[allow(dead_code)]
pub fn trash(p: &Painter, r: Rect, c: Color32) {
    let r = shrink(r, r.width() * 0.22);
    let st = Stroke::new(1.7, c);
    p.line_segment(
        [
            Pos2::new(r.left() + r.width() * 0.3, r.top()),
            Pos2::new(r.right() - r.width() * 0.3, r.top()),
        ],
        st,
    );
    p.line_segment([Pos2::new(r.center().x - r.width() * 0.18, r.top()), Pos2::new(r.center().x + r.width() * 0.18, r.top())], st);
    let body = Rect::from_min_max(
        Pos2::new(r.left() + r.width() * 0.12, r.top() + r.height() * 0.16),
        Pos2::new(r.right() - r.width() * 0.12, r.bottom()),
    );
    p.rect_stroke(body, 2, st, eframe::egui::StrokeKind::Middle);
    for i in 1..3 {
        let x = body.left() + body.width() * (i as f32 / 3.0);
        p.line_segment([Pos2::new(x, body.top() + 2.0), Pos2::new(x, body.bottom() - 2.0)], st);
    }
}

#[allow(dead_code)]
pub fn close(p: &Painter, r: Rect, c: Color32) {
    let r = shrink(r, r.width() * 0.28);
    let st = Stroke::new(1.9, c);
    p.line_segment([r.left_top(), r.right_bottom()], st);
    p.line_segment([r.left_bottom(), r.right_top()], st);
}

pub fn cloud(p: &Painter, r: Rect, c: Color32) {
    let r = shrink(r, r.width() * 0.18);
    let cy = r.center().y + r.height() * 0.06;
    p.add(Shape::circle_filled(Pos2::new(r.left() + r.width() * 0.24, cy), r.height() * 0.22, c));
    p.add(Shape::circle_filled(Pos2::new(r.left() + r.width() * 0.48, r.top() + r.height() * 0.3), r.height() * 0.3, c));
    p.add(Shape::circle_filled(Pos2::new(r.left() + r.width() * 0.74, cy), r.height() * 0.24, c));
    p.add(Shape::rect_filled(
        Rect::from_min_max(
            Pos2::new(r.left() + r.width() * 0.2, cy - r.height() * 0.02),
            Pos2::new(r.left() + r.width() * 0.8, cy + r.height() * 0.22),
        ),
        2,
        c,
    ));
}

pub fn folder(p: &Painter, r: Rect, c: Color32) {
    let r = shrink(r, r.width() * 0.18);
    let st = Stroke::new(1.8, c);
    let pts = vec![
        Pos2::new(r.left(), r.top() + r.height() * 0.1),
        Pos2::new(r.left() + r.width() * 0.06, r.top()),
        Pos2::new(r.left() + r.width() * 0.36, r.top()),
        Pos2::new(r.left() + r.width() * 0.48, r.top() + r.height() * 0.16),
        Pos2::new(r.right(), r.top() + r.height() * 0.16),
        Pos2::new(r.right(), r.bottom()),
        Pos2::new(r.left(), r.bottom()),
    ];
    p.add(Shape::Path(eframe::egui::epaint::PathShape::line(pts, st)));
}

/// Анимированные «эквалайзерные» полоски (для играющего трека).
pub fn eq_bars(p: &Painter, r: Rect, c: Color32, t: f64) {
    let n = 4;
    let bw = r.width() / (n as f32 * 1.6);
    let gap = bw * 0.6;
    for i in 0..n {
        let ph = (t * 2.4 + i as f64 * 0.9).sin().abs() as f32;
        let h = (0.25 + 0.75 * ph) * r.height();
        let x = r.left() + i as f32 * (bw + gap);
        let rect = Rect::from_min_max(
            Pos2::new(x, r.center().y - h / 2.0),
            Pos2::new(x + bw, r.center().y + h / 2.0),
        );
        p.add(Shape::rect_filled(rect, CornerRadius::same(1), c));
    }
}

/// Квадратная заглушка обложки с нотой.
#[allow(dead_code)]
pub fn artwork_placeholder(p: &Painter, r: Rect) {
    crate::theme::v_gradient(p, r, crate::theme::ACCENT_DEEP, crate::theme::BG_2);
    let inner = Rect::from_center_size(r.center(), Vec2::splat(r.width() * 0.5));
    music_note(p, inner, crate::theme::ACCENT_BRIGHT);
}
