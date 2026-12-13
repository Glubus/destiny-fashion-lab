//! The guardian skeleton, `destiny_player_skeleton.js` from the Destiny 1
//! CDN (port of tgxm-loader's `parseSkeleton.js`). Armor vertices name
//! its bones by index.

mod bone;
mod file;
mod tree;

pub use self::{bone::Bone, tree::Skeleton};
