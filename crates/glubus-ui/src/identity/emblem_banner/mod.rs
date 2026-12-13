//! `EmblemBanner`: a character as the game shows it, a banner with its emblem, a glyph, a name, a line of detail and a number.

use leptos::prelude::*;

/// A link when it has an `href`, a button when it has `on_click`, else a plain banner. `image` is the emblem's wide picture, behind the words;
/// without it the banner is a gradient of `hue` (0 to 360). The children are the glyph, drawn in its square.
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
    #[prop(optional, into)] href: Option<String>,
    #[prop(optional, into)] on_click: Option<Callback<()>>,
    /// For a banner among others that switch between things (`EmblemTabs`): whether this one is the chosen. The chosen is lit, the others dimmed.
    #[prop(optional, into)]
    selected: Option<Signal<bool>>,
    /// The taller banner, for a landing page.
    #[prop(optional)]
    tall: bool,
    #[prop(optional, into)] disabled: Signal<bool>,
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
    match (href, on_click) {
        (Some(href), _) => view! { <a class=class style=style href=href>{body}</a> }.into_any(),
        (None, Some(click)) => view! {
            <button
                type="button"
                class=class
                class:selected=move || selected.is_some_and(|chosen| chosen.get())
                class:unchosen=move || selected.is_some_and(|chosen| !chosen.get())
                aria-current=move || selected.is_some_and(|chosen| chosen.get()).then_some("true")
                style=style
                disabled=move || disabled.get()
                on:click=move |_| click.run(())
            >
                {body}
            </button>
        }
        .into_any(),
        (None, None) => view! { <div class=class style=style>{body}</div> }.into_any(),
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

/// A row of banners that switch between things, one `selected` among them; each banner is a button (`on_click`), the chosen carries `aria-current`.
#[component]
pub fn EmblemTabs(#[prop(into)] label: String, children: Children) -> impl IntoView {
    view! {
        <div class="gu-emblem-tabs" role="group" aria-label=label>
            {children()}
        </div>
    }
}

/// This component's styles.
pub(crate) const SHEET: crate::css::Sheet = crate::css::Sheet { name: "emblem_banner", css: include_str!("emblem_banner.css"), min: include_str!(concat!(env!("OUT_DIR"), "/emblem_banner.min.css")) };
