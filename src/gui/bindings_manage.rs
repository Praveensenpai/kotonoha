use std::sync::Arc;

use slint::ComponentHandle;

use crate::gui::state::SharedState;
use crate::gui::{manage_ctrl, settings_ctrl};
use crate::ui_types::MainWindow;

pub fn bind_all(ui: &MainWindow, state: &SharedState) {
    bind_bundles(ui, state);
    bind_reports(ui, state);
    bind_vocab_settings_doctor(ui, state);
}

fn bind_bundles(ui: &MainWindow, state: &SharedState) {
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_bundle_refresh(move || {
        if let Some(win) = w.upgrade() {
            manage_ctrl::refresh_bundles(&win, &s);
        }
    });
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_bundle_clean_source(move |i| {
        if let Some(win) = w.upgrade() {
            manage_ctrl::clean_bundle_source(&win, &s, i);
        }
    });
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_bundle_delete(move |i| {
        if let Some(win) = w.upgrade() {
            manage_ctrl::delete_bundle(&win, &s, i);
        }
    });
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_bundle_prune(move || {
        if let Some(win) = w.upgrade() {
            manage_ctrl::prune_bundles(&win, &s);
        }
    });
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_bundle_create(move || {
        if let Some(win) = w.upgrade() {
            manage_ctrl::create_bundle_dialog(&win, &s);
        }
    });
}

fn bind_reports(ui: &MainWindow, state: &SharedState) {
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_report_search(move |q| {
        if let Some(win) = w.upgrade() {
            manage_ctrl::filter_reports(&win, &s, q.to_string());
        }
    });
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_report_select(move |i| {
        if let Some(win) = w.upgrade() {
            manage_ctrl::select_report(&win, &s, i);
        }
    });
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_report_delete(move || {
        if let Some(win) = w.upgrade() {
            manage_ctrl::delete_selected_report(&win, &s);
        }
    });
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_report_clear(move || {
        if let Some(win) = w.upgrade() {
            manage_ctrl::clear_all_reports(&win, &s);
        }
    });
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_report_refresh(move || {
        if let Some(win) = w.upgrade() {
            manage_ctrl::refresh_reports(&win, &s);
        }
    });
}

fn bind_vocab_settings_doctor(ui: &MainWindow, state: &SharedState) {
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_vocab_mode_changed(move |m| {
        if let Some(win) = w.upgrade() {
            settings_ctrl::refresh_vocab(&win, &s, m);
        }
    });
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_vocab_search(move |q| {
        if let Some(win) = w.upgrade() {
            settings_ctrl::filter_vocab(&win, &s, q.to_string());
        }
    });
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_vocab_remove(move |word| {
        if let Some(win) = w.upgrade() {
            settings_ctrl::remove_vocab_word(&win, &s, word.to_string());
        }
    });
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_vocab_refresh(move || {
        if let Some(win) = w.upgrade() {
            settings_ctrl::refresh_vocab(&win, &s, win.get_vocab_mode());
        }
    });
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_settings_save(move || {
        if let Some(win) = w.upgrade() {
            settings_ctrl::save_settings_from_ui(&win, &s);
        }
    });
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_settings_reset(move || {
        if let Some(win) = w.upgrade() {
            settings_ctrl::reset_settings(&win, &s);
        }
    });
    let (w, s) = (ui.as_weak(), Arc::clone(state));
    ui.on_doctor_rerun(move || {
        if let Some(win) = w.upgrade() {
            settings_ctrl::run_doctor_ui(&win, &s);
        }
    });
}
