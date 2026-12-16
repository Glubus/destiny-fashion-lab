//! The API reference: the OpenAPI document of the public API, and the
//! [Scalar](https://scalar.com) page that renders it. Account routes
//! (`/auth/*`, `/api/me*`) belong to the site and use a session cookie, so
//! they are not in it.

use axum::response::Html;
use loco_rs::prelude::*;
use utoipa::{
    OpenApi,
    openapi::{
        OpenApi as Document, RefOr, Server,
        schema::{ObjectBuilder, Schema, Type},
    },
};

use crate::{
    controllers::{catalog, outfits, public},
    settings::Settings,
};

#[derive(OpenApi)]
#[openapi(
    info(
        title = "Destiny Fashion Lab API",
        version = "1",
        description = "The catalog, outfits and gallery of Destiny Fashion Lab as JSON.\n\n\
            Reading needs no key. Every `GET` route allows any origin \
            (`Access-Control-Allow-Origin: *`), so a web page can call it from the browser. \
            Saving or deleting an outfit does not allow other origins, and saving is rate limited per client IP.\n\n\
            Items are identified by their Bungie hash; `icon` paths are relative to \
            `https://www.bungie.net`."
    ),
    paths(
        catalog::list,
        catalog::show,
        catalog::manifest,
        outfits::list,
        outfits::create,
        outfits::show,
        outfits::image,
        outfits::dim,
        outfits::remove,
    ),
    tags(
        (name = "Catalog", description = "Armor, ornaments, shaders and weapons."),
        (name = "Outfits", description = "Saved outfits and the gallery."),
    )
)]
struct ApiDoc;

/// The document as the code describes it, with the animations listed from
/// the editor's own table so that the two cannot drift apart.
fn api_document() -> Document {
    let mut document = ApiDoc::openapi();
    let ids = dfl_types::motion::Animation::ALL.map(dfl_types::motion::Animation::id);
    let payload = document
        .components
        .as_mut()
        .and_then(|components| components.schemas.get_mut("Payload"));
    if let Some(RefOr::T(Schema::Object(payload))) = payload {
        payload.properties.insert(
            "animation".to_owned(),
            ObjectBuilder::new()
                .schema_type(Type::String)
                .description(Some(
                    "An animation the guardian plays instead of `pose`, by id.",
                ))
                .enum_values(Some(ids))
                .into(),
        );
    }
    document
}

/// The document, served from the site's own address.
fn document(ctx: &AppContext) -> Result<Document> {
    let settings: Settings = ctx.config.settings()?;
    let mut document = api_document();
    document.servers = Some(vec![Server::new(
        settings.site.public_url.trim_end_matches('/'),
    )]);
    Ok(document)
}

#[debug_handler]
async fn spec(State(ctx): State<AppContext>) -> Result<Response> {
    format::json(document(&ctx)?)
}

/// The page: Scalar's standalone bundle (pinned, from jsDelivr) reading
/// `/api/openapi.json`, under a small bar linking back to the site.
const REFERENCE: &str = include_str!("docs/reference.html");

#[debug_handler]
async fn reference() -> Html<&'static str> {
    Html(REFERENCE)
}

pub fn routes() -> Routes {
    Routes::new()
        .add("/api", get(reference))
        .add("/api/openapi.json", get(spec).layer(public::cors()))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::api_document;

    #[test]
    fn the_payload_lists_the_editors_animations() {
        let document = serde_json::to_value(api_document()).expect("document serializes");
        let animation = &document["components"]["schemas"]["Payload"]["properties"]["animation"];
        let ids: Vec<_> = dfl_types::motion::Animation::ALL
            .iter()
            .map(|animation| animation.id())
            .collect();
        assert_eq!(animation["enum"], json!(ids), "{animation}");
    }
}
