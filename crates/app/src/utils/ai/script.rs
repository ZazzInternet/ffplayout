use serde::Deserialize;

use crate::db::models::{
    AiService, MIN_SCENE_SECONDS, SceneMotion, SceneTextPosition, SceneTextSize, SceneTransition,
    VideoScene,
};

use super::{AiEndpoints, AiError, ChatImage, chat::complete};

/// Words a narrator speaks per second at a calm pace, with room to breathe.
const WORDS_PER_SECOND: f64 = 2.2;
const MAX_SCENE_TEXT_CHARS: usize = 70;

const SYSTEM_PROMPT: &str = "\
You plan short videos that a TV channel shows between its programmes. Each video is a sequence \
of still pictures with a slow movement, a short text on screen and an optional narration.

You receive the pictures in order (picture 1, picture 2, …), a description written by the \
author, and the length of the video.

Rules:
- Write every text in the language of the description.
- Use only facts from the description or readable in the pictures. Never invent or change \
prices, dates, deadlines, phone numbers, addresses, product names or conditions. Copy them \
exactly as written.
- Use every picture at least once, in an order that tells the message well. A picture may be \
used again, for example the main offer at the end.
- Every scene lasts at least 2 seconds, and all scenes together last exactly the length of the \
video.
- Screen text is short: at most 60 characters, no line breaks. Leave it empty when the picture \
already shows the message in readable text; do not repeat what the picture says.
- Put the text where it does not cover the important part of the picture.
- Vary the movement of the pictures. Use \"none\" for pictures with a lot of small text.
- The narration is one continuous text for the whole video, natural to speak aloud, without \
stage directions, emoji or symbols a voice cannot read. Respect the word limit you are given.

Answer with one JSON object and nothing else:
{
  \"scenes\": [
    {
      \"image\": 1,
      \"seconds\": 5,
      \"text\": \"\",
      \"text_position\": \"top\" | \"center\" | \"bottom\",
      \"motion\": \"none\" | \"zoom_in\" | \"zoom_out\" | \"pan_left\" | \"pan_right\",
      \"transition\": \"cut\" | \"fade\" | \"slide\" | \"wipe\" | \"zoom\"
    }
  ],
  \"narration\": \"\"
}";

const TEXT_ONLY_PROMPT: &str = "\
You plan short videos that a TV channel shows between its programmes. The author supplies no \
pictures: each scene is a short text on screen over a background picture that is drawn \
afterwards from your description, with an optional narration.

You receive a description written by the author and the length of the video.

Rules:
- Write the screen texts and the narration in the language of the description.
- Use only facts from the description. Never invent or change prices, dates, deadlines, phone \
numbers, addresses, product names or conditions. Copy them exactly as written.
- Plan 3 to 6 scenes. Every scene lasts at least 3 seconds, and all scenes together last \
exactly the length of the video.
- Screen text carries the message: at most 70 characters per scene, no line breaks, one idea \
per scene. Put the most important fact, such as the price, in a scene of its own.
- \"background\" describes the picture behind the text, in English, in one sentence: a \
calm, uncluttered photograph or illustration that fits the message and leaves room for text. \
It must contain no text, letters, numbers, logos or brand names.
- The narration is one continuous text for the whole video, natural to speak aloud, without \
stage directions, emoji or symbols a voice cannot read. Respect the word limit you are given.

Answer with one JSON object and nothing else:
{
  \"scenes\": [
    {
      \"seconds\": 5,
      \"text\": \"\",
      \"background\": \"\",
      \"motion\": \"zoom_in\" | \"zoom_out\" | \"pan_left\" | \"pan_right\",
      \"transition\": \"cut\" | \"fade\" | \"slide\" | \"wipe\" | \"zoom\"
    }
  ],
  \"narration\": \"\"
}";

/// Most scenes of a video made from text alone; each one needs a picture.
const MAX_TEXT_ONLY_SCENES: usize = 6;
const MAX_BACKGROUND_CHARS: usize = 400;

/// What the script of a video is written from.
#[derive(Clone, Debug)]
pub struct ScriptRequest {
    pub name: String,
    pub briefing: String,
    /// Length of the video in seconds.
    pub seconds: f64,
    /// Paths of the pictures below the storage, in the order of `pictures`.
    /// Without pictures the script is written from the description alone.
    pub images: Vec<String>,
    /// The pictures as the model sees them.
    pub pictures: Vec<ChatImage>,
    /// Whether a narration is wanted.
    pub narration: bool,
    /// The script to improve, with what its author wants changed.
    pub revision: Option<ScriptRevision>,
}

#[derive(Clone, Debug)]
pub struct ScriptRevision {
    pub scenes: Vec<VideoScene>,
    pub narration: String,
    pub wish: String,
}

/// The scenes and the narration a model wrote.
#[derive(Clone, Debug, PartialEq)]
pub struct VideoScript {
    pub scenes: Vec<VideoScene>,
    pub narration: String,
    /// For a video without pictures: what to draw behind each scene, in the
    /// order of the scenes. An empty description asks for a plain backdrop.
    pub backgrounds: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct ScriptAnswer {
    #[serde(default)]
    scenes: Vec<SceneAnswer>,
    #[serde(default)]
    narration: String,
}

#[derive(Debug, Deserialize)]
struct SceneAnswer {
    #[serde(default)]
    image: usize,
    #[serde(default)]
    background: String,
    #[serde(default)]
    seconds: f64,
    #[serde(default)]
    text: String,
    #[serde(default)]
    text_position: Option<String>,
    #[serde(default)]
    motion: Option<String>,
    #[serde(default)]
    transition: Option<String>,
}

/// Lets a model write the script. An answer that cannot be used is asked for
/// once more before the error is reported.
pub async fn write_script(
    service: &AiService,
    endpoints: &AiEndpoints,
    request: &ScriptRequest,
) -> Result<VideoScript, AiError> {
    if request.images.len() != request.pictures.len() {
        return Err(AiError::NotConfigured(
            "every picture of the video must be readable".to_string(),
        ));
    }

    if request.images.is_empty() && request.briefing.trim().is_empty() {
        return Err(AiError::NotConfigured(
            "a video without pictures needs a description".to_string(),
        ));
    }

    let system = if request.images.is_empty() {
        TEXT_ONLY_PROMPT
    } else {
        SYSTEM_PROMPT
    };
    let question = question(request);
    let mut last_error = None;

    for _ in 0..2 {
        let answer = complete(service, endpoints, system, &question, &request.pictures).await?;

        match parse_script(&answer, request) {
            Ok(script) => return Ok(script),
            Err(error) => last_error = Some(error),
        }
    }

    Err(AiError::InvalidAnswer(format!(
        "the model did not return a usable script: {}",
        last_error.unwrap_or_default()
    )))
}

fn question(request: &ScriptRequest) -> String {
    let word_limit = (request.seconds * WORDS_PER_SECOND).floor() as u32;
    let narration = if request.narration {
        format!("Write a narration of at most {word_limit} words.")
    } else {
        "No narration is wanted: return an empty narration.".to_string()
    };
    let mut question = format!(
        "Title: {}\nLength of the video: {} seconds\nPictures: {}\n{narration}\n\n\
         Description by the author:\n{}\n",
        request.name,
        request.seconds,
        request.images.len(),
        request.briefing.trim()
    );

    if let Some(revision) = &request.revision {
        let scenes: Vec<String> = revision
            .scenes
            .iter()
            .map(|scene| {
                let image = request
                    .images
                    .iter()
                    .position(|image| image == &scene.image)
                    .map_or(0, |index| index + 1);

                format!(
                    "- picture {image}, {} seconds, text: \"{}\"",
                    scene.seconds, scene.text
                )
            })
            .collect();

        question.push_str(&format!(
            "\nThis is the current script:\n{}\nNarration: \"{}\"\n\n\
             The author asks for this change; keep everything else as it is:\n{}\n",
            scenes.join("\n"),
            revision.narration,
            revision.wish.trim()
        ));
    }

    question
}

/// Reads the script from the answer of a model and brings it into a form
/// that can be rendered.
fn parse_script(answer: &str, request: &ScriptRequest) -> Result<VideoScript, String> {
    // Models like to wrap JSON in a code fence or a sentence.
    let start = answer.find('{').ok_or("the answer contains no JSON")?;
    let end = answer.rfind('}').ok_or("the answer contains no JSON")?;

    if end < start {
        return Err("the answer contains no JSON".to_string());
    }

    let parsed: ScriptAnswer =
        serde_json::from_str(&answer[start..=end]).map_err(|error| error.to_string())?;
    let text_only = request.images.is_empty();
    let mut scenes = Vec::new();
    let mut backgrounds = Vec::new();

    for answer in &parsed.scenes {
        if text_only {
            if answer.text.trim().is_empty() || scenes.len() == MAX_TEXT_ONLY_SCENES {
                continue;
            }

            scenes.push(text_scene(answer));
            backgrounds.push(
                answer
                    .background
                    .trim()
                    .chars()
                    .take(MAX_BACKGROUND_CHARS)
                    .collect(),
            );
        } else if let Some(scene) = scene_from_answer(answer, &request.images) {
            scenes.push(scene);
        }
    }

    if scenes.is_empty() {
        return Err("the script has no usable scene".to_string());
    }

    fit_to_length(&mut scenes, request.seconds);

    let narration = if request.narration {
        parsed.narration.trim().to_string()
    } else {
        String::new()
    };

    Ok(VideoScript {
        scenes,
        narration,
        backgrounds,
    })
}

/// A scene of a video without pictures: its text is the message, so it is
/// large and in the middle. The picture is drawn afterwards.
fn text_scene(answer: &SceneAnswer) -> VideoScene {
    let placeholder = [String::new()];
    let mut scene = scene_from_answer(
        &SceneAnswer {
            image: 1,
            background: String::new(),
            seconds: answer.seconds,
            text: answer.text.clone(),
            text_position: None,
            motion: answer.motion.clone(),
            transition: answer.transition.clone(),
        },
        &placeholder,
    )
    .unwrap_or_default();

    scene.text_position = SceneTextPosition::Center;
    scene.text_size = SceneTextSize::Large;

    scene
}

const SHOTS_PROMPT: &str = "\
You plan a short video that a video generation model films as consecutive clips, which are \
then joined into one video. You receive a description written by the author, the number of \
clips and their length.

Rules:
- Follow the description faithfully. Add detail that helps the model film it, but no \
unrelated elements.
- Write one prompt per clip, in English: subject, action, setting, camera, lighting, style.
- The clips follow one another like one continuous scene. Repeat the full description of the \
main subject and of the setting in every prompt, so that they look the same in every clip, \
and let the action progress from clip to clip.
- No on-screen text, captions, subtitles, logos or brand names in any prompt.
- The narration is in the language of the description, one continuous text for the whole \
video, natural to speak aloud. Use only facts from the description; never invent prices, \
dates, phone numbers or conditions. Respect the word limit you are given.

Answer with one JSON object and nothing else:
{\"shots\": [\"\"], \"narration\": \"\"}";

const MAX_SHOT_CHARS: usize = 1_500;

/// What a video model is asked to film, clip by clip.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShotPlan {
    pub shots: Vec<String>,
    pub narration: String,
}

#[derive(Debug, Deserialize)]
struct ShotsAnswer {
    #[serde(default)]
    shots: Vec<String>,
    #[serde(default)]
    narration: String,
}

/// Lets a model turn a description into one prompt per clip and, when
/// wanted, a narration. An unusable answer is asked for once more.
pub async fn write_shots(
    service: &AiService,
    endpoints: &AiEndpoints,
    briefing: &str,
    clips: usize,
    seconds: f64,
    narration: bool,
) -> Result<ShotPlan, AiError> {
    let word_limit = (seconds * WORDS_PER_SECOND).floor() as u32;
    let wanted = if narration {
        format!("Write a narration of at most {word_limit} words.")
    } else {
        "No narration is wanted: return an empty narration.".to_string()
    };
    let question = format!(
        "Clips: {clips}\nLength of the whole video: {seconds} seconds\n{wanted}\n\n\
         Description by the author:\n{}\n",
        briefing.trim()
    );

    for _ in 0..2 {
        let answer = complete(service, endpoints, SHOTS_PROMPT, &question, &[]).await?;

        if let Some(plan) = parse_shots(&answer, clips, narration) {
            return Ok(plan);
        }
    }

    Err(AiError::InvalidAnswer(
        "the model did not return a usable plan for the clips".to_string(),
    ))
}

fn parse_shots(answer: &str, clips: usize, narration: bool) -> Option<ShotPlan> {
    let start = answer.find('{')?;
    let end = answer.rfind('}').filter(|end| *end > start)?;
    let parsed: ShotsAnswer = serde_json::from_str(&answer[start..=end]).ok()?;
    let mut shots: Vec<String> = parsed
        .shots
        .iter()
        .map(|shot| shot.trim().chars().take(MAX_SHOT_CHARS).collect::<String>())
        .filter(|shot| !shot.is_empty())
        .take(clips)
        .collect();
    let last = shots.last()?.clone();

    // A plan with too few shots lets its last one run on.
    shots.resize(clips, last);

    Some(ShotPlan {
        shots,
        narration: if narration {
            parsed.narration.trim().to_string()
        } else {
            String::new()
        },
    })
}

/// A script without an AI service, for a video without pictures: every
/// sentence of the description becomes a scene, and the description itself
/// is the narration.
pub fn plain_script(briefing: &str, seconds: f64, narration: bool) -> Result<VideoScript, AiError> {
    let sentences: Vec<&str> = briefing
        .split_inclusive(['.', '!', '?', '\n'])
        .map(str::trim)
        .filter(|sentence| sentence.chars().any(char::is_alphanumeric))
        .collect();

    if sentences.is_empty() {
        return Err(AiError::NotConfigured(
            "a video without pictures needs a description".to_string(),
        ));
    }

    // More sentences than scenes: the last scene takes the rest.
    let count = sentences.len().min(MAX_TEXT_ONLY_SCENES);
    let mut scenes = Vec::with_capacity(count);

    for index in 0..count {
        let text = if index + 1 == count {
            sentences[index..].join(" ")
        } else {
            sentences[index].to_string()
        };
        let text: String = text.trim_end_matches('.').chars().take(200).collect();

        scenes.push(VideoScene {
            // Longer texts stay on screen longer.
            seconds: 2.0 + text.chars().count() as f64 / 15.0,
            text,
            text_position: SceneTextPosition::Center,
            text_size: SceneTextSize::Large,
            motion: if index % 2 == 0 {
                SceneMotion::ZoomIn
            } else {
                SceneMotion::ZoomOut
            },
            ..VideoScene::default()
        });
    }

    fit_to_length(&mut scenes, seconds);

    Ok(VideoScript {
        backgrounds: vec![String::new(); scenes.len()],
        scenes,
        narration: if narration {
            briefing.split_whitespace().collect::<Vec<_>>().join(" ")
        } else {
            String::new()
        },
    })
}

fn scene_from_answer(scene: &SceneAnswer, images: &[String]) -> Option<VideoScene> {
    let image = images.get(scene.image.checked_sub(1)?)?.clone();
    let text: String = scene
        .text
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(MAX_SCENE_TEXT_CHARS)
        .collect();
    let seconds = if scene.seconds.is_finite() {
        scene.seconds.max(MIN_SCENE_SECONDS)
    } else {
        MIN_SCENE_SECONDS
    };

    Some(VideoScene {
        image,
        seconds,
        motion: match scene.motion.as_deref() {
            Some("none") => SceneMotion::None,
            Some("zoom_out") => SceneMotion::ZoomOut,
            Some("pan_left") => SceneMotion::PanLeft,
            Some("pan_right") => SceneMotion::PanRight,
            _ => SceneMotion::ZoomIn,
        },
        transition: match scene.transition.as_deref() {
            Some("cut") => SceneTransition::Cut,
            Some("slide") => SceneTransition::Slide,
            Some("wipe") => SceneTransition::Wipe,
            Some("zoom") => SceneTransition::Zoom,
            _ => SceneTransition::Fade,
        },
        text,
        text_position: match scene.text_position.as_deref() {
            Some("top") => SceneTextPosition::Top,
            Some("center") => SceneTextPosition::Center,
            _ => SceneTextPosition::Bottom,
        },
        text_size: SceneTextSize::Medium,
        ..VideoScene::default()
    })
}

/// Models are poor at arithmetic: the scenes rarely add up to the length that
/// was asked for. Their proportions are kept and the total is corrected.
fn fit_to_length(scenes: &mut [VideoScene], seconds: f64) {
    let total: f64 = scenes.iter().map(|scene| scene.seconds).sum();
    let factor = seconds / total;

    for scene in scenes.iter_mut() {
        scene.seconds = (scene.seconds * factor * 1000.0).round() / 1000.0;
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::{
        db::models::AiProvider,
        utils::ai::test_server::{Reply, TestServer},
    };

    fn request() -> ScriptRequest {
        let picture = ChatImage {
            media_type: "image/jpeg".to_string(),
            data: "QUJD".to_string(),
        };

        ScriptRequest {
            name: "Promoção da semana".to_string(),
            briefing: "500 Mega por R$ 79,90 até domingo.".to_string(),
            seconds: 30.0,
            images: vec!["a.png".to_string(), "b.png".to_string()],
            pictures: vec![picture.clone(), picture],
            narration: true,
            revision: None,
        }
    }

    fn service() -> AiService {
        AiService {
            provider: AiProvider::Anthropic,
            model: "model-1".to_string(),
            key: "secret".to_string(),
        }
    }

    fn anthropic_reply(text: &str) -> Reply {
        Reply::json(json!({"content": [{"type": "text", "text": text}]}))
    }

    const GOOD_ANSWER: &str = r#"Here is the script:
```json
{"scenes": [
  {"image": 1, "seconds": 4, "text": "500 Mega  por\nR$ 79,90", "text_position": "top", "motion": "pan_left", "transition": "cut"},
  {"image": 2, "seconds": 6, "text": "", "motion": "none"},
  {"image": 9, "seconds": 5, "text": "no such picture"}
], "narration": " Aproveite: 500 Mega por R$ 79,90 até domingo. "}
```"#;

    #[test]
    fn script_is_read_from_a_wrapped_answer_and_fitted_to_the_length() {
        let script = parse_script(GOOD_ANSWER, &request()).unwrap();

        assert_eq!(script.scenes.len(), 2);
        assert_eq!(script.scenes[0].image, "a.png");
        assert_eq!(script.scenes[0].text, "500 Mega por R$ 79,90");
        assert_eq!(script.scenes[0].text_position, SceneTextPosition::Top);
        assert_eq!(script.scenes[0].motion, SceneMotion::PanLeft);
        assert_eq!(script.scenes[0].transition, SceneTransition::Cut);
        assert_eq!(script.scenes[1].motion, SceneMotion::None);
        assert_eq!(script.scenes[1].transition, SceneTransition::Fade);
        // 4 s and 6 s keep their proportion within 30 s.
        assert_eq!(script.scenes[0].seconds, 12.0);
        assert_eq!(script.scenes[1].seconds, 18.0);
        assert_eq!(
            script.narration,
            "Aproveite: 500 Mega por R$ 79,90 até domingo."
        );
    }

    #[test]
    fn narration_is_dropped_when_none_is_wanted() {
        let mut request = request();

        request.narration = false;

        let script = parse_script(GOOD_ANSWER, &request).unwrap();

        assert!(script.narration.is_empty());
        assert!(question(&request).contains("No narration is wanted"));
    }

    #[test]
    fn unusable_answers_are_rejected() {
        assert!(parse_script("I cannot help with that.", &request()).is_err());
        assert!(parse_script("{\"scenes\": []}", &request()).is_err());
        assert!(parse_script("{\"scenes\": [{\"image\": 7}]}", &request()).is_err());
        assert!(parse_script("} {", &request()).is_err());
    }

    #[test]
    fn question_names_length_word_limit_and_the_wish_of_a_revision() {
        let mut request = request();

        request.revision = Some(ScriptRevision {
            scenes: vec![VideoScene {
                image: "b.png".to_string(),
                seconds: 30.0,
                text: "Só hoje".to_string(),
                ..VideoScene::default()
            }],
            narration: "Texto atual".to_string(),
            wish: "mais animado".to_string(),
        });

        let question = question(&request);

        assert!(question.contains("Length of the video: 30 seconds"));
        assert!(question.contains("at most 66 words"));
        assert!(question.contains("500 Mega por R$ 79,90 até domingo."));
        assert!(question.contains("- picture 2, 30 seconds, text: \"Só hoje\""));
        assert!(question.contains("mais animado"));
    }

    #[tokio::test]
    async fn an_unusable_answer_is_asked_for_once_more() {
        let server = TestServer::start(vec![
            anthropic_reply("Sorry, here is some prose."),
            anthropic_reply(GOOD_ANSWER),
        ])
        .await;

        let script = write_script(&service(), &server.endpoints, &request())
            .await
            .unwrap();
        let requests = server.requests();
        let body: Value = serde_json::from_str(&requests[0].body).unwrap();

        assert_eq!(script.scenes.len(), 2);
        assert_eq!(requests.len(), 2);
        // Both pictures and the question travel in one message.
        assert_eq!(body["messages"][0]["content"].as_array().unwrap().len(), 3);
    }

    #[tokio::test]
    async fn two_unusable_answers_are_an_error() {
        let server = TestServer::start(vec![anthropic_reply("no script")]).await;

        let error = write_script(&service(), &server.endpoints, &request())
            .await
            .unwrap_err();

        assert!(matches!(error, AiError::InvalidAnswer(_)));
        assert_eq!(server.requests().len(), 2);
    }

    const TEXT_ONLY_ANSWER: &str = r#"{"scenes": [
      {"seconds": 2, "text": "Promoção de Natal", "background": "a snowy street at night", "motion": "pan_left"},
      {"seconds": 2, "text": "", "background": "nothing to say"},
      {"seconds": 6, "text": "500 Mega por R$ 79,90", "background": ""}
    ], "narration": "Aproveite."}"#;

    fn text_only_request() -> ScriptRequest {
        let mut request = request();

        request.images.clear();
        request.pictures.clear();

        request
    }

    #[tokio::test]
    async fn without_pictures_the_script_describes_what_to_draw() {
        let server = TestServer::start(vec![anthropic_reply(TEXT_ONLY_ANSWER)]).await;

        let script = write_script(&service(), &server.endpoints, &text_only_request())
            .await
            .unwrap();
        let body: Value = serde_json::from_str(&server.requests()[0].body).unwrap();

        // The scene without text is dropped.
        assert_eq!(script.scenes.len(), 2);
        assert_eq!(
            script.backgrounds,
            vec!["a snowy street at night".to_string(), String::new()]
        );
        assert_eq!(script.scenes[0].image, "");
        assert_eq!(script.scenes[0].text_position, SceneTextPosition::Center);
        assert_eq!(script.scenes[0].text_size, SceneTextSize::Large);
        assert_eq!(script.scenes[0].motion, SceneMotion::PanLeft);
        assert_eq!(script.scenes[0].seconds, 7.5);
        assert_eq!(script.scenes[1].seconds, 22.5);
        assert!(body["system"].as_str().unwrap().contains("no pictures"));
        assert_eq!(body["messages"][0]["content"].as_array().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn without_pictures_a_description_is_needed() {
        let server = TestServer::start(vec![anthropic_reply(TEXT_ONLY_ANSWER)]).await;
        let mut request = text_only_request();

        request.briefing = "  ".to_string();

        assert!(
            write_script(&service(), &server.endpoints, &request)
                .await
                .is_err()
        );
        assert!(server.requests().is_empty());
    }

    #[tokio::test]
    async fn shots_are_planned_one_per_clip() {
        let server = TestServer::start(vec![
            anthropic_reply("no plan"),
            anthropic_reply(
                r#"{"shots": [" a monkey at a desk ", "", "the monkey points at a screen"], "narration": " Monitoramos sua rede. "}"#,
            ),
        ])
        .await;

        let plan = write_shots(
            &service(),
            &server.endpoints,
            "um macaco no NOC",
            4,
            30.0,
            true,
        )
        .await
        .unwrap();
        let body: Value = serde_json::from_str(&server.requests()[0].body).unwrap();

        assert_eq!(
            plan.shots,
            vec![
                "a monkey at a desk",
                "the monkey points at a screen",
                "the monkey points at a screen",
                "the monkey points at a screen"
            ]
        );
        assert_eq!(plan.narration, "Monitoramos sua rede.");
        assert_eq!(server.requests().len(), 2);
        assert!(
            body["messages"][0]["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("Clips: 4")
        );
        assert!(parse_shots(r#"{"shots": []}"#, 2, false).is_none());
        assert_eq!(
            parse_shots(r#"{"shots": ["a"], "narration": "x"}"#, 1, false)
                .unwrap()
                .narration,
            ""
        );
    }

    #[test]
    fn plain_script_makes_a_scene_of_every_sentence() {
        let script = plain_script(
            "Promoção de Natal! 500 Mega por R$ 79,90.\nInstalação grátis.",
            30.0,
            true,
        )
        .unwrap();
        let total: f64 = script.scenes.iter().map(|scene| scene.seconds).sum();

        assert_eq!(script.scenes.len(), 3);
        assert_eq!(script.scenes[0].text, "Promoção de Natal!");
        // The decimal comma of a price does not end a sentence.
        assert_eq!(script.scenes[1].text, "500 Mega por R$ 79,90");
        assert_eq!(script.scenes[2].text, "Instalação grátis");
        assert!((total - 30.0).abs() < 0.01);
        assert_eq!(script.backgrounds, vec![String::new(); 3]);
        assert_eq!(
            script.narration,
            "Promoção de Natal! 500 Mega por R$ 79,90. Instalação grátis."
        );
        assert!(
            plain_script("a. b. c. d. e. f. g. h.", 30.0, false)
                .unwrap()
                .scenes
                .len()
                == 6
        );
        assert!(plain_script(" ... ", 30.0, false).is_err());
    }
}
