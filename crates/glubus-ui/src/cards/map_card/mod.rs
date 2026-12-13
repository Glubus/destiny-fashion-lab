//! `MapCard`: a set of maps in a result list, made of the card's atoms.

use crate::{Badge, BadgeKind, CardAction, CardActions, CardBottom, CardSide, CardTitle, CardTop, ChipPart, Chips, Icon, KeyBadges, RatingChip, RatingRange, ResultCard, Stat, StatChips};
use leptos::prelude::*;

/// One chart of the set as the card shows it.
#[derive(Clone)]
pub struct CardChart {
    /// Its rating's colour.
    pub color: String,
    pub parts: Vec<ChipPart>,
    pub title: String,
    pub label: String,
    /// No number: not rated, or still being rated.
    pub dim: bool,
}

/// The lowest and the highest rating of the set.
#[derive(Clone)]
pub struct CardRange {
    pub low: String,
    pub low_color: String,
    pub high: Option<(String, String)>,
    pub title: String,
}

/// A badge at the bottom left: what it says, how it looks, what it means.
#[derive(Clone)]
pub struct CardBadge {
    pub text: String,
    pub kind: BadgeKind,
    pub title: String,
}

#[component]
pub fn MapCard(
    #[prop(into)] title: String,
    #[prop(into)] href: String,
    #[prop(optional_no_strip)] cover: Option<String>,
    hue: u16,
    /// "mapped by", then the creator's name and the address of their maps.
    #[prop(into)]
    by: String,
    #[prop(optional_no_strip)] creator: Option<(String, Option<String>)>,
    #[prop(into)] charts_label: String,
    charts: Vec<CardChart>,
    /// The charts the card does not show, and what to say about them.
    hidden: usize,
    #[prop(into)] hidden_label: String,
    #[prop(optional_no_strip)] range: Option<CardRange>,
    keys: Vec<String>,
    badges: Vec<CardBadge>,
    stats: Vec<Stat>,
    #[prop(into)] details_label: String,
    /// The address of the download and what it says.
    #[prop(optional_no_strip)]
    download: Option<(String, String)>,
) -> impl IntoView {
    view! {
        <ResultCard hue cover>
            <CardTop>
                <Chips label=charts_label>
                    {charts.into_iter().map(|chart| view! { <RatingChip color=chart.color segments=chart.parts title=chart.title label=chart.label dim=chart.dim/> }).collect_view()}
                    {(hidden > 0).then(|| view! { <RatingChip color="#91a0b8" segments=vec![ChipPart { text: format!("+{hidden}"), color: None }] title=hidden_label.clone() label=hidden_label dim=true/> })}
                </Chips>
                <CardSide>
                    {range.map(|range| view! { <RatingRange low=range.low low_color=range.low_color high=range.high title=range.title/> })}
                    <KeyBadges keys/>
                </CardSide>
            </CardTop>
            <CardTitle title=title.clone() href=href.clone() by creator/>
            <CardBottom>
                <div class="gu-card-badges">{badges.into_iter().map(|badge| view! { <Badge kind=badge.kind title=badge.title>{badge.text}</Badge> }).collect_view()}</div>
                <StatChips stats/>
            </CardBottom>
            <CardActions>
                <CardAction href=href label=format!("{title}: {details_label}") which=Icon::Info/>
                {download.map(|(url, label)| view! { <CardAction href=url label=format!("{title}: {label}") which=Icon::Download primary=true/> })}
            </CardActions>
        </ResultCard>
    }
}

/// This component's styles.
pub(crate) const SHEET: crate::css::Sheet = crate::css::Sheet { name: "map_card", css: include_str!("map_card.css"), min: include_str!(concat!(env!("OUT_DIR"), "/map_card.min.css")) };
