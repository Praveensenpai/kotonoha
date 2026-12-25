use anyhow::Result;
use sea_orm::{sea_query::OnConflict, EntityTrait, Set};

use super::entities::*;
use super::Database;

#[derive(Debug, Clone)]
pub struct CachedOnlineSearch {
    pub response_json: String,
    pub created_at_unix: i64,
}

#[derive(Debug, Clone)]
pub struct CachedGrammarEntry {
    pub explanation_json: String,
    pub model_used: String,
}

impl Database {
    pub async fn get_online_search_cache(
        &self,
        cache_key: &str,
    ) -> Result<Option<CachedOnlineSearch>> {
        let row = OnlineSearchCache::find_by_id(cache_key.to_string())
            .one(&self.conn)
            .await?;
        Ok(row.map(|m| CachedOnlineSearch {
            response_json: m.response_json,
            created_at_unix: m.created_at_unix,
        }))
    }

    pub async fn put_online_search_cache(
        &self,
        cache_key: &str,
        provider: &str,
        query: &str,
        response_json: &str,
    ) -> Result<()> {
        let now = chrono::Utc::now().timestamp();
        let active = online_search_cache::ActiveModel {
            cache_key: Set(cache_key.to_string()),
            provider: Set(provider.to_string()),
            query: Set(query.to_string()),
            response_json: Set(response_json.to_string()),
            created_at_unix: Set(now),
        };
        OnlineSearchCache::insert(active)
            .on_conflict(
                OnConflict::column(online_search_cache::Column::CacheKey)
                    .update_columns([
                        online_search_cache::Column::ResponseJson,
                        online_search_cache::Column::CreatedAtUnix,
                    ])
                    .to_owned(),
            )
            .exec(&self.conn)
            .await?;
        Ok(())
    }

    pub async fn get_grammar_cache(&self, cache_key: &str) -> Result<Option<CachedGrammarEntry>> {
        let row = GrammarCache::find_by_id(cache_key.to_string())
            .one(&self.conn)
            .await?;
        Ok(row.map(|m| CachedGrammarEntry {
            explanation_json: m.explanation_json,
            model_used: m.model_used,
        }))
    }

    pub async fn put_grammar_cache(
        &self,
        cache_key: &str,
        entry: GrammarCacheWrite<'_>,
    ) -> Result<()> {
        let now = chrono::Utc::now().timestamp();
        let active = grammar_cache::ActiveModel {
            cache_key: Set(cache_key.to_string()),
            sentence: Set(entry.sentence.to_string()),
            target_word: Set(entry.target_word.to_string()),
            language: Set(entry.language.to_string()),
            prompt_version: Set(entry.prompt_version.to_string()),
            explanation_json: Set(entry.explanation_json.to_string()),
            model_used: Set(entry.model_used.to_string()),
            created_at_unix: Set(now),
        };
        GrammarCache::insert(active)
            .on_conflict(
                OnConflict::column(grammar_cache::Column::CacheKey)
                    .update_columns([
                        grammar_cache::Column::ExplanationJson,
                        grammar_cache::Column::ModelUsed,
                        grammar_cache::Column::CreatedAtUnix,
                    ])
                    .to_owned(),
            )
            .exec(&self.conn)
            .await?;
        Ok(())
    }

    #[cfg(test)]
    pub async fn table_accessible(&self, table_name: &str) -> bool {
        use sea_orm::ConnectionTrait;
        let sql = format!("SELECT 1 FROM {table_name} LIMIT 1");
        self.conn
            .query_one(sea_orm::Statement::from_string(
                self.conn.get_database_backend(),
                sql,
            ))
            .await
            .is_ok()
    }
}

pub struct GrammarCacheWrite<'a> {
    pub sentence: &'a str,
    pub target_word: &'a str,
    pub language: &'a str,
    pub prompt_version: &'a str,
    pub explanation_json: &'a str,
    pub model_used: &'a str,
}
