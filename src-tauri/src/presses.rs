//! Tells a double-tap, a hold and a single press apart, and gets the keys from Windows.

use crate::keys::{MINE, MODIFIERS, Shortcut};
use serde::{Deserialize, Serialize};
use std::{cell::Cell, ops::RangeInclusive};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM},
        UI::{
            Input::{
                GetRawInputData, GetRegisteredRawInputDevices, HRAWINPUT, KeyboardAndMouse::*,
                RAWINPUT, RAWINPUTDEVICE, RAWINPUTDEVICE_FLAGS, RAWINPUTHEADER, RID_INPUT,
                RIDEV_INPUTSINK, RIDEV_REMOVE, RIM_TYPEKEYBOARD, RIM_TYPEMOUSE,
                RegisterRawInputDevices,
            },
            WindowsAndMessaging::{
                CreateWindowExW, DestroyWindow, DispatchMessageW, HWND_MESSAGE, MSG, PM_REMOVE,
                PeekMessageW, RI_KEY_BREAK, RI_MOUSE_BUTTON_1_DOWN, RI_MOUSE_BUTTON_2_DOWN,
                RI_MOUSE_BUTTON_3_DOWN, RI_MOUSE_BUTTON_4_DOWN, RI_MOUSE_BUTTON_5_DOWN,
                RI_MOUSE_HWHEEL, RI_MOUSE_WHEEL, WINDOW_EX_STYLE, WINDOW_STYLE, WM_INPUT,
            },
        },
    },
    core::{Result, w},
};

/// The longest that a tap can take, and the shortest hold, in milliseconds.
const TAP: u32 = 300;
const HOLD: u32 = 500;
/// A worn key can go down twice in one press.
const BOUNCE: u32 = 40;
/// Keys on Japanese keyboards that switch between two states. Windows counts one of the two as down.
const SWITCHES: RangeInclusive<u16> = 0xF0..=0xF6;
/// A letter that is held longer than this is not being typed: they hold it to talk in a voice chat, or
/// Windows missed that it was let go.
const RESTING: u32 = 2000;
/// By then Windows knows that a key is down, which it can tell us about a moment earlier.
const KNOWN: u32 = 200;

/// The longest time from one tap to the next. People who need more time have told Windows so.
pub fn longest_gap() -> u32 {
    unsafe { GetDoubleClickTime() }.max(400)
}

/// What the user does with the keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Way {
    Twice,
    Hold,
    Once,
    /// The job has no shortcut. The keys stay, for when the user wants them back.
    Off,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Keys {
    /// Ctrl or Shift, which can't be a shortcut in Windows without another key.
    Alone(VIRTUAL_KEY),
    Together(Shortcut),
}

/// What starts one of the two jobs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Trigger {
    pub way: Way,
    pub keys: Keys,
}

/// The same as it is saved and shown.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Gesture {
    pub way: Way,
    pub keys: String,
}

impl Default for Gesture {
    fn default() -> Self {
        Self {
            way: Way::Twice,
            keys: "Ctrl".into(),
        }
    }
}

impl Gesture {
    /// None if it is off. The error is a code that the settings window explains.
    pub fn trigger(&self) -> std::result::Result<Option<Trigger>, &'static str> {
        if self.way == Way::Off {
            return Ok(None);
        }
        let keys = match self.keys.as_str() {
            // One press of it is a part of every other shortcut.
            "Ctrl" | "Shift" if self.way == Way::Once => return Err("onlyalone"),
            "Ctrl" => Keys::Alone(VK_CONTROL),
            "Shift" => Keys::Alone(VK_SHIFT),
            text => Keys::Together(Shortcut::parse(text)?),
        };
        Ok(Some(Trigger {
            way: self.way,
            keys,
        }))
    }
}

impl Trigger {
    /// Whether Windows has no shortcut for this, so that the keys must be watched.
    pub fn is_watched(self) -> bool {
        matches!(self.keys, Keys::Alone(_))
    }

    /// Whether one of the two would already act on the first press of the other.
    pub fn clashes(self, other: Self) -> bool {
        let once = self.way == Way::Once || other.way == Way::Once;
        self.keys == other.keys && self.way != other.way && once
    }
}

/// Which jobs the user asked for. Both, if both have the same trigger.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Asked {
    pub read: bool,
    pub write: bool,
}

#[derive(Clone, Copy)]
struct Down {
    keys: Keys,
    since: u32,
    second: bool,
}

/// How far a double-tap or hold has come.
#[derive(Clone, Copy, Default)]
struct Progress {
    down: Option<Down>,
    /// The first tap, and when it began.
    tapped: Option<(Keys, u32)>,
}

impl Progress {
    fn start(&mut self, keys: Keys, time: u32, gap: u32) -> bool {
        let second = self.tapped.take().is_some_and(|(before, began)| {
            before == keys && (BOUNCE..=gap).contains(&time.wrapping_sub(began))
        });
        self.down = Some(Down {
            keys,
            since: time,
            second,
        });
        second
    }
}

fn is_in(key: VIRTUAL_KEY, ranges: &[RangeInclusive<VIRTUAL_KEY>]) -> bool {
    let mut ranges = ranges.iter();
    ranges.any(|range| (range.start().0..=range.end().0).contains(&key.0))
}

fn types(key: VIRTUAL_KEY) -> bool {
    let keys = [
        VK_BACK..=VK_BACK,
        VK_RETURN..=VK_RETURN,
        VK_SPACE..=VK_SPACE,
        VK_DELETE..=VK_DELETE,
        VK_0..=VK_Z,
        VK_NUMPAD0..=VK_DIVIDE,
        VK_OEM_1..=VK_OEM_102,
        VK_PROCESSKEY..=VK_PACKET,
    ];
    is_in(key, &keys)
}

fn erases_or_moves(key: VIRTUAL_KEY) -> bool {
    // From the space bar over Page Up and Home to the arrows.
    let keys = [
        VK_BACK..=VK_TAB,
        VK_RETURN..=VK_RETURN,
        VK_SPACE..=VK_DOWN,
        VK_DELETE..=VK_DELETE,
    ];
    is_in(key, &keys)
}

/// Whether this key or button, held in a text box, goes on changing the text or what is selected.
pub fn edits(key: VIRTUAL_KEY) -> bool {
    key == VK_LBUTTON || types(key) || erases_or_moves(key)
}

/// Goes by the time at which Windows got each key, so it doesn't matter if this thread is late.
pub struct Presses {
    read: Option<Trigger>,
    write: Option<Trigger>,
    /// The longest time from one tap to the next.
    gap: u32,
    /// The keys that are down, and since when.
    held: Vec<(VIRTUAL_KEY, u32)>,
    alone: Progress,
    together: Progress,
    /// The key of a hold that has already counted, while it stays down.
    used: Option<VIRTUAL_KEY>,
    mistaken: bool,
    /// What came before this doesn't count.
    from: u32,
}

impl Presses {
    /// `held` are the keys that are already down.
    pub fn new(
        read: Option<Trigger>,
        write: Option<Trigger>,
        held: Vec<VIRTUAL_KEY>,
        now: u32,
    ) -> Self {
        Self {
            read,
            write,
            gap: longest_gap(),
            held: held.into_iter().map(|k| (k, now)).collect(),
            alone: Progress::default(),
            together: Progress::default(),
            used: None,
            mistaken: false,
            from: now,
        }
    }

    fn asked(&self, keys: Keys, way: Way) -> Option<Asked> {
        let now = Some(Trigger { way, keys });
        let asked = Asked {
            read: self.read == now,
            write: self.write == now,
        };
        (asked.read || asked.write).then_some(asked)
    }

    /// Forgets every tap and hold, and what is still on its way from before now.
    pub fn forget(&mut self, now: u32) {
        self.alone = Progress::default();
        self.together = Progress::default();
        self.from = now;
    }

    fn is_old(&self, time: u32) -> bool {
        time.wrapping_sub(self.from) > u32::MAX / 2
    }

    /// Something else came while a key was down: it was for that.
    fn end_alone(&mut self) {
        self.alone = Progress::default();
        self.mistaken |= self.used.take().is_some();
    }

    /// Whether the last hold turned out to be the start of something else, like Ctrl+C.
    pub fn was_mistaken(&mut self) -> bool {
        std::mem::take(&mut self.mistaken)
    }

    pub fn is_held(&self, key: VIRTUAL_KEY) -> bool {
        self.held.iter().any(|(k, _)| *k == key)
    }

    /// A key went down or up, wherever.
    pub fn key(&mut self, key: VIRTUAL_KEY, down: bool, time: u32) -> Option<Asked> {
        let keys = Keys::Alone(key);
        let old = self.is_old(time);
        if down {
            if self.is_held(key) {
                return None; // it repeats while it is held
            }
            let busy = |&(k, since): &(VIRTUAL_KEY, u32)| {
                MODIFIERS.contains(&k) || erases_or_moves(k) || time.wrapping_sub(since) < RESTING
            };
            if self.is_mine(key) && !self.held.iter().any(busy) && !old {
                self.alone.start(keys, time, self.gap);
            } else {
                self.end_alone();
            }
            if !SWITCHES.contains(&key.0) {
                self.held.push((key, time));
            }
            return None;
        }
        self.held.retain(|(k, _)| *k != key);
        self.used.take_if(|k| *k == key);
        let was = self.alone.down.take_if(|d| d.keys == keys && !old)?;
        match time.wrapping_sub(was.since) {
            HOLD.. => self.asked(keys, Way::Hold),
            0..=TAP if was.second => self.asked(keys, Way::Twice),
            0..=TAP => {
                self.alone.tapped = Some((keys, was.since));
                None
            }
            _ => None,
        }
    }

    /// Whether this is Ctrl or Shift, and one of the shortcuts is that key alone.
    pub fn is_mine(&self, key: VIRTUAL_KEY) -> bool {
        let mut all = [self.read, self.write].into_iter().flatten();
        all.any(|t| t.keys == Keys::Alone(key))
    }

    /// Whether this key changes the text in a text box, with the keys that are held now.
    pub fn writes(&self, key: VIRTUAL_KEY) -> bool {
        let with = |k| self.is_held(k);
        // Together they are AltGr, which types.
        let shortcut = with(VK_CONTROL) != with(VK_MENU) || with(VK_LWIN) || with(VK_RWIN);
        if shortcut {
            return key == VK_V && with(VK_CONTROL);
        }
        types(key)
    }

    /// Whether they did the first half of a double press just now, if this key event was the last one.
    fn is_half_done(&self) -> bool {
        let twice = |(keys, _)| self.asked(keys, Way::Twice).is_some();
        self.alone.tapped.is_some_and(twice) || self.together.tapped.is_some_and(twice)
    }

    /// Whether they may be in the middle of one of our shortcuts, so that something can be got ready.
    pub fn is_starting(&self, now: u32) -> bool {
        let holds = |p: &Progress| {
            let long = |d: &Down| now.wrapping_sub(d.since) > TAP;
            let down = p.down.filter(long);
            down.is_some_and(|d| self.asked(d.keys, Way::Hold).is_some())
        };
        self.is_half_done() || holds(&self.alone) || holds(&self.together)
    }

    /// Whether a click could still show that Ctrl or Shift is for something else, like Ctrl+click.
    pub fn is_open(&self) -> bool {
        self.alone.down.is_some() || self.alone.tapped.is_some() || self.used.is_some()
    }

    /// Whether one shortcut does both jobs, so that what they touched last decides.
    pub fn is_shared(&self) -> bool {
        self.read.is_some() && self.read == self.write
    }

    /// The keys to wait for before this app types anything, besides Ctrl, Shift and Alt.
    pub fn others(&self) -> Vec<VIRTUAL_KEY> {
        let other = |t: Trigger| match t.keys {
            Keys::Together(shortcut) => Some(VIRTUAL_KEY(shortcut.key as u16)),
            Keys::Alone(_) => None,
        };
        [self.read, self.write]
            .into_iter()
            .flatten()
            .filter_map(other)
            .collect()
    }

    /// A click or a turn of the wheel: Ctrl was for that.
    pub fn clicked(&mut self) {
        self.end_alone();
    }

    /// Windows says that the shortcut of one of the jobs was pressed.
    pub fn shortcut(&mut self, reads: bool, time: u32) -> Option<Asked> {
        self.alone = Progress::default();
        if self.is_old(time) {
            return None;
        }
        let keys = if reads { self.read } else { self.write }?.keys;
        let once = self.asked(keys, Way::Once);
        if once.is_some() {
            return once;
        }
        if self.together.start(keys, time, self.gap) {
            let twice = self.asked(keys, Way::Twice);
            if twice.is_some() {
                self.together = Progress::default();
                return twice;
            }
        }
        self.together.tapped = Some((keys, time));
        None
    }

    /// To call at least every `wait`, after all keys that Windows has for us.
    pub fn look(&mut self, now: u32, is_down: impl Fn(VIRTUAL_KEY) -> bool) -> Option<Asked> {
        // Windows doesn't always tell that a key was let go, while it is locked for example.
        self.held
            .retain(|(k, since)| now.wrapping_sub(*since) < KNOWN || is_down(*k));
        if self.used.is_some_and(|k| !self.is_held(k)) {
            self.used = None;
        }
        if let Some(down) = self.together.down
            && let Keys::Together(shortcut) = down.keys
            && !is_down(VIRTUAL_KEY(shortcut.key as u16))
        {
            self.together.down = None; // Windows doesn't say when a shortcut is let go
        }
        let long = |d: &mut Down| now.wrapping_sub(d.since) >= HOLD;
        // The second press can still be on its way to us.
        let last = self.gap + KNOWN;
        let progress = [&mut self.alone, &mut self.together];
        let held = progress.into_iter().find_map(|p| {
            p.tapped
                .take_if(|(_, began)| now.wrapping_sub(*began) > last);
            let held = p.down.take_if(long)?;
            p.tapped = None;
            Some(held.keys)
        })?;
        let asked = self.asked(held, Way::Hold)?;
        if let Keys::Alone(key) = held {
            self.used = Some(key);
        }
        Some(asked)
    }

    /// How long until the next `look`, in milliseconds. None if nothing is held.
    pub fn wait(&self, now: u32) -> Option<u32> {
        let left = |d: Down| {
            let held = now.wrapping_sub(d.since);
            let next = if held > TAP { HOLD } else { TAP + 1 }; // for `is_starting`
            next.saturating_sub(held)
        };
        let alone = self.alone.down.map(left);
        let together = self.together.down.map(|d| left(d).min(50));
        [alone, together].into_iter().flatten().min()
    }
}

/// What Windows tells about the keyboard or the mouse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Input {
    Key {
        key: VIRTUAL_KEY,
        down: bool,
    },
    Clicked,
    /// They turned the wheel.
    Scrolled,
}

/// Asks Windows for the keys, also when they go to another app. Windows gives them to one window in
/// each program, the last that asked. Tauri asks for them when it starts, and doesn't use them.
pub struct Watcher {
    window: HWND,
    /// Whether Windows agreed, if they are asked for.
    keyboard: Option<bool>,
    mouse: Option<bool>,
    /// They used one of the two since `listen`.
    used: Cell<bool>,
}

const KEYBOARD: u16 = 6;
const MOUSE: u16 = 2;

impl Watcher {
    /// For the thread that calls it: that is where the messages go.
    pub fn new() -> Result<Self> {
        let window = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                w!("WordTaxi keys"),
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
        }?;
        Ok(Self {
            window,
            keyboard: None,
            mouse: None,
            used: Cell::new(false),
        })
    }

    pub fn keyboard(&mut self, on: bool) {
        if self.keyboard.is_some() != on {
            let done = self.register(KEYBOARD, on);
            self.keyboard = on.then_some(done);
        }
    }

    pub fn has_keyboard(&self) -> bool {
        self.keyboard == Some(true)
    }

    pub fn mouse(&mut self, on: bool) {
        if self.mouse.is_some() != on {
            let done = self.register(MOUSE, on);
            self.mouse = on.then_some(done);
        }
    }

    pub fn has_mouse(&self) -> bool {
        self.mouse == Some(true)
    }

    /// Whether the clicks are asked for, also if Windows refused.
    pub fn wants_mouse(&self) -> bool {
        self.mouse.is_some()
    }

    /// Whether the keys are asked for, also if Windows refused.
    pub fn wants_keyboard(&self) -> bool {
        self.keyboard.is_some()
    }

    /// From here on, `is_quiet` knows what the user does, for while this thread takes no messages.
    /// What they did until now is forgotten. False if Windows tells nothing about it.
    pub fn listen(&mut self) -> bool {
        self.mouse(true);
        self.renew();
        self.is_quiet(&[]);
        self.used.set(false);
        self.keyboard == Some(true) && self.mouse == Some(true)
    }

    /// Whether they pressed no key and clicked nowhere since `listen`. Ctrl and the like do nothing
    /// alone, and `held` are keys that they were already holding.
    pub fn is_quiet(&self, held: &[VIRTUAL_KEY]) -> bool {
        let mut message = MSG::default();
        let window = Some(self.window);
        while unsafe { PeekMessageW(&mut message, window, WM_INPUT, WM_INPUT, PM_REMOVE) }.as_bool()
        {
            let counts = match input(message.lParam) {
                Some(Input::Key { key, down }) => {
                    down && !MODIFIERS.contains(&key) && !held.contains(&key)
                }
                Some(Input::Clicked) => true,
                Some(Input::Scrolled) | None => false,
            };
            unsafe { DispatchMessageW(&message) }; // Windows frees it there
            self.used.set(self.used.get() || counts);
        }
        !self.used.get()
    }

    /// Asks again for what Windows refused or gave to another window of this program. Without this, no
    /// shortcut would work until the user changes windows.
    pub fn renew(&mut self) {
        if self.keyboard.is_some() && !self.gets(KEYBOARD) {
            self.keyboard = Some(self.register(KEYBOARD, true));
        }
        if self.mouse.is_some() && !self.gets(MOUSE) {
            self.mouse = Some(self.register(MOUSE, true));
        }
    }

    fn gets(&self, usage: u16) -> bool {
        let mut all = [RAWINPUTDEVICE::default(); 16];
        let mut room = all.len() as u32;
        let size = size_of::<RAWINPUTDEVICE>() as u32;
        let count =
            unsafe { GetRegisteredRawInputDevices(Some(all.as_mut_ptr()), &mut room, size) };
        let all = all.get(..count as usize).unwrap_or_default();
        all.iter()
            .any(|d| (d.usUsagePage, d.usUsage, d.hwndTarget) == (1, usage, self.window))
    }

    fn register(&self, usage: u16, on: bool) -> bool {
        let (flags, window) = if on {
            (RIDEV_INPUTSINK, self.window)
        } else {
            (RIDEV_REMOVE, HWND::default())
        };
        let device = RAWINPUTDEVICE {
            usUsagePage: 1,
            usUsage: usage,
            dwFlags: RAWINPUTDEVICE_FLAGS(flags.0),
            hwndTarget: window,
        };
        unsafe { RegisterRawInputDevices(&[device], size_of::<RAWINPUTDEVICE>() as u32) }.is_ok()
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        self.keyboard(false);
        self.mouse(false);
        let _ = unsafe { DestroyWindow(self.window) };
    }
}

/// What a WM_INPUT message is about. None for mouse moves and for what this app types itself.
pub fn input(message: LPARAM) -> Option<Input> {
    let mut raw = RAWINPUT::default();
    let mut size = size_of::<RAWINPUT>() as u32;
    let read = unsafe {
        GetRawInputData(
            HRAWINPUT(message.0 as _),
            RID_INPUT,
            Some((&raw mut raw).cast()),
            &mut size,
            size_of::<RAWINPUTHEADER>() as u32,
        )
    };
    if read == u32::MAX || read == 0 {
        return None;
    }
    if raw.header.dwType == RIM_TYPEKEYBOARD.0 {
        let key = unsafe { raw.data.keyboard };
        // 255 is a part of a longer code, not a key.
        let real = key.VKey != 255 && key.ExtraInformation != MINE as u32;
        return real.then_some(Input::Key {
            key: VIRTUAL_KEY(key.VKey),
            down: u32::from(key.Flags) & RI_KEY_BREAK == 0,
        });
    }
    if raw.header.dwType != RIM_TYPEMOUSE.0 {
        return None;
    }
    let flags = u32::from(unsafe { raw.data.mouse.Anonymous.Anonymous.usButtonFlags });
    let buttons = RI_MOUSE_BUTTON_1_DOWN
        | RI_MOUSE_BUTTON_2_DOWN
        | RI_MOUSE_BUTTON_3_DOWN
        | RI_MOUSE_BUTTON_4_DOWN
        | RI_MOUSE_BUTTON_5_DOWN;
    if flags & buttons != 0 {
        Some(Input::Clicked)
    } else if flags & (RI_MOUSE_WHEEL | RI_MOUSE_HWHEEL) != 0 {
        Some(Input::Scrolled)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CTRL: Keys = Keys::Alone(VK_CONTROL);
    const BOTH: Option<Asked> = asked(true, true);
    const READ: Option<Asked> = asked(true, false);
    const WRITE: Option<Asked> = asked(false, true);

    const fn asked(read: bool, write: bool) -> Option<Asked> {
        Some(Asked { read, write })
    }

    fn presses(read: (Way, Keys), write: (Way, Keys)) -> Presses {
        let [read, write] = [read, write].map(|(way, keys)| Some(Trigger { way, keys }));
        Presses {
            gap: 500,
            ..Presses::new(read, write, Vec::new(), 0)
        }
    }

    fn twice_ctrl() -> Presses {
        presses((Way::Twice, CTRL), (Way::Twice, CTRL))
    }

    fn together(text: &str) -> (Shortcut, Keys) {
        let shortcut = Shortcut::parse(text).unwrap();
        (shortcut, Keys::Together(shortcut))
    }

    impl Presses {
        fn tap(&mut self, key: VIRTUAL_KEY, at: u32, length: u32) -> Option<Asked> {
            assert_eq!(self.key(key, true, at), None);
            self.key(key, false, at + length)
        }
    }

    #[test]
    fn asks_again_for_the_keys_when_another_window_got_them() {
        let mut watcher = Watcher::new().unwrap();
        watcher.renew();
        assert!(!watcher.gets(KEYBOARD) && !watcher.gets(MOUSE), "unasked");
        watcher.keyboard(true);
        assert!(watcher.gets(KEYBOARD) && !watcher.gets(MOUSE));
        let mut other = Watcher::new().unwrap();
        other.keyboard(true);
        assert!(!watcher.gets(KEYBOARD));
        watcher.renew();
        assert!(watcher.gets(KEYBOARD) && watcher.has_keyboard());
        drop(other); // takes them away for the whole program
        assert!(!watcher.gets(KEYBOARD));
        watcher.renew();
        assert!(watcher.gets(KEYBOARD) && !watcher.gets(MOUSE));
        watcher.keyboard(false);
        watcher.renew();
        assert!(!watcher.gets(KEYBOARD));
    }

    #[test]
    fn two_taps_are_a_double_tap() {
        let mut p = twice_ctrl();
        assert_eq!(p.tap(VK_CONTROL, 1000, 80), None);
        assert_eq!(p.tap(VK_CONTROL, 1200, 80), BOTH);
        assert_eq!(
            p.tap(VK_CONTROL, 1400, 80),
            None,
            "a third tap is a new first one"
        );
        assert_eq!(p.tap(VK_CONTROL, 1600, 80), BOTH);
    }

    #[test]
    fn knows_the_first_half_of_a_double_press() {
        let mut p = twice_ctrl();
        assert!(!p.is_half_done());
        p.tap(VK_CONTROL, 1000, 80);
        assert!(p.is_half_done());
        p.tap(VK_CONTROL, 1200, 80);
        assert!(!p.is_half_done(), "it is done");
        p.key(VK_CONTROL, true, 3000);
        p.tap(VK_C, 3050, 50);
        p.key(VK_CONTROL, false, 3150);
        assert!(!p.is_half_done(), "they copied something");
        let mut hold = presses((Way::Hold, CTRL), (Way::Hold, CTRL));
        hold.tap(VK_CONTROL, 1000, 80);
        assert!(!hold.is_half_done(), "one tap is no part of a hold");
        let (_, keys) = together("Ctrl+E");
        let mut p = presses((Way::Twice, keys), (Way::Once, CTRL));
        assert_eq!(p.shortcut(true, 1000), None);
        assert!(p.is_half_done());
    }

    #[test]
    fn a_click_matters_only_after_a_key_of_a_shortcut() {
        let mut p = twice_ctrl();
        assert!(!p.is_open());
        p.tap(VK_C, 900, 50);
        assert!(!p.is_open());
        p.key(VK_CONTROL, true, 1000);
        assert!(p.is_open(), "it can be Ctrl+click");
        p.key(VK_CONTROL, false, 1080);
        assert!(p.is_open(), "or a tap before a click");
        p.clicked();
        assert!(!p.is_open());
        assert_eq!(p.tap(VK_CONTROL, 1200, 80), None);
        assert_eq!(p.tap(VK_CONTROL, 1400, 80), BOTH);
        assert!(!p.is_open());
        let mut hold = presses((Way::Hold, CTRL), (Way::Hold, CTRL));
        hold.key(VK_CONTROL, true, 1000);
        assert_eq!(hold.look(1000 + HOLD, |_| true), BOTH);
        assert!(hold.is_open(), "a zoom with the wheel takes it back");
    }

    #[test]
    fn a_tap_that_nothing_came_after_is_forgotten() {
        let up = |_| false;
        let mut p = twice_ctrl();
        p.tap(VK_CONTROL, 1000, 80);
        assert_eq!(p.look(1500, up), None);
        assert!(p.is_open() && p.is_half_done());
        assert_eq!(
            p.tap(VK_CONTROL, 1500, 80),
            BOTH,
            "in time, but late to hear"
        );
        p.tap(VK_CONTROL, 3000, 80);
        p.look(3000 + p.gap + KNOWN + 1, up);
        assert!(!p.is_open() && !p.is_half_done());
        let (_, keys) = together("Ctrl+E");
        let mut p = presses((Way::Twice, keys), (Way::Twice, CTRL));
        p.shortcut(true, 1000);
        p.tap(VK_C, 1300, 50);
        assert!(p.is_half_done(), "other keys don't change that");
        p.look(2000, up);
        assert!(!p.is_half_done());
    }

    #[test]
    fn a_key_held_to_talk_does_not_stop_them() {
        let talk = VIRTUAL_KEY(u16::from(b'V'));
        for (key, held, expected) in [
            (talk, RESTING, BOTH),
            (talk, 300, None),
            (VK_BACK, RESTING, None),
            (VK_LEFT, RESTING, None),
            (VK_SHIFT, RESTING, None),
        ] {
            let mut p = twice_ctrl();
            p.key(key, true, 1000);
            p.tap(VK_CONTROL, 1000 + held, 80);
            let second = p.tap(VK_CONTROL, 1200 + held, 80);
            assert_eq!(second, expected, "{key:?} held for {held} ms");
        }
    }

    #[test]
    fn slow_long_or_bouncing_taps_are_not() {
        for (second, length) in [(501, 80), (200, 301), (BOUNCE - 1, 5)] {
            let mut p = twice_ctrl();
            p.tap(VK_CONTROL, 1000, 10);
            assert_eq!(p.tap(VK_CONTROL, 1000 + second, length), None, "{second}");
        }
    }

    #[test]
    fn the_clock_may_start_again_between_taps() {
        let mut p = twice_ctrl();
        p.forget(u32::MAX - 200);
        assert_eq!(p.tap(VK_CONTROL, u32::MAX - 100, 60), None);
        assert_eq!(p.key(VK_CONTROL, true, 50), None);
        assert_eq!(p.key(VK_CONTROL, false, 100), BOTH);
    }

    #[test]
    fn copy_and_paste_are_not_a_double_tap() {
        let mut p = twice_ctrl();
        for (at, key) in [(1000, VK_C), (1200, VK_V)] {
            p.key(VK_CONTROL, true, at);
            p.tap(key, at + 20, 30);
            assert_eq!(p.key(VK_CONTROL, false, at + 80), None);
        }
        // Copy, and then only a tap.
        p.key(VK_CONTROL, true, 1300);
        p.key(VK_C, true, 1320);
        p.key(VK_CONTROL, false, 1340);
        p.key(VK_C, false, 1350);
        assert_eq!(p.tap(VK_CONTROL, 1400, 50), None);
    }

    #[test]
    fn another_key_or_a_click_between_the_taps_cancels() {
        let mut p = twice_ctrl();
        p.tap(VK_CONTROL, 1000, 80);
        p.tap(VK_C, 1100, 20);
        assert_eq!(p.tap(VK_CONTROL, 1200, 80), None);
        p.clicked();
        assert_eq!(p.tap(VK_CONTROL, 1400, 80), None);
        p.key(VK_CONTROL, true, 1600);
        p.clicked(); // Ctrl and the wheel, to zoom
        assert_eq!(p.key(VK_CONTROL, false, 1680), None);
        assert_eq!(p.tap(VK_CONTROL, 1800, 80), None);
        assert_eq!(p.tap(VK_CONTROL, 2000, 80), BOTH, "and then it works again");
    }

    #[test]
    fn a_letter_let_go_late_does_not_cancel() {
        let mut p = twice_ctrl();
        p.key(VK_C, true, 900);
        assert_eq!(p.tap(VK_CONTROL, 950, 40), None, "it is still down");
        p.key(VK_C, false, 995);
        p.tap(VK_CONTROL, 1000, 80);
        assert_eq!(p.tap(VK_CONTROL, 1200, 80), BOTH);
    }

    #[test]
    fn with_shift_held_ctrl_is_not_alone() {
        let mut p = twice_ctrl();
        p.key(VK_SHIFT, true, 900);
        p.tap(VK_CONTROL, 1000, 80);
        assert_eq!(p.tap(VK_CONTROL, 1200, 80), None);
    }

    #[test]
    fn a_hold_starts_while_the_key_is_down() {
        let mut p = presses((Way::Twice, CTRL), (Way::Hold, CTRL));
        let down = |_| true;
        p.key(VK_CONTROL, true, 1000);
        assert_eq!(p.wait(1100), Some(TAP + 1 - 100), "to get something ready");
        assert!(!p.is_starting(1000 + TAP) && p.is_starting(1001 + TAP));
        assert_eq!(p.wait(1400), Some(100));
        p.key(VK_CONTROL, true, 1300); // repeats
        assert_eq!(p.look(1499, down), None);
        assert_eq!(p.look(1500, down), WRITE);
        assert_eq!(p.look(1600, down), None, "only once");
        assert_eq!(p.wait(1600), None);
        assert_eq!(p.key(VK_CONTROL, false, 3000), None);
        p.tap(VK_CONTROL, 4000, 80);
        assert_eq!(p.tap(VK_CONTROL, 4200, 80), READ);
    }

    #[test]
    fn a_hold_counts_even_if_this_thread_was_busy() {
        let mut p = presses((Way::Hold, CTRL), (Way::Hold, CTRL));
        assert_eq!(p.tap(VK_CONTROL, 1000, 700), BOTH);
    }

    #[test]
    fn a_job_without_a_shortcut_is_never_asked_for() {
        let mut p = twice_ctrl();
        assert!(p.is_shared());
        p.read = None;
        assert!(!p.is_shared());
        p.tap(VK_CONTROL, 1000, 80);
        assert_eq!(p.tap(VK_CONTROL, 1200, 80), WRITE);
        p.write = None;
        p.tap(VK_CONTROL, 2000, 80);
        assert_eq!(p.tap(VK_CONTROL, 2200, 80), None);
        p.key(VK_CONTROL, true, 3000);
        assert_eq!(p.look(3600, |_| true), None);
        assert!(!p.is_mine(VK_CONTROL) && p.others().is_empty() && !p.is_shared());
        assert_eq!(
            (p.shortcut(true, 4000), p.shortcut(false, 4000)),
            (None, None)
        );
    }

    #[test]
    fn another_key_ends_a_hold() {
        let mut p = presses((Way::Hold, CTRL), (Way::Hold, CTRL));
        p.key(VK_CONTROL, true, 1000);
        p.key(VK_C, true, 1200);
        assert_eq!(p.look(1600, |_| true), None);
        assert_eq!(p.key(VK_CONTROL, false, 1700), None);
    }

    #[test]
    fn shortcuts_that_windows_knows_work_all_three_ways() {
        let (e, keys_e) = together("Ctrl+E");
        let (_, keys_r) = together("Alt+R");
        let (e_reads, r_writes) = (true, false);
        let mut p = presses((Way::Once, keys_e), (Way::Twice, keys_r));
        assert!(!p.read.unwrap().is_watched() && !p.write.unwrap().is_watched());
        assert_eq!(p.shortcut(e_reads, 1000), READ);
        assert_eq!(p.shortcut(e_reads, 1100), READ, "each press counts");
        assert_eq!(p.shortcut(r_writes, 2000), None);
        assert_eq!(p.shortcut(e_reads, 2100), READ);
        assert_eq!(p.shortcut(r_writes, 2200), WRITE);
        assert_eq!(
            p.shortcut(r_writes, 2300),
            None,
            "a third press is a new first one"
        );
        assert_eq!(p.shortcut(r_writes, 2900), None, "too late");

        let mut p = presses((Way::Hold, keys_e), (Way::Twice, keys_e));
        assert_eq!(p.shortcut(e_reads, 1000), None);
        assert!(p.wait(1000).unwrap() <= 50);
        assert_eq!(p.look(1300, |key| u32::from(key.0) == e.key), None);
        assert_eq!(p.look(1500, |key| u32::from(key.0) == e.key), READ);
        assert_eq!(p.shortcut(e_reads, 3000), None);
        assert_eq!(p.look(3050, |_| false), None);
        assert_eq!(p.look(3600, |_| true), None, "it was let go in between");
        assert_eq!(p.shortcut(e_reads, 4000), None);
        assert_eq!(p.shortcut(e_reads, 4200), WRITE);
        assert_eq!(p.look(4800, |_| true), None, "it already did something");
    }

    #[test]
    fn watched_keys_do_not_disturb_shortcuts_that_windows_knows() {
        let (e, keys) = together("Ctrl+E");
        let key = VIRTUAL_KEY(e.key as u16);
        let mut p = presses((Way::Hold, CTRL), (Way::Twice, keys));
        assert!(p.read.unwrap().is_watched());
        p.key(VK_CONTROL, true, 1000);
        p.key(key, true, 1100);
        assert_eq!(p.shortcut(false, 1100), None);
        p.key(key, false, 1150);
        p.key(key, true, 1300);
        assert_eq!(p.shortcut(false, 1300), WRITE);
        assert_eq!(p.look(1900, |_| true), None, "Ctrl was for Ctrl+E");
    }

    #[test]
    fn a_key_that_got_stuck_does_not_stay_in_the_way() {
        let mut p = twice_ctrl();
        p.key(VK_MENU, true, 500); // let go just when another app came to the front
        p.look(900, |_| false);
        p.tap(VK_CONTROL, 1000, 80);
        assert_eq!(p.tap(VK_CONTROL, 1200, 80), BOTH);
    }

    #[test]
    fn a_key_that_windows_does_not_know_yet_stays_held() {
        let mut p = presses((Way::Hold, CTRL), (Way::Hold, CTRL));
        p.key(VK_CONTROL, true, 1000);
        assert_eq!(p.look(1010, |_| false), None);
        p.key(VK_CONTROL, true, 1250); // it repeats
        assert_eq!(p.look(1500, |_| true), BOTH);
        assert!(!p.writes(VK_C));
    }

    #[test]
    fn it_forgets_what_happened_while_it_was_typing() {
        let mut p = twice_ctrl();
        p.tap(VK_CONTROL, 1000, 80);
        p.forget(1500);
        assert_eq!(p.tap(VK_CONTROL, 1200, 80), None);
        assert_eq!(p.tap(VK_CONTROL, 1400, 80), None);
        assert_eq!(p.tap(VK_CONTROL, 1550, 80), None);
        assert_eq!(p.tap(VK_CONTROL, 1700, 80), BOTH);
    }

    #[test]
    fn a_key_that_switches_is_not_held() {
        let mut p = twice_ctrl();
        p.key(VIRTUAL_KEY(0xF3), true, 500);
        p.look(900, |_| true);
        p.tap(VK_CONTROL, 1000, 80);
        assert_eq!(p.tap(VK_CONTROL, 1200, 80), BOTH);
        p.tap(VK_CONTROL, 2000, 80);
        p.key(VIRTUAL_KEY(0xF4), true, 2100);
        assert_eq!(p.tap(VK_CONTROL, 2200, 80), None);
    }

    #[test]
    fn a_hold_can_turn_out_to_be_for_something_else() {
        let held = || {
            let mut p = presses((Way::Hold, CTRL), (Way::Hold, CTRL));
            p.key(VK_CONTROL, true, 1000);
            assert_eq!(p.look(1500, |_| true), BOTH);
            p.forget(1550); // the bubble has come up
            p.key(VK_CONTROL, true, 1600); // it repeats
            assert!(!p.was_mistaken());
            p
        };
        let mut p = held();
        p.key(VK_C, true, 1700);
        assert!(p.was_mistaken() && !p.was_mistaken());
        let mut p = held();
        p.clicked();
        assert!(p.was_mistaken());
        let mut p = held();
        p.key(VK_CONTROL, false, 1700);
        p.key(VK_C, true, 1800);
        assert!(!p.was_mistaken(), "it was let go before");
    }

    #[test]
    fn a_key_that_stays_down_acts_only_once() {
        let mut p = presses((Way::Hold, CTRL), (Way::Hold, CTRL));
        p.key(VK_CONTROL, true, 1000);
        assert_eq!(p.look(1500, |_| true), BOTH);
        p.forget(1600); // the bubble has come up
        p.key(VK_CONTROL, true, 1700); // it repeats
        assert_eq!(p.look(2300, |_| true), None);
        p.key(VK_CONTROL, false, 2400);
        p.key(VK_CONTROL, true, 3000);
        assert_eq!(p.look(3500, |_| true), BOTH);
        // Let go before that, but heard of only now.
        p.forget(4000);
        p.key(VK_CONTROL, false, 3900);
        p.key(VK_CONTROL, true, 4100);
        assert_eq!(p.look(4600, |_| true), BOTH);
    }

    #[test]
    fn knows_which_keys_write() {
        let mut p = twice_ctrl();
        let f5 = VK_F5;
        assert!(p.writes(VK_C) && p.writes(VK_BACK) && p.writes(VK_OEM_COMMA) && !p.writes(f5));
        p.key(VK_SHIFT, true, 1000);
        assert!(p.writes(VK_C) && !p.writes(VK_SHIFT));
        p.key(VK_CONTROL, true, 1000);
        assert!(p.writes(VK_V) && !p.writes(VK_C));
        p.key(VK_MENU, true, 1000);
        assert!(p.writes(VK_Q), "AltGr and Q is @ in Germany");
    }

    #[test]
    fn a_shortcut_can_do_one_thing_or_wait_for_more() {
        let trigger = |way, keys: &str| {
            Gesture {
                way,
                keys: keys.into(),
            }
            .trigger()
        };
        assert_eq!(Gesture::default().trigger().unwrap(), twice_ctrl().read);
        assert_eq!(trigger(Way::Once, "Ctrl"), Err("onlyalone"));
        assert_eq!(trigger(Way::Twice, "Ctrl+C"), Err("editing"));
        assert_eq!(trigger(Way::Off, "Ctrl"), Ok(None));
        let [once, twice, hold] =
            [Way::Once, Way::Twice, Way::Hold].map(|w| trigger(w, "F8").unwrap().unwrap());
        assert!(once.clashes(twice) && hold.clashes(once));
        assert!(!twice.clashes(hold) && !once.clashes(once));
        assert!(!once.clashes(trigger(Way::Hold, "F9").unwrap().unwrap()));
    }
}
