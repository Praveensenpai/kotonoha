use std::sync::Arc;

use slint::{ComponentHandle, Image, ModelRc, VecModel};

use crate::db::Database;
use crate::domain::DraftEditableFields;
use crate::format::format_timestamp;
use crate::gui::mining_media::{
    apply_wave_bounds, finish_advance, prepare_card_media, run_session_transition, SessionOp,
};
use crate::gui::state::{
    build_pitch_morae, load_rgba_image, rgba_to_slint_image, split_sentence_highlight, SharedState,
    VIEW_MINE,
};
use crate::session::controller::{ActiveCardView, AdvanceState};
use crate::ui_types::{DictOption, MainWindow};

struct LoadedCardMedia {
    view: Option<ActiveCardView>,
    changed: bool,
    raw_img: Option<(Vec<u8>, u32, u32)>,
    peaks: Vec<f32>,
    wave_range: (u64, u64),
    cached_grammar: Option<String>,
}

pub fn load_active_card(ui: &MainWindow, state: &SharedState) {
    super::audio::stop(ui, state);
    let weak = ui.as_weak();
    let st = Arc::clone(state);
    let (rt, cfg, http, title, detail) = {
        let Ok(guard) = state.lock() else {
            return;
        };
        let (title, detail) = guard
            .session
            .as_ref()
            .and_then(|s| {
                let ex = s.active_example()?;
                let total = s.groups.len();
                let idx = s.card_idx + 1;
                Some((
                    format!("Loading card {idx}/{total} · {}", ex.target_word),
                    "Resolving dictionary senses, frame preview, and audio waveform...".to_string(),
                ))
            })
            .unwrap_or_else(|| ("Loading card...".into(), "Opening mining session...".into()));
        (
            guard.runtime.clone(),
            guard.cfg.clone(),
            Arc::clone(&guard.http),
            title,
            detail,
        )
    };
    super::progress::set_mine_card_loading(ui, &title, &detail);
    let task_weak = weak.clone();
    rt.spawn(async move {
        let loaded = load_card_payload(&st, &cfg, &http, &task_weak).await;
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = weak.upgrade() {
                present_loaded_card(&win, loaded, &st);
            }
        });
    });
}

async fn load_card_payload(
    st: &SharedState,
    cfg: &crate::config::AppConfig,
    http: &Arc<reqwest::Client>,
    weak: &slint::Weak<MainWindow>,
) -> LoadedCardMedia {
    let mut session = st.lock().ok().and_then(|mut g| g.session.take());
    let Some(ref mut ctrl) = session else {
        return LoadedCardMedia {
            view: None,
            changed: false,
            raw_img: None,
            peaks: Vec::new(),
            wave_range: (0, 1000),
            cached_grammar: None,
        };
    };
    super::progress::push_mine_card_progress(
        weak,
        "Resolving dictionary definitions & senses...",
        0.3,
    );
    let view_opt = match Database::open(&cfg.db_path).await {
        Ok(mut db) => {
            let res = ctrl
                .ensure_active_draft(cfg, &mut db, http)
                .await
                .ok()
                .flatten();
            let _ = db.close().await;
            res
        }
        Err(_) => None,
    };
    if view_opt.is_some() {
        super::progress::push_mine_card_progress(
            weak,
            "Extracting video frame, audio clip, and waveform peaks...",
            0.7,
        );
    }
    let (audio_path, img_p, peaks, wave_range) = match view_opt.as_ref() {
        Some(v) => prepare_card_media(v, cfg, http).await,
        None => (None, None, Vec::new(), (0, 1000)),
    };
    let cached_grammar = view_opt.as_ref().and_then(|v| {
        st.lock()
            .ok()
            .and_then(|g| g.grammar_cache_text.get(&v.example.identity).cloned())
    });
    let mut changed = false;
    if let Ok(mut g) = st.lock() {
        g.session = session;
        let identity = view_opt.as_ref().map(|v| v.example.identity.clone());
        changed = identity != g.active_identity;
        g.active_identity = identity;
        g.active_audio_path = audio_path;
        g.active_senses = view_opt
            .as_ref()
            .map(|v| v.senses.clone())
            .unwrap_or_default();
        g.wave_range_ms = wave_range;
    }
    LoadedCardMedia {
        view: view_opt,
        changed,
        raw_img: img_p.as_deref().and_then(load_rgba_image),
        peaks,
        wave_range,
        cached_grammar,
    }
}

fn present_loaded_card(win: &MainWindow, loaded: LoadedCardMedia, state: &SharedState) {
    win.set_mine_loading(false);
    let Some(view) = loaded.view else {
        win.set_mine_has_card(false);
        win.set_mine_frame(Image::default());
        win.set_mine_has_frame(false);
        win.set_mine_notice("Session finished. All cards processed.".into());
        return;
    };
    let img = loaded.raw_img.map(rgba_to_slint_image);
    apply_card_text(win, &view, img);
    apply_card_meta(win, &view);
    apply_wave_bounds(
        win,
        &view.draft.audio_bounds,
        &loaded.peaks,
        loaded.wave_range,
    );
    win.set_mine_wave_playing(false);
    if let Some(text) = loaded.cached_grammar {
        win.set_mine_grammar_text(text.into());
    } else {
        win.set_mine_grammar_open(false);
        win.set_mine_grammar_text(String::new().into());
    }
    if loaded.changed {
        super::audio::autoplay(win, state, VIEW_MINE);
    }
}

fn apply_card_text(ui: &MainWindow, view: &ActiveCardView, frame: Option<Image>) {
    let ex = &view.example;
    let d = &view.draft;
    let (before, target, after) =
        split_sentence_highlight(&ex.sentence, &ex.target_surface, &ex.target_word);
    let (pitch_label, morae) = build_pitch_morae(d.effective_reading(), d.effective_pitch_accent());

    ui.set_mine_has_card(true);
    ui.set_progress_label(format!("{}/{}", view.card_index + 1, view.total_cards).into());
    ui.set_mine_frame_ts(format_timestamp(ex.start_ms).into());
    ui.set_mine_has_frame(frame.is_some());
    ui.set_mine_frame(frame.unwrap_or_default());
    ui.set_mine_sent_before(before.into());
    ui.set_mine_sent_target(target.into());
    ui.set_mine_sent_after(after.into());
    ui.set_mine_trans_nat(d.effective_eng_natural().unwrap_or_default().into());
    ui.set_mine_trans_lit(d.effective_eng_literal().unwrap_or_default().into());
    ui.set_mine_ctx_before(ex.before_context.last().cloned().unwrap_or_default().into());
    ui.set_mine_ctx_after(ex.after_context.first().cloned().unwrap_or_default().into());
    ui.set_mine_word(ex.target_word.clone().into());
    ui.set_mine_reading(d.effective_reading().into());
    ui.set_mine_pitch_label(pitch_label.into());
    ui.set_mine_pitch_morae(ModelRc::new(VecModel::from(morae)));
    ui.set_mine_definition(d.effective_definition().into());
}

fn apply_card_meta(ui: &MainWindow, view: &ActiveCardView) {
    let ex = &view.example;
    let d = &view.draft;
    ui.set_mine_source(
        ex.source_title
            .clone()
            .unwrap_or_else(|| if ex.is_online() { "Nadeshiko" } else { "Local" }.into())
            .into(),
    );
    ui.set_mine_difficulty(ex.difficulty_label().into());
    ui.set_mine_quality(format!("{:.2}", ex.quality_score).into());
    ui.set_mine_is_online(ex.is_online());
    ui.set_mine_stale_cache(ex.from_stale_cache);
    ui.set_mine_is_ai(d.ai_analysis.is_some());
    ui.set_mine_is_known(view.is_known);
    ui.set_mine_ai_suggestion(d.ai_suggested_definition().unwrap_or_default().into());
    ui.set_mine_ai_warning(
        d.ai_analysis
            .as_ref()
            .and_then(|a| a.parsing_warning.clone())
            .unwrap_or_default()
            .into(),
    );
    let active_reading = d.effective_reading();
    let opts: Vec<DictOption> = d
        .all_dict_candidates
        .iter()
        .map(|c| DictOption {
            expression: c.expression.clone().into(),
            reading: c.reading.clone().into(),
            preview: c.definition.lines().next().unwrap_or("").into(),
            selected: c.reading == active_reading
                && c.expression == d.effective_dict_base().expression,
        })
        .collect();
    ui.set_mine_dict_options(ModelRc::new(VecModel::from(opts)));
    ui.set_mine_local_index(view.local_index as i32);
    ui.set_mine_local_total(view.local_total as i32);
    ui.set_mine_undo_count(view.undo_len as i32);
    ui.set_mine_notice(view.status_notice.clone().unwrap_or_default().into());
    ui.set_mine_counters(
        format!(
            "Mined {} · Known {} · Skipped {} · Ignored {}",
            view.counters.mined, view.counters.known, view.counters.skipped, view.counters.ignored
        )
        .into(),
    );
}

pub fn trigger_mine(ui: &MainWindow, state: &SharedState) {
    let senses = state
        .lock()
        .ok()
        .map(|g| g.active_senses.clone())
        .unwrap_or_default();
    if senses.len() > 1 {
        let model: Vec<slint::SharedString> = senses.into_iter().map(Into::into).collect();
        ui.set_sense_options(ModelRc::new(VecModel::from(model)));
        ui.set_sense_modal_open(true);
        return;
    }
    commit_mine_with_sense(ui, state, None);
}

pub fn commit_mine_with_sense(ui: &MainWindow, state: &SharedState, idx: Option<i32>) {
    ui.set_sense_modal_open(false);
    let chosen = idx.and_then(|i| {
        if i < 0 {
            return None;
        }
        state
            .lock()
            .ok()
            .and_then(|g| g.active_senses.get(i as usize).cloned())
    });
    run_session_transition(ui, state, SessionOp::Mine(chosen));
}

pub fn trigger_known(ui: &MainWindow, state: &SharedState) {
    run_session_transition(ui, state, SessionOp::Known(!ui.get_mine_is_known()));
}

pub fn trigger_ignore(ui: &MainWindow, state: &SharedState) {
    run_session_transition(ui, state, SessionOp::Ignore);
}

pub fn trigger_skip(ui: &MainWindow, state: &SharedState) {
    let adv = state
        .lock()
        .ok()
        .and_then(|mut g| g.session.as_mut().map(|s| s.commit_skip()));
    finish_advance(ui, state, adv.unwrap_or(AdvanceState::Stay));
}

pub fn trigger_undo(ui: &MainWindow, state: &SharedState) {
    let weak = ui.as_weak();
    let st = Arc::clone(state);
    let (rt, cfg) = {
        let Ok(g) = state.lock() else {
            return;
        };
        (g.runtime.clone(), g.cfg.clone())
    };
    rt.spawn(async move {
        let Some(mut session) = st.lock().ok().and_then(|mut g| g.session.take()) else {
            return;
        };
        if let Ok(db) = Database::open(&cfg.db_path).await {
            session.undo(&db).await;
            let _ = db.close().await;
        }
        if let Ok(mut g) = st.lock() {
            g.session = Some(session);
        }
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = weak.upgrade() {
                load_active_card(&win, &st);
            }
        });
    });
}

pub fn trigger_report(ui: &MainWindow, state: &SharedState) {
    let msg = state
        .lock()
        .ok()
        .and_then(|mut g| g.session.as_mut().map(|s| s.report_active()))
        .unwrap_or_default();
    ui.set_mine_notice(msg.into());
}

pub fn open_edit_modal(ui: &MainWindow, state: &SharedState) {
    let snap = state.lock().ok().and_then(|g| {
        let id = g.active_identity.as_ref()?;
        g.session
            .as_ref()?
            .drafts
            .get(id)
            .map(|d| d.editable_snapshot())
    });
    let Some(s) = snap else {
        return;
    };
    ui.set_edit_def(s.definition.into());
    ui.set_edit_eng_nat(s.english_natural.into());
    ui.set_edit_eng_lit(s.english_literal.into());
    ui.set_edit_kan_nat(s.kannada_natural.into());
    ui.set_edit_kan_lit(s.kannada_literal.into());
    ui.set_edit_modal_open(true);
}

pub fn save_edit_modal(ui: &MainWindow, state: &SharedState) {
    let fields = DraftEditableFields {
        definition: ui.get_edit_def().to_string(),
        english_natural: ui.get_edit_eng_nat().to_string(),
        english_literal: ui.get_edit_eng_lit().to_string(),
        kannada_natural: ui.get_edit_kan_nat().to_string(),
        kannada_literal: ui.get_edit_kan_lit().to_string(),
    };
    ui.set_edit_modal_open(false);
    if let Ok(mut g) = state.lock() {
        let id = g.active_identity.clone();
        if let (Some(id), Some(session)) = (id, g.session.as_mut()) {
            session.apply_edits(&id, &fields);
        }
    }
    load_active_card(ui, state);
}

pub fn cycle_example(ui: &MainWindow, state: &SharedState, forward: bool) {
    let changed = state
        .lock()
        .ok()
        .and_then(|mut g| g.session.as_mut().map(|s| s.cycle_example(forward)))
        .unwrap_or(false);
    if changed {
        load_active_card(ui, state);
    } else {
        ui.set_mine_notice("Only 1 local example available.".into());
    }
}

pub fn select_dict_candidate(ui: &MainWindow, state: &SharedState, idx: i32) {
    if idx < 0 {
        return;
    }
    if let Ok(mut g) = state.lock() {
        let id = g.active_identity.clone();
        if let (Some(id), Some(session)) = (id, g.session.as_mut()) {
            let cand = session
                .drafts
                .get(&id)
                .and_then(|d| d.all_dict_candidates.get(idx as usize).cloned());
            if let Some(c) = cand {
                session.select_dict_candidate(&id, c);
            }
        }
    }
    load_active_card(ui, state);
}
