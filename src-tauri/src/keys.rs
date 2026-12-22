//! Shortcuts and typing.

use std::time::{Duration, Instant};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, HOT_KEY_MODIFIERS, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS,
    KEYBDINPUT, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT,
    SendInput, VIRTUAL_KEY, VK_CONTROL, VK_F1, VK_LWIN, VK_MENU, VK_RETURN, VK_RWIN, VK_SHIFT,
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
