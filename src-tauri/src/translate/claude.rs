//! Claude, with the user's own API key. Anthropic doesn't let other apps use a Claude subscription.

use super::Failure;
use anthropic::{
    ApiErrorKind, CallError, Client,
    types::beta::messages::{
        BetaEffortLevel, BetaFallbacksParam, BetaMessageParam, BetaOutputConfig, BetaStopReason,
        MessageCreateParams,
    },
};

pub async fn ask(key: &str, model: &str, system: &str, text: &str) -> Result<String, Failure> {
    let client = Client::new(key).map_err(|e| Failure::with("key", e))?;
    ask_with(&client, model, system, text).await
}

async fn ask_with(
    client: &Client,
    model: &str,
    system: &str,
    text: &str,
) -> Result<String, Failure> {
    // Low effort: a chat message needs little thought, and the user is waiting.
    let mut request = MessageCreateParams::new(model, [BetaMessageParam::user(text)], 16_000)
        .system(system)
        .output_config(BetaOutputConfig::new().effort(BetaEffortLevel::Low));
    // Friends swear and joke. If a safety check refuses by mistake, another model tries. Haiku has
    // no such fallback.
    if !model.starts_with("claude-haiku") {
        request = request
            .add_beta("server-side-fallback-2026-07-01")
            .fallbacks(BetaFallbacksParam::Default);
    }
    let message = client
        .beta()
        .messages()
        .create(request)
        .await
        .map_err(failure)?;
    match message.stop_reason {
        Some(BetaStopReason::Refusal) => Err(Failure::new("refused")),
        Some(BetaStopReason::MaxTokens) => Err(Failure::new("cut")),
        _ => Ok(message.text().to_string()),
    }
}

fn failure(error: CallError) -> Failure {
    let code = match &error {
        CallError::Timeout(_) => "timeout",
        CallError::Connection(_) => "offline",
        CallError::Api(e) => match e.kind() {
            ApiErrorKind::Authentication | ApiErrorKind::PermissionDenied => "key",
            ApiErrorKind::PaymentRequired => "credit",
            ApiErrorKind::NotFound => "model",
            ApiErrorKind::RateLimit => "limit",
            ApiErrorKind::InternalServerError | ApiErrorKind::Overloaded => "down",
            _ => "other",
        },
        _ => "other",
    };
    Failure::with(code, error)
}
