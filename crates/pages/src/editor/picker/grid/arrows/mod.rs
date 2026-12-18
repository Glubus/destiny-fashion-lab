//! The arrow keys stepping through the picker's list.

#[cfg(feature = "hydrate")]
pub(in crate::editor::picker) mod keys;

use leptos::prelude::RwSignal;

/// A step onto a page the grid has not read yet: the page and where its
/// entry sits.
pub(in crate::editor::picker) type Stepping = RwSignal<Option<(u64, usize)>>;

/// The entry an arrow key steps to among `len` entries: with nothing chosen,
/// the first going forward and the last going back; at either end it stays.
#[cfg_attr(not(feature = "hydrate"), allow(dead_code))]
fn step(len: usize, at: Option<usize>, forward: bool) -> Option<usize> {
    if len == 0 {
        return None;
    }
    let Some(at) = at else {
        return Some(if forward { 0 } else { len - 1 });
    };
    let at = at.min(len - 1);
    Some(if forward {
        (at + 1).min(len - 1)
    } else {
        at.saturating_sub(1)
    })
}

#[cfg(test)]
mod tests {
    use super::step;

    #[test]
    fn an_empty_list_has_no_entry_to_step_to() {
        assert_eq!(step(0, None, true), None);
        assert_eq!(step(0, Some(0), false), None);
    }

    #[test]
    fn with_nothing_chosen_the_ends_are_taken() {
        assert_eq!(step(3, None, true), Some(0));
        assert_eq!(step(3, None, false), Some(2));
    }

    #[test]
    fn a_step_moves_one_entry_each_way() {
        assert_eq!(step(3, Some(1), true), Some(2));
        assert_eq!(step(3, Some(1), false), Some(0));
        assert_eq!(step(1, Some(0), true), Some(0));
    }

    #[test]
    fn the_ends_hold_the_choice() {
        assert_eq!(step(3, Some(2), true), Some(2));
        assert_eq!(step(3, Some(0), false), Some(0));
        // A place left over from a longer list stays inside it.
        assert_eq!(step(3, Some(9), true), Some(2));
    }
}
