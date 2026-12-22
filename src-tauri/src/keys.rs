//! Shortcuts and typing.

use std::time::{Duration, Instant};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetLastInputInfo, HOT_KEY_MODIFIERS, INPUT, INPUT_0, INPUT_KEYBOARD,
    KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE,
    LASTINPUTINFO, MAPVK_VK_TO_VSC, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MapVirtualKeyW,
    SendInput, VIRTUAL_KEY, VK_A, VK_C, VK_CONTROL, VK_F1, VK_LWIN, VK_MENU, VK_RETURN, VK_RIGHT,
    VK_RWIN, VK_SHIFT, VK_V,
};

/// A key that no keyboard has. Pressed while Alt is held, it stops the app from opening its menu
/// when Alt is let go (it never sees the T or W, only Alt).
const NO_KEY: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shortcut {
    pub modifiers: HOT_KEY_MODIFIERS,
    pub key: u32,
}

impl Shortcut {
    /// Reads "Alt+T" or "Ctrl+Shift+F8". Alt or Ctrl is required, so typing never triggers it.
    pub fn parse(text: &str) -> Option<Self> {
        let mut modifiers = MOD_NOREPEAT;
        let mut key = None;
        for part in text.split('+').map(str::trim) {
            match part {
                "Alt" => modifiers |= MOD_ALT,
                "Ctrl" => modifiers |= MOD_CONTROL,
                "Shift" => modifiers |= MOD_SHIFT,
                _ if key.is_some() => return None,
                _ => key = Some(parse_key(part)?),
            }
        }
        let usable = modifiers.contains(MOD_ALT) || modifiers.contains(MOD_CONTROL);
        usable.then_some(Self {
            modifiers,
            key: key?,
        })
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
                ..Default::default()
            },
        },
    }
}

fn send(inputs: &[INPUT]) -> bool {
    let sent = unsafe { SendInput(inputs, size_of::<INPUT>() as i32) };
    sent as usize == inputs.len()
}

/// Types the text over the current selection. Everything goes to Windows in one call, so nothing the
/// user presses or clicks can land in the middle. A line break is Shift+Enter, never Enter alone.
pub fn type_text(text: &str) -> bool {
    let down = KEYBD_EVENT_FLAGS(0);
    let mut inputs = Vec::with_capacity(text.len() * 2);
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
    CopySelected,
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
            Self::CopySelected => (&[VK_C], &[]),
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
        // Some programs go by the place on the keyboard instead of the key's name.
        let place = unsafe { MapVirtualKeyW(u32::from(key.0), MAPVK_VK_TO_VSC) } as u16;
        let arrow = if key == VK_RIGHT {
            KEYEVENTF_EXTENDEDKEY.0
        } else {
            0
        };
        press(key, place, KEYBD_EVENT_FLAGS(flags.0 | arrow))
    };
    let down = KEYBD_EVENT_FLAGS(0);
    let tap = |key: &VIRTUAL_KEY| [stroke(*key, down), stroke(*key, KEYEVENTF_KEYUP)];
    let mut inputs = vec![stroke(VK_CONTROL, down)];
    inputs.extend(with_ctrl.iter().flat_map(tap));
    inputs.push(stroke(VK_CONTROL, KEYEVENTF_KEYUP));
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

/// Whether Alt, Ctrl or Shift is held, as at the start of a shortcut.
pub fn holding() -> bool {
    let held = |key: &VIRTUAL_KEY| unsafe { GetAsyncKeyState(i32::from(key.0)) } < 0;
    [VK_MENU, VK_CONTROL, VK_SHIFT].iter().any(held)
}

pub fn keep_menu_closed() {
    send(&[
        press(NO_KEY, 0, KEYBD_EVENT_FLAGS(0)),
        press(NO_KEY, 0, KEYEVENTF_KEYUP),
    ]);
}

/// Waits until the shortcut is let go. Typing while Alt is down would trigger the app's own shortcuts.
pub fn wait_released(shortcut: Shortcut, limit: Duration) -> bool {
    let keys = [
        VK_MENU,
        VK_CONTROL,
        VK_SHIFT,
        VK_LWIN,
        VK_RWIN,
        VIRTUAL_KEY(shortcut.key as u16),
    ];
    let start = Instant::now();
    while keys
        .iter()
        .any(|k| unsafe { GetAsyncKeyState(i32::from(k.0)) } < 0)
    {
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
    fn refuses_shortcuts_that_would_fire_while_typing() {
        for text in ["T", "Shift+T", "Alt+", "Alt+T+W", "Alt+é", "Alt+F25", ""] {
            assert_eq!(Shortcut::parse(text), None, "{text}");
        }
    }
}
