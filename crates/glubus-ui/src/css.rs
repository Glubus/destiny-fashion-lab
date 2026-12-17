//! The styles of the components: one `.css` file in each component's folder, taken into the binary at compile time with `include_str!` (by the component's own `SHEET`).
//!
//! A page never carries a component's rules: it asks `stylesheet()` and puts the answer, after the site's base styles, in its sheet. `build.rs` minifies them
//! (Lightning CSS); the tests read the sources as CSS to tell what they style.

/// Declares a component's `SHEET` from its folder's name: `sheet!("item_tile")` takes in `item_tile.css` and its minified copy from `build.rs`.
macro_rules! sheet {
    ($name:literal) => {
        /// This component's styles.
        pub(crate) const SHEET: $crate::css::Sheet = $crate::css::Sheet { name: $name, css: include_str!(concat!($name, ".css")), min: include_str!(concat!(env!("OUT_DIR"), "/", $name, ".min.css")) };
    };
}
pub(crate) use sheet;

/// One component's styles.
#[derive(Clone, Copy, Debug)]
pub struct Sheet {
    /// The component's file name, without its extension.
    pub name: &'static str,
    /// As written, to read and to scan.
    pub css: &'static str,
    /// Minified when the library was built (`build.rs`).
    pub min: &'static str,
}

/// Every component's styles, in the order they apply (a later sheet wins a tie).
pub const SHEETS: &[Sheet] = &[
    crate::layout::page::SHEET,
    crate::layout::page_hero::SHEET,
    crate::layout::hero_stage::SHEET,
    crate::layout::page_pill::SHEET,
    crate::layout::page_note::SHEET,
    crate::layout::loading::SHEET,
    crate::layout::page_foot::SHEET,
    crate::navigation::menu::SHEET,
    crate::data::difficulty::SHEET,
    crate::actions::button::SHEET,
    crate::sections::figure_strip::SHEET,
    crate::sections::feature::SHEET,
    crate::sections::more_link::SHEET,
    crate::sections::release_notes::SHEET,
    crate::sections::section_head::SHEET,
    crate::navigation::tabs::SHEET,
    crate::navigation::filter_bar::SHEET,
    crate::navigation::filter_menu::SHEET,
    crate::navigation::chip::SHEET,
    crate::navigation::search_box::SHEET,
    crate::navigation::result_count::SHEET,
    crate::data::rank_table::SHEET,
    crate::data::sort_head::SHEET,
    crate::data::player_cell::SHEET,
    crate::navigation::pager::SHEET,
    crate::data::segment_bar::SHEET,
    crate::data::pattern_bars::SHEET,
    crate::data::activity_grid::SHEET,
    crate::layout::header::SHEET,
    crate::cards::result_card::SHEET,
    crate::cards::card_title::SHEET,
    crate::cards::card_actions::SHEET,
    crate::cards::rating_chip::SHEET,
    crate::cards::rating_range::SHEET,
    crate::cards::key_badges::SHEET,
    crate::cards::stat_chips::SHEET,
    crate::cards::badge::SHEET,
    crate::cards::map_card::SHEET,
    crate::actions::icon_button::SHEET,
    crate::actions::like_button::SHEET,
    crate::actions::save_toggle::SHEET,
    crate::actions::icon_action::SHEET,
    crate::feedback::confirm_dialog::SHEET,
    crate::feedback::empty_state::SHEET,
    crate::feedback::status_list::SHEET,
    crate::feedback::toast::SHEET,
    crate::feedback::tooltip::SHEET,
    crate::feedback::update_notice::SHEET,
    crate::navigation::filter_tag::SHEET,
    crate::navigation::tag_chips::SHEET,
    crate::navigation::type_switch::SHEET,
    crate::navigation::sort_control::SHEET,
    crate::navigation::facet_group::SHEET,
    crate::navigation::range_field::SHEET,
    crate::navigation::facet_panel::SHEET,
    crate::layout::sidebar_layout::SHEET,
    crate::layout::card_grid::SHEET,
    crate::layout::panel::SHEET,
    crate::layout::prose::SHEET,
    crate::layout::page_section::SHEET,
    crate::layout::page_head::SHEET,
    crate::layout::flow_grid::SHEET,
    crate::data::board_card::SHEET,
    crate::data::rank_row::SHEET,
    crate::data::challenge_row::SHEET,
    crate::identity::brand::SHEET,
    crate::identity::emblem_banner::SHEET,
    crate::identity::user_menu::SHEET,
    crate::cards::comment_row::SHEET,
    crate::cards::outfit_card::SHEET,
    crate::navigation::nav_menu::SHEET,
    crate::actions::download_button::SHEET,
    crate::identity::account_link::SHEET,
    crate::navigation::dev_link::SHEET,
    crate::navigation::menu_toggle::SHEET,
    crate::cards::item_tile::SHEET,
    crate::cards::item_results::SHEET,
    crate::cards::slot_card::SHEET,
    crate::cards::pose_tile::SHEET,
    crate::cards::look_row::SHEET,
    crate::cards::look_pick::SHEET,
    crate::cards::loadout_card::SHEET,
    crate::navigation::segmented::SHEET,
    crate::navigation::action_menu::SHEET,
    crate::layout::flyout::SHEET,
    crate::layout::collapsible_column::SHEET,
    crate::layout::tile_section::SHEET,
    crate::layout::editor_layout::SHEET,
    crate::layout::floating_bar::SHEET,
    crate::layout::side_panel::SHEET,
    crate::navigation::axis_slider::SHEET,
    crate::navigation::select_field::SHEET,
    crate::layout::dropdown::SHEET,
    crate::actions::action_button::SHEET,
    crate::actions::save_form::SHEET,
    crate::actions::link_field::SHEET,
    crate::navigation::toggle::SHEET,
    crate::navigation::swatches::SHEET,
];

/// The Slate theme and the site-wide base the components are written on (`style/base.css`), minified: a site puts it before `stylesheet()`.
pub const BASE: &str = include_str!(concat!(env!("OUT_DIR"), "/base.min.css"));

/// All the components' styles, minified, one after the other.
pub fn stylesheet() -> String {
    SHEETS.iter().map(|sheet| sheet.min).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a sheet says, read as CSS.
    #[derive(Debug, Default, PartialEq, Eq)]
    struct Scan {
        /// The classes the rules style, once, in the order they come: those of the last compound of each selector (`.a .b` styles `b`, where it sits in `a`).
        classes: Vec<String>,
        /// Every custom property the sheet reads with `var(--name)`.
        variables: Vec<String>,
    }

    /// Reads `css` as CSS: its error if it is not, else the classes it styles and the custom properties it uses.
    fn scan(css: &str) -> Result<Scan, String> {
        use lightningcss::stylesheet::{ParserOptions, StyleSheet};
        use lightningcss::visitor::{Visit, VisitTypes, Visitor};
        use lightningcss::{selector::Component, visit_types};

        struct Reader(Scan);
        impl<'i> Visitor<'i> for Reader {
            type Error = std::convert::Infallible;
            fn visit_types(&self) -> VisitTypes {
                visit_types!(SELECTORS | VARIABLES)
            }
            fn visit_selector(&mut self, selector: &mut lightningcss::selector::Selector<'i>) -> Result<(), Self::Error> {
                // Right to left: the classes of the last compound are what the rule styles; what comes after a combinator is only where it applies.
                for part in selector.iter_raw_match_order() {
                    match part {
                        Component::Class(name) => {
                            let name = name.to_string();
                            if !self.0.classes.contains(&name) {
                                self.0.classes.push(name);
                            }
                        }
                        Component::Combinator(_) => break,
                        _ => {}
                    }
                }
                Ok(())
            }
            fn visit_variable(&mut self, variable: &mut lightningcss::properties::custom::Variable<'i>) -> Result<(), Self::Error> {
                let name = variable.name.ident.to_string();
                if !self.0.variables.contains(&name) {
                    self.0.variables.push(name);
                }
                Ok(())
            }
        }
        let mut sheet = StyleSheet::parse(css, ParserOptions::default()).map_err(|error| error.to_string())?;
        let mut reader = Reader(Scan::default());
        let Ok(()) = sheet.visit(&mut reader);
        Ok(reader.0)
    }

    /// Every file is CSS, and a class is styled by one component only (a second copy of a rule is a defect).
    #[test]
    fn sheets_are_css_and_do_not_share_classes() {
        let mut seen: Vec<(String, &str)> = Vec::new();
        for sheet in SHEETS {
            let scan = scan(sheet.css).unwrap_or_else(|error| panic!("{}.css is not CSS: {error}", sheet.name));
            for class in scan.classes {
                if let Some((_, other)) = seen.iter().find(|(seen, _)| *seen == class) {
                    panic!(".{class} is styled by {}.css and by {}.css", other, sheet.name);
                }
                seen.push((class, sheet.name));
            }
        }
    }

    /// A `.css` file in a component's folder that `SHEETS` does not list would be styles nobody gets.
    #[test]
    fn every_css_file_is_listed() {
        fn walk(dir: &std::path::Path, found: &mut Vec<String>) {
            for entry in std::fs::read_dir(dir).expect("the source folder reads").flatten() {
                let path = entry.path();
                if path.is_dir() {
                    walk(&path, found);
                } else if path.extension().is_some_and(|extension| extension == "css") {
                    found.push(path.parent().and_then(|folder| folder.file_name()).expect("a css file has a folder").to_string_lossy().into_owned());
                }
            }
        }
        let mut found = Vec::new();
        walk(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut found);
        for folder in found {
            assert!(SHEETS.iter().any(|sheet| sheet.name == folder), "{folder}/ has a .css file that css::SHEETS does not list");
        }
    }

    #[test]
    fn every_sheet_is_minified_into_the_bundle() {
        let all = stylesheet();
        for sheet in SHEETS {
            assert!(sheet.min.len() < sheet.css.len() && all.contains(sheet.min), "{}.css is not minified into the bundle", sheet.name);
        }
    }
}
