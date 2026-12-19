mod dim_import;
mod share;

use self::{
    dim_import::DimImport,
    share::{SharePanel, share_href},
};
use super::{
    random::{RandomSettings, Settings, history::RandomHistory},
    slots::NewOutfit,
};
use crate::{
    account::{DeleteOutfit, sign_in::SignInLink},
    editor::wear::{WearInGame, can_wear},
};
use glubus_ui::{
    ActionButton, ActionKind, ActionMenu, BarActions, Dropdown, FloatingBar, Icon, IconAction,
    IconGroup, MenuAction, NoteKind, PageNote, SaveForm,
};
use leptos::prelude::*;
use state::{
    account::{LikelySignedIn, Session},
    outfit::Editor,
    owned::Owned,
};

/// The slim bar over the stage: at the left what replaces the outfit (New, a
/// random look), at the right an Actions menu (share, DIM, wear in game,
/// delete) and Save. A signed-out visitor stores nothing: Share links to the
/// outfit as it stands (see [`state::link`]), and Save asks to sign in.
#[component]
pub(super) fn StageBar(
    editor: Editor,
    saved: Option<String>,
    title: Option<String>,
    random: RwSignal<Settings>,
) -> impl IntoView {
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
    let new_open = RwSignal::new(false);
    let wear_open = RwSignal::new(false);
    // What the outfit can be set on, by character: filled by the panel, read when the entry is pointed at.
    let loadouts_menu = RwSignal::new(Vec::<MenuAction>::new());
    let loadouts_revealed = RwSignal::new(false);
    let save_open = RwSignal::new(false);
    let share_open = RwSignal::new(false);
    let import_open = RwSignal::new(false);
    let delete_open = RwSignal::new(false);
    let mine = RwSignal::new(false);
    let has_link = saved.is_some();
    let share_href = Callback::new(move |()| share_href(editor, has_link));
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
            use state::text::{Action, explain, field_errors};

            let payload = editor.payload();
            let title = name.get_untracked();
            let listed = listed.get_untracked();
            // Taken now, while the scene shows what the author sees (or
            // the showcase stance, for an outfit in the default one).
            let image = crate::stage::capture_preview(editor.preview_pose().as_ref());
            saving.set(true);
            let navigate = navigate.clone();
            leptos::task::spawn_local(async move {
                let result = state::api::save(&title, &payload, listed, image.as_deref()).await;
                saving.set(false);
                match result {
                    Ok(code) => {
                        problems.set(Vec::new());
                        save_open.set(false);
                        navigate(&format!("/o/{code}"), Default::default());
                    }
                    Err(error) => {
                        let fields = field_errors(&error);
                        problems.set(if fields.is_empty() {
                            vec![explain(&error, Action::Save)]
                        } else {
                            fields
                                .into_iter()
                                .map(|(field, message)| format!("{field} : {message}"))
                                .collect()
                        });
                    }
                }
            });
        }
        #[cfg(not(feature = "hydrate"))]
        let _ = editor;
    });

    // DIM in a new tab, holding this look's ornaments and shaders for the armor the player wears.
    let set_in_dim = Callback::new(move |()| {
        #[cfg(feature = "hydrate")]
        if let Some(window) = web_sys::window() {
            let title = name.get_untracked();
            let title = if title.trim().is_empty() {
                "Destiny Fashion Lab"
            } else {
                title.trim()
            };
            let _ = window.open_with_url_and_target(
                &dfl_types::dim::fashion_url(&editor.payload(), title),
                "_blank",
            );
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
                data.set_url(&share_href.run(()));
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

    // The panels at the right all hang from the same corner: one at a time.
    let close_panels = move || {
        for panel in [wear_open, save_open, share_open, import_open] {
            panel.set(false);
        }
    };
    let toggle_save = Callback::new(move |()| {
        let was_open = save_open.get_untracked();
        close_panels();
        save_open.set(!was_open);
    });
    let share_shown = Signal::derive(move || has_link || signed_out.get());

    let rolling = RwSignal::new(false);
    // Filled once hydrated: the server knows nothing of it.
    let history = RwSignal::new(Vec::new());
    let history_open = RwSignal::new(false);
    let settings_open = RwSignal::new(false);
    #[cfg(feature = "hydrate")]
    Effect::new(move |_| history.set(super::random::history::stored()));
    // New, the random settings and the history hang from the same corner:
    // one at a time.
    let corner = [new_open, settings_open, history_open];
    for panel in corner {
        Effect::new(move |_| {
            if panel.get() {
                for other in corner.into_iter().filter(|other| *other != panel) {
                    other.set(false);
                }
            }
        });
    }
    let owned = use_context::<Owned>();
    let random_look = Callback::new(move |()| {
        if super::random::start_rolling(rolling) {
            super::random::random_look(
                editor,
                random.get_untracked(),
                history,
                owned.and_then(Owned::hashes_untracked),
            );
        }
    });
    let import_from_dim = Callback::new(move |()| {
        let was_open = import_open.get_untracked();
        close_panels();
        import_open.set(!was_open);
    });
    let export_to_dim = Callback::new(move |()| {
        close_panels();
        set_in_dim.run(());
    });
    let actions = vec![
        MenuAction::new(
            "Share",
            Callback::new(move |()| {
                close_panels();
                share.run(());
            }),
        )
        .when(share_shown),
        MenuAction::submenu("Set on one of your loadouts", loadouts_menu)
            .on_reveal(Callback::new(move |()| loadouts_revealed.set(true)))
            .when(Signal::derive(move || session.with(can_wear))),
        MenuAction::submenu(
            "DIM",
            Signal::derive(move || {
                // DIM knows Destiny 2 alone: the entry says what stays out.
                let export = if editor.wears_destiny1() {
                    "Export to DIM (Destiny 1 pieces left out)"
                } else {
                    "Export to DIM"
                };
                vec![
                    MenuAction::new("Import from DIM", import_from_dim),
                    MenuAction::new(export, export_to_dim),
                ]
            }),
        ),
        MenuAction::new(
            "Export 3D model (.glb)",
            Callback::new(move |()| {
                close_panels();
                #[cfg(feature = "hydrate")]
                let _ = crate::stage::export_model();
            }),
        ),
        MenuAction::new(
            "Delete",
            Callback::new(move |()| {
                close_panels();
                delete_open.set(true);
            }),
        )
        .when(mine),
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
        <FloatingBar>
            <NewOutfit editor open=new_open/>
            <IconGroup>
                <IconAction label="Random look" which=Icon::Dice on_press=random_look/>
                <RandomSettings editor settings=random open=settings_open/>
            </IconGroup>
            // The other body, the same outfit: the icon is the one it switches to.
            {move || {
                let female = editor.body.get() == dfl_types::outfit::Body::Female;
                view! {
                    <IconAction
                        label=if female { "Switch to the male body" } else { "Switch to the female body" }
                        which=if female { Icon::Mars } else { Icon::Venus }
                        on_press=Callback::new(move |()| {
                            editor
                                .body
                                .set(
                                    if female {
                                        dfl_types::outfit::Body::Male
                                    } else {
                                        dfl_types::outfit::Body::Female
                                    },
                                );
                        })
                    />
                }
            }}
            <RandomHistory editor history open=history_open/>
            <BarActions>
                <ActionMenu label="Actions" items=actions/>
                <WearInGame
                    editor
                    saved=saved.clone()
                    open=wear_open
                    menu=loadouts_menu
                    revealed=loadouts_revealed
                />
                <DimImport editor open=import_open/>
                {saved
                    .clone()
                    .map(|code| {
                        view! { <DeleteOutfit code name=shown_name open=delete_open mine/> }
                    })}
                <SharePanel open=share_open shown=share_shown href=share_href text=share_text/>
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
                                                <SignInLink/>
                                            }
                                        })
                                }}
                            }
                                .into_any()
                        } else {
                            view! {
                                <SaveForm name listed problems saving name_field on_save=save/>
                            }
                                .into_any()
                        }
                    }}
                </Dropdown>
            </BarActions>
        </FloatingBar>
    }
}
