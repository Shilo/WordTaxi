//! Reads text off the screen with Windows' own text recognition, on this PC. For apps that show
//! Windows only a picture.

use crate::lines::{self, Area, Word};
use windows::{
    Globalization::Language,
    Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap},
    Media::Ocr::OcrEngine,
    Storage::Streams::DataWriter,
    Win32::{
        Foundation::{HWND, POINT, RECT},
        Graphics::{
            Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmFlush, DwmGetWindowAttribute},
            Gdi::{
                BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleBitmap,
                CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits,
                ReleaseDC, SRCCOPY, SelectObject,
            },
        },
        UI::HiDpi::GetDpiForWindow,
    },
    core::Result,
};

/// Shades of gray, one byte per pixel.
pub struct Picture {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u8>,
}

/// What a window shows around a spot on the screen.
pub struct Shot {
    picture: Picture,
    area: RECT,
    point: POINT,
    /// How many times larger to make it before reading.
    scale: i32,
}

/// Takes the picture, which is quick. Reading it isn't, and can be done on another thread.
pub fn look_at(window: HWND, point: POINT) -> Option<Shot> {
    let dpi = unsafe { GetDpiForWindow(window) }.max(96) as i32;
    let mut area = RECT::default();
    unsafe {
        DwmGetWindowAttribute(
            window,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&raw mut area).cast(),
            size_of::<RECT>() as u32,
        )
        .ok()?;
        // Our bubble may have been there until just now.
        let _ = DwmFlush();
    }
    // Enough for a long message, and little enough to read in a moment.
    area.top = area.top.max(point.y - 4 * dpi);
    area.bottom = area.bottom.min(point.y + 4 * dpi);
    // Small letters are read better when enlarged.
    let scale = if dpi < 168 { 2 } else { 1 };
    Some(Shot {
        picture: capture(area)?,
        area,
        point,
        scale,
    })
}

impl Shot {
    /// The message at that spot, and where it is on the screen.
    pub fn message(&self) -> Option<(String, RECT)> {
        let (area, scale) = (self.area, self.scale);
        let (text, found) = read(
            &enlarge(&self.picture, scale as usize),
            ((self.point.x - area.left) * scale) as f32,
            ((self.point.y - area.top) * scale) as f32,
        )?;
        let real = |v: f32| (v / scale as f32).round() as i32;
        let rect = RECT {
            left: area.left + real(found.left),
            top: area.top + real(found.top),
            right: area.left + real(found.right),
            bottom: area.top + real(found.bottom),
        };
        Some((text, rect))
    }
}

/// Reads the picture in every language Windows has text recognition for, and takes the reading that
/// looks most like its language. Windows doesn't say how sure it is.
pub fn read(picture: &Picture, x: f32, y: f32) -> Option<(String, Area)> {
    let bitmap = bitmap(picture).ok()?;
    let first = OcrEngine::TryCreateFromUserProfileLanguages()
        .and_then(|e| e.RecognizerLanguage()?.LanguageTag())
        .unwrap_or_default();
    let mut best: Option<(f32, (String, Area))> = None;
    for (tag, engine) in engines().unwrap_or_default() {
        let lines = recognize(&engine, &bitmap).unwrap_or_default();
        let Some(found) = lines::message_at(&lines, x, y) else {
            continue;
        };
        // The user's own language, if another one looks just as good.
        let score = lines::fits(&found.0, &tag) + if first == *tag { 0.01 } else { 0.0 };
        if best.as_ref().is_none_or(|(highest, _)| score > *highest) {
            best = Some((score, found));
        }
    }
    best.map(|(_, found)| found)
}

fn engines() -> Result<Vec<(String, OcrEngine)>> {
    let engine = |language: Language| -> Result<(String, OcrEngine)> {
        let tag = language.LanguageTag()?.to_string();
        Ok((tag, OcrEngine::TryCreateFromLanguage(&language)?))
    };
    let languages = OcrEngine::AvailableRecognizerLanguages()?;
    Ok(languages.into_iter().flat_map(engine).collect())
}

fn recognize(engine: &OcrEngine, bitmap: &SoftwareBitmap) -> Result<Vec<Vec<Word>>> {
    let mut lines = Vec::new();
    for line in engine.RecognizeAsync(bitmap)?.join()?.Lines()? {
        let mut words = Vec::new();
        for word in line.Words()? {
            let r = word.BoundingRect()?;
            words.push(Word {
                text: word.Text()?.to_string(),
                area: Area {
                    left: r.X,
                    top: r.Y,
                    right: r.X + r.Width,
                    bottom: r.Y + r.Height,
                },
            });
        }
        lines.push(words);
    }
    Ok(lines)
}

fn bitmap(picture: &Picture) -> Result<SoftwareBitmap> {
    let writer = DataWriter::new()?;
    writer.WriteBytes(&picture.pixels)?;
    SoftwareBitmap::CreateCopyFromBuffer(
        &writer.DetachBuffer()?,
        BitmapPixelFormat::Gray8,
        picture.width as i32,
        picture.height as i32,
    )
}

/// Makes the picture a whole number of times larger, with smooth edges.
pub fn enlarge(picture: &Picture, scale: usize) -> Picture {
    let (width, height) = (picture.width, picture.height);
    let at = |x: usize, y: usize| {
        f32::from(picture.pixels[y.min(height - 1) * width + x.min(width - 1)])
    };
    // The middle of each new pixel, measured in old ones.
    let place = |v: usize| ((v as f32 + 0.5) / scale as f32 - 0.5).max(0.0);
    let mut pixels = Vec::with_capacity(width * height * scale * scale);
    for y in 0..height * scale {
        let (top, down) = (place(y) as usize, place(y).fract());
        for x in 0..width * scale {
            let (left, across) = (place(x) as usize, place(x).fract());
            let upper = at(left, top) * (1.0 - across) + at(left + 1, top) * across;
            let lower = at(left, top + 1) * (1.0 - across) + at(left + 1, top + 1) * across;
            pixels.push((upper * (1.0 - down) + lower * down) as u8);
        }
    }
    Picture {
        width: width * scale,
        height: height * scale,
        pixels,
    }
}

fn capture(area: RECT) -> Option<Picture> {
    let (width, height) = (area.right - area.left, area.bottom - area.top);
    if width <= 0 || height <= 0 {
        return None;
    }
    let mut colors = vec![0u8; width as usize * height as usize * 4];
    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height, // from the top down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let done = unsafe {
        let screen = GetDC(None);
        let copy = CreateCompatibleDC(Some(screen));
        let image = CreateCompatibleBitmap(screen, width, height);
        let before = SelectObject(copy, image.into());
        let (x, y) = (area.left, area.top);
        let copied = BitBlt(copy, 0, 0, width, height, Some(screen), x, y, SRCCOPY);
        SelectObject(copy, before);
        let into = Some(colors.as_mut_ptr().cast());
        let rows = GetDIBits(
            copy,
            image,
            0,
            height as u32,
            into,
            &mut info,
            DIB_RGB_COLORS,
        );
        let _ = DeleteObject(image.into());
        let _ = DeleteDC(copy);
        ReleaseDC(None, screen);
        copied.is_ok() && rows == height
    };
    let gray = |c: &[u8; 4]| {
        ((u32::from(c[0]) * 29 + u32::from(c[1]) * 150 + u32::from(c[2]) * 77) >> 8) as u8
    };
    done.then(|| Picture {
        width: width as usize,
        height: height as usize,
        pixels: colors.as_chunks().0.iter().map(gray).collect(),
    })
}
