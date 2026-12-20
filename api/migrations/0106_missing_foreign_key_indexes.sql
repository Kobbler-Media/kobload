-- Deleting a row looks for rows that refer to it. With no index that reads the whole referring
-- table: for decision_log_releases, every release of the search log once per provider call that
-- the retention cleanup deletes.
CREATE INDEX idx_dlr_provider_call ON decision_log_releases (provider_call_id);
CREATE INDEX idx_dls_download ON decision_log_sessions (download_id);
CREATE INDEX idx_watch_directory_files_download ON watch_directory_files (download_id);
