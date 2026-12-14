//! The Pose tab: ready-made poses and looping animations as tiles, then
//! the joints to adjust by hand (on the sliders, or dragged on the stage).

use glubus_ui::{
    ActionButton, ActionSize, AxisList, AxisSlider, FacetField, FacetGroup, Icon, PoseTile,
    Segmented, SelectField, SelectOption, TileBar, TileLevel, TilePanel, TileSection, icon,
};
use leptos::prelude::*;

use crate::{
    core::glyphs,
    core::motion::Animation,
    core::outfit::Editor,
    core::pose::{AXES, JointId, PoseAngles, Preset},
};

/// The pose of the frame on the stage, which only the browser has.
fn frozen_pose() -> Option<PoseAngles> {
    #[cfg(feature = "hydrate")]
    let pose = crate::pages::stage::frozen_pose();
    #[cfg(not(feature = "hydrate"))]
    let pose = None;
    pose
}

/// Poses and animations to choose from, then the joint adjustments.
#[component]
pub fn PosePanel(editor: Editor) -> impl IntoView {
    // Joints are adjusted on the frame on show: an animation stops there.
    Effect::new(move |_| {
        if editor.adjusting.get() && editor.animation.get().is_some() {
            editor.freeze(frozen_pose);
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
        <TilePanel foot=ViewFn::from(move || {
            view! {
                <FacetGroup title="Adjust joints" expanded=editor.adjusting>
                    <JointControls editor/>
                </FacetGroup>
            }
        })>
            <TileSection title="Poses">{poses}</TileSection>
            <TileBar title="Animations">
                <ActionButton
                    size=ActionSize::Compact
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
            </TileBar>
            <TileSection title="Emotes" level=TileLevel::Subtitle>
                {animations(false)}
            </TileSection>
            <TileSection title="Dances" level=TileLevel::Subtitle>
                {animations(true)}
            </TileSection>
        </TilePanel>
    }
}

/// The joint to turn, its three angles, and the side it applies to.
#[component]
fn JointControls(editor: Editor) -> impl IntoView {
    let joint = editor.joint;
    let symmetric = editor.symmetric;
    let slider = move |axis: usize| {
        view! {
            <AxisSlider
                name=AXES[axis]
                value=Signal::derive(move || editor.pose.with(|pose| pose.get(joint.get())[axis]))
                min=-180
                max=180
                unit="°"
                on_input=Callback::new(move |degrees: f32| {
                    editor.freeze(frozen_pose);
                    editor
                        .pose
                        .update(|pose| {
                            pose.set(joint.get_untracked(), axis, degrees, symmetric.get_untracked())
                        });
                })
            />
        }
    };
    let joints = JointId::all()
        .into_iter()
        .map(|choice| SelectOption {
            value: choice.key(),
            label: choice.label(),
        })
        .collect();
    view! {
        <FacetField label="Joint" hint="Or drag one on the model.">
            <SelectField
                label="Joint"
                options=joints
                selected=Signal::derive(move || joint.get().key())
                on_select=Callback::new(move |key: String| {
                    if let Some(chosen) = JointId::from_key(&key) {
                        joint.set(chosen);
                    }
                })
            />
        </FacetField>
        <AxisList>{(0..AXES.len()).map(slider).collect_view()}</AxisList>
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
