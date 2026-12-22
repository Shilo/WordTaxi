//! Whether Windows starts this app when the user signs in.
//!
//! Windows has the last word: the user can also turn it off in the Task Manager or the Windows
//! settings, which leave the entry there and note next to it that it is disabled.

use std::{ffi::OsString, os::windows::ffi::OsStringExt, path::Path, path::PathBuf};
use windows::{
    Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, WIN32_ERROR},
        System::Registry::{
            HKEY_CURRENT_USER, REG_SZ, REG_VALUE_TYPE, RRF_RT_REG_BINARY, RRF_RT_REG_SZ,
            RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
        },
    },
    core::{HSTRING, PCWSTR, Result, w},
};

/// What Windows starts the app with, so that it stays in the background.
pub const ARGUMENT: &str = "--startup";
/// The uninstaller deletes the entry with the app's name.
const NAME: PCWSTR = w!("WordTaxi");

pub struct Startup {
    /// The programs that start when this user signs in.
    run: HSTRING,
    /// Which of them the user has disabled elsewhere.
    approved: HSTRING,
}

impl Startup {
    /// A test with its own folder gets entries of its own too, which start nothing.
    pub fn new(own_folder: Option<&Path>) -> Self {
        let root = match own_folder.and_then(Path::file_name) {
            Some(name) => format!(r"Software\WordTaxi test {}", name.display()),
            None => r"Software\Microsoft\Windows\CurrentVersion".into(),
        };
        Self {
            run: format!(r"{root}\Run").into(),
            approved: format!(r"{root}\Explorer\StartupApproved\Run").into(),
        }
    }

    /// Whether Windows will start this very program.
    pub fn is_on(&self) -> bool {
        let same = |entry: PathBuf| {
            let here = std::env::current_exe().unwrap_or_default();
            entry.to_string_lossy().to_lowercase() == here.to_string_lossy().to_lowercase()
        };
        self.program().is_some_and(same) && !self.is_disabled()
    }

    /// Also undoes that the user has disabled it elsewhere, because now they say otherwise.
    pub fn set(&self, on: bool) -> Result<()> {
        if on {
            self.write()?;
        } else {
            delete(&self.run)?;
        }
        delete(&self.approved)
    }

    /// For a user who has turned it on: brings the entry back if an installer has removed it, or if
    /// the app has moved. One that they disabled elsewhere stays disabled.
    pub fn restore(&self) -> Result<()> {
        if self.program().is_some_and(|p| p.exists()) {
            return Ok(());
        }
        self.write()
    }

    fn write(&self) -> Result<()> {
        // Without the quotes, a space in the path would end it.
        let mut command = OsString::from("\"");
        command.push(std::env::current_exe()?);
        command.push(format!("\" {ARGUMENT}"));
        let command = HSTRING::from(command.as_os_str());
        let size = (command.len() + 1) * 2; // with the zero at the end
        unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                &self.run,
                NAME,
                REG_SZ.0,
                Some(command.as_ptr().cast()),
                size as u32,
            )
        }
        .ok()
    }

    /// The program in the entry.
    fn program(&self) -> Option<PathBuf> {
        let bytes = read(&self.run, RRF_RT_REG_SZ)?;
        let (units, _) = bytes.as_chunks();
        let units: Vec<u16> = units.iter().map(|u| u16::from_le_bytes(*u)).collect();
        let quote = u16::from(b'"');
        let inside = units
            .strip_prefix(&[quote])?
            .split(|u| *u == quote)
            .next()?;
        Some(OsString::from_wide(inside).into())
    }

    /// An odd number means disabled. Nothing there means that nobody ever changed it.
    fn is_disabled(&self) -> bool {
        let state = read(&self.approved, RRF_RT_REG_BINARY);
        state.is_some_and(|s| s.first().is_some_and(|b| b % 2 == 1))
    }
}

fn read(
    key: &HSTRING,
    kind: windows::Win32::System::Registry::REG_ROUTINE_FLAGS,
) -> Option<Vec<u8>> {
    let get = |data: Option<*mut core::ffi::c_void>, size: &mut u32| unsafe {
        let mut found = REG_VALUE_TYPE::default();
        RegGetValueW(
            HKEY_CURRENT_USER,
            key,
            NAME,
            kind,
            Some(&mut found),
            data,
            Some(size),
        )
    };
    let mut size = 0;
    if get(None, &mut size) != ERROR_SUCCESS {
        return None;
    }
    let mut bytes = vec![0; size as usize];
    let result = get(Some(bytes.as_mut_ptr().cast()), &mut size);
    bytes.truncate(size as usize);
    (result == ERROR_SUCCESS).then_some(bytes)
}

fn delete(key: &HSTRING) -> Result<()> {
    match unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key, NAME) } {
        WIN32_ERROR(0) | ERROR_FILE_NOT_FOUND => Ok(()),
        error => error.ok(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Registry::{REG_BINARY, RegDeleteTreeW};

    struct Entries(Startup, HSTRING);

    impl Entries {
        fn new(name: &str) -> Self {
            let name = format!("{name}-{}", std::process::id());
            let entries = Self(
                Startup::new(Some(Path::new(&name))),
                format!(r"Software\WordTaxi test {name}").into(),
            );
            assert!(!entries.0.is_on());
            entries
        }

        fn put(&self, key: &HSTRING, kind: REG_VALUE_TYPE, bytes: &[u8]) {
            let (data, size) = (bytes.as_ptr().cast(), bytes.len() as u32);
            unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, key, NAME, kind.0, Some(data), size) }
                .ok()
                .unwrap();
        }

        /// As the Task Manager does it, with the time after the state.
        fn approve(&self, state: u8) {
            let bytes = [state, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8];
            self.put(&self.0.approved, REG_BINARY, &bytes);
        }

        fn command(&self, text: &str) {
            let bytes: Vec<u8> = text
                .encode_utf16()
                .chain([0])
                .flat_map(u16::to_le_bytes)
                .collect();
            self.put(&self.0.run, REG_SZ, &bytes);
        }
    }

    impl Drop for Entries {
        fn drop(&mut self) {
            let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &self.1) };
        }
    }

    #[test]
    fn it_goes_on_and_off() {
        let entries = Entries::new("on-off");
        let startup = &entries.0;
        startup.set(false).unwrap(); // nothing there yet
        startup.set(true).unwrap();
        assert!(startup.is_on());
        let bytes = read(&startup.run, RRF_RT_REG_SZ).unwrap();
        let units: Vec<u16> = bytes
            .chunks(2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
            .collect();
        let here = std::env::current_exe().unwrap();
        assert_eq!(
            String::from_utf16(&units).unwrap(),
            format!("\"{}\" --startup\0", here.display())
        );
        startup.set(true).unwrap();
        assert!(startup.is_on());
        startup.set(false).unwrap();
        assert!(!startup.is_on());
        assert_eq!(startup.program(), None);
    }

    #[test]
    fn the_task_manager_can_disable_it() {
        let entries = Entries::new("disabled");
        let startup = &entries.0;
        startup.set(true).unwrap();
        for (state, on) in [(3, false), (2, true), (7, false), (6, true), (3, false)] {
            entries.approve(state);
            assert_eq!(startup.is_on(), on, "{state}");
        }
        startup.restore().unwrap();
        assert!(!startup.is_on(), "only the user turns it on again");
        startup.set(true).unwrap();
        assert!(startup.is_on());
    }

    #[test]
    fn it_comes_back_after_an_update() {
        let entries = Entries::new("restored");
        let startup = &entries.0;
        startup.restore().unwrap();
        assert!(startup.is_on(), "the installer had removed it");
        entries.command(r#""C:\gone\wordtaxi.exe" --startup"#);
        assert!(!startup.is_on());
        startup.restore().unwrap();
        assert!(startup.is_on(), "the app has moved");

        // Another copy that is still there keeps its entry.
        let other = std::env::var("ComSpec").unwrap();
        entries.command(&format!("\"{other}\" --startup"));
        startup.restore().unwrap();
        assert!(!startup.is_on());
        assert_eq!(startup.program(), Some(other.into()));

        // Disabled in the Task Manager and then removed by the installer: still disabled.
        startup.set(true).unwrap();
        entries.approve(3);
        delete(&startup.run).unwrap();
        startup.restore().unwrap();
        assert!(!startup.is_on());
    }
}
