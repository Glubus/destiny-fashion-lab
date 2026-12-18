use super::layout::wide;
use super::{Entry, Panel, PhoneTab, Tab, Target, layout};
use dfl_types::outfit::Kind;

fn entry(hash: u32, name: &str) -> Entry {
    Entry {
        hash,
        name: name.to_owned(),
        ..Entry::default()
    }
}

fn shaders() -> Vec<Entry> {
    vec![
        entry(1, "3 Connections"),
        entry(2, "Photo Finish"),
        entry(3, "PHOTOGRAPH"),
        entry(4, "Skele-Ghaul"),
    ]
}

fn lists() -> [Vec<Entry>; 5] {
    [
        vec![entry(10, "Helmet A"), entry(11, "Helmet B")],
        vec![entry(20, "Arms A"), entry(21, "Arms B")],
        vec![entry(30, "Chest A"), entry(31, "Chest B")],
        vec![entry(40, "Legs A"), entry(41, "Legs B")],
        vec![entry(50, "Mark A"), entry(51, "Mark B")],
    ]
}

fn panel() -> Panel {
    Panel::new(
        "titan",
        shaders(),
        Some(entry(1, "3 Connections")),
        [Some(entry(10, "Helmet A")), None, None, None, None],
    )
}

#[test]
fn the_filter_narrows_and_ignores_case() {
    let mut panel = panel();
    assert_eq!(panel.filtered_shaders().len(), 4);
    panel.set_filter("photo");
    let found: Vec<u32> = panel
        .filtered_shaders()
        .iter()
        .map(|entry| entry.hash)
        .collect();
    assert_eq!(found, vec![2, 3], "the filter keeps both spellings");
    panel.set_filter("PHOTO");
    assert_eq!(panel.filtered_shaders().len(), 2);
    panel.set_filter("nothing matches this");
    assert!(panel.filtered_shaders().is_empty());
    panel.set_filter("");
    assert_eq!(panel.filtered_shaders().len(), 4);
}

#[test]
fn a_shader_outside_the_filter_cannot_be_worn() {
    let mut panel = panel();
    panel.set_filter("photo");
    assert!(
        panel.set_shader(1).is_none(),
        "3 Connections is filtered out"
    );
    assert_eq!(panel.shader.as_ref().map(|entry| entry.hash), Some(1));
    assert_eq!(panel.set_shader(3).map(|entry| entry.hash), Some(3));
    assert_eq!(panel.shader.as_ref().map(|entry| entry.hash), Some(3));
}

#[test]
fn a_picker_opens_on_its_target_and_the_same_one_closes() {
    let mut panel = panel();
    let helmet = Target {
        slot: Some(0),
        kind: Kind::Ornament,
    };
    assert!(panel.open(helmet));
    assert_eq!(panel.open_target(), Some(helmet));
    assert_eq!(helmet.title(), "Helmet ornament");
    assert!(!panel.open(helmet), "the open one closes");
    assert_eq!(panel.open_target(), None);
    let weapon = Target {
        slot: None,
        kind: Kind::Weapon,
    };
    assert_eq!(weapon.title(), "Weapon");
    assert_eq!(
        weapon.query("titan"),
        "kind=weapon&page_size=100",
        "a weapon is not per slot"
    );
    assert_eq!(
        helmet.query("titan"),
        "kind=ornament&class=titan&slot=helmet&page_size=100"
    );
}

#[test]
fn opening_a_slot_lists_that_slot_only() {
    let mut panel = panel();
    let entries = panel.open_slot(0, lists()[0].clone());
    assert_eq!(entries.len(), 2);
    assert!(entries.iter().all(|entry| entry.name.starts_with("Helmet")));
    assert_eq!(panel.picker.map(|target| target.slot), Some(Some(0)));
}

#[test]
fn equipping_sets_the_item_and_returns_the_outfit() {
    let mut panel = panel();
    panel.open_slot(0, lists()[0].clone());
    let outfit = panel.equip(0, 11).expect("the entry is in the list");
    assert_eq!(outfit.items, vec![("helmet".to_owned(), 11)]);
    assert_eq!(panel.slots[0].as_ref().map(|entry| entry.hash), Some(11));
}

#[test]
fn an_entry_that_does_not_fit_the_slot_is_refused() {
    let mut panel = panel();
    panel.open_slot(0, lists()[0].clone());
    assert!(
        panel.equip(2, 30).is_none(),
        "a chest entry cannot fill the helmet"
    );
    assert!(panel.equip(1, 11).is_none(), "the slot is not the open one");
    assert_eq!(panel.slots[0].as_ref().map(|entry| entry.hash), Some(10));
}

#[test]
fn an_ornament_is_what_the_slot_wears_over_its_piece() {
    let mut panel = panel();
    panel.open(Target {
        slot: Some(0),
        kind: Kind::Ornament,
    });
    panel.set_entries(vec![entry(90, "AION Flowing Cowl")]);
    panel.choose(90).expect("the ornament is in the list");
    assert_eq!(panel.slots[0].as_ref().map(|entry| entry.hash), Some(10));
    assert_eq!(panel.worn(0).map(|entry| entry.hash), Some(90));
    assert_eq!(panel.outfit().items, vec![("helmet".to_owned(), 90)]);
    panel.ornaments[0] = None;
    assert_eq!(panel.outfit().items, vec![("helmet".to_owned(), 10)]);
}

#[test]
fn a_shader_pick_wears_it_and_a_weapon_pick_hands_it_to_the_stage() {
    let mut panel = panel();
    panel.open(Target {
        slot: Some(0),
        kind: Kind::Shader,
    });
    panel.set_entries(vec![entry(3, "PHOTOGRAPH")]);
    panel.choose(3);
    assert_eq!(panel.shader.as_ref().map(|entry| entry.hash), Some(3));
    panel.open(Target {
        slot: None,
        kind: Kind::Weapon,
    });
    panel.set_entries(vec![entry(77, "Ammit AR2")]);
    panel.choose(77);
    assert_eq!(panel.weapon.as_ref().map(|entry| entry.hash), Some(77));
    assert!(panel.status().contains("Ammit AR2"));
}

#[test]
fn a_seeded_random_look_is_deterministic_and_changes_every_slot() {
    let mut first = panel();
    let mut second = panel();
    let one = first.random_look(lists(), 42);
    let two = second.random_look(lists(), 42);
    assert_eq!(one, two, "one seed, one look");
    assert_eq!(one.items.len(), 5, "one entry per slot");
    for (slot, (_, hash)) in one.items.iter().enumerate() {
        let current = panel().slots[slot].as_ref().map(|entry| entry.hash);
        assert_ne!(Some(*hash), current, "the current item is not re-picked");
    }
    let hashes: Vec<u32> = one.items.iter().map(|(_, hash)| *hash).collect();
    let mut unique = hashes.clone();
    unique.dedup();
    assert_eq!(hashes.len(), unique.len(), "no slot repeats another");
    assert_eq!(
        one.shader,
        Some(first.shader.as_ref().expect("a shader").hash)
    );
    assert_eq!(one.shader, two.shader, "one shader for all of them");
}

#[test]
fn a_draw_that_keeps_the_current_item_still_moves_on() {
    let mut panel = panel();
    // Every draw lands on index 0: Helmet A is the current helmet, so
    // the pool without it is what index 0 of the slot picks.
    let outfit = panel.random_look_with(lists(), &mut |_| 0);
    assert_eq!(outfit.items[0].1, 11, "the only other helmet");
    for (slot, (_, hash)) in outfit.items.iter().enumerate().skip(1) {
        assert_eq!(*hash, lists()[slot][0].hash);
    }
    assert_eq!(outfit.shader, Some(1), "index 0 of the shaders");
}

#[test]
fn a_single_candidate_is_the_current_item() {
    let mut panel = Panel::new(
        "titan",
        vec![entry(1, "Only")],
        None,
        std::array::from_fn(|_| None),
    );
    let mut lists = lists();
    lists[0] = vec![entry(10, "Only Helmet")];
    panel.slots[0] = Some(entry(10, "Only Helmet"));
    let outfit = panel.random_look(lists, 7);
    assert_eq!(outfit.items[0].1, 10, "the only option is the current one");
}

/// The layout table: the web editor at 1600, 1000 and 390 px.
#[test]
fn the_columns_are_the_web_editors_at_the_three_widths() {
    // 1600: two 300 columns, 16 apart, 20 page padding, the stage left.
    let page = layout(1600.0, 1000.0, [false; 2]);
    assert!(page.wide);
    assert_eq!(page.header_h, 57.0, "8 + 40 + 8 + the hairline");
    assert_eq!(page.columns_y, (71.0, 982.0), "14 above, 18 below");
    assert_eq!((page.left.left, page.left.right), (20.0, 320.0));
    assert_eq!((page.stage.left, page.stage.right), (336.0, 1264.0));
    assert_eq!((page.right.left, page.right.right), (1280.0, 1580.0));
    assert_eq!(page.stage.width(), 928.0);

    // 1000: the same columns, the stage takes what is left.
    let page = layout(1000.0, 1000.0, [false; 2]);
    assert_eq!((page.stage.left, page.stage.right), (336.0, 664.0));
    assert_eq!(page.stage.width(), 328.0, "1000 - 40 - 600 - 32");
    let folded = layout(1000.0, 1000.0, [true, false]);
    assert_eq!(
        (folded.left.left, folded.left.right),
        (20.0, 118.0),
        "98 slim"
    );
    assert_eq!(folded.stage.width(), 530.0);

    // 390 x 844: the phone layout: the stage on top, tabs, panel.
    let phone = layout(390.0, 844.0, [false; 2]);
    assert!(!phone.wide);
    assert_eq!(phone.header_h, 57.0);
    assert_eq!(
        phone.stage,
        super::Rect {
            left: 8.0,
            right: 382.0
        }
    );
    // 844 * 0.55 = 464.2: the stage keeps 55% of the screen.
    assert!(
        (phone.phone_stage_y.1 - 529.2).abs() < 0.01,
        "{:?}",
        phone.phone_stage_y
    );
    assert_eq!(phone.phone_stage_y.0, 65.0);
    assert!((phone.phone_tabs_y.1 - phone.phone_tabs_y.0 - 36.0).abs() < 1e-4);
    assert!((phone.phone_panel_y.1 - 836.0).abs() < 1e-4);
    assert!(!wide(760.0), "(max-width: 760px) is the phone's");
    assert!(wide(760.5) && wide(1200.0));
}

#[test]
fn the_shader_filters_are_and_together_and_two_colors_at_most() {
    use dfl_types::catalog::ShaderColor;
    let mut panel = panel();
    let mut red = entry(2, "Photo Finish");
    red.colors = vec![ShaderColor::Red, ShaderColor::Black];
    red.animated = true;
    let mut blue = entry(3, "PHOTOGRAPH");
    blue.colors = vec![ShaderColor::Blue];
    let plain = entry(4, "Skele-Ghaul");
    panel.open(Target {
        slot: Some(0),
        kind: Kind::Shader,
    });
    panel.set_entries(vec![plain.clone(), red.clone(), blue.clone()]);
    assert_eq!(panel.filtered_entries().len(), 3);
    panel.toggle_color(ShaderColor::Red);
    assert_eq!(panel.filtered_entries().len(), 1, "red only");
    panel.with_effect = true;
    assert_eq!(panel.filtered_entries().len(), 1, "red and a game effect");
    panel.toggle_color(ShaderColor::Blue);
    assert_eq!(
        panel.filtered_entries().len(),
        0,
        "red and blue at once: nothing has both"
    );
    panel.toggle_color(ShaderColor::Black);
    assert_eq!(
        panel.colors,
        vec![ShaderColor::Blue, ShaderColor::Black],
        "past two, the first chosen goes"
    );
    assert_eq!(panel.filters_active(), 3);
    panel.clear_filters();
    assert_eq!(panel.filters_active(), 0);
    assert_eq!(panel.filtered_entries().len(), 3);
    let target = Target {
        slot: Some(0),
        kind: Kind::Shader,
    };
    assert!(
        target
            .query_filtered(KIND_CLASS, &[ShaderColor::Red], true)
            .contains("&effect=true&colors=red&page_size=100")
    );
}

const KIND_CLASS: &str = "titan";

#[test]
fn the_picker_orders_by_name_rarity_or_source() {
    let mut panel = panel();
    panel.open(Target {
        slot: Some(0),
        kind: Kind::Armor,
    });
    let mut exotic = entry(1, "Alpha");
    exotic.exotic = true;
    exotic.source = Some("Raid".to_owned());
    let mut common = entry(2, "Beta");
    common.source = Some("Eververse".to_owned());
    panel.set_entries(vec![common.clone(), exotic.clone()]);
    assert_eq!(
        panel
            .filtered_entries()
            .iter()
            .map(|entry| entry.name.as_str())
            .collect::<Vec<_>>(),
        ["Alpha", "Beta"]
    );
    panel.sort = super::Sort::Rarity;
    assert_eq!(panel.filtered_entries()[0].hash, 1, "exotic first");
    panel.sort = super::Sort::Source;
    assert_eq!(
        panel.filtered_entries()[0].source.as_deref(),
        Some("Eververse")
    );
    panel.sort_reversed = true;
    assert_eq!(panel.filtered_entries()[0].hash, 1, "and reversed");
    assert_eq!(
        super::Sort::ALL.map(super::Sort::label),
        ["Name", "Rarity", "Source"]
    );
}

#[test]
fn a_presets_angles_move_the_pose_and_the_status_names_it() {
    use dfl_types::pose::Preset;
    let mut panel = panel();
    assert_eq!(panel.pose, Preset::Relaxed);
    assert!(panel.status().contains("Relaxed"));
    panel.pose = Preset::HandOnHip;
    assert!(panel.status().contains("Hand on hip"));
    assert_eq!(panel.pose_label(), "Hand on hip");
    let angles = dfl_types::pose::PoseAngles::preset(Preset::HandOnHip);
    assert!(angles.bones().count() > 10, "the pose turns real bones");
}

#[test]
fn a_detail_line_says_what_the_item_is_and_what_is_unknown() {
    let detail = super::Detail {
        hash: 1,
        name: "Helm".to_owned(),
        kind: "armor".to_owned(),
        slot: Some("helmet".to_owned()),
        season: Some(21),
        source: Some("Eververse".to_owned()),
        owned: None,
    };
    assert_eq!(
        detail.line(),
        "Armor helmet · Season 21 · Eververse · Owned: not checked"
    );
    let unknown = super::Detail {
        season: None,
        owned: Some(true),
        ..detail
    };
    assert!(unknown.line().contains("Season unknown"));
    assert!(unknown.line().ends_with("Owned"));
}

#[test]
fn the_tabs_are_the_web_editors_in_order() {
    assert_eq!(Tab::ALL.map(Tab::label), ["Outfit", "Pose"]);
    assert_eq!(
        PhoneTab::ALL.map(PhoneTab::label),
        ["Armor", "Look", "Pose"]
    );
}
