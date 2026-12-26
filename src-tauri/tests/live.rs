//! The finished app with real key presses, in a real browser window and in a GTK window like Gajim's
//! on the visible desktop.
//!
//! It takes over the keyboard and mouse for about four minutes, so it only starts when nobody has
//! touched the computer for a while, and stops at the first real key, click or mouse move.
//! Needs Edge, `npm run build:chat`, `npx tauri build --no-bundle`, a folder with the local model in
//! WORDTAXI_FOLDER, and GTK_PYTHON as in gtk.rs.
//! Run with `cargo test --test live -- --ignored --nocapture --test-threads=1`.

use std::{
    os::windows::io::AsRawHandle,
    process::Command,
    sync::{
        OnceLock,
        atomic::{AtomicBool, AtomicU32, Ordering::SeqCst},
        mpsc,
    },
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::{FILETIME, HANDLE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        System::{
            Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx},
            SystemInformation::GetTickCount,
            Threading::{GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION},
        },
        UI::{Accessibility::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::{BSTR, Owned, PCWSTR, w},
};
use wordtaxi::{
    clipboard::Borrowed,
    job::Job,
    keys::type_text,
    presses::Way,
    store::{Files, Settings, chat_key},
    translate::Engine,
    uia::title,
    windows_list::process_of,
};

static TOUCHED: AtomicBool = AtomicBool::new(false);
/// The app this test started. The user's own copy may run beside it.
static APP: AtomicU32 = AtomicU32::new(0);

/// How long nobody must have used the computer. Someone who starts it on purpose can ask for less.
fn idle_seconds() -> u32 {
    let asked = std::env::var("LIVE_IDLE_SECONDS").ok();
    asked.map_or(240, |s| s.parse().expect("a number of seconds"))
}

/// Notices real input. Ours carries the "injected" mark.
fn watch_for_the_user() {
    extern "system" fn key(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
        let event = unsafe { &*(l.0 as *const KBDLLHOOKSTRUCT) };
        if code >= 0 && !event.flags.contains(LLKHF_INJECTED) && !TOUCHED.swap(true, SeqCst) {
            println!("stopped by a key");
        }
        unsafe { CallNextHookEx(None, code, w, l) }
    }
    extern "system" fn mouse(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
        let event = unsafe { &*(l.0 as *const MSLLHOOKSTRUCT) };
        if code >= 0 && event.flags & LLMHF_INJECTED == 0 && !TOUCHED.swap(true, SeqCst) {
            let mut before = POINT::default();
            let _ = unsafe { GetCursorPos(&mut before) };
            println!(
                "stopped by the mouse: {:#x}, {before:?} to {:?}",
                w.0, event.pt
            );
        }
        unsafe { CallNextHookEx(None, code, w, l) }
    }
    let (watching, ready) = mpsc::channel();
    std::thread::spawn(move || unsafe {
        SetWindowsHookExW(WH_KEYBOARD_LL, Some(key), None, 0).unwrap();
        SetWindowsHookExW(WH_MOUSE_LL, Some(mouse), None, 0).unwrap();
        watching.send(()).unwrap();
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {}
    });
    ready.recv().expect("it notices the user");
}

fn until<T>(what: &str, seconds: u64, mut get: impl FnMut() -> Option<T>) -> T {
    let start = Instant::now();
    loop {
        assert!(
            !TOUCHED.load(SeqCst),
            "stopped: someone is using the computer"
        );
        if let Some(value) = get() {
            return value;
        }
        if start.elapsed() > Duration::from_secs(seconds) {
            panic!("timed out: {what}\n{}", scene());
        }
        std::thread::sleep(Duration::from_millis(25));
    }
}

/// A window of the app this test started.
fn of_app(class: PCWSTR, name: PCWSTR) -> Option<HWND> {
    let mut window = HWND::default();
    loop {
        window = unsafe { FindWindowExW(None, Some(window), class, name) }.ok()?;
        if process_of(window) == APP.load(SeqCst) {
            return Some(window);
        }
    }
}

/// What is on the screen, for when something doesn't happen.
fn scene() -> String {
    unsafe {
        let (mut pointer, mut place) = (POINT::default(), RECT::default());
        let _ = GetCursorPos(&mut pointer);
        let under = title(GetAncestor(WindowFromPoint(pointer), GA_ROOT));
        let front = title(GetForegroundWindow());
        let mut text = format!("in front: {front:?}, pointer {pointer:?} over {under:?}");
        let Some(bubble) = of_app(PCWSTR::null(), w!("WordTaxi bubble")) else {
            return text + ", no bubble window";
        };
        let _ = GetWindowRect(bubble, &mut place);
        text += &format!(
            ", bubble visible {} at {place:?}",
            IsWindowVisible(bubble).as_bool()
        );
        let words = || -> windows::core::Result<Vec<String>> {
            let automation: IUIAutomation =
                CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
            let all = automation
                .ElementFromHandle(bubble)?
                .FindAll(TreeScope_Subtree, &automation.RawViewCondition()?)?;
            (0..all.Length()?)
                .map(|i| Ok(all.GetElement(i)?.CurrentName()?.to_string()))
                .collect()
        };
        text + &format!(", saying {:?}", words())
    }
}

fn pause(milliseconds: u64) {
    let end = Instant::now() + Duration::from_millis(milliseconds);
    until("pause", 60, || (Instant::now() > end).then_some(()));
}

struct Screen {
    automation: IUIAutomation,
    chat: HWND,
    root: IUIAutomationElement,
}

impl Screen {
    fn find(&self, property: UIA_PROPERTY_ID, value: &str) -> Option<IUIAutomationElement> {
        unsafe {
            let wanted = BSTR::from(value).into();
            let condition = self
                .automation
                .CreatePropertyCondition(property, &wanted)
                .ok()?;
            self.root.FindFirst(TreeScope_Subtree, &condition).ok()
        }
    }

    fn in_front(&self) {
        until("the chat window in front", 5, || {
            (unsafe { GetForegroundWindow() } == self.chat).then_some(())
        });
    }

    /// The page's own idea of the draft, which is what it would send.
    fn draft_is(&self, what: &str, seconds: u64, test: impl Fn(&str) -> bool) -> String {
        until(what, seconds, || unsafe {
            let all = self
                .root
                .FindAll(
                    TreeScope_Subtree,
                    &self
                        .automation
                        .CreatePropertyCondition(
                            UIA_ControlTypePropertyId,
                            &UIA_TextControlTypeId.0.into(),
                        )
                        .ok()?,
                )
                .ok()?;
            (0..all.Length().ok()?)
                .filter_map(|i| all.GetElement(i).ok()?.CurrentName().ok())
                .map(|n| n.to_string())
                .find(|n| n.starts_with('"') && test(n))
        })
    }

    fn keys(&self, keys: &[VIRTUAL_KEY], hold: u64) {
        self.in_front();
        for key in keys {
            press(*key, 0, KEYBD_EVENT_FLAGS(0));
        }
        std::thread::sleep(Duration::from_millis(hold));
        for key in keys.iter().rev() {
            press(*key, 0, KEYEVENTF_KEYUP);
        }
    }

    /// The shortcut for both jobs.
    fn double_tap(&self) {
        self.keys(&[VK_CONTROL], 60);
        std::thread::sleep(Duration::from_millis(100));
        self.keys(&[VK_CONTROL], 60);
    }

    /// Ctrl+C, with this between the two keys.
    fn copy_after(&self, wait: impl FnOnce()) {
        self.in_front();
        press(VK_CONTROL, 0, KEYBD_EVENT_FLAGS(0));
        wait();
        self.keys(&[VK_C], 20);
        press(VK_CONTROL, 0, KEYEVENTF_KEYUP);
    }

    /// Like the user would: the app ignores what `keys::type_text` types, because it does that itself.
    fn letters(&self, text: &str) {
        self.in_front();
        for unit in text.encode_utf16() {
            let front = unsafe { GetForegroundWindow() };
            assert!(front == self.chat, "stopped: another window is in front");
            if unit == u16::from(b'\n') {
                self.keys(&[VK_SHIFT, VK_RETURN], 10);
                continue;
            }
            press(VIRTUAL_KEY(0), unit, KEYEVENTF_UNICODE);
            press(VIRTUAL_KEY(0), unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP);
        }
    }

    fn write(&self, text: &str) {
        self.keys(&[VK_CONTROL, VK_A], 20);
        self.letters(text);
        let expected = format!("\"{}\"", text.replace('\n', "\\n"));
        self.draft_is(text, 5, |d| d == expected);
    }

    fn bubble(&self) -> Option<HWND> {
        let window = of_app(PCWSTR::null(), w!("WordTaxi bubble"))?;
        unsafe { IsWindowVisible(window) }
            .as_bool()
            .then_some(window)
    }

    fn bubble_goes(&self) {
        until("the bubble gone", 3, || {
            self.bubble().is_none().then_some(())
        });
    }

    /// The bubble comes right after the shortcut, whatever it still has to do.
    fn first_sign(&self) {
        let start = Instant::now();
        until("the first sign", 2, || self.bubble());
        let took = start.elapsed().as_millis();
        println!("first sign after {took} ms");
        assert!(took < 300, "slow");
    }

    /// Moving the mouse away leaves a reading there, and turning the wheel closes it.
    fn stop_reading(&self) {
        self.message("chat-Sam");
        pause(500);
        self.bubble_says("the reading, still there", 1, "Copy translation");
        mouse(MOUSEEVENTF_WHEEL, 0, 120);
        self.bubble_goes();
    }

    fn no_bubble_for(&self, seconds: u64, why: &str) {
        let end = Instant::now() + Duration::from_secs(seconds);
        until(why, seconds + 2, || {
            assert!(self.bubble().is_none(), "a bubble, but {why}");
            (Instant::now() > end).then_some(())
        });
    }

    /// Everything written in the bubble, once it is there.
    fn bubble_says(&self, what: &str, seconds: u64, part: &str) -> String {
        until(what, seconds, || unsafe {
            let root = self.automation.ElementFromHandle(self.bubble()?).ok()?;
            let all = root
                .FindAll(
                    TreeScope_Subtree,
                    &self.automation.ControlViewCondition().ok()?,
                )
                .ok()?;
            let words: Vec<_> = (0..all.Length().ok()?)
                .filter_map(|i| Some(all.GetElement(i).ok()?.CurrentName().ok()?.to_string()))
                .collect();
            let words = words.join(" | ");
            words.contains(part).then_some(words)
        })
    }

    /// The message, which this app can read without looking at the screen.
    fn reading(&self) -> String {
        let words = self.bubble_says("the reading", 12, "Copy translation");
        assert!(!words.contains("About text from your screen"), "{words}");
        words
    }

    /// The draft in the other language, once all of it is typed.
    fn translated(&self) -> String {
        self.bubble_says("the bubble", 12, "to undo");
        pause(100); // the page shows its state a moment later
        self.draft_is("the translation", 2, |d| !d.contains("tomorrow"))
    }

    fn click_in_bubble(&self, name: &str) {
        // A list makes the bubble grow first, and another button is there for a moment.
        let mut before = None;
        let rect = until(name, 5, || {
            let now = self.button_in_bubble(name)?;
            let still = before.replace(now) == Some(now);
            std::thread::sleep(Duration::from_millis(150));
            still.then_some(now)
        });
        click(rect);
    }

    fn button_in_bubble(&self, name: &str) -> Option<RECT> {
        unsafe {
            let root = self.automation.ElementFromHandle(self.bubble()?).ok()?;
            let all = root
                .FindAll(
                    TreeScope_Subtree,
                    &self.automation.ControlViewCondition().ok()?,
                )
                .ok()?;
            (0..all.Length().ok()?)
                .filter_map(|i| all.GetElement(i).ok())
                .find(|e| {
                    e.CurrentControlType() == Ok(UIA_ButtonControlTypeId)
                        && e.CurrentName().is_ok_and(|n| n.to_string().contains(name))
                })?
                .CurrentBoundingRectangle()
                .ok()
        }
    }

    fn message(&self, id: &str) {
        let item = self.find(UIA_AutomationIdPropertyId, id).expect(id);
        point_at(unsafe { item.CurrentBoundingRectangle() }.unwrap());
    }
}

fn point_at(r: RECT) {
    let _ = unsafe {
        SetCursorPos(
            r.left + (r.right - r.left).min(60) / 2,
            (r.top + r.bottom) / 2,
        )
    };
}

fn click(place: RECT) {
    point_at(place);
    pause(60);
    for flags in [MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP] {
        mouse(flags, 0, 0);
        std::thread::sleep(Duration::from_millis(30));
    }
}

/// Windows only lets the program that made the last input do this, so it makes one that does nothing.
fn go_to(window: HWND) {
    mouse(MOUSE_EVENT_FLAGS(0), 0, 0);
    let _ = unsafe { SetForegroundWindow(window) };
}

/// `by` is how far to move sideways, and `turn` how far to turn the wheel.
fn mouse(flags: MOUSE_EVENT_FLAGS, by: i32, turn: i32) {
    let mi = MOUSEINPUT {
        dx: by,
        mouseData: turn.cast_unsigned(),
        dwFlags: flags,
        ..Default::default()
    };
    let input = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 { mi },
    };
    assert!(
        !TOUCHED.load(SeqCst),
        "stopped: someone is using the computer"
    );
    unsafe { SendInput(&[input], size_of::<INPUT>() as i32) };
}

/// How much of one processor core a program uses in the meantime, in percent.
fn load_while(process: u32, mut act: impl FnMut()) -> f64 {
    let used = || unsafe {
        let access = PROCESS_QUERY_LIMITED_INFORMATION;
        let handle = Owned::new(OpenProcess(access, false, process).unwrap());
        let [mut made, mut ended, mut kernel, mut user] = [FILETIME::default(); 4];
        GetProcessTimes(*handle, &mut made, &mut ended, &mut kernel, &mut user).unwrap();
        let ticks = |t: FILETIME| u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime);
        ticks(kernel) + ticks(user)
    };
    let (start, before) = (Instant::now(), used());
    while start.elapsed() < Duration::from_secs(4) {
        act();
    }
    (used() - before) as f64 / 1e5 / start.elapsed().as_secs_f64() // a tick is 100 ns
}

/// Where the taxi is, once it is there.
fn taxi() -> RECT {
    until("the taxi", 5, || unsafe {
        let window = of_app(w!("WordTaxi taxi"), PCWSTR::null())?;
        let mut place = RECT::default();
        IsWindowVisible(window).as_bool().then_some(())?;
        GetWindowRect(window, &mut place).ok()?;
        Some(place)
    })
}

fn press(key: VIRTUAL_KEY, unit: u16, flags: KEYBD_EVENT_FLAGS) {
    let ki = KEYBDINPUT {
        wVk: key,
        wScan: unit,
        dwFlags: flags,
        ..Default::default()
    };
    let input = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki },
    };
    assert!(
        !TOUCHED.load(SeqCst),
        "stopped: someone is using the computer"
    );
    unsafe { SendInput(&[input], size_of::<INPUT>() as i32) };
}

/// Gives the user's mouse and window back, also when the test fails.
struct Restore(POINT, HWND);

impl Drop for Restore {
    fn drop(&mut self) {
        for key in [VK_MENU, VK_CONTROL, VK_SHIFT] {
            let ki = KEYBDINPUT {
                wVk: key,
                dwFlags: KEYEVENTF_KEYUP,
                ..Default::default()
            };
            let input = INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 { ki },
            };
            unsafe { SendInput(&[input], size_of::<INPUT>() as i32) };
        }
        if !TOUCHED.load(SeqCst) {
            unsafe {
                let _ = SetCursorPos(self.0.x, self.0.y);
                let _ = SetForegroundWindow(self.1);
            }
        }
    }
}

/// Only when nobody uses the computer. Decided once: after a refusal no other test may start either,
/// and after a yes the next one follows right away, although this has pressed keys itself by then.
fn take_over() {
    static IDLE: OnceLock<u32> = OnceLock::new();
    let idle = *IDLE.get_or_init(|| {
        let mut last = LASTINPUTINFO {
            cbSize: size_of::<LASTINPUTINFO>() as u32,
            dwTime: 0,
        };
        let idle = unsafe {
            let _ = GetLastInputInfo(&mut last);
            GetTickCount().wrapping_sub(last.dwTime) / 1000
        };
        if idle >= idle_seconds() {
            watch_for_the_user();
        }
        idle
    });
    assert!(
        idle >= idle_seconds(),
        "someone used the computer {idle} s ago"
    );
    assert!(
        !TOUCHED.load(SeqCst),
        "stopped: someone is using the computer"
    );
}

/// Starts it with the local model, for one program where this chat has a language.
fn start_app(exe: &str, chat: &str, change: impl FnOnce(&mut Settings)) -> (Job, u32) {
    let folder = std::path::PathBuf::from(std::env::var_os("WORDTAXI_FOLDER").unwrap());
    let mut settings = Settings {
        engine: Some(Engine::Local),
        apps: vec![exe.into()],
        ..Settings::default()
    };
    settings.chats.insert(chat_key(exe, chat), "Spanish".into());
    change(&mut settings);
    Files::new(folder.clone()).save_settings(&settings).unwrap();
    let here = env!("CARGO_MANIFEST_DIR");
    let app = Command::new(format!("{here}/target/release/wordtaxi.exe"))
        .env("WEBVIEW2_USER_DATA_FOLDER", folder)
        .spawn()
        .unwrap();
    APP.store(app.id(), SeqCst);
    (Job::with(HANDLE(app.as_raw_handle())).unwrap(), app.id())
}

/// The page with Discord's kind of text box, in front.
fn open_browser() -> (Screen, Job) {
    let here = env!("CARGO_MANIFEST_DIR");
    let profile = format!("{here}/target/edge-live");
    // The browser of the test before may still be closing, and holds on to its files until then.
    until("the old profile gone", 15, || {
        let _ = std::fs::remove_dir_all(&profile);
        (!std::path::Path::new(&profile).exists()).then_some(())
    });
    let url = format!("file:///{here}/../test/chat/index.html").replace('\\', "/");
    let edge = Command::new("C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe")
        .args([format!("--app={url}"), format!("--user-data-dir={profile}")])
        .args([
            "--no-first-run",
            "--window-size=640,620",
            "--window-position=200,120",
        ])
        .spawn()
        .unwrap();
    let edge = Job::with(HANDLE(edge.as_raw_handle())).unwrap();

    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.unwrap();
    let chat = until("the chat window", 15, || {
        let window =
            unsafe { FindWindowW(w!("Chrome_WidgetWin_1"), w!("Discord | @Mateo")) }.ok()?;
        title(window).starts_with("Discord").then_some(window)
    });
    let automation: IUIAutomation =
        unsafe { CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER) }.unwrap();
    let root = unsafe { automation.ElementFromHandle(chat) }.unwrap();
    let mut s = Screen {
        automation,
        chat,
        root,
    };
    go_to(chat);
    s.in_front();
    // The first browser after a while starts slowly, while the model loads too.
    let start = Instant::now();
    until("the messages", 40, || {
        // One from before the page was there stays empty.
        s.root = unsafe { s.automation.ElementFromHandle(chat) }.ok()?;
        s.find(UIA_AutomationIdPropertyId, "chat-messages-1-0")
    });
    println!("messages after {} ms", start.elapsed().as_millis());
    pause(2500); // the model loads
    (s, edge)
}

#[test]
#[ignore = "takes over the keyboard and mouse"]
fn both_shortcuts_work_with_real_keys() {
    take_over();
    let mut pointer = POINT::default();
    let _restore = unsafe {
        let _ = GetCursorPos(&mut pointer);
        Restore(pointer, GetForegroundWindow())
    };
    let _app = start_app("msedge", "@Mateo", |_| ());
    let (s, _edge) = open_browser();
    // Read a message. The text box must keep the focus.
    s.message("chat-messages-1-0");
    s.double_tap();
    let start = Instant::now();
    s.first_sign();
    println!("read: {} ({} ms)", s.reading(), start.elapsed().as_millis());
    // Say that it is in another language.
    s.click_in_bubble("Change the language");
    s.click_in_bubble("Dutch");
    s.bubble_says("the corrected language", 12, "From Dutch");
    s.message("chat-messages-1-0");
    s.double_tap();
    s.bubble_goes();

    // Translate a draft, and take it back.
    let mine = "yeah tomorrow works, same time?";
    s.write(mine);
    s.double_tap();
    let theirs = s.translated();
    println!("written: {theirs}");
    println!("bubble: {}", s.bubble_says("the bubble", 3, "to undo"));
    s.double_tap();
    s.draft_is("my own text back", 5, |d| d == format!("\"{mine}\""));

    // The pointer is still on the message. A turn of the wheel makes the shortcut about that again,
    // and once the reading is closed, it is about the draft.
    for turn in [-120, 120] {
        mouse(MOUSEEVENTF_WHEEL, 0, turn);
        pause(400);
    }
    s.double_tap();
    let reading = s.reading();
    println!("after the wheel: {reading}");
    s.draft_is("my own text", 1, |d| d == format!("\"{mine}\""));
    s.double_tap();
    s.bubble_goes();

    // Change the language with the mouse. The bubble must not end up with the focus.
    s.double_tap();
    s.bubble_says("the bubble", 12, "to undo");
    s.click_in_bubble("Change the language");
    s.click_in_bubble("Dutch");
    let dutch = s.draft_is("Dutch", 12, |d| {
        *d != theirs && !d.contains("tomorrow") && d.len() > 4
    });
    println!("changed: {dutch}");
    s.bubble_says("the bubble in Dutch", 5, "Now in Dutch");
    s.in_front();
    s.double_tap();
    s.draft_is("my own text back", 5, |d| d == format!("\"{mine}\""));

    // Keep typing while it translates: nothing is replaced.
    s.double_tap();
    s.letters("!");
    println!("interrupted: {}", s.bubble_says("the offer", 12, "Copy"));
    s.draft_is("my edited text", 3, |d| d == format!("\"{mine}!\""));

    // Move the window: the bubble goes with it.
    let place = |window: HWND| {
        let mut rect = RECT::default();
        unsafe { GetWindowRect(window, &mut rect) }.unwrap();
        rect
    };
    let before = place(s.bubble().unwrap());
    let quiet = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
    unsafe { SetWindowPos(s.chat, None, 420, 220, 0, 0, quiet) }.unwrap();
    until("the bubble beside the window", 3, || {
        let now = place(s.bubble()?);
        (now.left - before.left == 220 && now.top - before.top == 100).then_some(())
    });
    unsafe { SetWindowPos(s.chat, None, 200, 120, 0, 0, quiet) }.unwrap();

    // Go to another window: the bubble with the private text must not follow, and is back later.
    let taskbar = unsafe { FindWindowW(w!("Shell_TrayWnd"), None) }.unwrap();
    go_to(taskbar);
    s.bubble_goes();
    go_to(s.chat);
    s.in_front();
    s.bubble_says("the offer again", 3, "Copy");

    // Leave while it translates: the bubble waits for the way back.
    s.write("where are you now");
    s.double_tap();
    pause(150); // it has read the draft, but has no translation yet
    go_to(taskbar);
    pause(200); // it notices a moment later
    s.no_bubble_for(4, "another window is in front");
    go_to(s.chat);
    s.in_front();
    println!("left and back: {}", s.bubble_says("the offer", 3, "Copy"));
    s.draft_is("my own text", 3, |d| d == r#""where are you now""#);

    // Two lines: this isn't Discord's own app, where typing them could send, so they are pasted.
    let mine = r#""hello my friend\nsee you tomorrow""#;
    s.write("hello my friend\nsee you tomorrow");
    s.double_tap();
    let theirs = s.draft_is("both lines translated", 12, |d| {
        d.contains("\\n") && !d.contains("friend") && !d.contains("tomorrow")
    });
    println!("two lines: {theirs}");
    s.bubble_says("the bubble", 5, "to undo");
    s.double_tap();
    s.draft_is("both of my lines back", 5, |d| d == mine);
    // In Discord they are typed like this, which must not send.
    s.keys(&[VK_CONTROL, VK_A], 20);
    assert!(type_text("hola amigo\nnos vemos"));
    s.draft_is("two lines typed", 5, |d| d == r#""hola amigo\nnos vemos""#);

    // An impatient user may press Ctrl just then.
    s.keys(&[VK_CONTROL, VK_A], 20);
    press(VK_CONTROL, 0, KEYBD_EVENT_FLAGS(0));
    assert!(type_text("with Ctrl held"));
    press(VK_CONTROL, 0, KEYEVENTF_KEYUP);
    s.draft_is("all of it typed", 5, |d| d == r#""with Ctrl held""#);

    // Nothing was ever sent.
    until("nothing sent", 2, || s.find(UIA_NamePropertyId, "sent 0"));
}

/// Holding the key, clicking the taxi, and all of it after the settings window was open.
#[test]
#[ignore = "takes over the keyboard and mouse"]
fn a_hold_and_the_taxi_work_too() {
    take_over();
    let mut pointer = POINT::default();
    let _restore = unsafe {
        let _ = GetCursorPos(&mut pointer);
        Restore(pointer, GetForegroundWindow())
    };
    let (_app, process) = start_app("msedge", "@Mateo", |s| s.read.way = Way::Hold);
    let (s, _edge) = open_browser();

    // Its page asks Windows for the keys too, and only the last one that asked gets them.
    let tray = until("the tray icon", 5, || {
        of_app(w!("tray_icon_app"), PCWSTR::null())
    });
    let on_icon = LPARAM(WM_LBUTTONUP as isize); // what a click on it sends
    unsafe { PostMessageW(Some(tray), 6002, WPARAM(0), on_icon) }.unwrap();
    let shown = |w: &HWND| unsafe { IsWindowVisible(*w) }.as_bool();
    let settings = until("the settings window", 10, || {
        of_app(PCWSTR::null(), w!("WordTaxi")).filter(shown)
    });
    pause(1500);
    unsafe { PostMessageW(Some(settings), WM_CLOSE, WPARAM(0), LPARAM(0)) }.unwrap();
    until("the settings window gone", 5, || {
        let gone = of_app(PCWSTR::null(), w!("WordTaxi")).filter(shown);
        gone.is_none().then_some(())
    });
    go_to(s.chat);
    s.in_front();
    pause(300);

    // A double-tap is only for the user's own text now, wherever the pointer is.
    let mine = "yeah tomorrow works, same time?";
    s.write(mine);
    s.message("chat-messages-1-0");
    pause(300);
    s.double_tap();
    let theirs = s.translated();
    println!("written: {theirs}");
    s.double_tap();
    s.draft_is("my own text back", 5, |d| d == format!("\"{mine}\""));

    // Hold for the message. Letting go changes nothing.
    s.keys(&[VK_CONTROL], 900);
    println!("held: {}", s.reading());
    pause(500);
    s.bubble_says("the reading, still there", 1, "Copy translation");
    s.draft_is("my own text", 1, |d| d == format!("\"{mine}\""));

    // Held for Ctrl+C after all: a reading that is there goes away, and one on its way never comes.
    s.stop_reading();
    s.message("chat-messages-1-0");
    s.copy_after(|| drop(s.reading()));
    s.bubble_goes();
    s.copy_after(|| pause(600)); // it counts after 500
    s.bubble_goes();
    s.no_bubble_for(4, "the hold was for Ctrl+C");
    s.draft_is("my own text", 1, |d| d == format!("\"{mine}\""));

    // The taxi beside a message.
    s.message("chat-Sam");
    s.bubble_goes();
    s.message("chat-messages-1-0");
    let start = Instant::now();
    let place = taxi();
    println!("taxi after {} ms", start.elapsed().as_millis());
    click(place);
    let reading = s.reading();
    println!("taxi on the message: {reading}");
    s.in_front(); // it must not take the focus

    // And on the text box, once they type.
    s.stop_reading();
    s.write("where are you now");
    let text_box = s.find(UIA_NamePropertyId, "Message @Mateo").unwrap();
    let text_box = unsafe { text_box.CurrentBoundingRectangle() }.unwrap();
    let place = until("the taxi on the text box", 5, || {
        let place = taxi();
        (place.right == text_box.right && place.top < text_box.top).then_some(place)
    });
    click(place);
    let theirs = s.draft_is("the translation", 12, |d| !d.contains("where"));
    println!("taxi on the text box: {theirs}");
    s.bubble_says("the bubble", 3, "to undo");
    s.in_front();
    until("nothing sent", 2, || s.find(UIA_NamePropertyId, "sent 0"));

    // Every move of the mouse wakes the app. That must not cost much.
    s.message("chat-messages-1-0");
    say_load(process);
}

fn say_load(process: u32) {
    let still = load_while(process, || pause(100));
    let mut moves = 0;
    let moving = load_while(process, || {
        let there = moves / 50 % 2 == 0;
        mouse(MOUSEEVENTF_MOVE, if there { 2 } else { -2 }, 0);
        moves += 1;
        std::thread::sleep(Duration::from_millis(1));
    });
    let each = moves / 4;
    println!("load: {still:.1}% at rest, {moving:.1}% of a core with {each} mouse moves a second");
}

/// With both shortcuts off, the keys aren't watched and the taxi does it all.
#[test]
#[ignore = "takes over the keyboard and mouse"]
fn the_taxi_is_enough() {
    take_over();
    let mut pointer = POINT::default();
    let _restore = unsafe {
        let _ = GetCursorPos(&mut pointer);
        Restore(pointer, GetForegroundWindow())
    };
    let (_app, process) = start_app("msedge", "@Mateo", |s| {
        (s.read.way, s.write.way) = (Way::Off, Way::Off);
    });
    let (s, _edge) = open_browser();
    s.message("chat-messages-1-0");
    s.double_tap();
    s.no_bubble_for(2, "the shortcut is off");
    click(taxi());
    println!("taxi on the message: {}", s.reading());

    // And on the text box, once they type.
    s.stop_reading();
    let mine = "where are you now";
    s.write(mine);
    let text_box = s.find(UIA_NamePropertyId, "Message @Mateo").unwrap();
    let text_box = unsafe { text_box.CurrentBoundingRectangle() }.unwrap();
    let on_box = || {
        until("the taxi on the text box", 5, || {
            let place = taxi();
            (place.right == text_box.right && place.top < text_box.top).then_some(place)
        })
    };
    click(on_box());
    let theirs = s.draft_is("the translation", 12, |d| !d.contains("where"));
    println!("taxi on the text box: {theirs}");
    s.click_in_bubble("Undo");
    s.draft_is("my own text back", 5, |d| d == format!("\"{mine}\""));
    s.in_front();
    s.message("chat-messages-1-0");
    say_load(process);
    until("nothing sent", 2, || s.find(UIA_NamePropertyId, "sent 0"));
}

/// Nothing can be typed while Ctrl is down, so undoing waits until the user lets go.
#[test]
#[ignore = "takes over the keyboard and mouse"]
fn a_hold_undoes_too() {
    take_over();
    let mut pointer = POINT::default();
    let _restore = unsafe {
        let _ = GetCursorPos(&mut pointer);
        Restore(pointer, GetForegroundWindow())
    };
    let _app = start_app("msedge", "@Mateo", |s| s.write.way = Way::Hold);
    let (s, _edge) = open_browser();
    let mine = "yeah tomorrow works, same time?";
    s.write(mine);
    s.keys(&[VK_CONTROL], 900);
    let theirs = s.translated();
    println!("written: {theirs}");
    s.bubble_says("the bubble", 3, "to undo");
    let still_theirs = || drop(s.draft_is("still the translation", 1, |d| d == theirs));

    // Held for Ctrl+C after all.
    s.copy_after(|| pause(1000));
    pause(1500);
    still_theirs();

    // For longer than the app would wait right before typing.
    press(VK_CONTROL, 0, KEYBD_EVENT_FLAGS(0));
    pause(3000);
    still_theirs();
    press(VK_CONTROL, 0, KEYEVENTF_KEYUP);
    s.draft_is("my own text back", 5, |d| d == format!("\"{mine}\""));
    until("nothing sent", 2, || s.find(UIA_NamePropertyId, "sent 0"));
}

/// Both shortcuts in a window that shows Windows nothing but a picture.
#[test]
#[ignore = "takes over the keyboard and mouse"]
fn both_shortcuts_work_where_the_text_is_hidden() {
    take_over();
    let mut pointer = POINT::default();
    let _restore = unsafe {
        let _ = GetCursorPos(&mut pointer);
        Restore(pointer, GetForegroundWindow())
    };
    // Whatever happens below, this puts the user's clipboard back at the end.
    let mut clipboard = Borrowed::new().expect("a clipboard that can be put back");
    assert!(clipboard.put("what the user had copied"));

    let _app = start_app("python3", "Gajim", |_| ());
    let here = env!("CARGO_MANIFEST_DIR");
    let log = std::env::temp_dir().join(format!("wordtaxi-live-{}.log", std::process::id()));
    println!("what is in its text box: {}", log.display()); // stays there after a failure
    let gtk = Command::new(std::env::var_os("GTK_PYTHON").expect("GTK_PYTHON"))
        .arg(format!("{here}/../test/gtk/chat.py"))
        .arg(&log)
        .spawn()
        .unwrap();
    let _gtk = Job::with(HANDLE(gtk.as_raw_handle())).unwrap();
    let lines = || -> Vec<String> {
        let all = std::fs::read_to_string(&log).unwrap_or_default();
        all.lines().map(String::from).collect()
    };
    let last = |start: &str| {
        let lines = lines();
        lines
            .iter()
            .rev()
            .find_map(|l| l.strip_prefix(start).map(String::from))
    };
    let holds = |what: &str, seconds: u64, test: &dyn Fn(&str) -> bool| {
        until(what, seconds, || last("text ").filter(|t| test(t)))
    };
    until("the text box", 20, || {
        lines().contains(&"ready".into()).then_some(())
    });

    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.unwrap();
    // By its process: the user's own Gajim has the same title.
    let chat = until("the chat window", 15, || {
        let mut window = HWND::default();
        loop {
            window = unsafe { FindWindowExW(None, Some(window), None, w!("Gajim")) }.ok()?;
            if process_of(window) == gtk.id() && unsafe { IsWindowVisible(window) }.as_bool() {
                return Some(window);
            }
        }
    });
    let automation: IUIAutomation =
        unsafe { CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER) }.unwrap();
    let root = unsafe { automation.ElementFromHandle(chat) }.unwrap();
    let s = Screen {
        automation,
        chat,
        root,
    };
    go_to(chat);
    s.in_front();
    pause(3000); // the model loads
    let write = |text: &str| {
        s.letters(text);
        holds(text, 5, &|t| t.ends_with(&text.replace('\n', "\\n")))
    };

    // Translate a draft, and take it back.
    let mine = write("yeah tomorrow works, same time?");
    s.double_tap();
    let theirs = holds("the translation", 12, &|t| {
        !t.contains("tomorrow") && t.len() > 4
    });
    println!("written: {theirs}");
    s.bubble_says("the bubble", 3, "to undo");
    pause(1000); // our own keys must not make it go away
    s.bubble_says("the bubble, still there", 1, "to undo");
    s.double_tap();
    holds("my own text back", 5, &|t| t == mine);

    // Keep typing while it translates: nothing is replaced, and nothing typed gets lost.
    pause(500);
    s.double_tap();
    pause(350); // by then it has copied the draft
    s.letters("!");
    println!("interrupted: {}", s.bubble_says("the offer", 12, "Copy"));
    let edited = format!("{mine}!");
    holds("my edited text", 3, &|t| t == edited);

    // Two lines.
    s.keys(&[VK_CONTROL, VK_A], 20);
    write("hello my friend\nsee you tomorrow");
    s.double_tap();
    let theirs = holds("two lines translated", 12, &|t| {
        t.contains("\\n") && !t.contains("friend") && !t.contains("tomorrow")
    });
    println!("two lines: {theirs}");
    s.bubble_says("the bubble", 3, "to undo");
    // As long as that is there, the shortcut undoes, wherever the pointer is.
    s.double_tap();
    holds("both of my lines back", 5, &|t| {
        t == "hello my friend\\nsee you tomorrow"
    });
    s.bubble_goes();
    pause(500);

    // Read a message off the screen.
    let place = last("message ").expect("where the message is");
    let (x, y) = place.split_once(' ').unwrap();
    let mut point = POINT {
        x: x.parse().unwrap(),
        y: y.parse().unwrap(),
    };
    unsafe {
        assert!(windows::Win32::Graphics::Gdi::ClientToScreen(chat, &mut point).as_bool());
        SetCursorPos(point.x, point.y).unwrap();
    }
    pause(200);
    s.double_tap();
    let start = Instant::now();
    s.first_sign();
    println!(
        "read: {} ({} ms)",
        s.bubble_says("the reading", 12, "About text from your screen"),
        start.elapsed().as_millis()
    );
    pause(1000);
    s.bubble_says("the reading, still there", 1, "About text from your screen");

    assert!(!lines().contains(&"sent".into()), "something was sent");
    let copied = || arboard::Clipboard::new().ok()?.get_text().ok();
    assert_eq!(copied().as_deref(), Some("what the user had copied"));
    s.click_in_bubble("Copy translation");
    until("the copied translation", 3, || {
        copied().filter(|t| t.contains("fight"))
    });
    clipboard.put("ours again"); // so that it puts the user's own back
    drop(clipboard);
    let _ = std::fs::remove_file(&log);
}
