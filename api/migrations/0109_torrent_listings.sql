-- A torrent offered for streaming through Transmission. Its download_url carries the indexer's
-- login and never leaves kobload: clients see only the key.
CREATE TABLE torrent_listings (
    key TEXT PRIMARY KEY,
    indexer_source_id UUID REFERENCES indexer_sources(id) ON DELETE CASCADE,
    indexer TEXT NOT NULL,
    title TEXT NOT NULL,
    download_url TEXT NOT NULL,
    download_id UUID REFERENCES downloads(id) ON DELETE SET NULL,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX idx_torrent_listings_indexer_source_id ON torrent_listings(indexer_source_id);
CREATE INDEX idx_torrent_listings_download_id ON torrent_listings(download_id);
