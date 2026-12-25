//! Runs a program on a desktop nobody sees, so a test shows nothing and leaves the keyboard, the
//! mouse and the focus alone.

#![allow(dead_code)] // no test needs all of it

use std::time::{Duration, Instant};
use windows::{
    Win32::{
        Foundation::{HANDLE, HWND, LPARAM, WPARAM},
        System::{
            Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx},
            DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard},
            StationsAndDesktops::*,
            SystemInformation::GetTickCount,
            Threading::{
                AttachThreadInput, CREATE_UNICODE_ENVIRONMENT, CreateProcessW, GetCurrentThreadId,
                PROCESS_INFORMATION, STARTUPINFOW,
            },
        },
        UI::{
            Accessibility::*,
            Input::KeyboardAndMouse::{
                SetKeyboardState, VIRTUAL_KEY, VK_DELETE, VK_PACKET, VK_RETURN, VK_SHIFT,
            },
            WindowsAndMessaging::{
                GetWindowThreadProcessId, SendMessageW, WM_CHAR, WM_KEYDOWN, WM_KEYUP,
            },
        },
    },
    core::{BOOL, BSTR, HSTRING, PWSTR},
};
use wordtaxi::{job::Job, keys::last_input};

pub struct Hidden {
    desktop: HDESK,
    _job: Job,
}

#[track_caller]
pub fn until<T>(what: &str, mut get: impl FnMut() -> Option<T>) -> T {
    let start = Instant::now();
    loop {
        if let Some(value) = get() {
            return value;
        }
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "timed out: {what}"
        );
        std::thread::sleep(Duration::from_millis(30));
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// Leaves the user's session: from here on, the clipboard is this test's own. Key presses don't work
/// there, not even posted ones, because it has no keyboard.
pub fn use_own_clipboard() {
    const ALL: u32 = 0x37f; // WINSTA_ALL_ACCESS
    unsafe {
        let own = CreateWindowStationW(None, 0, ALL, None).unwrap();
        SetProcessWindowStation(own).unwrap();
        // It is the same one for every test, so they can't run at the same time, and it can outlive
        // them.
        assert_ne!(station(), "WinSta0", "this is the user's clipboard");
        OpenClipboard(None).unwrap();
        EmptyClipboard().unwrap();
        CloseClipboard().unwrap();
    }
}

fn station() -> String {
    let mut name = [0u16; 200];
    unsafe {
        let here = HANDLE(GetProcessWindowStation().unwrap().0);
        let room = Some(name.as_mut_ptr().cast());
        GetUserObjectInformationW(here, UOI_NAME, room, size_of_val(&name) as u32, None).unwrap();
    }
    let end = name.iter().position(|u| *u == 0).unwrap();
    String::from_utf16_lossy(&name[..end])
}

/// Starts it there, and moves this thread there too. The program ends with the returned value.
pub fn start(name: &str, command: &str, extra: &[(&str, &str)]) -> Hidden {
    let access = [
        DESKTOP_CREATEWINDOW,
        DESKTOP_ENUMERATE,
        DESKTOP_READOBJECTS,
        DESKTOP_WRITEOBJECTS,
        DESKTOP_CREATEMENU,
        DESKTOP_HOOKCONTROL,
    ];
    let access = access.iter().fold(0, |all, one| all | one.0);
    let own = std::env::vars().filter(|(k, _)| !extra.iter().any(|(e, _)| e == k));
    let mut environment: Vec<u16> = own
        .chain(extra.iter().map(|(k, v)| (k.to_string(), v.to_string())))
        .flat_map(|(k, v)| wide(&format!("{k}={v}")))
        .chain([0])
        .collect();
    unsafe {
        let label = HSTRING::from(format!("translator-{name}"));
        let desktop =
            CreateDesktopW(&label, None, None, DESKTOP_CONTROL_FLAGS(0), access, None).unwrap();
        SetThreadDesktop(desktop).unwrap();
        let mut place = wide(&format!("{}\\translator-{name}", station()));
        let startup = STARTUPINFOW {
            cb: size_of::<STARTUPINFOW>() as u32,
            lpDesktop: PWSTR(place.as_mut_ptr()),
            ..Default::default()
        };
        let mut line = wide(command);
        let mut started = PROCESS_INFORMATION::default();
        CreateProcessW(
            None,
            Some(PWSTR(line.as_mut_ptr())),
            None,
            None,
            false,
            CREATE_UNICODE_ENVIRONMENT,
            Some(environment.as_mut_ptr().cast()),
            None,
            &startup,
            &mut started,
        )
        .unwrap();
        Hidden {
            desktop,
            _job: Job::with(started.hProcess).unwrap(),
        }
    }
}

impl Hidden {
    pub fn windows(&self) -> Vec<HWND> {
        extern "system" fn collect(window: HWND, list: LPARAM) -> BOOL {
            unsafe { &mut *(list.0 as *mut Vec<HWND>) }.push(window);
            true.into()
        }
        let mut all: Vec<HWND> = Vec::new();
        let list = LPARAM(&raw mut all as isize);
        let _ = unsafe { EnumDesktopWindows(Some(self.desktop), Some(collect), list) };
        all
    }

    pub fn window(&self, what: &str, found: impl Fn(HWND) -> bool) -> HWND {
        until(what, || self.windows().into_iter().find(|w| found(*w)))
    }
}

/// Looks things up in one window the way a screen reader does.
pub struct Reader {
    automation: IUIAutomation,
    root: IUIAutomationElement,
}

impl Reader {
    /// The first text that starts like this.
    pub fn starting(&self, start: &str) -> String {
        unsafe {
            let every = self.automation.RawViewCondition().unwrap();
            let all = self.root.FindAll(TreeScope_Subtree, &every).unwrap();
            (0..all.Length().unwrap())
                .filter_map(|i| all.GetElement(i).ok()?.CurrentName().ok())
                .map(|name| name.to_string())
                .find(|name| name.starts_with(start))
                .unwrap_or_default()
        }
    }

    pub fn new(window: HWND) -> Self {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let automation: IUIAutomation =
                CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).unwrap();
            let root = until("the window's contents", || {
                automation.ElementFromHandle(window).ok()
            });
            Self { automation, root }
        }
    }

    pub fn find(&self, property: UIA_PROPERTY_ID, value: &str) -> Option<IUIAutomationElement> {
        unsafe {
            let wanted = BSTR::from(value).into();
            let condition = self
                .automation
                .CreatePropertyCondition(property, &wanted)
                .ok()?;
            self.root.FindFirst(TreeScope_Subtree, &condition).ok()
        }
    }

    /// Everything with this name: a control, and maybe the text beside it that names it.
    pub fn named(&self, name: &str) -> Vec<IUIAutomationElement> {
        unsafe {
            let wanted = BSTR::from(name).into();
            let found = self
                .automation
                .CreatePropertyCondition(UIA_NamePropertyId, &wanted)
                .and_then(|named| self.root.FindAll(TreeScope_Subtree, &named));
            let Ok(all) = found else {
                return Vec::new();
            };
            (0..all.Length().unwrap_or(0))
                .filter_map(|i| all.GetElement(i).ok())
                .collect()
        }
    }
}

/// Types in a browser there. The keys go straight to the page, because `keys` needs the visible
/// desktop. A line break is Shift+Enter, and no text at all is the Delete key.
pub fn type_in(page: HWND, text: &str) -> bool {
    let key = |key: VIRTUAL_KEY, shift: bool, letter: Option<u16>| {
        // The page asks Windows which keys are down, and would hear about the real keyboard.
        let mut state = [0; 256];
        state[VK_SHIFT.0 as usize] = if shift { 0x80 } else { 0 };
        unsafe { SetKeyboardState(&state) }.unwrap();
        // What Windows sends for each key that `keys` presses.
        let letter = letter.map(|l| (WM_CHAR, l, 1));
        let down = Some((WM_KEYDOWN, key.0, 1));
        let up = Some((WM_KEYUP, key.0, 0xC000_0001));
        for (message, what, how) in [down, letter, up].into_iter().flatten() {
            let (what, how) = (WPARAM(what.into()), LPARAM(how));
            unsafe { SendMessageW(page, message, Some(what), Some(how)) };
        }
    };
    let (here, there) = unsafe { (GetCurrentThreadId(), GetWindowThreadProcessId(page, None)) };
    unsafe { AttachThreadInput(here, there, true) }.unwrap();
    if text.is_empty() {
        key(VK_DELETE, false, None);
    }
    for unit in text.encode_utf16() {
        if unit == u16::from(b'\n') {
            key(VK_RETURN, true, Some(b'\r'.into()));
        } else {
            key(VK_PACKET, false, Some(unit));
        }
    }
    unsafe { AttachThreadInput(here, there, false) }.unwrap();
    true
}

/// Waits until nobody has used the
/// computer for some seconds.
pub fn wait_until_idle() {
    let start = Instant::now();
    while unsafe { GetTickCount() }.wrapping_sub(last_input()) < 5000 {
        let patience = Duration::from_secs(25 * 60);
        assert!(start.elapsed() < patience, "someone is using the computer");
        std::thread::sleep(Duration::from_millis(100));
    }
}
