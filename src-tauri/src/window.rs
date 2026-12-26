//! The tray icon, the two windows and what they may ask for.

use crate::{
    App,
    desktop::{self, Desktop, Event, Part},
    icon,
    languages::{self, LANGUAGES},
    page,
    presses::{self, Gesture, Trigger},
    startup::{self, Startup},
    store::{self, Settings},
    translate::{self, Engine, Failure, Model, chatgpt, signin},
    tray, windows_list,
};
use serde::Serialize;
use serde_json::{Map, Value};
use std::{
    collections::HashMap,
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};
use tauri::{
    AppHandle, Emitter, Manager, RunEvent, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
    WindowEvent, Wry,
    image::Image,
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};
use tauri_plugin_opener::OpenerExt;
use tokio::sync::Notify;
use windows::{
    Win32::{
        Foundation::{LPARAM, WPARAM},
        UI::WindowsAndMessaging::{
            DestroyIcon, GetSystemMetrics, HICON, ICON_BIG, ICON_SMALL, MB_ICONERROR, MB_TOPMOST,
            MessageBoxW, SM_CXSMICON, SendMessageW, WM_SETICON,
        },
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
    /// The language to use as long as the user hasn't picked one.
    automatic: &'static str,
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
    /// Why the last download failed.
    install_failure: Option<Failure>,
    /// Keys that don't work because another program has taken them.
    taken: Vec<String>,
    /// The longest time between the two taps of a double-tap, in milliseconds.
    gap: u32,
    /// Why the translator in use can't translate.
    problem: Option<Failure>,
    /// Whether Windows starts the app.
    startup: bool,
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
    let is_free = |g: &Gesture| {
        let free = |t: Option<Trigger>| t.is_none_or(|t| !desktop::is_taken(t.keys));
        g.trigger().is_ok_and(free)
    };
    let taken = [&settings.read, &settings.write]
        .into_iter()
        .filter(|g| !is_free(g))
        .map(|g| g.keys.clone())
        .collect();
    let account = secrets.chatgpt.as_ref().filter(|a| a.tokens.is_some());
    let missing = match settings.engine {
        Some(Engine::Chatgpt) if account.is_none() => Some("signin"),
        Some(Engine::Local) if !app.local.installed() => Some("download"),
        Some(e) if listed.contains(&e) && !secrets.keys.contains_key(&e) => Some("nokey"),
        _ => None,
    };
    View {
        problem: app.problem().or(missing.map(Failure::new)),
        automatic: languages::of_windows(),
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
        install_failure: app.local.failure(),
        taken,
        gap: presses::longest_gap(),
        startup: startup().is_on(),
        settings,
    }
}

type Shared<'a> = State<'a, Arc<App>>;

#[tauri::command]
fn view(app: Shared) -> View {
    describe(&app)
}

/// Gets only what the user changed, because this window may not know about the latest changes yet.
#[tauri::command]
async fn save(
    new: Map<String, Value>,
    app: Shared<'_>,
    desktop: State<'_, Desktop>,
) -> Result<View, Failure> {
    let with = |s: &Settings| s.with(new.clone()).map_err(|e| Failure::with("save", e));
    let old = app.settings();
    let wanted = with(&old)?;
    let read = wanted.read.trigger().map_err(Failure::new)?;
    let write = wanted.write.trigger().map_err(Failure::new)?;
    if let (Some(read), Some(write)) = (read, write)
        && read.clashes(write)
    {
        return Err(Failure::new("clash"));
    }
    let new_model = old.models != wanted.models;
    // The bubble can have changed another one just now.
    app.update_settings(|s| *s = with(s).unwrap_or(wanted))?;
    if new_model {
        app.next_round(); // the model may have been the problem
    }
    desktop.send(Event::SettingsChanged);
    Ok(describe(&app))
}

#[tauri::command]
fn start_with_windows(on: bool, app: Shared) -> Result<View, Failure> {
    let before = app.settings().startup_build;
    app.update_settings(|s| s.startup_build = on.then(startup::build))?;
    if let Err(e) = startup().set(on) {
        app.update_settings(|s| s.startup_build = before)?;
        return Err(Failure::with("startup", e));
    }
    Ok(describe(&app))
}

/// The user may have changed it in the Task Manager meanwhile.
#[tauri::command]
fn starts_with_windows() -> bool {
    startup().is_on()
}

/// Frees the memory of the local model if another translator is picked. The next translation loads it
/// again, so it never has to be there for nothing.
fn free_unused(app: &Arc<App>) {
    if app.settings().engine != Some(Engine::Local) {
        let app = app.clone();
        tauri::async_runtime::spawn(async move { app.local.stop().await });
    }
}

#[derive(Serialize)]
struct Tried {
    view: View,
    text: String,
    milliseconds: u128,
}

/// Tries this translator and, if it works, uses it from now on.
#[tauri::command]
async fn use_engine(
    engine: Engine,
    key: Option<String>,
    app: Shared<'_>,
) -> Result<Tried, Failure> {
    let start = Instant::now();
    let key = key.as_deref().map(str::trim);
    if key.is_some_and(|k| k.is_empty() || k.chars().any(|c| !c.is_ascii_graphic())) {
        return Err(Failure::new("key"));
    }
    let result = translate::switch_to(&app, engine, key).await;
    if engine == Engine::Local && result.is_ok() {
        app.local.set_failure(None);
    }
    free_unused(&app);
    Ok(Tried {
        text: result?,
        milliseconds: start.elapsed().as_millis(),
        view: describe(&app),
    })
}

#[tauri::command]
fn remove_key(engine: Engine, app: Shared) -> Result<View, Failure> {
    app.update_secrets(|s| drop(s.keys.remove(&engine)))?;
    translate::stop_using(&app, engine)?;
    Ok(describe(&app))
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
    let result = tokio::select! {
        result = async {
            signin::sign_in(&app, saved.as_deref(), open).await?;
            // An account can sign in and list models without being allowed to use them.
            let models = chatgpt::models(&app).await?;
            translate::switch_to(&app, Engine::Chatgpt, None).await.map(|_| models)
        } => result,
        () = stop.0.notified() => Err(Failure::new("stopped")),
    };
    free_unused(&app);
    if let Err(f) = &result
        && ["plan", "blocked", "rejected"].contains(&f.code)
    {
        // This account can't be used, so staying signed in would only be in the way of another.
        let _ = signin::sign_out(&app).await;
    }
    let models = result?;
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
    let told = signin::sign_out(&app).await;
    translate::stop_using(&app, Engine::Chatgpt)?;
    told?;
    Ok(describe(&app))
}

#[tauri::command]
async fn chatgpt_models(app: Shared<'_>) -> Result<Vec<Model>, Failure> {
    chatgpt::models(&app).await
}

#[tauri::command]
async fn install_local(handle: AppHandle, app: Shared<'_>) -> Result<View, Failure> {
    let before = app.settings().engine;
    app.local.set_failure(None);
    let result = async {
        app.local.install(&app.http).await?;
        translate::try_out(&app, Engine::Local, None).await?;
        // It takes a while, and they may have picked something else by now.
        if app.settings().engine == before {
            translate::start_using(&app, Some(Engine::Local))?;
        }
        Ok(())
    }
    .await;
    free_unused(&app);
    let failure = result
        .as_ref()
        .err()
        .filter(|f: &&Failure| f.code != "stopped");
    app.local.set_failure(failure.cloned());
    // The window may have been closed and opened again in the meantime.
    let _ = handle.emit_to("settings", "changed", ());
    result?;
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

#[tauri::command(async)]
fn installed_apps() -> Vec<windows_list::Program> {
    windows_list::installed_apps()
}

/// Only these pages, so the window can't open anything else.
#[tauri::command]
fn open_page(page: &str, handle: AppHandle) -> Result<(), Failure> {
    let url = match page {
        "usage" => "https://chatgpt.com/settings/usage",
        "deepseek" => "https://platform.deepseek.com/api_keys",
        "claude" => "https://platform.claude.com/settings/keys",
        "opencode" => "https://opencode.ai/console",
        "terms" => "https://github.com/Shilo/Shilo/blob/main/TERMS.md",
        _ => return Err(Failure::new("other")),
    };
    handle
        .opener()
        .open_url(url, None::<&str>)
        .map_err(|e| Failure::with("browser", e))
}

#[tauri::command]
fn bubble_fit(
    number: u64,
    width: f64,
    height: f64,
    least: f64,
    open: bool,
    over: bool,
    desktop: State<Desktop>,
) {
    desktop.send(Event::Fit {
        number,
        width,
        height,
        least,
        open,
        over,
    });
}

/// The page has what it needs to draw the bubble.
#[tauri::command]
fn bubble_ready(window: WebviewWindow, desktop: State<Desktop>) {
    if let Ok(window) = window.hwnd() {
        desktop.send(Event::Page(Ok(window.0 as isize)));
    }
}

/// The language to read messages in, from here on.
#[tauri::command]
fn bubble_pick_to(language: String, desktop: State<Desktop>) {
    desktop.send(Event::PickTo(language));
}

#[tauri::command]
fn bubble_pick(language: String, desktop: State<Desktop>) {
    desktop.send(Event::Pick(language));
}

#[tauri::command]
fn bubble_copy(part: Part, desktop: State<Desktop>) {
    desktop.send(Event::Copy(part));
}

#[tauri::command]
fn bubble_undo(desktop: State<Desktop>) {
    desktop.send(Event::Undo);
}

#[tauri::command]
fn bubble_reply(desktop: State<Desktop>) {
    desktop.send(Event::Reply);
}

/// Tells the settings window when the user does a shortcut in it, until it is turned off again. The
/// page also turns it off when it opens, because it may have been loaded again in the middle of that.
#[tauri::command]
fn try_shortcuts(on: bool, desktop: State<Desktop>) {
    desktop.send(Event::Try(on));
}

#[tauri::command]
fn languages() -> Vec<&'static str> {
    LANGUAGES.to_vec()
}

#[tauri::command]
fn my_language(app: Shared) -> String {
    app.settings().language().to_string()
}

/// The menu of the icon beside the clock.
struct TrayMenu {
    settings: MenuItem<Wry>,
    quit: MenuItem<Wry>,
}

pub fn name_tray_menu(handle: &AppHandle, language: &str) {
    let (settings, quit) = tray::words(language);
    let menu = handle.clone();
    // Changing it from another thread would wait for the main one.
    let _ = handle.run_on_main_thread(move || {
        let menu = menu.state::<TrayMenu>();
        let _ = menu.settings.set_text(settings);
        let _ = menu.quit.set_text(quit);
    });
}

#[tauri::command]
fn bubble_close(desktop: State<Desktop>) {
    desktop.send(Event::Close);
}

/// On another thread, for the same reason as `ask_for_settings`.
#[tauri::command(async)]
fn show_settings(handle: AppHandle) -> Result<(), Failure> {
    open_settings(&handle).map_err(|e| Failure::with("other", e))
}

/// A new page can't start while the main thread is still busy with an event, such as a click in
/// another page. Making it right there would wait for it forever, and freeze the whole app.
fn ask_for_settings(handle: &AppHandle) {
    let handle = handle.clone();
    std::thread::spawn(move || drop(open_settings(&handle)));
}

fn open_settings(handle: &AppHandle) -> tauri::Result<()> {
    if let Some(window) = handle.get_webview_window("settings") {
        window.unminimize()?;
        return window.set_focus();
    }
    let window =
        WebviewWindowBuilder::new(handle, "settings", WebviewUrl::App("settings.html".into()))
            .title("WordTaxi")
            .inner_size(560.0, 720.0)
            .min_inner_size(400.0, 420.0)
            .build()?;
    let _ = give_icons(&window); // a blurry icon is no reason to go without the window
    let desktop = handle.state::<Desktop>().inner().clone();
    window.on_window_event(move |event| {
        if let WindowEvent::Destroyed = event {
            desktop.send(Event::Try(false));
        }
    });
    // Windows opens it behind the chat app, because the bubble that they clicked never has the focus.
    window.set_focus()
}

/// Without these, the title bar and the taskbar both shrink the drawing for 32 pixels, and blur it.
fn give_icons(window: &WebviewWindow) -> Result<(), Box<dyn std::error::Error>> {
    let hwnd = window.hwnd()?;
    let scale = window.scale_factor()?;
    for (place, size) in [(ICON_SMALL, 16.0), (ICON_BIG, 24.0)] {
        // As a number, because the window's listener may run on any thread.
        let icon = icon::load((size * scale).round() as i32)?.0 as isize;
        let place = Some(WPARAM(place as usize));
        unsafe { SendMessageW(hwnd, WM_SETICON, place, Some(LPARAM(icon))) };
        window.on_window_event(move |event| {
            if let WindowEvent::Destroyed = event {
                let _ = unsafe { DestroyIcon(HICON(icon as *mut _)) };
            }
        });
    }
    Ok(())
}

/// Without any page of its own. It waits until they have read it.
pub fn complain(why: &str) {
    let why = HSTRING::from(why);
    // Or it would open behind the window that they are in. It doesn't take the focus, because while they
    // type, a space would close it unread.
    let how = MB_ICONERROR | MB_TOPMOST;
    unsafe { MessageBoxW(None, &why, w!("WordTaxi"), how) };
}

/// Tests use a folder of their own, so they never touch the user's settings.
fn own_folder() -> Option<std::ffi::OsString> {
    std::env::var_os("WORDTAXI_FOLDER")
}

/// How long tests want the bubble's page to stay. It then comes back every few seconds, as if somebody
/// used a shortcut, which they can't do on a hidden desktop.
fn test_bubble() -> Option<Duration> {
    own_folder()?;
    let keep = std::env::args().find_map(|a| a.strip_prefix("--bubble=")?.parse().ok());
    keep.map(Duration::from_millis)
}

fn startup() -> Startup {
    Startup::new(own_folder().as_deref().map(Path::new))
}

/// An update or a move must not end what the user has turned on.
fn keep_startup(app: &App) -> Result<(), Failure> {
    if let Some(last) = app.settings().startup_build {
        let build = startup::build();
        let still = startup()
            .restore(build != last)
            .map_err(|e| Failure::with("startup", e))?
            .then_some(build);
        if still != Some(last) {
            app.update_settings(|s| s.startup_build = still)?;
        }
    }
    Ok(())
}

fn setup(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let handle = app.handle().clone();
    if tauri::webview_version().is_err() {
        let _ = page::make(&handle); // this says where to get it
        std::process::exit(1); // without it the app can show nothing
    }
    let folder = match own_folder() {
        Some(folder) => folder.into(),
        None => {
            let folder = app.path().app_local_data_dir()?;
            // The ID until December 2026. Before any window, because its browser data is in there.
            store::adopt(&folder.with_file_name("app.wordtaxi.desktop"), &folder)?;
            folder
        }
    };
    let shared = Arc::new(App::new(folder, signin::Servers::default())?);
    app.manage(shared.clone());
    app.manage(StopSignIn::default());
    let (settings, quit) = tray::words(shared.settings().language());
    let settings = MenuItem::with_id(app, "settings", settings, true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", quit, true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&settings, &quit])?;
    app.manage(TrayMenu { settings, quit });
    let desktop = Desktop::start(shared.clone(), handle.clone(), test_bubble())?;
    if let Some(keep) = test_bubble() {
        let desktop = desktop.clone();
        std::thread::spawn(move || {
            loop {
                desktop.send(Event::FetchPage);
                std::thread::sleep(keep * 10);
            }
        });
    }
    app.manage(desktop);

    let tray_size = unsafe { GetSystemMetrics(SM_CXSMICON) } as u32;
    TrayIconBuilder::new()
        .icon(Image::from_app_icon_resource(tray_size)?)
        .tooltip("WordTaxi")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|handle, event| match event.id.as_ref() {
            "quit" => handle.exit(0),
            _ => ask_for_settings(handle),
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                ask_for_settings(tray.app_handle());
            }
        })
        .build(app)?;

    if !cfg!(debug_assertions) {
        let _ = keep_startup(&shared); // the settings show whether it is on
    }
    // The first start, or the translator lost its key, sign-in or model. Nobody asked for a window
    // when Windows starts the app, and the bubble says it too.
    let quiet = std::env::args().any(|a| a == startup::ARGUMENT);
    if !quiet && (shared.settings().engine.is_none() || describe(&shared).problem.is_some()) {
        open_settings(&handle)?;
    }
    Ok(())
}

pub fn run() {
    let mut builder = tauri::Builder::default();
    // A copy with its own folder runs beside the user's, instead of handing over to it.
    if own_folder().is_none() {
        builder = builder.plugin(tauri_plugin_single_instance::init(|handle, args, _| {
            if !args.iter().any(|a| a == startup::ARGUMENT) {
                ask_for_settings(handle);
            }
        }));
    }
    let result = builder
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            view,
            save,
            start_with_windows,
            starts_with_windows,
            use_engine,
            remove_key,
            sign_in,
            stop_sign_in,
            sign_out,
            chatgpt_models,
            install_local,
            local_progress,
            stop_install,
            open_apps,
            installed_apps,
            open_page,
            show_settings,
            bubble_ready,
            bubble_fit,
            bubble_pick,
            bubble_pick_to,
            bubble_copy,
            bubble_undo,
            bubble_reply,
            bubble_close,
            try_shortcuts,
            languages,
            my_language
        ])
        .setup(|app| {
            // Without this the app would just not appear, with no reason given.
            setup(app).inspect_err(|e| complain(&e.to_string()))
        })
        .build(tauri::generate_context!());
    match result {
        Ok(app) => app.run(|_, event| {
            // The app goes on without a window. Only "Quit" ends it, and that comes with a code.
            if let RunEvent::ExitRequested {
                code: None, api, ..
            } = event
            {
                api.prevent_exit();
            }
        }),
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    }
}
