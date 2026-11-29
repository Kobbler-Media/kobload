-- ref_key is a digest of the primary key, so it is unique without an index saying so. As a
-- second unique index it broke concurrent upserts: ON CONFLICT arbitrates only on the index
-- it names, and the other one raised instead.
DROP INDEX idx_usenet_releases_ref_key;
CREATE INDEX idx_usenet_releases_ref_key ON usenet_releases(ref_key);
