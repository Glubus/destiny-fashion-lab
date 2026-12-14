//! The editor page: the armor slots, the stage with its top bar, the
//! outfit/pose panel and the item picker that flies out of the slot being
//! edited.

use std::cell::Cell;

use glubus_ui::{
    ActionButton, ActionKind, ActionMenu, ButtonKind, Chip, ChipRow, CollapsibleColumn, Dropdown,
    Flyout, ItemTile, LinkButton, MenuAction, NoteKind, PageNote, Pager, Placeholder, SearchBox,
    Segmented, SegmentedRole, SlotCard, SlotLine, SlotNote, TabIds, TileSize, Toggle,
};
use leptos::prelude::*;

use crate::{
    account::{LikelySignedIn, Session},
    api::{CatalogQuery, icon_url},
    my_outfits::DeleteOutfit,
    outfit::{
        ActiveEditor, Body, Class, DEFAULT_WEAPON, Editor, Kind, PanelTab, PickerTarget, Slot,
    },
    owned::{self, Owned},
    pose_panel::PosePanel,
    stage::Stage,
    wear::{WearInGame, can_wear},
};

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
    let open_slot = Memo::new(move |_| editor.picker.get().map(|target| target.slot));
    let side_names = PanelTab::SIDE
        .map(|choice| choice.label().to_owned())
        .to_vec();
    let side_index = Signal::derive(move || index_of(&PanelTab::SIDE, tab.get().side()));
    let phone_names = PanelTab::PHONE
        .map(|choice| choice.phone_label().to_owned())
        .to_vec();
    let phone_index = Signal::derive(move || index_of(&PanelTab::PHONE, tab.get()));
    view! {
        <div class="fit" data-tab=move || tab.get().key()>
            <CollapsibleColumn
                label="Armor"
                collapsed=left
                attr:role="tabpanel"
                attr:id=phone_panel(PanelTab::Armor)
                attr:aria-labelledby=phone_tab(PanelTab::Armor)
            >
                {Slot::ALL
                    .into_iter()
                    .map(|slot| view! { <ArmorCard editor place=slot/> })
                    .collect_view()}
            </CollapsibleColumn>
            <main class="fit-stage">
                <Stage editor/>
                <StageBar editor saved title/>
                {move || open_slot.get().map(|slot| view! { <Picker editor place=slot/> })}
            </main>
            // The phone layout's tabs: the wide one has the armor column and
            // the panel's own tabs instead.
            <div class="fit-tabs">
                <Segmented
                    label="Editor"
                    underline=true
                    role=SegmentedRole::Tabs(PHONE_TABS)
                    options=phone_names
                    selected=phone_index
                    on_select=Callback::new(move |index: usize| {
                        if let Some(choice) = PanelTab::PHONE.get(index) {
                            tab.set(*choice);
                        }
                    })
                />
            </div>
            <CollapsibleColumn label="Outfit" collapsed=right right=true>
                <section class="fit-panel">
                    <Segmented
                        label="Panel"
                        options=side_names
                        selected=side_index
                        on_select=Callback::new(move |index: usize| {
                            if let Some(choice) = PanelTab::SIDE.get(index) {
                                tab.set(*choice);
                            }
                        })
                    />
                    // Both tabs stay mounted so switching keeps their state.
                    // Folded, the column shows the weapon's tiles whatever the
                    // tab (`[hidden]` wins over any rule, hence here).
                    <div
                        class="fit-tab outfit"
                        role="tabpanel"
                        id=phone_panel(PanelTab::Outfit)
                        aria-labelledby=phone_tab(PanelTab::Outfit)
                        hidden=move || { tab.get().side() != PanelTab::Outfit && !right.get() }
                    >
                        <WeaponCard editor/>
                    </div>
                    <div
                        class="fit-tab pose"
                        role="tabpanel"
                        id=phone_panel(PanelTab::Pose)
                        aria-labelledby=phone_tab(PanelTab::Pose)
                        hidden=move || tab.get() != PanelTab::Pose
                    >
                        <PosePanel editor/>
                    </div>
                </section>
            </CollapsibleColumn>
        </div>
    }
}

/// The phone layout's tab list and the panels it controls.
const PHONE_TABS: TabIds = TabIds::new("fit");

/// The width at which the phone layout starts (`editor.css`).
#[cfg(feature = "hydrate")]
const PHONE_WIDTH: &str = "(max-width: 760px)";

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
    let Some(phone) = glubus_ui::window().match_media(PHONE_WIDTH).ok().flatten() else {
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

/// What `target` holds, when something is picked.
fn chosen(editor: Editor, target: PickerTarget) -> Option<u32> {
    match target.slot {
        Some(slot) => {
            let pick = editor.slot(slot).get();
            match target.kind {
                Kind::Ornament => pick.ornament,
                Kind::Shader => pick.shader,
                Kind::Armor | Kind::Weapon => pick.item,
            }
        }
        None => {
            let pick = editor.weapon.get();
            if target.kind == Kind::Shader {
                pick.shader
            } else {
                pick.item
            }
        }
    }
}

/// What the stage shows when `target` holds nothing: the class's default
/// armor or weapon.
fn fallback(editor: Editor, target: PickerTarget) -> Option<u32> {
    match (target.slot, target.kind) {
        (Some(slot), Kind::Armor) => Some(editor.class.get().default_armor(slot)),
        (None, Kind::Weapon) => Some(DEFAULT_WEAPON),
        _ => None,
    }
}

/// Whether the armor piece of `slot` counts in what the visitor must own:
/// without an ornament it is the look; under one only an exotic piece does,
/// as its ornaments fit it alone, while any legendary piece of the slot
/// wears a legendary ornament.
fn piece_counts(editor: Editor, slot: Slot) -> bool {
    let target = |kind| PickerTarget {
        slot: Some(slot),
        kind,
    };
    chosen(editor, target(Kind::Ornament)).is_none()
        || chosen(editor, target(Kind::Armor)).is_some_and(|hash| {
            editor
                .labels
                .with(|labels| labels.get(&hash).is_some_and(|label| label.exotic))
        })
}

/// Name of the item shown for `target`.
fn shown_name(editor: Editor, target: PickerTarget) -> String {
    chosen(editor, target)
        .or_else(|| fallback(editor, target))
        .map_or_else(String::new, |hash| editor.label(hash))
}

/// A tile of what `target` holds that opens the picker on it, or on `opens`
/// when given. With `dressed_by`, the tile pictures what that target holds
/// when it holds something (the ornament over a piece). A tile of something
/// the visitor does not own is marked, and stays usable.
#[component]
fn PickTile(
    editor: Editor,
    target: PickerTarget,
    size: TileSize,
    #[prop(optional)] dressed_by: Option<PickerTarget>,
    #[prop(optional)] opens: Option<PickerTarget>,
) -> impl IntoView {
    let opens = opens.unwrap_or(target);
    let owned: Owned = expect_context();
    move || {
        let held = dressed_by
            .and_then(|over| chosen(editor, over))
            .or_else(|| chosen(editor, target));
        // An empty ornament socket shows the piece's own look, as the
        // game's "Default ornament" does.
        let default_look = held.is_none() && target.kind == Kind::Ornament;
        let hash = held.or_else(|| fallback(editor, target)).or_else(|| {
            let piece = PickerTarget {
                slot: target.slot,
                kind: Kind::Armor,
            };
            default_look
                .then(|| chosen(editor, piece).or_else(|| fallback(editor, piece)))
                .flatten()
        });
        let label = hash.and_then(|hash| editor.labels.with(|labels| labels.get(&hash).cloned()));
        let name = match hash {
            Some(_) if default_look => "Default ornament".to_owned(),
            Some(hash) => editor.label(hash),
            None => format!("Add {}", target.kind.label().to_lowercase()),
        };
        let icon = label
            .as_ref()
            .and_then(|label| label.icon.as_deref().map(icon_url));
        let exotic = label.as_ref().is_some_and(|label| label.exotic);
        let animated = !default_look && label.as_ref().is_some_and(|label| label.animated);
        let selected = editor.picker.get() == Some(opens);
        // What is shown, and the piece under an ornament or a default look.
        let base = PickerTarget {
            slot: target.slot,
            kind: Kind::Armor,
        };
        let under = (default_look || (dressed_by.is_some() && target.kind == Kind::Armor))
            .then(|| chosen(editor, base))
            .flatten()
            .filter(|_| target.slot.is_some_and(|slot| piece_counts(editor, slot)));
        let missing = owned.lacks_any(held.into_iter().chain(under));
        // Where to get what is missing, else what the tile shows.
        let sourced = held
            .into_iter()
            .chain(under)
            .find(|hash| owned.lacks(*hash))
            .or(hash);
        let note = sourced
            .and_then(|hash| {
                editor
                    .labels
                    .with(|labels| labels.get(&hash).and_then(|label| label.source.clone()))
            })
            .map(|source| format!("Source: {source}"));
        view! {
            <ItemTile
                name
                icon
                size
                exotic
                animated
                selected
                missing
                note
                placeholder=hash.is_none().then_some(Placeholder::Pick)
                on_press=Callback::new(move |()| editor.picker.set(Some(opens)))
            />
        }
    }
}

/// The "Get it" lines of a card holding what `targets` choose: one per
/// chosen thing the visitor does not own and whose source is known.
fn get_it(editor: Editor, owned: Owned, targets: &[PickerTarget]) -> Vec<owned::GetIt> {
    let hashes: Vec<u32> = targets
        .iter()
        .filter_map(|target| chosen(editor, *target))
        .collect();
    let owned = owned.hashes();
    editor.labels.with(|labels| {
        owned::get_it(
            hashes.iter().map(|hash| (*hash, labels.get(hash))),
            owned.as_deref(),
        )
    })
}

/// The muted "Get it" lines under a card's lines.
fn get_it_view(lines: Vec<owned::GetIt>) -> impl IntoView {
    lines
        .into_iter()
        .map(|line| view! { <SlotNote text=line.text title=line.title/> })
        .collect_view()
}

/// One armor slot: the piece, its ornament and its shader. The big tile and
/// the name show what the guardian wears: the ornament when there is one,
/// though the tile still changes the piece; the line under them then names
/// the piece. Without an ornament the piece wears its own look ("Default").
#[component]
fn ArmorCard(editor: Editor, place: Slot) -> impl IntoView {
    let slot = place;
    let target = |kind| PickerTarget {
        slot: Some(slot),
        kind,
    };
    let armor = target(Kind::Armor);
    let ornament = target(Kind::Ornament);
    let shader = target(Kind::Shader);
    let dressed = Memo::new(move |_| chosen(editor, ornament).is_some());
    let name =
        Signal::derive(move || shown_name(editor, if dressed.get() { ornament } else { armor }));
    // Under an ornament the stage loads the ornament's model, not the
    // piece's, so it never learns the piece's name and icon: fetch them.
    #[cfg(feature = "hydrate")]
    Effect::new(move |_| {
        let Some(hash) = chosen(editor, armor).filter(|_| chosen(editor, ornament).is_some())
        else {
            return;
        };
        if editor
            .labels
            .with_untracked(|labels| labels.contains_key(&hash))
        {
            return;
        }
        leptos::task::spawn_local(async move {
            if let Ok((label, _)) = crate::api::client::item(hash).await {
                editor.labels.update(|labels| {
                    labels.insert(hash, label);
                });
            }
        });
    });
    let active = Signal::derive(move || {
        editor
            .picker
            .get()
            .is_some_and(|target| target.slot == Some(slot))
    });
    let line =
        move |target| Signal::derive(move || chosen(editor, target).map(|hash| editor.label(hash)));
    let piece_line = Signal::derive(move || Some(shown_name(editor, armor)));
    let default_line = Signal::derive(|| Some("Default".to_owned()));
    let owned: Owned = expect_context();
    view! {
        <SlotCard
            label=slot.label()
            name
            active
            main=move || {
                // The look is what matters: the big tile opens the ornaments.
                view! { <PickTile editor target=armor dressed_by=ornament opens=ornament size=TileSize::Big/> }
            }
            minis=move || {
                view! {
                    <PickTile editor target=ornament size=TileSize::Mini/>
                    <PickTile editor target=shader size=TileSize::Mini/>
                }
            }
            lines=move || {
                view! {
                    {move || {
                        if dressed.get() {
                            view! { <SlotLine label="Armor" value=piece_line/> }.into_any()
                        } else {
                            view! { <SlotLine label="Ornament" value=default_line/> }.into_any()
                        }
                    }}
                    <SlotLine label="Shader" value=line(shader)/>
                    {move || {
                        let held = [armor, ornament, shader];
                        let counted = if piece_counts(editor, slot) { &held[..] } else { &held[1..] };
                        get_it_view(get_it(editor, owned, counted))
                    }}
                }
            }
        />
    }
}

/// The weapon in hand and its shader.
#[component]
fn WeaponCard(editor: Editor) -> impl IntoView {
    let weapon = PickerTarget {
        slot: None,
        kind: Kind::Weapon,
    };
    let shader = PickerTarget {
        slot: None,
        kind: Kind::Shader,
    };
    let name = Signal::derive(move || shown_name(editor, weapon));
    let active = Signal::derive(move || {
        editor
            .picker
            .get()
            .is_some_and(|target| target.slot.is_none())
    });
    let line = Signal::derive(move || chosen(editor, shader).map(|hash| editor.label(hash)));
    let owned: Owned = expect_context();
    view! {
        <SlotCard
            label="Weapon"
            name
            active
            main=move || view! { <PickTile editor target=weapon size=TileSize::Big/> }
            minis=move || view! { <PickTile editor target=shader size=TileSize::Mini/> }
            lines=move || {
                view! {
                    <SlotLine label="Shader" value=line/>
                    {move || get_it_view(get_it(editor, owned, &[weapon, shader]))}
                }
            }
        />
    }
}

/// The index of `choice` in `all`.
fn index_of<T: PartialEq + Copy>(all: &[T], choice: T) -> usize {
    all.iter().position(|item| *item == choice).unwrap_or(0)
}

/// "New": a blank outfit of the class and body picked in its menu, at
/// `/editor?class=…&body=…` (which leaves a saved outfit's page). `open` is
/// whether the menu is: the bar's phone menu opens it too.
#[component]
fn NewOutfit(editor: Editor, open: RwSignal<bool>) -> impl IntoView {
    let class = RwSignal::new(editor.class.get_untracked());
    let body = RwSignal::new(editor.body.get_untracked());
    #[cfg(feature = "hydrate")]
    let navigate = leptos_router::hooks::use_navigate();
    let start = Callback::new(move |()| {
        let (class, body) = (class.get_untracked(), body.get_untracked());
        editor.start(class, body);
        open.set(false);
        #[cfg(feature = "hydrate")]
        navigate(
            &format!("/editor?class={}&body={}", class.as_str(), body.as_str()),
            leptos_router::NavigateOptions::default(),
        );
    });
    // The menu opens on the guardian shown.
    Effect::new(move |_| {
        if open.get() {
            class.set(editor.class.get_untracked());
            body.set(editor.body.get_untracked());
        }
    });
    let toggle = Callback::new(move |()| open.update(|open| *open = !*open));
    view! {
        <Dropdown
            open
            leftward=true
            trigger=move || {
                view! {
                    <ActionButton expanded=open on_press=toggle>
                        "New"
                    </ActionButton>
                }
            }
        >
            <Segmented
                label="Class"
                options=Class::ALL.map(|class| class.label().to_owned()).to_vec()
                selected=Signal::derive(move || index_of(&Class::ALL, class.get()))
                on_select=Callback::new(move |index: usize| {
                    if let Some(choice) = Class::ALL.get(index) {
                        class.set(*choice);
                    }
                })
            />
            <Segmented
                label="Body"
                options=Body::ALL.map(|body| body.label().to_owned()).to_vec()
                selected=Signal::derive(move || index_of(&Body::ALL, body.get()))
                on_select=Callback::new(move |index: usize| {
                    if let Some(choice) = Body::ALL.get(index) {
                        body.set(*choice);
                    }
                })
            />
            <ActionButton kind=ActionKind::Primary on_press=start>
                "Start"
            </ActionButton>
        </Dropdown>
    }
}

/// The slim bar over the stage: new outfit, share and save. A signed-out
/// visitor stores nothing: Share links to the outfit as it stands (see
/// [`crate::link`]), and Save asks to sign in.
#[component]
fn StageBar(editor: Editor, saved: Option<String>, title: Option<String>) -> impl IntoView {
    let Session(session) = expect_context();
    let LikelySignedIn(likely_signed_in) = expect_context();
    // Until the browser has asked who is signed in, the cookie hint says.
    let signed_out = Signal::derive(move || {
        session.with(|me| match me {
            Some(me) => !me.signed_in,
            None => !likely_signed_in,
        })
    });
    // Without Bungie credentials on the server there is nothing to sign in to.
    let sign_in_offered =
        Signal::derive(move || session.with(|me| me.as_ref().is_none_or(|me| me.available)));
    // A saved outfit opened again offers its name for the copy.
    let name = RwSignal::new(title.clone().unwrap_or_default());
    let name_field = NodeRef::<leptos::html::Input>::new();
    let listed = RwSignal::new(false);
    let problems = RwSignal::new(Vec::<String>::new());
    let saving = RwSignal::new(false);
    let copied = RwSignal::new(false);
    let new_open = RwSignal::new(false);
    let wear_open = RwSignal::new(false);
    let save_open = RwSignal::new(false);
    let share_open = RwSignal::new(false);
    let has_link = saved.is_some();
    // A stored outfit shares its own page; any other, the link that holds it.
    let share_href = move || {
        if has_link {
            current_href()
        } else {
            look_href(&editor.payload())
        }
    };
    // What the delete confirmation calls the outfit being shown.
    let shown_name = name.get_untracked();
    let share_text = StoredValue::new(title.map_or_else(
        || "Destiny Fashion Lab".to_owned(),
        |title| format!("{title} — Destiny Fashion Lab"),
    ));
    #[cfg(feature = "hydrate")]
    let navigate = leptos_router::hooks::use_navigate();

    let save = Callback::new(move |()| {
        #[cfg(feature = "hydrate")]
        {
            use crate::api::{SaveError, client};

            let payload = editor.payload();
            let title = name.get_untracked();
            let listed = listed.get_untracked();
            // Taken now, while the scene shows what the author sees (or
            // the showcase stance, for an outfit in the default one).
            let image = crate::stage::capture_preview(editor.preview_pose().as_ref());
            saving.set(true);
            let navigate = navigate.clone();
            leptos::task::spawn_local(async move {
                let result = client::save(&title, &payload, listed, image.as_deref()).await;
                saving.set(false);
                match result {
                    Ok(code) => {
                        problems.set(Vec::new());
                        save_open.set(false);
                        navigate(&format!("/o/{code}"), Default::default());
                    }
                    Err(SaveError::Invalid(errors)) => problems.set(
                        errors
                            .into_iter()
                            .map(|(field, message)| format!("{field} : {message}"))
                            .collect(),
                    ),
                    Err(SaveError::Other(message)) => problems.set(vec![message]),
                }
            });
        }
        #[cfg(not(feature = "hydrate"))]
        let _ = editor;
    });

    let copy = Callback::new(move |()| {
        #[cfg(feature = "hydrate")]
        if let Some(window) = web_sys::window() {
            let _ = window.navigator().clipboard().write_text(&share_href());
            copied.set(true);
        }
    });

    // The browser's share sheet when it has one, else a menu of sites.
    let share = Callback::new(move |()| {
        save_open.set(false);
        #[cfg(feature = "hydrate")]
        if let Some(window) = web_sys::window() {
            use leptos::wasm_bindgen::JsValue;

            let navigator = window.navigator();
            if js_sys::Reflect::has(&navigator, &JsValue::from_str("share")).unwrap_or(false) {
                let data = web_sys::ShareData::new();
                data.set_title(&share_text.get_value());
                data.set_url(&share_href());
                let sheet = wasm_bindgen_futures::JsFuture::from(navigator.share_with_data(&data));
                // Dismissing the sheet rejects the promise: nothing to report.
                leptos::task::spawn_local(async move {
                    let _ = sheet.await;
                });
            } else {
                share_open.update(|open| *open = !*open);
            }
        }
    });

    let toggle_save = Callback::new(move |()| {
        share_open.set(false);
        save_open.update(|open| *open = !*open);
    });
    let share_shown = Signal::derive(move || has_link || signed_out.get());

    // The phone's Actions menu runs the handlers of the buttons it stands
    // for, after closing the other panels: there they all hang from the
    // same corner.
    let close_panels = move || {
        for panel in [new_open, wear_open, save_open, share_open] {
            panel.set(false);
        }
    };
    let actions = vec![
        MenuAction::new(
            "New",
            Callback::new(move |()| {
                close_panels();
                new_open.set(true);
            }),
        ),
        MenuAction::new(
            "Share",
            Callback::new(move |()| {
                close_panels();
                share.run(());
            }),
        )
        .when(share_shown),
        MenuAction::new(
            "Save",
            Callback::new(move |()| {
                close_panels();
                toggle_save.run(());
            }),
        ),
        MenuAction::new(
            "Wear in game",
            Callback::new(move |()| {
                close_panels();
                wear_open.set(true);
            }),
        )
        .when(Signal::derive(move || session.with(can_wear))),
    ];

    // Opening the save popup puts the cursor in the name.
    #[cfg(feature = "hydrate")]
    Effect::new(move |_| {
        if save_open.get()
            && let Some(field) = name_field.get()
        {
            let _ = field.focus();
        }
    });
    view! {
        <div class="fit-top">
            <NewOutfit editor open=new_open/>
            <div class="fit-actions">
                <WearInGame editor saved=saved.clone() open=wear_open/>
                {saved
                    .clone()
                    .map(|code| {
                        view! { <DeleteOutfit code name=shown_name/> }
                    })}
                <Show when=move || share_shown.get()>
                    <Dropdown
                        open=share_open
                        trigger=move || {
                            view! {
                                <ActionButton expanded=share_open on_press=share>
                                    "Share"
                                </ActionButton>
                            }
                        }
                    >
                        {move || {
                            share_open
                                .get()
                                .then(|| {
                                    let href = share_href();
                                    let sites = crate::share::links(&href, &share_text.get_value())
                                        .into_iter()
                                        .map(|site| {
                                            view! {
                                                <Chip href=site.href external=true>
                                                    {site.label}
                                                </Chip>
                                            }
                                        })
                                        .collect_view();
                                    view! {
                                        <ActionButton on_press=copy>
                                            {move || if copied.get() { "Link copied" } else { "Copy link" }}
                                        </ActionButton>
                                        <ChipRow>{sites}</ChipRow>
                                    }
                                })
                        }}
                    </Dropdown>
                </Show>
                <Dropdown
                    open=save_open
                    trigger=move || {
                        view! {
                            <ActionButton
                                kind=ActionKind::Primary
                                expanded=save_open
                                on_press=toggle_save
                            >
                                "Save"
                            </ActionButton>
                        }
                    }
                >
                    {move || {
                        if signed_out.get() {
                            view! {
                                <PageNote kind=NoteKind::Small>
                                    "Saving an outfit to your account, and listing it in the gallery, needs a Bungie sign-in. Share gives a link that holds this look without saving it."
                                </PageNote>
                                {move || {
                                    sign_in_offered
                                        .get()
                                        .then(|| {
                                            view! {
                                                <LinkButton
                                                    href="/auth/bungie"
                                                    kind=ButtonKind::Pill
                                                    external=true
                                                >
                                                    "Sign in with Bungie"
                                                </LinkButton>
                                            }
                                        })
                                }}
                            }
                                .into_any()
                        } else {
                            view! {
                                <input
                                    class="fit-name"
                                    type="text"
                                    maxlength="64"
                                    placeholder="Outfit name"
                                    aria-label="Outfit name"
                                    node_ref=name_field
                                    prop:value=move || name.get()
                                    on:input=move |e| name.set(event_target_value(&e))
                                    on:keydown=move |e| {
                                        if e.key() == "Enter" && !saving.get_untracked()
                                            && !name.get_untracked().trim().is_empty()
                                        {
                                            save.run(());
                                        }
                                    }
                                />
                                <label class="fit-check">
                                    <input
                                        type="checkbox"
                                        prop:checked=move || listed.get()
                                        on:change=move |e| listed.set(event_target_checked(&e))
                                    />
                                    "List in the gallery"
                                </label>
                                <ActionButton
                                    kind=ActionKind::Primary
                                    disabled=Signal::derive(move || {
                                        saving.get() || name.get().trim().is_empty()
                                    })
                                    on_press=save
                                >
                                    {move || if saving.get() { "Saving…" } else { "Save outfit" }}
                                </ActionButton>
                                <Show when=move || name.get().trim().is_empty()>
                                    <PageNote kind=NoteKind::Small>"Name the outfit first."</PageNote>
                                </Show>
                                <ul class="problems">
                                    {move || {
                                        problems
                                            .get()
                                            .into_iter()
                                            .map(|p| view! { <li>{p}</li> })
                                            .collect_view()
                                    }}
                                </ul>
                            }
                                .into_any()
                        }
                    }}
                </Dropdown>
                // The phone's one button for all of the above.
                <div class="fit-phone-actions">
                    <ActionMenu label="Actions" items=actions/>
                </div>
            </div>
        </div>
    }
}

/// What the flyout's title says: "Helmet ornament", "Weapon".
fn picker_title(target: PickerTarget) -> String {
    let place = target.slot.map_or("Weapon", Slot::label);
    if target.kind == Kind::Weapon {
        place.to_owned()
    } else {
        format!("{place} {}", target.kind.label().to_lowercase())
    }
}

/// Catalog search for one slot (`None`: the weapon), as a flyout over the
/// stage; its tabs switch the kind and keep the slot.
#[component]
fn Picker(editor: Editor, place: Option<Slot>) -> impl IntoView {
    let slot = place;
    let kinds: &'static [Kind] = if slot.is_some() {
        &[Kind::Armor, Kind::Ornament, Kind::Shader]
    } else {
        &[Kind::Weapon, Kind::Shader]
    };
    let first = PickerTarget {
        slot,
        kind: kinds[0],
    };
    // Stays on the last target while the flyout closes.
    let target = Memo::new(move |previous: Option<&PickerTarget>| {
        editor.picker.get().or(previous.copied()).unwrap_or(first)
    });
    let text = RwSignal::new(String::new());
    let page = RwSignal::new(1u64);
    let owned: Owned = expect_context();
    let only_owned = RwSignal::new(false);
    // "Owned only" asks the server for what the account owns. If it cannot
    // say (signed out, Bungie down), the list goes back to everything and the
    // toggle goes away.
    let refused = RwSignal::new(false);
    let narrowing = Memo::new(move |_| only_owned.get() && owned.ready() && !refused.get());
    Effect::new(move |_| {
        target.track();
        narrowing.track();
        page.set(1);
    });
    let query = move || CatalogQuery {
        kind: target.get().kind,
        class: editor.class.get(),
        slot,
        text: text.get(),
        page: page.get(),
        owned: narrowing.get(),
    };
    let close = Callback::new(move |()| editor.picker.set(None));
    let current = Memo::new(move |_| chosen(editor, target.get()));

    #[cfg(feature = "hydrate")]
    let results = LocalResource::new(move || {
        let query = query();
        async move {
            match crate::api::client::catalog(query.clone()).await {
                Err(error) if error == crate::api::client::OWNED_REFUSED => {
                    refused.set(true);
                    crate::api::client::catalog(CatalogQuery {
                        owned: false,
                        ..query
                    })
                    .await
                }
                other => other,
            }
        }
    });
    #[cfg(not(feature = "hydrate"))]
    let results = {
        let _ = (query, refused);
        LocalResource::new(|| async { Err::<crate::api::CatalogPage, String>(String::new()) })
    };

    let list = move || {
        results.get().map(|result| match result {
            Err(error) => view! { <PageNote kind=NoteKind::Alert>{error}</PageNote> }.into_any(),
            Ok(found) => {
                let pick = move |hash: Option<u32>| {
                    Callback::new(move |()| editor.choose(target.get_untracked(), hash))
                };
                let kind = target.get_untracked().kind;
                // No ornament is the piece's own look: the game's "Default
                // ornament".
                let caption = if kind == Kind::Ornament
                    || fallback(editor, PickerTarget { slot, kind }).is_some()
                {
                    "Default"
                } else {
                    "None"
                };
                let nothing = (found.page == 1).then_some(move || {
                    view! {
                        <ItemTile
                            name=caption
                            caption=caption
                            placeholder=Some(Placeholder::Clear)
                            selected=current.get().is_none()
                            on_press=pick(None)
                        />
                    }
                });
                let entries = found
                    .items
                    .into_iter()
                    .map(|entry| {
                        let hash = entry.hash;
                        let label = entry.label();
                        let icon = entry.icon.as_deref().map(icon_url);
                        let exotic = entry.exotic;
                        let animated = entry.animated;
                        let note = entry
                            .source
                            .as_ref()
                            .map(|source| format!("Source: {source}"));
                        let name = entry.name;
                        let select = Callback::new(move |()| {
                            editor.labels.update(|labels| {
                                labels.insert(hash, label.clone());
                            });
                            editor.choose(target.get_untracked(), Some(hash));
                        });
                        move || {
                            view! {
                                <ItemTile
                                    name=name.clone()
                                    caption=name.clone()
                                    icon=icon.clone()
                                    exotic
                                    animated
                                    missing=owned.lacks(hash)
                                    note=note.clone()
                                    selected=current.get() == Some(hash)
                                    on_press=select
                                />
                            }
                        }
                    })
                    .collect_view();
                let pages = u32::try_from(found.total_pages.max(1)).unwrap_or(u32::MAX);
                let at = u32::try_from(found.page).unwrap_or(1);
                view! {
                    <div class="fit-grid">{nothing} {entries}</div>
                    <div class="fit-foot">
                        <span>{format!("{} items", found.total_items)}</span>
                        <Pager
                            page=at
                            pages
                            href=Callback::new(|_| "#".to_owned())
                            on_page=Callback::new(move |to: u32| page.set(u64::from(to)))
                        />
                    </div>
                }
                .into_any()
            }
        })
    };

    let tab_names = kinds
        .iter()
        .map(|kind| kind.label().to_owned())
        .collect::<Vec<_>>();
    view! {
        <Flyout
            title=Signal::derive(move || picker_title(target.get()))
            subtitle=Signal::derive(move || {
                let target = target.get();
                chosen(editor, target)
                    .or_else(|| fallback(editor, target))
                    .map(|hash| format!("Equipped: {}", editor.label(hash)))
            })
            lead=move || {
                move || view! { <PickTile editor target=target.get() size=TileSize::Small/> }
            }
            right=slot.is_none()
            on_close=close
        >
            <Segmented
                label="Kind"
                underline=true
                options=tab_names
                selected=Signal::derive(move || {
                    kinds.iter().position(|kind| *kind == target.get().kind).unwrap_or(0)
                })
                on_select=Callback::new(move |index: usize| {
                    if let Some(kind) = kinds.get(index) {
                        editor.picker.set(Some(PickerTarget { slot, kind: *kind }));
                    }
                })
            />
            <SearchBox
                action=""
                placeholder="Search"
                value=""
                wide=true
                on_input=Callback::new(move |value: String| {
                    text.set(value);
                    page.set(1);
                })
            />
            {move || {
                (owned.ready() && !refused.get())
                    .then(|| {
                        view! {
                            <Toggle
                                label="Owned only"
                                on=only_owned
                                on_toggle=Callback::new(move |()| only_owned.update(|on| *on = !*on))
                            />
                        }
                    })
            }}
            <Transition fallback=|| view! { <PageNote kind=NoteKind::Small>"Loading…"</PageNote> }>{list}</Transition>
        </Flyout>
    }
}

/// The address of the page that shows `payload` from its link alone, for
/// sharing an outfit that is not stored.
fn look_href(payload: &crate::outfit::Payload) -> String {
    let path = format!("/look/{}", crate::link::encode(payload));
    #[cfg(feature = "hydrate")]
    {
        format!("{}{path}", crate::api::client::origin())
    }
    #[cfg(not(feature = "hydrate"))]
    {
        path
    }
}

/// The address of the page, for sharing.
fn current_href() -> String {
    #[cfg(feature = "hydrate")]
    {
        web_sys::window()
            .and_then(|window| window.location().href().ok())
            .unwrap_or_default()
    }
    #[cfg(not(feature = "hydrate"))]
    {
        String::new()
    }
}
