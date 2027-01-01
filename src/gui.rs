mod audio;
pub mod bindings;
pub mod bindings_manage;
pub mod explore_ctrl;
pub mod explore_item;
pub mod explore_prep;
pub mod explore_sync;
pub mod home_ctrl;
pub mod manage_ctrl;
pub mod mine_prep;
pub mod mining_ctrl;
pub mod mining_media;
pub mod nadeshiko_ctrl;
pub mod progress;
pub mod queue_build;
pub mod queue_ctrl;
pub mod settings_ctrl;
pub mod state;

use anyhow::Result;
use slint::ComponentHandle;
use std::sync::{Arc, Mutex};

use crate::config::AppConfig;
use crate::ui_types::MainWindow;
pub use state::LaunchMode;
use state::{
    GuiState, SharedState, VIEW_BUNDLES, VIEW_EXPLORE, VIEW_HOME, VIEW_MINE, VIEW_QUEUE,
    VIEW_REPORTS, VIEW_SETTINGS, VIEW_VOCAB,
};

/// Launch the Slint desktop GUI on the current thread.
pub fn run_gui(mode: LaunchMode, runtime: tokio::runtime::Handle) -> Result<()> {
    let cfg = AppConfig::load()?;
    let state: SharedState = Arc::new(Mutex::new(GuiState::new(runtime, cfg)));
    let ui = MainWindow::new().map_err(|e| anyhow::anyhow!("Failed to initialize GUI: {e}"))?;

    bindings::bind_all(&ui, &state);
    home_ctrl::refresh_home_stats(&ui, &state);
    apply_launch_mode(&ui, &state, mode);

    let result = ui.run();
    if let Ok(mut g) = state.lock() {
        g.audio.stop();
    }
    result.map_err(|e| anyhow::anyhow!("GUI runtime error: {e}"))
}

fn apply_launch_mode(ui: &MainWindow, state: &SharedState, mode: LaunchMode) {
    match mode {
        LaunchMode::Home => ui.set_active_view(VIEW_HOME),
        LaunchMode::Mine(paths) if !paths.is_empty() => {
            home_ctrl::load_inputs_for_mine(ui, state, paths);
        }
        LaunchMode::Mine(_) => ui.set_active_view(VIEW_MINE),
        LaunchMode::Explore(paths) if !paths.is_empty() => {
            home_ctrl::load_inputs_for_explore(ui, state, paths);
        }
        LaunchMode::Explore(_) => ui.set_active_view(VIEW_EXPLORE),
        LaunchMode::Queue => {
            ui.set_active_view(VIEW_QUEUE);
            queue_ctrl::refresh_queue(ui, state);
        }
        LaunchMode::Bundles => {
            ui.set_active_view(VIEW_BUNDLES);
            manage_ctrl::refresh_bundles(ui, state);
        }
        LaunchMode::Reports => {
            ui.set_active_view(VIEW_REPORTS);
            manage_ctrl::refresh_reports(ui, state);
        }
        LaunchMode::Vocab(m) => {
            ui.set_active_view(VIEW_VOCAB);
            settings_ctrl::refresh_vocab(ui, state, m);
        }
        LaunchMode::Settings => {
            ui.set_active_view(VIEW_SETTINGS);
            settings_ctrl::load_settings_into_ui(ui, state);
        }
    }
}
