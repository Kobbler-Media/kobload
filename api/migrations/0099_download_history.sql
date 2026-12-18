-- Timing and speed history for downloads (web-v2 Home, Downloads and the download story).
ALTER TABLE downloads
    ADD COLUMN started_at TIMESTAMPTZ,
    ADD COLUMN finished_at TIMESTAMPTZ,
    ADD COLUMN avg_rate_bps BIGINT,
    ADD COLUMN peak_rate_bps BIGINT,
    ADD COLUMN bytes_total BIGINT,
    ADD COLUMN provider_shares JSONB;

CREATE INDEX idx_downloads_finished_at ON downloads (finished_at DESC) WHERE finished_at IS NOT NULL;

-- One row per poller tick while a download is active; thinned to at most 120 when it ends.
CREATE TABLE download_samples (
    download_id UUID NOT NULL REFERENCES downloads(id) ON DELETE CASCADE,
    at TIMESTAMPTZ NOT NULL,
    bytes_done BIGINT NOT NULL,
    rate_bps BIGINT NOT NULL,
    PRIMARY KEY (download_id, at)
);

-- Whole-system throughput for the Home speed chart; kept 30 days.
CREATE TABLE throughput_minutes (
    minute TIMESTAMPTZ PRIMARY KEY,
    bytes BIGINT NOT NULL DEFAULT 0,
    active_seconds INTEGER NOT NULL DEFAULT 0,
    peak_rate_bps BIGINT NOT NULL DEFAULT 0
);

-- Per-day totals for the 14-day bars; kept forever.
CREATE TABLE throughput_days (
    day DATE PRIMARY KEY,
    bytes BIGINT NOT NULL DEFAULT 0,
    active_seconds INTEGER NOT NULL DEFAULT 0
);

-- The usenet engine's own traffic, downloads and streams apart: per minute for the speed
-- charts (30 days), per account and day for usage (forever). Streams never reach
-- throughput_*, which counts downloads from every downloader.
CREATE TABLE engine_traffic_minutes (
    minute TIMESTAMPTZ NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('download', 'stream', 'background')),
    bytes BIGINT NOT NULL DEFAULT 0,
    active_seconds INTEGER NOT NULL DEFAULT 0,
    peak_rate_bps BIGINT NOT NULL DEFAULT 0,
    PRIMARY KEY (minute, kind)
);

-- server_id is the engine's account key (usenet_servers.id); no FK so a removed account's
-- history stays.
CREATE TABLE engine_traffic_days (
    day DATE NOT NULL,
    server_id TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('download', 'stream', 'background')),
    bytes BIGINT NOT NULL DEFAULT 0,
    PRIMARY KEY (day, server_id, kind)
);

-- The engine reports totals since it started; the last ones seen turn them into increments.
CREATE TABLE engine_traffic_marks (
    server_id TEXT PRIMARY KEY,
    engine_started_at BIGINT NOT NULL,
    download_bytes BIGINT NOT NULL,
    stream_bytes BIGINT NOT NULL,
    background_bytes BIGINT NOT NULL,
    at TIMESTAMPTZ NOT NULL
);
