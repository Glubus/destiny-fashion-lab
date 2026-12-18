//! The page's columns at a window size.

use glubus_ui::gpui::tokens;

/// A rectangle of the window, in logical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub left: f32,
    pub right: f32,
}

impl Rect {
    #[must_use]
    pub fn width(self) -> f32 {
        self.right - self.left
    }
}

/// The page at a window size: the wide layout is the editor's three
/// columns under the site header; the phone layout is the stage on top, the
/// tab row, then the one column the tab picks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    pub wide: bool,
    pub header_h: f32,
    /// The three columns' band (the stage's height, wide).
    pub columns_y: (f32, f32),
    pub left: Rect,
    pub stage: Rect,
    pub right: Rect,
    /// The phone layout's second row: the stage, the tabs, the panel.
    pub phone_stage_y: (f32, f32),
    pub phone_tabs_y: (f32, f32),
    pub phone_panel_y: (f32, f32),
}

/// The width the page keeps its columns at (`(max-width: 760px)` is the
/// phone's).
#[must_use]
pub fn wide(width: f32) -> bool {
    width > tokens::PHONE_MAX
}

/// The columns at `width` and `height`: `collapsed` is whether each side
/// column is folded to its slim width.
#[must_use]
pub fn layout(width: f32, height: f32, collapsed: [bool; 2]) -> Layout {
    let header_h = tokens::HEADER_PAD_Y * 2.0 + tokens::HEADER_ITEM_H + tokens::HAIRLINE;
    if !wide(width) {
        let stage_h = (height * tokens::PHONE_STAGE_SHARE).max(
            height
                - tokens::NAV_H
                - tokens::PHONE_TAB_BAND
                - 3.0 * tokens::PHONE_CARD_H
                - tokens::PHONE_STAGE_EXTRA,
        );
        let stage_y = (
            header_h + tokens::INSET_SM,
            header_h + tokens::INSET_SM + stage_h,
        );
        let tabs_y = (
            stage_y.1 + tokens::INSET_SM,
            stage_y.1 + tokens::INSET_SM + tokens::H_MD,
        );
        let panel_y = (tabs_y.1 + tokens::INSET_SM, height - tokens::INSET_SM);
        let x = Rect {
            left: tokens::INSET_SM,
            right: width - tokens::INSET_SM,
        };
        return Layout {
            wide: false,
            header_h,
            columns_y: (stage_y.0, panel_y.1),
            left: x,
            stage: x,
            right: x,
            phone_stage_y: stage_y,
            phone_tabs_y: tabs_y,
            phone_panel_y: panel_y,
        };
    }
    let left_w = if collapsed[0] {
        tokens::COL_SLIM
    } else {
        tokens::COL_W
    };
    let right_w = if collapsed[1] {
        tokens::COL_SLIM
    } else {
        tokens::COL_W
    };
    let left = Rect {
        left: tokens::EDITOR_PAD_X,
        right: tokens::EDITOR_PAD_X + left_w,
    };
    let stage = Rect {
        left: left.right + tokens::EDITOR_GAP,
        right: width - tokens::EDITOR_PAD_X - right_w - tokens::EDITOR_GAP,
    };
    let right = Rect {
        left: stage.right + tokens::EDITOR_GAP,
        right: width - tokens::EDITOR_PAD_X,
    };
    let columns_y = (
        header_h + tokens::EDITOR_PAD_TOP,
        height - tokens::EDITOR_PAD_BOTTOM,
    );
    Layout {
        wide: true,
        header_h,
        columns_y,
        left,
        stage,
        right,
        phone_stage_y: columns_y,
        phone_tabs_y: columns_y,
        phone_panel_y: columns_y,
    }
}
