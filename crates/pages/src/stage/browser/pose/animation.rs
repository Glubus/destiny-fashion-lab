use crate::stage::StageStatus;
use crate::stage::browser::pose::apply_pose;
use crate::stage::browser::state::{CDN_CLIENT, CLIPS, PLAYBACK, RIGGING};
use dfl_types::motion::Animation;
use leptos::{prelude::*, task::spawn_local};
use std::rc::Rc;
use viewer::Clip;

/// Asks for `wanted` to play (`None`: the editor's pose), moving or
/// holding its frame. Loads the clip unless it is in or on its way;
/// meanwhile the animation on the guardian goes on, so that it does not
/// stop dead for the download.
pub fn set_animation(wanted: Option<Animation>, playing: bool, status: RwSignal<StageStatus>) {
    let mut missing = None;
    PLAYBACK.with_borrow_mut(|playback| {
        playback.settle(js_sys::Date::now());
        if playback.wanted != wanted {
            let cached = wanted.and_then(|a| CLIPS.with_borrow(|clips| clips.get(a.id()).cloned()));
            if cached.is_none() {
                missing = wanted;
            }
            // Only an animation already moving keeps going until the
            // next one is in; from the pose, or back to it, the switch
            // is at once.
            if cached.is_some() || wanted.is_none() || playback.wanted.is_none() {
                playback.clip = cached;
                playback.position = 0.0;
            }
            playback.wanted = wanted;
        }
        playback.playing = playing;
    });
    if let Some(animation) = missing {
        load_clip(animation, status);
    }
    apply_pose();
}

fn load_clip(animation: Animation, status: RwSignal<StageStatus>) {
    status.update(|s| s.loading += 1);
    spawn_local(async move {
        let loaded = fetch_clip(animation).await;
        status.update(|s| s.loading -= 1);
        match loaded {
            Ok(clip) => {
                let clip = Rc::new(clip);
                CLIPS.with_borrow_mut(|clips| clips.insert(animation.id(), clip.clone()));
                PLAYBACK.with_borrow_mut(|playback| {
                    if playback.wanted == Some(animation) {
                        playback.settle(js_sys::Date::now());
                        playback.position = 0.0;
                        playback.clip = Some(clip);
                    }
                });
                apply_pose();
            }
            Err(error) => {
                status.update(|s| {
                    s.error = Some(format!("{} unavailable: {error}", animation.label()))
                });
            }
        }
    });
}

/// The clip, made for the skeleton: the one in use, else downloaded
/// (the browser keeps it, so asking again is cheap).
async fn fetch_clip(animation: Animation) -> Result<Clip, viewer::Error> {
    let cdn = CDN_CLIENT.with(Clone::clone);
    let known = RIGGING.with_borrow(|rigging| rigging.as_ref().map(|r| r.skeleton.clone()));
    let skeleton = match known {
        Some(skeleton) => skeleton,
        None => cdn.skeleton().await?,
    };
    cdn.animation(animation.clip(), &skeleton).await
}
