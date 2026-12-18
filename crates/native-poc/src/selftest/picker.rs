//! The picker's colour families, filters, sort, share link and details line.

use std::collections::BTreeMap;

use dfl_types::catalog::ShaderColor;
use dfl_types::outfit::Kind;

use super::{Checks, Ctx};
use crate::{panel, ui};

/// The shader list's colour families, derived from its palettes when the
/// deployed API does not send `colors` yet.
pub fn families(cx: &Ctx, checks: &mut Checks) {
    let shaders = &cx.shaders;
    let palette = shaders
        .iter()
        .filter(|entry| entry.palette.is_some())
        .count();
    let colored = shaders
        .iter()
        .filter(|entry| !entry.colors.is_empty())
        .count();
    let mut families = BTreeMap::new();
    for entry in shaders {
        for color in &entry.colors {
            *families.entry(color.as_str()).or_insert(0usize) += 1;
        }
    }
    checks.check(
        "filters: every shader palette gives its families",
        colored >= palette,
        &format!(
            "{colored}/{palette} colored of {} ({families:?})",
            shaders.len()
        ),
    );
}

/// The shader tab's filters and sort, then the share link and the details
/// line, all on one shell.
pub fn run(cx: &Ctx, checks: &mut Checks) {
    let mut filters = cx.bare_shell();
    filters.panel.open(panel::Target {
        slot: Some(0),
        kind: Kind::Shader,
    });
    filters.panel.set_entries(coloured_entries());
    colour_filters(&mut filters, checks);
    sort(&mut filters, checks);
    share(cx, &filters, checks);
    details(cx, &mut filters, checks);
}

/// Three shaders that tell the filters and the sort apart.
fn coloured_entries() -> Vec<panel::Entry> {
    vec![
        panel::Entry {
            hash: 0xc001,
            name: "Crimson and Coal".to_owned(),
            colors: vec![ShaderColor::Red, ShaderColor::Black],
            animated: true,
            exotic: false,
            source: Some("Eververse".to_owned()),
            ..panel::Entry::default()
        },
        panel::Entry {
            hash: 0xc002,
            name: "Blue Steel".to_owned(),
            colors: vec![ShaderColor::Blue],
            animated: false,
            exotic: true,
            source: Some("Raid".to_owned()),
            ..panel::Entry::default()
        },
        panel::Entry {
            hash: 0xc003,
            name: "Plain".to_owned(),
            ..panel::Entry::default()
        },
    ]
}

fn colour_filters(filters: &mut ui::Shell, checks: &mut Checks) {
    filters.panel.toggle_color(ShaderColor::Red);
    let red = filters.panel.filtered_entries().len();
    filters.panel.with_effect = true;
    let red_effect = filters.panel.filtered_entries().len();
    filters.panel.toggle_color(ShaderColor::Blue);
    let red_blue = filters.panel.filtered_entries().len();
    checks.check(
        "filters: colors AND, two at most, and the effect switch",
        red == 1 && red_effect == 1 && red_blue == 0,
        &format!("red {red}, red+effect {red_effect}, red+blue {red_blue}"),
    );
}

fn sort(filters: &mut ui::Shell, checks: &mut Checks) {
    filters.panel.clear_filters();
    filters.panel.sort = panel::Sort::Rarity;
    let rare = filters.panel.filtered_entries()[0].name.clone();
    filters.panel.sort = panel::Sort::Source;
    let sourced = filters.panel.filtered_entries()[0].name.clone();
    filters.panel.sort_reversed = true;
    let reversed = filters.panel.filtered_entries()[0].name.clone();
    checks.check(
        "sort: Name, Rarity, Source and the reverse button",
        rare == "Blue Steel" && sourced == "Crimson and Coal" && reversed == "Plain",
        &format!("rarity {rare}, source {sourced}, reversed {reversed}"),
    );
}

fn share(cx: &Ctx, filters: &ui::Shell, checks: &mut Checks) {
    let shared = filters.share_link();
    let prefix = format!("{}/look/", cx.origin);
    checks.check(
        "share: the link is the site's /look page",
        shared.starts_with(&prefix) && shared.len() > prefix.len(),
        &format!("{} chars", shared.len()),
    );
}

/// The details line: one request for the pick's own page.
fn details(cx: &Ctx, filters: &mut ui::Shell, checks: &mut Checks) {
    filters.click_slot(0);
    filters.set_entries(0, cx.slots[0].clone());
    filters.click_entry(0);
    let detail_target = panel::Target {
        slot: Some(0),
        kind: Kind::Armor,
    };
    let detail_hash = filters.held_hash(detail_target).unwrap_or(0);
    let wait = std::time::Instant::now();
    while !filters.has_detail(detail_hash) && wait.elapsed().as_secs_f32() < 20.0 {
        filters.poll_workers();
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let line = filters.detail_line(detail_target);
    checks.check(
        "details: the pick's line names slot, season and owned state",
        filters.has_detail(detail_hash) && line.contains("Season") && line.contains("Owned"),
        &line,
    );
    filters.take_reload();
}
