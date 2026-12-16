//! The editor's panel, as state and rules with no user interface in them:
//! the class, the armour slots and their ornaments, the weapon, the shader
//! search, the open picker, the pose, the folded columns, and the random
//! look of `crates/pages/src/editor/random.rs`. The GPUI view and the
//! headless selftest drive the same actions, so what the tests prove is
//! what the panel does.

use dfl_types::catalog::{DyePalette, ShaderColor};
use dfl_types::motion::Animation;
use dfl_types::outfit::{Body, Class, Kind, Payload, Piece, Slot, WeaponPiece};
use dfl_types::pose::Preset;

use glubus_ui::gpui::tokens;

/// A catalog entry the panel shows: an item or a shader.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Entry {
    pub hash: u32,
    pub name: String,
    /// The item's icon path in the catalog (`/common/destiny2_content/icons/…`).
    pub icon: Option<String>,
    /// A shader's color families, as the catalog's `colors` filter names
    /// them; empty for the rest.
    #[serde(default)]
    pub colors: Vec<ShaderColor>,
    /// Whether one of its dyes is animated in game.
    #[serde(default)]
    pub animated: bool,
    /// Exotic armor or ornaments, the rarer sort's key.
    #[serde(default)]
    pub exotic: bool,
    /// Where the item comes from, the source sort's key.
    #[serde(default)]
    pub source: Option<String>,
    /// A shader's dye tints on armor, for the picker's card.
    #[serde(default)]
    pub palette: Option<DyePalette>,
}

/// A page of the catalog, as `/api/catalog` returns it.
#[derive(serde::Deserialize)]
struct Page {
    items: Vec<Row>,
    #[serde(default)]
    total_pages: Option<u64>,
    #[serde(default)]
    total_items: Option<u64>,
}

impl Entry {
    /// The color families a shader's dyes put it in, when the API did not
    /// send them (`colors` is newer than the deployed catalog): the family
    /// of each tint, plate then cloth then suit primary first, each once,
    /// at most three. The thresholds are the catalog import's
    /// (`crates/catalog/src/items/color.rs`).
    pub fn fill_colors(&mut self) {
        if !self.colors.is_empty() {
            return;
        }
        let Some(palette) = &self.palette else {
            return;
        };
        let tints = [
            &palette.plate[0],
            &palette.cloth[0],
            &palette.suit[0],
            &palette.plate[1],
            &palette.cloth[1],
            &palette.suit[1],
        ];
        for tint in tints {
            if let Some(color) = family_of_hex(tint)
                && !self.colors.contains(&color)
            {
                self.colors.push(color);
                if self.colors.len() == 3 {
                    break;
                }
            }
        }
    }
}

/// The family of a `#rrggbb` tint: neutrals by lightness, hues by the
/// catalog import's wheel, browns and pinks by lightness, as
/// `chromatic_family` decides them.
#[must_use]
pub fn family_of_hex(hex: &str) -> Option<ShaderColor> {
    let hex = hex.trim_start_matches('#');
    if hex.len() != 6 {
        return None;
    }
    let channel = |at: usize| {
        u8::from_str_radix(&hex[at..at + 2], 16)
            .ok()
            .map(|v| f32::from(v) / 255.0)
    };
    let (r, g, b) = (channel(0)?, channel(2)?, channel(4)?);
    let max = r.max(g).max(b);
    let chroma = max - r.min(g).min(b);
    let light = (max + (max - chroma)) / 2.0;
    if chroma < 0.12 || max < 0.2 {
        return Some(if light < 0.22 {
            ShaderColor::Black
        } else if light > 0.62 {
            ShaderColor::White
        } else {
            ShaderColor::Gray
        });
    }
    let sector = if (max - r).abs() < f32::EPSILON {
        ((g - b) / chroma).rem_euclid(6.0)
    } else if (max - g).abs() < f32::EPSILON {
        (b - r) / chroma + 2.0
    } else {
        (r - g) / chroma + 4.0
    };
    let hue = sector * 60.0;
    let family = match hue {
        h if h < 15.0 => ShaderColor::Red,
        h if h < 40.0 => ShaderColor::Orange,
        h if h < 68.0 => ShaderColor::Yellow,
        h if h < 160.0 => ShaderColor::Green,
        h if h < 200.0 => ShaderColor::Cyan,
        h if h < 255.0 => ShaderColor::Blue,
        h if h < 290.0 => ShaderColor::Purple,
        h if h < 340.0 => ShaderColor::Pink,
        _ => ShaderColor::Red,
    };
    Some(match family {
        ShaderColor::Orange | ShaderColor::Yellow
            if max < 0.55 || (chroma < 0.3 && light < 0.5) =>
        {
            ShaderColor::Brown
        }
        ShaderColor::Red if light > 0.68 => ShaderColor::Pink,
        family => family,
    })
}

#[derive(serde::Deserialize)]
struct Row {
    hash: u32,
    name: String,
    #[serde(default)]
    icon: Option<String>,
    #[serde(default)]
    colors: Vec<ShaderColor>,
    #[serde(default)]
    animated: bool,
    #[serde(default)]
    exotic: bool,
    #[serde(default)]
    source: Option<String>,
    #[serde(default)]
    palette: Option<DyePalette>,
}

/// One page of the catalog, fetched through the local store (`--offline`
/// reads the page it already has).
#[must_use]
pub fn fetch(origin: &str, query: &str) -> Vec<Entry> {
    fetch_page(origin, query).0
}

/// One page of the catalog and its totals (`None` when the route did not
/// send them, as an old snapshot's page does not).
#[must_use]
pub fn fetch_page(origin: &str, query: &str) -> (Vec<Entry>, Option<(u64, u64)>) {
    let url = format!("{}/api/catalog?{query}", origin.trim_end_matches('/'));
    let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        return (Vec::new(), None);
    };
    let Ok(text) = crate::store::net().text_blocking(&runtime, &url) else {
        return (Vec::new(), None);
    };
    serde_json::from_str::<Page>(&text).map_or_else(
        |_| (Vec::new(), None),
        |page| {
            let totals = page.total_pages.zip(page.total_items);
            let mut entries: Vec<Entry> = page
                .items
                .into_iter()
                .map(|row| Entry {
                    hash: row.hash,
                    name: row.name,
                    icon: row.icon,
                    colors: row.colors,
                    animated: row.animated,
                    exotic: row.exotic,
                    source: row.source,
                    palette: row.palette,
                })
                .collect();
            for entry in &mut entries {
                entry.fill_colors();
            }
            (entries, totals)
        },
    )
}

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

/// A rectangle of the window, in logical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub left: f32,
    pub right: f32,
}

impl Rect {
    #[must_use]
    pub fn width(self) -> f32 {
        self.right - self.left
    }
}

/// The page at a window size: the wide layout is the editor's three
/// columns under the site header; the phone layout is the stage on top, the
/// tab row, then the one column the tab picks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    pub wide: bool,
    pub header_h: f32,
    /// The three columns' band (the stage's height, wide).
    pub columns_y: (f32, f32),
    pub left: Rect,
    pub stage: Rect,
    pub right: Rect,
    /// The phone layout's second row: the stage, the tabs, the panel.
    pub phone_stage_y: (f32, f32),
    pub phone_tabs_y: (f32, f32),
    pub phone_panel_y: (f32, f32),
}

/// The width the page keeps its columns at (`(max-width: 760px)` is the
/// phone's).
#[must_use]
pub fn wide(width: f32) -> bool {
    width > tokens::PHONE_MAX
}

/// The columns at `width` and `height`: `collapsed` is whether each side
/// column is folded to its slim width.
#[must_use]
pub fn layout(width: f32, height: f32, collapsed: [bool; 2]) -> Layout {
    let header_h = tokens::HEADER_PAD_Y * 2.0 + tokens::HEADER_ITEM_H + tokens::HAIRLINE;
    if !wide(width) {
        let stage_h = (height * tokens::PHONE_STAGE_SHARE).max(
            height
                - tokens::NAV_H
                - tokens::PHONE_TAB_BAND
                - 3.0 * tokens::PHONE_CARD_H
                - tokens::PHONE_STAGE_EXTRA,
        );
        let stage_y = (
            header_h + tokens::INSET_SM,
            header_h + tokens::INSET_SM + stage_h,
        );
        let tabs_y = (
            stage_y.1 + tokens::INSET_SM,
            stage_y.1 + tokens::INSET_SM + tokens::H_MD,
        );
        let panel_y = (tabs_y.1 + tokens::INSET_SM, height - tokens::INSET_SM);
        let x = Rect {
            left: tokens::INSET_SM,
            right: width - tokens::INSET_SM,
        };
        return Layout {
            wide: false,
            header_h,
            columns_y: (stage_y.0, panel_y.1),
            left: x,
            stage: x,
            right: x,
            phone_stage_y: stage_y,
            phone_tabs_y: tabs_y,
            phone_panel_y: panel_y,
        };
    }
    let left_w = if collapsed[0] {
        tokens::COL_SLIM
    } else {
        tokens::COL_W
    };
    let right_w = if collapsed[1] {
        tokens::COL_SLIM
    } else {
        tokens::COL_W
    };
    let left = Rect {
        left: tokens::EDITOR_PAD_X,
        right: tokens::EDITOR_PAD_X + left_w,
    };
    let stage = Rect {
        left: left.right + tokens::EDITOR_GAP,
        right: width - tokens::EDITOR_PAD_X - right_w - tokens::EDITOR_GAP,
    };
    let right = Rect {
        left: stage.right + tokens::EDITOR_GAP,
        right: width - tokens::EDITOR_PAD_X,
    };
    let columns_y = (
        header_h + tokens::EDITOR_PAD_TOP,
        height - tokens::EDITOR_PAD_BOTTOM,
    );
    Layout {
        wide: true,
        header_h,
        columns_y,
        left,
        stage,
        right,
        phone_stage_y: columns_y,
        phone_tabs_y: columns_y,
        phone_panel_y: columns_y,
    }
}

/// What a picker lists, and where it puts the pick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Target {
    /// The armor slot, or `None` for the weapon.
    pub slot: Option<usize>,
    pub kind: Kind,
}

impl Target {
    /// The picker's title: "Helmet ornament", "Weapon", "Shader".
    #[must_use]
    pub fn title(self) -> String {
        let place = self.slot.map_or("Weapon", |slot| Slot::ALL[slot].label());
        if self.kind == Kind::Weapon {
            place.to_owned()
        } else {
            format!("{place} {}", self.kind.label().to_lowercase())
        }
    }

    /// The catalog query the picker's list comes from.
    #[must_use]
    pub fn query(self, class: &str) -> String {
        self.query_filtered(class, &[], false)
    }

    /// The same query, narrowed the way the shader tab's filter menu
    /// narrows: only shaders with an in-game effect, and in every one of
    /// `colors` (the API's `effect` and `colors` parameters, which the
    /// server already takes).
    #[must_use]
    pub fn query_filtered(self, class: &str, colors: &[ShaderColor], effect: bool) -> String {
        let mut query = format!("kind={}", self.kind.as_str());
        if self.kind.per_slot()
            && let Some(slot) = self.slot
        {
            query.push_str(&format!("&class={class}&slot={}", SLOTS[slot]));
        }
        if self.kind == Kind::Armor {
            query.push_str("&exotic=false");
        }
        if self.kind == Kind::Shader {
            if effect {
                query.push_str("&effect=true");
            }
            if !colors.is_empty() {
                let names: Vec<&str> = colors.iter().map(|color| color.as_str()).collect();
                query.push_str(&format!("&colors={}", names.join(",")));
            }
        }
        query.push_str("&page_size=100");
        query
    }
}

/// How the picker's list is ordered: the web's `SortControl` names, as its
/// menu offers them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sort {
    #[default]
    Name,
    /// Exotics first.
    Rarity,
    /// By where the item comes from.
    Source,
}

impl Sort {
    pub const ALL: [Self; 3] = [Self::Name, Self::Rarity, Self::Source];

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Name => "Name",
            Self::Rarity => "Rarity",
            Self::Source => "Source",
        }
    }
}

/// What an item's own page says, as the picker's details line reads it:
/// the slot, the season, where it comes from, and what the account owns.
/// Owned state needs a signed-in Bungie account, which the app does not
/// have: `None` is "not checked".
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Detail {
    pub hash: u32,
    pub name: String,
    pub kind: String,
    pub slot: Option<String>,
    pub season: Option<i64>,
    pub source: Option<String>,
    pub owned: Option<bool>,
}

impl Detail {
    /// The line under the picker: "Exotic helmet · Season 21 · Eververse".
    #[must_use]
    pub fn line(&self) -> String {
        let mut parts = Vec::new();
        let mut kind = self.kind.clone();
        if let Some(first) = kind.get_mut(0..1) {
            first.make_ascii_uppercase();
        }
        let kind = match self.slot.as_deref() {
            Some(slot) => format!("{kind} {slot}"),
            None => kind,
        };
        parts.push(kind);
        parts.push(self.season.map_or_else(
            || "Season unknown".to_owned(),
            |season| format!("Season {season}"),
        ));
        if let Some(source) = &self.source {
            parts.push(source.clone());
        }
        parts.push(self.owned.map_or_else(
            || "Owned: not checked".to_owned(),
            |owned| {
                if owned {
                    "Owned".to_owned()
                } else {
                    "Not owned".to_owned()
                }
            },
        ));
        parts.join(" · ")
    }
}

/// The side column's tabs (`PanelTab::SIDE`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Outfit,
    Pose,
}

impl Tab {
    pub const ALL: [Self; 2] = [Self::Outfit, Self::Pose];

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Outfit => "Outfit",
            Self::Pose => "Pose",
        }
    }
}

/// The phone's tabs (`PanelTab::PHONE`): the slots, the look, the pose.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PhoneTab {
    Armor,
    Look,
    Pose,
}

impl PhoneTab {
    pub const ALL: [Self; 3] = [Self::Armor, Self::Look, Self::Pose];

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Armor => "Armor",
            Self::Look => "Look",
            Self::Pose => "Pose",
        }
    }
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

#[cfg(test)]
mod tests {
    use super::{Entry, Panel, PhoneTab, Tab, Target, layout, wide};
    use dfl_types::outfit::Kind;

    fn entry(hash: u32, name: &str) -> Entry {
        Entry {
            hash,
            name: name.to_owned(),
            ..Entry::default()
        }
    }

    fn shaders() -> Vec<Entry> {
        vec![
            entry(1, "3 Connections"),
            entry(2, "Photo Finish"),
            entry(3, "PHOTOGRAPH"),
            entry(4, "Skele-Ghaul"),
        ]
    }

    fn lists() -> [Vec<Entry>; 5] {
        [
            vec![entry(10, "Helmet A"), entry(11, "Helmet B")],
            vec![entry(20, "Arms A"), entry(21, "Arms B")],
            vec![entry(30, "Chest A"), entry(31, "Chest B")],
            vec![entry(40, "Legs A"), entry(41, "Legs B")],
            vec![entry(50, "Mark A"), entry(51, "Mark B")],
        ]
    }

    fn panel() -> Panel {
        Panel::new(
            "titan",
            shaders(),
            Some(entry(1, "3 Connections")),
            [Some(entry(10, "Helmet A")), None, None, None, None],
        )
    }

    #[test]
    fn the_filter_narrows_and_ignores_case() {
        let mut panel = panel();
        assert_eq!(panel.filtered_shaders().len(), 4);
        panel.set_filter("photo");
        let found: Vec<u32> = panel
            .filtered_shaders()
            .iter()
            .map(|entry| entry.hash)
            .collect();
        assert_eq!(found, vec![2, 3], "the filter keeps both spellings");
        panel.set_filter("PHOTO");
        assert_eq!(panel.filtered_shaders().len(), 2);
        panel.set_filter("nothing matches this");
        assert!(panel.filtered_shaders().is_empty());
        panel.set_filter("");
        assert_eq!(panel.filtered_shaders().len(), 4);
    }

    #[test]
    fn a_shader_outside_the_filter_cannot_be_worn() {
        let mut panel = panel();
        panel.set_filter("photo");
        assert!(
            panel.set_shader(1).is_none(),
            "3 Connections is filtered out"
        );
        assert_eq!(panel.shader.as_ref().map(|entry| entry.hash), Some(1));
        assert_eq!(panel.set_shader(3).map(|entry| entry.hash), Some(3));
        assert_eq!(panel.shader.as_ref().map(|entry| entry.hash), Some(3));
    }

    #[test]
    fn a_picker_opens_on_its_target_and_the_same_one_closes() {
        let mut panel = panel();
        let helmet = Target {
            slot: Some(0),
            kind: Kind::Ornament,
        };
        assert!(panel.open(helmet));
        assert_eq!(panel.open_target(), Some(helmet));
        assert_eq!(helmet.title(), "Helmet ornament");
        assert!(!panel.open(helmet), "the open one closes");
        assert_eq!(panel.open_target(), None);
        let weapon = Target {
            slot: None,
            kind: Kind::Weapon,
        };
        assert_eq!(weapon.title(), "Weapon");
        assert_eq!(
            weapon.query("titan"),
            "kind=weapon&page_size=100",
            "a weapon is not per slot"
        );
        assert_eq!(
            helmet.query("titan"),
            "kind=ornament&class=titan&slot=helmet&page_size=100"
        );
    }

    #[test]
    fn opening_a_slot_lists_that_slot_only() {
        let mut panel = panel();
        let entries = panel.open_slot(0, lists()[0].clone());
        assert_eq!(entries.len(), 2);
        assert!(entries.iter().all(|entry| entry.name.starts_with("Helmet")));
        assert_eq!(panel.picker.map(|target| target.slot), Some(Some(0)));
    }

    #[test]
    fn equipping_sets_the_item_and_returns_the_outfit() {
        let mut panel = panel();
        panel.open_slot(0, lists()[0].clone());
        let outfit = panel.equip(0, 11).expect("the entry is in the list");
        assert_eq!(outfit.items, vec![("helmet".to_owned(), 11)]);
        assert_eq!(panel.slots[0].as_ref().map(|entry| entry.hash), Some(11));
    }

    #[test]
    fn an_entry_that_does_not_fit_the_slot_is_refused() {
        let mut panel = panel();
        panel.open_slot(0, lists()[0].clone());
        assert!(
            panel.equip(2, 30).is_none(),
            "a chest entry cannot fill the helmet"
        );
        assert!(panel.equip(1, 11).is_none(), "the slot is not the open one");
        assert_eq!(panel.slots[0].as_ref().map(|entry| entry.hash), Some(10));
    }

    #[test]
    fn an_ornament_is_what_the_slot_wears_over_its_piece() {
        let mut panel = panel();
        panel.open(Target {
            slot: Some(0),
            kind: Kind::Ornament,
        });
        panel.set_entries(vec![entry(90, "AION Flowing Cowl")]);
        panel.choose(90).expect("the ornament is in the list");
        assert_eq!(panel.slots[0].as_ref().map(|entry| entry.hash), Some(10));
        assert_eq!(panel.worn(0).map(|entry| entry.hash), Some(90));
        assert_eq!(panel.outfit().items, vec![("helmet".to_owned(), 90)]);
        panel.ornaments[0] = None;
        assert_eq!(panel.outfit().items, vec![("helmet".to_owned(), 10)]);
    }

    #[test]
    fn a_shader_pick_wears_it_and_a_weapon_pick_hands_it_to_the_stage() {
        let mut panel = panel();
        panel.open(Target {
            slot: Some(0),
            kind: Kind::Shader,
        });
        panel.set_entries(vec![entry(3, "PHOTOGRAPH")]);
        panel.choose(3);
        assert_eq!(panel.shader.as_ref().map(|entry| entry.hash), Some(3));
        panel.open(Target {
            slot: None,
            kind: Kind::Weapon,
        });
        panel.set_entries(vec![entry(77, "Ammit AR2")]);
        panel.choose(77);
        assert_eq!(panel.weapon.as_ref().map(|entry| entry.hash), Some(77));
        assert!(panel.status().contains("Ammit AR2"));
    }

    #[test]
    fn a_seeded_random_look_is_deterministic_and_changes_every_slot() {
        let mut first = panel();
        let mut second = panel();
        let one = first.random_look(lists(), 42);
        let two = second.random_look(lists(), 42);
        assert_eq!(one, two, "one seed, one look");
        assert_eq!(one.items.len(), 5, "one entry per slot");
        for (slot, (_, hash)) in one.items.iter().enumerate() {
            let current = panel().slots[slot].as_ref().map(|entry| entry.hash);
            assert_ne!(Some(*hash), current, "the current item is not re-picked");
        }
        let hashes: Vec<u32> = one.items.iter().map(|(_, hash)| *hash).collect();
        let mut unique = hashes.clone();
        unique.dedup();
        assert_eq!(hashes.len(), unique.len(), "no slot repeats another");
        assert_eq!(
            one.shader,
            Some(first.shader.as_ref().expect("a shader").hash)
        );
        assert_eq!(one.shader, two.shader, "one shader for all of them");
    }

    #[test]
    fn a_draw_that_keeps_the_current_item_still_moves_on() {
        let mut panel = panel();
        // Every draw lands on index 0: Helmet A is the current helmet, so
        // the pool without it is what index 0 of the slot picks.
        let outfit = panel.random_look_with(lists(), &mut |_| 0);
        assert_eq!(outfit.items[0].1, 11, "the only other helmet");
        for (slot, (_, hash)) in outfit.items.iter().enumerate().skip(1) {
            assert_eq!(*hash, lists()[slot][0].hash);
        }
        assert_eq!(outfit.shader, Some(1), "index 0 of the shaders");
    }

    #[test]
    fn a_single_candidate_is_the_current_item() {
        let mut panel = Panel::new(
            "titan",
            vec![entry(1, "Only")],
            None,
            std::array::from_fn(|_| None),
        );
        let mut lists = lists();
        lists[0] = vec![entry(10, "Only Helmet")];
        panel.slots[0] = Some(entry(10, "Only Helmet"));
        let outfit = panel.random_look(lists, 7);
        assert_eq!(outfit.items[0].1, 10, "the only option is the current one");
    }

    /// The layout table: the web editor at 1600, 1000 and 390 px.
    #[test]
    fn the_columns_are_the_web_editors_at_the_three_widths() {
        // 1600: two 300 columns, 16 apart, 20 page padding, the stage left.
        let page = layout(1600.0, 1000.0, [false; 2]);
        assert!(page.wide);
        assert_eq!(page.header_h, 57.0, "8 + 40 + 8 + the hairline");
        assert_eq!(page.columns_y, (71.0, 982.0), "14 above, 18 below");
        assert_eq!((page.left.left, page.left.right), (20.0, 320.0));
        assert_eq!((page.stage.left, page.stage.right), (336.0, 1264.0));
        assert_eq!((page.right.left, page.right.right), (1280.0, 1580.0));
        assert_eq!(page.stage.width(), 928.0);

        // 1000: the same columns, the stage takes what is left.
        let page = layout(1000.0, 1000.0, [false; 2]);
        assert_eq!((page.stage.left, page.stage.right), (336.0, 664.0));
        assert_eq!(page.stage.width(), 328.0, "1000 - 40 - 600 - 32");
        let folded = layout(1000.0, 1000.0, [true, false]);
        assert_eq!(
            (folded.left.left, folded.left.right),
            (20.0, 118.0),
            "98 slim"
        );
        assert_eq!(folded.stage.width(), 530.0);

        // 390 x 844: the phone layout: the stage on top, tabs, panel.
        let phone = layout(390.0, 844.0, [false; 2]);
        assert!(!phone.wide);
        assert_eq!(phone.header_h, 57.0);
        assert_eq!(
            phone.stage,
            super::Rect {
                left: 8.0,
                right: 382.0
            }
        );
        // 844 * 0.55 = 464.2: the stage keeps 55% of the screen.
        assert!(
            (phone.phone_stage_y.1 - 529.2).abs() < 0.01,
            "{:?}",
            phone.phone_stage_y
        );
        assert_eq!(phone.phone_stage_y.0, 65.0);
        assert!((phone.phone_tabs_y.1 - phone.phone_tabs_y.0 - 36.0).abs() < 1e-4);
        assert!((phone.phone_panel_y.1 - 836.0).abs() < 1e-4);
        assert!(!wide(760.0), "(max-width: 760px) is the phone's");
        assert!(wide(760.5) && wide(1200.0));
    }

    #[test]
    fn the_shader_filters_are_and_together_and_two_colors_at_most() {
        use dfl_types::catalog::ShaderColor;
        let mut panel = panel();
        let mut red = entry(2, "Photo Finish");
        red.colors = vec![ShaderColor::Red, ShaderColor::Black];
        red.animated = true;
        let mut blue = entry(3, "PHOTOGRAPH");
        blue.colors = vec![ShaderColor::Blue];
        let plain = entry(4, "Skele-Ghaul");
        panel.open(Target {
            slot: Some(0),
            kind: Kind::Shader,
        });
        panel.set_entries(vec![plain.clone(), red.clone(), blue.clone()]);
        assert_eq!(panel.filtered_entries().len(), 3);
        panel.toggle_color(ShaderColor::Red);
        assert_eq!(panel.filtered_entries().len(), 1, "red only");
        panel.with_effect = true;
        assert_eq!(panel.filtered_entries().len(), 1, "red and a game effect");
        panel.toggle_color(ShaderColor::Blue);
        assert_eq!(
            panel.filtered_entries().len(),
            0,
            "red and blue at once: nothing has both"
        );
        panel.toggle_color(ShaderColor::Black);
        assert_eq!(
            panel.colors,
            vec![ShaderColor::Blue, ShaderColor::Black],
            "past two, the first chosen goes"
        );
        assert_eq!(panel.filters_active(), 3);
        panel.clear_filters();
        assert_eq!(panel.filters_active(), 0);
        assert_eq!(panel.filtered_entries().len(), 3);
        let target = Target {
            slot: Some(0),
            kind: Kind::Shader,
        };
        assert!(
            target
                .query_filtered(KIND_CLASS, &[ShaderColor::Red], true)
                .contains("&effect=true&colors=red&page_size=100")
        );
    }

    const KIND_CLASS: &str = "titan";

    #[test]
    fn the_picker_orders_by_name_rarity_or_source() {
        let mut panel = panel();
        panel.open(Target {
            slot: Some(0),
            kind: Kind::Armor,
        });
        let mut exotic = entry(1, "Alpha");
        exotic.exotic = true;
        exotic.source = Some("Raid".to_owned());
        let mut common = entry(2, "Beta");
        common.source = Some("Eververse".to_owned());
        panel.set_entries(vec![common.clone(), exotic.clone()]);
        assert_eq!(
            panel
                .filtered_entries()
                .iter()
                .map(|entry| entry.name.as_str())
                .collect::<Vec<_>>(),
            ["Alpha", "Beta"]
        );
        panel.sort = super::Sort::Rarity;
        assert_eq!(panel.filtered_entries()[0].hash, 1, "exotic first");
        panel.sort = super::Sort::Source;
        assert_eq!(
            panel.filtered_entries()[0].source.as_deref(),
            Some("Eververse")
        );
        panel.sort_reversed = true;
        assert_eq!(panel.filtered_entries()[0].hash, 1, "and reversed");
        assert_eq!(
            super::Sort::ALL.map(super::Sort::label),
            ["Name", "Rarity", "Source"]
        );
    }

    #[test]
    fn a_presets_angles_move_the_pose_and_the_status_names_it() {
        use dfl_types::pose::Preset;
        let mut panel = panel();
        assert_eq!(panel.pose, Preset::Relaxed);
        assert!(panel.status().contains("Relaxed"));
        panel.pose = Preset::HandOnHip;
        assert!(panel.status().contains("Hand on hip"));
        assert_eq!(panel.pose_label(), "Hand on hip");
        let angles = dfl_types::pose::PoseAngles::preset(Preset::HandOnHip);
        assert!(angles.bones().count() > 10, "the pose turns real bones");
    }

    #[test]
    fn a_detail_line_says_what_the_item_is_and_what_is_unknown() {
        let detail = super::Detail {
            hash: 1,
            name: "Helm".to_owned(),
            kind: "armor".to_owned(),
            slot: Some("helmet".to_owned()),
            season: Some(21),
            source: Some("Eververse".to_owned()),
            owned: None,
        };
        assert_eq!(
            detail.line(),
            "Armor helmet · Season 21 · Eververse · Owned: not checked"
        );
        let unknown = super::Detail {
            season: None,
            owned: Some(true),
            ..detail
        };
        assert!(unknown.line().contains("Season unknown"));
        assert!(unknown.line().ends_with("Owned"));
    }

    #[test]
    fn the_tabs_are_the_web_editors_in_order() {
        assert_eq!(Tab::ALL.map(Tab::label), ["Outfit", "Pose"]);
        assert_eq!(
            PhoneTab::ALL.map(PhoneTab::label),
            ["Armor", "Look", "Pose"]
        );
    }
}
