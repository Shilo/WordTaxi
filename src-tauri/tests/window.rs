//! The real app with a folder of its own, on a hidden desktop. Needs the app built with its pages:
//! `npx tauri build --no-bundle`. Run with `cargo test --test window -- --ignored`.

mod hidden;

use hidden::{Reader, until};
use std::path::{Path, PathBuf};
use windows::{Win32::UI::Accessibility::*, core::Interface};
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

/// Starts the app, does `test` with its settings window and what it saves, and cleans up.
fn with_window(name: &str, folder: &Path, test: impl FnOnce(&Page, &Files)) {
    let program = format!(
        "\"{}/target/release/wordtaxi.exe\"",
        env!("CARGO_MANIFEST_DIR")
    );
    // Its own browser data too, or it would join the browser of a copy that the user has open.
    let folder_name = folder.to_str().unwrap();
    let own = [
        ("WORDTAXI_FOLDER", folder_name),
        ("WEBVIEW2_USER_DATA_FOLDER", folder_name),
    ];
    let app = hidden::start(name, &program, &own);
    let window = app.window("the settings window", |w| title(w) == "WordTaxi");
    test(
        &Page(Reader::new(window)),
        &Files::new(folder.to_path_buf()),
    );
    drop(app);
    until("the browser to let go of its files", || {
        std::fs::remove_dir_all(folder).ok()
    });
}

struct Page(Reader);

impl Page {
    fn named(&self, name: &str) -> IUIAutomationElement {
        until(name, || self.0.find(UIA_NamePropertyId, name))
    }

    /// The page shows a control a moment before it can be used.
    fn usable<T: Interface>(&self, name: &str, pattern: UIA_PATTERN_ID) -> T {
        until(name, || {
            unsafe { self.named(name).GetCurrentPattern(pattern) }
                .ok()?
                .cast()
                .ok()
        })
    }

    /// The first one with this name, if there are more.
    fn select(&self, name: &str) {
        let option: IUIAutomationSelectionItemPattern =
            self.usable(name, UIA_SelectionItemPatternId);
        // The page may draw itself again before it answers, and then this reports an error.
        let _ = unsafe { option.Select() };
    }

    fn press(&self, name: &str) {
        let button: IUIAutomationInvokePattern = self.usable(name, UIA_InvokePatternId);
        let _ = unsafe { button.Invoke() }; // the same
    }
}

#[test]
#[ignore = "starts the app on a hidden desktop"]
fn the_first_start_asks_for_a_language_and_a_translator() {
    let folder = new_folder("first");
    with_window("first", &folder, |page, files| {
        let language: IUIAutomationValuePattern = page.usable("Your language", UIA_ValuePatternId);
        assert_eq!(
            unsafe { language.CurrentValue() }.unwrap().to_string(),
            Settings::default().my_language,
            "it starts with the language of Windows"
        );
        page.press("Enter a key");
        page.named("DeepSeek API key");
        // Looking is not choosing.
        assert_eq!(files.settings().unwrap().engine, None);
    });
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
    with_window("home", &folder, |page, files| {
        // There is no key, so the window opens and says so, with the button that fixes it.
        page.named("The API key is missing.");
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
        page.select("Keep it, and add the translation under it");
        until("the saved choice", || {
            files.settings().unwrap().keep_both.then_some(())
        });
        page.press("Add a key");
        page.named("DeepSeek API key");
        assert_eq!(files.settings().unwrap().engine, Some(Engine::Deepseek));
    });
}
