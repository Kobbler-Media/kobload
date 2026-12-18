-- MatchedTarget::SceneEpisode's tvdb_season/tvdb_episode always held the want's
-- own (TMDB) numbering, and are want_season/want_episode on the wire now.
UPDATE downloads SET
    release_payload = jsonb_set(release_payload, '{matched_target}',
        (release_payload#>'{matched_target}') - 'tvdb_season' - 'tvdb_episode'
            || jsonb_build_object('want_season', release_payload#>'{matched_target}'->'tvdb_season',
                                  'want_episode', release_payload#>'{matched_target}'->'tvdb_episode'))
WHERE release_payload#>>'{matched_target,type}' = 'scene_episode'
  AND release_payload#>'{matched_target}' ? 'tvdb_episode';

UPDATE watch_matches SET
    release_data = jsonb_set(release_data, '{matched_target}',
        (release_data#>'{matched_target}') - 'tvdb_season' - 'tvdb_episode'
            || jsonb_build_object('want_season', release_data#>'{matched_target}'->'tvdb_season',
                                  'want_episode', release_data#>'{matched_target}'->'tvdb_episode'))
WHERE release_data#>>'{matched_target,type}' = 'scene_episode'
  AND release_data#>'{matched_target}' ? 'tvdb_episode';

UPDATE decision_log_releases SET
    release_data = jsonb_set(release_data, '{matched_target}',
        (release_data#>'{matched_target}') - 'tvdb_season' - 'tvdb_episode'
            || jsonb_build_object('want_season', release_data#>'{matched_target}'->'tvdb_season',
                                  'want_episode', release_data#>'{matched_target}'->'tvdb_episode'))
WHERE release_data#>>'{matched_target,type}' = 'scene_episode'
  AND release_data#>'{matched_target}' ? 'tvdb_episode';
