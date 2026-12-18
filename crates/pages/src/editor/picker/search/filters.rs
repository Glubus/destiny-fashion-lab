//! The filter menu in the picker's search box.

use super::colors::toggle_color;
use dfl_types::catalog::ShaderColor;
use glubus_ui::{FilterMenu, FilterRow, Icon, Swatch, Swatches, Toggle};
use leptos::prelude::*;

/// What the menu filters on, and when it is offered: "Owned only" while the
/// account can say what it owns, the shader tab's effect and color filters
/// on shaders. `active` counts what is set, `on_clear` drops it all.
#[component]
pub(in crate::editor::picker) fn PickerFilters(
    can_own: Signal<bool>,
    on_shaders: Memo<bool>,
    only_owned: RwSignal<bool>,
    with_effect: RwSignal<bool>,
    colors: RwSignal<Vec<ShaderColor>>,
    active: Signal<usize>,
    on_clear: Callback<()>,
) -> impl IntoView {
    move || {
        (can_own.get() || on_shaders.get()).then(|| {
            view! {
                <FilterMenu active on_clear>
                    <FilterRow>
                        {can_own
                            .get()
                            .then(|| {
                                view! {
                                    <Toggle
                                        label="Owned only"
                                        on=only_owned
                                        on_toggle=Callback::new(move |()| only_owned.update(|on| *on = !*on))
                                    />
                                }
                            })}
                        {on_shaders
                            .get()
                            .then(|| {
                                view! {
                                    <Toggle
                                        label="With effect"
                                        icon=Icon::Sparkles
                                        on=with_effect
                                        on_toggle=Callback::new(move |()| with_effect.update(|on| *on = !*on))
                                    />
                                }
                            })}
                    </FilterRow>
                    {on_shaders
                        .get()
                        .then(|| {
                            view! {
                                <Swatches
                                    label="Colors"
                                    hint="up to 2"
                                    options=ShaderColor::ALL
                                        .map(|family| Swatch {
                                            label: family.label().to_owned(),
                                            color: family.swatch().to_owned(),
                                        })
                                        .to_vec()
                                    selected=Signal::derive(move || {
                                        colors.with(|colors| {
                                            colors
                                                .iter()
                                                .filter_map(|picked| ShaderColor::ALL.iter().position(|c| c == picked))
                                                .collect::<Vec<_>>()
                                        })
                                    })
                                    on_toggle=Callback::new(move |index: usize| {
                                        if let Some(color) = ShaderColor::ALL.get(index).copied() {
                                            colors.update(|colors| toggle_color(colors, color));
                                        }
                                    })
                                />
                            }
                        })}
                </FilterMenu>
            }
        })
    }
}
