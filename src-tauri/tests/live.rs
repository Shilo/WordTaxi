//! The finished app with real key presses, in a real browser window on the visible desktop.
//!
//! It takes over the keyboard and mouse for about half a minute, so it only starts when nobody has
//! touched the computer for a while, and stops at the first real key, click or mouse move.
//! Needs Edge, `npm run build:chat`, `npx tauri build --no-bundle`, and a folder with the local model in
//! WORDTAXI_FOLDER. Run with `cargo test --test live -- --ignored --nocapture`.

use std::{
    os::windows::io::AsRawHandle,
    process::Command,
    sync::atomic::{AtomicBool, Ordering::SeqCst},
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::{HANDLE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        System::{
            Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx},
            SystemInformation::GetTickCount,
        },
        UI::{Accessibility::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::{BSTR, HSTRING, w},
};
use wordtaxi::{
    job::Job,
    keys::type_text,
    store::{Files, Settings, chat_key},
    translate::Engine,
    uia::title,
};

static TOUCHED: AtomicBool = AtomicBool::new(false);
const IDLE_SECONDS: u32 = 240;

/// Notices real input. Ours carries the "injected" mark.
fn watch_for_the_user() {
    extern "system" fn key(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
        let event = unsafe { &*(l.0 as *const KBDLLHOOKSTRUCT) };
        if code >= 0 && !event.flags.contains(LLKHF_INJECTED) {
            TOUCHED.store(true, SeqCst);
        }
        unsafe { CallNextHookEx(None, code, w, l) }
    }
    extern "system" fn mouse(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
        let event = unsafe { &*(l.0 as *const MSLLHOOKSTRUCT) };
        if code >= 0 && event.flags & LLMHF_INJECTED == 0 {
            TOUCHED.store(true, SeqCst);
        }
        unsafe { CallNextHookEx(None, code, w, l) }
    }
    std::thread::spawn(|| unsafe {
        SetWindowsHookExW(WH_KEYBOARD_LL, Some(key), None, 0).unwrap();
        SetWindowsHookExW(WH_MOUSE_LL, Some(mouse), None, 0).unwrap();
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {}
    });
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

/// What is on the screen, for when something doesn't happen.
fn scene() -> String {
    unsafe {
        let (mut pointer, mut place) = (POINT::default(), RECT::default());
        let _ = GetCursorPos(&mut pointer);
        let under = title(GetAncestor(WindowFromPoint(pointer), GA_ROOT));
        let front = title(GetForegroundWindow());
        let mut text = format!("in front: {front:?}, pointer {pointer:?} over {under:?}");
        let Ok(bubble) = FindWindowW(None, w!("WordTaxi bubble")) else {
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

    fn write(&self, text: &str) {
        self.in_front();
        self.keys(&[VK_CONTROL, VK_A], 20);
        for unit in text.encode_utf16() {
            if unit == u16::from(b'\n') {
                self.keys(&[VK_SHIFT, VK_RETURN], 10);
                continue;
            }
            press(VIRTUAL_KEY(0), unit, KEYEVENTF_UNICODE);
            press(VIRTUAL_KEY(0), unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP);
        }
        let expected = format!("\"{}\"", text.replace('\n', "\\n"));
        self.draft_is(text, 5, |d| d == expected);
    }

    fn bubble(&self) -> Option<HWND> {
        let name = HSTRING::from("WordTaxi bubble");
        let window = unsafe { FindWindowW(None, &name) }.ok()?;
        unsafe { IsWindowVisible(window) }
            .as_bool()
            .then_some(window)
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

    fn click_in_bubble(&self, name: &str) {
        let rect = until(name, 5, || unsafe {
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
        });
        point_at(rect);
        pause(60);
        for flags in [MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP] {
            let input = INPUT {
                r#type: INPUT_MOUSE,
                Anonymous: INPUT_0 {
                    mi: MOUSEINPUT {
                        dwFlags: flags,
                        ..Default::default()
                    },
                },
            };
            unsafe { SendInput(&[input], size_of::<INPUT>() as i32) };
            std::thread::sleep(Duration::from_millis(30));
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
        unsafe {
            if !TOUCHED.load(SeqCst) {
                let _ = SetCursorPos(self.0.x, self.0.y);
            }
            let _ = SetForegroundWindow(self.1);
        }
    }
}

#[test]
#[ignore = "takes over the keyboard and mouse"]
fn both_shortcuts_work_with_real_keys() {
    let mut last = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    let idle = unsafe {
        let _ = GetLastInputInfo(&mut last);
        GetTickCount().wrapping_sub(last.dwTime) / 1000
    };
    assert!(
        idle >= IDLE_SECONDS,
        "someone used the computer {idle} s ago"
    );

    let folder = std::path::PathBuf::from(std::env::var_os("WORDTAXI_FOLDER").unwrap());
    let mut settings = Settings {
        engine: Some(Engine::Local),
        apps: vec!["msedge".into()],
        ..Settings::default()
    };
    settings
        .chats
        .insert(chat_key("msedge", "@Mateo"), "Spanish".into());
    Files::new(folder).save_settings(&settings).unwrap();

    let mut pointer = POINT::default();
    let _restore = unsafe {
        let _ = GetCursorPos(&mut pointer);
        Restore(pointer, GetForegroundWindow())
    };
    watch_for_the_user();
    let here = env!("CARGO_MANIFEST_DIR");
    let app = Command::new(format!("{here}/target/release/wordtaxi.exe"))
        .spawn()
        .unwrap();
    let _app = Job::with(HANDLE(app.as_raw_handle())).unwrap();
    let profile = format!("{here}/target/edge-live");
    let _ = std::fs::remove_dir_all(&profile);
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
    let _edge = Job::with(HANDLE(edge.as_raw_handle())).unwrap();

    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.unwrap();
    let chat = until("the chat window", 15, || {
        let window =
            unsafe { FindWindowW(w!("Chrome_WidgetWin_1"), w!("Discord | @Mateo")) }.ok()?;
        title(window).starts_with("Discord").then_some(window)
    });
    let automation: IUIAutomation =
        unsafe { CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER) }.unwrap();
    let root = unsafe { automation.ElementFromHandle(chat) }.unwrap();
    let s = Screen {
        automation,
        chat,
        root,
    };
    let _ = unsafe { SetForegroundWindow(chat) };
    s.in_front();
    until("the messages", 15, || {
        s.find(UIA_AutomationIdPropertyId, "chat-messages-1-0")
    });
    pause(2500); // the model loads

    let (alt_w, alt_t) = ([VK_MENU, VK_W], [VK_MENU, VK_T]);

    // Read a message. The text box must keep the focus.
    s.message("chat-messages-1-0");
    s.keys(&alt_w, 60);
    let start = Instant::now();
    println!(
        "read: {} ({} ms)",
        s.bubble_says("the reading", 12, "English"),
        start.elapsed().as_millis()
    );
    s.keys(&alt_w, 60);
    until("the bubble gone", 3, || s.bubble().is_none().then_some(()));

    // Translate a draft, with the keys held a while, and take it back.
    let mine = "yeah tomorrow works, same time?";
    s.write(mine);
    s.keys(&alt_t, 700);
    let theirs = s.draft_is("the translation", 12, |d| {
        !d.contains("tomorrow") && d.len() > 4
    });
    println!("written: {theirs}");
    println!(
        "bubble: {}",
        s.bubble_says("the bubble", 3, "puts your text back")
    );
    s.keys(&alt_t, 60);
    s.draft_is("my own text back", 5, |d| d == format!("\"{mine}\""));

    // Change the language with the mouse. The bubble must not end up with the focus.
    s.keys(&alt_t, 60);
    s.bubble_says("the bubble", 12, "puts your text back");
    s.click_in_bubble("Change the language");
    s.click_in_bubble("German");
    let german = s.draft_is("German", 12, |d| {
        *d != theirs && !d.contains("tomorrow") && d.len() > 4
    });
    println!("changed: {german}");
    s.in_front();
    s.keys(&alt_t, 60);
    s.draft_is("my own text back", 5, |d| d == format!("\"{mine}\""));

    // Keep typing while it translates: nothing is replaced.
    s.keys(&alt_t, 20);
    press(VIRTUAL_KEY(0), b'!'.into(), KEYEVENTF_UNICODE);
    press(
        VIRTUAL_KEY(0),
        b'!'.into(),
        KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
    );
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
    let _ = unsafe { SetForegroundWindow(taskbar) };
    until("the bubble gone", 3, || s.bubble().is_none().then_some(()));
    let _ = unsafe { SetForegroundWindow(s.chat) };
    s.in_front();
    s.bubble_says("the offer again", 3, "Copy");

    // Leave while it translates: the bubble waits for the way back.
    s.write("where are you now");
    s.keys(&alt_t, 20);
    let _ = unsafe { SetForegroundWindow(taskbar) };
    let end = Instant::now() + Duration::from_secs(4);
    until("no bubble elsewhere", 6, || {
        assert!(s.bubble().is_none(), "a bubble over another window");
        (Instant::now() > end).then_some(())
    });
    let _ = unsafe { SetForegroundWindow(s.chat) };
    s.in_front();
    println!("left and back: {}", s.bubble_says("the offer", 3, "Copy"));
    s.draft_is("my own text", 3, |d| d == r#""where are you now""#);

    // Two lines: this isn't Discord's own app, where typing them could send, so they are pasted.
    let mine = r#""hello my friend\nsee you tomorrow""#;
    s.write("hello my friend\nsee you tomorrow");
    s.keys(&alt_t, 60);
    let theirs = s.draft_is("both lines translated", 12, |d| {
        d.contains("\\n") && !d.contains("friend") && !d.contains("tomorrow")
    });
    println!("two lines: {theirs}");
    s.keys(&alt_t, 60);
    s.draft_is("both of my lines back", 5, |d| d == mine);
    // In Discord they are typed like this, which must not send.
    s.keys(&[VK_CONTROL, VK_A], 20);
    assert!(type_text("hola amigo\nnos vemos"));
    s.draft_is("two lines typed", 5, |d| d == r#""hola amigo\nnos vemos""#);

    // Nothing was ever sent.
    until("nothing sent", 2, || s.find(UIA_NamePropertyId, "sent 0"));
}
