//! The entry point: `StartState` and the window `run` opens.

use std::sync::Arc;

use gpui::{App, AppContext as _, WindowBounds, WindowOptions};
use gpui_platform::application;

use super::Shell;
use crate::item;
use crate::panel::{Panel, Tab, Target};
use crate::store::Net;
use glubus_ui::gpui::tokens::px;

/// What the shell starts with: the capture flags and the account chip's
/// panel, all off on a plain run.
#[derive(Clone, Copy, Debug, Default)]
pub struct StartState {
    pub settings: bool,
    pub download: bool,
    /// The picker to open on the first frame (the capture harness).
    pub picker: Option<Target>,
    pub filters: bool,
    pub pose_tab: bool,
    /// Open the hover card on the picker's first tile (captures).
    pub hover: bool,
    /// Turn a joint and show its accent (captures).
    pub joint: bool,
}

/// Runs the shell: a window, hidden and inactive unless `visible`.
///
/// # Errors
/// The platform could not start or the window could not be built.
#[allow(clippy::too_many_arguments, reason = "the shell's start state")]
pub fn run(
    scene: item::Scene,
    panel: Panel,
    net: Arc<Net>,
    snapshot: Option<Arc<crate::catalog::Snapshot>>,
    visible: bool,
    size: (u32, u32),
    start: StartState,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut shell = Shell::new(net, panel)
        .with_snapshot(snapshot)
        .with_scene(scene);
    if start.pose_tab {
        shell.panel.tab = Tab::Pose;
    }
    if start.settings {
        let _ = shell.open_settings();
    }
    if start.download {
        shell.start_download_all();
    }
    if let Some(target) = start.picker {
        shell.show_picker(target);
        shell.panel.filters_open = start.filters;
    }
    if start.hover {
        shell.set_window_size((size.0 as f32, size.1 as f32));
        shell.demo_hover((size.0 as f32 * 0.32, size.1 as f32 * 0.52));
    }
    if start.joint {
        shell.panel.tab = Tab::Pose;
        shell.demo_joint();
    }
    application().run(move |cx: &mut App| {
        let bounds = gpui::Bounds::new(
            gpui::point(px(40.0), px(40.0)),
            gpui::size(px(size.0 as f32), px(size.1 as f32)),
        );
        // Shown without asking for the focus: the Windows platform shows a
        // window through its placement, and a placement taken from a hidden
        // window would keep it hidden when it is also asked for the focus.
        let options = WindowOptions {
            show: visible,
            focus: false,
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            ..Default::default()
        };
        let opened = cx.open_window(options, move |window, cx| {
            window.set_window_title("Destiny Fashion Lab — Editor");
            cx.new(|cx| {
                let mut shell = shell;
                shell.focus = Some(cx.focus_handle());
                shell
            })
        });
        opened.detach();
        if !visible {
            cx.activate(false);
        }
    });
    Ok(())
}
