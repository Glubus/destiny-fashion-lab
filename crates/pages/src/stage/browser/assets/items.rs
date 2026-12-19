use crate::stage::StageStatus;
use crate::stage::browser::scene::render::redraw;
use crate::stage::browser::state::{CACHE, CDN_CLIENT, PENDING, viewer_body, with_state};
use dfl_types::game::ItemId;
use dfl_types::outfit::{Body, Label, SlotPick, WeaponPick};
use leptos::{prelude::*, task::spawn_local};
use state::outfit::Editor;
use std::rc::Rc;
use viewer::LoadedItem;

/// What a slot or the hand shows: for a slot, the ornament's model when
/// set, else the item's, dyed by the shader; the class's default armor
/// when empty.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Want {
    pub(in crate::stage::browser) model: ItemId,
    pub(in crate::stage::browser) shader: Option<ItemId>,
    pub(in crate::stage::browser) body: Body,
}

impl Want {
    /// What `pick` shows in a slot whose empty look is `default` armor
    /// (Destiny 2's).
    pub fn slot(pick: SlotPick, default: u32, body: Body) -> Self {
        match pick.item {
            Some(item) => Self {
                model: pick.id(pick.ornament.unwrap_or(item)),
                shader: pick.shader.map(|hash| pick.id(hash)),
                body,
            },
            None => Self {
                model: ItemId::destiny2(default),
                shader: None,
                body,
            },
        }
    }

    /// What the hand holds.
    pub fn weapon(pick: WeaponPick, body: Body) -> Self {
        Self {
            model: ItemId::destiny2(pick.model()),
            shader: pick.shader.map(ItemId::destiny2),
            body,
        }
    }

    /// The cache keys of the items this loads: the model, then the shader.
    pub fn items(self) -> impl Iterator<Item = (ItemId, Body)> {
        std::iter::once(self.model)
            .chain(self.shader)
            .map(move |id| (id, self.body))
    }
}

/// Hands a loaded entry's name to the editor.
pub type Learn = Rc<dyn Fn(ItemId, Label)>;

fn learner(editor: Editor) -> Learn {
    Rc::new(move |id, label| {
        editor.labels.update(|labels| {
            labels.insert(id, label);
        });
    })
}

/// The model and the shader of `want`, if both are decoded and kept.
pub(in crate::stage::browser) fn cached(
    want: Want,
) -> Option<(Rc<LoadedItem>, Option<Rc<LoadedItem>>)> {
    CACHE.with_borrow(|cache| {
        let model = cache.get(&(want.model, want.body))?.1.clone();
        let shader = match want.shader {
            Some(id) => Some(cache.get(&(id, want.body))?.1.clone()),
            None => None,
        };
        Some((model, shader))
    })
}

/// Puts `pick` in the guardian's hand, loading it for `body` unless
/// already asked for.
pub fn want_weapon(pick: WeaponPick, body: Body, editor: Editor, status: RwSignal<StageStatus>) {
    let want = Want::weapon(pick, body);
    let mut changed = false;
    with_state(|state| {
        if state.weapon != Some(want) {
            state.weapon = Some(want);
            changed = true;
        }
    });
    if !changed {
        return;
    }
    status.update(|s| s.loading += 1);
    spawn_local(async move {
        let loaded = load(want, learner(editor)).await;
        status.update(|s| s.loading -= 1);
        match loaded {
            Ok((weapon, shader)) => {
                with_state(|state| {
                    if state.weapon == Some(want) {
                        state.scene.set_weapon(Some(&weapon), shader.as_deref());
                    }
                });
                redraw();
                crate::stage::browser::scene::view::refit();
            }
            Err(error) => status.update(|s| s.error = Some(error)),
        }
    });
}

/// Asks for `pick` in slot `index`, `default` armor when it is empty;
/// loads what it needs unless it is already shown or on its way.
pub fn want(
    index: usize,
    pick: SlotPick,
    default: u32,
    body: Body,
    editor: Editor,
    status: RwSignal<StageStatus>,
) {
    let want = Want::slot(pick, default, body);
    let mut changed = false;
    with_state(|state| {
        if state.wanted[index] != Some(want) {
            state.wanted[index] = Some(want);
            changed = true;
        }
    });
    if !changed {
        return;
    }
    status.update(|s| {
        s.loading += 1;
        s.error = None;
    });
    spawn_local(async move {
        let loaded = load(want, learner(editor)).await;
        status.update(|s| s.loading -= 1);
        match loaded {
            Ok((model, shader)) => {
                with_state(|state| {
                    if state.wanted[index] == Some(want) {
                        state.scene.set_slot(index, Some(&model), shader.as_deref());
                    }
                });
                redraw();
                crate::stage::browser::scene::view::refit();
            }
            Err(error) => status.update(|s| s.error = Some(error)),
        }
    });
}

/// The model and the shader of `want`, loaded; `learn` hears the names.
pub async fn load(
    want: Want,
    learn: Learn,
) -> Result<(Rc<LoadedItem>, Option<Rc<LoadedItem>>), String> {
    // Both downloads at once: an item and its shader share no file.
    let shader = async {
        match want.shader {
            Some(id) => load_item(id, want.body, learn.clone()).await.map(Some),
            None => Ok(None),
        }
    };
    futures_util::future::try_join(load_item(want.model, want.body, learn.clone()), shader).await
}

/// Whether the item is decoded and kept.
pub fn is_cached(id: ItemId, body: Body) -> bool {
    CACHE.with_borrow(|cache| cache.contains_key(&(id, body)))
}

/// Forgets a decoded item (a scene that has it keeps its own copy, the
/// next one to ask loads it again).
pub fn evict(id: ItemId, body: Body) {
    CACHE.with_borrow_mut(|cache| cache.remove(&(id, body)));
}

async fn load_item(id: ItemId, body: Body, learn: Learn) -> Result<Rc<LoadedItem>, String> {
    if let Some((label, item)) = CACHE.with_borrow(|cache| cache.get(&(id, body)).cloned()) {
        learn(id, label);
        return Ok(item);
    }
    let pending = PENDING.with_borrow_mut(|pending| {
        pending
            .entry((id, body))
            .or_insert_with(|| {
                use futures_util::FutureExt;
                let cdn = CDN_CLIENT.with(Clone::clone);
                let learn = learn.clone();
                async move {
                    let (label, item) = state::api::item(id)
                        .await
                        .map_err(|error| state::text::explain(&error, state::text::Action::Item))?;
                    // The name shows while the files download.
                    learn(id, label.clone());
                    let loaded = cdn
                        .load(&item, viewer_body(body))
                        .await
                        .map_err(|e| e.to_string())?;
                    Ok((label, Rc::new(loaded)))
                }
                .boxed_local()
                .shared()
            })
            .clone()
    });
    let loaded = pending.await;
    PENDING.with_borrow_mut(|pending| pending.remove(&(id, body)));
    let (label, loaded) = loaded?;
    learn(id, label.clone());
    CACHE.with_borrow_mut(|cache| cache.insert((id, body), (label, loaded.clone())));
    Ok(loaded)
}
