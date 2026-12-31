//! Скрытие в системный трей вместо выхода, single-instance и возврат окна.
//!
//! Windows/macOS: иконка в трее (крейт `tray-icon`) с меню
//! «Показать / Выход»; клик по иконке возвращает окно.
//! Linux: иконке трея нужен GTK — здесь окно просто скрывается,
//! а вернуть его можно повторным запуском приложения (single-instance).
//!
//! Важно: когда окно скрыто, цикл отрисовки egui спит. Поэтому все
//! внешние события (клик по трею, повторный запуск .exe) обрабатываются
//! в фоновых потоках, которые будят UI через `Context::request_repaint()`.

use eframe::egui;

pub struct Tray {
    /// Пришло событие меню трея: Some(true) = показать, Some(false) = выход.
    pub pending: std::sync::mpsc::Receiver<TrayAction>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
#[allow(dead_code)] // на Linux варианты приходят только из внешних событий
pub enum TrayAction {
    Show,
    Quit,
}

/// Создать трей (если поддерживается) и вернуть канал действий меню.
///
/// `ctx` нужен, чтобы клик по иконке/меню разбудил спящий цикл egui,
/// даже если окно свёрнуто в трей.
pub fn create(_icon_rgba: &[u8], _w: u32, _h: u32, _ctx: &egui::Context) -> Option<Tray> {
    create_impl(_icon_rgba, _w, _h, _ctx)
}

/// Спрятать окно приложения в трей.
pub fn hide_window(ctx: &egui::Context) {
    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
}

/// Показать окно и перевести его на передний план.
pub fn show_window(ctx: &egui::Context) {
    // На Windows дополнительно показываем окно напрямую через Win32:
    // скрытый цикл egui может не проснуться от request_repaint, и тогда
    // отложенные ViewportCommand не будут обработаны.
    restore_window_native();
    // Порядок важен: сначала показать, снять сворачивание, затем забрать
    // фокус (winit фокусирует только видимое не свёрнутое окно).
    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    // Разбудить скрытое окно, чтобы egui применил команды выше и обновил
    // своё внутреннее состояние видимости.
    ctx.request_repaint();
}

/// Немедленно показать и поднять главное окно средствами Windows.
#[cfg(target_os = "windows")]
fn restore_window_native() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, FindWindowW, IsIconic, SetForegroundWindow, ShowWindow, SW_RESTORE,
        SW_SHOW,
    };

    let title: Vec<u16> = "PurplePlay\0".encode_utf16().collect();
    let hwnd = unsafe { FindWindowW(std::ptr::null(), title.as_ptr()) };
    if hwnd.is_null() {
        return;
    }
    unsafe {
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_RESTORE);
        } else {
            ShowWindow(hwnd, SW_SHOW);
        }
        BringWindowToTop(hwnd);
        SetForegroundWindow(hwnd);
    }
}

#[cfg(not(target_os = "windows"))]
fn restore_window_native() {}

// ------------------------------------------------------------------
// Windows / macOS — полноценная иконка трея
// ------------------------------------------------------------------
#[cfg(any(target_os = "windows", target_os = "macos"))]
fn create_impl(rgba: &[u8], w: u32, h: u32, ctx: &egui::Context) -> Option<Tray> {
    use std::sync::mpsc;

    use tray_icon::menu::{Menu, MenuItem};

    let icon = tray_icon::Icon::from_rgba(rgba.to_vec(), w, h).ok()?;

    let (tx, rx) = mpsc::channel::<TrayAction>();
    let tx_menu = tx.clone();

    let show = MenuItem::with_id("show", "Показать PurplePlay", true, None);
    let quit = MenuItem::with_id("quit", "Выход", true, None);

    let menu = Menu::new();
    let _ = menu.append_items(&[&show, &quit]);

    let tray = tray_icon::TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip("PurplePlay")
        .with_icon(icon)
        .build()
        .ok()?;

    // Обработчик кликов по пунктам меню — в фоне.
    let menu_channel = tray_icon::menu::MenuEvent::receiver();
    let ctx_menu_show = ctx.clone();
    let ctx_menu_quit = ctx.clone();
    std::thread::spawn(move || {
        for ev in menu_channel.iter() {
            match ev.id().as_ref() {
                "show" => {
                    // Показываем сразу из фонового потока и будим UI.
                    show_window(&ctx_menu_show);
                    let _ = tx_menu.send(TrayAction::Show);
                }
                "quit" => {
                    let _ = tx_menu.send(TrayAction::Quit);
                    ctx_menu_quit.request_repaint();
                }
                _ => {}
            }
        }
    });

    // Клик по самой иконке — показать окно (LeftClick в tray-icon).
    let tray_channel = tray_icon::TrayIconEvent::receiver();
    let ctx_tray = ctx.clone();
    std::thread::spawn(move || {
        for ev in tray_channel.iter() {
            if let tray_icon::TrayIconEvent::Click {
                button,
                button_state,
                ..
            } = ev
            {
                // Реагируем на отпускание: нажатие и отпускание приходят
                // двумя событиями Click, иначе окно восстанавливалось бы дважды.
                if button == tray_icon::MouseButton::Left
                    && button_state == tray_icon::MouseButtonState::Up
                {
                    show_window(&ctx_tray);
                    let _ = tx.send(TrayAction::Show);
                }
            }
        }
    });

    std::mem::forget(tray); // живёт до конца процесса
    Some(Tray { pending: rx })
}

// ------------------------------------------------------------------
// Linux — трей без GTK: окно скрывается, возвращается повторным запуском
// ------------------------------------------------------------------
#[cfg(target_os = "linux")]
fn create_impl(_icon_rgba: &[u8], _w: u32, _h: u32, _ctx: &egui::Context) -> Option<Tray> {
    use std::sync::mpsc;

    let (_tx, rx) = mpsc::channel::<TrayAction>();
    Some(Tray { pending: rx })
}

// ------------------------------------------------------------------
// Single-instance
// ------------------------------------------------------------------

const LOCK_DIR: &str = "purpleplay";

fn show_path() -> std::path::PathBuf {
    std::env::temp_dir().join(LOCK_DIR).join("show")
}

/// Попросить уже запущенный экземпляр показать окно.
fn signal_existing_instance() {
    let dir = std::env::temp_dir().join(LOCK_DIR);
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(show_path(), b"1");
}

#[cfg(target_os = "windows")]
mod win_mutex {
    use std::sync::atomic::{AtomicIsize, Ordering};

    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS};
    use windows_sys::Win32::System::Threading::CreateMutexW;

    static HANDLE: AtomicIsize = AtomicIsize::new(0);

    /// Именованный мьютекс жив, пока жив его процесс (ОС освобождает его
    /// при завершении, в том числе при kill). Никаких «протухших» файлов
    /// блокировки и гонок с heartbeat нет.
    pub fn acquire() -> bool {
        let name: Vec<u16> = "Local\\PurplePlay_SingleInstance\0".encode_utf16().collect();
        let h = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
        if h.is_null() {
            return true; // не удалось создать — не мешаем запуску
        }
        let already = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
        if already {
            unsafe { CloseHandle(h) };
            false
        } else {
            // Держим handle до конца жизни процесса.
            HANDLE.store(h as isize, Ordering::SeqCst);
            true
        }
    }
}

/// Взять single-instance lock. `false` — приложение уже запущено,
/// существующему экземпляру отправлен запрос «показать окно».
#[cfg(target_os = "windows")]
pub fn try_take_single_instance() -> bool {
    if win_mutex::acquire() {
        true
    } else {
        signal_existing_instance();
        // Второй процесс — самый свежий получатель пользовательского
        // действия (запуск .exe), поэтому ему проще поднять окно на передний
        // план; watcher основного экземпляра сделает это же как страховка.
        restore_window_native();
        false
    }
}

#[cfg(not(target_os = "windows"))]
fn lock_path() -> std::path::PathBuf {
    std::env::temp_dir().join(LOCK_DIR).join("instance.lock")
}

/// Жив ли владелец lock: heartbeat-файл обновляется фоновым потоком;
/// протух (30 c без обновлений) — владелец мёртв/завершился.
#[cfg(not(target_os = "windows"))]
fn lock_alive(p: &std::path::Path) -> bool {
    match std::fs::metadata(p).and_then(|m| m.modified()) {
        Ok(t) => t.elapsed().map(|e| e.as_secs() < 30).unwrap_or(false),
        Err(_) => false,
    }
}

#[cfg(not(target_os = "windows"))]
fn write_lock() {
    use std::io::Write;

    if let Ok(mut f) = std::fs::File::create(lock_path()) {
        let _ = writeln!(f, "{}", std::process::id());
    }
}

#[cfg(not(target_os = "windows"))]
pub fn try_take_single_instance() -> bool {
    let lock = lock_path();

    if lock.exists() && lock_alive(&lock) {
        // живой экземпляр уже работает — просим его показать окно
        signal_existing_instance();
        return false;
    }
    // мы первые (или прошлый владелец мёртв) — забираем lock
    write_lock();
    // Heartbeat в фоне, а не в кадре UI: скрытое окно не перерисовывается,
    // и раньше lock «протухал» через 30 секунд простоя в трее.
    std::thread::spawn(|| loop {
        std::thread::sleep(std::time::Duration::from_secs(5));
        write_lock();
    });
    true
}

/// Освободить single-instance lock при штатном выходе.
#[cfg(not(target_os = "windows"))]
pub fn release_single_instance() {
    let _ = std::fs::remove_file(lock_path());
}

/// На Windows мьютекс освобождает сама ОС при завершении процесса.
#[cfg(target_os = "windows")]
pub fn release_single_instance() {}

/// Фоновый наблюдатель за запросом «показать окно» от второго экземпляра.
///
/// Работает независимо от кадров egui, поэтому скрытое в трее окно
/// восстанавливается, даже если сейчас ничего не проигрывается и UI спит.
pub fn spawn_restore_watcher(ctx: &egui::Context) {
    let ctx = ctx.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_millis(200));
        let p = show_path();
        if p.exists() {
            let _ = std::fs::remove_file(&p);
            show_window(&ctx);
        }
    });
}
