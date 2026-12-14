use axum::{body::Bytes, http::HeaderValue};
use loco_rs::{TestServer, app::AppContext, testing::prelude::*};
use sea_orm::{EntityTrait, PaginatorTrait};
use serde_json::{Value, json};
use serial_test::serial;
use server::{app::App, models::outfits};

use super::saved::{Visitor, cookie, sign_in};
use crate::fixtures::{
    HUNTER_HELMET, HUNTER_HELMET_ORNAMENT, SHADER, SHARED_HELMET_ORNAMENT, TITAN_ARMS,
    TITAN_ARMS_ORNAMENT, TITAN_EXOTIC_HELMET, TITAN_EXOTIC_HELMET_ORNAMENT, TITAN_HELMET, WEAPON,
    seed_catalog,
};
use server::models::outfits::ModelExt as _;

/// Signs `request` in as an account: everything it sends from now on
/// carries the session, as a browser's cookie does.
async fn signed_in(request: &mut TestServer, ctx: &AppContext) -> Visitor {
    let visitor = sign_in(ctx, "4611686018", "Osef#1234").await;
    request.add_header(cookie(), visitor.cookie.clone());
    visitor
}

fn outfit(name: &str, slots: Value) -> Value {
    json!({
        "name": name,
        "payload": { "v": 1, "class": "titan", "body": "female", "slots": slots },
    })
}

fn valid_outfit() -> Value {
    outfit(
        "Frost",
        json!({
            "helmet": {
                "item": TITAN_EXOTIC_HELMET,
                "ornament": TITAN_EXOTIC_HELMET_ORNAMENT,
                "shader": SHADER,
            },
            "arms": { "item": TITAN_ARMS, "ornament": TITAN_ARMS_ORNAMENT },
        }),
    )
}

#[tokio::test]
#[serial]
async fn creates_and_reads_back_an_outfit() {
    request::<App, _, _>(|mut request, ctx| async move {
        signed_in(&mut request, &ctx).await;
        seed_catalog(&ctx.db).await;

        let created = request.post("/api/outfits").json(&valid_outfit()).await;
        assert_eq!(created.status_code(), 201, "{}", created.text());
        let code = created.json::<Value>()["code"]
            .as_str()
            .expect("code")
            .to_owned();
        assert_eq!(code.len(), 8);
        assert!(code.chars().all(|c| c.is_ascii_alphanumeric()), "{code}");

        let read = request.get(&format!("/api/outfits/{code}")).await;
        read.assert_status_ok();
        let read: Value = read.json();
        assert_eq!(read["code"], code.as_str());
        assert_eq!(read["name"], "Frost");
        assert_eq!(read["payload"], valid_outfit()["payload"]);
    })
    .await;
}

#[tokio::test]
#[serial]
async fn keeps_the_weapon_the_pose_and_the_animation() {
    request::<App, _, _>(|mut request, ctx| async move {
        signed_in(&mut request, &ctx).await;
        seed_catalog(&ctx.db).await;

        let mut body = valid_outfit();
        body["payload"]["weapon"] = json!({ "item": WEAPON, "shader": SHADER });
        body["payload"]["pose"] =
            json!({ "b_head": [4.3, -1.2, 0.7], "b_r_forearm": [-90.0, 0.0, 0.0] });
        body["payload"]["animation"] = json!("wave");
        let created = request.post("/api/outfits").json(&body).await;
        assert_eq!(created.status_code(), 201, "{}", created.text());
        let code = created.json::<Value>()["code"]
            .as_str()
            .expect("code")
            .to_owned();

        let read: Value = request.get(&format!("/api/outfits/{code}")).await.json();
        assert_eq!(read["payload"], body["payload"]);
    })
    .await;
}

#[tokio::test]
#[serial]
async fn rejects_wrong_weapons_and_poses() {
    request::<App, _, _>(|mut request, ctx| async move {
        signed_in(&mut request, &ctx).await;
        seed_catalog(&ctx.db).await;

        let weapons = [
            json!({ "item": TITAN_ARMS }),
            json!({ "item": WEAPON, "shader": WEAPON }),
            json!({ "item": 9999 }),
        ];
        let poses = [
            json!({ "head": [0.0, 0.0, 0.0] }),
            json!({ "b_head": [1000.0, 0.0, 0.0] }),
        ];
        let cases = weapons
            .into_iter()
            .map(|weapon| ("weapon", weapon))
            .chain(poses.into_iter().map(|pose| ("pose", pose)));
        for (field, value) in cases {
            let mut body = valid_outfit();
            body["payload"][field] = value;
            let response = request.post("/api/outfits").json(&body).await;
            assert_eq!(response.status_code(), 422, "{body}");
            let errors = &response.json::<Value>()["errors"];
            assert!(errors[field].is_string(), "{errors}");
        }
    })
    .await;
}

#[tokio::test]
#[serial]
async fn rejects_unknown_animations() {
    request::<App, _, _>(|mut request, ctx| async move {
        signed_in(&mut request, &ctx).await;
        seed_catalog(&ctx.db).await;

        // Not one of the editor's, empty, or far too long.
        for animation in ["moonwalk", "", &"wave".repeat(10_000)] {
            let mut body = valid_outfit();
            body["payload"]["animation"] = json!(animation);
            let response = request.post("/api/outfits").json(&body).await;
            assert_eq!(response.status_code(), 422, "{animation:.20}");
            let errors = &response.json::<Value>()["errors"];
            assert!(errors["animation"].is_string(), "{errors}");
        }
    })
    .await;
}

#[tokio::test]
#[serial]
async fn accepts_shared_ornaments() {
    request::<App, _, _>(|mut request, ctx| async move {
        signed_in(&mut request, &ctx).await;
        seed_catalog(&ctx.db).await;

        let body = outfit(
            "Crown",
            json!({ "helmet": { "item": TITAN_HELMET, "ornament": SHARED_HELMET_ORNAMENT } }),
        );
        let response = request.post("/api/outfits").json(&body).await;
        assert_eq!(response.status_code(), 201, "{}", response.text());
    })
    .await;
}

#[tokio::test]
#[serial]
async fn rejects_malformed_payloads() {
    request::<App, _, _>(|mut request, ctx| async move {
        signed_in(&mut request, &ctx).await;
        let syntax = request
            .post("/api/outfits")
            .bytes(Bytes::from_static(b"{oops"))
            .content_type("application/json")
            .await;
        assert_eq!(syntax.status_code(), 400);

        let mut wrong_version = valid_outfit();
        wrong_version["payload"]["v"] = json!(2);
        let mut wrong_class = valid_outfit();
        wrong_class["payload"]["class"] = json!("guardian");
        let mut unknown_field = valid_outfit();
        unknown_field["payload"]["slots"]["helmet"]["glow"] = json!(true);
        for body in [wrong_version, wrong_class, unknown_field] {
            let response = request.post("/api/outfits").json(&body).await;
            assert_eq!(response.status_code(), 400, "{body}");
        }
    })
    .await;
}

#[tokio::test]
#[serial]
async fn rejects_outfits_that_do_not_match_the_catalog() {
    request::<App, _, _>(|mut request, ctx| async move {
        signed_in(&mut request, &ctx).await;
        seed_catalog(&ctx.db).await;

        let mismatched = outfit(
            "  ",
            json!({
                "helmet": { "item": HUNTER_HELMET },
                "arms": { "item": TITAN_ARMS, "ornament": HUNTER_HELMET_ORNAMENT },
                "legs": { "item": 9999 },
            }),
        );
        let response = request.post("/api/outfits").json(&mismatched).await;
        assert_eq!(response.status_code(), 422);
        let errors = &response.json::<Value>()["errors"];
        for field in ["name", "helmet", "arms", "legs"] {
            assert!(errors[field].is_string(), "no error for {field}: {errors}");
        }

        let exotic_ornament_on_legendary = outfit(
            "Frost",
            json!({
                "helmet": { "item": TITAN_HELMET, "ornament": TITAN_EXOTIC_HELMET_ORNAMENT },
                "arms": { "item": TITAN_ARMS, "shader": TITAN_ARMS },
            }),
        );
        let response = request
            .post("/api/outfits")
            .json(&exotic_ornament_on_legendary)
            .await;
        assert_eq!(response.status_code(), 422);
        let errors = &response.json::<Value>()["errors"];
        assert!(
            errors["helmet"]
                .as_str()
                .is_some_and(|e| e.contains("exotic")),
            "{errors}"
        );
        assert!(
            errors["arms"]
                .as_str()
                .is_some_and(|e| e.contains("shader")),
            "{errors}"
        );
    })
    .await;
}

#[tokio::test]
#[serial]
async fn refuses_signed_out_visitors_and_stores_nothing() {
    request::<App, _, _>(|request, ctx| async move {
        seed_catalog(&ctx.db).await;

        // Whatever is posted: no session, no outfit, and a body that is not
        // even JSON is not read first.
        let anonymous = request.post("/api/outfits").json(&valid_outfit()).await;
        assert_eq!(anonymous.status_code(), 401, "{}", anonymous.text());
        let unreadable = request
            .post("/api/outfits")
            .bytes(Bytes::from_static(b"{oops"))
            .content_type("application/json")
            .await;
        assert_eq!(unreadable.status_code(), 401);
        // A cookie nobody holds is no session.
        let stale = request
            .post("/api/outfits")
            .add_header(cookie(), HeaderValue::from_static("dfl_session=gone"))
            .json(&valid_outfit())
            .await;
        assert_eq!(stale.status_code(), 401);

        let stored = outfits::Entity::find().count(&ctx.db).await.expect("count");
        assert_eq!(stored, 0);
    })
    .await;
}

#[tokio::test]
#[serial]
async fn limits_creations_per_account_and_not_per_network() {
    request::<App, _, _>(|request, ctx| async move {
        seed_catalog(&ctx.db).await;
        let busy = sign_in(&ctx, "4611686018", "Busy#1").await;
        let calm = sign_in(&ctx, "4611686019", "Calm#2").await;
        let post = |visitor: &Visitor, body: &Value| {
            request
                .post("/api/outfits")
                .add_header(cookie(), visitor.cookie.clone())
                .json(body)
        };

        // config/test.yaml: burst of 12, one more per hour. Attempts count,
        // saved or refused: refusals are not free to repeat.
        let refused = outfit("  ", json!({}));
        for _ in 0..12 {
            assert_eq!(post(&busy, &refused).await.status_code(), 422);
        }
        let limited = post(&busy, &valid_outfit()).await;
        assert_eq!(limited.status_code(), 429, "{}", limited.text());
        let wait: u64 = limited
            .header("retry-after")
            .to_str()
            .expect("ascii")
            .parse()
            .expect("seconds");
        assert!(wait > 0, "{wait}");
        assert_eq!(limited.json::<Value>()["error"], "rate_limited");

        // Another account is not held up by it, from the same address.
        assert_eq!(post(&calm, &valid_outfit()).await.status_code(), 201);
        let stored = outfits::Entity::find().count(&ctx.db).await.expect("count");
        assert_eq!(stored, 1);
    })
    .await;
}

#[tokio::test]
#[serial]
async fn caps_the_outfits_an_account_keeps() {
    request::<App, _, _>(|request, ctx| async move {
        seed_catalog(&ctx.db).await;
        let keeper = sign_in(&ctx, "4611686018", "Keeper#1").await;
        let other = sign_in(&ctx, "4611686019", "Other#2").await;
        let post = |visitor: &Visitor| {
            request
                .post("/api/outfits")
                .add_header(cookie(), visitor.cookie.clone())
                .json(&valid_outfit())
        };

        // config/test.yaml: 8 outfits an account.
        let mut codes = Vec::new();
        for _ in 0..8 {
            let created = post(&keeper).await;
            assert_eq!(created.status_code(), 201, "{}", created.text());
            codes.push(
                created.json::<Value>()["code"]
                    .as_str()
                    .expect("code")
                    .to_owned(),
            );
        }
        let full = post(&keeper).await;
        assert_eq!(full.status_code(), 422);
        let body = full.json::<Value>();
        assert_eq!(body["error"], "outfit_limit");
        assert!(
            body["description"]
                .as_str()
                .is_some_and(|text| text.contains("delete one")),
            "{body}"
        );
        assert_eq!(
            outfits::Model::count_owned(&ctx.db, keeper.id)
                .await
                .expect("count"),
            8
        );

        // The cap is the account's own, and deleting makes room.
        assert_eq!(post(&other).await.status_code(), 201);
        let deleted = request
            .delete(&format!("/api/outfits/{}", codes[0]))
            .add_header(cookie(), keeper.cookie.clone())
            .await;
        assert_eq!(deleted.status_code(), 204);
        assert_eq!(post(&keeper).await.status_code(), 201);
    })
    .await;
}

#[tokio::test]
#[serial]
async fn stores_names_without_control_or_bidi_characters() {
    request::<App, _, _>(|mut request, ctx| async move {
        signed_in(&mut request, &ctx).await;

        let created = request
            .post("/api/outfits")
            .json(&outfit("  Fro\u{202E}st\u{0}\n\u{2066}  ", json!({})))
            .await;
        assert_eq!(created.status_code(), 201, "{}", created.text());
        let code = created.json::<Value>()["code"]
            .as_str()
            .expect("code")
            .to_owned();
        let read: Value = request.get(&format!("/api/outfits/{code}")).await.json();
        assert_eq!(read["name"], "Frost");

        // Nothing but such characters is no name.
        let hidden = request
            .post("/api/outfits")
            .json(&outfit("\u{202E}\u{200B}\t", json!({})))
            .await;
        assert_eq!(hidden.status_code(), 422);
        assert!(hidden.json::<Value>()["errors"]["name"].is_string());
    })
    .await;
}

#[tokio::test]
#[serial]
async fn a_huge_gallery_page_is_an_empty_one() {
    request::<App, _, _>(|mut request, ctx| async move {
        signed_in(&mut request, &ctx).await;
        let created = request
            .post("/api/outfits")
            .json(&json!({
                "name": "Frost", "listed": true,
                "payload": { "v": 1, "class": "titan", "body": "male", "slots": {} },
            }))
            .await;
        assert_eq!(created.status_code(), 201);

        for page in ["18446744073709551615", "9999999999999"] {
            let listed = request.get(&format!("/api/outfits?page={page}")).await;
            assert_eq!(listed.status_code(), 200, "{page}: {}", listed.text());
            assert_eq!(listed.json::<Value>()["items"], json!([]), "{page}");
            let html = request.get(&format!("/gallery?page={page}")).await;
            html.assert_status_ok();
        }
        // The first page still has it.
        let first: Value = request.get("/api/outfits?page=0").await.json();
        assert_eq!(first["items"][0]["name"], "Frost");
    })
    .await;
}

#[tokio::test]
#[serial]
async fn unknown_code_is_not_found() {
    request::<App, _, _>(|mut request, ctx| async move {
        signed_in(&mut request, &ctx).await;
        let response = request.get("/api/outfits/AAAAAAAA").await;
        assert_eq!(response.status_code(), 404);
    })
    .await;
}
