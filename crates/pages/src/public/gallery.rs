//! `/gallery`: the outfits their authors listed. The order, class and page
//! are URL parameters, so every view is a link and the first HTML has the
//! cards. Its pieces (the filters, the grid of cards) also make
//! `/creator/:id` and `/saved`.

use glubus_ui::{
    ButtonKind, Chip, ChipRow, EmptyState, FilterStrip, FilterTag, FilterTags, FlowGrid, Icon,
    IconAction, LinkButton, Loading, OutfitCard, Page, PageHead, Pager, SearchBox, Tab, Tabs,
};
use leptos::prelude::*;
use leptos_meta::{Meta, Title};
use leptos_router::hooks::use_query_map;

use dfl_types::outfit::Class;
use dfl_types::{
    gallery::{GalleryEntry, GalleryPage},
    query::gallery::{GalleryQuery, GallerySort},
};
use state::owned::{self, Owned};

use crate::{account::SaveOutfit, chrome::look};

#[component]
pub fn Gallery() -> impl IntoView {
    let params = use_query_map();
    let query =
        Memo::new(move |_| params.with(|params| GalleryQuery::from_params(|key| params.get(key))));
    let page = Resource::new(
        move || query.get(),
        |query| async move { server_fns::gallery(query).await.ok() },
    );
    view! {
        <Title text="Gallery — Destiny Fashion Lab"/>
        <Meta property="og:title" content="Gallery — Destiny Fashion Lab"/>
        <Meta
            property="og:description"
            content="Destiny 2 outfits shared by their authors, in 3D."
        />
        <Page class="gallery">
            <PageHead title="Gallery">
                <LinkButton href="/editor" kind=ButtonKind::Pill>
                    "Share your outfit"
                </LinkButton>
            </PageHead>
            {move || view! { <Search query=query.get()/> }}
            {move || view! { <Filters query=query.get()/> }}
            {move || {
                let query = query.get();
                let without_tag = query.clone().with_tag(None).href();
                query
                    .tag
                    .clone()
                    .map(|tag| {
                        view! {
                            <FilterTags label="Filters in use">
                                <FilterTag
                                    name="Tag"
                                    value=format!("#{tag}")
                                    href=without_tag
                                    remove=format!("Remove the tag {tag} filter")
                                />
                            </FilterTags>
                        }
                    })
            }}
            <Suspense fallback=|| view! { <Loading/> }>
                {move || {
                    let query = query.get();
                    Suspend::new(async move {
                        match page.await {
                            Some(listing) => {
                                let paged = query.clone();
                                let href = Callback::new(move |page: u32| {
                                    paged.clone().with_page(u64::from(page)).href()
                                });
                                let has_class = query.class.is_some();
                                let all_classes = query.with_class(None).href();
                                view! {
                                    <Listing listing empty="No outfits here yet" href>
                                        {has_class
                                            .then(|| {
                                                view! {
                                                    <LinkButton
                                                        href=all_classes
                                                        kind=ButtonKind::Secondary
                                                    >
                                                        "All classes"
                                                    </LinkButton>
                                                }
                                            })}
                                    </Listing>
                                }
                                    .into_any()
                            }
                            None => {
                                view! { <EmptyState title="The gallery is unavailable"/> }
                                    .into_any()
                            }
                        }
                    })
                }}
            </Suspense>
        </Page>
    }
}

/// The search of the gallery: a form of its own (it works without script),
/// which keeps the order, class and tag in use and starts on the first page.
#[component]
fn Search(query: GalleryQuery) -> impl IntoView {
    let hidden = [
        (query.sort != GallerySort::default()).then(|| ("sort", query.sort.as_str().to_owned())),
        query
            .class
            .map(|class| ("class", class.as_str().to_owned())),
        query.tag.clone().map(|tag| ("tag", tag)),
    ]
    .into_iter()
    .flatten()
    .map(|(name, value)| (name.to_owned(), value))
    .collect();
    let clear_href = query
        .search
        .is_some()
        .then(|| query.clone().with_search(None).href());
    view! {
        <SearchBox
            action="/gallery"
            placeholder="Search outfits, #tags or @creators"
            value=query.search.unwrap_or_default()
            hidden
            clear_href
        />
    }
}

/// The order tabs, and the class chips when `classes` is on, of a view of
/// the gallery: every choice is a link to `query` changed.
#[component]
pub fn Filters(query: GalleryQuery, #[prop(default = true)] classes: bool) -> impl IntoView {
    let orders = GallerySort::ALL.map(|sort| {
        let href = query.clone().with_sort(sort).href();
        (sort.label(), href, query.sort == sort)
    });
    let all_classes = query.clone().with_class(None).href();
    let no_class = query.class.is_none();
    let class_choices = Class::ALL.map(|class| {
        let href = query.clone().with_class(Some(class)).href();
        (
            class.label(),
            format!("hsl({} 65% 62%)", look::hue(class)),
            href,
            query.class == Some(class),
        )
    });
    view! {
        <FilterStrip>
            <Tabs label="Order" segmented=true>
                {orders
                    .into_iter()
                    .map(|(label, href, current)| {
                        view! {
                            <Tab href current>{label}</Tab>
                        }
                    })
                    .collect_view()}
            </Tabs>
            {classes
                .then(|| {
                    view! {
                        <ChipRow label="Class">
                            <Chip href=all_classes on=no_class>
                                "All"
                            </Chip>
                            {class_choices
                                .into_iter()
                                .map(|(label, tint, href, on)| {
                                    view! {
                                        <Chip href on tint=Some(tint)>
                                            {label}
                                        </Chip>
                                    }
                                })
                                .collect_view()}
                        </ChipRow>
                    }
                })}
        </FilterStrip>
    }
}

/// A page of outfits as a grid of cards with its pager (`href` gives the
/// address of a page number), or `empty` as the title of the empty state,
/// with `children` under it.
#[component]
pub fn Listing(
    listing: GalleryPage,
    #[prop(into)] empty: String,
    href: Callback<u32, String>,
    #[prop(optional)] children: Option<Children>,
) -> impl IntoView {
    if listing.items.is_empty() {
        return view! { <EmptyState title=empty>{children.map(|children| children())}</EmptyState> }
            .into_any();
    }
    let GalleryPage {
        items,
        page,
        total_pages,
        ..
    } = listing;
    view! {
        <FlowGrid min=360>
            {items.into_iter().map(|entry| view! { <Card entry/> }).collect_view()}
        </FlowGrid>
        <Pager
            page=u32::try_from(page).unwrap_or(1)
            pages=u32::try_from(total_pages).unwrap_or(1)
            href
        />
    }
    .into_any()
}

/// The author of an outfit saved without an account.
const ANONYMOUS: &str = "Anonymous";

/// What the author's own page adds to a card: whether the gallery shows the
/// outfit, and what the trash button does.
#[derive(Clone, Copy)]
pub struct Manage {
    pub listed: bool,
    pub on_delete: Callback<()>,
}

/// An outfit of the gallery as a card; also the landing page's. Its author
/// links to their page ("Anonymous" when saved signed out), a signed-in
/// visitor can save it, and sees what of its look they do not own. With
/// `manage` (the author's own outfits) it says whether it is listed and has
/// a delete button instead of the bookmark.
#[component]
pub fn Card(entry: GalleryEntry, #[prop(optional)] manage: Option<Manage>) -> impl IntoView {
    let views = entry.views.to_string();
    let saves = entry.saves.to_string();
    let wears = entry.wears.to_string();
    let code = entry.code.clone();
    let owned: Owned = expect_context();
    let pieces = StoredValue::new(entry.look.clone());
    let look = Signal::derive(move || {
        let owned = owned.hashes();
        pieces.with_value(|pieces| owned::icons(pieces, owned.as_deref()))
    });
    let missing = Signal::derive(move || {
        owned
            .hashes()
            .map(|owned| pieces.with_value(|pieces| owned::missing_count(pieces, &owned)))
    });
    view! {
        <OutfitCard
            href=format!("/o/{}", entry.code)
            title=entry.name.clone()
            image=entry.image.clone()
            fallback=entry.label()
            badge=entry.label()
            hue=look::hue_of(&entry.class)
            views
            saves
            wears
            status=manage.map(|manage| if manage.listed { "Listed" } else { "Unlisted" }).unwrap_or_default()
            status_on=manage.is_some_and(|manage| manage.listed)
            author=Some(entry.author.clone().unwrap_or_else(|| ANONYMOUS.to_owned()))
            author_href=entry.author_href()
            look
            missing
        >
            {match manage {
                Some(manage) => {
                    view! {
                        <IconAction
                            label=format!("Delete {}", entry.name)
                            which=Icon::Trash
                            danger=true
                            on_press=manage.on_delete
                        />
                    }
                        .into_any()
                }
                None => view! { <SaveOutfit code/> }.into_any(),
            }}
        </OutfitCard>
    }
}
