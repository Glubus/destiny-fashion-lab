//! The random looks drawn in this browser, newest first, kept in its local
//! storage: any of them can be put back on the guardian.

use crate::chrome::look::ClassGlyph;
use dfl_types::{gallery::Piece, outfit::Class};
use glubus_ui::{ActionButton, Dropdown, Icon, IconAction, LookPick, NoteKind, PageNote};
use leptos::prelude::*;
use state::{outfit::Editor, owned::Owned};

/// How many looks are kept.
#[cfg_attr(not(feature = "hydrate"), allow(dead_code))]
const KEEP: usize = 20;
#[cfg(feature = "hydrate")]
const KEY: &str = "d2fl-random-history";

/// One drawn look: its link (see [`state::link`]), its class, when it was
/// drawn (ms since the epoch) and its five pieces as the list draws them.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::editor) struct Rolled {
    pub link: String,
    pub class: Class,
    pub at: f64,
    pub look: Vec<Piece>,
}

impl Rolled {
    #[cfg_attr(not(feature = "hydrate"), allow(dead_code))]
    fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "link": self.link,
            "class": self.class.as_str(),
            "at": self.at,
            "look": self.look,
        })
    }

    fn from_json(value: &serde_json::Value) -> Option<Self> {
        let class = value.get("class")?.as_str()?;
        Some(Self {
            link: value.get("link")?.as_str()?.to_owned(),
            class: Class::ALL
                .into_iter()
                .find(|known| known.as_str() == class)?,
            at: value.get("at")?.as_f64()?,
            look: serde_json::from_value(value.get("look")?.clone()).ok()?,
        })
    }
}

/// `rolled` first, then the others, without a second copy of it, at most [`KEEP`].
#[cfg_attr(not(feature = "hydrate"), allow(dead_code))]
fn with_first(list: &[Rolled], rolled: Rolled) -> Vec<Rolled> {
    std::iter::once(rolled.clone())
        .chain(list.iter().filter(|old| old.link != rolled.link).cloned())
        .take(KEEP)
        .collect()
}

/// The stored list; an entry of an older shape is left out.
#[cfg_attr(not(feature = "hydrate"), allow(dead_code))]
fn parse(text: &str) -> Vec<Rolled> {
    serde_json::from_str::<Vec<serde_json::Value>>(text)
        .map(|list| list.iter().filter_map(Rolled::from_json).collect())
        .unwrap_or_default()
}

/// The history this browser keeps.
#[cfg(feature = "hydrate")]
pub(in crate::editor) fn stored() -> Vec<Rolled> {
    storage()
        .and_then(|storage| storage.get_item(KEY).ok().flatten())
        .map(|text| parse(&text))
        .unwrap_or_default()
}

#[cfg(feature = "hydrate")]
fn storage() -> Option<web_sys::Storage> {
    window().local_storage().ok().flatten()
}

#[cfg(feature = "hydrate")]
fn save(list: &[Rolled]) {
    let text = serde_json::Value::Array(list.iter().map(Rolled::to_json).collect()).to_string();
    // Storage full or refused: the list lasts until the page is left.
    if let Some(storage) = storage() {
        let _ = storage.set_item(KEY, &text);
    }
}

/// The five pieces `editor` shows (the ornament's icon where one is applied),
/// each with its shader, named from the labels the editor holds.
#[cfg(feature = "hydrate")]
fn look_of(editor: Editor) -> Vec<Piece> {
    use dfl_types::{
        gallery::Swatch,
        game::{Game, ItemId},
        outfit::Slot,
    };

    let payload = editor.payload();
    editor.labels.with_untracked(|labels| {
        Slot::ALL
            .into_iter()
            .filter_map(|slot| {
                let pick = payload.slots.get(&slot)?;
                let id = |hash| ItemId::new(pick.game, hash);
                // A Destiny 1 hash is no Destiny 2 item to own.
                let ownable = |hash| (pick.game == Game::Destiny2).then_some(hash);
                let shown = pick.ornament.unwrap_or(pick.item);
                let label = labels.get(&id(shown));
                Some(Piece {
                    slot: Some(slot.as_str().to_owned()),
                    name: label.map(|label| label.name.clone()).unwrap_or_default(),
                    icon: label.and_then(|label| label.icon.clone()),
                    shader: pick.shader.map(|hash| {
                        let label = labels.get(&id(hash));
                        Swatch {
                            name: label.map(|label| label.name.clone()).unwrap_or_default(),
                            icon: label.and_then(|label| label.icon.clone()),
                            hash: ownable(hash),
                        }
                    }),
                    hash: ownable(shown),
                    gone: false,
                })
            })
            .collect()
    })
}

/// Puts the look `editor` shows first in `history`.
#[cfg(feature = "hydrate")]
pub(in crate::editor) fn record(history: RwSignal<Vec<Rolled>>, editor: Editor) {
    let rolled = Rolled {
        link: state::link::encode(&editor.payload()),
        class: editor.class.get_untracked(),
        at: js_sys::Date::now(),
        look: look_of(editor),
    };
    history.update(|list| *list = with_first(list, rolled));
    history.with_untracked(|list| save(list));
}

/// `HH:MM` in the visitor's time zone.
fn clock(at: f64) -> String {
    #[cfg(feature = "hydrate")]
    {
        let date = js_sys::Date::new(&at.into());
        format!("{:02}:{:02}", date.get_hours(), date.get_minutes())
    }
    #[cfg(not(feature = "hydrate"))]
    {
        let _ = at;
        String::new()
    }
}

/// The history button and its list: each look drawn, the newest first, as
/// its class and its pieces with their shaders; a press puts it back on.
/// Nothing while the list is empty.
#[component]
pub(in crate::editor) fn RandomHistory(
    editor: Editor,
    history: RwSignal<Vec<Rolled>>,
    open: RwSignal<bool>,
) -> impl IntoView {
    let owned = use_context::<Owned>();
    let clear = Callback::new(move |()| {
        open.set(false);
        history.set(Vec::new());
        #[cfg(feature = "hydrate")]
        save(&[]);
    });
    let rows = move || {
        let hashes = owned.and_then(Owned::hashes);
        history
            .get()
            .into_iter()
            .map(|rolled| {
                let pieces = state::owned::icons(&rolled.look, hashes.as_deref());
                let time = clock(rolled.at);
                let label = format!("{} look drawn at {time}", rolled.class.label());
                let link = rolled.link;
                let pick = Callback::new(move |()| {
                    open.set(false);
                    if let Some(payload) = state::link::decode(&link) {
                        editor.load(&payload);
                    }
                });
                view! {
                    <LookPick pieces label note=time on_pick=pick>
                        <ClassGlyph class=rolled.class/>
                    </LookPick>
                }
            })
            .collect_view()
    };
    view! {
        <Show when=move || history.with(|list| !list.is_empty())>
            <Dropdown
                open
                leftward=true
                wide=true
                trigger=move || {
                    view! {
                        <IconAction
                            label="Random looks drawn"
                            which=Icon::History
                            on_press=Callback::new(move |()| open.update(|open| *open = !*open))
                        />
                    }
                }
            >
                <PageNote kind=NoteKind::Small>"Random looks drawn here, newest first."</PageNote>
                <div>{rows}</div>
                <ActionButton on_press=clear>"Clear history"</ActionButton>
            </Dropdown>
        </Show>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rolled(link: &str) -> Rolled {
        Rolled {
            link: link.to_owned(),
            class: Class::Titan,
            at: 0.0,
            look: Vec::new(),
        }
    }

    #[test]
    fn a_look_drawn_again_moves_to_the_top() {
        let list = with_first(&[rolled("a"), rolled("b")], rolled("b"));
        assert_eq!(list, [rolled("b"), rolled("a")]);
    }

    #[test]
    fn only_the_newest_are_kept() {
        let old: Vec<_> = (0..KEEP).map(|i| rolled(&i.to_string())).collect();
        let list = with_first(&old, rolled("new"));
        assert_eq!(list.len(), KEEP);
        assert_eq!(list[0], rolled("new"));
        assert_eq!(list[KEEP - 1], rolled(&(KEEP - 2).to_string()));
    }

    #[test]
    fn the_stored_list_reads_back() {
        let piece = Piece {
            slot: Some("helmet".to_owned()),
            name: "Helm".to_owned(),
            icon: Some("/h.jpg".to_owned()),
            shader: None,
            hash: Some(7),
            gone: false,
        };
        let list = vec![
            Rolled {
                class: Class::Warlock,
                look: vec![piece],
                ..rolled("a")
            },
            rolled("b"),
        ];
        let text = serde_json::Value::Array(list.iter().map(Rolled::to_json).collect()).to_string();
        assert_eq!(parse(&text), list);
        assert!(parse("not json").is_empty());
    }
}
