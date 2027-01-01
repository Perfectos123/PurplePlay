//! Экраны и виджеты: сайдбар, списки треков, диалог SoundCloud, очередь, тосты.

use crate::app::{App, ScResults, View};
use crate::icons;
use crate::library::FAVORITES_ID;
use crate::loader::{next_token, Job};
use crate::scclient::ScTrack;
use crate::theme::*;
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Shape, Stroke, Vec2,
};

// ---------- Общие помощники ----------

pub fn icon_button(
    ui: &mut egui::Ui,
    size: f32,
    active: bool,
    tooltip: &str,
    draw: impl FnOnce(&egui::Painter, Rect, Color32),
) -> egui::Response {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
    let mut resp = ui.interact(
        rect.expand(4.0),
        ui.next_auto_id().with("hit"),
        Sense::click(),
    );
    let hovered = resp.hovered();
    if hovered || active {
        let fill = if active {
            Color32::from_rgba_unmultiplied(139, 92, 246, 36)
        } else {
            SURFACE_2
        };
        ui.painter().add(Shape::rect_filled(
            rect.expand(7.0),
            CornerRadius::same(9),
            fill,
        ));
    }
    let color = if active {
        ACCENT_BRIGHT
    } else if hovered {
        TEXT
    } else {
        TEXT_DIM
    };
    draw(ui.painter(), rect, color);
    resp = resp.on_hover_text(tooltip);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Акцентная «пилюля»-кнопка с опциональной иконкой ▶.
pub fn accent_button(ui: &mut egui::Ui, label: &str, with_play: bool) -> egui::Response {
    let font = FontId::proportional(13.0);
    let text_w = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), Color32::WHITE)
        .size()
        .x;
    let icon_w = if with_play { 14.0 } else { 0.0 };
    let w = text_w + icon_w + 26.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 30.0), egui::Sense::click());
    let p = ui.painter_at(rect);
    let bg = if resp.hovered() {
        ACCENT
    } else {
        lerp_color(ACCENT_DEEP, ACCENT, 0.35)
    };
    p.add(Shape::rect_filled(rect, CornerRadius::same(15), bg));
    if with_play {
        icons::play(
            &p,
            Rect::from_min_size(
                rect.left_top() + Vec2::new(12.0, 8.0),
                Vec2::new(12.0, 14.0),
            ),
            Color32::WHITE,
        );
    }
    p.text(
        Pos2::new(rect.left() + 12.0 + icon_w, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font,
        Color32::WHITE,
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn time_label_text(ui: &mut egui::Ui, text: &str) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(48.0, 42.0), Sense::hover());
    let p = ui.painter_at(rect);
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        FontId::proportional(12.0),
        TEXT_DIM,
    );
}

/// Текст с обрезкой по ширине (добавляет «…»).
pub fn draw_truncated(
    p: &egui::Painter,
    pos: Pos2,
    anchor: Align2,
    text: &str,
    font: FontId,
    color: Color32,
    max_w: f32,
) {
    let width = |s: String| -> f32 { p.layout_no_wrap(s, font.clone(), color).size().x };
    if width(text.to_owned()) <= max_w {
        p.text(pos, anchor, text, font, color);
        return;
    }
    let full: Vec<char> = text.chars().collect();
    let mut n = full.len();
    let mut lo = 0;
    while lo < n {
        let mid = (lo + n).div_ceil(2);
        if width(full[..mid].iter().collect::<String>() + "…") <= max_w {
            lo = mid;
        } else {
            n = mid - 1;
        }
    }
    let mut s: String = full[..n].iter().collect();
    s.push('…');
    p.text(pos, anchor, s, font, color);
}

pub fn workspace(app: &mut App, ui: &mut egui::Ui, hovered: bool) {
    let screen = ui.max_rect();
    let p = ui.painter();
    p.rect_filled(screen, 0, BG);
    egui::Image::from_texture(&app.art.frost)
        .tint(white(40))
        .paint_at(ui, screen);
    crate::titlebar::show(app, ui, screen);
    let bounds = screen.shrink(16.0).with_min_y(screen.top() + 60.0);
    let mut bar = bounds;
    bar.min.y = bar.bottom() - 122.0;
    let mut nav = bounds;
    nav.max.y = bar.top() - 16.0;
    nav.max.x = nav.left() + (screen.width() * 0.20).clamp(210.0, 265.0);
    let main = Rect::from_min_max(
        Pos2::new(nav.right() + 22.0, nav.top()),
        Pos2::new(bounds.right() - 4.0, nav.bottom()),
    );
    app.art.panel(ui, nav, false);
    app.art.panel(ui, bar, true);
    let mut child = |name: &str, r: Rect| {
        let mut u = ui.new_child(egui::UiBuilder::new().id_salt(name).max_rect(r));
        u.set_clip_rect(r);
        u
    };
    sidebar(app, &mut child("nav", nav.shrink(13.0)));
    content(app, &mut child("main", main));
    crate::playerbar::show(app, &mut child("bar", bar.shrink2(Vec2::new(21.0, 9.0))));
    if hovered {
        dnd_overlay(ui);
    }
}

pub fn cover(app: &mut App, ui: &egui::Ui, id: u64, r: Rect) {
    if let Some(texture) = app.artwork_tex(ui.ctx(), id) {
        egui::Image::from_texture(&texture)
            .corner_radius(8)
            .paint_at(ui, r);
    } else {
        app.art.tile(ui, r, id);
    }
    ui.painter()
        .rect_stroke(r, 8, Stroke::new(1.0, white(24)), egui::StrokeKind::Inside);
}

fn navigate(app: &mut App, view: View) {
    app.view = view;
    app.search.clear();
    app.rename_pl = None;
}

fn new_playlist(app: &mut App, track: Option<u64>) {
    let n = app
        .lib
        .playlists
        .iter()
        .filter(|p| p.id != FAVORITES_ID)
        .count()
        + 1;
    let name = format!("Плейлист {n}");
    let id = app.lib.add_playlist(name.clone());
    if let Some(t) = track {
        app.lib.playlist_mut(id).unwrap().track_ids.push(t);
    }
    navigate(app, View::Playlist(id));
    app.rename_pl = Some(id);
    app.rename_buf = name;
}

fn subsection(ui: &mut egui::Ui, label: &str) -> Rect {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 30.0), Sense::hover());
    ui.painter().text(
        r.left_center() + Vec2::new(13.0, 0.0),
        Align2::LEFT_CENTER,
        label,
        bold(10.5),
        TEXT_FAINT,
    );
    r
}

fn sidebar(app: &mut App, ui: &mut egui::Ui) {
    let compact = ui.available_height() < 500.0;
    ui.spacing_mut().item_spacing.y = if compact { 2.0 } else { 4.0 };
    subsection(ui, "МЕДИАТЕКА");
    let fav = app
        .lib
        .playlist(FAVORITES_ID)
        .map_or(0, |p| p.track_ids.len());
    let r = nav_item(
        ui,
        app.view == View::Library,
        "Библиотека",
        Some(app.lib.tracks.len()),
        icons::music_note,
    );
    app.probe("nav_library", r.rect);
    if r.clicked() {
        navigate(app, View::Library)
    }
    let r = nav_item(
        ui,
        app.view == View::Favorites,
        "Избранное",
        Some(fav),
        |p, r, c| icons::heart(p, r, c, false),
    );
    app.probe("nav_fav", r.rect);
    if r.clicked() {
        navigate(app, View::Favorites)
    }
    ui.add_space(if compact { 2.0 } else { 11.0 });
    ui.separator();
    if !compact {
        ui.add_space(5.0);
    }
    let head = subsection(ui, "ПЛЕЙЛИСТЫ");
    let plus = Rect::from_center_size(
        head.right_center() - Vec2::new(18.0, 0.0),
        Vec2::splat(28.0),
    );
    let add = ui
        .interact(plus, ui.scope_id().with("new"), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text("Новый плейлист");
    app.probe("nav_new_pl", plus);
    glass(
        ui.painter(),
        plus,
        14,
        white(if add.hovered() { 38 } else { 14 }),
    );
    icons::plus(ui.painter(), plus.shrink(6.0), TEXT);
    if add.clicked() {
        new_playlist(app, None)
    }
    let lists: Vec<_> = app
        .lib
        .playlists
        .iter()
        .filter(|p| p.id != FAVORITES_ID)
        .map(|p| {
            (
                p.id,
                p.name.clone(),
                p.track_ids.len(),
                p.track_ids.first().copied(),
            )
        })
        .collect();
    let height = (ui.available_height() - 89.0).max(44.0);
    egui::ScrollArea::vertical()
        .min_scrolled_height(44.0)
        .max_height(height)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if lists.is_empty() {
                let r = nav_item(ui, false, "Новый плейлист", None, icons::plus);
                if r.clicked() {
                    new_playlist(app, None)
                }
            }
            for (id, name, n, first) in lists {
                let r = nav_item(
                    ui,
                    app.view == View::Playlist(id),
                    &name,
                    Some(n),
                    |_, _, _| {},
                );
                if !ui.is_rect_visible(r.rect) {
                    continue;
                }
                let thumb = Rect::from_center_size(
                    r.rect.left_center() + Vec2::new(25.0, 0.0),
                    Vec2::splat(31.0),
                );
                if let Some(t) = first {
                    cover(app, ui, t, thumb)
                } else {
                    app.art.tile(ui, thumb, id)
                }
                app.probe(&format!("nav_pl_{id}"), r.rect);
                if r.clicked() {
                    navigate(app, View::Playlist(id));
                }
                r.context_menu(|ui| {
                    playlist_menu(app, ui, id, &name);
                });
            }
        });
    ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
        let r = nav_item(ui, app.import.open, "Импорт", None, icons::plus);
        app.probe("import_open", r.rect);
        if r.clicked() {
            app.import.open = true;
        }
        ui.separator();
    });
}

fn playlist_menu(app: &mut App, ui: &mut egui::Ui, id: u64, name: &str) {
    if ui.button("Переименовать").clicked() {
        navigate(app, View::Playlist(id));
        app.rename_pl = Some(id);
        app.rename_buf = name.into();
        ui.close();
    }
    if ui
        .button(egui::RichText::new("Удалить плейлист").color(DANGER))
        .clicked()
    {
        app.lib.remove_playlist(id);
        if app.view == View::Playlist(id) {
            navigate(app, View::Library)
        }
        ui.close();
    }
}

fn nav_item(
    ui: &mut egui::Ui,
    selected: bool,
    label: &str,
    count: Option<usize>,
    icon: impl FnOnce(&egui::Painter, Rect, Color32),
) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 44.0), Sense::click());
    let p = ui.painter_at(r);
    let c = if selected || resp.hovered() {
        TEXT
    } else {
        TEXT_DIM
    };
    if selected {
        glass(
            &p,
            r,
            14,
            Color32::from_rgba_unmultiplied(157, 111, 255, 70),
        );
    } else if resp.hovered() {
        p.rect_filled(r, 14, white(15));
    }
    icon(
        &p,
        Rect::from_center_size(r.left_center() + Vec2::new(25.0, 0.0), Vec2::splat(21.0)),
        if selected { ACCENT_BRIGHT } else { c },
    );
    draw_truncated(
        &p,
        r.left_center() + Vec2::new(51.0, 0.0),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(14.0),
        c,
        r.width() - if count.is_some() { 86.0 } else { 55.0 },
    );
    if let Some(n) = count {
        p.text(
            r.right_center() - Vec2::new(13.0, 0.0),
            Align2::RIGHT_CENTER,
            n.to_string(),
            FontId::proportional(12.0),
            if selected { TEXT } else { TEXT_FAINT },
        );
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn action(
    ui: &mut egui::Ui,
    key: &str,
    r: Rect,
    label: &str,
    primary: bool,
    icon: impl FnOnce(&egui::Painter, Rect, Color32),
) -> egui::Response {
    let resp = ui
        .interact(r, ui.scope_id().with(key), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let p = ui.painter();
    let hover = resp.hovered();
    let fill = if primary {
        if hover {
            Color32::WHITE
        } else {
            Color32::from_rgb(224, 205, 255)
        }
    } else {
        white(if hover { 58 } else { 27 })
    };
    let fg = if primary { BG_2 } else { TEXT };
    glass(p, r, 22, fill);
    let icon_pos = if label.is_empty() {
        r.center()
    } else {
        r.left_center() + Vec2::new(24.0, 0.0)
    };
    icon(p, Rect::from_center_size(icon_pos, Vec2::splat(20.0)), fg);
    p.text(
        r.left_center() + Vec2::new(41.0, 0.0),
        Align2::LEFT_CENTER,
        label,
        bold(13.5),
        fg,
    );
    resp
}

fn count_label(n: usize) -> String {
    let noun = match (n % 100, n % 10) {
        (11..=14, _) => "треков",
        (_, 1) => "трек",
        (_, 2..=4) => "трека",
        _ => "треков",
    };
    format!("{n} {noun}")
}

fn banner(app: &mut App, ui: &mut egui::Ui, ids: &[u64]) {
    let h = (ui.available_height() * 0.31).clamp(170.0, 246.0);
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::hover());
    let uv_h = (3.0 * h / r.width()).min(1.0);
    egui::Image::from_texture(&app.art.dusk)
        .uv(Rect::from_center_size(
            Pos2::new(0.5, 0.54_f32.min(1.0 - uv_h * 0.5)),
            Vec2::new(1.0, uv_h),
        ))
        .corner_radius(23)
        .paint_at(ui, r);
    let p = ui.painter_at(r);
    p.rect_stroke(r, 23, Stroke::new(1.0, white(46)), egui::StrokeKind::Inside);
    let (label, title) = match app.view {
        View::Library => ("МЕДИАТЕКА", "Моя музыка".to_string()),
        View::Favorites => ("КОЛЛЕКЦИЯ", "Избранное".into()),
        View::Playlist(id) => (
            "ПЛЕЙЛИСТ",
            app.lib
                .playlist(id)
                .map(|p| p.name.clone())
                .unwrap_or_default(),
        ),
    };
    let x = r.left() + 30.0;
    let y = r.top() + h * 0.17;
    p.text(
        Pos2::new(x, y),
        Align2::LEFT_CENTER,
        label,
        bold(11.0),
        ACCENT_BRIGHT,
    );
    let title_pos = Pos2::new(x - 1.0, r.top() + h * 0.37);
    let editing = matches!(app.view,View::Playlist(id) if app.rename_pl==Some(id));
    if editing {
        let width = (r.width() * 0.46).min(360.0);
        let field = Rect::from_min_size(title_pos - Vec2::new(0.0, 17.0), Vec2::new(width, 34.0));
        ui.place(
            field,
            egui::TextEdit::singleline(&mut app.rename_buf)
                .font(bold(20.0))
                .desired_width(width),
        );
        let confirm = ui.place(
            field
                .translate(Vec2::new(width + 10.0, 0.0))
                .with_max_x(field.right() + 66.0),
            egui::Button::new("OK"),
        );
        if ui
            .place(
                field
                    .translate(Vec2::new(width + 72., 0.))
                    .with_max_x(field.right() + 160.),
                egui::Button::new("Отмена"),
            )
            .clicked()
        {
            app.rename_pl = None;
        } else if confirm.clicked() {
            if let Some(pl) = app.rename_pl.and_then(|id| app.lib.playlist_mut(id)) {
                if !app.rename_buf.trim().is_empty() {
                    pl.name = app.rename_buf.trim().into();
                    app.lib.mark_dirty();
                }
            }
            app.rename_pl = None;
        }
    } else {
        draw_truncated(
            &p,
            title_pos,
            Align2::LEFT_CENTER,
            &title,
            bold((h * 0.21).min(46.0)),
            TEXT,
            r.width() * 0.64,
        );
    }
    let blank = app.lib.tracks.is_empty();
    let duration: f32 = if app.view == View::Library && app.search.is_empty() {
        app.lib.tracks.iter().map(|t| t.duration).sum()
    } else {
        ids.iter()
            .filter_map(|&id| app.lib.track(id))
            .map(|t| t.duration)
            .sum()
    };
    let meta = if blank {
        "Выберите «Импорт» или перетащите музыку в окно".into()
    } else if duration > 0.0 {
        format!("{}   •   {}", count_label(ids.len()), fmt_time(duration))
    } else {
        count_label(ids.len())
    };
    p.text(
        Pos2::new(x, r.top() + h * 0.56),
        Align2::LEFT_CENTER,
        meta,
        FontId::proportional(14.0),
        TEXT_DIM,
    );
    let btn = |left, w| {
        Rect::from_min_size(
            Pos2::new(x + left, r.bottom() - h * 0.11 - 40.0),
            Vec2::new(w, 40.0),
        )
    };
    if ids.is_empty() && !app.search.is_empty() {
        if action(
            ui,
            "reset",
            btn(0.0, 175.0),
            "Сбросить поиск",
            true,
            icons::close,
        )
        .clicked()
        {
            app.search.clear();
        }
    } else if !ids.is_empty() {
        let r = action(ui, "all", btn(0.0, 143.0), "Играть всё", true, icons::play);
        app.probe("play_all", r.rect);
        if r.clicked() {
            app.play_from(ids.to_vec(), 0);
        }
        let r = action(ui, "mix", btn(154.0, 40.0), "", false, icons::shuffle)
            .on_hover_text("Слушать вперемешку");
        if r.clicked() {
            if !app.lib.settings.shuffle {
                app.toggle_shuffle();
            }
            app.play_from(ids.to_vec(), crate::app::random_index(ids.len()));
        }
    }
    if let View::Playlist(id) = app.view {
        let more = action(
            ui,
            "more",
            btn(
                if ids.is_empty() && app.search.is_empty() {
                    0.0
                } else {
                    205.0
                },
                40.0,
            ),
            "",
            false,
            icons::dots,
        )
        .on_hover_text("Изменить плейлист");
        app.probe("rename_btn", more.rect);
        egui::Popup::menu(&more).show(|ui| playlist_menu(app, ui, id, &title));
    }
}

fn content(app: &mut App, ui: &mut egui::Ui) {
    let mut ids = app.view_track_ids();
    banner(app, ui, &ids);
    if app.lib.tracks.is_empty() {
        empty_state(ui);
        return;
    }
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 56.0), Sense::hover());
    let p = ui.painter_at(r);
    p.text(
        r.left_center() + Vec2::new(6.0, 0.0),
        Align2::LEFT_CENTER,
        "Треки",
        bold(21.0),
        TEXT,
    );
    let search = Rect::from_min_size(
        r.right_center() - Vec2::new(284.0, 18.0),
        Vec2::new(284.0, 36.0),
    );
    glass(&p, search, 18, white(14));
    icons::search(
        &p,
        Rect::from_center_size(
            search.left_center() + Vec2::new(20.0, 0.0),
            Vec2::splat(17.0),
        ),
        TEXT_DIM,
    );
    let edit = ui.place(
        search.shrink2(Vec2::new(36.0, 4.0)),
        egui::TextEdit::singleline(&mut app.search)
            .frame(egui::Frame::NONE)
            .hint_text("Поиск по трекам")
            .desired_width(210.0),
    );
    app.probe("search", edit.rect);
    if edit.changed() {
        ids = app.view_track_ids();
    }
    if !app.search.is_empty() {
        let clear = Rect::from_center_size(
            search.right_center() - Vec2::new(20.0, 0.0),
            Vec2::splat(24.0),
        );
        icons::close(&p, clear.shrink(5.0), TEXT);
        app.probe("search_clear", clear);
        if ui
            .interact(clear, ui.scope_id().with("clear"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        {
            app.search.clear();
            ids = app.view_track_ids();
        }
    }
    if ids.is_empty() {
        ui.add_space(26.0);
        ui.vertical_centered(|ui| {
            let text = match app.view {
                _ if !app.search.is_empty() => "Ничего не найдено. Попробуйте другой запрос.",
                View::Favorites => "Чтобы добавить трек в избранное, нажмите на сердце.",
                _ => "Откройте меню трека в библиотеке и выберите «Добавить в плейлист».",
            };
            ui.label(egui::RichText::new(text).color(TEXT_DIM));
        });
        return;
    }
    ui.spacing_mut().item_spacing.y = 2.0;
    let (head, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 26.0), Sense::hover());
    let p = ui.painter_at(head);
    for (x, label) in [
        (23.0, "#"),
        (96.0, "Название"),
        (head.width() * 0.49, "Исполнитель"),
        (head.width() - 161.0, "Время"),
    ] {
        p.text(
            head.left_center() + Vec2::new(x, -3.0),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(12.0),
            TEXT_FAINT,
        );
    }
    p.line_segment(
        [head.left_bottom(), head.right_bottom()],
        Stroke::new(1.0, white(22)),
    );
    ui.add_space(3.0);
    egui::ScrollArea::vertical()
        .id_salt((format!("{:?}", app.view), &app.search))
        .auto_shrink([false, false])
        .show_rows(ui, 54.0, ids.len(), |ui, range| {
            for i in range {
                track_row(app, ui, ids[i], i, &ids);
            }
        });
}

fn track_row(app: &mut App, ui: &mut egui::Ui, id: u64, idx: usize, view_ids: &[u64]) {
    let Some(t) = app.lib.track(id) else { return };
    let external = t.external_link().cloned();
    let (title, artist, duration, hl, rep_n) = (
        t.title.clone(),
        t.artist.clone(),
        t.duration,
        t.highlight,
        t.repeat_count(),
    );
    let is_playing = app.now_playing == Some(id);
    let (rect, mut resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 54.0), Sense::click());
    let p = ui.painter_at(rect);
    if is_playing {
        glass(
            &p,
            rect,
            14,
            Color32::from_rgba_unmultiplied(158, 105, 254, 58),
        );
    } else if resp.hovered() {
        p.rect_filled(rect, 14, white(13));
    }
    let slot = Rect::from_center_size(rect.left_center() + Vec2::new(26.0, 0.0), Vec2::splat(19.0));
    let is_paused = app.engine.as_ref().is_none_or(|e| e.paused());
    if external.is_some() {
        icons::cloud(&p, slot, ACCENT_BRIGHT);
    } else if is_playing && !is_paused {
        icons::eq_bars(&p, slot, ACCENT_BRIGHT, ui.input(|i| i.time));
    } else if resp.hovered() || is_playing {
        icons::play(&p, slot, if is_playing { ACCENT_BRIGHT } else { TEXT });
    } else {
        p.text(
            slot.center(),
            Align2::CENTER_CENTER,
            (idx + 1).to_string(),
            FontId::proportional(13.0),
            TEXT_FAINT,
        );
    }
    cover(
        app,
        ui,
        id,
        Rect::from_center_size(rect.left_center() + Vec2::new(64.0, 0.0), Vec2::splat(40.0)),
    );
    let artist_x = rect.width() * 0.49;
    draw_truncated(
        &p,
        rect.left_center() + Vec2::new(96.0, 0.0),
        Align2::LEFT_CENTER,
        &title,
        bold(14.0),
        if is_playing { ACCENT_BRIGHT } else { TEXT },
        artist_x - 120.0,
    );
    let sub = app
        .loading
        .get(&id)
        .map(|l| format!("{}…", l.stage))
        .unwrap_or_else(|| {
            if let Some(link) = &external {
                if artist.is_empty() {
                    link.service().name().into()
                } else {
                    format!("{} · {}", artist, link.service().name())
                }
            } else if artist.is_empty() {
                "Неизвестный исполнитель".to_string()
            } else {
                artist
            }
        });
    draw_truncated(
        &p,
        rect.left_center() + Vec2::new(artist_x, 0.0),
        Align2::LEFT_CENTER,
        &sub,
        FontId::proportional(14.0),
        TEXT_DIM,
        rect.width() - artist_x - 242.0,
    );
    if let Some((a, b)) = hl {
        let bolt = Rect::from_center_size(
            rect.right_center() - Vec2::new(228.0, 0.0),
            Vec2::splat(19.0),
        );
        icons::bolt(&p, bolt, ACCENT_BRIGHT);
        let toggle = ui
            .interact(bolt, ui.scope_id().with(("hl", id)), Sense::click())
            .on_hover_text(format!("Фрагмент {}–{}", fmt_time(a), fmt_time(b)));
        if is_playing {
            app.probe("card_hl", bolt);
        }
        if toggle.clicked() {
            if !is_playing {
                app.play_from(view_ids.to_vec(), idx);
                if !app.lib.settings.play_hl_only {
                    app.toggle_hl_playback();
                }
            } else {
                app.toggle_hl_playback();
            }
        }
    }
    p.text(
        rect.right_center() - Vec2::new(142.0, 0.0),
        Align2::CENTER_CENTER,
        if duration > 0.0 {
            fmt_time(duration)
        } else {
            "—".into()
        },
        FontId::proportional(13.0),
        TEXT_DIM,
    );
    if external.is_none() {
        let rep_r = Rect::from_center_size(
            rect.right_center() - Vec2::new(196.0, 0.0),
            Vec2::new(30.0, 23.0),
        );
        let rep = ui
            .interact(rep_r, ui.scope_id().with(("rep", id)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if idx < 6 {
            app.probe(&format!("row{}_rep", idx + 1), rep_r);
        }
        if rep_n > 1 {
            p.add(Shape::rect_filled(
                rep_r,
                CornerRadius::same(11),
                ACCENT_DEEP,
            ));
            p.rect_stroke(
                rep_r,
                CornerRadius::same(11),
                Stroke::new(1.0, ACCENT),
                egui::StrokeKind::Middle,
            );
            p.text(
                rep_r.center(),
                Align2::CENTER_CENTER,
                format!("×{rep_n}"),
                FontId::proportional(10.5),
                ACCENT_BRIGHT,
            );
        } else if rep.hovered() {
            p.rect_stroke(
                rep_r,
                CornerRadius::same(11),
                Stroke::new(1.0, TEXT_DIM),
                egui::StrokeKind::Middle,
            );
            p.text(
                rep_r.center(),
                Align2::CENTER_CENTER,
                "×1",
                FontId::proportional(10.5),
                TEXT_DIM,
            );
        } else if resp.hovered() {
            icons::repeat(&p, rep_r.shrink(5.0), TEXT_FAINT, false);
        }
        if rep.clicked() {
            app.cycle_track_repeat(id);
        }
        let _ = rep.on_hover_text("Сколько раз трек играет подряд (клик: 1→2→3→5→10)");
    }
    // ♥ — interact() по точному прямоугольнику (без лишних виджетов)
    let fav = app.lib.is_favorite(id);
    let heart_r = Rect::from_min_size(
        Pos2::new(rect.right() - 90.0, rect.center().y - 12.0),
        Vec2::splat(24.0),
    );
    let heart = ui
        .interact(heart_r, ui.scope_id().with(("heart", id)), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    if idx < 6 {
        app.probe(&format!("row{}_heart", idx + 1), heart_r);
    }
    icons::heart(
        &p,
        heart_r.shrink(2.0),
        if fav {
            ACCENT
        } else if heart.hovered() {
            TEXT_DIM
        } else {
            TEXT_FAINT
        },
        fav,
    );
    if heart.clicked() {
        app.lib.toggle_favorite(id);
    }
    let _ = heart.on_hover_text(if fav {
        "Убрать из избранного"
    } else {
        "В избранное"
    });

    // ⋯ меню
    let menu_r = Rect::from_min_size(
        Pos2::new(rect.right() - 43.0, rect.center().y - 13.0),
        Vec2::splat(26.0),
    );
    let menu = ui
        .interact(menu_r, ui.scope_id().with(("menu", id)), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    if idx < 6 {
        app.probe(&format!("row{}_menu", idx + 1), menu_r);
    }
    icons::dots(
        &p,
        menu_r.shrink(3.0),
        if menu.hovered() { TEXT } else { TEXT_FAINT },
    );
    egui::Popup::menu(&menu).show(|ui| {
        row_menu(app, ui, id, view_ids, idx);
    });

    // Клик по строке = играть (как в привычных плеерах); сердце и меню
    // перехватывают клик на своих прямоугольниках.
    if resp.clicked() {
        app.sel = Some(id);
        if let Some(link) = &external {
            ui.ctx().open_url(egui::OpenUrl::new_tab(link.url()));
        } else {
            app.play_from(view_ids.to_vec(), idx);
        }
    }
    if idx < 6 {
        app.probe(&format!("row{}", idx + 1), rect);
    }
    if let Some(link) = external {
        resp = resp.on_hover_text(format!("Открыть в {}", link.service().name()));
    } else if is_playing && !is_paused {
        resp = resp.on_hover_text("Играет — клик, чтобы начать заново");
    }
    resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    resp.context_menu(|ui| {
        row_menu(app, ui, id, view_ids, idx);
    });
}

fn row_menu(app: &mut App, ui: &mut egui::Ui, id: u64, view_ids: &[u64], idx: usize) {
    ui.set_max_width(320.0);
    let external = app
        .lib
        .track(id)
        .is_some_and(|t| t.external_link().is_some());
    if let Some(crate::library::TrackSource::Service { link, .. }) =
        app.lib.track(id).map(|t| &t.source)
    {
        if ui
            .button(format!("Открыть в {}", link.service().name()))
            .clicked()
        {
            ui.ctx().open_url(egui::OpenUrl::new_tab(link.url()));
            ui.close();
            return;
        }
        if ui
            .button(if external {
                "Привязать аудиофайл"
            } else {
                "Заменить аудиофайл"
            })
            .clicked()
        {
            app.workers.send(Job::Attach(id));
            ui.close();
            return;
        }
    }
    if !external && ui.button("Играть").clicked() {
        app.play_from(view_ids.to_vec(), idx);
        ui.close();
        return;
    }
    if !external
        && ui
            .button(format!(
                "Повторы подряд   ×{}",
                app.lib.track(id).map_or(1, |t| t.repeat_count())
            ))
            .clicked()
    {
        app.cycle_track_repeat(id);
    }
    let fav = app.lib.is_favorite(id);
    if ui
        .button(if fav {
            "Убрать из избранного"
        } else {
            "В избранное"
        })
        .clicked()
    {
        app.lib.toggle_favorite(id);
        ui.close();
        return;
    }
    // Локальная громкость только для этого трека
    if !external {
        let cur = app.lib.track(id).and_then(|t| t.volume);
        // Слайдер в процентах: 0–500%, по умолчанию 100%.
        let mut v = cur.unwrap_or(1.0) * 100.0;
        ui.menu_button(
            format!(
                "Громкость трека{}",
                cur.map(|x| format!(": {}%", (x * 100.0).round() as i32))
                    .unwrap_or_default()
            ),
            |ui| {
                if ui
                    .add(
                        egui::Slider::new(&mut v, 0.0..=500.0)
                            .text("%")
                            .fixed_decimals(0)
                            .show_value(true),
                    )
                    .changed()
                {
                    app.set_track_volume(id, Some(v / 100.0));
                }
                if cur.is_some() && ui.button("Сбросить (обычная)").clicked() {
                    app.set_track_volume(id, None);
                    ui.close();
                }
            },
        );
    }
    ui.menu_button("Добавить в плейлист", |ui| {
        let pls: Vec<(u64, String)> = app
            .lib
            .playlists
            .iter()
            .filter(|p| p.id != FAVORITES_ID)
            .map(|p| (p.id, p.name.clone()))
            .collect();
        for (pid, name) in pls {
            if ui.button(name).clicked() {
                if let Some(p) = app.lib.playlist_mut(pid) {
                    if !p.track_ids.contains(&id) {
                        p.track_ids.push(id);
                        app.lib.mark_dirty();
                    }
                }
                ui.close();
            }
        }
        if ui.button("＋  Новый плейлист").clicked() {
            new_playlist(app, Some(id));
            ui.close();
        }
    });
    if let View::Playlist(pid) = app.view {
        if pid != FAVORITES_ID && ui.button("Удалить из плейлиста").clicked() {
            if let Some(p) = app.lib.playlist_mut(pid) {
                p.track_ids.retain(|&i| i != id);
            }
            app.lib.mark_dirty();
            ui.close();
            return;
        }
    }
    ui.separator();
    if let Some(t) = app.lib.track(id) {
        match t.highlight {
            Some((a, b)) if b > a => {
                ui.label(
                    egui::RichText::new(format!("⚡ Часть: {}–{}", fmt_time(a), fmt_time(b)))
                        .color(TEXT_DIM),
                );
                if ui.button("Убрать лучшую часть").clicked() {
                    if let Some(t) = app.lib.track_mut(id) {
                        t.highlight = None;
                        app.refresh_range();
                    }
                    app.lib.mark_dirty();
                    ui.close();
                    return;
                }
            }
            _ => {
                ui.label(
                    egui::RichText::new(
                        "⚡ Часть задаётся на волне плеера: Перетащить правой кнопкой",
                    )
                    .color(TEXT_FAINT)
                    .size(11.5),
                );
            }
        }
    }
    if ui
        .button(egui::RichText::new("Убрать из библиотеки").color(DANGER))
        .clicked()
    {
        app.remove_track(id);
        ui.close();
    }
}

fn empty_state(ui: &mut egui::Ui) {
    let mut r = ui.available_rect_before_wrap();
    r.min.y += 15.0;
    glass(ui.painter(), r, 22, white(7));
    let c = r.center() - Vec2::new(0.0, 35.0);
    glow(ui.painter(), c, 65.0, ACCENT, 12);
    glass(
        ui.painter(),
        Rect::from_center_size(c, Vec2::splat(68.0)),
        34,
        white(15),
    );
    icons::folder(
        ui.painter(),
        Rect::from_center_size(c, Vec2::splat(33.0)),
        ACCENT_BRIGHT,
    );
    ui.painter().text(
        c + Vec2::new(0.0, 65.0),
        Align2::CENTER_CENTER,
        "Перетащите музыку сюда",
        bold(19.0),
        TEXT,
    );
    ui.painter().text(
        c + Vec2::new(0.0, 96.0),
        Align2::CENTER_CENTER,
        "Аудиофайлы или папки с треками",
        FontId::proportional(14.0),
        TEXT_DIM,
    );
}

fn dnd_overlay(ui: &mut egui::Ui) {
    let rect = ui.max_rect();
    let p = ui.painter_at(rect);
    p.add(Shape::rect_filled(
        rect,
        egui::CornerRadius::ZERO,
        Color32::from_rgba_unmultiplied(139, 92, 246, 30),
    ));
    p.rect_stroke(
        rect.shrink(6.0),
        14,
        Stroke::new(2.0, ACCENT),
        egui::StrokeKind::Middle,
    );
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        "Отпустите файлы, чтобы добавить их в библиотеку",
        FontId::proportional(18.0),
        TEXT,
    );
}

pub fn import_window(app: &mut App, ctx: &egui::Context) {
    use crate::import::Service;
    if !app.import.open {
        return;
    }
    let mut d = std::mem::take(&mut app.import);
    let modal = egui::Modal::new(egui::Id::unique("import_dialog")).frame(
        egui::Frame::popup(&ctx.global_style())
            .inner_margin(22)
            .corner_radius(18),
    );
    let response = modal.show(ctx, |ui| {
        ui.set_width(390.);
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(d.service.map_or("Импорт", Service::name)).font(bold(22.)),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if icon_button(ui, 22., false, "Закрыть", icons::close).clicked() {
                    d.open = false;
                }
            });
        });
        ui.add_space(12.);
        import_content(app, ui, &mut d);
    });
    if d.open && !response.should_close() {
        app.import = d;
    }
}

fn import_content(app: &mut App, ui: &mut egui::Ui, d: &mut crate::import::Dialog) {
    use crate::import::{Dialog, Link, Service};
    if let Some(service) = d.service {
        ui.label("Ссылка на трек");
        let hint = match service {
            Service::Spotify => "https://open.spotify.com/track/…",
            Service::Yandex => "https://music.yandex.ru/album/…/track/…",
        };
        let edit = ui.add(
            egui::TextEdit::singleline(&mut d.input)
                .desired_width(f32::INFINITY)
                .hint_text(hint),
        );
        if edit.changed() {
            d.pending = None;
            d.meta = Default::default();
            d.message.clear();
        }
        let parsed = Link::parse(service, &d.input);
        if !d.input.is_empty() && parsed.is_none() {
            ui.colored_label(TEXT_DIM, "Нужна прямая ссылка на один трек.");
        }
        ui.add_space(6.);
        if d.pending.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Получаем данные трека…");
            });
        } else if let Some(link) = parsed.as_ref() {
            if ui.button("Получить данные").clicked()
                || (edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
            {
                let token = next_token();
                d.pending = Some(token);
                d.message.clear();
                app.workers.send(Job::Metadata(token, link.clone()));
            }
        }
        if !d.message.is_empty() {
            ui.colored_label(TEXT_DIM, &d.message);
        }
        ui.add_space(8.);
        ui.add_enabled_ui(d.pending.is_none(), |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut d.meta.title)
                    .hint_text("Название трека")
                    .desired_width(f32::INFINITY),
            );
            ui.add(
                egui::TextEdit::singleline(&mut d.meta.artist)
                    .hint_text("Исполнитель (необязательно)")
                    .desired_width(f32::INFINITY),
            );
        });
        ui.add_space(8.);
        ui.colored_label(
            TEXT_DIM,
            concat!(
                "Трек откроется в сервисе. Чтобы слушать в PurplePlay, ",
                "выберите «Привязать аудиофайл» в меню трека."
            ),
        );
        ui.add_space(12.);
        ui.horizontal(|ui| {
            if ui.button("Назад").clicked() {
                *d = Dialog {
                    open: true,
                    ..Default::default()
                };
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let ready =
                    parsed.is_some() && d.pending.is_none() && !d.meta.title.trim().is_empty();
                let add = ui.add_enabled(
                    ready,
                    egui::Button::new("Добавить")
                        .fill(ACCENT_DEEP)
                        .min_size(Vec2::new(118., 34.)),
                );
                app.probe("add_link", add.rect);
                if add.clicked() {
                    if let Some(link) = parsed {
                        let target = app.import_target();
                        let id = link.save(&mut app.lib, std::mem::take(&mut d.meta), target);
                        app.sel = Some(id);
                        app.search.clear();
                        app.toast("Трек сохранён в библиотеке", false);
                        d.open = false;
                    }
                }
            });
        });
    } else {
        ui.colored_label(TEXT_DIM, "Выберите источник музыки");
        ui.add_space(8.);
        if nav_item(ui, false, "Аудиофайлы", None, icons::music_note).clicked() {
            app.workers.send(Job::PickFiles(app.import_target()));
            d.open = false;
        }
        if nav_item(ui, false, "Папка с музыкой", None, icons::folder).clicked() {
            app.workers.send(Job::PickFolder(app.import_target()));
            d.open = false;
        }
        ui.separator();
        if nav_item(ui, false, "SoundCloud", None, icons::cloud).clicked() {
            app.sc_win.open = true;
            d.open = false;
        }
        for service in [Service::Yandex, Service::Spotify] {
            let color = match service {
                Service::Yandex => Color32::from_rgb(255, 199, 50),
                Service::Spotify => Color32::from_rgb(38, 208, 104),
            };
            let choice = nav_item(ui, false, service.name(), None, |p, r, _| {
                icons::music_note(p, r, color)
            });
            app.probe(service.name(), choice.rect);
            if choice.clicked() {
                d.service = Some(service);
            }
        }
    }
}

// ---------- Окно SoundCloud ----------

pub fn sc_window(app: &mut App, ctx: &egui::Context) {
    if !app.sc_win.open {
        return;
    }
    let mut open = true;
    let mut action: Option<u64> = None;
    egui::Window::new("Добавить из SoundCloud")
        .open(&mut open)
        .default_width(620.0)
        .collapsible(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, -30.0))
        .show(ctx, |ui| {
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                // ширина поля = всё место минус кнопка «Найти» (~78) и отступ
                let edit = egui::TextEdit::singleline(&mut app.sc_win.input)
                    .hint_text("Ссылка на трек/плейлист SoundCloud или поисковый запрос…")
                    .desired_width((ui.available_width() - 86.0).max(80.0));
                ui.add(edit);
                if accent_button(ui, "Найти", false).clicked() {
                    action = Some(0);
                }
            });
            if let Some(b) = app.sc_win.busy.clone() {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.add(egui::Spinner::new().color(ACCENT));
                    ui.label(
                        egui::RichText::new(format!("{b}…"))
                            .color(TEXT_DIM)
                            .size(13.0),
                    );
                });
            }
            if let Some(e) = app.sc_win.error.clone() {
                ui.add_space(4.0);
                ui.label(egui::RichText::new(e).color(DANGER).size(13.0));
                ui.label(
                    egui::RichText::new(
                        "Проверьте подключение к интернету. SoundCloud должен быть доступен.",
                    )
                    .color(TEXT_FAINT)
                    .size(12.0),
                );
            }

            let results = std::mem::take(&mut app.sc_win.results);
            match &results {
                Some(ScResults::Search(items)) => {
                    let n = items.len();
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new(format!("Найдено: {n}"))
                            .size(12.0)
                            .color(TEXT_FAINT),
                    );
                    egui::ScrollArea::vertical()
                        .max_height(380.0)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            for t in items {
                                sc_row(app, ui, t);
                            }
                        });
                }
                Some(ScResults::Track(t)) => {
                    ui.add_space(6.0);
                    sc_row(app, ui, t);
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new("Трек найден — нажмите «Добавить»")
                            .size(12.5)
                            .color(TEXT_DIM),
                    );
                }
                Some(ScResults::Playlist(pl)) => {
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        let title = pl.title.clone().unwrap_or_default();
                        let n = pl.tracks.len();
                        ui.label(
                            egui::RichText::new(format!("Плейлист «{title}» — {n} треков"))
                                .size(16.0)
                                .strong()
                                .color(TEXT),
                        );
                        if accent_button(ui, "Импортировать всё", false).clicked() {
                            app.import_sc_playlist(pl);
                            app.sc_win.open = false;
                        }
                    });
                    egui::ScrollArea::vertical()
                        .max_height(340.0)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            for t in &pl.tracks {
                                if t.id != 0 {
                                    sc_row(app, ui, t);
                                }
                            }
                        });
                }
                None => {}
            }
            app.sc_win.results = results;
        });
    if !open {
        app.sc_win.open = false;
    }
    if action == Some(0) {
        let q = app.sc_win.input.trim().to_string();
        if !q.is_empty() {
            let token = next_token();
            app.sc_win.token = token;
            app.sc_win.busy = Some(
                if q.contains("soundcloud.com") {
                    "получаем данные"
                } else {
                    "поиск"
                }
                .to_string(),
            );
            app.sc_win.error = None;
            app.sc_win.results = None;
            if q.contains("soundcloud.com") {
                app.workers.send(Job::Resolve { token, url: q });
            } else {
                app.workers.send(Job::Search { token, q });
            }
        }
    }
}

fn sc_row(app: &mut App, ui: &mut egui::Ui, t: &ScTrack) {
    let h = 50.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::click());
    let p = ui.painter_at(rect);
    if resp.hovered() {
        p.add(Shape::rect_filled(rect, CornerRadius::same(9), SURFACE_2));
    }
    // обложка
    let art_r = Rect::from_min_size(rect.left_top() + Vec2::new(6.0, 7.0), Vec2::splat(36.0));
    let ctx = ui.ctx().clone();
    let tex = t.artwork_url.as_deref().and_then(|u| app.url_tex(&ctx, u));
    match tex {
        Some(tex) => {
            egui::Image::from_texture(&tex)
                .corner_radius(8)
                .paint_at(ui, art_r);
        }
        None => {
            p.add(Shape::rect_filled(art_r, CornerRadius::same(8), SURFACE_3));
            icons::music_note(&p, art_r.shrink(10.0), TEXT_DIM);
        }
    }
    draw_truncated(
        &p,
        Pos2::new(art_r.right() + 10.0, rect.top() + 8.0),
        Align2::LEFT_TOP,
        if t.named() {
            t.title.as_deref().unwrap_or_default()
        } else {
            "Название недоступно"
        },
        FontId::proportional(13.5),
        TEXT,
        rect.width() - 200.0,
    );
    draw_truncated(
        &p,
        Pos2::new(art_r.right() + 10.0, rect.top() + 27.0),
        Align2::LEFT_TOP,
        &t.artist(),
        FontId::proportional(11.5),
        TEXT_DIM,
        rect.width() - 200.0,
    );
    p.text(
        Pos2::new(rect.right() - 130.0, rect.center().y),
        Align2::RIGHT_CENTER,
        if t.duration_secs() > 0.0 {
            fmt_time(t.duration_secs())
        } else {
            "—".into()
        },
        FontId::proportional(12.0),
        TEXT_DIM,
    );
    if !t.importable() {
        p.text(
            Pos2::new(rect.right() - 64.0, rect.center().y),
            Align2::CENTER_CENTER,
            "Нет данных",
            FontId::proportional(12.0),
            TEXT_DIM,
        );
        return;
    }
    let already = app
        .lib
        .sc_track(t.id)
        .is_some_and(|track| match app.import_target() {
            None => true,
            Some(pid) => app
                .lib
                .playlist(pid)
                .is_some_and(|p| p.track_ids.contains(&track.id)),
        });
    let btn_r = Rect::from_min_size(
        Pos2::new(rect.right() - 118.0, rect.top() + (h - 28.0) / 2.0),
        Vec2::new(108.0, 28.0),
    );
    let btn = ui
        .interact(btn_r, ui.scope_id().with(("sc_add", t.id)), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    if already {
        p.add(Shape::rect_filled(btn_r, CornerRadius::same(14), SURFACE_2));
        p.text(
            btn_r.center(),
            Align2::CENTER_CENTER,
            "Добавлено",
            FontId::proportional(11.5),
            TEXT_FAINT,
        );
    } else {
        let hov = btn.hovered();
        p.add(Shape::rect_filled(
            btn_r,
            CornerRadius::same(14),
            if hov {
                ACCENT
            } else {
                Color32::from_rgba_unmultiplied(139, 92, 246, 40)
            },
        ));
        icons::plus(
            &p,
            Rect::from_min_size(btn_r.left_top() + Vec2::new(10.0, 9.0), Vec2::splat(10.0)),
            Color32::WHITE,
        );
        p.text(
            Pos2::new(btn_r.left() + 28.0, btn_r.center().y),
            Align2::LEFT_CENTER,
            "Добавить",
            FontId::proportional(12.0),
            Color32::WHITE,
        );
        if btn.clicked() {
            let id = app.add_sc_track(t);
            if id != 0 {
                if let Some(pid) = app.import_target() {
                    if pid == FAVORITES_ID {
                        app.lib.favorites_mut();
                    }
                    if let Some(p) = app.lib.playlist_mut(pid) {
                        if !p.track_ids.contains(&id) {
                            p.track_ids.push(id);
                            app.lib.mark_dirty();
                        }
                    }
                }
                app.search.clear();
                app.toast(format!("Добавлено: {}", t.title()), false);
            } else {
                app.toast("У трека нет доступной ссылки", true);
            }
        }
    }
}

// ---------- Тосты ----------

pub fn toasts(app: &App, ctx: &egui::Context) {
    if app.toasts.is_empty() {
        return;
    }
    #[expect(deprecated)]
    let _ = egui::Area::new(egui::Id::new("toasts"))
        .anchor(Align2::RIGHT_TOP, Vec2::new(-16.0, 16.0))
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            ui.set_width(360.0);
            for t in &app.toasts {
                // Переносим текст на несколько строк — ошибки должны читаться целиком.
                // Слишком длинные сообщения урезаем до разумного размера.
                let text: String = if t.text.chars().count() > 240 {
                    let cut: String = t.text.chars().take(232).collect();
                    format!("{cut}…")
                } else {
                    t.text.clone()
                };
                let font = FontId::proportional(12.5);
                let galley = ui.painter().layout(text, font, TEXT, 322.0);
                let height = (galley.size().y + 20.0).max(38.0);
                let (rect, _) = ui.allocate_exact_size(Vec2::new(360.0, height), Sense::hover());
                let p = ui.painter_at(rect);
                let accent = if t.danger { DANGER } else { ACCENT };
                p.add(Shape::rect_filled(rect, CornerRadius::same(10), SURFACE_3));
                p.add(Shape::rect_filled(
                    Rect::from_min_size(rect.left_top(), Vec2::new(4.0, rect.height())),
                    CornerRadius::same(2),
                    accent,
                ));
                p.galley(
                    Pos2::new(rect.left() + 16.0, rect.top() + 10.0),
                    galley,
                    TEXT,
                );
            }
        });
}

#[cfg(test)]
mod tests {
    #[test]
    fn russian_count_labels() {
        for (n, title) in [
            (0, "0 треков"),
            (11, "11 треков"),
            (21, "21 трек"),
            (24, "24 трека"),
            (113, "113 треков"),
        ] {
            assert_eq!(super::count_label(n), title);
        }
    }
}

#[cfg(target_os = "linux")]
#[test]
fn smoke_import_dialog() {
    // Запускаем с отдельной библиотекой и без системного трея.
    if std::env::var_os("PURPLEPLAY_IMPORT_TEST").is_none() {
        let home =
            std::env::temp_dir().join(format!("purpleplay-import-ui-{}", std::process::id()));
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "ui::smoke_import_dialog"])
            .env("PURPLEPLAY_IMPORT_TEST", "1")
            .env("PURPLEPLAY_UI_TEST", &home)
            .env_remove("PURPLEPLAY_DEMO")
            .env("XDG_DATA_HOME", &home)
            .status()
            .unwrap();
        assert!(status.success());
        return;
    }
    use egui::{Context, Event, RawInput};
    let ctx = Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    let tick = |app: &mut App, events: Vec<Event>| {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(920., 620.))),
            events,
            ..Default::default()
        };
        app.probes.clear();
        ctx.run_ui(input, |ui| {
            workspace(app, ui, false);
            import_window(app, &ctx);
        })
        .textures_delta
        .clear();
    };
    let click = |app: &mut App, key: &str| {
        for _ in 0..3 {
            tick(app, vec![]);
        }
        let pos = app
            .probes
            .iter()
            .find(|(k, _)| k == key)
            .unwrap_or_else(|| panic!("{key} {:?}", app.probes))
            .1
            .center();
        assert!(pos.y < 620. && pos.y > 0.);
        tick(app, vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            tick(
                app,
                vec![Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                }],
            );
        }
    };
    for (name, url) in [
        (
            "Spotify",
            "https://open.spotify.com/track/0123456789ABCDEFGHIJKL",
        ),
        ("Яндекс Музыка", "https://music.yandex.ru/album/2/track/42"),
    ] {
        click(&mut app, "import_open");
        assert!(app.import.open);
        click(&mut app, name);
        assert_eq!(app.import.service.unwrap().name(), name);
        app.import.input = url.into();
        app.import.meta.title = "Test".into();
        click(&mut app, "add_link");
        assert!(!app.import.open);
    }
    assert_eq!(app.lib.tracks.len(), 2);
}
