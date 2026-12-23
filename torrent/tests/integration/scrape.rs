use torrent_proto::{EngineConfig, ScrapeRequest, ScrapeResponse, SwarmCounts};

use crate::support::Service;

/// A UDP tracker that knows 42 seeders and 3 leechers of anything.
async fn tracker() -> String {
    let socket = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let url = format!("udp://{}/announce", socket.local_addr().unwrap());
    tokio::spawn(async move {
        let mut buf = [0u8; 2048];
        loop {
            let (n, from) = socket.recv_from(&mut buf).await.unwrap();
            let mut reply = [&buf[8..12], &buf[12..16]].concat();
            if buf[11] == 0 {
                reply.extend([0; 8]);
            } else {
                for _ in buf[16..n].as_chunks::<20>().0 {
                    reply.extend([42u32, 0, 3].iter().flat_map(|v| v.to_be_bytes()));
                }
            }
            socket.send_to(&reply, from).await.unwrap();
        }
    });
    url
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn counts_seeders_on_the_configured_trackers() {
    let service = Service::with(EngineConfig {
        trackers: vec![tracker().await],
        ..EngineConfig::default()
    })
    .await;
    let known = "ab".repeat(20);
    let request = ScrapeRequest {
        info_hashes: vec![known.clone(), "not a hash".to_owned()],
        wait_ms: 1000,
    };
    let body = serde_json::to_string(&request).unwrap();
    let (_, reply) = service.control("POST", "/v1/scrape", &body).await;
    let counts: ScrapeResponse = serde_json::from_slice(&reply).unwrap();
    let expected = SwarmCounts {
        seeders: 42,
        leechers: 3,
    };
    assert_eq!(counts, [(known, expected)].into());
}
