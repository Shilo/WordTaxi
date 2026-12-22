//! Which programs have a window open.

use windows::{
    Win32::{
        Foundation::{CloseHandle, HWND, LPARAM},
        System::Threading::{
            OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
            QueryFullProcessImageNameW,
        },
        UI::WindowsAndMessaging::{
            EnumWindows, GWL_EXSTYLE, GetWindowLongW, GetWindowTextLengthW,
            GetWindowThreadProcessId, IsWindowVisible, WS_EX_TOOLWINDOW,
        },
    },
    core::{BOOL, PWSTR},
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
    let path = String::from_utf16_lossy(&buffer[..length as usize]).to_lowercase();
    let name = path.rsplit('\\').next().unwrap_or_default();
    name.strip_suffix(".exe").unwrap_or(name).to_string()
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
