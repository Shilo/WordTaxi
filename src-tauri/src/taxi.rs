//! The small taxi beside what the shortcut would translate. A click on it does the same.

use crate::icon;
use std::{
    mem::size_of,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM},
        Graphics::Gdi::{
            AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
            CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, HBITMAP,
            HDC, HGDIOBJ, SelectObject,
        },
        System::Threading::GetCurrentThreadId,
        UI::WindowsAndMessaging::*,
    },
    core::{Result, w},
};

/// Comes to the thread that made the taxi, when the user clicks it.
pub const CLICKED: u32 = WM_APP + 2;
/// Before the screen's scale. The icon has a drawing for this size.
const SIZE: f64 = 24.0;

pub struct Taxi {
    window: HWND,
    picture: Option<Picture>,
    place: Option<RECT>,
}

impl Taxi {
    /// For the thread that calls it: it must take messages.
    pub fn new() -> Result<Self> {
        let class = w!("WordTaxi taxi");
        let window = unsafe {
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(answer),
                hCursor: LoadCursorW(None, IDC_HAND)?,
                lpszClassName: class,
                ..Default::default()
            });
            CreateWindowExW(
                // Never takes the focus from the chat app's text box.
                WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                class,
                w!("WordTaxi taxi"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                None,
                None,
            )
        }?;
        Ok(Self {
            window,
            picture: None,
            place: None,
        })
    }

    /// Where it is, if it is there.
    pub fn place(&self) -> Option<RECT> {
        self.place
    }

    /// Shows it at the spot that `at` gives for its size.
    pub fn show(&mut self, scale: f64, at: impl FnOnce(i32) -> POINT) -> Result<()> {
        let size = (SIZE * scale).round() as i32;
        let picture = match self.picture.take().filter(|p| p.size == size) {
            Some(picture) => picture,
            None => Picture::new(size)?,
        };
        let picture = self.picture.insert(picture);
        let corner = at(size);
        let place = RECT {
            left: corner.x,
            top: corner.y,
            right: corner.x + size,
            bottom: corner.y + size,
        };
        if self.place == Some(place) {
            return Ok(());
        }
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
            ..Default::default()
        };
        unsafe {
            UpdateLayeredWindow(
                self.window,
                None,
                Some(&corner),
                Some(&SIZE { cx: size, cy: size }),
                Some(picture.canvas),
                Some(&POINT::default()),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            )?;
            let _ = ShowWindow(self.window, SW_SHOWNOACTIVATE);
        }
        self.place = Some(place);
        Ok(())
    }

    pub fn hide(&mut self) {
        if self.place.take().is_some() {
            let _ = unsafe { ShowWindow(self.window, SW_HIDE) };
        }
    }
}

/// Decides when to look for the place of the taxi. A place that is lost while the user does nothing is
/// replaced, not cleared first: otherwise the taxi would blink for as long as the app keeps changing.
pub struct Rest {
    input: u32,
    since: Instant,
    /// The user did something since the last look.
    used: bool,
    looked: bool,
    /// How often there was nothing since then.
    failed: u8,
}

#[derive(Debug, PartialEq)]
pub enum Next {
    Stay,
    Hide,
    Look,
}

/// How long the user must rest first.
const REST: Duration = Duration::from_millis(300);

impl Rest {
    pub fn new(now: Instant) -> Self {
        Self {
            input: 0,
            since: now,
            used: true,
            looked: false,
            failed: 0,
        }
    }

    /// With the time of the last input, and whether the taxi is no longer where it belongs.
    pub fn next(&mut self, input: u32, lost: bool, now: Instant) -> Next {
        if self.input != input {
            self.input = input;
            self.used = true;
            self.looked = false;
            self.failed = 0;
            self.since = now;
        }
        if lost && self.used {
            self.looked = false;
            self.since = now;
            return Next::Hide;
        }
        if lost && self.looked {
            self.looked = false;
            self.since = now;
        }
        if self.looked || now - self.since < REST {
            return Next::Stay;
        }
        self.looked = true;
        self.used = false;
        Next::Look
    }

    /// The app may just be drawing. It looks again, but not forever.
    pub fn found_nothing(&mut self, now: Instant) {
        if self.failed < 3 {
            self.failed += 1;
            self.looked = false;
            self.since = now;
        }
    }
}

extern "system" fn answer(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match message {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_LBUTTONUP => {
            let thread = unsafe { GetCurrentThreadId() };
            let _ = unsafe { PostThreadMessageW(thread, CLICKED, WPARAM(0), LPARAM(0)) };
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(window, message, w, l) },
    }
}

/// The icon at one size, with see-through edges.
struct Picture {
    size: i32,
    canvas: HDC,
    bitmap: HBITMAP,
    before: HGDIOBJ,
    #[cfg_attr(not(test), allow(dead_code))]
    pixels: *const u32,
}

impl Picture {
    fn new(size: i32) -> Result<Self> {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size,
                biHeight: -size, // the first row is on top
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        unsafe {
            let icon = icon::load(size)?;
            let canvas = CreateCompatibleDC(None);
            let mut pixels = std::ptr::null_mut();
            let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut pixels, None, 0);
            let bitmap = bitmap.inspect_err(|_| {
                let _ = DeleteDC(canvas);
                let _ = DestroyIcon(icon);
            })?;
            let picture = Self {
                size,
                canvas,
                before: SelectObject(canvas, bitmap.into()),
                bitmap,
                pixels: pixels.cast(),
            };
            let drawn = DrawIconEx(canvas, 0, 0, icon, size, size, 0, None, DI_NORMAL);
            let _ = DestroyIcon(icon);
            drawn.map(|()| picture)
        }
    }
}

impl Drop for Picture {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.canvas, self.before);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.canvas);
        }
    }
}

/// After the last word of a message, or on the corner of the text box, inside the window.
pub fn beside_words(words: RECT, window: RECT, size: i32) -> POINT {
    POINT {
        x: (words.right + size / 4).min(window.right - size * 3 / 2),
        y: words.bottom - size,
    }
}

pub fn on_box(text_box: RECT, size: i32) -> POINT {
    POINT {
        x: text_box.right - size,
        y: text_box.top - size * 4 / 5,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_drawn_with_see_through_corners() {
        for size in [16, 24, 30, 36, 48, 72] {
            let picture = Picture::new(size).unwrap();
            let alpha =
                |x: i32, y: i32| unsafe { *picture.pixels.add((y * size + x) as usize) } >> 24;
            assert_eq!(alpha(0, 0), 0, "{size}");
            assert!(alpha(size / 2, size * 2 / 3) > 250, "{size}");
        }
    }

    /// What happens at each look 50 ms apart, from when it is beside a message.
    fn looks(input: impl FnMut(u32) -> u32, lost: impl Fn(u32) -> bool) -> Vec<(u32, Next)> {
        looks_for(input, lost, |_| true)
    }

    fn looks_for(
        mut input: impl FnMut(u32) -> u32,
        lost: impl Fn(u32) -> bool,
        finds: impl Fn(u32) -> bool,
    ) -> Vec<(u32, Next)> {
        let start = Instant::now();
        let mut rest = Rest::new(start);
        let at = |tick: u32| start + Duration::from_millis(50) * tick;
        assert_eq!(rest.next(0, false, at(0)), Next::Stay);
        assert_eq!(rest.next(0, false, at(6)), Next::Look);
        let mut there = true;
        let mut all = Vec::new();
        for tick in 1..=40 {
            let next = rest.next(input(tick), there && lost(tick), at(6 + tick));
            match next {
                Next::Stay => continue,
                Next::Hide => there = false,
                Next::Look => {
                    there = finds(tick);
                    if !there {
                        rest.found_nothing(at(6 + tick));
                    }
                }
            }
            all.push((tick, next));
        }
        all
    }

    #[test]
    fn it_does_not_blink_while_the_user_rests() {
        assert_eq!(looks(|_| 0, |_| false), []);
        // The app moves or replaces the message once, or all the time.
        assert_eq!(looks(|_| 0, |t| t == 5), [(11, Next::Look)]);
        let all = looks(|_| 0, |_| true);
        assert!(
            all.len() > 3 && all.iter().all(|(_, n)| *n == Next::Look),
            "{all:?}"
        );
    }

    #[test]
    fn it_looks_again_when_there_was_nothing() {
        let ticks = |finds: fn(u32) -> bool, lost: fn(u32) -> bool| {
            let all = looks_for(|_| 0, lost, finds).into_iter();
            all.map(|(tick, _)| tick).collect::<Vec<_>>()
        };
        assert_eq!(ticks(|t| t > 11, |t| t == 5), [11, 17], "back at once");
        assert_eq!(ticks(|_| false, |t| t == 5), [11, 17, 23, 29], "gone");
        // Now and then there is nothing. It must not go on and off for long.
        let mut goes = 0;
        let mut there = true;
        for tick in ticks(|t| t % 4 == 1, |_| true) {
            let now = tick % 4 == 1;
            goes += u32::from(there && !now);
            there = now;
        }
        assert!(goes <= 4, "it blinked {goes} times");
    }

    #[test]
    fn it_goes_when_the_user_goes_on() {
        let scrolled = |t: u32| (t >= 5).into();
        assert_eq!(
            looks(scrolled, |t| t == 5),
            [(5, Next::Hide), (11, Next::Look)]
        );
        // The app is slow to scroll.
        assert_eq!(
            looks(scrolled, |t| t == 7),
            [(7, Next::Hide), (13, Next::Look)]
        );
        // They only moved the mouse on the message.
        assert_eq!(looks(scrolled, |_| false), [(11, Next::Look)]);
        assert_eq!(looks(|t| t, |_| false), []);
    }

    #[test]
    fn it_stays_in_the_window() {
        let window = RECT {
            left: 0,
            top: 0,
            right: 500,
            bottom: 400,
        };
        let words = |right| RECT {
            left: 72,
            top: 100,
            right,
            bottom: 122,
        };
        assert_eq!(
            beside_words(words(200), window, 20),
            POINT { x: 205, y: 102 }
        );
        assert_eq!(beside_words(words(490), window, 20).x, 470);
    }
}
