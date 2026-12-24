pub mod assets;
pub mod guard;
mod keys;

use anyhow::{Context, Result};
use indicatif::{ProgressBar, ProgressStyle};
use keys::{
    DEC_PAST_NAMES, DEC_PRESENT_NAMES, ENC_PAST_NAMES, ENC_PRESENT_NAMES, NUM_DECODER_LAYERS,
};
use ort::session::builder::GraphOptimizationLevel;
use ort::session::{Session, SessionInputValue};
use ort::value::{DynValue, Tensor};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tokenizers::Tokenizer;

pub use assets::NORMALIZER_VERSION;

const DECODER_START_ID: i64 = 0;
const EOS_TOKEN_ID: i64 = 1;
const MAX_INPUT_TOKENS: usize = 96;
const MAX_OUTPUT_CAP: usize = 96;
const MAX_CACHE_ENTRIES: usize = 8_192;

static SHARED_NORMALIZER: OnceLock<Option<Arc<AnimeNormalizer>>> = OnceLock::new();

struct OrtSessions {
    _env: ort::environment::Environment,
    encoder: Session,
    decoder: Session,
    decoder_past: Session,
}

#[derive(Default)]
struct NormalizerCache {
    entries: HashMap<String, String>,
    pending: Vec<(String, String)>,
}

pub struct AnimeNormalizer {
    sessions: Mutex<OrtSessions>,
    tokenizer: Tokenizer,
    cache: Mutex<NormalizerCache>,
}

fn optimal_intra_threads() -> usize {
    std::thread::available_parallelism()
        .map(|n| (n.get() / 2).clamp(1, 4))
        .unwrap_or(2)
}

fn build_session(
    env: &ort::environment::Environment,
    path: &std::path::Path,
    threads: usize,
) -> Result<Session> {
    Session::builder(env)
        .map_err(|err| anyhow::anyhow!("Session builder failed: {err}"))?
        .with_optimization_level(GraphOptimizationLevel::Level3)
        .map_err(|err| anyhow::anyhow!("Set optimization level failed: {err}"))?
        .with_intra_threads(threads)
        .map_err(|err| anyhow::anyhow!("Set intra threads failed: {err}"))?
        .commit_from_file(path)
        .map_err(|err| anyhow::anyhow!("Failed to load ONNX session {}: {err}", path.display()))
}

pub fn shared_normalizer() -> Option<Arc<AnimeNormalizer>> {
    if std::env::var_os("KOTONOHA_NO_NORMALIZER").is_some() {
        return None;
    }
    SHARED_NORMALIZER
        .get_or_init(|| match AnimeNormalizer::load_or_download() {
            Ok(norm) => Some(Arc::new(norm)),
            Err(err) => {
                eprintln!(
                    " Warning: anime normalizer unavailable ({err}); using Sudachi directly."
                );
                None
            }
        })
        .clone()
}

fn argmax_last_logit(logits: &DynValue) -> Result<i64> {
    let (shape, data) = logits
        .try_extract_tensor::<f32>()
        .context("Failed to extract decoder logits tensor")?;
    if shape.len() < 3 {
        anyhow::bail!("Unexpected logits tensor rank: {}", shape.len());
    }
    let vocab = usize::try_from(shape[2])?;
    let seq = usize::try_from(shape[1])?;
    let start = seq.saturating_sub(1).saturating_mul(vocab);
    let slice = data
        .get(start..start + vocab)
        .ok_or_else(|| anyhow::anyhow!("Logits slice out of bounds"))?;
    let mut best_idx = 0usize;
    let mut best_val = f32::NEG_INFINITY;
    for (idx, &val) in slice.iter().enumerate() {
        if val > best_val {
            best_val = val;
            best_idx = idx;
        }
    }
    Ok(i64::try_from(best_idx)?)
}

fn take_output(outputs: &mut ort::session::SessionOutputs<'_>, name: &str) -> Result<DynValue> {
    outputs
        .remove(name)
        .ok_or_else(|| anyhow::anyhow!("Missing ONNX output tensor: {name}"))
}

fn run_encoder(session: &mut Session, ids: &[i64], mask: &[i64]) -> Result<DynValue> {
    let seq_len = ids.len();
    let ids_tensor = Tensor::from_array(([1usize, seq_len], ids.to_vec()))?;
    let mask_tensor = Tensor::from_array(([1usize, seq_len], mask.to_vec()))?;
    let mut outputs = session.run(ort::inputs![
        "input_ids" => ids_tensor,
        "attention_mask" => mask_tensor,
    ])?;
    take_output(&mut outputs, "last_hidden_state")
}

struct KvCache {
    decoder_past: Vec<(&'static str, DynValue)>,
    encoder_past: Vec<(&'static str, DynValue)>,
}

struct StepZeroResult {
    next_token: i64,
    cache: KvCache,
}

fn run_decoder_step_zero(
    session: &mut Session,
    hidden: &DynValue,
    enc_mask_tensor: &DynValue,
) -> Result<StepZeroResult> {
    let dec_ids = Tensor::from_array(([1usize, 1usize], vec![DECODER_START_ID]))?;
    let inputs: Vec<(Cow<'_, str>, SessionInputValue<'_>)> = vec![
        (
            Cow::Borrowed("encoder_attention_mask"),
            SessionInputValue::View(enc_mask_tensor.view()),
        ),
        (Cow::Borrowed("input_ids"), dec_ids.into()),
        (
            Cow::Borrowed("encoder_hidden_states"),
            SessionInputValue::View(hidden.view()),
        ),
    ];
    let mut outputs = session.run(inputs)?;
    let logits = take_output(&mut outputs, "logits")?;
    let next_token = argmax_last_logit(&logits)?;

    let mut decoder_past = Vec::with_capacity(NUM_DECODER_LAYERS * 2);
    let mut encoder_past = Vec::with_capacity(NUM_DECODER_LAYERS * 2);
    for idx in 0..(NUM_DECODER_LAYERS * 2) {
        decoder_past.push((
            DEC_PAST_NAMES[idx],
            take_output(&mut outputs, DEC_PRESENT_NAMES[idx])?,
        ));
        encoder_past.push((
            ENC_PAST_NAMES[idx],
            take_output(&mut outputs, ENC_PRESENT_NAMES[idx])?,
        ));
    }

    Ok(StepZeroResult {
        next_token,
        cache: KvCache {
            decoder_past,
            encoder_past,
        },
    })
}

fn run_decoder_with_past(
    session: &mut Session,
    token_id: i64,
    enc_mask_tensor: &DynValue,
    cache: &mut KvCache,
) -> Result<i64> {
    let dec_ids = Tensor::from_array(([1usize, 1usize], vec![token_id]))?;
    let mut inputs: Vec<(Cow<'_, str>, SessionInputValue<'_>)> =
        Vec::with_capacity(2 + cache.decoder_past.len() + cache.encoder_past.len());
    inputs.push((
        Cow::Borrowed("encoder_attention_mask"),
        SessionInputValue::View(enc_mask_tensor.view()),
    ));
    inputs.push((Cow::Borrowed("input_ids"), dec_ids.into()));
    for (name, val) in &cache.decoder_past {
        inputs.push((Cow::Borrowed(*name), SessionInputValue::View(val.view())));
    }
    for (name, val) in &cache.encoder_past {
        inputs.push((Cow::Borrowed(*name), SessionInputValue::View(val.view())));
    }

    let mut outputs = session.run(inputs)?;
    let logits = take_output(&mut outputs, "logits")?;
    let next_token = argmax_last_logit(&logits)?;

    let mut next_decoder_past = Vec::with_capacity(NUM_DECODER_LAYERS * 2);
    for idx in 0..(NUM_DECODER_LAYERS * 2) {
        next_decoder_past.push((
            DEC_PAST_NAMES[idx],
            take_output(&mut outputs, DEC_PRESENT_NAMES[idx])?,
        ));
    }
    cache.decoder_past = next_decoder_past;
    Ok(next_token)
}

fn make_spinner(msg: &str) -> ProgressBar {
    let pb = ProgressBar::new_spinner();
    let style = ProgressStyle::default_spinner()
        .tick_strings(&["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"])
        .template(" {spinner:.cyan} {msg}")
        .unwrap_or_else(|_| ProgressStyle::default_spinner());
    pb.set_style(style);
    pb.set_message(msg.to_string());
    pb.enable_steady_tick(Duration::from_millis(80));
    pb
}

impl AnimeNormalizer {
    pub fn load_or_download() -> Result<Self> {
        let paths = assets::ensure_normalizer_assets()?;
        let pb =
            make_spinner(format!("Loading anime normalizer ({NORMALIZER_VERSION})...").as_str());
        let env = ort::init_from(&paths.dylib)
            .map_err(|err| anyhow::anyhow!("Failed to load {}: {err}", paths.dylib.display()))?
            .build()
            .map_err(|err| anyhow::anyhow!("Failed to init ORT environment: {err}"))?;

        let threads = optimal_intra_threads();
        pb.set_message(format!(
            "Loading anime normalizer ({NORMALIZER_VERSION}): encoder..."
        ));
        let encoder = build_session(&env, &paths.encoder, threads)?;
        pb.set_message(format!(
            "Loading anime normalizer ({NORMALIZER_VERSION}): decoder..."
        ));
        let decoder = build_session(&env, &paths.decoder, threads)?;
        let decoder_past = build_session(&env, &paths.decoder_past, threads)?;

        let tokenizer = Tokenizer::from_file(&paths.tokenizer)
            .map_err(|err| anyhow::anyhow!("Failed to load tokenizer.json: {err}"))?;
        pb.finish_and_clear();

        Ok(Self {
            sessions: Mutex::new(OrtSessions {
                _env: env,
                encoder,
                decoder,
                decoder_past,
            }),
            tokenizer,
            cache: Mutex::new(NormalizerCache::default()),
        })
    }

    pub fn pre_normalize_batch(&self, lines: &[&str]) {
        let uncached: Vec<String> = {
            let Ok(cache) = self.cache.lock() else {
                return;
            };
            let mut seen = HashSet::new();
            lines
                .iter()
                .map(|s| s.trim())
                .filter(|s| !s.is_empty() && super::has_japanese_char(s))
                .filter(|s| !cache.entries.contains_key(*s) && seen.insert(*s))
                .map(ToOwned::to_owned)
                .collect()
        };
        if uncached.is_empty() {
            return;
        }
        let total = uncached.len() as u64;
        let started = Instant::now();
        let pb = ProgressBar::new(total);
        let style = ProgressStyle::default_bar()
            .template(
                " {spinner:.cyan} Normalizing [{bar:20.cyan/blue}] {pos}/{len} ({percent}%) ETA {eta}",
            )
            .unwrap_or_else(|_| ProgressStyle::default_bar())
            .progress_chars("█▓▒░");
        pb.set_style(style);
        pb.enable_steady_tick(Duration::from_millis(120));
        for line in &uncached {
            let _ = self.normalize(line);
            pb.inc(1);
        }
        pb.finish_and_clear();
        println!(
            " ✔ Normalized {} lines ({:.1}s)",
            total,
            started.elapsed().as_secs_f32()
        );
    }

    pub fn preload_cache(&self, entries: HashMap<String, String>) {
        if let Ok(mut cache) = self.cache.lock() {
            for (k, v) in entries {
                if cache.entries.len() >= MAX_CACHE_ENTRIES {
                    break;
                }
                cache.entries.entry(k).or_insert(v);
            }
        }
    }

    pub fn drain_pending(&self) -> Vec<(String, String)> {
        self.cache
            .lock()
            .map(|mut c| std::mem::take(&mut c.pending))
            .unwrap_or_default()
    }

    pub fn normalize(&self, raw: &str) -> Result<String> {
        let trimmed = raw.trim();
        if trimmed.is_empty() || !super::has_japanese_char(trimmed) {
            return Ok(trimmed.to_string());
        }
        if let Ok(cache) = self.cache.lock() {
            if let Some(hit) = cache.entries.get(trimmed) {
                return Ok(hit.clone());
            }
        }

        let normalized = guard::sanitize_rewrite(trimmed, self.infer(trimmed)?);
        if let Ok(mut cache) = self.cache.lock() {
            if cache.entries.len() >= MAX_CACHE_ENTRIES {
                cache.entries.clear();
            }
            cache
                .entries
                .insert(trimmed.to_string(), normalized.clone());
            cache
                .pending
                .push((trimmed.to_string(), normalized.clone()));
        }
        Ok(normalized)
    }

    fn infer(&self, text: &str) -> Result<String> {
        let encoding = self
            .tokenizer
            .encode(text, true)
            .map_err(|err| anyhow::anyhow!("Tokenizer encode failed: {err}"))?;
        let mut ids: Vec<i64> = encoding.get_ids().iter().map(|&id| i64::from(id)).collect();
        if ids.len() > MAX_INPUT_TOKENS {
            ids.truncate(MAX_INPUT_TOKENS);
        }
        let mask = vec![1i64; ids.len()];
        let enc_mask_tensor = Tensor::from_array(([1usize, mask.len()], mask.clone()))?.into_dyn();
        let max_new = (text.chars().count().saturating_mul(2) + 12).min(MAX_OUTPUT_CAP);

        let mut sessions = self
            .sessions
            .lock()
            .map_err(|_| anyhow::anyhow!("ONNX session lock poisoned"))?;
        let hidden = run_encoder(&mut sessions.encoder, &ids, &mask)?;
        let step0 = run_decoder_step_zero(&mut sessions.decoder, &hidden, &enc_mask_tensor)?;
        let mut cache = step0.cache;

        let mut generated: Vec<u32> = Vec::new();
        let mut next_token = step0.next_token;
        for _ in 0..max_new {
            if next_token == EOS_TOKEN_ID {
                break;
            }
            generated.push(u32::try_from(next_token)?);
            next_token = run_decoder_with_past(
                &mut sessions.decoder_past,
                next_token,
                &enc_mask_tensor,
                &mut cache,
            )?;
        }

        let decoded = self
            .tokenizer
            .decode(&generated, true)
            .map_err(|err| anyhow::anyhow!("Tokenizer decode failed: {err}"))?;
        Ok(decoded.trim().to_string())
    }
}
