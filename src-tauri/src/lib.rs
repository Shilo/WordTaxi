pub mod clipboard;
pub mod desktop;
pub mod draft;
pub mod hands;
mod icon;
pub mod job;
pub mod keys;
pub mod languages;
pub mod lines;
pub mod marked;
pub mod message;
mod page;
mod place;
pub mod presses;
pub mod screen;
pub mod startup;
pub mod store;
mod taxi;
pub mod translate;
mod tray;
pub mod uia;
mod window;
pub mod windows_list;

pub use window::run;

use std::{
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard, RwLock},
    time::Duration,
};
use store::{Files, Secrets, Settings};
use translate::{Failure, local::Local, signin::Servers};

/// Everything the parts share.
pub struct App {
    pub http: reqwest::Client,
    /// Opens a new connection for each request. For when the ones in `http` may be dead.
    pub fresh: reqwest::Client,
    pub local: Local,
    pub servers: Servers,
    files: Files,
    settings: RwLock<Arc<Settings>>,
    secrets: RwLock<Arc<Secrets>>,
    refreshing: tokio::sync::Mutex<()>,
    problem: Mutex<Problem>,
}

/// Why the translator in use can't translate, as far as is known.
#[derive(Default)]
struct Problem {
    /// Goes up when the user changes the translator, its key or its model. A late answer to a
    /// request from before says nothing about what is in use now.
    round: u64,
    failure: Option<Failure>,
}

impl App {
    pub fn new(folder: PathBuf, servers: Servers) -> std::io::Result<Self> {
        let client = || {
            reqwest::Client::builder()
                .user_agent(concat!("wordtaxi/", env!("CARGO_PKG_VERSION")))
                .connect_timeout(Duration::from_secs(8))
                // Half a minute without a single byte means it's stuck, however long the whole takes.
                .read_timeout(Duration::from_secs(30))
                // A connection that died while the PC slept looks fine until something is sent.
                .http2_keep_alive_interval(Duration::from_secs(15))
                .http2_keep_alive_timeout(Duration::from_secs(3))
                .http2_keep_alive_while_idle(true)
        };
        let http = client().build().map_err(std::io::Error::other)?;
        let fresh = client().pool_max_idle_per_host(0).build();
        let fresh = fresh.map_err(std::io::Error::other)?;
        let files = Files::new(folder.clone());
        Ok(Self {
            http,
            fresh,
            servers,
            settings: RwLock::new(Arc::new(files.settings()?)),
            secrets: RwLock::new(Arc::new(files.secrets()?)),
            files,
            local: Local::new(folder.join("local")).map_err(std::io::Error::other)?,
            refreshing: tokio::sync::Mutex::new(()),
            problem: Mutex::default(),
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

    fn known_problem(&self) -> MutexGuard<'_, Problem> {
        self.problem.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn problem(&self) -> Option<Failure> {
        self.known_problem().failure.clone()
    }

    fn round(&self) -> u64 {
        self.known_problem().round
    }

    /// The user changed something about the translator, so what went wrong before may be over.
    fn next_round(&self) {
        let mut known = self.known_problem();
        known.round += 1;
        known.failure = None;
    }

    /// Whether the translator that was in use in `round` works.
    fn remember<T>(&self, round: u64, result: &Result<T, Failure>) {
        let mut known = self.known_problem();
        if known.round == round {
            match result {
                Ok(_) => known.failure = None,
                Err(f) if f.fixed_in_settings() => known.failure = Some(f.clone()),
                Err(_) => {} // it may be over by the next message
            }
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_late_answer_says_nothing_about_a_new_key() {
        let folder = std::env::temp_dir().join(format!("wordtaxi-round-{}", std::process::id()));
        let app = App::new(folder, Servers::default()).unwrap();
        let wrong_key = || Err::<(), _>(Failure::new("key"));
        let old = app.round();
        app.remember(old, &wrong_key());
        assert_eq!(app.problem().unwrap().code, "key");
        app.next_round();
        assert_eq!(app.problem(), None);
        app.remember(old, &wrong_key());
        assert_eq!(app.problem(), None);
        app.remember(app.round(), &Err::<(), _>(Failure::new("offline")));
        assert_eq!(app.problem(), None, "the connection may be back by now");
    }
}
