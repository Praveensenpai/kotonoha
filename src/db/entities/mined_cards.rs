use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, DeriveEntityModel, Eq)]
#[sea_orm(table_name = "mined_cards")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i64,
    pub sentence: String,
    pub target_word: String,
    pub reading: Option<String>,
    pub pitch_accent: Option<String>,
    pub definition: Option<String>,
    pub audio_path: Option<String>,
    pub image_path: Option<String>,
    pub english_natural: Option<String>,
    pub english_literal: Option<String>,
    pub kannada_natural: Option<String>,
    pub kannada_literal: Option<String>,
    pub anki_note_id: Option<i64>,
    pub anki_sync_pending: bool,
    pub created_at: String,
    pub source_provider: Option<String>,
    pub source_id: Option<String>,
    pub source_title: Option<String>,
    pub episode_label: Option<String>,
    pub cue_start_ms: Option<i64>,
    pub cue_end_ms: Option<i64>,
    pub audio_start_ms: Option<i64>,
    pub audio_end_ms: Option<i64>,
    pub notes: Option<String>,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
