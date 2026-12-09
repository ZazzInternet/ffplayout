-- The video generator makes videos by AI only. Pictures are no longer drawn
-- for videos from text, so their service goes.
ALTER TABLE config_ai
DROP COLUMN image_provider;

ALTER TABLE config_ai
DROP COLUMN image_model;

-- A video is as long as its clips, which can be shorter than five seconds.
CREATE TABLE video_projects_new (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    channel_id INTEGER NOT NULL REFERENCES channels (id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    seconds REAL NOT NULL DEFAULT 16 CHECK (seconds BETWEEN 1 AND 600),
    -- What the video shows, in the words of its author.
    briefing TEXT NOT NULL DEFAULT '',
    -- Reference pictures, such as a logo, as paths below the storage.
    images TEXT NOT NULL DEFAULT '[]' CHECK (json_valid (images)),
    scenes TEXT NOT NULL DEFAULT '[]' CHECK (json_valid (scenes)),
    audio TEXT NOT NULL DEFAULT '{}' CHECK (json_valid (audio)),
    output TEXT NOT NULL DEFAULT '',
    updated_at TEXT NOT NULL DEFAULT (strftime ('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

INSERT INTO
    video_projects_new (id, channel_id, name, seconds, briefing, images, scenes, audio, output, updated_at)
SELECT
    id,
    channel_id,
    name,
    seconds,
    briefing,
    images,
    scenes,
    audio,
    output,
    updated_at
FROM
    video_projects;

DROP TABLE video_projects;

ALTER TABLE video_projects_new
RENAME TO video_projects;

CREATE INDEX video_projects_channel ON video_projects (channel_id);

-- What the AI services charged for the clips of videos. A row stays when its
-- project is deleted, so the totals of a month remain true.
CREATE TABLE video_costs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    channel_id INTEGER NOT NULL REFERENCES channels (id) ON DELETE CASCADE,
    project_id INTEGER NOT NULL,
    model TEXT NOT NULL,
    -- Seconds of video that were ordered.
    seconds REAL NOT NULL DEFAULT 0,
    -- US dollars.
    cost REAL NOT NULL DEFAULT 0,
    -- 1 when the provider named no cost and it was computed from its price list.
    estimated INTEGER NOT NULL DEFAULT 0 CHECK (estimated IN (0, 1)),
    created_at TEXT NOT NULL DEFAULT (strftime ('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

CREATE INDEX video_costs_channel ON video_costs (channel_id, created_at);
