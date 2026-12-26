//! What the two shortcuts do. One thread watches which app is in front, reads and types, and
//! decides what the bubble shows.

use crate::{
    App,
    clipboard::{self, Borrowed},
    draft,
    hands::{Hands, bumped},
    keys::{self, Press, Shortcut},
    languages,
    marked::Marked,
    message::{self, LONGEST},
    page::Page,
    place::{self, Size, Step, inside},
    presses::{self, Asked, Gesture, Input, Keys, Presses, Trigger, Watcher},
    screen,
    store::{Settings, chat_key},
    taxi::{self, Next, Rest, Taxi},
    translate::{self, Direction, Engine, Failure, Reply, Translation},
    uia::{
        self, Blocked, Draft, DraftError, Found, ReadError, Source, Uia, Words, bottom_of, is_over,
        same_rect,
    },
    window,
    windows_list::{exe_of, is_discord, is_full_screen, is_terminal, process_of},
};
use serde::{Deserialize, Serialize};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard, mpsc},
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, async_runtime::JoinHandle};
use windows::Win32::{
    Foundation::{HWND, LPARAM, POINT, RECT, WPARAM},
    Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTONULL, MONITORINFO,
        MonitorFromRect, MonitorFromWindow,
    },
    System::{SystemInformation::GetTickCount, Threading::GetCurrentThreadId},
    UI::{
        Accessibility::{HWINEVENTHOOK, SetWinEventHook},
        HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
        Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey, VK_ESCAPE},
        WindowsAndMessaging::*,
    },
};

/// Without any input for this long, in milliseconds, nobody is there.
const AWAY: u32 = 5 * 60 * 1000;
/// For this long after the last input, in milliseconds, what they did can still change something.
const AFTER: u32 = 2000;
const READ: i32 = 1;
const WRITE: i32 = 2;
const WAKE: u32 = WM_APP;
const FRONT: u32 = WM_APP + 1;

pub enum Event {
    Translated(u64, Result<Translation, Failure>),
    /// The message that is on the screen there, and where.
    Seen(u64, Option<(String, RECT)>),
    Replied(u64, Result<Reply, Failure>),
    /// The user picked a language in the bubble.
    Pick(String),
    PickTo(String),
    Copy(Part),
    /// The user wants their own text back, and has no shortcut for that.
    Undo,
    /// The user wants a reply to the message in the bubble.
    Reply,
    Close,
    /// The bubble has drawn its content and needs this much room.
    Fit {
        number: u64,
        width: f64,
        height: f64,
        /// The height in which it is still good to use.
        least: f64,
        /// They opened the original.
        open: bool,
        /// They opened or closed a list above the button for it.
        over: bool,
    },
    SettingsChanged,
    /// The bubble's page is ready to draw, in this window. Or why it could not be made.
    Page(Result<isize, String>),
    /// Gets the page ready. Only for tests, which can't use a shortcut on a desktop without a keyboard.
    FetchPage,
    /// Whether the settings window wants to know when the user does a shortcut in it.
    Try(bool),
}

/// A text in the bubble that can be copied.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Part {
    /// The translation, or what the bubble offers.
    Text,
    /// What was translated.
    Original,
    Reply,
}

/// How copying went, for the bubble.
#[derive(Debug, Clone, Serialize)]
struct Copied {
    part: Part,
    failure: Option<Failure>,
}

/// What the user is waiting for.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
enum Doing {
    Theirs,
    Mine,
    Undo,
}

/// The reply that the user asked for.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
enum Answer {
    Busy {
        /// The number of the clipboard when they asked. If they copy something in the meantime, that
        /// has to stay there.
        #[serde(skip)]
        clipboard: u32,
    },
    Written {
        #[serde(flatten)]
        reply: Reply,
        /// It is on the clipboard.
        copied: bool,
    },
    Failed(Failure),
}

/// What the bubble shows.
#[derive(Debug, Clone, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
enum Bubble {
    Working {
        doing: Doing,
        /// What is being translated, once it is known.
        original: Option<Marked>,
        /// Where a message comes from. None for the user's own text.
        source: Option<Source>,
    },
    Read {
        original: Marked,
        from: Option<&'static str>,
        to: String,
        text: Marked,
        source: Source,
        /// After reading off the screen: whether the app would give what the user selects.
        can_select: bool,
        can_reply: bool,
        reply: Option<Answer>,
    },
    /// The message is already in the user's language.
    Same {
        original: Marked,
        to: String,
        source: Source,
        can_select: bool,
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
        original: Marked,
        /// What to do to undo it. If that is off, the bubble has a button.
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
    /// `keep` is how long the bubble's page stays, if not as long as usual.
    pub fn start(app: Arc<App>, handle: AppHandle, keep: Option<Duration>) -> Result<Self, String> {
        let (events, inbox) = mpsc::channel();
        let (started, result) = mpsc::channel();
        std::thread::spawn(move || {
            let desktop = Self {
                events,
                thread: unsafe { GetCurrentThreadId() },
            };
            let page = Page::new(handle.clone(), desktop.clone(), keep);
            match Worker::new(app, handle, desktop.clone(), page) {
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
    /// The user added this app. If not, they turned on all others, and it can be any program.
    listed: bool,
}

/// A translation on its way.
struct Waiting {
    since: Instant,
    task: Task,
    /// None for something that only takes a moment.
    asking: Option<Asking>,
}

/// A question to a translator. Dropping it gives it up: nobody waits for the answer any more, and the
/// model on this PC would keep half the processor busy with it.
struct Asking(JoinHandle<()>);

impl Asking {
    fn about(question: impl Future<Output = ()> + Send + 'static) -> Self {
        Self(tauri::async_runtime::spawn(question))
    }
}

impl Drop for Asking {
    fn drop(&mut self) {
        self.0.abort();
    }
}

enum Task {
    /// Finding the message at this spot in a picture of the window.
    Look(Look),
    Read {
        found: Found,
        chat: String,
    },
    Write(Write),
}

impl Task {
    /// The text to translate.
    fn original(&self) -> Option<Marked> {
        match self {
            Self::Look(_) => None,
            Self::Read { found, .. } => Some(found.text.clone()),
            Self::Write(write) => Some(write.original.as_str().into()),
        }
    }

    /// The same for the clipboard.
    fn copied(&self) -> Option<String> {
        match self {
            Self::Look(_) => None,
            Self::Read { found, .. } => Some(copied(found, &found.text)),
            Self::Write(write) => Some(write.original.clone()),
        }
    }
}

#[derive(Clone, Copy)]
struct Look {
    window: HWND,
    point: POINT,
    otherwise: Otherwise,
}

/// What to do when there is no message, or no draft.
#[derive(Clone, Copy)]
enum Otherwise {
    /// The shortcut is for both, so try the other one.
    TryOther,
    /// Neither is there.
    SayBoth,
    SayWhy,
    /// They only wanted the bubble to go away.
    Quiet,
}

/// A draft to translate. `original` is what the user wrote, which differs from the text in the box
/// when they pick another language for a draft that is already translated.
#[derive(Clone)]
struct Write {
    draft: Draft,
    original: String,
    to: String,
}

/// A message that the bubble shows in the user's language.
struct Reading {
    found: Found,
    chat: String,
    from: Option<&'static str>,
    text: Marked,
    /// It was in the user's language already.
    same: bool,
    reply: Option<Answer>,
    asking: Option<Asking>,
}

enum Shown {
    Read(Reading),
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

/// What to do as soon as the user lets go of the keys: before that, anything typed or copied would
/// press another shortcut.
struct Later {
    since: Instant,
    what: What,
}

enum What {
    /// Get what the user has selected, or else this message that was on the screen.
    Seen(Look, Option<(String, RECT)>),
    /// Get the draft in this window, which can only be copied.
    Copy(HWND, Otherwise),
    Put(Write, String),
    /// Put back what the user wrote. This is what is in the box now.
    Undo(Draft),
}

struct Drawing {
    bubble: Bubble,
    since: Instant,
    tries: u32,
}

/// What the taxi is beside.
enum Target {
    Message {
        words: Words,
        /// Where the pointer was.
        at: POINT,
        /// They had typed last, but there was nothing to translate in the text box.
        typed: bool,
    },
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
    page: Page,
    front: Option<Front>,
    /// While an app in which the shortcuts work is in front.
    presses: Option<Presses>,
    watcher: Watcher,
    hands: Hands,
    /// The window in which they did what `hands` knows.
    hands_in: HWND,
    /// Nothing can be asked in this window, and that stays so until it goes or the settings change.
    passed: HWND,
    /// Where the mouse is, and when it was last seen to move.
    pointer: POINT,
    moved: Instant,
    /// Input until this time was the user doing a shortcut.
    own: u32,
    trying: bool,
    later: Option<Later>,
    taxi: Taxi,
    target: Option<Target>,
    rest: Rest,
    /// Counts translations, so that a late answer to an old question is ignored.
    job: u64,
    waiting: Option<Waiting>,
    shown: Option<Shown>,
    undo: Option<Write>,
    /// The language last read in each chat, offered first when the user replies there.
    read: HashMap<String, String>,
    number: u64,
    /// What the bubble is about, and whether it had better go above that.
    anchor: RECT,
    above: bool,
    /// It is about something else than what it was placed for.
    aimed: bool,
    /// The side it went to, and whether it said then that they have to wait.
    is_above: bool,
    waited: bool,
    /// The bubble got smaller, and that took it away from under the pointer, which was here.
    slipped: Option<POINT>,
    /// What the page was told to draw, until it has.
    drawing: Option<Drawing>,
    /// What the page needs for the bubble, before the screen's scale: width, height and least height.
    size: (f64, f64, f64),
    looked: Instant,
    checked: Instant,
    /// When the app was last asked whether what the taxi is beside is still there.
    followed: Instant,
    /// When the text in the user's text box was last read, to see whether it is still the same.
    read_box: Instant,
}

impl Worker {
    fn new(app: Arc<App>, handle: AppHandle, desktop: Desktop, page: Page) -> Result<Self, String> {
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
            page,
            handle,
            desktop,
            front: None,
            presses: None,
            watcher: Watcher::new().map_err(|e| e.to_string())?,
            hands: Hands::default(),
            hands_in: HWND::default(),
            passed: HWND::default(),
            pointer: POINT::default(),
            moved: Instant::now(),
            own: 0,
            trying: false,
            later: None,
            taxi: Taxi::new().map_err(|e| e.to_string())?,
            target: None,
            rest: Rest::new(Instant::now()),
            job: 0,
            waiting: None,
            shown: None,
            undo: None,
            read: HashMap::new(),
            number: 0,
            anchor: RECT::default(),
            above: false,
            aimed: false,
            is_above: false,
            waited: false,
            slipped: None,
            drawing: None,
            size: (0.0, 0.0, 0.0),
            looked: Instant::now(),
            checked: Instant::now(),
            followed: Instant::now(),
            read_box: Instant::now(),
        })
    }

    fn run(&mut self, inbox: &mpsc::Receiver<Event>) {
        self.look_at_front();
        loop {
            self.watch_mouse(false);
            let clicks = self.watcher.wants_mouse();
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
                    FRONT => {
                        self.passed = HWND::default(); // a new window can have the number of an old one
                        self.look_at_front();
                    }
                    taxi::CLICKED => self.taxi_clicked(),
                    _ => drop(unsafe { DispatchMessageW(&message) }),
                }
            }
            self.watch_mouse(true);
            while let Ok(event) = inbox.try_recv() {
                self.handle(event);
            }
            if let Some(presses) = &mut self.presses {
                let asked = presses.look(now(), keys::is_down);
                // In a chat app the page is there already. In others, this is the first sign that they
                // need it, and it may just come in time.
                if self.front.is_some() && presses.is_starting(now()) {
                    self.page.fetch_now();
                }
                self.look_at_hands(input, pointer, clicks);
                if let Some(asked) = asked {
                    self.start(asked);
                }
            }
            // They can press many keys in a second, and each look costs the chat app some work. A bit less
            // than `patience`, or a look would be left out when Windows ends the wait too early.
            let pause = match self.later {
                Some(_) => 15,
                None if self.moves() => 45,
                None => 90,
            };
            if self.looked.elapsed() >= Duration::from_millis(pause) {
                self.looked = Instant::now();
                self.look_at_front(); // in case Windows didn't tell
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
        let ends = matches!(self.shown, Some(Shown::Note(Some(_)))); // without them
        let busy = self.waiting.is_some() || self.drawing.is_some() || ends;
        if !busy && self.is_out_of_use() {
            return 10_000; // a change wakes it up, unless Windows loses that message
        }
        let used = since_input() < AFTER;
        // Without the keys, the time of the last input is all there is to go by. They can type and press
        // the shortcut right after that.
        let guesses = self.guesses() && since_input() < AWAY;
        let held = self.presses.as_ref().and_then(|p| p.wait(now()));
        // Even with nothing to do, because the shortcuts must work again as soon as a chat app is in
        // front, and Windows may have told too early, or couldn't say which app it is.
        let usual = if self.guides() && self.moves() {
            50
        } else if busy || guesses || used && (self.guides() || self.is_visible()) {
            100
        } else {
            500
        };
        held.map_or(usual, |wait| wait.min(usual))
    }

    /// Whether it has to tell typing from clicking without being told about the keys.
    fn guesses(&self) -> bool {
        let shared = self.presses.as_ref().is_some_and(Presses::is_shared);
        shared && !self.watcher.has_keyboard()
    }

    /// No app is on their list, for example, or everything is off. Then only the settings can change that.
    fn is_out_of_use(&self) -> bool {
        let idle = self.presses.is_none() && self.shown.is_none() && self.waiting.is_none();
        idle && !self.trying && self.page.is_gone() && !self.app.settings().is_in_use()
    }

    /// Whether the taxi goes along with the mouse now.
    fn guides(&self) -> bool {
        self.is_listed() && self.app.settings().taxi
    }

    /// Asks for the clicks only while they mean something. Windows gives a message for every move too,
    /// and a mouse can make thousands of those in a second. In a chat app, this thread can be busy when they
    /// click, because it asks the app what is there. It does that once the mouse rests, and then there are
    /// no moves. The first one makes the taxi react at once, and from there on it looks where the mouse is.
    ///
    /// It only stops once all messages are read, so that no click is among them that would be lost.
    fn watch_mouse(&mut self, may_stop: bool) {
        let pointer = pointer();
        if pointer != self.pointer {
            (self.pointer, self.moved) = (pointer, Instant::now());
        }
        // In a chat app without the taxi, keys that Windows knows say all by themselves what they are for.
        let asks = self.watcher.has_keyboard() || self.guides();
        let matters = self.is_listed() && asks || self.guesses();
        let needed = self.presses.as_ref().is_some_and(|presses| {
            (self.trying && self.front.is_none())
                || (matters && !self.moves())
                || self.hands.typed()
                || presses.is_open()
                || self.is_visible()
                || self.drawing.is_some()
                || self.waiting.is_some()
                || self.later.is_some()
        });
        if needed && !self.watcher.wants_mouse() {
            self.hands.skip(keys::last_input(), pointer); // it may have been a click
        }
        if needed || may_stop {
            self.watcher.mouse(needed);
        }
    }

    /// Whether the mouse is on its way.
    fn moves(&self) -> bool {
        self.moved.elapsed() < Duration::from_millis(100)
    }

    /// Ctrl or Shift went down, and a click from here on says that it is for something else. One from
    /// just before Windows was asked for the clicks is still going on.
    fn hear_clicks(&mut self) {
        if self.watcher.has_mouse() {
            return;
        }
        self.watcher.mouse(true);
        if keys::is_clicking()
            && let Some(presses) = &mut self.presses
        {
            presses.clicked();
        }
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
            Input::Clicked | Input::Scrolled => {
                // Where it was a moment ago counts too, as long as they stay there.
                let slipped = self.slipped.is_some_and(|p| bumped(p, pointer));
                self.shown.is_some() && (slipped || inside(self.bubble(), pointer, 0))
            }
            Input::Key { .. } => self.is_own(time),
        };
        let Some(presses) = &mut self.presses else {
            return;
        };
        let mut asked = None;
        match input {
            Input::Clicked | Input::Scrolled => {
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
                let opens = new && presses.is_open();
                if new && !ours && !keys::MODIFIERS.contains(&key) {
                    self.hands.key(presses.writes(key), pointer);
                }
                if opens {
                    self.hear_clicks();
                }
            }
        }
        let mistaken = self.presses.as_mut().is_some_and(Presses::was_mistaken);
        if mistaken && !ours {
            self.take_back();
        }
        let escape = Input::Key {
            key: VK_ESCAPE,
            down: true,
        };
        let closes = matches!(
            self.shown,
            Some(Shown::Written(_) | Shown::Ask(_) | Shown::Note(_))
        );
        if input == escape && (closes || self.is_reading()) {
            self.stop_reading();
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

    /// `input` is the last one, and `pointer` was there before it. Without `clicks`, it can have been one
    /// that Windows didn't tell about, so it doesn't count as a key.
    fn look_at_hands(&mut self, input: u32, pointer: POINT, clicks: bool) {
        if self.watcher.has_keyboard() {
            return self.hands.look(pointer); // it hears the keys and the clicks
        }
        let holds = |p: &Presses| p.wait(now()).is_some();
        let ours = !clicks
            || self.is_own(input)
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
        // Before asking the app for anything, which can take a while.
        self.page.fetch_now();
        self.watcher.mouse(true);
        if asked.read && asked.write {
            // They have typed since they asked about a message, so now it is about that.
            let typed = self.hands.typed();
            let over = typed && self.is_reading();
            // Without a bubble, it is a draft in another window that is still being translated.
            let busy = self.shown.is_some() && (self.later.is_some() || self.waiting.is_some());
            if busy && !over {
                return; // tapped again because it takes a while
            }
            if !typed && self.points_at_reading(pointer()) {
                self.hide();
                self.hands.write(pointer()); // from here on it is about their own text again
                return;
            }
        }
        self.later = None;
        // The bubble says that this undoes, wherever the mouse is by now.
        let undoes = asked.write && matches!(self.shown, Some(Shown::Written(_)));
        self.act(Asked {
            read: asked.read && !undoes,
            ..asked
        });
    }

    /// Whether they are reading a message, or waiting to.
    fn is_reading(&self) -> bool {
        let looks = |l: &Later| matches!(l.what, What::Seen(..));
        matches!(self.shown, Some(Shown::Read(_)))
            || self.later.as_ref().is_some_and(looks)
            || self
                .waiting
                .as_ref()
                .is_some_and(|w| !matches!(w.task, Task::Write(_)))
    }

    fn stop_reading(&mut self) {
        self.waiting = None;
        self.later = None;
        self.hide();
    }

    /// Whether this is on the bubble with a message, or on that message.
    fn points_at_reading(&self, point: POINT) -> bool {
        let Some(Shown::Read(reading)) = &self.shown else {
            return false;
        };
        inside(reading.found.rect, point, 0) || inside(self.bubble(), point, 16)
    }

    /// Does what is waiting for the keys, as soon as it can.
    fn go_on(&mut self) {
        let Some(later) = &self.later else {
            return;
        };
        let needs_keys = || match &later.what {
            What::Seen(look, _) => self.can_copy_from(look.window),
            What::Copy(..) => true,
            What::Put(Write { draft, .. }, _) | What::Undo(draft) => self.is_front(draft.window),
        };
        if self.keys_are_down() && needs_keys() {
            return;
        }
        // Copying keeps this thread busy, and then it couldn't show the bubble.
        let soon = later.since.elapsed() < Duration::from_millis(150);
        if matches!(later.what, What::Copy(..)) && soon && !self.is_visible() {
            return;
        }
        match self.later.take().map(|l| l.what) {
            Some(What::Seen(look, seen)) => self.read_seen(look, seen),
            Some(What::Copy(window, otherwise)) => self.copy_draft(window, otherwise),
            Some(What::Put(write, translation)) => self.write(write, &translation),
            Some(What::Undo(draft)) => self.put_back(draft),
            None => {}
        }
    }

    fn do_later(&mut self, what: What) {
        self.later = Some(Later {
            since: Instant::now(),
            what,
        });
        self.go_on();
    }

    fn act(&mut self, asked: Asked) {
        // With a message in the bubble, a shortcut where there is no other one closes it.
        let closing = matches!(self.shown, Some(Shown::Read(_)));
        if let Some(front) = self.front.as_ref().filter(|f| !f.listed) {
            self.uia.wake(front.window);
        }
        match asked {
            Asked {
                read: true,
                write: true,
            } => {
                if self.hands.typed() {
                    self.press_write(Otherwise::TryOther);
                } else if closing {
                    self.press_read(Otherwise::Quiet);
                } else {
                    self.press_read(Otherwise::TryOther);
                }
            }
            Asked { read: true, .. } if closing => self.press_read(Otherwise::Quiet),
            Asked { read: true, .. } => self.press_read(Otherwise::SayWhy),
            _ => self.press_write(Otherwise::SayWhy),
        }
    }

    /// There was no message, or no draft. `code` says what was missing.
    fn missing(&mut self, read: bool, code: &'static str, otherwise: Otherwise) {
        match otherwise {
            Otherwise::TryOther if read => self.press_write(Otherwise::SayBoth),
            Otherwise::TryOther => self.press_read(Otherwise::SayBoth),
            Otherwise::SayBoth => self.note("nothing", String::new()),
            Otherwise::SayWhy => self.note(code, String::new()),
            Otherwise::Quiet => self.hide(),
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
                    (Task::Look(_), _) => {}
                    (Task::Read { found, chat }, Ok(t)) => self.show_reading(found, chat, t),
                    (Task::Write(write), Ok(t)) => {
                        self.later = Some(Later {
                            since: waiting.since,
                            what: What::Put(write, t.text.plain()),
                        });
                        self.go_on();
                    }
                    // They left, and find their draft as it was.
                    (Task::Write(w), Err(_)) if !self.is_front(w.draft.window) => {}
                    (_, Err(failure)) => self.note(failure.code, failure.detail),
                }
            }
            Event::Seen(job, seen) if job == self.job => {
                if let Some(Task::Look(look)) = self.waiting.take().map(|w| w.task) {
                    self.do_later(What::Seen(look, seen));
                }
            }
            Event::Replied(job, result) if job == self.job => self.show_reply(result),
            Event::Translated(..) | Event::Seen(..) | Event::Replied(..) => {}
            Event::Pick(language) => self.pick(&language),
            Event::PickTo(language) => self.pick_to(&language),
            Event::Copy(part) => self.copy(part),
            Event::Undo => {
                if let Some(Shown::Written(write)) = &self.shown {
                    let draft = write.draft.clone();
                    if draft.is_hidden() {
                        self.show_working(Doing::Undo);
                    }
                    self.do_later(What::Undo(draft));
                }
            }
            Event::Reply => self.reply(),
            Event::Close => {
                self.waiting = None;
                self.later = None;
                self.hide();
            }
            Event::Fit {
                number,
                width,
                height,
                least,
                open,
                over,
            } => {
                self.look_at_front(); // they may have left just now
                // Another page may be on its way instead of the one that said this.
                if number == self.number && self.shown.is_some() && self.page.is_ready() {
                    self.drawing = None;
                    self.size = (width, height, least);
                    self.place(open, over);
                }
            }
            Event::SettingsChanged => {
                let language = self.app.settings().language().to_string();
                self.speak(&language);
                self.passed = HWND::default();
                self.release();
                self.look_at_front();
            }
            // A window handle can go to another thread, its Rust type can't.
            Event::Page(window) => {
                self.page.arrived(window.map(|w| HWND(w as _)));
                if let Some(drawing) = &mut self.drawing {
                    drawing.since = Instant::now();
                    let bubble = drawing.bubble.clone();
                    self.send(bubble);
                }
            }
            Event::FetchPage => self.page.fetch(),
            Event::Try(on) => {
                self.trying = on;
                self.passed = HWND::default();
                self.hands_in = HWND::default();
                self.release();
                self.look_at_front();
            }
        }
    }

    // ---- Which app is in front ----

    fn look_at_front(&mut self) {
        let window = unsafe { GetForegroundWindow() };
        if window == self.page.window() || window.is_invalid() {
            return; // a click on the bubble: the user is still in the chat app
        }
        if window == self.passed && self.shown.is_none() {
            return;
        }
        self.passed = HWND::default();
        let new = !self.is_front(window);
        // What was in the bubble is gone, and everything is off.
        let done = self.is_listed() && self.shown.is_none() && !self.app.settings().can_ask();
        if !new && !done && self.presses.is_some() && (self.is_listed() || !is_full_screen(window))
        {
            return;
        }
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
        let settings = self.app.settings();
        // With everything off, only what is still in the bubble needs it.
        let listed = settings.covers(&exe) && (settings.can_ask() || self.shown.is_some());
        // The taxi never shows there, so without a shortcut there is nothing to do.
        let everywhere = settings.everywhere && settings.has_shortcut();
        let other = everywhere && !exe.is_empty() && !is_full_screen(window);
        if process == std::process::id() || !listed && !other {
            self.release();
            self.front = None;
            // It can still leave the full screen, and Windows can say later which app it is.
            if process == std::process::id() || !everywhere && !exe.is_empty() {
                self.passed = window;
            }
            return;
        }
        self.take_shortcuts();
        self.front = Some(Front {
            window,
            exe,
            listed,
        });
        if new {
            self.park();
            self.hands_are_in(window);
            self.settle();
            if listed {
                self.watcher.mouse(true); // the app can take a while, and they click meanwhile
                self.uia.wake(window); // others only when asked, because it takes them some work
            }
            if let Some(Shown::Offer { draft, .. }) = &self.shown
                && draft.window == window
            {
                self.place(false, false);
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

    fn is_listed(&self) -> bool {
        self.front.as_ref().is_some_and(|f| f.listed)
    }

    fn is_front(&self, window: HWND) -> bool {
        self.front.as_ref().is_some_and(|f| f.window == window)
    }

    /// The bubble holds private text, so it must not stay over the window the user went to, which
    /// they may be showing to others. A draft goes on being translated, for when they come back.
    fn leave(&mut self) {
        self.waiting.take_if(|w| !matches!(w.task, Task::Write(_)));
        self.later.take_if(|l| !matches!(l.what, What::Put(..)));
        if matches!(self.shown, Some(Shown::Offer { .. })) {
            let _ = unsafe { ShowWindow(self.page.window(), SW_HIDE) };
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
            if let Some(Trigger { keys, .. }) = trigger
                && let Keys::Together(s) = keys
                && !held.contains(&s)
                && unsafe { RegisterHotKey(None, id, s.modifiers, s.key) }.is_ok()
            {
                held.push(s);
            }
        }
        let mut all = [read, write].into_iter().flatten();
        self.watcher.keyboard(all.any(Trigger::is_watched));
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

    fn press_read(&mut self, otherwise: Otherwise) {
        let pointer = pointer();
        let on_taxi = self.taxi.place().is_some_and(|t| inside(t, pointer, 0));
        match self.target {
            Some(Target::Message { .. }) if on_taxi => self.read_target(otherwise),
            _ => self.read_at(pointer, otherwise),
        }
    }

    /// The message that the taxi is beside, which may have moved a moment ago. Nothing if it is gone:
    /// better that than another one.
    fn read_target(&mut self, otherwise: Otherwise) {
        let spot = match &self.target {
            Some(Target::Message { words, at, .. }) => self.uia.follow(words, *at),
            _ => None,
        };
        if let Some(spot) = spot {
            self.read_at(spot, otherwise);
        }
    }

    fn read_at(&mut self, pointer: POINT, otherwise: Otherwise) {
        let again = self.points_at_reading(pointer);
        self.stop_reading();
        if again {
            return;
        }
        self.aim_at(pointer, false);
        let Some(window) = self.front.as_ref().map(|f| f.window) else {
            return;
        };
        match uia::read(window, pointer) {
            Ok(found) => {
                self.aim(found.rect, false);
                self.translate_message(found, window);
            }
            Err(ReadError::NoMessage) => self.look(Look {
                window,
                point: pointer,
                otherwise,
            }),
            Err(ReadError::NoText) => self.note("notext", String::new()),
        }
    }

    /// For apps that don't show Windows their text: takes a picture, and finds the message in it on
    /// another thread, so that this one can show the bubble in the meantime.
    fn look(&mut self, look: Look) {
        let exe = self.front.as_ref().map_or("", |f| &f.exe);
        // Discord does show its text, so there is no message here.
        let shot = (!is_discord(exe) && is_over(look.window, look.point))
            .then(|| screen::look_at(look.window, look.point))
            .flatten();
        let Some(shot) = shot else {
            return self.missing(true, "nomessage", look.otherwise);
        };
        self.settle();
        let job = self.wait_for(Task::Look(look));
        self.show_working(Doing::Theirs);
        let desktop = self.desktop.clone();
        std::thread::spawn(move || desktop.send(Event::Seen(job, shot.message())));
    }

    /// Whether the text of this window can only be had by copying it.
    fn can_copy_from(&self, window: HWND) -> bool {
        let exe = self.front.as_ref().map_or("", |f| &f.exe);
        // In any other program, nobody knows what Ctrl+C does.
        self.is_listed() && !is_terminal(exe) && self.uia.shows_nothing(window)
    }

    /// What the user has selected there, or else the message that was on the screen.
    fn read_seen(&mut self, look: Look, seen: Option<(String, RECT)>) {
        let Look {
            window,
            point,
            otherwise,
        } = look;
        if self.hands.went_on() || unsafe { GetForegroundWindow() } != window {
            return self.stop_reading();
        }
        let mut selected = None;
        if self.can_copy_from(window)
            && self.wait_released()
            && let Some(mut clipboard) = Borrowed::new()
        {
            let limit = Duration::from_millis(150);
            selected = clipboard
                .copied(window, limit, || press_in(window, Press::CopySelected))
                .and_then(|raw| message::copied(&draft::visible(&raw)));
        }
        let here = RECT {
            left: point.x - 40,
            top: point.y - 10,
            right: point.x + 40,
            bottom: point.y + 10,
        };
        let rect = seen.as_ref().map_or(here, |(_, rect)| *rect);
        let source = if selected.is_some() {
            Source::Selection
        } else {
            Source::Screen
        };
        let Some(text) = selected.or(seen.and_then(|(text, _)| message::plain(&text))) else {
            self.hide();
            return self.missing(true, "nomessage", otherwise);
        };
        // Below the message, but not to its side: the bubble is already there.
        let anchor = RECT {
            left: point.x,
            right: point.x,
            ..rect
        };
        self.aim(anchor, false);
        let found = Found {
            source,
            text,
            rect,
            in_discord: false,
            whole: None,
        };
        self.translate_message(found, window);
    }

    fn translate_message(&mut self, found: Found, window: HWND) {
        if found.text.plain().chars().count() > LONGEST {
            return self.note("long", String::new());
        }
        let chat = self.chat_key(&draft::chat_name(&crate::uia::title(window)));
        self.ask_about(found, chat, Direction::Theirs);
    }

    fn ask_about(&mut self, found: Found, chat: String, direction: Direction) {
        self.settle();
        self.hands.read();
        let text = found.text.clone();
        let to = self.app.settings().language().to_string();
        self.ask(Task::Read { found, chat }, text, to, direction);
    }

    fn show_reading(&mut self, mut found: Found, chat: String, translation: Translation) {
        if self.hands.went_on() {
            return self.hide();
        }
        // New messages may have pushed it up. The bubble stays where it is: they are reading in it.
        found.rect = self.uia.place_of_message(&found);
        let Translation { from, doubt, text } = translation;
        let settings = self.app.settings();
        let mine = settings.language();
        // What they read or corrected there last, or else what they write there.
        let usual = self.read.get(&chat).or(settings.chats.get(&chat));
        let usual = usual.map(String::as_str).filter(|l| *l != mine);
        let sure = doubt.is_none();
        let from = languages::settled(from, doubt.as_deref(), usual);
        let same_words = || languages::same_words(&text.plain(), &found.text.plain());
        let same = from == Some(mine) || (from.is_none() && same_words());
        if !same
            && sure
            && let Some(from) = from
        {
            self.read.insert(chat.clone(), from.to_string());
        }
        self.shown = Some(Shown::Read(Reading {
            found,
            chat,
            from,
            text,
            same,
            reply: None,
            asking: None,
        }));
        self.draw_reading();
    }

    fn draw_reading(&mut self) {
        let Some(Shown::Read(reading)) = &self.shown else {
            return;
        };
        let settings = self.app.settings();
        let to = settings.language().to_string();
        let original = reading.found.text.clone();
        let source = reading.found.source;
        let can_select = self.is_listed();
        let bubble = if reading.same {
            Bubble::Same {
                original,
                to,
                source,
                can_select,
            }
        } else {
            Bubble::Read {
                original,
                from: reading.from,
                to,
                text: reading.text.clone(),
                source,
                can_select,
                can_reply: settings.engine.is_some_and(Engine::can_reply),
                reply: reading.reply.clone(),
            }
        };
        self.draw(bubble);
    }

    /// Has a reply written to the message in the bubble. It goes to the clipboard: only the user
    /// knows where it belongs.
    fn reply(&mut self) {
        let Some(Shown::Read(reading)) = &mut self.shown else {
            return;
        };
        if matches!(reading.reply, Some(Answer::Busy { .. })) {
            return;
        }
        reading.reply = Some(Answer::Busy {
            clipboard: clipboard::number(),
        });
        let (text, from) = (reading.found.text.plain(), reading.from);
        self.job += 1;
        let (app, desktop, job) = (self.app.clone(), self.desktop.clone(), self.job);
        reading.asking = Some(Asking::about(async move {
            let result = translate::reply(&app, &text, from).await;
            desktop.send(Event::Replied(job, result));
        }));
        self.draw_reading();
    }

    fn show_reply(&mut self, result: Result<Reply, Failure>) {
        // Closed in the meantime: then the clipboard isn't for this anymore.
        if let Some(Shown::Read(reading)) = &mut self.shown {
            let same = matches!(reading.reply, Some(Answer::Busy { clipboard: before }) if before == clipboard::number());
            let mut copying = None;
            reading.reply = Some(match result {
                Ok(reply) => {
                    copying = same.then(|| copy(&reply.text));
                    let copied = matches!(copying, Some(Ok(())));
                    Answer::Written { reply, copied }
                }
                Err(failure) => Answer::Failed(failure),
            });
            self.draw_reading();
            if let Some(how) = copying {
                self.say_copied(Part::Reply, how.err());
            }
        }
    }

    // ---- Writing ----

    fn press_write(&mut self, otherwise: Otherwise) {
        self.stop_reading();
        self.aim_at(pointer(), true);
        let Some(window) = self.front.as_ref().map(|f| f.window) else {
            return;
        };
        let draft = self.uia.draft(window);
        if !matches!(draft, Err(DraftError::Hidden)) {
            return self.use_draft(draft, otherwise);
        }
        if !self.is_listed() {
            // The keys that would copy and paste there can do anything in a program that isn't a chat.
            return if self.hands.typed() {
                self.note("notlisted", String::new())
            } else {
                self.missing(false, "notlisted", otherwise)
            };
        }
        self.aim(bottom_of(window), true);
        self.show_working(Doing::Mine);
        self.do_later(What::Copy(window, otherwise));
    }

    fn copy_draft(&mut self, window: HWND, otherwise: Otherwise) {
        let mut draft = Err(DraftError::Hidden);
        if self.wait_released() {
            draft = self.uia.hidden_draft(window, |what| press_in(window, what));
            self.settle();
        }
        if unsafe { GetForegroundWindow() } != window {
            return self.stop_reading(); // what was copied may be from somewhere else
        }
        self.use_draft(draft, otherwise);
    }

    fn use_draft(&mut self, draft: Result<Draft, DraftError>, otherwise: Otherwise) {
        let now = match draft {
            Ok(draft) => draft,
            Err(DraftError::Clipboard) => return self.note("clipboard", String::new()),
            Err(DraftError::Composing) => return self.note("composing", String::new()),
            Err(why) => {
                let code = match why {
                    DraftError::NothingCopied => "nothingcopied",
                    DraftError::Empty => "nodraft",
                    _ => "notextbox",
                };
                return self.missing(false, code, otherwise);
            }
        };
        self.aim(now.rect, true);
        if let Some(undo) = &self.undo
            && self.uia.same_box(&undo.draft, &now)
            && undo.draft.text == now.text
        {
            if now.is_hidden() {
                self.show_working(Doing::Undo); // pasting takes a moment
            }
            return self.do_later(What::Undo(now));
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

    fn put_back(&mut self, draft: Draft) {
        let Some(original) = self.undo.as_ref().map(|u| u.original.clone()) else {
            return; // edited since they asked for it
        };
        match self.put(&draft, &original) {
            Ok(()) => {
                self.undo = None;
                self.hide();
            }
            // Still there for another try, as long as the text in the box stays the same.
            Err(why) => self.offer(why, draft, true, original),
        }
    }

    fn ask_language(&mut self, write: Write) {
        let settings = self.app.settings();
        let mine = settings.language();
        // First the language last read here, then the ones used in other chats, then common ones.
        let mut first: Vec<String> = Vec::new();
        let read = self.read.get(&self.chat_key(&write.draft.chat)).cloned();
        let mut used: Vec<_> = settings.chats.values().cloned().collect();
        used.sort();
        let common = languages::LANGUAGES.iter().map(|l| l.to_string());
        for language in read.into_iter().chain(used).chain(common) {
            if language != mine && !first.contains(&language) {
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

    /// Has everything outside the settings window speak this language.
    fn speak(&mut self, language: &str) {
        self.page.send("language", language);
        window::name_tray_menu(&self.handle, language);
    }

    /// Reads messages in this language from here on, and the one in the bubble again.
    fn pick_to(&mut self, language: &str) {
        let known = languages::LANGUAGES.contains(&language);
        if !known || !matches!(self.shown, Some(Shown::Read(_))) {
            return;
        }
        let change = |s: &mut Settings| s.my_language = Some(language.to_string());
        if let Err(e) = self.app.update_settings(change) {
            return self.note(e.code, e.detail);
        }
        let _ = self.handle.emit_to("settings", "changed", ());
        self.speak(language);
        if let Some(Shown::Read(reading)) = self.shown.take() {
            // The bubble said what it is in, or they did.
            let from = reading.from.filter(|l| *l != language);
            let direction = from.map_or(Direction::Theirs, Direction::TheirsIn);
            self.ask_about(reading.found, reading.chat, direction);
        }
    }

    /// The language a message is really in, the first language for a chat, or another one for a draft
    /// that is already translated.
    fn pick(&mut self, language: &str) {
        let Some(language) = languages::LANGUAGES.iter().find(|l| **l == language) else {
            return;
        };
        if matches!(self.shown, Some(Shown::Read(_))) {
            if let Some(Shown::Read(reading)) = self.shown.take() {
                let direction = Direction::TheirsIn(language);
                self.ask_about(reading.found, reading.chat, direction);
            }
            return;
        }
        let Some(Shown::Ask(write) | Shown::Written(write)) = &self.shown else {
            return;
        };
        let write = write.clone();
        let key = self.chat_key(&write.draft.chat);
        if let Err(e) = self
            .app
            .update_settings(|s| drop(s.chats.insert(key, language.to_string())))
        {
            return self.note(e.code, e.detail);
        }
        self.translate(Write {
            to: language.to_string(),
            ..write
        });
    }

    fn translate(&mut self, write: Write) {
        let (text, to) = (write.original.as_str().into(), write.to.clone());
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
            from: settings.language().to_string(),
            to: write.to.clone(),
            original: write.original.as_str().into(),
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

    /// Turns the draft into this, if the user is still exactly where they were.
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
        // Between two windows, none is in front.
        if self.page.is_ready() && unsafe { GetForegroundWindow() } == self.page.window() {
            // They clicked in the bubble, which can take the focus. Give it back.
            let _ = unsafe { SetForegroundWindow(draft.window) };
            std::thread::sleep(Duration::from_millis(60));
        }
        if self.presses.is_none() || !self.wait_released() {
            return Err(Blocked::Changed);
        }
        let in_place = || self.uia.has_focus(draft);
        if draft.is_hidden() {
            // They can have taken the app off the list, and `front` can still be another one.
            let exe = exe_of(process_of(draft.window));
            if !self.app.settings().covers(&exe) {
                return Err(Blocked::Changed);
            }
            let held = keys::pressed();
            if held.iter().any(|k| presses::edits(*k)) {
                return Err(Blocked::Changed);
            }
            let wanted = self.watcher.wants_keyboard();
            self.watcher.keyboard(true);
            if !self.watcher.listen() {
                self.watcher.keyboard(wanted);
                return Err(Blocked::Changed);
            }
            // This also takes our shortcuts and Escape, which stop it like any other key.
            let quiet = || self.watcher.is_quiet(&held);
            // Letting go of the selection is safe, and necessary, even when they are typing.
            let may = |what| what == Press::Unselect || quiet();
            let press = |what| in_place() && may(what) && keys::press_keys(what);
            let untouched = || in_place() && quiet();
            let result = self.uia.replace_hidden(draft, new, untouched, press);
            self.watcher.keyboard(wanted);
            return result;
        }
        // Elsewhere a typed line break may send, and a typed emoji may get lost. Pasted ones don't.
        let mut clipboard = None;
        if new.contains(|c| c == '\n' || c > '\u{ffff}') && !draft.in_discord() {
            clipboard = Some(Borrowed::new().ok_or(Blocked::Clipboard)?);
        }
        let clipboard = RefCell::new(clipboard);
        let ready = |text: &str| match &mut *clipboard.borrow_mut() {
            Some(clipboard) if !text.is_empty() => {
                clipboard.put(text) && clipboard.noticed(in_place)
            }
            _ => true,
        };
        let left = Cell::new(false);
        let type_text = |text: &str| {
            // Asking the text box what is selected can take a moment.
            left.set(unsafe { GetForegroundWindow() } != draft.window);
            !left.get()
                && match &*clipboard.borrow() {
                    _ if text.is_empty() => keys::press_keys(Press::Delete),
                    Some(clipboard) => clipboard.is_unchanged() && keys::press_keys(Press::Paste),
                    None => keys::type_text(text),
                }
        };
        let result = self.uia.replace(draft, new, in_place, ready, type_text);
        if left.get() {
            return Err(Blocked::Changed); // and nothing was typed
        }
        result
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

    fn ask(&mut self, task: Task, text: Marked, to: String, direction: Direction) {
        let doing = match task {
            Task::Write(_) => Doing::Mine,
            _ => Doing::Theirs,
        };
        let job = self.wait_for(task);
        self.show_working(doing);
        let (app, desktop) = (self.app.clone(), self.desktop.clone());
        let asking = Asking::about(async move {
            let result = translate::translate(&app, &text, &to, direction).await;
            desktop.send(Event::Translated(job, result));
        });
        if let Some(waiting) = &mut self.waiting {
            waiting.asking = Some(asking);
        }
    }

    /// From now on, only the answer to this counts.
    fn wait_for(&mut self, task: Task) -> u64 {
        self.job += 1;
        self.waiting = Some(Waiting {
            since: Instant::now(),
            task,
            asking: None,
        });
        self.job
    }

    // ---- The bubble ----

    fn aim_at(&mut self, pointer: POINT, above: bool) {
        let anchor = RECT {
            left: pointer.x,
            top: pointer.y,
            right: pointer.x,
            bottom: pointer.y + 20,
        };
        self.aim(anchor, above);
    }

    fn aim(&mut self, anchor: RECT, above: bool) {
        self.anchor = anchor;
        self.above = above;
        self.aimed = true;
    }

    fn note(&mut self, code: &'static str, detail: String) {
        let failure = Failure::with(code, detail);
        let fix = failure.fixed_in_settings();
        let end = (!fix).then(|| Instant::now() + Duration::from_secs(5));
        let detail = failure.detail;
        self.settle(); // a click from before it was there isn't about it
        self.show(Shown::Note(end), Bubble::Note { code, detail, fix });
    }

    fn copy(&mut self, part: Part) {
        let text = match (part, &self.shown) {
            (Part::Original, _) => self.original(),
            (Part::Text, Some(Shown::Offer { text, .. })) => Some(text.clone()),
            (Part::Text, Some(Shown::Read(r))) => Some(copied(&r.found, &r.text)),
            (Part::Reply, Some(Shown::Read(r))) => match &r.reply {
                Some(Answer::Written { reply, .. }) => Some(reply.text.clone()),
                _ => None,
            },
            _ => None,
        };
        let Some(text) = text else {
            return;
        };
        let failure = copy(&text).err();
        if failure.is_none() {
            match &mut self.shown {
                Some(Shown::Offer { .. }) => return self.hide(),
                Some(Shown::Read(reading)) => {
                    // It only says how to paste the reply while that is on the clipboard.
                    if let Some(Answer::Written { copied, .. }) = &mut reading.reply
                        && *copied != (part == Part::Reply)
                    {
                        *copied = part == Part::Reply;
                        self.draw_reading();
                    }
                }
                _ => {}
            }
        }
        self.say_copied(part, failure);
    }

    /// The bubble stays as it is if that failed: it may have the only copy of the text.
    fn say_copied(&mut self, part: Part, failure: Option<Failure>) {
        self.page.send("copied", Copied { part, failure });
    }

    fn show(&mut self, shown: Shown, bubble: Bubble) {
        self.shown = Some(shown);
        self.draw(bubble);
    }

    /// Right away, so that they see that their shortcut worked, and what it does.
    fn show_working(&mut self, doing: Doing) {
        let task = self.waiting.as_ref().map(|w| &w.task);
        let bubble = Bubble::Working {
            doing,
            original: task.and_then(Task::original),
            source: match task {
                Some(Task::Read { found, .. }) => Some(found.source),
                _ => None,
            },
        };
        self.show(Shown::Working, bubble);
    }

    /// What the bubble shows a translation of, or will. For the clipboard.
    fn original(&self) -> Option<String> {
        match (&self.shown, &self.later) {
            (Some(Shown::Read(r)), _) => Some(copied(&r.found, &r.found.text)),
            (Some(Shown::Written(write)), _) => Some(write.original.clone()),
            (Some(Shown::Working), Some(later)) => match &later.what {
                What::Put(write, _) => Some(write.original.clone()),
                _ => None,
            },
            (Some(Shown::Working), None) => self.waiting.as_ref()?.task.copied(),
            _ => None,
        }
    }

    /// The page draws it, then answers with `Fit`, and only then it appears.
    fn draw(&mut self, bubble: Bubble) {
        self.drawing = Some(Drawing {
            bubble: bubble.clone(),
            since: Instant::now(),
            tries: 1,
        });
        self.send(bubble);
    }

    fn send(&mut self, bubble: Bubble) {
        if !self.page.is_ready() {
            self.page.fetch(); // and once it is there, it gets the latest one
            if let Some(why) = self.page.problem() {
                std::thread::spawn(move || window::complain(&why));
            }
            return;
        }
        self.number += 1;
        let number = self.number;
        self.page.send("bubble", Numbered { number, bubble });
    }

    /// The page can stop answering, for example when its process has crashed. Then nothing would show
    /// until the app is started again.
    fn draw_again(&mut self) {
        let Some(drawing) = &mut self.drawing else {
            return;
        };
        if drawing.since.elapsed() < Duration::from_secs(1) || self.page.is_coming() {
            return;
        }
        // Without giving up, the shortcut would go on being about a bubble that no one sees. An offer
        // has text that is nowhere else.
        if drawing.tries > 5 && !matches!(self.shown, Some(Shown::Offer { .. })) {
            return self.stop_reading();
        }
        drawing.since = Instant::now();
        drawing.tries += 1;
        if drawing.tries % 3 == 0 && self.page.is_ready() {
            return self.page.renew();
        }
        let bubble = drawing.bubble.clone();
        self.send(bubble);
    }

    fn hide(&mut self) {
        self.drawing = None;
        self.slipped = None;
        if self.shown.take().is_some() {
            let _ = unsafe { ShowWindow(self.page.window(), SW_HIDE) };
            self.page.clear();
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

    fn is_visible(&self) -> bool {
        unsafe { IsWindowVisible(self.page.window()) }.as_bool()
    }

    /// Below the message or above the text box, inside the screen it is on. After that, it stays
    /// there as well as it can. Only beside a text box it follows that. `reading` says whether they
    /// opened the original, `over` whether what changed is above the button they pressed.
    fn place(&mut self, reading: bool, over: bool) {
        let text_box = self.shown_draft().map(|d| self.uia.place_of(d));
        // The window may have moved to another screen in the meantime.
        self.anchor = text_box.unwrap_or(self.anchor);
        let (old, pointer) = (self.bubble(), pointer());
        let visible = self.is_visible();
        let held = visible && inside(old, pointer, 0);
        let by_text_box = text_box.is_some() || self.above;
        let new = !visible || by_text_box || (self.aimed && !held);
        let waits = matches!(self.shown, Some(Shown::Working));
        unsafe {
            let monitor = MonitorFromRect(&self.anchor, MONITOR_DEFAULTTONEAREST);
            let mut info = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            let _ = GetMonitorInfoW(monitor, &mut info);
            let scale = scale_of(self.anchor);
            let real = |v: f64| (v * scale).ceil() as i32;
            let size = Size {
                width: real(self.size.0),
                height: real(self.size.1),
                least: real(self.size.2),
                edge: real(12.0),
            };
            let (anchor, screen) = (self.anchor, info.rcWork);
            let to = if new {
                if !visible || self.aimed {
                    self.is_above = place::is_above(self.above, anchor, size.height, screen);
                }
                place::beside(anchor, self.is_above, size, screen)
            } else {
                let answered = self.waited && !waits;
                let step = if answered {
                    Step::Answer { reading }
                } else if over {
                    Step::Over
                } else {
                    Step::More
                };
                place::change(old, step, self.is_above, size, screen, pointer)
            };
            self.aimed = false;
            self.waited = waits;
            if held {
                self.slipped = (!inside(to, pointer, 0)).then_some(pointer);
            }
            // Beside a text box, the edge at that box stays, so only the other side can grow.
            let room = match (by_text_box, self.is_above) {
                (true, true) => 0,
                (true, false) => screen.bottom - screen.top,
                (false, _) => place::room(to, screen),
            };
            let room = f64::from(room) / scale;
            self.page.send("room", room);
            let (x, y) = (to.left, to.top);
            if MonitorFromWindow(self.page.window(), MONITOR_DEFAULTTONULL) != monitor {
                // First onto that screen, because Windows resizes a window that changes scale.
                let quiet = SWP_NOACTIVATE | SWP_NOSIZE;
                let _ = SetWindowPos(self.page.window(), Some(HWND_TOPMOST), x, y, 0, 0, quiet);
            }
            if !visible {
                self.forget_taps(); // a tap from before it was there isn't about it
            }
            let away = matches!(&self.shown, Some(Shown::Offer { draft, .. }) if !self.is_front(draft.window));
            let show = SWP_NOACTIVATE | if away { SWP_NOZORDER } else { SWP_SHOWWINDOW };
            let (width, height) = (to.right - x, to.bottom - y);
            let _ = SetWindowPos(
                self.page.window(),
                Some(HWND_TOPMOST),
                x,
                y,
                width,
                height,
                show,
            );
        }
    }

    /// Takes the bubble away when it no longer fits what is on screen.
    fn watch(&mut self) {
        // They came back while it still translates their text.
        if self.shown.is_none()
            && let Some(Task::Write(write)) = self.waiting.as_ref().map(|w| &w.task)
            && self.is_front(write.draft.window)
        {
            self.aim(self.uia.place_of(&write.draft), true);
            self.show_working(Doing::Mine);
        }
        // A bit less than the pause between two looks, for the same reason.
        if self.checked.elapsed() < Duration::from_millis(80) {
            return;
        }
        self.checked = Instant::now();
        self.watcher.renew();
        self.draw_again();
        if self.is_listed() && since_input() < AWAY {
            self.page.fetch();
        } else if self.shown.is_none() && self.waiting.is_none() && self.later.is_none() {
            if self.app.settings().is_in_use() || self.trying {
                self.page.rest();
            } else {
                self.page.stop();
            }
        }
        // Also while an offer waits for them to come back to its window.
        if self.drawing.is_none() && !self.is_visible() {
            self.page.doze();
        }
        // Asking for the text costs the chat app some work, and it only changes when they do something
        // there. Now and then even so, because the app may be slow.
        let used = since_input() < AFTER;
        let due = used || self.read_box.elapsed() > Duration::from_secs(1);
        if due {
            self.read_box = Instant::now();
        }
        // Sent or edited: the user's own text no longer belongs to what is in the box. While the bubble
        // says that it does, that is seen below.
        let shows = matches!(self.shown, Some(Shown::Written(_)));
        if used && !shows {
            self.check_undo();
        }
        // An app that doesn't show Windows its text gives no other sign that something changed.
        let over = match &self.shown {
            // It stays when the mouse moves away, because they may still be reading. A click or a turn
            // of the wheel somewhere else means that they are done.
            Some(Shown::Read(_)) => self.hands.went_on(),
            Some(Shown::Working) => self.is_reading() && self.hands.went_on(),
            // Sent, edited or another chat: there is nothing left to put back.
            Some(Shown::Written(write) | Shown::Ask(write)) => {
                self.hands.went_on()
                    || (due && !self.uia.same_text(&write.draft))
                    || (write.draft.is_hidden() && self.hands.touched())
            }
            Some(Shown::Note(end)) => {
                self.hands.went_on() || end.is_some_and(|e| Instant::now() > e)
            }
            // This has text that is nowhere else, so only they can close it.
            Some(Shown::Offer { draft, .. }) => !unsafe { IsWindow(Some(draft.window)) }.as_bool(),
            None => false,
        };
        // Some apps empty the box only a while after it was sent.
        if over && shows {
            self.check_undo();
        }
        let moved = |d| !same_rect(self.uia.place_of(d), self.anchor);
        if over && self.is_reading() {
            self.stop_reading();
        } else if over {
            self.hide();
        } else if self.is_visible() && self.shown_draft().is_some_and(moved) {
            self.place(false, false);
        }
    }

    /// Forgets the user's own text once what it became was sent or edited.
    fn check_undo(&mut self) {
        let gone = |u: &Write| self.is_front(u.draft.window) && self.uia.is_gone(&u.draft);
        if self.undo.as_ref().is_some_and(gone) {
            self.undo = None;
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
        let _ = unsafe { GetWindowRect(self.page.window(), &mut bubble) };
        bubble
    }

    // ---- The taxi ----

    /// Puts the taxi beside what the next shortcut would translate, or takes it away.
    fn guide(&mut self) {
        // While one message is in the bubble, they may want the next one.
        let shown = !matches!(self.shown, Some(Shown::Read(_)) | None);
        let busy = shown || self.waiting.is_some() || self.later.is_some();
        let front = self.front.as_ref().filter(|f| f.listed && !busy);
        let front = front.map(|f| f.window);
        let wanted = || self.app.settings().taxi && since_input() < AWAY;
        let Some(window) = front.filter(|_| wanted()) else {
            return self.park();
        };
        let mut pointer = pointer();
        let place = self.taxi.place();
        let on_taxi = place.is_some_and(|t| inside(t, pointer, 2));
        if let Some(Target::Message { at, .. }) = &self.target
            && on_taxi
        {
            pointer = *at; // they are about to click it, so it is still about the same spot
        }
        // While the mouse moves, it is only looked at more often than this whether it is still there.
        let due = self.followed.elapsed() >= Duration::from_millis(80);
        if due {
            self.followed = Instant::now();
        }
        // Each of these is false right after choosing, or it would go on forever.
        let lost = match &self.target {
            Some(Target::Message { words, at, typed }) => {
                // What belongs to a message can be outside of it, like the buttons above it.
                let on_it = inside(words.rect, pointer, 0) || bumped(*at, pointer);
                !on_it || self.hands.typed() && !typed || due && self.uia.words_moved(words)
            }
            Some(Target::Draft(draft)) => due && !same_rect(self.uia.place_of(draft), draft.rect),
            None => false,
        };
        match self.rest.next(keys::last_input(), lost, Instant::now()) {
            Next::Stay => return,
            Next::Hide => return self.park(),
            Next::Look if on_taxi && !lost => return,
            Next::Look => {}
        }
        self.target = self.next_target(window, pointer);
        let mut place = RECT::default();
        let _ = unsafe { GetWindowRect(window, &mut place) };
        let shown = match &self.target {
            Some(Target::Message { words, .. }) => words.words.map(|w| {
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
            self.rest.found_nothing(Instant::now());
        }
    }

    fn park(&mut self) {
        self.taxi.hide();
        self.target = None;
    }

    /// The same choice as in `act`, without reading what a message says.
    fn next_target(&self, window: HWND, pointer: POINT) -> Option<Target> {
        // Only where it is matters here, not what it says.
        let place = |d: Draft| {
            let mut draft = d.with_text(String::new());
            draft.rect = self.uia.place_of(&draft);
            Target::Draft(draft)
        };
        let typed = self.hands.typed();
        let draft = || self.uia.draft(window).ok().map(place);
        let message = || {
            // Only Discord says where a message ends. Its pages in a browser all have its name.
            let exe = self.front.as_ref().map_or("", |f| &f.exe);
            let free = (is_discord(exe) || uia::title(window).contains("Discord"))
                && is_over(window, pointer)
                && !self.points_at_reading(pointer);
            let words = free.then(|| self.uia.words_at(pointer))?;
            Some(Target::Message {
                words: words?,
                at: pointer,
                typed,
            })
        };
        if typed {
            draft().or_else(message)
        } else {
            message().or_else(draft)
        }
    }

    fn taxi_clicked(&mut self) {
        self.taxi.hide();
        self.page.fetch_now();
        self.watcher.mouse(true);
        match self.target {
            Some(Target::Message { .. }) => self.read_target(Otherwise::SayWhy),
            Some(Target::Draft(_)) => self.press_write(Otherwise::SayWhy),
            None => {}
        }
        self.park();
    }
}

/// If the user is still there.
fn press_in(window: HWND, what: Press) -> bool {
    let front = unsafe { GetForegroundWindow() };
    front == window && keys::press_keys(what)
}

/// The way that it is pasted best. Discord makes formatted text of Markdown again.
fn copied(found: &Found, text: &Marked) -> String {
    if found.in_discord {
        text.markdown()
    } else {
        text.plain()
    }
}

fn copy(text: &str) -> Result<(), Failure> {
    let copied = arboard::Clipboard::new().and_then(|mut c| c.set_text(text));
    copied.map_err(|e| Failure::with("copy", e))
}

/// In the time that Windows gives to messages.
fn now() -> u32 {
    unsafe { GetTickCount() }
}

/// How long nobody has touched the keyboard or the mouse, in milliseconds.
fn since_input() -> u32 {
    since(keys::last_input(), now())
}

/// The clock starts again at 0 after 49 days. A time that is later than now happened just now: an app
/// that types for them can give its keys any time.
fn since(time: u32, now: u32) -> u32 {
    let past = now.wrapping_sub(time);
    if past > u32::MAX / 2 { 0 } else { past }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_question_is_given_up_when_nobody_waits_for_the_answer() {
        let (working, stopped) = mpsc::channel::<()>();
        let asking = Asking::about(async move {
            let _working = working;
            std::future::pending::<()>().await;
        });
        let soon = Duration::from_millis(100);
        assert_eq!(
            stopped.recv_timeout(soon),
            Err(mpsc::RecvTimeoutError::Timeout)
        );
        drop(asking);
        let limit = Duration::from_secs(20);
        assert_eq!(
            stopped.recv_timeout(limit),
            Err(mpsc::RecvTimeoutError::Disconnected)
        );
    }

    #[test]
    fn an_input_can_seem_to_come_from_the_future() {
        assert_eq!(since(1_000, 3_500), 2_500);
        assert_eq!(since(3_500, 1_000), 0);
        assert_eq!(since(u32::MAX - 99, 400), 500, "the clock started again");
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
}
