//! What the pages share: the outfit and the pose, the calls to the server and
//! what they answer, who is signed in, what they own and saved. No routes and
//! no layout: a page is in `pages`.

pub mod account;
pub mod api;
// Until the server's docs name `dfl_types::motion` itself.
pub use dfl_types::motion;
pub mod link;
pub mod outfit;
pub mod owned;
pub mod saved;
