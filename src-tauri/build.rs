use std::{fs, path::Path};

fn main() {
    // Without this, a new icon never gets into a program that was built before.
    println!("cargo:rerun-if-changed=icons/icon.ico");
    let out = std::env::var("OUT_DIR").unwrap();
    fs::write(Path::new(&out).join("tray.rs"), tray_words()).unwrap();
    tauri_build::build()
}

/// What `src/tray.rs` says in each language, from the texts of the windows.
fn tray_words() -> String {
    let read = |file: &str| {
        println!("cargo:rerun-if-changed={file}");
        fs::read_to_string(file).unwrap_or_else(|e| panic!("{file}: {e}"))
    };
    let i18n = read("../src/i18n.ts");
    let tags = i18n
        .split_once("const tags: Record<string, string> = {")
        .and_then(|(_, rest)| rest.split_once('}'))
        .expect("the languages in i18n.ts")
        .0;
    let words = tags.split("',").filter_map(|pair| {
        let (language, tag) = pair.split_once(": '")?;
        let language = language.trim().trim_matches('\'');
        let tag = if tag == "pt" { "pt-BR" } else { tag }; // the same as `fileOf` there
        let texts = read(&format!("../src/locales/{tag}.json"));
        let texts: serde_json::Value = serde_json::from_str(&texts).unwrap();
        let word = |name: &str| texts["tray"][name].as_str().expect(tag).to_string();
        let (settings, quit) = (word("settings"), word("quit"));
        Some(format!(
            "Words {{ language: {language:?}, settings: {settings:?}, quit: {quit:?} }},"
        ))
    });
    format!("[{}]", words.collect::<String>())
}
