pub mod dictionary;
pub mod filters;
pub mod normalizer;
pub mod user_dict;

pub use filters::{is_predicate_lemma, is_predicate_suffix};

use anyhow::Result;
use filters::{is_content_pos, is_non_content_pos};
use std::path::{Path, PathBuf};
use sudachi::analysis::stateless_tokenizer::StatelessTokenizer;
use sudachi::analysis::{Mode, Tokenize};
use sudachi::config::ConfigBuilder;
use sudachi::dic::dictionary::JapaneseDictionary;

#[derive(Debug, Clone)]
pub struct TokenInfo {
    pub surface: String,
    pub dictionary_form: String,
    pub reading: String,
    pub surface_reading: String,
    pub is_content_word: bool,
    pub is_proper_noun: bool,
}

pub fn find_surface_for_lemma(tokens: &[TokenInfo], lemma: &str) -> Option<String> {
    tokens
        .iter()
        .find(|t| t.dictionary_form == lemma)
        .map(|t| t.surface.clone())
}

pub fn kata_to_hira(s: &str) -> String {
    s.chars()
        .map(|c| {
            if matches!(c, '\u{30A1}'..='\u{30F6}') {
                std::char::from_u32(c as u32 - 0x60).unwrap_or(c)
            } else {
                c
            }
        })
        .collect()
}

pub(crate) fn has_japanese_char(s: &str) -> bool {
    s.chars().any(|c| {
        matches!(
            c,
            '\u{3040}'..='\u{309F}' | '\u{30A0}'..='\u{30FF}' | '\u{4E00}'..='\u{9FFF}'
        )
    })
}

fn is_single_kana(s: &str) -> bool {
    s.chars().count() == 1
        && s.chars()
            .all(|c| matches!(c, '\u{3040}'..='\u{309F}' | '\u{30A0}'..='\u{30FF}'))
}

static CHAR_DEF: &str = include_str!("nlp/resources/char.def");
static REWRITE_DEF: &str = include_str!("nlp/resources/rewrite.def");
static UNK_DEF: &str = include_str!("nlp/resources/unk.def");

const SUDACHI_CONFIG_JSON: &str = r#"{
    "characterDefinitionFile": "char.def",
    "inputTextPlugin": [
        { "class": "com.worksap.nlp.sudachi.DefaultInputTextPlugin" },
        {
            "class": "com.worksap.nlp.sudachi.ProlongedSoundMarkPlugin",
            "prolongedSoundMarks": ["ー", "-", "⁓", "〜", "〰"],
            "replacementSymbol": "ー"
        },
        {
            "class": "com.worksap.nlp.sudachi.IgnoreYomiganaPlugin",
            "leftBrackets": ["(", "（"],
            "rightBrackets": [")", "）"],
            "maxYomiganaLength": 4
        }
    ],
    "oovProviderPlugin": [
        {
            "class": "com.worksap.nlp.sudachi.MeCabOovPlugin",
            "charDef": "char.def",
            "unkDef": "unk.def"
        },
        {
            "class": "com.worksap.nlp.sudachi.SimpleOovPlugin",
            "oovPOS": ["補助記号", "一般", "*", "*", "*", "*"],
            "leftId": 5968,
            "rightId": 5968,
            "cost": 3857
        }
    ],
    "pathRewritePlugin": [
        {
            "class": "com.worksap.nlp.sudachi.JoinNumericPlugin",
            "enableNormalize": true
        },
        {
            "class": "com.worksap.nlp.sudachi.JoinKatakanaOovPlugin",
            "oovPOS": ["名詞", "普通名詞", "一般", "*", "*", "*"],
            "minLength": 3
        }
    ]
}"#;

pub struct JapaneseTokenizer {
    dict: std::sync::Arc<JapaneseDictionary>,
    normalizer: Option<std::sync::Arc<normalizer::AnimeNormalizer>>,
}

static SHARED_DICTS: std::sync::LazyLock<
    std::sync::Mutex<
        std::collections::HashMap<Option<PathBuf>, std::sync::Arc<JapaneseDictionary>>,
    >,
> = std::sync::LazyLock::new(|| std::sync::Mutex::new(std::collections::HashMap::new()));

fn get_or_load_shared_dictionary(
    user_dict: Option<&Path>,
) -> Result<std::sync::Arc<JapaneseDictionary>> {
    let key = user_dict.filter(|p| p.exists()).map(Path::to_path_buf);
    if let Ok(cache) = SHARED_DICTS.lock() {
        if let Some(dict) = cache.get(&key) {
            return Ok(std::sync::Arc::clone(dict));
        }
    }
    let loaded = std::sync::Arc::new(JapaneseTokenizer::load_system_dictionary(key.as_deref())?);
    if let Ok(mut cache) = SHARED_DICTS.lock() {
        cache.insert(key, std::sync::Arc::clone(&loaded));
    }
    Ok(loaded)
}

fn locate_or_migrate_system_dic(sudachi_dir: &Path, legacy_config_dir: &Path) -> Result<PathBuf> {
    let dict_path = sudachi_dir.join("system.dic");
    if dict_path.exists() {
        return Ok(dict_path);
    }

    let legacy_dic = legacy_config_dir.join("system.dic");
    if legacy_dic.exists() && std::fs::rename(&legacy_dic, &dict_path).is_ok() {
        return Ok(dict_path);
    }

    dictionary::ensure_system_dict(&dict_path)?;
    Ok(dict_path)
}

fn clean_legacy_config_defs(legacy_config_dir: &Path) {
    for def in ["char.def", "rewrite.def", "unk.def", "system.dic"] {
        let p = legacy_config_dir.join(def);
        if p.exists() {
            let _ = std::fs::remove_file(p);
        }
    }
}

static RESOURCE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn ensure_resource_file(path: &Path, contents: &str) {
    if path.exists() {
        return;
    }
    let tmp = path.with_extension(format!("tmp.{}", std::process::id()));
    if std::fs::write(&tmp, contents).is_ok() {
        let _ = std::fs::rename(&tmp, path);
    }
}

impl JapaneseTokenizer {
    pub(crate) fn load_system_dictionary(user_dict: Option<&Path>) -> Result<JapaneseDictionary> {
        let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
        let data_dir = dirs::data_dir()
            .map(|p| p.join("kotonoha"))
            .unwrap_or_else(|| home.join(".local/share/kotonoha"));
        let sudachi_dir = data_dir.join("sudachi");
        std::fs::create_dir_all(&sudachi_dir)?;

        let legacy_config_dir = dirs::config_dir()
            .map(|p| p.join("kotonoha"))
            .unwrap_or_else(|| home.join(".config/kotonoha"));

        let dict_path = {
            let _guard = RESOURCE_LOCK
                .lock()
                .map_err(|_| anyhow::anyhow!("Sudachi resource lock poisoned"))?;
            let path = locate_or_migrate_system_dic(&sudachi_dir, &legacy_config_dir)?;
            clean_legacy_config_defs(&legacy_config_dir);
            ensure_resource_file(&sudachi_dir.join("char.def"), CHAR_DEF);
            ensure_resource_file(&sudachi_dir.join("rewrite.def"), REWRITE_DEF);
            ensure_resource_file(&sudachi_dir.join("unk.def"), UNK_DEF);
            path
        };

        Self::open_dictionary(&sudachi_dir, &dict_path, user_dict)
    }
    pub(crate) fn open_dictionary(
        sudachi_dir: &Path,
        dict_path: &Path,
        user_dict: Option<&Path>,
    ) -> Result<JapaneseDictionary> {
        let mut builder = ConfigBuilder::from_bytes(SUDACHI_CONFIG_JSON.as_bytes())?
            .resource_path(sudachi_dir)
            .system_dict(dict_path);
        if let Some(ud_path) = user_dict.filter(|p| p.exists()) {
            builder = builder.user_dict(ud_path);
        }
        let config = builder.build();
        Ok(JapaneseDictionary::from_cfg(&config)?)
    }

    pub fn new() -> Result<Self> {
        Self::new_for_show(None)
    }

    pub fn for_cues(
        cues: &[crate::srt::SubtitleSentence],
        user_dict: Option<&Path>,
    ) -> Result<Self> {
        if cues.iter().all(|cue| cue.review.is_some()) {
            return Self::new_without_normalizer_for_show(user_dict);
        }
        Self::new_for_show(user_dict)
    }

    pub fn new_for_show(user_dict: Option<&Path>) -> Result<Self> {
        let normalizer = if cfg!(test) {
            None
        } else {
            normalizer::shared_normalizer()
        };
        Ok(Self {
            dict: get_or_load_shared_dictionary(user_dict)?,
            normalizer,
        })
    }

    pub fn new_without_normalizer() -> Result<Self> {
        Self::new_without_normalizer_for_show(None)
    }

    pub fn new_without_normalizer_for_show(user_dict: Option<&Path>) -> Result<Self> {
        Ok(Self {
            dict: get_or_load_shared_dictionary(user_dict)?,
            normalizer: None,
        })
    }

    pub fn preload_normalizer_cache(&self, entries: std::collections::HashMap<String, String>) {
        if let Some(norm) = &self.normalizer {
            norm.preload_cache(entries);
        }
    }

    pub fn pre_normalize_lines(&self, lines: &[&str]) {
        if let Some(norm) = &self.normalizer {
            norm.pre_normalize_batch(lines);
        }
    }

    pub fn drain_pending_normalizations(&self) -> Vec<(String, String)> {
        self.normalizer
            .as_ref()
            .map(|norm| norm.drain_pending())
            .unwrap_or_default()
    }

    pub fn tokenize_cue(&self, cue: &crate::srt::SubtitleSentence) -> Result<Vec<TokenInfo>> {
        match &cue.review {
            Some(review) => review.resolve(&cue.text, self),
            None => self.tokenize(&cue.text),
        }
    }

    pub fn tokenize(&self, text: &str) -> Result<Vec<TokenInfo>> {
        let Some(norm) = &self.normalizer else {
            return self.tokenize_raw(text);
        };
        let normalized = norm.normalize(text).unwrap_or_else(|_| text.to_string());
        if normalized.is_empty() {
            return Ok(Vec::new());
        }
        self.tokenize_raw(&normalized)
    }

    pub fn tokenize_raw(&self, text: &str) -> Result<Vec<TokenInfo>> {
        let tokenizer = StatelessTokenizer::new(self.dict.as_ref());
        let mut tokens = self.extract_morphemes(&tokenizer, text)?;
        self.resolve_lemma_readings(&tokenizer, &mut tokens);
        Ok(tokens)
    }

    fn extract_morphemes(
        &self,
        tokenizer: &StatelessTokenizer<&JapaneseDictionary>,
        text: &str,
    ) -> Result<Vec<TokenInfo>> {
        let morphemes = tokenizer.tokenize(text, Mode::C, false)?;
        let mut tokens = Vec::with_capacity(morphemes.len());

        for node in morphemes.iter() {
            let surface = node.surface().to_string();
            let pos = node.part_of_speech();
            let pos_category = pos.first().map(String::as_str).unwrap_or("");
            let pos_sub = pos.get(1).map(String::as_str).unwrap_or("");
            let dictionary_form = node.dictionary_form().to_string();

            let is_content_word = is_content_pos(pos_category)
                && !is_non_content_pos(pos_category, pos_sub)
                && has_japanese_char(&dictionary_form)
                && !is_single_kana(&dictionary_form);

            let is_proper_noun = is_content_word
                && pos
                    .iter()
                    .any(|p| p.contains("固有名詞") || p.contains("人名") || p.contains("地名"));

            let surface_reading = kata_to_hira(node.reading_form());
            let reading = surface_reading.clone();

            tokens.push(TokenInfo {
                surface,
                dictionary_form,
                reading,
                surface_reading,
                is_content_word,
                is_proper_noun,
            });
        }

        Ok(tokens)
    }

    fn resolve_lemma_readings(
        &self,
        tokenizer: &StatelessTokenizer<&JapaneseDictionary>,
        tokens: &mut [TokenInfo],
    ) {
        for token in tokens {
            if !token.is_content_word || token.surface == token.dictionary_form {
                continue;
            }
            if let Ok(lemma_morphemes) = tokenizer.tokenize(&token.dictionary_form, Mode::C, false)
            {
                let reading: String = lemma_morphemes
                    .iter()
                    .map(|m| kata_to_hira(m.reading_form()))
                    .collect();
                if !reading.is_empty() {
                    token.reading = reading;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
