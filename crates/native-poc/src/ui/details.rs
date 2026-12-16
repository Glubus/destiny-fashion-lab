//! The picker's details line and the hover cards over tiles.

use gpui::{IntoElement, div, img, prelude::*};

use super::Shell;
use crate::log::detail;
use crate::panel::{self, Entry, Target};
use dfl_types::outfit::Kind;
use glubus_ui::gpui::tokens::{self, px};

impl Shell {
    /// The detail of the entry `hash`, from the cache, or a request in
    /// flight. `/api/items/{hash}` is one small JSON, through the store.
    pub(super) fn ensure_detail(&mut self, hash: u32) {
        if self.details.contains_key(&hash)
            || self
                .detail_loading
                .as_ref()
                .is_some_and(|(_, at)| *at == hash)
        {
            return;
        }
        let origin = self.origin.clone();
        let net = self.net.clone();
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build();
            let result = match runtime {
                Ok(runtime) => runtime
                    .block_on(net.text(&format!("{origin}/api/items/{hash}")))
                    .map_err(|error| error.to_string())
                    .and_then(|text| {
                        serde_json::from_str::<DetailDocument>(&text)
                            .map_err(|error| error.to_string())
                    })
                    .map(|document| panel::Detail {
                        hash,
                        name: document.name,
                        kind: document.kind,
                        slot: document.slot,
                        season: document.season,
                        source: document.source,
                        owned: None,
                    }),
                Err(error) => Err(error.to_string()),
            };
            let _ = sender.send(result);
        });
        self.detail_loading = Some((receiver, hash));
    }

    /// Installs a detail the loader fetched.
    pub(super) fn poll_detail(&mut self) -> bool {
        let Some((receiver, _)) = &self.detail_loading else {
            return false;
        };
        match receiver.try_recv() {
            Ok(Ok(detail)) => {
                self.details.insert(detail.hash, detail);
                self.detail_loading = None;
                true
            }
            Ok(Err(error)) => {
                detail!("ui: item detail failed: {error}");
                self.detail_loading = None;
                true
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => false,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.detail_loading = None;
                true
            }
        }
    }

    /// The hash the target holds now.
    pub(super) fn current_hash(&self, target: Target) -> Option<u32> {
        match (target.slot, target.kind) {
            (Some(slot), Kind::Armor) => self.panel.slots[slot].as_ref().map(|e| e.hash),
            (Some(slot), Kind::Ornament) => self.panel.worn(slot).map(|e| e.hash),
            (Some(_), Kind::Shader) | (None, Kind::Shader) => {
                self.panel.shader.as_ref().map(|e| e.hash)
            }
            (None, Kind::Weapon) => self.panel.weapon.as_ref().map(|e| e.hash),
            (Some(_), Kind::Weapon) | (None, Kind::Armor) | (None, Kind::Ornament) => None,
        }
    }

    /// The hovered item's hash.
    #[must_use]
    pub fn hover_hash(&self) -> Option<u32> {
        self.hover.as_ref().map(|entry| entry.hash)
    }

    /// The window size the hover card is clamped inside.
    pub fn set_window_size(&mut self, size: (f32, f32)) {
        self.window_size = size;
    }

    /// Points the hover card at `entry` at `at` (window pixels). Returns
    /// whether anything changed, so a mouse move inside one tile does not
    /// repaint.
    pub fn hover_entry_at(&mut self, entry: Entry, at: (f32, f32)) -> bool {
        if self.hover_locked {
            return false;
        }
        let moved = (self.hover_at.0 - at.0).abs() >= 2.0 || (self.hover_at.1 - at.1).abs() >= 2.0;
        let changed = self.hover.as_ref().map(|shown| shown.hash) != Some(entry.hash) || moved;
        if changed {
            self.ensure_detail(entry.hash);
            self.hover = Some(entry);
            self.hover_at = at;
        }
        changed
    }

    /// Drops the card when the pointer leaves the tile whose hash it shows.
    pub fn leave_hover(&mut self, hash: u32) -> bool {
        if self.hover_hash() == Some(hash) && !self.hover_locked {
            self.hover = None;
            return true;
        }
        false
    }

    pub fn clear_hover(&mut self) {
        self.hover = None;
        self.hover_locked = false;
    }

    /// The card's top-left: beside the cursor (never under it) and inside
    /// the window, so the tile still gets the click.
    #[must_use]
    pub fn hover_rect(at: (f32, f32), window: (f32, f32), card: (f32, f32)) -> (f32, f32) {
        let gap = tokens::INSET_LG;
        let mut x = at.0 + gap;
        if x + card.0 > window.0 - gap {
            x = at.0 - card.0 - gap;
        }
        let mut y = at.1 + gap;
        if y + card.1 > window.1 - gap {
            y = at.1 - card.1 - gap;
        }
        (
            x.clamp(gap, (window.0 - card.0 - gap).max(gap)),
            y.clamp(gap, (window.1 - card.1 - gap).max(gap)),
        )
    }

    /// The capture harness's hover: the picker's first tile, its card open.
    pub fn demo_hover(&mut self, at: (f32, f32)) {
        let entry = self.panel.shader.clone().or_else(|| {
            self.panel
                .filtered_entries()
                .first()
                .map(|entry| (*entry).clone())
        });
        if let Some(entry) = entry {
            eprintln!(
                "demo {} at {at:?} shader {:?}",
                entry.name,
                self.panel.shader.as_ref().map(|e| &e.name)
            );
            self.hover_entry_at(entry, at);
            self.hover_locked = true;
        } else {
            eprintln!(
                "demo: no entry, shader {:?}",
                self.panel.shader.as_ref().map(|e| &e.name)
            );
        }
    }

    /// The floating card: icon, name, kind/slot, season, source, the
    /// shader's palette and the owned state. No handlers, and never placed
    /// under the cursor, so a click still lands on the tile.
    pub(super) fn hover_card(&self) -> gpui::AnyElement {
        let Some(entry) = &self.hover else {
            return div().hidden().into_any_element();
        };
        let detail = self.details.get(&entry.hash);
        let mut kind = detail.map_or_else(
            || "Item".to_owned(),
            |detail| {
                let mut kind = detail.kind.clone();
                if let Some(first) = kind.get_mut(0..1) {
                    first.make_ascii_uppercase();
                }
                match detail.slot.as_deref() {
                    Some(slot) => format!("{kind} {slot}"),
                    None => kind,
                }
            },
        );
        if kind == "Item"
            && let Some(slot) = self
                .panel
                .picker
                .and_then(|target| target.slot)
                .map(|slot| panel::SLOTS[slot])
        {
            kind = format!(
                "{} {}",
                self.panel.picker.map_or("", |t| t.kind.label()),
                slot
            );
        }
        let season = detail.and_then(|detail| detail.season).map_or_else(
            || "Season unknown".to_owned(),
            |season| format!("Season {season}"),
        );
        let source = detail
            .and_then(|detail| detail.source.clone())
            .or_else(|| entry.source.clone())
            .unwrap_or_else(|| "Source unknown".to_owned());
        let owned = detail.and_then(|detail| detail.owned).map_or_else(
            || "Owned: not checked".to_owned(),
            |owned| {
                if owned {
                    "Owned".to_owned()
                } else {
                    "Not owned".to_owned()
                }
            },
        );
        let card = (
            tokens::COL_W - 2.0 * tokens::PANEL_PAD,
            tokens::COL_W * 0.82,
        );
        let (x, y) = Self::hover_rect(self.hover_at, self.window_size, card);
        eprintln!(
            "hover card at {x:.0},{y:.0} from {:?} window {:?}",
            self.hover_at, self.window_size
        );
        let icon = entry.icon.as_deref().and_then(|icon| self.icon_path(icon));
        let icon = match icon {
            Some(path) => img(path)
                .w(px(tokens::TILE_BIG))
                .h(px(tokens::TILE_BIG))
                .rounded(px(tokens::TILE_RADIUS))
                .into_any_element(),
            None => div()
                .w(px(tokens::TILE_BIG))
                .h(px(tokens::TILE_BIG))
                .rounded(px(tokens::TILE_RADIUS))
                .bg(tokens::PLATE_RAISED)
                .into_any_element(),
        };
        let mut body = div()
            .id("hover-card")
            .absolute()
            .left(px(x))
            .top(px(y))
            .flex()
            .flex_col()
            .gap(px(tokens::INSET_SM))
            .p(px(tokens::PANEL_PAD))
            .w(px(card.0))
            .rounded(px(tokens::FLY_RADIUS))
            .border_1()
            .border_color(tokens::BORDER_STRONG)
            .bg(tokens::FLY_BG)
            .shadow(vec![
                gpui::BoxShadow::new(
                    px(0.0),
                    px(tokens::SHADOW_3_Y),
                    tokens::SHADOW_3_COLOR.into(),
                )
                .blur_radius(px(tokens::SHADOW_3_BLUR)),
            ])
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(px(tokens::INSET_MD))
                    .child(icon)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_size(px(tokens::CARD_NAME_FS))
                                    .font_weight(tokens::weight(tokens::CARD_NAME_WEIGHT))
                                    .font_family(tokens::FONT_DISPLAY)
                                    .line_clamp(2)
                                    .child(entry.name.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(tokens::FS_XS))
                                    .text_color(tokens::TEXT_3)
                                    .child(kind),
                            )
                            .child(
                                div()
                                    .text_size(px(tokens::FS_XS))
                                    .text_color(tokens::TEXT_2)
                                    .child(format!("{season} · {source}")),
                            ),
                    ),
            );
        if let Some(palette) = &entry.palette {
            let rows = [
                ("Plate", &palette.plate),
                ("Cloth", &palette.cloth),
                ("Suit", &palette.suit),
            ];
            let mut swatches = div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .text_size(px(tokens::FS_XS))
                .text_color(tokens::TEXT_3);
            for (label, tints) in rows {
                let mut row = div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(tokens::INSET_SM))
                    .child(div().w(px(tokens::CARD_LINE_LABEL_W)).child(label));
                for tint in tints.iter() {
                    row = row.child(
                        div()
                            .w(px(tokens::H_SM * 0.7))
                            .h(px(tokens::H_SM * 0.7))
                            .rounded(px(tokens::RADIUS_MD))
                            .border_1()
                            .border_color(tokens::BORDER_STRONG)
                            .bg(tokens::hex(tint)),
                    );
                }
                swatches = swatches.child(row);
            }
            body = body.child(swatches);
        }
        body.child(
            div()
                .text_size(px(tokens::FS_XS))
                .text_color(tokens::TEXT_3)
                .child(owned),
        )
        .child(
            div()
                .text_size(px(tokens::FS_XS))
                .text_color(tokens::TEXT_3)
                .child("Save needs a Bungie sign-in"),
        )
        .into_any_element()
    }

    /// Whether the pick's own page has landed in the detail cache.
    #[must_use]
    pub fn has_detail(&self, hash: u32) -> bool {
        self.details
            .get(&hash)
            .is_some_and(|detail| !detail.name.is_empty())
    }

    /// The hash of what a picker target holds: the test's way to ask what
    /// the details line belongs to.
    #[must_use]
    pub fn held_hash(&self, target: Target) -> Option<u32> {
        self.current_hash(target)
    }

    /// The details line under the picker: the slot, the season and where
    /// the pick comes from, from `/api/items/{hash}` once it has landed.
    #[must_use]
    pub fn detail_line(&self, target: Target) -> String {
        self.detail_text(target)
    }

    /// The details line under the picker: the slot, the season and where
    /// the pick comes from, from `/api/items/{hash}` once it has landed.
    pub(super) fn detail_text(&self, target: Target) -> String {
        let Some(hash) = self.current_hash(target) else {
            return "Nothing picked".to_owned();
        };
        if let Some(detail) = self.details.get(&hash) {
            return format!("{} · {}", detail.line(), "Save needs a Bungie sign-in");
        }
        let name = self
            .panel
            .slots
            .iter()
            .flatten()
            .chain(self.panel.ornaments.iter().flatten())
            .chain(self.panel.shader.iter())
            .chain(self.panel.weapon.iter())
            .find(|entry| entry.hash == hash)
            .map_or("Item", |entry| entry.name.as_str());
        format!("{name} · Season unknown · Owned: not checked · Save needs a Bungie sign-in")
    }

    /// The name of what a picker's target holds.
    pub(super) fn equipped(&self, target: Target) -> String {
        let entry = match (target.slot, target.kind) {
            (Some(slot), Kind::Armor) => self.panel.slots[slot].as_ref(),
            (Some(slot), Kind::Ornament) => self.panel.worn(slot),
            (Some(_), Kind::Shader) | (None, Kind::Shader) => self.panel.shader.as_ref(),
            (None, Kind::Weapon) => self.panel.weapon.as_ref(),
            (Some(_), Kind::Weapon) | (None, Kind::Armor) | (None, Kind::Ornament) => None,
        };
        entry.map_or_else(|| "none".to_owned(), |entry| entry.name.clone())
    }
}

/// The fields of `/api/items/{hash}` the details line reads.
#[derive(serde::Deserialize)]
struct DetailDocument {
    name: String,
    kind: String,
    #[serde(default)]
    slot: Option<String>,
    #[serde(default)]
    season: Option<i64>,
    #[serde(default)]
    source: Option<String>,
}
