//! The bubble's window with its page. That takes several times as much memory as the rest of the app, so
//! it is only there while someone may need it.

use crate::desktop::{Desktop, Event};
use serde::Serialize;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
use webview2_com::Microsoft::Web::WebView2::Win32::{ICoreWebView2_3, ICoreWebView2Controller};
use webview2_com::TrySuspendCompletedHandler;
use windows::Win32::Foundation::HWND;
use windows::core::Interface;

/// How long it stays after it was last needed, for the next message or the next look at the chat.
const KEEP: Duration = Duration::from_secs(5 * 60);
/// How long it stays awake after a bubble. By then it has drawn that there is nothing in it any more.
const AWAKE: Duration = Duration::from_secs(10);
/// It takes about half a second. Much longer than this, and it won't come any more.
const LONGEST: Duration = Duration::from_secs(20);
/// How long to leave it after it couldn't be made.
const PAUSE: Duration = Duration::from_secs(5);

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
    pub fn fetch(&mut self) {
        self.needed = Instant::now();
        let failed = matches!(self.state, State::Failed(at) if at.elapsed() < PAUSE);
        if self.is_ready() || self.is_coming() || failed {
            return;
        }
        let late = matches!(self.state, State::Coming(_));
        self.state = State::Coming(Instant::now());
        let (handle, desktop) = (self.handle.clone(), self.desktop.clone());
        // On its own thread, because making it waits for the main one.
        std::thread::spawn(move || {
            if late {
                free(&handle);
            }
            if make(&handle).is_err() {
                desktop.send(Event::Page(None));
            }
        });
    }

    /// It is there, or could not be made.
    pub fn arrived(&mut self, window: Option<HWND>) {
        self.used = Instant::now();
        self.window = window.unwrap_or_default();
        self.state = window.map_or(State::Failed(Instant::now()), |_| State::Ready);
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
        if self.is_ready() && self.needed.elapsed() > self.keep {
            self.free();
        }
    }

    /// It is there, but does nothing any more, so it needs another one.
    pub fn renew(&mut self) {
        self.free();
        self.fetch();
    }
}

fn free(handle: &AppHandle) {
    if let Some(page) = handle.get_webview_window(LABEL) {
        let _ = page.destroy();
    }
}

/// Never takes the focus: the user stays in the chat app's text box.
fn make(handle: &AppHandle) -> tauri::Result<()> {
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
