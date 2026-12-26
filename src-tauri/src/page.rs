//! The bubble's window with its page. That takes several times as much memory as the rest of the app, so
//! it is only there while someone may need it.

use crate::desktop::{Desktop, Event};
use serde::Serialize;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
use webview2_com::Microsoft::Web::WebView2::Win32::{ICoreWebView2_3, ICoreWebView2Controller};
use webview2_com::TrySuspendCompletedHandler;
use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::IsWindow};
use windows::core::Interface;

/// How long it stays after it was last needed, for the next message or the next look at the chat. Asleep
/// it costs next to nothing, but every new one takes two seconds of a processor.
const KEEP: Duration = Duration::from_secs(30 * 60);
/// How long it stays awake after a bubble. By then it has drawn that there is nothing in it any more.
const AWAKE: Duration = Duration::from_secs(10);
/// It takes about half a second. Much longer than this, and it won't come any more.
const LONGEST: Duration = Duration::from_secs(20);
/// How long to leave it after it couldn't be made, for the first time. Then it is twice as long each time.
const PAUSE: Duration = Duration::from_secs(1);

const LABEL: &str = "bubble";

#[derive(Debug, Clone, Copy, PartialEq)]
enum State {
    Gone,
    /// Asked for at this time.
    Coming(Instant),
    /// It couldn't be made at this time.
    Failed(Instant),
    /// It draws what it is sent.
    Ready,
    /// The same, but it has to wake up first. Until then, Windows can have most of its memory back.
    Asleep,
}

pub struct Page {
    handle: AppHandle,
    desktop: Desktop,
    state: State,
    window: HWND,
    needed: Instant,
    keep: Duration,
    used: Instant,
    failures: Failures,
}

/// What went wrong since it last worked.
#[derive(Default)]
struct Failures {
    count: u32,
    /// To say it, if there is a need to.
    why: Option<String>,
    told: bool,
}

impl Failures {
    /// Once can happen, while Windows updates its browser for example.
    fn add(&mut self, why: String) {
        self.count += 1;
        self.why = (self.count > 1 && !self.told).then_some(why);
    }

    fn tell(&mut self) -> Option<String> {
        let why = self.why.take();
        self.told |= why.is_some();
        why
    }

    /// How long to leave it before the next try, if nobody waits for it.
    fn pause(&self) -> Duration {
        PAUSE * (1 << self.count.min(9))
    }
}

impl Page {
    pub fn new(handle: AppHandle, desktop: Desktop, keep: Option<Duration>) -> Self {
        Self {
            handle,
            desktop,
            state: State::Gone,
            window: HWND::default(),
            needed: Instant::now(),
            keep: keep.unwrap_or(KEEP),
            used: Instant::now(),
            failures: Failures::default(),
        }
    }

    /// None is a window that doesn't exist, which Windows knows how to answer about.
    pub fn window(&self) -> HWND {
        self.window
    }

    pub fn is_ready(&self) -> bool {
        matches!(self.state, State::Ready | State::Asleep)
    }

    /// Whether it may still be on its way.
    pub fn is_coming(&self) -> bool {
        matches!(self.state, State::Coming(since) if since.elapsed() < LONGEST)
    }

    /// Gets it ready, if it isn't yet, because someone may need it soon. It says so with `Event::Page`.
    /// If that keeps failing, it takes up to eight minutes until it tries again.
    pub fn fetch(&mut self) {
        self.fetch_after(self.failures.pause());
    }

    /// The same, but someone is waiting for it.
    pub fn fetch_now(&mut self) {
        self.fetch_after(PAUSE);
    }

    fn fetch_after(&mut self, pause: Duration) {
        self.needed = Instant::now();
        self.give_up();
        let failed = matches!(self.state, State::Failed(at) if at.elapsed() < pause);
        if self.is_ready() || self.is_coming() || failed {
            return;
        }
        self.state = State::Coming(Instant::now());
        self.failures.why = None;
        let (handle, desktop) = (self.handle.clone(), self.desktop.clone());
        // On its own thread, because making it waits for the main one.
        std::thread::spawn(move || {
            free(&handle); // the last one may never have come far enough
            if let Err(e) = make(&handle) {
                desktop.send(Event::Page(Err(e.to_string())));
            }
        });
    }

    /// It is there, or could not be made.
    pub fn arrived(&mut self, window: Result<HWND, String>) {
        match window {
            // One that was given up can still say this after its end.
            Ok(_) if matches!(self.state, State::Gone | State::Failed(_)) => {}
            Ok(window) if unsafe { IsWindow(Some(window)) }.as_bool() => {
                self.used = Instant::now();
                self.window = window;
                self.state = State::Ready;
                self.failures = Failures::default();
            }
            Err(why) if matches!(self.state, State::Coming(_)) => {
                self.state = State::Failed(Instant::now());
                self.failures.add(why);
            }
            _ => {}
        }
    }

    /// If it should have been there long ago.
    fn give_up(&mut self) {
        if matches!(self.state, State::Coming(_)) && !self.is_coming() {
            self.arrived(Err("The page of the bubble did not load.".into()));
            free(&self.handle);
        }
    }

    /// Why nothing can be shown, to say it in another way. Once, until it worked again.
    pub fn problem(&mut self) -> Option<String> {
        self.failures.tell()
    }

    fn free(&mut self) {
        self.window = HWND::default();
        self.state = State::Gone;
        free(&self.handle);
    }

    /// Someone may need it for some more time.
    pub fn keep(&mut self) {
        self.needed = Instant::now();
    }

    /// Even while it is on its way: it listens before it is ready.
    pub fn send<T: Serialize + Clone>(&mut self, event: &str, what: T) {
        self.used = Instant::now();
        if self.state == State::Asleep {
            self.state = State::Ready;
            self.control(|c| unsafe { c.SetIsVisible(true) });
        }
        let _ = self.handle.emit_to(LABEL, event, what);
    }

    /// Takes everything out of it. Otherwise it would go on moving out of sight, and hold what they read.
    pub fn clear(&mut self) {
        self.keep();
        self.send("bubble", ());
    }

    /// Has it do nothing until it is sent something, if that was a while ago. Not while there is a bubble.
    /// It thinks that it is visible, because it isn't told about its window.
    pub fn doze(&mut self) {
        if self.state == State::Ready && self.used.elapsed() > AWAKE.min(self.keep / 2) {
            self.state = State::Asleep;
            self.control(|c| unsafe {
                c.SetIsVisible(false)?;
                let done = TrySuspendCompletedHandler::create(Box::new(|_, _| Ok(())));
                c.CoreWebView2()?
                    .cast::<ICoreWebView2_3>()?
                    .TrySuspend(&done)
            });
        }
    }

    /// In the order of what it is sent.
    fn control(&self, change: fn(ICoreWebView2Controller) -> windows::core::Result<()>) {
        if let Some(page) = self.handle.get_webview_window(LABEL) {
            // An older WebView2 doesn't know how to sleep. Then it is just hidden.
            let _ = page.with_webview(move |page| drop(change(page.controller())));
        }
    }

    /// Frees its memory if nobody needed it for a while.
    pub fn rest(&mut self) {
        self.give_up();
        if self.is_ready() && self.needed.elapsed() > self.keep {
            self.free();
        }
    }

    /// Frees its memory now, because nobody can ask for anything. One on its way is freed once it is there.
    pub fn stop(&mut self) {
        self.give_up();
        if self.is_ready() {
            self.free();
        }
    }

    /// Whether there is none, and none on its way.
    pub fn is_gone(&self) -> bool {
        matches!(self.state, State::Gone | State::Failed(_))
    }

    /// It is there, but does nothing any more, so it needs another one.
    pub fn renew(&mut self) {
        self.free();
        self.fetch_now();
    }
}

fn free(handle: &AppHandle) {
    if let Some(page) = handle.get_webview_window(LABEL) {
        let _ = page.destroy();
    }
}

/// Never takes the focus: the user stays in the chat app's text box.
pub fn make(handle: &AppHandle) -> tauri::Result<()> {
    // The last one can still be on its way out.
    let start = Instant::now();
    while handle.get_webview_window(LABEL).is_some() && start.elapsed() < LONGEST {
        std::thread::sleep(Duration::from_millis(5));
    }
    WebviewWindowBuilder::new(handle, LABEL, WebviewUrl::App("bubble.html".into()))
        .title("WordTaxi bubble")
        .inner_size(400.0, 120.0)
        .visible(false)
        .focused(false)
        .focusable(false)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .build()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn they_are_told_once_that_it_keeps_failing() {
        let mut failures = Failures::default();
        failures.add("first".into());
        assert_eq!(failures.tell(), None);
        failures.add("second".into());
        assert_eq!(failures.tell().as_deref(), Some("second"));
        failures.add("third".into());
        assert_eq!(failures.tell(), None);
    }

    #[test]
    fn it_is_tried_less_and_less_often() {
        let mut failures = Failures::default();
        let pauses = [2, 4, 8, 16, 32, 64, 128, 256, 512, 512].map(Duration::from_secs);
        for pause in pauses {
            failures.add(String::new());
            assert_eq!(failures.pause(), pause);
        }
    }
}
