use anyhow::{bail, Context, Result};
use console::style;
use indicatif::{ProgressBar, ProgressStyle};
use rayon::prelude::*;
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use super::pgs::{decode_sup_cues, PgsCue};
use super::{clean_text, format_sentences_as_srt, parse_srt, SubtitleSentence};

const TESSDATA_BASE_URL: &str =
    "https://raw.githubusercontent.com/tesseract-ocr/tessdata_best/main";
const CONTIGUOUS_TEXT_GAP_MS: u64 = 100;

#[derive(Debug, Clone)]
struct TesseractConfig {
    tessdata_dir: Option<PathBuf>,
    has_vert: bool,
}

#[derive(Debug, Clone, Copy)]
struct OcrJob<'a> {
    hash: u64,
    width: u16,
    height: u16,
    pgm_bytes: &'a [u8],
}

pub(super) fn parse_sup(path: &Path) -> Result<Vec<SubtitleSentence>> {
    let bytes = std::fs::read(path)
        .with_context(|| format!("Failed to read .sup subtitle at {}", path.display()))?;
    let fingerprint = format!("{:x}", md5::compute(&bytes));

    if let Some(cached) = try_load_cached_srt(&fingerprint) {
        return Ok(cached);
    }

    let cues = decode_sup_cues(&bytes)?;
    if cues.is_empty() {
        return Ok(Vec::new());
    }

    let tess_cfg = ensure_tesseract_ready()?;
    let sentences = ocr_pgs_cues(&cues, &tess_cfg, path)?;
    save_cached_srt(&fingerprint, &sentences);
    Ok(sentences)
}

fn ocr_cache_path(fingerprint: &str) -> PathBuf {
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
    let cache_root = dirs::cache_dir()
        .map(|p| p.join("kotonoha"))
        .unwrap_or_else(|| home.join(".cache/kotonoha"));
    cache_root
        .join("sup_ocr")
        .join(format!("{fingerprint}.srt"))
}

fn try_load_cached_srt(fingerprint: &str) -> Option<Vec<SubtitleSentence>> {
    let cache_path = ocr_cache_path(fingerprint);
    let content = std::fs::read_to_string(cache_path).ok()?;
    let parsed = parse_srt(&content).ok()?;
    (!parsed.is_empty()).then_some(parsed)
}

fn save_cached_srt(fingerprint: &str, sentences: &[SubtitleSentence]) {
    if sentences.is_empty() {
        return;
    }
    let cache_path = ocr_cache_path(fingerprint);
    if let Some(parent) = cache_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let srt_text = format_sentences_as_srt(sentences);
    let _ = std::fs::write(cache_path, srt_text);
}

fn ensure_tesseract_ready() -> Result<TesseractConfig> {
    let output = Command::new("tesseract")
        .arg("--list-langs")
        .output()
        .map_err(|e| {
            anyhow::anyhow!(
                "Failed to run 'tesseract' for .sup OCR ({}). Install tesseract-ocr to parse Blu-ray .sup subtitles.",
                e
            )
        })?;

    if !output.status.success() {
        bail!("'tesseract --list-langs' failed; verify your tesseract installation.");
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let langs: Vec<&str> = stdout.lines().skip(1).map(str::trim).collect();
    if langs.contains(&"jpn") {
        return Ok(TesseractConfig {
            tessdata_dir: None,
            has_vert: langs.contains(&"jpn_vert"),
        });
    }

    let tess_dir = local_tessdata_dir();
    std::fs::create_dir_all(&tess_dir)?;
    ensure_traineddata(&tess_dir, "jpn")?;
    let has_vert = ensure_traineddata(&tess_dir, "jpn_vert").is_ok();

    Ok(TesseractConfig {
        tessdata_dir: Some(tess_dir),
        has_vert,
    })
}

fn local_tessdata_dir() -> PathBuf {
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
    dirs::data_dir()
        .map(|p| p.join("kotonoha/tessdata"))
        .unwrap_or_else(|| home.join(".local/share/kotonoha/tessdata"))
}

fn ensure_traineddata(dir: &Path, lang: &str) -> Result<()> {
    let target = dir.join(format!("{lang}.traineddata"));
    if target.exists() {
        return Ok(());
    }

    let url = format!("{TESSDATA_BASE_URL}/{lang}.traineddata");
    println!(
        " {} Downloading Tesseract {} model for .sup OCR...",
        style("📥").cyan(),
        style(lang).yellow().bold()
    );

    let bytes = download_bytes_blocking(&url)
        .with_context(|| format!("Failed to download {lang}.traineddata from {url}"))?;
    let tmp_path = dir.join(format!("{lang}.traineddata.tmp"));
    std::fs::write(&tmp_path, bytes)?;
    std::fs::rename(&tmp_path, &target)?;
    Ok(())
}

fn download_bytes_blocking(url: &str) -> Result<Vec<u8>> {
    let url = url.to_string();
    std::thread::spawn(move || -> Result<Vec<u8>> {
        let client = reqwest::blocking::Client::builder()
            .timeout(std::time::Duration::from_secs(60))
            .build()?;
        let resp = client.get(&url).send()?.error_for_status()?;
        Ok(resp.bytes()?.to_vec())
    })
    .join()
    .map_err(|_| anyhow::anyhow!("Download thread panicked"))?
}

fn ocr_pgs_cues(
    cues: &[PgsCue],
    cfg: &TesseractConfig,
    path: &Path,
) -> Result<Vec<SubtitleSentence>> {
    let unique_jobs = collect_unique_jobs(cues);
    let pb = create_ocr_progress_bar(unique_jobs.len(), path);

    let results: Vec<(u64, String)> = unique_jobs
        .par_iter()
        .map(|job| {
            let text = run_tesseract_on_cue(job, cfg).unwrap_or_default();
            pb.inc(1);
            (job.hash, clean_japanese_ocr_text(&text))
        })
        .collect();
    pb.finish_and_clear();

    let text_by_hash: HashMap<u64, String> = results.into_iter().collect();
    Ok(assemble_sentences(cues, &text_by_hash))
}

fn collect_unique_jobs(cues: &[PgsCue]) -> Vec<OcrJob<'_>> {
    let mut seen = std::collections::HashSet::with_capacity(cues.len());
    let mut jobs = Vec::with_capacity(cues.len());
    for cue in cues {
        if seen.insert(cue.bitmap_hash) {
            jobs.push(OcrJob {
                hash: cue.bitmap_hash,
                width: cue.width,
                height: cue.height,
                pgm_bytes: &cue.pgm_bytes,
            });
        }
    }
    jobs
}

fn create_ocr_progress_bar(total: usize, path: &Path) -> ProgressBar {
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("subtitles.sup");
    let pb = ProgressBar::new(total as u64);
    if let Ok(tpl) = ProgressStyle::default_bar()
        .template(" {spinner:.cyan} OCR [{bar:28.cyan/dim}] {pos}/{len} ({eta}) {msg}")
    {
        pb.set_style(tpl.progress_chars("█▓░"));
    }
    pb.set_message(name.to_string());
    pb
}

fn run_tesseract_on_cue(job: &OcrJob<'_>, cfg: &TesseractConfig) -> Result<String> {
    let is_vertical = cfg.has_vert && (job.height as f32) > (job.width as f32 * 1.35);
    let lang = if is_vertical { "jpn_vert" } else { "jpn" };
    let psm = if is_vertical { "5" } else { "6" };

    let mut cmd = Command::new("tesseract");
    cmd.env("OMP_THREAD_LIMIT", "1")
        .args(["stdin", "stdout", "-l", lang, "--psm", psm]);
    if let Some(dir) = &cfg.tessdata_dir {
        cmd.arg("--tessdata-dir").arg(dir);
    }
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());

    let mut child = cmd.spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(job.pgm_bytes)?;
    }
    let output = child.wait_with_output()?;
    if !output.status.success() {
        return Ok(String::new());
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn assemble_sentences(
    cues: &[PgsCue],
    text_by_hash: &HashMap<u64, String>,
) -> Vec<SubtitleSentence> {
    let mut sentences: Vec<SubtitleSentence> = Vec::new();

    for cue in cues {
        let Some(text) = text_by_hash.get(&cue.bitmap_hash) else {
            continue;
        };
        if text.is_empty() {
            continue;
        }
        if let Some(prev) = sentences.last_mut() {
            if prev.text == *text && cue.start_ms <= prev.end_ms + CONTIGUOUS_TEXT_GAP_MS {
                prev.end_ms = prev.end_ms.max(cue.end_ms);
                continue;
            }
        }
        let idx = sentences.len() + 1;
        sentences.push(SubtitleSentence {
            index: idx,
            start_ms: cue.start_ms,
            end_ms: cue.end_ms,
            text: text.clone(),
            video_path: None,
            actor: None,
            review: None,
        });
    }

    sentences
}

pub(super) fn clean_japanese_ocr_text(raw: &str) -> String {
    let pre_cleaned = clean_text(raw);
    if pre_cleaned.is_empty() {
        return String::new();
    }

    let chars: Vec<char> = pre_cleaned.chars().collect();
    let mut out = String::with_capacity(pre_cleaned.len());

    for (i, &ch) in chars.iter().enumerate() {
        if ch == ' ' {
            let prev = i.checked_sub(1).and_then(|idx| chars.get(idx).copied());
            let next = chars.get(i + 1).copied();
            let cjk_pair = prev.is_some_and(is_cjk_or_kana) && next.is_some_and(is_cjk_or_kana);
            let cjk_punct = prev.is_some_and(is_cjk_or_kana)
                && next.is_some_and(|c| matches!(c, '?' | '!' | '…'));
            if cjk_pair || cjk_punct {
                continue;
            }
        }
        out.push(ch);
    }

    out.trim().to_string()
}

fn is_cjk_or_kana(c: char) -> bool {
    matches!(
        c as u32,
        0x3000..=0x303F // CJK symbols and punctuation
            | 0x3040..=0x309F // Hiragana
            | 0x30A0..=0x30FF // Katakana
            | 0x3400..=0x4DBF // CJK Extension A
            | 0x4E00..=0x9FFF // CJK Unified Ideographs
            | 0xFF01..=0xFF60 // Fullwidth ASCII/punctuation
            | 0xFF65..=0xFF9F // Halfwidth Katakana
    )
}
