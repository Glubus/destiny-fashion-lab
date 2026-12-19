use super::*;
use dfl_types::{
    catalog::ShaderColor,
    game::Game,
    outfit::{Class, Kind, Slot},
    query::{
        catalog::CatalogQuery,
        gallery::{GalleryQuery, GallerySort},
    },
};

/// What `GetUrl` does on both ends: `serde_qs` into the query, and back
/// with the depth the server reads.
fn through_the_query<T>(args: &T) -> T
where
    T: serde::Serialize + serde::de::DeserializeOwned,
{
    let query = serde_qs::to_string(args).expect("arguments encode");
    serde_qs::Config::new(5, false)
        .deserialize_str(&query)
        .unwrap_or_else(|error| panic!("{query}: {error}"))
}

#[test]
fn a_gallery_query_survives_the_url() {
    for author in [None, Some(7)] {
        for class in [None, Some(Class::Warlock)] {
            let query = GalleryQuery {
                sort: GallerySort::Popular,
                class,
                page: 3,
                author,
                tag: Some("iron-banner".to_owned()),
                search: Some("iron & @Osef".to_owned()),
            };
            let back = through_the_query(&Gallery {
                query: query.clone(),
            });
            assert_eq!(back.query, query);
        }
    }
}

#[test]
fn a_catalog_query_survives_the_url() {
    for (kind, slot, owned, effect, colors, exotic) in [
        (Kind::Armor, Some(Slot::Arms), false, false, &[][..], None),
        (
            Kind::Ornament,
            Some(Slot::Arms),
            false,
            false,
            &[][..],
            Some(false),
        ),
        (Kind::Weapon, None, true, false, &[][..], Some(true)),
        (Kind::Shader, None, false, false, &[][..], None),
        (
            Kind::Shader,
            None,
            false,
            true,
            &[ShaderColor::Blue][..],
            None,
        ),
        (
            Kind::Shader,
            None,
            false,
            false,
            &[ShaderColor::Red, ShaderColor::Black][..],
            None,
        ),
    ] {
        let query = CatalogQuery {
            game: if exotic.is_some() {
                Game::Destiny1
            } else {
                Game::Destiny2
            },
            kind,
            class: Class::Hunter,
            slot,
            text: " Rouge & or=é+[x]%20 ".to_owned(),
            page: 2,
            owned,
            effect,
            colors: colors.to_vec(),
            exotic,
        };
        let back = through_the_query(&Catalog {
            query: query.clone(),
        });
        assert_eq!(back.query, query);
    }
}

#[test]
fn flat_arguments_survive_the_url() {
    let item = Item {
        hash: 3_224_066_584,
        game: Game::Destiny1,
    };
    let back = through_the_query(&item);
    assert_eq!((back.hash, back.game), (item.hash, item.game));
    // The shared page preloads the item under this very URL.
    assert_eq!(
        serde_qs::to_string(&item).expect("arguments encode"),
        "hash=3224066584&game=destiny1"
    );
    // A page from before Destiny 1 asks without the game: Destiny 2's.
    let old: Item = serde_qs::from_str("hash=7").expect("old arguments decode");
    assert_eq!((old.hash, old.game), (7, Game::Destiny2));
    assert_eq!(through_the_query(&SavedPage { page: 12 }).page, 12);
    let code = "aB3 /?&#é".to_owned();
    assert_eq!(through_the_query(&Outfit { code: code.clone() }).code, code);
    assert_eq!(
        through_the_query(&CharacterOutfit {
            id: "2305843009".to_owned()
        })
        .id,
        "2305843009"
    );
    through_the_query(&Me {});
}
