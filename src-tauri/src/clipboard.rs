//! Borrows the user's clipboard for a moment and gives it back.

use crate::windows_list::process_of;
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND},
        System::{
            DataExchange::{
                CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData,
                GetClipboardOwner, GetClipboardSequenceNumber, OpenClipboard,
                RegisterClipboardFormatW, SetClipboardData,
            },
            Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock},
        },
        UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, HWND_MESSAGE, WINDOW_EX_STYLE, WINDOW_STYLE,
        },
    },
    core::{PCWSTR, w},
};

const TEXT: u32 = 13; // CF_UNICODETEXT
/// More than a screenshot of several screens. Copying more than this aside would take too long.
const LARGEST: usize = 256 * 1024 * 1024;

/// Dropping it puts back what was on the clipboard, unless someone copied something else since.
pub struct Borrowed {
    kept: Vec<(u32, Vec<u8>)>,
    /// The chat app, if what it copied is on the clipboard now, or else 0.
    owner: u32,
    number: u32,
    /// What was put there, if another program had the clipboard before that could be seen.
    unseen: Option<String>,
}

/// The clipboard, open. Only one program can have it open at a time.
struct Open {
    /// Without one, Windows lets any other program open the clipboard at the same time. It is gone
    /// right after, and what was put there then has no owner.
    window: HWND,
}

impl Open {
    fn new() -> Option<Self> {
        let window = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                w!("WordTaxi clipboard"),
                WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                None,
                None,
            )
        }
        .ok()?;
        let start = Instant::now();
        while unsafe { OpenClipboard(Some(window)) }.is_err() {
            if start.elapsed() > Duration::from_millis(300) {
                let _ = unsafe { DestroyWindow(window) };
                return None;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        Some(Self { window })
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseClipboard();
            let _ = DestroyWindow(self.window);
        }
    }
}

impl Borrowed {
    /// None if the clipboard is busy, or holds something that couldn't be put back.
    pub fn new() -> Option<Self> {
        // The chat app may not know yet that the last one was given back.
        std::thread::sleep(until_noticed());
        // Some programs only make what they copied when it is read, which counts as a change.
        for _ in 0..3 {
            let open = Open::new()?;
            let kept = everything()?;
            let seen = number();
            drop(open);
            if number() == seen {
                return Some(Self {
                    kept,
                    owner: 0,
                    number: seen,
                    unseen: None,
                });
            }
        }
        None
    }

    /// The text that the app with this window copies when `press` tells it to. None if it copies none
    /// in time, or if someone else copied something: that is the user's, and stays.
    pub fn copied(
        &mut self,
        window: HWND,
        limit: Duration,
        press: impl FnOnce() -> bool,
    ) -> Option<String> {
        let before = number();
        if !self.is_ours() || !press() {
            return None;
        }
        let start = Instant::now();
        while start.elapsed() < limit {
            // It empties the clipboard first and fills it a moment later.
            if number() != before
                && let Some(there) = There::new()
            {
                if !is_of(there.owner, window) {
                    return None;
                }
                self.owner = there.owner;
                self.number = there.number;
                if there.text.is_some() {
                    return there.text;
                }
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        None
    }

    /// Puts text there for the chat app to paste, as soon as that has `noticed` it. Not if someone else
    /// copied something: that is the user's, and would be lost.
    pub fn put(&mut self, text: &str) -> bool {
        let text = text.replace('\n', "\r\n");
        let units = text.encode_utf16().chain([0]);
        let content = [(TEXT, units.flat_map(u16::to_le_bytes).collect())];
        if !fill(&content, || self.may_replace()) {
            return false;
        }
        // From here on, what the chat app copies is new.
        self.owner = 0;
        self.unseen = Some(text.clone());
        let Some(there) = There::new() else {
            return false;
        };
        self.unseen = None;
        // Another program may have been waiting for its turn.
        if there.text.is_none_or(|t| t != text) {
            return false;
        }
        self.owner = there.owner;
        self.number = there.number;
        true
    }

    /// Waits until the chat app knows what was put there. False if `goes_on` says no before that, or if
    /// someone else copied something.
    pub fn noticed(&self, goes_on: impl Fn() -> bool) -> bool {
        while goes_on() && self.is_unchanged() {
            let left = until_noticed();
            if left.is_zero() {
                return true;
            }
            std::thread::sleep(left.min(Duration::from_millis(5)));
        }
        false
    }

    /// Whether what this copied or put there last is still there.
    pub fn is_unchanged(&self) -> bool {
        number() == self.number
    }

    /// The same, but the chat app may still be adding to what it copied, which is no one else's. Ours
    /// has no owner, and neither has what some other programs put there.
    pub fn is_ours(&self) -> bool {
        self.is_unchanged() || (self.owner != 0 && owner() == self.owner)
    }

    /// The same for the open clipboard.
    fn may_replace(&self) -> bool {
        self.is_ours() || (self.unseen.is_some() && self.unseen == text_there())
    }
}

impl Drop for Borrowed {
    fn drop(&mut self) {
        fill(&self.kept, || self.may_replace());
    }
}

/// GTK hears of a change to the clipboard a moment later. Until then, it takes what it copied last for
/// what is there: it would paste the user's own draft instead of the translation, or get stuck for half
/// a minute when it copies again. Mostly this takes less than 30 ms.
const NOTICING: Duration = Duration::from_millis(150);

/// When this program last changed the clipboard.
static CHANGED: Mutex<Option<Instant>> = Mutex::new(None);

fn until_noticed() -> Duration {
    let since = CHANGED.lock().unwrap().map(|at| at.elapsed());
    since.map_or(Duration::ZERO, |since| NOTICING.saturating_sub(since))
}

/// Goes up with every change.
pub fn number() -> u32 {
    unsafe { GetClipboardSequenceNumber() }
}

/// The program that copied last, or 0.
fn owner() -> u32 {
    unsafe { GetClipboardOwner() }.map_or(0, process_of)
}

fn named(name: PCWSTR) -> u32 {
    unsafe { RegisterClipboardFormatW(name) }
}

/// All that is on the open clipboard, or None if some of it can't be kept.
fn everything() -> Option<Vec<(u32, Vec<u8>)>> {
    let mut formats = Vec::new();
    let mut format = 0;
    loop {
        format = unsafe { EnumClipboardFormats(format) };
        if format == 0 {
            break;
        }
        formats.push(format);
    }
    // Files that exist only inside another program, such as an attachment in Outlook. Their content
    // is handed over piece by piece while pasting, so there is nothing to keep.
    if formats.contains(&named(w!("FileContents"))) {
        return None;
    }
    // These only mean something while the program that copied is still the owner.
    let tied = [named(w!("DataObject")), named(w!("Ole Private Data"))];
    let mut found: Vec<(u32, HGLOBAL)> = Vec::new();
    let mut size = 0;
    for format in &formats {
        // Windows makes the other kinds of text and picture from the one that is there.
        let made = match format {
            1 | 7 => formats.contains(&TEXT),
            8 | 17 => found.iter().any(|(f, _)| matches!(f, 8 | 17)),
            _ => false,
        };
        // Drawings, and what a program keeps for itself, aren't plain memory.
        let memory = !matches!(format, 2 | 3 | 9 | 14 | 0x80..=0x8e | 0x200..=0x3ff);
        if made || !memory || tied.contains(format) {
            continue;
        }
        if let Some(memory) = memory_of(*format) {
            size += unsafe { GlobalSize(memory) };
            if size > LARGEST {
                return None; // before there is a copy of any of it
            }
            found.push((*format, memory));
        }
    }
    let copy = |(format, memory)| Some((format, bytes_of(memory)?));
    let kept: Vec<_> = found.into_iter().filter_map(copy).collect();
    (formats.is_empty() || !kept.is_empty()).then_some(kept)
}

/// What is on the clipboard, all from the same moment.
struct There {
    owner: u32,
    number: u32,
    text: Option<String>,
}

impl There {
    fn new() -> Option<Self> {
        let _open = Open::new()?;
        let text = text_there();
        Some(Self {
            owner: owner(),
            number: number(),
            text,
        })
    }
}

/// On the open clipboard.
fn text_there() -> Option<String> {
    let memory = memory_of(TEXT)?;
    if unsafe { GlobalSize(memory) } > LARGEST {
        return None;
    }
    let bytes = bytes_of(memory)?;
    let (pairs, _) = bytes.as_chunks();
    let units = pairs.iter().map(|pair| u16::from_le_bytes(*pair));
    let units: Vec<u16> = units.take_while(|u| *u != 0).collect();
    Some(String::from_utf16_lossy(&units))
}

/// Whether the program with this window may have copied it. Some programs don't say that they did.
fn is_of(owner: u32, window: HWND) -> bool {
    owner == 0 || owner == process_of(window)
}

/// One kind of content of the open clipboard. The program that copied may only make it now.
fn memory_of(format: u32) -> Option<HGLOBAL> {
    let data = unsafe { GetClipboardData(format) };
    Some(HGLOBAL(data.ok()?.0))
}

fn bytes_of(memory: HGLOBAL) -> Option<Vec<u8>> {
    unsafe {
        let start = GlobalLock(memory);
        if start.is_null() {
            return None;
        }
        let bytes = std::slice::from_raw_parts(start.cast::<u8>(), GlobalSize(memory)).to_vec();
        let _ = GlobalUnlock(memory);
        Some(bytes)
    }
}

/// Replaces the clipboard's content, and asks clipboard histories not to list it. `may` is asked when
/// no one else can change it any more.
fn fill(content: &[(u32, Vec<u8>)], may: impl FnOnce() -> bool) -> bool {
    let Some(_open) = Open::new() else {
        return false;
    };
    if !may() || unsafe { EmptyClipboard() }.is_err() {
        return false;
    }
    *CHANGED.lock().unwrap() = Some(Instant::now());
    if content.is_empty() {
        return true;
    }
    let done = content.iter().all(|(format, bytes)| set(*format, bytes));
    for name in [
        w!("ExcludeClipboardContentFromMonitorProcessing"),
        w!("CanIncludeInClipboardHistory"),
        w!("CanUploadToCloudClipboard"),
    ] {
        set(named(name), &0u32.to_le_bytes());
    }
    done
}

fn set(format: u32, bytes: &[u8]) -> bool {
    unsafe {
        let Ok(memory) = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1)) else {
            return false;
        };
        let start = GlobalLock(memory);
        if !start.is_null() {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), start.cast(), bytes.len());
            let _ = GlobalUnlock(memory);
            // From here on the memory is Windows', unless it says no.
            if SetClipboardData(format, Some(HANDLE(memory.0))).is_ok() {
                return true;
            }
        }
        let _ = GlobalFree(Some(memory));
        false
    }
}
