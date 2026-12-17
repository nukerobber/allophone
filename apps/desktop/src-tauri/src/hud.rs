use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::Duration;

use allophone_protocol::{HudKind, HudNotification};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition};

/// Monotonic generation counter so rapid successive HUD notifications cancel stale auto-hide timers.
static HUD_GENERATION: AtomicU64 = AtomicU64::new(0);

/// Configure the `"hud"` window as transparent, click-through, non-focusable,
/// and parked neatly in the bottom-right corner of the primary monitor work area.
pub fn configure_hud_window(app: &AppHandle) {
    let Some(win) = app.get_webview_window("hud") else {
        return;
    };
    let _ = win.set_ignore_cursor_events(true);
    let _ = win.set_focusable(false);
    let _ = win.set_always_on_top(true);
    position_hud_bottom_right(&win);
    let _ = win.hide();
}

/// Hide the HUD immediately and invalidate any pending auto-hide timer.
pub fn hide_hud(app: &AppHandle) {
    HUD_GENERATION.fetch_add(1, Ordering::SeqCst);
    if let Some(win) = app.get_webview_window("hud") {
        let _ = win.hide();
    }
}

/// Emit a HUD/audio notification event, show the non-focusable HUD pill (if enabled),
/// and schedule a generation-checked auto-hide timer when appropriate.
pub fn dispatch_hud_notification(
    app: &AppHandle,
    hud_enabled: bool,
    notification: HudNotification,
) {
    // Always emit `hud-event` so the main window can play optional audio cues even if visual HUD is off.
    let _ = app.emit("hud-event", &notification);

    if !hud_enabled {
        hide_hud(app);
        return;
    }

    let gen = HUD_GENERATION.fetch_add(1, Ordering::SeqCst) + 1;

    if let Some(win) = app.get_webview_window("hud") {
        let _ = win.set_ignore_cursor_events(true);
        let _ = win.set_focusable(false);
        position_hud_bottom_right(&win);
        let _ = win.show();
    }

    // Keep HUD visible throughout a pending confirmation until confirmed/cancelled/timed out.
    if notification.kind != HudKind::WaitingConfirm && notification.auto_hide_ms > 0 {
        let app_clone = app.clone();
        let delay = Duration::from_millis(notification.auto_hide_ms);
        thread::spawn(move || {
            thread::sleep(delay);
            if HUD_GENERATION.load(Ordering::SeqCst) == gen {
                if let Some(win) = app_clone.get_webview_window("hud") {
                    let _ = win.hide();
                }
            }
        });
    }
}

fn position_hud_bottom_right(win: &tauri::WebviewWindow) {
    if let Ok(Some(monitor)) = win.primary_monitor() {
        let work = monitor.work_area();
        let scale = monitor.scale_factor();
        let hud_w = (390.0 * scale).round() as i32;
        let hud_h = (118.0 * scale).round() as i32;
        let margin = (20.0 * scale).round() as i32;

        let x = work.position.x + work.size.width as i32 - hud_w - margin;
        let y = work.position.y + work.size.height as i32 - hud_h - margin;
        let _ = win.set_position(PhysicalPosition::new(x.max(0), y.max(0)));
    }
}
