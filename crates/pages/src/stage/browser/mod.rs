//! The browser half of the stage: the viewer scene, its assets and its input.

mod animation;
mod assets;
mod cdn;
mod input;
mod items;
mod joint_drag;
mod pose;
mod preview;
mod render;
mod scene;
mod state;
mod view;

pub(crate) use self::{
    animation::set_animation,
    cdn::cdn,
    input::{pointer_down, pointer_move, pointer_up, wheel},
    items::{Learn, Want, evict, is_cached, load, want, want_weapon},
    joint_drag::joint_down,
    pose::{frozen_pose, pose_of, set_pose},
    preview::preview,
    scene::{mount, unmount},
    view::refit,
};
