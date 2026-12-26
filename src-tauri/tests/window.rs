//! The real app with a folder of its own, on a hidden desktop. Needs the app built with its pages:
//! `npx tauri build --no-bundle`. Run with `cargo test --test window -- --ignored`.

mod hidden;

use hidden::{Hidden, Reader, until};
use std::{
    io::{Read, Write},
    net::TcpStream,
    path::{Path, PathBuf},
};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        Graphics::Gdi::{BITMAP, DeleteObject, GetObjectW},
        System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegDeleteTreeW, RegGetValueW},
        UI::{Accessibility::*, HiDpi::GetDpiForWindow, WindowsAndMessaging::*},
    },
    core::{HSTRING, Interface, w},
};
use wordtaxi::{
    presses::{Gesture, Way},
    store::{Files, Settings},
    translate::Engine,
    uia::title,
};

fn new_folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("wordtaxi-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    folder
}

/// What the app would have Windows start, in this test's own part of the registry.
fn startup_entry(folder: &Path) -> Option<String> {
    let name = folder.file_name().unwrap().to_str().unwrap();
    let key = HSTRING::from(format!(r"Software\WordTaxi test {name}\Run"));
    let mut text = [0u16; 1000];
    let mut size = size_of_val(&text) as u32;
    let (data, app) = (Some(text.as_mut_ptr().cast()), w!("WordTaxi"));
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            &key,
            app,
            RRF_RT_REG_SZ,
            None,
            data,
            Some(&mut size),
        )
    }
    .ok()
    .ok()?;
    Some(String::from_utf16_lossy(&text[..size as usize / 2 - 1]))
}

fn forget_startup(folder: &Path) {
    let name = folder.file_name().unwrap().to_str().unwrap();
    let key = HSTRING::from(format!(r"Software\WordTaxi test {name}"));
    let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &key) };
}

fn start(name: &str, folder: &Path, command: &str) -> Hidden {
    // Its own browser data too, or it would join the browser of a copy that the user has open.
    let folder_name = folder.to_str().unwrap();
    let own = [
        ("WORDTAXI_FOLDER", folder_name),
        ("WEBVIEW2_USER_DATA_FOLDER", folder_name),
    ];
    hidden::start(name, command, &own)
}

fn end(app: Hidden, folder: &Path) {
    drop(app);
    until("the browser to let go of its files", || {
        std::fs::remove_dir_all(folder).ok()
    });
}

/// Starts the app and does `test` with its settings window and what it saves.
fn with_window(name: &str, folder: &Path, test: impl FnOnce(&Page, &Files)) -> Hidden {
    let here = env!("CARGO_MANIFEST_DIR");
    let app = start(
        name,
        folder,
        &format!("\"{here}/target/release/wordtaxi.exe\""),
    );
    let window = app.window("the settings window", |w| title(w) == "WordTaxi");
    test(
        &Page(Reader::new(window), window),
        &Files::new(folder.to_path_buf()),
    );
    app
}

struct Page(Reader, HWND);

impl Page {
    fn named(&self, name: &str) -> IUIAutomationElement {
        until(name, || self.0.find(UIA_NamePropertyId, name))
    }

    /// The page shows a control a moment before it can be used.
    fn usable<T: Interface>(&self, name: &str, pattern: UIA_PATTERN_ID) -> T {
        until(name, || {
            let with = |e: IUIAutomationElement| unsafe { e.GetCurrentPattern(pattern) }.ok();
            self.0.named(name).into_iter().find_map(with)?.cast().ok()
        })
    }

    /// The first one with this name, if there are more.
    fn select(&self, name: &str) {
        let option: IUIAutomationSelectionItemPattern =
            self.usable(name, UIA_SelectionItemPatternId);
        // The page may draw itself again before it answers, and then this reports an error.
        let _ = unsafe { option.Select() };
    }

    /// How wide the icon is that the title bar or the taskbar gets, on a screen at 100%.
    fn icon(&self, place: u32) -> i32 {
        until("the window's icon", || unsafe {
            let icon = SendMessageW(
                self.1,
                WM_GETICON,
                Some(WPARAM(place as usize)),
                Some(LPARAM(0)),
            );
            let mut parts = ICONINFO::default();
            GetIconInfo(HICON(icon.0 as *mut _), &mut parts).ok()?;
            let mut picture = BITMAP::default();
            let room = Some((&raw mut picture).cast());
            GetObjectW(parts.hbmColor.into(), size_of::<BITMAP>() as i32, room);
            let _ = DeleteObject(parts.hbmColor.into());
            let _ = DeleteObject(parts.hbmMask.into());
            Some(picture.bmWidth * 96 / GetDpiForWindow(self.1) as i32)
        })
    }

    fn press(&self, name: &str) {
        let button: IUIAutomationInvokePattern = self.usable(name, UIA_InvokePatternId);
        let _ = unsafe { button.Invoke() }; // the same
    }

    /// A button that opens something under it can't be pressed like the others.
    fn expand(&self, name: &str) {
        let button: IUIAutomationExpandCollapsePattern =
            self.usable(name, UIA_ExpandCollapsePatternId);
        let _ = unsafe { button.Expand() }; // the same
    }
}

/// Has a page of the app run this, the way that the developer tools do. None if that failed, for example
/// because the page is still loading.
fn run_in_page(folder: &Path, page: &str, script: &str) -> Option<()> {
    let port = until("the developer tools", || {
        let file = folder.join("EBWebView/DevToolsActivePort");
        let text = std::fs::read_to_string(file).ok()?;
        Some(text.lines().next()?.to_string())
    });
    let list = format!("http://127.0.0.1:{port}/json/list");
    let path = until(page, || {
        let get = async { reqwest::get(&list).await?.text().await };
        let pages = tauri::async_runtime::block_on(get).ok()?;
        let pages: Vec<serde_json::Value> = serde_json::from_str(&pages).ok()?;
        let is_it = |p: &&serde_json::Value| p["url"].as_str().is_some_and(|u| u.ends_with(page));
        let id = pages.iter().find(is_it)?["id"].as_str()?.to_string();
        Some(format!("/devtools/page/{id}"))
    });
    let mut socket = TcpStream::connect(format!("127.0.0.1:{port}")).unwrap();
    let hello = format!(
        "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nUpgrade: websocket\r\n\
         Connection: Upgrade\r\nSec-WebSocket-Version: 13\r\n\
         Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n"
    );
    socket.write_all(hello.as_bytes()).unwrap();
    let mut answer = Vec::new();
    while !answer.ends_with(b"\r\n\r\n") {
        let mut byte = [0];
        socket.read_exact(&mut byte).unwrap();
        answer.push(byte[0]);
    }
    assert!(answer.starts_with(b"HTTP/1.1 101"));
    let call = serde_json::json!({
        "id": 1,
        "method": "Runtime.evaluate",
        "params": { "expression": script },
    });
    let call = call.to_string();
    // One message, with its length. The mask that it must have is all zeros, which changes nothing.
    let mut frame = vec![0x81];
    match u8::try_from(call.len()) {
        Ok(length @ ..126) => frame.push(0x80 | length),
        _ => {
            frame.push(0x80 | 126);
            frame.extend(u16::try_from(call.len()).unwrap().to_be_bytes());
        }
    }
    frame.extend([0; 4]);
    frame.extend(call.as_bytes());
    socket.write_all(&frame).unwrap();
    // The answer comes once it ran.
    let mut head = [0; 2];
    socket.read_exact(&mut head).unwrap();
    let mut length = usize::from(head[1]);
    if length == 126 {
        let mut long = [0; 2];
        socket.read_exact(&mut long).unwrap();
        length = u16::from_be_bytes(long).into();
    }
    let mut answer = vec![0; length];
    socket.read_exact(&mut answer).unwrap();
    let answer = String::from_utf8_lossy(&answer);
    let ran = answer.contains("\"result\"") && !answer.contains("exceptionDetails");
    (head[0] == 0x81 && ran).then_some(())
}

#[test]
#[ignore = "starts the app on a hidden desktop"]
fn the_bubble_opens_the_settings() {
    let folder = new_folder("bubble");
    let name = folder.to_str().unwrap();
    let here = env!("CARGO_MANIFEST_DIR");
    let own = [
        ("WORDTAXI_FOLDER", name),
        ("WEBVIEW2_USER_DATA_FOLDER", name),
        (
            "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS",
            "--remote-debugging-port=0",
        ),
    ];
    // On a hidden desktop nobody can use a shortcut, so this has the bubble's page there for a day.
    let command = format!("\"{here}/target/release/wordtaxi.exe\" --startup --bubble=86400000");
    let app = hidden::start("bubble", &command, &own);
    let settings = || app.windows().into_iter().find(|w| title(*w) == "WordTaxi");
    // Twice, because it must also work after it was closed.
    for _ in 0..2 {
        assert!(settings().is_none());
        let script = "window.__TAURI_INTERNALS__.invoke('show_settings')";
        until("the bubble's page", || {
            run_in_page(&folder, "bubble.html", script)
        });
        let window = until("the settings window", settings);
        // If the app is stuck, it stays white and doesn't close.
        Page(Reader::new(window), window).named("Your language");
        unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)) }.unwrap();
        until("the window to close", || settings().is_none().then_some(()));
    }
    end(app, &folder);
}

#[test]
#[ignore = "starts the app on a hidden desktop"]
fn the_page_of_the_bubble_comes_and_goes() {
    let folder = new_folder("comes");
    let here = env!("CARGO_MANIFEST_DIR");
    let command = format!("\"{here}/target/release/wordtaxi.exe\" --startup --bubble=300");
    let app = start("comes", &folder, &command);
    for _ in 0..3 {
        let bubble = app.window("the bubble", |w| title(w) == "WordTaxi bubble");
        until("it to go again", || {
            (!unsafe { IsWindow(Some(bubble)) }.as_bool()).then_some(())
        });
        // That was the last window, and the app goes on without one.
    }
    end(app, &folder);
}

#[test]
#[ignore = "starts the app on a hidden desktop"]
fn the_first_start_asks_for_a_language_and_a_translator() {
    let folder = new_folder("first");
    let app = with_window("first", &folder, |page, files| {
        let language: IUIAutomationValuePattern = page.usable("Your language", UIA_ValuePatternId);
        assert_eq!(
            unsafe { language.CurrentValue() }.unwrap().to_string(),
            format!("Automatic ({})", Settings::default().language()),
            "it starts with the language of Windows"
        );
        until("icons that Windows need not shrink", || {
            (page.icon(ICON_SMALL) == 16 && page.icon(ICON_BIG) == 24).then_some(())
        });
        page.press("Enter a key");
        page.named("DeepSeek API key");
        // Looking is not choosing.
        assert_eq!(files.settings().unwrap().engine, None);
    });
    end(app, &folder);
}

#[test]
#[ignore = "starts the app on a hidden desktop"]
fn once_set_up_it_shows_the_shortcuts_and_saves_changes() {
    let folder = new_folder("home");
    let files = Files::new(folder.clone());
    let settings = Settings {
        engine: Some(Engine::Deepseek),
        ..Settings::default()
    };
    files.save_settings(&settings).unwrap();
    let app = with_window("home", &folder, |page, files| {
        // There is no key, so the window opens and says so, with the button that fixes it.
        page.named("The API key is missing.");
        page.expand("Shortcuts");
        page.named("Change Ctrl for “Read a message”");
        // One press of Ctrl would get in the way of everything, so it asks for other keys.
        page.select("Press once");
        page.named("Press the keys, or Esc to cancel.");
        page.press("Cancel");
        assert_eq!(files.settings().unwrap().read, Gesture::default());
        page.select("Hold");
        until("the saved shortcut", || {
            (files.settings().unwrap().read.way == Way::Hold).then_some(())
        });
        // Without a shortcut, only the taxi is left, so it asks before that is gone too.
        page.select("Off");
        until("the shortcut to be off", || {
            (files.settings().unwrap().read.way == Way::Off).then_some(())
        });
        let taxi: IUIAutomationTogglePattern = page.usable(
            "Show a taxi beside what would be translated",
            UIA_TogglePatternId,
        );
        let _ = unsafe { taxi.Toggle() };
        page.named("Show the taxi?");
        assert!(!files.settings().unwrap().taxi);
        page.press("Show the taxi");
        until("the taxi", || files.settings().unwrap().taxi.then_some(()));
        page.select("Keep it, and add the translation under it");
        until("the saved choice", || {
            files.settings().unwrap().keep_both.then_some(())
        });
        let startup: IUIAutomationTogglePattern =
            page.usable("Start with Windows", UIA_TogglePatternId);
        assert_eq!(startup_entry(&folder), None);
        let _ = unsafe { startup.Toggle() };
        let command = until("the entry", || startup_entry(&folder));
        assert!(command.starts_with('"') && command.ends_with("wordtaxi.exe\" --startup"));
        let build = files.settings().unwrap().startup_build;
        assert!(build.is_some());

        // Turning it off must not work halfway, or it would be on again after the next update.
        let file = folder.join("settings.json");
        let read_only = |yes| {
            let mut permissions = std::fs::metadata(&file).unwrap().permissions();
            permissions.set_readonly(yes);
            std::fs::set_permissions(&file, permissions).unwrap();
        };
        read_only(true);
        let startup: IUIAutomationTogglePattern =
            page.usable("Start with Windows", UIA_TogglePatternId);
        let _ = unsafe { startup.Toggle() };
        page.named("Couldn't save.");
        read_only(false);
        assert_eq!(startup_entry(&folder).as_ref(), Some(&command));
        assert_eq!(files.settings().unwrap().startup_build, build);
        page.press("Add a key");
        page.named("DeepSeek API key");
        assert_eq!(files.settings().unwrap().engine, Some(Engine::Deepseek));
    });

    end(app, &folder);

    // The installer of another version took the entry away. The app puts it back at the next start,
    // which is a quiet one, even though there is something to say.
    let command = startup_entry(&folder).unwrap();
    forget_startup(&folder);
    files
        .save_settings(&Settings {
            startup_build: Some(1),
            ..settings
        })
        .unwrap();
    let app = start("quiet", &folder, &command);
    until("the entry again", || {
        (startup_entry(&folder)? == command).then_some(())
    });
    std::thread::sleep(std::time::Duration::from_secs(2));
    let is_page = |w| ["WordTaxi", "WordTaxi bubble"].contains(&title(w).as_str());
    assert!(
        !app.windows().into_iter().any(is_page),
        "it opened a window"
    );
    assert!(!folder.join("EBWebView").exists(), "it started a browser");
    assert_ne!(files.settings().unwrap().startup_build, Some(1));
    end(app, &folder);
    forget_startup(&folder);
}
