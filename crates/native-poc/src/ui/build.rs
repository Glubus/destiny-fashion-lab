//! Building a `Shell`: its starting state, the catalog snapshot and the scene.

use std::sync::Arc;
use std::sync::atomic::AtomicUsize;

use super::{SceneCache, Shell};
use crate::item;
use crate::math::Camera;
use crate::panel::{Entry, Panel};
use crate::store::Net;
use dfl_types::pose::PoseAngles;

impl Shell {
    #[must_use]
    pub fn new(net: Arc<Net>, panel: Panel) -> Self {
        let settings = crate::settings::Settings::open(
            &net.store,
            None,
            crate::settings::Preferences::load(net.store.dir()),
        );
        Self {
            panel,
            origin: item::ORIGIN.to_owned(),
            net,
            scene: None,
            camera: None,
            stage_view: None,
            image: None,
            last_frame_size: [0, 0],
            stage_dirty: true,
            redraws: std::cell::Cell::new(0),
            auto_rotate: true,
            pending: None,
            reloads: 0,
            focus: None,
            cache: SceneCache::default(),
            loading: None,
            search_focus: None,
            search_focused: false,
            last_point: None,
            dragging: false,
            status: String::new(),
            new_open: false,
            share_open: false,
            icons_asked: std::collections::HashSet::new(),
            icons_pending: Arc::new(AtomicUsize::new(0)),
            phone_now: false,
            snapshot: None,
            settings,
            pose: None,
            clip: None,
            clip_time: 0.0,
            playing: false,
            clip_loading: None,
            details: std::collections::HashMap::new(),
            detail_loading: None,
            hover: None,
            hover_at: (0.0, 0.0),
            window_size: (0.0, 0.0),
            hover_locked: false,
            glyphs: std::cell::RefCell::new(std::collections::HashMap::new()),
            joint_angles: PoseAngles::preset(dfl_types::pose::Preset::DEFAULT),
            joint_points: Vec::new(),
            joint_drag: None,
            stage_origin: (0.0, 0.0),
            stage_size: (0.0, 0.0),
        }
    }

    /// The catalog snapshot the pickers read first.
    pub fn with_snapshot(mut self, snapshot: Option<Arc<crate::catalog::Snapshot>>) -> Self {
        self.snapshot = snapshot;
        self.settings = crate::settings::Settings::open(
            &self.net.store,
            self.snapshot.as_deref(),
            self.settings.prefs.clone(),
        );
        self
    }

    /// The scene the stage shows; framing it sets the first redraw.
    pub fn with_scene(mut self, scene: item::Scene) -> Self {
        self.camera = Some(Camera::framing(scene.min, scene.max));
        // What the loaded set wears, so the tiles name it before any click.
        for (slot, worn) in scene.worn.iter().enumerate() {
            if let Some(worn) = worn
                && self.panel.slots[slot].is_none()
            {
                self.panel.slots[slot] = Some(Entry {
                    hash: worn.hash,
                    name: worn.name.clone(),
                    icon: worn.icon.clone(),
                    ..Entry::default()
                });
            }
        }
        if let Some(shader) = &scene.shader {
            self.panel.shader = Some(Entry {
                hash: shader.hash,
                name: shader.name.clone(),
                icon: shader.icon.clone(),
                ..Entry::default()
            });
        }
        if self.panel.weapon.is_none()
            && let Some(weapon) = &scene.weapon_entry
        {
            self.panel.weapon = Some(Entry {
                hash: weapon.hash,
                name: weapon.name.clone(),
                icon: weapon.icon.clone(),
                ..Entry::default()
            });
        }
        self.scene = Some(scene);
        // The web stands the guardian in its default pose (Relaxed) before
        // any press; so does the stage.
        let preset = self.panel.pose;
        self.choose_pose(preset);
        self.stage_dirty = true;
        self
    }
}
