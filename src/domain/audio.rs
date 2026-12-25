use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioBoundaries {
    pub start_ms: u64,
    pub end_ms: u64,
    pub default_start_ms: u64,
    pub default_end_ms: u64,
    pub media_duration_ms: Option<u64>,
    pub is_sentence_only: bool,
}

impl AudioBoundaries {
    pub fn for_local_cue(cue_start_ms: u64, cue_end_ms: u64, padding_secs: f64) -> Self {
        let pad_ms = (padding_secs.max(0.0) * 1000.0).round() as u64;
        let start_ms = cue_start_ms.saturating_sub(pad_ms);
        let raw_end = cue_end_ms.saturating_add(pad_ms);
        let end_ms = raw_end.max(start_ms.saturating_add(500));
        Self {
            start_ms,
            end_ms,
            default_start_ms: start_ms,
            default_end_ms: end_ms,
            media_duration_ms: None,
            is_sentence_only: false,
        }
    }

    pub fn for_sentence_clip(duration_ms: u64) -> Self {
        let safe_end = duration_ms.max(1);
        Self {
            start_ms: 0,
            end_ms: safe_end,
            default_start_ms: 0,
            default_end_ms: safe_end,
            media_duration_ms: Some(safe_end),
            is_sentence_only: true,
        }
    }

    pub fn duration_ms(&self) -> u64 {
        self.end_ms.saturating_sub(self.start_ms)
    }

    pub fn start_offset_ms(&self) -> i64 {
        self.start_ms as i64 - self.default_start_ms as i64
    }

    pub fn end_offset_ms(&self) -> i64 {
        self.end_ms as i64 - self.default_end_ms as i64
    }

    pub fn is_custom(&self) -> bool {
        self.start_ms != self.default_start_ms || self.end_ms != self.default_end_ms
    }

    pub fn effective_min_duration(&self, configured_min_ms: u64) -> u64 {
        match self.media_duration_ms {
            Some(total) => configured_min_ms.min(total).max(1),
            None => configured_min_ms.max(1),
        }
    }

    pub fn adjust_start(&mut self, delta_ms: i64, min_duration_ms: u64) {
        let min_len = self.effective_min_duration(min_duration_ms);
        let max_start = self.end_ms.saturating_sub(min_len);
        let next = if delta_ms < 0 {
            self.start_ms.saturating_sub(delta_ms.unsigned_abs())
        } else {
            self.start_ms.saturating_add(delta_ms as u64)
        };
        self.start_ms = next.min(max_start);
    }

    pub fn adjust_end(&mut self, delta_ms: i64, min_duration_ms: u64) {
        let min_len = self.effective_min_duration(min_duration_ms);
        let min_end = self.start_ms.saturating_add(min_len);
        let raw_next = if delta_ms < 0 {
            self.end_ms.saturating_sub(delta_ms.unsigned_abs())
        } else {
            self.end_ms.saturating_add(delta_ms as u64)
        };
        let clamped = match self.media_duration_ms {
            Some(max_dur) => raw_next.min(max_dur.max(min_end)),
            None => raw_next,
        };
        self.end_ms = clamped.max(min_end);
    }

    pub fn reset(&mut self) {
        self.start_ms = self.default_start_ms;
        self.end_ms = self.default_end_ms;
    }

    pub fn set_media_duration(&mut self, duration_ms: u64) {
        if duration_ms == 0 {
            return;
        }
        self.media_duration_ms = Some(duration_ms);
        if self.end_ms > duration_ms {
            self.end_ms = duration_ms;
        }
        if self.default_end_ms > duration_ms {
            self.default_end_ms = duration_ms;
        }
        if self.start_ms >= self.end_ms {
            self.start_ms = self.end_ms.saturating_sub(1);
        }
    }

    pub fn media_stem(&self, base_stem: &str) -> String {
        if self.is_custom() {
            format!("{base_stem}_t{}_{}", self.start_ms, self.end_ms)
        } else {
            base_stem.to_string()
        }
    }
}
