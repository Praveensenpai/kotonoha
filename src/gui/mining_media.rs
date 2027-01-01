use std::path::PathBuf;
use std::sync::Arc;

use slint::{ComponentHandle, Image, ModelRc, VecModel};

use crate::ai::grammar::{explain_grammar, GrammarExplanationOutcome, GrammarRequest};
use crate::db::Database;
use crate::domain::AudioBoundaries;
use crate::format::format_ms_precise;
use crate::gui::state::{SharedState, VIEW_MINE};
use crate::media::{compute_waveform_peaks, DEFAULT_WAVEFORM_BUCKETS};
use crate::session::controller::{ActiveCardView, AdvanceState, SessionController};
use crate::session::controller_media::ensure_preview_media;
use crate::ui_types::MainWindow;

pub async fn prepare_card_media(
    view: &ActiveCardView,
    cfg: &crate::config::AppConfig,
    http: &Arc<reqwest::Client>,
) -> (Option<PathBuf>, Option<PathBuf>, Vec<f32>, (u64, u64)) {
    let mut draft_clone = view.draft.clone();
    let (audio_p, img_p) = ensure_preview_media(&view.example, &mut draft_clone, cfg, http).await;
    let span_start = draft_clone.audio_bounds.start_ms.saturating_sub(600);
    let span_end = draft_clone.audio_bounds.end_ms.saturating_add(600);
    let wave_src = if view.example.is_online() {
        Some(
            cfg.media_dir
                .join(format!("{}.opus", view.example.identity.media_stem())),
        )
    } else {
        view.example.local_video_path.clone().or(audio_p.clone())
    };
    let peaks = match wave_src {
        Some(src) => tokio::task::spawn_blocking(move || {
            compute_waveform_peaks(&src, span_start, span_end, DEFAULT_WAVEFORM_BUCKETS)
        })
        .await
        .unwrap_or_else(|_| vec![0.12; DEFAULT_WAVEFORM_BUCKETS]),
        None => vec![0.12; DEFAULT_WAVEFORM_BUCKETS],
    };
    (audio_p, img_p, peaks, (span_start, span_end))
}

pub fn apply_wave_bounds(
    ui: &MainWindow,
    bounds: &AudioBoundaries,
    peaks: &[f32],
    range: (u64, u64),
) {
    let span = range.1.saturating_sub(range.0).max(1) as f32;
    let s_frac = (bounds.start_ms.saturating_sub(range.0) as f32 / span).clamp(0.0, 0.96);
    let e_frac = (bounds.end_ms.saturating_sub(range.0) as f32 / span).clamp(s_frac + 0.04, 1.0);
    if !peaks.is_empty() {
        ui.set_mine_wave_peaks(ModelRc::new(VecModel::from(peaks.to_vec())));
    }
    ui.set_mine_wave_start(s_frac);
    ui.set_mine_wave_end(e_frac);
    ui.set_mine_wave_start_label(format_ms_precise(bounds.start_ms).into());
    ui.set_mine_wave_end_label(format_ms_precise(bounds.end_ms).into());
    ui.set_mine_wave_ms(bounds.duration_ms().min(i32::MAX as u64) as i32);
    ui.set_mine_wave_dur_label(format!("{:.2}s", bounds.duration_ms() as f64 / 1000.0).into());
    ui.set_mine_wave_custom(bounds.is_custom());
    ui.set_mine_wave_enabled(true);
}

pub fn toggle_grammar(ui: &MainWindow, state: &SharedState, force_refresh: bool) {
    if !force_refresh && ui.get_mine_grammar_open() {
        ui.set_mine_grammar_open(false);
        return;
    }
    ui.set_mine_grammar_open(true);
    let cached = (!force_refresh).then(|| {
        state.lock().ok().and_then(|g| {
            let id = g.active_identity.as_ref()?;
            g.grammar_cache_text.get(id).cloned()
        })
    });
    if let Some(Some(text)) = cached {
        ui.set_mine_grammar_text(text.into());
        ui.set_mine_grammar_loading(false);
        return;
    }
    let Some((rt, cfg, http, example)) = state.lock().ok().and_then(|g| {
        let ex = g.session.as_ref()?.active_example()?;
        Some((g.runtime.clone(), g.cfg.clone(), Arc::clone(&g.http), ex))
    }) else {
        return;
    };
    let weak = ui.as_weak();
    let st = Arc::clone(state);
    let provider = cfg.ai.primary_provider_label();
    ui.set_mine_grammar_loading(true);
    ui.set_mine_grammar_status(
        format!("Analyzing \"{}\" via {provider}...", example.target_word).into(),
    );
    let task_weak = weak.clone();
    rt.spawn(async move {
        if force_refresh {
            super::progress::push_grammar_status(
                &task_weak,
                format!(
                    "Refreshing \"{}\" grammar via {provider}...",
                    example.target_word
                ),
            );
        }
        let text = fetch_grammar_text(&cfg, &http, &example, force_refresh).await;
        if let Ok(mut g) = st.lock() {
            g.grammar_cache_text.insert(example.identity, text.clone());
        }
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = weak.upgrade() {
                win.set_mine_grammar_loading(false);
                win.set_mine_grammar_status(String::new().into());
                win.set_mine_grammar_text(text.into());
            }
        });
    });
}

async fn fetch_grammar_text(
    cfg: &crate::config::AppConfig,
    http: &Arc<reqwest::Client>,
    example: &crate::domain::SentenceExample,
    force_refresh: bool,
) -> String {
    let Ok(db) = Database::open(&cfg.db_path).await else {
        return "Database error.".to_string();
    };
    let req = GrammarRequest {
        sentence: &example.sentence,
        target_word: &example.target_word,
        target_reading: &example.target_reading,
        before_context: &example.before_context,
        after_context: &example.after_context,
        force_refresh,
    };
    let res = explain_grammar(http, cfg, &db, &req).await;
    let _ = db.close().await;
    match res {
        Ok(out) => format_grammar_text(&out),
        Err(e) => format!("Grammar explanation unavailable: {e}"),
    }
}

fn format_grammar_text(out: &GrammarExplanationOutcome) -> String {
    let g = &out.explanation;
    let source = if out.from_cache {
        "cached".to_string()
    } else {
        out.model_used.clone()
    };
    let mut lines = vec![format!("[{source}] Natural: {}", g.natural_translation)];
    if !g.literal_translation.trim().is_empty() {
        lines.push(format!("Literal: {}", g.literal_translation));
    }
    if !g.register.trim().is_empty() {
        lines.push(format!("Register: {}", g.register));
    }
    if !g.patterns.is_empty() {
        lines.push(String::new());
        for p in &g.patterns {
            lines.push(format!("• {} — {}", p.pattern, p.meaning));
        }
    }
    if !g.nuance.trim().is_empty() {
        lines.push(String::new());
        lines.push(g.nuance.clone());
    }
    lines.join("\n")
}

pub fn wave_toggle_play(ui: &MainWindow, state: &SharedState) {
    let Ok(g) = state.lock() else {
        return;
    };
    let bounds = g.active_identity.as_ref().and_then(|id| {
        g.session
            .as_ref()
            .and_then(|s| s.drafts.get(id).map(|d| d.audio_bounds.clone()))
    });
    let video = g
        .session
        .as_ref()
        .and_then(|s| s.active_example())
        .and_then(|ex| ex.local_video_path);
    let file = g.active_audio_path.clone();
    let original = g
        .active_identity
        .as_ref()
        .map(|id| g.cfg.media_dir.join(format!("{}.opus", id.media_stem())));
    drop(g);
    super::audio::toggle(ui, state, super::audio::Source::Mine, async move {
        if let Some(b) = bounds {
            let source = video.or_else(|| {
                (b.is_sentence_only && b.is_custom())
                    .then_some(original)
                    .flatten()
            });
            if let Some(path) = source {
                return Ok(super::audio::Clip::Segment(path, b.start_ms, b.end_ms));
            }
        }
        file.map(super::audio::Clip::File)
            .ok_or_else(|| "No audio available for this card.".into())
    });
}

pub fn wave_set_bound(ui: &MainWindow, state: &SharedState, is_start: bool, frac: f32) {
    if ui.get_mine_wave_playing() {
        super::audio::stop(ui, state);
    }
    let Ok(mut g) = state.lock() else {
        return;
    };
    let range = g.wave_range_ms;
    let span = range.1.saturating_sub(range.0).max(1) as f32;
    let target_ms = range.0 + (frac.clamp(0.0, 1.0) * span) as u64;
    let Some(id) = g.active_identity.clone() else {
        return;
    };
    let Some(draft) = g.session.as_mut().and_then(|s| s.drafts.get_mut(&id)) else {
        return;
    };
    if is_start {
        let delta = target_ms as i64 - draft.audio_bounds.start_ms as i64;
        draft.audio_bounds.adjust_start(delta, 200);
    } else {
        let delta = target_ms as i64 - draft.audio_bounds.end_ms as i64;
        draft.audio_bounds.adjust_end(delta, 200);
    }
    apply_wave_bounds(ui, &draft.audio_bounds, &[], range);
}

pub fn wave_reset(ui: &MainWindow, state: &SharedState) {
    if ui.get_mine_wave_playing() {
        super::audio::stop(ui, state);
    }
    let Ok(mut g) = state.lock() else {
        return;
    };
    let range = g.wave_range_ms;
    let Some(id) = g.active_identity.clone() else {
        return;
    };
    let Some(draft) = g.session.as_mut().and_then(|s| s.drafts.get_mut(&id)) else {
        return;
    };
    draft.audio_bounds.reset();
    apply_wave_bounds(ui, &draft.audio_bounds, &[], range);
}

pub enum SessionOp {
    Mine(Option<String>),
    Known(bool),
    Ignore,
}

pub fn run_session_transition(ui: &MainWindow, state: &SharedState, op: SessionOp) {
    let weak = ui.as_weak();
    let st = Arc::clone(state);
    let (rt, cfg, http) = {
        let Ok(g) = state.lock() else {
            return;
        };
        (g.runtime.clone(), g.cfg.clone(), Arc::clone(&g.http))
    };
    rt.spawn(async move {
        let Some(mut session) = st.lock().ok().and_then(|mut g| g.session.take()) else {
            return;
        };
        let adv = match Database::open(&cfg.db_path).await {
            Ok(db) => {
                let res = match op {
                    SessionOp::Mine(sense) => session.commit_mine(sense, &cfg, &db, &http).await,
                    SessionOp::Known(mark) => session.commit_known(&db, mark).await,
                    SessionOp::Ignore => session.commit_ignore(&db).await,
                }
                .unwrap_or(AdvanceState::Stay);
                let _ = db.close().await;
                res
            }
            Err(_) => AdvanceState::Stay,
        };
        if let Ok(mut g) = st.lock() {
            g.session = Some(session);
        }
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = weak.upgrade() {
                finish_advance(&win, &st, adv);
            }
        });
    });
}

pub fn finish_advance(ui: &MainWindow, state: &SharedState, adv: AdvanceState) {
    match adv {
        AdvanceState::Stay | AdvanceState::NextCard => {
            crate::gui::mining_ctrl::load_active_card(ui, state);
        }
        AdvanceState::SessionFinished => {
            super::audio::stop(ui, state);
            ui.set_mine_has_card(false);
            ui.set_mine_frame(Image::default());
            ui.set_mine_has_frame(false);
            ui.set_mine_notice("Session finished! Open another episode from Home.".into());
            ui.set_progress_label(String::new().into());
            crate::gui::home_ctrl::refresh_home_stats(ui, state);
        }
    }
}

pub fn start_single_word_session(
    ui: &MainWindow,
    state: &SharedState,
    candidates: Vec<crate::miner::CandidateSentence>,
) {
    if candidates.is_empty() {
        return;
    }
    let label = candidates
        .first()
        .map(|c| format!("Loading card 1/{} · {}", candidates.len(), c.target_word))
        .unwrap_or_else(|| "Opening session...".into());
    let groups = candidates
        .into_iter()
        .map(crate::domain::CandidateGroup::from_single)
        .collect();
    let weak = ui.as_weak();
    let st = Arc::clone(state);
    let (rt, cfg) = {
        let Ok(g) = state.lock() else {
            return;
        };
        (g.runtime.clone(), g.cfg.clone())
    };
    ui.set_active_view(VIEW_MINE);
    super::progress::set_mine_card_loading(
        ui,
        &label,
        "Initializing mining session and database...",
    );
    rt.spawn(async move {
        let ctrl = match Database::open(&cfg.db_path).await {
            Ok(db) => {
                let c = SessionController::new(groups, &db).await;
                let _ = db.close().await;
                Some(c)
            }
            Err(_) => None,
        };
        let _ = slint::invoke_from_event_loop(move || {
            let Some(win) = weak.upgrade() else {
                return;
            };
            if let Some(c) = ctrl {
                if let Ok(mut g) = st.lock() {
                    g.active_identity = None;
                    g.session = Some(c);
                }
                crate::gui::mining_ctrl::load_active_card(&win, &st);
            } else {
                win.set_mine_loading(false);
                win.set_mine_notice("Failed to open database for session.".into());
            }
        });
    });
}
