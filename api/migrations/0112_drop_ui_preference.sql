-- There is one web UI again, so nobody has a choice of UI to remember.
UPDATE users SET preferences = preferences - 'ui' WHERE preferences ? 'ui';
