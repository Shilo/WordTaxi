//! Reads and replaces text in the kinds of text box that web chats other than Discord have, in a
//! real browser on a hidden desktop.
//!
//! Needs Edge. Run with `cargo test --test boxes -- --ignored`.

mod hidden;

use hidden::{Reader, until};
use std::time::Duration;
use windows::{
    Win32::{
        Foundation::{LPARAM, WPARAM},
        UI::{Accessibility::*, WindowsAndMessaging::*},
    },
    core::w,
};
use wordtaxi::uia::{DraftError, Uia, title};

#[test]
#[ignore = "opens a browser on a hidden desktop"]
fn swaps_drafts_in_every_kind_of_box() {
    let here = env!("CARGO_MANIFEST_DIR");
    let profile = format!("{here}/target/edge-boxes");
    let _ = std::fs::remove_dir_all(&profile);
    let url = format!("file:///{here}/../test/boxes/index.html").replace('\\', "/");
    let command = format!(
        "\"C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe\" --app=\"{url}\" \
         --user-data-dir=\"{profile}\" --no-first-run --window-size=640,620 \
         --disable-backgrounding-occluded-windows --disable-features=CalculateNativeWinOcclusion"
    );
    let hidden = hidden::start("boxes", &command, &[]);
    let window = hidden.window("the browser", |w| title(w).starts_with("Boxes"));
    let page = until("the page", || {
        unsafe { FindWindowExW(Some(window), None, w!("Chrome_RenderWidgetHostHWND"), None) }.ok()
    });
    let uia = Uia::new().unwrap();
    uia.wake(window);
    let reader = Reader::new(window);
    let focused = |id: &str| {
        let element = until(id, || reader.find(UIA_AutomationIdPropertyId, id));
        unsafe { element.SetFocus() }.unwrap();
        until("focus", || {
            unsafe { element.CurrentHasKeyboardFocus() }
                .is_ok_and(|b| b.as_bool())
                .then_some(())
        });
        std::thread::sleep(Duration::from_millis(150));
        element
    };
    // Characters go straight to the page, because key presses need the visible desktop.
    let post = |text: &str| {
        for unit in text.encode_utf16() {
            unsafe { PostMessageW(Some(page), WM_CHAR, WPARAM(unit.into()), LPARAM(1)) }.unwrap();
        }
        true
    };

    for id in ["area", "named", "bare"] {
        let element = focused(id);
        let draft = || uia.draft_in(window, element.clone());
        assert_eq!(draft().err(), Some(DraftError::Empty), "{id}");
        post("hello there");
        let mine = until("typed text", || {
            draft().ok().filter(|d| d.text == "hello there")
        });
        let theirs = "sí, mañana 😂 草";
        assert_eq!(uia.replace(&mine, theirs, || true, post), Ok(()), "{id}");
        assert_eq!(uia.current_text(&mine).as_deref(), Some(theirs), "{id}");
    }

    // Nothing can be typed in this one.
    let message = uia.draft_in(window, focused("fixed"));
    assert_eq!(message.err(), Some(DraftError::NoTextBox));
    assert_eq!(reader.starting("Sent"), "Sent 0");
}
