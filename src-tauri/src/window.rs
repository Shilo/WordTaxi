//! The tray icon, the two windows and what they may ask for.

use crate::{
    App,
    desktop::{self, Desktop, Event},
    keys::Shortcut,
    languages::LANGUAGES,
    store::Settings,
    translate::{self, Direction, Engine, Failure, Model, chatgpt, signin},
    windows_list,
};
use serde::Serialize;
use std::{collections::HashMap, sync::Arc, time::Instant};
use tauri::{
    AppHandle, Manager, State, WebviewUrl, WebviewWindowBuilder,
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};
use tauri_plugin_opener::OpenerExt;
use tokio::sync::Notify;
use windows::{
    Win32::{
        Foundation::HWND,
        UI::WindowsAndMessaging::{MB_ICONERROR, MessageBoxW},
    },
    core::{HSTRING, w},
};

/// Ends a sign-in that is waiting for the browser.
#[derive(Default)]
struct StopSignIn(Notify);

/// What the settings window shows.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct View {
    settings: Settings,
    languages: Vec<&'static str>,
    models: HashMap<Engine, Vec<Model>>,
    /// Services that have a saved key. The keys themselves never leave this process.
    keys: Vec<Engine>,
    account: Option<String>,
    /// ChatGPT accounts that signed in here before, the last one used first.
    saved: Vec<Saved>,
    /// Filled in right after signing in.
    plans: Vec<Model>,
    installed: bool,
    downloading: Option<u64>,
    /// Shortcuts that another program has taken.
    taken: Vec<String>,
}

#[derive(Serialize)]
struct Saved {
    id: String,
    email: Option<String>,
}

fn describe(app: &App) -> View {
    let settings = Settings::clone(&app.settings());
    let secrets = app.secrets();
    let listed = [Engine::Deepseek, Engine::Claude, Engine::Opencode];
    let models = listed.map(|e| {
        let list = e.models().iter().map(|(id, name)| Model {
            id: id.to_string(),
            name: name.to_string(),
        });
        (e, list.collect())
    });
    let taken = [&settings.read_shortcut, &settings.write_shortcut]
        .into_iter()
        .filter(|s| !Shortcut::parse(s).is_some_and(desktop::is_free))
        .cloned()
        .collect();
    let account = secrets.chatgpt.as_ref().filter(|a| a.tokens.is_some());
    View {
        languages: LANGUAGES.to_vec(),
        models: models.into(),
        keys: secrets.keys.keys().copied().collect(),
        account: account.map(|a| a.email.clone().unwrap_or_default()),
        saved: secrets
            .accounts()
            .map(|a| Saved {
                id: a.client_id.clone(),
                email: a.email.clone(),
            })
            .collect(),
        plans: Vec::new(),
        installed: app.local.installed(),
        downloading: app.local.progress(),
        taken,
        settings,
    }
}

type Shared<'a> = State<'a, Arc<App>>;

#[tauri::command]
fn view(app: Shared) -> View {
    describe(&app)
}

#[tauri::command]
async fn save(
    new: Settings,
    app: Shared<'_>,
    desktop: State<'_, Desktop>,
) -> Result<View, Failure> {
    let read = Shortcut::parse(&new.read_shortcut).ok_or(Failure::new("shortcut"))?;
    let write = Shortcut::parse(&new.write_shortcut).ok_or(Failure::new("shortcut"))?;
    if read == write {
        return Err(Failure::new("sameshortcut"));
    }
    // The bubble writes the chats, and may have done so since this window opened.
    app.update_settings(|s| {
        *s = Settings {
            chats: std::mem::take(&mut s.chats),
            ..new
        }
    })?;
    desktop.send(Event::SettingsChanged);
    ready_engine(&app);
    Ok(describe(&app))
}

/// Loads the local model if it is picked, and frees its memory if not.
fn ready_engine(app: &Arc<App>) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if app.settings().engine == Some(Engine::Local) {
            // If it fails, the next translation says why.
            let _ = app.local.start().await;
        } else {
            app.local.stop().await;
        }
    });
}

#[tauri::command]
fn set_key(engine: Engine, key: String, app: Shared) -> Result<View, Failure> {
    let key = key.trim().to_string();
    if key.chars().any(|c| !c.is_ascii_graphic()) {
        return Err(Failure::new("key"));
    }
    app.update_secrets(|s| {
        if key.is_empty() {
            s.keys.remove(&engine)
        } else {
            s.keys.insert(engine, key)
        };
    })?;
    Ok(describe(&app))
}

#[derive(Serialize)]
struct Tried {
    text: String,
    milliseconds: u128,
}

/// Translates a sample, to show that the engine works and how fast it is.
#[tauri::command]
async fn try_engine(app: Shared<'_>) -> Result<Tried, Failure> {
    let start = Instant::now();
    let to = if app.settings().my_language == "Spanish" {
        "English"
    } else {
        "Spanish"
    };
    let sample = "yeah tomorrow works, same time?";
    let answer = translate::translate(&app, sample, to, Direction::Mine).await?;
    Ok(Tried {
        text: answer.text,
        milliseconds: start.elapsed().as_millis(),
    })
}

#[tauri::command]
async fn sign_in(
    saved: Option<String>,
    handle: AppHandle,
    app: Shared<'_>,
    stop: State<'_, StopSignIn>,
) -> Result<View, Failure> {
    stop.0.notify_waiters();
    let open = |url: &str| {
        handle
            .opener()
            .open_url(url, None::<&str>)
            .map_err(|e| Failure::with("browser", e))
    };
    let models = tokio::select! {
        result = async {
            signin::sign_in(&app, saved.as_deref(), open).await?;
            let models = chatgpt::models(&app).await?;
            chatgpt::check(&app).await.map(|()| models)
        } => result?,
        () = stop.0.notified() => return Err(Failure::new("stopped")),
    };
    Ok(View {
        plans: models,
        ..describe(&app)
    })
}

#[tauri::command]
fn stop_sign_in(stop: State<StopSignIn>) {
    stop.0.notify_waiters();
}

#[tauri::command]
async fn sign_out(app: Shared<'_>) -> Result<View, Failure> {
    signin::sign_out(&app).await?;
    Ok(describe(&app))
}

#[tauri::command]
async fn chatgpt_models(app: Shared<'_>) -> Result<Vec<Model>, Failure> {
    chatgpt::models(&app).await
}

#[tauri::command]
async fn install_local(app: Shared<'_>) -> Result<View, Failure> {
    app.local.install(&app.http).await?;
    ready_engine(&app);
    Ok(describe(&app))
}

#[tauri::command]
fn local_progress(app: Shared) -> Option<u64> {
    app.local.progress()
}

#[tauri::command]
fn stop_install(app: Shared) {
    app.local.cancel();
}

#[tauri::command]
fn open_apps() -> Vec<String> {
    windows_list::open_apps()
}

/// Only these pages, so the window can't open anything else.
#[tauri::command]
fn open_page(page: &str, handle: AppHandle) -> Result<(), Failure> {
    let url = match page {
        "usage" => "https://chatgpt.com/settings/usage",
        "deepseek" => "https://platform.deepseek.com/api_keys",
        "claude" => "https://platform.claude.com/settings/keys",
        "opencode" => "https://opencode.ai/console",
        _ => return Err(Failure::new("other")),
    };
    handle
        .opener()
        .open_url(url, None::<&str>)
        .map_err(|e| Failure::with("browser", e))
}

#[tauri::command]
fn bubble_fit(number: u64, width: f64, height: f64, desktop: State<Desktop>) {
    desktop.send(Event::Fit {
        number,
        width,
        height,
    });
}

#[tauri::command]
fn bubble_pick(language: String, desktop: State<Desktop>) {
    desktop.send(Event::Pick(language));
}

#[tauri::command]
fn bubble_copy(desktop: State<Desktop>) {
    desktop.send(Event::Copy);
}

#[tauri::command]
fn languages() -> Vec<&'static str> {
    LANGUAGES.to_vec()
}

#[tauri::command]
fn bubble_close(desktop: State<Desktop>) {
    desktop.send(Event::Close);
}

#[tauri::command]
fn show_settings(handle: AppHandle) -> Result<(), Failure> {
    open_settings(&handle).map_err(|e| Failure::with("other", e))
}

fn open_settings(handle: &AppHandle) -> tauri::Result<()> {
    if let Some(window) = handle.get_webview_window("settings") {
        window.unminimize()?;
        return window.set_focus();
    }
    WebviewWindowBuilder::new(handle, "settings", WebviewUrl::App("settings.html".into()))
        .title("WordTaxi")
        .inner_size(560.0, 720.0)
        .min_inner_size(400.0, 420.0)
        .build()?;
    Ok(())
}

/// Never takes the focus: the user stays in the chat app's text box.
fn make_bubble(handle: &AppHandle) -> tauri::Result<HWND> {
    WebviewWindowBuilder::new(handle, "bubble", WebviewUrl::App("bubble.html".into()))
        .title("WordTaxi bubble")
        .inner_size(400.0, 120.0)
        .visible(false)
        .focused(false)
        .focusable(false)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .build()?
        .hwnd()
}

/// Tests use a folder of their own, so they never touch the user's settings.
fn own_folder() -> Option<std::ffi::OsString> {
    std::env::var_os("WORDTAXI_FOLDER")
}

fn setup(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let handle = app.handle().clone();
    let folder = match own_folder() {
        Some(folder) => folder.into(),
        None => app.path().app_local_data_dir()?,
    };
    let shared = Arc::new(App::new(folder, signin::Servers::default())?);
    app.manage(shared.clone());
    app.manage(StopSignIn::default());
    let bubble = make_bubble(&handle)?;
    app.manage(Desktop::start(shared.clone(), handle.clone(), bubble)?);
    ready_engine(&shared);

    let settings = MenuItem::with_id(app, "settings", "Settings", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    TrayIconBuilder::new()
        .icon(app.default_window_icon().ok_or("no icon")?.clone())
        .tooltip("WordTaxi")
        .menu(&Menu::with_items(app, &[&settings, &quit])?)
        .show_menu_on_left_click(false)
        .on_menu_event(|handle, event| match event.id.as_ref() {
            "quit" => handle.exit(0),
            _ => drop(open_settings(handle)),
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let _ = open_settings(tray.app_handle());
            }
        })
        .build(app)?;

    if shared.settings().engine.is_none() {
        open_settings(&handle)?; // the first start: pick how to translate
    }
    Ok(())
}

pub fn run() {
    let mut builder = tauri::Builder::default();
    // A copy with its own folder runs beside the user's, instead of handing over to it.
    if own_folder().is_none() {
        builder = builder.plugin(tauri_plugin_single_instance::init(|handle, _, _| {
            drop(open_settings(handle))
        }));
    }
    let result = builder
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            view,
            save,
            set_key,
            try_engine,
            sign_in,
            stop_sign_in,
            sign_out,
            chatgpt_models,
            install_local,
            local_progress,
            stop_install,
            open_apps,
            open_page,
            show_settings,
            bubble_fit,
            bubble_pick,
            bubble_copy,
            bubble_close,
            languages
        ])
        .setup(|app| {
            // Without this the app would just not appear, with no reason given.
            setup(app).inspect_err(|e| unsafe {
                MessageBoxW(
                    None,
                    &HSTRING::from(e.to_string()),
                    w!("WordTaxi"),
                    MB_ICONERROR,
                );
            })
        })
        .run(tauri::generate_context!());
    if let Err(e) = result {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
