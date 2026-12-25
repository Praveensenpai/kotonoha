use anyhow::Result;
use crossterm::event::{self, Event, KeyEventKind};
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::DashboardTerminal;
use crate::config::AppConfig;
use crate::domain::AudioBoundaries;
use crate::media::{extract_audio_exact, inspect_media_duration_ms, MediaExtractor};
use crate::ui::card_dashboard::audio_editor::{
    handle_audio_editor_key, render_audio_editor, AudioEditorOutcome, AudioEditorState,
};
use crate::ui::card_dashboard::kill_and_reap;

struct AudioPreviewRunner {
    child: Option<std::process::Child>,
    preview_file: Option<PathBuf>,
}

impl AudioPreviewRunner {
    fn new() -> Self {
        Self {
            child: None,
            preview_file: None,
        }
    }

    fn reap_if_done(&mut self) -> bool {
        if self
            .child
            .as_mut()
            .is_some_and(|c| matches!(c.try_wait(), Ok(Some(_))))
        {
            self.child = None;
            return true;
        }
        false
    }

    fn preview(
        &mut self,
        source_path: &Path,
        bounds: &AudioBoundaries,
        media_dir: &Path,
        state: &mut AudioEditorState,
    ) {
        kill_and_reap(&mut self.child);
        let tmp_path = media_dir.join(format!(
            ".koto_trim_prev_{}_{}.opus",
            std::process::id(),
            chrono::Utc::now().timestamp_millis()
        ));
        match extract_audio_exact(source_path, bounds.start_ms, bounds.end_ms, &tmp_path) {
            Ok(()) => {
                if let Some(old) = self.preview_file.replace(tmp_path.clone()) {
                    let _ = std::fs::remove_file(old);
                }
                self.child = MediaExtractor::play_preview_audio(&tmp_path);
                state.previewing = self.child.is_some();
                state.status_msg = None;
            }
            Err(err) => state.status_msg = Some(format!("Preview failed: {err}")),
        }
    }
}

impl Drop for AudioPreviewRunner {
    fn drop(&mut self) {
        kill_and_reap(&mut self.child);
        if let Some(old) = self.preview_file.take() {
            let _ = std::fs::remove_file(old);
        }
    }
}

pub fn run_audio_editor_overlay(
    terminal: &mut DashboardTerminal,
    target_word: &str,
    sentence: &str,
    source_path: &Path,
    mut initial_bounds: AudioBoundaries,
    cfg: &AppConfig,
) -> Result<Option<AudioBoundaries>> {
    if initial_bounds.media_duration_ms.is_none() {
        if let Some(dur) = inspect_media_duration_ms(source_path) {
            initial_bounds.set_media_duration(dur);
        }
    }
    let mut state = AudioEditorState::new(initial_bounds, &cfg.audio_editor);
    let mut runner = AudioPreviewRunner::new();
    let mut dirty = true;

    loop {
        if runner.reap_if_done() {
            state.previewing = false;
            dirty = true;
        }
        if dirty {
            terminal.draw(|f| render_audio_editor(f, f.area(), target_word, sentence, &state))?;
            dirty = false;
        }
        let Some(outcome) = poll_audio_key(&mut state, &mut dirty)? else {
            continue;
        };
        dirty = true;
        match outcome {
            AudioEditorOutcome::Continue => {}
            AudioEditorOutcome::Cancel => return Ok(None),
            AudioEditorOutcome::Apply(bounds) => return Ok(Some(bounds)),
            AudioEditorOutcome::Preview(bounds) => {
                runner.preview(source_path, &bounds, &cfg.media_dir, &mut state);
            }
        }
    }
}

fn poll_audio_key(
    state: &mut AudioEditorState,
    dirty: &mut bool,
) -> Result<Option<AudioEditorOutcome>> {
    if !event::poll(Duration::from_millis(80))? {
        return Ok(None);
    }
    match event::read()? {
        Event::Resize(_, _) => {
            *dirty = true;
            Ok(None)
        }
        Event::Key(key) if key.kind == KeyEventKind::Press => Ok(Some(handle_audio_editor_key(
            state,
            key.code,
            key.modifiers,
        ))),
        _ => Ok(None),
    }
}
