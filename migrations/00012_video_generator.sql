-- Keys and models of the AI services the video generator uses. One row.
--
-- A function (script, voice) works when it has a provider, a model and the
-- key of that provider. The keys never leave the server.
CREATE TABLE config_ai (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    anthropic_key TEXT NOT NULL DEFAULT '',
    openai_key TEXT NOT NULL DEFAULT '',
    openrouter_key TEXT NOT NULL DEFAULT '',
    script_provider TEXT NOT NULL DEFAULT '',
    script_model TEXT NOT NULL DEFAULT '',
    voice_provider TEXT NOT NULL DEFAULT '',
    voice_model TEXT NOT NULL DEFAULT ''
);

INSERT INTO
    config_ai (id)
VALUES
    (1);

-- A video made from pictures, text and audio. Rendering it writes a normal
-- media file into the storage of the channel; the project stays, so the video
-- can be changed and rendered again.
CREATE TABLE video_projects (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    channel_id INTEGER NOT NULL REFERENCES channels (id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    -- Length of the video in seconds.
    seconds REAL NOT NULL DEFAULT 30 CHECK (seconds BETWEEN 5 AND 600),
    -- What the video is about, in the words of its author.
    briefing TEXT NOT NULL DEFAULT '',
    -- Pictures of the project as paths below the storage of the channel.
    images TEXT NOT NULL DEFAULT '[]' CHECK (json_valid (images)),
    scenes TEXT NOT NULL DEFAULT '[]' CHECK (json_valid (scenes)),
    audio TEXT NOT NULL DEFAULT '{}' CHECK (json_valid (audio)),
    -- Path of the rendered file below the storage; empty before a render.
    output TEXT NOT NULL DEFAULT '',
    updated_at TEXT NOT NULL DEFAULT (strftime ('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

CREATE INDEX video_projects_channel ON video_projects (channel_id);
