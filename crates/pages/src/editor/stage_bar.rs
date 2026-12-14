use super::slots::NewOutfit;
use crate::{
    editor::wear::{WearInGame, can_wear},
    my_outfits::DeleteOutfit,
};
use glubus_ui::{
    ActionButton, ActionKind, ActionMenu, BarActions, ButtonKind, Chip, ChipRow, Dropdown,
    FloatingBar, LinkButton, MenuAction, NoteKind, PageNote, SaveForm,
};
use leptos::prelude::*;
use state::{
    account::{LikelySignedIn, Session},
    outfit::Editor,
};

/// The slim bar over the stage: new outfit, share and save. A signed-out
/// visitor stores nothing: Share links to the outfit as it stands (see
/// [`state::link`]), and Save asks to sign in.
#[component]
pub(super) fn StageBar(
    editor: Editor,
    saved: Option<String>,
    title: Option<String>,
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
    // A button on phones too, beside the menu: one press away.
    let rolling = RwSignal::new(false);
    let random_look = Callback::new(move |()| {
        if super::random::start_rolling(rolling) {
            super::random::random_look(editor);
        }
    });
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
        <FloatingBar>
            <NewOutfit editor open=new_open/>
            <BarActions phone=move || view! { <ActionMenu label="Actions" items=actions.clone()/> }>
                <ActionButton disabled=rolling on_press=random_look>"Random look"</ActionButton>
                <WearInGame editor saved=saved.clone() open=wear_open/>
                {saved
                    .clone()
                    .map(|code| {
                        view! { <DeleteOutfit code name=shown_name/> }
                    })}
                <Show when=move || share_shown.get()>
                    <Dropdown
                        open=share_open
                        entry=true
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
                                    let sites = crate::editor::share::links(&href, &share_text.get_value())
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
                    entry=true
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

/// The address of the page that shows `payload` from its link alone, for
/// sharing an outfit that is not stored.
fn look_href(payload: &dfl_types::outfit::Payload) -> String {
    let path = format!("/look/{}", state::link::encode(payload));
    #[cfg(feature = "hydrate")]
    {
        format!("{}{path}", state::api::origin())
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
