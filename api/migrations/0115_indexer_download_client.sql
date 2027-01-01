-- The download app that takes a site's releases. NULL lets kobload pick.
ALTER TABLE indexer_sources
    ADD COLUMN download_client_id UUID REFERENCES download_clients(id) ON DELETE SET NULL,
    -- Whether the torrent engine fetches a private site's torrents without the VPN.
    ADD COLUMN skip_vpn BOOLEAN NOT NULL DEFAULT FALSE;
