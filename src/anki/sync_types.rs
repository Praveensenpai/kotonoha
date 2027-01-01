#[derive(Debug, Clone)]
pub struct SyncProgress {
    pub message: String,
    pub fraction: f32, // <0 indeterminate
}

impl SyncProgress {
    pub fn stage(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            fraction: -1.0,
        }
    }

    pub fn card(done: usize, total: usize, message: impl Into<String>) -> Self {
        let fraction = if total == 0 {
            1.0
        } else {
            (done as f32 / total as f32).clamp(0.0, 1.0)
        };
        Self {
            message: message.into(),
            fraction,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncOutcome {
    Added,
    Updated,
    Linked,
    Unchanged,
}

impl SyncOutcome {
    pub fn label(self) -> &'static str {
        match self {
            Self::Added => "+ added",
            Self::Updated => "↻ updated",
            Self::Linked => "= linked",
            Self::Unchanged => "= unchanged",
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct SyncStats {
    added: usize,
    linked: usize,
    updated: usize,
    unchanged: usize,
}

impl SyncStats {
    pub fn record(&mut self, outcome: SyncOutcome) {
        match outcome {
            SyncOutcome::Added => self.added += 1,
            SyncOutcome::Linked => self.linked += 1,
            SyncOutcome::Updated => self.updated += 1,
            SyncOutcome::Unchanged => self.unchanged += 1,
        }
    }

    pub fn summary(&self) -> String {
        let mut parts = Vec::new();
        for (count, label) in [
            (self.added, "added"),
            (self.linked, "linked"),
            (self.updated, "updated"),
            (self.unchanged, "unchanged"),
        ] {
            if count > 0 {
                parts.push(format!("{count} {label}"));
            }
        }
        if parts.is_empty() {
            "All cards already synced".to_string()
        } else {
            parts.join(", ")
        }
    }
}
