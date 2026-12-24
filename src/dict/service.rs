use anyhow::Result;

use super::context::is_placeholder_definition;
use super::offline;
use super::LookupResult;

#[derive(Debug, Clone, Copy)]
pub struct LookupLimits {
    pub max_senses: usize,
    pub max_glosses: usize,
}

pub struct DictionaryService;

const GRAMMAR_DIRECT_FALLBACKS: &[(&str, &str)] = &[
    ("だけで", "だけ"),
    ("についての", "について"),
    ("につきまして", "について"),
    ("に関する", "に関して"),
    ("にかんして", "に関して"),
    ("による", "によって"),
    ("により", "によって"),
    ("によっては", "によって"),
    ("における", "において"),
    ("にあたり", "にあたって"),
    ("にわたり", "にわたって"),
    ("にわたる", "にわたって"),
    ("をはじめとする", "をはじめ"),
    ("をつうじて", "を通じて"),
    ("を通して", "を通じて"),
    ("をとおして", "を通じて"),
    ("にもとづいて", "に基づいて"),
    ("に基づく", "に基づいて"),
    ("と共に", "とともに"),
    ("にはんして", "に反して"),
    ("をこめて", "を込めて"),
    ("に関わらず", "にかかわらず"),
    ("にさきだって", "に先立って"),
    ("を基に", "をもとに"),
    ("を契機に", "をきっかけに"),
    ("にかけては", "にかける"),
    ("に応えて", "に答えて"),
    ("にそって", "に沿って"),
    ("にそくして", "に即して"),
];

const COMPLEX_FALLBACKS: &[(&str, &str)] = &[
    ("させられる", "る"),
    ("せられる", "る"),
    ("さされる", "す"),
    ("わされる", "う"),
    ("らされる", "る"),
    ("させられ", "る"),
    ("ちゃった", "つ"),
    ("ちゃう", "つ"),
    ("じゃった", "ぐ"),
    ("じゃう", "ぐ"),
    ("てしまう", "つ"),
    ("でしまう", "ぐ"),
    ("ざるを得ない", "う"),
    ("ざるをえない", "う"),
    ("わけにはいかない", ""),
    ("わけにはいかぬ", ""),
];

const STEM_FALLBACKS: &[(&str, &str)] = &[
    ("り", "る"),
    ("い", "う"),
    ("ち", "つ"),
    ("き", "く"),
    ("ぎ", "ぐ"),
    ("み", "む"),
    ("び", "ぶ"),
    ("し", "す"),
];

fn missing_lookup(word: &str) -> LookupResult {
    LookupResult {
        expression: word.to_string(),
        reading: word.to_string(),
        definition: "No dictionary definition found".to_string(),
        pitch_accent: "LH".to_string(),
    }
}

fn is_usable_definition(def: &str) -> bool {
    !is_placeholder_definition(def) && def != "No dictionary definition found"
}

fn form_field<'a>(
    data: &'a serde_json::Value,
    matching: Option<&'a serde_json::Value>,
    field: &str,
    fallback: &'a str,
) -> String {
    matching
        .and_then(|v| v[field].as_str())
        .or_else(|| {
            data["japanese"]
                .as_array()
                .and_then(|a| a.first())
                .and_then(|v| v[field].as_str())
        })
        .unwrap_or(fallback)
        .to_string()
}

fn format_sense_lines(
    senses: &[serde_json::Value],
    max_senses: usize,
    max_glosses: usize,
) -> Vec<String> {
    let mut defs = Vec::new();
    for sense in senses {
        if defs.len() >= max_senses {
            break;
        }
        let pos_str = sense["parts_of_speech"]
            .as_array()
            .and_then(|a| a.first())
            .and_then(|v| v.as_str())
            .unwrap_or("Vocab");
        if pos_str == "Wikipedia definition" {
            continue;
        }
        let Some(defs_arr) = sense["english_definitions"].as_array() else {
            continue;
        };
        let def_list: Vec<&str> = defs_arr
            .iter()
            .filter_map(|d| d.as_str())
            .take(max_glosses)
            .collect();
        if !def_list.is_empty() {
            defs.push(format!(
                "{}. [{}] {}",
                defs.len() + 1,
                pos_str,
                def_list.join(", ")
            ));
        }
    }
    defs
}

fn parse_jisho_items(
    items: &[serde_json::Value],
    word: &str,
    max_senses: usize,
    max_glosses: usize,
) -> Vec<LookupResult> {
    items
        .iter()
        .map(|item| DictionaryService::parse_entry(item, word, max_senses, max_glosses))
        .filter(|res| is_usable_definition(&res.definition))
        .collect()
}

impl DictionaryService {
    #[cfg(test)]
    pub async fn lookup(client: &reqwest::Client, word: &str) -> Result<LookupResult> {
        Self::lookup_with_limits(client, word, 3, 4).await
    }

    async fn try_fallback_word(
        db: &crate::db::Database,
        word: &str,
        fallback_word: &str,
        limits: LookupLimits,
    ) -> Option<LookupResult> {
        let fallback_res = Self::lookup_with_db_mode(db, fallback_word, true, limits)
            .await
            .ok()?;
        is_usable_definition(&fallback_res.definition).then_some(LookupResult {
            expression: word.to_string(),
            reading: fallback_res.reading,
            definition: fallback_res.definition,
            pitch_accent: fallback_res.pitch_accent,
        })
    }

    async fn try_suffix_fallbacks(
        db: &crate::db::Database,
        word: &str,
        table: &[(&str, &str)],
        limits: LookupLimits,
    ) -> Option<LookupResult> {
        for &(suffix, verb_end) in table {
            let Some(stem) = word.strip_suffix(suffix) else {
                continue;
            };
            let verb_form = format!("{stem}{verb_end}");
            if let Some(hit) = Self::try_fallback_word(db, word, &verb_form, limits).await {
                return Some(hit);
            }
        }
        None
    }

    pub async fn lookup_with_db(
        db: &crate::db::Database,
        word: &str,
        limits: LookupLimits,
    ) -> Result<LookupResult> {
        let res = Self::lookup_with_db_mode(db, word, true, limits).await?;
        if is_usable_definition(&res.definition) && !res.definition.contains("[Noun] serif") {
            return Ok(res);
        }
        if let Some((_, fallback)) = GRAMMAR_DIRECT_FALLBACKS.iter().find(|(t, _)| *t == word) {
            if let Some(hit) = Self::try_fallback_word(db, word, fallback, limits).await {
                return Ok(hit);
            }
        }
        if let Some(hit) = Self::try_suffix_fallbacks(db, word, COMPLEX_FALLBACKS, limits).await {
            return Ok(hit);
        }
        if let Some(hit) = Self::try_suffix_fallbacks(db, word, STEM_FALLBACKS, limits).await {
            return Ok(hit);
        }
        if let Ok(inexact) = Self::lookup_with_db_mode(db, word, false, limits).await {
            if is_usable_definition(&inexact.definition) {
                return Ok(inexact);
            }
        }
        Ok(res)
    }

    #[cfg(test)]
    pub async fn lookup_with_limits(
        _client: &reqwest::Client,
        word: &str,
        max_senses: usize,
        max_glosses: usize,
    ) -> Result<LookupResult> {
        let limits = LookupLimits {
            max_senses,
            max_glosses,
        };
        let Some(cfg) = crate::config::AppConfig::load().ok() else {
            return Ok(missing_lookup(word));
        };
        let Ok(db) = crate::db::Database::open(&cfg.db_path).await else {
            return Ok(missing_lookup(word));
        };
        let res = Self::lookup_with_db(&db, word, limits).await;
        let _ = db.close().await;
        res
    }

    async fn lookup_with_db_mode(
        db: &crate::db::Database,
        word: &str,
        exact_only: bool,
        limits: LookupLimits,
    ) -> Result<LookupResult> {
        let offline = db.query_offline_terms(word, exact_only).await;
        let Some(mut first) = offline.ok().and_then(|v| v.into_iter().next()) else {
            return Ok(missing_lookup(word));
        };
        first.definition = super::context::truncate_definition(
            &first.definition,
            limits.max_senses,
            limits.max_glosses,
        );
        Ok(first)
    }

    pub fn parse_entry(
        data: &serde_json::Value,
        word: &str,
        max_senses: usize,
        max_glosses: usize,
    ) -> LookupResult {
        let word_hira = crate::nlp::kata_to_hira(word);
        let matching_form = data["japanese"].as_array().and_then(|forms| {
            forms.iter().find(|j| {
                let w_str = j["word"].as_str().unwrap_or("");
                let r_str = j["reading"].as_str().unwrap_or("");
                w_str == word || r_str == word || crate::nlp::kata_to_hira(r_str) == word_hira
            })
        });
        let defs = data["senses"]
            .as_array()
            .map(|senses| format_sense_lines(senses, max_senses, max_glosses))
            .unwrap_or_default();
        let definition = if defs.is_empty() {
            "No dictionary definition found".to_string()
        } else {
            defs.join("\n│                 ")
        };
        LookupResult {
            expression: form_field(data, matching_form, "word", word),
            reading: form_field(data, matching_form, "reading", word),
            definition,
            pitch_accent: "LH".to_string(),
        }
    }

    pub async fn lookup_all_candidates(
        client: &reqwest::Client,
        word: &str,
        max_senses: usize,
        max_glosses: usize,
    ) -> Result<Vec<LookupResult>> {
        let url = format!(
            "https://jisho.org/api/v1/search/words?keyword={}",
            urlencoding::encode(word)
        );
        let resp = client
            .get(&url)
            .header("User-Agent", "kotonoha/0.0.1")
            .send()
            .await?;

        let mut results = if resp.status().is_success() {
            let json: serde_json::Value = resp.json().await?;
            json["data"]
                .as_array()
                .map(|items| parse_jisho_items(items, word, max_senses, max_glosses))
                .unwrap_or_default()
        } else {
            Vec::new()
        };

        results.sort_by_key(|res| {
            let is_exact = res.expression == word || res.reading == word;
            (
                !is_exact,
                (res.expression.chars().count() as i32 - word.chars().count() as i32).abs(),
            )
        });
        Ok(results)
    }

    pub async fn ensure_offline_dictionaries_ready(
        client: &reqwest::Client,
        db: &mut crate::db::Database,
    ) -> Result<()> {
        offline::ensure_offline_dictionaries_ready(client, db).await
    }

    pub async fn lookup_all_candidates_cached(
        client: &reqwest::Client,
        db: Option<&crate::db::Database>,
        word: &str,
        limits: LookupLimits,
    ) -> Result<Vec<LookupResult>> {
        if let Some(db_inst) = db {
            if let Ok(offline) = db_inst.query_offline_terms(word, false).await {
                if !offline.is_empty() {
                    return Ok(offline);
                }
            }
            if let Ok(Some(cached)) = db_inst.get_cached_candidates(word).await {
                if !cached.is_empty() {
                    return Ok(cached);
                }
            }
        }

        let results =
            Self::lookup_all_candidates(client, word, limits.max_senses, limits.max_glosses)
                .await?;
        if let Some(db_inst) = db {
            if !results.is_empty() {
                let _ = db_inst.cache_candidates(word, &results).await;
            }
        }

        Ok(results)
    }
}
