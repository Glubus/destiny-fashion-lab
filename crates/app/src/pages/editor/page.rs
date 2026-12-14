//! `/editor`: a blank outfit, of a class and a body when the editor's "New"
//! asks for them (`/editor?class=<class>&body=<body>`), or one imported from a character
//! (`/editor?import=<id>`, which the account menu links to), or from one of
//! its in-game loadouts (`/editor?import=<id>&loadout=<slot>`), the guardian
//! in the stance the loadouts page showed (`&stance=<token>`, see
//! [`Stance`]): a pose, or an emote that plays.

use leptos::prelude::*;
use leptos_meta::{Meta, Title};
use leptos_router::hooks::use_query_map;

use crate::{
    core::account,
    core::outfit::{Body, Class, Editor},
    core::pose::PoseAngles,
    pages::editor::EditorView,
    pages::thumbnails::Stance,
};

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
    view! {
        <Title text="Editor — Destiny Fashion Lab"/>
        <Meta property="og:title" content="Destiny Fashion Lab"/>
        <Meta
            property="og:description"
            content="Destiny 2 3D fitting room: armor, ornaments and shaders."
        />
        <EditorView editor saved=None/>
    }
}
