//! Real services. Run with `cargo test --test engines -- --ignored --nocapture`.

use std::{sync::Arc, time::Instant};
use wordtaxi::{
    App,
    translate::{self, Direction, Engine, signin::Servers},
};

fn app(folder: std::path::PathBuf, engine: Engine) -> Arc<App> {
    let app = App::new(folder, Servers::default()).unwrap();
    app.update_settings(|s| s.engine = Some(engine)).unwrap();
    Arc::new(app)
}

/// Every service must turn a wrong key into the same clear answer.
#[tokio::test]
#[ignore = "asks the real services"]
async fn a_wrong_key_is_named_as_such() {
    let folder = std::env::temp_dir().join(format!("wordtaxi-keys-{}", std::process::id()));
    for engine in [Engine::Deepseek, Engine::Opencode, Engine::Claude] {
        let app = app(folder.clone(), engine);
        app.update_secrets(|s| drop(s.keys.insert(engine, "sk-not-a-real-key".into())))
            .unwrap();
        let failure = translate::translate(&app, &"hello".into(), "Spanish", Direction::Mine)
            .await
            .unwrap_err();
        println!("{engine:?}: {failure:?}");
        assert_eq!(failure.code, "key", "{engine:?}");
    }
    std::fs::remove_dir_all(folder).unwrap();
}

/// Downloads 1.4 GB into WORDTAXI_FOLDER the first time.
#[tokio::test]
#[ignore = "downloads the model"]
async fn the_local_model_translates_both_ways() {
    let folder = std::env::var_os("WORDTAXI_FOLDER").expect("WORDTAXI_FOLDER");
    let app = app(folder.into(), Engine::Local);
    if !app.local.installed() {
        let missing = translate::translate(&app, &"hello".into(), "Spanish", Direction::Mine).await;
        assert_eq!(missing.unwrap_err().code, "download");
    }
    let start = Instant::now();
    app.local.install(&app.http).await.unwrap();
    println!("installed in {:.1} s", start.elapsed().as_secs_f32());
    let start = Instant::now();
    app.local.start().await.unwrap();
    println!("loaded in {:.1} s", start.elapsed().as_secs_f32());
    for (text, to, direction) in [
        (
            "jajaja no mames wey, esa pelea estuvo brutal",
            "English",
            Direction::Theirs,
        ),
        (
            "草 それはやばいw 明日もやる？",
            "English",
            Direction::Theirs,
        ),
        (
            "yeah tomorrow works, same time?",
            "Spanish",
            Direction::Mine,
        ),
        (
            "look at https://example.com/x lol",
            "Japanese",
            Direction::Mine,
        ),
    ] {
        let start = Instant::now();
        let found = translate::translate(&app, &text.into(), to, direction)
            .await
            .unwrap();
        println!(
            "{:.2} s  {text} -> {found:?}",
            start.elapsed().as_secs_f32()
        );
        assert_ne!(found.text.plain(), text);
    }
}
