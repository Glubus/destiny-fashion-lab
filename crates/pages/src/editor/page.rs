//! `/editor`: a blank outfit, of a class and a body when the editor's "New"
//! asks for them (`/editor?class=<class>&body=<body>`, and `&game=destiny1`
//! for one in the class's Destiny 1 set), or one imported from a character
//! (`/editor?import=<id>`, which the account menu links to), or from one of
//! its in-game loadouts (`/editor?import=<id>&loadout=<slot>`, `any` for the id
//! of whichever character has that slot), the guardian
//! or a DIM loadout link (`/editor?dim=<link>`), the guardian
//! in the stance the loadouts page showed (`&stance=<token>`, see
//! [`Stance`]): a pose, or an emote that plays.

use glubus_ui::Loading;
use leptos::prelude::*;
use leptos_meta::{Meta, Title};
use leptos_router::hooks::use_query_map;

use dfl_types::game::Game;
use dfl_types::outfit::{Body, Class};
use dfl_types::pose::PoseAngles;
use state::{account, api, outfit::Editor};

use crate::{editor::EditorView, thumbnails::Stance};

#[component]
pub fn EditorPage() -> impl IntoView {
    let editor = Editor::new(None);
    let query = use_query_map().get_untracked();
    if let Some(class) = query.get("class").as_deref().and_then(Class::parse) {
        editor.class.set(class);
    }
    if let Some(body) = query.get("body").as_deref().and_then(Body::parse) {
        editor.body.set(body);
    }
    if query.get("game").as_deref().and_then(Game::parse) == Some(Game::Destiny1) {
        editor.dress_new(Game::Destiny1);
    }
    if let Some(id) = query.get("import") {
        let loadout = query.get("loadout").and_then(|slot| slot.parse().ok());
        // Before the import, which leaves the pose and the animation alone
        // unless the outfit has its own.
        match query
            .get("stance")
            .and_then(|token| Stance::from_token(&token))
        {
            Some(Stance::Preset(preset)) => editor.pose.set(PoseAngles::preset(preset)),
            Some(Stance::Emote(animation, _)) => {
                editor.animation.set(Some(animation));
                editor.playing.set(true);
            }
            Some(Stance::Own) | None => {}
        }
        let account::ImportNotice(notice) = expect_context();
        // Once, after hydration: the import needs the browser's cookie.
        Effect::new(move |_| account::import(editor, id.clone(), loadout, notice));
    }
    // A DIM loadout link in `dim` (what the DIM extension's "Export to D2FL" sends).
    if let Some(link) = query.get("dim") {
        let account::ImportNotice(notice) = expect_context();
        Effect::new(move |_| {
            #[cfg(feature = "hydrate")]
            {
                let link = link.clone();
                notice.set(account::Notice::Busy);
                leptos::task::spawn_local(async move {
                    match api::import_dim(link).await {
                        Ok(imported) => {
                            editor.load(&imported.payload);
                            notice.set(account::Notice::Imported(imported.skipped));
                        }
                        Err(message) => notice.set(account::Notice::Failed(message)),
                    }
                });
            }
            #[cfg(not(feature = "hydrate"))]
            let _ = (&link, notice);
        });
    }
    // The first HTML names what the guardian wears, so the page reads right
    // before its script runs and wherever the 3D stage cannot. The browser
    // that hydrates it reads the answer the server gave.
    let shown = untrack(|| editor.shown());
    let known = Resource::new(|| (), move |()| api::labels(shown.clone()));
    view! {
        <Title text="Editor — Destiny Fashion Lab"/>
        <Meta property="og:title" content="Destiny Fashion Lab"/>
        <Meta
            property="og:description"
            content="Destiny 2 3D fitting room: armor, ornaments and shaders."
        />
        <Suspense fallback=|| view! { <Loading/> }>
            {move || Suspend::new(async move {
                let known = known.await;
                editor.labels.update(|labels| labels.extend(known));
                view! { <EditorView editor saved=None/> }
            })}
        </Suspense>
    }
}
