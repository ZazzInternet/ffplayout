//! Plans what a video model films: one description per clip, written by a
//! language model from what the author of the video asks for.

use serde::Deserialize;

use crate::db::models::AiService;

use super::{AiEndpoints, AiError, ChatImage, chat::complete};

/// Words a narrator speaks per second at a calm pace, with room to breathe.
const WORDS_PER_SECOND: f64 = 2.2;
const MAX_SHOT_CHARS: usize = 1_500;

const SHOT_RULES: &str = "\
- Follow what the author asks for faithfully. Add detail that helps the model film it, but no \
unrelated elements.
- Write every clip description in English: subject, action, setting, camera, lighting, style.
- The clips follow one another like one continuous scene. Repeat the full description of the \
main subject and of the setting in every description, so that they look the same in every \
clip, and let the action progress from clip to clip.
- When reference pictures are attached (picture 1, picture 2, …), the video model receives \
them too. Say in the descriptions how each is used, for example \"the logo from reference \
picture 1 is shown on the wall screen, unchanged\". Never redraw or alter a logo.
- Apart from what a reference picture shows, ask for no on-screen text, captions, subtitles \
or brand names; texts are added to the video afterwards.";

/// What a video model is asked to film, clip by clip.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShotPlan {
    pub shots: Vec<String>,
    pub narration: String,
}

/// One scene of a video that is being changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScenePlan {
    /// The existing scene with this index stays as it is.
    Keep(usize),
    /// A new clip is filmed from this description.
    Film(String),
}

#[derive(Debug, Deserialize)]
struct ShotsAnswer {
    #[serde(default)]
    shots: Vec<String>,
    #[serde(default)]
    narration: String,
}

#[derive(Debug, Deserialize)]
struct RevisionAnswer {
    #[serde(default)]
    scenes: Vec<RevisedScene>,
}

#[derive(Debug, Deserialize)]
struct RevisedScene {
    #[serde(default)]
    keep: Option<usize>,
    #[serde(default)]
    prompt: Option<String>,
}

/// The JSON object in the answer of a model, which likes to wrap it in a
/// code fence or a sentence.
fn json_part(answer: &str) -> Option<&str> {
    let start = answer.find('{')?;
    let end = answer.rfind('}').filter(|end| *end > start)?;

    Some(&answer[start..=end])
}

fn clean_shot(shot: &str) -> String {
    shot.trim().chars().take(MAX_SHOT_CHARS).collect()
}

/// Lets a model turn a description into one description per clip and, when
/// wanted, a narration. An unusable answer is asked for once more.
pub async fn write_shots(
    service: &AiService,
    endpoints: &AiEndpoints,
    briefing: &str,
    references: &[ChatImage],
    clips: usize,
    seconds: f64,
    narration: bool,
) -> Result<ShotPlan, AiError> {
    let system = format!(
        "You plan a short video that a video generation model films as consecutive clips, \
         which are then joined into one video. You receive what the author wants to see, the \
         number of clips and the length of the video.\n\nRules:\n{SHOT_RULES}\n\
         - The narration is in the language of the author, one continuous text for the whole \
         video, natural to speak aloud. Use only facts the author gave; never invent prices, \
         dates, phone numbers or conditions. Respect the word limit you are given.\n\n\
         Answer with one JSON object and nothing else:\n\
         {{\"shots\": [\"\"], \"narration\": \"\"}}"
    );
    let word_limit = (seconds * WORDS_PER_SECOND).floor() as u32;
    let wanted = if narration {
        format!("Write a narration of at most {word_limit} words.")
    } else {
        "No narration is wanted: return an empty narration.".to_string()
    };
    let question = format!(
        "Clips: {clips}\nLength of the whole video: {seconds} seconds\n\
         Reference pictures attached: {}\n{wanted}\n\nWhat the author wants to see:\n{}\n",
        references.len(),
        briefing.trim()
    );

    for _ in 0..2 {
        let answer = complete(service, endpoints, &system, &question, references).await?;

        if let Some(plan) = parse_shots(&answer, clips, narration) {
            return Ok(plan);
        }
    }

    Err(AiError::InvalidAnswer(
        "the model did not return a usable plan for the clips".to_string(),
    ))
}

fn parse_shots(answer: &str, clips: usize, narration: bool) -> Option<ShotPlan> {
    let parsed: ShotsAnswer = serde_json::from_str(json_part(answer)?).ok()?;
    let mut shots: Vec<String> = parsed
        .shots
        .iter()
        .map(|shot| clean_shot(shot))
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

/// Limits of a change to a video.
#[derive(Clone, Copy, Debug)]
pub struct RevisionLimits {
    /// Most clips that may be filmed anew.
    pub new_clips: usize,
    /// Most scenes of the changed video.
    pub scenes: usize,
}

/// Lets a model turn a wish of the author into a new list of scenes: which
/// scenes of the video stay and which clips are filmed anew. Scenes are only
/// filmed again when the wish calls for it, because every clip is paid for.
pub async fn revise_shots(
    service: &AiService,
    endpoints: &AiEndpoints,
    briefing: &str,
    scenes: &[String],
    wish: &str,
    references: &[ChatImage],
    limits: RevisionLimits,
) -> Result<Vec<ScenePlan>, AiError> {
    let system = format!(
        "You change a short video that a video generation model filmed as consecutive clips. \
         You receive what the author originally wanted, the description every clip was filmed \
         from, and what the author now wants changed.\n\nRules:\n\
         - Filming a clip costs money. Keep every clip the wish does not affect, with \
         {{\"keep\": n}} where n is the number of the clip. Film a new clip only where the wish \
         needs one, with {{\"prompt\": \"…\"}}.\n\
         - To change a clip, leave it out and put a new prompt in its place. To add a clip, \
         put a new prompt where it belongs. To remove a clip, leave it out. To reorder, list \
         the kept clips in the new order.\n\
         - At most {} new prompts and {} scenes in total.\n{SHOT_RULES}\n\n\
         Answer with one JSON object and nothing else, listing all scenes of the changed video \
         in order:\n{{\"scenes\": [{{\"keep\": 1}}, {{\"prompt\": \"\"}}]}}",
        limits.new_clips, limits.scenes
    );
    let listed: Vec<String> = scenes
        .iter()
        .enumerate()
        .map(|(index, scene)| format!("Clip {}: {scene}", index + 1))
        .collect();
    let question = format!(
        "What the author originally wanted to see:\n{}\n\nThe clips of the video:\n{}\n\n\
         Reference pictures attached: {}\n\nWhat the author wants changed:\n{}\n",
        briefing.trim(),
        listed.join("\n"),
        references.len(),
        wish.trim()
    );

    for _ in 0..2 {
        let answer = complete(service, endpoints, &system, &question, references).await?;

        if let Some(plan) = parse_revision(&answer, scenes.len(), limits) {
            return Ok(plan);
        }
    }

    Err(AiError::InvalidAnswer(
        "the model did not return a usable change of the video".to_string(),
    ))
}

fn parse_revision(answer: &str, existing: usize, limits: RevisionLimits) -> Option<Vec<ScenePlan>> {
    let parsed: RevisionAnswer = serde_json::from_str(json_part(answer)?).ok()?;
    let mut plan = Vec::new();
    let mut kept = vec![false; existing];
    let mut filmed = 0;

    for scene in parsed.scenes {
        let prompt = scene.prompt.as_deref().map(clean_shot).unwrap_or_default();

        if !prompt.is_empty() {
            filmed += 1;
            plan.push(ScenePlan::Film(prompt));

            continue;
        }

        // Clips are numbered from one; a clip is kept once.
        let index = scene
            .keep?
            .checked_sub(1)
            .filter(|index| *index < existing)?;

        if std::mem::replace(&mut kept[index], true) {
            return None;
        }

        plan.push(ScenePlan::Keep(index));
    }

    let usable = !plan.is_empty() && plan.len() <= limits.scenes && filmed <= limits.new_clips;

    usable.then_some(plan)
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::{
        db::models::AiProvider,
        utils::ai::test_server::{Reply, TestServer},
    };

    const LIMITS: RevisionLimits = RevisionLimits {
        new_clips: 2,
        scenes: 4,
    };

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

    fn reference() -> ChatImage {
        ChatImage {
            media_type: "image/png".to_string(),
            data: "QUJD".to_string(),
        }
    }

    #[tokio::test]
    async fn shots_are_planned_one_per_clip_with_the_references_in_view() {
        let server = TestServer::start(vec![
            anthropic_reply("no plan"),
            anthropic_reply(
                r#"```json
{"shots": [" a monkey at a desk ", "", "the monkey points at a screen"], "narration": " Monitoramos sua rede. "}
```"#,
            ),
        ])
        .await;

        let plan = write_shots(
            &service(),
            &server.endpoints,
            "um macaco no NOC",
            &[reference()],
            4,
            30.0,
            true,
        )
        .await
        .unwrap();
        let body: Value = serde_json::from_str(&server.requests()[0].body).unwrap();
        let content = body["messages"][0]["content"].as_array().unwrap();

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
        // The reference picture and the question travel together.
        assert_eq!(content.len(), 2);
        assert!(content[1]["text"].as_str().unwrap().contains("Clips: 4"));
        assert!(
            content[1]["text"]
                .as_str()
                .unwrap()
                .contains("at most 66 words")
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
    fn a_revision_keeps_clips_and_films_only_what_changed() {
        let plan = parse_revision(
            r#"{"scenes": [{"keep": 2}, {"prompt": " a wide shot of the room "}, {"keep": 1}]}"#,
            2,
            LIMITS,
        )
        .unwrap();

        assert_eq!(
            plan,
            vec![
                ScenePlan::Keep(1),
                ScenePlan::Film("a wide shot of the room".to_string()),
                ScenePlan::Keep(0)
            ]
        );
    }

    #[test]
    fn unusable_revisions_are_rejected() {
        for answer in [
            "I would rather not.",
            r#"{"scenes": []}"#,
            // No such clip.
            r#"{"scenes": [{"keep": 3}]}"#,
            r#"{"scenes": [{"keep": 0}]}"#,
            // A clip cannot be shown twice.
            r#"{"scenes": [{"keep": 1}, {"keep": 1}]}"#,
            // More new clips than allowed.
            r#"{"scenes": [{"prompt": "a"}, {"prompt": "b"}, {"prompt": "c"}]}"#,
            // More scenes than allowed.
            r#"{"scenes": [{"keep": 1}, {"keep": 2}, {"prompt": "a"}, {"prompt": "b"}, {"prompt": "c"}]}"#,
            r#"{"scenes": [{}]}"#,
        ] {
            assert!(parse_revision(answer, 2, LIMITS).is_none(), "{answer}");
        }
    }

    #[tokio::test]
    async fn a_wish_is_sent_with_the_clips_it_may_change() {
        let server = TestServer::start(vec![anthropic_reply(
            r#"{"scenes": [{"keep": 1}, {"prompt": "new"}]}"#,
        )])
        .await;

        let plan = revise_shots(
            &service(),
            &server.endpoints,
            "um macaco no NOC",
            &["a monkey at a desk".to_string()],
            "adicione uma cena final com o logo",
            &[],
            LIMITS,
        )
        .await
        .unwrap();
        let body: Value = serde_json::from_str(&server.requests()[0].body).unwrap();
        let question = body["messages"][0]["content"][0]["text"].as_str().unwrap();

        assert_eq!(plan.len(), 2);
        assert!(question.contains("Clip 1: a monkey at a desk"));
        assert!(question.contains("adicione uma cena final com o logo"));
        assert!(
            body["system"]
                .as_str()
                .unwrap()
                .contains("At most 2 new prompts")
        );
    }

    #[tokio::test]
    async fn two_unusable_answers_are_an_error() {
        let server = TestServer::start(vec![anthropic_reply("no")]).await;

        let error = revise_shots(
            &service(),
            &server.endpoints,
            "x",
            &["a".to_string()],
            "y",
            &[],
            LIMITS,
        )
        .await
        .unwrap_err();

        assert!(matches!(error, AiError::InvalidAnswer(_)));
        assert_eq!(server.requests().len(), 2);
    }
}
