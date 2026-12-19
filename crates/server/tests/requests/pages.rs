use std::collections::BTreeMap;

use dfl_types::outfit::{Body, Class, DEFAULT_WEAPON, Payload, Piece, Slot};
use loco_rs::testing::prelude::*;
use sea_orm::{EntityTrait, PaginatorTrait};
use serde_json::{Value, json};
use serial_test::serial;
use server::app::App;
use state::link;
use wardrobe::{outfits, saved_outfits};

use super::saved::{cookie, create_as, sign_in};
use crate::fixtures::{
    DEFAULT_WEAPON_NAME, HUNTER_HELMET, SHADER, TITAN_HELMET, default_piece_name, seed_catalog,
    seed_default_outfit,
};

fn titan_with_helmet(item: u32) -> Payload {
    Payload {
        v: 1,
        class: Class::Titan,
        body: Body::Male,
        slots: BTreeMap::from([(
            Slot::Helmet,
            Piece {
                game: dfl_types::game::Game::Destiny2,
                item,
                ornament: None,
                shader: Some(SHADER),
            },
        )]),
        weapon: None,
        pose: None,
        animation: None,
    }
}

#[tokio::test]
#[serial]
async fn renders_the_landing_page() {
    request::<App, _, _>(|request, _ctx| async move {
        let page = request.get("/").await;
        page.assert_status_ok();
        let html = page.text();
        assert!(html.contains("Dress your guardian"), "{html}");
        assert!(html.contains(r#"href="/editor""#), "{html}");
    })
    .await;
}

#[tokio::test]
#[serial]
async fn renders_the_editor() {
    request::<App, _, _>(|request, _ctx| async move {
        let page = request.get("/editor").await;
        page.assert_status_ok();
        let html = page.text();
        assert!(html.contains("<canvas"), "{html}");
        assert!(html.contains("/pkg/destiny-fashion-lab.js"), "{html}");
        assert!(html.contains("Class Item"), "{html}");
    })
    .await;
}

/// The editor opens on the class's default pieces. Their names and icons
/// are in the first HTML, from the catalog alone: a visitor whose browser
/// cannot run the 3D stage, which used to be what named them, still reads
/// what the guardian wears.
#[tokio::test]
#[serial]
async fn the_editors_first_html_names_what_the_guardian_wears() {
    request::<App, _, _>(|request, ctx| async move {
        seed_default_outfit(&ctx.db).await;

        for (address, class) in [
            ("/editor", Class::Titan),
            ("/editor?class=hunter", Class::Hunter),
        ] {
            let page = request.get(address).await;
            page.assert_status_ok();
            let html = page.text();
            for slot in Slot::ALL {
                let name = default_piece_name(class, slot);
                assert!(html.contains(&name), "{address}: {name}\n{html}");
                let hash = class.default_armor(slot);
                assert!(
                    html.contains(&format!("/icons/{hash}.jpg")),
                    "{address}: icon of {hash}\n{html}"
                );
                assert!(!html.contains(&format!("#{hash}")), "{address}: {hash}");
            }
            assert!(html.contains(DEFAULT_WEAPON_NAME), "{address}\n{html}");
            assert!(!html.contains(&format!("#{DEFAULT_WEAPON}")), "{address}");
        }
    })
    .await;
}

#[tokio::test]
#[serial]
async fn renders_a_shared_outfit_with_its_preview_tags() {
    request::<App, _, _>(|request, ctx| async move {
        seed_catalog(&ctx.db).await;
        let body = json!({
            "name": "Sentinelle",
            "payload": {
                "v": 1, "class": "titan", "body": "male",
                "slots": { "helmet": { "item": TITAN_HELMET, "shader": SHADER } },
            },
        });
        let author = sign_in(&ctx, "4611686018", "Osef#1234").await;
        let code = create_as(&request, &author, &body).await;

        let page = request.get(&format!("/o/{code}")).await;
        page.assert_status_ok();
        let html = page.text();
        assert!(
            html.contains(
                r#"<meta property="og:title" content="Sentinelle — Destiny Fashion Lab""#
            ),
            "{html}"
        );
        assert!(html.contains("Male Titan · 1 piece"), "{html}");
        assert!(html.contains(&format!("#{TITAN_HELMET}")), "{html}");
    })
    .await;
}

#[tokio::test]
#[serial]
async fn renders_an_outfit_from_its_link_and_stores_nothing() {
    request::<App, _, _>(|request, ctx| async move {
        seed_catalog(&ctx.db).await;
        let encoded = link::encode(&titan_with_helmet(TITAN_HELMET));

        for _ in 0..3 {
            let page = request.get(&format!("/look/{encoded}")).await;
            page.assert_status_ok();
            let html = page.text();
            for expected in [
                r#"<meta property="og:title" content="Male Titan outfit — Destiny Fashion Lab""#
                    .to_owned(),
                r#"<meta property="og:description" content="Male Titan · 1 piece""#.to_owned(),
                format!(r#"<meta property="og:url" content="https://dfl.test/look/{encoded}""#),
                r#"<meta name="twitter:card" content="summary""#.to_owned(),
                format!("/rpc/item?hash={TITAN_HELMET}"),
                format!("#{TITAN_HELMET}"),
            ] {
                assert!(html.contains(&expected), "{expected}\n{html}");
            }
            assert!(!html.contains("og:image"), "{html}");
            assert!(!html.contains("Nothing here"), "{html}");
        }

        // Nothing was written: no outfit, no favorite, no view to count.
        let stored = outfits::Entity::find().count(&ctx.db).await.expect("count");
        assert_eq!(stored, 0);
        let saved = saved_outfits::Entity::find()
            .count(&ctx.db)
            .await
            .expect("count");
        assert_eq!(saved, 0);
        let gallery: Value = request.get("/api/outfits").await.json();
        assert_eq!(gallery["total_items"], 0);
    })
    .await;
}

#[tokio::test]
#[serial]
async fn a_signed_in_visitor_reads_a_look_link_too_and_it_stays_unstored() {
    request::<App, _, _>(|request, ctx| async move {
        seed_catalog(&ctx.db).await;
        let visitor = sign_in(&ctx, "4611686018", "Osef#1234").await;
        let encoded = link::encode(&titan_with_helmet(TITAN_HELMET));

        let page = request
            .get(&format!("/look/{encoded}"))
            .add_header(cookie(), visitor.cookie.clone())
            .await;
        page.assert_status_ok();
        assert!(page.text().contains("Male Titan · 1 piece"));
        let stored = outfits::Entity::find().count(&ctx.db).await.expect("count");
        assert_eq!(stored, 0);
    })
    .await;
}

#[tokio::test]
#[serial]
async fn a_look_link_the_server_refuses_is_not_found() {
    request::<App, _, _>(|request, ctx| async move {
        seed_catalog(&ctx.db).await;
        let valid = link::encode(&titan_with_helmet(TITAN_HELMET));
        let refused = [
            // Not a link at all, cut short, or with something added.
            "!!!!".to_owned(),
            "AAAA".to_owned(),
            valid[..valid.len() - 4].to_owned(),
            format!("{valid}AAAA"),
            // Too long.
            "A".repeat(link::MAX_LEN + 4),
            // Well-formed, but the catalog does not vouch for it: an item
            // that does not exist, and armor of another class.
            link::encode(&titan_with_helmet(9999)),
            link::encode(&titan_with_helmet(HUNTER_HELMET)),
        ];
        for encoded in refused {
            let page = request.get(&format!("/look/{encoded}")).await;
            assert_eq!(page.status_code(), 404, "{encoded:.40}");
            let html = page.text();
            assert!(html.contains("Nothing here"), "{encoded:.40}\n{html}");
            assert!(!html.contains("og:title"), "{encoded:.40}\n{html}");
        }
        let stored = outfits::Entity::find().count(&ctx.db).await.expect("count");
        assert_eq!(stored, 0);
    })
    .await;
}

#[tokio::test]
#[serial]
async fn says_when_a_shared_outfit_does_not_exist() {
    request::<App, _, _>(|request, _ctx| async move {
        let page = request.get("/o/nothere1").await;
        assert_eq!(page.status_code(), 404);
        let html = page.text();
        assert!(html.contains("Nothing here"), "{html}");
    })
    .await;
}

#[tokio::test]
#[serial]
async fn asks_a_signed_out_visitor_to_sign_in_to_see_their_outfits() {
    request::<App, _, _>(|request, _ctx| async move {
        let page = request.get("/me/outfits").await;
        page.assert_status_ok();
        let html = page.text();
        assert!(html.contains("Your outfits"), "{html}");
        assert!(html.contains("Sign in to see your outfits"), "{html}");
        assert!(html.contains(r#"href="/auth/bungie""#), "{html}");
    })
    .await;
}
