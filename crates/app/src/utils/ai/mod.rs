//! Calls to the AI services that write the script of a video and speak its
//! narration.

use std::{sync::LazyLock, time::Duration};

use derive_more::Display;
use reqwest::{Client, RequestBuilder, Response};
use serde::Serialize;
use serde_json::Value;

mod chat;
mod clip;
mod image;
mod script;
mod voice;

use crate::{
    db::models::{AiProvider, AiService},
    utils::errors::ServiceError,
};

pub use chat::ChatImage;
pub use clip::{ClipModel, ClipPatience, ClipRequest, clip_model, generate_clip};
pub use image::{ImageShape, draw_image};
pub use script::{
    ScriptRequest, ScriptRevision, ShotPlan, VideoScript, plain_script, write_script, write_shots,
};
pub use voice::{OPENAI_VOICES, list_voices, speak};

/// Writing a script with pictures or speaking a long narration takes a while.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(180);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const ANTHROPIC_VERSION: &str = "2023-06-01";
const MAX_ERROR_LENGTH: usize = 300;

static AI_CLIENT: LazyLock<Client> = LazyLock::new(|| {
    let _ = rustls::crypto::ring::default_provider().install_default();

    Client::builder()
        .timeout(REQUEST_TIMEOUT)
        .connect_timeout(CONNECT_TIMEOUT)
        .build()
        .expect("AI HTTP client configuration must be valid")
});

#[derive(Debug, Display, PartialEq, Eq)]
pub enum AiError {
    /// The function has no provider, model or key yet.
    #[display("{_0}")]
    NotConfigured(String),
    /// The provider could not be reached or refused the request.
    #[display("{_0}")]
    Provider(String),
    /// The provider answered, but not with what was asked for.
    #[display("{_0}")]
    InvalidAnswer(String),
}

impl From<AiError> for ServiceError {
    fn from(error: AiError) -> Self {
        match error {
            AiError::NotConfigured(message) => Self::BadRequest(message),
            AiError::Provider(message) | AiError::InvalidAnswer(message) => {
                Self::ServiceUnavailable(message)
            }
        }
    }
}

/// Addresses of the providers. Tests point them at a local server.
#[derive(Clone, Debug)]
pub struct AiEndpoints {
    pub anthropic: String,
    pub openai: String,
    pub openrouter: String,
}

impl Default for AiEndpoints {
    fn default() -> Self {
        Self {
            anthropic: "https://api.anthropic.com/v1".to_string(),
            openai: "https://api.openai.com/v1".to_string(),
            openrouter: "https://openrouter.ai/api/v1".to_string(),
        }
    }
}

impl AiEndpoints {
    fn url(&self, provider: AiProvider, path: &str) -> String {
        let base = match provider {
            AiProvider::Anthropic => &self.anthropic,
            AiProvider::Openai => &self.openai,
            AiProvider::Openrouter => &self.openrouter,
        };

        format!("{}/{path}", base.trim_end_matches('/'))
    }
}

/// A model a provider offers.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct AiModel {
    pub id: String,
    pub name: String,
}

/// What a model is needed for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AiFunction {
    Script,
    Voice,
    Image,
    Video,
}

fn authorized(request: RequestBuilder, provider: AiProvider, key: &str) -> RequestBuilder {
    match provider {
        AiProvider::Anthropic => request
            .header("x-api-key", key)
            .header("anthropic-version", ANTHROPIC_VERSION),
        AiProvider::Openai | AiProvider::Openrouter => request.bearer_auth(key),
    }
}

/// Sends a request and returns the answer when the provider accepted it.
async fn send(request: RequestBuilder, provider: AiProvider) -> Result<Response, AiError> {
    let response = request.send().await.map_err(|error| {
        // The error of the HTTP client can name the URL but never the key,
        // which travels in a header.
        AiError::Provider(format!(
            "{} could not be reached: {}",
            provider.name(),
            error.without_url()
        ))
    })?;
    let status = response.status();

    if status.is_success() {
        return Ok(response);
    }

    let body = response.text().await.unwrap_or_default();

    Err(AiError::Provider(format!(
        "{} answered {}: {}",
        provider.name(),
        status.as_u16(),
        error_message(&body)
    )))
}

/// The message of a provider error, shortened for display.
fn error_message(body: &str) -> String {
    let message = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|value| {
            let error = value.get("error")?;

            error
                .get("message")
                .and_then(Value::as_str)
                .or_else(|| error.as_str())
                .map(str::to_string)
        })
        .unwrap_or_else(|| body.trim().to_string());

    if message.chars().count() > MAX_ERROR_LENGTH {
        let shortened: String = message.chars().take(MAX_ERROR_LENGTH).collect();

        return format!("{shortened}…");
    }

    message
}

/// Lists the models of a provider that fit a function.
pub async fn list_models(
    endpoints: &AiEndpoints,
    provider: AiProvider,
    key: &str,
    function: AiFunction,
) -> Result<Vec<AiModel>, AiError> {
    if key.is_empty() {
        return Err(AiError::NotConfigured(format!(
            "no key is stored for {}",
            provider.name()
        )));
    }

    let offered = match function {
        AiFunction::Script => true,
        AiFunction::Voice => provider.speaks(),
        AiFunction::Image => provider.draws(),
        AiFunction::Video => provider.films(),
    };

    if !offered {
        return Ok(Vec::new());
    }

    let path = match (provider, function) {
        (AiProvider::Openrouter, AiFunction::Voice) => "audio/speech/models",
        (AiProvider::Openrouter, AiFunction::Image) => "images/models",
        (AiProvider::Openrouter, AiFunction::Video) => "videos/models",
        // Anthropic hands out its list in pages; one large page holds it all.
        (AiProvider::Anthropic, _) => "models?limit=1000",
        _ => "models",
    };
    let request = AI_CLIENT.get(endpoints.url(provider, path));
    let answer: Value = send(authorized(request, provider, key), provider)
        .await?
        .json()
        .await
        .map_err(|error| AiError::InvalidAnswer(format!("unreadable model list: {error}")))?;
    let mut models: Vec<AiModel> = answer
        .get("data")
        .and_then(Value::as_array)
        .map(|models| models.iter().filter_map(model_entry).collect())
        .unwrap_or_default();

    // OpenAI lists all of its models in one place; its speech and picture
    // models are recognized by name.
    if provider == AiProvider::Openai {
        let kind = |model: &AiModel| {
            if model.id.contains("tts") {
                AiFunction::Voice
            } else if model.id.contains("image") || model.id.contains("dall-e") {
                AiFunction::Image
            } else {
                AiFunction::Script
            }
        };

        models.retain(|model| kind(model) == function);
    }

    models.sort_by(|a, b| a.id.cmp(&b.id));

    Ok(models)
}

fn model_entry(model: &Value) -> Option<AiModel> {
    let id = model.get("id")?.as_str()?.to_string();
    let name = model
        .get("display_name")
        .or_else(|| model.get("name"))
        .and_then(Value::as_str)
        .unwrap_or(&id)
        .to_string();

    Some(AiModel { id, name })
}

fn not_configured(function: &str) -> AiError {
    AiError::NotConfigured(format!(
        "the AI service for the {function} is not set up yet; ask an administrator to add it in the settings"
    ))
}

/// The configured service of a function, or the error that asks for it.
pub fn required_service(service: Option<AiService>, function: &str) -> Result<AiService, AiError> {
    service.ok_or_else(|| not_configured(function))
}

#[cfg(test)]
pub(crate) mod test_server {
    //! A local stand-in for the providers. It answers every request with a
    //! prepared reply and records what it was asked.

    use std::sync::{Arc, Mutex};

    use axum::{
        Router,
        body::Bytes,
        extract::State,
        http::{HeaderMap, StatusCode, Uri},
        response::IntoResponse,
    };
    use tokio::net::TcpListener;

    use super::AiEndpoints;

    #[derive(Clone, Debug)]
    pub struct Recorded {
        pub path: String,
        pub headers: HeaderMap,
        pub body: String,
    }

    #[derive(Clone)]
    pub struct Reply {
        pub status: StatusCode,
        pub content_type: &'static str,
        pub body: Vec<u8>,
    }

    impl Reply {
        pub fn json(body: serde_json::Value) -> Self {
            Self {
                status: StatusCode::OK,
                content_type: "application/json",
                body: body.to_string().into_bytes(),
            }
        }
    }

    #[derive(Clone)]
    struct ServerState {
        /// Address of the server, which replies name as `{origin}`.
        origin: Arc<Mutex<String>>,
        replies: Arc<Mutex<Vec<Reply>>>,
        requests: Arc<Mutex<Vec<Recorded>>>,
    }

    pub struct TestServer {
        pub endpoints: AiEndpoints,
        requests: Arc<Mutex<Vec<Recorded>>>,
    }

    impl TestServer {
        /// Starts a server that hands out `replies` in order and repeats the
        /// last one.
        pub async fn start(replies: Vec<Reply>) -> Self {
            let origin = Arc::new(Mutex::new(String::new()));
            let state = ServerState {
                origin: origin.clone(),
                replies: Arc::new(Mutex::new(replies)),
                requests: Arc::new(Mutex::new(Vec::new())),
            };
            let requests = state.requests.clone();
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let address = format!("http://{}", listener.local_addr().unwrap());

            origin.lock().unwrap().clone_from(&address);
            let app = Router::new().fallback(answer).with_state(state);

            tokio::spawn(async move { axum::serve(listener, app).await });

            Self {
                endpoints: AiEndpoints {
                    anthropic: address.clone(),
                    openai: address.clone(),
                    openrouter: address,
                },
                requests,
            }
        }

        pub fn requests(&self) -> Vec<Recorded> {
            self.requests.lock().unwrap().clone()
        }
    }

    async fn answer(
        State(state): State<ServerState>,
        uri: Uri,
        headers: HeaderMap,
        body: Bytes,
    ) -> impl IntoResponse {
        state.requests.lock().unwrap().push(Recorded {
            path: uri.path().to_string(),
            headers,
            body: String::from_utf8_lossy(&body).into_owned(),
        });

        let reply = {
            let mut replies = state.replies.lock().unwrap();

            if replies.len() > 1 {
                replies.remove(0)
            } else {
                replies[0].clone()
            }
        };

        let body = if reply.content_type == "application/json" {
            let origin = state.origin.lock().unwrap().clone();

            String::from_utf8_lossy(&reply.body)
                .replace("{origin}", &origin)
                .into_bytes()
        } else {
            reply.body
        };

        (
            reply.status,
            [(axum::http::header::CONTENT_TYPE, reply.content_type)],
            body,
        )
    }
}

#[cfg(test)]
mod tests {
    use axum::http::StatusCode;
    use serde_json::json;

    use super::{
        test_server::{Reply, TestServer},
        *,
    };

    #[tokio::test]
    async fn models_are_listed_with_the_key_of_the_provider() {
        let server = TestServer::start(vec![Reply::json(json!({
            "data": [
                {"id": "claude-b", "display_name": "Claude B"},
                {"id": "claude-a", "display_name": "Claude A"}
            ]
        }))])
        .await;

        let models = list_models(
            &server.endpoints,
            AiProvider::Anthropic,
            "secret",
            AiFunction::Script,
        )
        .await
        .unwrap();
        let requests = server.requests();

        assert_eq!(models[0].id, "claude-a");
        assert_eq!(models[1].name, "Claude B");
        assert_eq!(requests[0].path, "/models");
        assert_eq!(requests[0].headers["x-api-key"], "secret");
    }

    #[tokio::test]
    async fn openai_speech_models_are_told_apart_by_name() {
        let server = TestServer::start(vec![Reply::json(json!({
            "data": [{"id": "gpt-x"}, {"id": "gpt-x-tts"}, {"id": "gpt-image-x"}]
        }))])
        .await;

        let speech = list_models(
            &server.endpoints,
            AiProvider::Openai,
            "secret",
            AiFunction::Voice,
        )
        .await
        .unwrap();
        let writing = list_models(
            &server.endpoints,
            AiProvider::Openai,
            "secret",
            AiFunction::Script,
        )
        .await
        .unwrap();

        assert_eq!(speech.len(), 1);
        assert_eq!(speech[0].id, "gpt-x-tts");
        assert_eq!(writing.len(), 1);
        assert_eq!(writing[0].id, "gpt-x");
        assert_eq!(
            server.requests()[0].headers["authorization"],
            "Bearer secret"
        );
    }

    #[tokio::test]
    async fn provider_errors_are_reported_without_the_key() {
        let server = TestServer::start(vec![Reply {
            status: StatusCode::UNAUTHORIZED,
            content_type: "application/json",
            body: json!({"error": {"message": "invalid x-api-key"}})
                .to_string()
                .into_bytes(),
        }])
        .await;

        let error = list_models(
            &server.endpoints,
            AiProvider::Anthropic,
            "top-secret-key",
            AiFunction::Script,
        )
        .await
        .unwrap_err();

        assert_eq!(
            error,
            AiError::Provider("anthropic answered 401: invalid x-api-key".to_string())
        );
        assert!(!error.to_string().contains("top-secret-key"));
    }

    #[tokio::test]
    async fn a_missing_key_is_reported_before_any_request() {
        let server = TestServer::start(vec![Reply::json(json!({}))]).await;

        let error = list_models(
            &server.endpoints,
            AiProvider::Openai,
            "",
            AiFunction::Script,
        )
        .await
        .unwrap_err();

        assert!(matches!(error, AiError::NotConfigured(_)));
        assert!(server.requests().is_empty());
    }

    #[test]
    fn long_provider_errors_are_shortened() {
        let message = error_message(&"x".repeat(1_000));

        assert_eq!(message.chars().count(), MAX_ERROR_LENGTH + 1);
    }
}
