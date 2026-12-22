//! What the user touched last, the keyboard or the mouse. It decides what a shortcut means that does
//! both jobs.

use windows::Win32::Foundation::POINT;

/// A mouse that moves less than this was only bumped.
const NUDGE: i32 = 6;

#[derive(Default)]
pub struct Hands {
    typed: bool,
    /// Where the pointer was when they typed.
    at: POINT,
    /// The time of the last input of any kind, and where the pointer was then.
    last: (u32, POINT),
}

impl Hands {
    /// They typed last, so a shortcut is about their own text.
    pub fn typed(&self) -> bool {
        self.typed
    }

    pub fn write(&mut self, pointer: POINT) {
        self.typed = true;
        self.at = pointer;
    }

    /// They asked about a message.
    pub fn read(&mut self) {
        self.typed = false;
    }

    /// The last input wasn't the mouse, or it doesn't count.
    pub fn settle(&mut self, input: u32, pointer: POINT) {
        self.last = (input, pointer);
    }

    /// To call every now and then. `all_keys` is whether every key comes to `write` or `settle`, so
    /// that any other input is the mouse.
    pub fn look(&mut self, input: u32, pointer: POINT, all_keys: bool) {
        let (before, was) = std::mem::replace(&mut self.last, (input, pointer));
        let far = |a: i32, b: i32| (a - b).abs() >= NUDGE;
        if self.typed && (far(pointer.x, self.at.x) || far(pointer.y, self.at.y)) {
            self.typed = false;
        } else if input != before && pointer == was {
            if all_keys {
                self.typed = false; // a click or a turn of the wheel
            } else {
                self.write(pointer); // more likely a key
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: i32) -> POINT {
        POINT { x, y: 50 }
    }

    fn typed_at(x: i32) -> Hands {
        let mut hands = Hands::default();
        hands.settle(1000, p(x));
        hands.write(p(x));
        hands
    }

    #[test]
    fn it_is_the_mouse_once_that_moves() {
        let mut hands = typed_at(100);
        assert!(hands.typed());
        hands.look(1100, p(103), true);
        assert!(hands.typed(), "only bumped");
        hands.look(1200, p(105), true);
        assert!(hands.typed());
        hands.look(1300, p(106), true);
        assert!(!hands.typed());
        hands.look(1400, p(100), true);
        assert!(!hands.typed(), "back at the same spot, but it did move");
        hands.write(p(100));
        assert!(hands.typed());
    }

    #[test]
    fn it_is_the_mouse_after_a_turn_of_the_wheel() {
        let mut hands = typed_at(100);
        hands.look(1000, p(100), true);
        assert!(hands.typed(), "nothing happened");
        hands.look(1500, p(100), true);
        assert!(!hands.typed());
    }

    #[test]
    fn a_key_that_does_not_write_changes_nothing() {
        let mut hands = typed_at(100);
        hands.settle(1500, p(100));
        hands.look(1500, p(100), true);
        assert!(hands.typed());
    }

    #[test]
    fn it_can_tell_without_watching_the_keys() {
        let mut hands = Hands::default();
        hands.settle(1000, p(100));
        hands.look(1500, p(100), false);
        assert!(hands.typed());
        hands.look(1600, p(200), false);
        assert!(!hands.typed());
        hands.look(1700, p(200), false);
        assert!(hands.typed());
    }
}
