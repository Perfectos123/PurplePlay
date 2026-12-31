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
    ui.add_space(2.0);
    // Волна — верхней строкой панели…
    wave_row(app, ui);
    ui.add_space(4.0);
    // …кнопки управления — ниже, строго по центру панели (не зависят от
    // длины названия трека: центр симметричен краям).
    const RIGHT_W: f32 = 240.0; // правый блок (громкость и иконки)
    const CENTER_MIN: f32 = 205.0; // минимальная ширина ряда кнопок
    let avail = ui.available_width();
    // центр = avail/2 ⇒ center_w = avail − 2·left_w, если помещается
    let left_w = (avail - RIGHT_W - CENTER_MIN).clamp(170.0, 300.0);
    let center_w = (avail - 2.0 * left_w).max(CENTER_MIN.min((avail - left_w - RIGHT_W).max(0.0)));

    ui.horizontal(|ui| {
        // --- Левый блок: обложка + название (название — painter-ом,
        //     чтобы layout не растягивался от длинных имён) ---
        let left_rect = ui.available_rect_before_wrap();
        let left_rect = egui::Rect::from_min_size(
            left_rect.min,
            egui::vec2(left_w, 52.0),
        );
        left_block(app, ui, left_rect);

        // --- Центр: кнопки управления ---
        // egui не центрирует горизонтальный ряд сам (main_align=Left),
        // поэтому центрируем спейсером с адаптивной шириной ряда.
        let row_w = app.ctrl_row_w.min(center_w);
        let pad = ((center_w - row_w) / 2.0).max(0.0);
        let zone = ui.available_rect_before_wrap();
        app.probe(
            "center_zone",
            egui::Rect::from_min_size(zone.min, egui::vec2(center_w, 52.0)),
        );
        ui.allocate_ui(egui::vec2(center_w, 52.0), |ui| {
            // `horizontal_centered` занимает всю высоту зоны (52 px) и
            // центрирует по ней каждый виджет. Обычный `horizontal`
            // выравнивает по высоте виджетов, уже добавленных в ряд:
            // лёгкие иконки (19 px) уезжают вверх, а после play (48 px)
            // остальные — вниз. Из-за этого весь ряд получался «лесенкой».
            ui.horizontal_centered(|ui| {
                ui.add_space(pad);
                let x0 = ui.cursor().left();
                controls(app, ui);
                let x1 = ui.cursor().left();
                if x1 > x0 {
                    app.ctrl_row_w = x1 - x0; // самокоррекция ширины ряда
                }
            });
        });

        // --- Правый блок (прижат вправо) ---
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            right_block(app, ui);
        });
    });
}

/// Левый блок панели: обложка + название/исполнитель (только отрисовка).
fn left_block(app: &mut App, ui: &mut egui::Ui, rect: egui::Rect) {
    // обложка
    let art_r = egui::Rect::from_min_size(rect.left_top(), egui::vec2(44.0, 44.0));
    {
        let ctx = ui.ctx().clone();
        let tex = app.now_playing.and_then(|id| app.artwork_tex(&ctx, id));
        match tex {
            Some(t) => {
                egui::Image::from_texture(&t)
                    .corner_radius(9)
                    .paint_at(ui, art_r);
            }
            None => {
                let p = ui.painter_at(art_r);
                crate::theme::v_gradient(&p, art_r, crate::theme::SURFACE_3, crate::theme::BG_2);
                icons::music_note(&p, art_r.shrink(13.0), crate::theme::ACCENT_BRIGHT);
            }
        }
    }
    // название/исполнитель — усечённые по ширине, layout не растягивают
    let p = ui.painter_at(rect);
    let tx = art_r.right() + 8.0;
    let tw = (rect.right() - tx - 4.0).max(40.0);
    let (title, sub, tid) = match app.now_playing.and_then(|id| app.lib.track(id)) {
        Some(t) => {
            let artist = if t.artist.is_empty() {
                "Неизвестный исполнитель".to_string()
            } else {
                t.artist.clone()
            };
            (t.title.clone(), artist, Some(t.id))
        }
        None => ("Ничего не играет".into(), "—".into(), None),
    };
    let loading = tid.and_then(|id| app.loading.get(&id)).map(|l| l.stage.clone());
    crate::ui::draw_truncated(
        &p,
        egui::pos2(tx, rect.top() + 2.0),
        egui::Align2::LEFT_TOP,
        &title,
        egui::FontId::proportional(14.0),
        crate::theme::TEXT,
        tw,
    );
    let sub_text = match &loading {
        Some(stage) => format!("{stage}…"),
        None => sub,
    };
    crate::ui::draw_truncated(
        &p,
        egui::pos2(tx, rect.top() + 24.0),
        egui::Align2::LEFT_TOP,
        &sub_text,
        egui::FontId::proportional(11.5),
        if loading.is_some() { crate::theme::ACCENT_BRIGHT } else { crate::theme::TEXT_DIM },
        tw,
    );
    // место под блок всё равно выделяем (layout стабилен)
    let _ = ui.allocate_exact_size(rect.size(), egui::Sense::hover());
}

fn controls(app: &mut App, ui: &mut egui::Ui) {
    ui.spacing_mut().item_spacing.x = 6.0;
    let shuffle = icon_button(ui, 19.0, app.lib.settings.shuffle, "Перемешать (S)", |p, r, c| {
        icons::shuffle(p, r, c)
    });
    app.probe("shuffle", shuffle.rect);
    if shuffle.clicked() {
        app.toggle_shuffle();
    }
    let prev = icon_button(ui, 26.0, false, "Предыдущий (P)", |p, r, c| {
        icons::skip(p, r, c, false)
    });
    app.probe("prev", prev.rect);
    if prev.clicked() {
        app.prev_track();
    }
    play_button(app, ui);
    let next = icon_button(ui, 26.0, false, "Следующий (N)", |p, r, c| {
        icons::skip(p, r, c, true)
    });
    app.probe("next", next.rect);
    if next.clicked() {
        app.next_track(true);
    }
    let rep_active = app.lib.settings.repeat != RepeatMode::Off;
    let one = app.lib.settings.repeat == RepeatMode::One;
    let rep = icon_button(ui, 19.0, rep_active, app.lib.settings.repeat.title(), |p, r, c| {
        icons::repeat(p, r, c, one)
    });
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
    let (rect, mut resp) = ui.allocate_exact_size(egui::vec2(48.0, 48.0), egui::Sense::click());
    resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    app.probe("play", rect);
    let p = ui.painter_at(rect);
    let c = rect.center();
    let r = 23.0;
    if playing && !paused {
        glow(&p, c, r + 12.0, ACCENT, 3);
    }
    let fill = if resp.hovered() {
        ACCENT
    } else {
        lerp_color(ACCENT_DEEP, ACCENT, 0.3)
    };
    p.add(egui::Shape::circle_filled(c, r, fill));
    p.circle_stroke(c, r, egui::Stroke::new(1.2, ACCENT_BRIGHT));
    let ir = egui::Rect::from_center_size(c, egui::vec2(r, r)).shrink(3.0);
    if playing && !paused {
        icons::pause(&p, ir, egui::Color32::WHITE);
    } else {
        icons::play(&p, ir, egui::Color32::WHITE);
    }
    if resp.clicked() {
        app.toggle_play();
    }
    if resp.hovered() {
        resp.on_hover_text(if playing && !paused {
            "Пауза (Space)"
        } else {
            "Играть (Space)"
        });
    }
}

fn right_block(app: &mut App, ui: &mut egui::Ui) {
    let q = icon_button(ui, 20.0, app.queue_win, "Очередь", |p, r, c| {
        icons::list(p, r, c)
    });
    app.probe("queue_btn", q.rect);
    if q.clicked() {
        app.queue_win = !app.queue_win;
    }

    let speed_label = format!("{:.2}×", app.lib.settings.speed);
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

    vol_slider(app, ui, 110.0);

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
        "Играть только лучшую часть (H). Часть выделяется на волне: Shift+перетащить",
        |p, r, c| icons::bolt(p, r, c),
    );
    app.probe("hl_btn", hl.rect);
    if hl.clicked() {
        app.toggle_hl_playback();
    }
}

fn vol_slider(app: &mut App, ui: &mut egui::Ui, w: f32) {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 20.0), egui::Sense::click_and_drag());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    app.probe("vol_slider", rect);
    let p = ui.painter_at(rect);
    let track = egui::Rect::from_center_size(rect.center(), egui::vec2(w, 5.0));
    p.add(egui::Shape::rect_filled(
        track,
        egui::CornerRadius::same(2),
        SURFACE_3,
    ));
    // Квадратичная шкала: value = pos². Половина дорожки = 25% громкости,
    // четверть = 6% — тихие значения выбираются легко и не «падают в ноль».
    let v = app.lib.settings.volume;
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
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 40.0), egui::Sense::hover());
        return;
    };
    let track = app.lib.track(id).cloned();
    let dur = track.as_ref().map(|t| t.duration).unwrap_or(0.0);
    let hl = track.as_ref().and_then(|t| t.highlight);
    let abs = app.position_abs().unwrap_or(0.0);
    let loading_now = app.play_target == Some(id) && app.loading.contains_key(&id);

    ui.horizontal(|ui| {
        time_label_text(ui, &fmt_time(abs));
        // ширина: available − обе метки (48×2) − промежутки (8×2)
        let wave_w = (ui.available_width() - 128.0).max(60.0);
        if loading_now {
            let info = app.loading.get(&id).cloned();
            if let Some(info) = info {
                progress_bar(ui, &info, wave_w);
            }
        } else {
            let peaks: Vec<f32> = track
                .as_ref()
                .and_then(|t| t.analysis.as_ref())
                .map(|a| a.peaks.clone())
                .unwrap_or_default();
            let mut drag = std::mem::take(&mut app.wave_drag);
            let mut menu_pos = app.wave_menu_pos;
            let out = waveform::show(
                ui, &peaks, dur, abs, hl, wave_w, 42.0, &mut drag, &mut menu_pos,
            );
            app.probe("wave", out.rect);
            app.wave_drag = drag;
            app.wave_menu_pos = menu_pos;
            if let Some(s) = out.seek {
                app.seek_abs(s);
            }
            // --- изменения «лучшей части» ---
            let mut new_hl: Option<Option<(f32, f32)>> = None; // Some(None) = убрать
            if let Some(h) = out.highlight.or(out.highlight_live) {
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
                if let Some(t) = app.lib.track_mut(id) {
                    t.highlight = change;
                }
                app.lib.mark_dirty();
                match change {
                    Some((a, b)) if b > a => {
                        app.toast(
                            format!("Часть: {}–{}", fmt_time(a), fmt_time(b)),
                            false,
                        );
                    }
                    _ => app.toast("Часть убрана — трек играет целиком", false),
                }
            }
        }
        let right = if app.lib.settings.play_hl_only && hl.is_some() {
            format!("⚡ {}", fmt_time(dur))
        } else {
            fmt_time(dur)
        };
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
    let bar = egui::Rect::from_center_size(inner.center(), egui::vec2(inner.width() * 0.7, 6.0));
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
        inner.center(),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(11.5),
        TEXT_DIM,
    );
}
