use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};

use crate::db::models::{AiProvider, AiService};

use super::{AI_CLIENT, AiEndpoints, AiError, authorized, send};

const MAX_IMAGE_BYTES: usize = 40 * 1024 * 1024;

/// Shape of a picture to draw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageShape {
    Landscape,
    Portrait,
    Square,
}

impl ImageShape {
    /// The shape closest to a video of the given size.
    pub fn of(width: u32, height: u32) -> Self {
        let ratio = f64::from(width) / f64::from(height.max(1));

        if ratio > 1.2 {
            Self::Landscape
        } else if ratio < 0.83 {
            Self::Portrait
        } else {
            Self::Square
        }
    }

    fn openai_size(self) -> &'static str {
        match self {
            Self::Landscape => "1536x1024",
            Self::Portrait => "1024x1536",
            Self::Square => "1024x1024",
        }
    }

    fn aspect_ratio(self) -> &'static str {
        match self {
            Self::Landscape => "16:9",
            Self::Portrait => "9:16",
            Self::Square => "1:1",
        }
    }
}

/// Lets a model draw a picture and returns the image file.
pub async fn draw_image(
    service: &AiService,
    endpoints: &AiEndpoints,
    prompt: &str,
    shape: ImageShape,
) -> Result<Vec<u8>, AiError> {
    let (path, body) = match service.provider {
        AiProvider::Openrouter => (
            "images",
            json!({
                "model": service.model,
                "prompt": prompt,
                "aspect_ratio": shape.aspect_ratio(),
                "response_format": "b64_json",
            }),
        ),
        AiProvider::Openai => (
            "images/generations",
            json!({
                "model": service.model,
                "prompt": prompt,
                "size": shape.openai_size(),
                "n": 1,
            }),
        ),
        AiProvider::Anthropic => {
            return Err(AiError::NotConfigured(
                "anthropic draws no pictures".to_string(),
            ));
        }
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
    let picture = answer
        .get("data")
        .and_then(|data| data.get(0))
        .ok_or_else(|| AiError::InvalidAnswer("the model returned no picture".to_string()))?;

    if let Some(encoded) = picture.get("b64_json").and_then(Value::as_str) {
        let bytes = STANDARD
            .decode(encoded)
            .map_err(|error| AiError::InvalidAnswer(format!("unreadable picture: {error}")))?;

        return checked(bytes);
    }

    let url = picture
        .get("url")
        .and_then(Value::as_str)
        .ok_or_else(|| AiError::InvalidAnswer("the model returned no picture".to_string()))?;

    // The link comes from the provider; only a secure web address is fetched,
    // and without the key.
    if !url.starts_with("https://") {
        return Err(AiError::InvalidAnswer(
            "the picture link of the provider is not usable".to_string(),
        ));
    }

    let bytes = AI_CLIENT
        .get(url)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|error| {
            AiError::Provider(format!(
                "the picture could not be fetched: {}",
                error.without_url()
            ))
        })?
        .bytes()
        .await
        .map_err(|error| {
            AiError::Provider(format!(
                "the picture could not be received: {}",
                error.without_url()
            ))
        })?;

    checked(bytes.to_vec())
}

fn checked(bytes: Vec<u8>) -> Result<Vec<u8>, AiError> {
    if bytes.is_empty() || bytes.len() > MAX_IMAGE_BYTES {
        return Err(AiError::InvalidAnswer(
            "the provider returned no usable picture".to_string(),
        ));
    }

    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::utils::ai::test_server::{Reply, TestServer};

    fn service(provider: AiProvider) -> AiService {
        AiService {
            provider,
            model: "image-1".to_string(),
            key: "secret".to_string(),
        }
    }

    #[test]
    fn shape_follows_the_video() {
        assert_eq!(ImageShape::of(1920, 1080), ImageShape::Landscape);
        assert_eq!(ImageShape::of(1080, 1920), ImageShape::Portrait);
        assert_eq!(ImageShape::of(1080, 1080), ImageShape::Square);
    }

    #[tokio::test]
    async fn openai_is_asked_for_a_size_and_answers_in_base64() {
        let server =
            TestServer::start(vec![Reply::json(json!({"data": [{"b64_json": "QUJD"}]}))]).await;

        let picture = draw_image(
            &service(AiProvider::Openai),
            &server.endpoints,
            "a snowy street",
            ImageShape::Landscape,
        )
        .await
        .unwrap();
        let request = &server.requests()[0];
        let body: Value = serde_json::from_str(&request.body).unwrap();

        assert_eq!(picture, b"ABC");
        assert_eq!(request.path, "/images/generations");
        assert_eq!(request.headers["authorization"], "Bearer secret");
        assert_eq!(body["size"], "1536x1024");
        assert_eq!(body["prompt"], "a snowy street");
        assert!(body.get("response_format").is_none());
    }

    #[tokio::test]
    async fn openrouter_is_asked_for_an_aspect_ratio() {
        let server =
            TestServer::start(vec![Reply::json(json!({"data": [{"b64_json": "QUJD"}]}))]).await;

        draw_image(
            &service(AiProvider::Openrouter),
            &server.endpoints,
            "fireworks",
            ImageShape::Portrait,
        )
        .await
        .unwrap();

        let request = &server.requests()[0];
        let body: Value = serde_json::from_str(&request.body).unwrap();

        assert_eq!(request.path, "/images");
        assert_eq!(body["aspect_ratio"], "9:16");
        assert_eq!(body["response_format"], "b64_json");
    }

    #[tokio::test]
    async fn answers_without_a_usable_picture_are_errors() {
        for answer in [
            json!({"data": []}),
            json!({"data": [{"b64_json": "not base64!"}]}),
            json!({"data": [{"url": "http://insecure.example/picture.png"}]}),
            json!({"data": [{"url": "file:///etc/passwd"}]}),
        ] {
            let server = TestServer::start(vec![Reply::json(answer)]).await;
            let result = draw_image(
                &service(AiProvider::Openai),
                &server.endpoints,
                "x",
                ImageShape::Square,
            )
            .await;

            assert!(matches!(result, Err(AiError::InvalidAnswer(_))));
        }
    }

    #[tokio::test]
    async fn anthropic_is_never_asked() {
        let server = TestServer::start(vec![Reply::json(json!({}))]).await;
        let result = draw_image(
            &service(AiProvider::Anthropic),
            &server.endpoints,
            "x",
            ImageShape::Square,
        )
        .await;

        assert!(result.is_err());
        assert!(server.requests().is_empty());
    }
}
