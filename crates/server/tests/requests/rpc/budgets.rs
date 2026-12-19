//! Shared budgets and limits across both doors, and view counting.

use super::*;

#[tokio::test]
#[serial]
async fn one_budget_of_saves_serves_both_doors() {
    let site = site(true).await;
    seed_catalog(&site.ctx.db).await;
    sign_in(&site).await;

    // config/test.yaml: a burst of 12. Attempts count, saved or refused.
    for _ in 0..6 {
        assert_eq!(rest_save(&site, &nameless_body()).await.status_code(), 422);
        assert_eq!(rpc_save(&site, &nameless_body()).await.status_code(), 422);
    }
    let by_rest = rest_save(&site, &outfit_body("Frost")).await;
    let by_rpc = rpc_save(&site, &outfit_body("Frost")).await;
    assert_eq!(refused_by_rest(&by_rest), (429, ErrorCode::RateLimited));
    assert_eq!(refused(&by_rpc), (429, ErrorCode::RateLimited));
    for response in [&by_rest, &by_rpc] {
        let wait: u64 = response
            .header("retry-after")
            .to_str()
            .expect("ascii")
            .parse()
            .expect("seconds");
        assert!(wait > 0, "{wait}");
    }
    let FnError::Api { retry_after, .. } = by_rpc.json::<FnError>() else {
        panic!("{}", by_rpc.text());
    };
    assert!(retry_after.is_some_and(|wait| wait > 0));
}

#[tokio::test]
#[serial]
async fn both_doors_stop_at_the_outfits_an_account_may_keep() {
    let site = site(true).await;
    seed_catalog(&site.ctx.db).await;
    sign_in(&site).await;

    // config/test.yaml: at most 8 stored, under the burst of 12.
    for index in 0..8 {
        let body = outfit_body(&format!("Frost {index}"));
        assert_eq!(rpc_save(&site, &body).await.status_code(), 200);
    }
    let rest = rest_save(&site, &outfit_body("One more")).await;
    let rpc = rpc_save(&site, &outfit_body("One more")).await;
    assert_eq!(refused_by_rest(&rest), (422, ErrorCode::OutfitLimit));
    assert_eq!(refused(&rpc), (422, ErrorCode::OutfitLimit));
}

#[tokio::test]
#[serial]
async fn the_largest_preview_goes_through_both_doors() {
    let site = site(true).await;
    seed_catalog(&site.ctx.db).await;
    sign_in(&site).await;

    // As long as a preview may be: 1200 x 630, padded to the byte.
    let image = webp(1200, 630, 0);
    let image = webp(1200, 630, IMAGE_MAX_BYTES - image.len() - 8);
    assert_eq!(image.len(), IMAGE_MAX_BYTES);
    let mut body = outfit_body("Framed");
    body["image"] = json!(STANDARD.encode(&image));
    let by_rest = rest_save(&site, &body).await;
    let by_rpc = rpc_save(&site, &body).await;
    assert_eq!(by_rest.status_code(), 201, "{}", by_rest.text());
    assert_eq!(by_rpc.status_code(), 200, "{}", by_rpc.text());
    for response in [by_rest, by_rpc] {
        let code = response.json::<Value>()["code"]
            .as_str()
            .expect("code")
            .to_owned();
        let stored = site.server.get(&format!("/api/outfits/{code}/image")).await;
        assert_eq!(stored.status_code(), 200);
        assert_eq!(stored.as_bytes().len(), IMAGE_MAX_BYTES);
    }
}

#[tokio::test]
#[serial]
async fn the_page_of_an_outfit_counts_a_view_and_the_function_does_not() {
    let site = site(true).await;
    seed_catalog(&site.ctx.db).await;
    sign_in(&site).await;
    let created = rpc_save(&site, &outfit_body("Seen")).await;
    let code = created.json::<Value>()["code"]
        .as_str()
        .expect("code")
        .to_owned();
    let views = || async {
        site.server
            .get(&format!("/api/outfits/{code}"))
            .await
            .json::<Value>()["views"]
            .as_i64()
            .expect("views")
    };

    for _ in 0..3 {
        let read = read(&site, "outfit", &json!({ "code": code })).await;
        assert_eq!(read.status_code(), 200, "{}", read.text());
    }
    assert_eq!(views().await, 0);
    let page = site.server.get(&format!("/o/{code}")).await;
    assert_eq!(page.status_code(), 200);
    assert_eq!(views().await, 1);
}
