//! Swaps a draft in a GTK text box, the kind Gajim has, on a hidden desktop. Windows sees nothing in
//! it, so the draft goes over the clipboard. That is the user's own: this waits until nobody has used
//! the computer for some seconds, and puts back what was on it.
//!
//! Needs a Python with GTK 4 and GtkSourceView in GTK_PYTHON, such as the one in Gajim's folder.
//! Run with `cargo test --test gtk -- --ignored --nocapture`.

mod hidden;

use hidden::{post, post_keys, share_keyboard, until, wait_until_idle};
use std::{
    cell::Cell,
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::HWND,
    UI::{
        Input::KeyboardAndMouse::{SetFocus, VIRTUAL_KEY, VK_F2},
        WindowsAndMessaging::IsWindowVisible,
    },
};
use wordtaxi::{
    clipboard::Borrowed,
    keys::Press,
    uia::{Blocked, Draft, DraftError, Uia, title},
};

struct Chat {
    uia: Uia,
    window: HWND,
    log: std::path::PathBuf,
    _hidden: hidden::Hidden,
}

impl Chat {
    fn open() -> Self {
        let python = std::env::var("GTK_PYTHON").expect("GTK_PYTHON");
        let here = env!("CARGO_MANIFEST_DIR").replace('\\', "/");
        let log = std::env::temp_dir().join(format!("wordtaxi-gtk-{}.log", std::process::id()));
        let command = format!(
            "\"{python}\" \"{here}/../test/gtk/chat.py\" \"{}\"",
            log.display()
        );
        // Drawing without the graphics card, which a hidden desktop doesn't have.
        let extra = [
            ("GSK_RENDERER", "cairo"),
            ("GDK_DISABLE", "gl,vulkan,dcomp,d3d12"),
        ];
        let hidden = hidden::start("gtk", &command, &extra);
        let window = hidden.window("the chat window", |w| {
            title(w) == "Gajim" && unsafe { IsWindowVisible(w) }.as_bool()
        });
        let chat = Self {
            uia: Uia::new().unwrap(),
            window,
            log,
            _hidden: hidden,
        };
        until("the text box", || {
            chat.lines().contains(&"ready".into()).then_some(())
        });
        share_keyboard(window);
        let _ = unsafe { SetFocus(Some(window)) };
        std::thread::sleep(Duration::from_millis(300));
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
        post(self.window, what)
    }

    fn draft(&self) -> Result<Draft, DraftError> {
        self.uia.hidden_draft(self.window, |p| self.press(p))
    }

    fn write(&self, letters: &str) {
        for letter in letters.bytes() {
            post_keys(
                self.window,
                false,
                &[VIRTUAL_KEY(letter.to_ascii_uppercase().into())],
            );
        }
    }

    fn replace(&self, draft: &Draft, new: &str) -> Result<(), Blocked> {
        self.uia
            .replace_hidden(draft, new, || true, |p| self.press(p))
    }
}

#[test]
#[ignore = "needs GTK, and the clipboard while nobody uses the computer"]
fn swaps_a_draft_that_windows_cannot_see() {
    wait_until_idle();
    let chat = Chat::open();
    assert!(
        chat.uia.shows_nothing(chat.window),
        "Windows can see into it"
    );
    // Whatever happens below, this puts the user's clipboard back at the end.
    let mut clipboard = Borrowed::new().expect("a clipboard that can be put back");
    assert!(clipboard.put("what the user had copied"));

    assert_eq!(chat.draft().err(), Some(DraftError::NothingCopied));

    // GTK takes each posted letter twice, so what matters is what the box holds.
    chat.write("hello there");
    let own = chat.holds();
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
    let longer = format!("{theirs}xx");
    until("the added letter", || {
        (chat.holds() == longer).then_some(())
    });

    // Edited since: left alone.
    assert_eq!(chat.replace(&mine, "hola"), Err(Blocked::Changed));
    assert_eq!(chat.holds(), longer);

    // And back to the user's own words.
    let now = chat.draft().unwrap();
    assert_eq!(chat.replace(&now, &own), Ok(()));
    assert_eq!(chat.holds(), own);

    // The user went elsewhere right after the text was copied: nothing is pasted.
    let first = Cell::new(true);
    let left = || first.replace(false);
    let result = chat
        .uia
        .replace_hidden(&mine, "hola", left, |p| chat.press(p));
    assert_eq!(result, Err(Blocked::Changed));
    assert_eq!(chat.holds(), own);

    // A selected message can be copied, but not replaced.
    post_keys(chat.window, false, &[VK_F2]);
    let message = chat.draft().unwrap();
    assert_eq!(message.text, "jajaja no mames wey, esa pelea estuvo brutal");
    assert_eq!(chat.replace(&message, "lol"), Err(Blocked::Fixed));

    assert!(!chat.lines().contains(&"sent".into()), "something was sent");
    // All of it left the clipboard as it was.
    let now = arboard::Clipboard::new().unwrap().get_text().unwrap();
    assert_eq!(now, "what the user had copied");
    drop(clipboard);
    let _ = std::fs::remove_file(&chat.log);
}
