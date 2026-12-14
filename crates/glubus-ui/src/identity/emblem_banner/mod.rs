//! `EmblemBanner`: a character as the game shows it, a banner with its emblem, a glyph, a name, a line of detail and a number.

use leptos::prelude::*;
use std::fmt;

/// What pressing a banner does.
#[derive(Clone)]
pub enum BannerTarget {
    /// The banner is a link to the address.
    Link(String),
    /// The banner is a button.
    Button {
        on_click: Callback<()>,
        /// For a banner among others that switch between things (`EmblemTabs`): whether this one is the chosen. The chosen is lit, the others dimmed.
        selected: Option<Signal<bool>>,
        disabled: Signal<bool>,
    },
}

impl fmt::Debug for BannerTarget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Link(href) => f.debug_tuple("Link").field(href).finish(),
            Self::Button { .. } => f.debug_struct("Button").finish_non_exhaustive(),
        }
    }
}

/// A banner that goes to `target` when pressed. `image` is the emblem's wide picture, behind the words; without it the banner is a gradient of `hue` (0 to
/// 360). The children are the glyph, drawn in its square.
#[component]
pub fn EmblemBanner(
    #[prop(into)] title: String,
    /// The small line under the title.
    #[prop(optional, into)]
    detail: String,
    /// The big number at the right end (the light level).
    #[prop(optional, into)]
    value: Option<String>,
    #[prop(optional_no_strip)] image: Option<String>,
    #[prop(default = 208)] hue: u16,
    target: BannerTarget,
    /// The taller banner, for a landing page.
    #[prop(optional)]
    tall: bool,
    children: Children,
) -> impl IntoView {
    let class = if tall { "gu-emblem tall" } else { "gu-emblem" };
    let style = format!("--h:{hue}");
    let body = view! {
        {image.map(|src| view! { <img class="gu-emblem-bg" src=src alt="" loading="lazy" decoding="async"/> })}
        <span class="gu-emblem-glyph">{children()}</span>
        <span class="gu-emblem-who">
            <b>{title}</b>
            <span>{detail}</span>
        </span>
        {value.map(|value| view! { <span class="gu-emblem-value">{value}</span> })}
    };
    match target {
        BannerTarget::Link(href) => view! { <a class=class style=style href=href>{body}</a> }.into_any(),
        BannerTarget::Button { on_click, selected, disabled } => view! {
            <button
                type="button"
                class=class
                class:selected=move || selected.is_some_and(|chosen| chosen.get())
                class:unchosen=move || selected.is_some_and(|chosen| !chosen.get())
                aria-current=move || selected.is_some_and(|chosen| chosen.get()).then_some("true")
                style=style
                disabled=move || disabled.get()
                on:click=move |_| on_click.run(())
            >
                {body}
            </button>
        }
        .into_any(),
    }
}

#[cfg(all(test, feature = "ssr"))]
mod render_tests {
    use super::*;
    use crate::test_support::html;

    fn button(selected: Option<bool>) -> BannerTarget {
        BannerTarget::Button { on_click: Callback::new(|()| {}), selected: selected.map(Signal::stored), disabled: Signal::stored(false) }
    }

    #[test]
    fn a_link_banner_is_an_anchor_that_goes_to_its_address() {
        let page = html(|| view! { <EmblemBanner title="Warlock" target=BannerTarget::Link("/editor?import=1".to_owned())>"W"</EmblemBanner> });
        assert!(page.contains("<a ") && page.contains(r#"href="/editor?import=1""#), "{page}");
        assert!(!page.contains("<button"), "{page}");
    }

    #[test]
    fn a_button_banner_is_a_typed_button() {
        let page = html(|| view! { <EmblemBanner title="Warlock" target=button(None)>"W"</EmblemBanner> });
        assert!(page.contains("<button") && page.contains(r#"type="button""#), "{page}");
        assert!(!page.contains("aria-current") && !page.contains("unchosen") && !page.contains("disabled"), "{page}");
    }

    #[test]
    fn the_chosen_banner_is_current_and_the_others_are_dimmed() {
        let chosen = html(|| view! { <EmblemBanner title="Warlock" target=button(Some(true))>"W"</EmblemBanner> });
        assert!(chosen.contains(r#"aria-current="true""#) && chosen.contains("selected"), "{chosen}");
        let other = html(|| view! { <EmblemBanner title="Hunter" target=button(Some(false))>"H"</EmblemBanner> });
        assert!(!other.contains("aria-current") && other.contains("unchosen"), "{other}");
    }

    #[test]
    fn a_disabled_button_banner_is_disabled() {
        let page = html(|| {
            let target = BannerTarget::Button { on_click: Callback::new(|()| {}), selected: None, disabled: Signal::stored(true) };
            view! { <EmblemBanner title="Warlock" target>"W"</EmblemBanner> }
        });
        assert!(page.contains("disabled"), "{page}");
    }
}

/// The place of a banner still loading: its size, a dim shimmer, no words. Hidden from assistive technology.
#[component]
pub fn EmblemBannerPlaceholder(
    /// The taller banner, as `EmblemBanner`'s.
    #[prop(optional)]
    tall: bool,
) -> impl IntoView {
    let class = if tall { "gu-emblem gu-emblem-placeholder tall" } else { "gu-emblem gu-emblem-placeholder" };
    view! { <div class=class aria-hidden="true"></div> }
}

/// A row of banners that switch between things, one `selected` among them; each banner is a `BannerTarget::Button`, the chosen carries `aria-current`.
#[component]
pub fn EmblemTabs(#[prop(into)] label: String, children: Children) -> impl IntoView {
    view! {
        <div class="gu-emblem-tabs" role="group" aria-label=label>
            {children()}
        </div>
    }
}

/// Banners one under the other, each in an `<li>` the caller writes: the account menu's list of characters to pick from.
#[component]
pub fn EmblemList(children: Children) -> impl IntoView {
    view! { <ul class="gu-emblem-list">{children()}</ul> }
}

/// One banner on its own where `EmblemTabs` would be: the same room under it, at most 460 px wide.
#[component]
pub fn EmblemSolo(children: Children) -> impl IntoView {
    view! { <div class="gu-emblem-solo">{children()}</div> }
}

crate::css::sheet!("emblem_banner");
