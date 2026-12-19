//! The fitting room: the scene holding the armor slots, and what it draws.

use std::{
    cell::{Cell, RefCell},
    collections::HashSet,
    rc::Rc,
};

use tgx::{CoopTable, DyeAnimations, EffectTable, HOOD_TOP, PartKey, removes_hood};
use three_d::InnerSpace;
use three_d::{
    AxisAlignedBoundingBox, Camera, ClearState, Context, Geometry, RenderTarget, Vec3, Viewport,
};

use super::camera::{FIELD_OF_VIEW_DEGREES, Orbit, ShiftedViewer, ViewShift};
use super::capture::{Offscreen, SNAPSHOT_SUPERSAMPLING, Silhouette, average_down, mask_bounds};
use crate::Quality;
use crate::export::{self, Piece};
use crate::load::{Image, LoadedItem};
use crate::pose::{BoneTexture, Rig, SharedBones};
use crate::render::effects::ssao::Ssao;
use crate::render::effects::studio::{self, Backdrop, Floor};
use crate::render::gpu::geometry::{Placement, SharedMount};
use crate::render::gpu::upload::{GpuPart, Upload, upload};
use crate::render::textures::fallbacks::Fallbacks;

/// Armor slots: helmet, arms, chest, legs, class item.
pub const SLOTS: usize = 5;
const HELMET: usize = 0;
const CLASS_ITEM: usize = 4;
/// Side of the key light's shadow map, in texels.
const SHADOW_MAP_SIZE: u32 = 2048;

/// The fitting room: up to one item per armor slot, lit like a studio
/// (warm key light casting shadows, cool fill, rim light from behind) on a
/// fading floor before a vignette backdrop, orbitable.
pub struct Scene {
    context: Context,
    camera: Camera,
    orbit: Orbit,
    /// How the projection moves the image on the canvas.
    view: ViewShift,
    lights: studio::Lights,
    backdrop: Backdrop,
    floor: Floor,
    ssao: Ssao,
    /// The key light's shadow map no longer matches the loaded parts.
    shadows_stale: bool,
    fallbacks: Fallbacks,
    bones: SharedBones,
    slots: [Vec<GpuPart>; SLOTS],
    /// The art arrangement patterns of each slot's item.
    slot_patterns: [Vec<u32>; SLOTS],
    /// Which items broadcast which channels, and which parts need them.
    coop: CoopTable,
    weapon: Vec<GpuPart>,
    /// Where the weapon is: in the right hand, once the guardian is posed.
    weapon_mount: SharedMount,
    rest_bones: SharedBones,
}

/// The parts to draw: the armor the cross-item rules let show, and the
/// weapon once it has a hand.
fn shown<'a>(
    slots: &'a [Vec<GpuPart>; SLOTS],
    weapon: &'a [GpuPart],
    mount: &SharedMount,
) -> impl Iterator<Item = &'a GpuPart> + Clone {
    let weapon = if mount.get().is_some() { weapon } else { &[] };
    slots
        .iter()
        .flatten()
        .filter(|part| part.geometry.drawn)
        .chain(weapon)
}

impl Scene {
    #[must_use]
    pub fn context(&self) -> &Context {
        &self.context
    }

    #[must_use]
    pub fn new(context: Context, quality: Quality) -> Self {
        let orbit = Orbit::default();
        let camera = orbit.camera();
        let ssao = Ssao::new(&context, quality);
        Self {
            lights: studio::Lights::new(&context),
            backdrop: Backdrop::default(),
            floor: studio::floor(&context, ssao.occlusion()),
            ssao,
            shadows_stale: false,
            fallbacks: Fallbacks::new(&context),
            bones: Rc::new(RefCell::new(BoneTexture::new(&context))),
            slots: Default::default(),
            slot_patterns: Default::default(),
            coop: CoopTable::default(),
            weapon: Vec::new(),
            weapon_mount: Rc::new(Cell::new(None)),
            rest_bones: Rc::new(RefCell::new(BoneTexture::new(&context))),
            camera,
            orbit,
            view: ViewShift::NONE,
            context,
        }
    }

    /// Sets the clock of the ported effect shaders and of the animated dyes
    /// (the game time of their bytecode), in seconds.
    pub fn set_time(&mut self, seconds: f32) {
        self.fallbacks.clock.set(seconds);
    }

    /// Whether a shown part moves by itself (a ported effect shader or an
    /// animated dye): frames should keep coming while it is in view.
    #[must_use]
    pub fn animated(&self) -> bool {
        shown(&self.slots, &self.weapon, &self.weapon_mount).any(|part| part.material.animated())
    }

    /// Gives the game's own materials of gear parts to the parts loaded
    /// from now on: put the items back in their slots for the loaded ones.
    /// Without them, the parts get the ported gear materials.
    pub fn set_effects(&mut self, effects: Rc<EffectTable>) {
        self.fallbacks.game.set_table(effects);
    }

    /// Gives the game's programs of the animated dyes to every part,
    /// loaded or to come. Without them, dyes keep the frozen frame of the
    /// gear files.
    pub fn set_dye_animations(&mut self, animations: DyeAnimations) {
        *self.fallbacks.animations.borrow_mut() = animations;
    }

    /// Gives the cross-item rules to the scene: which items broadcast which
    /// channels, and which parts show only while one is equipped. Without
    /// them, every part shows.
    pub fn set_coop(&mut self, coop: CoopTable) {
        self.coop = coop;
        self.apply_coop();
    }

    /// Shows the parts whose channels the equipped items broadcast, and
    /// hides the others.
    fn apply_coop(&mut self) {
        let broadcast: HashSet<u32> = self
            .slot_patterns
            .iter()
            .flatten()
            .flat_map(|&pattern| self.coop.broadcasts(pattern))
            .copied()
            .collect();
        for part in self.slots.iter_mut().flatten() {
            part.geometry.drawn = self
                .coop
                .needs(&part.geometry.key)
                .iter()
                .all(|channel| broadcast.contains(channel));
        }
        // A helmet that takes the hunter's hood off: the class item's parts
        // up at the head go.
        if removes_hood(&self.slot_patterns[HELMET]) {
            for part in &mut self.slots[CLASS_ITEM] {
                part.geometry.drawn &= part.geometry.top <= HOOD_TOP;
            }
        }
        // The game's shaders read the same channels.
        *self.fallbacks.game.channels.borrow_mut() = broadcast;
        self.shadows_stale = true;
    }

    /// Gives the iridescence lookup (a row per iridescence id, 128 rows,
    /// across the view angle) to every part, loaded or to come. Without it,
    /// iridescent dyes are drawn as plain ones.
    pub fn set_iridescence_lookup(&mut self, lookup: &Image) {
        self.fallbacks.set_iridescence(&self.context, lookup);
    }

    /// The parts of `item`, dyed by `shader`, placed as `placement` says;
    /// none for no item.
    fn upload_item(
        &self,
        placement: &Placement,
        item: Option<&LoadedItem>,
        shader: Option<&LoadedItem>,
    ) -> Vec<GpuPart> {
        let shared = Upload {
            context: &self.context,
            fallbacks: &self.fallbacks,
            occlusion: self.ssao.occlusion(),
            placement,
        };
        item.map_or_else(Vec::new, |item| upload(&shared, item, shader))
    }

    /// Puts `item`, dyed by `shader`, in `slot`; `None` empties the slot.
    ///
    /// # Panics
    /// When `slot` is not below [`SLOTS`].
    pub fn set_slot(
        &mut self,
        slot: usize,
        item: Option<&LoadedItem>,
        shader: Option<&LoadedItem>,
    ) {
        assert!(slot < SLOTS, "slot {slot} out of range");
        self.slots[slot] = self.upload_item(&Placement::Skinned(self.bones.clone()), item, shader);
        self.slot_patterns[slot] = item.map_or_else(Vec::new, |item| item.patterns.clone());
        self.apply_coop();
    }

    /// Puts `weapon`, dyed by `shader` (its own dyes without one), in the
    /// guardian's right hand; `None` empties it. Shown only while posed:
    /// the hand needs the skeleton.
    pub fn set_weapon(&mut self, weapon: Option<&LoadedItem>, shader: Option<&LoadedItem>) {
        let placement = Placement::Mounted {
            mount: self.weapon_mount.clone(),
            rest: self.rest_bones.clone(),
        };
        self.weapon = self.upload_item(&placement, weapon, shader);
        self.shadows_stale = true;
    }

    /// Poses everything shown, now and later; `None` is the rest pose the
    /// armor is modeled in. Cheap: only the bone matrices change.
    pub fn set_pose(&mut self, rig: Option<&Rig>) {
        self.bones.borrow_mut().set(&self.context, rig);
        // Weapon models sit in the grip bone's axes, grip at the origin.
        self.weapon_mount.set(rig.and_then(Rig::right_grip));
        self.shadows_stale = true;
    }

    /// The `.glb` of what the scene shows of the armor: `items` are, for
    /// each slot, what was put there (the item and its shader), `rig` the
    /// pose shown (`None`: the rest pose). Parts the cross-item rules hide
    /// are left out. Colors come from the dyes; textures are not exported.
    #[must_use]
    pub fn export_glb(
        &self,
        items: [Option<(&LoadedItem, Option<&LoadedItem>)>; SLOTS],
        rig: Option<&Rig>,
    ) -> Vec<u8> {
        const NAMES: [&str; SLOTS] = ["helmet", "arms", "chest", "legs", "class_item"];
        let shown: Vec<HashSet<PartKey>> = self
            .slots
            .iter()
            .map(|parts| {
                parts
                    .iter()
                    .filter(|part| part.geometry.drawn)
                    .map(|part| part.geometry.key)
                    .collect()
            })
            .collect();
        let pieces: Vec<Piece<'_>> = items
            .into_iter()
            .zip(&shown)
            .zip(NAMES)
            .filter_map(|((item, shown), name)| {
                let (item, shader) = item?;
                Some(Piece {
                    name,
                    item,
                    shader,
                    shown,
                })
            })
            .collect();
        export::glb(&pieces, rig.map(Rig::matrices))
    }

    /// Rotates the camera by a drag of `dx`, `dy` pixels.
    pub fn orbit(&mut self, dx: f32, dy: f32) {
        self.orbit.drag(dx, dy);
    }

    /// Points the camera at everything loaded, whole in view, keeping its
    /// direction. No-op on an empty scene.
    pub fn frame(&mut self) {
        let mut aabb = AxisAlignedBoundingBox::EMPTY;
        for part in self.slots.iter().flatten() {
            aabb.expand_with_aabb(part.geometry.rest_aabb());
        }
        if aabb.is_empty() {
            return;
        }
        self.orbit.fit(&aabb);
    }

    /// Points the camera at `point`, keeping its angle and distance.
    pub fn focus(&mut self, point: [f32; 3]) {
        self.orbit.target = point.into();
    }

    /// Moves the image on the canvas as `view` says, the camera staying
    /// where the user left it. Snapshots keep their own framing.
    pub fn set_view_shift(&mut self, view: ViewShift) {
        self.view = view;
    }

    /// The bounds of everything the camera shows, as fractions of the
    /// canvas (x, y, width, height from its top-left corner), for fitting
    /// it beside panels; `None` with nothing drawn.
    ///
    /// Drawn offscreen as a white silhouette at a small size: measuring
    /// bounds from vertices would include effects the frame never shows.
    #[must_use]
    pub fn content_frame(&mut self) -> Option<[f32; 4]> {
        const SIDE: u32 = 128;
        let viewport = self.camera.viewport();
        let (on_screen_width, on_screen_height) = (viewport.width, viewport.height);
        if on_screen_width == 0 || on_screen_height == 0 {
            return None;
        }
        let width = SIDE;
        let height = (SIDE * on_screen_height / on_screen_width).max(1);
        let offscreen = Offscreen::new(&self.context, width, height);
        let target = offscreen.target();
        self.camera
            .set_viewport(Viewport::new_at_origo(width, height));
        let geometry = shown(&self.slots, &self.weapon, &self.weapon_mount)
            .filter(|part| part.material.is_opaque())
            .map(|part| &part.geometry as &dyn Geometry);
        target
            .clear(ClearState::color_and_depth(0.0, 0.0, 0.0, 0.0, 1.0))
            .render_with_material(&Silhouette, &self.camera, geometry, &[]);
        self.camera.set_viewport(viewport);
        // Rows come back top-first, like the canvas.
        let pixels: Vec<[u8; 4]> = target.read_color();
        mask_bounds(&pixels, width, height)
    }

    /// Where `point` showed in the last frame, as fractions of the canvas
    /// width and height from its top-left corner; `None` behind the camera.
    #[must_use]
    pub fn screen_position(&self, point: [f32; 3]) -> Option<[f32; 2]> {
        let point = Vec3::from(point);
        let in_front = (point - self.camera.position()).dot(self.camera.view_direction()) > 0.0;
        in_front.then(|| {
            let uv = self.camera.uv_coordinates_at_position(point);
            let scale = self.view.scale;
            [
                scale * uv.u + self.view.offset[0],
                scale * (1.0 - uv.v) + self.view.offset[1],
            ]
        })
    }

    /// The point under `screen` (as [`Self::screen_position`] gives it) in
    /// the last frame, on the plane through `through` facing the camera;
    /// `None` when that plane is not ahead.
    #[must_use]
    pub fn point_under(&self, [x, y]: [f32; 2], through: [f32; 3]) -> Option<[f32; 3]> {
        let origin = self.camera.position();
        let [u, v] = [
            (x - self.view.offset[0]) / self.view.scale,
            (y - self.view.offset[1]) / self.view.scale,
        ];
        let ray = self.camera.view_direction_at_uv_coordinates((u, 1.0 - v));
        let normal = self.camera.view_direction();
        let along = ray.dot(normal);
        let distance = (Vec3::from(through) - origin).dot(normal) / along;
        (along > f32::EPSILON && distance > 0.0).then(|| (origin + ray * distance).into())
    }

    /// Moves the camera closer (`factor` < 1) or farther (> 1).
    pub fn zoom(&mut self, factor: f32) {
        self.orbit.zoom(factor);
    }

    /// Like [`Self::zoom`], keeping the point under `screen` (fractions of
    /// the canvas from its top-left corner) where it is on screen. Zooms
    /// about the middle when no point is under it.
    pub fn zoom_at(&mut self, factor: f32, screen: [f32; 2]) {
        // The camera as the orbit has it now: wheel events can come faster
        // than frames.
        self.orbit.aim(&mut self.camera);
        match self.point_under(screen, self.orbit.target.into()) {
            Some(focus) => self.orbit.zoom_toward(factor, Vec3::from(focus)),
            None => self.orbit.zoom(factor),
        }
    }

    /// The scene as it stands (camera included) as an opaque RGBA8 image of
    /// `width` × `height` pixels, rows top-first: `width * height * 4` bytes.
    ///
    /// Drawn offscreen, with the camera's aspect set for this size, so the
    /// canvas on screen is untouched. Works on WebGL2: an RGBA8 colour
    /// target and a 32-bit float depth target, both renderable there.
    ///
    /// # Panics
    /// When `width` or `height` is zero.
    pub fn snapshot(&mut self, width: u32, height: u32) -> Vec<u8> {
        assert!(width > 0 && height > 0, "empty snapshot");
        let (big_width, big_height) = (
            width * SNAPSHOT_SUPERSAMPLING,
            height * SNAPSHOT_SUPERSAMPLING,
        );
        let on_screen = self.camera.viewport();
        let view = std::mem::replace(&mut self.view, ViewShift::NONE);
        let offscreen = Offscreen::new(&self.context, big_width, big_height);
        let target = offscreen.target();
        self.render(&target, big_width, big_height);
        // three-d flips rows on read, so these are already top-first.
        let big: Vec<[u8; 4]> = target.read_color();
        // The next frame on screen sets its own viewport; until then keep
        // `screen_position` and `point_under` valid.
        self.camera.set_viewport(on_screen);
        self.view = view;
        average_down(&big, width, height)
    }

    /// Draws a frame into `target`, `width` × `height` pixels.
    pub fn render(&mut self, target: &RenderTarget<'_>, width: u32, height: u32) {
        self.camera
            .set_viewport(Viewport::new_at_origo(width, height));
        self.orbit.aim(&mut self.camera);
        let viewer = ShiftedViewer::new(&self.camera, self.view);
        if self.shadows_stale {
            self.shadows_stale = false;
            // Without a shadow map the key light still lights, unshadowed.
            let key = &mut self.lights.key;
            if key
                .generate_shadow_map(
                    SHADOW_MAP_SIZE,
                    shown(&self.slots, &self.weapon, &self.weapon_mount),
                )
                .is_err()
            {
                key.clear_shadow_map();
            }
        }
        // Translucent parts (decals, glows) neither occlude nor receive.
        let parts = shown(&self.slots, &self.weapon, &self.weapon_mount);
        let occluders = parts
            .clone()
            .filter(|part| part.material.is_opaque())
            .map(|part| &part.geometry as &dyn Geometry)
            .chain(std::iter::once(&self.floor.geometry as &dyn Geometry));
        self.ssao.update(
            &viewer,
            FIELD_OF_VIEW_DEGREES.to_radians(),
            self.view,
            occluders,
        );
        let lights = self.lights.all();
        let objects = parts
            .map(|part| part as &dyn three_d::Object)
            .chain(std::iter::once(&self.floor as &dyn three_d::Object));
        target
            .clear(ClearState::depth(1.0))
            .apply_screen_material(&self.backdrop, &viewer, &[])
            .render(&viewer, objects, &lights);
    }
}
