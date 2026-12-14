use super::pixels::{Frame, describe, encode_blob, pixels, sleep};
use super::session::{SESSION, revoke};
use super::store;
use crate::core::outfit::Payload;
use glubus_ui::Portrait;
use leptos::prelude::*;

/// Pause after each render, for the page to answer the user.
const YIELD_MS: i32 = 30;

/// Renders the queue, one outfit at a time, until it is dry or the page
/// is left.
pub(super) async fn work(epoch: u64) {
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
