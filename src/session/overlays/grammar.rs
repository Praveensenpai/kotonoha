use anyhow::Result;
use crossterm::event::{self, Event, KeyEventKind};
use std::sync::Arc;
use std::time::Duration;
use tokio::task::JoinHandle;

use super::DashboardTerminal;
use crate::ai::grammar::{explain_grammar, GrammarExplanationOutcome, GrammarRequest};
use crate::config::AppConfig;
use crate::db::Database;
use crate::domain::SentenceExample;
use crate::ui::card_dashboard::grammar_view::{
    handle_grammar_key, render_grammar_view, GrammarViewOutcome, GrammarViewState,
};

type GrammarTask = JoinHandle<Result<GrammarExplanationOutcome, String>>;

fn spawn_grammar_task(
    client: reqwest::Client,
    cfg: AppConfig,
    db: Database,
    example: SentenceExample,
    force_refresh: bool,
) -> GrammarTask {
    tokio::spawn(async move {
        let req = GrammarRequest {
            sentence: &example.sentence,
            target_word: &example.target_word,
            target_reading: &example.target_reading,
            before_context: &example.before_context,
            after_context: &example.after_context,
            force_refresh,
        };
        explain_grammar(&client, &cfg, &db, &req)
            .await
            .map_err(|e| e.to_string())
    })
}

async fn poll_grammar_task(
    pending: &mut Option<GrammarTask>,
    state: &mut GrammarViewState,
) -> bool {
    if !pending.as_ref().is_some_and(JoinHandle::is_finished) {
        return false;
    }
    let Some(handle) = pending.take() else {
        return false;
    };
    state.loading = false;
    state.refreshing = false;
    match handle.await {
        Ok(Ok(outcome)) => {
            state.explanation = Some(outcome.explanation);
            state.model_used = Some(outcome.model_used);
            state.from_cache = outcome.from_cache;
            state.error_msg = None;
        }
        Ok(Err(err)) => state.error_msg = Some(err),
        Err(err) => state.error_msg = Some(format!("Grammar task failed: {err}")),
    }
    true
}

fn poll_grammar_key(
    state: &mut GrammarViewState,
    dirty: &mut bool,
) -> Result<Option<GrammarViewOutcome>> {
    if !event::poll(Duration::from_millis(60))? {
        return Ok(None);
    }
    match event::read()? {
        Event::Resize(_, _) => {
            *dirty = true;
            Ok(None)
        }
        Event::Key(key) if key.kind == KeyEventKind::Press => {
            Ok(Some(handle_grammar_key(state, key.code)))
        }
        _ => Ok(None),
    }
}

fn handle_grammar_outcome(
    outcome: GrammarViewOutcome,
    pending: &mut Option<GrammarTask>,
    state: &mut GrammarViewState,
    example: &SentenceExample,
    cfg: &AppConfig,
    db: &Database,
    http_client: &Arc<reqwest::Client>,
) -> bool {
    match outcome {
        GrammarViewOutcome::Continue => false,
        GrammarViewOutcome::Close => {
            if let Some(h) = pending.take() {
                h.abort();
            }
            true
        }
        GrammarViewOutcome::Regenerate => {
            state.loading = true;
            state.refreshing = true;
            state.error_msg = None;
            *pending = Some(spawn_grammar_task(
                (**http_client).clone(),
                cfg.clone(),
                db.clone(),
                example.clone(),
                true,
            ));
            false
        }
    }
}

pub async fn run_grammar_overlay(
    terminal: &mut DashboardTerminal,
    example: &SentenceExample,
    cfg: &AppConfig,
    db: &Database,
    http_client: &Arc<reqwest::Client>,
) -> Result<()> {
    let mut state =
        GrammarViewState::loading(example.sentence.clone(), example.target_word.clone(), false);
    let mut pending = Some(spawn_grammar_task(
        (**http_client).clone(),
        cfg.clone(),
        db.clone(),
        example.clone(),
        false,
    ));
    let mut dirty = true;

    loop {
        if poll_grammar_task(&mut pending, &mut state).await {
            dirty = true;
        }
        if dirty {
            terminal.draw(|f| render_grammar_view(f, f.area(), &state))?;
            dirty = false;
        }
        let Some(outcome) = poll_grammar_key(&mut state, &mut dirty)? else {
            continue;
        };
        dirty = true;
        if handle_grammar_outcome(
            outcome,
            &mut pending,
            &mut state,
            example,
            cfg,
            db,
            http_client,
        ) {
            return Ok(());
        }
    }
}
