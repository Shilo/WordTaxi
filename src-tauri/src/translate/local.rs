//! A small translation model on this PC: Hy-MT3 1.8B (Apache-2.0), run by llama.cpp (MIT).

use super::{Failure, chat, signin::random_text};
use crate::job::Job;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    path::{Path, PathBuf},
    process::Stdio,
    sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
    time::Duration,
};
use tokio::{
    fs,
    io::AsyncWriteExt,
    process::Command,
    sync::{Mutex, Notify},
    time::timeout,
};
use windows::Win32::Foundation::HANDLE;

struct Download {
    url: &'static str,
    sha256: &'static str,
    size: u64,
}

// Fixed versions, checked after downloading, so nothing else can ever run here.
const PROGRAM: Download = Download {
    url: "https://github.com/ggml-org/llama.cpp/releases/download/b13599/llama-b13599-bin-win-cpu-x64.zip",
    sha256: "c896b0746d087fa1ba0f69546e205f07a852f8fc547cfb453a6ddb941fc928fb",
    size: 27_749_560,
};
const MODEL: Download = Download {
    url: "https://huggingface.co/tencent/Hy-MT3-1.8B-GGUF/resolve/02969629feae5b30a9c084179517a5de188f8862/Hy-MT3-1.8B-Q4_K_M.gguf",
    sha256: "bae6e591103654ff43ef0de7d1492f6e6df1f955505f6bb2cc52e86fc399a942",
    size: 1_348_432_160,
};
const NO_WINDOW: u32 = 0x0800_0000;

pub struct Local {
    folder: PathBuf,
    server: Mutex<Option<Server>>,
    /// Never through a proxy: what goes to the model stays on this PC.
    http: reqwest::Client,
    downloading: AtomicBool,
    stop: Notify,
    received: AtomicU64,
    /// Why the last download or first start failed, for a window opened since then.
    failure: std::sync::Mutex<Option<Failure>>,
}

struct Server {
    url: String,
    key: String,
    process: tokio::process::Child,
    _job: Job,
}

impl Local {
    pub fn new(folder: PathBuf) -> reqwest::Result<Self> {
        let direct = reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none());
        Ok(Self {
            folder,
            server: Mutex::new(None),
            http: direct.build()?,
            downloading: AtomicBool::new(false),
            stop: Notify::new(),
            received: AtomicU64::new(0),
            failure: Default::default(),
        })
    }

    fn model(&self) -> PathBuf {
        self.folder.join("model.gguf")
    }

    fn program(&self) -> PathBuf {
        self.folder.join("llama/llama-server.exe")
    }

    pub fn installed(&self) -> bool {
        self.model().exists() && self.program().exists()
    }

    /// Percent, while downloading.
    pub fn progress(&self) -> Option<u64> {
        let total = PROGRAM.size + MODEL.size;
        self.downloading
            .load(Relaxed)
            .then(|| (self.received.load(Relaxed) * 100 / total).min(100))
    }

    pub fn failure(&self) -> Option<Failure> {
        self.failure
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn set_failure(&self, failure: Option<Failure>) {
        *self.failure.lock().unwrap_or_else(|e| e.into_inner()) = failure;
    }

    pub fn cancel(&self) {
        self.stop.notify_waiters();
    }

    pub async fn install(&self, http: &reqwest::Client) -> Result<(), Failure> {
        if self.downloading.swap(true, Relaxed) {
            return Ok(());
        }
        self.received.store(0, Relaxed);
        let result = tokio::select! {
            result = self.fetch_all(http) => result,
            () = self.stop.notified() => Err(Failure::new("stopped")),
        };
        if result.is_err() {
            for part in ["llama.part", "model.part"] {
                let _ = fs::remove_file(self.folder.join(part)).await;
            }
        }
        self.downloading.store(false, Relaxed);
        result
    }

    async fn fetch_all(&self, http: &reqwest::Client) -> Result<(), Failure> {
        fs::create_dir_all(&self.folder).await.map_err(disk)?;
        if !self.program().exists() {
            let zip = self.folder.join("llama.zip");
            self.fetch(http, &PROGRAM, &zip).await?;
            // Unpacked beside its place and then moved, so half a program is never run.
            let new = self.folder.join("llama.new");
            let _ = fs::remove_dir_all(&new).await;
            fs::create_dir_all(&new).await.map_err(disk)?;
            let windows = std::env::var("SystemRoot").unwrap_or("C:\\Windows".into());
            let unpacked = Command::new(format!("{windows}\\System32\\tar.exe"))
                .arg("-xf")
                .arg(&zip)
                .arg("-C")
                .arg(&new)
                .creation_flags(NO_WINDOW)
                .status()
                .await
                .map_err(disk)?;
            if !unpacked.success() {
                return Err(Failure::with("disk", "The download could not be unpacked."));
            }
            let place = self.folder.join("llama");
            let _ = fs::remove_dir_all(&place).await;
            fs::rename(&new, &place).await.map_err(disk)?;
            fs::remove_file(&zip).await.map_err(disk)?;
        } else {
            self.received.fetch_add(PROGRAM.size, Relaxed);
        }
        if !self.model().exists() {
            self.fetch(http, &MODEL, &self.model()).await?;
        }
        Ok(())
    }

    async fn fetch(
        &self,
        http: &reqwest::Client,
        what: &Download,
        to: &Path,
    ) -> Result<(), Failure> {
        let part = to.with_extension("part");
        let mut response = http.get(what.url).send().await?.error_for_status()?;
        let mut file = fs::File::create(&part).await.map_err(disk)?;
        let mut hash = Sha256::new();
        while let Some(chunk) = response.chunk().await? {
            hash.update(&chunk);
            file.write_all(&chunk).await.map_err(disk)?;
            self.received.fetch_add(chunk.len() as u64, Relaxed);
        }
        file.flush().await.map_err(disk)?;
        let found: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
        if found != what.sha256 {
            return Err(Failure::with(
                "disk",
                "The download was damaged. Try again.",
            ));
        }
        drop(file);
        fs::rename(&part, to).await.map_err(disk)
    }

    /// Loads the model, which takes a few seconds, so the first translation doesn't have to wait.
    pub async fn start(&self) -> Result<(String, String), Failure> {
        let mut server = self.server.lock().await;
        if let Some(running) = server.as_mut()
            && running
                .process
                .try_wait()
                .is_ok_and(|ended| ended.is_none())
        {
            return Ok((running.url.clone(), running.key.clone()));
        }
        if !self.installed() {
            return Err(Failure::new("download"));
        }
        let mut new = Server::start(&self.program(), &self.model())?;
        new.ready(&self.http).await?;
        let address = (new.url.clone(), new.key.clone());
        *server = Some(new);
        Ok(address)
    }

    /// Frees the memory the model takes.
    pub async fn stop(&self) {
        *self.server.lock().await = None;
    }

    pub async fn translate(&self, text: &str, to: &str) -> Result<String, Failure> {
        let (url, key) = self.start().await?;
        // The model was trained on this wording. It takes no other instructions.
        let prompt = format!(
            "Translate the following casual chat message into {to}, without additional \
             explanation:\n\n{text}"
        );
        let body = json!({
            "messages": [{ "role": "user", "content": prompt }],
            "temperature": 0,
            "max_tokens": 4096,
        });
        let answer = chat::post(
            &self.http,
            &format!("{url}/v1/chat/completions"),
            &key,
            &body,
        )
        .await?;
        Ok(answer)
    }
}

impl Server {
    fn start(program: &Path, model: &Path) -> Result<Self, Failure> {
        // A free port, and a password so that no other program on this PC can use the server.
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .and_then(|l| l.local_addr())
            .map_err(disk)?
            .port();
        let key = random_text();
        // Its threads wait for each other, so with a game or a build running, one message took over 20
        // seconds. A slightly higher priority makes that 0.4, and half the processor is as fast as all.
        let threads = std::thread::available_parallelism().map_or(4, |n| (n.get() / 2).clamp(1, 8));
        let process = Command::new(program)
            .arg("-m")
            .arg(model)
            .args(["--host", "127.0.0.1", "--port", &port.to_string()])
            .args([
                "-c",
                "8192",
                "-np",
                "1",
                "--jinja",
                "--no-webui",
                "--offline",
            ])
            .args(["--prio", "1", "--threads", &threads.to_string()])
            .env("LLAMA_API_KEY", &key)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(NO_WINDOW)
            .spawn()
            .map_err(disk)?;
        let handle = process
            .raw_handle()
            .ok_or(Failure::with("disk", "The model stopped."))?;
        let job = Job::with(HANDLE(handle)).map_err(disk)?;
        Ok(Self {
            url: format!("http://127.0.0.1:{port}"),
            key,
            process,
            _job: job,
        })
    }

    async fn ready(&mut self, http: &reqwest::Client) -> Result<(), Failure> {
        let url = format!("{}/health", self.url);
        let up = async {
            loop {
                let health = http.get(&url);
                let answer = health.timeout(Duration::from_secs(5)).send().await;
                if answer.is_ok_and(|a| a.status().is_success()) {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        };
        let started = tokio::select! {
            up = timeout(Duration::from_secs(60), up) => up.is_ok(),
            _ = self.process.wait() => false, // such as when there isn't enough memory
        };
        let failure = || Failure::with("other", "The model did not start.");
        started.then_some(()).ok_or_else(failure)
    }
}

fn disk(error: impl std::fmt::Display) -> Failure {
    Failure::with("disk", error)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_model_that_ends_at_once_is_not_waited_for() {
        let windows = std::env::var("SystemRoot").unwrap();
        let program = PathBuf::from(windows).join("System32/where.exe"); // knows none of the options
        let mut server = Server::start(&program, Path::new("none")).unwrap();
        let http = reqwest::Client::new();
        let answer = timeout(Duration::from_secs(20), server.ready(&http)).await;
        assert_eq!(answer.unwrap().unwrap_err().code, "other");
    }
}
