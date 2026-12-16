//! The stage, its floating bar and the Share and New menus.

use std::sync::Arc;
use std::time::Duration;

use gpui::{Context, FocusHandle, IntoElement, MouseButton, RenderImage, div, img, prelude::*};

use super::Shell;
use crate::panel::{self, Entry, Tab};
use glubus_ui::gpui::tokens::{self, px};
use glubus_ui::gpui::{ActionButton, ActionKind, Segmented};

impl Shell {
    fn release_drag(&mut self, cx: &mut Context<Self>) {
        if self.dragging {
            self.end_drag();
            cx.notify();
        }
    }

    /// The stage: the canvas, the floating bar and the status line.
    pub(super) fn stage(
        &self,
        frame: Option<Arc<RenderImage>>,
        width: f32,
        height: f32,
        focus: &FocusHandle,
        picker: Option<gpui::Div>,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let mut stage = div()
            .id("stage")
            .flex_1()
            .min_w_0()
            .h(px(height))
            .relative()
            .rounded(px(tokens::STAGE_RADIUS))
            .border_1()
            .border_color(tokens::LINE)
            .bg(tokens::STAGE_BG)
            .overflow_hidden()
            .track_focus(focus)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &gpui::MouseDownEvent, _window, _cx| {
                    let local = (
                        f32::from(event.position.x) - this.stage_origin.0,
                        f32::from(event.position.y) - this.stage_origin.1,
                    );
                    this.joint_drag = if this.panel.animation.is_none() {
                        this.joint_under(local)
                    } else {
                        None
                    };
                    this.dragging = true;
                    this.last_point = Some(event.position);
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _event: &gpui::MouseUpEvent, _window, cx| this.release_drag(cx)),
            )
            // A release over the rail, a menu or outside the window ends the drag too.
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _event: &gpui::MouseUpEvent, _window, cx| this.release_drag(cx)),
            )
            .on_mouse_move(
                cx.listener(|this, event: &gpui::MouseMoveEvent, _window, cx| {
                    // Released outside the window: no up event ever came.
                    if this.dragging && event.pressed_button != Some(MouseButton::Left) {
                        this.release_drag(cx);
                    }
                    if this.dragging {
                        if let Some(last) = this.last_point {
                            let dx: f32 = (event.position.x - last.x).into();
                            let dy: f32 = (event.position.y - last.y).into();
                            if let Some(joint) = this.joint_drag {
                                this.drag_joint(joint, dx, dy);
                            } else {
                                this.drag(dx * 0.01, dy * 0.01);
                            }
                            cx.notify();
                        }
                        this.last_point = Some(event.position);
                    }
                }),
            )
            .on_scroll(cx.listener(|this, event: &gpui::ScrollEvent, _window, cx| {
                let delta: f32 = event.delta.pixel_delta(px(1.0)).y.into();
                this.wheel(delta * 0.01);
                cx.notify();
            }))
            .on_key_down(
                cx.listener(|this, event: &gpui::KeyDownEvent, _window, cx| {
                    let consumed = if this.search_focused {
                        this.search_key(&event.keystroke.key)
                    } else {
                        this.key(&event.keystroke.key)
                    };
                    if consumed {
                        cx.notify();
                    }
                }),
            );
        if let Some(frame) = frame {
            stage = stage.child(
                div()
                    .absolute()
                    .top(px(0.0))
                    .left(px(0.0))
                    .right(px(0.0))
                    .bottom(px(0.0))
                    .child(img(frame).w_full().h_full()),
            );
        }
        if self.panel.tab == Tab::Pose
            && self.panel.animation.is_none()
            && let Some(camera) = self.camera
        {
            let mut handles = div();
            for (joint, point) in &self.joint_points {
                let Some(at) = camera.project(*point, width / height.max(1.0)) else {
                    continue;
                };
                let (x, y) = (at[0] * width, at[1] * height);
                let active = self.joint_drag == Some(*joint);
                handles = handles.child(
                    div()
                        .absolute()
                        .left(px(x - 7.0))
                        .top(px(y - 7.0))
                        .w(px(14.0))
                        .h(px(14.0))
                        .rounded_full()
                        .border_1()
                        .border_color(tokens::INK)
                        .bg(if active {
                            tokens::ACCENT
                        } else {
                            tokens::TEXT_2
                        })
                        .opacity(0.9),
                );
            }
            stage = stage.child(handles);
        }
        let stage = stage.child(self.floating_bar(cx)).child(
            div()
                .absolute()
                .left(px(tokens::STAGE_STATUS_INSET_X))
                .bottom(px(tokens::STAGE_STATUS_INSET_Y))
                .text_size(px(tokens::STAGE_STATUS_FS))
                .text_color(tokens::TEXT_2)
                .child(if self.status.is_empty() {
                    self.panel.status()
                } else {
                    self.status.clone()
                }),
        );
        match picker {
            Some(picker) => stage.child(picker).into_any_element(),
            None => stage.into_any_element(),
        }
    }

    /// The bar over the canvas: New outfit, Random look, Share, Save.
    pub(super) fn floating_bar(&self, cx: &mut Context<Self>) -> gpui::Div {
        let new_open = self.new_open;
        let new =
            ActionButton::new("New outfit").on_press(cx.listener(|this, _event, _window, cx| {
                this.new_open = !this.new_open;
                cx.notify();
            }));
        let random =
            ActionButton::new("Random look").on_press(cx.listener(|this, _event, _window, cx| {
                let class = this.panel.class.clone();
                let origin = this.origin.clone();
                let close = std::sync::Arc::new(std::sync::Mutex::new(false));
                let flag = close.clone();
                let slots = std::sync::Arc::new(std::sync::Mutex::new(std::array::from_fn::<
                    Option<Vec<Entry>>,
                    5,
                    _,
                >(|_| None)));
                let lists = slots.clone();
                std::thread::spawn(move || {
                    for slot in 0..panel::SLOTS.len() {
                        let query = format!(
                            "kind=armor&class={class}&slot={}&page_size=100&exotic=false",
                            panel::SLOTS[slot]
                        );
                        let entries = panel::fetch(&origin, &query);
                        if let Ok(mut lists) = lists.lock() {
                            lists[slot] = Some(entries);
                        }
                    }
                    if let Ok(mut done) = flag.lock() {
                        *done = true;
                    }
                });
                cx.spawn(async move |this, cx| {
                    loop {
                        cx.background_executor()
                            .timer(Duration::from_millis(40))
                            .await;
                        let done = close.lock().is_ok_and(|done| *done);
                        if !done {
                            continue;
                        }
                        let mut taken: [Vec<Entry>; 5] = std::array::from_fn(|_| Vec::new());
                        if let Ok(mut lists) = slots.lock() {
                            for (slot, list) in lists.iter_mut().enumerate() {
                                taken[slot] = list.take().unwrap_or_default();
                            }
                        }
                        this.update(cx, |this, cx| {
                            let seed = std::time::SystemTime::now()
                                .duration_since(std::time::UNIX_EPOCH)
                                .map_or(7, |d| u64::from(d.subsec_nanos()) | 1);
                            if this.click_random(taken, seed) {
                                if let Some(status) = this.begin_reload() {
                                    this.status = status;
                                }
                                Self::watch(cx);
                            }
                            this.start_icon_downloads(cx);
                            cx.notify();
                        })
                        .ok();
                        break;
                    }
                })
                .detach();
                cx.notify();
            }));
        let share_open = self.share_open;
        let share = ActionButton::new("Share")
            .kind(ActionKind::primary_if(share_open))
            .on_press(cx.listener(|this, _event, _window, cx| {
                this.share_open = !this.share_open;
                cx.notify();
            }));
        let share_menu = if share_open {
            Some(self.share_menu(cx))
        } else {
            None
        };
        let save = ActionButton::new("Save")
            .kind(ActionKind::Primary)
            .disabled(true);
        let phone = self.phone_now;
        div()
            .absolute()
            .top(px(tokens::FLOAT_TOP))
            .left(px(tokens::FLOAT_INSET))
            .right(px(tokens::FLOAT_INSET))
            .flex()
            .flex_row()
            .items_start()
            .gap(px(tokens::FLOAT_GAP))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(tokens::FLOAT_GAP))
                    .child(new)
                    .child(if new_open {
                        div()
                            .absolute()
                            .top(px(tokens::ACTION_H + tokens::FLOAT_GAP))
                            .left(px(0.0))
                            .child(self.new_menu(cx))
                            .into_any_element()
                    } else {
                        div().hidden().into_any_element()
                    }),
            )
            .child(if phone {
                // The phone bar keeps the two actions a phone can do; Save
                // needs a sign-in and Share stays one tap away.
                div()
                    .ml_auto()
                    .flex()
                    .flex_row()
                    .gap(px(tokens::FLOAT_GAP))
                    .child(random)
                    .into_any_element()
            } else {
                div()
                    .ml_auto()
                    .relative()
                    .flex()
                    .flex_row()
                    .gap(px(tokens::FLOAT_GAP))
                    .child(random)
                    .child(share)
                    .child(save)
                    .child(if let Some(menu) = share_menu {
                        div()
                            .absolute()
                            .top(px(tokens::ACTION_H + tokens::FLOAT_GAP))
                            .right(px(0.0))
                            .child(menu)
                            .into_any_element()
                    } else {
                        div().hidden().into_any_element()
                    })
                    .into_any_element()
            })
    }

    /// The Share menu: the link, the sites the web posts it to, and the
    /// site's own "Wear in game" page (this build has no Bungie account to
    /// change gear with, so it is a link).
    pub(super) fn share_menu(&self, cx: &mut Context<Self>) -> gpui::Div {
        let link = self.share_link();
        let sites = share_links(&link, "Destiny Fashion Lab");
        let copy = ActionButton::new("Copy link")
            .kind(ActionKind::Primary)
            .on_press(cx.listener(|this, _event, _window, cx| {
                let link = this.share_link();
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(link.clone()));
                this.status = format!("link copied: {link}");
                this.share_open = false;
                cx.notify();
            }));
        let mut sites_row = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .gap(px(tokens::INSET_SM));
        for site in sites {
            let (label, href) = (site.label, site.href);
            sites_row = sites_row.child(ActionButton::new(label).on_press(cx.listener(
                move |this, _event, _window, cx| {
                    cx.open_url(&href);
                    this.share_open = false;
                    cx.notify();
                },
            )));
        }
        let wear = {
            let href = link.clone();
            ActionButton::new("Wear in game").on_press(cx.listener(
                move |this, _event, _window, cx| {
                    cx.open_url(&href);
                    this.status = "Wear in game opens on the site: sign in there".to_owned();
                    this.share_open = false;
                    cx.notify();
                },
            ))
        };
        div()
            .flex()
            .flex_col()
            .gap(px(tokens::FLY_GAP))
            .p(px(tokens::PANEL_PAD))
            .w(px(tokens::COL_W - 2.0 * tokens::PANEL_PAD))
            .rounded(px(tokens::FLY_RADIUS))
            .border_1()
            .border_color(tokens::BORDER_STRONG)
            .bg(tokens::PLATE_RAISED)
            .child(
                div()
                    .text_size(px(tokens::FS_XS))
                    .text_color(tokens::TEXT_3)
                    .text_ellipsis()
                    .child(link),
            )
            .child(copy)
            .child(sites_row)
            .child(wear)
    }

    /// The New outfit menu: the class, then Start.
    pub(super) fn new_menu(&self, cx: &mut Context<Self>) -> gpui::Div {
        let classes = dfl_types::outfit::Class::ALL;
        let selected = classes
            .iter()
            .position(|class| class.as_str() == self.panel.class);
        let segmented = Segmented::new(
            "new-class",
            classes.iter().map(|class| class.label()),
            selected,
        )
        .on_select(cx.listener(|this, index: &usize, _window, cx| {
            this.panel
                .set_class(dfl_types::outfit::Class::ALL[*index].as_str());
            cx.notify();
        }));
        div()
            .flex()
            .flex_col()
            .gap(px(tokens::FLY_GAP))
            .p(px(tokens::PANEL_PAD))
            .w(px(tokens::COL_W - 2.0 * tokens::PANEL_PAD))
            .rounded(px(tokens::FLY_RADIUS))
            .border_1()
            .border_color(tokens::BORDER_STRONG)
            .bg(tokens::PLATE_RAISED)
            .child(segmented)
            .child(
                ActionButton::new("Start")
                    .kind(ActionKind::Primary)
                    .on_press(cx.listener(|this, _event, _window, cx| {
                        let index = dfl_types::outfit::Class::ALL
                            .iter()
                            .position(|class| class.as_str() == this.panel.class)
                            .unwrap_or(0);
                        if this.click_class(index) {
                            if let Some(status) = this.begin_reload() {
                                this.status = status;
                            }
                            Self::watch(cx);
                        }
                        this.new_open = false;
                        cx.notify();
                    })),
            )
    }

    /// The link `Share` copies: the web's own share encoding, so the link
    /// opens `/look/…` on the site.
    #[must_use]
    pub fn share_link(&self) -> String {
        let payload = self.panel.payload();
        format!(
            "{}/look/{}",
            self.origin.trim_end_matches('/'),
            link::encode(&payload)
        )
    }
}

/// A destination of the Share menu, as the web's `editor::share`.
pub(super) struct ShareSite {
    pub(super) label: &'static str,
    pub(super) href: String,
}

/// Where to post `url` with `text`: X, Reddit and Bluesky, percent-encoded
/// into the query string, exactly as the site builds them.
pub(super) fn share_links(url: &str, text: &str) -> [ShareSite; 3] {
    let url_param = encode_component(url);
    let text_param = encode_component(text);
    let bluesky = encode_component(&format!("{text} {url}"));
    [
        ShareSite {
            label: "X",
            href: format!("https://twitter.com/intent/tweet?url={url_param}&text={text_param}"),
        },
        ShareSite {
            label: "Reddit",
            href: format!("https://www.reddit.com/submit?url={url_param}&title={text_param}"),
        },
        ShareSite {
            label: "Bluesky",
            href: format!("https://bsky.app/intent/compose?text={bluesky}"),
        },
    ]
}

/// `text` with everything but the unreserved characters percent-encoded, as
/// `state::api::encode_component` does for the web.
pub(super) fn encode_component(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// The share encoding, shared with the web: the same file, so a link made
/// here is a link `/look/…` there.
#[path = "../../../state/src/link.rs"]
#[allow(
    dead_code,
    reason = "the share codec: the shell encodes a link, the site decodes it"
)]
mod link;
