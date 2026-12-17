//! The editor page: the armor slots, the stage with its top bar, the
//! outfit, pose and social panel, and the item picker that flies out of the
//! slot being edited.

mod history;
mod page;
mod picker;
mod pose_panel;
mod random;
mod share;
mod slots;
mod stage_bar;
mod wear;

pub use self::page::EditorPage;

use self::picker::Picker;
use self::slots::{ArmorCard, WeaponCard};
use self::stage_bar::StageBar;
use crate::{
    editor::pose_panel::PosePanel,
    social::{OutfitSocial, SocialFeed},
    stage::Stage,
};
use dfl_types::outfit::Slot;
use glubus_ui::{
    CollapsibleColumn, EditorLayout, PhoneSide, Segmented, SegmentedRole, SidePanel, TabIds,
    TabPane,
};
use leptos::prelude::*;
use state::outfit::{ActiveEditor, Editor, PanelTab};
use std::cell::Cell;

thread_local! {
    /// Which side columns are collapsed, kept while the page is left and
    /// come back to. Only the browser writes it.
    static COLLAPSED: Cell<[bool; 2]> = const { Cell::new([false; 2]) };
}

/// The whole editor. `saved` is the share code of the outfit being shown,
/// if it comes from a link, and `title` its name.
#[component]
pub fn EditorView(
    editor: Editor,
    saved: Option<String>,
    #[prop(optional, into)] title: Option<String>,
) -> impl IntoView {
    let tab = editor.tab;
    // The navigation bar imports characters into the editor on screen.
    if let Some(ActiveEditor(active)) = use_context::<ActiveEditor>() {
        active.set(Some(editor));
        on_cleanup(move || active.set(None));
    }
    let [left_start, right_start] = COLLAPSED.get();
    let left = RwSignal::new(left_start);
    let right = RwSignal::new(right_start);
    Effect::new(move |_| COLLAPSED.set([left.get(), right.get()]));
    // The phone layout has no folded columns.
    #[cfg(feature = "hydrate")]
    Effect::new(move |_| unfold_on_phones([left, right]));
    // The names and icons of what the cards show come from the catalog, not
    // from the stage, which cannot run in every browser: an outfit imported
    // or loaded after the first render is named the same way.
    #[cfg(feature = "hydrate")]
    Effect::new(move |_| {
        for hash in editor.shown() {
            if editor
                .labels
                .with_untracked(|labels| labels.contains_key(&hash))
            {
                continue;
            }
            leptos::task::spawn_local(async move {
                if let Ok((label, _)) = state::api::item(hash).await {
                    editor.labels.update(|labels| {
                        labels.insert(hash, label);
                    });
                }
            });
        }
    });
    let open_slot = Memo::new(move |_| editor.picker.get().map(|target| target.slot));
    let random = self::random::remembered();
    // The social side of a shared outfit, as a third tab of the side panel,
    // with how much is inside it on the tab once the browser has read it.
    let social = SocialFeed::new(saved.clone());
    let has_social = social.is_some();
    let social_badge = social.badge();
    let side_badges = Signal::derive(move || {
        let mut badges = vec![None::<u32>; PanelTab::SIDE.len()];
        if has_social {
            let at = index_of(&PanelTab::SIDE, PanelTab::Social);
            badges[at] = social_badge.get().filter(|count| *count > 0);
        }
        badges
    });
    let phone_badges = Signal::derive(move || {
        let mut badges = vec![None::<u32>; PanelTab::PHONE.len()];
        if has_social {
            let at = index_of(&PanelTab::PHONE, PanelTab::Social);
            badges[at] = social_badge.get().filter(|count| *count > 0);
        }
        badges
    });
    let side_names = PanelTab::SIDE
        .into_iter()
        .filter(|choice| has_social || *choice != PanelTab::Social)
        .map(|choice| choice.label().to_owned())
        .collect::<Vec<_>>();
    let side_index = Signal::derive(move || index_of(&PanelTab::SIDE, tab.get().side()));
    let phone_names = PanelTab::PHONE
        .into_iter()
        .filter(|choice| has_social || *choice != PanelTab::Social)
        .map(|choice| choice.phone_label().to_owned())
        .collect::<Vec<_>>();
    let phone_index = Signal::derive(move || index_of(&PanelTab::PHONE, tab.get()));
    // The phone's panel folded away under its tabs; picking a tab unfolds it.
    let phone_folded = RwSignal::new(false);
    let phone_side = Signal::derive(move || match tab.get() {
        PanelTab::Armor => PhoneSide::Left,
        PanelTab::Outfit | PanelTab::Pose | PanelTab::Social => PhoneSide::Right,
    });
    view! {
        <EditorLayout
            phone_side
            phone_folded
            left=move || {
                view! {
                    <CollapsibleColumn
                        label="Armor"
                        collapsed=left
                        width=300
                        slim=98
                        flat_on_phone=true
                        attr:role="tabpanel"
                        attr:id=phone_panel(PanelTab::Armor)
                        attr:aria-labelledby=phone_tab(PanelTab::Armor)
                    >
                        {Slot::ALL
                            .into_iter()
                            .map(|slot| view! { <ArmorCard editor place=slot random/> })
                            .collect_view()}
                    </CollapsibleColumn>
                }
            }
            stage=move || {
                view! {
                    <Stage editor/>
                    <StageBar editor saved=saved.clone() title=title.clone() random/>
                    {move || open_slot.get().map(|slot| view! { <Picker editor place=slot/> })}
                }
            }
            // The phone layout's tabs: the wide one has the armor column and
            // the panel's own tabs instead.
            phone_tabs=move || {
                view! {
                    <Segmented
                        label="Editor"
                        underline=true
                        bar=true
                        role=SegmentedRole::Tabs(PHONE_TABS)
                        options=phone_names.clone()
                        selected=phone_index
                        badges=Some(phone_badges)
                        on_select=Callback::new(move |index: usize| {
                            if let Some(choice) = PanelTab::PHONE.get(index) {
                                tab.set(*choice);
                                phone_folded.set(false);
                            }
                        })
                    />
                }
            }
            right=move || {
                let side_names = side_names.clone();
                view! {
                    <CollapsibleColumn
                        label="Outfit"
                        collapsed=right
                        right=true
                        width=300
                        slim=98
                        flat_on_phone=true
                    >
                        <SidePanel tabs=move || {
                            view! {
                                <Segmented
                                    label="Panel"
                                    options=side_names.clone()
                                    selected=side_index
                                    badges=Some(side_badges)
                                    on_select=Callback::new(move |index: usize| {
                                        if let Some(choice) = PanelTab::SIDE.get(index) {
                                            tab.set(*choice);
                                        }
                                    })
                                />
                            }
                        }>
                            // Every pane stays mounted so switching keeps their state.
                            // Folded, the column shows the weapon's tiles whatever the
                            // tab (`[hidden]` wins over any rule, hence here).
                            <TabPane
                                id=phone_panel(PanelTab::Outfit)
                                labelled_by=phone_tab(PanelTab::Outfit)
                                hidden=Signal::derive(move || {
                                    tab.get().side() != PanelTab::Outfit && !right.get()
                                })
                                kept=true
                            >
                                <WeaponCard editor random/>
                            </TabPane>
                            <TabPane
                                id=phone_panel(PanelTab::Pose)
                                labelled_by=phone_tab(PanelTab::Pose)
                                hidden=Signal::derive(move || tab.get() != PanelTab::Pose)
                            >
                                <PosePanel editor/>
                            </TabPane>
                            <Show when=move || has_social>
                                <TabPane
                                    id=phone_panel(PanelTab::Social)
                                    labelled_by=phone_tab(PanelTab::Social)
                                    hidden=Signal::derive(move || {
                                        tab.get().side() != PanelTab::Social
                                    })
                                >
                                    <OutfitSocial feed=social/>
                                </TabPane>
                            </Show>
                        </SidePanel>
                    </CollapsibleColumn>
                }
            }
        />
    }
}

/// The phone layout's tab list and the panels it controls.
const PHONE_TABS: TabIds = TabIds::new("fit");

/// The id of the phone layout's panel for `tab`.
fn phone_panel(tab: PanelTab) -> String {
    PHONE_TABS.panel(index_of(&PanelTab::PHONE, tab))
}

/// The id of `tab` in the phone layout's tab list.
fn phone_tab(tab: PanelTab) -> String {
    PHONE_TABS.tab(index_of(&PanelTab::PHONE, tab))
}

/// Opens the side columns when the window is as narrow as the phone layout,
/// now and whenever it gets so: a column folded on a wide screen would hide
/// the phone panel's content.
#[cfg(feature = "hydrate")]
fn unfold_on_phones(columns: [RwSignal<bool>; 2]) {
    let Some(phone) = glubus_ui::window()
        .match_media(glubus_ui::PHONE_QUERY)
        .ok()
        .flatten()
    else {
        return;
    };
    let unfold = {
        let phone = phone.clone();
        move || {
            if phone.matches() {
                columns.iter().for_each(|column| column.set(false));
            }
        }
    };
    unfold();
    let heard = send_wrapper::SendWrapper::new(glubus_ui::listen(
        &phone,
        "change",
        false,
        true,
        move |_: web_sys::Event| unfold(),
    ));
    on_cleanup(move || drop(heard));
}

/// The index of `choice` in `all`.
fn index_of<T: PartialEq + Copy>(all: &[T], choice: T) -> usize {
    all.iter().position(|item| *item == choice).unwrap_or(0)
}
