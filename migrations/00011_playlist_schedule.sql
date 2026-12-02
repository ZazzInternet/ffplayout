-- Prepared playlists of a channel and the calendar that puts them on air.
--
-- A playlist is content: a named list of clips that either loops or plays
-- once. At most one playlist per channel is the default, which is on air
-- whenever the calendar has nothing scheduled.
CREATE TABLE playlists (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    channel_id INTEGER NOT NULL REFERENCES channels (id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    color TEXT NOT NULL DEFAULT '#3b82f6',
    looped INTEGER NOT NULL DEFAULT 1 CHECK (looped IN (0, 1)),
    is_default INTEGER NOT NULL DEFAULT 0 CHECK (is_default IN (0, 1)),
    program TEXT NOT NULL DEFAULT '[]' CHECK (json_valid (program)),
    -- Changes with every stored edit, so a running playout notices it.
    revision INTEGER NOT NULL DEFAULT 1
);

CREATE INDEX playlists_channel ON playlists (channel_id);

CREATE UNIQUE INDEX playlists_default ON playlists (channel_id)
WHERE
    is_default = 1;

-- One calendar entry. `start_at` and `end_at` are wall-clock times of the
-- channel timezone (`YYYY-MM-DDTHH:MM:SS`), so 14:00 stays 14:00 for the
-- operator. An entry with `weekdays` repeats on those days (1 = Monday to
-- 7 = Sunday, as a JSON array) with the same length, until `repeat_until`.
CREATE TABLE playlist_schedule (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    channel_id INTEGER NOT NULL REFERENCES channels (id) ON DELETE CASCADE,
    playlist_id INTEGER NOT NULL REFERENCES playlists (id) ON DELETE CASCADE,
    start_at TEXT NOT NULL,
    end_at TEXT NOT NULL,
    weekdays TEXT NOT NULL DEFAULT '[]' CHECK (json_valid (weekdays)),
    repeat_until TEXT,
    -- 1: the clip on air is cut at the start and the end of the entry.
    -- 0: the change waits for the clip on air to finish.
    hard_cut INTEGER NOT NULL DEFAULT 1 CHECK (hard_cut IN (0, 1))
);

CREATE INDEX playlist_schedule_channel ON playlist_schedule (channel_id);

-- Channels whose playlist from before the calendar existed was taken over.
CREATE TABLE playlist_library_state (
    channel_id INTEGER PRIMARY KEY REFERENCES channels (id) ON DELETE CASCADE
);
