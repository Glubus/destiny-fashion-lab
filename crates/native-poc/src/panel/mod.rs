//! The editor's panel, as state and rules with no user interface in them:
//! the class, the armour slots and their ornaments, the weapon, the shader
//! search, the open picker, the pose, the folded columns, and the random
//! look of `crates/pages/src/editor/random.rs`. The GPUI view and the
//! headless selftest drive the same actions, so what the tests prove is
//! what the panel does.

mod entry;
mod layout;
mod picker;
mod tabs;
#[cfg(test)]
mod tests;

pub use entry::{Entry, fetch, fetch_page};
pub use layout::{Layout, Rect, layout};
pub use picker::{Detail, Sort, Target};
pub use tabs::{PhoneTab, Tab};

use dfl_types::catalog::ShaderColor;
use dfl_types::motion::Animation;
use dfl_types::outfit::{Body, Class, Kind, Payload, Piece, Slot, WeaponPiece};
use dfl_types::pose::Preset;

/// The five armor slots, in the order the batches name them, and in
/// `dfl_types::outfit::Slot::ALL` order.
pub const SLOTS: [&str; 5] = ["helmet", "arms", "chest", "legs", "class_item"];

/// What a reload wears: the class, one shader for everything, the items of
/// the equipped slots.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outfit {
    pub class: String,
    pub shader: Option<u32>,
    /// Slot name and item hash of each equipped slot, in `SLOTS` order.
    pub items: Vec<(String, u32)>,
}

/// The panel's state.
pub struct Panel {
    pub class: String,
    /// The shaders the catalog listed, and the one worn.
    pub shaders: Vec<Entry>,
    pub shader: Option<Entry>,
    pub filter: String,
    /// Each slot's armor piece, and the ornament over it.
    pub slots: [Option<Entry>; 5],
    pub ornaments: [Option<Entry>; 5],
    /// The weapon in hand.
    pub weapon: Option<Entry>,
    /// The open picker, and the list it shows.
    pub picker: Option<Target>,
    pub entries: Vec<Entry>,
    /// The pose picked in the Pose tab, and the animation played over it.
    /// The web clears the animation when a pose is pressed, and the pose
    /// when an animation starts; so does this.
    pub pose: Preset,
    pub animation: Option<Animation>,
    /// Whether the animation runs.
    pub playing: bool,
    pub tab: Tab,
    pub phone_tab: PhoneTab,
    /// The order of the picker's list, and whether it is reversed.
    pub sort: Sort,
    pub sort_reversed: bool,
    /// The shader filter menu's colors (at most two, all of them) and its
    /// in-game effect switch.
    pub colors: Vec<ShaderColor>,
    pub with_effect: bool,
    /// Whether the picker's filter menu is open.
    pub filters_open: bool,
    /// The picker's page, 0-based; the catalog serves 100 a page.
    pub page: u32,
    /// The totals the catalog sent for the open list (`pages`, `items`).
    pub totals: Option<(u64, u64)>,
    /// The last page came back full: there may be another.
    pub page_full: bool,
    /// The phone's column folded away, the stage taking its room.
    pub phone_folded: bool,
    /// Whether each side column is folded to its slim width.
    pub collapsed: [bool; 2],
}

impl Panel {
    #[must_use]
    pub fn new(
        class: &str,
        shaders: Vec<Entry>,
        shader: Option<Entry>,
        slots: [Option<Entry>; 5],
    ) -> Self {
        Self {
            class: class.to_owned(),
            shaders,
            shader,
            filter: String::new(),
            slots,
            ornaments: std::array::from_fn(|_| None),
            weapon: None,
            picker: None,
            entries: Vec::new(),
            pose: Preset::DEFAULT,
            animation: None,
            playing: false,
            tab: Tab::Outfit,
            phone_tab: PhoneTab::Armor,
            sort: Sort::Name,
            sort_reversed: false,
            colors: Vec::new(),
            with_effect: false,
            filters_open: false,
            page: 0,
            totals: None,
            page_full: false,
            phone_folded: false,
            collapsed: [false; 2],
        }
    }

    /// The class to wear; the caller reloads when it changed.
    pub fn set_class(&mut self, class: &str) -> bool {
        if self.class == class {
            return false;
        }
        self.class = class.to_owned();
        true
    }

    pub fn set_filter(&mut self, text: &str) {
        self.filter = text.to_owned();
    }

    /// The shaders the filter keeps: a case-insensitive part of the name.
    #[must_use]
    pub fn filtered_shaders(&self) -> Vec<&Entry> {
        let filter = self.filter.to_lowercase();
        self.shaders
            .iter()
            .filter(|entry| filter.is_empty() || entry.name.to_lowercase().contains(&filter))
            .collect()
    }

    /// Picks a shader of the filtered list, when it is in it.
    pub fn set_shader(&mut self, hash: u32) -> Option<&Entry> {
        if !self
            .filtered_shaders()
            .iter()
            .any(|entry| entry.hash == hash)
        {
            return None;
        }
        self.shader = self
            .shaders
            .iter()
            .find(|entry| entry.hash == hash)
            .cloned();
        self.shader.as_ref()
    }

    /// The open picker's list, narrowed by the search text and, on the
    /// shader tab, by the filter menu, then ordered by `sort`.
    #[must_use]
    pub fn filtered_entries(&self) -> Vec<&Entry> {
        let filter = self.filter.to_lowercase();
        let shaders = self
            .picker
            .is_some_and(|target| target.kind == Kind::Shader);
        let mut entries: Vec<&Entry> = self
            .entries
            .iter()
            .filter(|entry| filter.is_empty() || entry.name.to_lowercase().contains(&filter))
            .filter(|entry| !shaders || !self.with_effect || entry.animated)
            .filter(|entry| {
                !shaders || self.colors.iter().all(|color| entry.colors.contains(color))
            })
            .collect();
        match self.sort {
            Sort::Name => entries.sort_by_key(|entry| entry.name.to_lowercase()),
            Sort::Rarity => entries.sort_by_key(|entry| (!entry.exotic, entry.name.to_lowercase())),
            Sort::Source => entries.sort_by_key(|entry| {
                (
                    entry.source.as_deref().unwrap_or("~").to_lowercase(),
                    entry.name.to_lowercase(),
                )
            }),
        }
        if self.sort_reversed {
            entries.reverse();
        }
        entries
    }

    /// A color of the filter menu: chosen or let go. Past the API's two
    /// colors the first chosen goes, as the web's `toggle_color` does.
    pub fn toggle_color(&mut self, color: ShaderColor) {
        if let Some(at) = self.colors.iter().position(|picked| *picked == color) {
            self.colors.remove(at);
        } else {
            if self.colors.len() >= 2 {
                self.colors.remove(0);
            }
            self.colors.push(color);
        }
    }

    /// Whether any picker filter is on.
    #[must_use]
    pub fn filters_active(&self) -> usize {
        self.colors.len() + usize::from(self.with_effect)
    }

    /// Clears the picker's filters, as the web's "Clear filters" does.
    pub fn clear_filters(&mut self) {
        self.colors.clear();
        self.with_effect = false;
    }

    /// The pose or animation the status line names.
    #[must_use]
    pub fn pose_label(&self) -> String {
        self.animation.map_or_else(
            || self.pose.label().to_owned(),
            |animation| animation.label().to_owned(),
        )
    }

    /// The outfit as the web's share link encodes it: the piece and its
    /// ornament and shader, the weapon and its shader, the class and body.
    #[must_use]
    pub fn payload(&self) -> Payload {
        let class = Class::ALL
            .iter()
            .copied()
            .find(|class| class.as_str() == self.class.as_str())
            .unwrap_or(Class::Titan);
        let mut slots = std::collections::BTreeMap::new();
        for (index, slot) in Slot::ALL.into_iter().enumerate() {
            let Some(piece) = self.slots[index].as_ref() else {
                continue;
            };
            slots.insert(
                slot,
                Piece {
                    // The native catalog lists Destiny 2's items.
                    game: dfl_types::game::Game::Destiny2,
                    item: piece.hash,
                    ornament: self.ornaments[index].as_ref().map(|entry| entry.hash),
                    shader: self.shader.as_ref().map(|entry| entry.hash),
                },
            );
        }
        let weapon = self.weapon.as_ref().map(|entry| WeaponPiece {
            item: entry.hash,
            shader: self.shader.as_ref().map(|entry| entry.hash),
        });
        Payload {
            v: 1,
            class,
            body: Body::Male,
            slots,
            weapon,
            pose: None,
            animation: None,
        }
    }

    /// Opens a picker: the same one closes, another replaces it.
    pub fn open(&mut self, target: Target) -> bool {
        if self.picker == Some(target) {
            self.picker = None;
            self.entries.clear();
            return false;
        }
        self.picker = Some(target);
        self.entries.clear();
        self.page = 0;
        self.totals = None;
        self.page_full = false;
        true
    }

    #[must_use]
    pub fn open_target(&self) -> Option<Target> {
        self.picker
    }

    pub fn close(&mut self) {
        self.picker = None;
        self.entries.clear();
    }

    /// The list the catalog returned for the open picker.
    pub fn set_entries(&mut self, entries: Vec<Entry>) {
        self.page_full = entries.len() >= 100;
        self.entries = entries;
        self.totals = None;
    }

    /// The list and the page totals the catalog sent.
    pub fn set_page(&mut self, entries: Vec<Entry>, totals: Option<(u64, u64)>) {
        self.page_full = entries.len() >= 100;
        self.entries = entries;
        self.totals = totals;
    }

    /// Another page of the open picker's list, appended.
    pub fn append(&mut self, entries: Vec<Entry>) {
        self.page += 1;
        self.page_full = entries.len() >= 100;
        self.entries.extend(entries);
    }

    /// Whether the list may have another page: the last page was full and
    /// the catalog did not say it was the last.
    #[must_use]
    pub fn has_more(&self) -> bool {
        self.page_full
            && self
                .totals
                .is_none_or(|(pages, _)| u64::from(self.page) + 1 < pages)
    }

    /// Opens a slot's armor list, as the catalog returned it (the selftest
    /// and the shell's first picker use this path).
    pub fn open_slot(&mut self, slot: usize, entries: Vec<Entry>) -> &[Entry] {
        if slot >= SLOTS.len() {
            return &self.entries;
        }
        self.picker = Some(Target {
            slot: Some(slot),
            kind: Kind::Armor,
        });
        self.entries = entries;
        &self.entries
    }

    /// The entry a slot wears for its look: the ornament over the piece.
    #[must_use]
    pub fn worn(&self, slot: usize) -> Option<&Entry> {
        self.ornaments[slot].as_ref().or(self.slots[slot].as_ref())
    }

    /// Equips an entry of the open picker's list, when it fits it.
    pub fn equip(&mut self, slot: usize, hash: u32) -> Option<Outfit> {
        if slot >= SLOTS.len()
            || self.picker
                != Some(Target {
                    slot: Some(slot),
                    kind: Kind::Armor,
                })
        {
            return None;
        }
        let entry = self
            .entries
            .iter()
            .find(|entry| entry.hash == hash)?
            .clone();
        self.slots[slot] = Some(entry);
        Some(self.outfit())
    }

    /// Chooses entry `hash` of the open picker's list for what it lists.
    pub fn choose(&mut self, hash: u32) -> Option<Outfit> {
        let target = self.picker?;
        let entry = self
            .entries
            .iter()
            .find(|entry| entry.hash == hash)?
            .clone();
        match (target.slot, target.kind) {
            (Some(slot), Kind::Armor) => self.slots[slot] = Some(entry),
            (Some(slot), Kind::Ornament) => self.ornaments[slot] = Some(entry),
            (_, Kind::Shader) => self.shader = Some(entry),
            (None, Kind::Weapon) => self.weapon = Some(entry),
            (Some(_), Kind::Weapon) | (None, Kind::Armor) | (None, Kind::Ornament) => return None,
        }
        Some(self.outfit())
    }

    /// The shader's name, or "(none)".
    #[must_use]
    pub fn shader_name(&self) -> String {
        self.shader
            .as_ref()
            .map_or_else(|| "Default Shader".to_owned(), |entry| entry.name.clone())
    }

    /// What the stage's status line says, as the web's `.stage-status` does.
    #[must_use]
    pub fn status(&self) -> String {
        let class = Class::ALL
            .iter()
            .copied()
            .find(|class| class.as_str() == self.class.as_str())
            .map_or("Titan", Class::label);
        let worn = (0..SLOTS.len())
            .filter(|slot| self.worn(*slot).is_some())
            .count();
        let mut line = format!(
            "{class} · {worn} of 5 pieces · {} · {}",
            self.shader_name(),
            self.pose_label()
        );
        if let Some(weapon) = &self.weapon {
            line.push_str(&format!(" · {}", weapon.name));
        }
        line
    }

    /// One random entry of each slot's list, never the current item unless
    /// it is the only one, and one shader for them all: the web's random
    /// look, drawn with `draw` over each list's length.
    pub fn random_look_with(
        &mut self,
        lists: [Vec<Entry>; 5],
        draw: &mut dyn FnMut(usize) -> usize,
    ) -> Outfit {
        for (slot, entries) in lists.into_iter().enumerate() {
            if entries.is_empty() {
                continue;
            }
            let current = self.slots[slot].as_ref().map(|entry| entry.hash);
            let candidates: Vec<Entry> = entries
                .iter()
                .filter(|entry| Some(entry.hash) != current)
                .cloned()
                .collect();
            let pool = if candidates.is_empty() {
                entries.clone()
            } else {
                candidates
            };
            let at = draw(pool.len()) % pool.len();
            self.slots[slot] = Some(pool[at].clone());
            self.ornaments[slot] = None;
        }
        if !self.shaders.is_empty() {
            let at = draw(self.shaders.len()) % self.shaders.len();
            self.shader = Some(self.shaders[at].clone());
        }
        self.outfit()
    }

    /// The same, from a seed: a xorshift, so a seed gives one look.
    pub fn random_look(&mut self, lists: [Vec<Entry>; 5], seed: u64) -> Outfit {
        let mut state = seed | 1;
        self.random_look_with(lists, &mut |count| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            usize::try_from(state % u64::try_from(count.max(1)).unwrap_or(1)).unwrap_or(0)
        })
    }

    /// What the panel would reload the scene with.
    #[must_use]
    pub fn outfit(&self) -> Outfit {
        Outfit {
            class: self.class.clone(),
            shader: self.shader.as_ref().map(|entry| entry.hash),
            items: SLOTS
                .iter()
                .enumerate()
                .filter_map(|(slot, name)| {
                    self.worn(slot)
                        .map(|entry| ((*name).to_owned(), entry.hash))
                })
                .collect(),
        }
    }
}
