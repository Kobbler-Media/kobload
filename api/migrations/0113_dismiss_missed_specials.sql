-- Specials are no longer reported as missed; close the ones already open.
UPDATE review_items r SET status = 'dismissed', resolved_at = NOW()
FROM watch_patterns p
WHERE p.id = r.watch_pattern_id
  AND r.status = 'open'
  AND r.kind = 'missed'
  AND p.media_want->>'season' ~ '^\s*0+\s*$';
