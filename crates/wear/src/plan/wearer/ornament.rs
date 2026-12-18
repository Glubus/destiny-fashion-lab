//! The ornament socket: which ornament the outfit asks for, and whether the
//! equipped piece takes it.

use catalog::items::ModelExt as _;
use catalog::items::{self, Kind, Slot};
use dfl_types::guardian::Class;

use super::{Equipped, Wearer};
use crate::{
    outcome::Outcome,
    plan::{
        Plan,
        sockets::{CosmeticSockets, DEFAULT_ORNAMENTS},
    },
};

impl Wearer<'_> {
    /// The ornament the outfit asks for on a piece worn as `worn`: its
    /// ornament, else its own piece when that is another look (the game's
    /// transmog). `None`: the base look.
    pub(super) fn wanted_ornament(
        &self,
        piece: Option<u32>,
        ornament: Option<u32>,
        worn: Option<u32>,
    ) -> Option<u32> {
        ornament
            .or_else(|| piece.filter(|piece| worn.is_none_or(|worn| !self.same_look(*piece, worn))))
    }

    /// The ornament socket of the equipped piece gets the outfit's
    /// ornament. Without one, the outfit's `piece` is the look: on another
    /// piece it goes in the socket as the game's transmog does, and only the
    /// same piece (or one of the same look) keeps its default ornament.
    pub(super) fn plan_ornament(
        &self,
        slot: Slot,
        piece: Option<u32>,
        wish: Option<u32>,
        equipped: &Equipped,
        found: &CosmeticSockets,
    ) -> Plan {
        let Some(socket) = &found.ornament else {
            return Plan::skip("this piece has no ornament socket");
        };
        let from_piece = wish.is_none();
        let wish = self.wanted_ornament(piece, wish, Some(equipped.item_hash));
        let Some(hash) = wish else {
            // The base look: whatever default the socket holds is it.
            let current = equipped.plug_in(socket.index);
            return if current.is_some_and(|plug| DEFAULT_ORNAMENTS.contains(&plug)) {
                Plan::Settled(Outcome::AlreadyInPlace)
            } else {
                equipped.insert(socket.index, socket.default_plug)
            };
        };
        // An ornament, or an armor piece: the game's transmog puts the
        // armor itself in the ornament socket.
        let Some(ornament) = self.catalog.get(&hash).filter(|plug| {
            plug.kind == Kind::Ornament.as_str() || plug.kind == Kind::Armor.as_str()
        }) else {
            return Plan::skip("this ornament is not in the catalog");
        };
        if let Some(misfit) = self.misfit(ornament, slot, equipped) {
            return Plan::skip(self.misfit_reason(ornament, &misfit, from_piece, equipped));
        }
        if equipped.plug_in(socket.index) == Some(hash) {
            return Plan::Settled(Outcome::AlreadyInPlace);
        }
        equipped.insert(socket.index, hash)
    }

    /// Why `ornament` does not fit the equipped piece, judged against the
    /// catalog's entry of the piece when there is one.
    fn misfit(&self, ornament: &items::Model, slot: Slot, equipped: &Equipped) -> Option<String> {
        match self.catalog.get(&equipped.item_hash) {
            Some(piece) => ornament.ornament_misfit(piece),
            None if ornament.kind == Kind::Ornament.as_str() => {
                self.misfit_unlisted(ornament, slot, equipped)
            }
            None => Some("cannot be checked: the equipped piece is not in the catalog".to_owned()),
        }
    }

    /// [`Self::misfit`] for a piece the catalog does not hold: only what the
    /// definition and the character tell, for a true ornament.
    fn misfit_unlisted(
        &self,
        ornament: &items::Model,
        slot: Slot,
        equipped: &Equipped,
    ) -> Option<String> {
        let class = self.character.class().map(Class::as_str);
        if ornament.slot.as_deref() != Some(slot.as_str())
            || ornament.class.as_deref().is_some_and(|c| Some(c) != class)
        {
            Some("does not fit this piece".to_owned())
        } else if ornament.exotic && !equipped.definition.is_exotic() {
            Some("is an exotic ornament: it only fits exotic armor".to_owned())
        } else {
            None
        }
    }

    /// The report of a misfit. The outfit's piece itself says what to wear
    /// for its look.
    fn misfit_reason(
        &self,
        ornament: &items::Model,
        misfit: &str,
        from_piece: bool,
        equipped: &Equipped,
    ) -> String {
        let worn_exotic = self
            .catalog
            .get(&equipped.item_hash)
            .is_some_and(|worn| worn.exotic);
        match (from_piece, ornament.exotic, worn_exotic) {
            (true, true, _) => format!(
                "{} is exotic: equip it in game, then try again",
                ornament.name
            ),
            (true, false, true) => format!(
                "an exotic is worn here: equip a legendary piece to show {}",
                ornament.name
            ),
            _ => format!("{} {misfit}", ornament.name),
        }
    }

    /// Whether `a` and `b` are the same piece, or pieces of the same look.
    fn same_look(&self, a: u32, b: u32) -> bool {
        a == b
            || matches!(
                (self.catalog.get(&a), self.catalog.get(&b)),
                (Some(a), Some(b)) if !a.look_key.is_empty() && a.look_key == b.look_key
            )
    }
}
