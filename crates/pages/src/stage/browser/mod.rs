//! The browser half of the stage: the viewer scene, its assets and its input.

mod assets;
mod input;
mod pose;
mod scene;
mod state;

pub(crate) use self::{
    assets::{
        cdn::cdn,
        items::{Learn, Want, evict, is_cached, load, want, want_weapon},
    },
    input::{joint_drag::joint_down, pointer_down, pointer_move, pointer_up, wheel},
    pose::{
        animation::set_animation, export::export_model, frozen_pose, pose_of, preview::preview,
        set_pose,
    },
    scene::{mount, unmount, view::refit},
};
