pub mod clipboard;
pub mod desktop;
pub mod draft;
pub mod job;
pub mod keys;
pub mod languages;
pub mod lines;
pub mod message;
pub mod screen;
pub mod store;
pub mod translate;
pub mod uia;
mod window;
pub mod windows_list;

pub use window::run;

use std::{
    path::PathBuf,
    sync::{Arc, RwLock},
    time::Duration,
};
use store::{Files, Secrets, Settings};
use translate::{Failure, local::Local, signin::Servers};

/// Everything the parts share.
pub struct App {
    pub http: reqwest::Client,
    pub local: Local,
    pub servers: Servers,
    files: Files,
    settings: RwLock<Arc<Settings>>,
    secrets: RwLock<Arc<Secrets>>,
    refreshing: tokio::sync::Mutex<()>,
}

impl App {
    pub fn new(folder: PathBuf, servers: Servers) -> std::io::Result<Self> {
        let http = reqwest::Client::builder()
            .user_agent(concat!("wordtaxi/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(Duration::from_secs(8))
            // Half a minute without a single byte means it's stuck, however long the whole takes.
            .read_timeout(Duration::from_secs(30))
            .build()
            .map_err(std::io::Error::other)?;
        let files = Files::new(folder.clone());
        Ok(Self {
            http,
            servers,
            settings: RwLock::new(Arc::new(files.settings()?)),
            secrets: RwLock::new(Arc::new(files.secrets()?)),
            files,
            local: Local::new(folder.join("local")).map_err(std::io::Error::other)?,
            refreshing: tokio::sync::Mutex::new(()),
        })
    }

    pub fn settings(&self) -> Arc<Settings> {
        self.settings
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn secrets(&self) -> Arc<Secrets> {
        self.secrets
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// Saves first, so what the app uses is always what is on disk.
    pub fn update_settings(&self, change: impl FnOnce(&mut Settings)) -> Result<(), Failure> {
        let mut current = self.settings.write().unwrap_or_else(|e| e.into_inner());
        let mut new = Settings::clone(&current);
        change(&mut new);
        self.files
            .save_settings(&new)
            .map_err(|e| Failure::with("save", e))?;
        *current = Arc::new(new);
        Ok(())
    }

    pub fn update_secrets(&self, change: impl FnOnce(&mut Secrets)) -> Result<(), Failure> {
        let mut current = self.secrets.write().unwrap_or_else(|e| e.into_inner());
        let mut new = Secrets::clone(&current);
        change(&mut new);
        self.files
            .save_secrets(&new)
            .map_err(|e| Failure::with("save", e))?;
        *current = Arc::new(new);
        Ok(())
    }
}
