use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::{Arc, Mutex};

use slint::{Image, Rgba8Pixel, SharedPixelBuffer};

use crate::config::AppConfig;
use crate::dict::pitch::split_morae;
use crate::domain::{ExampleIdentity, SentenceExample};
use crate::media::MediaExtractor;
use crate::nlp::JapaneseTokenizer;
use crate::providers::nadeshiko::rank::OnlineFilter;
use crate::queue::QueueEntry;
use crate::reports::ReportEntry;
use crate::session::controller::SessionController;
use crate::srt::SubtitleSentence;
use crate::ui_types::PitchMora;

/// View index mapping shared with `ui/app.slint`.
pub const VIEW_HOME: i32 = 0;
pub const VIEW_MINE: i32 = 1;
pub const VIEW_EXPLORE: i32 = 2;
pub const VIEW_QUEUE: i32 = 3;
pub const VIEW_BUNDLES: i32 = 4;
pub const VIEW_REPORTS: i32 = 5;
pub const VIEW_VOCAB: i32 = 6;
pub const VIEW_SETTINGS: i32 = 7;
pub const VIEW_DOCTOR: i32 = 8;

/// Initial screen requested when launching the GUI binary.
#[derive(Debug, Clone)]
pub enum LaunchMode {
    Home,
    Mine(Vec<PathBuf>),
    Explore(Vec<PathBuf>),
    Queue,
    Bundles,
    Reports,
    Vocab(i32),
    Settings,
}

/// Manages at most one active external audio preview subprocess.
#[derive(Default)]
pub struct AudioPlayer {
    child: Option<Child>,
}

impl AudioPlayer {
    pub fn stop(&mut self) {
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }

    pub fn is_playing(&mut self) -> bool {
        let Some(ref mut child) = self.child else {
            return false;
        };
        match child.try_wait() {
            Ok(None) => true,
            _ => {
                self.child = None;
                false
            }
        }
    }

    pub fn play_file(&mut self, path: &Path) -> bool {
        self.stop();
        self.child = MediaExtractor::play_preview_audio(path);
        self.child.is_some()
    }

    pub fn play_segment(&mut self, video: &Path, start_ms: u64, end_ms: u64) -> bool {
        self.stop();
        self.child = MediaExtractor::play_subtitle_segment(video, start_ms, end_ms);
        self.child.is_some()
    }
}

impl Drop for AudioPlayer {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Cached online search state while the Nadeshiko drawer is open.
pub struct NadeshikoState {
    pub target_word: String,
    pub all_results: Vec<SentenceExample>,
    pub visible_indices: Vec<usize>,
    pub filter: OnlineFilter,
    pub has_more: bool,
    pub next_cursor: Option<String>,
    pub stale_cache: bool,
}

impl Default for NadeshikoState {
    fn default() -> Self {
        Self {
            target_word: String::new(),
            all_results: Vec::new(),
            visible_indices: Vec::new(),
            filter: OnlineFilter::Recommended,
            has_more: false,
            next_cursor: None,
            stale_cache: false,
        }
    }
}

/// Cached explore-mode state; dropped whenever leaving back to Home.
pub struct ExploreState {
    pub sentences: Vec<crate::gui::explore_item::ExploreLine>,
    pub visible_indices: Vec<usize>,
    pub selected_row: usize,
    pub filter: i32,
    pub sort_timeline: bool,
    pub search: String,
    pub queued_cards: HashMap<(usize, String), crate::miner::CandidateSentence>,
    pub video_path: Option<PathBuf>,
    pub all_subs: Vec<SubtitleSentence>,
    pub dict_cache: HashMap<String, String>,
    pub known: std::collections::HashSet<String>,
    pub ignored: std::collections::HashSet<String>,
}

/// Cached MPV queue browser state.
pub struct QueueState {
    pub entries: Vec<QueueEntry>,
    pub subs_by_video: HashMap<PathBuf, Vec<SubtitleSentence>>,
    pub entry_idx: usize,
    pub window_ms: u64,
    pub line_idx: usize,
    pub word_idx: usize,
    pub show_all_tokens: bool,
    pub mined_words: std::collections::HashSet<String>,
    pub lines: Vec<crate::gui::queue_ctrl::GuiQueueLine>,
}

impl Default for QueueState {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            subs_by_video: HashMap::new(),
            entry_idx: 0,
            window_ms: 10_000,
            line_idx: 0,
            word_idx: 0,
            show_all_tokens: false,
            mined_words: std::collections::HashSet::new(),
            lines: Vec::new(),
        }
    }
}

/// Central mutable state shared safely between Slint UI callbacks and Tokio tasks.
pub struct GuiState {
    pub runtime: tokio::runtime::Handle,
    pub cfg: AppConfig,
    pub http: Arc<reqwest::Client>,
    pub tokenizer: Option<Arc<JapaneseTokenizer>>,
    pub session: Option<SessionController>,
    pub active_identity: Option<ExampleIdentity>,
    pub active_audio_path: Option<PathBuf>,
    pub active_senses: Vec<String>,
    pub grammar_cache_text: HashMap<ExampleIdentity, String>,
    pub wave_range_ms: (u64, u64),
    pub audio: AudioPlayer,
    pub nadeshiko: NadeshikoState,
    pub explore: Option<ExploreState>,
    pub queue: QueueState,
    pub reports: Vec<ReportEntry>,
    pub filtered_reports: Vec<usize>,
    pub report_selected: usize,
    pub bundles: Vec<crate::db::entities::bundled_media::Model>,
    pub vocab_mode: i32,
    pub vocab_all: Vec<(String, String)>,
}

pub type SharedState = Arc<Mutex<GuiState>>;

impl GuiState {
    pub fn new(runtime: tokio::runtime::Handle, cfg: AppConfig) -> Self {
        Self {
            runtime,
            cfg,
            http: Arc::new(crate::ai::build_http_client()),
            tokenizer: None,
            session: None,
            active_identity: None,
            active_audio_path: None,
            active_senses: Vec::new(),
            grammar_cache_text: HashMap::new(),
            wave_range_ms: (0, 1000),
            audio: AudioPlayer::default(),
            nadeshiko: NadeshikoState::default(),
            explore: None,
            queue: QueueState::default(),
            reports: Vec::new(),
            filtered_reports: Vec::new(),
            report_selected: 0,
            bundles: Vec::new(),
            vocab_mode: 0,
            vocab_all: Vec::new(),
        }
    }

    /// Release heavy NLP/session buffers when returning to Home Hub.
    pub fn release_heavy_state(&mut self) {
        self.audio.stop();
        self.session = None;
        self.active_identity = None;
        self.active_audio_path = None;
        self.active_senses.clear();
        self.grammar_cache_text.clear();
        self.explore = None;
        self.queue.subs_by_video.clear();
        self.queue.lines.clear();
        self.tokenizer = None;
    }
}

/// Decode a JPEG/PNG image file into raw RGBA pixels (`Send + Sync` for worker threads).
pub fn load_rgba_image(path: &Path) -> Option<(Vec<u8>, u32, u32)> {
    let bytes = std::fs::read(path).ok()?;
    let decoded = image::load_from_memory(&bytes).ok()?.to_rgba8();
    let (w, h) = (decoded.width(), decoded.height());
    Some((decoded.into_raw(), w, h))
}

/// Convert raw RGBA pixels into a Slint `Image` (must run on UI thread).
pub fn rgba_to_slint_image(raw: (Vec<u8>, u32, u32)) -> Image {
    let buffer = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(&raw.0, raw.1, raw.2);
    Image::from_rgba8(buffer)
}

/// Split a Japanese sentence into `(before, matched, after)` for inline highlight.
pub fn split_sentence_highlight(
    text: &str,
    surface: &str,
    lemma: &str,
) -> (String, String, String) {
    let needle = if !surface.is_empty() && text.contains(surface) {
        surface
    } else if !lemma.is_empty() && text.contains(lemma) {
        lemma
    } else {
        return (text.to_string(), String::new(), String::new());
    };
    let Some(pos) = text.find(needle) else {
        return (text.to_string(), String::new(), String::new());
    };
    let end = pos + needle.len();
    (
        text[..pos].to_string(),
        text[pos..end].to_string(),
        text[end..].to_string(),
    )
}

/// Convert reading + pitch-accent drop number into mathematically exact Slint mora contour items.
pub fn build_pitch_morae(reading: &str, pitch_str: &str) -> (String, Vec<PitchMora>) {
    let Ok(pitch_num) = pitch_str.trim().parse::<usize>() else {
        let label = if pitch_str.trim().is_empty() {
            String::new()
        } else {
            format!("[{}]", pitch_str.trim())
        };
        return (label, Vec::new());
    };
    let morae = split_morae(reading);
    let total = morae.len();
    if total == 0 {
        return (format!("[{pitch_num}]"), Vec::new());
    }
    let mut highs = vec![false; total];
    if pitch_num == 1 {
        highs[0] = true;
    } else if pitch_num == 0 || pitch_num >= total {
        for flag in highs.iter_mut().skip(1) {
            *flag = true;
        }
    } else {
        for flag in highs.iter_mut().take(pitch_num).skip(1) {
            *flag = true;
        }
    }
    let mut out = Vec::with_capacity(total);
    for (idx, mora) in morae.into_iter().enumerate() {
        let high = highs[idx];
        let drop_after = high && highs.get(idx + 1).is_some_and(|next| !*next);
        out.push(PitchMora {
            text: mora.into(),
            high,
            drop_after,
        });
    }
    let kind = match pitch_num {
        0 => "平板",
        1 => "頭高",
        n if n == total => "尾高",
        _ => "中高",
    };
    (format!("[{pitch_num}] {kind}"), out)
}

/// Open a native file picker for Japanese media, subtitles, or `.koto` bundles.
pub fn pick_media_dialog() -> Vec<PathBuf> {
    rfd::FileDialog::new()
        .set_title("Select video, subtitle, or .koto bundle")
        .add_filter(
            "Media & Subtitles",
            &[
                "mkv", "mp4", "webm", "avi", "srt", "ass", "ssa", "vtt", "koto",
            ],
        )
        .pick_files()
        .unwrap_or_default()
}
