//! A small translation model on this PC: Hy-MT3 1.8B (Apache-2.0), run by llama.cpp (MIT).

use super::{Failure, chat, signin::random_text};
use crate::job::Job;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    path::{Path, PathBuf},
    process::Stdio,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
    },
    time::Duration,
};
use tokio::{
    fs,
    io::AsyncWriteExt,
    process::Command,
    sync::{Mutex, Notify, watch},
    task::JoinSet,
    time::timeout,
};
use windows::Win32::{
    Foundation::{HANDLE, WAIT_TIMEOUT},
    System::Threading::WaitForSingleObject,
};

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
/// Long enough for a break in a chat. Loading it again takes a few seconds.
const IDLE: Duration = Duration::from_secs(10 * 60);

/// How many tokens a message, what the model is told about it and the translation can have together. The
/// model takes 64 KB of memory for each of them once it is loaded, so the room for long messages is only
/// there after one came.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Room {
    Usual = 2048,
    Large = 8192,
}

impl Room {
    /// Its bytes say more about its tokens than its letters do, because in most languages two to four
    /// of them are a token. The same text can have five times as many in another language.
    pub fn for_text(text: &str) -> Self {
        if text.len() <= 1200 {
            Self::Usual
        } else {
            Self::Large
        }
    }
}

pub struct Local {
    folder: PathBuf,
    /// Those who use it hold on to it, so it can be replaced while it still answers someone.
    server: Arc<Mutex<Option<Arc<Server>>>>,
    /// How many loads and translations are going on.
    uses: watch::Sender<usize>,
    /// How long nobody has to use the model before its memory is freed. Tests don't wait that long.
    pub idle: Duration,
    /// Never through a proxy: what goes to the model stays on this PC.
    http: reqwest::Client,
    downloading: AtomicBool,
    stop: Notify,
    received: AtomicU64,
    /// Why the last download or first start failed, for a window opened since then.
    failure: std::sync::Mutex<Option<Failure>>,
}

pub struct Server {
    pub url: String,
    key: String,
    room: Room,
    process: tokio::process::Child,
    _job: Job,
    /// Waits until nobody uses it. Dropping it ends the waiting too.
    waiting: JoinSet<()>,
}

/// Counts as a use of the model for as long as it exists, so also if a translation is given up.
struct Use<'a>(&'a watch::Sender<usize>);

impl<'a> Use<'a> {
    fn of(uses: &'a watch::Sender<usize>) -> Self {
        uses.send_modify(|n| *n += 1);
        Self(uses)
    }
}

impl Drop for Use<'_> {
    fn drop(&mut self) {
        self.0.send_modify(|n| *n -= 1);
    }
}

/// Empties `server` once there was no use for this long. A use that begins starts it all over.
async fn free_when_idle<T>(
    server: Arc<Mutex<Option<T>>>,
    mut uses: watch::Receiver<usize>,
    idle: Duration,
) {
    // These fail only when there is no `Local` anymore, and then nobody needs the model either.
    while uses.wait_for(|n| *n == 0).await.is_ok() {
        if let Ok(Ok(())) = timeout(idle, uses.changed()).await {
            continue;
        }
        let mut server = server.lock().await;
        // Every use is counted before it asks for the server, so here none can be missed.
        if !uses.has_changed().unwrap_or(false) {
            *server = None;
            return;
        }
    }
}

impl Local {
    pub fn new(folder: PathBuf) -> reqwest::Result<Self> {
        let direct = reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none());
        Ok(Self {
            folder,
            server: Default::default(),
            uses: Default::default(),
            idle: IDLE,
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

    /// Loads the model if it isn't loaded with this much room. That takes a few seconds.
    pub async fn start(&self, room: Room) -> Result<Arc<Server>, Failure> {
        let _use = Use::of(&self.uses);
        let mut server = self.server.lock().await;
        if let Some(running) = &*server
            && running.room >= room
            && running.is_running()
        {
            return Ok(running.clone());
        }
        if !self.installed() {
            return Err(Failure::new("download"));
        }
        *server = None; // first, or the memory would have to be there twice
        let mut new = Server::start(&self.program(), &self.model(), room)?;
        new.ready(&self.http).await?;
        let uses = self.uses.subscribe();
        new.waiting
            .spawn(free_when_idle(self.server.clone(), uses, self.idle));
        Ok(server.insert(Arc::new(new)).clone())
    }

    /// Frees the memory the model takes.
    pub async fn stop(&self) {
        *self.server.lock().await = None;
    }

    pub async fn translate(&self, text: &str, to: &str) -> Result<String, Failure> {
        let _use = Use::of(&self.uses); // from before it has the server until it has the answer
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
        let mut room = Room::for_text(text);
        loop {
            let server = self.start(room).await?;
            let url = format!("{}/v1/chat/completions", server.url);
            match chat::post(&self.http, &url, &server.key, &body).await {
                // It had more tokens than it looked like.
                Err(f) if room < Room::Large && f.code == "cut" => room = Room::Large,
                answer => return answer,
            }
        }
    }
}

impl Server {
    fn start(program: &Path, model: &Path, room: Room) -> Result<Self, Failure> {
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
            .args(["-c", &(room as u32).to_string(), "-np", "1"])
            .args(["--jinja", "--no-webui", "--offline"])
            // It would keep what it worked out for every message, up to 8 GB of that, in case the same
            // one comes again. And it would copy a third of the model into an order that is only faster
            // for reading a text, which is the smallest part of the work.
            .args(["--cache-ram", "0", "--no-repack", "-b", "128", "-ub", "128"])
            .args(["--prio", "1", "--threads", &threads.to_string()])
            .env("LLAMA_API_KEY", &key)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(NO_WINDOW)
            .kill_on_drop(true) // also if it can't be put in the job
            .spawn()
            .map_err(disk)?;
        let handle = process
            .raw_handle()
            .ok_or(Failure::with("disk", "The model stopped."))?;
        let job = Job::with(HANDLE(handle)).map_err(disk)?;
        Ok(Self {
            url: format!("http://127.0.0.1:{port}"),
            key,
            room,
            process,
            _job: job,
            waiting: JoinSet::new(),
        })
    }

    fn is_running(&self) -> bool {
        let runs = |p| unsafe { WaitForSingleObject(HANDLE(p), 0) } == WAIT_TIMEOUT;
        self.process.raw_handle().is_some_and(runs)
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
    use tokio::time::sleep;

    const MINUTE: Duration = Duration::from_secs(60);

    type Model = Arc<Mutex<Option<()>>>;

    /// Something in the place of the model, just loaded. The clock of these tests jumps ahead.
    fn loaded() -> (watch::Sender<usize>, Model) {
        let (uses, model) = (watch::Sender::new(0), Arc::new(Mutex::new(Some(()))));
        tokio::spawn(free_when_idle(model.clone(), uses.subscribe(), IDLE));
        (uses, model)
    }

    async fn is_loaded_after(minutes: u32, model: &Model) -> bool {
        sleep(MINUTE * minutes).await;
        model.lock().await.is_some()
    }

    #[tokio::test(start_paused = true)]
    async fn the_model_goes_after_ten_minutes_without_a_use() {
        let (_uses, model) = loaded();
        assert!(is_loaded_after(9, &model).await);
        assert!(!is_loaded_after(2, &model).await);
    }

    #[tokio::test(start_paused = true)]
    async fn it_stays_while_in_use_and_then_the_time_starts_again() {
        let (uses, model) = loaded();
        assert!(is_loaded_after(9, &model).await);
        let (one, two) = (Use::of(&uses), Use::of(&uses));
        assert!(is_loaded_after(30, &model).await);
        drop(one);
        assert!(is_loaded_after(30, &model).await, "the other one goes on");
        drop(two);
        assert!(is_loaded_after(9, &model).await);
        drop(Use::of(&uses));
        assert!(is_loaded_after(9, &model).await);
        assert!(!is_loaded_after(2, &model).await);
    }

    #[tokio::test(start_paused = true)]
    async fn a_translation_that_is_given_up_no_longer_counts() {
        let (uses, model) = loaded();
        let stuck = async {
            let _use = Use::of(&uses);
            std::future::pending::<()>().await
        };
        assert!(timeout(MINUTE, stuck).await.is_err());
        assert!(is_loaded_after(9, &model).await);
        assert!(!is_loaded_after(2, &model).await);
    }

    #[tokio::test(start_paused = true)]
    async fn a_use_in_the_last_moment_keeps_it() {
        let (uses, model) = loaded();
        let starting = model.lock().await;
        sleep(MINUTE * 11).await; // the time is up, but it has to wait for the one who is starting
        drop(Use::of(&uses));
        drop(starting);
        assert!(is_loaded_after(9, &model).await);
        assert!(!is_loaded_after(2, &model).await);
    }

    #[test]
    fn only_long_messages_get_much_room() {
        for (text, letters, room) in [
            ("a", 1000, Room::Usual),
            ("a", 3000, Room::Large),
            ("今", 300, Room::Usual),
            ("今", 1000, Room::Large),
        ] {
            assert_eq!(
                Room::for_text(&text.repeat(letters)),
                room,
                "{letters} {text}"
            );
        }
        assert!(Room::Large > Room::Usual);
    }

    #[tokio::test]
    async fn a_model_that_ends_at_once_is_not_waited_for() {
        let windows = std::env::var("SystemRoot").unwrap();
        let program = PathBuf::from(windows).join("System32/where.exe"); // knows none of the options
        let mut server = Server::start(&program, Path::new("none"), Room::Usual).unwrap();
        let http = reqwest::Client::new();
        let answer = timeout(Duration::from_secs(20), server.ready(&http)).await;
        assert_eq!(answer.unwrap().unwrap_err().code, "other");
    }
}
