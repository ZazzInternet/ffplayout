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
const MAX_STYLE_CHARS: usize = 500;

/// What a speech model offers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VoiceModel {
    pub voices: Vec<String>,
    /// The model follows instructions on how to speak, such as an accent.
    pub style: bool,
    /// The model can speak with the voice of a recording.
    pub cloning: bool,
    /// Languages the provider documents for the model, as BCP 47 tags; empty
    /// when it names none.
    pub languages: Vec<String>,
}

/// How a narration is spoken.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Speech {
    pub text: String,
    /// Name of a voice of the model; may be empty when a sample is given.
    pub voice: String,
    /// Instructions on how to speak: language, accent, tone.
    pub style: String,
    /// A recording of the voice to speak with, as a data URL.
    pub sample: Option<String>,
}

/// Speaks a text and returns the audio as MP3. Only what the model offers is
/// asked of it.
pub async fn speak(
    service: &AiService,
    endpoints: &AiEndpoints,
    model: &VoiceModel,
    speech: &Speech,
) -> Result<Vec<u8>, AiError> {
    let text = speech.text.trim();
    let voice = speech.voice.trim();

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

    if speech.sample.is_some() && !model.cloning {
        return Err(AiError::NotConfigured(
            "the speech model cannot speak with the voice of a recording; an administrator can \
             choose one that clones voices"
                .to_string(),
        ));
    }

    if voice.is_empty() && speech.sample.is_none() {
        return Err(AiError::NotConfigured("choose a voice first".to_string()));
    }

    let mut body = json!({
        "model": service.model,
        "input": text,
        "response_format": "mp3",
    });

    if !voice.is_empty() {
        body["voice"] = json!(voice);
    }

    let style: String = speech.style.trim().chars().take(MAX_STYLE_CHARS).collect();

    if model.style && !style.is_empty() {
        body["instructions"] = json!(style);
    }

    if let Some(sample) = &speech.sample {
        body["input_references"] = json!([{
            "type": "input_audio",
            "input_audio": {"data": sample},
        }]);
    }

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

/// What the configured speech model offers.
pub async fn voice_model(
    service: &AiService,
    endpoints: &AiEndpoints,
) -> Result<VoiceModel, AiError> {
    if service.provider != AiProvider::Openrouter {
        return Ok(VoiceModel {
            voices: OPENAI_VOICES.map(String::from).to_vec(),
            // The first generation of OpenAI speech models takes no
            // instructions.
            style: !service.model.starts_with("tts-1"),
            cloning: false,
            languages: Vec::new(),
        });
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
    .map_err(|error| AiError::InvalidAnswer(format!("unreadable speech model: {error}")))?;
    let mut model = VoiceModel::default();

    read_model(&answer, &mut model);
    model.voices.sort();
    model.languages.sort();

    Ok(model)
}

fn add_once(list: &mut Vec<String>, value: &str) {
    if !list.iter().any(|known| known == value) {
        list.push(value.to_string());
    }
}

/// Gathers what a speech model offers. It is described once for the model
/// and once per endpoint that serves it; what any of them offers counts.
fn read_model(value: &Value, model: &mut VoiceModel) {
    match value {
        Value::Object(fields) => {
            if let Some(parameters) = fields.get("supported_parameters") {
                let voices = parameters
                    .get("voice")
                    .and_then(|voice| voice.get("values"))
                    .and_then(Value::as_array);

                for voice in voices.into_iter().flatten().filter_map(Value::as_str) {
                    add_once(&mut model.voices, voice);
                }

                model.style |= parameters.get("instructions").is_some();
            }

            let languages = fields.get("languages").and_then(Value::as_array);

            for language in languages.into_iter().flatten().filter_map(Value::as_str) {
                add_once(&mut model.languages, language);
            }

            // An audio input that takes references is a voice to clone.
            model.cloning |= fields.get("type").and_then(Value::as_str) == Some("audio")
                && fields
                    .get("supported_inputs")
                    .and_then(|inputs| inputs.get("references"))
                    .is_some();

            for field in fields.values() {
                read_model(field, model);
            }
        }
        Value::Array(items) => {
            for item in items {
                read_model(item, model);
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
            model: "maker/speech-1".to_string(),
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

    fn able() -> VoiceModel {
        VoiceModel {
            voices: vec!["coral".to_string()],
            style: true,
            cloning: true,
            languages: Vec::new(),
        }
    }

    fn speech() -> Speech {
        Speech {
            text: " Aproveite a promoção. ".to_string(),
            voice: "coral".to_string(),
            style: " Fale em português do Brasil. ".to_string(),
            sample: None,
        }
    }

    #[tokio::test]
    async fn text_is_sent_with_model_voice_and_style() {
        let server = TestServer::start(vec![audio_reply()]).await;

        let audio = speak(
            &service(AiProvider::Openrouter),
            &server.endpoints,
            &able(),
            &speech(),
        )
        .await
        .unwrap();
        let request = &server.requests()[0];
        let body: Value = serde_json::from_str(&request.body).unwrap();

        assert_eq!(audio, b"ID3-audio");
        assert_eq!(request.path, "/audio/speech");
        assert_eq!(request.headers["authorization"], "Bearer secret");
        assert_eq!(body["model"], "maker/speech-1");
        assert_eq!(body["input"], "Aproveite a promoção.");
        assert_eq!(body["voice"], "coral");
        assert_eq!(body["instructions"], "Fale em português do Brasil.");
        assert_eq!(body["response_format"], "mp3");
        assert!(body.get("input_references").is_none());
    }

    #[tokio::test]
    async fn a_model_is_only_asked_for_what_it_offers() {
        let server = TestServer::start(vec![audio_reply()]).await;
        let plain = VoiceModel {
            style: false,
            cloning: false,
            ..able()
        };
        let mut cloned = speech();

        cloned.sample = Some("data:audio/wav;base64,UklG".to_string());

        speak(
            &service(AiProvider::Openai),
            &server.endpoints,
            &plain,
            &speech(),
        )
        .await
        .unwrap();

        let body: Value = serde_json::from_str(&server.requests()[0].body).unwrap();
        let refused = speak(
            &service(AiProvider::Openai),
            &server.endpoints,
            &plain,
            &cloned,
        )
        .await;

        assert!(body.get("instructions").is_none());
        assert!(matches!(refused, Err(AiError::NotConfigured(_))));
        assert_eq!(server.requests().len(), 1);
    }

    #[tokio::test]
    async fn a_recording_is_sent_as_the_voice_to_speak_with() {
        let server = TestServer::start(vec![audio_reply()]).await;
        let mut cloned = speech();

        cloned.voice.clear();
        cloned.sample = Some("data:audio/wav;base64,UklG".to_string());

        speak(
            &service(AiProvider::Openrouter),
            &server.endpoints,
            &able(),
            &cloned,
        )
        .await
        .unwrap();

        let body: Value = serde_json::from_str(&server.requests()[0].body).unwrap();

        assert!(body.get("voice").is_none());
        assert_eq!(body["input_references"][0]["type"], "input_audio");
        assert_eq!(
            body["input_references"][0]["input_audio"]["data"],
            "data:audio/wav;base64,UklG"
        );
    }

    #[tokio::test]
    async fn nothing_is_sent_without_text_or_voice() {
        let server = TestServer::start(vec![audio_reply()]).await;
        let service = service(AiProvider::Openai);
        let mut silent = speech();
        let mut voiceless = speech();

        silent.text = "  ".to_string();
        voiceless.voice.clear();

        assert!(
            speak(&service, &server.endpoints, &able(), &silent)
                .await
                .is_err()
        );
        assert!(
            speak(&service, &server.endpoints, &able(), &voiceless)
                .await
                .is_err()
        );
        assert!(server.requests().is_empty());
    }

    #[tokio::test]
    async fn openrouter_tells_what_the_model_offers() {
        let server = TestServer::start(vec![Reply::json(json!({
            "data": {
                "id": "maker/speech-1",
                "input_modalities": [{"type": "text"}],
                "output_modalities": [{
                    "type": "speech",
                    "languages": ["pt-BR", "en"],
                    "supported_parameters": {"voice": {"type": "enum", "values": ["nova", "coral"]}}
                }],
                "endpoints": [{
                    "input_modalities": [
                        {"type": "text"},
                        {"type": "audio", "supported_inputs": {"references": {"max": 3}}}
                    ],
                    "output_modalities": [{
                        "languages": ["en"],
                        "supported_parameters": {
                            "instructions": {"type": "unknown"},
                            "voice": {"type": "enum", "values": ["coral", "alloy"]}
                        }
                    }]
                }]
            }
        }))])
        .await;

        let model = voice_model(&service(AiProvider::Openrouter), &server.endpoints)
            .await
            .unwrap();

        assert_eq!(model.voices, vec!["alloy", "coral", "nova"]);
        assert_eq!(model.languages, vec!["en", "pt-BR"]);
        assert!(model.style);
        assert!(model.cloning);
        assert_eq!(
            server.requests()[0].path,
            "/audio/speech/models/maker/speech-1"
        );
    }

    #[tokio::test]
    async fn openai_models_are_known_without_a_request() {
        let server = TestServer::start(vec![audio_reply()]).await;
        let mut first_generation = service(AiProvider::Openai);

        first_generation.model = "tts-1-hd".to_string();

        let model = voice_model(&service(AiProvider::Openai), &server.endpoints)
            .await
            .unwrap();
        let old = voice_model(&first_generation, &server.endpoints)
            .await
            .unwrap();

        assert!(model.voices.contains(&"coral".to_string()));
        assert!(model.style);
        assert!(!model.cloning);
        assert!(!old.style);
        assert!(server.requests().is_empty());
    }
}
