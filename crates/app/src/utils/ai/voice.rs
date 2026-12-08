use serde_json::{Value, json};

use crate::db::models::{AiProvider, AiService};

use super::{AI_CLIENT, AiEndpoints, AiError, authorized, send};

/// Voices of the OpenAI speech models. OpenAI offers no list to ask for.
pub const OPENAI_VOICES: [&str; 11] = [
    "alloy", "ash", "ballad", "coral", "echo", "fable", "nova", "onyx", "sage", "shimmer", "verse",
];

/// A narration of a few minutes stays far below this size.
const MAX_AUDIO_BYTES: usize = 30 * 1024 * 1024;
const MAX_NARRATION_CHARS: usize = 4_000;

/// Speaks a text and returns the audio as MP3.
pub async fn speak(
    service: &AiService,
    endpoints: &AiEndpoints,
    text: &str,
    voice: &str,
) -> Result<Vec<u8>, AiError> {
    let text = text.trim();

    if text.is_empty() {
        return Err(AiError::NotConfigured(
            "there is no narration text to speak".to_string(),
        ));
    }

    if text.chars().count() > MAX_NARRATION_CHARS {
        return Err(AiError::NotConfigured(format!(
            "the narration has more than {MAX_NARRATION_CHARS} characters"
        )));
    }

    if voice.trim().is_empty() {
        return Err(AiError::NotConfigured("choose a voice first".to_string()));
    }

    let body = json!({
        "model": service.model,
        "input": text,
        "voice": voice.trim(),
        "response_format": "mp3",
    });
    let request = AI_CLIENT
        .post(endpoints.url(service.provider, "audio/speech"))
        .json(&body);
    let audio = send(
        authorized(request, service.provider, &service.key),
        service.provider,
    )
    .await?
    .bytes()
    .await
    .map_err(|error| AiError::Provider(format!("the audio could not be received: {error}")))?;

    if audio.is_empty() || audio.len() > MAX_AUDIO_BYTES {
        return Err(AiError::InvalidAnswer(
            "the provider returned no usable audio".to_string(),
        ));
    }

    Ok(audio.to_vec())
}

/// The voices the configured speech model offers.
pub async fn list_voices(
    service: &AiService,
    endpoints: &AiEndpoints,
) -> Result<Vec<String>, AiError> {
    if service.provider != AiProvider::Openrouter {
        return Ok(OPENAI_VOICES.map(String::from).to_vec());
    }

    let request = AI_CLIENT.get(endpoints.url(
        service.provider,
        &format!("audio/speech/models/{}", service.model),
    ));
    let answer: Value = send(
        authorized(request, service.provider, &service.key),
        service.provider,
    )
    .await?
    .json()
    .await
    .map_err(|error| AiError::InvalidAnswer(format!("unreadable voice list: {error}")))?;
    let mut voices = Vec::new();

    collect_voices(&answer, &mut voices);
    voices.sort();

    Ok(voices)
}

/// Gathers the voice names of a speech model. They are listed once for the
/// model and once per endpoint that serves it; each name is kept once.
fn collect_voices(value: &Value, voices: &mut Vec<String>) {
    match value {
        Value::Object(fields) => {
            let listed = fields
                .get("supported_parameters")
                .and_then(|parameters| parameters.get("voice"))
                .and_then(|voice| voice.get("values"))
                .and_then(Value::as_array);

            for voice in listed.into_iter().flatten().filter_map(Value::as_str) {
                if !voices.iter().any(|known| known == voice) {
                    voices.push(voice.to_string());
                }
            }

            for field in fields.values() {
                collect_voices(field, voices);
            }
        }
        Value::Array(items) => {
            for item in items {
                collect_voices(item, voices);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use axum::http::StatusCode;
    use serde_json::json;

    use super::*;
    use crate::utils::ai::test_server::{Reply, TestServer};

    fn service(provider: AiProvider) -> AiService {
        AiService {
            provider,
            model: "openai/speech-1".to_string(),
            key: "secret".to_string(),
        }
    }

    fn audio_reply() -> Reply {
        Reply {
            status: StatusCode::OK,
            content_type: "audio/mpeg",
            body: b"ID3-audio".to_vec(),
        }
    }

    #[tokio::test]
    async fn text_is_sent_with_model_and_voice() {
        let server = TestServer::start(vec![audio_reply()]).await;

        let audio = speak(
            &service(AiProvider::Openrouter),
            &server.endpoints,
            " Aproveite a promoção. ",
            "coral",
        )
        .await
        .unwrap();
        let request = &server.requests()[0];
        let body: Value = serde_json::from_str(&request.body).unwrap();

        assert_eq!(audio, b"ID3-audio");
        assert_eq!(request.path, "/audio/speech");
        assert_eq!(request.headers["authorization"], "Bearer secret");
        assert_eq!(body["model"], "openai/speech-1");
        assert_eq!(body["input"], "Aproveite a promoção.");
        assert_eq!(body["voice"], "coral");
        assert_eq!(body["response_format"], "mp3");
    }

    #[tokio::test]
    async fn nothing_is_sent_without_text_or_voice() {
        let server = TestServer::start(vec![audio_reply()]).await;
        let service = service(AiProvider::Openai);

        assert!(
            speak(&service, &server.endpoints, "  ", "coral")
                .await
                .is_err()
        );
        assert!(speak(&service, &server.endpoints, "Olá", "").await.is_err());
        assert!(server.requests().is_empty());
    }

    #[tokio::test]
    async fn openrouter_voices_come_from_the_model() {
        let server = TestServer::start(vec![Reply::json(json!({
            "data": {
                "id": "openai/speech-1",
                "output_modalities": [{
                    "type": "speech",
                    "supported_parameters": {"voice": {"type": "enum", "values": ["alloy", "coral"]}}
                }],
                "endpoints": [{
                    "output_modalities": [{
                        "supported_parameters": {"voice": {"type": "enum", "values": ["coral", "nova"]}}
                    }]
                }]
            }
        }))])
        .await;

        let voices = list_voices(&service(AiProvider::Openrouter), &server.endpoints)
            .await
            .unwrap();

        assert_eq!(voices, vec!["alloy", "coral", "nova"]);
        assert_eq!(
            server.requests()[0].path,
            "/audio/speech/models/openai/speech-1"
        );
    }

    #[tokio::test]
    async fn openai_voices_are_known_without_a_request() {
        let server = TestServer::start(vec![audio_reply()]).await;

        let voices = list_voices(&service(AiProvider::Openai), &server.endpoints)
            .await
            .unwrap();

        assert!(voices.contains(&"coral".to_string()));
        assert!(server.requests().is_empty());
    }
}
