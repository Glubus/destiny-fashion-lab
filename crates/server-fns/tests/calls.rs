//! The bodies of the server functions, called in place with a stand-in
//! backend: what they take from the context and what they put on the HTTP
//! answer. The routes themselves are the server's to test.
#![cfg(feature = "ssr")]

use std::sync::Arc;

use dfl_types::{
    account::{Imported, Me},
    catalog::{CatalogPage, ItemResponse, RandomPool},
    error::ErrorCode,
    gallery::GalleryPage,
    loadouts::Overview,
    my_outfits::MyOutfitsPage,
    outfit::{Body, Class, CreatedOutfit, NewOutfit, Payload, SharedOutfit},
    owned::Inventory,
    query::{catalog::CatalogQuery, gallery::GalleryQuery},
    social::{Comment, Social},
    wear::{Event, Status},
};
use futures_util::{StreamExt, stream, stream::BoxStream};
use http::{HeaderMap, Request, header, request::Parts};
use leptos::{
    prelude::provide_context,
    reactive::{computed::ScopedFuture, owner::Owner},
};
use leptos_axum::ResponseOptions;
use server_fns::{Backend, FnError, Shared};

/// Answers the few calls the tests make; any other is a mistake of a test.
struct Stand;

#[async_trait::async_trait]
impl Backend for Stand {
    async fn gallery(&self, _: &Parts, _: GalleryQuery) -> Result<GalleryPage, FnError> {
        Ok(GalleryPage {
            items: Vec::new(),
            page: 1,
            total_pages: 0,
            total_items: 0,
        })
    }
    async fn me(&self, _: &Parts) -> Result<Me, FnError> {
        Ok(Me::signed_out())
    }
    async fn saved_page(&self, _: &Parts, _: u64) -> Result<GalleryPage, FnError> {
        Err(FnError::api(ErrorCode::Unauthorized, "Sign in"))
    }
    async fn save_outfit(&self, _: &Parts, _: NewOutfit) -> Result<CreatedOutfit, FnError> {
        Err(FnError::api(ErrorCode::RateLimited, "Slow down").retry_after(7))
    }
    async fn sign_out(&self, _: &Parts) -> Result<Option<String>, FnError> {
        Ok(Some("session=; Max-Age=0".to_owned()))
    }
    async fn wear(
        &self,
        _: &Parts,
        id: String,
        _: Payload,
        _: Option<String>,
        _: Option<usize>,
    ) -> Result<BoxStream<'static, Result<Event, FnError>>, FnError> {
        if id == "busy" {
            return Err(FnError::api(ErrorCode::ApplyInProgress, "Wait"));
        }
        Ok(stream::iter([
            Ok(Event::Plan { slots: Vec::new() }),
            Ok(Event::End {
                status: Status::Done,
            }),
            Err(FnError::Cut),
        ])
        .boxed())
    }

    async fn catalog(&self, _: &Parts, _: CatalogQuery) -> Result<CatalogPage, FnError> {
        unimplemented!()
    }
    async fn item(
        &self,
        _: &Parts,
        _: dfl_types::game::Game,
        _: u32,
    ) -> Result<ItemResponse, FnError> {
        unimplemented!()
    }
    async fn dice_pool(&self, _: &Parts, _: Class) -> Result<RandomPool, FnError> {
        unimplemented!()
    }
    async fn outfit(&self, _: &Parts, _: String) -> Result<SharedOutfit, FnError> {
        unimplemented!()
    }
    async fn outfit_page(&self, _: &Parts, _: String) -> Result<SharedOutfit, FnError> {
        unimplemented!()
    }
    async fn look(&self, _: &Parts, _: String) -> Result<Payload, FnError> {
        unimplemented!()
    }
    async fn saved_codes(&self, _: &Parts) -> Result<Vec<String>, FnError> {
        unimplemented!()
    }
    async fn my_outfits_page(&self, _: &Parts, _: u64) -> Result<MyOutfitsPage, FnError> {
        unimplemented!()
    }
    async fn my_outfit_codes(&self, _: &Parts) -> Result<Vec<String>, FnError> {
        unimplemented!()
    }
    async fn character_outfit(&self, _: &Parts, _: String) -> Result<Imported, FnError> {
        unimplemented!()
    }
    async fn import_dim(&self, _: &Parts, _: String) -> Result<Imported, FnError> {
        unimplemented!()
    }
    async fn loadouts_overview(&self, _: &Parts) -> Result<Overview, FnError> {
        unimplemented!()
    }
    async fn owned(&self, _: &Parts) -> Result<Inventory, FnError> {
        unimplemented!()
    }
    async fn delete_outfit(&self, _: &Parts, _: String) -> Result<(), FnError> {
        unimplemented!()
    }
    async fn set_saved(&self, _: &Parts, _: String, _: bool) -> Result<(), FnError> {
        unimplemented!()
    }
    async fn outfit_social(&self, _: &Parts, _: String) -> Result<Social, FnError> {
        unimplemented!()
    }
    async fn set_liked(&self, _: &Parts, _: String, _: bool) -> Result<Social, FnError> {
        unimplemented!()
    }
    async fn add_comment(&self, _: &Parts, _: String, _: String) -> Result<Comment, FnError> {
        unimplemented!()
    }
    async fn delete_comment(&self, _: &Parts, _: i64) -> Result<(), FnError> {
        unimplemented!()
    }
    async fn set_tags(&self, _: &Parts, _: String, _: Vec<String>) -> Result<Vec<String>, FnError> {
        unimplemented!()
    }
}

/// Runs `call` as the server does: in an owner whose context holds the
/// backend (unless `with_backend` is false), the request for `uri`, and the
/// response to fill. Returns the result and what the call put on the
/// response.
async fn call<T>(
    uri: &str,
    with_backend: bool,
    call: impl Future<Output = T>,
) -> (T, ResponseOptions) {
    let (parts, ()) = Request::get(uri).body(()).expect("a request").into_parts();
    let options = ResponseOptions::default();
    let owner = Owner::new();
    let result = owner
        .with(|| {
            provide_context(parts);
            provide_context(options.clone());
            if with_backend {
                provide_context::<Shared>(Arc::new(Stand));
            }
            ScopedFuture::new(call)
        })
        .await;
    (result, options)
}

fn headers(options: &ResponseOptions) -> HeaderMap {
    options.0.read().expect("not poisoned").headers.clone()
}

fn status(options: &ResponseOptions) -> Option<u16> {
    options
        .0
        .read()
        .expect("not poisoned")
        .status
        .map(|status| status.as_u16())
}

fn payload() -> Payload {
    Payload {
        v: 1,
        class: Class::Titan,
        body: Body::Male,
        slots: Default::default(),
        weapon: None,
        pose: None,
        animation: None,
    }
}

fn outfit() -> NewOutfit {
    NewOutfit {
        name: "Mine".to_owned(),
        payload: payload(),
        listed: false,
        image: None,
    }
}

#[tokio::test]
async fn a_call_without_a_backend_is_a_500_not_a_panic() {
    let (result, _) = call(
        "/rpc/gallery",
        false,
        server_fns::gallery(GalleryQuery::default()),
    )
    .await;
    assert_eq!(
        result.unwrap_err().code(),
        Some(ErrorCode::InternalServerError)
    );
}

#[tokio::test]
async fn an_http_error_carries_its_status_and_retry_after() {
    let (result, options) = call("/rpc/save_outfit", true, server_fns::save_outfit(outfit())).await;
    let error = result.unwrap_err();
    assert_eq!(error.code(), Some(ErrorCode::RateLimited));
    assert_eq!(status(&options), Some(429));
    assert_eq!(headers(&options)[header::RETRY_AFTER], "7");
}

#[tokio::test]
async fn a_render_keeps_the_status_of_its_page() {
    let (result, options) = call("/saved", true, server_fns::saved_page(1)).await;
    assert_eq!(result.unwrap_err().code(), Some(ErrorCode::Unauthorized));
    assert_eq!(status(&options), None);
    assert!(headers(&options).is_empty());
    // A path that only starts like the prefix is not a call either.
    let (_, options) = call("/rpcs/x", true, server_fns::saved_page(1)).await;
    assert_eq!(status(&options), None);
}

#[tokio::test]
async fn account_reads_are_private_and_public_ones_are_not() {
    let (me, options) = call("/rpc/me", true, server_fns::me()).await;
    assert_eq!(me.unwrap(), Me::signed_out());
    assert_eq!(
        headers(&options)[header::CACHE_CONTROL],
        "private, no-store"
    );

    let (page, options) = call(
        "/rpc/gallery",
        true,
        server_fns::gallery(GalleryQuery::default()),
    )
    .await;
    assert_eq!(page.unwrap().page, 1);
    assert!(headers(&options).get(header::CACHE_CONTROL).is_none());
}

#[tokio::test]
async fn signing_out_clears_the_cookie_the_backend_names() {
    let (result, options) = call("/rpc/sign_out", true, server_fns::sign_out()).await;
    result.unwrap();
    assert_eq!(headers(&options)[header::SET_COOKIE], "session=; Max-Age=0");
}

#[tokio::test]
async fn the_wear_stream_is_one_json_line_per_event() {
    let (result, options) = call(
        "/rpc/wear",
        true,
        server_fns::wear("char".to_owned(), payload(), None, None),
    )
    .await;
    let mut lines = result.unwrap().into_inner();
    assert_eq!(
        headers(&options)[header::CACHE_CONTROL],
        "private, no-store"
    );
    let plan = lines.next().await.unwrap().unwrap();
    assert_eq!(&plan[..], b"{\"event\":\"plan\",\"slots\":[]}\n");
    let end = lines.next().await.unwrap().unwrap();
    assert_eq!(&end[..], b"{\"event\":\"end\",\"status\":\"done\"}\n");
    // A failure inside the run ends the stream with the error.
    assert_eq!(lines.next().await.unwrap().unwrap_err(), FnError::Cut);
    assert!(lines.next().await.is_none());
}

#[tokio::test]
async fn a_wear_refused_before_it_starts_is_an_http_error() {
    let (result, options) = call(
        "/rpc/wear",
        true,
        server_fns::wear("busy".to_owned(), payload(), None, None),
    )
    .await;
    assert_eq!(
        result.err().and_then(|e| e.code()),
        Some(ErrorCode::ApplyInProgress)
    );
    assert_eq!(status(&options), Some(409));
}
