//! The whole ChatGPT sign-in and a translation, against a stand-in for OpenAI's servers.

use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering::SeqCst},
    },
    time::{Instant, SystemTime, UNIX_EPOCH},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};
use url::Url;
use wordtaxi::{
    App,
    translate::{
        self, Direction, Engine, Failure, chatgpt,
        signin::{self, Servers},
    },
};

type Requests = Arc<Mutex<Vec<(String, String)>>>;
type Answer = Arc<dyn Fn(&str, &str) -> (u16, String) + Send + Sync>;

/// Instead of a status: the request is left hanging.
const NEVER: u16 = 0;

/// Answers every request with what `answer` makes of its path and body.
async fn serve(answer: Answer) -> (String, Requests) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let seen = Requests::default();
    let log = seen.clone();
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let (answer, log) = (answer.clone(), log.clone());
            tokio::spawn(async move {
                let mut data = Vec::new();
                let mut buffer = [0; 4096];
                let (head, body) = loop {
                    let read = stream.read(&mut buffer).await.unwrap();
                    if read == 0 {
                        return;
                    }
                    data.extend_from_slice(&buffer[..read]);
                    let text = String::from_utf8_lossy(&data).to_string();
                    let Some((head, body)) = text.split_once("\r\n\r\n") else {
                        continue;
                    };
                    let length = head
                        .lines()
                        .find_map(|l| {
                            l.to_lowercase()
                                .strip_prefix("content-length: ")?
                                .parse()
                                .ok()
                        })
                        .unwrap_or(0);
                    if body.len() >= length {
                        break (head.to_string(), body.to_string());
                    }
                };
                let path = head.split_whitespace().nth(1).unwrap().to_string();
                let (status, reply) = answer(&path, &body);
                log.lock().unwrap().push((path, body));
                if status == NEVER {
                    return std::future::pending().await;
                }
                let reply = format!(
                    "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",
                    reply.len()
                );
                stream.write_all(reply.as_bytes()).await.unwrap();
            });
        }
    });
    (address, seen)
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

fn id_token(nonce: &str, audience: &str, issuer: &str) -> String {
    id_token_of("person-1", nonce, audience, issuer)
}

fn id_token_of(person: &str, nonce: &str, audience: &str, issuer: &str) -> String {
    let mut header = Header::new(Algorithm::RS256);
    header.kid = Some("test".into());
    let key = EncodingKey::from_rsa_pem(include_bytes!("test-only-key.pem")).unwrap();
    let claims = json!({
        "iss": issuer, "aud": audience, "sub": person, "email": format!("{person}@example.com"),
        "nonce": nonce, "iat": now(), "exp": now() + 600,
    });
    encode(&header, &claims, &key).unwrap()
}

struct Stand {
    app: Arc<App>,
    seen: Requests,
    folder: PathBuf,
    nonce: Arc<Mutex<String>>,
}

/// `change` may replace the token answer or any other one.
async fn stand(name: &str, change: fn(&str, &str) -> Option<(u16, Value)>) -> Stand {
    let nonce = Arc::new(Mutex::new(String::new()));
    let sent = nonce.clone();
    let (address, seen) = serve(Arc::new(move |path, body| {
        if let Some((status, answer)) = change(path, body) {
            let words = answer.as_str().map(String::from);
            return (status, words.unwrap_or_else(|| answer.to_string()));
        }
        let form: HashMap<_, _> = url::form_urlencoded::parse(body.as_bytes()).into_owned().collect();
        match path {
            "/.well-known/jwks.json" => (200, include_str!("test-only-jwks.json").into()),
            "/api/accounts/oauth/token" => {
                let first = form["grant_type"] == "authorization_code";
                let number = if first { 1 } else { 2 };
                let second = form.get("code").is_some_and(|c| c == "code-2");
                let (person, client) = if second { ("person-2", "oaiapp_2") } else { ("person-1", "oaiapp_1") };
                (200, json!({
                    "access_token": format!("access-{number}"),
                    "refresh_token": format!("refresh-{number}"),
                    "id_token": id_token_of(person, &sent.lock().unwrap(), client, "https://auth.openai.com"),
                    "expires_in": if first { 0 } else { 3600 },
                    "scope": "openid email chatgpt.tokens.use.direct",
                }).to_string())
            }
            "/v1/models" => (200, json!({ "models": [
                { "slug": "gpt-6.2-sol", "display_name": "GPT-6.2 Sol", "visibility": "list" },
                { "slug": "gpt-secret", "display_name": "No", "visibility": "hide" },
                { "slug": "gpt-6-luna", "display_name": "GPT-6 Luna", "visibility": "list" },
            ]}).to_string()),
            "/v1/responses" => (200, "data: {\"type\":\"response.output_text.delta\",\"delta\":\"Spanish\\nlol no way\"}\n\n\
                 data: {\"type\":\"response.completed\"}\n\n".into()),
            _ => (200, String::new()),
        }
    }))
    .await;
    let folder = std::env::temp_dir().join(format!("wordtaxi-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let servers = Servers {
        auth: address.clone(),
        api: format!("{address}/v1"),
    };
    Stand {
        app: Arc::new(App::new(folder.clone(), servers).unwrap()),
        seen,
        folder,
        nonce,
    }
}

impl Stand {
    /// Signs in with the account used last, as the settings window does unless told otherwise.
    async fn sign_in(
        &self,
        edit: fn(&mut HashMap<String, String>),
    ) -> (Result<(), Failure>, HashMap<String, String>) {
        let last = self.app.secrets().chatgpt.clone();
        self.sign_in_as(last.as_ref().map(|a| a.client_id.as_str()), edit)
            .await
    }

    /// Signs in with a browser that comes back at once. `edit` changes what it brings.
    async fn sign_in_as(
        &self,
        saved: Option<&str>,
        edit: fn(&mut HashMap<String, String>),
    ) -> (Result<(), Failure>, HashMap<String, String>) {
        let asked = Arc::new(Mutex::new(HashMap::new()));
        let result = signin::sign_in(&self.app, saved, |url| {
            let url = Url::parse(url).unwrap();
            assert_eq!(url.path(), "/api/accounts/authorize");
            let query: HashMap<String, String> = url.query_pairs().into_owned().collect();
            *self.nonce.lock().unwrap() = query["nonce"].clone();
            let mut back = HashMap::from([
                ("code".to_string(), "code-1".to_string()),
                ("state".to_string(), query["state"].clone()),
                ("client_id".to_string(), "oaiapp_1".to_string()),
            ]);
            edit(&mut back);
            let mut address = Url::parse(&query["redirect_uri"]).unwrap();
            address.query_pairs_mut().extend_pairs(back);
            *asked.lock().unwrap() = query;
            tokio::spawn(reqwest::get(address));
            Ok(())
        })
        .await;
        let asked = asked.lock().unwrap().clone();
        (result, asked)
    }

    fn bodies(&self, path: &str) -> Vec<String> {
        let seen = self.seen.lock().unwrap();
        seen.iter()
            .filter(|(p, _)| p == path)
            .map(|(_, b)| b.clone())
            .collect()
    }
}

impl Drop for Stand {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

#[tokio::test]
async fn signs_in_refreshes_and_translates() {
    let s = stand("signin", |_, _| None).await;
    let (result, asked) = s.sign_in(|_| {}).await;
    assert_eq!(result, Ok(()));
    assert_eq!(asked["client_id"], "dynamic_agent_client");
    assert!(asked["redirect_uri"].starts_with("http://127.0.0.1:"));
    assert!(asked["ext_agent_host_id"].starts_with("urn:uuid:"));

    // No model was saved, as when the sign-in is cancelled while the list loads. One gets picked.
    // The first token was already old, so this also refreshes it.
    s.app
        .update_settings(|x| x.engine = Some(Engine::Chatgpt))
        .unwrap();
    let found = translate::translate(
        &s.app,
        &"jajaja no mames".into(),
        "English",
        Direction::Theirs,
    )
    .await
    .unwrap();
    assert_eq!(
        (found.from, found.text.plain().as_str()),
        (Some("Spanish"), "lol no way")
    );

    let tokens = s.bodies("/api/accounts/oauth/token");
    assert_eq!(tokens.len(), 2);
    assert!(
        tokens[0].contains("client_id=oaiapp_1") && tokens[1].contains("refresh_token=refresh-1")
    );
    let request: Value = serde_json::from_str(&s.bodies("/v1/responses")[0]).unwrap();
    assert_eq!(request["model"], "gpt-6-luna");
    assert_eq!(
        (&request["store"], &request["stream"]),
        (&json!(false), &json!(true))
    );
    assert_eq!(request["input"][0]["content"], "jajaja no mames");
    assert_eq!(chatgpt::models(&s.app).await.unwrap().len(), 2);

    // Signing out forgets the tokens, and signing in again reuses the registration.
    assert_eq!(signin::sign_out(&s.app).await, Ok(()));
    assert_eq!(chatgpt::models(&s.app).await.unwrap_err().code, "signin");
    let (result, asked) = s.sign_in(|_| {}).await;
    assert_eq!(result, Ok(()));
    assert_eq!(asked["client_id"], "oaiapp_1");
    assert!(!asked.contains_key("agent_name_hint"));

    // After a "no" in the browser, OpenAI has to be told to ask again.
    let deny = |b: &mut HashMap<_, _>| drop(b.insert("error".into(), "access_denied".into()));
    assert_eq!(s.sign_in(deny).await.0.unwrap_err().code, "declined");
    assert!(
        chatgpt::models(&s.app).await.is_ok(),
        "the earlier sign-in still works"
    );
    assert_eq!(s.sign_in(|_| {}).await.1["prompt"], "consent");
}

#[tokio::test]
async fn refuses_answers_that_are_not_for_this_sign_in() {
    let s = stand("forged", |_, _| None).await;
    let wrong_state = |b: &mut HashMap<_, _>| drop(b.insert("state".into(), "other".into()));
    assert_eq!(s.sign_in(wrong_state).await.0.unwrap_err().code, "other");
    let declined = |b: &mut HashMap<_, _>| drop(b.insert("error".into(), "access_denied".into()));
    assert_eq!(s.sign_in(declined).await.0.unwrap_err().code, "declined");
    let unregistered = |b: &mut HashMap<_, _>| drop(b.remove("client_id"));
    assert_eq!(s.sign_in(unregistered).await.0.unwrap_err().code, "other");
    let other_app = |b: &mut HashMap<_, _>| drop(b.insert("client_id".into(), "oaiapp_2".into()));
    let failure = s.sign_in(other_app).await.0.unwrap_err();
    assert!(failure.detail.contains("InvalidAudience"), "{failure:?}");
    assert!(s.app.secrets().chatgpt.is_none());
}

#[tokio::test]
async fn refuses_a_forged_or_replayed_identity() {
    fn answer(token: String) -> Option<(u16, Value)> {
        Some((
            200,
            json!({ "access_token": "a", "refresh_token": "r", "id_token": token,
                           "scope": "chatgpt.tokens.use.direct" }),
        ))
    }
    let replayed = stand("replayed", |path, _| {
        path.ends_with("/token")
            .then(|| answer(id_token("old", "oaiapp_1", "https://auth.openai.com")))?
    })
    .await;
    let failure = replayed.sign_in(|_| {}).await.0.unwrap_err();
    assert!(failure.detail.contains("nonce"), "{failure:?}");

    let elsewhere = stand("elsewhere", |path, _| {
        path.ends_with("/token")
            .then(|| answer(id_token("", "oaiapp_1", "https://evil.example")))?
    })
    .await;
    let failure = elsewhere.sign_in(|_| {}).await.0.unwrap_err();
    assert!(failure.detail.contains("InvalidIssuer"), "{failure:?}");
}

#[tokio::test]
async fn says_why_the_plan_cannot_be_used() {
    let s = stand("limits", |path, _| {
        (path == "/v1/responses").then(|| {
            (429, json!({ "error": { "code": "subscription_sharing_usage_limit_exceeded", "message": "limit" } }))
        })
    })
    .await;
    s.sign_in(|_| {}).await.0.unwrap();
    let failure = chatgpt::ask(&s.app, &s.app.http, "gpt-6-luna", "", "hola")
        .await
        .unwrap_err();
    assert_eq!(failure.code, "planlimit");

    // A free account can sign in and list the models, so only a real request tells.
    let free = stand("free", |path, _| {
        (path == "/v1/responses").then(|| {
            (403, json!({ "error": { "code": "subscription_sharing_user_not_eligible", "message": "No plan." } }))
        })
    })
    .await;
    free.app
        .update_settings(|s| s.engine = Some(Engine::Deepseek))
        .unwrap();
    free.sign_in(|_| {}).await.0.unwrap();
    assert!(chatgpt::models(&free.app).await.is_ok());
    let reason = "403: subscription_sharing_user_not_eligible: No plan.";
    assert_eq!(
        translate::switch_to(&free.app, Engine::Chatgpt, None).await,
        Err(Failure::with("plan", reason))
    );
    assert_eq!(
        free.app.settings().engine,
        Some(Engine::Deepseek),
        "what worked before is still in use"
    );
}

#[tokio::test]
async fn a_translator_that_works_takes_over_and_a_later_problem_is_remembered() {
    let s = stand("switch", |path, body| {
        (path == "/v1/responses" && body.contains("too much")).then(|| {
            (429, json!({ "error": { "code": "subscription_sharing_usage_limit_exceeded", "message": "limit" } }))
        })
    })
    .await;
    s.sign_in(|_| {}).await.0.unwrap();
    assert_eq!(s.app.settings().engine, None);
    translate::switch_to(&s.app, Engine::Chatgpt, None)
        .await
        .unwrap();
    assert_eq!(s.app.settings().engine, Some(Engine::Chatgpt));

    let ask = async |text: &str| {
        translate::translate(&s.app, &text.into(), "English", Direction::Theirs).await
    };
    assert_eq!(ask("too much").await.unwrap_err().code, "planlimit");
    assert_eq!(s.app.problem().unwrap().code, "planlimit");
    ask("hola").await.unwrap();
    assert_eq!(s.app.problem(), None);

    translate::stop_using(&s.app, Engine::Deepseek).unwrap();
    assert_eq!(s.app.settings().engine, Some(Engine::Chatgpt));
    translate::stop_using(&s.app, Engine::Chatgpt).unwrap();
    assert_eq!(s.app.settings().engine, None);
}

#[tokio::test]
async fn a_request_that_hangs_or_breaks_is_asked_again() {
    static ASKED: AtomicUsize = AtomicUsize::new(0);
    let s = stand("again", |path, _| {
        // The first one hangs, the third one breaks off.
        let first = || match ASKED.fetch_add(1, SeqCst) {
            0 => Some((NEVER, Value::Null)),
            2 => Some((500, json!({}))),
            _ => None,
        };
        (path == "/v1/responses").then(first)?
    })
    .await;
    s.sign_in(|_| {}).await.0.unwrap();
    s.app
        .update_settings(|x| x.engine = Some(Engine::Chatgpt))
        .unwrap();
    for (seconds, asked) in [(3..5, 2), (0..2, 4)] {
        let start = Instant::now();
        let direction = Direction::TheirsIn("Spanish");
        let found = translate::translate(&s.app, &"hola".into(), "English", direction).await;
        assert_eq!(found.unwrap().from, Some("Spanish"));
        let took = start.elapsed().as_secs();
        assert!(seconds.contains(&took), "{took} s");
        assert_eq!(s.bodies("/v1/responses").len(), asked);
    }
}

#[tokio::test]
async fn writes_a_reply_and_says_what_it_means() {
    let s = stand("reply", |path, _| {
        let delta = json!({ "type": "response.output_text.delta", "delta": "sí, y tú?\n---\nyes, and you?" });
        let events = format!("data: {delta}\n\ndata: {{\"type\":\"response.completed\"}}\n\n");
        (path == "/v1/responses").then(|| (200, Value::String(events)))
    })
    .await;
    s.sign_in(|_| {}).await.0.unwrap();
    let using = |engine| s.app.update_settings(|x| x.engine = Some(engine)).unwrap();
    using(Engine::Chatgpt);
    let reply = translate::reply(&s.app, "estás bien?", Some("Spanish")).await;
    let reply = reply.unwrap();
    assert_eq!(
        (reply.text.as_str(), reply.meaning.as_str()),
        ("sí, y tú?", "yes, and you?")
    );
    let request: Value = serde_json::from_str(&s.bodies("/v1/responses")[0]).unwrap();
    assert_eq!(request["input"][0]["content"], "estás bien?");
    assert_eq!(request["reasoning"]["effort"], "none");
    let system = request["instructions"].as_str().unwrap();
    assert!(
        system.contains("in Spanish,") && system.contains("says in English"),
        "{system}"
    );

    using(Engine::Local);
    let failure = translate::reply(&s.app, "hola", None).await.unwrap_err();
    assert_eq!(failure.code, "noreply");
}

#[tokio::test]
async fn another_account_registers_anew_and_both_are_kept() {
    let s = stand("accounts", |_, _| None).await;
    let other = |b: &mut HashMap<_, _>| {
        b.insert("client_id".into(), "oaiapp_2".into());
        b.insert("code".into(), "code-2".into());
    };
    let in_use = || s.app.secrets().chatgpt.clone().unwrap().subject;
    s.sign_in(|_| {}).await.0.unwrap();
    signin::sign_out(&s.app).await.unwrap();

    // OpenAI must not be asked for the first account's registration, or be told its email.
    let (result, asked) = s.sign_in_as(None, other).await;
    assert_eq!(result, Ok(()));
    assert_eq!(asked["client_id"], "dynamic_agent_client");
    assert!(!asked.contains_key("login_hint"));
    assert_eq!(in_use(), "person-2");

    let (result, asked) = s.sign_in_as(Some("oaiapp_1"), |_| {}).await;
    assert_eq!(result, Ok(()));
    assert_eq!(asked["client_id"], "oaiapp_1");
    assert_eq!(asked["login_hint"], "person-1@example.com");
    assert_eq!(in_use(), "person-1");
    let ids: Vec<_> = s
        .app
        .secrets()
        .accounts()
        .map(|a| a.client_id.clone())
        .collect();
    assert_eq!(ids, ["oaiapp_1", "oaiapp_2"]);
}

#[tokio::test]
async fn says_what_openai_said_when_it_turns_down_a_sign_in() {
    let s = stand("turneddown", |path, _| {
        path.ends_with("/token").then(|| {
            (400, json!({ "error": "invalid_grant", "error_description": "The code is for another user." }))
        })
    })
    .await;
    let reason = "400: invalid_grant: The code is for another user.";
    assert_eq!(
        s.sign_in(|_| {}).await.0,
        Err(Failure::with("turneddown", reason))
    );
}

#[tokio::test]
async fn asks_again_for_a_permission_that_was_declined() {
    let s = stand("consent", |path, body| {
        path.ends_with("/token").then(|| {
            // Without knowing the nonce here, reuse the one from the address the test opened.
            let form: HashMap<_, _> = url::form_urlencoded::parse(body.as_bytes()).into_owned().collect();
            let nonce = NONCE.lock().unwrap().clone();
            let token = id_token(&nonce, &form["client_id"], "https://auth.openai.com");
            (200, json!({ "access_token": "a", "refresh_token": "r", "id_token": token, "scope": "openid" }))
        })
    })
    .await;
    static NONCE: Mutex<String> = Mutex::new(String::new());
    let sign_in = || async {
        let mut prompt = None;
        let last = s.app.secrets().chatgpt.clone().map(|a| a.client_id);
        let result = signin::sign_in(&s.app, last.as_deref(), |url| {
            let query: HashMap<String, String> = Url::parse(url)
                .unwrap()
                .query_pairs()
                .into_owned()
                .collect();
            *NONCE.lock().unwrap() = query["nonce"].clone();
            prompt = query
                .get("prompt")
                .cloned()
                .or(Some(query["client_id"].clone()));
            let back = format!(
                "{}?code=c&state={}&client_id=oaiapp_1",
                query["redirect_uri"], query["state"]
            );
            tokio::spawn(reqwest::get(back));
            Ok(())
        })
        .await;
        (result.unwrap_err().code, prompt.unwrap())
    };
    assert_eq!(
        sign_in().await,
        ("declined", "dynamic_agent_client".to_string())
    );
    assert!(s.app.secrets().chatgpt.as_ref().unwrap().tokens.is_none());
    assert_eq!(sign_in().await, ("declined", "consent".to_string()));
}
