//! The browser half of the portraits: a queue of cards, ONE offscreen scene
//! that draws them, and the Cache API that keeps the pictures.

mod pixels;
mod session;
mod share;
mod store;
mod worker;

pub(super) use self::{
    session::{forget, request, stop},
    share::share,
};
