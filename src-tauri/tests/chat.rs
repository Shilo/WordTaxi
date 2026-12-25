//! Reads and replaces text in a real browser with the kind of text box Discord uses, on a hidden
//! desktop: it needs no focus, shows nothing and leaves the user's keyboard and mouse alone.
//!
//! Needs Edge and `npm run build:chat`. Run with `cargo test --test chat -- --ignored`.

mod hidden;

use hidden::{Hidden, Reader, until};
use std::{
    cell::Cell,
    sync::{Once, mpsc},
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::{HWND, POINT},
        System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
        UI::{Accessibility::*, WindowsAndMessaging::*},
    },
    core::{Interface, w},
};
use wordtaxi::uia::{Blocked, Draft, DraftError, ReadError, Source, Uia, title};

/// The app also has one all the time. Without it, Windows can fail to make the first ones if several
/// tests start at the same moment.
fn keep_one() {
    static KEPT: Once = Once::new();
    KEPT.call_once(|| {
        let (ready, kept) = mpsc::channel();
        std::thread::spawn(move || {
            let _kept = Uia::new().unwrap();
            ready.send(()).unwrap();
            loop {
                std::thread::park();
            }
        });
        kept.recv().unwrap();
    });
}

struct Browser {
    uia: Uia,
    window: HWND,
    page: HWND,
    reader: Reader,
    _hidden: Hidden,
}

impl Browser {
    fn open(name: &str) -> Self {
        keep_one();
        let here = env!("CARGO_MANIFEST_DIR");
        let script = std::path::Path::new(here).join("target/chat/chat.js");
        assert!(script.exists(), "run `npm run build:chat` first");
        let profile = format!("{here}/target/edge-{name}");
        let _ = std::fs::remove_dir_all(&profile);
        let url = format!("file:///{here}/../test/chat/index.html").replace('\\', "/");
        let command = format!(
            "\"C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe\" --app=\"{url}\" \
             --user-data-dir=\"{profile}\" --no-first-run --window-size=640,900 \
             --disable-backgrounding-occluded-windows --disable-features=CalculateNativeWinOcclusion"
        );
        let hidden = hidden::start(name, &command, &[]);
        let window = hidden.window("the browser", |w| title(w).starts_with("Discord | "));
        let page = until("the page", || {
            unsafe { FindWindowExW(Some(window), None, w!("Chrome_RenderWidgetHostHWND"), None) }
                .ok()
        });
        let uia = Uia::new().unwrap();
        uia.wake(window);
        let browser = Self {
            uia,
            window,
            page,
            reader: Reader::new(window),
            _hidden: hidden,
        };
        until("the messages", || {
            browser.find(UIA_AutomationIdPropertyId, "chat-messages-1-0")
        });
        browser
    }

    fn find(&self, property: UIA_PROPERTY_ID, value: &str) -> Option<IUIAutomationElement> {
        self.reader.find(property, value)
    }

    fn text_box(&self, chat: &str) -> IUIAutomationElement {
        until("text box", || {
            self.find(UIA_NamePropertyId, &format!("Message @{chat}"))
        })
    }

    fn draft(&self, chat: &str) -> Result<Draft, DraftError> {
        self.uia.draft_in(self.window, self.text_box(chat))
    }

    fn post(&self, text: &str) -> bool {
        hidden::type_in(self.page, text)
    }

    fn write(&self, chat: &str, text: &str) -> Draft {
        let text_box = self.text_box(chat);
        unsafe { text_box.SetFocus() }.unwrap();
        // On a busy computer the page takes a while, and loses what comes before that.
        until("focus", || {
            unsafe { text_box.CurrentHasKeyboardFocus() }
                .is_ok_and(|b| b.as_bool())
                .then_some(())
        });
        std::thread::sleep(Duration::from_millis(150));
        self.post(text);
        until("typed text", || {
            self.draft(chat).ok().filter(|d| d.text.ends_with(text))
        })
    }

    fn click(&self, id: &str) {
        let button = self.find(UIA_AutomationIdPropertyId, id).expect(id);
        let invoke: IUIAutomationInvokePattern =
            unsafe { button.GetCurrentPattern(UIA_InvokePatternId) }
                .unwrap()
                .cast()
                .unwrap();
        unsafe { invoke.Invoke() }.unwrap();
    }

    /// What the page would send, which can differ from what it shows.
    #[track_caller]
    fn would_send(&self, text: &str) {
        let expected = format!("\"{text}\"").replace('\n', "\\n");
        let start = Instant::now();
        while self.find(UIA_NamePropertyId, &expected).is_none() {
            let shown = self.draft("Mateo").map(|d| d.text);
            assert!(
                start.elapsed() < Duration::from_secs(8),
                "page would not send {expected}; the box has {shown:?}"
            );
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    fn message(&self, id: &str, x: i32) -> Result<String, ReadError> {
        self.uia
            .message_at(self.spot(id, x))
            .map(|m| m.text.plain())
    }

    /// Near the bottom of this message.
    fn spot(&self, id: &str, x: i32) -> POINT {
        let item = self.find(UIA_AutomationIdPropertyId, id).expect(id);
        let r = unsafe { item.CurrentBoundingRectangle() }.unwrap();
        POINT {
            x: r.left + x,
            y: r.bottom - 14,
        }
    }
}

#[test]
#[ignore = "opens a browser on a hidden desktop"]
fn reads_the_message_under_the_pointer() {
    let b = Browser::open("read");
    // The taxi goes beside the last word, wherever on the message the pointer is.
    let words = b.uia.words_at(b.spot("chat-messages-1-0", 30)).unwrap();
    let (message, last) = (words.rect, words.words.unwrap());
    assert!(
        last.left >= message.left && last.right < message.right - 100,
        "{last:?} in {message:?}"
    );
    assert!(last.top >= message.top && last.bottom <= message.bottom);
    assert!(!b.uia.words_moved(&words));
    let other = b.uia.words_at(b.spot("chat-messages-1-0", 200)).unwrap();
    assert_eq!((other.rect, other.words), (message, Some(last)));
    let spot = b.spot("chat-messages-1-0", 30);
    assert!(b.uia.selected_at(spot, None).is_none());
    assert_eq!(b.uia.follow(&words, spot), Some(spot));
    let read = |id| b.message(id, 30);
    assert_eq!(
        read("chat-messages-1-0").as_deref(),
        Ok("jajaja no mames wey, esa pelea estuvo brutal")
    );
    assert_eq!(
        read("chat-messages-1-1").as_deref(),
        Ok("oye @Yuki ¿la repetimos mañana?\ntrae a https://example.com/x:wave:")
    );
    assert_eq!(
        read("chat-messages-1-2").as_deref(),
        Ok("una cita\n◦ uno\n◦ dos")
    );
    assert_eq!(read("chat-messages-1-3").as_deref(), Ok("草 それはやばいw"));
    assert_eq!(read("chat-messages-1-4"), Err(ReadError::NoText));
    assert_eq!(
        b.message("chat-messages-1-0", -20),
        Err(ReadError::NoMessage)
    );
}

/// For when Windows only says that the desktop is there.
#[test]
#[ignore = "opens a browser on a hidden desktop"]
fn finds_what_is_at_a_spot_without_windows() {
    let b = Browser::open("spot");
    let automation: IUIAutomation =
        unsafe { CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER) }.unwrap();
    let walker = unsafe { automation.RawViewWalker() }.unwrap();
    let message_at = |spot| {
        let mut now = b.uia.part_at(b.window, spot);
        while let Some(element) = now {
            let id = unsafe { element.CurrentAutomationId() }.unwrap_or_default();
            if id.to_string().starts_with("chat-messages-") {
                return Some(id.to_string());
            }
            now = unsafe { walker.GetParentElement(&element) }.ok();
        }
        None
    };
    let check = || {
        for id in ["0", "1", "2", "3", "4"].map(|n| format!("chat-messages-1-{n}")) {
            // On the words, and beside them.
            for x in [30, 500] {
                assert_eq!(message_at(b.spot(&id, x)).as_ref(), Some(&id), "at {x}");
            }
        }
        let beside = b.spot("chat-messages-1-0", -8);
        assert_eq!(message_at(beside), None);
    };
    check();
    // With a layer over everything.
    b.click("busy");
    until("the layer", || b.find(UIA_AutomationIdPropertyId, "layer"));
    check();
}

#[test]
#[ignore = "opens a browser on a hidden desktop"]
fn waits_for_a_page_that_is_busy() {
    let b = Browser::open("busy");
    b.click("busy");
    until("the layer", || b.find(UIA_AutomationIdPropertyId, "layer"));
    let first = "jajaja no mames wey, esa pelea estuvo brutal";
    // Each time at another spot, because the page remembers the last one.
    for (id, text) in [("0", first), ("3", "草 それはやばいw")].repeat(4) {
        let spot = b.spot(&format!("chat-messages-1-{id}"), 30);
        let found = b.uia.read(b.window, spot).map(|f| f.text.plain());
        assert_eq!(found.as_deref(), Ok(text));
    }
    // It doesn't wait for a message where the page says that there is none.
    let r = unsafe { b.text_box("Mateo").CurrentBoundingRectangle() }.unwrap();
    let on_text_box = POINT {
        x: r.left + 20,
        y: (r.top + r.bottom) / 2,
    };
    assert!(b.uia.read(b.window, on_text_box).is_err());
}

#[test]
#[ignore = "opens a browser on a hidden desktop"]
fn reads_what_the_text_looks_like() {
    let b = Browser::open("look");
    b.click("chat-Ana");
    until("the messages", || {
        b.find(UIA_AutomationIdPropertyId, "chat-messages-1-2")
            .filter(|_| {
                b.find(UIA_AutomationIdPropertyId, "chat-messages-1-3")
                    .is_none()
            })
    });
    let read_at = |id: &str, spot: POINT| {
        let start = Instant::now();
        let found = b.uia.message_at(spot).map_err(|e| format!("{id}: {e:?}"));
        println!("{id} in {} ms", start.elapsed().as_millis());
        found.unwrap()
    };
    let read = |id: &str| read_at(id, b.spot(id, 30));
    let first = read("chat-messages-1-0");
    assert_eq!(
        first.text.markdown(),
        "hola **muy *importante*** y __subrayado **ya**__ o ~~no~~, usa `/ayuda` 2*3*4\n\
         una línea que es tan larga que lo que sigue ya no cabe \
         [aquí, en la línea siguiente](https://example.com/x)\n\n   fin"
    );
    assert_eq!(
        read("chat-messages-1-1").text.markdown(),
        "## Reglas **nuevas**\n◦ uno\n◦ dos\n  ■ y medio\n9. nueve\n10. diez\n-# letra pequeña"
    );
    assert_eq!(
        read("chat-messages-1-2").text.markdown(),
        "mira:\n```\nfn main() {\n\n}\n```\n> primera\n>\n> tercera **ya**\nfin"
    );

    // A part of it looks the same.
    let page = b.find(UIA_AutomationIdPropertyId, "RootWebArea").unwrap();
    let pattern: IUIAutomationTextPattern =
        unsafe { page.GetCurrentPatternAs(UIA_TextPatternId) }.unwrap();
    let all = unsafe { pattern.DocumentRange() }.unwrap();
    let place = |words: &str| unsafe { all.FindText(&words.into(), false, false) }.expect(words);
    let range = place("importante");
    unsafe {
        range
            .MoveEndpointByRange(
                TextPatternRangeEndpoint_End,
                &place("usa"),
                TextPatternRangeEndpoint_End,
            )
            .unwrap();
        range.Select().unwrap();
    }
    let spot = b.spot("chat-messages-1-0", 30);
    let found = until("the selection", || b.uia.selected_at(spot, Some(&first)));
    println!("selected {:?}", unsafe { range.GetText(-1) });
    assert!(
        found
            .text
            .markdown()
            .contains(" y __subrayado **ya**__ o ~~no~~, "),
        "{}",
        found.text.markdown()
    );

    // Other apps: only that message, with all of its paragraphs.
    b.click("chat-Web");
    let message = |name| {
        format!(
            "hola {name}, **muy** *bien*\n\n\
             otra {name}, ~~cosa~~ 👋 [aquí](https://example.com/y)\ny `x = 1`"
        )
    };
    let notice = "**Aviso**\n\nmañana a las **10:30** cuesta 9.50\n◦ primero\n◦ segundo **ya**";
    for (part, expected) in [
        ("hola uno, ", message("uno").as_str()),
        ("otra uno, ", &message("uno")),
        ("otra dos, ", &message("dos")),
        // Windows only tells of the row here.
        (
            "directo en la fila a las 10:30",
            "directo **en** la fila a las 10:30",
        ),
        ("claro que ", "claro que **sí**"),
        ("Aviso", notice),
        (" cuesta 9.50", notice),
        ("vale", "> ¿comemos?\n\nvale\n\na las dos"),
        ("solo", "◦ solo\n◦ esto\n  más"),
    ] {
        let text = until(part, || b.find(UIA_NamePropertyId, part));
        let r = unsafe { text.CurrentBoundingRectangle() }.unwrap();
        let spot = POINT {
            x: r.left + 20,
            y: (r.top + r.bottom) / 2,
        };
        assert_eq!(read_at(part, spot).text.markdown(), expected);
    }
}

#[test]
#[ignore = "opens a browser on a hidden desktop"]
fn reads_what_is_selected() {
    let b = Browser::open("select");
    let page = b.find(UIA_AutomationIdPropertyId, "RootWebArea").unwrap();
    let pattern: IUIAutomationTextPattern =
        unsafe { page.GetCurrentPatternAs(UIA_TextPatternId) }.unwrap();
    let find = |words: &str| {
        let all = unsafe { pattern.DocumentRange() }.unwrap();
        let found = unsafe { all.FindText(&words.into(), false, false) }.expect(words);
        // Edge finds it some letters too late.
        for _ in 0..20 {
            if unsafe { found.GetText(-1) }.unwrap() == words {
                return found;
            }
            for end in [TextPatternRangeEndpoint_Start, TextPatternRangeEndpoint_End] {
                unsafe { found.MoveEndpointByUnit(end, TextUnit_Character, -1) }.unwrap();
            }
        }
        panic!("{words} isn't there");
    };
    let selected = |id: &str| {
        let spot = b.spot(id, 30);
        b.uia
            .selected_at(spot, b.uia.message_at(spot).ok().as_ref())
    };
    let (first, second) = ("chat-messages-1-0", "chat-messages-1-1");
    assert!(selected(first).is_none());

    unsafe { find("esa pelea").Select() }.unwrap();
    let found = until("the selection", || selected(first));
    assert_eq!(found.text.plain(), "esa pelea");
    until("the page to agree", || {
        b.find(UIA_NamePropertyId, "selected esa pelea")
    });
    assert_eq!(found.source, Source::Selection);
    let message = b.uia.message_at(b.spot(first, 30)).unwrap();
    assert_eq!(message.source, Source::Message);
    assert!(found.rect.left > message.rect.left && found.rect.right < message.rect.right);
    assert!(found.rect.top >= message.rect.top && found.rect.bottom <= message.rect.bottom);
    // They point at another message now, so they mean that one.
    assert!(selected(second).is_none());
    // Or at no message, and then it only counts if it is right there.
    let r = unsafe { page.CurrentBoundingRectangle() }.unwrap();
    let corner = POINT {
        x: r.right - 30,
        y: r.bottom - 6,
    };
    assert!(b.uia.message_at(corner).is_err());
    assert!(b.uia.selected_at(corner, None).is_none());
    let beside = POINT {
        x: found.rect.right + 15,
        y: found.rect.bottom,
    };
    let beside = b.uia.selected_at(beside, None);
    assert_eq!(beside.unwrap().text.plain(), "esa pelea");

    // Over two messages, from the middle of one to the middle of the other.
    let both = find("estuvo");
    unsafe {
        let end = find("mañana");
        both.MoveEndpointByRange(
            TextPatternRangeEndpoint_End,
            &end,
            TextPatternRangeEndpoint_End,
        )
        .unwrap();
        both.Select().unwrap();
    }
    let found = until("both", || selected(second));
    let text = found.text.plain();
    assert_eq!(text, "estuvo brutal\noye @Yuki ¿la repetimos mañana");
    assert_eq!(selected(first).unwrap().text, found.text);

    // Of two people: with their names, but not the times and what they answer.
    unsafe {
        let last = b.find(UIA_AutomationIdPropertyId, "chat-messages-1-3");
        let end = pattern.RangeFromChild(&last.unwrap()).unwrap();
        both.MoveEndpointByRange(
            TextPatternRangeEndpoint_End,
            &end,
            TextPatternRangeEndpoint_End,
        )
        .unwrap();
        both.Select().unwrap();
    }
    println!("selected {:?}", unsafe { both.GetText(-1) });
    let start = Instant::now();
    let found = until("all four", || {
        selected(second).filter(|f| f.text.plain().ends_with("やばいw"))
    });
    println!("read in {} ms", start.elapsed().as_millis());
    assert_eq!(
        found.text.markdown(),
        "**Mateo:**\nestuvo brutal\noye @Yuki ¿la *repetimos* **mañana**?\n\
         trae a https://example.com/x:wave:\n> una cita\n◦ uno\n◦ dos\n**Yuki:**\n草 それはやばいw"
    );
    // The first name is further up.
    unsafe {
        both.MoveEndpointByRange(
            TextPatternRangeEndpoint_Start,
            &find("cita"),
            TextPatternRangeEndpoint_Start,
        )
        .unwrap();
        both.Select().unwrap();
    }
    let found = until("two of them", || {
        selected("chat-messages-1-2").filter(|f| !f.text.plain().contains("oye"))
    });
    assert_eq!(
        found.text.markdown(),
        "**Mateo:**\n> cita\n◦ uno\n◦ dos\n**Yuki:**\n草 それはやばいw"
    );

    // What they typed themselves is no message, even if it is selected.
    b.write("Mateo", "hello there");
    let text_box = b.text_box("Mateo");
    let typed: IUIAutomationTextPattern =
        unsafe { text_box.GetCurrentPatternAs(UIA_TextPatternId) }.unwrap();
    unsafe { typed.DocumentRange().unwrap().Select() }.unwrap();
    std::thread::sleep(Duration::from_millis(300));
    let r = unsafe { text_box.CurrentBoundingRectangle() }.unwrap();
    let inside = POINT {
        x: r.left + 20,
        y: (r.top + r.bottom) / 2,
    };
    assert!(b.uia.selected_at(inside, None).is_none());
    assert!(selected(first).is_none());
}

#[test]
#[ignore = "opens a browser on a hidden desktop"]
fn swaps_the_draft_and_puts_it_back() {
    let b = Browser::open("swap");
    assert_eq!(b.draft("Mateo").err(), Some(DraftError::Empty));

    let mine = "yeah tomorrow works, same time?";
    let theirs = "sí, mañana puedo, ¿a la misma hora? 😂 草";
    let draft = b.write("Mateo", mine);
    let start = Instant::now();
    assert_eq!(
        b.uia
            .replace(&draft, theirs, || true, |_| true, |t| b.post(t)),
        Ok(())
    );
    println!("replaced in {} ms", start.elapsed().as_millis());
    b.would_send(theirs);

    let now = b.draft("Mateo").unwrap();
    assert_eq!(
        b.uia.replace(&now, mine, || true, |_| true, |t| b.post(t)),
        Ok(())
    );
    b.would_send(mine);
}

#[test]
#[ignore = "opens a browser on a hidden desktop"]
fn adds_below_without_touching_the_draft() {
    let b = Browser::open("add");
    let turn = |to: &str, typed: &str| {
        let draft = b.draft("Mateo").unwrap();
        let sent = Cell::new(String::new());
        let result = b.uia.replace(
            &draft,
            to,
            || true,
            |_| true,
            |t| {
                sent.set(t.to_string());
                b.post(t)
            },
        );
        let shown = b.uia.current_text(&draft);
        assert_eq!(
            (result, sent.take().as_str()),
            (Ok(()), typed),
            "to {to:?}: {shown:?}"
        );
        b.would_send(to);
    };
    let mine = "yeah 😂 é 草\ntomorrow works, same time?";
    b.write("Mateo", "yeah 😂 é 草");
    b.post("\n");
    b.post("tomorrow works, same time?");
    b.would_send(mine);

    // Only the translation is typed, and undoing only takes that away.
    let (german, spanish) = ("\nja 😂\nmorgen geht", "\nsí 😂\nmañana puedo");
    // Again right away, because the editor notices a new selection only a moment later.
    for _ in 0..3 {
        turn(&format!("{mine}{german}"), german);
        turn(&format!("{mine}{spanish}"), spanish);
        turn(mine, "");
    }

    // Wherever the cursor is.
    let text = b.text_box("Mateo");
    let pattern: IUIAutomationTextPattern =
        unsafe { text.GetCurrentPatternAs(UIA_TextPatternId) }.unwrap();
    let start = unsafe { pattern.DocumentRange() }.unwrap();
    unsafe {
        start
            .MoveEndpointByRange(
                TextPatternRangeEndpoint_End,
                &start,
                TextPatternRangeEndpoint_Start,
            )
            .unwrap();
        start.Select().unwrap();
    }
    turn(&format!("{mine}{german}"), german);
}

#[test]
#[ignore = "opens a browser on a hidden desktop"]
fn types_nothing_when_something_changed() {
    let b = Browser::open("interrupt");
    let never = |_: &str| -> bool { panic!("typed into a changed draft") };

    // The user kept typing.
    let old = b.write("Mateo", "hello");
    assert_eq!(
        b.uia.replace(&old, "hello", || true, |_| true, never),
        Ok(()),
        "nothing to change"
    );
    let longer = b.write("Mateo", " there");
    assert_eq!(
        b.uia.replace(&old, "hola", || true, |_| true, never),
        Err(Blocked::Changed)
    );
    b.would_send("hello there");

    // Right before typing, while it waits for the clipboard: the user types behind the cursor, or an
    // input method opens, or it can't have the clipboard.
    let below = "hello there\nhola";
    let mut now = b.draft("Mateo").unwrap();
    let typing = |_: &str| {
        b.post(" you");
        b.would_send("hello there you");
        true
    };
    assert_eq!(
        b.uia.replace(&now, below, || true, typing, never),
        Err(Blocked::Changed)
    );
    b.would_send("hello there you");
    now = b.draft("Mateo").unwrap();
    assert_eq!(
        b.uia
            .replace(&now, "hello there you\nhola", || true, |_| false, never),
        Err(Blocked::Clipboard)
    );
    // Or they select everything. Then only the translation is added, as always.
    let selecting = |_: &str| {
        let text = b.text_box("Mateo");
        let pattern: IUIAutomationTextPattern =
            unsafe { text.GetCurrentPatternAs(UIA_TextPatternId) }.unwrap();
        unsafe { pattern.DocumentRange().unwrap().Select() }.is_ok()
    };
    let post = |t: &str| b.post(t);
    let result = b
        .uia
        .replace(&now, "hello there you\nhola", || true, selecting, post);
    assert_eq!(result, Ok(()));
    b.would_send("hello there you\nhola");
    now = b.draft("Mateo").unwrap();
    assert_eq!(
        b.uia
            .replace(&now, "hello there", || true, |_| true, |t| b.post(t)),
        Ok(())
    );

    // The user went to another chat, which has its own draft.
    b.click("chat-Sam");
    let sam = b.write("Sam", "yo sam");
    assert!(
        !b.uia.is_gone(&longer),
        "another chat says nothing about this one"
    );
    assert_eq!(
        b.uia.replace(&longer, "hola", || true, |_| true, never),
        Err(Blocked::Changed)
    );
    b.would_send("yo sam");

    // The user went to another chat with the very same draft.
    b.click("chat-Mateo");
    // The window's title, which holds the chat's name, follows a moment after the page.
    let here = until("Mateo's draft", || {
        b.draft("Mateo")
            .ok()
            .filter(|d| d.text == "hello there" && d.chat == longer.chat)
    });
    assert_eq!(
        b.uia.replace(&sam, "hola", || true, |_| true, never),
        Err(Blocked::Changed)
    );
    b.would_send("hello there");

    assert!(b.uia.is_gone(&here.with_text("hola".into())) && !b.uia.is_gone(&here));

    // Another box in the same chat, with the same text, is not the same draft.
    unsafe { b.text_box("Mateo").SetFocus() }.unwrap();
    let note = b.find(UIA_NamePropertyId, "Note").unwrap();
    let note = b.uia.draft_in(b.window, note).unwrap();
    assert_eq!(note.text, here.text);
    assert!(b.uia.same_box(&here, &b.draft("Mateo").unwrap()));
    assert!(!b.uia.same_box(&here, &note));

    // The search box is not for messages.
    let search = b.find(UIA_NamePropertyId, "Search").unwrap();
    assert_eq!(
        b.uia.draft_in(b.window, search).err(),
        Some(DraftError::NoTextBox)
    );

    // Mentions and emoji would be lost.
    let mention = b.write("Mateo", " @Yuki");
    assert_eq!(
        b.uia.replace(&mention, "hola", || true, |_| true, never),
        Err(Blocked::Rich)
    );
    b.would_send("hello there @Yuki");
}

#[test]
#[ignore = "opens a browser on a hidden desktop"]
fn keeps_the_draft_when_typing_is_refused() {
    let b = Browser::open("refuse");
    b.write("Mateo", "hello there");
    let never = |_: &str| -> bool { panic!("typed without the focus") };
    // Says that the focus is in the box so many times, and then that it isn't.
    let left = |times: Cell<u32>| move || times.replace(times.get().saturating_sub(1)) > 0;

    // Refused before and after the text is selected. The next key must not wipe the draft.
    for (times, text) in [(0, "hello there!"), (1, "hello there!!")] {
        let here = b.draft("Mateo").unwrap();
        assert_eq!(
            b.uia
                .replace(&here, "hola", left(Cell::new(times)), |_| true, never),
            Err(Blocked::Changed)
        );
        std::thread::sleep(Duration::from_millis(300));
        b.post("!");
        b.would_send(text);
    }

    // Windows refused the key presses.
    let here = b.draft("Mateo").unwrap();
    assert_eq!(
        b.uia.replace(&here, "hola", || true, |_| true, |_| false),
        Err(Blocked::Unsure)
    );
    std::thread::sleep(Duration::from_millis(300));
    b.post("!");
    b.would_send("hello there!!!");

    // The focus went to another box while the text was being selected, and it stays there.
    let here = b.draft("Mateo").unwrap();
    let elsewhere = b.find(UIA_NamePropertyId, "Search").unwrap();
    let first = Cell::new(true);
    let leave = || {
        if first.replace(false) {
            return true;
        }
        unsafe { elsewhere.SetFocus() }.unwrap();
        std::thread::sleep(Duration::from_millis(300));
        false
    };
    assert_eq!(
        b.uia.replace(&here, "hola", leave, |_| true, never),
        Err(Blocked::Changed)
    );
    std::thread::sleep(Duration::from_millis(300));
    b.post("x");
    std::thread::sleep(Duration::from_millis(300));
    b.would_send("hello there!!!");
}

#[test]
#[ignore = "opens a browser on a hidden desktop"]
fn notices_a_switch_in_the_middle_of_typing() {
    let b = Browser::open("middle");
    let draft = b.write("Mateo", "hello");
    // Real key presses go out in one piece, so this can't happen with them. If it ever did, the
    // user must be told.
    let result = b.uia.replace(
        &draft,
        "hola amigo",
        || true,
        |_| true,
        |text| {
            b.post(&text[..4]);
            std::thread::sleep(Duration::from_millis(100));
            b.click("chat-Sam");
            std::thread::sleep(Duration::from_millis(100));
            b.post(&text[4..])
        },
    );
    assert_eq!(result, Err(Blocked::Unsure));
}
