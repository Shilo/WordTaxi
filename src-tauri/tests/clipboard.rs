//! Borrows a clipboard and gives it back. In a window station of its own, which has a clipboard of
//! its own, so the user's is never touched. One test, because the station is for the whole program.

use std::time::Duration;
use windows::{
    Win32::{
        Foundation::{HANDLE, HWND},
        System::{
            DataExchange::*,
            Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock},
            StationsAndDesktops::{CreateWindowStationW, SetProcessWindowStation},
        },
        UI::WindowsAndMessaging::{CreateWindowExW, HWND_MESSAGE, WINDOW_EX_STYLE, WINDOW_STYLE},
    },
    core::{PCWSTR, w},
};
use wordtaxi::clipboard::Borrowed;

const TEXT: u32 = 13;
const PICTURE: u32 = 8;

fn copy(content: &[(u32, &[u8])]) {
    unsafe {
        OpenClipboard(None).unwrap();
        fill(content);
        CloseClipboard().unwrap();
    }
}

/// The open clipboard.
fn fill(content: &[(u32, &[u8])]) {
    unsafe {
        EmptyClipboard().unwrap();
        for (format, bytes) in content {
            let memory = GlobalAlloc(GMEM_MOVEABLE, bytes.len()).unwrap();
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), GlobalLock(memory).cast(), bytes.len());
            let _ = GlobalUnlock(memory);
            SetClipboardData(*format, Some(HANDLE(memory.0))).unwrap();
        }
    }
}

fn paste(format: u32) -> Option<Vec<u8>> {
    unsafe {
        OpenClipboard(None).unwrap();
        let bytes = GetClipboardData(format).ok().map(|data| {
            let memory = windows::Win32::Foundation::HGLOBAL(data.0);
            let start = GlobalLock(memory).cast::<u8>();
            let bytes = std::slice::from_raw_parts(start, GlobalSize(memory)).to_vec();
            let _ = GlobalUnlock(memory);
            bytes
        });
        CloseClipboard().unwrap();
        bytes
    }
}

fn units(text: &str) -> Vec<u8> {
    let units = text.encode_utf16().chain([0]);
    units.flat_map(u16::to_le_bytes).collect()
}

/// Memory comes back a little larger than asked for.
#[track_caller]
fn has(format: u32, expected: &[u8]) {
    let bytes = paste(format).expect("on the clipboard");
    assert_eq!(&bytes[..expected.len()], expected);
}

#[test]
fn gives_back_what_was_there() {
    unsafe {
        let all = 0x000f_037f; // every right
        let station = CreateWindowStationW(PCWSTR::null(), 0, all, None).unwrap();
        SetProcessWindowStation(station).unwrap();
    }
    let limit = Duration::from_millis(300);
    let app = HWND::default();
    let html = unsafe { RegisterClipboardFormatW(w!("HTML Format")) };
    let picture = [&40u32.to_le_bytes()[..], &[0; 40]].concat();

    // An empty clipboard is empty again. Another run may have left something there.
    copy(&[]);
    drop(Borrowed::new().unwrap());
    let mut borrowed = Borrowed::new().unwrap();
    assert!(borrowed.put("hola"));
    has(TEXT, &units("hola"));
    drop(borrowed);
    assert_eq!(paste(TEXT), None);

    // Every kind of content comes back, after copying and pasting.
    let mine = units("my own ✂ text");
    copy(&[(TEXT, &mine), (html, b"<b>mine</b>"), (PICTURE, &picture)]);
    let mut borrowed = Borrowed::new().unwrap();
    let copied = borrowed.copied(app, limit, || {
        copy(&[(TEXT, &units("draft\r\ntwo 😂"))]);
        true
    });
    assert_eq!(copied.as_deref(), Some("draft\r\ntwo 😂"));
    assert!(borrowed.put("uno\ndos"));
    has(TEXT, &units("uno\r\ndos"));
    drop(borrowed);
    has(TEXT, &mine);
    has(html, b"<b>mine</b>");
    has(PICTURE, &picture);
    // It was in the clipboard history already, and must not be listed twice.
    let listed = unsafe { RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory")) };
    has(listed, &[0; 4]);

    // Nothing copied, a picture copied, or no key press: no text, and the clipboard comes back.
    let mut borrowed = Borrowed::new().unwrap();
    assert_eq!(borrowed.copied(app, limit, || true), None);
    assert_eq!(borrowed.copied(app, limit, || false), None);
    let only_picture = || {
        copy(&[(PICTURE, &picture)]);
        true
    };
    assert_eq!(borrowed.copied(app, limit, only_picture), None);
    drop(borrowed);
    has(TEXT, &mine);

    // The user copied something else in the meantime. That is theirs.
    let mut borrowed = Borrowed::new().unwrap();
    assert!(borrowed.put("hola"));
    copy(&[(TEXT, &units("newer"))]);
    drop(borrowed);
    has(TEXT, &units("newer"));

    // Or before anything was put there, also right after what the chat app copied. It would be lost.
    let mut borrowed = Borrowed::new().unwrap();
    copy(&[(TEXT, &units("newest"))]);
    assert!(!borrowed.put("hola"));
    drop(borrowed);
    has(TEXT, &units("newest"));
    let mut borrowed = Borrowed::new().unwrap();
    let copied = borrowed.copied(app, limit, || {
        copy(&[(TEXT, &units("draft"))]);
        true
    });
    assert_eq!(copied.as_deref(), Some("draft"));
    copy(&[(TEXT, &units("last"))]);
    assert!(!borrowed.put("hola"));
    drop(borrowed);
    has(TEXT, &units("last"));

    // Another program has the clipboard right after something was put there, for longer than anyone
    // waits. What it copies stays, and if it copies nothing, the user's comes back.
    // Without text among it, Windows doesn't count one more change at the end, which would give it away.
    let newer = (html, &b"<b>newer still</b>"[..]);
    for newer in [Some(newer), None] {
        let mut held = false;
        for _ in 0..20 {
            copy(&[(TEXT, &mine)]);
            let mut borrowed = Borrowed::new().unwrap();
            let before = unsafe { GetClipboardSequenceNumber() };
            let (ready, go) = std::sync::mpsc::channel();
            let other = std::thread::spawn(move || unsafe {
                let none = WINDOW_STYLE(0);
                let own = CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    w!("STATIC"),
                    None,
                    none,
                    0,
                    0,
                    0,
                    0,
                    Some(HWND_MESSAGE),
                    None,
                    None,
                    None,
                )
                .unwrap();
                ready.send(()).unwrap();
                while GetClipboardSequenceNumber() == before || OpenClipboard(Some(own)).is_err() {
                    std::hint::spin_loop();
                }
                if let Some(content) = newer {
                    fill(&[content]);
                }
                std::thread::sleep(Duration::from_millis(400));
                CloseClipboard().unwrap();
            });
            go.recv().unwrap();
            held = !borrowed.put("hola");
            other.join().unwrap();
            drop(borrowed);
            let (format, bytes) = newer.unwrap_or((TEXT, &mine));
            has(format, bytes);
            if held {
                break;
            }
        }
        assert!(held, "it was never in the way");
    }

    // Files that only exist inside another program can't be kept, so they are left alone.
    let files = unsafe { RegisterClipboardFormatW(w!("FileContents")) };
    copy(&[(files, b"x")]);
    assert!(Borrowed::new().is_none());
    has(files, b"x");
}
