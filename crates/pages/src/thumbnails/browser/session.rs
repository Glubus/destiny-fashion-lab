use super::pixels::Renderer;
use super::store;
use super::worker::work;
use crate::stage::browser::evict;
use crate::thumbnails::{cache::cache_key, queue::Queue};
use dfl_types::game::ItemId;
use dfl_types::outfit::{Body, Payload};
use glubus_ui::Portrait;
use leptos::{prelude::*, task::spawn_local};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet, VecDeque, hash_map::Entry},
    rc::Rc,
};
use viewer::{Clip, Skeleton};

/// Decoded items the renders may keep in the stage's cache (an item is
/// tens of megabytes decoded): the oldest go first.
pub(super) const ITEM_BUDGET: usize = 24;

/// A card waiting for its portrait.
pub(super) struct Ticket {
    pub(super) id: u64,
    pub(super) payload: Payload,
    pub(super) out: RwSignal<Portrait>,
}

/// Everything one visit to the page holds; [`stop`] resets it.
pub(super) struct Session {
    /// Changes when the page is left: work begun before is dropped.
    pub(super) epoch: u64,
    pub(super) next_id: u64,
    /// Cards still on the page.
    pub(super) live: HashSet<u64>,
    pub(super) queue: Queue<Ticket>,
    /// A render task is running.
    pub(super) running: bool,
    /// Blob addresses of the pictures at hand, by key.
    pub(super) done: HashMap<String, String>,
    pub(super) renderer: Option<Renderer>,
    pub(super) skeleton: Option<Skeleton>,
    /// Emote clips downloaded this visit, by animation id.
    pub(super) clips: HashMap<&'static str, Rc<Clip>>,
    /// Items the renders put in the stage's cache, oldest first.
    pub(super) kept: VecDeque<(ItemId, Body)>,
}

impl Session {
    pub(super) fn new() -> Self {
        Self {
            epoch: 0,
            next_id: 0,
            live: HashSet::new(),
            queue: Queue::new(),
            running: false,
            done: HashMap::new(),
            renderer: None,
            skeleton: None,
            clips: HashMap::new(),
            kept: VecDeque::new(),
        }
    }

    pub(super) fn current(&self, epoch: u64) -> bool {
        self.epoch == epoch
    }
}

thread_local! {
    pub(super) static SESSION: RefCell<Session> = RefCell::new(Session::new());
}

/// Asks for the portrait of `payload`, to be set in `out`; its number
/// says which card it is, for [`forget`].
pub fn request(payload: Payload, out: RwSignal<Portrait>) -> u64 {
    let key = cache_key(&payload);
    let (id, epoch, shown) = SESSION.with_borrow_mut(|session| {
        session.next_id += 1;
        session.live.insert(session.next_id);
        (
            session.next_id,
            session.epoch,
            session.done.get(&key).cloned(),
        )
    });
    if let Some(url) = shown {
        out.try_set(Portrait::Ready(url));
        return id;
    }
    spawn_local(async move {
        let kept = store::get(&key).await;
        let wanted = SESSION.with_borrow(|s| s.current(epoch) && s.live.contains(&id));
        if !wanted {
            if let Some(url) = kept {
                revoke(&url);
            }
            return;
        }
        match kept {
            Some(url) => {
                let url = SESSION.with_borrow_mut(|s| match s.done.entry(key) {
                    Entry::Occupied(known) => {
                        revoke(&url);
                        known.get().clone()
                    }
                    Entry::Vacant(free) => free.insert(url).clone(),
                });
                out.try_set(Portrait::Ready(url));
            }
            None => {
                let start = SESSION.with_borrow_mut(|s| {
                    // The card's number is its place in the page.
                    s.queue.push(id, key, Ticket { id, payload, out });
                    !std::mem::replace(&mut s.running, true)
                });
                if start {
                    spawn_local(work(epoch));
                }
            }
        }
    });
    id
}

/// The card is gone: its render is skipped if it has not begun.
pub fn forget(id: u64) {
    SESSION.with_borrow_mut(|session| {
        session.live.remove(&id);
        session.queue.remove(|ticket| ticket.id == id);
    });
}

/// Ends the visit: drops the queue and the pictures, frees the scene and
/// the items the renders decoded. Tasks in flight notice and quit.
pub fn stop() {
    let old = SESSION.replace(Session::new());
    SESSION.with_borrow_mut(|session| session.epoch = old.epoch + 1);
    for url in old.done.values() {
        revoke(url);
    }
    for (id, body) in old.kept {
        evict(id, body);
    }
    if let Some(renderer) = old.renderer {
        renderer.release();
    }
}

pub(super) fn revoke(url: &str) {
    let _ = web_sys::Url::revoke_object_url(url);
}

/// Lets the scene go when no render is queued or running.
pub(super) fn release_if_idle() {
    SESSION.with_borrow_mut(|session| {
        if !session.running
            && session.queue.is_empty()
            && let Some(renderer) = session.renderer.take()
        {
            renderer.release();
        }
    });
}
