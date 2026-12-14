//! Portraits of the guardians on `/loadouts`: each card's outfit drawn in a
//! stance picked from its hash (a preset pose or a frame of an emote), one
//! after the other, by ONE offscreen scene (browsers cap live WebGL contexts,
//! so never one per card). The same scene makes the preview of a loadout
//! shared from its card.
//!
//! The browser side takes the items from the editor's stage (`stage::browser`:
//! same cache, same CDN client), keeps each finished picture in the Cache API
//! under a key made of the outfit and [`RENDER_VERSION`], and lets go of the
//! scene when the queue runs dry or the page is left.

use glubus_ui::{Portrait, ShareState};
use leptos::prelude::*;

use crate::outfit::Payload;
use crate::{motion::Animation, pose::Preset};

/// Bump when what a render looks like changes (camera, pose, size, lights):
/// the pictures kept by earlier versions are never shown again.
#[cfg(any(feature = "hydrate", test))]
const RENDER_VERSION: u32 = 3;
/// How much farther than the stage's default camera a portrait stands: the
/// default frames a wide picture, and at 3:4 the held weapon left it.
#[cfg(feature = "hydrate")]
const PORTRAIT_ZOOM: f32 = 1.22;

/// Pixels of a portrait: 3:4, twice the size a card shows.
#[cfg(feature = "hydrate")]
const PORTRAIT_SIZE: (u32, u32) = (480, 640);

/// The portrait of the guardian wearing `payload`, `Pending` until the
/// browser has made or found it. Call it where the card is made: the picture
/// is forgotten (and its render skipped, if not started) with the card.
#[must_use]
pub fn portrait(payload: &Payload) -> Signal<Portrait> {
    #[cfg(feature = "hydrate")]
    {
        let out = RwSignal::new(Portrait::Pending);
        let id = browser::request(payload.clone(), out);
        on_cleanup(move || browser::forget(id));
        out.into()
    }
    #[cfg(not(feature = "hydrate"))]
    {
        let _ = payload;
        Signal::stored(Portrait::Pending)
    }
}

/// A card's share button: what it calls and what it shows.
pub struct Sharing {
    pub press: Callback<()>,
    pub state: Signal<ShareState>,
}

/// The share button of a card for `payload`, named `name` when saved: the
/// first press saves it as an unlisted outfit (once per browser) and shares
/// its link, the next ones share it again.
#[must_use]
pub fn sharing(name: &str, payload: &Payload) -> Sharing {
    #[cfg(feature = "hydrate")]
    {
        let state = RwSignal::new(ShareState::Idle);
        let (name, payload) = (name.to_owned(), payload.clone());
        Sharing {
            press: Callback::new(move |()| browser::share(name.clone(), payload.clone(), state)),
            state: state.into(),
        }
    }
    #[cfg(not(feature = "hydrate"))]
    {
        let _ = (name, payload);
        Sharing {
            press: Callback::new(|()| {}),
            state: Signal::stored(ShareState::Idle),
        }
    }
}

/// Stops the renders and frees the scene and the pictures: the page that
/// asked for them is gone.
pub fn stop() {
    #[cfg(feature = "hydrate")]
    browser::stop();
}

/// What a render of `payload` is kept under: the render version, then a hash
/// of the outfit (so a loadout whose fashion changed has a new key).
#[cfg(any(feature = "hydrate", test))]
fn cache_key(payload: &Payload) -> String {
    format!("{}{:016x}", key_prefix(), outfit_hash(payload))
}

fn outfit_hash(payload: &Payload) -> u64 {
    let outfit = serde_json::to_string(payload).expect("an outfit is JSON");
    fnv1a(outfit.as_bytes())
}

/// How the guardian stands in a render.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Stance {
    /// The outfit's own pose.
    Own,
    Preset(Preset),
    /// A frame of an emote, as a share of the clip's duration. The weapon
    /// is not held.
    Emote(Animation, f32),
}

#[cfg(any(feature = "hydrate", test))]
impl Stance {
    fn holds_weapon(self) -> bool {
        !matches!(self, Self::Emote(..))
    }
}

impl Stance {
    /// What names the stance in an address (`/editor?stance=`): the preset's
    /// key or the emote's id; `None` for the outfit's own pose, which the
    /// editor has from the outfit.
    #[must_use]
    pub fn token(self) -> Option<&'static str> {
        match self {
            Self::Own => None,
            Self::Preset(preset) => Some(preset.key()),
            Self::Emote(animation, _) => Some(animation.id()),
        }
    }

    /// The stance a [`token`](Self::token) names, `None` for any other word.
    #[must_use]
    pub fn from_token(token: &str) -> Option<Self> {
        PRESETS
            .into_iter()
            .find(|preset| preset.key() == token)
            .map(Self::Preset)
            .or_else(|| Animation::find(token).map(|a| Self::Emote(a, OWN_ANIMATION_SHARE)))
    }
}

/// The token of the stance `payload`'s portrait stands in, for the card's
/// link: the editor opens the outfit in that stance.
#[must_use]
pub fn stance_token(payload: &Payload) -> Option<&'static str> {
    stance_of(payload).token()
}

/// The static stances in the draw.
const PRESETS: [Preset; 4] = [
    Preset::Presenting,
    Preset::HandOnHip,
    Preset::CrossedLegs,
    Preset::Relaxed,
];

/// Emotes and the share of their clip that shows the guardian well (the
/// frames picked for the Pose tab's figures).
const EMOTES: [(&str, f32); 10] = [
    ("wave", 2.0 / 6.0),
    ("thumbs_up", 3.0 / 6.0),
    ("cheer", 1.0 / 6.0),
    ("praise", 3.0 / 6.0),
    ("jazz_hands", 4.0 / 6.0),
    ("shrug", 2.0 / 6.0),
    ("dance", 2.0 / 6.0),
    ("mix_it_up", 1.0 / 6.0),
    ("kick_dance", 1.0 / 6.0),
    ("toe_tap", 2.0 / 6.0),
];

/// Where an outfit's own animation is caught.
const OWN_ANIMATION_SHARE: f32 = 0.4;

/// The stance of `payload`'s portrait: its own animation or pose when it
/// has one, else one of the draw, fixed by the outfit's hash (so a loadout
/// always stands the same, and loadouts differ).
fn stance_of(payload: &Payload) -> Stance {
    stance_for(payload, outfit_hash(payload))
}

fn stance_for(payload: &Payload, hash: u64) -> Stance {
    if let Some(animation) = payload.animation.as_deref().and_then(Animation::find) {
        return Stance::Emote(animation, OWN_ANIMATION_SHARE);
    }
    if payload.pose.is_some() {
        return Stance::Own;
    }
    let total = (PRESETS.len() + EMOTES.len()) as u64;
    let pick = ((hash ^ (hash >> 32)) % total) as usize;
    match pick.checked_sub(PRESETS.len()) {
        None => Stance::Preset(PRESETS[pick]),
        Some(emote) => {
            let (id, share) = EMOTES[emote];
            Animation::find(id).map_or(Stance::Preset(Preset::SHOWCASE), |animation| {
                Stance::Emote(animation, share)
            })
        }
    }
}

#[cfg(any(feature = "hydrate", test))]
fn key_prefix() -> String {
    format!("r{RENDER_VERSION}-")
}

/// FNV-1a, 64 bits: the same on every build, unlike `DefaultHasher`.
fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// The kept pictures to delete, from their addresses (oldest first, the key
/// is the last path segment): those of another render version, then the
/// oldest ones beyond `max`.
#[cfg(any(feature = "hydrate", test))]
fn stale_entries(urls: &[String], max: usize) -> Vec<&str> {
    let prefix = key_prefix();
    let (current, old): (Vec<&str>, Vec<&str>) = urls.iter().map(String::as_str).partition(|url| {
        url.rsplit('/')
            .next()
            .is_some_and(|key| key.starts_with(&prefix))
    });
    let excess = current.len().saturating_sub(max);
    old.into_iter()
        .chain(current.into_iter().take(excess))
        .collect()
}

/// Renders waiting their turn: by the order they were asked in (the page
/// order of the cards), whatever order they arrive in, and one render for
/// every item that wants the same key.
#[cfg(any(feature = "hydrate", test))]
struct Queue<T> {
    entries: Vec<Entry<T>>,
}

#[cfg(any(feature = "hydrate", test))]
struct Entry<T> {
    order: u64,
    key: String,
    item: T,
}

#[cfg(any(feature = "hydrate", test))]
impl<T> Queue<T> {
    const fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    fn push(&mut self, order: u64, key: String, item: T) {
        let at = self.entries.partition_point(|entry| entry.order <= order);
        self.entries.insert(at, Entry { order, key, item });
    }

    /// Drops the items `gone` names.
    fn remove(&mut self, gone: impl Fn(&T) -> bool) {
        self.entries.retain(|entry| !gone(&entry.item));
    }

    #[cfg(feature = "hydrate")]
    fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The key that is first in line, with every item waiting for it.
    fn pop(&mut self) -> Option<(String, Vec<T>)> {
        let key = self.entries.first()?.key.clone();
        let (taken, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut self.entries)
            .into_iter()
            .partition(|entry| entry.key == key);
        self.entries = kept;
        Some((key, taken.into_iter().map(|entry| entry.item).collect()))
    }
}

#[cfg(feature = "hydrate")]
mod browser {
    use std::{
        cell::RefCell,
        collections::{HashMap, HashSet, VecDeque, hash_map::Entry},
        rc::Rc,
    };

    use glubus_ui::Portrait;
    use js_sys::Promise;
    use leptos::{
        prelude::*,
        task::spawn_local,
        wasm_bindgen::{Clamped, JsCast, JsValue},
    };
    use viewer::{Clip, Rig, Scene, Skeleton};
    use wasm_bindgen_futures::JsFuture;
    use web_sys::{Blob, CanvasRenderingContext2d, HtmlCanvasElement, ImageData};

    use super::{PORTRAIT_SIZE, PORTRAIT_ZOOM, Queue, ShareState, Stance, cache_key, stance_of};
    use crate::{
        api::{SaveError, client},
        motion::Animation,
        outfit::{Body, Payload, Slot, SlotPick, WeaponPick},
        pose::PoseAngles,
        stage::browser::{Learn, Want, cdn, evict, is_cached, load, pose_of},
    };

    /// Size of the preview saved with a shared outfit, as the server wants it.
    const PREVIEW_SIZE: (u32, u32) = (1200, 630);
    /// How long "Link copied" stays on the button, in milliseconds.
    const COPIED_MS: u64 = 2_000;
    /// How long a failure stays on the card, in milliseconds.
    const FAILED_MS: u64 = 7_000;

    /// Pause after each render, for the page to answer the user.
    const YIELD_MS: i32 = 30;
    /// WebP quality of a portrait, 0 to 1.
    const QUALITY: f64 = 0.88;
    /// Decoded items the renders may keep in the stage's cache (an item is
    /// tens of megabytes decoded): the oldest go first.
    const ITEM_BUDGET: usize = 24;

    /// A card waiting for its portrait.
    struct Ticket {
        id: u64,
        payload: Payload,
        out: RwSignal<Portrait>,
    }

    /// Everything one visit to the page holds; [`stop`] resets it.
    struct Session {
        /// Changes when the page is left: work begun before is dropped.
        epoch: u64,
        next_id: u64,
        /// Cards still on the page.
        live: HashSet<u64>,
        queue: Queue<Ticket>,
        /// A render task is running.
        running: bool,
        /// Blob addresses of the pictures at hand, by key.
        done: HashMap<String, String>,
        renderer: Option<Renderer>,
        skeleton: Option<Skeleton>,
        /// Emote clips downloaded this visit, by animation id.
        clips: HashMap<&'static str, Rc<Clip>>,
        /// Items the renders put in the stage's cache, oldest first.
        kept: VecDeque<(u32, Body)>,
    }

    impl Session {
        fn new() -> Self {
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

        fn current(&self, epoch: u64) -> bool {
            self.epoch == epoch
        }
    }

    thread_local! {
        static SESSION: RefCell<Session> = RefCell::new(Session::new());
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
        for (hash, body) in old.kept {
            evict(hash, body);
        }
        if let Some(renderer) = old.renderer {
            renderer.release();
        }
    }

    fn revoke(url: &str) {
        let _ = web_sys::Url::revoke_object_url(url);
    }

    /// How a press on a share button ended.
    enum Outcome {
        /// The link is on the clipboard.
        Copied,
        /// The share sheet took it (or was dismissed).
        Shared,
        /// The page was left meanwhile: nothing more to do or to show.
        Left,
        Failed(String),
    }

    /// Shares `payload`'s loadout: saves it as an unlisted outfit unless this
    /// browser did already, then hands its link to the share sheet or the
    /// clipboard. `state` follows; a card that is gone is left alone.
    pub fn share(name: String, payload: Payload, state: RwSignal<ShareState>) {
        if state.get_untracked() == ShareState::Working {
            return;
        }
        state.set(ShareState::Working);
        let epoch = SESSION.with_borrow(|session| session.epoch);
        spawn_local(async move {
            let (next, reset_after) = match run_share(&name, &payload, epoch).await {
                Outcome::Copied => (ShareState::Copied, COPIED_MS),
                Outcome::Shared => (ShareState::Idle, 0),
                Outcome::Left => return,
                Outcome::Failed(message) => (ShareState::Failed(message), FAILED_MS),
            };
            state.try_set(next.clone());
            if reset_after > 0 {
                set_timeout(
                    move || {
                        state.try_update(|now| {
                            if *now == next {
                                *now = ShareState::Idle;
                            }
                        });
                    },
                    std::time::Duration::from_millis(reset_after),
                );
            }
        });
    }

    fn page_left(epoch: u64) -> bool {
        !SESSION.with_borrow(|session| session.current(epoch))
    }

    async fn run_share(name: &str, payload: &Payload, epoch: u64) -> Outcome {
        let key = cache_key(payload);
        let code = match shared_code(&key) {
            Some(code) => code,
            None => {
                // The preview is a nicety: an outfit whose models do not
                // load can still be shared.
                let image = preview(payload, epoch).await.ok().flatten();
                if page_left(epoch) {
                    return Outcome::Left;
                }
                let name = if name.trim().is_empty() {
                    "Loadout"
                } else {
                    name
                };
                match client::save(name, payload, false, image.as_deref()).await {
                    Ok(code) => {
                        remember_code(&key, &code);
                        code
                    }
                    Err(SaveError::Invalid(errors)) => {
                        return Outcome::Failed(
                            errors
                                .into_iter()
                                .map(|(field, message)| format!("{field}: {message}"))
                                .collect::<Vec<_>>()
                                .join(", "),
                        );
                    }
                    Err(SaveError::Other(message)) => return Outcome::Failed(message),
                }
            }
        };
        if page_left(epoch) {
            return Outcome::Left;
        }
        deliver(&format!("{}/o/{code}", client::origin()), name).await
    }

    /// The share sheet when the browser has one, else the clipboard.
    async fn deliver(link: &str, title: &str) -> Outcome {
        let navigator = window().navigator();
        if js_sys::Reflect::has(&navigator, &JsValue::from_str("share")).unwrap_or(false) {
            let data = web_sys::ShareData::new();
            data.set_title(title);
            data.set_url(link);
            match JsFuture::from(navigator.share_with_data(&data)).await {
                Ok(_) => return Outcome::Shared,
                // Dismissing the sheet rejects the promise: nothing to report.
                Err(error) if is_abort(&error) => return Outcome::Shared,
                // Else (a browser that wants a fresher press, say) copy.
                Err(_) => {}
            }
        }
        match JsFuture::from(navigator.clipboard().write_text(link)).await {
            Ok(_) => Outcome::Copied,
            Err(_) => Outcome::Failed(format!("Could not copy the link: {link}")),
        }
    }

    fn is_abort(error: &JsValue) -> bool {
        js_sys::Reflect::get(error, &JsValue::from_str("name"))
            .ok()
            .and_then(|name| name.as_string())
            .is_some_and(|name| name == "AbortError")
    }

    /// The preview of the loadout as the gallery frames it, a base64 WebP
    /// as the save request wants it; `None` when the browser cannot encode
    /// WebP. The scene goes back if no portrait is waiting for it.
    async fn preview(payload: &Payload, epoch: u64) -> Result<Option<String>, String> {
        let drawn = pixels(payload, Frame::Gallery, epoch).await;
        release_if_idle();
        let canvas = paint(&drawn?, PREVIEW_SIZE)?;
        let url = canvas
            .to_data_url_with_type_and_encoder_options("image/webp", &JsValue::from_f64(QUALITY))
            .map_err(describe)?;
        // A browser that cannot encode WebP answers with a PNG.
        Ok(url
            .strip_prefix("data:image/webp;base64,")
            .map(str::to_owned))
    }

    /// Lets the scene go when no render is queued or running.
    fn release_if_idle() {
        SESSION.with_borrow_mut(|session| {
            if !session.running
                && session.queue.is_empty()
                && let Some(renderer) = session.renderer.take()
            {
                renderer.release();
            }
        });
    }

    fn storage() -> Option<web_sys::Storage> {
        window().local_storage().ok().flatten()
    }

    fn storage_key(key: &str) -> String {
        format!("share:{key}")
    }

    /// The code this browser saved the loadout under before.
    fn shared_code(key: &str) -> Option<String> {
        storage()?.get_item(&storage_key(key)).ok().flatten()
    }

    fn remember_code(key: &str, code: &str) {
        if let Some(storage) = storage() {
            let _ = storage.set_item(&storage_key(key), code);
        }
    }

    /// Renders the queue, one outfit at a time, until it is dry or the page
    /// is left.
    async fn work(epoch: u64) {
        loop {
            let next = SESSION.with_borrow_mut(|session| {
                if !session.current(epoch) {
                    return None;
                }
                let next = session.queue.pop();
                if next.is_none() {
                    session.running = false;
                    // Nothing more to draw: the scene's GPU memory and its
                    // context go back.
                    if let Some(renderer) = session.renderer.take() {
                        renderer.release();
                    }
                }
                next
            });
            let Some((key, tickets)) = next else {
                return;
            };
            let made = made(&key, &tickets[0].payload, epoch).await;
            if !SESSION.with_borrow(|session| session.current(epoch)) {
                return;
            }
            for ticket in tickets {
                // A failure leaves the quiet placeholder: the icon row says
                // what the loadout wears.
                ticket.out.try_set(match &made {
                    Ok(url) => Portrait::Ready(url.clone()),
                    Err(_) => Portrait::Missing,
                });
            }
            sleep(YIELD_MS).await;
        }
    }

    /// The blob address of the portrait under `key`, made now unless done.
    async fn made(key: &str, payload: &Payload, epoch: u64) -> Result<String, String> {
        if let Some(url) = SESSION.with_borrow(|session| session.done.get(key).cloned()) {
            return Ok(url);
        }
        let pixels = pixels(payload, Frame::Portrait, epoch).await?;
        let blob = encode_blob(&pixels).await?;
        store::put(key, &blob);
        let url = web_sys::Url::create_object_url_with_blob(&blob).map_err(describe)?;
        let current = SESSION.with_borrow_mut(|session| {
            let current = session.current(epoch);
            if current {
                session.done.insert(key.to_owned(), url.clone());
            }
            current
        });
        if current {
            Ok(url)
        } else {
            revoke(&url);
            Err("the page was left".to_owned())
        }
    }

    /// How a picture is framed.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Frame {
        /// A card's portrait: 3:4, standing back so the weapon stays in.
        Portrait,
        /// The gallery's preview: the stage's own framing.
        Gallery,
    }

    impl Frame {
        fn size(self) -> (u32, u32) {
            match self {
                Self::Portrait => PORTRAIT_SIZE,
                Self::Gallery => PREVIEW_SIZE,
            }
        }
    }

    /// Draws the guardian of `payload` in its stance in the shared scene:
    /// RGBA rows of `frame`'s size.
    async fn pixels(payload: &Payload, frame: Frame, epoch: u64) -> Result<Vec<u8>, String> {
        let stance = stance_of(payload);
        let body = payload.body;
        let armor = Slot::ALL.map(|slot| {
            let pick = payload.slots.get(&slot).map(SlotPick::from);
            Want::slot(
                pick.unwrap_or_default(),
                payload.class.default_armor(slot),
                body,
            )
        });
        // An emote has no hand for the weapon: it stays out.
        let held = stance.holds_weapon().then(|| {
            Want::weapon(
                payload
                    .weapon
                    .as_ref()
                    .map_or_else(WeaponPick::default, WeaponPick::from),
                body,
            )
        });
        remember(armor.iter().chain(&held));
        let skeleton = skeleton(epoch).await?;
        let rig = rig_of(stance, payload, &skeleton, epoch).await?;
        // The names are the editor's business.
        let learn: Learn = Rc::new(|_, _| {});
        let (armor, held) = futures_util::future::try_join(
            futures_util::future::try_join_all(armor.map(|want| load(want, learn.clone()))),
            async {
                match held {
                    Some(want) => load(want, learn.clone()).await.map(Some),
                    None => Ok(None),
                }
            },
        )
        .await?;
        SESSION.with_borrow_mut(|session| {
            if !session.current(epoch) {
                return Err("the page was left".to_owned());
            }
            let renderer = match session.renderer.take() {
                Some(renderer) => renderer,
                None => Renderer::new()?,
            };
            Ok(session
                .renderer
                .insert(renderer)
                .draw(&armor, held.as_ref(), &rig, frame))
        })
    }

    /// The skeleton in `stance`.
    async fn rig_of(
        stance: Stance,
        payload: &Payload,
        skeleton: &Skeleton,
        epoch: u64,
    ) -> Result<Rig, String> {
        let angles = match stance {
            Stance::Own => payload.pose.clone().unwrap_or_default(),
            Stance::Preset(preset) => PoseAngles::preset(preset),
            Stance::Emote(animation, share) => {
                let clip = clip(animation, skeleton, epoch).await?;
                return Ok(Rig::animated(skeleton, &clip.at(share * clip.duration())));
            }
        };
        Ok(Rig::new(skeleton, &pose_of(&angles)))
    }

    /// An emote's frames, downloaded once per visit.
    async fn clip(
        animation: Animation,
        skeleton: &Skeleton,
        epoch: u64,
    ) -> Result<Rc<Clip>, String> {
        if let Some(known) =
            SESSION.with_borrow(|session| session.clips.get(animation.id()).cloned())
        {
            return Ok(known);
        }
        let clip = Rc::new(
            cdn()
                .animation(animation.clip(), skeleton)
                .await
                .map_err(|e| e.to_string())?,
        );
        SESSION.with_borrow_mut(|session| {
            if session.current(epoch) {
                session.clips.insert(animation.id(), clip.clone());
            }
        });
        Ok(clip)
    }

    /// The skeleton, downloaded once per visit.
    async fn skeleton(epoch: u64) -> Result<Skeleton, String> {
        if let Some(known) = SESSION.with_borrow(|session| session.skeleton.clone()) {
            return Ok(known);
        }
        let skeleton = cdn().skeleton().await.map_err(|e| e.to_string())?;
        SESSION.with_borrow_mut(|session| {
            if session.current(epoch) {
                session.skeleton = Some(skeleton.clone());
            }
        });
        Ok(skeleton)
    }

    /// Notes the items a render is about to use as the most recent, and
    /// evicts the oldest beyond [`ITEM_BUDGET`] from the stage's cache. Items
    /// the editor had decoded already are left alone.
    fn remember<'a>(wants: impl Iterator<Item = &'a Want>) {
        SESSION.with_borrow_mut(|session| {
            for item in wants.flat_map(|want| want.items()) {
                if let Some(at) = session.kept.iter().position(|kept| *kept == item) {
                    session.kept.remove(at);
                    session.kept.push_back(item);
                } else if !is_cached(item.0, item.1) {
                    session.kept.push_back(item);
                }
            }
            while session.kept.len() > ITEM_BUDGET {
                if let Some((hash, body)) = session.kept.pop_front() {
                    evict(hash, body);
                }
            }
        });
    }

    /// The one offscreen scene: a canvas that is never in the page.
    struct Renderer {
        scene: Scene,
        canvas: HtmlCanvasElement,
        /// The camera stands back by [`PORTRAIT_ZOOM`].
        back: bool,
    }

    type Loaded = (Rc<viewer::LoadedItem>, Option<Rc<viewer::LoadedItem>>);

    impl Renderer {
        fn new() -> Result<Self, String> {
            let canvas = new_canvas()?;
            let scene =
                Scene::from_canvas(&canvas, viewer::Quality::Full).map_err(|e| e.to_string())?;
            Ok(Self {
                scene,
                canvas,
                back: false,
            })
        }

        /// The guardian in `rig`, wearing `armor` (in slot order) and
        /// holding `held` if given, as RGBA rows framed as `frame` says.
        fn draw(
            &mut self,
            armor: &[Loaded],
            held: Option<&Loaded>,
            rig: &Rig,
            frame: Frame,
        ) -> Vec<u8> {
            let back = frame == Frame::Portrait;
            if back != self.back {
                self.scene.zoom(if back {
                    PORTRAIT_ZOOM
                } else {
                    1.0 / PORTRAIT_ZOOM
                });
                self.back = back;
            }
            for (index, (model, shader)) in armor.iter().enumerate() {
                self.scene
                    .set_slot(index, Some(model.as_ref()), shader.as_deref());
            }
            self.scene.set_weapon(
                held.map(|held| held.0.as_ref()),
                held.and_then(|held| held.1.as_deref()),
            );
            self.scene.set_pose(Some(rig));
            let (width, height) = frame.size();
            self.scene.snapshot(width, height)
        }

        /// Frees the GPU resources and asks the browser to drop the context
        /// now, not when the canvas is collected.
        fn release(self) {
            let Self { scene, canvas, .. } = self;
            drop(scene);
            let context = canvas
                .get_context("webgl2")
                .ok()
                .flatten()
                .and_then(|context| context.dyn_into::<web_sys::WebGl2RenderingContext>().ok());
            if let Some(context) = context
                && let Ok(Some(extension)) = context.get_extension("WEBGL_lose_context")
            {
                extension
                    .unchecked_into::<web_sys::WebglLoseContext>()
                    .lose_context();
            }
        }
    }

    fn new_canvas() -> Result<HtmlCanvasElement, String> {
        document()
            .create_element("canvas")
            .map_err(describe)?
            .dyn_into()
            .map_err(|_| "not a canvas".to_owned())
    }

    /// `pixels` drawn on a scratch 2D canvas of `size`.
    fn paint(pixels: &[u8], (width, height): (u32, u32)) -> Result<HtmlCanvasElement, String> {
        let canvas = new_canvas()?;
        canvas.set_width(width);
        canvas.set_height(height);
        let context: CanvasRenderingContext2d = canvas
            .get_context("2d")
            .map_err(describe)?
            .ok_or("no 2D context")?
            .dyn_into()
            .map_err(|_| "not a 2D context".to_owned())?;
        let image = ImageData::new_with_u8_clamped_array_and_sh(Clamped(pixels), width, height)
            .map_err(describe)?;
        context.put_image_data(&image, 0.0, 0.0).map_err(describe)?;
        Ok(canvas)
    }

    /// A portrait as a WebP (a PNG in a browser that cannot encode WebP).
    async fn encode_blob(pixels: &[u8]) -> Result<Blob, String> {
        let canvas = paint(pixels, PORTRAIT_SIZE)?;
        let blob = Promise::new(&mut |resolve, _| {
            let _ = canvas.to_blob_with_type_and_encoder_options(
                &resolve,
                "image/webp",
                &JsValue::from_f64(QUALITY),
            );
        });
        JsFuture::from(blob)
            .await
            .ok()
            .and_then(|blob| blob.dyn_into().ok())
            .ok_or_else(|| "the picture could not be encoded".to_owned())
    }

    async fn sleep(ms: i32) {
        let done = Promise::new(&mut |resolve, _| {
            let _ = window().set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, ms);
        });
        let _ = JsFuture::from(done).await;
    }

    fn describe(error: JsValue) -> String {
        error.as_string().unwrap_or_else(|| format!("{error:?}"))
    }

    /// The portraits kept in the browser (Cache API) between visits. Every
    /// failure (private browsing, quota) only costs the render.
    mod store {
        use js_sys::Array;
        use leptos::{prelude::*, task::spawn_local, wasm_bindgen::JsCast};
        use wasm_bindgen_futures::JsFuture;
        use web_sys::{Blob, Cache, Request, Response};

        use super::super::stale_entries;

        const CACHE_NAME: &str = "dfl-loadout-renders";
        /// Pictures kept, oldest dropped first (about 30 KB each).
        const MAX_ENTRIES: usize = 240;

        /// Where a picture lives in the cache: no request is ever made to it.
        fn address(key: &str) -> String {
            format!("/loadout-render/{key}")
        }

        async fn open() -> Option<Cache> {
            let caches = window().caches().ok()?;
            JsFuture::from(caches.open(CACHE_NAME))
                .await
                .ok()?
                .dyn_into()
                .ok()
        }

        /// A blob address for the picture under `key`, if kept.
        pub async fn get(key: &str) -> Option<String> {
            let cache = open().await?;
            let found = JsFuture::from(cache.match_with_str(&address(key)))
                .await
                .ok()?;
            let response: Response = found.dyn_into().ok()?;
            let blob: Blob = JsFuture::from(response.blob().ok()?)
                .await
                .ok()?
                .dyn_into()
                .ok()?;
            web_sys::Url::create_object_url_with_blob(&blob).ok()
        }

        /// Keeps `blob` under `key`, in the background.
        pub fn put(key: &str, blob: &Blob) {
            let (address, blob) = (address(key), blob.clone());
            spawn_local(async move {
                let Some(cache) = open().await else {
                    return;
                };
                let Ok(response) = Response::new_with_opt_blob(Some(&blob)) else {
                    return;
                };
                if JsFuture::from(cache.put_with_str(&address, &response))
                    .await
                    .is_ok()
                {
                    prune(&cache).await;
                }
            });
        }

        /// Deletes what an older render version left and what is past the
        /// limit.
        async fn prune(cache: &Cache) {
            let Ok(keys) = JsFuture::from(cache.keys()).await else {
                return;
            };
            let urls: Vec<String> = Array::from(&keys)
                .iter()
                .filter_map(|request| request.dyn_into::<Request>().ok())
                .map(|request| request.url())
                .collect();
            for url in stale_entries(&urls, MAX_ENTRIES) {
                let _ = JsFuture::from(cache.delete_with_str(url)).await;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn outfit(json: &str) -> Payload {
        serde_json::from_str(json).expect("valid payload")
    }

    const BASE: &str =
        r#"{"v":1,"class":"titan","body":"female","slots":{"helmet":{"item":1,"shader":9}}}"#;

    #[test]
    fn the_same_outfit_has_the_same_key() {
        let key = cache_key(&outfit(BASE));
        assert_eq!(key, cache_key(&outfit(BASE)));
        assert!(key.starts_with(&key_prefix()));
        // 64 bits of hash after the version.
        assert_eq!(key.len(), key_prefix().len() + 16);
    }

    #[test]
    fn a_changed_fashion_has_a_new_key() {
        let key = cache_key(&outfit(BASE));
        for changed in [
            r#"{"v":1,"class":"titan","body":"female","slots":{"helmet":{"item":1,"shader":10}}}"#,
            r#"{"v":1,"class":"titan","body":"female","slots":{"helmet":{"item":1,"shader":9,"ornament":4}}}"#,
            r#"{"v":1,"class":"titan","body":"male","slots":{"helmet":{"item":1,"shader":9}}}"#,
            r#"{"v":1,"class":"hunter","body":"female","slots":{"helmet":{"item":1,"shader":9}}}"#,
            r#"{"v":1,"class":"titan","body":"female","slots":{"helmet":{"item":1,"shader":9}},"weapon":{"item":5}}"#,
        ] {
            assert_ne!(key, cache_key(&outfit(changed)), "{changed}");
        }
    }

    #[test]
    fn the_hash_is_fnv_1a() {
        // Published test vectors of 64-bit FNV-1a.
        assert_eq!(fnv1a(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv1a(b"a"), 0xaf63_dc4c_8601_ec8c);
        assert_eq!(fnv1a(b"foobar"), 0x8594_4171_f739_67e8);
    }

    #[test]
    fn renders_come_out_in_page_order_whatever_the_arrival_order() {
        let mut queue = Queue::new();
        queue.push(3, "c".to_owned(), "card 3");
        queue.push(1, "a".to_owned(), "card 1");
        queue.push(2, "b".to_owned(), "card 2");
        let mut order = Vec::new();
        while let Some((key, _)) = queue.pop() {
            order.push(key);
        }
        assert_eq!(order, ["a", "b", "c"]);
    }

    #[test]
    fn cards_with_the_same_outfit_share_a_render() {
        let mut queue = Queue::new();
        queue.push(1, "a".to_owned(), "card 1");
        queue.push(2, "b".to_owned(), "card 2");
        queue.push(3, "a".to_owned(), "card 3");
        assert_eq!(
            queue.pop(),
            Some(("a".to_owned(), vec!["card 1", "card 3"]))
        );
        assert_eq!(queue.pop(), Some(("b".to_owned(), vec!["card 2"])));
        assert_eq!(queue.pop(), None);
    }

    #[test]
    fn a_card_that_left_is_not_rendered_for() {
        let mut queue = Queue::new();
        queue.push(1, "a".to_owned(), 1);
        queue.push(2, "b".to_owned(), 2);
        queue.push(3, "a".to_owned(), 3);
        queue.remove(|id| *id == 1);
        assert_eq!(queue.pop(), Some(("b".to_owned(), vec![2])));
        queue.remove(|id| *id == 3);
        assert_eq!(queue.pop(), None);
    }

    /// The outfits of a page: the same look but for the weapon.
    fn outfits(count: u32) -> Vec<Payload> {
        (1..=count)
            .map(|weapon| {
                outfit(&format!(
                    r#"{{"v":1,"class":"titan","body":"female","slots":{{"helmet":{{"item":1}}}},"weapon":{{"item":{weapon}}}}}"#
                ))
            })
            .collect()
    }

    #[test]
    fn every_listed_emote_exists() {
        for (id, share) in EMOTES {
            assert!(Animation::find(id).is_some(), "{id}");
            assert!((0.0..1.0).contains(&share), "{id}");
        }
    }

    #[test]
    fn a_stance_survives_the_trip_through_the_address() {
        let mut stances: Vec<Stance> = PRESETS.map(Stance::Preset).to_vec();
        stances.extend(EMOTES.iter().map(|(id, _)| {
            Stance::Emote(Animation::find(id).expect("listed"), OWN_ANIMATION_SHARE)
        }));
        for stance in stances {
            let token = stance.token().expect("a drawn stance has a token");
            assert_eq!(Stance::from_token(token), Some(stance), "{token}");
        }
        // The card's link carries the token of the portrait it shows.
        for outfit in outfits(60) {
            let token = stance_token(&outfit).expect("drawn");
            let back = Stance::from_token(token).expect("known");
            assert_eq!(back.token(), Some(token));
            assert_eq!(
                matches!(back, Stance::Emote(..)),
                !stance_of(&outfit).holds_weapon()
            );
        }
        assert_eq!(Stance::Own.token(), None);
        assert_eq!(Stance::from_token("reset"), None);
        assert_eq!(Stance::from_token("nope"), None);
    }

    #[test]
    fn a_loadout_always_stands_the_same() {
        let outfit = outfit(BASE);
        assert_eq!(stance_of(&outfit), stance_of(&outfit.clone()));
    }

    #[test]
    fn loadouts_are_spread_over_every_stance() {
        let mut seen = Vec::new();
        for outfit in outfits(400) {
            let stance = stance_of(&outfit);
            if !seen.contains(&stance) {
                seen.push(stance);
            }
        }
        let listed = PRESETS.len() + EMOTES.len();
        assert_eq!(seen.len(), listed, "{seen:?}");
        // The weapon is held in a preset only.
        let held = seen.iter().filter(|stance| stance.holds_weapon()).count();
        assert_eq!(held, PRESETS.len());
    }

    #[test]
    fn the_outfits_own_pose_or_animation_wins() {
        let posed =
            outfit(r#"{"v":1,"class":"titan","body":"male","slots":{},"pose":{"spine":[0,0,5]}}"#);
        assert_eq!(stance_of(&posed), Stance::Own);
        let animated = outfit(
            r#"{"v":1,"class":"titan","body":"male","slots":{},"pose":{"spine":[0,0,5]},"animation":"wave"}"#,
        );
        let wave = Animation::find("wave").expect("wave");
        assert_eq!(
            stance_of(&animated),
            Stance::Emote(wave, OWN_ANIMATION_SHARE)
        );
        // An animation this site does not know is no animation.
        let unknown =
            outfit(r#"{"v":1,"class":"titan","body":"male","slots":{},"animation":"nope"}"#);
        assert_eq!(
            stance_of(&unknown),
            stance_for(&unknown, outfit_hash(&unknown))
        );
        assert_ne!(stance_of(&unknown), Stance::Own);
    }

    #[test]
    fn pruning_drops_other_versions_then_the_oldest() {
        let current = key_prefix();
        let urls: Vec<String> = [
            "https://x/loadout-render/r0-aaaa".to_owned(),
            format!("https://x/loadout-render/{current}1"),
            format!("https://x/loadout-render/{current}2"),
            format!("https://x/loadout-render/{current}3"),
        ]
        .into();
        assert_eq!(stale_entries(&urls, 3), [urls[0].as_str()]);
        assert_eq!(
            stale_entries(&urls, 2),
            [urls[0].as_str(), urls[1].as_str()]
        );
        assert!(stale_entries(&urls[1..], 3).is_empty());
    }
}
