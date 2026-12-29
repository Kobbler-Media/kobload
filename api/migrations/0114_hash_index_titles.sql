-- Two thirds of the hash index has no IMDb id, so those rows are found by name. Release groups'
-- tags and site addresses in front of a name are not part of it.
CREATE OR REPLACE FUNCTION hash_title_key(title TEXT) RETURNS TEXT
LANGUAGE sql IMMUTABLE PARALLEL SAFE AS $$
    SELECT COALESCE(
        NULLIF(regexp_replace(regexp_replace(lower(left(title, 200)),
            '^\s*((\[[^]]*\]|www[. ][^ .]+[. ][^ .]+)[\s-]*)+', ''), '[^[:alnum:]]+', '', 'g'), ''),
        regexp_replace(lower(left(title, 200)), '[^[:alnum:]]+', '', 'g'))
$$;

CREATE INDEX IF NOT EXISTS idx_hash_index_title_key
    ON torrent_hash_index (hash_title_key(parsed_title), season)
    WHERE imdb_id IS NULL;

-- Release pages already read for their hash, so a site's list is not walked again and again.
CREATE TABLE indexed_pages (
    url TEXT PRIMARY KEY,
    seen_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX idx_indexed_pages_seen_at ON indexed_pages (seen_at);
