use std::future::Future;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;

use slint::ComponentHandle;
use tokio::process::Command;
use tokio::sync::oneshot;
use tokio::task::Id;

use super::state::SharedState;
use crate::ui_types::MainWindow;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Mine,
    Queue(i32),
    Explore(i32),
    Online(i32),
}

pub enum Clip {
    File(PathBuf),
    Segment(PathBuf, u64, u64),
}

#[derive(Default)]
pub struct AudioPlayer {
    active: Option<(Source, Id, oneshot::Sender<()>)>,
}

impl AudioPlayer {
    pub fn stop(&mut self) {
        if let Some((_, _, cancel)) = self.active.take() {
            let _ = cancel.send(());
        }
    }

    fn finish(&mut self, id: tokio::task::Id) -> bool {
        if self
            .active
            .as_ref()
            .is_some_and(|(_, current, _)| *current == id)
        {
            self.active = None;
            return true;
        }
        false
    }
}

impl Drop for AudioPlayer {
    fn drop(&mut self) {
        self.stop();
    }
}

fn show_active(ui: &MainWindow, source: Option<Source>) {
    ui.set_mine_wave_playing(source == Some(Source::Mine));
    ui.set_queue_playing(match source {
        Some(Source::Queue(i)) => i,
        _ => -1,
    });
    ui.set_exp_playing(match source {
        Some(Source::Explore(i)) => i,
        _ => -1,
    });
    ui.set_nadeshiko_previewing(matches!(source, Some(Source::Online(_))));
    ui.set_nadeshiko_preview_idx(match source {
        Some(Source::Online(i)) => i,
        _ => -1,
    });
}

pub fn stop(ui: &MainWindow, state: &SharedState) {
    if let Ok(mut g) = state.lock() {
        g.audio.stop();
    }
    show_active(ui, None);
}

fn show_error(ui: &MainWindow, source: Source, message: String) {
    match source {
        Source::Mine => ui.set_mine_notice(message.into()),
        Source::Online(_) => ui.set_nadeshiko_error(message.into()),
        Source::Explore(_) => ui.set_exp_status(message.into()),
        Source::Queue(_) => ui.set_queue_status(message.into()),
    }
}

pub fn toggle(
    ui: &MainWindow,
    state: &SharedState,
    source: Source,
    prepare: impl Future<Output = Result<Clip, String>> + Send + 'static,
) {
    let Ok(mut g) = state.lock() else { return };
    let repeat = g.audio.active.as_ref().is_some_and(|(s, ..)| *s == source);
    g.audio.stop();
    if repeat {
        show_active(ui, None);
        return;
    }

    let weak = ui.as_weak();
    let st = Arc::clone(state);
    let (cancel, mut stopped) = oneshot::channel();
    let task = g.runtime.spawn(async move {
        let id = tokio::task::id();
        let prepared = tokio::select! {
            _ = &mut stopped => return,
            result = prepare => result,
        };
        let result = match prepared {
            Ok(clip) => play(clip, stopped).await,
            Err(err) => Err(err),
        };
        let _ = weak.upgrade_in_event_loop(move |win| {
            if !st.lock().is_ok_and(|mut g| g.audio.finish(id)) {
                return;
            }
            show_active(&win, None);
            if let Err(err) = result {
                show_error(&win, source, format!("Audio preview failed. {err}"));
            }
        });
    });
    g.audio.active = Some((source, task.id(), cancel));
    drop(g);
    show_active(ui, Some(source));
}

fn player_command(player: &str, clip: &Clip) -> Command {
    let mut cmd = Command::new(player);
    match player {
        "mpv" => {
            cmd.args([
                "--no-config",
                "--no-video",
                "--really-quiet",
                "--no-terminal",
            ]);
        }
        "ffplay" => {
            cmd.args(["-nodisp", "-autoexit", "-loglevel", "quiet"]);
        }
        _ => {}
    }
    let path = match clip {
        Clip::File(path) => path,
        Clip::Segment(path, start, end) => {
            let seek = *start;
            let length = end.saturating_sub(seek);
            let start = format!("{:.3}", seek as f64 / 1000.0);
            let duration = format!("{:.3}", length as f64 / 1000.0);
            if player == "mpv" {
                cmd.args([format!("--start={start}"), format!("--length={duration}")]);
            } else {
                cmd.args(["-ss", &start, "-t", &duration]);
            }
            path
        }
    };
    cmd.arg(path)
        .kill_on_drop(true)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    cmd
}

async fn play(clip: Clip, mut stopped: oneshot::Receiver<()>) -> Result<(), String> {
    let players: &[&str] = match clip {
        Clip::File(_) => &["mpv", "ffplay", "pw-play", "paplay"],
        Clip::Segment(..) => &["mpv", "ffplay"],
    };
    let mut error = "Install mpv or ffplay to preview audio.".to_string();
    for player in players {
        let result = match player_command(player, &clip).spawn() {
            Ok(mut child) => tokio::select! {
                status = child.wait() => status,
                _ = &mut stopped => {
                    let _ = child.kill().await;
                    return Ok(());
                }
            },
            Err(err) => Err(err),
        };
        match result {
            Ok(status) if status.success() => return Ok(()),
            Ok(_) => {
                error =
                    format!("{player} could not play this clip. Check the file and audio output.")
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => error = format!("Cannot run {player}. {e}"),
        }
    }
    Err(error)
}

pub fn cue(
    ui: &MainWindow,
    state: &SharedState,
    source: Source,
    segment: Option<(PathBuf, u64, u64)>,
) {
    toggle(ui, state, source, async move {
        let (video, start, end) = segment.ok_or("No video for this line.")?;
        Ok(Clip::Segment(
            video,
            start.saturating_sub(250),
            end.saturating_add(250),
        ))
    });
}

pub fn bind_auto_audio(ui: &MainWindow, state: &SharedState) {
    if let Ok(g) = state.lock() {
        ui.set_auto_audio(g.cfg.audio_editor.auto_audio);
    }
    let (weak, st) = (ui.as_weak(), Arc::clone(state));
    ui.on_toggle_auto(move || {
        let Some(win) = weak.upgrade() else { return };
        let enabled = !win.get_auto_audio();
        win.set_auto_audio(enabled);
        if let Ok(mut g) = st.lock() {
            g.cfg.audio_editor.auto_audio = enabled;
        }
        if enabled {
            autoplay(&win, &st, win.get_active_view());
        } else {
            stop(&win, &st);
        }
        if let Err(err) = crate::config::AppConfig::save_auto_audio(enabled) {
            let msg = format!("Could not save Auto audio. {err}").into();
            match win.get_active_view() {
                super::state::VIEW_QUEUE => win.set_queue_status(msg),
                super::state::VIEW_EXPLORE => win.set_exp_status(msg),
                _ => win.set_mine_notice(msg),
            }
        }
    });
}

pub fn autoplay(ui: &MainWindow, state: &SharedState, view: i32) {
    use super::state::{VIEW_EXPLORE, VIEW_MINE, VIEW_QUEUE};
    if !ui.get_auto_audio() || ui.get_active_view() != view {
        return;
    }
    let Ok(g) = state.lock() else { return };
    let source = match view {
        VIEW_MINE
            if ui.get_mine_has_card() && !ui.get_mine_loading() && !ui.get_nadeshiko_open() =>
        {
            Source::Mine
        }
        VIEW_QUEUE if !g.queue.lines.is_empty() => Source::Queue(g.queue.line_idx as i32),
        VIEW_EXPLORE if ui.get_exp_has_data() && !ui.get_exp_loading() => {
            let Some(exp) = &g.explore else { return };
            if exp.visible_indices.is_empty() {
                return;
            }
            Source::Explore(exp.selected_row as i32)
        }
        _ => return,
    };
    if g.audio.active.as_ref().is_some_and(|(s, ..)| *s == source) {
        return;
    }
    drop(g);
    match source {
        Source::Mine => super::mining_media::wave_toggle_play(ui, state),
        Source::Queue(i) => super::queue_ctrl::preview_line(ui, state, i),
        Source::Explore(i) => super::explore_ctrl::preview_audio(ui, state, i),
        Source::Online(_) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_trim_does_not_add_extra_padding() {
        let clip = Clip::Segment("K-ON!! E24.mkv".into(), 665386, 669556);
        let player = player_command("mpv", &clip);
        let args: Vec<_> = player.as_std().get_args().collect();
        assert!(args.iter().any(|arg| *arg == "--start=665.386"));
        assert!(args.iter().any(|arg| *arg == "--length=4.170"));
        assert_eq!(
            args.last().and_then(|arg| arg.to_str()),
            Some("K-ON!! E24.mkv")
        );
    }

    #[tokio::test]
    async fn stale_completion_cannot_clear_another_preview() {
        let old = tokio::spawn(async {});
        let current = tokio::spawn(async {});
        let (cancel, stopped) = oneshot::channel();
        let mut player = AudioPlayer {
            active: Some((Source::Online(1), current.id(), cancel)),
        };
        assert!(!player.finish(old.id()));
        player.stop();
        assert!(stopped.await.is_ok());
        assert!(player.active.is_none());
    }
}
