use anyhow::{Context, Result};
use sea_orm::{ConnectOptions, ConnectionTrait, Database as SeaDatabase, DatabaseConnection};
use std::path::Path;

pub mod bundles;
pub mod cache;
pub mod cards;
pub mod entities;
pub mod normalized;
pub mod quality_cache;
pub mod undo;
pub mod words;

pub use cache::*;
pub use cards::*;
pub use entities::*;
pub use quality_cache::*;
pub use undo::*;

const SCHEMA_VERSION: i64 = 3;

fn encode_sqlite_path(path: &Path) -> String {
    let raw = path.to_string_lossy();
    let mut encoded = String::with_capacity(raw.len());
    for byte in raw.bytes() {
        match byte {
            b'%' => encoded.push_str("%25"),
            b'#' => encoded.push_str("%23"),
            b'?' => encoded.push_str("%3F"),
            _ => encoded.push(byte as char),
        }
    }
    encoded
}

#[derive(Debug, Clone)]
pub struct Database {
    conn: DatabaseConnection,
}

impl Database {
    pub async fn open(db_path: &Path) -> Result<Self> {
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent)?;
        }

        let abs_path = if db_path.is_absolute() {
            db_path.to_path_buf()
        } else {
            std::env::current_dir()?.join(db_path)
        };

        let db_url = format!("sqlite://{}?mode=rwc", encode_sqlite_path(&abs_path));
        let mut opts = ConnectOptions::new(db_url);
        opts.max_connections(1).min_connections(1);
        let conn = SeaDatabase::connect(opts)
            .await
            .with_context(|| format!("Failed to open SQLite database at {}", db_path.display()))?;

        let db = Database { conn };
        db.configure_pragmas().await?;
        db.init_schema().await?;
        Ok(db)
    }

    pub async fn close(self) -> Result<()> {
        self.conn
            .close()
            .await
            .context("Failed to close SQLite database connection pool")
    }

    async fn configure_pragmas(&self) -> Result<()> {
        self.conn
            .execute_unprepared(
                "
                PRAGMA journal_mode = WAL;
                PRAGMA synchronous = NORMAL;
                PRAGMA busy_timeout = 5000;
                PRAGMA cache_size = -16000;
                PRAGMA temp_store = MEMORY;
                ",
            )
            .await?;
        Ok(())
    }

    async fn read_user_version(&self) -> i64 {
        let Ok(Some(row)) = self
            .conn
            .query_one(sea_orm::Statement::from_string(
                self.conn.get_database_backend(),
                "PRAGMA user_version".to_string(),
            ))
            .await
        else {
            return 0;
        };
        row.try_get_by_index::<i64>(0).unwrap_or(0)
    }

    async fn init_schema(&self) -> Result<()> {
        let version = self.read_user_version().await;
        if version >= SCHEMA_VERSION {
            return Ok(());
        }
        if version < 1 {
            self.initialize_base_schema().await?;
        }
        if version < 2 {
            self.conn
                .execute_unprepared(
                    "CREATE INDEX IF NOT EXISTS idx_known_words_source ON known_words(source);",
                )
                .await?;
        }
        if version < 3 {
            self.migrate_v3_card_quality().await?;
        }
        self.conn
            .execute_unprepared(&format!("PRAGMA user_version = {SCHEMA_VERSION};"))
            .await?;
        Ok(())
    }

    async fn existing_table_columns(&self, table: &str) -> Result<Vec<String>> {
        let sql = format!("PRAGMA table_info({table})");
        let rows = self
            .conn
            .query_all(sea_orm::Statement::from_string(
                self.conn.get_database_backend(),
                sql,
            ))
            .await?;
        Ok(rows
            .into_iter()
            .filter_map(|r| r.try_get::<String>("", "name").ok())
            .collect())
    }

    async fn add_missing_column(&self, table: &str, column: &str, col_def: &str) -> Result<()> {
        let cols = self.existing_table_columns(table).await?;
        if cols.iter().any(|c| c == column) {
            return Ok(());
        }
        let sql = format!("ALTER TABLE {table} ADD COLUMN {column} {col_def}");
        self.conn.execute_unprepared(&sql).await?;
        Ok(())
    }

    async fn migrate_v3_card_quality(&self) -> Result<()> {
        let builder = self.conn.get_database_backend();
        let schema = sea_orm::Schema::new(builder);
        for stmt in [
            schema
                .create_table_from_entity(OnlineSearchCache)
                .if_not_exists()
                .take(),
            schema
                .create_table_from_entity(GrammarCache)
                .if_not_exists()
                .take(),
        ] {
            self.conn.execute(builder.build(&stmt)).await?;
        }
        const NEW_CARD_COLS: &[(&str, &str)] = &[
            ("source_provider", "TEXT"),
            ("source_id", "TEXT"),
            ("source_title", "TEXT"),
            ("episode_label", "TEXT"),
            ("cue_start_ms", "INTEGER"),
            ("cue_end_ms", "INTEGER"),
            ("audio_start_ms", "INTEGER"),
            ("audio_end_ms", "INTEGER"),
            ("notes", "TEXT"),
        ];
        for &(col, def) in NEW_CARD_COLS {
            self.add_missing_column("mined_cards", col, def).await?;
        }
        self.conn
            .execute_unprepared(
                "
                CREATE INDEX IF NOT EXISTS idx_online_search_provider_query ON online_search_cache(provider, query);
                CREATE INDEX IF NOT EXISTS idx_grammar_cache_target_ver ON grammar_cache(target_word, prompt_version);
                CREATE INDEX IF NOT EXISTS idx_mined_cards_source_id ON mined_cards(source_provider, source_id);
                ",
            )
            .await?;
        Ok(())
    }

    async fn initialize_base_schema(&self) -> Result<()> {
        self.create_tables().await?;
        self.conn
            .execute_unprepared(
                "
                CREATE INDEX IF NOT EXISTS idx_offline_terms_expr ON offline_terms(expression);
                CREATE INDEX IF NOT EXISTS idx_offline_terms_reading ON offline_terms(reading);
                CREATE INDEX IF NOT EXISTS idx_bundled_media_fps ON bundled_media(video_fingerprint, subtitle_fingerprint);
                CREATE INDEX IF NOT EXISTS idx_bundled_media_sub_fp ON bundled_media(subtitle_fingerprint);
                DELETE FROM dictionary_cache WHERE definition LIKE '%[Noun] serif%' OR definition LIKE '%[Wikipedia definition] Serif%';
                ",
            )
            .await?;
        self.run_legacy_migrations().await;
        Ok(())
    }

    async fn create_tables(&self) -> Result<()> {
        let builder = self.conn.get_database_backend();
        let schema = sea_orm::Schema::new(builder);
        let table_stmts = [
            schema
                .create_table_from_entity(KnownWords)
                .if_not_exists()
                .take(),
            schema
                .create_table_from_entity(IgnoredWords)
                .if_not_exists()
                .take(),
            schema
                .create_table_from_entity(DictionaryCache)
                .if_not_exists()
                .take(),
            schema
                .create_table_from_entity(AllCandidatesCache)
                .if_not_exists()
                .take(),
            schema
                .create_table_from_entity(MinedCards)
                .if_not_exists()
                .take(),
            schema
                .create_table_from_entity(AiAnalysisCache)
                .if_not_exists()
                .take(),
            schema
                .create_table_from_entity(OfflineTerms)
                .if_not_exists()
                .take(),
            schema
                .create_table_from_entity(BundledMedia)
                .if_not_exists()
                .take(),
            schema
                .create_table_from_entity(NormalizedLines)
                .if_not_exists()
                .take(),
        ];
        for stmt in table_stmts {
            self.conn.execute(builder.build(&stmt)).await?;
        }
        Ok(())
    }

    async fn run_legacy_migrations(&self) {
        const MIGRATIONS: &[&str] = &[
            "ALTER TABLE mined_cards ADD COLUMN anki_note_id INTEGER",
            "ALTER TABLE mined_cards ADD COLUMN anki_sync_pending BOOLEAN NOT NULL DEFAULT 0",
            "ALTER TABLE mined_cards ADD COLUMN pitch_accent TEXT",
            "ALTER TABLE mined_cards ADD COLUMN english_natural TEXT",
            "ALTER TABLE mined_cards ADD COLUMN english_literal TEXT",
            "ALTER TABLE mined_cards ADD COLUMN kannada_natural TEXT",
            "ALTER TABLE mined_cards ADD COLUMN kannada_literal TEXT",
            "ALTER TABLE ai_analysis_cache ADD COLUMN recommended_candidate_index INTEGER",
            "ALTER TABLE ai_analysis_cache ADD COLUMN recommended_sense_index INTEGER",
            "ALTER TABLE ai_analysis_cache ADD COLUMN custom_definition_suggestion TEXT",
            "ALTER TABLE ai_analysis_cache ADD COLUMN explanation TEXT",
            "ALTER TABLE ai_analysis_cache ADD COLUMN recommended_reading TEXT",
            "ALTER TABLE known_words ADD COLUMN source TEXT DEFAULT 'known'",
        ];
        for sql in MIGRATIONS {
            let _ = self.conn.execute_unprepared(sql).await;
        }
    }
}

#[cfg(test)]
mod quality_tests;
