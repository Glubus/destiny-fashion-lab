//! `StatusList`: each part of a bulk action, one line each, as it goes (waiting, being done) and how it ended (applied, left as it was, skipped and why).

use leptos::prelude::*;

/// Where one line stands.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum StatusState {
    /// Its turn has not come.
    Waiting,
    /// Being done now.
    Working,
    /// It was done.
    #[default]
    Done,
    /// Nothing to do: it was already so.
    Unchanged,
    /// Left alone; the detail says why.
    Skipped,
}

impl StatusState {
    const fn word(self) -> &'static str {
        match self {
            Self::Waiting => "Waiting",
            Self::Working => "Applying…",
            Self::Done => "Applied",
            Self::Unchanged => "Already in place",
            Self::Skipped => "Skipped",
        }
    }
}

/// One line: `label` is what it is about, `value` what is put there, `detail` the reason, when there is one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusItem {
    pub label: String,
    pub value: Option<String>,
    pub state: StatusState,
    pub detail: Option<String>,
}

#[component]
pub fn StatusList(#[prop(into)] items: Vec<StatusItem>) -> impl IntoView {
    view! {
        <ul class="gu-status">
            {items
                .into_iter()
                .map(|item| {
                    let class = match item.state {
                        StatusState::Waiting => "gu-status-row gu-status-waiting",
                        StatusState::Working => "gu-status-row gu-status-working",
                        StatusState::Done => "gu-status-row gu-status-done",
                        StatusState::Unchanged => "gu-status-row gu-status-same",
                        StatusState::Skipped => "gu-status-row gu-status-skipped",
                    };
                    view! {
                        <li class=class aria-busy=(item.state == StatusState::Working).then_some("true")>
                            <span class="gu-status-label">
                                {item.label}
                                {item.value.map(|value| view! { <span class="gu-status-value">{value}</span> })}
                            </span>
                            <span class="gu-status-state">{item.state.word()}</span>
                            {item.detail.map(|detail| view! { <span class="gu-status-detail">{detail}</span> })}
                        </li>
                    }
                })
                .collect_view()}
        </ul>
    }
}

/// This component's styles.
pub(crate) const SHEET: crate::css::Sheet = crate::css::Sheet { name: "status_list", css: include_str!("status_list.css"), min: include_str!(concat!(env!("OUT_DIR"), "/status_list.min.css")) };
