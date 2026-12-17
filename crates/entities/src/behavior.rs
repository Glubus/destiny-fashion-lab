//! What a save does besides writing the row. A row changed through its
//! `ActiveModel` gets a fresh `updated_at` unless the caller set one.
//!
//! The impls are here, beside the generated types, because Rust allows a
//! trait impl only in the crate of the type or of the trait.

use sea_orm::{ActiveModelBehavior, ActiveValue, ConnectionTrait, DbErr};

use crate::{
    accounts, items, manifest_definitions, manifest_imports, outfit_comments, outfit_likes,
    outfit_tags, outfits, saved_outfits, sessions,
};

/// `before_save` of the tables that have an `updated_at` column.
macro_rules! touch_on_update {
    ($($table:ident),* $(,)?) => {$(
        #[async_trait::async_trait]
        impl ActiveModelBehavior for $table::ActiveModel {
            async fn before_save<C>(self, _db: &C, insert: bool) -> Result<Self, DbErr>
            where
                C: ConnectionTrait,
            {
                if !insert && self.updated_at.is_unchanged() {
                    let mut this = self;
                    this.updated_at = ActiveValue::Set(chrono::Utc::now().into());
                    Ok(this)
                } else {
                    Ok(self)
                }
            }
        }
    )*};
}

touch_on_update!(
    accounts,
    items,
    manifest_definitions,
    manifest_imports,
    outfit_comments,
    outfit_likes,
    outfit_tags,
    outfits,
    saved_outfits,
    sessions,
);

#[async_trait::async_trait]
impl ActiveModelBehavior for crate::outfit_wear_counts::ActiveModel {}
