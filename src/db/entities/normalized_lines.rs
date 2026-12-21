use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, DeriveEntityModel, Eq)]
#[sea_orm(table_name = "normalized_lines")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub model_version: String,
    #[sea_orm(primary_key, auto_increment = false)]
    pub raw_text: String,
    pub normalized_text: String,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
