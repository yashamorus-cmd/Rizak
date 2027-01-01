#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod app;
mod arrays;
mod autosave;
mod canvas;
mod commands;
mod contour;
mod cutting;
mod desk;
mod dialogs;
mod en_window;
mod en_work;
#[cfg(test)]
mod draw_tests;
mod export;
mod gpu;
mod help;
mod icons;
mod jobs;
mod language;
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
mod recent;
mod scene;
mod settings;
mod startup;
#[cfg(debug_assertions)]
mod script;
mod tabs;
#[cfg(test)]
mod testing;
mod text;
mod textbox;
mod theme;
mod tools;
mod window;

fn main() -> std::process::ExitCode {
    startup::run(std::env::args_os().nth(1).map(Into::into))
}
