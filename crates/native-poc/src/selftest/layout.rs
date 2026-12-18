//! The web editor's three columns and the phone stack.

use glubus_ui::gpui::tokens;

use super::Checks;
use crate::panel;

/// The three columns at the three widths of the table.
pub fn widths(checks: &mut Checks) {
    let narrow = panel::layout(1000.0, 800.0, [false; 2]);
    let wide = panel::layout(1600.0, 1000.0, [false; 2]);
    checks.check(
        "layout: 300/928/300 at 1600, 300/328/300 at 1000",
        (wide.left.width(), wide.stage.width(), wide.right.width()) == (300.0, 928.0, 300.0)
            && (
                narrow.left.width(),
                narrow.stage.width(),
                narrow.right.width(),
            ) == (300.0, 328.0, 300.0),
        &format!(
            "1600: {:.0}/{:.0}/{:.0}, 1000: {:.0}/{:.0}/{:.0}",
            wide.left.width(),
            wide.stage.width(),
            wide.right.width(),
            narrow.left.width(),
            narrow.stage.width(),
            narrow.right.width()
        ),
    );
}

pub fn phone(checks: &mut Checks) {
    let phone = panel::layout(390.0, 844.0, [false; 2]);
    checks.check(
        "layout: the phone stacks the stage, the tabs and one column",
        !phone.wide
            && (phone.phone_stage_y.0 - 65.0).abs() < 1e-3
            && (phone.phone_stage_y.1 - 529.2).abs() < 0.01
            && (phone.phone_tabs_y.1 - phone.phone_tabs_y.0 - 36.0).abs() < 1e-3,
        &format!(
            "stage {:.0}..{:.0}, tabs {:.0}..{:.0}, panel {:.0}..{:.0}",
            phone.phone_stage_y.0,
            phone.phone_stage_y.1,
            phone.phone_tabs_y.0,
            phone.phone_tabs_y.1,
            phone.phone_panel_y.0,
            phone.phone_panel_y.1
        ),
    );
}

/// The layout table's widths, as the shell lays them out.
pub fn columns_meet(checks: &mut Checks) {
    for width in [1600.0f32, 1000.0] {
        let layout = panel::layout(width, 1000.0, [false; 2]);
        for (name, rect) in [
            ("armor", layout.left),
            ("stage", layout.stage),
            ("outfit", layout.right),
        ] {
            checks.bound(width, name, rect);
        }
        checks.check(
            &format!("layout: the three columns meet at {width:.0}"),
            layout.left.right + tokens::EDITOR_GAP == layout.stage.left
                && layout.stage.right + tokens::EDITOR_GAP == layout.right.left,
            &format!(
                "armor {:.0}..{:.0}, stage {:.0}..{:.0}, outfit {:.0}..{:.0}",
                layout.left.left,
                layout.left.right,
                layout.stage.left,
                layout.stage.right,
                layout.right.left,
                layout.right.right
            ),
        );
    }
}
