//! The Chat Completions format, which DeepSeek, OpenCode and the local model all speak.

use super::Failure;
use serde_json::{Value, json};

pub struct Service {
    pub url: &'static str,
    /// Turns off or shortens the model's thinking. A chat message needs none, and it takes seconds.
    think_less: (&'static str, &'static str),
}

pub const DEEPSEEK: Service = Service {
    url: "https://api.deepseek.com/chat/completions",
    think_less: ("thinking", r#"{"type":"disabled"}"#),
};

pub const OPENCODE: Service = Service {
    url: "https://opencode.ai/inference/openai/v1/chat/completions",
    think_less: ("reasoning_effort", r#""low""#),
};

impl Service {
    pub async fn ask(
        &self,
        http: &reqwest::Client,
        key: &str,
        model: &str,
        system: &str,
        text: &str,
    ) -> Result<String, Failure> {
        let mut body = json!({
            "model": model,
            "messages": [
                { "role": "system", "content": system },
                { "role": "user", "content": text },
            ],
            "stream": false,
        });
        let (name, value) = self.think_less;
        body[name] = serde_json::from_str(value).expect("valid constant");
        post(http, self.url, key, &body).await
    }
}

pub async fn post(
    http: &reqwest::Client,
    url: &str,
    key: &str,
    body: &Value,
) -> Result<String, Failure> {
    let response = http.post(url).bearer_auth(key).json(body).send().await?;
    let status = response.status();
    let answer = response.text().await?;
    let answer: Value = serde_json::from_str(&answer).unwrap_or(Value::String(answer));
    if !status.is_success() {
        return Err(Failure::from_status(status.as_u16(), &error_text(&answer)));
    }
    let choice = &answer["choices"][0];
    match choice["finish_reason"].as_str() {
        Some("length") => return Err(Failure::new("cut")),
        Some("content_filter") => return Err(Failure::new("refused")),
        _ => {}
    }
    Ok(choice["message"]["content"]
        .as_str()
        .unwrap_or_default()
        .to_string())
}

/// The service's own words for what went wrong, wherever it puts them.
pub fn error_text(answer: &Value) -> String {
    [
        "/error/message",
        "/error_description",
        "/message",
        "/detail",
        "/error",
    ]
    .iter()
    .find_map(|path| answer.pointer(path)?.as_str())
    .or(answer.as_str())
    .unwrap_or_default()
    .to_string()
}
