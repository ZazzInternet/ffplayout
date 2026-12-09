-- The AI service that draws pictures for videos made from text alone.
ALTER TABLE config_ai
ADD COLUMN image_provider TEXT NOT NULL DEFAULT '';

ALTER TABLE config_ai
ADD COLUMN image_model TEXT NOT NULL DEFAULT '';
