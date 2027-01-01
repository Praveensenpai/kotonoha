use std::path::PathBuf;

use slint::{ModelRc, VecModel, Weak};

use crate::ui_types::{MainWindow, ProgressStep};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepState {
    Pending = 0,
    Active = 1,
    Done = 2,
    Error = 3,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProgressTarget {
    Mine,
    Explore,
    Queue,
}

#[derive(Clone)]
pub struct StepTracker {
    weak: Weak<MainWindow>,
    target: ProgressTarget,
    title: String,
    detail: String,
    progress: f32,
    steps: Vec<(String, String, StepState)>,
}

impl StepTracker {
    pub fn new(
        weak: Weak<MainWindow>,
        target: ProgressTarget,
        title: impl Into<String>,
        labels: &[&str],
    ) -> Self {
        let steps = labels
            .iter()
            .map(|l| ((*l).to_string(), String::new(), StepState::Pending))
            .collect();
        Self {
            weak,
            target,
            title: title.into(),
            detail: String::new(),
            progress: -1.0,
            steps,
        }
    }

    pub fn activate(&mut self, idx: usize, detail: impl Into<String>) {
        let detail = detail.into();
        for (i, (_, _, st)) in self.steps.iter_mut().enumerate() {
            if i < idx && *st == StepState::Active {
                *st = StepState::Done;
            }
        }
        if let Some((_, d, st)) = self.steps.get_mut(idx) {
            *st = StepState::Active;
            *d = detail.clone();
        }
        self.detail = detail;
        if !self.steps.is_empty() {
            self.progress = idx as f32 / self.steps.len() as f32;
        }
        self.push();
    }

    pub fn update_detail(&mut self, idx: usize, detail: impl Into<String>) {
        let detail = detail.into();
        if let Some((_, d, _)) = self.steps.get_mut(idx) {
            *d = detail.clone();
        }
        self.detail = detail;
        self.push();
    }

    pub fn update_step_progress(&mut self, idx: usize, detail: impl Into<String>, progress: f32) {
        let detail = detail.into();
        if let Some((_, d, _)) = self.steps.get_mut(idx) {
            *d = detail.clone();
        }
        self.detail = detail;
        self.progress = progress;
        self.push();
    }

    pub fn done(&mut self, idx: usize, detail: impl Into<String>) {
        if let Some((_, d, st)) = self.steps.get_mut(idx) {
            *st = StepState::Done;
            *d = detail.into();
        }
        if !self.steps.is_empty() {
            let completed = self
                .steps
                .iter()
                .filter(|(_, _, st)| matches!(st, StepState::Done | StepState::Error))
                .count();
            self.progress = completed as f32 / self.steps.len() as f32;
        }
        self.push();
    }

    pub fn fail(&mut self, idx: usize, detail: impl Into<String>) {
        let detail = detail.into();
        if let Some((_, d, st)) = self.steps.get_mut(idx) {
            *st = StepState::Error;
            *d = detail.clone();
        }
        self.detail = detail;
        self.push();
    }

    pub fn step_label(&self) -> String {
        let total = self.steps.len();
        if total == 0 {
            return String::new();
        }
        let active = self
            .steps
            .iter()
            .position(|(_, _, st)| *st == StepState::Active);
        if let Some(i) = active {
            return format!("{}/{total}", i + 1);
        }
        let done = self
            .steps
            .iter()
            .filter(|(_, _, st)| matches!(st, StepState::Done | StepState::Error))
            .count();
        format!("{done}/{total}")
    }

    pub fn push(&self) {
        let target = self.target;
        let title = self.title.clone();
        let detail = self.detail.clone();
        let step_label = self.step_label();
        let progress = self.progress;
        let snapshot = self.steps.clone();
        let _ = self.weak.upgrade_in_event_loop(move |win| {
            let rows: Vec<ProgressStep> = snapshot
                .into_iter()
                .map(|(label, detail, state)| ProgressStep {
                    label: label.into(),
                    detail: detail.into(),
                    state: state as i32,
                })
                .collect();
            let model = ModelRc::new(VecModel::from(rows));
            match target {
                ProgressTarget::Mine => {
                    win.set_mine_load_title(title.into());
                    win.set_mine_notice(detail.into());
                    win.set_mine_load_step(step_label.into());
                    win.set_mine_load_progress(progress);
                    win.set_mine_load_steps(model);
                }
                ProgressTarget::Explore => {
                    win.set_exp_load_title(title.into());
                    win.set_exp_status(detail.into());
                    win.set_exp_load_step(step_label.into());
                    win.set_exp_load_progress(progress);
                    win.set_exp_load_steps(model);
                }
                ProgressTarget::Queue => {
                    win.set_queue_load_title(title.into());
                    win.set_queue_status(detail.into());
                    win.set_queue_load_step(step_label.into());
                    win.set_queue_load_progress(progress);
                    win.set_queue_load_steps(model);
                }
            }
        });
    }
}

pub fn set_mine_card_loading(ui: &MainWindow, title: &str, detail: &str) {
    ui.set_mine_loading(true);
    ui.set_mine_load_title(title.into());
    ui.set_mine_notice(detail.into());
    ui.set_mine_load_step(String::new().into());
    ui.set_mine_load_progress(-1.0);
    ui.set_mine_load_steps(ModelRc::new(VecModel::from(Vec::<ProgressStep>::new())));
}

pub fn push_mine_card_progress(weak: &Weak<MainWindow>, detail: impl Into<String>, progress: f32) {
    let detail = detail.into();
    let _ = weak.upgrade_in_event_loop(move |win| {
        win.set_mine_notice(detail.into());
        win.set_mine_load_progress(progress);
    });
}

pub fn push_home_status(weak: &Weak<MainWindow>, text: impl Into<String>, progress: f32) {
    let text = text.into();
    let _ = weak.upgrade_in_event_loop(move |win| {
        win.set_home_status(text.into());
        win.set_home_progress(progress);
    });
}

pub fn push_bundle_status(weak: &Weak<MainWindow>, text: impl Into<String>) {
    let text = text.into();
    let _ = weak.upgrade_in_event_loop(move |win| {
        win.set_bundle_status(text.into());
    });
}

pub fn push_nadeshiko_status(weak: &Weak<MainWindow>, text: impl Into<String>) {
    let text = text.into();
    let _ = weak.upgrade_in_event_loop(move |win| {
        win.set_nadeshiko_status(text.into());
    });
}

pub fn push_grammar_status(weak: &Weak<MainWindow>, text: impl Into<String>) {
    let text = text.into();
    let _ = weak.upgrade_in_event_loop(move |win| {
        win.set_mine_grammar_status(text.into());
    });
}

pub fn file_list_summary(paths: &[PathBuf]) -> String {
    let Some(first) = paths.first() else {
        return "selected file(s)".to_string();
    };
    let name = first
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("episode");
    if paths.len() == 1 {
        name.to_string()
    } else {
        format!("{name} + {} more", paths.len() - 1)
    }
}

pub fn plural(count: usize, word: &str) -> String {
    if count == 1 {
        format!("{count} {word}")
    } else {
        format!("{count} {word}s")
    }
}
