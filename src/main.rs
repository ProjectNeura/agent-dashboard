#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

use agent_dashboard::app::{AgentDashboardApp, LaunchOptions, display_position};
use eframe::egui;

fn main() -> eframe::Result {
    let launch = LaunchOptions::from_env();
    let inner_size = launch.size.unwrap_or([1440.0, 900.0]);
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Agent Dashboard")
        .with_fullscreen(!launch.windowed)
        .with_visible(true)
        .with_inner_size(inner_size)
        .with_min_inner_size([780.0, 360.0]);
    if launch.screen > 1
        && let Some(position) = display_position(launch.screen)
    {
        viewport = viewport.with_position(position);
    }

    let native_options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "Agent Dashboard",
        native_options,
        Box::new(move |cc| Ok(Box::new(AgentDashboardApp::new(cc, launch)))),
    )
}
