//! Whether Windows starts this app when the user signs in.
//!
//! Windows has the last word: the user can also turn it off in the Task Manager or the Windows
//! settings, which leave the entry there and note next to it that it is disabled.

use std::{ffi::OsString, fs, os::windows::ffi::OsStringExt, path::Path, path::PathBuf, time};
use windows::{
    Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, ERROR_FILENAME_EXCED_RANGE, WIN32_ERROR},
        System::Registry::{
            HKEY_CURRENT_USER, REG_ROUTINE_FLAGS, REG_SZ, REG_VALUE_TYPE, RRF_RT_REG_BINARY,
            RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
        },
    },
    core::{HSTRING, PCWSTR, Result, w},
};

/// What Windows starts the app with, so that it stays in the background.
pub const ARGUMENT: &str = "--startup";
/// The uninstaller deletes the entry with the app's name.
const NAME: PCWSTR = w!("WordTaxi");
/// Windows ignores entries with more letters.
const LONGEST: usize = 260;

/// When this program was built, which tells one installed version from another.
pub fn build() -> u64 {
    let changed = std::env::current_exe().and_then(|exe| fs::metadata(exe)?.modified());
    let since = changed.map(|t| t.duration_since(time::UNIX_EPOCH).unwrap_or_default());
    since.unwrap_or_default().as_secs()
}

pub struct Startup {
    /// The programs that start when this user signs in.
    run: HSTRING,
    /// Which of them the user has disabled elsewhere.
    approved: HSTRING,
}

impl Startup {
    /// A test with its own folder gets entries of its own too, which start nothing.
    pub fn new(own_folder: Option<&Path>) -> Self {
        let root = match own_folder {
            Some(folder) => {
                let name = folder.file_name().unwrap_or_default();
                format!(r"Software\WordTaxi test {}", name.display())
            }
            None => r"Software\Microsoft\Windows\CurrentVersion".into(),
        };
        Self {
            run: format!(r"{root}\Run").into(),
            approved: format!(r"{root}\Explorer\StartupApproved\Run").into(),
        }
    }

    /// Whether Windows will start this very program.
    pub fn is_on(&self) -> bool {
        // The same file can be written in more than one way.
        let file = |path: PathBuf| fs::canonicalize(path).ok();
        let here = std::env::current_exe().ok().and_then(file);
        let program = self.command().ok().flatten().and_then(|c| program(&c));
        here.is_some()
            && program.and_then(file) == here
            && self.is_disabled().is_ok_and(|disabled| !disabled)
    }

    /// If this fails, it is as off or on as it was.
    pub fn set(&self, on: bool) -> Result<()> {
        if on {
            let disabled = self.is_disabled()?;
            self.write()?;
            // The user has disabled it elsewhere, and now they say otherwise.
            if disabled {
                delete(&self.approved)?;
            }
        } else {
            delete(&self.run)?;
            let _ = delete(&self.approved); // means nothing without the entry
        }
        Ok(())
    }

    /// For a user who has turned it on: brings the entry back if the installer of this version has
    /// removed it, or if the app has moved. If the user has removed or disabled it elsewhere, it
    /// stays like that. Says whether they still want it.
    pub fn restore(&self, new_version: bool) -> Result<bool> {
        let lost = match self.command()? {
            None if new_version => true,
            None => return Ok(false),
            // An entry that the app didn't write like this is the user's own.
            Some(command) => match program(&command) {
                Some(program) => !program.try_exists()?,
                None => false,
            },
        };
        if lost {
            self.write()?;
        }
        Ok(true)
    }

    fn write(&self) -> Result<()> {
        // Without the quotes, a space in the path would end it.
        let mut command = OsString::from("\"");
        command.push(std::env::current_exe()?);
        command.push(format!("\" {ARGUMENT}"));
        let command = HSTRING::from(command.as_os_str());
        if command.len() > LONGEST {
            return Err(ERROR_FILENAME_EXCED_RANGE.into());
        }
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

    /// What Windows runs.
    fn command(&self) -> Result<Option<Vec<u16>>> {
        let bytes = read(&self.run, RRF_RT_REG_SZ)?;
        let units = |b: Vec<u8>| {
            b.as_chunks()
                .0
                .iter()
                .map(|u| u16::from_le_bytes(*u))
                .collect()
        };
        Ok(bytes.map(units))
    }

    /// An odd number means disabled. Nothing there means that nobody ever changed it.
    fn is_disabled(&self) -> Result<bool> {
        let state = read(&self.approved, RRF_RT_REG_BINARY)?;
        Ok(state.is_some_and(|s| s.first().is_some_and(|b| b % 2 == 1)))
    }
}

/// The program in a command that the app wrote.
fn program(command: &[u16]) -> Option<PathBuf> {
    let quote = u16::from(b'"');
    let inside = command
        .strip_prefix(&[quote])?
        .split(|u| *u == quote)
        .next()?;
    Some(OsString::from_wide(inside).into())
}

/// Nothing if there is no such value. Not being allowed to read it is an error.
fn read(key: &HSTRING, kind: REG_ROUTINE_FLAGS) -> Result<Option<Vec<u8>>> {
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
    match get(None, &mut size) {
        ERROR_FILE_NOT_FOUND => return Ok(None),
        result => result.ok()?,
    }
    let mut bytes = vec![0; size as usize];
    get(Some(bytes.as_mut_ptr().cast()), &mut size).ok()?;
    bytes.truncate(size as usize);
    Ok(Some(bytes))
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
        let command = startup.command().unwrap().unwrap();
        let here = std::env::current_exe().unwrap();
        assert_eq!(
            String::from_utf16(&command).unwrap(),
            format!("\"{}\" --startup\0", here.display())
        );
        startup.set(true).unwrap();
        assert!(startup.is_on());
        startup.set(false).unwrap();
        assert!(!startup.is_on());
        assert_eq!(startup.command().unwrap(), None);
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
        for new_version in [false, true] {
            assert!(startup.restore(new_version).unwrap());
            assert!(!startup.is_on(), "only the user turns it on again");
        }
        startup.set(true).unwrap();
        assert!(startup.is_on());

        // While it is enabled, there is nothing to change there that could go wrong.
        entries.approve(2);
        startup.set(true).unwrap();
        assert!(
            read(&startup.approved, RRF_RT_REG_BINARY)
                .unwrap()
                .is_some()
        );
    }

    #[test]
    fn it_comes_back_after_an_update() {
        let entries = Entries::new("restored");
        let startup = &entries.0;
        assert!(!startup.restore(false).unwrap());
        assert!(
            !startup.is_on(),
            "the user has removed it, not an installer"
        );
        assert!(startup.restore(true).unwrap());
        assert!(startup.is_on(), "the installer had removed it");
        entries.command(r#""C:\gone\wordtaxi.exe" --startup"#);
        assert!(!startup.is_on());
        assert!(startup.restore(false).unwrap());
        assert!(startup.is_on(), "the app has moved");

        // Another copy that is still there keeps its entry, and so does what the user wrote.
        let other = std::env::var("ComSpec").unwrap();
        for command in [format!("\"{other}\" --startup"), other] {
            entries.command(&command);
            let before = startup.command().unwrap();
            assert!(startup.restore(true).unwrap());
            assert!(!startup.is_on());
            assert_eq!(startup.command().unwrap(), before);
        }

        // One that can't be read says nothing about what the user wants.
        entries.put(&startup.run, REG_BINARY, &[1, 2, 3]);
        for new_version in [false, true] {
            startup.restore(new_version).unwrap_err();
            startup.command().unwrap_err();
        }

        // Disabled in the Task Manager and then removed by the installer: still disabled.
        startup.set(true).unwrap();
        entries.approve(3);
        delete(&startup.run).unwrap();
        assert!(startup.restore(true).unwrap());
        assert!(!startup.is_on());
    }

    #[test]
    fn another_spelling_is_the_same_program() {
        let entries = Entries::new("spelling");
        let here = std::env::current_exe().unwrap().display().to_string();
        for path in [
            here.to_uppercase(),
            here.replace('\\', "/"),
            format!(r"\\?\{here}"),
        ] {
            entries.command(&format!("\"{path}\" --startup"));
            assert!(entries.0.is_on(), "{path}");
        }
    }

    #[test]
    fn a_test_never_gets_the_real_entries() {
        for folder in ["C:\\", "", ".."] {
            let startup = Startup::new(Some(Path::new(folder)));
            assert!(startup.run.to_string().contains("WordTaxi test"));
        }
    }
}
