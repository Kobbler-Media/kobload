-- The download app that takes a site's releases. NULL lets kobload pick.
ALTER TABLE indexer_sources
    ADD COLUMN download_client_id UUID REFERENCES download_clients(id) ON DELETE SET NULL;
