//! `CatalogCard`: a skin or a mod in a result list: its first preview (or a gradient of its name), its tags, its name and author.

use crate::{Badge, CardAction, CardActions, CardBottom, CardTitle, CardTop, ChipPart, Chips, Icon, RatingChip, ResultCard, Stat, StatChips};
use leptos::prelude::*;

#[component]
pub fn CatalogCard(
    #[prop(into)] name: String,
    hue: u16,
    #[prop(optional_no_strip)] cover: Option<String>,
    #[prop(into)] by: String,
    #[prop(into)] author: String,
    tags: Vec<String>,
    /// "Skin" or "Mod".
    #[prop(into)]
    kind: String,
    stats: Vec<Stat>,
    #[prop(optional_no_strip)] download: Option<(String, String)>,
) -> impl IntoView {
    view! {
        <ResultCard hue cover>
            <CardTop>
                <Chips label="Tags">
                    {tags.into_iter().map(|tag| view! { <RatingChip color="#91a0b8" segments=vec![ChipPart { text: tag, color: None }]/> }).collect_view()}
                </Chips>
            </CardTop>
            <CardTitle title=name.clone() by creator=Some((author, None))/>
            <CardBottom><div><Badge>{kind}</Badge></div><StatChips stats/></CardBottom>
            {download.map(|(url, label)| view! { <CardActions><CardAction href=url label=format!("{name}: {label}") which=Icon::Download primary=true download=true/></CardActions> })}
        </ResultCard>
    }
}
