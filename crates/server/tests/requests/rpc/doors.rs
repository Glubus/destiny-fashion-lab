//! Writes, refusals and origins: both doors answer alike.

use super::*;

#[tokio::test]
#[serial]
async fn writes_have_their_effect_where_rest_sees_it() {
    let site = site(true).await;
    seed_catalog(&site.ctx.db).await;
    sign_in(&site).await;

    let created = rpc_save(&site, &outfit_body("Frost")).await;
    assert_eq!(created.status_code(), 200, "{}", created.text());
    let code = created.json::<Value>()["code"]
        .as_str()
        .expect("code")
        .to_owned();
    assert_eq!(code.len(), 8);
    let read = site.server.get(&format!("/api/outfits/{code}")).await;
    assert_eq!(read.json::<Value>()["name"], "Frost");

    let saved = write(&site, "set_saved", &json!({ "code": code, "saved": true })).await;
    assert_eq!(saved.status_code(), 200, "{}", saved.text());
    let codes = site.server.get("/api/me/saved-codes").await;
    assert_eq!(codes.json::<Vec<String>>(), std::slice::from_ref(&code));
    let unsaved = write(&site, "set_saved", &json!({ "code": code, "saved": false })).await;
    assert_eq!(unsaved.status_code(), 200, "{}", unsaved.text());
    assert!(
        site.server
            .get("/api/me/saved-codes")
            .await
            .json::<Vec<String>>()
            .is_empty()
    );

    let deleted = write(&site, "delete_outfit", &json!({ "code": code })).await;
    assert_eq!(deleted.status_code(), 200, "{}", deleted.text());
    assert_eq!(
        site.server
            .get(&format!("/api/outfits/{code}"))
            .await
            .status_code(),
        404
    );

    let out = write(&site, "sign_out", &json!({})).await;
    assert_eq!(out.status_code(), 200, "{}", out.text());
    assert_eq!(out.cookie("dfl_session").value(), "");
    assert_eq!(
        site.server.get("/api/me").await.json::<Value>()["signed_in"],
        false
    );
}

#[tokio::test]
#[serial]
async fn both_doors_refuse_alike() {
    let site = site(true).await;
    seed_catalog(&site.ctx.db).await;
    // An outfit of another account, made before this visitor signs in.
    let other = account(&site.ctx, "4611686019", "Other#2").await;
    let theirs = create_as(&site.server, &other, &outfit_body("Theirs")).await;

    let gone = "nothere1";
    let outfit = outfit_body("Frost");
    let wear_body = wear_payload();
    let wear_args = |id: &str| json!({ "id": id, "payload": wear_body["payload"], "code": null });
    let table =
        |label: &str, rest: &TestResponse, rpc: &TestResponse, expected: (u16, ErrorCode)| {
            assert_eq!(
                refused_by_rest(rest),
                expected,
                "{label}: REST {}",
                rest.text()
            );
            assert_eq!(refused(rpc), expected, "{label}: rpc {}", rpc.text());
        };

    // Signed out.
    let unauthorized = (401, ErrorCode::Unauthorized);
    table(
        "save, signed out",
        &rest_save(&site, &outfit).await,
        &rpc_save(&site, &outfit).await,
        unauthorized,
    );
    table(
        "delete, signed out",
        &site.server.delete(&format!("/api/outfits/{theirs}")).await,
        &write(&site, "delete_outfit", &json!({ "code": theirs })).await,
        unauthorized,
    );
    table(
        "set_saved, signed out",
        &site.server.put(&format!("/api/me/saved/{theirs}")).await,
        &write(
            &site,
            "set_saved",
            &json!({ "code": theirs, "saved": true }),
        )
        .await,
        unauthorized,
    );
    table(
        "wear, signed out",
        &site
            .server
            .post(&wear_url(FEMALE_TITAN))
            .json(&wear_body)
            .await,
        &write(&site, "wear", &wear_args(FEMALE_TITAN)).await,
        unauthorized,
    );
    table(
        "saved_page, signed out",
        &site.server.get("/api/me/saved").await,
        &read(&site, "saved_page", &json!({ "page": 1 })).await,
        unauthorized,
    );
    table(
        "owned catalog, signed out",
        &site.server.get("/api/catalog?kind=armor&owned=true").await,
        &read(
            &site,
            "catalog",
            &json!({ "query": {
                "kind": "armor", "class": "titan", "slot": "helmet",
                "text": "", "page": 1, "owned": true,
            } }),
        )
        .await,
        unauthorized,
    );

    sign_in(&site).await;
    table(
        "delete, not the author",
        &site.server.delete(&format!("/api/outfits/{theirs}")).await,
        &write(&site, "delete_outfit", &json!({ "code": theirs })).await,
        (403, ErrorCode::Forbidden),
    );
    let not_found = (404, ErrorCode::NotFound);
    table(
        "delete, unknown",
        &site.server.delete(&format!("/api/outfits/{gone}")).await,
        &write(&site, "delete_outfit", &json!({ "code": gone })).await,
        not_found,
    );
    table(
        "set_saved, unknown",
        &site.server.put(&format!("/api/me/saved/{gone}")).await,
        &write(&site, "set_saved", &json!({ "code": gone, "saved": true })).await,
        not_found,
    );
    table(
        "wear, unknown character",
        &site.server.post(&wear_url("42")).json(&wear_body).await,
        &write(&site, "wear", &wear_args("42")).await,
        not_found,
    );
    table(
        "wear, another class",
        &site
            .server
            .post(&wear_url(MALE_HUNTER))
            .json(&wear_body)
            .await,
        &write(&site, "wear", &wear_args(MALE_HUNTER)).await,
        (400, ErrorCode::BadRequest),
    );
    table(
        "item, unknown",
        &site.server.get("/api/items/999999").await,
        &read(&site, "item", &json!({ "hash": 999_999 })).await,
        not_found,
    );
    table(
        "outfit, unknown",
        &site.server.get(&format!("/api/outfits/{gone}")).await,
        &read(&site, "outfit", &json!({ "code": gone })).await,
        not_found,
    );
    table(
        "character, unknown",
        &site.server.get("/api/me/characters/42/outfit").await,
        &read(&site, "character_outfit", &json!({ "id": "42" })).await,
        not_found,
    );

    let (rest, rpc) = (
        rest_save(&site, &nameless_body()).await,
        rpc_save(&site, &nameless_body()).await,
    );
    table(
        "save, invalid",
        &rest,
        &rpc,
        (422, ErrorCode::InvalidOutfit),
    );
    // The fields that are wrong are the same too.
    let FnError::Api { body, .. } = rpc.json::<FnError>() else {
        panic!("{}", rpc.text());
    };
    assert!(
        body.errors
            .as_ref()
            .is_some_and(|errors| errors.contains_key("name"))
    );
    assert_eq!(rest.json::<ErrorBody>().errors, body.errors);

    // Bungie withholds the inventory: the owned filter cannot answer.
    site.fake.inventory_scope.store(false, Ordering::SeqCst);
    let owned = json!({ "query": {
        "kind": "armor", "class": "titan", "slot": "helmet",
        "text": "", "page": 1, "owned": true,
    } });
    site.server.get("/api/me/owned?refresh=1").await;
    table(
        "owned catalog, no scope",
        &site.server.get("/api/catalog?kind=armor&owned=true").await,
        &read(&site, "catalog", &owned).await,
        (409, ErrorCode::OwnedUnavailable),
    );
    let refusal = read(&site, "catalog", &owned).await;
    assert!(
        refusal.json::<FnError>().refuses_owned_filter(),
        "{}",
        refusal.text()
    );
}

#[tokio::test]
#[serial]
async fn a_server_that_does_not_sign_in_says_so_on_both_doors() {
    let site = site(false).await;
    let rest = site.server.get("/api/me/loadouts").await;
    let rpc = read(&site, "loadouts_overview", &json!({})).await;
    assert_eq!(refused_by_rest(&rest), (503, ErrorCode::SignInUnavailable));
    assert_eq!(refused(&rpc), (503, ErrorCode::SignInUnavailable));
    // Who is signed in is still answered: nobody, and no sign-in offered.
    let me = read(&site, "me", &json!({})).await;
    assert_eq!(me.json::<Value>()["available"], false);
}

#[tokio::test]
#[serial]
async fn malformed_calls_are_bad_requests() {
    let site = site(true).await;
    sign_in(&site).await;
    let cases = [
        (
            "a read without its arguments",
            read(&site, "gallery", &json!({})).await,
        ),
        (
            "a read with a word it does not know",
            read(
                &site,
                "gallery",
                &json!({ "query": { "sort": "sideways", "page": 1 } }),
            )
            .await,
        ),
        (
            "a write of the wrong shape",
            write(&site, "save_outfit", &json!({ "outfit": 5 })).await,
        ),
        (
            "a write that is not JSON",
            site.server
                .post("/rpc/set_saved")
                .content_type("application/json")
                .text("{")
                .await,
        ),
    ];
    for (label, response) in cases {
        assert_eq!(refused(&response), (400, ErrorCode::BadRequest), "{label}");
    }
}

#[tokio::test]
#[serial]
async fn only_the_methods_of_the_functions_get_through() {
    use leptos::server_fn::axum::server_fn_paths;

    let site = site(true).await;
    seed_catalog(&site.ctx.db).await;
    sign_in(&site).await;
    let mut posts = 0;
    for (path, method) in server_fn_paths() {
        if method != axum::http::Method::POST {
            continue;
        }
        posts += 1;
        // A link or an image cannot trigger a write.
        let response = site.server.get(path).await;
        assert!(
            matches!(response.status_code().as_u16(), 400..=405),
            "{path}: {}",
            response.status_code()
        );
    }
    // The six writes that predate the social side, and its four.
    assert_eq!(posts, 10);
    assert_eq!(
        site.server.get("/api/me").await.json::<Value>()["signed_in"],
        true
    );
}

#[tokio::test]
#[serial]
async fn a_post_from_another_origin_is_refused_on_every_function() {
    use leptos::server_fn::axum::server_fn_paths;

    let site = site(true).await;
    seed_catalog(&site.ctx.db).await;
    sign_in(&site).await;
    let mut posts = 0;
    for (path, method) in server_fn_paths() {
        if method != axum::http::Method::POST {
            continue;
        }
        posts += 1;
        let response = site
            .server
            .post(path)
            .add_header(
                HeaderName::from_static("origin"),
                HeaderValue::from_static("https://example.org"),
            )
            .json(&json!({}))
            .await;
        assert_eq!(
            refused_by_rest(&response),
            (403, ErrorCode::CrossOriginRequest),
            "{path}"
        );
    }
    // The six writes that predate the social side, and its four.
    assert_eq!(posts, 10);
}
