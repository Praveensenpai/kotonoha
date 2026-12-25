use std::path::PathBuf;

use crate::ai::AiAnalysisResult;
use crate::dict::LookupResult;

use super::audio::AudioBoundaries;
use super::example::SentenceExample;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DraftEditableFields {
    pub definition: String,
    pub english_natural: String,
    pub english_literal: String,
    pub kannada_natural: String,
    pub kannada_literal: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TranslationField {
    Definition,
    EnglishNatural,
    EnglishLiteral,
    KannadaNatural,
    KannadaLiteral,
}

impl TranslationField {
    pub const ALL: &'static [TranslationField] = &[
        Self::Definition,
        Self::EnglishNatural,
        Self::EnglishLiteral,
        Self::KannadaNatural,
        Self::KannadaLiteral,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Definition => "Definition",
            Self::EnglishNatural => "Natural English",
            Self::EnglishLiteral => "Literal English",
            Self::KannadaNatural => "Natural Kannada",
            Self::KannadaLiteral => "Literal Kannada",
        }
    }
}

#[derive(Debug, Clone)]
pub struct CardDraft {
    pub source_dict: LookupResult,
    pub all_dict_candidates: Vec<LookupResult>,
    pub selected_dict: Option<LookupResult>,
    pub edited_reading: Option<String>,
    pub ai_analysis: Option<AiAnalysisResult>,
    pub provider_translation_en: Option<String>,
    pub edited_definition: Option<String>,
    pub edited_eng_natural: Option<Option<String>>,
    pub edited_eng_literal: Option<Option<String>>,
    pub edited_kan_natural: Option<Option<String>>,
    pub edited_kan_literal: Option<Option<String>>,
    pub audio_bounds: AudioBoundaries,
    pub resolved_audio_path: Option<PathBuf>,
    pub resolved_image_path: Option<PathBuf>,
}

fn clean_opt(val: &str) -> Option<String> {
    let trimmed = val.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

impl CardDraft {
    pub fn new(example: &SentenceExample, source_dict: LookupResult, padding_secs: f64) -> Self {
        let audio_bounds = if example.is_online() {
            AudioBoundaries::for_sentence_clip(example.end_ms.saturating_sub(example.start_ms))
        } else {
            AudioBoundaries::for_local_cue(example.start_ms, example.end_ms, padding_secs)
        };
        Self {
            source_dict,
            all_dict_candidates: Vec::new(),
            selected_dict: None,
            edited_reading: None,
            ai_analysis: None,
            provider_translation_en: example.translation_en.clone(),
            edited_definition: None,
            edited_eng_natural: None,
            edited_eng_literal: None,
            edited_kan_natural: None,
            edited_kan_literal: None,
            audio_bounds,
            resolved_audio_path: None,
            resolved_image_path: None,
        }
    }

    pub fn set_ai_analysis(&mut self, analysis: AiAnalysisResult) {
        self.ai_analysis = Some(analysis);
    }

    pub fn select_dict_candidate(&mut self, cand: LookupResult) {
        self.selected_dict = Some(cand);
    }

    pub fn set_reading(&mut self, reading: String) {
        let trimmed = reading.trim();
        if !trimmed.is_empty() {
            self.edited_reading = Some(trimmed.to_string());
        }
    }

    pub fn effective_dict_base(&self) -> &LookupResult {
        self.selected_dict.as_ref().unwrap_or(&self.source_dict)
    }

    pub fn effective_reading(&self) -> &str {
        if let Some(ref r) = self.edited_reading {
            return r.as_str();
        }
        if let Some(ref sel) = self.selected_dict {
            return sel.reading.as_str();
        }
        if let Some(rec) = self
            .ai_analysis
            .as_ref()
            .and_then(|a| a.recommended_reading.as_deref())
            .filter(|r| !r.trim().is_empty())
        {
            return rec;
        }
        self.source_dict.reading.as_str()
    }

    pub fn effective_pitch_accent(&self) -> &str {
        self.effective_dict_base().pitch_accent.as_str()
    }

    pub fn effective_definition(&self) -> String {
        if let Some(ref manual) = self.edited_definition {
            return manual.clone();
        }
        if let Some(ref sel) = self.selected_dict {
            return sel.definition.clone();
        }
        if let Some(ai_def) = self.ai_suggested_definition() {
            return ai_def;
        }
        self.source_dict.definition.clone()
    }

    pub fn ai_suggested_definition(&self) -> Option<String> {
        let a = self.ai_analysis.as_ref()?;
        if let Some(ref custom) = a.custom_definition_suggestion {
            return Some(custom.clone());
        }
        a.recommended_candidate_index
            .and_then(|idx| self.all_dict_candidates.get(idx))
            .map(|c| c.definition.clone())
    }

    pub fn effective_eng_natural(&self) -> Option<String> {
        if let Some(ref manual) = self.edited_eng_natural {
            return manual.clone();
        }
        if let Some(ai_val) = self
            .ai_analysis
            .as_ref()
            .and_then(|a| a.english_natural.as_deref())
            .and_then(clean_opt)
        {
            return Some(ai_val);
        }
        self.provider_translation_en.as_deref().and_then(clean_opt)
    }

    pub fn effective_eng_literal(&self) -> Option<String> {
        if let Some(ref manual) = self.edited_eng_literal {
            return manual.clone();
        }
        self.ai_analysis
            .as_ref()
            .and_then(|a| a.english_literal.as_deref())
            .and_then(clean_opt)
    }

    pub fn effective_kan_natural(&self) -> Option<String> {
        if let Some(ref manual) = self.edited_kan_natural {
            return manual.clone();
        }
        self.ai_analysis
            .as_ref()
            .and_then(|a| a.kannada_natural.as_deref())
            .and_then(clean_opt)
    }

    pub fn effective_kan_literal(&self) -> Option<String> {
        if let Some(ref manual) = self.edited_kan_literal {
            return manual.clone();
        }
        self.ai_analysis
            .as_ref()
            .and_then(|a| a.kannada_literal.as_deref())
            .and_then(clean_opt)
    }

    pub fn effective_lookup(&self) -> LookupResult {
        LookupResult {
            expression: self.effective_dict_base().expression.clone(),
            reading: self.effective_reading().to_string(),
            definition: self.effective_definition(),
            pitch_accent: self.effective_pitch_accent().to_string(),
        }
    }

    pub fn has_manual_definition(&self) -> bool {
        self.edited_definition.is_some()
    }

    pub fn is_field_modified(&self, field: TranslationField) -> bool {
        match field {
            TranslationField::Definition => self.edited_definition.is_some(),
            TranslationField::EnglishNatural => self.edited_eng_natural.is_some(),
            TranslationField::EnglishLiteral => self.edited_eng_literal.is_some(),
            TranslationField::KannadaNatural => self.edited_kan_natural.is_some(),
            TranslationField::KannadaLiteral => self.edited_kan_literal.is_some(),
        }
    }

    pub fn editable_snapshot(&self) -> DraftEditableFields {
        DraftEditableFields {
            definition: self.effective_definition(),
            english_natural: self.effective_eng_natural().unwrap_or_default(),
            english_literal: self.effective_eng_literal().unwrap_or_default(),
            kannada_natural: self.effective_kan_natural().unwrap_or_default(),
            kannada_literal: self.effective_kan_literal().unwrap_or_default(),
        }
    }

    pub fn baseline_field_value(&self, field: TranslationField) -> String {
        match field {
            TranslationField::Definition => self
                .selected_dict
                .as_ref()
                .map(|d| d.definition.clone())
                .or_else(|| self.ai_suggested_definition())
                .unwrap_or_else(|| self.source_dict.definition.clone()),
            TranslationField::EnglishNatural => self
                .ai_analysis
                .as_ref()
                .and_then(|a| a.english_natural.clone())
                .or_else(|| self.provider_translation_en.clone())
                .unwrap_or_default(),
            TranslationField::EnglishLiteral => self
                .ai_analysis
                .as_ref()
                .and_then(|a| a.english_literal.clone())
                .unwrap_or_default(),
            TranslationField::KannadaNatural => self
                .ai_analysis
                .as_ref()
                .and_then(|a| a.kannada_natural.clone())
                .unwrap_or_default(),
            TranslationField::KannadaLiteral => self
                .ai_analysis
                .as_ref()
                .and_then(|a| a.kannada_literal.clone())
                .unwrap_or_default(),
        }
    }

    pub fn apply_edited_fields(&mut self, edited: &DraftEditableFields) {
        let base_def = self.baseline_field_value(TranslationField::Definition);
        if edited.definition != base_def {
            self.edited_definition = Some(edited.definition.trim().to_string());
        }
        self.apply_opt_field(TranslationField::EnglishNatural, &edited.english_natural);
        self.apply_opt_field(TranslationField::EnglishLiteral, &edited.english_literal);
        self.apply_opt_field(TranslationField::KannadaNatural, &edited.kannada_natural);
        self.apply_opt_field(TranslationField::KannadaLiteral, &edited.kannada_literal);
    }

    fn apply_opt_field(&mut self, field: TranslationField, raw: &str) {
        let base = self.baseline_field_value(field);
        let next = clean_opt(raw);
        let base_opt = clean_opt(&base);
        let slot = match field {
            TranslationField::EnglishNatural => &mut self.edited_eng_natural,
            TranslationField::EnglishLiteral => &mut self.edited_eng_literal,
            TranslationField::KannadaNatural => &mut self.edited_kan_natural,
            TranslationField::KannadaLiteral => &mut self.edited_kan_literal,
            TranslationField::Definition => return,
        };
        if next != base_opt || slot.is_some() {
            *slot = if next == base_opt { None } else { Some(next) };
        }
    }

    #[cfg(test)]
    pub fn reset_field(&mut self, field: TranslationField) {
        match field {
            TranslationField::Definition => self.edited_definition = None,
            TranslationField::EnglishNatural => self.edited_eng_natural = None,
            TranslationField::EnglishLiteral => self.edited_eng_literal = None,
            TranslationField::KannadaNatural => self.edited_kan_natural = None,
            TranslationField::KannadaLiteral => self.edited_kan_literal = None,
        }
    }
}
