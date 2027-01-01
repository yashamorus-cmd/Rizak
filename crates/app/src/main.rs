#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod app;
mod arrays;
mod canvas;
mod commands;
mod contour;
mod cutting;
mod desk;
mod dialogs;
#[cfg(test)]
mod draw_tests;
mod export;
mod gpu;
mod icons;
mod jobs;
mod layers;
mod leads;
mod machine;
mod materials;
mod nesting;
#[cfg(test)]
mod node_tests;
mod opened;
mod pages;
#[cfg(test)]
mod panel_tests;
mod panels;
mod preview;
mod props;
mod scene;
#[cfg(debug_assertions)]
mod script;
mod tabs;
#[cfg(test)]
mod testing;
mod text;
mod textbox;
mod theme;
mod tools;

use eframe::egui;

fn main() -> eframe::Result {
    let file = std::env::args_os().nth(1).map(Into::into);
    #[allow(unused_mut)]
    let mut options = eframe::NativeOptions {
        renderer: eframe::Renderer::Glow,
        multisampling: 4,
        viewport: egui::ViewportBuilder::default().with_title("Rizak").with_app_id("rizak").with_inner_size([1280.0, 800.0]).with_min_inner_size([760.0, 480.0]),
        ..Default::default()
    };
    #[cfg(debug_assertions)]
    if std::env::var_os("RIZAK_NO_VSYNC").is_some() {
        options.glow_options.vsync = false; // для вимірювання швидкості
    }
    eframe::run_native("rizak", options, Box::new(|cc| Ok(Box::new(app::App::new(&cc.egui_ctx, file).remember(desk::settings_file())))))
}
