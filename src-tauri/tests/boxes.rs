//! Reads and replaces text in the kinds of text box that web chats other than Discord have, in a
//! real browser on a hidden desktop.
//!
//! Needs Edge. Run with `cargo test --test boxes -- --ignored`.

mod hidden;

use hidden::{Reader, until};
use std::time::Duration;
use windows::{
    Win32::UI::{Accessibility::*, WindowsAndMessaging::*},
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
    let post = |text: &str| hidden::type_in(page, text);

    for id in ["area", "named", "bare"] {
        let element = focused(id);
        let draft = || uia.draft_in(window, element.clone());
        assert_eq!(draft().err(), Some(DraftError::Empty), "{id}");
        post("hello there");
        let mine = until("typed text", || {
            draft().ok().filter(|d| d.text == "hello there")
        });
        let theirs = "sí, mañana 😂 草";
        assert_eq!(
            uia.replace(&mine, theirs, || true, |_| true, post),
            Ok(()),
            "{id}"
        );
        assert_eq!(uia.current_text(&mine).as_deref(), Some(theirs), "{id}");

        // Below it, another one instead, and away again. What is above is never typed.
        let below = [format!("{theirs}\nhello"), format!("{theirs}\nciao\na te")];
        for to in [&below[0], &below[1], &theirs.to_string(), &below[1]] {
            let now = draft().unwrap();
            let add = |text: &str| {
                assert!(to.ends_with(text) && text.len() <= to.len() - theirs.len());
                post(text)
            };
            assert_eq!(
                uia.replace(&now, to, || true, |_| true, add),
                Ok(()),
                "{id} {to}"
            );
            assert_eq!(uia.current_text(&now).as_ref(), Some(to), "{id}");
        }
    }

    // Nothing can be typed in this one.
    let message = uia.draft_in(window, focused("fixed"));
    assert_eq!(message.err(), Some(DraftError::NoTextBox));
    assert_eq!(reader.starting("Sent"), "Sent 0");
}
