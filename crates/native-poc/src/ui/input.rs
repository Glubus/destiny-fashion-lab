//! The shell's interactions as plain methods: the GPUI handlers and the selftest call them.

use super::Shell;
use crate::panel::{self, Entry, Target};

impl Shell {
    /// A key while the search row holds the keyboard: printable characters
    /// edit the filter, backspace removes one, escape lets go, and every
    /// other key is swallowed so the camera never sees it.
    pub fn search_key(&mut self, key: &str) -> bool {
        match key {
            "backspace" => self.backspace(),
            "escape" => self.search_focused = false,
            _ => {
                let mut chars = key.chars();
                if let (Some(c), None) = (chars.next(), chars.next())
                    && !c.is_control()
                {
                    self.type_char(c);
                }
            }
        }
        true
    }

    /// A drag over the stage: the camera orbits, the stage owes a frame.
    pub fn drag(&mut self, dx: f32, dy: f32) {
        if let Some(camera) = self.camera.as_mut() {
            camera.orbit(dx, dy);
            self.stage_dirty = true;
        }
    }

    /// A drag begins: the stage renders at half resolution from here.
    pub fn begin_drag(&mut self) {
        self.dragging = true;
        self.last_point = None;
        self.stage_dirty = true;
    }

    /// The drag ends: the release's full-resolution frame is owed.
    pub fn end_drag(&mut self) {
        self.dragging = false;
        self.joint_drag = None;
        self.last_point = None;
        self.stage_dirty = true;
    }

    /// The size the last stage frame rendered at.
    #[must_use]
    pub fn last_frame_size(&self) -> [u32; 2] {
        self.last_frame_size
    }

    /// A wheel over the stage: the camera's distance.
    pub fn wheel(&mut self, delta: f32) {
        if let Some(camera) = self.camera.as_mut() {
            camera.zoom(delta);
            self.stage_dirty = true;
        }
    }

    /// A key on the stage: `r` resets the camera, `space` the rotation,
    /// escape closes the picker and the New menu.
    pub fn key(&mut self, key: &str) -> bool {
        match key {
            "r" | "R" => {
                if let Some(camera) = self.camera.as_mut() {
                    camera.reset();
                    self.stage_dirty = true;
                }
                true
            }
            " " | "space" => {
                self.auto_rotate = !self.auto_rotate;
                true
            }
            "escape" => {
                self.clear_hover();
                if self.settings.open {
                    self.close_settings();
                }
                self.panel.close();
                self.new_open = false;
                true
            }
            _ => false,
        }
    }

    /// A class row: a reload when the class changed.
    pub fn click_class(&mut self, index: usize) -> bool {
        let class = ["titan", "hunter", "warlock"][index.min(2)];
        if !self.panel.set_class(class) {
            return false;
        }
        self.panel.slots = std::array::from_fn(|_| None);
        self.panel.ornaments = std::array::from_fn(|_| None);
        self.request_reload();
        true
    }

    /// A tile: opens its picker (or closes the one open), and the caller
    /// fetches the list the picker asks for.
    pub fn click_tile(&mut self, target: Target) -> Option<String> {
        if !self.panel.open(target) {
            return None;
        }
        Some(target.query(&self.panel.class))
    }

    /// Opens a picker from the snapshot, with no async round: the harness
    /// flags' entry point. Returns whether the snapshot had its list.
    pub fn show_picker(&mut self, target: Target) -> bool {
        self.panel.open(target);
        let entries = self
            .snapshot
            .as_ref()
            .and_then(|snapshot| snapshot.entries_for(target, &self.panel.class));
        match entries {
            Some(entries) => {
                let len = entries.len();
                self.panel.set_page(entries, Some((1, len as u64)));
                if let Some(hash) = self.current_hash(target) {
                    self.ensure_detail(hash);
                }
                true
            }
            None => false,
        }
    }

    /// The entries the caller fetched for the open picker; the pick's
    /// details line asks the catalog once.
    pub fn set_picker(&mut self, entries: Vec<Entry>) {
        self.panel.set_entries(entries);
        if let Some(target) = self.panel.picker
            && let Some(hash) = self.current_hash(target)
        {
            self.ensure_detail(hash);
        }
    }

    /// A slot row: the slot's armor list opens; the caller fetches it.
    pub fn click_slot(&mut self, index: usize) -> Option<usize> {
        if index >= panel::SLOTS.len() {
            return None;
        }
        self.panel.open_slot(index, Vec::new());
        Some(index)
    }

    /// The entries the caller fetched for the open slot.
    pub fn set_entries(&mut self, index: usize, entries: Vec<Entry>) {
        self.panel.open_slot(index, entries);
    }

    /// An entry in the picker: worn or equipped, one reload.
    pub fn click_entry(&mut self, index: usize) -> bool {
        let Some(entry) = self.panel.entries.get(index).map(|entry| entry.hash) else {
            return false;
        };
        if self.panel.choose(entry).is_none() {
            return false;
        }
        self.ensure_detail(entry);
        self.request_reload();
        self.panel.close();
        true
    }

    /// The random look over the caller's lists: one entry per slot, one
    /// shader for all, and exactly one reload.
    pub fn click_random(&mut self, lists: [Vec<Entry>; 5], seed: u64) -> bool {
        let outfit = self.panel.random_look(lists, seed);
        if outfit.items.is_empty() {
            return false;
        }
        self.request_reload();
        true
    }

    /// A printable key into the filter: the camera is not touched.
    pub fn type_char(&mut self, c: char) {
        if !c.is_control() {
            let mut filter = self.panel.filter.clone();
            filter.push(c);
            self.panel.set_filter(&filter);
        }
    }

    /// Backspace in the filter.
    pub fn backspace(&mut self) {
        let mut filter = self.panel.filter.clone();
        filter.pop();
        self.panel.set_filter(&filter);
    }
}
