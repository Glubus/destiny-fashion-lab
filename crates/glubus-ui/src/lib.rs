//! GlubusUI: the Leptos components of Destiny Fashion Lab.
//!
//! The rule (owner, 2026-12-08): a page never draws a component of its own. It calls the one that is here; when it needs more, the component here
//! gets the option, so every page gets the improvement.
//!
//! A component is a folder, `<kind>/<component>/`, with its code (`mod.rs`) and, when it has rules of its own, its styles (`<component>.css`) that the code takes
//! in at compile time (`css::sheet!`). `css::SHEETS` lists them in the order they apply; the site puts `css::stylesheet()` into its sheet. They are
//! written on the tokens of the Slate theme; the rules of `Tip` and of the shared primitives are in `style/base.css` (`css::BASE`).
//!
//! New component: its folder in the right kind (its name is unique across kinds), its `pub mod` in the kind's `mod.rs`, its `pub use` below, a
//! `css::sheet!("<folder>")` in its `mod.rs` and that `SHEET` in `css::SHEETS`.
//!
//! The same components for a GPUI shell are behind the `gpui` feature, in `<kind>/<component>/gpui.rs` beside the Leptos code, and reached through
//! [`gpui`] (see its documentation).

pub mod css;
mod dom;
#[cfg(feature = "gpui")]
pub mod gpui;
#[cfg(all(test, feature = "ssr"))]
mod test_support;

mod actions;
mod cards;
mod data;
mod feedback;
mod identity;
mod layout;
mod navigation;
mod sections;

pub use actions::action_button::{ActionButton, ActionKind, ActionSize};
pub use actions::button::{ButtonKind, LinkButton};
pub use actions::download_button::DownloadButton;
pub use actions::icon_action::{IconAction, IconGroup};
pub use actions::icon_button::IconButton;
pub use actions::like_button::LikeButton;
pub use actions::link_field::LinkField;
pub use actions::save_form::SaveForm;
pub use actions::save_toggle::SaveToggle;
pub use cards::badge::{Badge, BadgeKind};
pub use cards::card_actions::{CardAction, CardActions};
pub use cards::card_title::CardTitle;
pub use cards::catalog_card::CatalogCard;
pub use cards::comment_row::CommentRow;
pub use cards::item_results::ItemResults;
pub use cards::item_tile::{ItemTile, Placeholder, TileSize};
pub use cards::key_badges::KeyBadges;
pub use cards::loadout_card::{LoadoutCard, Portrait, ShareState};
pub use cards::look_pick::LookPick;
pub use cards::look_row::{LookIcon, LookRow, LookSize};
pub use cards::map_card::{CardBadge, CardChart, CardRange, MapCard};
pub use cards::marathon_card::MarathonCard;
pub use cards::outfit_card::OutfitCard;
pub use cards::pose_tile::PoseTile;
pub use cards::rating_chip::{ChipPart, Chips, RatingChip};
pub use cards::rating_range::RatingRange;
pub use cards::result_card::{CardBottom, CardSide, CardTop, ResultCard};
pub use cards::slot_card::{SlotCard, SlotLine, SlotLock};
pub use cards::stat_chips::{Stat, StatChips};
pub use data::activity_grid::{ActivityGrid, Day};
pub use data::board_card::BoardCard;
pub use data::challenge_row::ChallengeRow;
pub use data::difficulty::DifficultyMarker;
pub use data::pattern_bars::{Pattern, PatternBars};
pub use data::player_cell::PlayerCell;
pub use data::rank_row::RankRow;
pub use data::rank_table::RankTable;
pub use data::segment_bar::{Segment, SegmentBar};
pub use data::sort_head::SortHead;
pub use dom::{Listener, after, call, clear_timer, listen, popover_open, window};
pub use feedback::confirm_dialog::ConfirmDialog;
pub use feedback::empty_state::EmptyState;
pub use feedback::popover::ChartPopover;
pub use feedback::status_list::{StatusItem, StatusList, StatusState};
pub use feedback::tip::{Align, InfoTip, Tip};
pub use feedback::toast::{Toast, ToastKind};
pub use feedback::tooltip::{PaletteGroup, tooltip};
pub use feedback::update_notice::{Change, ChangeKind, UpdateNotice, UpdateRelease};
pub use identity::account_link::AccountLink;
pub use identity::avatar::Avatar;
pub use identity::brand::Brand;
pub use identity::clan_tag::ClanTag;
pub use identity::emblem_banner::{BannerTarget, EmblemBanner, EmblemBannerPlaceholder, EmblemList, EmblemSolo, EmblemTabs};
pub use identity::flag::Flag;
pub use identity::icon::{Icon, icon};
pub use identity::prism_mark::PrismMark;
pub use identity::user_menu::UserMenu;
pub use layout::card_grid::CardGrid;
pub use layout::collapsible_column::CollapsibleColumn;
pub use layout::docs_layout::{DocsHeading, DocsHit, DocsLayout, DocsPage, DocsWords};
pub use layout::dropdown::Dropdown;
pub use layout::editor_layout::{EditorLayout, PHONE_QUERY, PhoneSide};
pub use layout::floating_bar::{BarActions, BarPanel, FloatingBar};
pub use layout::flow_grid::{FlowAlign, FlowGap, FlowGrid};
pub use layout::flyout::{Flyout, FlyoutAction};
pub use layout::footer::SiteFooter;
pub use layout::header::SiteHeader;
pub use layout::hero_stage::{HeroFigure, HeroPanel, HeroStage, HeroSteps};
pub use layout::loading::Loading;
pub use layout::page::Page;
pub use layout::page_foot::PageFoot;
pub use layout::page_head::PageHead;
pub use layout::page_hero::PageHero;
pub use layout::page_note::{NoteKind, PageNote};
pub use layout::page_pill::PagePill;
pub use layout::page_section::PageSection;
pub use layout::panel::Panel;
pub use layout::prose::Prose;
pub use layout::side_panel::{SidePanel, TabPane};
pub use layout::sidebar_layout::{ResultsColumn, SidebarLayout};
pub use layout::tile_section::{TileBar, TileLevel, TilePanel, TileSection};
pub use navigation::action_menu::{ActionMenu, MenuAction, MenuGlyph};
pub use navigation::axis_slider::{AxisList, AxisSlider};
pub use navigation::chip::{Chip, ChipRow};
pub use navigation::dev_link::DevLink;
pub use navigation::facet_group::{FacetField, FacetGroup};
pub use navigation::facet_panel::FacetPanel;
pub use navigation::filter_bar::{FilterBar, FilterRow, FilterStrip};
pub use navigation::filter_menu::FilterMenu;
pub use navigation::filter_tag::{FilterTag, FilterTags};
pub use navigation::menu::{MenuItem, PickMenu};
pub use navigation::menu_toggle::MenuToggle;
pub use navigation::nav_menu::{NavItem, NavMenu};
pub use navigation::pager::Pager;
pub use navigation::range_field::{RangeField, TextField};
pub use navigation::result_count::ResultCount;
pub use navigation::search_box::SearchBox;
pub use navigation::segmented::{Segmented, SegmentedRole, TabIds};
pub use navigation::select_field::{SelectField, SelectOption};
pub use navigation::sort_control::SortControl;
pub use navigation::swatches::{Swatch, Swatches};
pub use navigation::tabs::{Tab, Tabs};
pub use navigation::tag_chips::TagChips;
pub use navigation::toggle::Toggle;
pub use navigation::type_switch::{TypeOption, TypeSwitch};
pub use sections::feature::feature;
pub use sections::figure_strip::FigureStrip;
pub use sections::more_link::more;
pub use sections::release_notes::ReleaseNotes;
pub use sections::section_head::SectionHead;
