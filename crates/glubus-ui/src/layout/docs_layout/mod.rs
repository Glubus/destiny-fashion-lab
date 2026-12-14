//! `DocsLayout`: a page of the guide. The list of the guide's pages (with a search over their titles and sections) on the left, the text in the middle, the page's own table of
//! contents on the right. Under 980 px the two lists fold behind their title. Its rules (`.docs-layout`, `.docs-menu`, `.docs-toc`) are not in this library's sheets.

use leptos::prelude::*;

/// One page of the guide in the menu.
#[derive(Clone, Debug, PartialEq)]
pub struct DocsPage {
    pub href: String,
    pub title: String,
    pub current: bool,
}

/// One heading of the page being read.
#[derive(Clone, Debug, PartialEq)]
pub struct DocsHeading {
    pub id: String,
    pub text: String,
    /// A heading of the second level under a section (indented).
    pub sub: bool,
}

/// One thing the search finds: a page, or a section of one.
#[derive(Clone, Debug, PartialEq)]
pub struct DocsHit {
    pub title: String,
    pub page: String,
    pub url: String,
    pub heading: bool,
}

/// The labels of the layout, in the page's language.
#[derive(Clone, Debug, PartialEq)]
pub struct DocsWords {
    pub menu: String,
    pub search: String,
    pub search_hint: String,
    pub search_none: String,
    pub on_this_page: String,
}

/// Lower case, so that "Download" finds "download".
fn fold(text: &str) -> String {
    text.to_lowercase()
}

fn found(hits: &[DocsHit], query: &str) -> Vec<DocsHit> {
    let words: Vec<String> = fold(query).split_whitespace().map(str::to_owned).collect();
    if words.is_empty() {
        return Vec::new();
    }
    let mut found: Vec<DocsHit> = hits
        .iter()
        .filter(|hit| {
            let haystack = fold(&format!("{} {}", hit.title, hit.page));
            words.iter().all(|word| haystack.contains(word))
        })
        .cloned()
        .collect();
    found.sort_by_key(|hit| hit.heading);
    found.truncate(8);
    found
}

/// The lists start open (a wide screen shows them as columns); a phone folds them, as soon as the page is alive.
#[cfg(feature = "hydrate")]
fn fold_on_phones() {
    use wasm_bindgen::JsCast;
    let window = crate::dom::window();
    let narrow = window.match_media("(max-width: 979px)").ok().flatten().is_some_and(|query| query.matches());
    let Some(document) = window.document() else { return };
    if !narrow {
        return;
    }
    if let Ok(lists) = document.query_selector_all(".docs-menu, .docs-toc") {
        for at in 0..lists.length() {
            if let Some(list) = lists.item(at).and_then(|node| node.dyn_into::<web_sys::Element>().ok()) {
                let _ = list.remove_attribute("open");
            }
        }
    }
}

#[component]
pub fn DocsLayout(words: DocsWords, pages: Vec<DocsPage>, hits: Vec<DocsHit>, #[prop(optional)] toc: Vec<DocsHeading>, children: Children) -> impl IntoView {
    #[cfg(feature = "hydrate")]
    Effect::new(move |_| fold_on_phones());
    let query = RwSignal::new(String::new());
    let results = move || found(&hits, &query.get());
    let heading = words.on_this_page.clone();
    let none = words.search_none.clone();
    let list = move || {
        if query.get().trim().is_empty() {
            return None;
        }
        let hits = results();
        let items = if hits.is_empty() {
            view! { <li class="meta">{none.clone()}</li> }.into_any()
        } else {
            hits.into_iter().map(|hit| view! { <li><a href=hit.url>{hit.title}</a>{hit.heading.then(|| view! { <span class="meta">{hit.page}</span> })}</li> }).collect_view().into_any()
        };
        Some(view! { <ul class="search-results" aria-live="polite">{items}</ul> })
    };
    view! {
        <div class="docs-layout">
            <aside class="docs-side">
                <details class="docs-menu" open>
                    <summary>{words.menu.clone()}</summary>
                    <div class="docs-search" role="search">
                        <label for="docs-search-input">{words.search.clone()}</label>
                        <input
                            id="docs-search-input"
                            type="search"
                            autocomplete="off"
                            spellcheck="false"
                            placeholder=words.search_hint.clone()
                            prop:value=move || query.get()
                            on:input=move |event| query.set(event_target_value(&event))
                            on:keydown=move |event| if event.key() == "Escape" { query.set(String::new()) }
                        />
                        {list}
                    </div>
                    <nav aria-label=words.menu.clone()>
                        <ul>
                            {pages
                                .into_iter()
                                .map(|page| view! { <li><a href=page.href aria-current=page.current.then_some("page")>{page.title}</a></li> })
                                .collect_view()}
                        </ul>
                    </nav>
                </details>
            </aside>
            {(!toc.is_empty()).then(|| view! {
                <details class="docs-toc" open>
                    <summary>{heading.clone()}</summary>
                    <nav aria-label=heading.clone()>
                        <ul>
                            {toc.into_iter().map(|entry| view! { <li class:sub=entry.sub><a href=format!("#{}", entry.id)>{entry.text}</a></li> }).collect_view()}
                        </ul>
                    </nav>
                </details>
            })}
            <div class="docs-main">{children()}</div>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::{DocsHit, found};

    fn hit(title: &str, page: &str, heading: bool) -> DocsHit {
        DocsHit { title: title.to_owned(), page: page.to_owned(), url: format!("/{title}"), heading }
    }

    fn titles(hits: &[DocsHit]) -> Vec<&str> {
        hits.iter().map(|hit| hit.title.as_str()).collect()
    }

    #[test]
    fn the_search_ignores_case() {
        let hits = [hit("Download", "Guide", false)];
        assert_eq!(titles(&found(&hits, "dOWNLOAD")), ["Download"]);
    }

    #[test]
    fn every_word_must_match_the_title_or_the_page() {
        let hits = [hit("Install", "Linux guide", true), hit("Install", "Windows guide", true), hit("Linux", "Guide", false)];
        assert_eq!(titles(&found(&hits, "install linux")), ["Install"]);
        assert_eq!(found(&hits, "install linux")[0].page, "Linux guide");
        assert!(found(&hits, "install macos").is_empty());
    }

    #[test]
    fn a_blank_query_finds_nothing() {
        let hits = [hit("Install", "Guide", false)];
        assert!(found(&hits, "").is_empty());
        assert!(found(&hits, "  \t ").is_empty());
    }

    #[test]
    fn pages_come_before_sections_in_their_given_order() {
        let hits = [hit("Setup A", "Guide", true), hit("Setup B", "Guide", false), hit("Setup C", "Guide", true), hit("Setup D", "Guide", false)];
        assert_eq!(titles(&found(&hits, "setup")), ["Setup B", "Setup D", "Setup A", "Setup C"]);
    }

    #[test]
    fn at_most_eight_hits_are_shown() {
        let hits: Vec<DocsHit> = (0..12).map(|at| hit(&format!("Setup {at}"), "Guide", false)).collect();
        assert_eq!(found(&hits, "setup").len(), 8);
    }
}
