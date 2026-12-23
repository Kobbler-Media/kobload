-- Preferred size, as decimal gigabytes per hour of video. NULL means size doesn't matter.
ALTER TABLE quality_profiles
    ADD COLUMN target_gb_per_hour DOUBLE PRECISION CHECK (target_gb_per_hour > 0);
