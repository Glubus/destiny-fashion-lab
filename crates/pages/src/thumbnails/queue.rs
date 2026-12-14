/// Renders waiting their turn: by the order they were asked in (the page
/// order of the cards), whatever order they arrive in, and one render for
/// every item that wants the same key.
#[cfg(any(feature = "hydrate", test))]
pub(super) struct Queue<T> {
    entries: Vec<Entry<T>>,
}

#[cfg(any(feature = "hydrate", test))]
struct Entry<T> {
    order: u64,
    pub(super) key: String,
    item: T,
}

#[cfg(any(feature = "hydrate", test))]
impl<T> Queue<T> {
    pub(super) const fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    pub(super) fn push(&mut self, order: u64, key: String, item: T) {
        let at = self.entries.partition_point(|entry| entry.order <= order);
        self.entries.insert(at, Entry { order, key, item });
    }

    /// Drops the items `gone` names.
    pub(super) fn remove(&mut self, gone: impl Fn(&T) -> bool) {
        self.entries.retain(|entry| !gone(&entry.item));
    }

    #[cfg(feature = "hydrate")]
    pub(super) fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The key that is first in line, with every item waiting for it.
    pub(super) fn pop(&mut self) -> Option<(String, Vec<T>)> {
        let key = self.entries.first()?.key.clone();
        let (taken, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut self.entries)
            .into_iter()
            .partition(|entry| entry.key == key);
        self.entries = kept;
        Some((key, taken.into_iter().map(|entry| entry.item).collect()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_come_out_in_page_order_whatever_the_arrival_order() {
        let mut queue = Queue::new();
        queue.push(3, "c".to_owned(), "card 3");
        queue.push(1, "a".to_owned(), "card 1");
        queue.push(2, "b".to_owned(), "card 2");
        let mut order = Vec::new();
        while let Some((key, _)) = queue.pop() {
            order.push(key);
        }
        assert_eq!(order, ["a", "b", "c"]);
    }

    #[test]
    fn cards_with_the_same_outfit_share_a_render() {
        let mut queue = Queue::new();
        queue.push(1, "a".to_owned(), "card 1");
        queue.push(2, "b".to_owned(), "card 2");
        queue.push(3, "a".to_owned(), "card 3");
        assert_eq!(
            queue.pop(),
            Some(("a".to_owned(), vec!["card 1", "card 3"]))
        );
        assert_eq!(queue.pop(), Some(("b".to_owned(), vec!["card 2"])));
        assert_eq!(queue.pop(), None);
    }

    #[test]
    fn a_card_that_left_is_not_rendered_for() {
        let mut queue = Queue::new();
        queue.push(1, "a".to_owned(), 1);
        queue.push(2, "b".to_owned(), 2);
        queue.push(3, "a".to_owned(), 3);
        queue.remove(|id| *id == 1);
        assert_eq!(queue.pop(), Some(("b".to_owned(), vec![2])));
        queue.remove(|id| *id == 3);
        assert_eq!(queue.pop(), None);
    }
}
