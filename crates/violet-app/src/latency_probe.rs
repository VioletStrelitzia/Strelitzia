//! Explicit Linux lab build only. Exercise one private synthetic window.
//! Never inject system keys or drive the desktop's focused application.
use super::*;
use gpui::{EntityInputHandler, InputEvent, ScrollDelta, ScrollEvent, point};

pub(super) fn start(w: &mut Window, cx: &mut Context<Violet>) {
    if std::env::var_os("VIOLET_WAYLAND_PROBE").is_none() {
        return;
    }
    let Some(home) = std::env::var_os("HOME") else {
        return;
    };
    let home = PathBuf::from(home);
    if !home
        .file_name()
        .is_some_and(|n| n.to_string_lossy().starts_with("strelitzia-surface-"))
    {
        return;
    }
    let note = home.join("surface.md");
    let clock = cx.background_executor().clone();
    cx.spawn_in(w, async move |this, cx| {
        clock.timer(Duration::from_millis(700)).await;
        for step in 0..40 {
            // The first 24 are isolated events, the last 16 stress the frame
            // callback and demonstrate the cost of idle resubmission.
            let delay = if step > 24 { 8 } else { 70 + step * 11 % 17 };
            clock.timer(Duration::from_millis(delay)).await;
            let result = cx.update(|w, app| {
                let ready = this
                    .update(app, |v, _| {
                        v.docs.len() == 1
                            && v.panes.len() == 1
                            && v.pane().path == note
                            && v.current().parsed != 0
                            && v.ime.is_none()
                            && v.dialog.is_none()
                            && v.palette.is_none()
                            && v.writable()
                    })
                    .unwrap_or(false);
                if !ready {
                    return false;
                }
                tracing::info!(step, "surface input");
                if step < 12 {
                    let _ = this.update(app, |v, cx| v.replace_text_in_range(None, "m", w, cx));
                } else {
                    let dy = if (18..24).contains(&step) { 84. } else { -84. };
                    let position = point(
                        w.viewport_size().width * 0.55,
                        w.viewport_size().height * 0.5,
                    );
                    w.dispatch_event(
                        ScrollEvent {
                            delta: ScrollDelta::Pixels(point(px(0.), px(dy))),
                            position,
                            ..Default::default()
                        }
                        .to_platform_input(),
                        app,
                    );
                }
                true
            });
            if !matches!(result, Ok(true)) {
                break;
            }
        }
        clock.timer(Duration::from_millis(1150)).await;
        let _ = cx.update(|_, app| app.quit());
    })
    .detach();
}
