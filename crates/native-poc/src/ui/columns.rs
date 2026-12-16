//! The editor's side columns: the armor cards and the outfit panel.

use glubus_ui::gpui::tokens::{self, px};
use glubus_ui::gpui::{ColumnHead, ItemTile, Segmented, SlotCard, SlotLine, side_panel};
use gpui::{Context, MouseMoveEvent, div, prelude::*};

use super::Shell;
use crate::panel::{self, Entry, Layout, Tab, Target};
use dfl_types::outfit::Kind;

/// The name a card shows for an empty slot.
const NO_ITEM: &str = "—";

fn name_of(entry: Option<&Entry>) -> String {
    entry.map_or_else(|| NO_ITEM.to_owned(), |entry| entry.name.clone())
}

impl Shell {
    /// One armor slot's card: the piece (or its ornament), the ornament's and the shader's small tiles.
    pub(super) fn slot_card(
        &self,
        slot: usize,
        collapsed: bool,
        cx: &mut Context<Self>,
    ) -> SlotCard {
        let piece = self.panel.slots[slot].as_ref();
        let ornament = self.panel.ornaments[slot].as_ref();
        let worn = ornament.or(piece);
        let active = self
            .panel
            .picker
            .is_some_and(|target| target.slot == Some(slot));
        let label = dfl_types::outfit::Slot::ALL[slot].label();
        let open = |kind: Kind| {
            let target = Target {
                slot: Some(slot),
                kind,
            };
            cx.listener(
                move |this: &mut Self, _event: &gpui::ClickEvent, _window, cx| {
                    this.open(target, cx);
                    cx.notify();
                },
            )
        };
        let big = ItemTile::big(("tile-big", slot), self.entry_icon(worn))
            .selected(active)
            .on_click(open(Kind::Ornament));
        let (first_label, first_value) = if ornament.is_some() {
            ("Armor", name_of(piece))
        } else {
            ("Ornament", "Default".to_owned())
        };
        let card = SlotCard::new(("card", slot), label, name_of(worn), big)
            .h_full()
            .active(active)
            .collapsed(collapsed)
            .mini(
                ItemTile::mini(("tile-ornament", slot), self.entry_icon(worn))
                    .on_click(open(Kind::Ornament)),
            )
            .mini(
                ItemTile::mini(
                    ("tile-shader", slot),
                    self.entry_icon(self.panel.shader.as_ref()),
                )
                .on_click(open(Kind::Shader)),
            )
            .line(SlotLine::new(first_label, first_value))
            .line(SlotLine::new("Shader", self.panel.shader_name()));
        match worn.cloned() {
            Some(entry) => self.with_hover_card(card, entry, cx),
            None => card,
        }
    }

    /// `element` opens `entry`'s hover card while the pointer is over it.
    pub(super) fn with_hover_card<E: StatefulInteractiveElement>(
        &self,
        element: E,
        entry: Entry,
        cx: &mut Context<Self>,
    ) -> E {
        let hash = entry.hash;
        element
            .on_mouse_move(
                cx.listener(move |this, event: &MouseMoveEvent, _window, cx| {
                    let at = (event.position.x.into(), event.position.y.into());
                    if this.hover_entry_at(entry.clone(), at) {
                        cx.notify();
                    }
                }),
            )
            .on_hover(cx.listener(move |this, hovered: &bool, _window, cx| {
                if !*hovered && this.leave_hover(hash) {
                    cx.notify();
                }
            }))
    }

    /// A column's heading: its name, and the button that folds it.
    pub(super) fn column_head(
        &self,
        label: &'static str,
        column: usize,
        cx: &mut Context<Self>,
    ) -> ColumnHead {
        ColumnHead::new(("fold", column), label, self.panel.collapsed[column])
            .right(column == 1)
            .on_toggle(cx.listener(move |this, _event, _window, cx| {
                this.panel.collapsed[column] = !this.panel.collapsed[column];
                cx.notify();
            }))
    }

    /// The left column: the five armor cards, its heading and its toggle.
    pub(super) fn armor_column(&self, layout: &Layout, cx: &mut Context<Self>) -> gpui::Div {
        let collapsed = self.panel.collapsed[0] && layout.wide;
        let (top, bottom) = layout.columns_y;
        let cards_h = (bottom - top - tokens::COL_HEAD_H - tokens::COL_GAP).max(tokens::COL_HEAD_H);
        let mut cards = div()
            .id("armor-cards")
            .flex()
            .flex_col()
            .gap(px(tokens::COL_GAP))
            .min_h_0()
            .h(px(cards_h))
            .flex_1()
            .overflow_y_scroll();
        for slot in 0..panel::SLOTS.len() {
            let card = self.slot_card(slot, collapsed, cx);
            cards = cards.child(if layout.wide {
                div().flex_1().max_h(px(tokens::CARD_MAX_H)).child(card)
            } else {
                div().child(card)
            });
        }
        div()
            .flex()
            .flex_col()
            .gap(px(tokens::COL_GAP))
            .w(px(layout.left.width()))
            .child(self.column_head("Armor", 0, cx))
            .child(cards)
    }

    /// The right column: the outfit panel, its heading and its toggle.
    pub(super) fn outfit_column(&self, layout: &Layout, cx: &mut Context<Self>) -> gpui::Div {
        let collapsed = self.panel.collapsed[1] && layout.wide;
        let (top, bottom) = layout.columns_y;
        let column = div()
            .flex()
            .flex_col()
            .gap(px(tokens::COL_GAP))
            .w(px(layout.right.width()))
            .h(px((bottom - top).max(tokens::COL_HEAD_H)))
            .child(self.column_head("Outfit", 1, cx));
        if collapsed {
            return column;
        }
        let selected = Tab::ALL.iter().position(|tab| *tab == self.panel.tab);
        let tabs = Segmented::new(
            "outfit-tabs",
            Tab::ALL.iter().map(|tab| tab.label()),
            selected,
        )
        .on_select(cx.listener(|this, index: &usize, _window, cx| {
            this.panel.tab = Tab::ALL[*index];
            cx.notify();
        }));
        let content = match self.panel.tab {
            Tab::Outfit => self.weapon_card(cx).into_any_element(),
            Tab::Pose => self.pose_panel(cx),
        };
        column.child(side_panel(tabs).flex_1().min_h_0().child(content))
    }

    /// The weapon in hand and its shader, the Outfit tab's card.
    pub(super) fn weapon_card(&self, cx: &mut Context<Self>) -> SlotCard {
        let active = self
            .panel
            .picker
            .is_some_and(|target| target.slot.is_none());
        let weapon = self.panel.weapon.as_ref();
        let open = |kind: Kind| {
            let target = Target { slot: None, kind };
            cx.listener(
                move |this: &mut Self, _event: &gpui::ClickEvent, _window, cx| {
                    this.open(target, cx);
                    cx.notify();
                },
            )
        };
        let big = ItemTile::big("weapon-tile", self.entry_icon(weapon))
            .selected(active)
            .on_click(open(Kind::Weapon));
        SlotCard::new("weapon-card", "Weapon", name_of(weapon), big)
            .active(active)
            .mini(
                ItemTile::mini("weapon-shader", self.entry_icon(self.panel.shader.as_ref()))
                    .on_click(open(Kind::Shader)),
            )
            .line(SlotLine::new("Shader", self.panel.shader_name()))
    }
}
