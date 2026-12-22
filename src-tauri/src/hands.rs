//! What the user touched last, the keyboard or the mouse. It decides what a shortcut means that does
//! both jobs.

use windows::Win32::Foundation::POINT;

/// A mouse that moves less than this was only bumped.
const NUDGE: i32 = 6;

pub fn bumped(from: POINT, to: POINT) -> bool {
    let near = |a: i32, b: i32| (a - b).abs() < NUDGE;
    near(from.x, to.x) && near(from.y, to.y)
}

#[derive(Default)]
pub struct Hands {
    typed: bool,
    /// Where the pointer was when they typed.
    at: POINT,
    /// They pressed a key or clicked.
    touched: bool,
    /// They clicked or turned the wheel.
    clicked: bool,
    /// The time of the last input that is known, and where the pointer was then.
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

    /// They pressed a key that isn't one of ours.
    pub fn key(&mut self, writes: bool, pointer: POINT) {
        self.touched = true;
        if writes {
            self.write(pointer);
        }
    }

    /// They clicked or turned the wheel, and that was the last input.
    pub fn clicked(&mut self, input: u32, pointer: POINT) {
        self.touched = true;
        self.clicked = true;
        self.typed = false;
        self.skip(input, pointer);
    }

    /// Nothing until now is a key to guess.
    pub fn skip(&mut self, input: u32, pointer: POINT) {
        self.last = (input, pointer);
    }

    /// Forgets what they pressed until now, but not what they did last.
    pub fn settle(&mut self, input: u32, pointer: POINT) {
        self.touched = false;
        self.clicked = false;
        self.skip(input, pointer);
    }

    /// Whether they clicked or turned the wheel since `settle`.
    pub fn went_on(&self) -> bool {
        self.clicked
    }

    /// Whether they pressed a key or clicked since the last call.
    pub fn touched(&mut self) -> bool {
        std::mem::take(&mut self.touched)
    }

    /// To call every now and then.
    pub fn look(&mut self, pointer: POINT) {
        if !bumped(self.at, pointer) {
            self.typed = false;
        }
    }

    /// The same if Windows tells only about clicks. Any other input that leaves the pointer where it
    /// was is a key then: one of `ours`, or one that they typed.
    pub fn guess(&mut self, input: u32, pointer: POINT, ours: bool) {
        let (before, was) = self.last;
        if input.wrapping_sub(before).cast_signed() > 0 {
            self.skip(input, pointer);
            if pointer == was && !ours {
                self.key(true, pointer);
            }
        }
        self.look(pointer);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: i32) -> POINT {
        POINT { x, y: 50 }
    }

    #[test]
    fn it_is_the_mouse_once_that_moves() {
        let mut hands = Hands::default();
        hands.key(true, p(100));
        hands.look(p(105));
        assert!(hands.typed(), "only bumped");
        hands.look(p(106));
        assert!(!hands.typed());
        hands.look(p(100));
        assert!(!hands.typed(), "back at the same spot, but it did move");
        hands.write(p(100));
        assert!(hands.typed());
        hands.clicked(1000, p(100));
        assert!(!hands.typed());
    }

    #[test]
    fn a_key_that_does_not_write_only_touches() {
        let mut hands = Hands::default();
        hands.key(false, p(100));
        assert!(!hands.typed());
        assert!(hands.touched() && !hands.touched());
        hands.clicked(1000, p(100));
        hands.settle(1100, p(100));
        assert!(!hands.touched() && !hands.went_on(), "that was before");
        hands.key(true, p(100));
        assert!(!hands.went_on(), "they may type while they read");
        hands.clicked(1200, p(100));
        assert!(hands.went_on() && hands.went_on(), "until it settles");
    }

    #[test]
    fn it_can_tell_without_watching_the_keys() {
        let mut hands = Hands::default();
        hands.settle(1000, p(100));
        hands.guess(1000, p(100), false);
        hands.guess(1100, p(100), true);
        hands.guess(1100, p(100), false);
        assert!(!hands.typed() && !hands.touched(), "nothing, or our own");
        hands.guess(1500, p(100), false);
        assert!(hands.typed() && hands.touched());
        hands.guess(1600, p(200), false);
        assert!(!hands.typed() && !hands.touched());
        hands.guess(1700, p(200), false);
        assert!(hands.typed());
        // The click is heard of before this input, which came earlier.
        hands.clicked(1900, p(200));
        hands.guess(1800, p(200), false);
        hands.guess(1900, p(200), false);
        assert!(!hands.typed());
    }
}
