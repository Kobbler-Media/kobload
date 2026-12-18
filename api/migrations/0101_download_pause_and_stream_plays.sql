-- Pause: pause_state is the user's choice for one download ('paused', or 'running' to keep
-- it going through a global pause); NULL follows the global pause in app_settings.
-- paused_at/paused_external_id record what the poller last applied at the client, so a
-- resubmitted job (new external id) is paused again.
ALTER TABLE downloads
    ADD COLUMN pause_state TEXT CHECK (pause_state IN ('paused', 'running')),
    ADD COLUMN paused_at TIMESTAMPTZ,
    ADD COLUMN paused_external_id TEXT;

-- Always-on record of plays, one row per title: repeat plays fold into it.
CREATE TABLE stream_plays (
    id UUID PRIMARY KEY,
    fold_key TEXT NOT NULL,
    title TEXT NOT NULL,
    kind TEXT NOT NULL,
    source TEXT NOT NULL CHECK (source IN ('debrid', 'usenet')),
    provider TEXT,
    quality TEXT,
    release_key TEXT,
    file_id INT,
    search_id UUID,
    options_ranked INT,
    options_tried INT NOT NULL DEFAULT 1,
    started_in_ms BIGINT,
    outcome TEXT NOT NULL CHECK (outcome IN ('starting', 'playing', 'played', 'failed')),
    reason TEXT,
    plays INT NOT NULL DEFAULT 1,
    played_at TIMESTAMPTZ[] NOT NULL,
    play_started_at TIMESTAMPTZ NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX stream_plays_recent_idx ON stream_plays (updated_at DESC, id DESC);
CREATE INDEX stream_plays_fold_idx ON stream_plays (fold_key, source);
CREATE INDEX stream_plays_release_idx ON stream_plays (release_key, updated_at DESC);

CREATE TABLE stream_play_steps (
    id UUID PRIMARY KEY,
    play_id UUID NOT NULL REFERENCES stream_plays (id) ON DELETE CASCADE,
    kind TEXT NOT NULL,
    at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    tone TEXT NOT NULL,
    title TEXT NOT NULL,
    body TEXT NOT NULL
);

CREATE INDEX stream_play_steps_play_idx ON stream_play_steps (play_id, at);

-- How fast the usenet engine served a play; debrid plays have no row (the provider serves
-- Kobbler directly). marks holds each engine stream's bytes sent at the last sample.
CREATE TABLE stream_play_speeds (
    play_id UUID PRIMARY KEY REFERENCES stream_plays (id) ON DELETE CASCADE,
    bytes BIGINT NOT NULL DEFAULT 0,
    active_seconds INTEGER NOT NULL DEFAULT 0,
    peak_rate_bps BIGINT NOT NULL DEFAULT 0,
    marks JSONB NOT NULL DEFAULT '{}',
    sampled_at TIMESTAMPTZ NOT NULL
);
