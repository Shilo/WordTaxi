//! Windows really tells this app about Ctrl, and says which keys it pressed itself.
//!
//! Taps Ctrl on the visible desktop, which does nothing by itself, once nobody has used the computer
//! for some seconds. Run with `cargo test --test presses -- --ignored`.

mod hidden;

use std::time::{Duration, Instant};
use windows::Win32::{
    System::SystemInformation::GetTickCount,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};
use wordtaxi::{
    keys::keep_menu_closed,
    presses::{Asked, Gesture, Input, Presses, Watcher, input},
};

/// The one that `keep_menu_closed` presses.
const NO_KEY: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);

/// In one call, so nothing that the user presses can come between.
fn tap(key: VIRTUAL_KEY) {
    let stroke = |flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: key,
                dwFlags: flags,
                ..Default::default()
            },
        },
    };
    send(&[stroke(KEYBD_EVENT_FLAGS(0)), stroke(KEYEVENTF_KEYUP)]);
}

fn send(inputs: &[INPUT]) {
    let sent = unsafe { SendInput(inputs, size_of::<INPUT>() as i32) };
    assert_eq!(sent as usize, inputs.len());
}

/// What Windows tells in the next moment, and when it happened. Leaves out what the user or another
/// test may be typing just then.
fn heard() -> Vec<(Input, u32)> {
    let mut all = Vec::new();
    let start = Instant::now();
    let mut message = MSG::default();
    while start.elapsed() < Duration::from_millis(100) {
        while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
            if message.message == WM_INPUT {
                let ours = |i: &Input| !matches!(i, Input::Key { key, .. } if ![VK_CONTROL, NO_KEY].contains(key));
                let heard = input(message.lParam).filter(ours);
                all.extend(heard.map(|i| (i, message.time)));
            }
            unsafe { DispatchMessageW(&message) };
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    all
}

#[test]
#[ignore = "taps Ctrl on the visible desktop"]
fn windows_tells_about_ctrl_but_not_about_our_own_keys() {
    hidden::wait_until_idle();
    let mut watcher = Watcher::new().unwrap();
    tap(VK_CONTROL);
    assert_eq!(heard(), [], "it isn't watching yet");

    watcher.keyboard(true);
    let ctrl = Gesture::default().trigger().unwrap();
    let mut presses = Presses::new(ctrl, ctrl, Vec::new(), unsafe { GetTickCount() });
    let mut asked = Vec::new();
    for _ in 0..2 {
        tap(VK_CONTROL);
        let now = heard();
        let key = VK_CONTROL;
        let keys: Vec<_> = now.iter().map(|(i, _)| *i).collect();
        let expected = [true, false].map(|down| Input::Key { key, down });
        assert_eq!(keys, expected);
        for (i, time) in now {
            if let Input::Key { key, down } = i {
                asked.extend(presses.key(key, down, time));
            }
        }
    }
    let both = Asked {
        read: true,
        write: true,
    };
    assert_eq!(asked, [both]);

    tap(NO_KEY);
    assert_eq!(heard().len(), 2);
    keep_menu_closed();
    assert_eq!(heard(), [], "it presses these itself");

    watcher.mouse(true);
    let still = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dwFlags: MOUSEEVENTF_WHEEL, // a turn of nothing
                ..Default::default()
            },
        },
    };
    send(&[still]);
    let clicks: Vec<_> = heard().into_iter().map(|(i, _)| i).collect();
    assert_eq!(clicks, [Input::Scrolled]);

    // While text is being pasted. Any key counts then, except these.
    assert!(watcher.listen());
    tap(VK_CONTROL);
    assert!(watcher.is_quiet(&[]));
    tap(NO_KEY);
    assert!(watcher.is_quiet(&[NO_KEY]), "held since before");
    tap(NO_KEY);
    assert!(!watcher.is_quiet(&[]));
    assert!(!watcher.is_quiet(&[]), "it stays that way");
    tap(NO_KEY);
    assert!(watcher.listen());
    assert!(watcher.is_quiet(&[]), "that was before");

    watcher.keyboard(false);
    watcher.mouse(false);
    tap(VK_CONTROL);
    assert_eq!(heard(), [], "it stopped watching");
}
