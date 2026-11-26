//! Breach: a desktop frontend for the KytyPS5 emulator.

mod app;
mod art;
mod cache;
mod devshot;
mod jobs;
mod screens;
mod theme;
mod trophy_data;
mod widgets;

fn main() -> eframe::Result {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,wgpu=warn,naga=warn,eframe=warn,egui_wgpu=warn".into()),
        )
        .init();

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Breach")
        .with_app_id("breach")
        .with_inner_size(theme::DEFAULT_WINDOW)
        .with_min_inner_size(theme::MIN_WINDOW);
    if let Some(icon) = window_icon() {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "Breach",
        options,
        Box::new(|cc| Ok(Box::new(app::BreachApp::new(cc)))),
    )
}

/// `assets/breach.png` (256 px, rendered from `assets/breach.svg`). On Wayland the
/// compositor takes the icon from the installed desktop file instead.
fn window_icon() -> Option<egui::IconData> {
    let img = image::load_from_memory_with_format(
        include_bytes!("../../../assets/breach.png"),
        image::ImageFormat::Png,
    )
    .ok()?
    .to_rgba8();
    Some(egui::IconData {
        width: img.width(),
        height: img.height(),
        rgba: img.into_raw(),
    })
}
