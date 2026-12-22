//! Tetrachrome — упаковщик каналов текстур для игровых художников.

// В релизе не поднимаем консольное окно.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod atlas;
mod batch;
mod icon;
mod lang;
mod model;
mod naming;
mod pack;
mod platform;
mod presets;
mod settings;
mod source;
mod ui;
mod updates;
use anvil_gpui::{
    bootstrap::{self, WindowConfig},
    gpui::AppContext,
};
fn main() {
    anvil_update::cleanup();
    let mut app = app::App::new();
    let files: Vec<_> = std::env::args_os().skip(1).map(Into::into).collect();
    if !files.is_empty() {
        app.open_paths(files);
    }
    let config = WindowConfig {
        width: 1480.,
        height: 920.,
        min_width: 1060.,
        min_height: 640.,
        client_chrome: false,
        ..WindowConfig::new("Tetrachrome")
    };
    bootstrap::run_with(config, ui::kit(&app), move |_, window, cx| cx.new(|cx| ui::Desktop::new(app, window, cx)));
}
