//! Runs a program on a desktop nobody sees, so a test shows nothing and leaves the keyboard, the
//! mouse and the focus alone.

use std::time::{Duration, Instant};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM},
        System::{
            Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx},
            StationsAndDesktops::*,
            Threading::{
                CREATE_UNICODE_ENVIRONMENT, CreateProcessW, PROCESS_INFORMATION, STARTUPINFOW,
            },
        },
        UI::Accessibility::*,
    },
    core::{BOOL, BSTR, HSTRING, PWSTR},
};
use wordtaxi::job::Job;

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
        let mut place = wide(&format!("winsta0\\translator-{name}"));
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
    pub fn window(&self, what: &str, found: impl Fn(HWND) -> bool) -> HWND {
        extern "system" fn collect(window: HWND, list: LPARAM) -> BOOL {
            unsafe { &mut *(list.0 as *mut Vec<HWND>) }.push(window);
            true.into()
        }
        until(what, || {
            let mut all: Vec<HWND> = Vec::new();
            let list = LPARAM(&raw mut all as isize);
            let _ = unsafe { EnumDesktopWindows(Some(self.desktop), Some(collect), list) };
            all.into_iter().find(|w| found(*w))
        })
    }
}

/// Looks things up in one window the way a screen reader does.
pub struct Reader {
    automation: IUIAutomation,
    root: IUIAutomationElement,
}

impl Reader {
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
}
