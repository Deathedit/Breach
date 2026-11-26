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

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Breach")
            .with_app_id("breach")
            .with_inner_size(theme::DEFAULT_WINDOW)
            .with_min_inner_size(theme::MIN_WINDOW),
        ..Default::default()
    };
    eframe::run_native(
        "Breach",
        options,
        Box::new(|cc| Ok(Box::new(app::BreachApp::new(cc)))),
    )
}
