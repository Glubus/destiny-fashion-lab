//! Signing in with Bungie and out again.

use super::*;

#[tokio::test]
#[serial]
async fn is_off_until_the_credentials_are_set() {
    let site = site(false).await;

    let me = site.server.get("/api/me").await;
    me.assert_status_ok();
    assert_eq!(
        me.json::<Value>(),
        json!({ "available": false, "signed_in": false })
    );

    let login = site.server.get("/auth/bungie").await;
    assert_eq!(login.status_code(), 503);
    assert!(login.json::<Value>()["error"].is_string());
    for response in [
        site.server.get("/auth/bungie/callback").await,
        site.server.post("/auth/logout").await,
        site.server
            .get(&format!("/api/me/characters/{FEMALE_TITAN}/outfit"))
            .await,
        site.server.get("/api/me/loadouts").await,
    ] {
        assert_eq!(response.status_code(), 503);
    }
    assert!(site.fake.calls("").is_empty());
}

#[tokio::test]
#[serial]
async fn login_sends_the_browser_to_bungie_with_a_state_cookie() {
    let site = site(true).await;

    let login = site.server.get("/auth/bungie").await;
    assert_eq!(login.status_code(), 302);
    let location = login.header("location");
    let location = location.to_str().expect("ascii");
    let state = state_of(location);
    assert!(
        location.contains("/en/OAuth/Authorize?")
            && location.contains("client_id=client-1")
            && location.contains("response_type=code"),
        "{location}"
    );
    assert_eq!(state.len(), 32);

    let cookie = login.cookie("dfl_oauth_state");
    assert_eq!(cookie.value(), state);
    assert_eq!(cookie.http_only(), Some(true));
    assert_eq!(cookie.same_site(), Some(cookie::SameSite::Lax));
    assert_eq!(cookie.secure(), None);
    assert_ne!(
        site.server
            .get("/auth/bungie")
            .await
            .cookie("dfl_oauth_state")
            .value(),
        state,
        "each sign-in draws a new state"
    );
}

#[tokio::test]
#[serial]
async fn callback_refuses_a_state_that_is_not_ours() {
    let site = site(true).await;
    let params = |state: &str| json!({ "code": CODE, "state": state });

    // No sign-in was started.
    let stray = site
        .server
        .get("/auth/bungie/callback")
        .add_query_params(params("abc"))
        .await;
    assert_eq!(stray.status_code(), 400);

    site.server.get("/auth/bungie").await;
    let forged = site
        .server
        .get("/auth/bungie/callback")
        .add_query_params(params("forged"))
        .await;
    assert_eq!(forged.status_code(), 400);

    assert!(
        site.fake.calls("").is_empty(),
        "Bungie was not asked anything"
    );
    assert!(
        sessions::Entity::find()
            .all(&site.ctx.db)
            .await
            .expect("sessions")
            .is_empty()
    );
}

#[tokio::test]
#[serial]
async fn signs_in_and_lists_the_characters() {
    let site = site(true).await;
    let token = sign_in(&site).await;

    // The cookie is the only thing the browser holds; the database keeps
    // its hash, and the Bungie tokens stay on the server.
    let rows = sessions::Entity::find()
        .all(&site.ctx.db)
        .await
        .expect("sessions");
    assert_eq!(rows.len(), 1);
    assert_eq!(token.len(), 64);
    assert_ne!(rows[0].token_hash, token);
    assert_eq!(rows[0].token_hash.len(), 64);
    assert_eq!(rows[0].access_token().as_deref(), Some("access-1"));
    let accounts = accounts::Entity::find()
        .all(&site.ctx.db)
        .await
        .expect("accounts");
    assert_eq!(accounts.len(), 1);
    assert_eq!(accounts[0].bungie_id, MEMBERSHIP);
    assert_eq!(accounts[0].destiny_membership_id.as_deref(), Some("777"));

    let me = site.server.get("/api/me").await;
    me.assert_status_ok();
    assert!(!me.text().contains("access-1"));
    assert_eq!(
        me.json::<Value>(),
        json!({
            "available": true,
            "signed_in": true,
            "display_name": "Saint#0042",
            "characters": [
                {
                    "id": MALE_HUNTER, "class": "hunter", "body": "male", "light": 1990,
                    "emblem_path": "/emblems/hunter.jpg",
                    "emblem_background_path": "/emblems/hunter-wide.jpg",
                    "last_played": "2026-12-11T20:00:00Z",
                },
                {
                    "id": FEMALE_TITAN, "class": "titan", "body": "female", "light": 2010,
                    "emblem_path": "/emblems/titan.jpg",
                    "emblem_background_path": "/emblems/titan-wide.jpg",
                    "last_played": "2026-12-10T20:00:00Z",
                },
            ],
        })
    );
    assert_eq!(site.fake.calls("token"), ["token authorization_code"]);
    assert_eq!(site.fake.calls("memberships"), ["memberships access-1"]);
    assert_eq!(
        site.fake.calls("profile"),
        ["profile access-1 components=200"]
    );

    // Signing in again reuses the account.
    sign_in(&site).await;
    assert_eq!(
        accounts::Entity::find()
            .all(&site.ctx.db)
            .await
            .expect("accounts")
            .len(),
        1
    );
}

#[tokio::test]
#[serial]
async fn signed_out_visitors_see_the_sign_in_offer() {
    let site = site(true).await;

    let me = site.server.get("/api/me").await;
    me.assert_status_ok();
    assert_eq!(
        me.json::<Value>(),
        json!({ "available": true, "signed_in": false })
    );
    let outfit = site
        .server
        .get(&format!("/api/me/characters/{FEMALE_TITAN}/outfit"))
        .await;
    assert_eq!(outfit.status_code(), 401);
    let loadouts = site.server.get("/api/me/loadouts").await;
    assert_eq!(loadouts.status_code(), 401);
}

#[tokio::test]
#[serial]
async fn logout_ends_the_session() {
    let mut site = site(true).await;
    let token = sign_in(&site).await;

    let logout = site.server.post("/auth/logout").await;
    assert_eq!(logout.status_code(), 204);
    assert_eq!(logout.cookie("dfl_session").value(), "");
    assert!(
        sessions::Entity::find()
            .all(&site.ctx.db)
            .await
            .expect("sessions")
            .is_empty()
    );

    // The old cookie is worth nothing any more.
    site.server.clear_cookies();
    let me = site
        .server
        .get("/api/me")
        .add_header(COOKIE, format!("dfl_session={token}"))
        .await;
    assert_eq!(me.json::<Value>()["signed_in"], false);
}

#[tokio::test]
#[serial]
async fn signing_in_goes_back_to_the_page_that_asked() {
    let mut site = site(true).await;

    let login = site
        .server
        .get("/auth/bungie")
        .add_query_params(json!({ "next": "/o/abc123?loadout=1" }))
        .await;
    let state = state_of(login.header("location").to_str().expect("ascii"));
    let callback = site
        .server
        .get("/auth/bungie/callback")
        .add_query_params(json!({ "code": CODE, "state": state }))
        .await;
    assert_eq!(callback.status_code(), 302, "{}", callback.text());
    assert_eq!(callback.header("location"), "/o/abc123?loadout=1");
    let _ = callback.cookie("dfl_session");

    // Another site's address is not a way back.
    site.server.clear_cookies();
    let login = site
        .server
        .get("/auth/bungie")
        .add_query_params(json!({ "next": "//evil.example/x" }))
        .await;
    let state = state_of(login.header("location").to_str().expect("ascii"));
    let callback = site
        .server
        .get("/auth/bungie/callback")
        .add_query_params(json!({ "code": CODE, "state": state }))
        .await;
    assert_eq!(callback.header("location"), "/");
}
