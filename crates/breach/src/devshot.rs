//! Dev-only screenshot mode: `BREACH_SCREENSHOT=out.png [BREACH_SCREEN=library|list|trophies|controls|settings]`
//! waits for the library and art to load, saves a PNG of the window and quits.
//! `BREACH_SETTINGS_PAGE=<n>` picks a Settings page; `BREACH_SETTINGS_GAME=<titleId>`
//! opens that game's overrides once the library has loaded.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::app::{BreachApp, LibraryView, Screen};

pub struct DevShot {
    out: PathBuf,
    screen: String,
    started: Instant,
    requested: bool,
    /// `BREACH_AUTOPLAY=1`: press Play on the selected game once the runtime is ready.
    pub autoplay: bool,
    /// Title id whose Settings overrides to open once scanned.
    pub settings_game: Option<String>,
}

fn wait() -> Duration {
    let secs = std::env::var("BREACH_SCREENSHOT_AFTER")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(8);
    Duration::from_secs(secs)
}

impl DevShot {
    pub fn from_env() -> Option<Self> {
        let out = std::env::var_os("BREACH_SCREENSHOT")?;
        Some(Self {
            out: PathBuf::from(out),
            screen: std::env::var("BREACH_SCREEN").unwrap_or_else(|_| "library".into()),
            started: Instant::now(),
            requested: false,
            autoplay: std::env::var_os("BREACH_AUTOPLAY").is_some(),
            settings_game: std::env::var("BREACH_SETTINGS_GAME").ok(),
        })
    }

    pub fn apply(&self, app: &mut BreachApp) {
        match self.screen.as_str() {
            "list" => app.view = LibraryView::List,
            "shelf" | "library" => app.view = LibraryView::Shelf,
            "trophies" => app.screen = Screen::Trophies,
            "controls" => app.screen = Screen::Controls,
            "controls-pad" => {
                app.screen = Screen::Controls;
                app.controls.show_pad_tab();
            }
            "settings" => app.screen = Screen::Settings,
            other => tracing::warn!("unknown BREACH_SCREEN {other}"),
        }
        if let Some(page) = std::env::var("BREACH_SETTINGS_PAGE")
            .ok()
            .and_then(|s| s.parse().ok())
            .and_then(crate::screens::settings::Page::from_index)
        {
            app.settings_page = page;
        }
    }

    pub fn tick(&mut self, ctx: &egui::Context) {
        if !self.requested && self.started.elapsed() >= wait() {
            self.requested = true;
            let out = self.out.clone();
            let ctx2 = ctx.clone();
            ctx.request_screenshot(move |img| {
                let [w, h] = img.size;
                let bytes: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
                match image::RgbaImage::from_raw(w as u32, h as u32, bytes).map(|b| b.save(&out)) {
                    Some(Ok(())) => tracing::info!("saved screenshot to {}", out.display()),
                    Some(Err(e)) => tracing::error!("saving screenshot: {e}"),
                    None => tracing::error!("screenshot had an unexpected size"),
                }
                ctx2.send_viewport_cmd(egui::ViewportCommand::Close);
            });
        }
        ctx.request_repaint_after(Duration::from_millis(100));
    }
}
