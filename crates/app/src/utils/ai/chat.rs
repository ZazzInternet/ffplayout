use serde_json::{Value, json};

use crate::db::models::{AiProvider, AiService};

use super::{AI_CLIENT, AiEndpoints, AiError, authorized, send};

/// Room for the answer of an Anthropic model, including its reasoning.
const ANTHROPIC_MAX_TOKENS: u32 = 16_000;

/// A picture shown to a model.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatImage {
    pub media_type: String,
    /// The picture in base64.
    pub data: String,
}

/// Asks a model one question about some pictures and returns its text.
pub(super) async fn complete(
    service: &AiService,
    endpoints: &AiEndpoints,
    system: &str,
    question: &str,
    images: &[ChatImage],
) -> Result<String, AiError> {
    let (path, body) = match service.provider {
        AiProvider::Anthropic => (
            "messages",
            anthropic_body(service, system, question, images),
        ),
        AiProvider::Openai | AiProvider::Openrouter => (
            "chat/completions",
            openai_body(service, system, question, images),
        ),
    };
    let request = AI_CLIENT
        .post(endpoints.url(service.provider, path))
        .json(&body);
    let answer: Value = send(
        authorized(request, service.provider, &service.key),
        service.provider,
    )
    .await?
    .json()
    .await
    .map_err(|error| AiError::InvalidAnswer(format!("unreadable answer: {error}")))?;
    let text = match service.provider {
        AiProvider::Anthropic => anthropic_text(&answer),
        AiProvider::Openai | AiProvider::Openrouter => openai_text(&answer),
    };

    text.filter(|text| !text.trim().is_empty())
        .ok_or_else(|| AiError::InvalidAnswer("the model returned no text".to_string()))
}

fn anthropic_body(
    service: &AiService,
    system: &str,
    question: &str,
    images: &[ChatImage],
) -> Value {
    let mut content: Vec<Value> = images
        .iter()
        .map(|image| {
            json!({
                "type": "image",
                "source": {
                    "type": "base64",
                    "media_type": image.media_type,
                    "data": image.data,
                }
            })
        })
        .collect();

    content.push(json!({"type": "text", "text": question}));

    json!({
        "model": service.model,
        "max_tokens": ANTHROPIC_MAX_TOKENS,
        "system": system,
        "messages": [{"role": "user", "content": content}],
    })
}

fn openai_body(service: &AiService, system: &str, question: &str, images: &[ChatImage]) -> Value {
    let mut content = vec![json!({"type": "text", "text": question})];

    content.extend(images.iter().map(|image| {
        json!({
            "type": "image_url",
            "image_url": {
                "url": format!("data:{};base64,{}", image.media_type, image.data),
            }
        })
    }));

    json!({
        "model": service.model,
        "messages": [
            {"role": "system", "content": system},
            {"role": "user", "content": content},
        ],
    })
}

/// Joins the text blocks of an Anthropic answer; reasoning blocks are skipped.
fn anthropic_text(answer: &Value) -> Option<String> {
    let blocks = answer.get("content")?.as_array()?;
    let text: Vec<&str> = blocks
        .iter()
        .filter(|block| block.get("type").and_then(Value::as_str) == Some("text"))
        .filter_map(|block| block.get("text")?.as_str())
        .collect();

    Some(text.join("\n"))
}

fn openai_text(answer: &Value) -> Option<String> {
    let content = answer
        .get("choices")?
        .get(0)?
        .get("message")?
        .get("content")?;

    if let Some(text) = content.as_str() {
        return Some(text.to_string());
    }

    // Some models answer in parts, like the question was asked.
    let parts: Vec<&str> = content
        .as_array()?
        .iter()
        .filter_map(|part| part.get("text")?.as_str())
        .collect();

    Some(parts.join("\n"))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::utils::ai::test_server::{Reply, TestServer};

    fn service(provider: AiProvider) -> AiService {
        AiService {
            provider,
            model: "model-1".to_string(),
            key: "secret".to_string(),
        }
    }

    fn image() -> ChatImage {
        ChatImage {
            media_type: "image/jpeg".to_string(),
            data: "QUJD".to_string(),
        }
    }

    #[tokio::test]
    async fn anthropic_gets_pictures_as_blocks_and_reasoning_is_skipped() {
        let server = TestServer::start(vec![Reply::json(json!({
            "content": [
                {"type": "thinking", "thinking": "let me see"},
                {"type": "text", "text": "the answer"}
            ]
        }))])
        .await;

        let text = complete(
            &service(AiProvider::Anthropic),
            &server.endpoints,
            "system",
            "question",
            &[image()],
        )
        .await
        .unwrap();
        let request = &server.requests()[0];
        let body: Value = serde_json::from_str(&request.body).unwrap();

        assert_eq!(text, "the answer");
        assert_eq!(request.path, "/messages");
        assert_eq!(request.headers["anthropic-version"], "2023-06-01");
        assert_eq!(body["model"], "model-1");
        assert_eq!(body["system"], "system");
        assert_eq!(body["messages"][0]["content"][0]["source"]["data"], "QUJD");
        assert_eq!(body["messages"][0]["content"][1]["text"], "question");
    }

    #[tokio::test]
    async fn openrouter_gets_pictures_as_data_urls() {
        let server = TestServer::start(vec![Reply::json(json!({
            "choices": [{"message": {"content": "the answer"}}]
        }))])
        .await;

        let text = complete(
            &service(AiProvider::Openrouter),
            &server.endpoints,
            "system",
            "question",
            &[image()],
        )
        .await
        .unwrap();
        let request = &server.requests()[0];
        let body: Value = serde_json::from_str(&request.body).unwrap();

        assert_eq!(text, "the answer");
        assert_eq!(request.path, "/chat/completions");
        assert_eq!(request.headers["authorization"], "Bearer secret");
        assert_eq!(
            body["messages"][1]["content"][1]["image_url"]["url"],
            "data:image/jpeg;base64,QUJD"
        );
    }

    #[tokio::test]
    async fn an_empty_answer_is_an_error() {
        let server = TestServer::start(vec![Reply::json(json!({
            "choices": [{"message": {"content": "  "}}]
        }))])
        .await;

        let error = complete(
            &service(AiProvider::Openai),
            &server.endpoints,
            "system",
            "question",
            &[],
        )
        .await
        .unwrap_err();

        assert!(matches!(error, AiError::InvalidAnswer(_)));
    }
}
