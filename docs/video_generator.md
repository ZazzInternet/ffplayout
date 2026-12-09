## Video Generator

The video generator turns pictures into a short video: an offer of the week, a
seasonal campaign, an announcement. The result is a normal media file of the
channel. It is added to playlists and scheduled like an uploaded video, and it
plays for as long as a playlist uses it.

Open **Media** in the web frontend and choose the tab **Video generator**.

### Creating a video

**Create video** asks for what the video shows:

- **Name**: also the name of the file.
- **Pictures**: **My own pictures** (JPG, PNG or WebP, dropped from the
  computer), **Text only**, or **Video by AI**. Own pictures are shown in their order; one
  whose shape differs from the video, for example an upright one, is shown
  complete on a blurred copy of itself. See below for videos from text alone
  and for videos filmed by an AI model.
- **What is the video about?**: the offer in plain words. Prices, dates and
  phone numbers are taken exactly from this text and from the pictures.
- **Length**: 15, 30 or 60 seconds, or any length from 5 seconds to 10 minutes.
- **Sound**: an AI narration (with music, if wanted), an own recording, music
  only, or no sound. Music that was sent once is kept for the next videos of
  the channel.

With an AI service for the script, the service looks at the pictures and the
description and writes the scenes: which picture is shown for how long, the
short text on it and the narration. Without one, every picture is shown for
the same time and the texts are written by hand in the next step.

### Videos from text alone

With **Text only** no picture is needed. The description is the message: the
script splits it into three to six scenes, each a short text in the middle of
the picture, and the narration speaks it.

- With an AI service for **pictures**, a background is drawn for every scene
  from a description the script writes. The backgrounds carry no text; the
  texts of the video are always set by ffplayout, so prices and dates appear
  exactly as written.
- Without one, every scene gets a coloured background.
- Without an AI service for the script, every sentence of the description
  becomes one scene, and the narration speaks the description as written.

Creating such a video again makes new backgrounds. Asking for a change in the
second step keeps them.

### Videos by AI

With **Video by AI** a video model films what the description says, for
example "a monkey in a network operations centre, watching the network on a
wall of screens". It needs the AI service for **video**.

- The model makes clips of a few seconds. A longer video is made of several
  clips, at most six; the page says how many the chosen length needs. Where
  the model can start a clip from a picture, each clip starts from the last
  picture of the one before, so they join without a jump.
- With an AI service for the script, it plans the clips from the description
  and, when wanted, writes the narration. Without one, every clip is ordered
  with the description as written.
- Filming takes a few minutes per clip, and every clip is charged by the
  provider per second of video. A clip that was ordered is not ordered twice.
- The clips carry no sound of their own; narration and music are added like
  in any other video. Texts are put on the clips in the second step and set
  by ffplayout. Video models do not write reliably, so a description should
  not ask for text in the picture.
- Changing a text, a time or the sound renders the video again from the same
  clips. Only **Create video again** films new clips.

The second step shows the finished video. Texts and times can be corrected
there, and **More options per scene** offers the position, size and colour of
a text, the movement of the picture and the transition. **Update the video**
renders it again. **Ask the AI for a change** takes a wish in plain words,
such as "shorter texts" or "start with the price".

A narration that is longer than the video is cut off at its end; the page says
so and offers to make the video longer.

### Where the video is stored

The video is written to `video-generator/<name>.mp4` in the storage of the
channel, in the picture size and frame rate of the channel and at its loudness
target. It appears in the file list of the media page.

To put it on air, add the file to a playlist in the player. For a campaign
with an end, schedule a playlist in the
[calendar](/docs/playlist_calendar.md).

Rendering a video again replaces its file in one step, so a playlist that
uses it plays the new version the next time the file starts.

The project of a video stays in the list of the generator, so it can be
changed and rendered again. Deleting a project removes its pictures and its
narration; the rendered video stays in the media files. The pictures of a
project are stored in `video-generator/projects/<id>/`, the music of the
channel in `video-generator/music/`. Music placed in that folder with the
media browser is offered as well.

### Who can use it

Every user with access to a channel can create videos for it. The AI services
are set up by a global administrator.

### AI services

A global administrator sets them up under **System → AI services**. Each
function has its own provider and model:

| Function  | What it does                                            | Providers                     |
| --------- | ------------------------------------------------------- | ----------------------------- |
| Script    | Looks at the pictures and writes scenes, texts, narration | Anthropic, OpenAI, OpenRouter |
| Narration | Speaks the narration text                               | OpenAI, OpenRouter            |
| Pictures  | Draws the backgrounds of videos made from text alone    | OpenAI, OpenRouter            |
| Video     | Films the clips of videos made by AI                    | OpenRouter                    |

The model of the script must accept images. **List models** asks the provider
for its models with the stored key.

The API keys are stored in the database of ffplayout, like the password of the
mail server. They are never sent to the browser; the page only shows whether a
key is stored. The keys are not part of `--dump-config`/`--import-config`.

When someone asks for a script, small copies of the pictures, the description
and the name of the video are sent to the provider of the script. When someone
asks for a narration, its text is sent to the provider of the narration. For
a video from text alone, the descriptions of its backgrounds are sent to the
provider of the pictures.
Nothing is sent before that. Each request is charged by the provider.

Every video is put together on the server by FFmpeg. Only **Video by AI**
has an AI service produce moving pictures; its description, and the last
picture of a clip for the next one, are sent to the provider of the video.

### Rendering

A channel renders one video at a time. The render runs with a lower priority
than the playout, so a channel that is on air keeps the processor it needs.
A video of 30 seconds in 1080p takes about one minute on a current server.

### API

See the video generator routes in the API documentation: `/api/video/{channel}`
for projects, `/api/video/{channel}/{id}/script`, `/clips`, `/voice` and `/render` for
the steps, and `/api/global/ai` for the AI services.
