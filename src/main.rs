//! PurplePlay — музыкальный плеер: локальные файлы + SoundCloud,
//! плейлисты, «лучшая часть» трека, чёрно-фиолетовый интерфейс.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod analyze;
mod app;
mod decoder;
mod engine;
mod hls;
mod icons;
mod import;
mod library;
mod loader;
mod mini;
mod playerbar;
mod scclient;
mod theme;
mod titlebar;
mod tray;
mod ui;
mod waveform;

use eframe::egui;

fn main() -> eframe::Result<()> {
    // Повторный запуск: если приложение уже работает — показать его окно.
    // (в UI-тестовом режиме синглтон отключён — тесты запускают копии подряд)
    if std::env::var("PURPLEPLAY_UI_TEST").is_err() && !tray::try_take_single_instance() {
        return Ok(());
    }
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Glow,
        viewport: egui::ViewportBuilder::default()
            .with_decorations(false)
            .with_transparent(true)
            .with_has_shadow(false)
            .with_title("PurplePlay")
            .with_inner_size([1200.0, 844.0])
            .with_min_inner_size([920.0, 620.0])
            .with_icon(gen_icon()),
        ..Default::default()
    };
    eframe::run_native(
        "PurplePlay",
        options,
        Box::new(|cc| Ok(Box::new(app::App::new(cc)))),
    )
}

/// RGBA-иконка для трея (генерируется тем же кодом, что и иконка окна).
pub fn gen_tray_icon() -> (Vec<u8>, u32, u32) {
    let icon = gen_icon_sized(32);
    (icon.rgba, icon.width, icon.height)
}

/// Иконка окна, сгенерированная кодом: тёмно-фиолетовый круг с ⚡.
fn gen_icon() -> egui::IconData {
    gen_icon_sized(64)
}

fn gen_icon_sized(size: usize) -> egui::IconData {
    let s = size;
    let mut rgba = vec![0u8; s * s * 4];
    let c = (s as f32 - 1.0) / 2.0;
    let bolt = [
        (0.62, 0.06),
        (0.16, 0.56),
        (0.44, 0.56),
        (0.32, 0.94),
        (0.84, 0.42),
        (0.52, 0.42),
        (0.80, 0.06),
    ];
    let inside = |p: (f32, f32), poly: &[(f32, f32)]| -> bool {
        let (x, y) = p;
        let mut inside = false;
        let n = poly.len();
        let mut i = 0;
        let mut j = n - 1;
        while i < n {
            let (xi, yi) = poly[i];
            let (xj, yj) = poly[j];
            if ((yi > y) != (yj > y)) && (x < (xj - xi) * (y - yi) / (yj - yi) + xi) {
                inside = !inside;
            }
            j = i;
            i += 1;
        }
        inside
    };
    for y in 0..s {
        for x in 0..s {
            let px = x as f32 - c;
            let py = y as f32 - c;
            let dist = (px * px + py * py).sqrt();
            let mut col = [10u8, 7, 20, 0];
            if dist <= c - 1.0 {
                // радиальный градиент фона
                let t = dist / c;
                let r = 30.0 + (91.0 - 30.0) * t;
                let g = 16.0 + (33.0 - 16.0) * t;
                let b = 68.0 + (182.0 - 68.0) * t;
                col = [r as u8, g as u8, b as u8, 255];
            }
            let u = x as f32 / (s as f32);
            let v = y as f32 / (s as f32);
            if inside((u, v), &bolt) && dist <= c - 2.0 {
                col = [230, 215, 255, 255];
            }
            let i = (y * s + x) * 4;
            rgba[i] = col[0];
            rgba[i + 1] = col[1];
            rgba[i + 2] = col[2];
            rgba[i + 3] = col[3];
        }
    }
    egui::IconData {
        rgba,
        width: s as u32,
        height: s as u32,
    }
}
