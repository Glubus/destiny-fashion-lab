//! The server functions at `/rpc/<name>` against the REST routes they twin:
//! the same data, the same refusals, one shared budget of creations.

use std::{io::Read as _, net::SocketAddr, sync::atomic::Ordering, time::Duration};

use axum::http::{HeaderName, HeaderValue};
use axum_test::TestResponse;
use base64::{Engine, engine::general_purpose::STANDARD};
use dfl_types::{
    catalog::{CatalogPage, ItemResponse},
    error::{ErrorBody, ErrorCode},
    gallery::GalleryPage,
    my_outfits::MyOutfitsPage,
    outfit::SharedOutfit,
};
use futures_util::StreamExt as _;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use serial_test::serial;
use server_fns::FnError;
use wardrobe::outfits::IMAGE_MAX_BYTES;

use super::{
    bungie::{
        FEMALE_TITAN, MALE_HUNTER, Site, first_change_sent, owning_site, sign_in, site, wear_lines,
        wear_payload, wear_url,
    },
    saved::{create_as, legacy_outfit, sign_in as account},
};
use crate::fixtures::{
    SHADER, SHARED_HELMET_ORNAMENT, TITAN_ARMS, TITAN_ARMS_ORNAMENT, TITAN_EXOTIC_HELMET,
    TITAN_EXOTIC_HELMET_ORNAMENT, TITAN_HELMET, animating, seed_catalog, seed_default_outfit, webp,
};

mod budgets;
mod doors;
mod reads;
mod runs;

/// `GET /rpc/<name>` with `args` in the query as the browser writes them.
async fn read(site: &Site, name: &str, args: &Value) -> TestResponse {
    let query = serde_qs::to_string(args).expect("arguments encode");
    site.server.get(&format!("/rpc/{name}?{query}")).await
}

/// `POST /rpc/<name>` with `args` as the JSON body.
async fn write(site: &Site, name: &str, args: &Value) -> TestResponse {
    site.server.post(&format!("/rpc/{name}")).json(args).await
}

/// The status and code of a refusal by a function, which carries both in
/// its body as well as in its HTTP status.
fn refused(response: &TestResponse) -> (u16, ErrorCode) {
    let status = response.status_code().as_u16();
    match response.json::<FnError>() {
        FnError::Api {
            status: told, body, ..
        } => {
            assert_eq!(told, status, "{}", response.text());
            (status, body.error)
        }
        other => panic!("{status}: {other:?}"),
    }
}

/// The status and code of a REST refusal.
fn refused_by_rest(response: &TestResponse) -> (u16, ErrorCode) {
    (
        response.status_code().as_u16(),
        response.json::<ErrorBody>().error,
    )
}

pub(super) fn outfit_body(name: &str) -> Value {
    json!({
        "name": name,
        "listed": true,
        "payload": {
            "v": 1, "class": "titan", "body": "female",
            "slots": {
                "helmet": {
                    "item": TITAN_EXOTIC_HELMET,
                    "ornament": TITAN_EXOTIC_HELMET_ORNAMENT,
                    "shader": SHADER,
                },
                "arms": { "item": TITAN_ARMS, "ornament": TITAN_ARMS_ORNAMENT },
            },
        },
    })
}

/// A save the catalog refuses: no name.
pub(super) fn nameless_body() -> Value {
    let mut body = outfit_body("  ");
    body["payload"]["slots"] = json!({});
    body
}

async fn rest_save(site: &Site, body: &Value) -> TestResponse {
    site.server.post("/api/outfits").json(body).await
}

async fn rpc_save(site: &Site, body: &Value) -> TestResponse {
    write(site, "save_outfit", &json!({ "outfit": body })).await
}

/// Both doors answer a read with the same JSON, once read as `T`.
async fn same_answer<T>(site: &Site, name: &str, args: &Value, rest: &str) -> T
where
    T: DeserializeOwned + PartialEq + std::fmt::Debug,
{
    let by_rest = site.server.get(rest).await;
    assert_eq!(by_rest.status_code(), 200, "{rest}: {}", by_rest.text());
    let by_rpc = read(site, name, args).await;
    assert_eq!(by_rpc.status_code(), 200, "{name}: {}", by_rpc.text());
    let (by_rest, by_rpc) = (by_rest.json::<T>(), by_rpc.json::<T>());
    assert_eq!(by_rpc, by_rest, "{name}");
    by_rpc
}

/// Serves the app of `site` on a real port; where it is.
async fn serve(site: &Site) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let base = format!("http://{}", listener.local_addr().expect("address"));
    let app = site
        .router
        .clone()
        .into_make_service_with_connect_info::<SocketAddr>();
    tokio::spawn(async move { axum::serve(listener, app).await });
    base
}

/// The complete lines of `received`, which is a gzip stream when `gzip`, as
/// far as it has come: a cut stream gives what it holds so far.
fn lines_so_far(received: &[u8], gzip: bool) -> Vec<Value> {
    let mut text = Vec::new();
    if gzip {
        let _ = flate2::read::GzDecoder::new(received).read_to_end(&mut text);
    } else {
        text.extend_from_slice(received);
    }
    let complete = text
        .iter()
        .rposition(|byte| *byte == b'\n')
        .map_or(0, |end| end + 1);
    text[..complete]
        .split(|byte| *byte == b'\n')
        .filter(|line| !line.is_empty())
        .map(|line| serde_json::from_slice(line).expect("a JSON line"))
        .collect()
}

/// A run held at Bungie: the plan must reach the browser while the run is
/// still going, as the browser asks for it (`gzip`) or not.
async fn the_plan_arrives_before_the_run_ends(accept_encoding: Option<&str>) {
    let site = site(true).await;
    seed_catalog(&site.ctx.db).await;
    let session = sign_in(&site).await;
    let base = serve(&site).await;
    let payload = wear_payload()["payload"].clone();

    site.fake.hold_inserts.store(true, Ordering::SeqCst);
    // Undecoded: the test reads what the server sends.
    let mut request = reqwest::Client::builder()
        .no_gzip()
        .build()
        .expect("client")
        .post(format!("{base}/rpc/wear"))
        .header("cookie", format!("dfl_session={session}"))
        .json(&json!({ "id": FEMALE_TITAN, "payload": payload, "code": null }));
    if let Some(encoding) = accept_encoding {
        request = request.header("accept-encoding", encoding);
    }
    let response = request.send().await.expect("the server answers");
    assert_eq!(response.status(), 200);
    let gzip = response
        .headers()
        .get("content-encoding")
        .is_some_and(|encoding| encoding == "gzip");
    assert_eq!(gzip, accept_encoding.is_some(), "{:?}", response.headers());
    let mut chunks = response.bytes_stream();
    let mut received = Vec::new();

    let plan = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let chunk = chunks
                .next()
                .await
                .expect("the answer is not over")
                .expect("a chunk");
            received.extend_from_slice(&chunk);
            if let Some(first) = lines_so_far(&received, gzip).into_iter().next() {
                return first;
            }
        }
    })
    .await
    .expect("the plan came while the run was held at Bungie");
    assert_eq!(plan["event"], "plan");
    // Held: Bungie has the first change, the run is not over.
    first_change_sent(&site).await;
    assert!(
        lines_so_far(&received, gzip)
            .iter()
            .all(|line| line["event"] != "end")
    );

    site.fake.hold_inserts.store(false, Ordering::SeqCst);
    while let Some(chunk) = chunks.next().await {
        received.extend_from_slice(&chunk.expect("a chunk"));
    }
    let lines = lines_so_far(&received, gzip);
    assert_eq!(lines.first().expect("a plan"), &plan);
    let end = lines.last().expect("an end");
    assert_eq!(
        (end["event"].as_str(), end["status"].as_str()),
        (Some("end"), Some("done"))
    );
}
