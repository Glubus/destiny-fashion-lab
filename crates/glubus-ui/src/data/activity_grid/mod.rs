//! `ActivityGrid`: a year of days as small squares, a column per week, each as dark as the day was busy.

use leptos::prelude::*;

/// One day: how it reads ("Mar 4") and how many plays it had.
#[derive(Clone)]
pub struct Day {
    pub label: String,
    pub plays: u32,
}

#[component]
pub fn ActivityGrid(weeks: Vec<Vec<Day>>, #[prop(into)] caption: String) -> impl IntoView {
    let max = weeks.iter().flatten().map(|day| day.plays).max().unwrap_or(0).max(1);
    let count = weeks.len();
    view! {
        <div class="gu-activity">
            <div class="gu-activity-grid" style=format!("--weeks:{count}")>
                {weeks.into_iter().map(|week| view! {
                    <div class="gu-activity-week">
                        {week.into_iter().map(|day| {
                            let shade = if day.plays > 0 { 0.25 + 0.75 * f64::from(day.plays) / f64::from(max) } else { 0.0 };
                            let said = match day.plays {
                                0 => "No play".to_owned(),
                                1 => "1 play".to_owned(),
                                plays => format!("{plays} plays"),
                            };
                            let text = format!("{}. {said}", day.label);
                            view! { <span class="gu-activity-day" role="img" aria-label=text.clone() title=text style=format!("--a:{shade:.2}")></span> }
                        }).collect_view()}
                    </div>
                }).collect_view()}
            </div>
            <p>{caption}</p>
        </div>
    }
}

/// This component's styles.
pub(crate) const SHEET: crate::css::Sheet = crate::css::Sheet { name: "activity_grid", css: include_str!("activity_grid.css"), min: include_str!(concat!(env!("OUT_DIR"), "/activity_grid.min.css")) };
