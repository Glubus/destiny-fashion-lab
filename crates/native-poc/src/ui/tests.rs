//! The shell's rules, driven through its plain methods with no window.

use super::Shell;
use crate::panel::Panel;
use crate::store::{Net, Store};
use std::sync::Arc;

fn net() -> Arc<Net> {
    let dir = std::env::temp_dir().join(format!("dfl-ui-test-{}", std::process::id()));
    let store = Store::open(&dir, false).expect("the store opens");
    Net::new(store)
}

fn shell() -> Shell {
    Shell::new(
        net(),
        Panel::new("titan", Vec::new(), None, std::array::from_fn(|_| None)),
    )
}

fn scene_shell() -> Shell {
    let mut shell = shell();
    shell.camera = Some(crate::math::Camera::framing([-0.5; 3], [0.5; 3]));
    shell
}

fn lists() -> [Vec<crate::panel::Entry>; 5] {
    std::array::from_fn(|slot| {
        vec![
            crate::panel::Entry {
                hash: 100 + slot as u32,
                name: "a".into(),
                icon: None,
                ..crate::panel::Entry::default()
            },
            crate::panel::Entry {
                hash: 200 + slot as u32,
                name: "b".into(),
                icon: None,
                ..crate::panel::Entry::default()
            },
        ]
    })
}

#[test]
fn the_share_sites_are_the_webs_percent_encoded_urls() {
    let [x, reddit, bluesky] =
        super::stage::share_links("https://dfl.test/look/aB3?x=1&y=2", "Frost & Fire");
    assert_eq!(x.label, "X");
    assert_eq!(
        x.href,
        "https://twitter.com/intent/tweet?url=https%3A%2F%2Fdfl.test%2Flook%2FaB3%3Fx%3D1%26y%3D2\
         &text=Frost%20%26%20Fire"
    );
    assert_eq!(reddit.label, "Reddit");
    assert!(
        reddit
            .href
            .starts_with("https://www.reddit.com/submit?url=")
    );
    assert_eq!(bluesky.label, "Bluesky");
    assert!(
        bluesky
            .href
            .ends_with("https%3A%2F%2Fdfl.test%2Flook%2FaB3%3Fx%3D1%26y%3D2")
    );
    assert_eq!(super::stage::encode_component("a b/é"), "a%20b%2F%C3%A9");
}

#[test]
fn the_share_link_is_the_sites_look_page() {
    let mut shell = shell();
    shell.panel = Panel::new(
        "titan",
        Vec::new(),
        Some(crate::panel::Entry {
            hash: 3,
            name: "3 Connections".into(),
            ..crate::panel::Entry::default()
        }),
        [
            Some(crate::panel::Entry {
                hash: 42,
                name: "Helm".into(),
                ..crate::panel::Entry::default()
            }),
            None,
            None,
            None,
            None,
        ],
    );
    let link = shell.share_link();
    let prefix = format!("{}/look/", crate::item::ORIGIN);
    assert!(link.starts_with(&prefix), "{link}");
    assert!(
        link.len() > prefix.len(),
        "the link holds the outfit: {link}"
    );
}

#[test]
fn a_drag_turns_the_camera_and_owes_a_frame() {
    let mut shell = scene_shell();
    let yaw = shell.camera.expect("a camera").yaw;
    shell.take_stage_redraw();
    shell.drag(10.0, 0.0);
    assert!(
        (shell.camera.expect("a camera").yaw - yaw).abs() > 1e-4,
        "yaw moved"
    );
    assert!(shell.take_stage_redraw(), "the stage owes a frame");
    assert!(!shell.take_stage_redraw(), "idle again");
}

#[test]
fn a_wheel_changes_the_distance_and_owes_a_frame() {
    let mut shell = scene_shell();
    let distance = shell.camera.expect("a camera").distance;
    shell.wheel(0.5);
    assert!((shell.camera.expect("a camera").distance - distance).abs() > 1e-4);
    assert!(shell.take_stage_redraw());
}

#[test]
fn space_toggles_the_rotation_and_r_resets_the_camera() {
    let mut shell = scene_shell();
    let was = shell.auto_rotate;
    assert!(shell.key(" "));
    assert_ne!(shell.auto_rotate, was);
    let yaw = shell.camera.expect("a camera").yaw;
    shell.drag(5.0, 0.0);
    assert_ne!(shell.camera.expect("a camera").yaw, yaw);
    assert!(shell.key("r"));
    assert_eq!(shell.camera.expect("a camera").yaw, yaw, "r resets");
    assert!(!shell.key("x"), "an unknown key is not consumed");
}

#[test]
fn typing_narrows_the_filter_and_leaves_the_camera() {
    let mut shell = scene_shell();
    shell.panel = Panel::new(
        "titan",
        vec![
            crate::panel::Entry {
                hash: 1,
                name: "Photo Finish".into(),
                icon: None,
                ..crate::panel::Entry::default()
            },
            crate::panel::Entry {
                hash: 2,
                name: "Skele-Ghaul".into(),
                icon: None,
                ..crate::panel::Entry::default()
            },
        ],
        None,
        std::array::from_fn(|_| None),
    );
    let yaw = shell.camera.expect("a camera").yaw;
    for c in "photo".chars() {
        shell.type_char(c);
    }
    assert_eq!(shell.panel.filtered_shaders().len(), 1);
    assert_eq!(shell.camera.expect("a camera").yaw, yaw, "the camera stays");
    shell.backspace();
    assert_eq!(shell.panel.filter, "phot");
}

#[test]
fn the_search_field_swallows_keys_and_leaves_the_camera() {
    let mut shell = scene_shell();
    shell.panel = Panel::new(
        "titan",
        vec![
            crate::panel::Entry {
                hash: 1,
                name: "Photo Finish".into(),
                icon: None,
                ..crate::panel::Entry::default()
            },
            crate::panel::Entry {
                hash: 2,
                name: "Skele-Ghaul".into(),
                icon: None,
                ..crate::panel::Entry::default()
            },
        ],
        None,
        std::array::from_fn(|_| None),
    );
    shell.search_focused = true;
    let yaw = shell.camera.expect("a camera").yaw;
    assert!(shell.search_key("p"));
    assert_eq!(shell.panel.filter, "p");
    assert!(shell.search_key("r"), "the field consumes it");
    assert!(shell.search_key(" "), "and space too");
    assert_eq!(
        shell.camera.expect("a camera").yaw,
        yaw,
        "the camera did not move"
    );
    assert_eq!(shell.panel.filter, "pr ", "r and space went into the text");
    for _ in 0..3 {
        assert!(shell.search_key("backspace"));
    }
    assert_eq!(shell.panel.filter, "");
    assert!(shell.search_key("escape"));
    assert!(!shell.search_focused, "escape drops the focus");
}

#[test]
fn escape_closes_the_picker_and_the_new_menu() {
    let mut shell = shell();
    shell.new_open = true;
    shell.panel.open(crate::panel::Target {
        slot: Some(0),
        kind: dfl_types::outfit::Kind::Ornament,
    });
    assert!(shell.key("escape"));
    assert!(!shell.new_open);
    assert_eq!(shell.panel.open_target(), None);
}

#[test]
fn a_slot_click_opens_that_slot_only() {
    let mut shell = shell();
    assert_eq!(shell.click_slot(2), Some(2));
    assert_eq!(
        shell.panel.open_target().map(|target| target.slot),
        Some(Some(2))
    );
    assert!(
        shell.panel.entries.is_empty(),
        "the caller fetches the list"
    );
    assert_eq!(shell.click_slot(9), None);
}

#[test]
fn an_entry_click_equips_and_asks_for_one_reload() {
    let mut shell = shell();
    shell.click_slot(0);
    shell.set_entries(0, lists()[0].clone());
    assert!(shell.click_entry(1));
    assert_eq!(
        shell.panel.slots[0].as_ref().map(|entry| entry.hash),
        Some(200)
    );
    assert_eq!(shell.reloads(), 1);
    assert!(shell.panel.open_target().is_none(), "the picker closes");
    assert!(shell.take_reload().is_some());
    assert!(shell.take_reload().is_none(), "taken once");
}

#[test]
fn a_tile_click_toggles_its_picker_and_asks_for_its_query() {
    let mut shell = shell();
    let target = crate::panel::Target {
        slot: Some(1),
        kind: dfl_types::outfit::Kind::Ornament,
    };
    let query = shell.click_tile(target).expect("the picker opens");
    assert_eq!(query, "kind=ornament&class=titan&slot=arms&page_size=100");
    assert_eq!(shell.panel.open_target(), Some(target));
    assert_eq!(shell.click_tile(target), None, "the same tile closes it");
}

#[test]
fn a_random_click_changes_all_five_and_asks_for_one_reload() {
    let mut shell = shell();
    assert!(shell.click_random(lists(), 9));
    assert_eq!(shell.reloads(), 1);
    assert!(shell.panel.slots.iter().all(Option::is_some));
    assert!(shell.take_stage_redraw(), "the click asked for a frame");
    assert!(!shell.take_stage_redraw(), "and only one");
}

#[test]
fn the_stage_renders_once_per_change_and_never_while_idle() {
    let mut shell = shell();
    assert!(shell.take_stage_redraw(), "a fresh shell owes one frame");
    assert!(!shell.take_stage_redraw(), "idle: nothing is owed");
    assert_eq!(shell.redraws(), 1, "one render per change");
    assert!(!shell.take_stage_redraw());
    assert_eq!(shell.redraws(), 1, "three idle passes, no render");
}

#[test]
fn the_shell_lays_out_with_the_panels_rules() {
    let shell = shell();
    for (width, height) in [(1600.0f32, 1000.0f32), (1000.0, 800.0), (390.0, 844.0)] {
        let layout = shell.rects(width, height);
        assert_eq!(
            layout,
            crate::panel::layout(width, height, shell.panel.collapsed)
        );
        if layout.wide {
            let total = layout.left.width()
                + layout.stage.width()
                + layout.right.width()
                + 2.0 * glubus_ui::gpui::tokens::EDITOR_GAP
                + 2.0 * glubus_ui::gpui::tokens::EDITOR_PAD_X;
            assert!((total - width).abs() < 1e-3);
        } else {
            assert_eq!(
                layout.stage.width(),
                width - 2.0 * glubus_ui::gpui::tokens::INSET_SM
            );
            assert!(layout.phone_stage_y.1 > layout.phone_stage_y.0);
            assert!(layout.phone_panel_y.1 > layout.phone_panel_y.0);
        }
    }
}

#[test]
fn a_scene_lands_its_worn_items_in_the_slots() {
    let scene = crate::item::Scene {
        name: "titan set".to_owned(),
        worn: std::array::from_fn(|slot| {
            (slot == 0).then(|| crate::item::Worn {
                hash: 42,
                name: "AION Flowing Cowl".to_owned(),
                icon: None,
            })
        }),
        shader: None,
        weapon_entry: None,
        batches: Vec::new(),
        min: [-0.5; 3],
        max: [0.5; 3],
        animations: None,
        iridescence: None,
        skeleton: None,
        clip: None,
        pose: None,
        table: None,
        weapon: Vec::new(),
        weapon_name: None,
    };
    let shell = shell().with_scene(scene);
    assert_eq!(
        shell.panel.slots[0].as_ref().map(|entry| entry.hash),
        Some(42)
    );
    assert!(shell.panel.slots[1].is_none());
}
