//! Swaps a draft in a GTK text box, the kind Gajim has, on a hidden desktop. Windows sees nothing in
//! it, so the draft goes over the clipboard, here one of this test's own.
//!
//! Needs a Python with GTK 4 and GtkSourceView in GTK_PYTHON, such as the one in Gajim's folder.
//! Run with `cargo test --test gtk -- --ignored --nocapture`.

mod hidden;

use hidden::until;
use std::{
    cell::Cell,
    io::Write,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::{HANDLE, HWND},
        System::{
            DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData},
            Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock},
        },
        UI::{
            Input::KeyboardAndMouse::{VIRTUAL_KEY, VK_F2},
            WindowsAndMessaging::{CreateWindowExW, HWND_MESSAGE, WINDOW_EX_STYLE, WINDOW_STYLE},
        },
    },
    core::w,
};
use wordtaxi::{
    draft,
    keys::Press,
    uia::{Blocked, Draft, DraftError, Uia, title},
};

struct Chat {
    uia: Uia,
    window: HWND,
    log: std::path::PathBuf,
    keys: std::path::PathBuf,
    _hidden: hidden::Hidden,
}

impl Chat {
    fn open() -> Self {
        let python = std::env::var("GTK_PYTHON").expect("GTK_PYTHON");
        let here = env!("CARGO_MANIFEST_DIR").replace('\\', "/");
        let log = std::env::temp_dir().join(format!("wordtaxi-gtk-{}.log", std::process::id()));
        let keys = log.with_extension("keys");
        std::fs::write(&keys, "").unwrap();
        let command = format!(
            "\"{python}\" \"{here}/../test/gtk/chat.py\" \"{}\" \"{}\"",
            log.display(),
            keys.display()
        );
        // Drawing without the graphics card, which a hidden desktop doesn't have.
        let extra = [
            ("GSK_RENDERER", "cairo"),
            ("GDK_DISABLE", "gl,vulkan,dcomp,d3d12"),
        ];
        let hidden = hidden::start("gtk", &command, &extra);
        let window = hidden.window("the chat window", |w| title(w) == "Gajim");
        let chat = Self {
            uia: Uia::new().unwrap(),
            window,
            log,
            keys,
            _hidden: hidden,
        };
        until("the text box", || {
            chat.lines().contains(&"ready".into()).then_some(())
        });
        chat
    }

    fn lines(&self) -> Vec<String> {
        let all = std::fs::read_to_string(&self.log).unwrap_or_default();
        all.lines().map(String::from).collect()
    }

    /// What the box holds, by its own account.
    fn holds(&self) -> String {
        let lines = self.lines();
        let last = lines.iter().rev().find_map(|l| l.strip_prefix("text "));
        last.unwrap_or_default().replace("\\n", "\n")
    }

    fn press(&self, what: Press) -> bool {
        let (with_ctrl, after) = what.keys();
        self.keys(with_ctrl, after);
        true
    }

    fn keys(&self, with_ctrl: &[VIRTUAL_KEY], after: &[VIRTUAL_KEY]) {
        let with_ctrl = with_ctrl.iter().map(|k| format!("ctrl {}\n", k.0));
        let after = after.iter().map(|k| format!("only {}\n", k.0));
        let lines: String = with_ctrl.chain(after).collect();
        let mut file = std::fs::File::options().append(true).open(&self.keys);
        file.as_mut().unwrap().write_all(lines.as_bytes()).unwrap();
    }

    fn draft(&self) -> Result<Draft, DraftError> {
        self.uia.hidden_draft(self.window, |p| self.press(p))
    }

    fn write(&self, letters: &str) {
        let key = |letter: u8| VIRTUAL_KEY(letter.to_ascii_uppercase().into());
        let keys: Vec<_> = letters.bytes().map(key).collect();
        let longer = self.holds() + letters;
        self.keys(&[], &keys);
        until("the letters", || (self.holds() == longer).then_some(()));
    }

    fn replace(&self, draft: &Draft, new: &str) -> Result<(), Blocked> {
        self.uia
            .replace_hidden(draft, new, || true, |p| self.press(p))
    }
}

/// As a program with a window does, so Windows knows who copied.
fn copy_from_a_window(text: &str) {
    let units: Vec<u8> = text
        .encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect();
    unsafe {
        let window = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("STATIC"),
            None,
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
        .unwrap();
        until("the clipboard", || OpenClipboard(Some(window)).ok());
        EmptyClipboard().unwrap();
        let memory = GlobalAlloc(GMEM_MOVEABLE, units.len()).unwrap();
        std::ptr::copy_nonoverlapping(units.as_ptr(), GlobalLock(memory).cast(), units.len());
        let _ = GlobalUnlock(memory);
        SetClipboardData(13, Some(HANDLE(memory.0))).unwrap();
        CloseClipboard().unwrap();
    }
}

#[test]
#[ignore = "needs GTK"]
fn swaps_a_draft_that_windows_cannot_see() {
    hidden::use_own_clipboard();
    let chat = Chat::open();
    assert!(
        chat.uia.shows_nothing(chat.window),
        "Windows can see into it"
    );
    let copied = "what the user had copied";
    let copy = |text: &str| arboard::Clipboard::new().unwrap().set_text(text).unwrap();
    copy(copied);

    assert_eq!(chat.draft().err(), Some(DraftError::NothingCopied));

    let own = "hello there";
    chat.write(own);
    let mine = chat.draft().unwrap();
    assert_eq!(mine.text, own);
    assert_eq!(mine.chat, "Gajim");
    let theirs = "sí, mañana puedo 😂\n¿a la misma hora? 草";
    let start = Instant::now();
    assert_eq!(chat.replace(&mine, theirs), Ok(()));
    println!("replaced in {} ms", start.elapsed().as_millis());
    assert_eq!(chat.holds(), theirs);

    // The next key adds to the text instead of replacing it.
    chat.write("x");
    let longer = format!("{theirs}x");

    // Edited since: left alone.
    assert_eq!(chat.replace(&mine, "hola"), Err(Blocked::Changed));
    assert_eq!(chat.holds(), longer);

    // And back to the user's own words.
    let now = chat.draft().unwrap();
    assert_eq!(chat.replace(&now, own), Ok(()));
    assert_eq!(chat.holds(), own);

    // The user went elsewhere right after the text was copied: nothing is pasted.
    let first = Cell::new(true);
    let left = || first.replace(false);
    let result = chat
        .uia
        .replace_hidden(&mine, "hola", left, |p| chat.press(p));
    assert_eq!(result, Err(Blocked::Changed));
    assert_eq!(chat.holds(), own);

    // Another program copies in the moment in which GTK should: that isn't the draft, and stays.
    let foreign = |_: Press| {
        copy_from_a_window("secret");
        true
    };
    let result = chat.uia.hidden_draft(chat.window, foreign);
    assert_eq!(result.err(), Some(DraftError::NothingCopied));
    let left = || arboard::Clipboard::new().unwrap().get_text().unwrap();
    assert_eq!(left(), "secret");
    copy(copied);

    // Or right after the paste, before it looks whether that worked.
    let below = format!("{own}\nhola");
    let pressed = Cell::new(Vec::new());
    let result = chat.uia.replace_hidden(
        &mine,
        &below,
        || true,
        |what| {
            pressed.set([pressed.take(), vec![what]].concat());
            chat.press(what);
            if what == Press::Paste {
                until("the paste", || (chat.holds() == below).then_some(()));
                copy_from_a_window("secret");
            }
            true
        },
    );
    assert_eq!(
        (result, pressed.take()),
        (Err(Blocked::Unsure), vec![Press::CopyAll, Press::Paste])
    );
    assert_eq!(left(), "secret");
    copy(copied);
    assert_eq!(chat.replace(&mine.with_text(below), own), Ok(()));

    // Nothing to change, so it presses no key that would.
    let pressed = Cell::new(Vec::new());
    let result = chat.uia.replace_hidden(
        &mine,
        own,
        || true,
        |what| {
            pressed.set([pressed.take(), vec![what]].concat());
            chat.press(what)
        },
    );
    assert_eq!((result, pressed.take()), (Ok(()), vec![Press::CopyAll]));
    assert_eq!(chat.holds(), own);

    // Below it. While it waits until GTK knows of the clipboard, the user leaves, or another program
    // copies something: nothing is pasted, and what was copied stays.
    let both = format!("{own}\nhola");
    let turns = Cell::new(0);
    let third = |then: fn() -> bool| {
        turns.set(turns.get() + 1);
        turns.get() < 3 || then()
    };
    for (then, expected) in [
        ((|| false) as fn() -> bool, Blocked::Changed),
        (
            || {
                arboard::Clipboard::new()
                    .unwrap()
                    .set_text("secret")
                    .is_ok()
            },
            Blocked::Clipboard,
        ),
    ] {
        turns.set(0);
        let pressed = Cell::new(Vec::new());
        let result = chat.uia.replace_hidden(
            &mine,
            &both,
            || third(then),
            |what| {
                pressed.set([pressed.take(), vec![what]].concat());
                chat.press(what)
            },
        );
        assert_eq!(
            (result, pressed.take()),
            (Err(expected), vec![Press::CopyAll])
        );
        assert_eq!(chat.holds(), own);
    }
    let left = arboard::Clipboard::new().unwrap().get_text().unwrap();
    assert_eq!(left, "secret");
    copy(copied);

    // Blank lines at the end are the user's too. One of them is the line break it needs anyway.
    for (blank, expected, holds) in [
        ("\n", Ok(()), both.clone()),
        ("\n\n", Err(Blocked::Fixed), format!("{own}\n\n")),
    ] {
        let now = mine.with_text(draft::visible(&chat.holds()));
        assert_eq!(chat.replace(&now, "x"), Ok(()));
        let now = mine.with_text("x".into());
        assert_eq!(chat.replace(&now, &format!("{own}{blank}")), Ok(()));
        assert_eq!(chat.holds(), format!("{own}{blank}"));
        assert_eq!(chat.replace(&mine, &both), expected);
        assert_eq!(chat.holds(), holds);
    }
    let now = mine.with_text(own.into());
    assert_eq!(chat.replace(&now, "x"), Ok(()));
    assert_eq!(chat.replace(&mine.with_text("x".into()), own), Ok(()));

    // Another program has the clipboard when GTK wants to paste, so it pastes late.
    let slow = |what: Press| {
        if [Press::Paste, Press::PasteAll].contains(&what) {
            let (busy, now) = std::sync::mpsc::channel();
            std::thread::spawn(move || unsafe {
                OpenClipboard(None).unwrap();
                busy.send(()).unwrap();
                std::thread::sleep(Duration::from_millis(700));
                CloseClipboard().unwrap();
            });
            now.recv().unwrap();
        }
        chat.press(what)
    };
    let late = [
        (own, "hola", true),
        ("hola", own, false),
        (own, &both, true),
        (&both, own, false),
    ];
    // Many times right after each other, because GTK notices a new clipboard only a moment later.
    let mut quick = [(own, both.as_str(), false), (&both, own, false)].repeat(8);
    quick.pop();
    for (now, new, late) in late.into_iter().chain(quick) {
        let draft = mine.with_text(now.into());
        let start = Instant::now();
        let pressed = Cell::new(Vec::new());
        let result = chat.uia.replace_hidden(
            &draft,
            new,
            || true,
            |what| {
                pressed.set([pressed.take(), vec![what]].concat());
                if late { slow(what) } else { chat.press(what) }
            },
        );
        let time = start.elapsed().as_millis();
        println!("replaced in {time} ms, late: {late}");
        assert_eq!((result, chat.holds()), (Ok(()), new.into()));
        let adds = !pressed.take().contains(&Press::PasteAll);
        assert_eq!(adds, new == both, "typed the user's own text again");
    }
    chat.write("x");
    assert_eq!(chat.holds(), both + "x");

    // A selected message can be copied, but not replaced.
    chat.keys(&[], &[VK_F2]);
    let message = chat.draft().unwrap();
    assert_eq!(message.text, "jajaja no mames wey, esa pelea estuvo brutal");
    assert_eq!(chat.replace(&message, "lol"), Err(Blocked::Fixed));

    assert!(!chat.lines().contains(&"sent".into()), "something was sent");
    // All of it left the clipboard as it was.
    let now = arboard::Clipboard::new().unwrap().get_text().unwrap();
    assert_eq!(now, copied);
    let _ = std::fs::remove_file(&chat.log);
    let _ = std::fs::remove_file(&chat.keys);
}
