use crate::{app::App, icons, theme::*};
use eframe::egui::{ViewportCommand as Cmd, *};

#[derive(Default)]
pub struct Mini {
    pub active: bool,
    #[cfg(windows)]
    clipped: Option<(i32, i32, i32, i32)>,
    full: Option<(Rect, bool)>,
    position: Option<Pos2>,
}
impl Mini {
    pub fn enter(&mut self, ctx: &Context) {
        if self.active {
            return;
        }
        self.active = true;
        self.full = ctx.input(|i| {
            i.viewport()
                .outer_rect
                .map(|r| (r, i.viewport().maximized.unwrap_or(false)))
        });
        let size = vec2(300., 100.);
        ctx.send_viewport_cmd(Cmd::Maximized(false));
        ctx.send_viewport_cmd(Cmd::MinInnerSize(size));
        ctx.send_viewport_cmd(Cmd::InnerSize(size));
        ctx.send_viewport_cmd(Cmd::Resizable(false));
        if let Some(pos) = self
            .position
            .or_else(|| self.full.map(|(r, _)| r.min + vec2(18., 18.)))
        {
            ctx.send_viewport_cmd(Cmd::OuterPosition(pos));
        }
        ctx.send_viewport_cmd(Cmd::WindowLevel(WindowLevel::AlwaysOnTop));
        ctx.request_repaint();
    }
    fn expand(&mut self, ctx: &Context) {
        self.active = false;
        self.position = ctx.input(|i| i.viewport().outer_rect.map(|r| r.min));
        ctx.send_viewport_cmd(Cmd::WindowLevel(WindowLevel::Normal));
        ctx.send_viewport_cmd(Cmd::Resizable(true));
        ctx.send_viewport_cmd(Cmd::MinInnerSize(vec2(920., 620.)));
        let size = self
            .full
            .filter(|(_, max)| !*max)
            .map_or(vec2(1200., 844.), |(r, _)| r.size());
        ctx.send_viewport_cmd(Cmd::InnerSize(size));
        if let Some((r, max)) = self.full {
            ctx.send_viewport_cmd(Cmd::OuterPosition(r.min));
            if max {
                ctx.send_viewport_cmd(Cmd::Maximized(true));
            }
        }
        ctx.request_repaint();
    }
}

pub fn show(app: &mut App, ui: &mut Ui) {
    let r = ui.max_rect();
    let p = ui.painter().clone();
    p.rect_filled(r, 24, Color32::from_rgb(35, 24, 58));
    let at = |x, y| r.min + vec2(x, y);
    let drag = ui.interact(
        Rect::from_min_max(at(0., 0.), at(228., 41.)),
        Id::unique("move-mini"),
        Sense::drag(),
    );
    if drag.drag_started() {
        ui.ctx().send_viewport_cmd(Cmd::StartDrag);
    }
    let track = app.now_playing.and_then(|id| app.lib.track(id));
    let dur = track.map_or(0., |t| t.duration);
    let pos = app.position_abs().unwrap_or_default();
    crate::ui::draw_truncated(
        &p,
        at(15., 20.),
        Align2::LEFT_CENTER,
        track.map_or("PurplePlay", |t| &t.title),
        bold(15.),
        TEXT,
        207.,
    );
    let rail = Rect::from_min_max(at(16., 45.), at(284., 49.));
    p.rect_filled(rail, 2, white(50));
    let x = rail.left() + rail.width() * (pos / dur.max(0.01)).clamp(0., 1.);
    p.rect_filled(rail.with_max_x(x), 2, ACCENT_BRIGHT);
    p.circle_filled(pos2(x, rail.center().y), 4., TEXT);
    let seek = ui.interact(
        rail.expand(6.),
        Id::unique("mini-seek"),
        Sense::click_and_drag(),
    );
    if seek.clicked() || seek.dragged() {
        if let Some(pt) = seek.interact_pointer_pos() {
            app.seek_abs(dur * ((pt.x - rail.left()) / rail.width()).clamp(0., 1.));
        }
    }
    for (x, t) in [(39., pos), (261., dur)] {
        p.text(
            at(x, 74.),
            Align2::CENTER_CENTER,
            fmt_time(t),
            FontId::proportional(12.),
            TEXT_DIM,
        );
    }
    for (i, (name, x, y)) in [
        ("expand", 243., 20.),
        ("hide", 275., 20.),
        ("previous", 104., 74.),
        ("toggle", 150., 74.),
        ("next", 196., 74.),
    ]
    .into_iter()
    .enumerate()
    {
        let b = Rect::from_center_size(at(x, y), Vec2::splat(if i == 3 { 36. } else { 30. }));
        let resp = ui
            .interact(b, Id::unique(name), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        app.probe(name, b);
        if resp.hovered() {
            p.circle_filled(b.center(), 15., white(25));
        }
        match i {
            0 => {
                let icon = b.shrink(9.);
                let st = Stroke::new(1.6, TEXT);
                p.line_segment([icon.left_bottom(), icon.right_top()], st);
                p.line_segment([icon.right_top(), icon.right_top() - vec2(8., 0.)], st);
                p.line_segment([icon.right_top(), icon.right_top() + vec2(0., 8.)], st);
                if resp.clicked() {
                    app.mini.expand(ui.ctx());
                }
            }
            1 => {
                icons::close(&p, b.shrink(5.), TEXT);
                if resp.clicked() {
                    if app.tray.is_some() {
                        crate::tray::hide_window(ui.ctx());
                    } else {
                        ui.ctx().send_viewport_cmd(Cmd::Minimized(true));
                    }
                }
            }
            3 => {
                p.circle_filled(
                    b.center(),
                    18.,
                    if resp.hovered() { TEXT } else { ACCENT_BRIGHT },
                );
                if app.engine.as_ref().is_some_and(|e| !e.paused()) || app.play_target.is_some() {
                    icons::pause(&p, b.shrink(6.), BG);
                } else {
                    icons::play(&p, b.shrink(6.), BG);
                }
                if resp.clicked() {
                    app.toggle_play();
                }
            }
            _ => {
                icons::skip(&p, b, TEXT, i == 4);
                if resp.clicked() {
                    if i == 4 {
                        app.next_track(true)
                    } else {
                        app.previous_item()
                    }
                }
            }
        }
    }
}

// На Windows DWM добавляет рамку и тень даже окну без заголовка.
// Регион ограничивает также область попадания мыши в углах.
#[cfg(windows)]
impl Mini {
    pub fn sync_frame(&mut self, frame: &eframe::Frame, scale: f32) {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        use windows_sys::Win32::{
            Foundation::{POINT, RECT},
            Graphics::{
                Dwm::{
                    DwmSetWindowAttribute, DWMNCRP_DISABLED, DWMNCRP_USEWINDOWSTYLE,
                    DWMWA_BORDER_COLOR, DWMWA_COLOR_DEFAULT, DWMWA_COLOR_NONE,
                    DWMWA_NCRENDERING_POLICY,
                },
                Gdi::{ClientToScreen, CreateRoundRectRgn, DeleteObject, SetWindowRgn},
            },
            UI::WindowsAndMessaging::GetWindowRect,
        };
        if !self.active && self.clipped.is_none() {
            return;
        }
        let Ok(handle) = frame.window_handle() else {
            return;
        };
        let RawWindowHandle::Win32(win) = handle.as_raw() else {
            return;
        };
        let hwnd = win.hwnd.get() as *mut std::ffi::c_void;
        // HWND заимствован у текущего кадра, вызовы выполняются в потоке окна.
        unsafe {
            let mut rect: RECT = std::mem::zeroed();
            if GetWindowRect(hwnd, &mut rect) == 0 {
                return;
            }
            // winit оставляет сверху пиксель вне клиентской области для тени.
            // Обрезаем только системный отступ, не затрагивая содержимое.
            let mut origin = POINT { x: 0, y: 0 };
            if ClientToScreen(hwnd, &mut origin) == 0 {
                return;
            }
            let top = (origin.y - rect.top).max(0);
            let key = (
                rect.right - rect.left,
                rect.bottom - rect.top,
                (48. * scale).round() as i32,
                top,
            );
            if self.active && self.clipped == Some(key) {
                return;
            }
            let policy = if self.active {
                DWMNCRP_DISABLED
            } else {
                DWMNCRP_USEWINDOWSTYLE
            };
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_NCRENDERING_POLICY as u32,
                (&policy as *const i32).cast(),
                std::mem::size_of_val(&policy) as u32,
            );
            let border = if self.active {
                DWMWA_COLOR_NONE
            } else {
                DWMWA_COLOR_DEFAULT
            };
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_BORDER_COLOR as u32,
                (&border as *const u32).cast(),
                std::mem::size_of_val(&border) as u32,
            );
            if self.active {
                let region = CreateRoundRectRgn(0, top, key.0 + 1, key.1 + 1, key.2, key.2);
                if region.is_null() {
                    return;
                }
                // При успехе Windows принимает владение HRGN.
                if SetWindowRgn(hwnd, region, 1) == 0 {
                    DeleteObject(region);
                } else {
                    self.clipped = Some(key);
                }
            } else if SetWindowRgn(hwnd, std::ptr::null_mut(), 1) != 0 {
                self.clipped = None;
            }
        }
    }
}
