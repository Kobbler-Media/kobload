ALTER TABLE stream_plays
    DROP CONSTRAINT stream_plays_source_check,
    ADD CONSTRAINT stream_plays_source_check CHECK (source IN ('debrid', 'usenet', 'torrent'));
