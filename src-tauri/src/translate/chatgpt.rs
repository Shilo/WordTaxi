//! The user's ChatGPT plan, through OpenAI's Responses API.

use super::{Engine, Failure, Model, signin};
use crate::App;
use serde_json::{Value, json};

/// The models this account may use, in OpenAI's order. Picks one if the user has none of them yet.
pub async fn models(app: &App) -> Result<Vec<Model>, Failure> {
    let token = signin::access_token(app).await?;
    let url = format!("{}/models", app.servers.api);
    let response = app.http.get(url).bearer_auth(token).send().await?;
    let status = response.status().as_u16();
    let answer: Value = response.json().await.unwrap_or_default();
    if status != 200 {
        return Err(failure(status, &answer));
    }
    let list = answer["models"].as_array().cloned().unwrap_or_default();
    let models: Vec<Model> = list
        .iter()
        .filter(|m| m["visibility"] == "list")
        .filter_map(|m| {
            let id = m["slug"].as_str()?.to_string();
            let name = m["display_name"].as_str().unwrap_or(&id).to_string();
            Some(Model { id, name })
        })
        .collect();
    let default = default_model(&models)
        .ok_or(Failure::new("plan"))?
        .id
        .clone();
    if !models
        .iter()
        .any(|m| m.id == app.settings().model(Engine::Chatgpt))
    {
        app.update_settings(|s| drop(s.models.insert(Engine::Chatgpt, default)))?;
    }
    Ok(models)
}

/// The small, quick model if there is one: chat messages are short and the user is waiting.
fn default_model(models: &[Model]) -> Option<&Model> {
    models
        .iter()
        .find(|m| m.id.contains("luna"))
        .or(models.first())
}

/// Asks for one word, because an account can sign in and list models without being allowed to use them.
pub async fn check(app: &App) -> Result<(), Failure> {
    let model = app.settings().model(Engine::Chatgpt).to_string();
    ask(app, &model, "Reply with only the word OK.", "OK")
        .await
        .map(drop)
}

pub async fn ask(app: &App, model: &str, system: &str, text: &str) -> Result<String, Failure> {
    let token = signin::access_token(app).await?;
    let body = json!({
        "model": model,
        "instructions": system,
        "input": [{ "role": "user", "content": text }],
        "reasoning": { "effort": "low" },
        "store": false,
        "stream": true,
    });
    let url = format!("{}/responses", app.servers.api);
    let mut response = app
        .http
        .post(url)
        .bearer_auth(token)
        .json(&body)
        .send()
        .await?;
    let status = response.status().as_u16();
    if status != 200 {
        return Err(failure(status, &response.json().await.unwrap_or_default()));
    }
    let mut stream = Stream::default();
    while let Some(chunk) = response.chunk().await? {
        if let Some(done) = stream.read(&chunk) {
            return done;
        }
    }
    // A stream that just stops is not an answer: the text may be half a sentence.
    Err(Failure::new("cut"))
}

fn failure(status: u16, answer: &Value) -> Failure {
    let code = answer["error"]["code"].as_str().unwrap_or_default();
    let details = signin::details(status, answer);
    let meaning = match code {
        "subscription_sharing_usage_limit_exceeded" => "planlimit",
        "subscription_sharing_user_not_eligible" => "plan",
        "subscription_sharing_invalid_user" => "rejected",
        "subscription_sharing_usage_unavailable" | "subscription_sharing_user_unavailable" => {
            "down"
        }
        _ if status == 401 => "rejected",
        // Never a wrong key here: 403 is a rule about the account, the region or the request.
        _ if status == 403 => "blocked",
        _ => return Failure::from_status(status, &details),
    };
    Failure::with(meaning, details)
}

/// Collects the text from the events of a streamed answer.
#[derive(Default)]
struct Stream {
    unread: Vec<u8>,
    text: String,
}

impl Stream {
    fn read(&mut self, chunk: &[u8]) -> Option<Result<String, Failure>> {
        self.unread.extend_from_slice(chunk);
        while let Some(end) = self.unread.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = self.unread.drain(..=end).collect();
            let line = String::from_utf8_lossy(&line);
            let Some(data) = line.trim().strip_prefix("data:") else {
                continue;
            };
            let Ok(event) = serde_json::from_str::<Value>(data) else {
                continue;
            };
            match event["type"].as_str().unwrap_or_default() {
                "response.output_text.delta" => {
                    self.text
                        .push_str(event["delta"].as_str().unwrap_or_default());
                }
                "response.completed" => return Some(Ok(std::mem::take(&mut self.text))),
                "response.refusal.done" => return Some(Err(Failure::new("refused"))),
                "response.incomplete" => return Some(Err(Failure::new("cut"))),
                "response.failed" => return Some(Err(failure(200, &event["response"]))),
                "error" => return Some(Err(failure(200, &json!({ "error": event })))),
                _ => {}
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_stream_split_anywhere() {
        let events = "event: x\ndata: {\"type\":\"response.output_text.delta\",\"delta\":\"mañ\"}\n\n\
                      data: {\"type\":\"response.output_text.delta\",\"delta\":\"ana 草\"}\n\n\
                      data: {\"type\":\"response.completed\"}\n\n";
        let mut stream = Stream::default();
        let found = events.as_bytes().chunks(3).find_map(|c| stream.read(c));
        assert_eq!(found, Some(Ok("mañana 草".to_string())));
    }

    #[test]
    fn a_failed_stream_is_a_failure() {
        let mut stream = Stream::default();
        let event = br#"data: {"type":"response.failed","response":{"error":{"code":"subscription_sharing_usage_limit_exceeded","message":"limit"}}}
"#;
        assert_eq!(
            stream.read(event),
            Some(Err(Failure::with(
                "planlimit",
                "subscription_sharing_usage_limit_exceeded: limit"
            )))
        );
    }

    #[test]
    fn prefers_the_quick_model() {
        let model = |id: &str| Model {
            id: id.into(),
            name: id.into(),
        };
        let list = [model("gpt-6.2-sol"), model("gpt-6-luna")];
        assert_eq!(default_model(&list).unwrap().id, "gpt-6-luna");
        assert_eq!(default_model(&list[..1]).unwrap().id, "gpt-6.2-sol");
    }
}
