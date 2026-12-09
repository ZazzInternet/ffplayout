## Video Generator

The video generator has an AI video model film a short video from a
description: "a monkey in a network operations centre, watching the network
on a wall of screens". The result is a normal media file of the channel. It
is added to playlists and scheduled like an uploaded video, and it plays for
as long as a playlist uses it.

Open **Media** in the web frontend and choose the tab **Video generator**.

### Describing the video

**Create video** asks for what the video shows:

- **Name**: also the name of the file.
- **What should the video show?**: the scene in plain words: who, where, what
  happens.
- **Reference pictures** (optional): up to four pictures, such as a logo, a
  banner or a product. The video model receives them with every clip. Say in
  the description how they are used, for example "our logo from picture 1 on
  the wall screen". Not every video model accepts reference pictures; one
  that does not rejects the order, which is not charged, and the page shows
  the answer of the provider.
- **Length**: the model films clips of a few seconds. A longer video is made
  of several clips, at most six at once. The page says how many clips the
  chosen length needs and about what they cost.
- **Sound**: an AI narration (with music, if wanted), an own recording, music
  only, or no sound. The clips themselves are filmed without sound. Music
  that was sent once is kept for the next videos of the channel.

With an AI service for the **script**, it plans the clips from the
description, with the reference pictures in view, and writes the narration.
Without one, every clip is ordered with the description as written, and the
narration text is typed in the studio.

Filming takes a few minutes per clip. Without reference pictures, and where
the model can start a clip from a picture, each clip starts from the last
picture of the one before, so they join without a jump.

### The narration

An AI voice speaks the narration text. Two settings decide how it sounds:

- **How the voice speaks** tells the model the language, the accent and the
  tone, for example "Speak in Brazilian Portuguese with a natural Brazilian
  accent". Many speech models are trained mostly on English and read other
  languages with a foreign accent unless they are told; this field is what
  corrects it. It is offered when the speech model follows instructions. When
  the provider lists the languages of the model and the language of the page
  is not among them, the page says so; another model then sounds better.
- **Speak with the voice of a recording** sends 10 to 30 seconds of a person
  speaking, and the model speaks the narration with that voice. It is offered
  when the speech model clones voices, which only some models reached through
  OpenRouter do. A recording is kept for the next videos of the channel, in
  `video-generator/voices/`. Copy only your own voice or one whose owner
  agreed; the page asks to confirm that for every new recording.

The narration is spoken again when its text, the voice, the style or the
recording changes.

### The studio

When the clips are filmed, the studio shows the video and its scenes, one per
clip. Here the video is changed and completed before it is used:

- **Texts** on a scene, their position, size and colour, the **order** of the
  scenes and **removing** a scene cost nothing. **Update the video** puts the
  video together again from the same clips. Texts are set by ffplayout, so a
  price or a phone number appears exactly as typed; video models do not write
  reliably, and a description should not ask for text in the picture.
- **Film again** on a scene films that one clip anew from a changed
  description.
- **Add a scene** films one more clip from a description and puts it at the
  end or before a scene.
- **Ask the AI for a change** takes a wish in plain words, such as "add a
  closing scene with the logo". The AI service for the script decides which
  scenes stay and which are filmed, and only those are filmed. It needs that
  service.
- **Film whole video again** in the first step replaces all scenes.

A video has at most twelve scenes. A clip that was removed or replaced was
paid for and cannot be brought back.

When filming fails halfway, for example because the provider rejects a clip,
the clips that were finished stay with the project, and the page shows the
reason the provider gave.

### Costs

Video models charge per second of video. The generator notes what the
provider charged for every clip:

- the studio shows the **cost of the video** so far, including clips that
  were replaced or removed, and the **cost of the month** for the channel;
- the list of videos shows the cost of each;
- before filming, the page shows about what the clips will cost, from the
  price list of the provider.

Where the provider names no cost for a clip, it is computed from the price
list. Amounts are in US dollars. The script and the narration are charged
separately by their providers and are not part of these amounts. The costs of
a month stay when a project is deleted.

### Where the video is stored

The video is written to `video-generator/<name>.mp4` in the storage of the
channel, in the picture size and frame rate of the channel and at its loudness
target. It appears in the file list of the media page.

To put it on air, add the file to a playlist in the player. For a campaign
with an end, schedule a playlist in the
[calendar](/docs/playlist_calendar.md).

Updating a video replaces its file in one step, so a playlist that uses it
plays the new version the next time the file starts.

The project of a video stays in the list of the generator, so it can be
changed and extended later. Deleting a project removes its clips, reference
pictures and narration, and asks what to do with the finished video: keep it
in the media files, or delete it as well. A playlist that uses a deleted file
misses it.

Every file in the file list of the media page, and the finished video in the
studio, can be downloaded to the computer. The
files of a project are stored in `video-generator/projects/<id>/`, the music
of the channel in `video-generator/music/`. Music placed in that folder with
the media browser is offered as well.

### Who can use it

Every user with access to a channel can create videos for it, and so spend
on the AI services. The services are set up by a global administrator.

### AI services

A global administrator sets them up under **System → AI services**. Each
function has its own provider and model:

| Function  | What it does                                               | Providers                     |
| --------- | ---------------------------------------------------------- | ----------------------------- |
| Video     | Films the clips                                            | OpenRouter                    |
| Script    | Plans the scenes, writes the narration, reads wishes       | Anthropic, OpenAI, OpenRouter |
| Narration | Speaks the narration text                                  | OpenAI, OpenRouter            |

Only **Video** is needed. The model of the script must accept images.
**List models** asks the provider for its models with the stored key.

The API keys are stored in the database of ffplayout, like the password of the
mail server. They are never sent to the browser; the page only shows whether a
key is stored. The keys, the projects and the costs are not part of
`--dump-config`/`--import-config`.

When someone films, the description and the reference pictures of the video
are sent to the provider of the video and, when one is set up, to the provider
of the script. When someone asks for a narration, its text is sent to the
provider of the narration. Nothing is sent before that.

### Rendering

A channel films or renders one video at a time. Putting a video together runs
on the server, by FFmpeg, with a lower priority than the playout, so a channel
that is on air keeps the processor it needs.

### API

See the video generator routes in the API documentation: `/api/video/{channel}`
for projects; `/api/video/{channel}/{id}/clips`, `/scene` and `/revise` for
filming; `/voice` and `/render` for the narration and the video; and
`/api/global/ai` for the AI services.
