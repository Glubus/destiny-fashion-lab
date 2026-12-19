//! The 3D canvas. Server side it is an empty `<canvas>`; in the browser it
//! holds a [`viewer::Scene`] fed by the editor's slots.

mod component;
mod input;
#[cfg(any(feature = "hydrate", test))]
mod overlay;
#[cfg(any(feature = "hydrate", test))]
mod touch;

#[cfg(feature = "hydrate")]
pub(crate) mod browser;

pub use self::component::Stage;

/// Loading state shown over the canvas.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StageStatus {
    pub loading: usize,
    pub error: Option<String>,
}

/// Screen positions of the joints, as fractions of the canvas from its
/// top-left corner; `None` when not shown.
type Markers = Vec<Option<[f32; 2]>>;

/// The stage as a 1200×630 WebP (the size of `og:image`), base64 encoded
/// for the save request, the guardian in `pose` if given (else as shown);
/// `None` when there is no 3D scene or the browser cannot encode WebP.
#[cfg(feature = "hydrate")]
pub fn capture_preview(pose: Option<&dfl_types::pose::PoseAngles>) -> Option<String> {
    browser::preview(pose)
}

/// The pose of the frame on the stage, to carry on from it by hand.
#[cfg(feature = "hydrate")]
pub fn frozen_pose() -> Option<dfl_types::pose::PoseAngles> {
    browser::frozen_pose()
}

/// Saves what is on the stage as a 3D model (`.glb`) through the browser's
/// download; `false` when there is nothing to save yet.
#[cfg(feature = "hydrate")]
pub fn export_model() -> bool {
    browser::export_model()
}
