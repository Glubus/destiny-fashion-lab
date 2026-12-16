//! The shell's design tokens, read from the web app's own sheets so the two
//! cannot drift: `crates/glubus-ui/style/base.css` carries the `--pv-*`
//! custom properties, and the editor's component sheets carry the few values
//! the page spells out (`#2a2d38` for the stage, the tile's `#1a1d24`, the
//! 76/36 px tiles). A token the shell needs but the sheets lack fails the
//! build, and every generated value is regenerated when its sheet changes.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::Path;

/// The shell's crate: every path below is relative to it.
const CRATE: &str = env!("CARGO_MANIFEST_DIR");

/// The `:root` custom properties the shell uses. Add one here before using it
/// in the UI: the build fails when the sheet has no such property.
const REQUIRED: &[&str] = &[
    "--pv-bg",
    "--pv-plate",
    "--pv-plate-raised",
    "--pv-plate-hover",
    "--pv-plate-active",
    "--pv-line",
    "--pv-border-strong",
    "--pv-text",
    "--pv-text-2",
    "--pv-text-3",
    "--pv-ink",
    "--pv-accent",
    "--pv-accent-2",
    "--pv-thumb",
    "--pv-radius-md",
    "--pv-radius-lg",
    "--pv-radius-xl",
    "--pv-inset-sm",
    "--pv-inset-md",
    "--pv-inset-lg",
    "--pv-h-sm",
    "--pv-h-md",
    "--pv-fs-meta",
    "--pv-fs-xs",
    "--pv-fs-sm",
    "--pv-fs-md",
    "--pv-fs-lg",
    "--pv-fs-xl",
    "--pv-fs-2xl",
    "--pv-fs-3xl",
    "--pv-fs-hero",
    "--pv-font-body",
    "--pv-font-display",
    "--pv-font-mono",
    "--pv-font-num",
];

/// The stylesheet the theme lives in.
const BASE: &str = "../glubus-ui/style/base.css";
/// The editor's own sheets, which spell out what the theme leaves to the page.
const EDITOR_LAYOUT: &str = "../glubus-ui/src/layout/editor_layout/editor_layout.css";
const COLLAPSIBLE: &str = "../glubus-ui/src/layout/collapsible_column/collapsible_column.css";
const SLOT_CARD: &str = "../glubus-ui/src/cards/slot_card/slot_card.css";
const ITEM_TILE: &str = "../glubus-ui/src/cards/item_tile/item_tile.css";
const SIDE_PANEL: &str = "../glubus-ui/src/layout/side_panel/side_panel.css";
const FLYOUT: &str = "../glubus-ui/src/layout/flyout/flyout.css";
const ITEM_RESULTS: &str = "../glubus-ui/src/cards/item_results/item_results.css";
const FLOATING_BAR: &str = "../glubus-ui/src/layout/floating_bar/floating_bar.css";
const CHIP: &str = "../glubus-ui/src/navigation/chip/chip.css";
const SEGMENTED: &str = "../glubus-ui/src/navigation/segmented/segmented.css";
const ACTION: &str = "../glubus-ui/src/actions/action_button/action_button.css";
const HEADER: &str = "../glubus-ui/src/layout/header/header.css";
const BRAND: &str = "../glubus-ui/src/identity/brand/brand.css";
const NAV_MENU: &str = "../glubus-ui/src/navigation/nav_menu/nav_menu.css";
const POSE_TILE: &str = "../glubus-ui/src/cards/pose_tile/pose_tile.css";
const TILE_SECTION: &str = "../glubus-ui/src/layout/tile_section/tile_section.css";
/// The editor page: its columns are sized by the props it passes.
const EDITOR_PAGE: &str = "../pages/src/editor/mod.rs";
/// The picker: its flyout is inset under the stage bar by a prop.
const PICKER_PAGE: &str = "../pages/src/editor/picker.rs";

const SHEETS: &[&str] = &[
    BASE,
    EDITOR_LAYOUT,
    COLLAPSIBLE,
    SLOT_CARD,
    ITEM_TILE,
    SIDE_PANEL,
    FLYOUT,
    ITEM_RESULTS,
    FLOATING_BAR,
    CHIP,
    SEGMENTED,
    ACTION,
    HEADER,
    BRAND,
    NAV_MENU,
    POSE_TILE,
    TILE_SECTION,
];

/// What a value in a sheet means.
#[derive(Clone, Copy)]
enum Kind {
    /// The first colour of the value (`#1a1d24`, `rgb(255 255 255 / .12)`, a
    /// `var(--pv-*)`, a `color-mix(...)`).
    Color,
    /// The `n`-th `px` length of the value.
    Px(usize),
    /// The `n`-th bare number of the value (a weight, a ratio, a count).
    Number(usize),
    /// The `n`-th `vh` length as a fraction of the viewport.
    Vh(usize),
}

/// A value the editor's sheets spell out rather than take from the theme.
struct Decl {
    /// The constant's name, emitted in `tokens.rs`.
    name: &'static str,
    sheet: &'static str,
    selector: &'static str,
    property: &'static str,
    kind: Kind,
}

const DECLS: &[Decl] = &[
    // The page: three columns under the header, 16 apart, 14/20/18 in.
    Decl {
        name: "EDITOR_GAP",
        sheet: EDITOR_LAYOUT,
        selector: ".gu-editor",
        property: "gap",
        kind: Kind::Px(0),
    },
    Decl {
        name: "EDITOR_PAD_TOP",
        sheet: EDITOR_LAYOUT,
        selector: ".gu-editor",
        property: "padding",
        kind: Kind::Px(0),
    },
    Decl {
        name: "EDITOR_PAD_X",
        sheet: EDITOR_LAYOUT,
        selector: ".gu-editor",
        property: "padding",
        kind: Kind::Px(1),
    },
    Decl {
        name: "EDITOR_PAD_BOTTOM",
        sheet: EDITOR_LAYOUT,
        selector: ".gu-editor",
        property: "padding",
        kind: Kind::Px(2),
    },
    // The stage: a 16 radius plate of the editor's own grey.
    Decl {
        name: "STAGE_RADIUS",
        sheet: EDITOR_LAYOUT,
        selector: ".gu-editor-stage",
        property: "border-radius",
        kind: Kind::Px(0),
    },
    Decl {
        name: "STAGE_BG",
        sheet: EDITOR_LAYOUT,
        selector: ".gu-editor-stage",
        property: "background",
        kind: Kind::Color,
    },
    // The phone: the stage keeps 55% of the screen, or all the panel's three
    // armor cards leave it; the tab row and page padding take 76 px.
    Decl {
        name: "PHONE_STAGE_SHARE",
        sheet: EDITOR_LAYOUT,
        selector: ".gu-editor",
        property: "--stage-h",
        kind: Kind::Vh(0),
    },
    Decl {
        name: "NAV_H",
        sheet: EDITOR_LAYOUT,
        selector: ".gu-editor",
        property: "--stage-h",
        kind: Kind::Px(0),
    },
    Decl {
        name: "PHONE_TAB_BAND",
        sheet: EDITOR_LAYOUT,
        selector: ".gu-editor",
        property: "--stage-h",
        kind: Kind::Px(1),
    },
    Decl {
        name: "PHONE_CARD_H",
        sheet: EDITOR_LAYOUT,
        selector: ".gu-editor",
        property: "--stage-h",
        kind: Kind::Px(2),
    },
    Decl {
        name: "PHONE_STAGE_EXTRA",
        sheet: EDITOR_LAYOUT,
        selector: ".gu-editor",
        property: "--stage-h",
        kind: Kind::Px(3),
    },
    // A column: a 26 px heading over the cards, 10 apart.
    Decl {
        name: "COL_GAP",
        sheet: COLLAPSIBLE,
        selector: ".gu-col",
        property: "gap",
        kind: Kind::Px(0),
    },
    Decl {
        name: "COL_HEAD_H",
        sheet: COLLAPSIBLE,
        selector: ".gu-col-h",
        property: "height",
        kind: Kind::Px(0),
    },
    Decl {
        name: "COL_HEAD_FS",
        sheet: COLLAPSIBLE,
        selector: ".gu-col-h",
        property: "font-size",
        kind: Kind::Px(0),
    },
    Decl {
        name: "COL_HEAD_WEIGHT",
        sheet: COLLAPSIBLE,
        selector: ".gu-col-h",
        property: "font-weight",
        kind: Kind::Number(0),
    },
    Decl {
        name: "COL_TOGGLE",
        sheet: COLLAPSIBLE,
        selector: ".gu-col-toggle",
        property: "width",
        kind: Kind::Px(0),
    },
    Decl {
        name: "WASH_HOVER",
        sheet: COLLAPSIBLE,
        selector: ".gu-col-toggle:hover",
        property: "background",
        kind: Kind::Color,
    },
    // A slot card: the 76 px piece, its 10 px frame, the 36 px minis.
    Decl {
        name: "CARD_PAD",
        sheet: SLOT_CARD,
        selector: ".gu-slot",
        property: "padding",
        kind: Kind::Px(0),
    },
    Decl {
        name: "CARD_RADIUS",
        sheet: SLOT_CARD,
        selector: ".gu-slot",
        property: "border-radius",
        kind: Kind::Px(0),
    },
    Decl {
        name: "CARD_GAP_X",
        sheet: SLOT_CARD,
        selector: ".gu-slot",
        property: "column-gap",
        kind: Kind::Px(0),
    },
    Decl {
        name: "CARD_GAP_Y",
        sheet: SLOT_CARD,
        selector: ".gu-slot",
        property: "row-gap",
        kind: Kind::Px(0),
    },
    Decl {
        name: "CARD_TILE",
        sheet: SLOT_CARD,
        selector: ".gu-slot",
        property: "grid-template-columns",
        kind: Kind::Px(0),
    },
    Decl {
        name: "CARD_ACTIVE_LINE",
        sheet: SLOT_CARD,
        selector: ".gu-slot.active",
        property: "border-color",
        kind: Kind::Color,
    },
    Decl {
        name: "CARD_ACTIVE_BG",
        sheet: SLOT_CARD,
        selector: ".gu-slot.active",
        property: "background",
        kind: Kind::Color,
    },
    Decl {
        name: "CARD_LABEL_FS",
        sheet: SLOT_CARD,
        selector: ".gu-slot-k",
        property: "font-size",
        kind: Kind::Px(0),
    },
    Decl {
        name: "CARD_NAME_FS",
        sheet: SLOT_CARD,
        selector: ".gu-slot-meta b",
        property: "font",
        kind: Kind::Px(0),
    },
    Decl {
        name: "CARD_NAME_WEIGHT",
        sheet: SLOT_CARD,
        selector: ".gu-slot-meta b",
        property: "font",
        kind: Kind::Number(0),
    },
    Decl {
        name: "CARD_NAME_LH",
        sheet: SLOT_CARD,
        selector: ".gu-slot-meta b",
        property: "font",
        kind: Kind::Number(2),
    },
    Decl {
        name: "CARD_LINE_FS",
        sheet: SLOT_CARD,
        selector: ".gu-slot-lines",
        property: "font-size",
        kind: Kind::Px(0),
    },
    Decl {
        name: "CARD_LINE_H",
        sheet: SLOT_CARD,
        selector: ".gu-slot-lines",
        property: "line-height",
        kind: Kind::Px(0),
    },
    Decl {
        name: "CARD_LINE_LABEL_W",
        sheet: SLOT_CARD,
        selector: ".gu-slot-lines i",
        property: "width",
        kind: Kind::Px(0),
    },
    Decl {
        name: "CARD_MINI_GAP",
        sheet: SLOT_CARD,
        selector: ".gu-slot-mini",
        property: "gap",
        kind: Kind::Px(0),
    },
    // A tile: a 10 px square at 76, a 6 px one at 36, on its own surface.
    Decl {
        name: "TILE_BIG",
        sheet: ITEM_TILE,
        selector: ".gu-item.big",
        property: "width",
        kind: Kind::Px(0),
    },
    Decl {
        name: "TILE_MINI",
        sheet: ITEM_TILE,
        selector: ".gu-item.mini",
        property: "width",
        kind: Kind::Px(0),
    },
    Decl {
        name: "TILE_BG",
        sheet: ITEM_TILE,
        selector: ".gu-tile",
        property: "background",
        kind: Kind::Color,
    },
    Decl {
        name: "TILE_LINE",
        sheet: ITEM_TILE,
        selector: ".gu-tile",
        property: "border",
        kind: Kind::Color,
    },
    Decl {
        name: "TILE_RADIUS",
        sheet: ITEM_TILE,
        selector: ".gu-tile",
        property: "border-radius",
        kind: Kind::Px(0),
    },
    Decl {
        name: "TILE_RADIUS_MINI",
        sheet: ITEM_TILE,
        selector: ".gu-item.mini .gu-tile",
        property: "border-radius",
        kind: Kind::Px(0),
    },
    Decl {
        name: "TILE_LINE_HOVER",
        sheet: ITEM_TILE,
        selector: ".gu-tile:hover:not(:disabled)",
        property: "border-color",
        kind: Kind::Color,
    },
    Decl {
        name: "TILE_SEL_RING",
        sheet: ITEM_TILE,
        selector: ".gu-tile.sel",
        property: "box-shadow",
        kind: Kind::Color,
    },
    Decl {
        name: "TILE_SEL_RING_W",
        sheet: ITEM_TILE,
        selector: ".gu-tile.sel",
        property: "box-shadow",
        kind: Kind::Px(0),
    },
    Decl {
        name: "TILE_NAME_FS",
        sheet: ITEM_TILE,
        selector: ".gu-item-name",
        property: "font-size",
        kind: Kind::Px(0),
    },
    // The side panel: a 12 radius plate, 14 in and 14 between.
    Decl {
        name: "PANEL_PAD",
        sheet: SIDE_PANEL,
        selector: ".gu-side-panel",
        property: "padding",
        kind: Kind::Px(0),
    },
    Decl {
        name: "PANEL_GAP",
        sheet: SIDE_PANEL,
        selector: ".gu-side-panel",
        property: "gap",
        kind: Kind::Px(0),
    },
    Decl {
        name: "PANEL_RADIUS",
        sheet: SIDE_PANEL,
        selector: ".gu-side-panel",
        property: "border-radius",
        kind: Kind::Px(0),
    },
    // The flyout: 12 from the stage's edge, at most 500 wide, 14 radius.
    Decl {
        name: "FLY_INSET",
        sheet: FLYOUT,
        selector: ".gu-flyout",
        property: "left",
        kind: Kind::Px(0),
    },
    Decl {
        name: "FLY_W",
        sheet: FLYOUT,
        selector: ".gu-flyout",
        property: "width",
        kind: Kind::Px(0),
    },
    Decl {
        name: "FLY_PAD",
        sheet: FLYOUT,
        selector: ".gu-flyout",
        property: "padding",
        kind: Kind::Px(0),
    },
    Decl {
        name: "FLY_GAP",
        sheet: FLYOUT,
        selector: ".gu-flyout",
        property: "gap",
        kind: Kind::Px(0),
    },
    Decl {
        name: "FLY_RADIUS",
        sheet: FLYOUT,
        selector: ".gu-flyout",
        property: "border-radius",
        kind: Kind::Px(0),
    },
    Decl {
        name: "FLY_BG",
        sheet: FLYOUT,
        selector: ".gu-flyout",
        property: "background",
        kind: Kind::Color,
    },
    Decl {
        name: "FLY_TITLE_FS",
        sheet: FLYOUT,
        selector: ".gu-fly-title b",
        property: "font",
        kind: Kind::Px(0),
    },
    Decl {
        name: "FLY_TITLE_WEIGHT",
        sheet: FLYOUT,
        selector: ".gu-fly-title b",
        property: "font",
        kind: Kind::Number(0),
    },
    Decl {
        name: "FLY_SUB_FS",
        sheet: FLYOUT,
        selector: ".gu-fly-title span",
        property: "font-size",
        kind: Kind::Px(0),
    },
    Decl {
        name: "FLY_TOOL",
        sheet: FLYOUT,
        selector: ".gu-fly-close",
        property: "width",
        kind: Kind::Px(0),
    },
    // The picker's grid: 96 px columns, 20 by 12 apart.
    Decl {
        name: "RESULTS_MIN",
        sheet: ITEM_RESULTS,
        selector: ".gu-item-results",
        property: "grid-template-columns",
        kind: Kind::Px(0),
    },
    Decl {
        name: "RESULTS_GAP_Y",
        sheet: ITEM_RESULTS,
        selector: ".gu-item-results",
        property: "gap",
        kind: Kind::Px(0),
    },
    Decl {
        name: "RESULTS_GAP_X",
        sheet: ITEM_RESULTS,
        selector: ".gu-item-results",
        property: "gap",
        kind: Kind::Px(1),
    },
    Decl {
        name: "RESULTS_COUNT_FS",
        sheet: ITEM_RESULTS,
        selector: ".gu-item-results-count",
        property: "font-size",
        kind: Kind::Px(0),
    },
    // The bar over the stage: 14 from the sides, 12 from the top, 8 apart.
    Decl {
        name: "FLOAT_INSET",
        sheet: FLOATING_BAR,
        selector: ".gu-floatbar",
        property: "left",
        kind: Kind::Px(0),
    },
    Decl {
        name: "FLOAT_TOP",
        sheet: FLOATING_BAR,
        selector: ".gu-floatbar",
        property: "top",
        kind: Kind::Px(0),
    },
    Decl {
        name: "FLOAT_GAP",
        sheet: FLOATING_BAR,
        selector: ".gu-floatbar",
        property: "gap",
        kind: Kind::Px(0),
    },
    // A chip: a pill, 5 by 12, 14 at 550.
    Decl {
        name: "CHIP_PAD_Y",
        sheet: CHIP,
        selector: ".chip",
        property: "padding",
        kind: Kind::Px(0),
    },
    Decl {
        name: "CHIP_PAD_X",
        sheet: CHIP,
        selector: ".chip",
        property: "padding",
        kind: Kind::Px(1),
    },
    Decl {
        name: "CHIP_RADIUS",
        sheet: CHIP,
        selector: ".chip",
        property: "border-radius",
        kind: Kind::Px(0),
    },
    Decl {
        name: "CHIP_FS",
        sheet: CHIP,
        selector: ".chip",
        property: "font-size",
        kind: Kind::Px(0),
    },
    Decl {
        name: "CHIP_WEIGHT",
        sheet: CHIP,
        selector: ".chip",
        property: "font-weight",
        kind: Kind::Number(0),
    },
    Decl {
        name: "CHIP_HOVER",
        sheet: CHIP,
        selector: ".chip:hover",
        property: "background",
        kind: Kind::Color,
    },
    // A segmented control: a pill track, 28 px buttons.
    Decl {
        name: "CHOICE_GAP",
        sheet: SEGMENTED,
        selector: ".gu-choice",
        property: "gap",
        kind: Kind::Px(0),
    },
    Decl {
        name: "CHOICE_PAD",
        sheet: SEGMENTED,
        selector: ".gu-choice",
        property: "padding",
        kind: Kind::Px(0),
    },
    Decl {
        name: "CHOICE_RADIUS",
        sheet: SEGMENTED,
        selector: ".gu-choice",
        property: "border-radius",
        kind: Kind::Px(0),
    },
    Decl {
        name: "CHOICE_BG",
        sheet: SEGMENTED,
        selector: ".gu-choice",
        property: "background",
        kind: Kind::Color,
    },
    Decl {
        name: "CHOICE_H",
        sheet: SEGMENTED,
        selector: ".gu-choice button",
        property: "height",
        kind: Kind::Px(0),
    },
    Decl {
        name: "CHOICE_PAD_X",
        sheet: SEGMENTED,
        selector: ".gu-choice button",
        property: "padding",
        kind: Kind::Px(0),
    },
    Decl {
        name: "CHOICE_FS",
        sheet: SEGMENTED,
        selector: ".gu-choice button",
        property: "font-size",
        kind: Kind::Px(0),
    },
    Decl {
        name: "CHOICE_WEIGHT",
        sheet: SEGMENTED,
        selector: ".gu-choice button",
        property: "font-weight",
        kind: Kind::Number(0),
    },
    Decl {
        name: "CHOICE_SEL_BG",
        sheet: SEGMENTED,
        selector: ".gu-choice button[aria-selected=\"true\"]",
        property: "background",
        kind: Kind::Color,
    },
    Decl {
        name: "CHOICE_SEL_TEXT",
        sheet: SEGMENTED,
        selector: ".gu-choice button[aria-selected=\"true\"]",
        property: "color",
        kind: Kind::Color,
    },
    // An action button: 34 high, a pill, 13.5 at 600, on a 55% ink glass.
    Decl {
        name: "ACTION_H",
        sheet: ACTION,
        selector: ".gu-action",
        property: "height",
        kind: Kind::Px(0),
    },
    Decl {
        name: "ACTION_PAD_X",
        sheet: ACTION,
        selector: ".gu-action",
        property: "padding",
        kind: Kind::Px(0),
    },
    Decl {
        name: "ACTION_RADIUS",
        sheet: ACTION,
        selector: ".gu-action",
        property: "border-radius",
        kind: Kind::Px(0),
    },
    Decl {
        name: "ACTION_BG",
        sheet: ACTION,
        selector: ".gu-action",
        property: "background",
        kind: Kind::Color,
    },
    Decl {
        name: "ACTION_FS",
        sheet: ACTION,
        selector: ".gu-action",
        property: "font-size",
        kind: Kind::Px(0),
    },
    Decl {
        name: "ACTION_WEIGHT",
        sheet: ACTION,
        selector: ".gu-action",
        property: "font-weight",
        kind: Kind::Number(0),
    },
    Decl {
        name: "ACTION_HOVER",
        sheet: ACTION,
        selector: ".gu-action:hover:not(:disabled)",
        property: "background",
        kind: Kind::Color,
    },
    Decl {
        name: "ACTION_LINE",
        sheet: ACTION,
        selector: ".gu-action",
        property: "border",
        kind: Kind::Color,
    },
    // A filled slot card grows to 150 at most.
    Decl {
        name: "CARD_MAX_H",
        sheet: SLOT_CARD,
        selector: ".gu-slot.fill",
        property: "max-height",
        kind: Kind::Px(0),
    },
    // The site header: 56 high over a translucent page wash, 14 px links with
    // a 3 px accent bar under the page you are on.
    Decl {
        name: "HEADER_BG",
        sheet: HEADER,
        selector: "header.site",
        property: "background",
        kind: Kind::Color,
    },
    Decl {
        name: "HEADER_MIN_H",
        sheet: HEADER,
        selector: "header.site .bar",
        property: "min-height",
        kind: Kind::Px(0),
    },
    Decl {
        name: "HEADER_LINK_H",
        sheet: NAV_MENU,
        selector: ".site-nav a",
        property: "min-height",
        kind: Kind::Px(0),
    },
    Decl {
        name: "HEADER_LINK_FS",
        sheet: NAV_MENU,
        selector: ".site-nav a",
        property: "font",
        kind: Kind::Px(0),
    },
    Decl {
        name: "HEADER_LINK_WEIGHT",
        sheet: NAV_MENU,
        selector: ".site-nav a",
        property: "font",
        kind: Kind::Number(0),
    },
    Decl {
        name: "HEADER_LINK_PAD_X",
        sheet: NAV_MENU,
        selector: ".site-nav a",
        property: "padding",
        kind: Kind::Px(0),
    },
    Decl {
        name: "HEADER_LINK_RADIUS",
        sheet: NAV_MENU,
        selector: ".site-nav a",
        property: "border-radius",
        kind: Kind::Px(0),
    },
    Decl {
        name: "HEADER_MARK_W",
        sheet: NAV_MENU,
        selector: ".site-nav a[aria-current=\"page\"]::after",
        property: "width",
        kind: Kind::Px(0),
    },
    Decl {
        name: "HEADER_MARK_H",
        sheet: NAV_MENU,
        selector: ".site-nav a[aria-current=\"page\"]::after",
        property: "height",
        kind: Kind::Px(0),
    },
    Decl {
        name: "HEADER_MARK_GAP",
        sheet: NAV_MENU,
        selector: ".site-nav a[aria-current=\"page\"]::after",
        property: "bottom",
        kind: Kind::Px(0),
    },
    // The flyout's shadow: the theme's third level.
    Decl {
        name: "SHADOW_3_Y",
        sheet: BASE,
        selector: ":root",
        property: "--pv-shadow-3",
        kind: Kind::Px(0),
    },
    Decl {
        name: "SHADOW_3_BLUR",
        sheet: BASE,
        selector: ":root",
        property: "--pv-shadow-3",
        kind: Kind::Px(1),
    },
    Decl {
        name: "SHADOW_3_COLOR",
        sheet: BASE,
        selector: ":root",
        property: "--pv-shadow-3",
        kind: Kind::Color,
    },
    // The brand: a 20 px accent mark and a 19/600 name.
    Decl {
        name: "BRAND_MARK",
        sheet: BRAND,
        selector: "header.site .brand .brand-mark",
        property: "width",
        kind: Kind::Px(0),
    },
    Decl {
        name: "BRAND_NAME_FS",
        sheet: BRAND,
        selector: "header.site .brand",
        property: "font",
        kind: Kind::Px(0),
    },
    Decl {
        name: "BRAND_NAME_WEIGHT",
        sheet: BRAND,
        selector: "header.site .brand",
        property: "font",
        kind: Kind::Number(0),
    },
    // The pose tab: 76 px pose tiles, 8 apart, under an upper-case 12 title.
    Decl {
        name: "POSE_RADIUS",
        sheet: POSE_TILE,
        selector: ".gu-pose",
        property: "border-radius",
        kind: Kind::Px(0),
    },
    Decl {
        name: "POSE_PAD_Y",
        sheet: "../glubus-ui/src/cards/pose_tile/pose_tile.css",
        selector: ".gu-pose",
        property: "padding",
        kind: Kind::Px(0),
    },
    Decl {
        name: "POSE_GAP",
        sheet: "../glubus-ui/src/cards/pose_tile/pose_tile.css",
        selector: ".gu-pose",
        property: "gap",
        kind: Kind::Px(0),
    },
    Decl {
        name: "TILES_MIN",
        sheet: "../glubus-ui/src/layout/tile_section/tile_section.css",
        selector: ".gu-tiles",
        property: "grid-template-columns",
        kind: Kind::Px(0),
    },
    Decl {
        name: "TILES_GAP",
        sheet: "../glubus-ui/src/layout/tile_section/tile_section.css",
        selector: ".gu-tiles",
        property: "gap",
        kind: Kind::Px(0),
    },
    Decl {
        name: "SECTION_FS",
        sheet: "../glubus-ui/src/layout/tile_section/tile_section.css",
        selector: ".gu-tile-title",
        property: "font-size",
        kind: Kind::Px(0),
    },
    Decl {
        name: "SECTION_WEIGHT",
        sheet: "../glubus-ui/src/layout/tile_section/tile_section.css",
        selector: ".gu-tile-title",
        property: "font-weight",
        kind: Kind::Number(0),
    },
    Decl {
        name: "TILE_PANEL_GAP",
        sheet: TILE_SECTION,
        selector: ".gu-tile-panel",
        property: "gap",
        kind: Kind::Px(0),
    },
    // The site header: one 40 px row, 8 above and below, a 22 px brand,
    // under a 1 px hairline.
    Decl {
        name: "HAIRLINE",
        sheet: BASE,
        selector: "header.site",
        property: "border-bottom",
        kind: Kind::Px(0),
    },
    Decl {
        name: "HEADER_PAD_Y",
        sheet: BASE,
        selector: "header.site .bar",
        property: "padding-top",
        kind: Kind::Px(0),
    },
    Decl {
        name: "HEADER_ITEM_H",
        sheet: BASE,
        selector: "nav.main a, nav.lang a, .account",
        property: "min-height",
        kind: Kind::Px(0),
    },
    Decl {
        name: "ACCOUNT_PAD_X",
        sheet: BASE,
        selector: "nav.main a, nav.lang a, .account",
        property: "padding",
        kind: Kind::Px(1),
    },
    Decl {
        name: "ACCOUNT_FS",
        sheet: BASE,
        selector: "nav.main a, nav.lang a, .account",
        property: "font-size",
        kind: Kind::Px(0),
    },
    Decl {
        name: "BRAND_FS",
        sheet: BASE,
        selector: ".brand",
        property: "font-size",
        kind: Kind::Px(0),
    },
    Decl {
        name: "STAGE_STATUS_INSET_X",
        sheet: "../pages/style/stage.css",
        selector: ".stage-status",
        property: "left",
        kind: Kind::Px(0),
    },
    Decl {
        name: "STAGE_STATUS_INSET_Y",
        sheet: "../pages/style/stage.css",
        selector: ".stage-status",
        property: "bottom",
        kind: Kind::Px(0),
    },
    Decl {
        name: "STAGE_STATUS_FS",
        sheet: "../pages/style/stage.css",
        selector: ".stage-status",
        property: "font-size",
        kind: Kind::Px(0),
    },
];

/// A colour in the sheet's own terms, alpha included.
type Color = (f32, f32, f32, f32);

fn main() {
    let mut files: HashMap<&'static str, String> = HashMap::new();
    for sheet in SHEETS {
        println!("cargo:rerun-if-changed={sheet}");
        files.insert(sheet, read(sheet));
    }
    println!("cargo:rerun-if-changed=../pages/style/stage.css");
    files.insert("../pages/style/stage.css", read("../pages/style/stage.css"));
    println!("cargo:rerun-if-changed={EDITOR_PAGE}");
    println!("cargo:rerun-if-changed={PICKER_PAGE}");
    let page = read(EDITOR_PAGE);
    let picker_page = read(PICKER_PAGE);

    let base = &files[BASE];
    let root = top_level(base, ":root").expect("base.css has a :root block");
    let mut properties: Vec<(String, String)> = Vec::new();
    for (name, value) in root {
        if name.starts_with("--pv-") {
            properties.push((name, value));
        }
    }
    let tokens: HashMap<String, String> = properties.iter().cloned().collect();
    for token in REQUIRED {
        assert!(
            tokens.contains_key(*token),
            "base.css has no {token}: the shell needs it"
        );
    }

    let mut out =
        String::from("// Generated by build.rs from the web app's own sheets: do not edit.\n\n");
    // The sheet's values, as written, for the drift test.
    out.push_str("/// `--pv-*` of base.css, as written, for the drift test.\npub const SOURCE: &[(&str, &str)] = &[\n");
    for (name, value) in &properties {
        writeln!(out, "    ({name:?}, {value:?}),").expect("write");
    }
    out.push_str("];\n\n");
    for (name, value) in &properties {
        let Some(constant) = constant_name(name) else {
            continue;
        };
        if let Some((r, g, b, a)) = token_color(value, &tokens) {
            emit_color(&mut out, &constant, name, value, (r, g, b, a));
        } else if let Some(px) = length(value, &tokens) {
            writeln!(
                out,
                "/// `{name}: {value}`\npub const {constant}: f32 = {px:?};"
            )
            .expect("write");
        } else if let Some(family) = family(value) {
            writeln!(
                out,
                "/// `{name}: {value}`\npub const {constant}: &str = {family:?};"
            )
            .expect("write");
        }
    }

    // The values the editor's sheets spell out, each found by selector.
    out.push_str(
        "/// The editor sheets' own values: (constant, sheet, selector, property, as written).\n\
         pub const SHEET_SOURCE: &[(&str, &str, &str, &str, &str)] = &[\n",
    );
    let mut grid: Vec<(&str, &'static str, &'static str, &'static str, String)> = Vec::new();
    for decl in DECLS {
        let sheet = &files[decl.sheet];
        let raw = find_decl(sheet, decl.selector, decl.property).unwrap_or_else(|| {
            panic!(
                "{} has no `{}: …` in `{}`",
                decl.sheet, decl.property, decl.selector
            )
        });
        grid.push((decl.name, decl.sheet, decl.selector, decl.property, raw));
    }
    for (name, sheet, selector, property, raw) in &grid {
        writeln!(
            out,
            "    ({name:?}, {sheet:?}, {selector:?}, {property:?}, {raw:?}),"
        )
        .expect("write");
    }
    out.push_str("];\n\n");
    for decl in DECLS {
        let Some((_, _, _, _, raw)) = grid.iter().find(|entry| entry.0 == decl.name) else {
            continue;
        };
        match decl.kind {
            Kind::Color => {
                let value = color(raw, &tokens)
                    .unwrap_or_else(|| panic!("{}: no colour in {raw:?}", decl.name));
                emit_color(&mut out, decl.name, decl.selector, raw, value);
            }
            Kind::Px(index) => {
                let found = lengths(raw);
                let value = found
                    .get(index)
                    .copied()
                    .or_else(|| length(raw, &tokens))
                    .unwrap_or_else(|| panic!("{}: no pixel length {index} in {raw:?}", decl.name));
                writeln!(
                    out,
                    "/// `{}: {raw}`\npub const {}: f32 = {value:?};",
                    decl.property, decl.name
                )
                .expect("write");
            }
            Kind::Number(index) => {
                let value = numbers(raw)
                    .get(index)
                    .copied()
                    .unwrap_or_else(|| panic!("{}: no number {index} in {raw:?}", decl.name));
                writeln!(
                    out,
                    "/// `{}: {raw}`\npub const {}: f32 = {value:?};",
                    decl.property, decl.name
                )
                .expect("write");
            }
            Kind::Vh(index) => {
                // `dvh` is `vh` of the dynamic viewport: same number.
                let value = vh(&raw.replace("dvh", "vh"))
                    .get(index)
                    .copied()
                    .unwrap_or_else(|| {
                        panic!("{}: no viewport height {index} in {raw:?}", decl.name)
                    });
                writeln!(
                    out,
                    "/// `{}: {raw}`\npub const {}: f32 = {value:?};",
                    decl.property, decl.name
                )
                .expect("write");
            }
        }
    }

    // The breakpoint the phone layout holds to (`(max-width: 760px)`).
    let phone_max =
        media_max(&files[EDITOR_LAYOUT]).expect("the editor sheet has its phone breakpoint");
    writeln!(out, "/// `(max-width: {phone_max})` in editor_layout.css: the phone layout.\npub const PHONE_MAX: f32 = {phone_max:?};")
        .expect("write");
    // The picker's flyout sits 58 under the stage's top, clear of the bar.
    let fly_top = page_prop(&picker_page, "inset_top");
    writeln!(out, "/// The `Flyout inset_top` prop of `crates/pages/src/editor/picker.rs`.\npub const FLY_TOP: f32 = {fly_top:?};")
        .expect("write");
    // The editor page's columns, from the props it gives them.
    let width = page_prop(&page, "width");
    let slim = page_prop(&page, "slim");
    writeln!(
        out,
        "/// The `CollapsibleColumn width` prop of `crates/pages/src/editor/mod.rs`.\n\
         pub const COL_W: f32 = {width:?};\n\
         /// The `slim` prop: the column collapsed.\n\
         pub const COL_SLIM: f32 = {slim:?};"
    )
    .expect("write");
    writeln!(
        out,
        "/// The page's column props, as written, for the drift test.\n\
         pub const COL_SOURCE: &[(&str, f32)] = &[(\"width\", {width:?}), (\"slim\", {slim:?})];"
    )
    .expect("write");

    let out_dir = std::env::var("OUT_DIR").expect("cargo sets OUT_DIR");
    let path = Path::new(&out_dir).join("tokens.rs");
    std::fs::write(&path, out).expect("the tokens are written");
}

/// One colour constant: `gpui::Rgba`, so the UI never writes a hex literal.
fn emit_color(out: &mut String, constant: &str, origin: &str, value: &str, (r, g, b, a): Color) {
    writeln!(
        out,
        "/// `{origin}: {value}`\npub const {constant}: gpui::Rgba = gpui::Rgba {{ r: {r:?}, g: {g:?}, b: {b:?}, a: {a:?} }};"
    )
    .expect("write");
}

/// The width of the first `@media (max-width: Npx)` in a sheet.
fn media_max(css: &str) -> Option<f32> {
    let at = css.find("@media (max-width:")?;
    let rest = &css[at + "@media (max-width:".len()..];
    let digits: String = rest
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().ok()
}

fn read(path: &str) -> String {
    std::fs::read_to_string(Path::new(CRATE).join(path))
        .unwrap_or_else(|error| panic!("{path}: {error}"))
}

/// The `CollapsibleColumn` prop `name` of the editor page (`width=300`).
fn page_prop(page: &str, name: &str) -> f32 {
    let at = page
        .find(&format!("{name}="))
        .unwrap_or_else(|| panic!("the editor page has no `{name}=` prop"));
    page[at + name.len() + 1..]
        .split(|c: char| !c.is_ascii_digit())
        .next()
        .and_then(|digits| digits.parse().ok())
        .unwrap_or_else(|| panic!("`{name}=` is not a number"))
}

/// `--pv-plate-raised` → `PLATE_RAISED`.
fn constant_name(name: &str) -> Option<String> {
    let name = name.strip_prefix("--pv-")?;
    let constant: String = name
        .chars()
        .map(|c| {
            if c == '-' {
                '_'
            } else {
                c.to_ascii_uppercase()
            }
        })
        .collect();
    Some(constant)
}

/// A theme token's value as a colour: only a value that *is* a colour counts
/// (a shadow or a gradient that happens to contain one is not the token's
/// meaning).
fn token_color(value: &str, tokens: &HashMap<String, String>) -> Option<Color> {
    let value = value.trim();
    let looks_like_color = ["#", "rgb(", "rgba(", "var(--pv-", "color-mix("]
        .iter()
        .any(|prefix| value.starts_with(prefix));
    looks_like_color.then(|| color(value, tokens)).flatten()
}

/// `#0b0c0f`, `rgb(21 23 28 / .94)`, `var(--pv-accent)` or
/// `color-mix(in srgb, var(--pv-accent) 16%, #15171c)` → channels 0-1.
fn color(value: &str, tokens: &HashMap<String, String>) -> Option<Color> {
    let value = value.trim();
    if let Some(at) = value.find("color-mix(") {
        let rest = &value[at + "color-mix(".len()..];
        let inner = rest.strip_suffix(')').or_else(|| rest.split(')').next())?;
        let mut parts = split_top(inner).into_iter();
        let _space = parts.next()?;
        let first = parts.next()?.trim();
        let second = parts.next().unwrap_or("transparent").trim();
        let (a, share) = weighted(first, tokens)?;
        let b = color(second, tokens).unwrap_or((0.0, 0.0, 0.0, 0.0));
        return Some(mix(a, share, b));
    }
    if let Some(at) = value.find("var(--pv-") {
        let rest = &value[at + 4..];
        let end = rest.find(')')?;
        let name = rest[..end].trim();
        return tokens.get(name).and_then(|inner| color(inner, tokens));
    }
    if let Some(at) = value.find('#') {
        let hex = value[at + 1..]
            .chars()
            .take_while(char::is_ascii_hexdigit)
            .collect::<String>();
        // `#fff` is `#ffffff`; six digits are the sheet's usual spelling.
        let hex = match hex.len() {
            3 => hex.chars().flat_map(|c| [c, c]).collect(),
            _ => hex,
        };
        if hex.len() == 6 {
            let rgb = u32::from_str_radix(&hex, 16).ok()?;
            return Some((
                ((rgb >> 16) & 0xff) as f32 / 255.0,
                ((rgb >> 8) & 0xff) as f32 / 255.0,
                (rgb & 0xff) as f32 / 255.0,
                1.0,
            ));
        }
    }
    let at = value.find("rgb(")?;
    let rest = &value[at + 4..];
    let end = rest.find(')')?;
    let inner = &rest[..end];
    let (channels, alpha) = match inner.split_once('/') {
        Some((channels, alpha)) => (channels, alpha.trim().parse::<f32>().ok()?),
        None => (inner, 1.0),
    };
    let mut parts = channels
        .split([' ', ','])
        .map(str::trim)
        .filter(|part| !part.is_empty());
    let r: f32 = parts.next()?.parse().ok()?;
    let g: f32 = parts.next()?.parse().ok()?;
    let b: f32 = parts.next()?.parse().ok()?;
    Some((r / 255.0, g / 255.0, b / 255.0, alpha))
}

/// `var(--pv-accent) 16%` → the colour and its share.
fn weighted(part: &str, tokens: &HashMap<String, String>) -> Option<(Color, f32)> {
    let percent = part
        .split_whitespace()
        .find_map(|word| word.strip_suffix('%')?.parse::<f32>().ok())
        .map_or(1.0, |percent| percent / 100.0);
    Some((color(part, tokens)?, percent))
}

/// `a` at `share`, `b` at the rest, premultiplied as CSS mixes in srgb.
fn mix(a: Color, share: f32, b: Color) -> Color {
    let (ar, ag, ab, aa) = a;
    let (br, bg, bb, ba) = b;
    let k = 1.0 - share;
    let alpha = share * aa + k * ba;
    if alpha <= 0.0 {
        return (0.0, 0.0, 0.0, 0.0);
    }
    (
        (share * ar * aa + k * br * ba) / alpha,
        (share * ag * aa + k * bg * ba) / alpha,
        (share * ab * aa + k * bb * ba) / alpha,
        alpha,
    )
}

/// `6px` → `6.0`, or a `var(--pv-*)` that holds one; a `clamp(...)` is not a
/// token length.
fn length(value: &str, tokens: &HashMap<String, String>) -> Option<f32> {
    let value = value.trim();
    if value.starts_with("var(") {
        let end = value.find(')')?;
        let name = value[4..end].trim();
        return tokens.get(name).and_then(|inner| length(inner, tokens));
    }
    value.strip_suffix("px")?.trim().parse::<f32>().ok()
}

/// The first family of a font stack, unquoted. A stack is a comma list: a
/// bare word is not one (`none`, `right`, `dark`).
fn family(value: &str) -> Option<String> {
    if !value.contains(',') {
        return None;
    }
    let first = value.split(',').next()?.trim();
    let name = first.trim_matches(|c| c == '\'' || c == '"');
    (!name.is_empty() && !name.contains('(') && !name.starts_with("clamp")).then(|| name.to_owned())
}

/// Every `px` length of a value, in order.
fn lengths(value: &str) -> Vec<f32> {
    numbers_with(value, "px")
}

/// Every `vh` length of a value, as a fraction.
fn vh(value: &str) -> Vec<f32> {
    numbers_with(value, "vh")
        .into_iter()
        .map(|number| number / 100.0)
        .collect()
}

/// Every bare number of a value: `font: 600 14px/1.25` → `[600.0, 14.0, 1.25]`.
fn numbers(value: &str) -> Vec<f32> {
    let mut found = Vec::new();
    let mut at = 0;
    let bytes = value.as_bytes();
    while at < bytes.len() {
        let start = at;
        while at < bytes.len()
            && (bytes[at].is_ascii_digit() || bytes[at] == b'.' || bytes[at] == b'-')
        {
            at += 1;
        }
        if at > start {
            let word = &value[start..at];
            if let Ok(number) = word.parse::<f32>() {
                found.push(number);
            }
        } else {
            at += 1;
        }
    }
    found
}

fn numbers_with(value: &str, unit: &str) -> Vec<f32> {
    let mut found = Vec::new();
    for (at, _) in value.match_indices(unit) {
        let before = &value[..at];
        let start = before
            .rfind(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-'))
            .map_or(0, |index| index + 1);
        let word = before[start..].trim_start_matches('-');
        if let Ok(number) = word.parse::<f32>() {
            found.push(number);
        }
    }
    found
}

/// Splits on commas that are not inside parentheses.
fn split_top(value: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0usize;
    let mut start = 0;
    for (at, c) in value.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                parts.push(&value[start..at]);
                start = at + 1;
            }
            _ => {}
        }
    }
    parts.push(&value[start..]);
    parts
}

/// A sheet's blocks, headers and declarations.
struct Block {
    header: String,
    decls: Vec<(String, String)>,
    children: Vec<Block>,
}

fn parse(css: &str) -> Vec<Block> {
    let css = strip_comments(css);
    let mut at = 0;
    parse_list(&css, &mut at)
}

/// Reads `header { body }` blocks at one level; a body holds declarations up
/// to its first nested block (an `@media` around rules, a `:root` in one).
fn parse_list(css: &str, at: &mut usize) -> Vec<Block> {
    let bytes = css.as_bytes();
    let mut blocks = Vec::new();
    loop {
        while *at < bytes.len() && bytes[*at].is_ascii_whitespace() {
            *at += 1;
        }
        if *at >= bytes.len() {
            return blocks;
        }
        if bytes[*at] == b'}' {
            *at += 1;
            return blocks;
        }
        let header_start = *at;
        while *at < bytes.len() && bytes[*at] != b'{' && bytes[*at] != b'}' {
            *at += 1;
        }
        if *at >= bytes.len() || bytes[*at] == b'}' {
            if *at < bytes.len() {
                *at += 1;
            }
            return blocks;
        }
        let header = css[header_start..*at].trim().to_owned();
        *at += 1;
        // The body: declarations, then either nested blocks or the closing
        // brace of the whole style sheet.
        let body_start = *at;
        let mut scan = *at;
        while scan < bytes.len() && bytes[scan] != b'{' && bytes[scan] != b'}' {
            scan += 1;
        }
        let (decls, children) = if scan < bytes.len() && bytes[scan] == b'{' {
            // The nested block's header starts after the last statement of
            // this body: its declarations end there, not at the brace.
            let mut header_start = body_start;
            let mut back = scan;
            while back > body_start {
                back -= 1;
                if bytes[back] == b';' || bytes[back] == b'}' {
                    header_start = back + 1;
                    break;
                }
            }
            let decls = declarations(css[body_start..header_start].trim());
            *at = header_start;
            (decls, parse_list(css, at))
        } else {
            let decls = declarations(css[body_start..scan].trim());
            *at = scan;
            if *at < bytes.len() {
                *at += 1;
            }
            (decls, Vec::new())
        };
        blocks.push(Block {
            header,
            decls,
            children,
        });
    }
}

fn declarations(text: &str) -> Vec<(String, String)> {
    text.split(';')
        .filter_map(|line| {
            let (property, value) = line.split_once(':')?;
            let property = property.trim().to_owned();
            (!property.is_empty()).then(|| (property, value.trim().to_owned()))
        })
        .collect()
}

fn strip_comments(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(start) = rest.find("/*") {
        out.push_str(&rest[..start]);
        match rest[start + 2..].find("*/") {
            Some(end) => rest = &rest[start + 2 + end + 2..],
            None => return out,
        }
    }
    out.push_str(rest);
    out
}

/// The declarations of the first top-level block whose header is `selector`.
fn top_level(css: &str, selector: &str) -> Option<Vec<(String, String)>> {
    let blocks = parse(css);
    blocks
        .into_iter()
        .find(|block| block.header == selector)
        .map(|block| block.decls)
}

/// The value of `property` in the first block `selector` (at any depth) that
/// declares it.
fn find_decl(css: &str, selector: &str, property: &str) -> Option<String> {
    let blocks = parse(css);
    find_in(&blocks, selector, property)
}

/// Whether a block's header names `selector`; both are comma lists.
fn heads(block: &Block, selector: &str) -> bool {
    let named = |list: &str, wanted: &str| list.split(',').any(|part| part.trim() == wanted);
    selector
        .split(',')
        .any(|wanted| named(&block.header, wanted.trim()))
}

fn find_in(blocks: &[Block], selector: &str, property: &str) -> Option<String> {
    for block in blocks {
        if heads(block, selector)
            && let Some((_, value)) = block.decls.iter().find(|(name, _)| name == property)
        {
            return Some(value.clone());
        }
    }
    for block in blocks {
        if let Some(found) = find_in(&block.children, selector, property) {
            return Some(found);
        }
    }
    None
}
