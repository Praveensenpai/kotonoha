use std::sync::Arc;

use slint::{ComponentHandle, ModelRc, VecModel};

use crate::config::{AppConfig, BundleStorageStrategy};
use crate::db::Database;
use crate::doctor;
use crate::gui::state::SharedState;
use crate::ui_types::{DoctorRow, MainWindow, VocabRow};

pub fn refresh_vocab(ui: &MainWindow, state: &SharedState, mode: i32) {
    if let Ok(mut g) = state.lock() {
        g.vocab_mode = mode;
    }
    ui.set_vocab_mode(mode);
    ui.set_vocab_loading(true);
    ui.set_vocab_count_label(String::new().into());
    let weak = ui.as_weak();
    let st = Arc::clone(state);
    let (rt, cfg) = {
        let Ok(g) = state.lock() else {
            return;
        };
        (g.runtime.clone(), g.cfg.clone())
    };
    rt.spawn(async move {
        let words = match Database::open(&cfg.db_path).await {
            Ok(db) => {
                let raw = match mode {
                    1 => db.get_known_words_sorted_by_source("mined").await,
                    2 => db.get_ignored_words_sorted().await,
                    _ => db.get_known_words_sorted_by_source("known").await,
                }
                .unwrap_or_default();
                let _ = db.close().await;
                raw
            }
            Err(_) => Vec::new(),
        };
        let pairs: Vec<(String, String)> = words.into_iter().map(|w| (w, String::new())).collect();
        if let Ok(mut g) = st.lock() {
            if g.vocab_mode != mode {
                return;
            }
            g.vocab_all = pairs;
        }
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = weak.upgrade() {
                if st.lock().is_ok_and(|g| g.vocab_mode != mode) {
                    return;
                }
                win.set_vocab_loading(false);
                filter_vocab(&win, &st, win.get_vocab_query().to_string());
            }
        });
    });
}

pub fn filter_vocab(ui: &MainWindow, state: &SharedState, query: String) {
    let q = query.trim().to_lowercase();
    let Ok(g) = state.lock() else {
        return;
    };
    let total = g.vocab_all.len();
    let matches: Vec<&(String, String)> = g
        .vocab_all
        .iter()
        .filter(|(w, r)| {
            q.is_empty() || w.to_lowercase().contains(&q) || r.to_lowercase().contains(&q)
        })
        .collect();
    let matched = matches.len();
    let rows: Vec<VocabRow> = matches
        .into_iter()
        .take(500)
        .map(|(w, r)| VocabRow {
            word: w.clone().into(),
            reading: r.clone().into(),
        })
        .collect();
    let shown = rows.len();
    let mode_label = match g.vocab_mode {
        1 => "mined",
        2 => "ignored",
        _ => "known",
    };
    ui.set_vocab_count_label(
        format_vocab_count(shown, matched, total, mode_label, !q.is_empty()).into(),
    );
    ui.set_vocab_rows(ModelRc::new(VecModel::from(rows)));
}

fn format_vocab_count(
    shown: usize,
    matched: usize,
    total: usize,
    kind: &str,
    filtered: bool,
) -> String {
    let noun = if total == 1 { "word" } else { "words" };
    if shown < matched && filtered {
        format!(
            "Showing {} of {} matches ({} {kind} {noun})",
            format_commas(shown),
            format_commas(matched),
            format_commas(total)
        )
    } else if shown < total {
        format!(
            "Showing {} of {} {kind} {noun}",
            format_commas(shown),
            format_commas(total)
        )
    } else {
        format!("{} {kind} {noun}", format_commas(total))
    }
}

fn format_commas(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

pub fn remove_vocab_word(ui: &MainWindow, state: &SharedState, word: String) {
    let (rt, cfg, mode) = {
        let Ok(g) = state.lock() else {
            return;
        };
        (g.runtime.clone(), g.cfg.clone(), g.vocab_mode)
    };
    let weak = ui.as_weak();
    let st = Arc::clone(state);
    rt.spawn(async move {
        if let Ok(db) = Database::open(&cfg.db_path).await {
            if mode == 2 {
                let _ = db.remove_ignored_words(std::slice::from_ref(&word)).await;
            } else {
                let _ = db.remove_known_words(std::slice::from_ref(&word)).await;
            }
            let _ = db.close().await;
        }
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = weak.upgrade() {
                win.set_vocab_status(format!("Removed \"{word}\".").into());
                refresh_vocab(&win, &st, mode);
            }
        });
    });
}

pub fn load_settings_into_ui(ui: &MainWindow, state: &SharedState) {
    let Ok(g) = state.lock() else {
        return;
    };
    let c = &g.cfg;
    ui.set_cfg_card_limit(c.default_card_limit.to_string().into());
    ui.set_cfg_max_cached(c.max_cached_cards.to_string().into());
    ui.set_cfg_max_alt(c.mining.max_alternatives.to_string().into());
    let storage = match c.bundle_storage {
        BundleStorageStrategy::Colocated => "colocated",
        BundleStorageStrategy::Central => "central",
        BundleStorageStrategy::Subfolder => "subfolder",
    };
    ui.set_cfg_bundle_storage(storage.into());
    ui.set_cfg_enable_ai(c.ai.enable_ai);
    ui.set_cfg_gemini_model(c.ai.gemini_model.clone().into());
    ui.set_cfg_gemini_key(String::new().into());
    ui.set_cfg_ai_batch(c.ai.ai_batch_size.to_string().into());
    ui.set_cfg_anki_url(c.anki.connect_url.clone().into());
    ui.set_cfg_anki_deck(c.anki.deck_name.clone().into());
    ui.set_cfg_nade_enabled(c.nadeshiko.enabled);
    ui.set_cfg_nade_key(String::new().into());
    ui.set_cfg_nade_i1(c.nadeshiko.prefer_i1);
    ui.set_cfg_grammar_enabled(c.grammar.enabled);
    ui.set_cfg_grammar_lang(c.grammar.language.clone().into());
    ui.set_cfg_grammar_cache(c.grammar.cache_enabled);
    ui.set_cfg_status(String::new().into());
}

pub fn save_settings_from_ui(ui: &MainWindow, state: &SharedState) {
    let msg = {
        let Ok(mut g) = state.lock() else {
            return;
        };
        apply_settings_to_cfg(ui, &mut g.cfg);
        match g.cfg.save() {
            Ok(()) => "Settings saved to config.toml.".to_string(),
            Err(e) => format!("Failed to save settings: {e}"),
        }
    };
    ui.set_cfg_status(msg.into());
    ui.set_cfg_gemini_key(String::new().into());
    ui.set_cfg_nade_key(String::new().into());
}

fn apply_settings_to_cfg(ui: &MainWindow, c: &mut AppConfig) {
    if let Ok(v) = ui.get_cfg_card_limit().trim().parse::<usize>() {
        c.default_card_limit = v.clamp(0, 500);
    }
    if let Ok(v) = ui.get_cfg_max_cached().trim().parse::<usize>() {
        c.max_cached_cards = v.clamp(0, 10_000);
    }
    if let Ok(v) = ui.get_cfg_max_alt().trim().parse::<usize>() {
        c.mining.max_alternatives = v.clamp(1, 20);
    }
    c.bundle_storage = match ui.get_cfg_bundle_storage().as_str() {
        "central" => BundleStorageStrategy::Central,
        "subfolder" => BundleStorageStrategy::Subfolder,
        _ => BundleStorageStrategy::Colocated,
    };
    c.ai.enable_ai = ui.get_cfg_enable_ai();
    c.ai.gemini_model = ui.get_cfg_gemini_model().trim().to_string();
    let g_key = ui.get_cfg_gemini_key().trim().to_string();
    if !g_key.is_empty() {
        c.ai.gemini_api_key = Some(g_key);
    }
    if let Ok(v) = ui.get_cfg_ai_batch().trim().parse::<usize>() {
        c.ai.ai_batch_size = v.clamp(1, 100);
    }
    c.anki.connect_url = ui.get_cfg_anki_url().trim().to_string();
    c.anki.deck_name = ui.get_cfg_anki_deck().trim().to_string();
    c.nadeshiko.enabled = ui.get_cfg_nade_enabled();
    let n_key = ui.get_cfg_nade_key().trim().to_string();
    if !n_key.is_empty() {
        c.nadeshiko.api_key = Some(n_key);
    }
    c.nadeshiko.prefer_i1 = ui.get_cfg_nade_i1();
    c.grammar.enabled = ui.get_cfg_grammar_enabled();
    c.grammar.language = ui.get_cfg_grammar_lang().trim().to_string();
    c.grammar.cache_enabled = ui.get_cfg_grammar_cache();
}

pub fn reset_settings(ui: &MainWindow, state: &SharedState) {
    if let Ok(mut g) = state.lock() {
        g.cfg = AppConfig::default();
    }
    load_settings_into_ui(ui, state);
    ui.set_cfg_status("Defaults loaded. Click Save Settings to persist.".into());
}

pub fn run_doctor_ui(ui: &MainWindow, state: &SharedState) {
    let rt = {
        let Ok(g) = state.lock() else {
            return;
        };
        g.runtime.clone()
    };
    let weak = ui.as_weak();
    ui.set_doctor_running(true);
    ui.set_doctor_summary("Running checks...".into());
    rt.spawn(async move {
        let report = doctor::inspect().await;
        let summary = report.summary();
        let ready = report.ready;
        let rows: Vec<DoctorRow> = report
            .checks
            .into_iter()
            .map(|c| DoctorRow {
                status_label: c.status.label().into(),
                is_ok: c.status == doctor::Status::Ok,
                is_error: c.status == doctor::Status::Error,
                message: c.message.into(),
                fix: c.fix.unwrap_or("").into(),
            })
            .collect();
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = weak.upgrade() {
                win.set_doctor_running(false);
                win.set_doctor_ready(ready);
                win.set_doctor_summary(summary.into());
                win.set_doctor_rows(ModelRc::new(VecModel::from(rows)));
            }
        });
    });
}
