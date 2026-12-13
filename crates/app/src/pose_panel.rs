//! The Pose tab: ready-made poses and looping animations as tiles, then
//! the joints to adjust by hand (on the sliders, or dragged on the stage).

use glubus_ui::{ActionButton, FacetField, FacetGroup, Icon, PoseTile, Segmented, icon};
use leptos::prelude::*;

use crate::{
    glyphs,
    motion::Animation,
    outfit::Editor,
    pose::{AXES, JointId, PoseAngles, Preset},
};

/// Poses and animations to choose from, then the joint adjustments.
#[component]
pub fn PosePanel(editor: Editor) -> impl IntoView {
    // Joints are adjusted on the frame on show: an animation stops there.
    Effect::new(move |_| {
        if editor.adjusting.get() && editor.animation.get().is_some() {
            editor.freeze();
        }
    });
    let poses = Preset::ALL
        .into_iter()
        .map(|preset| {
            let figure = glyphs::of(preset.key());
            let selected = Signal::derive(move || {
                editor.animation.get().is_none()
                    && editor.pose.with(|pose| *pose == PoseAngles::preset(preset))
            });
            view! {
                <PoseTile
                    label=preset.label()
                    head=figure.head
                    path=figure.path
                    selected
                    on_press=Callback::new(move |()| {
                        editor.animation.set(None);
                        editor.pose.set(PoseAngles::preset(preset));
                    })
                />
            }
        })
        .collect_view();
    let animations = move |dances: bool| {
        Animation::ALL
            .into_iter()
            .filter(move |animation| animation.is_dance() == dances)
            .map(|animation| {
                let figure = animation.glyph();
                let selected = Signal::derive(move || editor.animation.get() == Some(animation));
                view! {
                    <PoseTile
                        label=animation.label()
                        head=figure.head
                        path=figure.path
                        selected
                        playing=editor.playing
                        on_press=Callback::new(move |()| {
                            if editor.animation.get_untracked() == Some(animation) {
                                editor.playing.update(|playing| *playing = !*playing);
                            } else {
                                editor.adjusting.set(false);
                                editor.animation.set(Some(animation));
                                editor.playing.set(true);
                            }
                        })
                    />
                }
            })
            .collect_view()
    };
    view! {
        <div class="motion">
            <h3 class="motion-title">"Poses"</h3>
            <div class="motion-grid" role="group" aria-label="Poses">
                {poses}
            </div>
            <div class="motion-bar">
                <h3 class="motion-title">"Animations"</h3>
                <ActionButton
                    disabled=Signal::derive(move || editor.animation.get().is_none())
                    on_press=Callback::new(move |()| {
                        editor.playing.update(|playing| *playing = !*playing);
                    })
                >
                    {move || {
                        if editor.playing.get() {
                            view! { {icon(Icon::Pause, 14)} "Pause" }.into_any()
                        } else {
                            view! { {icon(Icon::Play, 14)} "Play" }.into_any()
                        }
                    }}
                </ActionButton>
            </div>
            <h4 class="motion-subtitle">"Emotes"</h4>
            <div class="motion-grid" role="group" aria-label="Emotes">
                {animations(false)}
            </div>
            <h4 class="motion-subtitle">"Dances"</h4>
            <div class="motion-grid" role="group" aria-label="Dances">
                {animations(true)}
            </div>
            <div class="motion-adjust">
                <FacetGroup title="Adjust joints" expanded=editor.adjusting>
                    <JointControls editor/>
                </FacetGroup>
            </div>
        </div>
    }
}

/// The joint to turn, its three angles, and the side it applies to.
#[component]
fn JointControls(editor: Editor) -> impl IntoView {
    let joint = editor.joint;
    let symmetric = editor.symmetric;
    let slider = move |axis: usize| {
        let value = move || editor.pose.with(|pose| pose.get(joint.get())[axis]);
        view! {
            <label class="motion-axis">
                <span class="motion-axis-name">{AXES[axis]}</span>
                <input
                    type="range"
                    min="-180"
                    max="180"
                    step="1"
                    prop:value=move || value().to_string()
                    on:input=move |ev| {
                        if let Ok(degrees) = event_target_value(&ev).parse::<f32>() {
                            editor.freeze();
                            editor
                                .pose
                                .update(|pose| {
                                    pose.set(joint.get_untracked(), axis, degrees, symmetric.get_untracked())
                                });
                        }
                    }
                />
                <span class="motion-axis-value">{move || format!("{}°", value())}</span>
            </label>
        }
    };
    view! {
        <FacetField label="Joint" hint="Or drag one on the model.">
            <select
                class="motion-select"
                aria-label="Joint"
                on:change=move |ev| {
                    if let Some(chosen) = JointId::from_key(&event_target_value(&ev)) {
                        joint.set(chosen);
                    }
                }
            >
                {JointId::all()
                    .into_iter()
                    .map(|choice| {
                        view! {
                            <option value=choice.key() selected=move || joint.get() == choice>
                                {choice.label()}
                            </option>
                        }
                    })
                    .collect_view()}
            </select>
        </FacetField>
        <div class="motion-axes">{(0..AXES.len()).map(slider).collect_view()}</div>
        <div hidden=move || !joint.get().has_mirror()>
            <Segmented
                label="Sides"
                options=vec!["This side".to_owned(), "Both sides".to_owned()]
                selected=Signal::derive(move || usize::from(symmetric.get()))
                on_select=Callback::new(move |index: usize| symmetric.set(index == 1))
            />
        </div>
    }
}
