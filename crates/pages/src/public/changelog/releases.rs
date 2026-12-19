//! The releases of the site, newest first.

use glubus_ui::{Change, UpdateRelease};

/// Every release, newest first; the first is the app's own version. Each
/// change is a plain sentence about what a player sees.
pub const RELEASES: &[UpdateRelease] = &[
    UpdateRelease {
        version: "0.6.0",
        date: "2026-12-19",
        changes: &[
            Change::new(
                "Destiny 1 armor: switch the armor picker from D2 to D1 to dress any slot in a Destiny 1 piece, marked D1, beside Destiny 2 pieces. It wears Destiny 1 shaders only and takes no ornament.",
            ),
            Change::new(
                "Share links, saved outfits and the 3D model export keep the Destiny 1 pieces. Export to DIM and Set on one of your loadouts leave them out, as DIM and the game know Destiny 2 gear only.",
            ),
        ],
    },
    UpdateRelease {
        version: "0.5.0",
        date: "2026-12-19",
        changes: &[
            Change::new(
                "Search the gallery by outfit name, tag or creator. Put # before a word to look in tags only, @ to look at creators only.",
            ),
            Change::new(
                "Actions > Export 3D model (.glb) saves the guardian as shown, in its pose, to open in Blender or any 3D viewer. Parts are colored by their dyes; game textures are not included.",
            ),
            Change::new(
                "Pick the site's accent color in the footer: one of the subclass colors, or any other. This browser remembers it.",
            ),
            Change::improved(
                "The mouse wheel zooms toward the point under the cursor instead of the center.",
            ),
            Change::improved(
                "Parts drawn with the game's own effect materials, like the glowing cracks of Verity's Brow, now show.",
            ),
            Change::improved(
                "On a hunter, helmets that take the cloak's hood off in game (Couturier Mask, Omnioculus Mask, Blanka, Chromacloak Visage, Autonomous Flayer Mask and others) hide it here too.",
            ),
        ],
    },
    UpdateRelease {
        version: "0.4.0",
        date: "2026-12-17",
        changes: &[
            Change::new("Like a shared outfit, and see how many others did."),
            Change::new(
                "Comment under a shared outfit: the newest first, and its author or the outfit's creator can delete a comment. Sign in with Bungie to write one.",
            ),
            Change::new(
                "Give an outfit up to 8 tags of your own, then open the gallery on a tag to see the outfits that carry it.",
            ),
            Change::new("The gallery keeps a tag filter in its order, class and page links."),
        ],
    },
    UpdateRelease {
        version: "0.3.0",
        date: "2026-12-16",
        changes: &[
            Change::new(
                "Actions > Import from DIM: paste a DIM loadout link (a dim.gg share, or the link DIM's Share gives) to load its armor, ornaments and shaders into the editor.",
            ),
            Change::new(
                "Actions > Export to DIM opens an outfit's ornaments and shaders in DIM as a loadout.",
            ),
            Change::new(
                "Actions > Set on one of your loadouts: put an outfit on what a character has equipped, or save it into one of its in-game loadouts (it equips the loadout, wears the outfit and saves it back into the same slot). Replaces \"Wear in game\". Sign in with Bungie first.",
            ),
            Change::new(
                "Open an in-game loadout in the editor straight from DIM, and see which pieces of a look you own.",
            ),
            Change::new(
                "A button next to the dice switches between the male and the female body, keeping the outfit.",
            ),
            Change::improved(
                "Changing the page of the item picker keeps the list on screen instead of emptying it.",
            ),
            Change::improved("Signing in with Bungie brings you back to the page you were on."),
        ],
    },
    UpdateRelease {
        version: "0.2.3",
        date: "2026-12-14",
        changes: &[
            Change::improved("Outfits load faster, most of all on phones."),
            Change::new(
                "On a phone, the arrow next to the tabs hides the panel so the viewer gets the whole screen.",
            ),
        ],
    },
    UpdateRelease {
        version: "0.2.2",
        date: "2026-12-14",
        changes: &[
            Change::new("A Changelog page, linked from the top bar."),
            Change::fixed("Armor cards no longer overflow when you don't own a piece."),
        ],
    },
    UpdateRelease {
        version: "0.2.1",
        date: "2026-12-14",
        changes: &[
            Change::improved(
                "The dice now opens the page of the item it picked and highlights it.",
            ),
            Change::improved("Bigger dye colors in the shader card."),
        ],
    },
    UpdateRelease {
        version: "0.2.0",
        date: "2026-12-14",
        changes: &[
            Change::new("Filter shaders by color. Pick two colors to find shaders that use both."),
            Change::new("Filter shaders by in-game effect."),
            Change::new(
                "Dice button in the item picker, and a Random look button for the whole outfit.",
            ),
            Change::new("Hover any item to see where it drops and whether you own it."),
            Change::improved("Season Pass rewards now say which season they're from."),
        ],
    },
];
