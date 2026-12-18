-- Repeat and upgrade links on the downloads list look up a download's want and release.
CREATE INDEX IF NOT EXISTS idx_watch_matches_download_id ON watch_matches (download_id) WHERE download_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS idx_watch_matches_replaces ON watch_matches ((release_data->>'replaces_download_id')) WHERE release_data ? 'replaces_download_id';
CREATE INDEX IF NOT EXISTS idx_download_events_type ON download_events (event_type, created_at DESC);
