//! The server's answer to the server functions: [`Rpc`] implements
//! [`Backend`] with the same services the REST controllers call, so a
//! function and its REST twin give the same status and code.

use std::sync::Arc;

use async_trait::async_trait;
use axum::http::request::Parts;
use dfl_types::{
    account::{Imported, Me},
    catalog::{CatalogPage, ItemResponse, RandomPool},
    gallery::GalleryPage,
    loadouts::Overview,
    my_outfits::MyOutfitsPage,
    outfit::{Class, CreatedOutfit, NewOutfit, Payload, SharedOutfit},
    owned::Inventory,
    query::{catalog::CatalogQuery, gallery::GalleryQuery},
    social::{Comment, Social},
    wear::Event,
};
use futures_util::{StreamExt as _, stream::BoxStream};
use loco_rs::{app::AppContext, model::query::PaginationQuery};
use server_fns::{Backend, FnError};

use crate::{
    client_ip::ClientIp,
    dtos::{
        items::{catalog_filter, catalog_page},
        me::WearRequest,
        outfits::{gallery_filter, gallery_page, my_outfits_page, reread, reread_input},
    },
    services::{self, Caller},
};
use wardrobe::outfits::{NewOutfit as StoredOutfit, ViewLedger};

/// What the functions need of the server: the app, the visitors' views
/// already counted and how to read an address.
pub struct Rpc {
    ctx: AppContext,
    ledger: Arc<ViewLedger>,
    client_ip: ClientIp,
}

impl Rpc {
    #[must_use]
    pub fn new(ctx: AppContext, ledger: Arc<ViewLedger>, client_ip: ClientIp) -> Self {
        Self {
            ctx,
            ledger,
            client_ip,
        }
    }

    fn caller(&self, who: &Parts) -> Caller {
        Caller::of(who, &self.client_ip)
    }
}

/// The page `page` of an app listing, which has a fixed size.
const fn pagination(page: u64) -> PaginationQuery {
    PaginationQuery {
        page,
        page_size: GalleryQuery::PAGE_SIZE,
    }
}

#[async_trait]
impl Backend for Rpc {
    async fn catalog(&self, who: &Parts, query: CatalogQuery) -> Result<CatalogPage, FnError> {
        let filter = catalog_filter(&query)?;
        let pagination = PaginationQuery {
            page: query.page,
            page_size: CatalogQuery::PAGE_SIZE,
        };
        let page =
            services::catalog::list(&self.ctx, &self.caller(who), &filter, pagination).await?;
        Ok(catalog_page(page))
    }

    async fn item(
        &self,
        _: &Parts,
        game: dfl_types::game::Game,
        hash: u32,
    ) -> Result<ItemResponse, FnError> {
        Ok(services::catalog::item(&self.ctx, game, hash).await?)
    }

    async fn dice_pool(&self, _: &Parts, class: Class) -> Result<RandomPool, FnError> {
        Ok(services::catalog::random_pool(&self.ctx, class).await?)
    }

    async fn gallery(&self, _: &Parts, query: GalleryQuery) -> Result<GalleryPage, FnError> {
        let page =
            services::outfits::gallery(&self.ctx, &gallery_filter(&query), pagination(query.page))
                .await?;
        Ok(gallery_page(page))
    }

    async fn outfit(&self, _: &Parts, code: String) -> Result<SharedOutfit, FnError> {
        let outfit = services::outfits::show(&self.ctx, &code).await?;
        Ok(reread(&outfit)?)
    }

    async fn outfit_page(&self, who: &Parts, code: String) -> Result<SharedOutfit, FnError> {
        Ok(services::outfits::page(&self.ctx, &self.ledger, &self.caller(who), &code).await?)
    }

    async fn look(&self, _: &Parts, link: String) -> Result<Payload, FnError> {
        Ok(services::outfits::look(&self.ctx, &link).await?)
    }

    async fn saved_codes(&self, who: &Parts) -> Result<Vec<String>, FnError> {
        Ok(services::saved::codes(&self.ctx, &self.caller(who)).await?)
    }

    async fn saved_page(&self, who: &Parts, page: u64) -> Result<GalleryPage, FnError> {
        let page = services::saved::list(&self.ctx, &self.caller(who), pagination(page)).await?;
        Ok(gallery_page(page))
    }

    async fn my_outfits_page(&self, who: &Parts, page: u64) -> Result<MyOutfitsPage, FnError> {
        let page = services::saved::mine(&self.ctx, &self.caller(who), pagination(page)).await?;
        Ok(my_outfits_page(page))
    }

    async fn my_outfit_codes(&self, who: &Parts) -> Result<Vec<String>, FnError> {
        Ok(services::saved::mine_codes(&self.ctx, &self.caller(who)).await?)
    }

    async fn me(&self, who: &Parts) -> Result<Me, FnError> {
        let (me, stale) = services::account::me(&self.ctx, &self.caller(who)).await?;
        if let Some(cookie) = stale {
            server_fns::set_cookie(&cookie.to_string());
        }
        Ok(me)
    }

    async fn character_outfit(&self, who: &Parts, id: String) -> Result<Imported, FnError> {
        Ok(services::account::character_outfit(&self.ctx, &self.caller(who), &id).await?)
    }

    async fn import_dim(&self, _: &Parts, link: String) -> Result<Imported, FnError> {
        Ok(services::dim::import(&self.ctx, &link).await?)
    }

    async fn loadouts_overview(&self, who: &Parts) -> Result<Overview, FnError> {
        Ok(services::account::loadouts(&self.ctx, &self.caller(who)).await?)
    }

    async fn owned(&self, who: &Parts) -> Result<Inventory, FnError> {
        Ok(services::account::owned(&self.ctx, &self.caller(who), false).await?)
    }

    async fn save_outfit(&self, who: &Parts, outfit: NewOutfit) -> Result<CreatedOutfit, FnError> {
        let owner = services::session::account_id(&self.ctx, &self.caller(who)).await?;
        let created =
            services::outfits::create(&self.ctx, owner, || reread_input::<StoredOutfit>(&outfit))
                .await?;
        Ok(CreatedOutfit { code: created.code })
    }

    async fn delete_outfit(&self, who: &Parts, code: String) -> Result<(), FnError> {
        Ok(services::outfits::remove(&self.ctx, &self.caller(who), &code).await?)
    }

    async fn set_saved(&self, who: &Parts, code: String, saved: bool) -> Result<(), FnError> {
        Ok(services::saved::set(&self.ctx, &self.caller(who), &code, saved).await?)
    }

    async fn outfit_social(&self, who: &Parts, code: String) -> Result<Social, FnError> {
        Ok(services::social::social(&self.ctx, &self.caller(who), &code).await?)
    }

    async fn set_liked(&self, who: &Parts, code: String, liked: bool) -> Result<Social, FnError> {
        Ok(services::social::set_liked(&self.ctx, &self.caller(who), &code, liked).await?)
    }

    async fn add_comment(
        &self,
        who: &Parts,
        code: String,
        body: String,
    ) -> Result<Comment, FnError> {
        Ok(services::social::add_comment(&self.ctx, &self.caller(who), &code, &body).await?)
    }

    async fn delete_comment(&self, who: &Parts, id: i64) -> Result<(), FnError> {
        Ok(services::social::delete_comment(&self.ctx, &self.caller(who), id).await?)
    }

    async fn set_tags(
        &self,
        who: &Parts,
        code: String,
        tags: Vec<String>,
    ) -> Result<Vec<String>, FnError> {
        Ok(services::social::set_tags(&self.ctx, &self.caller(who), &code, &tags).await?)
    }

    async fn sign_out(&self, who: &Parts) -> Result<Option<String>, FnError> {
        let cookie = services::session::sign_out(&self.ctx, &self.caller(who)).await?;
        Ok(Some(cookie.to_string()))
    }

    async fn wear(
        &self,
        who: &Parts,
        id: String,
        payload: Payload,
        code: Option<String>,
        loadout: Option<usize>,
    ) -> Result<BoxStream<'static, Result<Event, FnError>>, FnError> {
        let request = WearRequest {
            payload: reread_input(&payload)?,
            code,
        };
        let received =
            services::wear::start(&self.ctx, &self.caller(who), id, request, loadout).await?;
        Ok(services::wear::events(received).map(Ok).boxed())
    }
}
