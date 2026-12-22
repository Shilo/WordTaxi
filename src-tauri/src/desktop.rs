//! What the two shortcuts do. One thread watches which app is in front, reads and types, and
//! decides what the bubble shows.

use crate::{
    App,
    clipboard::Borrowed,
    draft,
    hands::Hands,
    keys::{self, Press, Shortcut},
    languages,
    presses::{self, Asked, Gesture, Input, Keys, Presses, Watcher},
    screen,
    store::chat_key,
    taxi::{self, Taxi},
    translate::{self, Direction, Failure, Translation},
    uia::{Blocked, Draft, DraftError, Found, ReadError, Uia, Words, is_over, same_rect},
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
    System::{
        SystemInformation::GetTickCount,
        Threading::{GetCurrentThreadId, INFINITE},
    },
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
    /// Whether the settings window wants to know when the user does a shortcut in it.
    Try(bool),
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
        /// What to do to undo it.
        undo: Gesture,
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

/// Whether another program has this shortcut. Windows only knows it of keys pressed together.
pub fn is_taken(keys: Keys) -> bool {
    let Keys::Together(shortcut) = keys else {
        return false;
    };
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

/// What the user asked for, waiting until they let go of the keys: before that, anything typed or
/// copied would press another shortcut.
struct Later {
    since: Instant,
    what: What,
}

enum What {
    Start(Asked),
    Put(Write, String),
    /// Put back what the user wrote. This is what is in the box now.
    Undo(Draft),
}

/// What the taxi is beside.
enum Target {
    /// The message at this spot.
    Message(Words, POINT),
    Draft(Draft),
}

/// How the user did a shortcut in the settings window.
#[derive(Clone, Copy, Serialize)]
struct Tried {
    read: bool,
    write: bool,
    /// They typed last, so a shortcut for both would translate their own text.
    typed: bool,
}

struct Worker {
    app: Arc<App>,
    handle: AppHandle,
    desktop: Desktop,
    uia: Uia,
    window: HWND,
    front: Option<Front>,
    /// While an app in which the shortcuts work is in front.
    presses: Option<Presses>,
    watcher: Watcher,
    hands: Hands,
    /// The window in which they did what `hands` knows.
    hands_in: HWND,
    /// Input until this time was the user doing a shortcut.
    own: u32,
    trying: bool,
    later: Option<Later>,
    taxi: Taxi,
    target: Option<Target>,
    /// The last input, when that was noticed, and whether the taxi has gone to its place since.
    rest: (u32, Instant, bool),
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
    /// Whether the bubble says how to undo.
    undoable: bool,
    looked: Instant,
    checked: Instant,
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
            presses: None,
            watcher: Watcher::new().map_err(|e| e.to_string())?,
            hands: Hands::default(),
            hands_in: HWND::default(),
            own: 0,
            trying: false,
            later: None,
            taxi: Taxi::new().map_err(|e| e.to_string())?,
            target: None,
            rest: (0, Instant::now(), false),
            job: 0,
            waiting: None,
            shown: None,
            undo: None,
            read: HashMap::new(),
            number: 0,
            anchor: RECT::default(),
            above: false,
            size: (0.0, 0.0),
            undoable: true,
            looked: Instant::now(),
            checked: Instant::now(),
        })
    }

    fn run(&mut self, inbox: &mpsc::Receiver<Event>) {
        self.look_at_front();
        loop {
            unsafe { MsgWaitForMultipleObjects(None, false, self.patience(), QS_ALLINPUT) };
            // Before the messages, so that by then it is known whether this was a click.
            let pointer = pointer();
            let input = keys::last_input();
            let mut moved = false;
            let mut message = MSG::default();
            while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
                match message.message {
                    WM_QUIT => return,
                    WM_HOTKEY => self.pressed(message.wParam.0 as i32 == READ, message.time),
                    WM_INPUT => {
                        let input = presses::input(message.lParam);
                        unsafe { DispatchMessageW(&message) }; // Windows frees it there
                        match input {
                            Some(input) => self.heard(input, message.time),
                            None => moved = true,
                        }
                    }
                    FRONT => self.look_at_front(),
                    taxi::CLICKED => self.taxi_clicked(),
                    _ => drop(unsafe { DispatchMessageW(&message) }),
                }
            }
            while let Ok(event) = inbox.try_recv() {
                self.handle(event);
            }
            if let Some(presses) = &mut self.presses {
                let asked = presses.look(now(), keys::is_down);
                self.look_at_hands(input, pointer);
                if let Some(asked) = asked {
                    self.start(asked);
                }
            }
            let pause = if self.later.is_some() { 15 } else { 50 };
            if self.looked.elapsed() >= Duration::from_millis(pause) {
                self.looked = Instant::now();
                if self.presses.is_some() {
                    self.look_at_front(); // in case Windows didn't tell
                }
                self.go_on();
                self.watch();
                self.guide();
            }
            if moved {
                // A mouse can move thousands of times in a second.
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }

    /// How long to wait for something to happen, in milliseconds.
    fn patience(&self) -> u32 {
        if self.later.is_some() {
            return 15;
        }
        let busy = self.waiting.is_some() || self.shown.is_some() || self.presses.is_some();
        let held = self.presses.as_ref().and_then(|p| p.wait(now()));
        let usual = if busy { 100 } else { INFINITE };
        held.map_or(usual, |wait| wait.min(usual))
    }

    // ---- The shortcuts ----

    /// Windows says that a shortcut was pressed.
    fn pressed(&mut self, reads: bool, time: u32) {
        let Some(presses) = &mut self.presses else {
            return;
        };
        keys::keep_menu_closed();
        self.own = time.wrapping_add(400); // until the keys are let go
        let asked = presses.shortcut(reads, time);
        self.settle();
        if let Some(asked) = asked {
            self.start(asked);
        }
    }

    /// A key or a click, while they are watched.
    fn heard(&mut self, input: Input, time: u32) {
        let pointer = pointer();
        let ours = match input {
            Input::Clicked => self.shown.is_some() && inside(self.bubble(), pointer, 0),
            Input::Key { .. } => self.is_own(time),
        };
        let Some(presses) = &mut self.presses else {
            return;
        };
        let mut asked = None;
        match input {
            Input::Clicked => {
                presses.clicked();
                if ours {
                    self.hands.skip(keys::last_input(), pointer);
                } else {
                    self.hands.clicked(keys::last_input(), pointer);
                }
            }
            Input::Key { key, down } => {
                let new = down && !presses.is_held(key);
                asked = presses.key(key, down, time);
                if new && !ours && !keys::MODIFIERS.contains(&key) {
                    self.hands.key(presses.writes(key), pointer);
                }
            }
        }
        if presses.was_mistaken() && !ours {
            self.take_back();
        }
        if let Some(asked) = asked {
            self.start(asked);
        }
    }

    /// They held the key for something else after all, like Ctrl+C or a zoom with the wheel.
    fn take_back(&mut self) {
        self.waiting = None;
        self.later = None;
        if !matches!(
            self.shown,
            Some(Shown::Written(_) | Shown::Offer { .. }) | None
        ) {
            self.hide();
        }
    }

    /// Whether the input at this time was one of the shortcuts that Windows knows.
    fn is_own(&self, input: u32) -> bool {
        self.own.wrapping_sub(input) <= 1000
    }

    /// `input` is the last one, and `pointer` was there before it.
    fn look_at_hands(&mut self, input: u32, pointer: POINT) {
        if self.watcher.has_keyboard() {
            return self.hands.look(pointer); // it hears the keys and the clicks
        }
        let holds = |p: &Presses| p.wait(now()).is_some();
        let ours = self.is_own(input)
            || self.presses.as_ref().is_some_and(holds)
            // Alt or Ctrl alone may be the start of our own shortcut.
            || keys::is_holding();
        self.hands.guess(input, pointer, ours);
    }

    /// The user did a shortcut, or both if they are the same.
    fn start(&mut self, asked: Asked) {
        self.look_at_front();
        self.hands.look(pointer());
        if self.front.is_none() {
            if self.trying && self.presses.is_some() {
                let tried = Tried {
                    read: asked.read,
                    write: asked.write,
                    typed: self.hands.typed(),
                };
                let _ = self.handle.emit_to("settings", "tried", tried);
            }
            return;
        }
        if asked.read && asked.write {
            // They have typed since they asked about a message, so now it is about that.
            let typed = self.hands.typed();
            let over = |w: &Waiting| typed && matches!(w.task, Task::Read { .. });
            if self.later.is_some() || self.waiting.as_ref().is_some_and(|w| !over(w)) {
                return; // tapped again because it takes a while
            }
            if !typed && matches!(self.shown, Some(Shown::Read(_))) {
                self.hide();
                self.hands.write(pointer()); // from here on it is about their own text again
                return;
            }
        }
        self.later = Some(Later {
            since: Instant::now(),
            what: What::Start(asked),
        });
        self.go_on();
    }

    /// Does what was asked for, as soon as it can.
    fn go_on(&mut self) {
        let Some(later) = &self.later else {
            return;
        };
        let needs_keys = || match &later.what {
            // Reading what Windows shows needs no keys. Copying it does.
            What::Start(_) => self
                .front
                .as_ref()
                .is_some_and(|f| !is_discord(&f.exe) && self.uia.shows_nothing(f.window)),
            What::Put(Write { draft, .. }, _) | What::Undo(draft) => self.is_front(draft.window),
        };
        if self.keys_are_down() && needs_keys() {
            return;
        }
        match self.later.take().map(|l| l.what) {
            Some(What::Start(asked)) => self.act(asked),
            Some(What::Put(write, translation)) => self.write(write, &translation),
            Some(What::Undo(draft)) => self.put_back(draft),
            None => {}
        }
    }

    fn act(&mut self, asked: Asked) {
        let nothing = |_| "nothing";
        let result = match asked {
            Asked {
                read: true,
                write: true,
            } => {
                if self.hands.typed() {
                    let done = self.press_write();
                    done.or_else(|_| self.press_read()).map_err(nothing)
                } else {
                    let done = self.press_read();
                    done.or_else(|_| self.press_write()).map_err(nothing)
                }
            }
            Asked { read: true, .. } => self.press_read(),
            _ => self.press_write(),
        };
        if let Err(code) = result {
            self.note(code, String::new());
        }
    }

    fn keys_are_down(&self) -> bool {
        let other = |p: &Presses| p.others().into_iter().any(keys::is_down);
        keys::is_holding() || self.presses.as_ref().is_some_and(other)
    }

    /// Right before typing, because the user may have pressed something since.
    fn wait_released(&self) -> bool {
        let others = self.presses.as_ref().map(Presses::others);
        keys::wait_released(&others.unwrap_or_default(), Duration::from_secs(2))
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
                    (Task::Write(write), Ok(t)) => {
                        self.later = Some(Later {
                            since: waiting.since,
                            what: What::Put(write, t.text),
                        });
                        self.go_on();
                    }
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
                self.later = None;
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
            Event::Try(on) => {
                self.trying = on;
                self.hands_in = HWND::default();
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
        let process = process_of(window);
        if self.trying && process == std::process::id() {
            self.take_shortcuts();
            self.front = None;
            self.hands_are_in(window);
            return;
        }
        let exe = exe_of(process);
        if !self.app.settings().covers(&exe) {
            self.release();
            self.front = None;
            return;
        }
        self.take_shortcuts();
        self.front = Some(Front { window, exe });
        if new {
            self.park();
            self.hands_are_in(window);
            self.settle();
            self.uia.wake(window);
            if let Some(Shown::Offer { draft, .. }) = &self.shown
                && draft.window == window
            {
                self.place();
            }
        }
    }

    /// What they did last in another window doesn't count in this one. It does if they come back.
    fn hands_are_in(&mut self, window: HWND) {
        if self.hands_in != window {
            self.hands_in = window;
            self.hands = Hands::default();
            self.settle();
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
        self.later.take_if(|l| !matches!(l.what, What::Put(..)));
        if matches!(self.shown, Some(Shown::Offer { .. })) {
            let _ = unsafe { ShowWindow(self.window, SW_HIDE) };
        } else {
            self.hide();
        }
    }

    fn take_shortcuts(&mut self) {
        if self.presses.is_some() {
            return;
        }
        let settings = self.app.settings();
        let (Ok(read), Ok(write)) = (settings.read.trigger(), settings.write.trigger()) else {
            return; // the settings window says so
        };
        let mut held = held();
        for (id, trigger) in [(READ, read), (WRITE, write)] {
            // The settings window tells the user when another program already has one of them.
            if let Keys::Together(s) = trigger.keys
                && !held.contains(&s)
                && unsafe { RegisterHotKey(None, id, s.modifiers, s.key) }.is_ok()
            {
                held.push(s);
            }
        }
        self.watcher
            .keyboard(read.is_watched() || write.is_watched());
        self.watcher.mouse(true);
        self.presses = Some(Presses::new(read, write, keys::holding(), now()));
    }

    fn release(&mut self) {
        if self.presses.take().is_some() {
            self.watcher.keyboard(false);
            self.watcher.mouse(false);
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

    /// The error is a code for when there is nothing to read.
    fn press_read(&mut self) -> Result<(), &'static str> {
        let pointer = pointer();
        let on_taxi = self.taxi.place().is_some_and(|t| inside(t, pointer, 0));
        match self.target {
            Some(Target::Message(_, spot)) if on_taxi => self.read_at(spot),
            _ => self.read_at(pointer),
        }
    }

    fn read_at(&mut self, pointer: POINT) -> Result<(), &'static str> {
        if let Some(Shown::Read(found)) = &self.shown
            && inside(found.rect, pointer, 0)
        {
            self.hide();
            return Ok(());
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
            return Ok(());
        };
        let mut found = self.uia.message_in(window, pointer);
        if matches!(found, Err(ReadError::NoMessage)) {
            found = self.read_picture(window, pointer);
        }
        let found = match found {
            Ok(found) => found,
            Err(ReadError::NoMessage) => return Err("nomessage"),
            Err(ReadError::NoText) => {
                self.note("notext", String::new());
                return Ok(());
            }
        };
        if found.text.chars().count() > LONGEST {
            self.note("long", String::new());
            return Ok(());
        }
        self.hands.read();
        self.aim(found.rect, false);
        let chat = self.chat_key(&draft::chat_name(&crate::uia::title(window)));
        let text = found.text.clone();
        let to = self.app.settings().my_language.clone();
        self.ask(Task::Read { found, chat }, text, to, Direction::Theirs);
        Ok(())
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
            && self.wait_released()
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
        if self.uia.moved(&found) || (found.element.is_none() && self.hands.touched()) {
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

    /// The error is a code for when there is nothing to translate.
    fn press_write(&mut self) -> Result<(), &'static str> {
        self.waiting = None;
        self.hide();
        let pointer = pointer();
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
            return Ok(());
        };
        let mut now = self.uia.draft(window);
        if matches!(now, Err(DraftError::Hidden)) && self.wait_released() {
            now = self.uia.hidden_draft(window, keys::press_keys);
            self.settle();
        }
        let now = match now {
            Ok(draft) => draft,
            Err(DraftError::NoTextBox | DraftError::Hidden) => return Err("notextbox"),
            Err(DraftError::NothingCopied) => return Err("nothingcopied"),
            Err(DraftError::Empty) => return Err("nodraft"),
            Err(why) => {
                let clipboard = why == DraftError::Clipboard;
                let code = if clipboard { "clipboard" } else { "composing" };
                self.note(code, String::new());
                return Ok(());
            }
        };
        self.aim(now.rect, true);
        if let Some(undo) = &self.undo
            && self.uia.same_box(&undo.draft, &now)
            && undo.draft.text == now.text
        {
            self.later = Some(Later {
                since: Instant::now(),
                what: What::Undo(now),
            });
            self.go_on();
            return Ok(());
        }
        if now.text.chars().count() > LONGEST {
            self.note("long", String::new());
            return Ok(());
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
        Ok(())
    }

    fn put_back(&mut self, draft: Draft) {
        let Some(original) = self.undo.as_ref().map(|u| u.original.clone()) else {
            return; // edited since they asked for it
        };
        match self.put(&draft, &original) {
            Ok(()) => self.undo = None,
            // Still there for another try, as long as the text in the box stays the same.
            Err(why) => self.offer(why, draft, true, original),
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
            undo: settings.write.clone(),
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
        let result = self.put_now(draft, new);
        self.settle();
        self.hands.write(pointer());
        // Taps from while it was typing were impatience, and must not undo it.
        self.forget_taps();
        result
    }

    fn forget_taps(&mut self) {
        if let Some(presses) = &mut self.presses {
            presses.forget(now());
        }
    }

    fn put_now(&mut self, draft: &Draft, new: &str) -> Result<(), Blocked> {
        if unsafe { GetForegroundWindow() } == self.window {
            // They clicked in the bubble, which can take the focus. Give it back.
            let _ = unsafe { SetForegroundWindow(draft.window) };
            std::thread::sleep(Duration::from_millis(60));
        }
        if self.presses.is_none() || !self.wait_released() {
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
        self.undoable = true;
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
            let mut info = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            let _ = GetMonitorInfoW(monitor, &mut info);
            let scale = scale_of(self.anchor);
            let size = (
                (self.size.0 * scale).ceil() as i32,
                (self.size.1 * scale).ceil() as i32,
            );
            let (x, y) = position(self.anchor, size, info.rcWork, self.above);
            // First onto that screen, because Windows resizes a window that changes scale.
            let quiet = SWP_NOACTIVATE | SWP_NOSIZE;
            let _ = SetWindowPos(self.window, Some(HWND_TOPMOST), x, y, 0, 0, quiet);
            if !IsWindowVisible(self.window).as_bool() {
                self.forget_taps(); // a tap from before it was there isn't about it
            }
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
        let held = |l: &Later| {
            l.since.elapsed() > Duration::from_millis(300) && !matches!(l.what, What::Undo(_))
        };
        let slow = self.waiting.as_ref().is_some_and(slow) || self.later.as_ref().is_some_and(held);
        if self.shown.is_none() && slow {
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
        // An app that doesn't show Windows its text gives no other sign that something changed.
        let over = match &self.shown {
            Some(Shown::Read(found)) => {
                self.pointer_left(found.rect)
                    || self.uia.moved(found)
                    || (found.element.is_none() && self.hands.touched())
            }
            // Sent, edited or another chat: there is nothing left to put back.
            Some(Shown::Written(write) | Shown::Ask(write)) => {
                !self.uia.same_text(&write.draft)
                    || (write.draft.is_hidden() && self.hands.touched())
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
        if matches!(self.shown, Some(Shown::Written(_))) {
            self.tell_undoable();
        }
    }

    /// With one shortcut for both, it is about a message once the mouse has moved to one. The bubble
    /// must not promise to undo then.
    fn tell_undoable(&mut self) {
        let settings = self.app.settings();
        let now = settings.read != settings.write
            || self.hands.typed()
            || inside(self.bubble(), pointer(), 0);
        if self.undoable != now {
            self.undoable = now;
            let _ = self.handle.emit_to("bubble", "undoable", now);
        }
    }

    /// Forgets what the user did until now.
    fn settle(&mut self) {
        let pointer = pointer();
        self.hands.settle(keys::last_input(), pointer);
    }

    /// Where the bubble is while it shows.
    fn bubble(&self) -> RECT {
        let mut bubble = RECT::default();
        let _ = unsafe { GetWindowRect(self.window, &mut bubble) };
        bubble
    }

    fn pointer_left(&self, message: RECT) -> bool {
        let pointer = pointer();
        !inside(message, pointer, 16) && !inside(self.bubble(), pointer, 16)
    }

    // ---- The taxi ----

    /// Puts the taxi beside what the next shortcut would translate, or takes it away.
    fn guide(&mut self) {
        let busy = self.shown.is_some() || self.waiting.is_some() || self.later.is_some();
        let front = self.front.as_ref().filter(|_| !busy).map(|f| f.window);
        let Some(window) = front.filter(|_| self.app.settings().taxi) else {
            return self.park();
        };
        let pointer = pointer();
        if let Some(place) = self.taxi.place()
            && inside(place, pointer, 2)
        {
            return; // they are about to click it
        }
        let left = match &self.target {
            Some(Target::Message(words, _)) => {
                self.hands.typed() || !inside(words.rect, pointer, 0) || self.uia.words_moved(words)
            }
            Some(Target::Draft(draft)) => !same_rect(self.uia.place_of(draft), draft.rect),
            None => false,
        };
        let input = keys::last_input();
        if left {
            self.park();
        }
        if left || self.rest.0 != input {
            self.rest = (input, Instant::now(), false);
        }
        let (_, since, there) = self.rest;
        if there || since.elapsed() < Duration::from_millis(300) {
            return;
        }
        self.rest.2 = true;
        self.target = self.next_target(window, pointer);
        let mut place = RECT::default();
        let _ = unsafe { GetWindowRect(window, &mut place) };
        let shown = match &self.target {
            Some(Target::Message(words, _)) => words.words.map(|w| {
                let scale = scale_of(w);
                let at = |size| taxi::beside_words(w, place, size);
                self.taxi.show(scale, at)
            }),
            Some(Target::Draft(draft)) => {
                let at = |size| taxi::on_box(draft.rect, size);
                Some(self.taxi.show(scale_of(draft.rect), at))
            }
            None => None,
        };
        if !matches!(shown, Some(Ok(()))) {
            self.park();
        }
    }

    fn park(&mut self) {
        self.taxi.hide();
        self.target = None;
    }

    /// The same choice as in `act`, without reading what a message says.
    fn next_target(&self, window: HWND, pointer: POINT) -> Option<Target> {
        // Only where it is matters here, not what it says.
        let place = |d: Draft| Target::Draft(d.with_text(String::new()));
        let draft = || self.uia.draft(window).ok().map(place);
        let message = || {
            let words = is_over(window, pointer).then(|| self.uia.words_at(pointer))?;
            Some(Target::Message(words?, pointer))
        };
        if self.hands.typed() {
            draft().or_else(message)
        } else {
            message().or_else(draft)
        }
    }

    fn taxi_clicked(&mut self) {
        let target = self.target.take();
        self.park();
        let result = match target {
            Some(Target::Message(_, point)) => self.read_at(point),
            Some(Target::Draft(_)) => self.press_write(),
            None => Ok(()),
        };
        if let Err(code) = result {
            self.note(code, String::new());
        }
    }
}

/// In the time that Windows gives to messages.
fn now() -> u32 {
    unsafe { GetTickCount() }
}

fn pointer() -> POINT {
    let mut pointer = POINT::default();
    let _ = unsafe { GetCursorPos(&mut pointer) };
    pointer
}

/// How much bigger things are on the screen that this is on.
fn scale_of(place: RECT) -> f64 {
    let (mut dpi, mut same) = (96, 96);
    unsafe {
        let monitor = MonitorFromRect(&place, MONITOR_DEFAULTTONEAREST);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut same);
    }
    f64::from(dpi) / 96.0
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
        let keys = Keys::Together(shortcut);
        assert!(is_taken(keys));
        held().push(shortcut);
        assert!(!is_taken(keys));
        held().clear();
        drop(done);
        other.join().unwrap();
        assert!(!is_taken(keys));
    }

    #[test]
    fn the_bubble_stays_on_the_screen() {
        assert_eq!(position(at(50, 740), (300, 80), SCREEN, false), (50, 660));
        assert_eq!(position(at(50, 10), (300, 80), SCREEN, true), (50, 50));
        assert_eq!(position(at(900, 100), (300, 80), SCREEN, false), (700, 140));
    }
}
