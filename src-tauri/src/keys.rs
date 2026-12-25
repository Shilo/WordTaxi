//! Shortcuts and typing.

use std::time::{Duration, Instant};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetLastInputInfo, HOT_KEY_MODIFIERS, INPUT, INPUT_0, INPUT_KEYBOARD,
    KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE,
    LASTINPUTINFO, MAPVK_VK_TO_VSC, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MapVirtualKeyW,
    SendInput, VIRTUAL_KEY, VK_A, VK_C, VK_CONTROL, VK_DELETE, VK_F1, VK_F4, VK_F12, VK_LBUTTON,
    VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MBUTTON, VK_MENU, VK_RBUTTON, VK_RCONTROL,
    VK_RETURN, VK_RIGHT, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT, VK_V, VK_X, VK_XBUTTON1,
    VK_XBUTTON2, VK_Z,
};

/// Marks what this app types, so that it doesn't take that for the user's keys.
pub const MINE: usize = 0x574F_5244;

/// A key that no keyboard has. Pressed while Alt is held, it stops the app from opening its menu
/// when Alt is let go (it never sees the T or W, only Alt).
const NO_KEY: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shortcut {
    pub modifiers: HOT_KEY_MODIFIERS,
    pub key: u32,
}

impl Shortcut {
    /// Reads "Alt+T", "Ctrl+Shift+F8" or "F8". The error is a code that the settings window explains.
    pub fn parse(text: &str) -> Result<Self, &'static str> {
        let mut modifiers = MOD_NOREPEAT;
        let mut key = None;
        for part in text.split('+').map(str::trim) {
            match part {
                "Alt" => modifiers |= MOD_ALT,
                "Ctrl" => modifiers |= MOD_CONTROL,
                "Shift" => modifiers |= MOD_SHIFT,
                "Win" => return Err("winkey"),
                _ if key.is_some() => return Err("shortcut"),
                _ => key = Some(parse_key(part).ok_or("shortcut")?),
            }
        }
        let has = |modifier| modifiers.contains(modifier);
        let key = key.ok_or(if text == "Alt" {
            "altalone"
        } else {
            "shortcut"
        })?;
        let f_key = key >= u32::from(VK_F1.0);
        if key == u32::from(VK_F12.0) {
            return Err("f12"); // Windows keeps it for debuggers
        }
        if modifiers == MOD_ALT | MOD_NOREPEAT && key == u32::from(VK_F4.0) {
            return Err("closes");
        }
        if !f_key && !has(MOD_ALT) && !has(MOD_CONTROL) {
            return Err("typing");
        }
        if !f_key && has(MOD_ALT) && has(MOD_CONTROL) {
            return Err("altgr");
        }
        let editing = [VK_A, VK_C, VK_V, VK_X, VK_Z].map(|k| u32::from(k.0));
        if modifiers == MOD_CONTROL | MOD_NOREPEAT && editing.contains(&key) {
            return Err("editing"); // the chat needs them, and so does this app
        }
        Ok(Self { modifiers, key })
    }
}

fn parse_key(name: &str) -> Option<u32> {
    if let [c] = name.as_bytes() {
        return (c.is_ascii_uppercase() || c.is_ascii_digit()).then_some(u32::from(*c));
    }
    let number: u32 = name.strip_prefix('F')?.parse().ok()?;
    (1..=24)
        .contains(&number)
        .then(|| u32::from(VK_F1.0) + number - 1)
}

fn press(key: VIRTUAL_KEY, unit: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: key,
                wScan: unit,
                dwFlags: flags,
                dwExtraInfo: MINE,
                ..Default::default()
            },
        },
    }
}

fn send(inputs: &[INPUT]) -> bool {
    let sent = unsafe { SendInput(inputs, size_of::<INPUT>() as i32) };
    sent as usize == inputs.len()
}

/// Lets go of what the user has just pressed again, or what follows would be a shortcut.
fn let_go(is_down: impl Fn(VIRTUAL_KEY) -> bool) -> Vec<INPUT> {
    let right = [VK_RCONTROL, VK_RMENU, VK_LWIN, VK_RWIN]; // Windows calls these extended
    let left = [VK_LCONTROL, VK_LSHIFT, VK_RSHIFT, VK_LMENU];
    let up = |key: VIRTUAL_KEY| {
        let far = if right.contains(&key) {
            KEYEVENTF_EXTENDEDKEY.0
        } else {
            0
        };
        let flags = KEYBD_EVENT_FLAGS(KEYEVENTF_KEYUP.0 | far);
        press(key, place_of(key), flags)
    };
    let held = left.into_iter().chain(right).filter(|k| is_down(*k));
    let mut inputs: Vec<_> = held.map(up).collect();
    if !inputs.is_empty() {
        inputs.splice(0..0, no_key()); // or Alt and the Windows key open a menu
    }
    inputs
}

/// Where a key is on the keyboard.
fn place_of(key: VIRTUAL_KEY) -> u16 {
    unsafe { MapVirtualKeyW(u32::from(key.0), MAPVK_VK_TO_VSC) as u16 }
}

/// Types the text over the current selection. Everything goes to Windows in one call, so nothing the
/// user presses or clicks can land in the middle. A line break is Shift+Enter, never Enter alone.
pub fn type_text(text: &str) -> bool {
    let down = KEYBD_EVENT_FLAGS(0);
    let mut inputs = let_go(is_down);
    for c in text.chars() {
        if c == '\n' {
            inputs.extend([
                press(VK_SHIFT, 0, down),
                press(VK_RETURN, 0, down),
                press(VK_RETURN, 0, KEYEVENTF_KEYUP),
                press(VK_SHIFT, 0, KEYEVENTF_KEYUP),
            ]);
            continue;
        }
        for unit in c.encode_utf16(&mut [0; 2]) {
            inputs.push(press(VIRTUAL_KEY(0), *unit, KEYEVENTF_UNICODE));
            inputs.push(press(
                VIRTUAL_KEY(0),
                *unit,
                KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
            ));
        }
    }
    send(&inputs)
}

/// What a person would press to work with text in any program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Press {
    /// Leaves nothing selected, or the next key would replace the whole text.
    CopyAll,
    /// The same, but leaves it selected for a paste that is still to come.
    CopyAllSelected,
    /// Goes to the end of what is selected.
    Unselect,
    CopySelected,
    /// What is selected.
    Delete,
    /// Over what is selected.
    Paste,
    /// Over the whole text.
    PasteAll,
}

impl Press {
    /// The keys to press while Ctrl is held, and the ones after that.
    pub fn keys(self) -> (&'static [VIRTUAL_KEY], &'static [VIRTUAL_KEY]) {
        match self {
            Self::CopyAll => (&[VK_A, VK_C], &[VK_RIGHT]),
            Self::CopyAllSelected => (&[VK_A, VK_C], &[]),
            Self::Unselect => (&[], &[VK_RIGHT]),
            Self::CopySelected => (&[VK_C], &[]),
            Self::Delete => (&[], &[VK_DELETE]),
            Self::Paste => (&[VK_V], &[]),
            Self::PasteAll => (&[VK_A, VK_V], &[]),
        }
    }
}

/// Everything goes to Windows in one call, like `type_text`, so nothing the user types gets in
/// between.
pub fn press_keys(what: Press) -> bool {
    let (with_ctrl, after) = what.keys();
    let stroke = |key: VIRTUAL_KEY, flags: KEYBD_EVENT_FLAGS| {
        let far = if [VK_RIGHT, VK_DELETE].contains(&key) {
            KEYEVENTF_EXTENDEDKEY.0
        } else {
            0
        };
        // Some programs go by the place on the keyboard instead of the key's name.
        press(key, place_of(key), KEYBD_EVENT_FLAGS(flags.0 | far))
    };
    let down = KEYBD_EVENT_FLAGS(0);
    let tap = |key: &VIRTUAL_KEY| [stroke(*key, down), stroke(*key, KEYEVENTF_KEYUP)];
    let mut inputs = let_go(is_down);
    if !with_ctrl.is_empty() {
        inputs.push(stroke(VK_CONTROL, down));
        inputs.extend(with_ctrl.iter().flat_map(tap));
        inputs.push(stroke(VK_CONTROL, KEYEVENTF_KEYUP));
    }
    inputs.extend(after.iter().flat_map(tap));
    send(&inputs)
}

/// Changes with every key, click, scroll and mouse move.
pub fn last_input() -> u32 {
    let mut last = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    let _ = unsafe { GetLastInputInfo(&mut last) };
    last.dwTime
}

/// They do nothing alone, so they may be the start of one of our shortcuts.
pub const MODIFIERS: [VIRTUAL_KEY; 5] = [VK_MENU, VK_CONTROL, VK_SHIFT, VK_LWIN, VK_RWIN];

pub fn is_down(key: VIRTUAL_KEY) -> bool {
    let state = unsafe { GetAsyncKeyState(i32::from(key.0)) };
    state < 0
}

const BUTTONS: [VIRTUAL_KEY; 5] = [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON, VK_XBUTTON1, VK_XBUTTON2];

/// Whether any button of the mouse is down, and whether one was since the last call. Windows can have told
/// the second to another program instead, so that is only for when there is no better way.
pub fn clicks() -> (bool, bool) {
    let states = BUTTONS.map(|b| unsafe { GetAsyncKeyState(i32::from(b.0)) });
    let any = |is: fn(i16) -> bool| states.into_iter().any(is);
    (any(|state| state < 0), any(|state| state != 0))
}

/// All keys and mouse buttons that are down now.
pub fn pressed() -> Vec<VIRTUAL_KEY> {
    let all = (1..=254).map(VIRTUAL_KEY);
    all.filter(|key| is_down(*key)).collect()
}

/// Which of Ctrl, Shift, Alt and the Windows key are held, as at the start of a shortcut.
pub fn holding() -> Vec<VIRTUAL_KEY> {
    let held = |key: &VIRTUAL_KEY| is_down(*key);
    MODIFIERS.into_iter().filter(held).collect()
}

fn no_key() -> [INPUT; 2] {
    [KEYBD_EVENT_FLAGS(0), KEYEVENTF_KEYUP].map(|flags| press(NO_KEY, 0, flags))
}

pub fn keep_menu_closed() {
    send(&no_key());
}

pub fn is_holding() -> bool {
    !holding().is_empty()
}

/// Waits until the shortcut is let go. Typing while Alt is down would trigger the app's own shortcuts.
pub fn wait_released(also: &[VIRTUAL_KEY], limit: Duration) -> bool {
    let start = Instant::now();
    while is_holding() || also.iter().any(|k| is_down(*k)) {
        if start.elapsed() > limit {
            return false;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_shortcuts() {
        let alt_t = Shortcut::parse("Alt+T").unwrap();
        assert_eq!((alt_t.modifiers, alt_t.key), (MOD_ALT | MOD_NOREPEAT, 0x54));
        assert_eq!(Shortcut::parse("Ctrl+Shift+F8").unwrap().key, 0x77);
    }

    #[test]
    fn lets_go_of_what_is_held_before_it_types() {
        let keys = |held: &[VIRTUAL_KEY]| {
            let of = |i: INPUT| unsafe { i.Anonymous.ki };
            let inputs = let_go(|k| held.contains(&k)).into_iter().map(of);
            inputs
                .map(|k| (k.wVk, k.dwFlags, k.dwExtraInfo == MINE))
                .collect::<Vec<_>>()
        };
        let up = KEYEVENTF_KEYUP;
        assert_eq!(keys(&[]), []);
        assert_eq!(
            keys(&[VK_LCONTROL, VK_RMENU]),
            [
                (NO_KEY, KEYBD_EVENT_FLAGS(0), true),
                (NO_KEY, up, true),
                (VK_LCONTROL, up, true),
                (VK_RMENU, up | KEYEVENTF_EXTENDEDKEY, true),
            ]
        );
    }

    #[test]
    fn refuses_keys_that_are_needed_elsewhere() {
        for (text, why) in [
            ("T", "typing"),
            ("Shift+T", "typing"),
            ("Alt", "altalone"),
            ("Alt+F4", "closes"),
            ("Alt+", "shortcut"),
            ("Alt+T+W", "shortcut"),
            ("Alt+é", "shortcut"),
            ("Alt+F25", "shortcut"),
            ("Ctrl+Enter", "shortcut"),
            ("", "shortcut"),
            ("F12", "f12"),
            ("Ctrl+F12", "f12"),
            ("Ctrl+C", "editing"),
            ("Ctrl+Alt+E", "altgr"),
            ("Ctrl+Alt+Shift+E", "altgr"),
            ("Win+E", "winkey"),
        ] {
            assert_eq!(Shortcut::parse(text), Err(why), "{text}");
        }
        for text in [
            "F8",
            "Shift+F8",
            "Ctrl+Alt+F8",
            "Ctrl+Shift+C",
            "Alt+C",
            "Ctrl+E",
        ] {
            assert!(Shortcut::parse(text).is_ok(), "{text}");
        }
    }
}
