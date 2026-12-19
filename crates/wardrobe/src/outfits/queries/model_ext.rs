//! The queries of the outfits table.

use std::{
    collections::{BTreeSet, HashMap},
    path::Path,
};

use dfl_types::guardian::Class;
use loco_rs::{prelude::*, storage::Storage};
use rand::{Rng, distr::Alphanumeric};

use super::{
    page::{bounded, response},
    view_ledger::ViewLedger,
};
use crate::outfits::{
    Filter, Model, NewOutfit, Payload, PreviewImage, Sort, model::preview_image::IMAGE_FOLDER,
};
use crate::{
    Error,
    loadouts_overview::{LookPiece, Weapon, hashes_of, look},
};
use catalog::items;
use catalog::items::ModelExt as _;

/// What a list of outfits shows besides their rows, by outfit id (authors
/// by account id): see [`Model::details`].
#[derive(Debug, Default)]
pub struct Details {
    /// [`Model::authors`].
    pub authors: HashMap<i64, String>,
    /// [`Model::looks`].
    pub looks: HashMap<i64, Vec<LookPiece>>,
    /// [`Model::save_counts`].
    pub saves: HashMap<i64, i64>,
}

/// Length of a share code: 62^8 ≈ 2·10^14 codes.
const CODE_LEN: usize = 8;
/// Inserts attempted before giving up on drawing an unused code.
const CODE_ATTEMPTS: usize = 3;

fn new_code() -> String {
    rand::rng()
        .sample_iter(Alphanumeric)
        .take(CODE_LEN)
        .map(char::from)
        .collect()
}

/// Deletes the image of `outfit` when it has one stored; failures are logged.
async fn remove_image(outfit: &Model, storage: &Storage) {
    let Some(path) = outfit.image_path() else {
        return;
    };
    let removed = match storage.exists(path).await {
        Ok(true) => storage.delete(path).await,
        Ok(false) => Ok(()),
        Err(error) => Err(error),
    };
    if let Err(error) = removed {
        tracing::warn!(%error, code = %outfit.code, "outfit image not deleted");
    }
}

/// What the outfits table can do beyond what sea-orm gives [`Model`]. A trait,
/// because the entity lives in the `entities` crate and an inherent `impl` of
/// it cannot.
#[allow(async_fn_in_trait)]
pub trait ModelExt: Sized {
    /// # Errors
    /// `Error::NotFound` when no outfit has this code.
    async fn find_by_code(db: &DatabaseConnection, code: &str) -> Result<Self, Error>;

    /// Like [`Self::find_by_code`], for a page view by `visitor` (see
    /// [`ViewLedger::admit`]): counts it unless the visitor already added a
    /// view to this outfit within the hour. An unknown code leaves no trace
    /// in the ledger.
    ///
    /// # Errors
    /// `Error::NotFound` when no outfit has this code.
    async fn find_and_count_view(
        db: &DatabaseConnection,
        code: &str,
        ledger: &ViewLedger,
        visitor: &str,
    ) -> Result<Self, Error>;

    /// How many outfits `owner` keeps, listed or not.
    ///
    /// # Errors
    /// Database errors.
    async fn count_owned(db: &DatabaseConnection, owner: i64) -> Result<u64, Error>;

    /// Counts a run of "Wear in game" of the outfit with this `code`; an
    /// unknown code counts nothing.
    ///
    /// # Errors
    /// Database errors.
    async fn count_wear(db: &DatabaseConnection, code: &str) -> Result<(), Error>;

    /// How many accounts saved each of `outfits`, by outfit id; an outfit
    /// nobody saved is absent.
    ///
    /// # Errors
    /// Database errors.
    async fn save_counts(
        db: &DatabaseConnection,
        outfits: &[Self],
    ) -> Result<HashMap<i64, i64>, Error>;

    /// How many accounts saved it.
    ///
    /// # Errors
    /// Database errors.
    async fn save_count(&self, db: &DatabaseConnection) -> Result<i64, Error>;

    /// One page of the outfits listed in the gallery.
    ///
    /// # Errors
    /// Database errors.
    async fn list(
        db: &DatabaseConnection,
        filter: &Filter,
        pagination: &query::PaginationQuery,
    ) -> Result<query::PageResponse<Self>, Error>;

    /// One page of every outfit `owner` saved while signed in, listed or
    /// not, the newest first.
    ///
    /// # Errors
    /// Database errors.
    async fn list_owned(
        db: &DatabaseConnection,
        owner: i64,
        pagination: &query::PaginationQuery,
    ) -> Result<query::PageResponse<Self>, Error>;

    /// The share codes of everything `owner` saved while signed in, the
    /// newest first, for a page to know which outfits are theirs.
    ///
    /// # Errors
    /// Database errors.
    async fn codes_owned(db: &DatabaseConnection, owner: i64) -> Result<Vec<String>, Error>;

    /// Deletes the outfit, the favorites that point at it and its preview
    /// image. The image goes last and best effort: one that is already gone
    /// is fine, and one that cannot be removed leaves a file nothing refers
    /// to, which is not worth failing a deletion that happened.
    ///
    /// # Errors
    /// Database errors.
    async fn remove(self, db: &DatabaseConnection, storage: &Storage) -> Result<(), Error>;

    /// Bungie names of the accounts that saved `outfits`, by account id.
    ///
    /// # Errors
    /// Database errors.
    async fn authors(
        db: &DatabaseConnection,
        outfits: &[Self],
    ) -> Result<HashMap<i64, String>, Error>;

    /// What each of `outfits` visibly wears, armor only (a card is about the
    /// fashion, not the gun), by outfit id, computed from the payloads. A
    /// payload the server cannot read has an empty look.
    ///
    /// # Errors
    /// Database errors.
    async fn looks(
        db: &DatabaseConnection,
        outfits: &[Self],
    ) -> Result<HashMap<i64, Vec<LookPiece>>, Error>;

    /// What a list of `outfits` shows besides their rows.
    ///
    /// # Errors
    /// Database errors.
    async fn details(db: &DatabaseConnection, outfits: &[Self]) -> Result<Details, Error>;

    /// Bungie name of the account that saved it, if one did.
    ///
    /// # Errors
    /// Database errors.
    async fn author(&self, db: &DatabaseConnection) -> Result<Option<String>, Error>;

    /// Where the preview image is stored, when there is one.
    #[must_use]
    fn image_path(&self) -> Option<&Path>;

    /// The preview image's WebP bytes.
    ///
    /// # Errors
    /// `Error::NotFound` when the outfit has no image, or the
    /// storage error.
    async fn image(&self, storage: &Storage) -> Result<Vec<u8>, Error>;

    /// Saves an outfit already checked by [`NewOutfit::problems`] (and its
    /// `image` by [`NewOutfit::preview`]) under a fresh random code, as
    /// account `owner`'s: every stored outfit has an owner. The name is
    /// stored cleaned, see [`clean_name`]. The
    /// unique index on `code` settles collisions: a taken code is redrawn.
    /// If the image cannot be stored the outfit is not kept.
    ///
    /// # Errors
    /// Database or storage errors, or `Error::AlreadyExists` if
    /// every drawn code was taken.
    async fn create(
        db: &DatabaseConnection,
        storage: &Storage,
        outfit: &NewOutfit,
        image: Option<&PreviewImage>,
        owner: i64,
    ) -> Result<Self, Error>;
}

impl ModelExt for Model {
    async fn find_by_code(db: &DatabaseConnection, code: &str) -> Result<Self, Error> {
        queries::outfits::find_by_code(db, code)
            .await?
            .ok_or(Error::NotFound)
    }

    async fn find_and_count_view(
        db: &DatabaseConnection,
        code: &str,
        ledger: &ViewLedger,
        visitor: &str,
    ) -> Result<Self, Error> {
        let outfit = Self::find_by_code(db, code).await?;
        if ledger.admit(visitor, outfit.id) {
            queries::outfits::add_view(db, outfit.id).await?;
        }
        Ok(outfit)
    }

    async fn count_owned(db: &DatabaseConnection, owner: i64) -> Result<u64, Error> {
        Ok(queries::outfits::count_owned(db, owner).await?)
    }

    async fn count_wear(db: &DatabaseConnection, code: &str) -> Result<(), Error> {
        Ok(queries::outfits::add_wear(db, code).await?)
    }

    async fn save_counts(
        db: &DatabaseConnection,
        outfits: &[Self],
    ) -> Result<HashMap<i64, i64>, Error> {
        if outfits.is_empty() {
            return Ok(HashMap::new());
        }
        let ids: Vec<i64> = outfits.iter().map(|o| o.id).collect();
        Ok(queries::saved_outfits::counts(db, &ids)
            .await?
            .into_iter()
            .collect())
    }

    async fn save_count(&self, db: &DatabaseConnection) -> Result<i64, Error> {
        Ok(Self::save_counts(db, std::slice::from_ref(self))
            .await?
            .get(&self.id)
            .copied()
            .unwrap_or(0))
    }

    async fn list(
        db: &DatabaseConnection,
        filter: &Filter,
        pagination: &query::PaginationQuery,
    ) -> Result<query::PageResponse<Self>, Error> {
        let tag = filter
            .tag
            .as_deref()
            .and_then(|tag| dfl_types::social::normalize_tag(tag).ok());
        let gallery = queries::outfits::Gallery {
            author: filter.author,
            class: filter.class.map(Class::as_str),
            popular: filter.sort == Sort::Popular,
            tag: tag.as_deref(),
            search: filter.search.as_deref(),
        };
        let pagination = bounded(pagination);
        let page =
            queries::outfits::gallery(db, &gallery, pagination.page, pagination.page_size).await?;
        Ok(response(page, &pagination))
    }

    async fn list_owned(
        db: &DatabaseConnection,
        owner: i64,
        pagination: &query::PaginationQuery,
    ) -> Result<query::PageResponse<Self>, Error> {
        let pagination = bounded(pagination);
        let page =
            queries::outfits::owned_by(db, owner, pagination.page, pagination.page_size).await?;
        Ok(response(page, &pagination))
    }

    async fn codes_owned(db: &DatabaseConnection, owner: i64) -> Result<Vec<String>, Error> {
        Ok(queries::outfits::codes_owned(db, owner).await?)
    }

    async fn remove(self, db: &DatabaseConnection, storage: &Storage) -> Result<(), Error> {
        let transaction = db.begin().await?;
        queries::saved_outfits::delete_of_outfit(&transaction, self.id).await?;
        queries::outfit_likes::delete_of_outfit(&transaction, self.id).await?;
        queries::outfit_comments::delete_of_outfit(&transaction, self.id).await?;
        queries::outfit_tags::delete_of_outfit(&transaction, self.id).await?;
        queries::outfits::delete(&transaction, self.id).await?;
        transaction.commit().await?;
        remove_image(&self, storage).await;
        Ok(())
    }

    async fn authors(
        db: &DatabaseConnection,
        outfits: &[Self],
    ) -> Result<HashMap<i64, String>, Error> {
        let ids: BTreeSet<i64> = outfits.iter().filter_map(|o| o.owner_id).collect();
        if ids.is_empty() {
            return Ok(HashMap::new());
        }
        let ids: Vec<i64> = ids.into_iter().collect();
        Ok(queries::accounts::authors(db, &ids)
            .await?
            .into_iter()
            .collect())
    }

    async fn looks(
        db: &DatabaseConnection,
        outfits: &[Self],
    ) -> Result<HashMap<i64, Vec<LookPiece>>, Error> {
        let payloads: Vec<(i64, Payload)> = outfits
            .iter()
            .filter_map(|o| Some((o.id, serde_json::from_value(o.payload.clone()).ok()?)))
            .collect();
        let hashes: Vec<dfl_types::game::ItemId> = payloads
            .iter()
            .flat_map(|(_, payload)| hashes_of(payload, Weapon::Left))
            .collect();
        let catalog = items::Model::find_summaries(db, &hashes).await?;
        Ok(payloads
            .into_iter()
            .map(|(id, payload)| (id, look(&payload, &catalog, Weapon::Left, &BTreeSet::new())))
            .collect())
    }

    async fn details(db: &DatabaseConnection, outfits: &[Self]) -> Result<Details, Error> {
        Ok(Details {
            authors: Self::authors(db, outfits).await?,
            looks: Self::looks(db, outfits).await?,
            saves: Self::save_counts(db, outfits).await?,
        })
    }

    async fn author(&self, db: &DatabaseConnection) -> Result<Option<String>, Error> {
        Ok(Self::authors(db, std::slice::from_ref(self))
            .await?
            .into_values()
            .next())
    }

    fn image_path(&self) -> Option<&Path> {
        self.image_key.as_deref().map(Path::new)
    }

    async fn image(&self, storage: &Storage) -> Result<Vec<u8>, Error> {
        let path = self.image_path().ok_or(Error::NotFound)?;
        storage.download(path).await.map_err(Error::Image)
    }

    async fn create(
        db: &DatabaseConnection,
        storage: &Storage,
        outfit: &NewOutfit,
        image: Option<&PreviewImage>,
        owner: i64,
    ) -> Result<Self, Error> {
        let payload = serde_json::to_value(&outfit.payload)?;
        let name = outfit.clean_name();
        for _ in 0..CODE_ATTEMPTS {
            let code = new_code();
            let image_key = image.map(|_| format!("{IMAGE_FOLDER}/{code}.webp"));
            let created = queries::outfits::insert(
                db,
                &queries::outfits::NewOutfit {
                    code: &code,
                    name: &name,
                    payload: &payload,
                    owner_id: owner,
                    listed: outfit.listed,
                    class: outfit.payload.class.as_str(),
                    body: outfit.payload.body.as_str(),
                    image_key: image_key.as_deref(),
                },
            )
            .await?;
            let Some(created) = created else {
                continue;
            };
            if let (Some(image), Some(path)) = (image, created.image_path())
                && let Err(error) = storage.upload(path, &image.0).await
            {
                queries::outfits::delete(db, created.id).await?;
                return Err(Error::Image(error));
            }
            return Ok(created);
        }
        Err(Error::AlreadyExists)
    }
}
