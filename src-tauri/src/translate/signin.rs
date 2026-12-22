//! "Continue with ChatGPT": OpenAI's sign-in for open-source apps that run on the user's computer.
//! https://developers.openai.com/siwc/token-sharing-open-source

use super::{Failure, chat::error_text};
use crate::App;
use base64::{
    Engine as _,
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
};
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode, decode_header, jwk::JwkSet};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};
use url::Url;

const APP_NAME: &str = "WordTaxi";
const ISSUER: &str = "https://auth.openai.com";
const RESOURCE: &str = "https://api.openai.com/v1";
const USE_PLAN: &str = "chatgpt.tokens.use.direct";
const SCOPE: &str = "openid profile email offline_access resource.invoke chatgpt.tokens.use.direct";
/// OpenAI's entrance for an app that this account hasn't used before.
const FIRST_TIME: &str = "dynamic_agent_client";

/// Kept after signing out, without the tokens, so the next sign-in is the same registration.
#[derive(Clone, Serialize, Deserialize)]
pub struct Account {
    pub client_id: String,
    pub subject: String,
    pub email: Option<String>,
    pub tokens: Option<Tokens>,
    /// The user signed in without allowing plan use, so the next sign-in must ask for it again.
    #[serde(default)]
    pub declined: bool,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Tokens {
    pub id: String,
    pub access: String,
    pub refresh: String,
    /// Unix seconds.
    pub expires: u64,
}

/// Where OpenAI is. Tests use a stand-in.
pub struct Servers {
    pub auth: String,
    pub api: String,
}

impl Default for Servers {
    fn default() -> Self {
        Self {
            auth: ISSUER.into(),
            api: RESOURCE.into(),
        }
    }
}

struct Attempt {
    client_id: Option<String>,
    redirect: String,
    state: String,
    nonce: String,
    verifier: String,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

pub fn random_text() -> String {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).expect("Windows random numbers");
    URL_SAFE_NO_PAD.encode(bytes)
}

fn new_host_id() -> String {
    let mut b = [0u8; 16];
    getrandom::fill(&mut b).expect("Windows random numbers");
    b[6] = b[6] & 0x0f | 0x40;
    b[8] = b[8] & 0x3f | 0x80;
    let h: String = b.iter().map(|b| format!("{b:02x}")).collect();
    format!(
        "urn:uuid:{}-{}-{}-{}-{}",
        &h[..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..]
    )
}

/// Opens the browser, waits for the user, and stores the account. `open` gets the address.
/// `saved` is the client ID of an account that signed in here before. OpenAI ties each client ID to
/// one account, so any other account has to register the app anew.
pub async fn sign_in(
    app: &App,
    saved: Option<&str>,
    open: impl FnOnce(&str) -> Result<(), Failure>,
) -> Result<(), Failure> {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|e| Failure::with("other", e))?;
    let port = listener
        .local_addr()
        .map_err(|e| Failure::with("other", e))?
        .port();
    if app.secrets().host_id.is_none() {
        app.update_secrets(|s| s.host_id = Some(new_host_id()))?;
    }
    let known = app
        .secrets()
        .accounts()
        .find(|a| Some(a.client_id.as_str()) == saved)
        .cloned();
    let attempt = Attempt {
        client_id: known.as_ref().map(|a| a.client_id.clone()),
        redirect: format!("http://127.0.0.1:{port}/auth/callback"),
        state: random_text(),
        nonce: random_text(),
        verifier: random_text(),
    };
    let host_id = app.secrets().host_id.clone().unwrap_or_default();
    open(&authorize_url(
        &app.servers,
        &attempt,
        &host_id,
        known.as_ref(),
    ))?;

    let answer = tokio::time::timeout(Duration::from_secs(300), callback(&listener))
        .await
        .map_err(|_| Failure::new("timeout"))?
        .map_err(|e| Failure::with("other", e))?;
    let answer = read_callback(&answer, &attempt);
    if answer.as_ref().is_err_and(|f| f.code == "declined")
        && let Some(known) = &known
    {
        app.update_secrets(|s| {
            s.chatgpt
                .iter_mut()
                .chain(&mut s.others)
                .filter(|a| a.client_id == known.client_id)
                .for_each(|a| a.declined = true)
        })?;
    }
    let (code, client_id) = answer?;
    let account = exchange(app, &attempt, &code, client_id).await?;
    if known.is_some_and(|k| k.subject != account.subject) {
        return Err(Failure::new("otheraccount"));
    }
    let declined = account.declined;
    app.update_secrets(|s| s.switch_to(account))?;
    if declined {
        Err(Failure::new("declined"))
    } else {
        Ok(())
    }
}

fn authorize_url(
    servers: &Servers,
    attempt: &Attempt,
    host_id: &str,
    known: Option<&Account>,
) -> String {
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(&attempt.verifier));
    let mut url = Url::parse(&format!("{}/api/accounts/authorize", servers.auth)).expect("address");
    let mut query = url.query_pairs_mut();
    match &attempt.client_id {
        Some(id) => query.append_pair("client_id", id),
        None => query
            .append_pair("client_id", FIRST_TIME)
            .append_pair("agent_name_hint", APP_NAME),
    };
    query
        .append_pair("ext_agent_host_id", host_id)
        .append_pair("response_type", "code")
        .append_pair("redirect_uri", &attempt.redirect)
        .append_pair("scope", SCOPE)
        .append_pair("resource", RESOURCE)
        .append_pair("state", &attempt.state)
        .append_pair("nonce", &attempt.nonce)
        .append_pair("code_challenge_method", "S256")
        .append_pair("code_challenge", &challenge);
    if let Some(email) = known.and_then(|a| a.email.as_deref()) {
        query.append_pair("login_hint", email);
    }
    if known.is_some_and(|a| a.declined) {
        query.append_pair("prompt", "consent");
    }
    if let Some(tokens) = known.and_then(|a| a.tokens.as_ref()) {
        query.append_pair("id_token_hint", &tokens.id);
    }
    drop(query);
    url.into()
}

/// What the browser shows once it has come back. The icon is also on its tab.
fn go_back() -> String {
    let icon = include_str!("../../icons/icon.svg");
    format!(
        "<!doctype html><html lang=en><title>WordTaxi</title>\
         <link rel=icon href=\"data:image/svg+xml;base64,{}\"><style>\
         :root{{color-scheme:light dark;background:light-dark(#f4f3f0,#171611);\
         color:light-dark(#1f1b12,#f4f2ec);font:17px/1.5 'Segoe UI Variable Text','Segoe UI',system-ui}}\
         body{{display:grid;place-content:center;justify-items:center;min-height:90vh;margin:0}}\
         svg{{width:112px}}h1{{font-size:24px;margin:16px 0 0}}p{{margin:4px 0}}</style>{icon}\
         <h1>Go back to WordTaxi</h1><p>You can close this tab.</p></html>",
        STANDARD.encode(icon)
    )
}

/// Waits for the browser to come back, and returns the query of the address it asked for.
async fn callback(listener: &TcpListener) -> std::io::Result<HashMap<String, String>> {
    loop {
        let (mut stream, _) = listener.accept().await?;
        // Browsers also open spare connections that never ask for anything.
        let request = tokio::time::timeout(Duration::from_secs(2), request_line(&mut stream)).await;
        let Ok(Ok(path)) = request else { continue };
        let url = Url::parse(&format!("http://127.0.0.1{path}")).ok();
        let found = url.filter(|u| u.path() == "/auth/callback");
        let (status, page) = match &found {
            Some(_) => ("200 OK", go_back()),
            None => ("404 Not Found", String::new()),
        };
        let reply = format!(
            "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\n\
             Content-Length: {}\r\nConnection: close\r\n\r\n{page}",
            page.len()
        );
        let _ = stream.write_all(reply.as_bytes()).await;
        let _ = stream.shutdown().await;
        if let Some(url) = found {
            return Ok(url.query_pairs().into_owned().collect());
        }
    }
}

async fn request_line(stream: &mut TcpStream) -> std::io::Result<String> {
    let mut request = Vec::new();
    let mut buffer = [0; 2048];
    while !request.windows(4).any(|w| w == b"\r\n\r\n") && request.len() < 32_768 {
        let read = stream.read(&mut buffer).await?;
        if read == 0 {
            break;
        }
        request.extend_from_slice(&buffer[..read]);
    }
    let text = String::from_utf8_lossy(&request);
    Ok(text
        .split_whitespace()
        .nth(1)
        .unwrap_or_default()
        .to_string())
}

/// The code and the client ID to exchange it with.
fn read_callback(
    answer: &HashMap<String, String>,
    attempt: &Attempt,
) -> Result<(String, String), Failure> {
    let get = |name: &str| answer.get(name).filter(|v| !v.is_empty()).cloned();
    if get("state").as_deref() != Some(&attempt.state) {
        return Err(Failure::with(
            "other",
            "The sign-in answer was not for this request.",
        ));
    }
    if let Some(error) = get("error") {
        let declined = error == "access_denied";
        return Err(Failure::with(
            if declined { "declined" } else { "other" },
            error,
        ));
    }
    let client_id = match (&attempt.client_id, get("client_id")) {
        (Some(ours), Some(theirs)) if *ours != theirs => {
            return Err(Failure::with(
                "other",
                "OpenAI answered for another registration.",
            ));
        }
        (Some(ours), _) => ours.clone(),
        (None, Some(new)) if new != FIRST_TIME => new,
        _ => {
            return Err(Failure::with(
                "other",
                "OpenAI did not finish registering the app.",
            ));
        }
    };
    let code = get("code").ok_or(Failure::with("other", "OpenAI sent no code."))?;
    Ok((code, client_id))
}

async fn exchange(
    app: &App,
    attempt: &Attempt,
    code: &str,
    client_id: String,
) -> Result<Account, Failure> {
    let answer = token_request(
        app,
        &[
            ("grant_type", "authorization_code"),
            ("client_id", &client_id),
            ("code", code),
            ("code_verifier", &attempt.verifier),
            ("redirect_uri", &attempt.redirect),
            ("resource", RESOURCE),
        ],
    )
    .await
    // Here it isn't an old sign-in that ended, but the new one that OpenAI turned down.
    .map_err(|f| match f.code {
        "signin" => Failure::with("turneddown", f.detail),
        _ => f,
    })?;
    let tokens = tokens_from(&answer, None).ok_or(Failure::with("other", "Missing tokens."))?;
    let keys: JwkSet = app
        .http
        .get(format!("{}/.well-known/jwks.json", app.servers.auth))
        .send()
        .await?
        .json()
        .await?;
    let person = verify(&tokens.id, &keys, &client_id, &attempt.nonce)?;
    let declined = !allows_plan(answer["scope"].as_str().unwrap_or_default());
    let tokens = (!declined).then_some(tokens);
    Ok(Account {
        client_id,
        subject: person.sub,
        email: person.email,
        tokens,
        declined,
    })
}

fn allows_plan(scope: &str) -> bool {
    scope.split_whitespace().any(|s| s == USE_PLAN)
}

#[derive(Debug, Deserialize)]
struct Person {
    sub: String,
    nonce: String,
    email: Option<String>,
}

fn verify(token: &str, keys: &JwkSet, client_id: &str, nonce: &str) -> Result<Person, Failure> {
    let wrong = |e: jsonwebtoken::errors::Error| Failure::with("other", format!("ID token: {e}"));
    let header = decode_header(token).map_err(wrong)?;
    let key = header.kid.and_then(|kid| keys.find(&kid).cloned());
    let key = key.ok_or(Failure::with("other", "ID token: unknown key"))?;
    let mut rules = Validation::new(Algorithm::RS256);
    rules.set_issuer(&[ISSUER]);
    rules.set_audience(&[client_id]);
    rules.set_required_spec_claims(&["exp", "iss", "aud", "sub"]);
    let key = DecodingKey::from_jwk(&key).map_err(wrong)?;
    let person = decode::<Person>(token, &key, &rules).map_err(wrong)?.claims;
    if person.nonce != nonce {
        return Err(Failure::with("other", "ID token: wrong nonce"));
    }
    Ok(person)
}

async fn token_request(app: &App, form: &[(&str, &str)]) -> Result<Value, Failure> {
    let url = format!("{}/api/accounts/oauth/token", app.servers.auth);
    let response = app.http.post(url).form(form).send().await?;
    let status = response.status();
    let answer: Value = response.json().await.unwrap_or_default();
    if status.is_success() {
        return Ok(answer);
    }
    let code = answer["error"]
        .as_str()
        .or(answer["error"]["code"].as_str())
        .unwrap_or_default();
    const ENDED: [&str; 6] = [
        "invalid_grant",
        "invalid_refresh_token",
        "token_expired",
        "refresh_token_expired",
        "refresh_token_invalidated",
        "refresh_token_reused",
    ];
    if ENDED.contains(&code) {
        return Err(Failure::with("signin", details(status.as_u16(), &answer)));
    }
    Err(Failure::with(
        if status.is_server_error() {
            "down"
        } else {
            "other"
        },
        details(status.as_u16(), &answer),
    ))
}

/// What OpenAI answered, for the user to read or report: the status, the error code and the words.
pub fn details(status: u16, answer: &Value) -> String {
    let code = answer["error"]["code"]
        .as_str()
        .or(answer["error"].as_str())
        .unwrap_or_default();
    let words = error_text(answer);
    // An error in the middle of an answer has no status of its own.
    let status = if status == 200 {
        String::new()
    } else {
        status.to_string()
    };
    let mut parts = vec![status.as_str(), code, words.as_str()];
    parts.retain(|p| !p.is_empty());
    parts.dedup();
    parts.join(": ")
}

fn tokens_from(answer: &Value, old: Option<&Tokens>) -> Option<Tokens> {
    let text = |name: &str| answer[name].as_str().map(String::from);
    Some(Tokens {
        id: text("id_token").or(old.map(|t| t.id.clone()))?,
        access: text("access_token")?,
        refresh: text("refresh_token")?,
        expires: now() + answer["expires_in"].as_u64().unwrap_or(3600),
    })
}

/// An access token that is good for at least another two minutes.
pub async fn access_token(app: &Arc<App>) -> Result<String, Failure> {
    let app = app.clone();
    // On its own, because the caller may give up on a message at any time. A refresh that stops
    // halfway has used up the old token without saving the new one, and that ends the sign-in.
    tokio::spawn(async move { refreshed(&app).await })
        .await
        .map_err(|e| Failure::with("other", e))?
}

async fn refreshed(app: &App) -> Result<String, Failure> {
    // One at a time: each refresh replaces the token that the next one needs.
    let _turn = app.refreshing.lock().await;
    let account = app
        .secrets()
        .chatgpt
        .clone()
        .ok_or(Failure::new("signin"))?;
    let tokens = account.tokens.as_ref().ok_or(Failure::new("signin"))?;
    if tokens.expires > now() + 120 {
        return Ok(tokens.access.clone());
    }
    let answer = token_request(
        app,
        &[
            ("grant_type", "refresh_token"),
            ("client_id", &account.client_id),
            ("refresh_token", &tokens.refresh),
            ("resource", RESOURCE),
        ],
    )
    .await;
    let new = match answer {
        Ok(answer) if answer["scope"].as_str().is_some_and(|s| !allows_plan(s)) => {
            let without = Account {
                tokens: None,
                declined: true,
                ..account
            };
            app.update_secrets(|s| s.chatgpt = Some(without))?;
            return Err(Failure::new("declined"));
        }
        Ok(answer) => {
            tokens_from(&answer, Some(tokens)).ok_or(Failure::with("other", "Missing tokens."))?
        }
        Err(failure) => {
            if failure.code == "signin" {
                app.update_secrets(|s| {
                    s.chatgpt = Some(Account {
                        tokens: None,
                        ..account
                    })
                })?;
            }
            return Err(failure);
        }
    };
    let access = new.access.clone();
    app.update_secrets(|s| {
        s.chatgpt = Some(Account {
            tokens: Some(new),
            ..account
        })
    })?;
    Ok(access)
}

/// Forgets the tokens. An error means OpenAI wasn't told, not that the tokens are still here.
pub async fn sign_out(app: &App) -> Result<(), Failure> {
    let _turn = app.refreshing.lock().await;
    let Some(account) = app.secrets().chatgpt.clone() else {
        return Ok(());
    };
    let Some(tokens) = account.tokens.clone() else {
        return Ok(());
    };
    let told = app
        .http
        .post(format!("{}/api/accounts/oauth/revoke", app.servers.auth))
        .form(&[
            ("token", tokens.refresh.as_str()),
            ("token_type_hint", "refresh_token"),
            ("client_id", &account.client_id),
        ])
        .send()
        .await
        .and_then(|r| r.error_for_status());
    app.update_secrets(|s| {
        s.chatgpt = Some(Account {
            tokens: None,
            ..account
        })
    })?;
    told.map(|_| ()).map_err(|_| Failure::new("notrevoked"))
}
