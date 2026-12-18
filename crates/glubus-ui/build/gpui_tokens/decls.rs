//! What the design tokens are read from: the sheets, the values their sheets spell out, and the custom properties the shell needs.

/// The `:root` custom properties the shell uses. Add one here before using it
/// in the UI: the build fails when the sheet has no such property.
pub(super) const REQUIRED: &[&str] = &[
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
pub(super) const BASE: &str = "style/base.css";
/// The editor's own sheets, which spell out what the theme leaves to the page.
pub(super) const EDITOR_LAYOUT: &str = "src/layout/editor_layout/editor_layout.css";
pub(super) const COLLAPSIBLE: &str = "src/layout/collapsible_column/collapsible_column.css";
pub(super) const SLOT_CARD: &str = "src/cards/slot_card/slot_card.css";
pub(super) const ITEM_TILE: &str = "src/cards/item_tile/item_tile.css";
pub(super) const SIDE_PANEL: &str = "src/layout/side_panel/side_panel.css";
pub(super) const FLYOUT: &str = "src/layout/flyout/flyout.css";
pub(super) const ITEM_RESULTS: &str = "src/cards/item_results/item_results.css";
pub(super) const FLOATING_BAR: &str = "src/layout/floating_bar/floating_bar.css";
pub(super) const CHIP: &str = "src/navigation/chip/chip.css";
pub(super) const SEGMENTED: &str = "src/navigation/segmented/segmented.css";
pub(super) const ACTION: &str = "src/actions/action_button/action_button.css";
pub(super) const HEADER: &str = "src/layout/header/header.css";
pub(super) const BRAND: &str = "src/identity/brand/brand.css";
pub(super) const NAV_MENU: &str = "src/navigation/nav_menu/nav_menu.css";
pub(super) const POSE_TILE: &str = "src/cards/pose_tile/pose_tile.css";
pub(super) const TILE_SECTION: &str = "src/layout/tile_section/tile_section.css";
/// The editor page: its columns are sized by the props it passes.
pub(super) const EDITOR_PAGE: &str = "../pages/src/editor/mod.rs";
/// The picker: its flyout is inset under the stage bar by a prop.
pub(super) const PICKER_PAGE: &str = "../pages/src/editor/picker/mod.rs";

pub(super) const SHEETS: &[&str] =
    &[BASE, EDITOR_LAYOUT, COLLAPSIBLE, SLOT_CARD, ITEM_TILE, SIDE_PANEL, FLYOUT, ITEM_RESULTS, FLOATING_BAR, CHIP, SEGMENTED, ACTION, HEADER, BRAND, NAV_MENU, POSE_TILE, TILE_SECTION];

/// What a value in a sheet means.
#[derive(Clone, Copy)]
pub(super) enum Kind {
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
pub(super) struct Decl {
    /// The constant's name, emitted in `tokens.rs`.
    pub(super) name: &'static str,
    pub(super) sheet: &'static str,
    pub(super) selector: &'static str,
    pub(super) property: &'static str,
    pub(super) kind: Kind,
}

pub(super) const DECLS: &[Decl] = &[
    // The page: three columns under the header, 16 apart, 14/20/18 in.
    Decl { name: "EDITOR_GAP", sheet: EDITOR_LAYOUT, selector: ".gu-editor", property: "gap", kind: Kind::Px(0) },
    Decl { name: "EDITOR_PAD_TOP", sheet: EDITOR_LAYOUT, selector: ".gu-editor", property: "padding", kind: Kind::Px(0) },
    Decl { name: "EDITOR_PAD_X", sheet: EDITOR_LAYOUT, selector: ".gu-editor", property: "padding", kind: Kind::Px(1) },
    Decl { name: "EDITOR_PAD_BOTTOM", sheet: EDITOR_LAYOUT, selector: ".gu-editor", property: "padding", kind: Kind::Px(2) },
    // The stage: a 16 radius plate of the editor's own grey.
    Decl { name: "STAGE_RADIUS", sheet: EDITOR_LAYOUT, selector: ".gu-editor-stage", property: "border-radius", kind: Kind::Px(0) },
    Decl { name: "STAGE_BG", sheet: EDITOR_LAYOUT, selector: ".gu-editor-stage", property: "background", kind: Kind::Color },
    // The phone: the stage keeps 55% of the screen, or all the panel's three
    // armor cards leave it; the tab row and page padding take 76 px.
    Decl { name: "PHONE_STAGE_SHARE", sheet: EDITOR_LAYOUT, selector: ".gu-editor", property: "--stage-h", kind: Kind::Vh(0) },
    Decl { name: "NAV_H", sheet: EDITOR_LAYOUT, selector: ".gu-editor", property: "--stage-h", kind: Kind::Px(0) },
    Decl { name: "PHONE_TAB_BAND", sheet: EDITOR_LAYOUT, selector: ".gu-editor", property: "--stage-h", kind: Kind::Px(1) },
    Decl { name: "PHONE_CARD_H", sheet: EDITOR_LAYOUT, selector: ".gu-editor", property: "--stage-h", kind: Kind::Px(2) },
    Decl { name: "PHONE_STAGE_EXTRA", sheet: EDITOR_LAYOUT, selector: ".gu-editor", property: "--stage-h", kind: Kind::Px(3) },
    // A column: a 26 px heading over the cards, 10 apart.
    Decl { name: "COL_GAP", sheet: COLLAPSIBLE, selector: ".gu-col", property: "gap", kind: Kind::Px(0) },
    Decl { name: "COL_HEAD_H", sheet: COLLAPSIBLE, selector: ".gu-col-h", property: "height", kind: Kind::Px(0) },
    Decl { name: "COL_HEAD_PAD_R", sheet: COLLAPSIBLE, selector: ".gu-col-h", property: "padding", kind: Kind::Px(0) },
    Decl { name: "COL_HEAD_PAD_L", sheet: COLLAPSIBLE, selector: ".gu-col-h", property: "padding", kind: Kind::Px(1) },
    Decl { name: "COL_HEAD_FS", sheet: COLLAPSIBLE, selector: ".gu-col-h", property: "font-size", kind: Kind::Px(0) },
    Decl { name: "COL_HEAD_WEIGHT", sheet: COLLAPSIBLE, selector: ".gu-col-h", property: "font-weight", kind: Kind::Number(0) },
    Decl { name: "COL_TOGGLE", sheet: COLLAPSIBLE, selector: ".gu-col-toggle", property: "width", kind: Kind::Px(0) },
    Decl { name: "WASH_HOVER", sheet: COLLAPSIBLE, selector: ".gu-col-toggle:hover", property: "background", kind: Kind::Color },
    // A slot card: the 76 px piece, its 10 px frame, the 36 px minis.
    Decl { name: "CARD_PAD", sheet: SLOT_CARD, selector: ".gu-slot", property: "padding", kind: Kind::Px(0) },
    Decl { name: "CARD_RADIUS", sheet: SLOT_CARD, selector: ".gu-slot", property: "border-radius", kind: Kind::Px(0) },
    Decl { name: "CARD_GAP_X", sheet: SLOT_CARD, selector: ".gu-slot", property: "column-gap", kind: Kind::Px(0) },
    Decl { name: "CARD_GAP_Y", sheet: SLOT_CARD, selector: ".gu-slot", property: "row-gap", kind: Kind::Px(0) },
    Decl { name: "CARD_TILE", sheet: SLOT_CARD, selector: ".gu-slot", property: "grid-template-columns", kind: Kind::Px(0) },
    Decl { name: "CARD_ACTIVE_LINE", sheet: SLOT_CARD, selector: ".gu-slot.active", property: "border-color", kind: Kind::Color },
    Decl { name: "CARD_ACTIVE_BG", sheet: SLOT_CARD, selector: ".gu-slot.active", property: "background", kind: Kind::Color },
    Decl { name: "CARD_META_GAP", sheet: SLOT_CARD, selector: ".gu-slot-meta", property: "gap", kind: Kind::Px(0) },
    Decl { name: "CARD_LABEL_FS", sheet: SLOT_CARD, selector: ".gu-slot-k", property: "font-size", kind: Kind::Px(0) },
    Decl { name: "CARD_NAME_FS", sheet: SLOT_CARD, selector: ".gu-slot-meta b", property: "font", kind: Kind::Px(0) },
    Decl { name: "CARD_NAME_WEIGHT", sheet: SLOT_CARD, selector: ".gu-slot-meta b", property: "font", kind: Kind::Number(0) },
    Decl { name: "CARD_NAME_LH", sheet: SLOT_CARD, selector: ".gu-slot-meta b", property: "font", kind: Kind::Number(2) },
    Decl { name: "CARD_LINE_FS", sheet: SLOT_CARD, selector: ".gu-slot-lines", property: "font-size", kind: Kind::Px(0) },
    Decl { name: "CARD_LINE_H", sheet: SLOT_CARD, selector: ".gu-slot-lines", property: "line-height", kind: Kind::Px(0) },
    Decl { name: "CARD_LINE_LABEL_W", sheet: SLOT_CARD, selector: ".gu-slot-lines i", property: "width", kind: Kind::Px(0) },
    Decl { name: "CARD_MINI_GAP", sheet: SLOT_CARD, selector: ".gu-slot-mini", property: "gap", kind: Kind::Px(0) },
    // A tile: a 10 px square at 76, a 6 px one at 36, on its own surface.
    Decl { name: "TILE_BIG", sheet: ITEM_TILE, selector: ".gu-item.big", property: "width", kind: Kind::Px(0) },
    Decl { name: "TILE_MINI", sheet: ITEM_TILE, selector: ".gu-item.mini", property: "width", kind: Kind::Px(0) },
    Decl { name: "TILE_BG", sheet: ITEM_TILE, selector: ".gu-tile", property: "background", kind: Kind::Color },
    Decl { name: "TILE_LINE", sheet: ITEM_TILE, selector: ".gu-tile", property: "border", kind: Kind::Color },
    Decl { name: "TILE_RADIUS", sheet: ITEM_TILE, selector: ".gu-tile", property: "border-radius", kind: Kind::Px(0) },
    Decl { name: "TILE_RADIUS_MINI", sheet: ITEM_TILE, selector: ".gu-item.mini .gu-tile", property: "border-radius", kind: Kind::Px(0) },
    Decl { name: "TILE_LINE_HOVER", sheet: ITEM_TILE, selector: ".gu-tile:hover:not(:disabled)", property: "border-color", kind: Kind::Color },
    Decl { name: "TILE_SEL_RING", sheet: ITEM_TILE, selector: ".gu-tile.sel", property: "box-shadow", kind: Kind::Color },
    Decl { name: "TILE_SEL_RING_W", sheet: ITEM_TILE, selector: ".gu-tile.sel", property: "box-shadow", kind: Kind::Px(0) },
    Decl { name: "TILE_NAME_FS", sheet: ITEM_TILE, selector: ".gu-item-name", property: "font-size", kind: Kind::Px(0) },
    Decl { name: "TILE_NAME_LH", sheet: ITEM_TILE, selector: ".gu-item-name", property: "line-height", kind: Kind::Number(0) },
    // The side panel: a 12 radius plate, 14 in and 14 between.
    Decl { name: "PANEL_PAD", sheet: SIDE_PANEL, selector: ".gu-side-panel", property: "padding", kind: Kind::Px(0) },
    Decl { name: "PANEL_GAP", sheet: SIDE_PANEL, selector: ".gu-side-panel", property: "gap", kind: Kind::Px(0) },
    Decl { name: "PANEL_RADIUS", sheet: SIDE_PANEL, selector: ".gu-side-panel", property: "border-radius", kind: Kind::Px(0) },
    // The flyout: 12 from the stage's edge, at most 500 wide, 14 radius.
    Decl { name: "FLY_INSET", sheet: FLYOUT, selector: ".gu-flyout", property: "left", kind: Kind::Px(0) },
    Decl { name: "FLY_W", sheet: FLYOUT, selector: ".gu-flyout", property: "width", kind: Kind::Px(0) },
    Decl { name: "FLY_PAD", sheet: FLYOUT, selector: ".gu-flyout", property: "padding", kind: Kind::Px(0) },
    Decl { name: "FLY_GAP", sheet: FLYOUT, selector: ".gu-flyout", property: "gap", kind: Kind::Px(0) },
    Decl { name: "FLY_RADIUS", sheet: FLYOUT, selector: ".gu-flyout", property: "border-radius", kind: Kind::Px(0) },
    Decl { name: "FLY_BG", sheet: FLYOUT, selector: ".gu-flyout", property: "background", kind: Kind::Color },
    Decl { name: "FLY_TITLE_FS", sheet: FLYOUT, selector: ".gu-fly-title b", property: "font", kind: Kind::Px(0) },
    Decl { name: "FLY_TITLE_WEIGHT", sheet: FLYOUT, selector: ".gu-fly-title b", property: "font", kind: Kind::Number(0) },
    Decl { name: "FLY_SUB_FS", sheet: FLYOUT, selector: ".gu-fly-title span", property: "font-size", kind: Kind::Px(0) },
    Decl { name: "FLY_TOOL", sheet: FLYOUT, selector: ".gu-fly-close", property: "width", kind: Kind::Px(0) },
    // The picker's grid: 96 px columns, 20 by 12 apart.
    Decl { name: "RESULTS_MIN", sheet: ITEM_RESULTS, selector: ".gu-item-results", property: "grid-template-columns", kind: Kind::Px(0) },
    Decl { name: "RESULTS_GAP_Y", sheet: ITEM_RESULTS, selector: ".gu-item-results", property: "gap", kind: Kind::Px(0) },
    Decl { name: "RESULTS_GAP_X", sheet: ITEM_RESULTS, selector: ".gu-item-results", property: "gap", kind: Kind::Px(1) },
    Decl { name: "RESULTS_COUNT_FS", sheet: ITEM_RESULTS, selector: ".gu-item-results-count", property: "font-size", kind: Kind::Px(0) },
    // The bar over the stage: 14 from the sides, 12 from the top, 8 apart.
    Decl { name: "FLOAT_INSET", sheet: FLOATING_BAR, selector: ".gu-floatbar", property: "left", kind: Kind::Px(0) },
    Decl { name: "FLOAT_TOP", sheet: FLOATING_BAR, selector: ".gu-floatbar", property: "top", kind: Kind::Px(0) },
    Decl { name: "FLOAT_GAP", sheet: FLOATING_BAR, selector: ".gu-floatbar", property: "gap", kind: Kind::Px(0) },
    // A chip: a pill, 5 by 12, 14 at 550.
    Decl { name: "CHIP_PAD_Y", sheet: CHIP, selector: ".chip", property: "padding", kind: Kind::Px(0) },
    Decl { name: "CHIP_PAD_X", sheet: CHIP, selector: ".chip", property: "padding", kind: Kind::Px(1) },
    Decl { name: "CHIP_RADIUS", sheet: CHIP, selector: ".chip", property: "border-radius", kind: Kind::Px(0) },
    Decl { name: "CHIP_FS", sheet: CHIP, selector: ".chip", property: "font-size", kind: Kind::Px(0) },
    Decl { name: "CHIP_WEIGHT", sheet: CHIP, selector: ".chip", property: "font-weight", kind: Kind::Number(0) },
    Decl { name: "CHIP_HOVER", sheet: CHIP, selector: ".chip:hover", property: "background", kind: Kind::Color },
    // A segmented control: a pill track, 28 px buttons.
    Decl { name: "CHOICE_GAP", sheet: SEGMENTED, selector: ".gu-choice", property: "gap", kind: Kind::Px(0) },
    Decl { name: "CHOICE_PAD", sheet: SEGMENTED, selector: ".gu-choice", property: "padding", kind: Kind::Px(0) },
    Decl { name: "CHOICE_RADIUS", sheet: SEGMENTED, selector: ".gu-choice", property: "border-radius", kind: Kind::Px(0) },
    Decl { name: "CHOICE_BG", sheet: SEGMENTED, selector: ".gu-choice", property: "background", kind: Kind::Color },
    Decl { name: "CHOICE_H", sheet: SEGMENTED, selector: ".gu-choice button", property: "height", kind: Kind::Px(0) },
    Decl { name: "CHOICE_PAD_X", sheet: SEGMENTED, selector: ".gu-choice button", property: "padding", kind: Kind::Px(0) },
    Decl { name: "CHOICE_FS", sheet: SEGMENTED, selector: ".gu-choice button", property: "font-size", kind: Kind::Px(0) },
    Decl { name: "CHOICE_WEIGHT", sheet: SEGMENTED, selector: ".gu-choice button", property: "font-weight", kind: Kind::Number(0) },
    Decl { name: "CHOICE_SEL_BG", sheet: SEGMENTED, selector: ".gu-choice button[aria-selected=\"true\"]", property: "background", kind: Kind::Color },
    Decl { name: "CHOICE_SEL_TEXT", sheet: SEGMENTED, selector: ".gu-choice button[aria-selected=\"true\"]", property: "color", kind: Kind::Color },
    // An action button: 34 high, a pill, 13.5 at 600, on a 55% ink glass.
    Decl { name: "ACTION_H", sheet: ACTION, selector: ".gu-action", property: "height", kind: Kind::Px(0) },
    Decl { name: "ACTION_PAD_X", sheet: ACTION, selector: ".gu-action", property: "padding", kind: Kind::Px(0) },
    Decl { name: "ACTION_RADIUS", sheet: ACTION, selector: ".gu-action", property: "border-radius", kind: Kind::Px(0) },
    Decl { name: "ACTION_BG", sheet: ACTION, selector: ".gu-action", property: "background", kind: Kind::Color },
    Decl { name: "ACTION_FS", sheet: ACTION, selector: ".gu-action", property: "font-size", kind: Kind::Px(0) },
    Decl { name: "ACTION_WEIGHT", sheet: ACTION, selector: ".gu-action", property: "font-weight", kind: Kind::Number(0) },
    Decl { name: "ACTION_HOVER", sheet: ACTION, selector: ".gu-action:hover:not(:disabled)", property: "background", kind: Kind::Color },
    Decl { name: "ACTION_DISABLED_OPACITY", sheet: ACTION, selector: ".gu-action:disabled", property: "opacity", kind: Kind::Number(0) },
    Decl { name: "ACTION_LINE", sheet: ACTION, selector: ".gu-action", property: "border", kind: Kind::Color },
    // A filled slot card grows to 150 at most.
    Decl { name: "CARD_MAX_H", sheet: SLOT_CARD, selector: ".gu-slot.fill", property: "max-height", kind: Kind::Px(0) },
    // The site header: 56 high over a translucent page wash, 14 px links with
    // a 3 px accent bar under the page you are on.
    Decl { name: "HEADER_BG", sheet: HEADER, selector: "header.site", property: "background", kind: Kind::Color },
    Decl { name: "HEADER_MIN_H", sheet: HEADER, selector: "header.site .bar", property: "min-height", kind: Kind::Px(0) },
    Decl { name: "HEADER_LINK_H", sheet: NAV_MENU, selector: ".site-nav a", property: "min-height", kind: Kind::Px(0) },
    Decl { name: "HEADER_LINK_FS", sheet: NAV_MENU, selector: ".site-nav a", property: "font", kind: Kind::Px(0) },
    Decl { name: "HEADER_LINK_WEIGHT", sheet: NAV_MENU, selector: ".site-nav a", property: "font", kind: Kind::Number(0) },
    Decl { name: "HEADER_LINK_PAD_X", sheet: NAV_MENU, selector: ".site-nav a", property: "padding", kind: Kind::Px(0) },
    Decl { name: "HEADER_LINK_RADIUS", sheet: NAV_MENU, selector: ".site-nav a", property: "border-radius", kind: Kind::Px(0) },
    Decl { name: "HEADER_MARK_W", sheet: NAV_MENU, selector: ".site-nav a[aria-current=\"page\"]::after", property: "width", kind: Kind::Px(0) },
    Decl { name: "HEADER_MARK_H", sheet: NAV_MENU, selector: ".site-nav a[aria-current=\"page\"]::after", property: "height", kind: Kind::Px(0) },
    Decl { name: "HEADER_MARK_GAP", sheet: NAV_MENU, selector: ".site-nav a[aria-current=\"page\"]::after", property: "bottom", kind: Kind::Px(0) },
    // The flyout's shadow: the theme's third level.
    Decl { name: "SHADOW_3_Y", sheet: BASE, selector: ":root", property: "--pv-shadow-3", kind: Kind::Px(0) },
    Decl { name: "SHADOW_3_BLUR", sheet: BASE, selector: ":root", property: "--pv-shadow-3", kind: Kind::Px(1) },
    Decl { name: "SHADOW_3_COLOR", sheet: BASE, selector: ":root", property: "--pv-shadow-3", kind: Kind::Color },
    // The brand: a 20 px accent mark and a 19/600 name.
    Decl { name: "BRAND_MARK", sheet: BRAND, selector: "header.site .brand .brand-mark", property: "width", kind: Kind::Px(0) },
    Decl { name: "BRAND_NAME_FS", sheet: BRAND, selector: "header.site .brand", property: "font", kind: Kind::Px(0) },
    Decl { name: "BRAND_NAME_WEIGHT", sheet: BRAND, selector: "header.site .brand", property: "font", kind: Kind::Number(0) },
    // The pose tab: 76 px pose tiles, 8 apart, under an upper-case 12 title.
    Decl { name: "POSE_RADIUS", sheet: POSE_TILE, selector: ".gu-pose", property: "border-radius", kind: Kind::Px(0) },
    Decl { name: "POSE_PAD_Y", sheet: "src/cards/pose_tile/pose_tile.css", selector: ".gu-pose", property: "padding", kind: Kind::Px(0) },
    Decl { name: "POSE_GAP", sheet: "src/cards/pose_tile/pose_tile.css", selector: ".gu-pose", property: "gap", kind: Kind::Px(0) },
    Decl { name: "TILES_MIN", sheet: "src/layout/tile_section/tile_section.css", selector: ".gu-tiles", property: "grid-template-columns", kind: Kind::Px(0) },
    Decl { name: "TILES_GAP", sheet: "src/layout/tile_section/tile_section.css", selector: ".gu-tiles", property: "gap", kind: Kind::Px(0) },
    Decl { name: "SECTION_FS", sheet: "src/layout/tile_section/tile_section.css", selector: ".gu-tile-title", property: "font-size", kind: Kind::Px(0) },
    Decl { name: "SECTION_WEIGHT", sheet: "src/layout/tile_section/tile_section.css", selector: ".gu-tile-title", property: "font-weight", kind: Kind::Number(0) },
    Decl { name: "TILE_PANEL_GAP", sheet: TILE_SECTION, selector: ".gu-tile-panel", property: "gap", kind: Kind::Px(0) },
    // The site header: one 40 px row, 8 above and below, a 22 px brand,
    // under a 1 px hairline.
    Decl { name: "HAIRLINE", sheet: BASE, selector: "header.site", property: "border-bottom", kind: Kind::Px(0) },
    Decl { name: "HEADER_PAD_Y", sheet: BASE, selector: "header.site .bar", property: "padding-top", kind: Kind::Px(0) },
    Decl { name: "HEADER_ITEM_H", sheet: BASE, selector: "nav.main a, nav.lang a, .account", property: "min-height", kind: Kind::Px(0) },
    Decl { name: "ACCOUNT_PAD_X", sheet: BASE, selector: "nav.main a, nav.lang a, .account", property: "padding", kind: Kind::Px(1) },
    Decl { name: "ACCOUNT_FS", sheet: BASE, selector: "nav.main a, nav.lang a, .account", property: "font-size", kind: Kind::Px(0) },
    Decl { name: "BRAND_FS", sheet: BASE, selector: ".brand", property: "font-size", kind: Kind::Px(0) },
    Decl { name: "STAGE_STATUS_INSET_X", sheet: "../pages/style/stage.css", selector: ".stage-status", property: "left", kind: Kind::Px(0) },
    Decl { name: "STAGE_STATUS_INSET_Y", sheet: "../pages/style/stage.css", selector: ".stage-status", property: "bottom", kind: Kind::Px(0) },
    Decl { name: "STAGE_STATUS_FS", sheet: "../pages/style/stage.css", selector: ".stage-status", property: "font-size", kind: Kind::Px(0) },
];
