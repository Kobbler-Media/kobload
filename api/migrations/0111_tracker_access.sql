-- What a Torznab feed says its tracker is: 'public', 'private', or NULL when it hasn't said.
ALTER TABLE indexer_sources
    ADD COLUMN tracker_access TEXT CHECK (tracker_access IN ('public', 'private'));
