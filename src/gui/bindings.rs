use std::sync::Arc;

use slint::{ComponentHandle, Image};

use crate::gui::state::{
    pick_media_dialog, SharedState, VIEW_BUNDLES, VIEW_DOCTOR, VIEW_HOME, VIEW_QUEUE, VIEW_REPORTS,
    VIEW_SETTINGS, VIEW_VOCAB,
};
use crate::gui::{
    explore_ctrl, home_ctrl, manage_ctrl, mining_ctrl, mining_media, nadeshiko_ctrl, queue_ctrl,
    settings_ctrl,
};
use crate::ui_types::MainWindow;

pub fn bind_all(ui: &MainWindow, state: &SharedState) {
    super::audio::bind_auto_audio(ui, state);
    bind_nav(ui, state);
    bind_home_actions(ui, state);
    bind_mining_actions(ui, state);
    bind_mining_extras(ui, state);
    bind_nadeshiko(ui, state);
    bind_explore(ui, state);
    bind_queue(ui, state);
    crate::gui::bindings_manage::bind_all(ui, state);
}

fn bind_nav(ui: &MainWindow, state: &SharedState) {
    let (weak, st) = (ui.as_weak(), Arc::clone(state));
    ui.on_nav_to(move |view| {
        let Some(win) = weak.upgrade() else {
            return;
        };
        super::audio::stop(&win, &st);
        if view != crate::gui::state::VIEW_MINE {
            win.set_nadeshiko_open(false);
            win.set_review_modal_open(false);
            if let Ok(mut g) = st.lock() {
                if let Some(tx) = g.review_sender.take() {
                    let _ = tx.send(None);
                }
            }
        }
        if view == VIEW_HOME {
            if let Ok(mut g) = st.lock() {
                g.release_heavy_state();
            }
            win.set_mine_has_card(false);
            win.set_mine_frame(Image::default());
            win.set_mine_has_frame(false);
            win.set_progress_label(String::new().into());
            home_ctrl::refresh_home_stats(&win, &st);
        }
        win.set_active_view(view);
        match view {
            VIEW_QUEUE => queue_ctrl::refresh_queue(&win, &st),
            VIEW_BUNDLES => manage_ctrl::refresh_bundles(&win, &st),
            VIEW_REPORTS => manage_ctrl::refresh_reports(&win, &st),
            VIEW_VOCAB => settings_ctrl::refresh_vocab(&win, &st, win.get_vocab_mode()),
            VIEW_SETTINGS => settings_ctrl::load_settings_into_ui(&win, &st),
            VIEW_DOCTOR => settings_ctrl::run_doctor_ui(&win, &st),
            _ => {}
        }
    });
}

fn bind_home_actions(ui: &MainWindow, state: &SharedState) {
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_pick_mine(move || {
        if let Some(win) = w.upgrade() {
            home_ctrl::load_inputs_for_mine(&win, &s, pick_media_dialog());
        }
    });
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_pick_explore(move || {
        if let Some(win) = w.upgrade() {
            home_ctrl::load_inputs_for_explore(&win, &s, pick_media_dialog());
        }
    });
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_run_sync(move || {
        if let Some(win) = w.upgrade() {
            home_ctrl::sync_anki_action(&win, &s);
        }
    });
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_check_update(move || {
        if let Some(win) = w.upgrade() {
            home_ctrl::check_update_action(&win, &s);
        }
    });
}

fn bind_mining_actions(ui: &MainWindow, state: &SharedState) {
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_mine_commit(move || {
        if let Some(win) = w.upgrade() {
            mining_ctrl::trigger_mine(&win, &s);
        }
    });
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_mine_known(move || {
        if let Some(win) = w.upgrade() {
            mining_ctrl::trigger_known(&win, &s);
        }
    });
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_mine_ignore(move || {
        if let Some(win) = w.upgrade() {
            mining_ctrl::trigger_ignore(&win, &s);
        }
    });
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_mine_skip(move || {
        if let Some(win) = w.upgrade() {
            mining_ctrl::trigger_skip(&win, &s);
        }
    });
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_mine_undo(move || {
        if let Some(win) = w.upgrade() {
            mining_ctrl::trigger_undo(&win, &s);
        }
    });
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_mine_report(move || {
        if let Some(win) = w.upgrade() {
            mining_ctrl::trigger_report(&win, &s);
        }
    });
}

fn bind_mining_extras(ui: &MainWindow, state: &SharedState) {
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_mine_edit_open(move || {
        if let Some(win) = w.upgrade() {
            mining_ctrl::open_edit_modal(&win, &s);
        }
    });
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_mine_edit_save(move || {
        if let Some(win) = w.upgrade() {
            mining_ctrl::save_edit_modal(&win, &s);
        }
    });
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_mine_cycle_example(move |fwd| {
        if let Some(win) = w.upgrade() {
            mining_ctrl::cycle_example(&win, &s, fwd);
        }
    });
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_mine_select_dict(move |i| {
        if let Some(win) = w.upgrade() {
            mining_ctrl::select_dict_candidate(&win, &s, i);
        }
    });
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_mine_toggle_grammar(move || {
        if let Some(win) = w.upgrade() {
            mining_media::toggle_grammar(&win, &s, false);
        }
    });
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_mine_regen_grammar(move || {
        if let Some(win) = w.upgrade() {
            mining_media::toggle_grammar(&win, &s, true);
        }
    });
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_mine_sense_pick(move |i| {
        if let Some(win) = w.upgrade() {
            mining_ctrl::commit_mine_with_sense(&win, &s, Some(i));
        }
    });
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_review_pick(move |choice| {
        if let Some(win) = w.upgrade() {
            win.set_review_modal_open(false);
            let provider = match choice {
                1 => Some(crate::preparation::Provider::Agy),
                2 => Some(crate::preparation::Provider::Codex),
                _ => None,
            };
            if let Ok(mut g) = s.lock() {
                if let Some(tx) = g.review_sender.take() {
                    let _ = tx.send(provider);
                }
            }
        }
    });
    bind_wave(ui, state);
}

fn bind_wave(ui: &MainWindow, state: &SharedState) {
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_wave_toggle_play(move || {
        if let Some(win) = w.upgrade() {
            mining_media::wave_toggle_play(&win, &s);
        }
    });
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_wave_set_start(move |f| {
        if let Some(win) = w.upgrade() {
            mining_media::wave_set_bound(&win, &s, true, f);
        }
    });
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_wave_set_end(move |f| {
        if let Some(win) = w.upgrade() {
            mining_media::wave_set_bound(&win, &s, false, f);
        }
    });
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_wave_reset(move || {
        if let Some(win) = w.upgrade() {
            mining_media::wave_reset(&win, &s);
        }
    });
}

fn bind_nadeshiko(ui: &MainWindow, state: &SharedState) {
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_nadeshiko_open_req(move || {
        if let Some(win) = w.upgrade() {
            nadeshiko_ctrl::open_drawer(&win, &s);
        }
    });
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_nadeshiko_close(move || {
        if let Some(win) = w.upgrade() {
            nadeshiko_ctrl::close_drawer(&win, &s);
        }
    });
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_nadeshiko_cycle_filter(move || {
        if let Some(win) = w.upgrade() {
            nadeshiko_ctrl::cycle_filter(&win, &s);
        }
    });
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_nadeshiko_load_more(move || {
        if let Some(win) = w.upgrade() {
            nadeshiko_ctrl::load_more(&win, &s);
        }
    });
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_nadeshiko_preview(move |i| {
        if let Some(win) = w.upgrade() {
            nadeshiko_ctrl::preview_row(&win, &s, i);
        }
    });
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_nadeshiko_select(move |i| {
        if let Some(win) = w.upgrade() {
            nadeshiko_ctrl::select_row(&win, &s, i, false);
        }
    });
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_nadeshiko_mine(move |i| {
        if let Some(win) = w.upgrade() {
            nadeshiko_ctrl::select_row(&win, &s, i, true);
        }
    });
}

fn bind_explore(ui: &MainWindow, state: &SharedState) {
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_exp_filter_changed(move |f| {
        if let Some(win) = w.upgrade() {
            explore_ctrl::set_filter(&win, &s, f);
        }
    });
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_exp_toggle_sort(move || {
        if let Some(win) = w.upgrade() {
            explore_ctrl::toggle_sort(&win, &s);
        }
    });
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_exp_search_changed(move |q| {
        if let Some(win) = w.upgrade() {
            explore_ctrl::set_search(&win, &s, q.to_string());
        }
    });
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_exp_row_clicked(move |i| {
        if let Some(win) = w.upgrade() {
            explore_ctrl::select_row(&win, &s, i);
        }
    });
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_exp_toggle_row_mine(move |i| {
        if let Some(win) = w.upgrade() {
            explore_ctrl::toggle_row_mine(&win, &s, i);
        }
    });
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_exp_preview_audio(move |i| {
        if let Some(win) = w.upgrade() {
            explore_ctrl::preview_audio(&win, &s, i);
        }
    });
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_exp_select_unknown(move |i| {
        if let Some(win) = w.upgrade() {
            explore_ctrl::select_unknown(&win, &s, i);
        }
    });
    bind_explore_actions(ui, state);
}

fn bind_explore_actions(ui: &MainWindow, state: &SharedState) {
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_exp_mark_known(move || {
        if let Some(win) = w.upgrade() {
            explore_ctrl::mark_word(&win, &s, false);
        }
    });
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_exp_mark_ignored(move || {
        if let Some(win) = w.upgrade() {
            explore_ctrl::mark_word(&win, &s, true);
        }
    });
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_exp_mine_selected(move || {
        if let Some(win) = w.upgrade() {
            explore_ctrl::mine_selected(&win, &s);
        }
    });
}

fn bind_queue(ui: &MainWindow, state: &SharedState) {
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_queue_refresh(move || {
        if let Some(win) = w.upgrade() {
            queue_ctrl::refresh_queue(&win, &s);
        }
    });
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_queue_select_entry(move |i| {
        if let Some(win) = w.upgrade() {
            queue_ctrl::select_entry(&win, &s, i);
        }
    });
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_queue_remove_entry(move |i| {
        if let Some(win) = w.upgrade() {
            queue_ctrl::remove_entry(&win, &s, i);
        }
    });
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_queue_window_changed(move |v| {
        if let Some(win) = w.upgrade() {
            queue_ctrl::window_changed(&win, &s, v);
        }
    });
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_queue_select_line(move |i| {
        if let Some(win) = w.upgrade() {
            queue_ctrl::select_line(&win, &s, i);
        }
    });
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_queue_preview_line(move |i| {
        if let Some(win) = w.upgrade() {
            queue_ctrl::preview_line(&win, &s, i);
        }
    });
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_queue_select_word(move |i| {
        if let Some(win) = w.upgrade() {
            queue_ctrl::select_word(&win, &s, i);
        }
    });
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_queue_toggle_all_tokens(move || {
        if let Some(win) = w.upgrade() {
            queue_ctrl::toggle_all_tokens(&win, &s);
        }
    });
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_queue_mine_word(move || {
        if let Some(win) = w.upgrade() {
            queue_ctrl::mine_selected_word(&win, &s);
        }
    });
}
