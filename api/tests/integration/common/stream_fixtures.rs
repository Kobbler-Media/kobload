use kobload_api::services::stream::{KnownAvailability, RankCandidate, RankProvider};
use nats_jobs::types::{StreamFile, StreamOption, StreamSourceType};

pub async fn create_provider(pool: &sqlx::PgPool, provider_type: &str) -> RankProvider {
    // The throttle is per API key and process-wide, so a shared key would let one test's adds
    // hold back another's warming.
    let id = sqlx::query_scalar!(
        r#"INSERT INTO debrid_providers (name, provider_type, api_key)
           VALUES ('test', $1, gen_random_uuid()::text) RETURNING id"#,
        provider_type
    )
    .fetch_one(pool)
    .await
    .expect("create provider");
    RankProvider { id }
}

// Ingest refuses anything but a real info hash, and tests name theirs by any letter.
pub fn hash(c: char) -> String {
    if c.is_ascii_hexdigit() {
        return c.to_string().repeat(40);
    }
    format!("{:02x}", c as u32 & 0xff).repeat(20)
}

pub fn option(provider: &RankProvider, release_key: &str, title: &str, score: f64) -> StreamOption {
    StreamOption {
        id: format!("torrent_{release_key}_{}", provider.id),
        release_title: title.to_string(),
        size: 2_000_000_000,
        indexer: "torrentio".to_string(),
        release_key: Some(release_key.to_string()),
        nzb_ref: None,
        magnet_url: None,
        quality: None,
        total_score: score,
        match_score: score,
        quality_score: 0.0,
        debrid_provider: "real_debrid".to_string(),
        debrid_provider_id: provider.id,
        cached: false,
        source_type: StreamSourceType::Torrent,
        files: Vec::new(),
        publish_date: None,
        binge_group: None,
        playback: None,
        reported_bad: false,
        availability: None,
        group: None,
        audio_languages: Vec::new(),
        seeders: None,
        copy_of: None,
    }
}

pub fn usenet_option(
    provider: &RankProvider,
    guid: &str,
    title: &str,
    score: f64,
    publish_date: Option<&str>,
) -> StreamOption {
    let mut usenet = option(provider, guid, title, score);
    usenet.id = format!("usenet_{guid}_{}", provider.id);
    usenet.release_key = None;
    usenet.nzb_ref = Some(nats_jobs::NzbRef {
        indexer_id: "idx".to_string(),
        guid: guid.to_string(),
    });
    usenet.debrid_provider = "usenet".to_string();
    usenet.source_type = StreamSourceType::Usenet;
    usenet.publish_date = publish_date.map(str::to_string);
    usenet
}

pub fn with_file(mut option: StreamOption, file_id: i32) -> StreamOption {
    option.id = format!("{}_f{file_id}", option.id);
    option.files = vec![StreamFile {
        id: file_id,
        path: format!("E{file_id}.mkv"),
        size: 2_000_000_000,
    }];
    option
}

pub fn unknown(options: &[StreamOption]) -> Vec<RankCandidate> {
    options
        .iter()
        .cloned()
        .map(|option| RankCandidate {
            option,
            availability: KnownAvailability::Unknown,
        })
        .collect()
}
