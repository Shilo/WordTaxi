//! The real app with a folder of its own, on a hidden desktop. Needs the app built with its pages:
//! `npx tauri build --no-bundle`. Run with `cargo test --test window -- --ignored`.

mod hidden;

use hidden::{Reader, until};
use windows::{Win32::UI::Accessibility::*, core::Interface};
use wordtaxi::{store::Files, translate::Engine, uia::title};

#[test]
#[ignore = "starts the app on a hidden desktop"]
fn the_first_start_asks_how_to_translate_and_saves_it() {
    let folder = std::env::temp_dir().join(format!("wordtaxi-window-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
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
    let app = hidden::start("window", &program, &own);
    let window = app.window("the settings window", |w| title(w) == "WordTaxi");
    let reader = Reader::new(window);
    let named = |name: &str| until(name, || reader.find(UIA_NamePropertyId, name));

    // The page shows it a moment before it can be picked.
    let choice: IUIAutomationSelectionItemPattern = until("the choice", || {
        let choice = named("An API key DeepSeek, Claude or OpenCode.");
        unsafe { choice.GetCurrentPattern(UIA_SelectionItemPatternId) }
            .ok()?
            .cast()
            .ok()
    });
    unsafe { choice.Select() }.unwrap();

    named("DeepSeek API key");
    let files = Files::new(folder.clone());
    until("the saved choice", || {
        (files.settings().unwrap().engine == Some(Engine::Deepseek)).then_some(())
    });
    drop(app);
    until("the browser to let go of its files", || {
        std::fs::remove_dir_all(&folder).ok()
    });
}
