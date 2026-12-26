use serde::Serialize;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewWindow};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PipStatus {
    pub is_pip: bool,
    pub click_through: bool,
}

#[derive(Default)]
pub struct PipController {
    inner: Mutex<PipInner>,
}

#[derive(Default)]
struct PipInner {
    is_pip: bool,
    click_through: bool,
    prev_pos: Option<(i32, i32)>,
    prev_size: Option<(u32, u32)>,
    prev_maximized: bool,
    prev_fullscreen: bool,
    pip_pos: Option<(i32, i32)>,
    pip_size: Option<(u32, u32)>,
}

impl PipController {
    pub fn status(&self) -> PipStatus {
        let g = self.inner.lock().expect("pip mutex poisoned");
        PipStatus {
            is_pip: g.is_pip,
            click_through: g.click_through,
        }
    }

    pub fn toggle_pip(&self, window: &WebviewWindow, enable: Option<bool>) -> Result<PipStatus, String> {
        let mut g = self.inner.lock().expect("pip mutex poisoned");
        let target = enable.unwrap_or(!g.is_pip);
        if target == g.is_pip {
            return Ok(PipStatus {
                is_pip: g.is_pip,
                click_through: g.click_through,
            });
        }

        if target {
            let was_fullscreen = window.is_fullscreen().unwrap_or(false);
            g.prev_fullscreen = was_fullscreen;
            if was_fullscreen {
                let _ = window.set_fullscreen(false);
            }
            let was_max = window.is_maximized().unwrap_or(false);
            g.prev_maximized = was_max;
            if was_max {
                let _ = window.unmaximize();
            }
            if let (Ok(pos), Ok(size)) = (window.outer_position(), window.outer_size()) {
                g.prev_pos = Some((pos.x, pos.y));
                g.prev_size = Some((size.width, size.height));
            }

            let (pw, ph) = g.pip_size.unwrap_or((480, 270));
            let _ = window.set_decorations(false);
            let _ = window.set_always_on_top(true);
            let _ = window.set_size(PhysicalSize::new(pw, ph));

            if let Some((px, py)) = g.pip_pos {
                let _ = window.set_position(PhysicalPosition::new(px, py));
            } else if let Ok(Some(monitor)) = window.current_monitor() {
                let msize = monitor.size();
                let mpos = monitor.position();
                let x = mpos.x + (msize.width as i32) - (pw as i32) - 24;
                let y = mpos.y + (msize.height as i32) - (ph as i32) - 64;
                let _ = window.set_position(PhysicalPosition::new(x, y));
            }

            g.is_pip = true;
        } else {
            if let (Ok(pos), Ok(size)) = (window.outer_position(), window.outer_size()) {
                g.pip_pos = Some((pos.x, pos.y));
                g.pip_size = Some((size.width, size.height));
            }
            g.click_through = false;
            let _ = window.set_ignore_cursor_events(false);
            let _ = window.set_always_on_top(false);
            let _ = window.set_decorations(false);

            if let Some((w, h)) = g.prev_size {
                let _ = window.set_size(PhysicalSize::new(w, h));
            }
            if let Some((x, y)) = g.prev_pos {
                let _ = window.set_position(PhysicalPosition::new(x, y));
            }
            if g.prev_maximized {
                let _ = window.maximize();
            }
            if g.prev_fullscreen {
                let _ = window.set_fullscreen(true);
            }
            g.is_pip = false;
        }

        let status = PipStatus {
            is_pip: g.is_pip,
            click_through: g.click_through,
        };
        let _ = window.emit("pip-status-changed", &status);
        Ok(status)
    }

    pub fn set_click_through(
        &self,
        window: &WebviewWindow,
        enable: Option<bool>,
    ) -> Result<PipStatus, String> {
        let mut g = self.inner.lock().expect("pip mutex poisoned");
        let target = enable.unwrap_or(!g.click_through);
        if target && !g.is_pip {
            return Err("Click-through is only available in PiP mode".to_string());
        }
        window
            .set_ignore_cursor_events(target)
            .map_err(|e| e.to_string())?;
        g.click_through = target;

        let status = PipStatus {
            is_pip: g.is_pip,
            click_through: g.click_through,
        };
        let _ = window.emit("pip-status-changed", &status);
        Ok(status)
    }

    pub fn resize_pip(&self, window: &WebviewWindow, width: u32) -> Result<(), String> {
        let mut g = self.inner.lock().expect("pip mutex poisoned");
        if !g.is_pip {
            return Ok(());
        }
        let clamped_w = width.clamp(320, 960);
        let h = ((clamped_w as f64) * 9.0 / 16.0).round() as u32;
        g.pip_size = Some((clamped_w, h));
        window
            .set_size(PhysicalSize::new(clamped_w, h))
            .map_err(|e| e.to_string())
    }
}

pub fn register_global_shortcuts(app: &AppHandle) {
    use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

    let pip_sc = Shortcut::new(Some(Modifiers::ALT | Modifiers::SHIFT), Code::KeyP);
    let click_sc = Shortcut::new(Some(Modifiers::ALT | Modifiers::SHIFT), Code::KeyC);
    let play_sc = Shortcut::new(Some(Modifiers::ALT | Modifiers::SHIFT), Code::Space);

    let plugin = tauri_plugin_global_shortcut::Builder::new()
        .with_handler(move |app, shortcut, event| {
            if event.state != ShortcutState::Pressed {
                return;
            }
            let Some(win) = app.get_webview_window("main") else {
                return;
            };
            if shortcut == &pip_sc {
                let ctrl = app.state::<PipController>();
                let _ = ctrl.toggle_pip(&win, None);
            } else if shortcut == &click_sc {
                let ctrl = app.state::<PipController>();
                let _ = ctrl.set_click_through(&win, None);
            } else if shortcut == &play_sc {
                let _ = win.emit("global-play-pause", ());
            }
        })
        .build();

    if let Err(e) = app.plugin(plugin) {
        tracing::warn!("Failed to initialize global shortcuts plugin: {}", e);
        return;
    }

    for sc in [pip_sc, click_sc, play_sc] {
        if let Err(e) = app.global_shortcut().register(sc) {
            tracing::warn!("Could not register global shortcut {:?}: {}", sc, e);
        }
    }
}
