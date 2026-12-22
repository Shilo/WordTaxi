//! The app's icon at the size a place needs. Small sizes have drawings of their own, which only
//! look right pixel for pixel, so nothing may leave the shrinking to Windows.

use windows::{Win32::UI::WindowsAndMessaging::*, core::Result};

static FILE: &[u8] = include_bytes!("../icons/icon.ico");

/// Whoever asks for it destroys it.
pub fn load(size: i32) -> Result<HICON> {
    let version = 0x0003_0000;
    unsafe { CreateIconFromResourceEx(drawing(size), true, version, size, size, LR_DEFAULTCOLOR) }
}

/// The smallest drawing in the icon file that is big enough.
fn drawing(size: i32) -> &'static [u8] {
    let number = |at: usize, length: usize| {
        let bytes = &FILE[at..at + length];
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
    &FILE[start..start + number(at + 8, 4)]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How wide the picture is, from the start of a PNG file.
    fn width(png: &[u8]) -> i32 {
        i32::from_be_bytes(png[16..20].try_into().unwrap())
    }

    #[test]
    fn every_place_has_a_drawing_of_its_own_size() {
        // 16 is the title bar and the tray, 24 the taskbar and the taxi beside a text.
        for place in [16, 24] {
            for percent in [100, 125, 150, 175, 200, 225, 250, 300, 350] {
                let size = place * percent / 100;
                assert_eq!(width(drawing(size)), size, "{place} at {percent}%");
            }
        }
        assert_eq!(width(drawing(90)), 96);
        assert_eq!(width(drawing(1000)), 256);
    }
}
