//! `/loadouts`: the characters of the signed-in account to switch between
//! (the choice is in the address), and for the chosen one what it wears now
//! and its saved in-game loadouts, as cards that open in the editor.

use std::sync::Arc;

use glubus_ui::{
    BannerTarget, ButtonKind, EmblemBanner, EmblemSolo, EmblemTabs, EmptyState, FlowAlign, FlowGap,
    FlowGrid, LinkButton, Loading, LoadoutCard, NoteKind, Page, PageHero, PageNote, PageSection,
};
use leptos::prelude::*;
use leptos_meta::{Meta, Title};
use leptos_router::{
    NavigateOptions,
    hooks::{use_navigate, use_query_map},
};
use serde::Deserialize;

use crate::{
    account::{Character, CharacterBanner, Me, Session},
    api::{Piece, icon_url},
    look::{ClassGlyph, hue},
    outfit::Payload,
    thumbnails,
};

/// `GET /api/me/loadouts`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Overview {
    pub status: LoadoutsStatus,
    /// Most recently played first.
    pub characters: Vec<Owner>,
}

/// Whether Bungie let the loadouts be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LoadoutsStatus {
    Ready,
    /// The Bungie application lacks the scope to read the vault, the
    /// inventories and the loadouts.
    NeedsInventoryScope,
    /// Bungie has switched loadouts off for now.
    Unavailable,
}

impl LoadoutsStatus {
    /// Why the loadouts cannot be listed; empty for `Ready`.
    #[must_use]
    pub fn explanation(self) -> &'static str {
        match self {
            Self::Ready => "",
            Self::NeedsInventoryScope => {
                "Bungie does not let this site read your vault and loadouts: the site's Bungie application needs the permission \u{201c}Read your Destiny 2 vault and inventory\u{201d}, then sign in again."
            }
            Self::Unavailable => "Bungie has switched loadouts off for now, try again later.",
        }
    }
}

/// A character with what it wears and its loadouts.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Owner {
    #[serde(flatten)]
    pub character: Character,
    pub equipped: Equipped,
    pub loadouts: Vec<Loadout>,
}

/// What a character wears now.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Equipped {
    pub payload: Payload,
    pub skipped: Vec<String>,
    pub look: Vec<Piece>,
}

/// One in-game loadout, as an outfit.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Loadout {
    /// Slot among the character's loadouts, from 0.
    pub index: usize,
    pub name: String,
    pub payload: Payload,
    /// What the catalog cannot show, one readable line each.
    pub skipped: Vec<String>,
    pub look: Vec<Piece>,
}

/// Where the editor opens a character's gear, or one of its loadouts, the
/// guardian in `stance` (a [`thumbnails::Stance`] token) if given: the one
/// the card's portrait shows.
#[must_use]
pub fn editor_address(character: &str, loadout: Option<usize>, stance: Option<&str>) -> String {
    let mut address = format!("/editor?import={character}");
    if let Some(index) = loadout {
        address.push_str(&format!("&loadout={index}"));
    }
    if let Some(token) = stance {
        address.push_str(&format!("&stance={token}"));
    }
    address
}

/// Loadout number `index` of a character, as an import.
#[cfg(feature = "hydrate")]
pub async fn read_loadout(id: &str, index: usize) -> Result<crate::account::Imported, String> {
    let found = crate::api::client::loadouts_overview().await?;
    if found.status != LoadoutsStatus::Ready {
        return Err(found.status.explanation().to_owned());
    }
    found
        .characters
        .into_iter()
        .find(|owner| owner.character.id == id)
        .and_then(|owner| {
            owner
                .loadouts
                .into_iter()
                .find(|loadout| loadout.index == index)
        })
        .map(|loadout| crate::account::Imported {
            payload: loadout.payload,
            skipped: loadout.skipped,
        })
        .ok_or_else(|| "This loadout is not saved in the game any more.".to_owned())
}

#[component]
pub fn LoadoutsPage() -> impl IntoView {
    let Session(me) = expect_context();
    let found = RwSignal::new(None::<Result<Overview, String>>);
    // Once, after hydration and once the session is known: the loadouts need
    // the browser's cookie.
    #[cfg(feature = "hydrate")]
    Effect::new(move |asked: Option<bool>| {
        if asked == Some(true) {
            return true;
        }
        if matches!(
            me.get(),
            Some(Me {
                signed_in: true,
                ..
            })
        ) {
            leptos::task::spawn_local(async move {
                found.set(Some(crate::api::client::loadouts_overview().await));
            });
            return true;
        }
        false
    });
    view! {
        <Title text="Your loadouts — Destiny Fashion Lab"/>
        <Meta property="og:title" content="Your loadouts — Destiny Fashion Lab"/>
        <Page class="loadouts">
            <PageHero title="Your loadouts" kicker="Destiny 2">
                <p>"What each of your characters wears, and the loadouts saved in the game. Open one in the editor."</p>
            </PageHero>
            {move || match me.get() {
                None => view! { <Loading/> }.into_any(),
                Some(Me { available: false, .. }) => {
                    view! { <EmptyState title="Sign-in with Bungie is not set up on this site"/> }.into_any()
                }
                Some(Me { signed_in: false, .. }) => {
                    view! {
                        <EmptyState title="Sign in to see your loadouts">
                            <LinkButton href="/auth/bungie" kind=ButtonKind::Pill external=true>
                                "Sign in with Bungie"
                            </LinkButton>
                        </EmptyState>
                    }
                        .into_any()
                }
                Some(_) => {
                    match found.get() {
                        None => view! { <Loading/> }.into_any(),
                        Some(Err(message)) => view! { <EmptyState title=message/> }.into_any(),
                        Some(Ok(overview)) => view! { <Characters overview/> }.into_any(),
                    }
                }
            }}
        </Page>
    }
}

#[component]
fn Characters(overview: Overview) -> impl IntoView {
    let Overview { status, characters } = overview;
    // Leaving the page ends the portrait renders and frees their scene.
    on_cleanup(thumbnails::stop);
    if characters.is_empty() {
        return view! { <EmptyState title="No character on this account"/> }.into_any();
    }
    let note = (status != LoadoutsStatus::Ready)
        .then(|| view! { <PageNote>{status.explanation()}</PageNote> });
    let owners = Arc::new(characters);
    let query = use_query_map();
    let ids: Vec<String> = owners.iter().map(|o| o.character.id.clone()).collect();
    let selected = Memo::new(move |_| {
        let wanted = query.with(|query| query.get("character"));
        chosen(&ids, wanted.as_deref())
    });
    // The choice lives in the address: a reload or a shared link keeps it.
    let navigate = use_navigate();
    let choose = Callback::new(move |id: String| {
        navigate(
            &character_address(&id),
            NavigateOptions {
                replace: true,
                scroll: false,
                ..Default::default()
            },
        );
    });
    let switcher = match owners.as_slice() {
        [only] => {
            let character = only.character.clone();
            view! {
                <EmblemSolo>
                    <CharacterBanner character/>
                </EmblemSolo>
            }
            .into_any()
        }
        many => {
            let tabs = many
                .iter()
                .enumerate()
                .map(|(index, owner)| {
                    let id = owner.character.id.clone();
                    view! {
                        <CharacterTab
                            character=owner.character.clone()
                            selected=Signal::derive(move || selected.get() == index)
                            pick=Callback::new(move |()| choose.run(id.clone()))
                        />
                    }
                })
                .collect_view();
            view! {
                <EmblemTabs label="Characters">{tabs}</EmblemTabs>
            }
            .into_any()
        }
    };
    view! {
        {note}
        <PageSection>
            {switcher}
            // Only the chosen character's cards exist, so only they ask for
            // portraits: switching drops the others' waiting renders.
            {move || {
                let owner = owners[selected.get()].clone();
                view! { <CharacterGrid owner status/> }
            }}
        </PageSection>
    }
    .into_any()
}

/// A character's banner among the others, a button that chooses it.
#[component]
fn CharacterTab(character: Character, selected: Signal<bool>, pick: Callback<()>) -> impl IntoView {
    let detail = character.played();
    let detail = if detail.is_empty() {
        String::new()
    } else {
        format!("Last played {detail}")
    };
    let class = character.class;
    view! {
        <EmblemBanner
            title=character.title()
            detail
            value=character.light.to_string()
            image=character.emblem_background_path.as_deref().map(icon_url)
            hue=hue(class)
            target=BannerTarget::Button {
                on_click: pick,
                selected: Some(selected),
                disabled: Signal::stored(false),
            }
        >
            <ClassGlyph class/>
        </EmblemBanner>
    }
}

/// Where the page shows `id`'s cards.
fn character_address(id: &str) -> String {
    format!("/loadouts?character={id}")
}

/// Position in `ids` (most recently played first) of the character the
/// address asks for, else of the first.
fn chosen(ids: &[String], wanted: Option<&str>) -> usize {
    wanted
        .and_then(|wanted| ids.iter().position(|id| id == wanted))
        .unwrap_or(0)
}

#[component]
fn CharacterGrid(owner: Owner, status: LoadoutsStatus) -> impl IntoView {
    let Owner {
        character,
        equipped,
        loadouts,
    } = owner;
    let id = character.id.clone();
    let empty = (status == LoadoutsStatus::Ready && loadouts.is_empty())
        .then(|| view! { <PageNote kind=NoteKind::Hint>"No loadout is saved in the game for this character."</PageNote> });
    let now = thumbnails::sharing(&character.title(), &equipped.payload);
    view! {
        <FlowGrid min=260 gap=FlowGap::Tight align=FlowAlign::Start>
            <LoadoutCard
                name="Equipped now"
                href=editor_address(&id, None, thumbnails::stance_token(&equipped.payload))
                portrait=Some(thumbnails::portrait(&equipped.payload))
                on_share=now.press
                share=now.state
                look=crate::owned::icons(&equipped.look, None)
                skipped=equipped.skipped
                empty="Nothing the catalog can show."
            />
            {loadouts
                .into_iter()
                .map(|loadout| {
                    let sharing = thumbnails::sharing(&loadout.name, &loadout.payload);
                    view! {
                        <LoadoutCard
                            name=loadout.name
                            href=editor_address(&id, Some(loadout.index), thumbnails::stance_token(&loadout.payload))
                            portrait=Some(thumbnails::portrait(&loadout.payload))
                            on_share=sharing.press
                            share=sharing.state
                            look=crate::owned::icons(&loadout.look, None)
                            skipped=loadout.skipped
                            empty="Nothing the catalog can show."
                        />
                    }
                })
                .collect_view()}
        </FlowGrid>
        {empty}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_the_server_answers() {
        let found: Overview = serde_json::from_str(
            r##"{"status":"ready","characters":[
                {"id":"7","class":"titan","body":"female","light":2010,
                 "emblem_path":"/e.jpg","emblem_background_path":"/b.jpg",
                 "last_played":"2026-12-10T20:00:00Z",
                 "equipped":{"payload":{"v":1,"class":"titan","body":"female","slots":{}},
                   "skipped":["Leg armor: this armor is not in the catalog"],
                   "look":[{"slot":"helmet","name":"Helm","icon":"/h.jpg",
                            "shader":{"name":"Iron","icon":"/s.jpg"}},
                           {"slot":"weapon","name":"Gun","icon":null,"shader":null}]},
                 "loadouts":[{"index":3,"name":"PvE",
                   "payload":{"v":1,"class":"titan","body":"female","slots":{"helmet":{"item":1}}},
                   "skipped":[],"look":[]}]}]}"##,
        )
        .expect("overview");
        assert_eq!(found.status, LoadoutsStatus::Ready);
        let owner = &found.characters[0];
        assert_eq!(owner.character.title(), "Female Titan");
        assert_eq!(owner.equipped.skipped.len(), 1);
        let icons = crate::owned::icons(&owner.equipped.look, None);
        assert_eq!(icons[0].shader_name.as_deref(), Some("Iron"));
        assert_eq!(
            icons[0].icon.as_deref(),
            Some("https://www.bungie.net/h.jpg")
        );
        assert_eq!(icons[1].shader_icon, None);
        assert_eq!(owner.loadouts[0].index, 3);
    }

    #[test]
    fn the_address_picks_a_character_and_defaults_to_the_first() {
        let ids = ["7".to_owned(), "8".to_owned(), "9".to_owned()];
        assert_eq!(chosen(&ids, Some("8")), 1);
        assert_eq!(chosen(&ids, Some("9")), 2);
        assert_eq!(chosen(&ids, None), 0);
        assert_eq!(chosen(&ids, Some("nobody")), 0);
        assert_eq!(character_address("8"), "/loadouts?character=8");
    }

    #[test]
    fn says_where_the_editor_finds_a_character_or_a_loadout() {
        assert_eq!(editor_address("77", None, None), "/editor?import=77");
        assert_eq!(
            editor_address("77", Some(3), None),
            "/editor?import=77&loadout=3"
        );
        assert_eq!(
            editor_address("77", Some(3), Some("wave")),
            "/editor?import=77&loadout=3&stance=wave"
        );
        assert_eq!(
            editor_address("77", None, Some("hand_on_hip")),
            "/editor?import=77&stance=hand_on_hip"
        );
    }

    #[test]
    fn a_withheld_status_says_what_to_enable() {
        let found: Overview =
            serde_json::from_str(r#"{"status":"needs_inventory_scope","characters":[]}"#)
                .expect("withheld");
        assert!(
            found
                .status
                .explanation()
                .contains("Read your Destiny 2 vault and inventory")
        );
    }
}
