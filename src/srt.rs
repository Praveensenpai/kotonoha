use anyhow::{Context, Result};
use regex::Regex;
use std::path::Path;
use std::sync::LazyLock;

static RE_HTML: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"<[^>]*>").ok());
static RE_ASS: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"\{[^}]*\}").ok());
static RE_FULL_PARENS: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"（[^）]*）").ok());
static RE_HALF_PARENS: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"\([^)]*\)").ok());
static RE_SPACES: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"\s+").ok());
static RE_SRT: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r"(?s)(\d+)\s*\n(\d{2}:\d{2}:\d{2}[,\.]\d{3})\s*-->\s*(\d{2}:\d{2}:\d{2}[,\.]\d{3})\s*\n(.*?)(?:\n\r?\n|\z)",
    )
    .ok()
});
static RE_ASS_LINE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r"(?i)Dialogue:\s*\d+,\s*(\d{1,2}:\d{2}:\d{2}[\.\,]\d{2,3}),\s*(\d{1,2}:\d{2}:\d{2}[\.\,]\d{2,3}),[^,]*,\s*([^,]*),\s*[^,]*,\s*[^,]*,\s*[^,]*,\s*[^,]*,\s*(.*)",
    )
    .ok()
});

mod ocr;
mod pgs;
mod pgs_render;
#[cfg(test)]
mod tests;

pub const SUBTITLE_EXTENSIONS: &[&str] = &["srt", "ass", "ssa", "vtt", "sup"];
const CONTIGUOUS_GAP_MS: u64 = 50;

pub fn is_subtitle_extension(ext: &str) -> bool {
    SUBTITLE_EXTENSIONS
        .iter()
        .any(|candidate| candidate.eq_ignore_ascii_case(ext))
}

#[derive(Debug, Clone)]
pub struct SubtitleSentence {
    pub index: usize,
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
    pub video_path: Option<std::path::PathBuf>,
    pub actor: Option<String>,
    pub review: Option<crate::preparation::Decision>,
}

struct RawSrtCue {
    index: usize,
    start_ms: u64,
    end_ms: u64,
    joined_text: String,
    lines: Vec<String>,
}

struct ActiveLine {
    index: usize,
    start_ms: u64,
    end_ms: u64,
    text: String,
}

impl ActiveLine {
    fn into_sentence(self) -> SubtitleSentence {
        SubtitleSentence {
            index: self.index,
            start_ms: self.start_ms,
            end_ms: self.end_ms,
            text: self.text,
            video_path: None,
            actor: None,
            review: None,
        }
    }
}

pub fn parse_subtitle(path: &Path) -> Result<Vec<SubtitleSentence>> {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();
    if ext == "sup" {
        return ocr::parse_sup(path);
    }

    let content = std::fs::read_to_string(path)
        .with_context(|| format!("Failed to read subtitle file at {}", path.display()))?;

    if ext == "ass" || ext == "ssa" {
        parse_ass(&content)
    } else {
        parse_srt(&content)
    }
}

pub fn format_sentences_as_srt(sentences: &[SubtitleSentence]) -> String {
    let mut out = String::new();
    for (idx, s) in sentences.iter().enumerate() {
        out.push_str(&format!(
            "{}\n{} --> {}\n{}\n\n",
            idx + 1,
            format_srt_timestamp(s.start_ms),
            format_srt_timestamp(s.end_ms),
            s.text
        ));
    }
    out
}

fn format_srt_timestamp(ms: u64) -> String {
    let hours = ms / 3_600_000;
    let mins = (ms % 3_600_000) / 60_000;
    let secs = (ms % 60_000) / 1_000;
    let millis = ms % 1_000;
    format!("{hours:02}:{mins:02}:{secs:02},{millis:03}")
}

fn strip_all(re: &LazyLock<Option<Regex>>, input: &str) -> String {
    re.as_ref().map_or_else(
        || input.to_string(),
        |r| r.replace_all(input, "").into_owned(),
    )
}

fn clean_text(text: &str) -> String {
    let cleaned = strip_all(&RE_HTML, text);
    let cleaned = strip_all(&RE_ASS, &cleaned);
    let cleaned = strip_all(&RE_FULL_PARENS, &cleaned);
    let cleaned = strip_all(&RE_HALF_PARENS, &cleaned);
    let flattened = cleaned
        .replace("\\N", " ")
        .replace("\\n", " ")
        .replace("\r\n", " ")
        .replace(['\n', '\r'], " ");

    RE_SPACES.as_ref().map_or_else(
        || flattened.trim().to_string(),
        |re| re.replace_all(flattened.trim(), " ").into_owned(),
    )
}

fn parse_time_srt(s: &str) -> Option<u64> {
    let mut parts = s.split(':');
    let h: u64 = parts.next()?.trim().parse().ok()?;
    let m: u64 = parts.next()?.trim().parse().ok()?;
    let sec_part = parts.next()?.trim();
    if parts.next().is_some() {
        return None;
    }
    let (sec_str, frac_str) = match sec_part.split_once([',', '.']) {
        Some((sec, frac)) => (sec, frac),
        None => (sec_part, "0"),
    };
    let secs: u64 = sec_str.parse().ok()?;
    let ms: u64 = match frac_str.len() {
        0 => 0,
        1 => frac_str.parse::<u64>().ok()? * 100,
        2 => frac_str.parse::<u64>().ok()? * 10,
        _ => frac_str.get(..3)?.parse().ok()?,
    };
    Some((h * 3600 + m * 60 + secs) * 1000 + ms)
}

fn parse_srt(content: &str) -> Result<Vec<SubtitleSentence>> {
    let mut raw_cues = Vec::new();
    let Some(re_srt) = RE_SRT.as_ref() else {
        return Ok(Vec::new());
    };

    for cap in re_srt.captures_iter(content) {
        let index: usize = cap[1].parse().unwrap_or(0);
        let start_str = &cap[2];
        let end_str = &cap[3];
        let raw_text = &cap[4];

        let lines: Vec<String> = raw_text
            .lines()
            .map(clean_text)
            .filter(|l| !l.is_empty())
            .collect();
        if lines.is_empty() {
            continue;
        }
        let joined_text = lines.join(" ");

        if let (Some(start_ms), Some(end_ms)) = (parse_time_srt(start_str), parse_time_srt(end_str))
        {
            raw_cues.push(RawSrtCue {
                index,
                start_ms,
                end_ms,
                joined_text,
                lines,
            });
        }
    }

    Ok(coalesce_srt_cues(merge_contiguous_duplicate_cues(raw_cues)))
}

fn merge_contiguous_duplicate_cues(mut raw_cues: Vec<RawSrtCue>) -> Vec<RawSrtCue> {
    raw_cues.sort_by_key(|c| (c.start_ms, c.end_ms, c.index));
    let mut merged: Vec<RawSrtCue> = Vec::with_capacity(raw_cues.len());
    let mut last_by_text: std::collections::HashMap<String, usize> =
        std::collections::HashMap::new();
    for cue in raw_cues {
        if let Some(&idx) = last_by_text.get(&cue.joined_text) {
            let prev = &mut merged[idx];
            if prev.lines == cue.lines
                && cue.start_ms <= prev.end_ms.saturating_add(CONTIGUOUS_GAP_MS)
                && prev.start_ms <= cue.end_ms.saturating_add(CONTIGUOUS_GAP_MS)
            {
                prev.start_ms = prev.start_ms.min(cue.start_ms);
                prev.end_ms = prev.end_ms.max(cue.end_ms);
                continue;
            }
        }
        let idx = merged.len();
        last_by_text.insert(cue.joined_text.clone(), idx);
        merged.push(cue);
    }
    merged
}

fn cues_share_contiguous_line(prev: &RawSrtCue, curr: &RawSrtCue) -> bool {
    if curr.start_ms > prev.end_ms.saturating_add(CONTIGUOUS_GAP_MS) {
        return false;
    }
    prev.lines.iter().any(|line| curr.lines.contains(line))
}

fn coalesce_srt_cues(raw_cues: Vec<RawSrtCue>) -> Vec<SubtitleSentence> {
    let mut result = Vec::with_capacity(raw_cues.len());
    let mut i = 0;

    while i < raw_cues.len() {
        let mut end = i + 1;
        while end < raw_cues.len() && cues_share_contiguous_line(&raw_cues[end - 1], &raw_cues[end])
        {
            end += 1;
        }

        let cluster = &raw_cues[i..end];
        let has_multiline = cluster.iter().any(|c| c.lines.len() > 1);
        if cluster.len() > 1 && has_multiline {
            result.extend(coalesce_overlap_cluster(cluster));
        } else {
            result.extend(cluster.iter().map(cue_to_sentence));
        }
        i = end;
    }

    result
}

fn cue_to_sentence(cue: &RawSrtCue) -> SubtitleSentence {
    SubtitleSentence {
        index: cue.index,
        start_ms: cue.start_ms,
        end_ms: cue.end_ms,
        text: cue.joined_text.clone(),
        video_path: None,
        actor: None,
        review: None,
    }
}

fn coalesce_overlap_cluster(cluster: &[RawSrtCue]) -> Vec<SubtitleSentence> {
    let mut active: Vec<ActiveLine> = Vec::new();
    let mut finished: Vec<SubtitleSentence> = Vec::new();

    for cue in cluster {
        flush_ended_lines(&mut active, &cue.lines, &mut finished);
        for line in &cue.lines {
            if let Some(entry) = active.iter_mut().find(|a| a.text == *line) {
                entry.end_ms = entry.end_ms.max(cue.end_ms);
            } else {
                active.push(ActiveLine {
                    index: cue.index,
                    start_ms: cue.start_ms,
                    end_ms: cue.end_ms,
                    text: line.clone(),
                });
            }
        }
    }

    finished.extend(active.into_iter().map(ActiveLine::into_sentence));

    finished.sort_by_key(|s| (s.start_ms, s.end_ms, s.index));
    finished
}

fn flush_ended_lines(
    active: &mut Vec<ActiveLine>,
    current_lines: &[String],
    finished: &mut Vec<SubtitleSentence>,
) {
    let mut idx = 0;
    while idx < active.len() {
        if current_lines.contains(&active[idx].text) {
            idx += 1;
            continue;
        }
        finished.push(active.remove(idx).into_sentence());
    }
}

fn parse_ass(content: &str) -> Result<Vec<SubtitleSentence>> {
    let mut result = Vec::new();
    let mut idx = 1;
    let Some(re_ass_line) = RE_ASS_LINE.as_ref() else {
        return Ok(Vec::new());
    };

    for line in content.lines() {
        if let Some(cap) = re_ass_line.captures(line) {
            let start_str = &cap[1];
            let end_str = &cap[2];
            let actor_raw = cap[3].trim();
            let actor = if actor_raw.is_empty() {
                None
            } else {
                Some(actor_raw.to_string())
            };
            let raw_text = &cap[4];

            let text = clean_text(raw_text);
            if text.is_empty() {
                continue;
            }

            if let (Some(start_ms), Some(end_ms)) =
                (parse_time_srt(start_str), parse_time_srt(end_str))
            {
                result.push(SubtitleSentence {
                    index: idx,
                    start_ms,
                    end_ms,
                    text,
                    video_path: None,
                    actor,
                    review: None,
                });
                idx += 1;
            }
        }
    }
    Ok(result)
}
