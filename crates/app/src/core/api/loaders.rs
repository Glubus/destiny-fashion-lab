#[cfg(feature = "hydrate")]
use super::client;
use super::context::{GalleryFuture, LookFuture, OutfitFuture};
#[cfg(feature = "ssr")]
use super::context::{GallerySource, LookSource, OutfitSource, PublicUrl};
use super::gallery::GalleryQuery;
use std::{future::Future, pin::Pin};

/// The loader of `/o/{code}`: the server's [`OutfitSource`] during server
/// rendering, the API in the browser.
pub fn outfit_loader() -> impl Fn(String) -> OutfitFuture + Clone + Send + Sync + 'static {
    #[cfg(feature = "ssr")]
    {
        let source = leptos::prelude::use_context::<OutfitSource>();
        move |code: String| -> OutfitFuture {
            match &source {
                Some(source) => (source.0)(code),
                None => Box::pin(async { None }),
            }
        }
    }
    #[cfg(not(feature = "ssr"))]
    {
        move |code: String| -> OutfitFuture {
            #[cfg(feature = "hydrate")]
            {
                Box::pin(send_wrapper::SendWrapper::new(async move {
                    client::outfit(&code).await
                }))
            }
            #[cfg(not(feature = "hydrate"))]
            {
                let _ = code;
                Box::pin(async { None })
            }
        }
    }
}

/// The loader of `/look/{link}`: the server's [`LookSource`] during server
/// rendering. In the browser the link is only decoded: nothing is stored
/// there and the page is the visitor's own, so the catalog check the server
/// made when it rendered the page is not repeated.
pub fn look_loader() -> impl Fn(String) -> LookFuture + Clone + Send + Sync + 'static {
    #[cfg(feature = "ssr")]
    {
        let source = leptos::prelude::use_context::<LookSource>();
        move |link: String| -> LookFuture {
            match &source {
                Some(source) => (source.0)(link),
                None => Box::pin(async { None }),
            }
        }
    }
    #[cfg(not(feature = "ssr"))]
    {
        move |link: String| -> LookFuture {
            Box::pin(async move { crate::core::link::decode(&link) })
        }
    }
}

/// The loader of the site's origin: the server's [`PublicUrl`] during
/// server rendering, the address bar's origin in the browser. Takes `()`
/// to fit `Resource::new`.
pub fn origin_loader() -> impl Fn(()) -> OriginFuture + Clone + Send + Sync + 'static {
    #[cfg(feature = "ssr")]
    let origin = leptos::prelude::use_context::<PublicUrl>()
        .map(|url| url.0)
        .unwrap_or_default();
    #[cfg(not(feature = "ssr"))]
    let origin = {
        #[cfg(feature = "hydrate")]
        {
            client::origin()
        }
        #[cfg(not(feature = "hydrate"))]
        {
            String::new()
        }
    };
    move |()| -> OriginFuture {
        let origin = origin.clone();
        Box::pin(async move { origin })
    }
}

/// Boxed future of [`origin_loader`].
pub type OriginFuture = Pin<Box<dyn Future<Output = String> + Send>>;

/// The loader of gallery pages: the server's [`GallerySource`] during
/// server rendering, the API in the browser.
pub fn gallery_loader() -> impl Fn(GalleryQuery) -> GalleryFuture + Clone + Send + Sync + 'static {
    #[cfg(feature = "ssr")]
    {
        let source = leptos::prelude::use_context::<GallerySource>();
        move |query: GalleryQuery| -> GalleryFuture {
            match &source {
                Some(source) => (source.0)(query),
                None => Box::pin(async { None }),
            }
        }
    }
    #[cfg(not(feature = "ssr"))]
    {
        move |query: GalleryQuery| -> GalleryFuture {
            #[cfg(feature = "hydrate")]
            {
                Box::pin(send_wrapper::SendWrapper::new(async move {
                    client::gallery(&query).await
                }))
            }
            #[cfg(not(feature = "hydrate"))]
            {
                let _ = query;
                Box::pin(async { None })
            }
        }
    }
}
