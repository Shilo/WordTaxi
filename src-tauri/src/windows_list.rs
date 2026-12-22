//! Which programs there are, and which have a window open.

use serde::Serialize;
use std::{collections::BTreeMap, path::Path};
use windows::{
    Win32::{
        Foundation::{CloseHandle, HWND, LPARAM, RECT},
        Graphics::Gdi::{
            GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
        },
        System::{
            Com::{COINIT_MULTITHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize},
            Threading::{
                OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
                QueryFullProcessImageNameW,
            },
        },
        UI::{
            Shell::{
                BHID_EnumItems, IEnumShellItems, IShellItem, IShellItem2, PropertiesSystem,
                SHCreateItemFromParsingName, SIGDN_NORMALDISPLAY,
            },
            WindowsAndMessaging::{
                EnumWindows, GWL_EXSTYLE, GetWindowLongW, GetWindowRect, GetWindowTextLengthW,
                GetWindowThreadProcessId, IsWindowVisible, IsZoomed, WS_EX_TOOLWINDOW,
            },
        },
    },
    core::{BOOL, HSTRING, Interface, PWSTR, Result, w},
};

/// The program's file name without ".exe", in lower case: "discord". Empty if Windows won't say.
pub fn exe_of(process: u32) -> String {
    let mut buffer = [0; 1024];
    let mut length = buffer.len() as u32;
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process) else {
            return String::new();
        };
        let path = PWSTR(buffer.as_mut_ptr());
        let known = QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, path, &mut length);
        let _ = CloseHandle(handle);
        if known.is_err() {
            return String::new();
        }
    }
    name_of(&String::from_utf16_lossy(&buffer[..length as usize]))
}

/// "discord" for the path of Discord.exe.
fn name_of(path: &str) -> String {
    let path = path.trim_matches('"').to_lowercase();
    let name = path.rsplit(['\\', '/']).next().unwrap_or_default();
    name.strip_suffix(".exe").unwrap_or(name).to_string()
}

/// A game or a film over the whole screen.
pub fn is_full_screen(window: HWND) -> bool {
    let (mut place, mut screen) = (RECT::default(), MONITORINFO::default());
    screen.cbSize = size_of::<MONITORINFO>() as u32;
    unsafe {
        let monitor = MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST);
        let known = GetWindowRect(window, &mut place).is_ok()
            && GetMonitorInfoW(monitor, &mut screen).as_bool();
        let all = screen.rcMonitor;
        known
            && !IsZoomed(window).as_bool() // only as large as it gets, with its title and buttons
            && place.left <= all.left
            && place.top <= all.top
            && place.right >= all.right
            && place.bottom >= all.bottom
    }
}

#[derive(Debug, Serialize, PartialEq)]
pub struct Program {
    /// Its file name, as `exe_of` gives it.
    pub exe: String,
    /// What the Start menu calls it.
    pub name: String,
}

/// All that Windows has in its Start menu, by name. Takes a moment.
pub fn installed_apps() -> Vec<Program> {
    // On its own thread, which this makes ready for the shell and leaves as it was.
    let all = std::thread::spawn(|| unsafe {
        let ready = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
        let all = start_menu().unwrap_or_default();
        if ready {
            CoUninitialize();
        }
        all
    });
    // Some programs have several entries, such as "Firefox" and "Firefox Safe Mode".
    let mut names: BTreeMap<String, String> = BTreeMap::new();
    for Program { exe, name } in all.join().unwrap_or_default() {
        let known = names.entry(exe).or_insert_with(|| name.clone());
        if name.chars().count() < known.chars().count() {
            *known = name;
        }
    }
    names.remove(&exe_of(std::process::id()));
    let named = names.into_iter().map(|(exe, name)| Program { exe, name });
    let mut all: Vec<_> = named.collect();
    all.sort_by_key(|p| p.name.to_lowercase());
    all
}

fn start_menu() -> Result<Vec<Program>> {
    let key = |name| unsafe {
        let mut key = Default::default();
        PropertiesSystem::PSGetPropertyKeyFromName(name, &mut key).map(|()| key)
    };
    let target = key(w!("System.Link.TargetParsingPath"))?;
    let arguments = key(w!("System.Link.Arguments"))?;
    let package = key(w!("System.AppUserModel.PackageInstallPath"))?;
    let id = key(w!("System.AppUserModel.ID"))?;
    let mut all = Vec::new();
    unsafe {
        let folder: IShellItem =
            SHCreateItemFromParsingName(&HSTRING::from("shell:AppsFolder"), None)?;
        let items: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
        let mut item = [None];
        while items.Next(&mut item, None).is_ok() {
            let Some(item) = item[0].take() else { break };
            let Ok(item) = item.cast::<IShellItem2>() else {
                continue; // one broken entry is no reason to go without the others
            };
            let text = |key| item.GetString(key).ok().map(|t| taken(t));
            let exe = match text(&package) {
                Some(folder) => packaged(&folder, &text(&id).unwrap_or_default()),
                None => {
                    text(&target).and_then(|t| started(&t, &text(&arguments).unwrap_or_default()))
                }
            };
            if let (Some(exe), Ok(name)) = (exe, item.GetDisplayName(SIGDN_NORMALDISPLAY)) {
                let name = taken(name);
                all.push(Program { exe, name });
            }
        }
    }
    Ok(all)
}

unsafe fn taken(text: PWSTR) -> String {
    unsafe {
        let copy = text.to_string().unwrap_or_default();
        CoTaskMemFree(Some(text.0.cast()));
        copy
    }
}

/// The program that a shortcut starts, unless it is one of Windows' own tools or only removes another.
fn started(target: &str, arguments: &str) -> Option<String> {
    let path = target.to_lowercase();
    let windows = std::env::var("SystemRoot").unwrap_or("C:\\Windows".into());
    if !path.ends_with(".exe") || path.starts_with(&windows.to_lowercase()) {
        return None;
    }
    let name = name_of(target);
    match name.as_str() {
        // Many apps, such as Slack, are started by what updates them.
        "update" => {
            let (_, rest) = arguments.split_once("--processStart")?;
            let rest = rest.trim_start_matches(['=', ' ']);
            let program = match rest.strip_prefix('"') {
                Some(rest) => rest.split('"').next(),
                None => rest.split_whitespace().next(),
            };
            program.map(name_of).filter(|n| !n.is_empty())
        }
        // Web pages that look like apps. Their window belongs to the browser.
        "chrome_proxy" | "msedge_proxy" => None,
        _ if name.starts_with("unins") => None,
        _ => Some(name),
    }
}

/// The program of an app from the Store. `id` is the package's name, "!" and the app's.
fn packaged(folder: &str, id: &str) -> Option<String> {
    let manifest = std::fs::read_to_string(Path::new(folder).join("AppxManifest.xml")).ok()?;
    in_manifest(&manifest, id.rsplit('!').next()?)
}

fn in_manifest(manifest: &str, app: &str) -> Option<String> {
    let value = |tag: &str, name: &str| {
        let (_, rest) = tag.split_once(&format!(" {name}=\""))?;
        Some(rest.split('"').next()?.to_string())
    };
    let tags = manifest
        .split('<')
        .filter(|t| t.starts_with("Application "));
    let tags = tags.map(|t| {
        t.split('>')
            .next()
            .unwrap_or(t)
            .replace(['\r', '\n', '\t'], " ")
    });
    let mut tags = tags.filter(|t| value(t, "Id").as_deref() == Some(app));
    let name = name_of(&value(&tags.next()?, "Executable")?);
    (!name.is_empty()).then_some(name)
}

/// Discord's own app and its test versions.
pub fn is_discord(exe: &str) -> bool {
    matches!(exe, "discord" | "discordptb" | "discordcanary")
}

/// Ctrl+C there ends the running program instead of copying.
pub fn is_terminal(exe: &str) -> bool {
    matches!(
        exe,
        "windowsterminal"
            | "openconsole"
            | "conhost"
            | "cmd"
            | "powershell"
            | "pwsh"
            | "wsl"
            | "mintty"
            | "putty"
            | "kitty"
            | "alacritty"
            | "wezterm-gui"
            | "tabby"
            | "hyper"
    )
}

pub fn process_of(window: HWND) -> u32 {
    let mut process = 0;
    unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
    process
}

/// Programs with a visible, titled window, sorted and without repeats.
pub fn open_apps() -> Vec<String> {
    extern "system" fn collect(window: HWND, list: LPARAM) -> BOOL {
        let list = unsafe { &mut *(list.0 as *mut Vec<String>) };
        let shown = unsafe {
            IsWindowVisible(window).as_bool()
                && GetWindowTextLengthW(window) > 0
                && GetWindowLongW(window, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 == 0
        };
        let process = process_of(window);
        if shown && process != std::process::id() {
            list.push(exe_of(process));
        }
        true.into()
    }
    let mut apps: Vec<String> = Vec::new();
    let _ = unsafe { EnumWindows(Some(collect), LPARAM(&raw mut apps as isize)) };
    apps.retain(|a| !a.is_empty());
    apps.sort();
    apps.dedup();
    apps
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_the_program_behind_a_shortcut() {
        let started = |target, arguments| started(target, arguments);
        assert_eq!(
            started(r"C:\Program Files\Mozilla Firefox\firefox.exe", "").as_deref(),
            Some("firefox")
        );
        let update = r"C:\Users\me\AppData\Local\slack\Update.exe";
        for arguments in [
            "--processStart slack.exe",
            "--processStart \"slack.exe\" --process-start-args \"-x\"",
            "--processStart=slack.exe",
        ] {
            assert_eq!(started(update, arguments).as_deref(), Some("slack"));
        }
        assert_eq!(started(update, ""), None);
        assert_eq!(started(r"C:\Program Files\X\unins000.exe", ""), None);
        assert_eq!(started(r"C:\Program Files\X\chrome_proxy.exe", ""), None);
        assert_eq!(started(r"C:\Program Files\X\manual.pdf", ""), None);
    }

    #[test]
    fn knows_the_program_of_a_store_app() {
        let manifest = "<Package><Applications>\
            <Application Id=\"Other\" Executable=\"other.exe\"/>\
            <Application Id=\"App\"\r\n  Executable=\"bin\\Gajim.exe\" EntryPoint=\"x\"><b/></Application>\
            <Application Id=\"Page\" StartPage=\"https://example.com\"/></Applications></Package>";
        assert_eq!(in_manifest(manifest, "App").as_deref(), Some("gajim"));
        assert_eq!(in_manifest(manifest, "Page"), None);
        assert_eq!(in_manifest(manifest, "None"), None);
    }

    #[test]
    fn finds_what_is_installed() {
        let all = installed_apps();
        let edge = all.iter().find(|p| p.exe == "msedge").expect("Edge");
        assert!(edge.name.contains("Edge"), "{edge:?}");
        assert!(all.iter().all(|p| !p.exe.is_empty() && !p.name.is_empty()));
    }
}
