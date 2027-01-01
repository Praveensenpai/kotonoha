use super::{season::Episode, Provider};
use console::style;
use indicatif::{ProgressBar, ProgressStyle};
use std::io::IsTerminal;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub(crate) type StatusCb = Arc<dyn Fn(&str, f32) + Send + Sync>;

const TICK_INTERVAL: Duration = Duration::from_millis(80);
const BAR_TEMPLATE: &str =
    " {spinner:.cyan} {bar:20.green/black.bright} {pos}/{len}  {percent:>3}%  {elapsed}  {msg}";
const SPINNER_CHARS: &[&str] = &["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏", " "];

pub(super) struct Reporter {
    pb: Option<ProgressBar>,
    on_status: Option<StatusCb>,
    episode: u32,
    total_lines: usize,
    cached_lines: usize,
    done: usize,
    active: std::collections::BTreeSet<(usize, usize)>,
    started: Instant,
}

impl Reporter {
    #[cfg(test)]
    pub fn new(ep: &Episode, provider: Provider, total_lines: usize, cached: usize) -> Self {
        Self::new_with_status(ep, provider, total_lines, cached, None)
    }

    pub fn new_with_status(
        ep: &Episode,
        provider: Provider,
        total_lines: usize,
        cached: usize,
        on_status: Option<StatusCb>,
    ) -> Self {
        let interactive = std::io::stderr().is_terminal() && std::io::stdout().is_terminal();
        let pb = if interactive {
            println!(
                " {} · {}",
                style(format!("Preparing Episode {}", ep.number)).bold(),
                style(provider).cyan()
            );
            Some(build_bar(total_lines, cached))
        } else {
            println!(
                "[ep {}] starting with {provider} ({cached}/{total_lines} lines cached)",
                ep.number
            );
            None
        };
        if let Some(cb) = &on_status {
            let frac = ratio(cached, total_lines);
            cb(
                &format!(
                    "Ep {} · starting {provider} ({cached}/{total_lines} cached)",
                    ep.number
                ),
                frac,
            );
        }
        Self {
            pb,
            on_status,
            episode: ep.number,
            total_lines,
            cached_lines: cached,
            done: cached,
            active: Default::default(),
            started: Instant::now(),
        }
    }

    pub fn begin_batch(&mut self, range: (usize, usize)) {
        self.active.insert(range);
        self.refresh();
    }

    pub fn finish_batch(&mut self, range: (usize, usize), done: usize) {
        self.active.remove(&range);
        self.done = done;
        self.refresh();
    }

    fn refresh(&self) {
        let eta = eta_label(estimate_eta(
            self.done.saturating_sub(self.cached_lines),
            self.total_lines.saturating_sub(self.done),
            self.started.elapsed(),
        ));
        let ranges = self
            .active
            .iter()
            .map(|(lo, hi)| format!("{}–{hi}", lo + 1))
            .collect::<Vec<_>>()
            .join(", ");
        if let Some(cb) = &self.on_status {
            let pct = percent(self.done, self.total_lines);
            let msg = if ranges.is_empty() {
                format!(
                    "Ep {} · {}/{} ({pct}%) · {eta}",
                    self.episode, self.done, self.total_lines
                )
            } else {
                format!(
                    "Ep {} · lines {ranges} · {}/{} ({pct}%) · {eta}",
                    self.episode, self.done, self.total_lines
                )
            };
            cb(&msg, ratio(self.done, self.total_lines));
        }
        if let Some(pb) = &self.pb {
            pb.set_position(self.done as u64);
            if !ranges.is_empty() {
                pb.set_message(format!("{eta}\n   reviewing lines {}", style(ranges).dim()));
            }
        } else if !ranges.is_empty() {
            println!(
                "[ep {}] reviewing lines {ranges} · {}/{} ({}%) · {} · {eta}",
                self.episode,
                self.done,
                self.total_lines,
                percent(self.done, self.total_lines),
                format_duration(self.started.elapsed())
            );
        }
    }

    pub fn log_split(&self, range: (usize, usize), mid: usize, err: &anyhow::Error) {
        let msg = format!(
            "Retrying lines {}–{} as {}–{mid} and {}–{} ({err:#})",
            range.0 + 1,
            range.1,
            range.0 + 1,
            mid + 1,
            range.1
        );
        if let Some(cb) = &self.on_status {
            cb(
                &format!("Ep {} · {msg}", self.episode),
                ratio(self.done, self.total_lines),
            );
        }
        if let Some(pb) = &self.pb {
            pb.println(format!(" {} {msg}", style("!").yellow()));
            return;
        }
        println!("[ep {}] {msg}", self.episode);
    }

    pub fn finish_ok(&mut self, done_lines: usize) {
        let elapsed = format_duration(self.started.elapsed());
        if let Some(cb) = &self.on_status {
            cb(
                &format!(
                    "Ep {} · saved {done_lines}/{} lines in {elapsed}",
                    self.episode, self.total_lines
                ),
                1.0,
            );
        }
        if let Some(pb) = self.pb.take() {
            pb.finish_and_clear();
            println!(
                " {} Saved {done_lines}/{} lines for Episode {} in {elapsed}",
                style("✓").green().bold(),
                self.total_lines,
                self.episode,
            );
            return;
        }
        println!(
            "[ep {}] saved {done_lines}/{} lines in {elapsed}",
            self.episode, self.total_lines
        );
    }

    pub fn finish_paused(&mut self) {
        if let Some(pb) = self.pb.take() {
            pb.finish_and_clear();
        }
    }
}

impl Drop for Reporter {
    fn drop(&mut self) {
        if let Some(pb) = self.pb.take() {
            pb.finish_and_clear();
        }
    }
}

fn build_bar(total_lines: usize, cached: usize) -> ProgressBar {
    let pb = ProgressBar::new(total_lines as u64);
    if let Ok(style) = ProgressStyle::default_bar().template(BAR_TEMPLATE) {
        pb.set_style(style.tick_strings(SPINNER_CHARS).progress_chars("━╺─"));
    }
    pb.set_position(cached as u64);
    pb.enable_steady_tick(TICK_INTERVAL);
    pb
}

pub(super) fn estimate_eta(
    done_lines: usize,
    remaining_lines: usize,
    elapsed: Duration,
) -> Option<Duration> {
    if done_lines == 0 || remaining_lines == 0 {
        return None;
    }
    let per_line = elapsed.as_secs_f64() / done_lines as f64;
    Some(Duration::from_secs_f64(per_line * remaining_lines as f64))
}

pub(super) fn eta_label(eta: Option<Duration>) -> String {
    match eta {
        None => "eta calculating".to_owned(),
        Some(d) if d.as_secs() == 0 => "eta <1s".to_owned(),
        Some(d) => format!("eta ~{}", format_duration(d)),
    }
}

pub(super) fn format_duration(duration: Duration) -> String {
    let secs = duration.as_secs();
    if secs < 60 {
        return format!("{secs}s");
    }
    let mins = secs / 60;
    if mins < 60 {
        let rem = secs % 60;
        return format!("{mins}m {rem:02}s");
    }
    format!("{}h {:02}m", mins / 60, mins % 60)
}

fn percent(done: usize, total: usize) -> usize {
    if total == 0 {
        return 0;
    }
    (done * 100) / total
}

fn ratio(done: usize, total: usize) -> f32 {
    if total == 0 {
        return 0.0;
    }
    (done as f32 / total as f32).clamp(0.0, 1.0)
}
