//! The small taxi beside what the shortcut would translate. A click on it does the same.

use std::mem::size_of;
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
/// Before the screen's scale.
const SIZE: f64 = 22.0;
static ICON: &[u8] = include_bytes!("../icons/icon.ico");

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
            let icon = CreateIconFromResourceEx(
                drawing(size),
                true,
                0x0003_0000,
                size,
                size,
                LR_DEFAULTCOLOR,
            )?;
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

/// The smallest drawing in the icon file that is big enough. The small ones have fewer details.
fn drawing(size: i32) -> &'static [u8] {
    let number = |at: usize, length: usize| {
        let bytes = &ICON[at..at + length];
        bytes.iter().rev().fold(0, |n, b| n << 8 | usize::from(*b))
    };
    // Six bytes, then sixteen for each drawing: its width (0 is 256), and where it is in the file.
    let entries = (0..number(4, 2)).map(|i| 6 + 16 * i);
    let width = |at: &usize| match number(*at, 1) {
        0 => 256,
        width => width,
    };
    let big_enough = |at: &usize| width(at) >= size as usize;
    let at = entries
        .clone()
        .filter(big_enough)
        .min_by_key(width)
        .or_else(|| entries.max_by_key(width))
        .expect("an icon file has drawings");
    let start = number(at + 12, 4);
    &ICON[start..start + number(at + 8, 4)]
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
        for size in [16, 22, 33, 44, 66] {
            let picture = Picture::new(size).unwrap();
            let alpha =
                |x: i32, y: i32| unsafe { *picture.pixels.add((y * size + x) as usize) } >> 24;
            assert_eq!(alpha(0, 0), 0, "{size}");
            assert!(alpha(size / 2, size * 2 / 3) > 250, "{size}");
        }
    }

    #[test]
    fn small_sizes_get_the_simple_drawing() {
        assert!(drawing(16).len() < drawing(256).len());
        assert_eq!(drawing(1000), drawing(256));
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
