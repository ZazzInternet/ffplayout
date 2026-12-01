-- Optional validity window of a live input, stored as RFC 3339 timestamps in
-- UTC. The listener only accepts a publisher inside this window.
ALTER TABLE config_live_input
ADD COLUMN valid_from TEXT;

ALTER TABLE config_live_input
ADD COLUMN valid_until TEXT;
