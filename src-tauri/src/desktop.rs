//! What the two shortcuts do. One thread watches which app is in front, reads and types, and
//! decides what the bubble shows.

use crate::{
    App,
    clipboard::Borrowed,
    draft,
    keys::{self, Press, Shortcut},
    languages, screen,
    store::chat_key,
    translate::{self, Direction, Failure, Translation},
    uia::{Blocked, Draft, DraftError, Found, ReadError, Uia, same_rect},
    windows_list::{exe_of, is_discord, is_terminal, process_of},
};
use serde::Serialize;
use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard, mpsc},
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter};
use windows::Win32::{
    Foundation::{HWND, LPARAM, POINT, RECT, WPARAM},
    Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromRect},
    System::Threading::GetCurrentThreadId,
    UI::{
        Accessibility::{HWINEVENTHOOK, SetWinEventHook},
        HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
        Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey},
        WindowsAndMessaging::*,
    },
};

const READ: i32 = 1;
const WRITE: i32 = 2;
const WAKE: u32 = WM_APP;
const FRONT: u32 = WM_APP + 1;
/// Longer than any chat message. Keeps a wrong paste from being sent anywhere.
const LONGEST: usize = 4000;

pub enum Event {
    Translated(u64, Result<Translation, Failure>),
    /// The user picked a language in the bubble.
    Pick(String),
    Copy,
    Close,
    /// The bubble has drawn its content and needs this much room.
    Fit {
        number: u64,
        width: f64,
        height: f64,
    },
    SettingsChanged,
}

/// What the bubble shows.
#[derive(Debug, Clone, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
enum Bubble {
    Working,
    Read {
        from: Option<&'static str>,
        to: String,
        text: String,
        /// Read off the screen, so a letter may be wrong.
        seen: bool,
    },
    /// The message is already in the user's language.
    Same {
        to: String,
    },
    Ask {
        chat: String,
        /// The app doesn't say which chat is open, so the answer is for all of them.
        whole_app: bool,
        first: Vec<String>,
    },
    Written {
        from: String,
        to: String,
        original: String,
        shortcut: String,
    },
    /// The translation (or the user's own text) with a Copy button, when typing it wasn't safe.
    Offer {
        why: &'static str,
        /// It is the user's own text.
        mine: bool,
        text: String,
    },
    Note {
        code: &'static str,
        detail: String,
        /// The settings window can fix it.
        fix: bool,
    },
}

#[derive(Serialize, Clone)]
struct Numbered {
    number: u64,
    #[serde(flatten)]
    bubble: Bubble,
}

/// Sends events to the desktop thread.
#[derive(Clone)]
pub struct Desktop {
    events: mpsc::Sender<Event>,
    thread: u32,
}

impl Desktop {
    pub fn start(app: Arc<App>, handle: AppHandle, bubble: HWND) -> Result<Self, String> {
        let bubble = bubble.0 as isize; // a window handle can go to another thread, its Rust type can't
        let (events, inbox) = mpsc::channel();
        let (started, result) = mpsc::channel();
        std::thread::spawn(move || {
            let desktop = Self {
                events,
                thread: unsafe { GetCurrentThreadId() },
            };
            match Worker::new(app, handle, desktop.clone(), HWND(bubble as _)) {
                Ok(mut worker) => {
                    let _ = started.send(Ok(desktop));
                    worker.run(&inbox);
                }
                Err(e) => drop(started.send(Err(e))),
            }
        });
        result.recv().map_err(|e| e.to_string())?
    }

    pub fn send(&self, event: Event) {
        let _ = self.events.send(event);
        let _ = unsafe { PostThreadMessageW(self.thread, WAKE, WPARAM(0), LPARAM(0)) };
    }
}

/// The shortcuts this app has at the moment. Locked while any are taken, given back or tried.
static HELD: Mutex<Vec<Shortcut>> = Mutex::new(Vec::new());

fn held() -> MutexGuard<'static, Vec<Shortcut>> {
    HELD.lock().unwrap_or_else(|e| e.into_inner())
}

/// Whether another program has this shortcut.
pub fn is_taken(shortcut: Shortcut) -> bool {
    let held = held();
    if held.contains(&shortcut) {
        return false;
    }
    unsafe {
        let free = RegisterHotKey(None, 9, shortcut.modifiers, shortcut.key).is_ok();
        if free {
            let _ = UnregisterHotKey(None, 9);
        }
        !free
    }
}

struct Front {
    window: HWND,
    exe: String,
}

/// A translation on its way.
struct Waiting {
    since: Instant,
    task: Task,
}

enum Task {
    Read { found: Found, chat: String },
    Write(Write),
}

/// A draft to translate. `original` is what the user wrote, which differs from the text in the box
/// when they pick another language for a draft that is already translated.
#[derive(Clone)]
struct Write {
    draft: Draft,
    original: String,
    to: String,
}

enum Shown {
    Read(Found),
    Ask(Write),
    /// The draft is translated. Holds what the text box should contain and how to go back.
    Written(Write),
    /// Belongs to the window with the draft, and waits out of sight while the user is elsewhere.
    Offer {
        draft: Draft,
        text: String,
    },
    Working,
    /// Until when. One with a button has no end.
    Note(Option<Instant>),
}

struct Worker {
    app: Arc<App>,
    handle: AppHandle,
    desktop: Desktop,
    uia: Uia,
    window: HWND,
    front: Option<Front>,
    shortcuts: Option<(Shortcut, Shortcut)>,
    /// Counts translations, so that a late answer to an old question is ignored.
    job: u64,
    waiting: Option<Waiting>,
    shown: Option<Shown>,
    undo: Option<Write>,
    /// The language last read in each chat, offered first when the user replies there.
    read: HashMap<String, String>,
    number: u64,
    anchor: RECT,
    above: bool,
    /// What the page needs for the bubble, before the screen's scale.
    size: (f64, f64),
    checked: Instant,
    /// The last input, and where the pointer was then. See `touched`.
    input: (u32, POINT),
}

impl Worker {
    fn new(
        app: Arc<App>,
        handle: AppHandle,
        desktop: Desktop,
        window: HWND,
    ) -> Result<Self, String> {
        let hook = unsafe {
            SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                None,
                Some(front_changed),
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            )
        };
        if hook.is_invalid() {
            return Err("Windows doesn't say which app is in front.".into());
        }
        Ok(Self {
            uia: Uia::new().map_err(|e| e.to_string())?,
            app,
            handle,
            desktop,
            window,
            front: None,
            shortcuts: None,
            job: 0,
            waiting: None,
            shown: None,
            undo: None,
            read: HashMap::new(),
            number: 0,
            anchor: RECT::default(),
            above: false,
            size: (0.0, 0.0),
            checked: Instant::now(),
            input: Default::default(),
        })
    }

    fn run(&mut self, inbox: &mpsc::Receiver<Event>) {
        self.look_at_front();
        loop {
            let busy = self.waiting.is_some() || self.shown.is_some();
            // While the shortcuts are taken, look now and then whether they still should be.
            let limit = match (busy, self.shortcuts) {
                (true, _) => 100,
                (false, Some(_)) => 1000,
                (false, None) => u32::MAX,
            };
            unsafe { MsgWaitForMultipleObjects(None, false, limit, QS_ALLINPUT) };
            let mut message = MSG::default();
            while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
                match message.message {
                    WM_QUIT => return,
                    WM_HOTKEY => {
                        self.look_at_front();
                        if self.front.is_some() {
                            keys::keep_menu_closed();
                            let reads = message.wParam.0 as i32 == READ;
                            if reads {
                                self.press_read()
                            } else {
                                self.press_write()
                            }
                        }
                    }
                    FRONT => self.look_at_front(),
                    _ => drop(unsafe { DispatchMessageW(&message) }),
                }
            }
            while let Ok(event) = inbox.try_recv() {
                self.handle(event);
            }
            if self.shortcuts.is_some() {
                self.look_at_front();
            }
            self.watch();
        }
    }

    fn handle(&mut self, event: Event) {
        match event {
            Event::Translated(job, result) if job == self.job => {
                let Some(waiting) = self.waiting.take() else {
                    return;
                };
                // It may show whether the translator works.
                let _ = self.handle.emit_to("settings", "changed", ());
                match (waiting.task, result) {
                    (Task::Read { found, chat }, Ok(t)) => self.show_reading(found, &chat, t),
                    (Task::Write(write), Ok(t)) => self.write(write, &t.text),
                    // They left, and find their draft as it was.
                    (Task::Write(w), Err(_)) if !self.is_front(w.draft.window) => {}
                    (_, Err(failure)) => self.note(failure.code, failure.detail),
                }
            }
            Event::Translated(..) => {}
            Event::Pick(language) => self.pick(language),
            Event::Copy => {
                if let Some(Shown::Offer { text, .. }) = &self.shown {
                    let text = text.clone();
                    match arboard::Clipboard::new().and_then(|mut c| c.set_text(text)) {
                        Ok(()) => self.hide(),
                        Err(e) => self.note("copy", e.to_string()),
                    }
                }
            }
            Event::Close => {
                self.waiting = None;
                self.hide();
            }
            Event::Fit {
                number,
                width,
                height,
            } => {
                if number == self.number && self.shown.is_some() {
                    self.size = (width, height);
                    self.place();
                }
            }
            Event::SettingsChanged => {
                self.release();
                self.look_at_front();
            }
        }
    }

    // ---- Which app is in front ----

    fn look_at_front(&mut self) {
        let window = unsafe { GetForegroundWindow() };
        if window == self.window || window.is_invalid() {
            return; // a click on the bubble: the user is still in the chat app
        }
        let new = !self.is_front(window);
        if new {
            self.leave();
        }
        let exe = exe_of(process_of(window));
        if !self.app.settings().covers(&exe) {
            self.release();
            self.front = None;
            return;
        }
        self.take_shortcuts();
        self.front = Some(Front { window, exe });
        if new {
            self.uia.wake(window);
            if let Some(Shown::Offer { draft, .. }) = &self.shown
                && draft.window == window
            {
                self.place();
            }
        }
    }

    fn is_front(&self, window: HWND) -> bool {
        self.front.as_ref().is_some_and(|f| f.window == window)
    }

    /// The bubble holds private text, so it must not stay over the window the user went to, which
    /// they may be showing to others. A draft goes on being translated, for when they come back.
    fn leave(&mut self) {
        let reading = |w: &Waiting| matches!(w.task, Task::Read { .. });
        if self.waiting.as_ref().is_some_and(reading) {
            self.waiting = None;
        }
        if matches!(self.shown, Some(Shown::Offer { .. })) {
            let _ = unsafe { ShowWindow(self.window, SW_HIDE) };
        } else {
            self.hide();
        }
    }

    fn take_shortcuts(&mut self) {
        if self.shortcuts.is_some() {
            return;
        }
        let settings = self.app.settings();
        let parsed =
            Shortcut::parse(&settings.read_shortcut).zip(Shortcut::parse(&settings.write_shortcut));
        if let Some((read, write)) = parsed {
            // The settings window tells the user when another program already has one of them.
            let mut held = held();
            for (id, s) in [(READ, read), (WRITE, write)] {
                if unsafe { RegisterHotKey(None, id, s.modifiers, s.key) }.is_ok() {
                    held.push(s);
                }
            }
            self.shortcuts = Some((read, write));
        }
    }

    fn release(&mut self) {
        if self.shortcuts.take().is_some() {
            let mut held = held();
            held.clear();
            unsafe {
                let _ = UnregisterHotKey(None, READ);
                let _ = UnregisterHotKey(None, WRITE);
            }
        }
    }

    fn chat_key(&self, chat: &str) -> String {
        chat_key(self.front.as_ref().map_or("", |f| &f.exe), chat)
    }

    // ---- Reading ----

    fn press_read(&mut self) {
        let mut pointer = POINT::default();
        let _ = unsafe { GetCursorPos(&mut pointer) };
        if let Some(Shown::Read(found)) = &self.shown
            && inside(found.rect, pointer, 0)
        {
            self.hide();
            return;
        }
        self.hide();
        self.waiting = None;
        self.aim(
            RECT {
                left: pointer.x,
                top: pointer.y,
                right: pointer.x,
                bottom: pointer.y + 20,
            },
            false,
        );
        let Some(window) = self.front.as_ref().map(|f| f.window) else {
            return;
        };
        let mut found = self.uia.message_in(window, pointer);
        if matches!(found, Err(ReadError::NoMessage)) {
            found = self.read_picture(window, pointer);
        }
        let found = match found {
            Ok(found) => found,
            Err(ReadError::NoMessage) => return self.note("nomessage", String::new()),
            Err(ReadError::NoText) => return self.note("notext", String::new()),
        };
        if found.text.chars().count() > LONGEST {
            return self.note("long", String::new());
        }
        self.aim(found.rect, false);
        let chat = self.chat_key(&draft::chat_name(&crate::uia::title(window)));
        let text = found.text.clone();
        let to = self.app.settings().my_language.clone();
        self.ask(Task::Read { found, chat }, text, to, Direction::Theirs);
    }

    /// For apps that don't show Windows their text: what the user has selected, or else the message
    /// that is on the screen there.
    fn read_picture(&mut self, window: HWND, point: POINT) -> Result<Found, ReadError> {
        let exe = self.front.as_ref().map_or("", |f| &f.exe);
        if is_discord(exe) {
            return Err(ReadError::NoMessage); // it does show its text, so there is no message here
        }
        let seen = screen::message_at(window, point);
        let mut selected = None;
        if !is_terminal(exe)
            && self.uia.shows_nothing(window)
            && let Some((shortcut, _)) = self.shortcuts
            && keys::wait_released(shortcut, Duration::from_secs(2))
            && unsafe { GetForegroundWindow() } == window
            && let Some(mut clipboard) = Borrowed::new()
        {
            let limit = Duration::from_millis(150);
            selected = clipboard
                .copied(limit, || keys::press_keys(Press::CopySelected))
                .map(|raw| draft::visible(&raw))
                .filter(|text| !text.trim().is_empty());
        }
        self.settle();
        let here = RECT {
            left: point.x - 40,
            top: point.y - 10,
            right: point.x + 40,
            bottom: point.y + 10,
        };
        let rect = seen.as_ref().map_or(here, |(_, rect)| *rect);
        let off_screen = selected.is_none();
        let text = selected.or(seen.map(|(text, _)| text));
        Ok(Found {
            off_screen,
            text: text.ok_or(ReadError::NoMessage)?,
            rect,
            element: None,
        })
    }

    fn show_reading(&mut self, found: Found, chat: &str, translation: Translation) {
        if self.uia.moved(&found) || (found.element.is_none() && self.touched()) {
            return self.hide(); // scrolled away: a bubble would point at another message
        }
        let to = self.app.settings().my_language.clone();
        let same = translation.from == Some(to.as_str()) || translation.text == found.text;
        let bubble = if same {
            Bubble::Same { to }
        } else {
            if let Some(from) = translation.from {
                self.read.insert(chat.to_string(), from.to_string());
            }
            Bubble::Read {
                from: translation.from,
                to,
                text: translation.text,
                seen: found.off_screen,
            }
        };
        self.show(Shown::Read(found), bubble);
    }

    // ---- Writing ----

    fn press_write(&mut self) {
        self.waiting = None;
        self.hide();
        let mut pointer = POINT::default();
        let _ = unsafe { GetCursorPos(&mut pointer) };
        self.aim(
            RECT {
                left: pointer.x,
                top: pointer.y,
                right: pointer.x,
                bottom: pointer.y + 20,
            },
            true,
        );
        let Some(window) = self.front.as_ref().map(|f| f.window) else {
            return;
        };
        let mut now = self.uia.draft(window);
        if matches!(now, Err(DraftError::Hidden))
            && let Some((_, shortcut)) = self.shortcuts
            && keys::wait_released(shortcut, Duration::from_secs(2))
        {
            now = self.uia.hidden_draft(window, keys::press_keys);
        }
        let now = match now {
            Ok(draft) => draft,
            Err(DraftError::NoTextBox | DraftError::Hidden) => {
                return self.note("notextbox", String::new());
            }
            Err(DraftError::NothingCopied) => return self.note("nothingcopied", String::new()),
            Err(DraftError::Clipboard) => return self.note("clipboard", String::new()),
            Err(DraftError::Empty) => return self.note("nodraft", String::new()),
            Err(DraftError::Composing) => return self.note("composing", String::new()),
        };
        self.aim(now.rect, true);
        if let Some(undo) = self.undo.clone()
            && self.uia.same_box(&undo.draft, &now)
            && undo.draft.text == now.text
        {
            match self.put(&now, &undo.original) {
                Ok(()) => self.undo = None,
                // Still there for another try, as long as the text in the box stays the same.
                Err(why) => self.offer(why, now, true, undo.original),
            }
            return;
        }
        if now.text.chars().count() > LONGEST {
            return self.note("long", String::new());
        }
        let known = self
            .app
            .settings()
            .chats
            .get(&self.chat_key(&now.chat))
            .cloned();
        let write = Write {
            original: now.text.clone(),
            to: known.clone().unwrap_or_default(),
            draft: now,
        };
        match known {
            Some(_) => self.translate(write),
            None => self.ask_language(write),
        }
    }

    fn ask_language(&mut self, write: Write) {
        let settings = self.app.settings();
        let mine = &settings.my_language;
        // First the language last read here, then the ones used in other chats, then common ones.
        let mut first: Vec<String> = Vec::new();
        let read = self.read.get(&self.chat_key(&write.draft.chat)).cloned();
        let mut used: Vec<_> = settings.chats.values().cloned().collect();
        used.sort();
        let common = languages::LANGUAGES.iter().map(|l| l.to_string());
        for language in read.into_iter().chain(used).chain(common) {
            if language != *mine && !first.contains(&language) {
                first.push(language);
            }
        }
        let chat = write.draft.chat.clone();
        let app = self.front.as_ref().map_or("", |f| &f.exe);
        // "whatsapp.root" calls itself WhatsApp.
        let whole_app = app.split('.').next() == Some(&chat.to_lowercase());
        let bubble = Bubble::Ask {
            chat,
            whole_app,
            first,
        };
        self.settle();
        self.show(Shown::Ask(write), bubble);
    }

    /// The first language for a chat, or another one for a draft that is already translated.
    fn pick(&mut self, language: String) {
        if !languages::LANGUAGES.contains(&language.as_str()) {
            return;
        }
        let Some(Shown::Ask(write) | Shown::Written(write)) = &self.shown else {
            return;
        };
        let write = write.clone();
        let key = self.chat_key(&write.draft.chat);
        if let Err(e) = self
            .app
            .update_settings(|s| drop(s.chats.insert(key, language.clone())))
        {
            return self.note(e.code, e.detail);
        }
        self.translate(Write {
            to: language,
            ..write
        });
    }

    fn translate(&mut self, write: Write) {
        let (text, to) = (write.original.clone(), write.to.clone());
        self.ask(Task::Write(write), text, to, Direction::Mine);
    }

    fn write(&mut self, write: Write, translation: &str) {
        let new = if self.app.settings().keep_both {
            format!("{}\n{translation}", write.original)
        } else {
            translation.to_string()
        };
        let result = if !draft::keeps_all(&write.original, translation) {
            Err(Blocked::Lost)
        } else if !draft::is_plain(translation) {
            Err(Blocked::Rich)
        } else {
            self.put(&write.draft, &new)
        };
        if let Err(why) = result {
            // After a half-finished write, the user's own words are what must not get lost.
            let mine = why == Blocked::Unsure;
            let text = if mine { write.original } else { new };
            return self.offer(why, write.draft, mine, text);
        }
        let settings = self.app.settings();
        let bubble = Bubble::Written {
            from: settings.my_language.clone(),
            to: write.to.clone(),
            original: if settings.keep_both {
                String::new()
            } else {
                write.original.clone()
            },
            shortcut: settings.write_shortcut.clone(),
        };
        let written = Write {
            draft: write.draft.with_text(draft::visible(&new)),
            ..write
        };
        self.undo = Some(written.clone());
        self.settle();
        self.show(Shown::Written(written), bubble);
    }

    /// Types over the draft, if the user is still exactly where they were.
    fn put(&mut self, draft: &Draft, new: &str) -> Result<(), Blocked> {
        if unsafe { GetForegroundWindow() } == self.window {
            // They clicked in the bubble, which can take the focus. Give it back.
            let _ = unsafe { SetForegroundWindow(draft.window) };
            std::thread::sleep(Duration::from_millis(60));
        }
        let Some((_, shortcut)) = self.shortcuts else {
            return Err(Blocked::Changed);
        };
        if !keys::wait_released(shortcut, Duration::from_secs(2)) {
            return Err(Blocked::Changed);
        }
        let in_place = || self.uia.has_focus(draft);
        if draft.is_hidden() {
            return self
                .uia
                .replace_hidden(draft, new, in_place, keys::press_keys);
        }
        // Elsewhere a typed line break may send, and a typed emoji may get lost. Pasted ones don't.
        let mut clipboard = None;
        if new.contains(|c| c == '\n' || c > '\u{ffff}') && !draft.in_discord() {
            clipboard = Some(Borrowed::new().ok_or(Blocked::Clipboard)?);
        }
        let type_text = |text: &str| match &mut clipboard {
            Some(clipboard) => clipboard.put(text) && keys::press_keys(Press::Paste),
            None => keys::type_text(text),
        };
        self.uia.replace(draft, new, in_place, type_text)
    }

    fn offer(&mut self, why: Blocked, draft: Draft, mine: bool, text: String) {
        let why = match why {
            Blocked::Changed => "changed",
            Blocked::Rich => "rich",
            Blocked::Clipboard => "clipboard",
            Blocked::Fixed => "fixed",
            Blocked::Lost => "lost",
            Blocked::Unsure => "unsure",
        };
        let shown = Shown::Offer {
            draft,
            text: text.clone(),
        };
        self.show(shown, Bubble::Offer { why, mine, text });
    }

    // ---- Asking the engine ----

    fn ask(&mut self, task: Task, text: String, to: String, direction: Direction) {
        self.hide();
        self.job += 1;
        self.waiting = Some(Waiting {
            since: Instant::now(),
            task,
        });
        let (app, desktop, job) = (self.app.clone(), self.desktop.clone(), self.job);
        tauri::async_runtime::spawn(async move {
            let result = translate::translate(&app, &text, &to, direction).await;
            desktop.send(Event::Translated(job, result));
        });
    }

    // ---- The bubble ----

    fn aim(&mut self, anchor: RECT, above: bool) {
        self.anchor = anchor;
        self.above = above;
    }

    fn note(&mut self, code: &'static str, detail: String) {
        let failure = Failure::with(code, detail);
        let fix = failure.fixed_in_settings();
        let end = (!fix).then(|| Instant::now() + Duration::from_secs(5));
        let detail = failure.detail;
        self.show(Shown::Note(end), Bubble::Note { code, detail, fix });
    }

    /// The page draws it, then answers with `Fit`, and only then it appears.
    fn show(&mut self, shown: Shown, bubble: Bubble) {
        self.number += 1;
        self.shown = Some(shown);
        let _ = self.handle.emit_to(
            "bubble",
            "bubble",
            Numbered {
                number: self.number,
                bubble,
            },
        );
    }

    fn hide(&mut self) {
        if self.shown.take().is_some() {
            let _ = unsafe { ShowWindow(self.window, SW_HIDE) };
        }
    }

    /// The draft that the bubble is about.
    fn shown_draft(&self) -> Option<&Draft> {
        match &self.shown {
            Some(Shown::Offer { draft, .. }) => Some(draft),
            Some(Shown::Ask(write) | Shown::Written(write)) => Some(&write.draft),
            _ => None,
        }
    }

    /// Below the message or above the text box, inside the screen it is on.
    fn place(&mut self) {
        // The window may have moved to another screen in the meantime.
        if let Some(now) = self.shown_draft().map(|d| self.uia.place_of(d)) {
            self.anchor = now;
        }
        unsafe {
            let monitor = MonitorFromRect(&self.anchor, MONITOR_DEFAULTTONEAREST);
            let (mut dpi, mut _y) = (96, 96);
            let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut _y);
            let mut info = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            let _ = GetMonitorInfoW(monitor, &mut info);
            let scale = f64::from(dpi) / 96.0;
            let size = (
                (self.size.0 * scale).ceil() as i32,
                (self.size.1 * scale).ceil() as i32,
            );
            let (x, y) = position(self.anchor, size, info.rcWork, self.above);
            // First onto that screen, because Windows resizes a window that changes scale.
            let quiet = SWP_NOACTIVATE | SWP_NOSIZE;
            let _ = SetWindowPos(self.window, Some(HWND_TOPMOST), x, y, 0, 0, quiet);
            let away = matches!(&self.shown, Some(Shown::Offer { draft, .. }) if !self.is_front(draft.window));
            let show = SWP_NOACTIVATE | if away { SWP_NOZORDER } else { SWP_SHOWWINDOW };
            let _ = SetWindowPos(self.window, Some(HWND_TOPMOST), x, y, size.0, size.1, show);
        }
    }

    /// Takes the bubble away when it no longer fits what is on screen.
    fn watch(&mut self) {
        let slow = |w: &Waiting| {
            w.since.elapsed() > Duration::from_millis(300)
                && !matches!(&w.task, Task::Write(w) if !self.is_front(w.draft.window))
        };
        if self.shown.is_none() && self.waiting.as_ref().is_some_and(slow) {
            self.show(Shown::Working, Bubble::Working);
        }
        if self.checked.elapsed() < Duration::from_millis(100) {
            return;
        }
        self.checked = Instant::now();
        // Sent or edited: the user's own text no longer belongs to what is in the box.
        if self
            .undo
            .as_ref()
            .is_some_and(|u| self.uia.is_gone(&u.draft))
        {
            self.undo = None;
        }
        let touched = self.touched();
        let over = match &self.shown {
            Some(Shown::Read(found)) => {
                self.pointer_left(found.rect)
                    || self.uia.moved(found)
                    || (found.element.is_none() && touched)
            }
            // Sent, edited or another chat: there is nothing left to put back.
            Some(Shown::Written(write) | Shown::Ask(write)) => {
                !self.uia.same_text(&write.draft) || (write.draft.is_hidden() && touched)
            }
            Some(Shown::Note(end)) => end.is_some_and(|e| Instant::now() > e),
            Some(Shown::Offer { draft, .. }) => !unsafe { IsWindow(Some(draft.window)) }.as_bool(),
            Some(Shown::Working) | None => false,
        };
        let visible = unsafe { IsWindowVisible(self.window) }.as_bool();
        let moved = |d| !same_rect(self.uia.place_of(d), self.anchor);
        if over {
            self.hide();
        } else if visible && self.shown_draft().is_some_and(moved) {
            self.place();
        }
    }

    /// Forgets what the user did until now.
    fn settle(&mut self) {
        let mut pointer = POINT::default();
        let _ = unsafe { GetCursorPos(&mut pointer) };
        self.input = (keys::last_input(), pointer);
    }

    /// Whether the user pressed a key, clicked or scrolled outside the bubble since the last look.
    /// The only sign that something changed in an app that doesn't show Windows its text. It learns
    /// that there was input, not which.
    fn touched(&mut self) -> bool {
        let (before, was) = self.input;
        self.settle();
        let (now, pointer) = self.input;
        let mut bubble = RECT::default();
        let _ = unsafe { GetWindowRect(self.window, &mut bubble) };
        let moved = (was.x, was.y) != (pointer.x, pointer.y);
        // Alt or Ctrl alone may be the start of our own shortcut.
        now != before && !moved && !inside(bubble, pointer, 0) && !keys::holding()
    }

    fn pointer_left(&self, message: RECT) -> bool {
        let (mut pointer, mut bubble) = (POINT::default(), RECT::default());
        unsafe {
            let known = GetCursorPos(&mut pointer).and(GetWindowRect(self.window, &mut bubble));
            known.is_ok() && !inside(message, pointer, 16) && !inside(bubble, pointer, 16)
        }
    }
}

extern "system" fn front_changed(
    _: HWINEVENTHOOK,
    _: u32,
    _: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    // Called on the desktop thread, while it takes messages.
    let _ = unsafe { PostThreadMessageW(GetCurrentThreadId(), FRONT, WPARAM(0), LPARAM(0)) };
}

fn inside(r: RECT, p: POINT, margin: i32) -> bool {
    p.x >= r.left - margin
        && p.x < r.right + margin
        && p.y >= r.top - margin
        && p.y < r.bottom + margin
}

/// The bubble's top left corner. On the asked side if it fits there, else on the other.
fn position(anchor: RECT, size: (i32, i32), screen: RECT, above: bool) -> (i32, i32) {
    let over = anchor.top - size.1;
    let under = anchor.bottom;
    let fits_over = over >= screen.top;
    let fits_under = under + size.1 <= screen.bottom;
    let y = if (above && fits_over) || !fits_under {
        over
    } else {
        under
    };
    let clamp = |v: i32, low: i32, high: i32| v.min(high).max(low);
    (
        clamp(anchor.left, screen.left, screen.right - size.0),
        clamp(y, screen.top, screen.bottom - size.1),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: RECT = RECT {
        left: 0,
        top: 0,
        right: 1000,
        bottom: 800,
    };

    fn at(left: i32, top: i32) -> RECT {
        RECT {
            left,
            top,
            right: left + 200,
            bottom: top + 40,
        }
    }

    #[test]
    fn the_bubble_goes_beside_what_it_is_about() {
        assert_eq!(position(at(50, 100), (300, 80), SCREEN, false), (50, 140));
        assert_eq!(position(at(50, 700), (300, 80), SCREEN, true), (50, 620));
    }

    #[test]
    fn its_own_shortcuts_are_not_taken_by_another_program() {
        let shortcut = Shortcut::parse("Ctrl+Alt+Shift+F11").unwrap();
        let (ready, taken) = mpsc::channel();
        let (done, end) = mpsc::channel::<()>();
        let other = std::thread::spawn(move || {
            let hot = unsafe { RegisterHotKey(None, 1, shortcut.modifiers, shortcut.key) };
            ready.send(hot.is_ok()).unwrap();
            let _ = end.recv(); // Windows frees it when this thread ends
        });
        assert!(
            taken.recv().unwrap(),
            "the shortcut was free before the test"
        );
        assert!(is_taken(shortcut));
        held().push(shortcut);
        assert!(!is_taken(shortcut));
        held().clear();
        drop(done);
        other.join().unwrap();
        assert!(!is_taken(shortcut));
    }

    #[test]
    fn the_bubble_stays_on_the_screen() {
        assert_eq!(position(at(50, 740), (300, 80), SCREEN, false), (50, 660));
        assert_eq!(position(at(50, 10), (300, 80), SCREEN, true), (50, 50));
        assert_eq!(position(at(900, 100), (300, 80), SCREEN, false), (700, 140));
    }
}
