//! Real services. Run with `cargo test --test engines -- --ignored --nocapture`.

use std::{
    net::TcpStream,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::time::{sleep, timeout};
use wordtaxi::{
    App,
    marked::{Kind, Mark, Marked, Run},
    translate::{self, Direction, Engine, local::Room, signin::Servers},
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
    app.local.start(Room::Usual).await.unwrap();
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

/// Shows how well the marks and lines of a message come through. Also in WORDTAXI_FOLDER.
#[tokio::test]
#[ignore = "needs the model"]
async fn the_local_model_keeps_the_look() {
    let folder = std::env::var_os("WORDTAXI_FOLDER").expect("WORDTAXI_FOLDER");
    let app = app(folder.into(), Engine::Local);
    let things = [
        "pan", "queso", "tomates", "vino", "arroz", "flores", "pescado",
    ];
    let days = ["El lunes", "El martes", "El viernes", "Ayer", "Anoche"];
    let line = |i: usize| {
        let (day, thing) = (days[i % 5], things[i % 7]);
        format!("{day} compré {thing} para {i} personas y luego volví andando a casa.\n")
    };
    let long: String = (2..47).map(line).collect();
    for (kinds, text) in [
        ("text", "hola **amigo**, eso es *muy* importante"),
        (
            "h1 text text text",
            "Reglas del **torneo**\n• llegad a las **nueve**\n• traed vuestro *propio* mando\n  ◦ con cable, si puede ser",
        ),
        (
            "text quote quote text",
            "Ana dijo:\n¿Y si llueve?\nEntonces jugamos en casa\nyo digo que sí",
        ),
        (
            "text code code text",
            "prueba esto:\nprintln!(\"hola\");\n\ny luego usa `/ayuda`",
        ),
        ("small", "mensaje automático, no contestéis"),
        (
            "name text text name text name text",
            "Sol:\noye **ya** llegaste?\nte estamos esperando\nMateo 🌊:\nvoy tarde, 10 min\nSol:\njajaja siempre igual",
        ),
        (
            "name text name text",
            "ゆき:\n今日は行けないかも\nMateo:\n大丈夫、また今度ね",
        ),
        ("text", "~~odio~~ amo este juego, __de verdad__"),
        ("text", "**今日は休みです。**明日また来てください。"),
        ("text", long.trim_end()),
    ] {
        let marked = marked(kinds, text);
        let start = Instant::now();
        let found = translate::translate(&app, &marked, "English", Direction::Theirs)
            .await
            .unwrap();
        let (old, new) = (marked.markdown(), found.text.markdown());
        let seconds = start.elapsed().as_secs_f32();
        println!("{seconds:.1} s\n{old:.700}\n->\n{new:.700}\n");
        assert_eq!(new.lines().count(), old.lines().count());
    }
}

/// Its memory is free again while nobody translates. Also in WORDTAXI_FOLDER.
#[tokio::test]
#[ignore = "needs the model"]
async fn the_local_model_goes_when_idle_and_comes_back() {
    let folder = std::env::var_os("WORDTAXI_FOLDER").expect("WORDTAXI_FOLDER");
    let mut app = app(folder.into(), Engine::Local);
    let idle = Duration::from_secs(2);
    Arc::get_mut(&mut app).unwrap().local.idle = idle;
    let translate = async |text: &str| {
        translate::translate(&app, &text.into(), "English", Direction::Theirs).await
    };
    let line = |i| format!("El día {i} compré pan para {i} personas y luego volví a casa.\n");
    let long: String = (2..10).map(line).collect();

    let first = url(&app).await;
    let left = end_of(&first).await;
    println!("ended {:.1} s after loading", left.as_secs_f32());
    assert!(left > idle * 3 / 4);

    let start = Instant::now();
    translate("hola, ¿qué tal?").await.unwrap();
    println!("back in {:.1} s", start.elapsed().as_secs_f32());
    let second = url(&app).await;
    assert_ne!(second, first);

    let start = Instant::now();
    translate(&long).await.unwrap();
    println!("a long one took {:.1} s", start.elapsed().as_secs_f32());
    assert!(start.elapsed() > idle * 3 / 2, "too short to show anything");
    let same = url(&app).await;
    assert_eq!(same, second, "it ended in the middle");

    // One that needs more room, while the model still answers another.
    let more = async {
        sleep(Duration::from_millis(100)).await;
        app.local.start(Room::Large).await.unwrap().url.clone()
    };
    let (answer, large) = tokio::join!(translate("hola, ¿qué tal?"), more);
    answer.unwrap();
    assert_ne!(large, second);
    assert_eq!(url(&app).await, large, "enough for the others too");

    let given_up = timeout(idle / 2, translate(&long)).await;
    assert!(given_up.is_err(), "too short to give up on");
    let left = end_of(&large).await;
    println!("ended {:.1} s after giving up", left.as_secs_f32());
    assert!(left > idle * 3 / 4);

    // As when the user picks another translator, and then this one again.
    let third = url(&app).await;
    app.local.stop().await;
    let left = end_of(&third).await;
    println!("ended {:.1} s after stopping it", left.as_secs_f32());
    assert!(left < idle / 2);
    translate("hola, ¿qué tal?").await.unwrap();
}

/// Where the model is, which is another place each time that it is loaded.
async fn url(app: &App) -> String {
    let server = app.local.start(Room::Usual).await.unwrap();
    server.url.clone()
}

/// Waits until the model's process is gone: then nothing takes connections there anymore.
async fn end_of(url: &str) -> Duration {
    let address = url.trim_start_matches("http://").parse().unwrap();
    let start = Instant::now();
    while TcpStream::connect_timeout(&address, Duration::from_millis(200)).is_ok() {
        assert!(start.elapsed() < Duration::from_secs(10), "it doesn't end");
        sleep(Duration::from_millis(50)).await;
    }
    start.elapsed()
}

/// Lines of these kinds, with some marks in Markdown.
fn marked(kinds: &str, text: &str) -> Marked {
    let mut all: Marked = text.into();
    let kinds = kinds.split(' ').chain(std::iter::repeat("text"));
    for (line, kind) in all.lines.iter_mut().zip(kinds) {
        line.kind = match kind {
            "h1" => Kind::H1,
            "quote" => Kind::Quote,
            "small" => Kind::Small,
            "code" => Kind::Code,
            "name" => Kind::Name,
            _ => Kind::Text,
        };
        let signs = [
            ("**", Mark::Bold),
            ("__", Mark::Underline),
            ("~~", Mark::Strike),
            ("`", Mark::Code),
            ("*", Mark::Italic),
        ];
        let text = line.runs.remove(0).text;
        let sign = signs.iter().filter(|_| line.kind != Kind::Code);
        let mut rest = text.as_str();
        let signs: Vec<_> = sign.collect();
        while let Some((at, sign, mark)) = signs
            .iter()
            .filter_map(|(sign, mark)| Some((rest.find(sign)?, *sign, *mark)))
            .min_by_key(|(at, ..)| *at)
        {
            let after = &rest[at + sign.len()..];
            let (inside, after) = after.split_once(sign).unwrap();
            line.runs.push(Run::new(&rest[..at]));
            line.runs.push(Run {
                marks: vec![mark],
                ..Run::new(inside)
            });
            rest = after;
        }
        line.runs.push(Run::new(rest));
        line.runs.retain(|r| !r.text.is_empty());
    }
    all
}
