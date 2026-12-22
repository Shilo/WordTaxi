//! Tells a double-tap, a hold and a single press apart, and gets the keys from Windows.

use crate::keys::Shortcut;
use serde::{Deserialize, Serialize};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM},
        UI::{
            Input::{
                GetRawInputData, HRAWINPUT,
                KeyboardAndMouse::{GetDoubleClickTime, VIRTUAL_KEY},
                RAWINPUT, RAWINPUTDEVICE, RAWINPUTDEVICE_FLAGS, RAWINPUTHEADER, RID_INPUT,
                RIDEV_INPUTSINK, RIDEV_REMOVE, RIM_TYPEKEYBOARD, RIM_TYPEMOUSE,
                RegisterRawInputDevices,
            },
            WindowsAndMessaging::{
                CreateWindowExW, DestroyWindow, HWND_MESSAGE, RI_KEY_BREAK, RI_MOUSE_BUTTON_1_DOWN,
                RI_MOUSE_BUTTON_2_DOWN, RI_MOUSE_BUTTON_3_DOWN, RI_MOUSE_BUTTON_4_DOWN,
                RI_MOUSE_BUTTON_5_DOWN, RI_MOUSE_HWHEEL, RI_MOUSE_WHEEL, WINDOW_EX_STYLE,
                WINDOW_STYLE,
            },
        },
    },
    core::{Result, w},
};

/// Marks the keys that this app presses.
pub const MINE: usize = 0x574F5244;
/// The longest that a tap can take, and the shortest hold, in milliseconds.
const TAP: u32 = 300;
const HOLD: u32 = 500;
/// A worn key can go down twice in one press.
const BOUNCE: u32 = 40;

/// What the user does with the keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Way {
    Twice,
    Hold,
    Once,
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

/// Which jobs the user asked for. Both, if both have the same trigger.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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

/// Goes by the time at which Windows got each key, so it doesn't matter if this thread is late.
pub struct Presses {
    read: Trigger,
    write: Trigger,
    /// The longest time from one tap to the next.
    gap: u32,
    held: Vec<VIRTUAL_KEY>,
    alone: Progress,
    together: Progress,
    /// What came before this doesn't count.
    from: u32,
}

impl Presses {
    pub fn new(read: Trigger, write: Trigger, now: u32) -> Self {
        Self {
            read,
            write,
            // People who need more time have told Windows so.
            gap: unsafe { GetDoubleClickTime() }.max(400),
            held: Vec::new(),
            alone: Progress::default(),
            together: Progress::default(),
            from: now,
        }
    }

    /// Whether Windows has no shortcut for this, so that the keys must be watched.
    pub fn must_watch(&self) -> bool {
        [self.read, self.write]
            .iter()
            .any(|t| matches!(t.keys, Keys::Alone(_)))
    }

    /// Both jobs have the same trigger, so something else must decide.
    pub fn same(&self) -> bool {
        self.read == self.write
    }

    fn asked(&self, keys: Keys, way: Way) -> Option<Asked> {
        let now = Trigger { way, keys };
        let asked = Asked {
            read: self.read == now,
            write: self.write == now,
        };
        (asked.read || asked.write).then_some(asked)
    }

    /// Forgets every key, and what is still on its way from before now.
    pub fn forget(&mut self, now: u32) {
        self.held.clear();
        self.alone = Progress::default();
        self.together = Progress::default();
        self.from = now;
    }

    fn is_old(&self, time: u32) -> bool {
        time.wrapping_sub(self.from) > u32::MAX / 2
    }

    /// A key went down or up, wherever.
    pub fn key(&mut self, key: VIRTUAL_KEY, down: bool, time: u32) -> Option<Asked> {
        if self.is_old(time) {
            return None;
        }
        let keys = Keys::Alone(key);
        if down {
            if self.held.contains(&key) {
                return None; // it repeats while it is held
            }
            let watched = self.read.keys == keys || self.write.keys == keys;
            if watched && self.held.is_empty() {
                self.alone.start(keys, time, self.gap);
            } else {
                self.alone = Progress::default();
            }
            self.held.push(key);
            return None;
        }
        self.held.retain(|k| *k != key);
        let was = self.alone.down.take_if(|d| d.keys == keys)?;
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

    /// A click or a turn of the wheel: Ctrl was for that.
    pub fn clicked(&mut self) {
        self.alone = Progress::default();
    }

    /// Windows says that one of the shortcuts was pressed.
    pub fn shortcut(&mut self, shortcut: Shortcut, time: u32) -> Option<Asked> {
        self.alone = Progress::default();
        if self.is_old(time) {
            return None;
        }
        let keys = Keys::Together(shortcut);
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
    pub fn look(&mut self, now: u32, is_down: impl Fn(u32) -> bool) -> Option<Asked> {
        if let Some(down) = self.together.down
            && let Keys::Together(shortcut) = down.keys
            && !is_down(shortcut.key)
        {
            self.together.down = None; // Windows doesn't say when a shortcut is let go
        }
        let long = |d: &mut Down| now.wrapping_sub(d.since) >= HOLD;
        let progress = [&mut self.alone, &mut self.together];
        let held = progress.into_iter().find_map(|p| {
            let held = p.down.take_if(long)?;
            p.tapped = None;
            Some(held.keys)
        });
        self.asked(held?, Way::Hold)
    }

    /// How long until the next `look`, in milliseconds. None if nothing is held.
    pub fn wait(&self, now: u32) -> Option<u32> {
        let left = |d: Down| HOLD.saturating_sub(now.wrapping_sub(d.since));
        let alone = self.alone.down.map(left);
        let together = self.together.down.map(|d| left(d).min(50));
        [alone, together].into_iter().flatten().min()
    }

    /// A click would matter now.
    pub fn in_progress(&self) -> bool {
        self.alone.down.is_some() || self.alone.tapped.is_some()
    }
}

/// What Windows tells about the keyboard or the mouse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Input {
    Key { key: VIRTUAL_KEY, down: bool },
    Clicked,
}

/// Asks Windows for the keys, also when they go to another app. Windows gives them to one window in
/// each program, the last that asked. Tauri asks for them when it starts, and doesn't use them.
pub struct Watcher {
    window: HWND,
    keyboard: bool,
    mouse: bool,
}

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
            keyboard: false,
            mouse: false,
        })
    }

    /// Starts or stops watching the keyboard. Says whether it is as asked.
    pub fn keyboard(&mut self, on: bool) -> bool {
        if self.keyboard != on && self.register(6, on) {
            self.keyboard = on;
        }
        self.keyboard == on
    }

    pub fn mouse(&mut self, on: bool) {
        if self.mouse != on && self.register(2, on) {
            self.mouse = on;
        }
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
    let buttons = RI_MOUSE_BUTTON_1_DOWN
        | RI_MOUSE_BUTTON_2_DOWN
        | RI_MOUSE_BUTTON_3_DOWN
        | RI_MOUSE_BUTTON_4_DOWN
        | RI_MOUSE_BUTTON_5_DOWN
        | RI_MOUSE_WHEEL
        | RI_MOUSE_HWHEEL;
    let used = |flags: u16| u32::from(flags) & buttons != 0;
    let clicked = raw.header.dwType == RIM_TYPEMOUSE.0
        && used(unsafe { raw.data.mouse.Anonymous.Anonymous.usButtonFlags });
    clicked.then_some(Input::Clicked)
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::Input::KeyboardAndMouse::{VK_C, VK_CONTROL, VK_SHIFT, VK_V};

    const CTRL: Keys = Keys::Alone(VK_CONTROL);
    const BOTH: Option<Asked> = asked(true, true);
    const READ: Option<Asked> = asked(true, false);
    const WRITE: Option<Asked> = asked(false, true);

    const fn asked(read: bool, write: bool) -> Option<Asked> {
        Some(Asked { read, write })
    }

    fn presses(read: (Way, Keys), write: (Way, Keys)) -> Presses {
        let [read, write] = [read, write].map(|(way, keys)| Trigger { way, keys });
        Presses {
            gap: 500,
            ..Presses::new(read, write, 0)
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
        let up = |_| panic!("only for keys that are not watched");
        p.key(VK_CONTROL, true, 1000);
        assert_eq!(p.wait(1100), Some(400));
        p.key(VK_CONTROL, true, 1300); // repeats
        assert_eq!(p.look(1499, up), None);
        assert_eq!(p.look(1500, up), WRITE);
        assert_eq!(p.look(1600, up), None, "only once");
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
        let (r, keys_r) = together("Alt+R");
        let mut p = presses((Way::Once, keys_e), (Way::Twice, keys_r));
        assert!(!p.must_watch());
        assert_eq!(p.shortcut(e, 1000), READ);
        assert_eq!(p.shortcut(e, 1100), READ, "each press counts");
        assert_eq!(p.shortcut(r, 2000), None);
        assert_eq!(p.shortcut(e, 2100), READ);
        assert_eq!(p.shortcut(r, 2200), WRITE);
        assert_eq!(
            p.shortcut(r, 2300),
            None,
            "a third press is a new first one"
        );
        assert_eq!(p.shortcut(r, 2900), None, "too late");

        let mut p = presses((Way::Hold, keys_e), (Way::Twice, keys_e));
        assert_eq!(p.shortcut(e, 1000), None);
        assert!(p.wait(1000).unwrap() <= 50);
        assert_eq!(p.look(1300, |key| key == e.key), None);
        assert_eq!(p.look(1500, |key| key == e.key), READ);
        assert_eq!(p.shortcut(e, 3000), None);
        assert_eq!(p.look(3050, |_| false), None);
        assert_eq!(p.look(3600, |_| true), None, "it was let go in between");
        assert_eq!(p.shortcut(e, 4000), None);
        assert_eq!(p.shortcut(e, 4200), WRITE);
        assert_eq!(p.look(4800, |_| true), None, "it already did something");
    }

    #[test]
    fn watched_keys_do_not_disturb_shortcuts_that_windows_knows() {
        let (e, keys) = together("Ctrl+E");
        let key = VIRTUAL_KEY(e.key as u16);
        let mut p = presses((Way::Hold, CTRL), (Way::Twice, keys));
        assert!(p.must_watch());
        p.key(VK_CONTROL, true, 1000);
        p.key(key, true, 1100);
        assert_eq!(p.shortcut(e, 1100), None);
        p.key(key, false, 1150);
        p.key(key, true, 1300);
        assert_eq!(p.shortcut(e, 1300), WRITE);
        assert_eq!(p.look(1900, |_| true), None, "Ctrl was for Ctrl+E");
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
}
