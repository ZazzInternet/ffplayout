-- The AI service that generates video clips from a description.
ALTER TABLE config_ai
ADD COLUMN video_provider TEXT NOT NULL DEFAULT '';

ALTER TABLE config_ai
ADD COLUMN video_model TEXT NOT NULL DEFAULT '';
