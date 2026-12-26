//! The two files the app keeps: settings, and keys and sign-ins encrypted for this Windows user.

use crate::{
    languages::{self, LANGUAGES},
    presses::{Gesture, Way},
    translate::{Engine, signin::Account},
    windows_list::is_discord,
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs,
    io::{Error, ErrorKind, Result},
    path::{Path, PathBuf},
};
use windows::{
    Win32::{
        Foundation::{HLOCAL, LocalFree},
        Security::Cryptography::{
            CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
        },
    },
    core::PCWSTR,
};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    /// None is the language of Windows, see `language`.
    pub my_language: Option<String>,
    /// How to ask for a translation of a message, and of what you typed.
    pub read: Gesture,
    pub write: Gesture,
    /// Show the taxi beside what the shortcut would translate.
    pub taxi: bool,
    /// Send my text and the translation under it, instead of only the translation.
    pub keep_both: bool,
    /// They want Windows to start the app. Whether it does is up to Windows, see `startup`. This is
    /// the build that last saw to it, because the installer of another one may have undone it.
    pub startup_build: Option<u64>,
    pub engine: Option<Engine>,
    pub models: HashMap<Engine, String>,
    /// Programs where the shortcuts work, by file name. "discord" also covers its test versions.
    pub apps: Vec<String>,
    /// The shortcuts work in all others too. Only what is safe in any program does there.
    pub everywhere: bool,
    /// The language of each chat. Chat names are hashed, so this file doesn't list who you talk to.
    pub chats: HashMap<String, String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            my_language: None,
            read: Gesture::default(),
            write: Gesture::default(),
            taxi: true,
            keep_both: false,
            startup_build: None,
            engine: None,
            models: HashMap::new(),
            apps: vec!["discord".into()],
            everywhere: false,
            chats: HashMap::new(),
        }
    }
}

impl Settings {
    /// Whether the user can ask with keys at all. If not, only the taxi is left.
    pub fn has_shortcut(&self) -> bool {
        self.read.way != Way::Off || self.write.way != Way::Off
    }

    /// Whether they can ask for anything in the apps on their list.
    pub fn can_ask(&self) -> bool {
        self.taxi || self.has_shortcut()
    }

    /// Whether there is any app where they can. If not, it only waits for the settings to change.
    pub fn is_in_use(&self) -> bool {
        self.everywhere && self.has_shortcut() || !self.apps.is_empty() && self.can_ask()
    }

    /// What messages are translated into, and what the windows are in.
    pub fn language(&self) -> &str {
        let picked = self.my_language.as_deref();
        picked.unwrap_or_else(|| languages::of_windows())
    }

    /// The same with these changed. They have the names that they have in the file.
    pub fn with(&self, changes: Map<String, Value>) -> Result<Self> {
        let mut all = serde_json::to_value(self)?;
        if let Value::Object(all) = &mut all {
            all.extend(changes);
        }
        Ok(serde_json::from_value(all)?)
    }

    pub fn covers(&self, exe: &str) -> bool {
        self.apps
            .iter()
            .any(|a| a == exe || (a == "discord" && is_discord(exe)))
    }

    pub fn model(&self, engine: Engine) -> &str {
        self.models
            .get(&engine)
            .map_or(engine.default_model(), String::as_str)
    }
}

pub fn chat_key(exe: &str, chat: &str) -> String {
    let hash = Sha256::digest(format!("{exe}\n{chat}"));
    hash[..12].iter().map(|b| format!("{b:02x}")).collect()
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Secrets {
    pub keys: HashMap<Engine, String>,
    pub chatgpt: Option<Account>,
    /// Other ChatGPT accounts that signed in here before.
    pub others: Vec<Account>,
    /// Identifies this installation to OpenAI, as its sign-in requires.
    pub host_id: Option<String>,
}

impl Secrets {
    /// Every ChatGPT account that has signed in here, the last one used first.
    pub fn accounts(&self) -> impl Iterator<Item = &Account> {
        self.chatgpt.iter().chain(&self.others)
    }

    /// Makes this the account in use, and keeps the ones of other people.
    pub fn switch_to(&mut self, account: Account) {
        let last = self.chatgpt.replace(account.clone());
        self.others.splice(..0, last);
        self.others.retain(|a| a.subject != account.subject);
    }
}

pub struct Files {
    folder: PathBuf,
}

impl Files {
    pub fn new(folder: PathBuf) -> Self {
        Self { folder }
    }

    pub fn settings(&self) -> Result<Settings> {
        let mut settings: Settings = read(&self.folder.join("settings.json"), Ok)?;
        // One that isn't on the list has no texts for the windows, and nobody could see it's set.
        settings
            .my_language
            .take_if(|l| !LANGUAGES.contains(&l.as_str()));
        Ok(settings)
    }

    pub fn save_settings(&self, settings: &Settings) -> Result<()> {
        write(
            &self.folder.join("settings.json"),
            &serde_json::to_vec_pretty(settings)?,
        )
    }

    pub fn secrets(&self) -> Result<Secrets> {
        read(&self.folder.join("secrets.bin"), |bytes| {
            protect(&bytes, false)
        })
    }

    pub fn save_secrets(&self, secrets: &Secrets) -> Result<()> {
        let bytes = protect(&serde_json::to_vec(secrets)?, true)?;
        write(&self.folder.join("secrets.bin"), &bytes)
    }
}

/// Brings the folder of an earlier app ID along. Never replaces what the new ID already has.
pub fn adopt(old: &Path, new: &Path) -> Result<()> {
    if !old.exists() {
        return Ok(());
    }
    // Only goes if it is empty. Tauri makes an empty one even when a test uses its own folder.
    let _ = fs::remove_dir(new);
    if new.exists() {
        return Ok(());
    }
    fs::rename(old, new).map_err(|e| {
        let what =
            "Your settings could not be moved. Quit any other WordTaxi, then start it again.";
        Error::new(e.kind(), format!("{what}\n\n{}: {e}", old.display()))
    })
}

/// Missing files give the defaults. Damaged ones are an error, never silently replaced.
fn read<T: DeserializeOwned + Default>(
    path: &Path,
    decode: impl FnOnce(Vec<u8>) -> Result<Vec<u8>>,
) -> Result<T> {
    let bytes = match fs::read(path) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(T::default()),
        other => other?,
    };
    decode(bytes)
        .and_then(|b| Ok(serde_json::from_slice(&b)?))
        .map_err(|e| Error::new(e.kind(), format!("{} can't be read: {e}", path.display())))
}

/// Writes beside the file and swaps, so a crash never leaves half a file.
fn write(path: &Path, bytes: &[u8]) -> Result<()> {
    fs::create_dir_all(path.parent().expect("file in a folder"))?;
    let new = path.with_extension("new");
    fs::write(&new, bytes)?;
    fs::rename(&new, path)
}

/// Windows encrypts with a key tied to the signed-in user, so a copied file is useless elsewhere.
fn protect(bytes: &[u8], encrypt: bool) -> Result<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB {
        cbData: bytes.len() as u32,
        pbData: bytes.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    unsafe {
        if encrypt {
            CryptProtectData(
                &input,
                PCWSTR::null(),
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )?;
        } else {
            CryptUnprotectData(
                &input,
                None,
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )?;
        }
        let result = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(output.pbData.cast())));
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(name: &str) -> Files {
        let folder = std::env::temp_dir().join(format!("wordtaxi-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        Files::new(folder)
    }

    #[test]
    fn settings_come_back_as_saved() {
        let files = files("settings");
        assert_eq!(files.settings().unwrap(), Settings::default());
        let mut settings = Settings {
            engine: Some(Engine::Claude),
            ..Settings::default()
        };
        settings
            .chats
            .insert(chat_key("discord", "@Mateo"), "Spanish".into());
        files.save_settings(&settings).unwrap();
        assert_eq!(files.settings().unwrap(), settings);
        let raw = fs::read_to_string(files.folder.join("settings.json")).unwrap();
        assert!(!raw.contains("Mateo"));
        fs::remove_dir_all(&files.folder).unwrap();
    }

    #[test]
    fn a_language_that_is_not_on_the_list_is_automatic() {
        let files = files("language");
        for (saved, language) in [
            (Some("Spanish"), Some("Spanish")),
            (Some("Klingon"), None),
            (None, None),
        ] {
            let settings = Settings {
                my_language: saved.map(Into::into),
                ..Settings::default()
            };
            files.save_settings(&settings).unwrap();
            assert_eq!(files.settings().unwrap().my_language.as_deref(), language);
        }
        fs::remove_dir_all(&files.folder).unwrap();
    }

    #[test]
    fn a_change_leaves_the_rest_as_it_is() {
        let settings = Settings {
            my_language: Some("Spanish".into()),
            engine: Some(Engine::Claude),
            chats: HashMap::from([("a chat".into(), "French".into())]),
            ..Settings::default()
        };
        let change = |json| settings.with(serde_json::from_str(json).unwrap());
        let new = change(r#"{ "taxi": false }"#).unwrap();
        assert_eq!(
            new,
            Settings {
                taxi: false,
                ..settings.clone()
            }
        );
        let new = change(r#"{ "myLanguage": null }"#).unwrap();
        assert_eq!(
            new,
            Settings {
                my_language: None,
                ..settings.clone()
            }
        );
        assert!(change(r#"{ "taxi": "maybe" }"#).is_err());
        let new = change(r#"{ "read": { "way": "off", "keys": "Ctrl" } }"#).unwrap();
        assert!(new.has_shortcut(), "the other one is still there");
        let off = new.read.clone();
        assert!(!Settings { write: off, ..new }.has_shortcut());
    }

    #[test]
    fn it_is_in_use_only_where_they_can_ask() {
        let with = |apps: &[&str], everywhere, shortcut, taxi| {
            let way = if shortcut { Way::Twice } else { Way::Off };
            let keys = Gesture {
                way,
                ..Gesture::default()
            };
            Settings {
                read: keys.clone(),
                write: keys,
                taxi,
                apps: apps.iter().map(|a| a.to_string()).collect(),
                everywhere,
                ..Settings::default()
            }
            .is_in_use()
        };
        assert!(with(&["discord"], false, true, false));
        assert!(with(&["discord"], false, false, true), "the taxi is enough");
        assert!(!with(&["discord"], true, false, false), "everything is off");
        assert!(!with(&[], false, true, true), "no app");
        assert!(with(&[], true, true, false));
        assert!(!with(&[], true, false, true), "no taxi in other apps");
    }

    #[test]
    fn keys_are_encrypted_on_disk() {
        let files = files("secrets");
        let mut secrets = Secrets::default();
        secrets
            .keys
            .insert(Engine::Deepseek, "sk-very-secret".into());
        files.save_secrets(&secrets).unwrap();
        let raw = fs::read(files.folder.join("secrets.bin")).unwrap();
        assert!(!raw.windows(6).any(|w| w == b"secret"));
        assert_eq!(files.secrets().unwrap().keys, secrets.keys);
        fs::remove_dir_all(&files.folder).unwrap();
    }

    #[test]
    fn the_folder_of_the_old_id_moves_once() {
        let (old, new) = (files("old-id"), files("new-id"));
        adopt(&old.folder, &new.folder).unwrap();
        assert!(!new.folder.exists(), "a first start has nothing to move");

        let mine = Settings {
            my_language: Some("Spanish".into()),
            ..Settings::default()
        };
        old.save_settings(&mine).unwrap();
        fs::create_dir(&new.folder).unwrap();
        adopt(&old.folder, &new.folder).unwrap();
        assert_eq!(new.settings().unwrap(), mine);
        assert!(!old.folder.exists());

        old.save_settings(&Settings::default()).unwrap();
        adopt(&old.folder, &new.folder).unwrap();
        assert_eq!(new.settings().unwrap(), mine, "newer settings stay");
        fs::remove_dir_all(&old.folder).unwrap();
        fs::remove_dir_all(&new.folder).unwrap();
    }

    #[test]
    fn a_damaged_file_is_an_error() {
        let files = files("damaged");
        fs::create_dir_all(&files.folder).unwrap();
        fs::write(files.folder.join("settings.json"), "{").unwrap();
        fs::write(files.folder.join("secrets.bin"), "x").unwrap();
        assert!(files.settings().is_err());
        assert!(files.secrets().is_err());
        fs::remove_dir_all(&files.folder).unwrap();
    }

    #[test]
    fn discord_covers_its_test_versions() {
        let settings = Settings {
            apps: vec!["discord".into(), "slack".into()],
            ..Settings::default()
        };
        assert!(settings.covers("discordptb") && settings.covers("slack"));
        assert!(!settings.covers("slackish") && !settings.covers("excel") && !settings.covers(""));
    }
}
