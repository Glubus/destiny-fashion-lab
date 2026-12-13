//! `MarathonCard`: a marathon in a result list. It has no cover: its colour comes from its title.

use crate::{CardAction, CardActions, CardBottom, CardSide, CardTitle, CardTop, ChipPart, Chips, Icon, KeyBadges, RatingChip, ResultCard, Stat, StatChips};
use leptos::prelude::*;

#[component]
pub fn MarathonCard(
    #[prop(into)] title: String,
    #[prop(into)] href: String,
    hue: u16,
    #[prop(into)] by: String,
    #[prop(into)] creator: String,
    /// Its rating as written ("34.94", or "–" while it has none) and the colour of it.
    #[prop(into)]
    rating: String,
    #[prop(into)] color: String,
    #[prop(into)] rating_label: String,
    #[prop(into)] rating_title: String,
    dim: bool,
    keys: Vec<String>,
    stats: Vec<Stat>,
    #[prop(into)] details_label: String,
    #[prop(into)] recipe: String,
    #[prop(into)] recipe_label: String,
) -> impl IntoView {
    view! {
        <ResultCard hue>
            <CardTop>
                <Chips label=rating_label.clone()>
                    <RatingChip color segments=vec![ChipPart { text: rating, color: None }] title=rating_title label=rating_label dim/>
                </Chips>
                <CardSide><KeyBadges keys/></CardSide>
            </CardTop>
            <CardTitle title=title.clone() href=href.clone() by creator=Some((creator, None))/>
            <CardBottom><div></div><StatChips stats/></CardBottom>
            <CardActions>
                <CardAction href=href label=format!("{title}: {details_label}") which=Icon::Info/>
                <CardAction href=recipe label=format!("{title}: {recipe_label}") which=Icon::Download primary=true download=true/>
            </CardActions>
        </ResultCard>
    }
}
