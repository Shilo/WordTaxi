//! Where the bubble goes, and how it changes its size without surprising anyone. Someone may be
//! reading it, or scrolling in it, while the translation arrives.

use windows::Win32::Foundation::{POINT, RECT};

/// Of the screen's height. More would hide too much of what is behind it.
const HIGHEST: f64 = 0.85;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// The translation is there. Until now they could only wait, or read the original if they opened
    /// that.
    Answer { reading: bool },
    /// They opened something, or more came after the translation.
    More,
    /// They opened or closed something above the button for it.
    Over,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Size {
    pub width: i32,
    pub height: i32,
    /// The height in which it is still good to use, with the longest text scrolling.
    pub least: i32,
    /// How far it reaches beyond a pointer that has to stay in it.
    pub edge: i32,
}

pub fn inside(r: RECT, p: POINT, margin: i32) -> bool {
    p.x >= r.left - margin
        && p.x < r.right + margin
        && p.y >= r.top - margin
        && p.y < r.bottom + margin
}

/// Whether it goes above what it is about: on the asked side if it fits there, else on the other. If
/// it fits on neither, where there is more room.
pub fn is_above(asked: bool, anchor: RECT, height: i32, screen: RECT) -> bool {
    let over = anchor.top - screen.top;
    let under = screen.bottom - anchor.bottom;
    let (wanted, other) = if asked { (over, under) } else { (under, over) };
    let height = height.min(highest(screen));
    let stays = wanted >= height || (other < height && wanted >= other);
    asked == stays
}

/// How much higher it can get without anything in it moving.
pub fn room(now: RECT, screen: RECT) -> i32 {
    (screen.bottom - now.bottom).min(highest(screen) - (now.bottom - now.top))
}

fn highest(screen: RECT) -> i32 {
    (f64::from(screen.bottom - screen.top) * HIGHEST) as i32
}

/// Where a new one goes. If there is too little room beside what it is about, it covers a part of
/// that: a few lines to scroll in would be worse, and the bubble has the original too.
pub fn beside(anchor: RECT, above: bool, size: Size, screen: RECT) -> RECT {
    let height = size.height.min(highest(screen));
    let top = if above {
        anchor.top - height
    } else {
        anchor.bottom
    };
    on_screen(anchor.left, top, size.width, height, screen)
}

/// Where it goes from `old` when its content changes. It never changes sides.
pub fn change(
    old: RECT,
    step: Step,
    above: bool,
    size: Size,
    screen: RECT,
    pointer: POINT,
) -> RECT {
    let height = size.height.min(highest(screen));
    let held = inside(old, pointer, 0);
    if step == (Step::Answer { reading: false }) && !held {
        // The edge beside the message stays, so the message stays visible.
        let top = if above { old.bottom - height } else { old.top };
        return on_screen(old.left, top, size.width, height, screen);
    }
    if step == Step::Over {
        // The bottom stays, with the button. The text scrolls before anything goes up.
        let height = height.min((old.bottom - old.top).max(size.least.min(height)));
        return on_screen(old.left, old.bottom - height, size.width, height, screen);
    }
    // The top stays, with everything that they can be reading or pointing at. If there is no room
    // for more under it, the text scrolls before anything moves.
    let (mut width, mut height, mut least) = (size.width, height, size.least);
    if let Step::Answer { reading } = step {
        if held {
            width = width.max(pointer.x + size.edge - old.left);
            height = height.max(pointer.y + size.edge - old.top);
        }
        if !reading {
            least = height;
        }
    }
    let room = screen.bottom - old.top;
    height = height.min(room.max(least.min(height)));
    on_screen(old.left, old.top, width, height, screen)
}

fn on_screen(left: i32, top: i32, width: i32, height: i32, screen: RECT) -> RECT {
    let width = width.min(screen.right - screen.left);
    let clamp = |v: i32, low: i32, high: i32| v.min(high).max(low);
    let left = clamp(left, screen.left, screen.right - width);
    let top = clamp(top, screen.top, screen.bottom - height);
    RECT {
        left,
        top,
        right: left + width,
        bottom: top + height,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: RECT = r(0, 0, 1000, 800);
    /// A bubble above a message at 600.
    const ABOVE: RECT = r(50, 300, 350, 600);
    const AWAY: (i32, i32) = (900, 10);

    const fn r(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT {
            left,
            top,
            right,
            bottom,
        }
    }

    fn size(width: i32, height: i32) -> Size {
        Size {
            width,
            height,
            least: 320,
            edge: 12,
        }
    }

    fn new(asked: bool, anchor: RECT, height: i32) -> RECT {
        let above = is_above(asked, anchor, height, SCREEN);
        beside(anchor, above, size(300, height), SCREEN)
    }

    fn message(top: i32, bottom: i32) -> RECT {
        r(50, top, 250, bottom)
    }

    #[test]
    fn a_new_one_goes_beside_what_it_is_about() {
        assert_eq!(new(false, message(100, 140), 80), r(50, 140, 350, 220));
        assert_eq!(new(true, message(700, 740), 80), r(50, 620, 350, 700));
        // On the other side if there is no room, and on the screen in any case.
        assert_eq!(new(false, message(600, 640), 300), r(50, 300, 350, 600));
        assert_eq!(new(true, message(10, 50), 80), r(50, 50, 350, 130));
        let wide = beside(r(900, 100, 950, 140), false, size(300, 80), SCREEN);
        assert_eq!(wide, r(700, 140, 1000, 220));
    }

    #[test]
    fn without_room_it_covers_a_part_of_it() {
        assert_eq!(new(false, message(300, 500), 400), r(50, 400, 350, 800));
        assert_eq!(new(true, message(300, 500), 400), r(50, 0, 350, 400));
        assert_eq!(new(false, message(500, 600), 550), r(50, 0, 350, 550));
        // Never higher than most of the screen.
        assert_eq!(new(false, message(100, 140), 900), r(50, 120, 350, 800));
    }

    #[test]
    fn the_answer_keeps_the_side() {
        let to = |reading, old, above, size, (x, y)| {
            let step = Step::Answer { reading };
            change(old, step, above, size, SCREEN, POINT { x, y })
        };
        let answer = |old, above, size, pointer| to(false, old, above, size, pointer);
        // They opened the original and moved the pointer out of the way to read it.
        let reading = to(true, ABOVE, true, size(300, 400), AWAY);
        assert_eq!(reading, r(50, 300, 350, 700));
        let to = |height, pointer| answer(ABOVE, true, size(300, height), pointer);
        assert_eq!(to(400, AWAY), r(50, 200, 350, 600));
        assert_eq!(to(200, AWAY), r(50, 400, 350, 600));
        // With the pointer in it, what is under the pointer stays there.
        assert_eq!(to(400, (100, 350)), r(50, 300, 350, 700));
        assert_eq!(to(120, (100, 500)), r(50, 300, 350, 512));
        assert_eq!(to(120, (340, 310)), r(50, 300, 352, 420));
        let low = r(50, 600, 350, 700);
        let up = answer(low, false, size(300, 300), AWAY);
        assert_eq!(up, r(50, 500, 350, 800));
        let last = r(50, 700, 350, 790);
        let up = answer(last, false, size(300, 300), (60, 750));
        assert_eq!(up, r(50, 500, 350, 800));
        let right = r(600, 140, 900, 300);
        let left = answer(right, false, size(500, 160), AWAY);
        assert_eq!(left, r(500, 140, 1000, 300));
    }

    #[test]
    fn more_goes_under_what_they_are_reading() {
        for pointer in [POINT { x: 100, y: 320 }, POINT { x: 900, y: 10 }] {
            let more = |old, above, height| {
                change(old, Step::More, above, size(300, height), SCREEN, pointer)
            };
            assert_eq!(more(ABOVE, true, 420), r(50, 300, 350, 720));
            assert_eq!(more(ABOVE, true, 200), r(50, 300, 350, 500));
            // The text scrolls first, and only then it moves up.
            let low = r(50, 460, 350, 780);
            assert_eq!(more(low, false, 400), r(50, 460, 350, 800));
            let low = r(50, 500, 350, 780);
            assert_eq!(more(low, false, 400), r(50, 480, 350, 800));
        }
    }

    #[test]
    fn a_list_above_its_button_leaves_that_where_it_is() {
        let pointer = POINT { x: 100, y: 690 };
        let over = |old, height, least| {
            let size = Size {
                width: 300,
                height,
                least,
                edge: 12,
            };
            change(old, Step::Over, false, size, SCREEN, pointer)
        };
        let old = r(50, 600, 350, 700);
        let open = over(old, 288, 288);
        assert_eq!(open, r(50, 412, 350, 700));
        assert_eq!(over(open, 100, 100), old);
        // A long text makes room for the list first.
        let long = r(50, 300, 350, 700);
        assert_eq!(over(long, 588, 288), long);
        assert_eq!(over(long, 588, 450), r(50, 250, 350, 700));
    }

    #[test]
    fn it_stays_on_the_screen_and_under_the_pointer() {
        let mut seed = 7_u32;
        let mut next = |low: i32, high: i32| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            low + (seed % (high - low) as u32) as i32
        };
        let screen = r(-300, 40, 900, 840);
        for _ in 0..20_000 {
            let top = next(0, 820);
            let anchor = r(next(-400, 900), top, 950, top + next(10, 300));
            let mut now = size(next(200, 480), next(60, 1000));
            let above = is_above(next(0, 2) == 0, anchor, now.height, screen);
            let mut old = beside(anchor, above, now, screen);
            let answer = Step::Answer {
                reading: next(0, 2) == 0,
            };
            for step in [answer, Step::More, Step::More] {
                let pointer = POINT {
                    x: next(-300, 900),
                    y: next(40, 840),
                };
                now = size(next(200, 640), next(60, 1000));
                let to = change(old, step, above, now, screen, pointer);
                let all = [
                    to.left >= screen.left,
                    to.top >= screen.top,
                    to.right <= screen.right,
                    to.bottom <= screen.bottom,
                ];
                assert!(all.iter().all(|ok| *ok), "{to:?} from {old:?}");
                let grows = to.bottom - to.top >= old.bottom - old.top
                    && to.right - to.left >= old.right - old.left;
                if inside(old, pointer, 0) && (grows || step == answer) {
                    assert!(inside(to, pointer, 0), "{to:?} from {old:?}, {pointer:?}");
                }
                old = to;
            }
        }
    }
}
