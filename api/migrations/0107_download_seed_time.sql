-- How long a torrent must seed before kobload stops it: the indexer's rule at grab time, else the
-- client's. Cleared once the torrent has been stopped or is gone from the client.
ALTER TABLE downloads ADD COLUMN seed_time_minutes INTEGER;

CREATE INDEX idx_downloads_seed_time ON downloads (download_client_id, external_id)
    WHERE seed_time_minutes IS NOT NULL;
