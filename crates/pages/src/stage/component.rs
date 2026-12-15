#[cfg(feature = "hydrate")]
use super::browser;
use super::input::{joint_down, pointer_down, pointer_move, pointer_up, wheel};
use super::{Markers, StageStatus};
use dfl_types::pose::JointId;
use leptos::{html, prelude::*};
use state::outfit::{Editor, PanelTab};

#[component]
pub fn Stage(editor: Editor) -> impl IntoView {
    let canvas = NodeRef::<html::Canvas>::new();
    let status = RwSignal::new(StageStatus::default());
    // Where each joint of `JointId::all()` shows on the canvas.
    let markers = RwSignal::new(Markers::new());

    #[cfg(feature = "hydrate")]
    {
        // Loads go to this page's scene: on a page reached by navigation
        // the canvas comes after the first run of the effects, while the
        // previous page's scene is still the current one.
        let mounted = RwSignal::new(false);
        Effect::new(move |_| {
            if let Some(canvas) = canvas.get() {
                browser::mount(canvas, status, markers);
                mounted.set(true);
            }
        });
        // The picker covers part of the stage: the guardian moves beside it.
        Effect::new(move |_| {
            editor.picker.get();
            browser::refit();
        });
        Effect::new(move |_| editor.pose.with(browser::set_pose));
        Effect::new(move |_| {
            browser::set_animation(editor.animation.get(), editor.playing.get(), status);
        });
        // The animation clock stops with the stage; the next one restarts it.
        on_cleanup(browser::unmount);
        Effect::new(move |_| {
            if mounted.get() {
                browser::want_weapon(editor.weapon.get(), editor.body.get(), editor, status);
            }
        });
        Effect::new(move |_| {
            if !mounted.get() {
                return;
            }
            let body = editor.body.get();
            let class = editor.class.get();
            for slot in dfl_types::outfit::Slot::ALL {
                let pick = editor.slot(slot).get();
                let default = class.default_armor(slot);
                browser::want(slot.index(), pick, default, body, editor, status);
            }
        });
    }
    view! {
        <div class="viewport">
            <canvas
                node_ref=canvas
                class="stage"
                on:pointerdown=|e| pointer_down(&e)
                on:pointermove=|e| pointer_move(&e)
                on:pointerup=|e| pointer_up(&e)
                on:pointercancel=|e| pointer_up(&e)
                on:wheel=|e| wheel(&e)
            ></canvas>
            <JointMarkers editor markers/>
        </div>
        <div class="stage-status">
            {move || {
                let status = status.get();
                if let Some(error) = status.error {
                    format!("Loading failed: {error}")
                } else if status.loading > 0 {
                    "Loading models…".to_owned()
                } else {
                    String::new()
                }
            }}
        </div>
    }
}

/// The joints over the stage, while the pose tab's joint adjustments are
/// open: pressing one picks it, dragging it moves it. An animation has no
/// joints to move.
#[component]
fn JointMarkers(editor: Editor, markers: RwSignal<Markers>) -> impl IntoView {
    view! {
        <div
            class="joints"
            hidden=move || {
                editor.tab.get() != PanelTab::Pose || !editor.adjusting.get()
                    || editor.animation.get().is_some()
            }
        >
            {JointId::all()
                .into_iter()
                .enumerate()
                .map(|(index, joint)| {
                    let at = move || markers.with(|m| m.get(index).copied().flatten());
                    let percent = move |axis: usize| {
                        at().map(|at| format!("{}%", at[axis] * 100.0)).unwrap_or_default()
                    };
                    let shown = move || joint.shows_marker(editor.joint.get());
                    view! {
                        <button
                            class="joint"
                            class:selected=move || editor.joint.get() == joint
                            hidden=move || at().is_none() || !shown()
                            style:left=move || percent(0)
                            style:top=move || percent(1)
                            title=joint.label()
                            aria-label=joint.label()
                            on:pointerdown=move |e| joint_down(&e, joint, editor)
                        ></button>
                    }
                })
                .collect_view()}
        </div>
    }
}
