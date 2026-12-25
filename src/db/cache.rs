use anyhow::Result;
use sea_orm::{
    sea_query::OnConflict, ColumnTrait, Condition, ConnectionTrait, EntityTrait, PaginatorTrait,
    QueryFilter, QueryOrder, QuerySelect, Set, TransactionTrait,
};

use super::entities::*;
use super::Database;

pub struct GetCachedAiParams<'a> {
    pub sentence: &'a str,
    pub target_word: &'a str,
    pub model: &'a str,
    pub card_index: usize,
    pub ttl_minutes: usize,
}

fn ai_cache_key(sentence: &str, target_word: &str, model: &str) -> String {
    format!("{sentence}\0{target_word}\0{model}")
}

fn is_ai_cache_expired(updated_at: &str, ttl_minutes: usize) -> bool {
    let prefix = updated_at.get(..19).unwrap_or(updated_at);
    let normalized = prefix.replace('T', " ");
    let Ok(ts) = chrono::NaiveDateTime::parse_from_str(&normalized, "%Y-%m-%d %H:%M:%S") else {
        return true;
    };
    let cutoff = chrono::Utc::now().naive_utc() - chrono::Duration::minutes(ttl_minutes as i64);
    ts < cutoff
}

fn next_prefix(word: &str) -> Option<String> {
    let mut chars: Vec<char> = word.chars().collect();
    while let Some(last) = chars.pop() {
        let mut next = last as u32 + 1;
        while next <= 0x10_FFFF {
            if let Some(ch) = char::from_u32(next) {
                chars.push(ch);
                return Some(chars.into_iter().collect());
            }
            next += 1;
        }
    }
    None
}

impl Database {
    pub async fn get_cached_definition(
        &self,
        expression: &str,
    ) -> Result<Option<(String, String, String)>> {
        if let Some(m) = DictionaryCache::find_by_id(expression)
            .one(&self.conn)
            .await?
        {
            let reading = m.reading.unwrap_or_default();
            let definition = m.definition.unwrap_or_default();
            let pitch = m.pitch_accent.unwrap_or_default();
            if definition.trim() == "1. [def] vocabulary word"
                || definition.trim() == "No dictionary definition found"
            {
                Ok(None)
            } else {
                Ok(Some((reading, definition, pitch)))
            }
        } else {
            Ok(None)
        }
    }

    pub async fn cache_definition(
        &self,
        expression: &str,
        reading: &str,
        definition: &str,
        pitch: &str,
    ) -> Result<()> {
        let now = chrono::Utc::now().to_rfc3339();
        let active = dictionary_cache::ActiveModel {
            expression: Set(expression.to_string()),
            reading: Set(Some(reading.to_string())),
            definition: Set(Some(definition.to_string())),
            pitch_accent: Set(Some(pitch.to_string())),
            updated_at: Set(now),
        };
        DictionaryCache::insert(active)
            .on_conflict(
                OnConflict::column(dictionary_cache::Column::Expression)
                    .update_columns([
                        dictionary_cache::Column::Reading,
                        dictionary_cache::Column::Definition,
                        dictionary_cache::Column::PitchAccent,
                        dictionary_cache::Column::UpdatedAt,
                    ])
                    .to_owned(),
            )
            .exec(&self.conn)
            .await?;
        Ok(())
    }

    pub async fn get_cached_candidates(
        &self,
        expression: &str,
    ) -> Result<Option<Vec<crate::dict::LookupResult>>> {
        if let Some(m) = AllCandidatesCache::find_by_id(expression)
            .one(&self.conn)
            .await?
        {
            if let Ok(cands) =
                serde_json::from_str::<Vec<crate::dict::LookupResult>>(&m.candidates_json)
            {
                return Ok(Some(cands));
            }
        }
        Ok(None)
    }

    pub async fn cache_candidates(
        &self,
        expression: &str,
        candidates: &[crate::dict::LookupResult],
    ) -> Result<()> {
        if let Ok(json_str) = serde_json::to_string(candidates) {
            let now = chrono::Utc::now().to_rfc3339();
            let active = all_candidates_cache::ActiveModel {
                expression: Set(expression.to_string()),
                candidates_json: Set(json_str),
                updated_at: Set(now),
            };
            AllCandidatesCache::insert(active)
                .on_conflict(
                    OnConflict::column(all_candidates_cache::Column::Expression)
                        .update_columns([
                            all_candidates_cache::Column::CandidatesJson,
                            all_candidates_cache::Column::UpdatedAt,
                        ])
                        .to_owned(),
                )
                .exec(&self.conn)
                .await?;
        }
        Ok(())
    }

    pub async fn get_cached_ai_analysis(
        &self,
        p: GetCachedAiParams<'_>,
    ) -> Result<Option<crate::ai::AiAnalysisResult>> {
        if p.ttl_minutes == 0 {
            return Ok(None);
        }
        let key = ai_cache_key(p.sentence, p.target_word, p.model);
        if let Some(m) = AiAnalysisCache::find_by_id(&key).one(&self.conn).await? {
            if is_ai_cache_expired(&m.updated_at, p.ttl_minutes) {
                return Ok(None);
            }
            let res = crate::ai::AiAnalysisResult {
                card_index: p.card_index,
                recommended_candidate_index: m.recommended_candidate_index.map(|v| v as usize),
                recommended_sense_index: m.recommended_sense_index.map(|v| v as usize),
                recommended_reading: m.recommended_reading,
                custom_definition_suggestion: m.custom_definition_suggestion,
                explanation: m.explanation,
                english_natural: m.english_natural,
                english_literal: m.english_literal,
                kannada_natural: m.kannada_natural,
                kannada_literal: m.kannada_literal,
                parsing_warning: m.parsing_warning,
            };
            return Ok(Some(res));
        }
        Ok(None)
    }

    pub async fn cache_ai_analysis(
        &self,
        sentence: &str,
        target_word: &str,
        model: &str,
        res: &crate::ai::AiAnalysisResult,
    ) -> Result<()> {
        let key = ai_cache_key(sentence, target_word, model);
        let now = chrono::Utc::now().format("%Y-%m-%d %H:%M:%S").to_string();
        let active = ai_analysis_cache::ActiveModel {
            cache_key: Set(key),
            english_natural: Set(res.english_natural.clone()),
            english_literal: Set(res.english_literal.clone()),
            kannada_natural: Set(res.kannada_natural.clone()),
            kannada_literal: Set(res.kannada_literal.clone()),
            parsing_warning: Set(res.parsing_warning.clone()),
            recommended_candidate_index: Set(res.recommended_candidate_index.map(|v| v as i64)),
            recommended_sense_index: Set(res.recommended_sense_index.map(|v| v as i64)),
            recommended_reading: Set(res.recommended_reading.clone()),
            custom_definition_suggestion: Set(res.custom_definition_suggestion.clone()),
            explanation: Set(res.explanation.clone()),
            updated_at: Set(now),
        };
        AiAnalysisCache::insert(active)
            .on_conflict(
                OnConflict::column(ai_analysis_cache::Column::CacheKey)
                    .update_columns([
                        ai_analysis_cache::Column::EnglishNatural,
                        ai_analysis_cache::Column::EnglishLiteral,
                        ai_analysis_cache::Column::KannadaNatural,
                        ai_analysis_cache::Column::KannadaLiteral,
                        ai_analysis_cache::Column::ParsingWarning,
                        ai_analysis_cache::Column::RecommendedCandidateIndex,
                        ai_analysis_cache::Column::RecommendedSenseIndex,
                        ai_analysis_cache::Column::RecommendedReading,
                        ai_analysis_cache::Column::CustomDefinitionSuggestion,
                        ai_analysis_cache::Column::Explanation,
                        ai_analysis_cache::Column::UpdatedAt,
                    ])
                    .to_owned(),
            )
            .exec(&self.conn)
            .await?;
        Ok(())
    }

    pub async fn clean_expired_ai_cache(&self, ttl_minutes: usize) -> Result<usize> {
        if ttl_minutes == 0 {
            let res = AiAnalysisCache::delete_many().exec(&self.conn).await?;
            return Ok(res.rows_affected as usize);
        }
        let sql = format!(
            "DELETE FROM ai_analysis_cache WHERE replace(substr(updated_at, 1, 19), 'T', ' ') < datetime('now', '-{} minutes')",
            ttl_minutes
        );
        let res = self.conn.execute_unprepared(&sql).await?;
        Ok(res.rows_affected() as usize)
    }

    pub async fn is_offline_dict_indexed(&self) -> Result<bool> {
        let count = OfflineTerms::find().count(&self.conn).await?;
        Ok(count > 0)
    }

    pub async fn insert_offline_terms_batch(
        &mut self,
        terms: &[(String, String, String, String, String, i64)],
    ) -> Result<usize> {
        if terms.is_empty() {
            return Ok(0);
        }
        let total = terms.len();
        let models: Vec<offline_terms::ActiveModel> = terms
            .iter()
            .map(
                |(expr, reading, def, pitch, dict, score)| offline_terms::ActiveModel {
                    rowid: sea_orm::ActiveValue::NotSet,
                    expression: Set(expr.clone()),
                    reading: Set(reading.clone()),
                    definition: Set(def.clone()),
                    pitch_accent: Set(pitch.clone()),
                    dict_name: Set(dict.clone()),
                    score: Set(*score as i32),
                },
            )
            .collect();

        let txn = self.conn.begin().await?;
        for chunk in models.chunks(500) {
            OfflineTerms::insert_many(chunk.to_vec()).exec(&txn).await?;
        }
        txn.commit().await?;
        Ok(total)
    }

    pub async fn query_offline_terms(
        &self,
        word: &str,
        exact_only: bool,
    ) -> Result<Vec<crate::dict::LookupResult>> {
        let word_hira = crate::nlp::kata_to_hira(word);
        let is_short_hiragana =
            word.chars().all(|c| matches!(c, '\u{3040}'..='\u{309F}')) && word.chars().count() <= 3;

        let exact_query = OfflineTerms::find().filter(
            Condition::any()
                .add(offline_terms::Column::Expression.eq(word))
                .add(offline_terms::Column::Reading.eq(word))
                .add(offline_terms::Column::Reading.eq(&word_hira)),
        );

        let exact_items = exact_query
            .order_by_desc(offline_terms::Column::Score)
            .limit(50)
            .all(&self.conn)
            .await?;

        if !exact_items.is_empty() || exact_only {
            let mut results = group_offline_senses(exact_items);

            results.sort_by_key(|res| {
                let is_exact_expr = res.expression == word;
                let is_exact = is_exact_expr || res.reading == word || res.reading == word_hira;
                let is_uk_kana = is_short_hiragana
                    && res.reading == word
                    && res.definition.contains("[")
                    && (res.definition.contains("uk]") || res.definition.contains("uk "));
                (!is_exact_expr, !is_exact, !is_uk_kana)
            });

            return Ok(results);
        }

        self.prefix_terms(word, is_short_hiragana).await
    }
    async fn prefix_terms(
        &self,
        word: &str,
        is_short_hiragana: bool,
    ) -> Result<Vec<crate::dict::LookupResult>> {
        let expr_range = match next_prefix(word) {
            Some(upper) => Condition::all()
                .add(offline_terms::Column::Expression.gte(word))
                .add(offline_terms::Column::Expression.lt(upper)),
            None => Condition::all().add(offline_terms::Column::Expression.gte(word)),
        };
        let fallback_cond = if is_short_hiragana {
            expr_range
        } else {
            let read_range = match next_prefix(word) {
                Some(upper) => Condition::all()
                    .add(offline_terms::Column::Reading.gte(word))
                    .add(offline_terms::Column::Reading.lt(upper)),
                None => Condition::all().add(offline_terms::Column::Reading.gte(word)),
            };
            Condition::any().add(expr_range).add(read_range)
        };

        let fallback_items = OfflineTerms::find()
            .filter(fallback_cond)
            .order_by_desc(offline_terms::Column::Score)
            .limit(50)
            .all(&self.conn)
            .await?;

        Ok(group_offline_senses(fallback_items))
    }
}

fn strip_sense_prefix(def: &str) -> &str {
    let trimmed = def.trim();
    if let Some(pos) = trimmed.find(". ") {
        if trimmed[..pos].chars().all(|c| c.is_ascii_digit()) {
            return trimmed[pos + 2..].trim();
        }
    }
    trimmed
}

fn group_offline_senses(items: Vec<offline_terms::Model>) -> Vec<crate::dict::LookupResult> {
    let mut grouped: Vec<((String, String), Vec<String>, String)> = Vec::new();
    let mut index_map: std::collections::HashMap<(String, String), usize> =
        std::collections::HashMap::new();

    for m in items {
        let key = (m.expression.clone(), m.reading.clone());
        let sense_body = strip_sense_prefix(&m.definition).to_string();
        if let Some(&idx) = index_map.get(&key) {
            if !grouped[idx].1.contains(&sense_body) {
                grouped[idx].1.push(sense_body);
            }
            if grouped[idx].2 == "LH" && m.pitch_accent != "LH" {
                grouped[idx].2 = m.pitch_accent;
            }
        } else {
            let idx = grouped.len();
            index_map.insert(key.clone(), idx);
            grouped.push((key, vec![sense_body], m.pitch_accent));
        }
    }

    grouped
        .into_iter()
        .map(|((expression, reading), senses, pitch_accent)| {
            let definition = senses
                .into_iter()
                .enumerate()
                .map(|(i, body)| format!("{}. {}", i + 1, body))
                .collect::<Vec<_>>()
                .join("\n│                 ");
            crate::dict::LookupResult {
                expression,
                reading,
                definition,
                pitch_accent,
            }
        })
        .collect()
}
