//! Нижняя панель плеера: обложка, управление, волна, громкость, скорость.
//!
//! Раскладка без `ui.put`: только последовательные виджеты (put двигает
//! курсор лейаута и ломает позиции соседних элементов).

use crate::app::App;
use crate::icons;
use crate::library::RepeatMode;
use crate::theme::*;
use crate::ui::{icon_button, time_label_text};
use crate::waveform;
use eframe::egui;

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    use egui::{Align, Layout, Rect, UiBuilder, Vec2};
    wave_row(app, ui);
    let r = ui.available_rect_before_wrap();
    let mid = Rect::from_center_size(r.center(), Vec2::new(228.0, 56.0));
    let left = r.with_max_x(mid.left() - 12.0);
    let right = r.with_min_x(mid.right() + 12.0);
    app.probe("center_zone", mid);
    let p = ui.painter_at(left);
    let art = Rect::from_center_size(left.left_center() + Vec2::new(27.0, 0.0), Vec2::splat(54.0));
    let id = app.now_playing;
    if let Some(id) = id {
        crate::ui::cover(app, ui, id, art);
    } else {
        glass(&p, art, 14, white(16));
        icons::music_note(&p, art.shrink(14.0), ACCENT_BRIGHT);
    }
    let track = id.and_then(|id| app.lib.track(id));
    let title = track.map_or("Нет трека", |t| &t.title);
    let sub = track.map_or("Выберите музыку", |t| {
        if t.artist.is_empty() {
            "Неизвестный исполнитель"
        } else {
            &t.artist
        }
    });
    let tx = left.left_center() + Vec2::new(68.0, -11.0);
    let w = (left.width() - 112.0).clamp(75.0, 230.0);
    crate::ui::draw_truncated(
        &p,
        tx,
        egui::Align2::LEFT_CENTER,
        title,
        bold(15.0),
        TEXT,
        w,
    );
    crate::ui::draw_truncated(
        &p,
        tx + Vec2::new(0.0, 23.0),
        egui::Align2::LEFT_CENTER,
        sub,
        egui::FontId::proportional(13.0),
        TEXT_DIM,
        w,
    );
    if let Some(id) = id {
        let tw = p
            .layout_no_wrap(title.to_string(), bold(15.0), TEXT)
            .size()
            .x
            .min(w);
        let heart = Rect::from_center_size(tx + Vec2::new(tw + 26.0, 11.0), Vec2::splat(28.0));
        let fav = app.lib.is_favorite(id);
        let resp = ui
            .interact(heart, ui.scope_id().with("bar_fav"), egui::Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text("Избранное");
        app.probe("card_heart", heart);
        icons::heart(
            &p,
            heart.shrink(3.0),
            if fav || resp.hovered() {
                ACCENT_BRIGHT
            } else {
                TEXT_DIM
            },
            fav,
        );
        if resp.clicked() {
            app.lib.toggle_favorite(id);
        }
    }
    controls(
        app,
        &mut ui.new_child(
            UiBuilder::new()
                .id_salt("controls")
                .max_rect(mid)
                .layout(Layout::left_to_right(Align::Center)),
        ),
    );
    right_block(
        app,
        &mut ui.new_child(
            UiBuilder::new()
                .id_salt("options")
                .max_rect(right)
                .layout(Layout::right_to_left(Align::Center)),
        ),
    );
}

fn controls(app: &mut App, ui: &mut egui::Ui) {
    ui.spacing_mut().item_spacing.x = 18.0;
    let shuffle = icon_button(
        ui,
        22.0,
        app.lib.settings.shuffle,
        "Перемешать",
        |p, r, c| icons::shuffle(p, r, c),
    );
    app.probe("shuffle", shuffle.rect);
    if shuffle.clicked() {
        app.toggle_shuffle();
    }
    let prev = icon_button(ui, 30.0, false, "Предыдущий", |p, r, c| {
        icons::skip(p, r, c, false)
    });
    app.probe("prev", prev.rect);
    if prev.clicked() {
        app.prev_track();
    }
    play_button(app, ui);
    let next = icon_button(ui, 30.0, false, "Следующий", |p, r, c| {
        icons::skip(p, r, c, true)
    });
    app.probe("next", next.rect);
    if next.clicked() {
        app.next_track(true);
    }
    let rep_active = app.lib.settings.repeat != RepeatMode::Off;
    let one = app.lib.settings.repeat == RepeatMode::One;
    let rep = icon_button(
        ui,
        22.0,
        rep_active,
        app.lib.settings.repeat.title(),
        |p, r, c| icons::repeat(p, r, c, one),
    );
    app.probe("repeat", rep.rect);
    if rep.clicked() {
        app.cycle_repeat();
    }
}

fn play_button(app: &mut App, ui: &mut egui::Ui) {
    let playing = app
        .engine
        .as_ref()
        .map(|e| e.is_playing_track())
        .unwrap_or(false);
    let paused = app.engine.as_ref().map(|e| e.paused()).unwrap_or(true);
    let (rect, mut resp) = ui.allocate_exact_size(egui::vec2(52.0, 52.0), egui::Sense::click());
    resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    app.probe("play", rect);
    let p = ui.painter_at(rect);
    let c = rect.center();
    let r = 25.0;
    p.circle_filled(
        c,
        r,
        if resp.hovered() {
            egui::Color32::WHITE
        } else {
            egui::Color32::from_rgb(227, 210, 255)
        },
    );
    let ir = egui::Rect::from_center_size(c, egui::Vec2::splat(29.0));
    if (playing && !paused) || app.play_target.is_some() {
        icons::pause(&p, ir, BG_2);
    } else {
        icons::play(&p, ir, BG_2);
    }
    if resp.clicked() {
        app.toggle_play();
    }
    if resp.hovered() {
        resp.on_hover_text(if app.play_target.is_some() {
            "Отменить запуск"
        } else if playing && !paused {
            "Пауза (Space)"
        } else {
            "Играть (Space)"
        });
    }
}

fn right_block(app: &mut App, ui: &mut egui::Ui) {
    ui.spacing_mut().item_spacing.x = 12.0;
    let mini = icon_button(ui, 20., false, "Мини-плеер", |p, r, c| {
        p.rect_stroke(
            r.shrink2(egui::vec2(1., 3.)),
            3,
            egui::Stroke::new(1.6, c),
            egui::StrokeKind::Inside,
        );
        p.rect_filled(
            egui::Rect::from_min_size(r.min + egui::vec2(9., 9.), egui::vec2(7., 5.)),
            1,
            c,
        );
    });
    app.probe("mini", mini.rect);
    if mini.clicked() {
        app.mini.enter(ui.ctx());
    }
    let speed_label = format!("{}×", app.lib.settings.speed);
    let menu = ui.menu_button(
        egui::RichText::new(speed_label).size(12.5).color(TEXT_DIM),
        |ui| {
            for v in [0.75, 1.0, 1.25, 1.5, 2.0] {
                let mark = if (app.lib.settings.speed - v).abs() < 0.01 {
                    "• "
                } else {
                    "  "
                };
                if ui.button(format!("{mark}{v:.2}×")).clicked() {
                    app.set_speed(v);
                    ui.close();
                }
            }
        },
    );
    app.probe("speed_btn", menu.response.rect);

    vol_slider(app, ui, 96.0);

    let muted = app.lib.settings.muted || app.lib.settings.volume <= 0.001;
    let vol_lvl = app.lib.settings.volume;
    let lvl = if muted {
        0
    } else if vol_lvl < 0.4 {
        1
    } else if vol_lvl < 0.75 {
        2
    } else {
        3
    };
    let vm = icon_button(ui, 19.0, muted, "Без звука", |p, r, c| {
        icons::volume(p, r, c, lvl)
    });
    app.probe("mute", vm.rect);
    if vm.clicked() {
        app.toggle_mute();
    }

    let has_hl = app
        .now_playing
        .and_then(|id| app.lib.track(id))
        .and_then(|t| t.highlight)
        .is_some();
    let hl = icon_button(
        ui,
        19.0,
        app.lib.settings.play_hl_only && has_hl,
        "Играть только лучшую часть. Часть выделяется на волне: перетащите правой кнопкой",
        |p, r, c| icons::bolt(p, r, c),
    );
    app.probe("hl_btn", hl.rect);
    if hl.clicked() {
        if has_hl {
            app.toggle_hl_playback();
        } else {
            app.toast(
                "Зажмите правую кнопку мыши и выделите фрагмент на волне",
                false,
            );
        }
    }
}

fn vol_slider(app: &mut App, ui: &mut egui::Ui, w: f32) {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 20.0), egui::Sense::click_and_drag());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    app.probe("vol_slider", rect);
    let p = ui.painter_at(rect.expand(6.0));
    let track = egui::Rect::from_center_size(rect.center(), egui::vec2(w, 5.0));
    p.add(egui::Shape::rect_filled(
        track,
        egui::CornerRadius::same(2),
        SURFACE_3,
    ));
    // Квадратичная шкала: value = pos². Половина дорожки = 25% громкости,
    // четверть = 6% — тихие значения выбираются легко и не «падают в ноль».
    let v = if app.lib.settings.muted {
        0.0
    } else {
        app.lib.settings.volume
    };
    let pos = v.sqrt();
    let fw = track.width() * pos;
    p.add(egui::Shape::rect_filled(
        egui::Rect::from_min_max(
            track.left_top(),
            egui::pos2(track.left() + fw, track.bottom()),
        ),
        egui::CornerRadius::same(2),
        ACCENT,
    ));
    p.add(egui::Shape::circle_filled(
        egui::pos2(track.left() + fw, track.center().y),
        5.5,
        TEXT,
    ));
    if resp.dragged() || resp.clicked() {
        if let Some(pt) = resp.interact_pointer_pos() {
            let np = ((pt.x - track.left()) / track.width()).clamp(0.0, 1.0);
            app.set_volume(np * np);
        }
    }
    resp.on_hover_text(format!(
        "Громкость {}% (↑/↓). Левая половина дорожки — тихая зона",
        (v * 100.0).round() as i32
    ));
}

fn wave_row(app: &mut App, ui: &mut egui::Ui) {
    let Some(id) = app.now_playing else {
        ui.horizontal(|ui| {
            ui.set_height(42.0);
            time_label_text(ui, "0:00");
            let (r, _) = ui.allocate_exact_size(
                egui::vec2(ui.available_width() - 64.0, 42.0),
                egui::Sense::hover(),
            );
            ui.painter()
                .hline(r.x_range(), r.center().y, egui::Stroke::new(3.0, white(50)));
            time_label_text(ui, "0:00");
        });
        return;
    };
    let track = app.lib.track(id);
    let dur = track.as_ref().map(|t| t.duration).unwrap_or(0.0);
    let hl = track.as_ref().and_then(|t| t.highlight);
    let abs = app.position_abs().unwrap_or(0.0);
    let loading_now = app.play_target == Some(id) && app.loading.contains_key(&id);

    ui.horizontal(|ui| {
        ui.set_height(42.0);
        time_label_text(ui, &fmt_time(abs));
        // ширина: available − обе метки (48×2) − промежутки (8×2)
        let wave_w = (ui.available_width() - 64.0).max(60.0);
        if loading_now {
            let info = app.loading.get(&id).cloned();
            if let Some(info) = info {
                progress_bar(ui, &info, wave_w);
            }
        } else {
            let peaks = app
                .lib
                .track(id)
                .as_ref()
                .and_then(|t| t.analysis.as_ref())
                .map(|a| a.peaks.as_slice())
                .unwrap_or_default();
            let mut drag = std::mem::take(&mut app.wave_drag);
            let mut menu_pos = app.wave_menu_pos;
            let out = waveform::show(
                ui,
                peaks,
                dur,
                abs,
                hl,
                wave_w,
                42.0,
                &mut drag,
                &mut menu_pos,
            );
            app.probe("wave", out.rect);
            app.wave_drag = drag;
            app.wave_menu_pos = menu_pos;
            if let Some(s) = out.seek {
                app.seek_abs(s);
            }
            // --- изменения «лучшей части» ---
            let mut new_hl: Option<Option<(f32, f32)>> = None; // Some(None) = убрать
            if let Some(h) = out.highlight {
                new_hl = Some(Some(h));
            }
            if let Some(t0) = out.set_start {
                new_hl = Some(match hl {
                    Some((_, e)) if e > t0 + 1.0 => Some((t0, e)),
                    _ => Some((t0.max(0.0), (t0 + 30.0).min(dur))),
                });
            }
            if let Some(t1) = out.set_end {
                new_hl = Some(match hl {
                    Some((s, _)) if t1 > s + 1.0 => Some((s, t1)),
                    _ => Some(((t1 - 30.0).max(0.0), t1.min(dur))),
                });
            }
            if out.clear {
                new_hl = Some(None);
            }
            if let Some(change) = new_hl {
                let change = change.filter(|&(a, b)| b - a >= 1.0);
                if let Some(t) = app.lib.track_mut(id) {
                    t.highlight = change;
                }
                app.lib.mark_dirty();
                app.refresh_range();
                match change {
                    Some((a, b)) if b > a => {
                        app.toast(format!("Часть: {}–{}", fmt_time(a), fmt_time(b)), false);
                    }
                    _ => app.toast("Часть убрана — трек играет целиком", false),
                }
            }
        }
        let right = fmt_time(dur);
        time_label_text(ui, &right);
    });
}

fn progress_bar(ui: &mut egui::Ui, info: &crate::app::LoadInfo, width: f32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 42.0), egui::Sense::hover());
    let p = ui.painter_at(rect);
    let inner = rect.shrink2(egui::vec2(4.0, 8.0));
    p.add(egui::Shape::rect_filled(
        inner,
        egui::CornerRadius::same(8),
        SURFACE,
    ));
    let bar = egui::Rect::from_center_size(
        inner.center() + egui::vec2(0.0, 10.0),
        egui::vec2(inner.width() * 0.7, 3.0),
    );
    p.add(egui::Shape::rect_filled(
        bar,
        egui::CornerRadius::same(3),
        SURFACE_3,
    ));
    let frac = if info.pct < 0.0 {
        let t = ui.input(|i| i.time) as f32;
        let t = t - t.floor();
        let w = 0.25;
        let x0 = ((t * (1.0 + w)) - w).max(0.0).min(1.0 - w);
        x0..x0 + w
    } else {
        0.0..info.pct.clamp(0.0, 1.0)
    };
    let fill = egui::Rect::from_min_max(
        egui::pos2(bar.left() + bar.width() * frac.start, bar.top()),
        egui::pos2(bar.left() + bar.width() * frac.end, bar.bottom()),
    );
    p.add(egui::Shape::rect_filled(
        fill,
        egui::CornerRadius::same(3),
        ACCENT,
    ));
    let label = if info.pct >= 0.0 {
        format!("{} — {}%", info.stage, (info.pct * 100.0) as i32)
    } else {
        format!("{}…", info.stage)
    };
    p.text(
        inner.center() - egui::vec2(0.0, 4.0),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(11.5),
        TEXT_DIM,
    );
}
