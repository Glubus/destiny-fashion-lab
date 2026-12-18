//! The panel's own lists: the catalog's slots, search, class and the random
//! look.

use super::{Checks, Ctx, reload::Equip};

pub fn slots_filled(cx: &Ctx, checks: &mut Checks) {
    checks.check(
        "catalog: every slot has entries",
        cx.slots.iter().all(|list| !list.is_empty()),
        &format!("{:?}", cx.slots.iter().map(Vec::len).collect::<Vec<_>>()),
    );
}

/// The shader search, the class switch, and picking the worn shader back.
pub fn search_and_class(cx: &mut Ctx, checks: &mut Checks) {
    let class = &cx.args.class;
    let board = &mut cx.board;
    let before = board.filtered_shaders().len();
    board.set_filter("photo");
    let after = board.filtered_shaders().len();
    checks.check(
        "search: \"photo\" drops the shader list",
        after < before,
        &format!("{before} -> {after}"),
    );
    let switched = board.set_class(class);
    checks.check(
        "class: the same class is not a reload, another is",
        !switched && board.set_class("hunter") && board.class == "hunter",
        &format!("{class} -> hunter"),
    );
    board.set_class(class);
    board.set_filter("");
    let picked_shader = board.set_shader(cx.args.shader);
    checks.check(
        "search: the worn shader can be picked from the list",
        picked_shader.is_some(),
        &format!("{:#x}", cx.args.shader),
    );
}

/// One shader for all five slots, each of which changed.
pub fn random_look(cx: &mut Ctx, checks: &mut Checks) {
    let board = &mut cx.board;
    let old_slots: Vec<Option<u32>> = board
        .slots
        .iter()
        .map(|slot| slot.as_ref().map(|entry| entry.hash))
        .collect();
    let random = board.random_look(cx.slots.clone(), 7);
    let changed = random
        .items
        .iter()
        .zip(&old_slots)
        .filter(|((_, hash), old)| Some(*hash) != **old)
        .count();
    checks.check(
        "random look: five slots changed",
        changed == 5,
        &random
            .items
            .iter()
            .zip(&old_slots)
            .map(|((slot, hash), old)| format!("{slot} {:#x}->{:#x}", old.unwrap_or(0), hash))
            .collect::<Vec<_>>()
            .join(", "),
    );
    checks.check(
        "random look: one shader for all",
        random.shader == board.shader.as_ref().map(|entry| entry.hash),
        &format!("shader {:#x}", random.shader.unwrap_or(0)),
    );
}

/// Typing into the filter must not move the camera.
pub fn typing(cx: &mut Ctx, equip: &Equip, checks: &mut Checks) {
    let camera = &equip.camera;
    let yaw = camera.yaw;
    cx.board.set_filter("photo");
    let typed = cx.board.filtered_shaders().len();
    cx.board.set_filter("");
    checks.check(
        "typing: the filter narrows and the camera stays",
        typed < cx.shaders.len() && (camera.yaw - yaw).abs() < f32::EPSILON,
        &format!(
            "{} -> {typed} shaders, yaw {yaw:.4} -> {:.4}",
            cx.shaders.len(),
            camera.yaw
        ),
    );
}
