//! `HeroStage`: the top of a landing page, its words (a kicker, the title, a lead and the actions) on one side and `aside` on the other, over a glow
//! that fades out on every side. `HeroPanel`, `HeroFigure` and `HeroSteps` are what an aside is made of.

use leptos::prelude::*;

/// `children` are the actions under the lead (buttons); `aside` is drawn at the other side, one column under the words on a narrow window.
#[component]
pub fn HeroStage(#[prop(optional, into)] kicker: Option<String>, #[prop(into)] title: String, #[prop(into)] lead: String, #[prop(into)] aside: ViewFn, children: Children) -> impl IntoView {
    view! {
        <section class="gu-hero">
            <div class="gu-hero-copy">
                {kicker.map(|kicker| view! { <p class="gu-hero-kicker">{kicker}</p> })}
                <h1>{title}</h1>
                <p class="gu-hero-lead">{lead}</p>
                <div class="gu-hero-actions">{children()}</div>
            </div>
            <div class="gu-hero-aside">{move || aside.run()}</div>
        </section>
    }
}

/// A plate with a small title over its children.
#[component]
pub fn HeroPanel(#[prop(into)] title: String, children: Children) -> impl IntoView {
    view! {
        <section class="gu-hero-panel">
            <h2>{title}</h2>
            {children()}
        </section>
    }
}

/// An outfit as the aside's picture: `image` cropped to the guardian, then `title` and `caption` (what opening it does) under it. A link to `href`.
#[component]
pub fn HeroFigure(#[prop(into)] href: String, #[prop(into)] image: String, #[prop(into)] title: String, #[prop(into)] caption: String) -> impl IntoView {
    view! {
        <a class="gu-hero-figure" href=href>
            <img src=image alt=title.clone() decoding="async"/>
            <span class="gu-hero-figure-caption">
                <b>{title}</b>
                <span>{caption}</span>
            </span>
        </a>
    }
}

/// Numbered lines, each a name and what it does.
#[component]
pub fn HeroSteps(steps: Vec<(String, String)>) -> impl IntoView {
    view! {
        <ol class="gu-hero-steps">
            {steps.into_iter().map(|(name, detail)| view! { <li><b>{name}</b><span>{detail}</span></li> }).collect_view()}
        </ol>
    }
}

/// This component's styles.
pub(crate) const SHEET: crate::css::Sheet = crate::css::Sheet { name: "hero_stage", css: include_str!("hero_stage.css"), min: include_str!(concat!(env!("OUT_DIR"), "/hero_stage.min.css")) };
