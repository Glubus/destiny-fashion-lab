//! The fingers (or the mouse) down on the stage, and what they ask of the
//! camera: one turns it, two pinch it closer or farther.

/// What a moved pointer asks of the camera.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Gesture {
    /// Turn by this many pixels across and down.
    Orbit([f32; 2]),
    /// Zoom by this factor (below 1 closer, above 1 farther).
    Pinch(f32),
}

/// The pointers down on the canvas, by pointer id, each at the place it
/// was last seen. Moves are tracked whatever the count, so a pointer that
/// stays down after another leaves carries on from where it is: the camera
/// does not jump.
#[derive(Debug, Default)]
pub struct Pointers(Vec<(i32, [f64; 2])>);

impl Pointers {
    /// A pointer went down at `at`.
    pub fn press(&mut self, id: i32, at: [f64; 2]) {
        self.release(id);
        self.0.push((id, at));
    }

    /// A pointer left the screen or was cancelled.
    pub fn release(&mut self, id: i32) {
        self.0.retain(|(held, _)| *held != id);
    }

    /// Pointer `id` moved to `at`. One pointer turns the camera, exactly
    /// two pinch it; three or more, or a pointer that is not down, do
    /// nothing.
    pub fn moved(&mut self, id: i32, at: [f64; 2]) -> Option<Gesture> {
        let from = std::mem::replace(&mut self.0.iter_mut().find(|(held, _)| *held == id)?.1, at);
        match self.0.as_slice() {
            [_] => Some(orbit(from, at)),
            [(first, a), (_, b)] => {
                let other = if *first == id { *b } else { *a };
                pinch(from, at, other)
            }
            _ => None,
        }
    }
}

#[expect(clippy::cast_possible_truncation, reason = "pixel deltas are small")]
fn orbit(from: [f64; 2], to: [f64; 2]) -> Gesture {
    Gesture::Orbit([(to[0] - from[0]) as f32, (to[1] - from[1]) as f32])
}

/// A finger went from `from` to `to` while the other stayed at `other`:
/// the fingers' distance before over after, so spreading them closes in.
#[expect(clippy::cast_possible_truncation, reason = "a ratio near 1")]
fn pinch(from: [f64; 2], to: [f64; 2], other: [f64; 2]) -> Option<Gesture> {
    let before = distance(from, other);
    let after = distance(to, other);
    (before > 0.0 && after > 0.0).then(|| Gesture::Pinch((before / after) as f32))
}

fn distance(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

#[cfg(test)]
mod tests {
    use super::{Gesture, Pointers};

    #[test]
    fn one_pointer_turns_by_what_it_moved() {
        let mut pointers = Pointers::default();
        pointers.press(1, [10.0, 10.0]);
        assert_eq!(
            pointers.moved(1, [14.0, 7.0]),
            Some(Gesture::Orbit([4.0, -3.0]))
        );
    }

    #[test]
    fn spreading_two_pointers_zooms_in() {
        let mut pointers = Pointers::default();
        pointers.press(1, [0.0, 0.0]);
        pointers.press(2, [100.0, 0.0]);
        assert_eq!(pointers.moved(2, [200.0, 0.0]), Some(Gesture::Pinch(0.5)));
        assert_eq!(
            pointers.moved(1, [-100.0, 0.0]),
            Some(Gesture::Pinch(2.0 / 3.0))
        );
    }

    #[test]
    fn two_pointers_never_turn_the_camera() {
        let mut pointers = Pointers::default();
        pointers.press(1, [0.0, 0.0]);
        pointers.press(2, [50.0, 0.0]);
        assert!(matches!(
            pointers.moved(1, [0.0, 30.0]),
            Some(Gesture::Pinch(_))
        ));
        assert!(matches!(
            pointers.moved(2, [50.0, 30.0]),
            Some(Gesture::Pinch(_))
        ));
    }

    #[test]
    fn the_pointer_left_after_a_pinch_turns_from_where_it_stands() {
        let mut pointers = Pointers::default();
        pointers.press(1, [0.0, 0.0]);
        pointers.press(2, [100.0, 0.0]);
        pointers.moved(2, [150.0, 40.0]);
        pointers.release(1);
        assert_eq!(
            pointers.moved(2, [152.0, 41.0]),
            Some(Gesture::Orbit([2.0, 1.0]))
        );
    }

    #[test]
    fn a_third_pointer_pauses_the_gestures() {
        let mut pointers = Pointers::default();
        pointers.press(1, [0.0, 0.0]);
        pointers.press(2, [50.0, 0.0]);
        pointers.press(3, [90.0, 0.0]);
        assert_eq!(pointers.moved(1, [5.0, 0.0]), None);
    }

    #[test]
    fn a_pointer_that_is_not_down_is_ignored() {
        let mut pointers = Pointers::default();
        pointers.press(1, [0.0, 0.0]);
        assert_eq!(pointers.moved(9, [5.0, 5.0]), None);
    }
}
