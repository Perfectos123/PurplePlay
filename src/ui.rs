//! Экраны и виджеты: сайдбар, списки треков, диалог SoundCloud, очередь, тосты.

use crate::app::{App, ScResults, View};
use crate::icons;
use crate::library::FAVORITES_ID;
use crate::loader::{next_token, Job};
use crate::scclient::ScTrack;
use crate::theme::*;
use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Shape, Stroke, Vec2};

// ---------- Общие помощники ----------

pub fn icon_button(
    ui: &mut egui::Ui,
    size: f32,
    active: bool,
    tooltip: &str,
    draw: impl FnOnce(&egui::Painter, Rect, Color32),
) -> egui::Response {
    let (rect, mut resp) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::click());
    let hovered = resp.hovered();
    if hovered || active {
        let fill = if active {
            Color32::from_rgba_premultiplied(139, 92, 246, 36)
        } else {
            SURFACE_2
        };
        ui.painter()
            .add(Shape::rect_filled(rect.expand(7.0), CornerRadius::same(9), fill));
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
            Rect::from_min_size(rect.left_top() + Vec2::new(12.0, 8.0), Vec2::new(12.0, 14.0)),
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
    let (rect, _) = ui.allocate_exact_size(Vec2::new(48.0, 16.0), Sense::hover());
    let p = ui.painter_at(rect);
    p.text(
        Pos2::new(rect.right(), rect.center().y),
        Align2::RIGHT_CENTER,
        text,
        FontId::monospace(11.0),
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
    let width = |s: String| -> f32 {
        p.layout_no_wrap(s, font.clone(), color).size().x
    };
    if width(text.to_owned()) <= max_w {
        p.text(pos, anchor, text, font, color);
        return;
    }
    let full: Vec<char> = text.chars().collect();
    let mut n = ((full.len() as f32) * (max_w / width(text.to_owned())).max(0.05)) as usize;
    if n > full.len() {
        n = full.len();
    }
    while n > 1 && width(full[..n].iter().collect::<String>() + "…") > max_w {
        n -= 1;
    }
    let mut s: String = full[..n].iter().collect();
    s.push('…');
    p.text(pos, anchor, s, font, color);
}

// ---------- Сайдбар ----------

pub fn sidebar(app: &mut App, ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::hover());
        let p = ui.painter_at(r);
        glow(&p, r.center(), 16.0, ACCENT, 2);
        icons::bolt(&p, r, ACCENT_BRIGHT);
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new("PurplePlay")
                .size(17.0)
                .color(ACCENT_BRIGHT)
                .strong(),
        );
    });
    ui.add_space(16.0);

    let lib_count = app.lib.tracks.len();
    let fav_count = app
        .lib
        .playlist(FAVORITES_ID)
        .map(|p| p.track_ids.len())
        .unwrap_or(0);
    let r = nav_item(
        ui,
        app.view == View::Library,
        "Библиотека",
        Some(lib_count),
        |p, r, c| icons::music_note(p, r, c),
    );
    app.probe("nav_library", r.rect);
    if r.clicked() {
        app.view = View::Library;
    }
    let r = nav_item(
        ui,
        app.view == View::Favorites,
        "Избранное",
        Some(fav_count),
        |p, r, c| icons::heart(p, r, c, false),
    );
    app.probe("nav_fav", r.rect);
    if r.clicked() {
        app.view = View::Favorites;
    }

    ui.add_space(12.0);
    ui.label(egui::RichText::new("ПЛЕЙЛИСТЫ").size(11.0).color(TEXT_FAINT));
    ui.add_space(4.0);

    let playlists: Vec<(u64, String, usize)> = app
        .lib
        .playlists
        .iter()
        .filter(|p| p.id != FAVORITES_ID)
        .map(|p| (p.id, p.name.clone(), p.track_ids.len()))
        .collect();
    for (pid, name, count) in playlists {
        let selected = app.view == View::Playlist(pid);
        let r = nav_item(ui, selected, &name, Some(count), |p, r, c| {
            icons::music_note(p, r, c)
        });
        app.probe(&format!("nav_pl_{pid}"), r.rect);
        if r.clicked() {
            app.view = View::Playlist(pid);
        }
        r.context_menu(|ui| {
            if ui.button("Переименовать").clicked() {
                app.rename_pl = Some(pid);
                app.rename_buf = name.clone();
                app.view = View::Playlist(pid);
                ui.close();
            }
            if ui.button("Удалить плейлист").clicked() {
                app.lib.remove_playlist(pid);
                if app.view == View::Playlist(pid) {
                    app.view = View::Library;
                }
                ui.close();
            }
        });
    }
    let r = nav_item(ui, false, "Новый плейлист", None, |p, r, c| {
        icons::plus(p, r, c)
    });
    app.probe("nav_new_pl", r.rect);
    if r.clicked() {
        let n = app.lib.playlists.len();
        let id = app.lib.add_playlist(format!("Плейлист {n}"));
        app.view = View::Playlist(id);
        app.rename_pl = Some(id);
        app.rename_buf = format!("Плейлист {n}");
    }

    ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
        ui.add_space(8.0);
        let r = source_button(ui, "Файлы с диска…", |p, r, c| icons::folder(p, r, c));
        app.probe("files_open", r.rect);
        if r.clicked() {
            app.workers.send(Job::PickFiles);
        }
        ui.add_space(4.0);
        let r = source_button(ui, "Из SoundCloud…", |p, r, c| icons::cloud(p, r, c));
        app.probe("sc_open", r.rect);
        if r.clicked() {
            app.sc_win.open = true;
        }
    });
}

fn nav_item(
    ui: &mut egui::Ui,
    selected: bool,
    label: &str,
    count: Option<usize>,
    icon: impl FnOnce(&egui::Painter, Rect, Color32),
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 34.0), Sense::click());
    let p = ui.painter_at(rect);
    let hov = resp.hovered();
    if selected || hov {
        let bg = if selected { SURFACE_3 } else { SURFACE_2 };
        p.add(Shape::rect_filled(rect, CornerRadius::same(9), bg));
    }
    if selected {
        p.add(Shape::rect_filled(
            Rect::from_min_size(rect.left_top(), Vec2::new(3.0, rect.height())),
            CornerRadius::same(2),
            ACCENT,
        ));
    }
    let ir = Rect::from_min_size(rect.left_top() + Vec2::new(10.0, 9.0), Vec2::splat(16.0));
    icon(&p, ir, if selected { ACCENT_BRIGHT } else { TEXT_DIM });
    draw_truncated(
        &p,
        Pos2::new(rect.left() + 36.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(13.5),
        if selected { TEXT } else { TEXT_DIM },
        rect.width() - 36.0 - 34.0,
    );
    if let Some(n) = count {
        p.text(
            Pos2::new(rect.right() - 8.0, rect.center().y),
            Align2::RIGHT_CENTER,
            format!("{n}"),
            FontId::proportional(11.0),
            TEXT_FAINT,
        );
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn source_button(
    ui: &mut egui::Ui,
    label: &str,
    icon: impl FnOnce(&egui::Painter, Rect, Color32),
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 38.0), Sense::click());
    let p = ui.painter_at(rect);
    let hov = resp.hovered();
    p.add(Shape::rect_filled(
        rect,
        CornerRadius::same(10),
        if hov { SURFACE_3 } else { SURFACE_2 },
    ));
    if hov {
        p.rect_stroke(rect, CornerRadius::same(10), Stroke::new(1.0, ACCENT), egui::StrokeKind::Middle);
    }
    let ir = Rect::from_min_size(rect.left_top() + Vec2::new(11.0, 11.0), Vec2::splat(16.0));
    icon(&p, ir, if hov { ACCENT_BRIGHT } else { TEXT_DIM });
    p.text(
        Pos2::new(rect.left() + 38.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(13.5),
        if hov { TEXT } else { TEXT_DIM },
    );
    resp
}

// ---------- Центральная область ----------

pub fn content(app: &mut App, ui: &mut egui::Ui, hovered_files: bool) {
    header(app, ui);
    ui.add_space(6.0);
    if let Some(id) = app.now_playing {
        if app.lib.track(id).is_some() {
            now_playing_card(app, ui, id);
            ui.add_space(8.0);
        }
    }
    if app.lib.tracks.is_empty() && matches!(app.view, View::Library) {
        empty_state(app, ui);
    } else {
        let ids = app.view_track_ids();
        if ids.is_empty() {
            ui.add_space(40.0);
            ui.vertical_centered(|ui| {
                ui.label(
                    egui::RichText::new(match app.view {
                        View::Favorites => "В избранном пока пусто — жмите ♥ у трека",
                        View::Playlist(_) => "Плейлист пуст. Добавьте треки через меню «⋯»",
                        _ => "Ничего не найдено",
                    })
                    .size(14.0)
                    .color(TEXT_DIM),
                );
            });
        } else {
            track_list(app, ui, &ids);
        }
    }
    if hovered_files {
        dnd_overlay(ui);
    }
}

fn header(app: &mut App, ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        match app.view {
            View::Playlist(pid) if app.rename_pl == Some(pid) => {
                let mut buf = std::mem::take(&mut app.rename_buf);
                let r = ui.add(
                    egui::TextEdit::singleline(&mut buf)
                        .desired_width(240.0)
                        .font(egui::TextStyle::Heading),
                );
                if (r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                    || ui.button("✓").clicked()
                {
                    if !buf.trim().is_empty() {
                        if let Some(p) = app.lib.playlist_mut(pid) {
                            p.name = buf.trim().to_string();
                        }
                        app.lib.mark_dirty();
                    }
                    app.rename_pl = None;
                }
                app.rename_buf = buf;
            }
            v => {
                let (title, sub) = match v {
                    View::Library => ("Библиотека".to_string(), format!("{} треков", app.lib.tracks.len())),
                    View::Favorites => (
                        "Избранное".to_string(),
                        format!(
                            "{} треков",
                            app.lib
                                .playlist(FAVORITES_ID)
                                .map(|p| p.track_ids.len())
                                .unwrap_or(0)
                        ),
                    ),
                    View::Playlist(pid) => (
                        app.lib
                            .playlist(pid)
                            .map(|p| p.name.clone())
                            .unwrap_or_default(),
                        format!(
                            "{} треков",
                            app.lib
                                .playlist(pid)
                                .map(|p| p.track_ids.len())
                                .unwrap_or(0)
                        ),
                    ),
                };
                ui.label(egui::RichText::new(title).size(20.0).strong().color(TEXT));
                ui.label(egui::RichText::new(sub).size(12.5).color(TEXT_FAINT));
            }
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            // Поиск (самый правый элемент). Обычный виджет — никаких put().
            let edit = ui.add_sized(
                [190.0, 30.0],
                egui::TextEdit::singleline(&mut app.search).hint_text("Поиск…"),
            );
            app.probe("search", edit.rect);
            // Кнопка очистки — левее поля.
            if !app.search.is_empty() {
                let clear = icon_button(ui, 16.0, false, "Очистить поиск", |p, r, c| {
                    icons::close(p, r, c)
                });
                app.probe("search_clear", clear.rect);
                if clear.clicked() {
                    app.search.clear();
                }
            }
            // Иконка-лупа — ещё левее.
            let (sr, _) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
            icons::search(&ui.painter_at(sr), sr, TEXT_FAINT);

            // Кнопки на панели заголовка
            if matches!(app.view, View::Playlist(_) | View::Favorites | View::Library) {
                let has = !app.view_track_ids().is_empty();
                if has {
                    let ids = app.view_track_ids();
                    let r = accent_button(ui, "Играть всё", true);
                    app.probe("play_all", r.rect);
                    if r.clicked() {
                        app.play_from(ids, 0);
                    }
                }
                if let View::Playlist(pid) = app.view {
                    if pid != FAVORITES_ID {
                        let r = icon_button(ui, 20.0, false, "Переименовать плейлист", |p, r, c| {
                            p.text(
                                r.center(),
                                Align2::CENTER_CENTER,
                                "✎",
                                FontId::proportional(15.0),
                                c,
                            );
                        });
                        app.probe("rename_btn", r.rect);
                        if r.clicked() {
                            app.rename_buf =
                                app.lib.playlist(pid).map(|p| p.name.clone()).unwrap_or_default();
                            app.rename_pl = Some(pid);
                        }
                    }
                }
            }
        });
    });
}

fn now_playing_card(app: &mut App, ui: &mut egui::Ui, id: u64) {
    let Some(track) = app.lib.track(id).cloned() else {
        return;
    };
    let h = 106.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::hover());
    let p = ui.painter_at(rect);
    p.add(Shape::rect_filled(rect, CornerRadius::same(14), SURFACE));
    p.rect_stroke(rect, CornerRadius::same(14), Stroke::new(1.0, SURFACE_3), egui::StrokeKind::Middle);

    // Обложка
    let art_r = Rect::from_min_size(rect.left_top() + Vec2::new(12.0, 13.0), Vec2::splat(80.0));
    let ctx = ui.ctx().clone();
    let tex = app.artwork_tex(&ctx, id);
    match tex {
        Some(t) => {
            // paint_at: рисует в rect, не трогая курсор лейаута
            egui::Image::from_texture(&t).corner_radius(10).paint_at(ui, art_r);
        }
        None => {
            v_gradient(&p, art_r, ACCENT_DEEP, BG_2);
            icons::music_note(&p, art_r.shrink(26.0), ACCENT_BRIGHT);
        }
    }

    let tx = art_r.right() + 16.0;
    draw_truncated(
        &p,
        Pos2::new(tx, rect.top() + 16.0),
        Align2::LEFT_TOP,
        &track.title,
        FontId::proportional(18.0),
        TEXT,
        rect.width() - (tx - rect.left()) - 260.0,
    );
    let artist = if track.artist.is_empty() {
        "Неизвестный исполнитель"
    } else {
        &track.artist
    };
    draw_truncated(
        &p,
        Pos2::new(tx, rect.top() + 42.0),
        Align2::LEFT_TOP,
        artist,
        FontId::proportional(13.0),
        TEXT_DIM,
        rect.width() - (tx - rect.left()) - 260.0,
    );

    // метка источника
    let is_sc = matches!(track.source, crate::library::TrackSource::SoundCloud { .. });
    if is_sc {
        let tag_r = Rect::from_min_size(Pos2::new(tx, rect.top() + 64.0), Vec2::new(96.0, 20.0));
        p.add(Shape::rect_filled(tag_r, CornerRadius::same(10), SURFACE_3));
        icons::cloud(
            &p,
            Rect::from_min_size(tag_r.left_top() + Vec2::new(6.0, 4.0), Vec2::splat(12.0)),
            ACCENT_BRIGHT,
        );
        p.text(
            Pos2::new(tag_r.left() + 22.0, tag_r.center().y),
            Align2::LEFT_CENTER,
            "SoundCloud",
            FontId::proportional(10.5),
            TEXT_DIM,
        );
    }

    // правая часть карты: ⚡ + ♥ — interact() вместо put(Label):
    // не создаёт лишних виджетов и не даёт текстовый курсор.
    let fav = app.lib.is_favorite(id);
    let heart_r = Rect::from_min_size(
        Pos2::new(rect.right() - 50.0, rect.top() + (h - 24.0) / 2.0),
        Vec2::splat(24.0),
    );
    let heart = ui
        .interact(heart_r, ui.scope_id().with(("card_heart", id)), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    app.probe("card_heart", heart_r);
    icons::heart(&p, heart_r.shrink(3.0), if fav { ACCENT } else { TEXT_FAINT }, fav);
    if heart.clicked() {
        app.lib.toggle_favorite(id);
    }
    let _ = heart.on_hover_text(if fav { "Убрать из избранного" } else { "В избранное (F)" });

    // ⚡-панель
    let bolt_r = Rect::from_min_size(
        Pos2::new(rect.right() - 250.0, rect.top() + (h - 30.0) / 2.0),
        Vec2::new(185.0, 30.0),
    );
    let bolt = ui
        .interact(bolt_r, ui.scope_id().with(("card_hl", id)), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    app.probe("card_hl", bolt_r);
    let on = app.lib.settings.play_hl_only && track.highlight.is_some();
    p.add(Shape::rect_filled(
        bolt_r,
        CornerRadius::same(15),
        if on {
            Color32::from_rgba_premultiplied(139, 92, 246, 42)
        } else if bolt.hovered() {
            SURFACE_3
        } else {
            SURFACE_2
        },
    ));
    if bolt.hovered() {
        p.rect_stroke(
            bolt_r,
            CornerRadius::same(15),
            Stroke::new(1.0, ACCENT),
            egui::StrokeKind::Middle,
        );
    }
    let label = match track.highlight {
        Some((a, b)) if b > a => format!("⚡ Часть  {}–{}", fmt_time(a), fmt_time(b)),
        _ => "⚡ Выделить часть".to_string(),
    };
    p.text(
        bolt_r.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(11.5),
        if on { TEXT } else { TEXT_DIM },
    );
    if bolt.clicked() {
        if track.highlight.is_some() {
            app.toggle_hl_playback();
        } else {
            app.toast(
                "Выделите часть на волне внизу: зажмите Shift и потяните (или ПКМ по волне)",
                false,
            );
        }
    }
    let _ = bolt.on_hover_text(if track.highlight.is_some() {
        "Играть только эту часть (H)"
    } else {
        "Задать лучшую часть: Shift + перетащить по волне"
    });
}

fn track_list(app: &mut App, ui: &mut egui::Ui, ids: &[u64]) {
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            for (i, &id) in ids.iter().enumerate() {
                track_row(app, ui, id, i, ids);
            }
        });
}

fn track_row(app: &mut App, ui: &mut egui::Ui, id: u64, idx: usize, view_ids: &[u64]) {
    let Some(track) = app.lib.track(id).cloned() else {
        return;
    };
    let h = 46.0;
    let is_playing = app.now_playing == Some(id);
    let is_paused = app
        .engine
        .as_ref()
        .map(|e| e.paused())
        .unwrap_or(true);
    let selected = app.sel == Some(id);
    let loading = app.loading.get(&id).cloned();
    let (rect, mut resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::click());
    let p = ui.painter_at(rect);
    let hov = resp.hovered();
    if is_playing {
        p.add(Shape::rect_filled(
            rect,
            CornerRadius::same(9),
            Color32::from_rgba_premultiplied(139, 92, 246, 22),
        ));
        p.add(Shape::rect_filled(
            Rect::from_min_size(rect.left_top(), Vec2::new(3.0, h)),
            CornerRadius::same(2),
            ACCENT,
        ));
    } else if selected || hov {
        p.add(Shape::rect_filled(rect, CornerRadius::same(9), SURFACE_2));
    }

    // Левый слот (номер / play / эквалайзер)
    let left = Rect::from_min_size(rect.left_top() + Vec2::new(10.0, (h - 18.0) / 2.0), Vec2::splat(18.0));
    if is_playing && !is_paused {
        let t = ui.input(|i| i.time);
        icons::eq_bars(&p, left, ACCENT_BRIGHT, t);
    } else if hov {
        icons::play(&p, left.shrink(2.0), TEXT);
    } else {
        p.text(
            left.center(),
            Align2::CENTER_CENTER,
            format!("{}", idx + 1),
            FontId::proportional(12.0),
            TEXT_FAINT,
        );
    }

    // Обложка трека (32×32) слева от названия
    let art_r = Rect::from_min_size(rect.left_top() + Vec2::new(34.0, (h - 32.0) / 2.0), Vec2::splat(32.0));
    {
        let ctx = ui.ctx().clone();
        let tex = app.artwork_tex(&ctx, id);
        match tex {
            Some(t) => {
                egui::Image::from_texture(&t).corner_radius(7).paint_at(ui, art_r);
            }
            None => {
                v_gradient(&p, art_r, SURFACE_3, BG_2);
                icons::music_note(&p, art_r.shrink(9.0), TEXT_FAINT);
            }
        }
    }

    // Название / артист
    let t_x = rect.left() + 74.0;
    let right_zone = 240.0;
    let t_w = (rect.width() - 74.0 - right_zone).max(60.0);
    draw_truncated(
        &p,
        Pos2::new(t_x, rect.top() + 7.0),
        Align2::LEFT_TOP,
        &track.title,
        FontId::proportional(14.0),
        if is_playing { ACCENT_BRIGHT } else { TEXT },
        t_w,
    );
    let sub = match &loading {
        Some(l) => format!("{}…", l.stage),
        None => {
            if track.artist.is_empty() {
                "Неизвестный исполнитель".to_string()
            } else {
                track.artist.clone()
            }
        }
    };
    draw_truncated(
        &p,
        Pos2::new(t_x, rect.top() + 25.0),
        Align2::LEFT_TOP,
        &sub,
        FontId::proportional(11.5),
        if loading.is_some() {
            ACCENT_BRIGHT
        } else if is_playing {
            crate::theme::TEXT
        } else {
            TEXT_DIM
        },
        t_w,
    );

    // ⚡-индикатор: только если пользователь задал часть
    if track.highlight.is_some() {
        let b_r = Rect::from_min_size(
            Pos2::new(rect.right() - 216.0, rect.top() + (h - 14.0) / 2.0),
            Vec2::splat(14.0),
        );
        icons::bolt(
            &p,
            b_r,
            if app.lib.settings.play_hl_only { ACCENT_BRIGHT } else { TEXT_FAINT },
        );
    }

    // Длительность
    p.text(
        Pos2::new(rect.right() - 168.0, rect.center().y),
        Align2::RIGHT_CENTER,
        fmt_time(track.duration),
        FontId::monospace(11.5),
        if is_playing { TEXT } else { TEXT_DIM },
    );

    // Бейдж локальных повторов: ×N (клик циклично 1→2→3→5→10)
    let rep_n = track.repeat_count();
    let rep_r = Rect::from_min_size(
        Pos2::new(rect.right() - 142.0, rect.top() + (h - 22.0) / 2.0),
        Vec2::new(24.0, 22.0),
    );
    let rep = ui
        .interact(rep_r, ui.scope_id().with(("rep", id)), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    if idx < 6 {
        app.probe(&format!("row{}_rep", idx + 1), rep_r);
    }
    if rep_n > 1 {
        p.add(Shape::rect_filled(rep_r, CornerRadius::same(11), ACCENT_DEEP));
        p.rect_stroke(rep_r, CornerRadius::same(11), Stroke::new(1.0, ACCENT), egui::StrokeKind::Middle);
        p.text(
            rep_r.center(),
            Align2::CENTER_CENTER,
            format!("×{rep_n}"),
            FontId::proportional(10.5),
            ACCENT_BRIGHT,
        );
    } else if rep.hovered() {
        p.rect_stroke(rep_r, CornerRadius::same(11), Stroke::new(1.0, TEXT_DIM), egui::StrokeKind::Middle);
        p.text(rep_r.center(), Align2::CENTER_CENTER, "×1", FontId::proportional(10.5), TEXT_DIM);
    } else {
        p.text(rep_r.center(), Align2::CENTER_CENTER, "×1", FontId::proportional(10.5), TEXT_FAINT);
    }
    if rep.clicked() {
        app.cycle_track_repeat(id);
    }
    let _ = rep.on_hover_text("Сколько раз трек играет подряд (клик: 1→2→3→5→10)");

    // ♥ — interact() по точному прямоугольнику (без лишних виджетов)
    let fav = app.lib.is_favorite(id);
    let heart_r = Rect::from_min_size(
        Pos2::new(rect.right() - 58.0, rect.top() + (h - 20.0) / 2.0),
        Vec2::splat(20.0),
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
    let _ = heart.on_hover_text(if fav { "Убрать из избранного" } else { "В избранное" });

    // ⋯ меню
    let menu_r = Rect::from_min_size(
        Pos2::new(rect.right() - 32.0, rect.top() + (h - 26.0) / 2.0),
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
        menu_r.shrink(6.0),
        if menu.hovered() { TEXT } else { TEXT_FAINT },
    );
    menu.context_menu(|ui| {
        row_menu(app, ui, id, view_ids, idx);
    });

    // Клик по строке = играть (как в привычных плеерах); сердце и меню
    // перехватывают клик на своих прямоугольниках.
    if resp.clicked() {
        app.sel = Some(id);
        app.play_from(view_ids.to_vec(), idx);
    }
    if idx < 6 {
        app.probe(&format!("row{}", idx + 1), rect);
    }
    if is_playing && !is_paused {
        resp = resp.on_hover_text("Играет — клик, чтобы начать заново");
    }
    resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    resp.context_menu(|ui| {
        row_menu(app, ui, id, view_ids, idx);
    });
}

fn row_menu(app: &mut App, ui: &mut egui::Ui, id: u64, view_ids: &[u64], idx: usize) {
    let title = app.lib.track(id).map(|t| t.title.clone()).unwrap_or_default();
    if ui.button("▶  Играть").clicked() {
        app.play_from(view_ids.to_vec(), idx);
        ui.close();
        return;
    }
    let fav = app.lib.is_favorite(id);
    if ui
        .button(if fav { "Убрать из избранного" } else { "В избранное" })
        .clicked()
    {
        app.lib.toggle_favorite(id);
        ui.close();
        return;
    }
    // Локальная громкость только для этого трека
    {
        let cur = app.lib.track(id).and_then(|t| t.volume);
        // Слайдер в процентах: 0–200%, по умолчанию 100%.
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
                        egui::Slider::new(&mut v, 0.0..=200.0)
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
            let pid = app.lib.add_playlist(format!("Плейлист {}", app.lib.playlists.len()));
            if let Some(p) = app.lib.playlist_mut(pid) {
                p.track_ids.push(id);
            }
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
                    }
                    app.lib.mark_dirty();
                    ui.close();
                    return;
                }
            }
            _ => {
                ui.label(
                    egui::RichText::new("⚡ Часть задаётся на волне плеера: Shift + перетащить")
                        .color(TEXT_FAINT)
                        .size(11.5),
                );
            }
        }
    }
    if ui
        .button(egui::RichText::new(format!("Убрать «{title}» из библиотеки")).color(DANGER))
        .clicked()
    {
        app.lib.remove_track(id);
        app.queue.retain(|&i| i != id);
        if let Some(qp) = app.qpos {
            app.qpos = app.queue.iter().position(|&i| i == app.now_playing.unwrap_or(0));
            let _ = qp;
        }
        if app.now_playing == Some(id) {
            if let Some(e) = &mut app.engine {
                e.stop();
            }
            app.now_playing = None;
        }
        app.audio_cache.remove(&id);
        app.sel = None;
        ui.close();
    }
}

fn empty_state(app: &mut App, ui: &mut egui::Ui) {
    ui.add_space(60.0);
    ui.vertical_centered(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(110.0), Sense::hover());
        let p = ui.painter_at(rect);
        glow(&p, rect.center(), 70.0, ACCENT, 4);
        p.add(Shape::circle_filled(rect.center(), 52.0, SURFACE_2));
        icons::music_note(&p, Rect::from_center_size(rect.center(), Vec2::splat(48.0)), ACCENT_BRIGHT);
        ui.add_space(18.0);
        ui.label(egui::RichText::new("Библиотека пуста").size(20.0).strong().color(TEXT));
        ui.add_space(6.0);
        ui.label(
            egui::RichText::new("Перетащите аудиофайлы прямо в окно")
                .size(14.0)
                .color(TEXT_DIM),
        );
        ui.label(
            egui::RichText::new("или добавьте треки и плейлисты из SoundCloud")
                .size(14.0)
                .color(TEXT_DIM),
        );
        ui.add_space(16.0);
        ui.horizontal(|ui| {
            let r = accent_button(ui, "Файлы с диска…", false);
            if r.clicked() {
                app.workers.send(Job::PickFiles);
            }
            ui.add_space(8.0);
            let r = accent_button(ui, "Из SoundCloud…", false);
            if r.clicked() {
                app.sc_win.open = true;
            }
        });
    });
}

fn dnd_overlay(ui: &mut egui::Ui) {
    let rect = ui.max_rect();
    let p = ui.painter_at(rect);
    p.add(Shape::rect_filled(
        rect,
        egui::CornerRadius::ZERO,
        Color32::from_rgba_premultiplied(139, 92, 246, 30),
    ));
    p.rect_stroke(rect.shrink(6.0), 14, Stroke::new(2.0, ACCENT), egui::StrokeKind::Middle);
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        "Отпустите файлы, чтобы добавить их в библиотеку",
        FontId::proportional(18.0),
        TEXT,
    );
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
                let r = ui.add(edit);
                if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    action = Some(0);
                }
                if accent_button(ui, "Найти", false).clicked() {
                    action = Some(0);
                }
            });
            if let Some(b) = app.sc_win.busy.clone() {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.add(egui::Spinner::new().color(ACCENT));
                    ui.label(egui::RichText::new(format!("{b}…")).color(TEXT_DIM).size(13.0));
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
                    ui.label(egui::RichText::new(format!("Найдено: {n}")).size(12.0).color(TEXT_FAINT));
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
    let tex = t
        .artwork_url
        .as_deref()
        .and_then(|u| app.url_tex(&ctx, u));
    match tex {
        Some(tex) => {
            egui::Image::from_texture(&tex).corner_radius(8).paint_at(ui, art_r);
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
        &t.title(),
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
        fmt_time(t.duration_secs()),
        FontId::monospace(11.0),
        TEXT_DIM,
    );
    // кнопка
    let already = app.lib.sc_track(t.id).is_some();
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
            "✓  В библиотеке",
            FontId::proportional(11.5),
            TEXT_FAINT,
        );
    } else {
        let hov = btn.hovered();
        p.add(Shape::rect_filled(
            btn_r,
            CornerRadius::same(14),
            if hov { ACCENT } else { Color32::from_rgba_premultiplied(139, 92, 246, 40) },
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
                app.toast(format!("Добавлено: {}", t.title()), false);
            }
        }
    }
}

// ---------- Очередь ----------

pub fn queue_window(app: &mut App, ctx: &egui::Context) {
    if !app.queue_win {
        return;
    }
    let mut open = app.queue_win;
    let queue = app.queue.clone();
    let qpos = app.qpos;
    let mut jump: Option<usize> = None;
    egui::Window::new("Очередь")
        .open(&mut open)
        .default_width(430.0)
        .collapsible(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, -30.0))
        .show(ctx, |ui| {
            if queue.is_empty() {
                ui.set_min_height(60.0);
                ui.vertical_centered(|ui| {
                    ui.add_space(16.0);
                    ui.label(
                        egui::RichText::new("Очередь пуста — запустите трек или плейлист")
                            .color(TEXT_DIM)
                            .size(13.0),
                    );
                });
            } else {
                egui::ScrollArea::vertical()
                    .max_height(420.0)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        for (i, &id) in queue.iter().enumerate() {
                            let Some(track) = app.lib.track(id).cloned() else {
                                continue;
                            };
                            let cur = qpos == Some(i);
                            let h = 40.0;
                            let (rect, resp) =
                                ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::click());
                            let p = ui.painter_at(rect);
                            if cur {
                                p.add(Shape::rect_filled(
                                    rect,
                                    CornerRadius::same(8),
                                    Color32::from_rgba_premultiplied(139, 92, 246, 26),
                                ));
                            } else if resp.hovered() {
                                p.add(Shape::rect_filled(rect, CornerRadius::same(8), SURFACE_2));
                            }
                            if cur {
                                let t = ui.input(|i| i.time);
                                icons::eq_bars(
                                    &p,
                                    Rect::from_min_size(rect.left_top() + Vec2::new(10.0, 11.0), Vec2::new(16.0, 18.0)),
                                    ACCENT_BRIGHT,
                                    t,
                                );
                            } else {
                                p.text(
                                    Pos2::new(rect.left() + 18.0, rect.center().y),
                                    Align2::CENTER_CENTER,
                                    format!("{}", i + 1),
                                    FontId::proportional(11.5),
                                    TEXT_FAINT,
                                );
                            }
                            draw_truncated(
                                &p,
                                Pos2::new(rect.left() + 36.0, rect.top() + 5.0),
                                Align2::LEFT_TOP,
                                &track.title,
                                FontId::proportional(13.0),
                                if cur { ACCENT_BRIGHT } else { TEXT },
                                rect.width() - 130.0,
                            );
                            draw_truncated(
                                &p,
                                Pos2::new(rect.left() + 36.0, rect.top() + 21.0),
                                Align2::LEFT_TOP,
                if track.artist.is_empty() { "—" } else { &track.artist },
                                FontId::proportional(11.0),
                                TEXT_DIM,
                                rect.width() - 130.0,
                            );
                            p.text(
                                Pos2::new(rect.right() - 10.0, rect.center().y),
                                Align2::RIGHT_CENTER,
                                fmt_time(track.duration),
                                FontId::monospace(11.0),
                                TEXT_DIM,
                            );
                            if resp.clicked() {
                                jump = Some(i);
                            }
                            resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                        }
                    });
            }
        });
    app.queue_win = open;
    if let Some(i) = jump {
        app.qpos = Some(i);
        let id = app.queue[i];
        app.load_or_play(id);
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
