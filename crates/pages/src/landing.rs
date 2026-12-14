//! `/`: what the site is, the way in, and the latest outfits.

use glubus_ui::{
    ButtonKind, CardGrid, EmblemBannerPlaceholder, EmptyState, HeroFigure, HeroPanel, HeroStage,
    HeroSteps, LinkButton, Loading, Page, PageSection, SectionHead, more,
};
use leptos::prelude::*;
use leptos_meta::Meta;

use dfl_types::{account::Me, query::gallery::GalleryQuery};
use state::account::{LikelySignedIn, Session};

use crate::{CharacterBanner, SITE_NAME, gallery::Card};

/// How many outfits the "fresh" strip shows: two rows of the three-column grid.
const FRESH: usize = 6;

/// What the site does, for the hero's aside when there is no outfit to show.
fn steps() -> impl IntoView {
    let steps = [
        (
            "Pick",
            "Armor, ornaments and shaders from the whole catalog.",
        ),
        ("Pose", "Turn your guardian around and strike a pose."),
        ("Share", "Save the look and send its link."),
    ]
    .map(|(name, detail)| (name.to_owned(), detail.to_owned()))
    .to_vec();
    view! {
        <HeroPanel title="How it works">
            <HeroSteps steps/>
        </HeroPanel>
    }
}

#[component]
pub fn Landing() -> impl IntoView {
    let Session(me) = expect_context();
    let LikelySignedIn(likely) = expect_context();
    let latest = Resource::new(GalleryQuery::default, |query| async move {
        server_fns::gallery(query).await.ok()
    });
    let aside = move || {
        match me.get() {
        Some(Me { signed_in: true, characters: Some(characters), .. }) if !characters.is_empty() => {
            view! {
                <HeroPanel title="Your characters">
                    {characters
                        .into_iter()
                        .map(|character| view! { <CharacterBanner character tall=true/> })
                        .collect_view()}
                    {more("/loadouts".to_owned(), "Your loadouts")}
                </HeroPanel>
            }
                .into_any()
        }
        // A session cookie came with the page: the characters' places while
        // Bungie answers, rather than a signed-out aside that swaps away.
        None if likely => {
            view! {
                <HeroPanel title="Your characters">
                    <EmblemBannerPlaceholder tall=true/>
                    <EmblemBannerPlaceholder tall=true/>
                    <EmblemBannerPlaceholder tall=true/>
                </HeroPanel>
            }
                .into_any()
        }
        // Signed out: the latest shared outfit with a picture.
        _ => {
            view! {
                <Suspense fallback=steps>
                    {move || Suspend::new(async move {
                        let featured = latest
                            .await
                            .and_then(|page| page.items.into_iter().find(|entry| entry.image.is_some()));
                        match featured {
                            Some(entry) => {
                                view! {
                                    <HeroFigure
                                        href=format!("/o/{}", entry.code)
                                        image=entry.image.unwrap_or_default()
                                        title=entry.name
                                        caption="Open it"
                                    />
                                }
                                    .into_any()
                            }
                            None => steps().into_any(),
                        }
                    })}
                </Suspense>
            }
                .into_any()
        }
    }
    };
    view! {
        <Meta property="og:title" content=SITE_NAME/>
        <Meta
            property="og:description"
            content="Destiny 2 3D fitting room: armor, ornaments and shaders."
        />
        <Page class="home">
            <HeroStage
                kicker="Destiny 2 fitting room"
                title="Dress your guardian"
                lead="Try armor, ornaments and shaders on a 3D guardian. Pose it, save it, share it."
                aside
            >
                {move || match me.get() {
                    Some(Me { available: false, .. } | Me { signed_in: true, .. }) => {
                        view! { <LinkButton href="/editor">"Open the editor"</LinkButton> }.into_any()
                    }
                    _ => {
                        view! {
                            <LinkButton href="/auth/bungie" external=true>
                                "Sign in with Bungie"
                            </LinkButton>
                            <LinkButton href="/editor" kind=ButtonKind::Secondary>
                                "Start without an account"
                            </LinkButton>
                        }
                            .into_any()
                    }
                }}
            </HeroStage>
            <PageSection>
                <SectionHead title="Fresh from the gallery" href="/gallery" label="Browse all"/>
                <Suspense fallback=|| view! { <Loading/> }>
                    {move || Suspend::new(async move {
                        let items = latest.await.map(|page| page.items).unwrap_or_default();
                        if items.is_empty() {
                            view! {
                                <EmptyState title="No outfit has been shared yet">
                                    <LinkButton href="/editor">"Dress the first one"</LinkButton>
                                </EmptyState>
                            }
                                .into_any()
                        } else {
                            view! {
                                <CardGrid three=true>
                                    {items
                                        .into_iter()
                                        .take(FRESH)
                                        .map(|entry| view! { <Card entry/> })
                                        .collect_view()}
                                </CardGrid>
                            }
                                .into_any()
                        }
                    })}
                </Suspense>
            </PageSection>
        </Page>
    }
}
