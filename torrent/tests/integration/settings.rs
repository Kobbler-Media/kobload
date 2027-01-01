use std::collections::HashMap;

use kobload_torrent::{Settings, SettingsError};

const CONTROL: &str = "c0ntrol-key-c0ntrol-key-c0ntrol-key";
const STREAM: &str = "stream-secret-stream-secret-stream";

fn settings(vars: &[(&str, &str)]) -> Result<Settings, SettingsError> {
    let mut env = HashMap::from([
        ("KOBLOAD_URL", "http://api:7080"),
        ("TORRENT_CONTROL_KEY", CONTROL),
        ("TORRENT_STREAM_SECRET", STREAM),
    ]);
    env.extend(vars.iter().copied());
    Settings::from_lookup(|name| env.get(name).map(|v| (*v).to_owned()))
}

#[test]
fn defaults_and_overrides() {
    let default = settings(&[]).unwrap();
    assert_eq!(default.port, 7091);
    assert_eq!(default.free_space_floor, 20 << 30);
    assert_eq!(default.direct_port, 51414);
    let set = settings(&[
        ("TORRENT_PORT", "8000"),
        ("TORRENT_DOWNLOAD_DIR", "/mnt/download/streams"),
        ("TORRENT_FREE_SPACE_FLOOR_GB", "5"),
        ("TORRENT_DIRECT_PORT", "6000"),
    ])
    .unwrap();
    assert_eq!(set.port, 8000);
    assert_eq!(set.download_dir.to_str(), Some("/mnt/download/streams"));
    assert_eq!(set.free_space_floor, 5 << 30);
    assert_eq!(set.direct_port, 6000);
}

#[test]
fn refuses_missing_weak_shared_and_malformed_values() {
    for vars in [
        [("KOBLOAD_URL", "")],
        [("TORRENT_CONTROL_KEY", "short")],
        [("TORRENT_STREAM_SECRET", CONTROL)],
        [("TORRENT_PORT", "99999")],
        [("TORRENT_DIRECT_PORT", "99999")],
        [("TORRENT_DOWNLOAD_DIR", "relative")],
        [("TORRENT_FREE_SPACE_FLOOR_GB", "lots")],
    ] {
        assert!(settings(&vars).is_err(), "{vars:?}");
    }
}
