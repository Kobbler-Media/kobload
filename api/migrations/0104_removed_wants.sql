-- When a want was last removed. Want requests wait in a queue, so one sent before the
-- removal can arrive after it, and would otherwise bring the pattern straight back.
CREATE TABLE removed_wants (
    source_system TEXT NOT NULL,
    source_id TEXT NOT NULL,
    removed_at TIMESTAMPTZ NOT NULL,
    PRIMARY KEY (source_system, source_id)
);
