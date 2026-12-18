//! The camera: orbiting a target, and shifting the image on the canvas.

use three_d::{
    AxisAlignedBoundingBox, Camera, ColorMapping, InnerSpace, Mat4, ToneMapping, Vec3, Viewer,
    Viewport, degrees, vec3,
};

/// Vertical field of view of the camera, in degrees.
pub(super) const FIELD_OF_VIEW_DEGREES: f32 = 35.0;

/// Camera orbiting a target point.
#[derive(Debug, Clone, Copy)]
pub(super) struct Orbit {
    yaw: f32,
    pitch: f32,
    distance: f32,
    pub(super) target: Vec3,
}

impl Orbit {
    const MIN_DISTANCE: f32 = 0.5;
    const MAX_DISTANCE: f32 = 8.0;
    const MAX_PITCH: f32 = 1.4;
    const RADIANS_PER_PIXEL: f32 = 0.01;
    const UP: Vec3 = vec3(0.0, 1.0, 0.0);

    fn eye(&self) -> Vec3 {
        let (sin_yaw, cos_yaw) = self.yaw.sin_cos();
        let (sin_pitch, cos_pitch) = self.pitch.sin_cos();
        self.target + vec3(cos_pitch * sin_yaw, sin_pitch, cos_pitch * cos_yaw) * self.distance
    }

    /// A camera at the orbit, with a 1 × 1 viewport.
    pub(super) fn camera(&self) -> Camera {
        Camera::new_perspective(
            Viewport::new_at_origo(1, 1),
            self.eye(),
            self.target,
            Self::UP,
            degrees(FIELD_OF_VIEW_DEGREES),
            0.05,
            50.0,
        )
    }

    /// Moves `camera` to the orbit.
    pub(super) fn aim(&self, camera: &mut Camera) {
        camera.set_view(self.eye(), self.target, Self::UP);
    }

    /// Rotates by a drag of `dx`, `dy` pixels.
    pub(super) fn drag(&mut self, dx: f32, dy: f32) {
        self.yaw -= dx * Self::RADIANS_PER_PIXEL;
        self.pitch =
            (self.pitch + dy * Self::RADIANS_PER_PIXEL).clamp(-Self::MAX_PITCH, Self::MAX_PITCH);
    }

    /// Moves closer (`factor` < 1) or farther (> 1).
    pub(super) fn zoom(&mut self, factor: f32) {
        self.distance = (self.distance * factor).clamp(Self::MIN_DISTANCE, Self::MAX_DISTANCE);
    }

    /// Moves closer or farther like [`Self::zoom`], and shifts the target so
    /// that `focus` (a point on the plane through the target facing the
    /// camera) stays where it is on screen.
    pub(super) fn zoom_toward(&mut self, factor: f32, focus: Vec3) {
        let before = self.distance;
        self.zoom(factor);
        let applied = self.distance / before;
        self.target += (focus - self.target) * (1.0 - applied);
    }

    /// Points at the middle of `aabb`, far enough to see all of it.
    pub(super) fn fit(&mut self, aabb: &AxisAlignedBoundingBox) {
        let radius = aabb.size().magnitude() / 2.0;
        let half_fov = FIELD_OF_VIEW_DEGREES.to_radians() / 2.0;
        self.target = aabb.center();
        self.distance =
            (radius / half_fov.sin() * 1.1).clamp(Self::MIN_DISTANCE, Self::MAX_DISTANCE);
    }
}

impl Default for Orbit {
    /// Facing a standing guardian, whole body in view.
    fn default() -> Self {
        Self {
            yaw: 0.0,
            pitch: 0.1,
            distance: 3.2,
            target: vec3(0.0, 1.0, 0.0),
        }
    }
}

/// Moves the image inside the canvas with the camera where the user left
/// it: `offset` is where the camera's own top-left corner lands, as
/// fractions of the canvas from its top-left corner (x right, y down),
/// and `scale` is how much smaller the image is than the camera's.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewShift {
    /// Where the camera's own top-left corner lands, as fractions of the
    /// canvas.
    pub offset: [f32; 2],
    /// How much smaller the image is than the camera's.
    pub scale: f32,
}

impl ViewShift {
    /// The camera's own framing.
    pub const NONE: Self = Self {
        offset: [0.0, 0.0],
        scale: 1.0,
    };

    /// Air left around `content` when it has to shrink, as a fraction of
    /// the free room.
    const AIR: f32 = 0.96;

    /// The shift that centers `content` (x, y, width, height, as fractions
    /// of the canvas from its top-left corner) in `free` (same), shrunk
    /// whole into it when it is larger.
    #[must_use]
    pub fn framing(content: [f32; 4], free: [f32; 4]) -> Self {
        let [cx, cy, width, height] = content;
        let [fx, fy, free_width, free_height] = free;
        if width <= 0.0 || height <= 0.0 || free_width <= 0.0 || free_height <= 0.0 {
            return Self::NONE;
        }
        let fit = (free_width / width).min(free_height / height).min(1.0);
        let scale = if fit < 1.0 { fit * Self::AIR } else { 1.0 };
        let center = [cx + width / 2.0, cy + height / 2.0];
        let free_center = [fx + free_width / 2.0, fy + free_height / 2.0];
        Self {
            offset: [
                free_center[0] - scale * center[0],
                free_center[1] - scale * center[1],
            ],
            scale,
        }
    }

    /// The shift `progress` of the way (0 to 1) from `self` toward `to`.
    #[must_use]
    pub fn lerp(self, to: Self, progress: f32) -> Self {
        if progress <= 0.0 {
            return self;
        }
        if progress >= 1.0 {
            return to;
        }
        Self {
            offset: [
                self.offset[0] + (to.offset[0] - self.offset[0]) * progress,
                self.offset[1] + (to.offset[1] - self.offset[1]) * progress,
            ],
            scale: self.scale + (to.scale - self.scale) * progress,
        }
    }

    /// `projection` moved as this shift says.
    pub(super) fn shifted(self, projection: Mat4) -> Mat4 {
        let [x, y] = self.offset;
        let scale = self.scale;
        // The canvas goes down, the projection up: the vertical offset flips.
        let translate = vec3(2.0 * x + scale - 1.0, 1.0 - scale - 2.0 * y, 0.0);
        Mat4::from_translation(translate)
            * Mat4::from_nonuniform_scale(scale, scale, 1.0)
            * projection
    }
}

/// The camera with a [`ViewShift`] applied to its projection.
pub(super) struct ShiftedViewer<'a> {
    camera: &'a Camera,
    projection: Mat4,
}

impl<'a> ShiftedViewer<'a> {
    pub(super) fn new(camera: &'a Camera, view: ViewShift) -> Self {
        Self {
            camera,
            projection: view.shifted(camera.projection()),
        }
    }
}

impl Viewer for ShiftedViewer<'_> {
    fn position(&self) -> Vec3 {
        self.camera.position()
    }

    fn view(&self) -> Mat4 {
        self.camera.view()
    }

    fn projection(&self) -> Mat4 {
        self.projection
    }

    fn viewport(&self) -> Viewport {
        self.camera.viewport()
    }

    fn z_near(&self) -> f32 {
        self.camera.z_near()
    }

    fn z_far(&self) -> f32 {
        self.camera.z_far()
    }

    fn color_mapping(&self) -> ColorMapping {
        self.camera.color_mapping()
    }

    fn tone_mapping(&self) -> ToneMapping {
        self.camera.tone_mapping()
    }
}

#[cfg(test)]
mod tests {
    use three_d::SquareMatrix;

    use super::*;

    /// Where a shift puts a uv of the camera's image on the canvas (uv
    /// bottom up, as the projection sees it).
    fn image_of(view: ViewShift, uv: [f32; 2]) -> [f32; 2] {
        let clip = view.shifted(Mat4::identity())
            * three_d::vec4(2.0 * uv[0] - 1.0, 2.0 * uv[1] - 1.0, 0.0, 1.0);
        [(clip.x + 1.0) / 2.0, (clip.y + 1.0) / 2.0]
    }

    #[test]
    fn a_view_shift_moves_the_image_as_much_as_it_says() {
        let view = ViewShift {
            offset: [0.1, 0.2],
            scale: 0.5,
        };
        let shown = image_of(view, [0.3, 0.7]);
        assert!((shown[0] - (0.5 * 0.3 + 0.1)).abs() < 1e-6);
        // The canvas measures y down, the projection up.
        let screen_y = 0.5 * (1.0 - 0.7) + 0.2;
        assert!((1.0 - shown[1] - screen_y).abs() < 1e-6);
    }

    #[test]
    fn zooming_toward_a_point_keeps_it_where_it_is_on_screen() {
        let mut orbit = Orbit::default();
        orbit.drag(40.0, -25.0);
        // A point on the plane through the target facing the camera.
        let camera = orbit.camera();
        let right = camera.right_direction();
        let focus = orbit.target + right * 0.3 + camera.up() * 0.2;
        let at = |orbit: &Orbit| orbit.camera().uv_coordinates_at_position(focus);
        let before = at(&orbit);
        orbit.zoom_toward(0.5, focus);
        let after = at(&orbit);
        assert!((before.u - after.u).abs() < 1e-4 && (before.v - after.v).abs() < 1e-4);
        assert!((orbit.distance - 1.6).abs() < 1e-5);
    }

    #[test]
    fn framing_centers_and_fits_the_content() {
        let content = [0.3, 0.1, 0.4, 0.8];
        let free = [0.6, 0.25, 0.4, 0.5];
        let view = ViewShift::framing(content, free);
        assert!((view.scale - 0.6).abs() < 1e-6);
        let center = image_of(view, [0.5, 0.5]);
        assert!((center[0] - 0.8).abs() < 1e-6);
        assert!((center[1] - 0.5).abs() < 1e-6);
    }

    #[test]
    fn framing_never_enlarges() {
        let view = ViewShift::framing([0.4, 0.4, 0.2, 0.2], [0.0, 0.0, 1.0, 1.0]);
        assert_eq!(view, ViewShift::NONE);
    }

    #[test]
    fn a_lerp_between_shifts_ends_exactly() {
        let from = ViewShift {
            offset: [0.1, -0.2],
            scale: 0.5,
        };
        assert_eq!(from.lerp(ViewShift::NONE, 0.0), from);
        assert_eq!(from.lerp(ViewShift::NONE, 1.0), ViewShift::NONE);
        assert!((from.lerp(ViewShift::NONE, 0.5).scale - 0.75).abs() < 1e-6);
    }
}
