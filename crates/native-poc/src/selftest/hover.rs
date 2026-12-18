//! Hover cards: placed beside the cursor, inside the window.

use glubus_ui::gpui::tokens;

use super::{Checks, Ctx};
use crate::{panel, ui};

pub fn card(cx: &Ctx, checks: &mut Checks) {
    let shaders = &cx.shaders;
    let mut hover_shell = cx.bare_shell();
    hover_shell.panel.open(panel::Target {
        slot: Some(0),
        kind: dfl_types::outfit::Kind::Shader,
    });
    hover_shell
        .panel
        .set_page(shaders.clone(), Some((1, shaders.len() as u64)));
    hover_shell.set_window_size((1600.0, 1000.0));
    let hovered = shaders.first().cloned().expect("a shader");
    let pointer = (500.0f32, 400.0f32);
    let card = (
        tokens::COL_W - 2.0 * tokens::PANEL_PAD,
        tokens::COL_W * 0.82,
    );
    let (card_x, card_y) = ui::Shell::hover_rect(pointer, (1600.0, 1000.0), card);
    let off_cursor = pointer.0 < card_x
        || pointer.0 > card_x + card.0
        || pointer.1 < card_y
        || pointer.1 > card_y + card.1;
    let inside =
        card_x >= 0.0 && card_y >= 0.0 && card_x + card.0 <= 1600.0 && card_y + card.1 <= 1000.0;
    hover_shell.hover_entry_at(hovered.clone(), pointer);
    let pointed = hover_shell.hover_hash() == Some(hovered.hash);
    let escaped = hover_shell.key("escape") && hover_shell.hover_hash().is_none();
    checks.check(
        "hover: a card beside the cursor, inside the window, escape closes",
        pointed && escaped && off_cursor && inside,
        &format!(
            "{:#x} at {:.0},{:.0} on {:.0}x{:.0}, card {card_x:.0},{card_y:.0}",
            hovered.hash, pointer.0, pointer.1, card.0, card.1
        ),
    );
}
