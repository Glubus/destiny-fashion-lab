//! Which game an item comes from. Bungie reuses hashes across the games
//! (the armor buckets and the dye channels have the same ones), so an item
//! is known by its game and its hash together.

use serde::{Deserialize, Serialize};

/// The game of an item. Destiny 2 unless said otherwise: everything stored
/// before Destiny 1 items existed is Destiny 2.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum Game {
    #[default]
    Destiny2,
    /// Destiny 1 (`destiny_content` on the CDN). Its files share the
    /// Destiny 2 formats, but a few fields mean something else.
    Destiny1,
}

impl Game {
    pub const ALL: [Self; 2] = [Self::Destiny2, Self::Destiny1];

    /// The spelling of the API and of the database.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Destiny2 => "destiny2",
            Self::Destiny1 => "destiny1",
        }
    }

    /// The game whose [`Self::as_str`] is `text`.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|game| game.as_str() == text)
    }

    /// The short name the editor shows: `D2`, `D1`.
    #[must_use]
    pub const fn short(self) -> &'static str {
        match self {
            Self::Destiny2 => "D2",
            Self::Destiny1 => "D1",
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Destiny2 => "Destiny 2",
            Self::Destiny1 => "Destiny 1",
        }
    }

    /// Whether this is Destiny 2, the game a payload leaves unsaid.
    #[must_use]
    #[allow(clippy::trivially_copy_pass_by_ref)] // serde's `skip_serializing_if` passes a reference
    pub const fn is_destiny2(&self) -> bool {
        matches!(self, Self::Destiny2)
    }
}

/// An item of the catalog, by its game and its hash in that game.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ItemId {
    pub game: Game,
    pub hash: u32,
}

impl ItemId {
    #[must_use]
    pub const fn new(game: Game, hash: u32) -> Self {
        Self { game, hash }
    }

    /// A Destiny 2 item: the weapons, the default armor, every item of an
    /// outfit that does not say otherwise.
    #[must_use]
    pub const fn destiny2(hash: u32) -> Self {
        Self::new(Game::Destiny2, hash)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spells_each_game_as_the_api_does() {
        for game in Game::ALL {
            let json = serde_json::to_string(&game).expect("serializes");
            assert_eq!(json, format!("\"{}\"", game.as_str()));
            assert_eq!(Game::parse(game.as_str()), Some(game));
        }
        assert_eq!(Game::parse("destiny3"), None);
    }
}
