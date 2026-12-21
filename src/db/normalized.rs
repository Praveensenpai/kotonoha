use anyhow::Result;
use sea_orm::{sea_query::OnConflict, ColumnTrait, EntityTrait, QueryFilter, Set};
use std::collections::HashMap;

use super::entities::normalized_lines;
use super::Database;

const INSERT_CHUNK_SIZE: usize = 200;

impl Database {
    pub async fn get_all_normalized_lines(
        &self,
        model_version: &str,
    ) -> Result<HashMap<String, String>> {
        let rows = normalized_lines::Entity::find()
            .filter(normalized_lines::Column::ModelVersion.eq(model_version))
            .all(&self.conn)
            .await?;

        Ok(rows
            .into_iter()
            .map(|row| (row.raw_text, row.normalized_text))
            .collect())
    }

    pub async fn save_normalized_lines_batch(
        &self,
        model_version: &str,
        rows: &[(String, String)],
    ) -> Result<()> {
        if rows.is_empty() {
            return Ok(());
        }

        for chunk in rows.chunks(INSERT_CHUNK_SIZE) {
            let models: Vec<normalized_lines::ActiveModel> = chunk
                .iter()
                .map(|(raw, norm)| normalized_lines::ActiveModel {
                    model_version: Set(model_version.to_string()),
                    raw_text: Set(raw.clone()),
                    normalized_text: Set(norm.clone()),
                })
                .collect();

            normalized_lines::Entity::insert_many(models)
                .on_conflict(
                    OnConflict::columns([
                        normalized_lines::Column::ModelVersion,
                        normalized_lines::Column::RawText,
                    ])
                    .update_column(normalized_lines::Column::NormalizedText)
                    .to_owned(),
                )
                .exec(&self.conn)
                .await?;
        }

        Ok(())
    }
}
