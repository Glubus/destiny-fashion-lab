//! Access tokens: renewal, refusal, throttling and privacy.

use super::*;

#[tokio::test]
#[serial]
async fn renews_an_expired_access_token() {
    let site = site(true).await;
    site.fake.access_ttl.store(0, Ordering::SeqCst);
    sign_in(&site).await;

    for _ in 0..2 {
        let me = site.server.get("/api/me").await;
        assert_eq!(me.json::<Value>()["signed_in"], true);
    }
    // Renewed once; the second call reuses the new token.
    assert_eq!(
        site.fake.calls("token"),
        ["token authorization_code", "token refresh_token"]
    );
    assert_eq!(
        site.fake.calls("profile"),
        [
            "profile access-2 components=200",
            "profile access-2 components=200"
        ]
    );
    let rows = sessions::Entity::find()
        .all(&site.ctx.db)
        .await
        .expect("sessions");
    assert_eq!(rows[0].access_token().as_deref(), Some("access-2"));
    assert_eq!(rows[0].refresh_token().as_deref(), Some("refresh-2"));
}

#[tokio::test]
#[serial]
async fn a_refused_refresh_ends_the_session() {
    let site = site(true).await;
    site.fake.access_ttl.store(0, Ordering::SeqCst);
    site.fake.refresh_works.store(false, Ordering::SeqCst);
    sign_in(&site).await;

    let me = site.server.get("/api/me").await;
    me.assert_status_ok();
    assert_eq!(
        me.json::<Value>(),
        json!({ "available": true, "signed_in": false })
    );
    assert!(
        me.header("set-cookie")
            .to_str()
            .expect("ascii")
            .contains("Max-Age=0"),
        "the stale cookie is cleared"
    );
    assert!(
        sessions::Entity::find()
            .all(&site.ctx.db)
            .await
            .expect("sessions")
            .is_empty()
    );
    assert!(site.fake.calls("profile").is_empty());
}

#[tokio::test]
#[serial]
async fn a_throttled_or_failing_refresh_keeps_the_session() {
    let site = site(true).await;
    site.fake.access_ttl.store(0, Ordering::SeqCst);
    sign_in(&site).await;

    // Bungie asking to wait or failing is an error of this request, not a
    // revoked refresh token.
    for status in [429, 408, 500, 503] {
        site.fake.refresh_status.store(status, Ordering::SeqCst);
        let me = site.server.get("/api/me").await;
        assert_eq!(me.status_code(), 502, "{status}: {}", me.text());
        assert_eq!(
            sessions::Entity::find()
                .all(&site.ctx.db)
                .await
                .expect("sessions")
                .len(),
            1,
            "{status} ended the session"
        );
    }

    // Bungie back: the same cookie still works.
    site.fake.refresh_status.store(0, Ordering::SeqCst);
    let me = site.server.get("/api/me").await;
    me.assert_status_ok();
    assert_eq!(me.json::<Value>()["signed_in"], true);
    let rows = sessions::Entity::find()
        .all(&site.ctx.db)
        .await
        .expect("sessions");
    assert_eq!(rows[0].refresh_token().as_deref(), Some("refresh-2"));
}

#[tokio::test]
#[serial]
async fn refuses_tokens_without_a_membership_id() {
    let site = site(true).await;
    site.fake
        .membership
        .lock()
        .expect("membership lock")
        .clear();
    let login = site.server.get("/auth/bungie").await;
    let state = state_of(login.header("location").to_str().expect("ascii"));
    let callback = site
        .server
        .get("/auth/bungie/callback")
        .add_query_params(json!({ "code": CODE, "state": state }))
        .await;
    assert_eq!(callback.status_code(), 502, "{}", callback.text());
    assert!(
        accounts::Entity::find()
            .all(&site.ctx.db)
            .await
            .expect("accounts")
            .is_empty()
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
async fn answers_are_private_and_never_stored() {
    let site = site(true).await;
    seed_catalog(&site.ctx.db).await;
    let private = "private, no-store";
    let cache_control = |response: &axum_test::TestResponse| {
        response
            .header(CACHE_CONTROL)
            .to_str()
            .expect("ascii")
            .to_owned()
    };
    // Signed out too: the answer says who is asking.
    let signed_out = site.server.get("/api/me").await;
    assert_eq!(cache_control(&signed_out), private);

    sign_in(&site).await;
    for url in [
        "/api/me".to_owned(),
        "/api/me/loadouts".to_owned(),
        "/api/me/owned".to_owned(),
        "/api/me/owned?refresh=1".to_owned(),
        format!("/api/me/characters/{FEMALE_TITAN}/outfit"),
    ] {
        let response = site.server.get(&url).await;
        assert_eq!(response.status_code(), 200, "{url}: {}", response.text());
        assert_eq!(cache_control(&response), private, "{url}");
    }
}

#[tokio::test]
#[serial]
async fn limits_the_requests_of_an_account_that_call_bungie() {
    let mut site = site(true).await;
    seed_catalog(&site.ctx.db).await;
    // Three requests and no refill within the test.
    site.ctx
        .shared_store
        .insert(Arc::new(Limiter::new(3, Duration::from_secs(3600))));
    sign_in(&site).await;

    site.server.get("/api/me").await.assert_status_ok();
    site.server.get("/api/me/loadouts").await.assert_status_ok();
    site.server
        .get(&format!("/api/me/characters/{FEMALE_TITAN}/outfit"))
        .await
        .assert_status_ok();
    let reads = site.fake.calls("profile").len();

    for url in [
        "/api/me".to_owned(),
        "/api/me/loadouts".to_owned(),
        "/api/me/owned".to_owned(),
        "/api/me/owned?refresh=1".to_owned(),
        format!("/api/me/characters/{FEMALE_TITAN}/outfit"),
    ] {
        let response = site.server.get(&url).await;
        assert_eq!(response.status_code(), 429, "{url}");
        assert_eq!(response.json::<Value>()["error"], "rate_limited", "{url}");
    }
    let apply = site
        .server
        .post(&wear_url(FEMALE_TITAN))
        .json(&wear_payload())
        .await;
    assert_eq!(apply.status_code(), 429, "{}", apply.text());
    // Refused before Bungie was asked anything.
    assert_eq!(site.fake.calls("profile").len(), reads);
    assert!(site.fake.calls("insert").is_empty());

    // A visitor with no session is not an account to count: still a 401.
    site.server.clear_cookies();
    assert_eq!(site.server.get("/api/me/loadouts").await.status_code(), 401);
}
