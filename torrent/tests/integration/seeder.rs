use std::net::{Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex};

use sha1::Digest as _;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::{TcpListener, TcpStream};

pub const PIECE: usize = 32 * 1024;

/// A torrent, and a peer on loopback that has all of it, metadata included.
pub struct Seeder {
    pub addr: SocketAddr,
    pub info_hash: String,
    pub torrent: Vec<u8>,
    pub files: Vec<(&'static str, Vec<u8>)>,
    /// Pieces asked for, in order, without repeats.
    pub asked: Arc<Mutex<Vec<usize>>>,
    pub connections: Arc<Mutex<usize>>,
}

struct Shared {
    hash: [u8; 20],
    info: Vec<u8>,
    data: Vec<u8>,
    asked: Arc<Mutex<Vec<usize>>>,
    serves: bool,
}

pub fn bytes(len: usize, seed: u8) -> Vec<u8> {
    (0..len)
        .map(|i| (i / 251) as u8 ^ (i as u8).wrapping_mul(31).wrapping_add(seed))
        .collect()
}

fn text(s: &str) -> String {
    format!("{}:{s}", s.len())
}

fn info_dict(name: &str, files: &[(&'static str, Vec<u8>)], private: bool) -> Vec<u8> {
    let list: String = files
        .iter()
        .map(|(path, data)| format!("d6:lengthi{}e4:pathl{}ee", data.len(), text(path)))
        .collect();
    let all: Vec<u8> = files.iter().flat_map(|f| f.1.clone()).collect();
    let hashes: Vec<u8> = all.chunks(PIECE).flat_map(sha1::Sha1::digest).collect();
    let mut info = format!(
        "d5:filesl{list}e4:name{}12:piece lengthi{PIECE}e6:pieces{}:",
        text(name),
        hashes.len()
    )
    .into_bytes();
    info.extend_from_slice(&hashes);
    if private {
        info.extend_from_slice(b"7:privatei1e");
    }
    info.push(b'e');
    info
}

impl Seeder {
    pub async fn new(files: Vec<(&'static str, Vec<u8>)>) -> Self {
        Self::start(files, false, true).await
    }

    /// Has a private torrent.
    pub async fn private(files: Vec<(&'static str, Vec<u8>)>) -> Self {
        Self::start(files, true, true).await
    }

    /// Hands out metadata but no pieces.
    pub async fn stingy(files: Vec<(&'static str, Vec<u8>)>) -> Self {
        Self::start(files, false, false).await
    }

    async fn start(files: Vec<(&'static str, Vec<u8>)>, private: bool, serves: bool) -> Self {
        let info = info_dict("Show.S01", &files, private);
        let hash: [u8; 20] = sha1::Sha1::digest(&info).into();
        let mut torrent = b"d4:info".to_vec();
        torrent.extend_from_slice(&info);
        torrent.push(b'e');
        let asked = Arc::<Mutex<Vec<usize>>>::default();
        let connections = Arc::<Mutex<usize>>::default();
        let shared = Arc::new(Shared {
            hash,
            info,
            data: files.iter().flat_map(|f| f.1.clone()).collect(),
            asked: Arc::clone(&asked),
            serves,
        });
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let addr = listener.local_addr().unwrap();
        let count = Arc::clone(&connections);
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                *count.lock().unwrap() += 1;
                tokio::spawn(serve(stream, Arc::clone(&shared)));
            }
        });
        Self {
            addr,
            info_hash: hash.iter().map(|b| format!("{b:02x}")).collect(),
            torrent,
            files,
            asked,
            connections,
        }
    }

    /// The torrent, naming `tracker`.
    pub fn torrent_at(&self, tracker: &str) -> Vec<u8> {
        let announce = format!("d8:announce{}", text(tracker));
        [announce.as_bytes(), &self.torrent[1..]].concat()
    }

    pub fn magnet(&self) -> String {
        format!("magnet:?xt=urn:btih:{}&x.pe={}", self.info_hash, self.addr)
    }
}

async fn send(stream: &mut TcpStream, id: u8, payload: &[&[u8]]) -> std::io::Result<()> {
    let len: usize = payload.iter().map(|p| p.len()).sum();
    let mut message = u32::try_from(len + 1).unwrap().to_be_bytes().to_vec();
    message.push(id);
    for part in payload {
        message.extend_from_slice(part);
    }
    stream.write_all(&message).await
}

async fn serve(mut stream: TcpStream, shared: Arc<Shared>) -> std::io::Result<()> {
    let mut hello = [0; 68];
    stream.read_exact(&mut hello).await?;
    hello[20..28].copy_from_slice(&[0, 0, 0, 0, 0, 0x10, 0, 0]);
    hello[28..48].copy_from_slice(&shared.hash);
    hello[48..].copy_from_slice(b"-TT0001-testseederxx");
    stream.write_all(&hello).await?;
    let offer = format!(
        "d1:md11:ut_metadatai3ee13:metadata_sizei{}ee",
        shared.info.len()
    );
    send(&mut stream, 20, &[&[0], offer.as_bytes()]).await?;
    let pieces = shared.data.len().div_ceil(PIECE);
    let mut bits = vec![0_u8; pieces.div_ceil(8)];
    for piece in 0..pieces {
        bits[piece / 8] |= 0x80 >> (piece % 8);
    }
    send(&mut stream, 5, &[&bits]).await?;
    if shared.serves {
        send(&mut stream, 1, &[]).await?;
    }
    loop {
        let len = stream.read_u32().await? as usize;
        let mut body = vec![0; len];
        stream.read_exact(&mut body).await?;
        match body.first() {
            Some(6) => {
                let field =
                    |at: usize| u32::from_be_bytes(body[at..at + 4].try_into().unwrap()) as usize;
                let (piece, begin, length) = (field(1), field(5), field(9));
                {
                    let mut asked = shared.asked.lock().unwrap();
                    if !asked.contains(&piece) {
                        asked.push(piece);
                    }
                }
                let start = piece * PIECE + begin;
                let block = &shared.data[start..start + length];
                send(&mut stream, 7, &[&body[1..9], block]).await?;
            }
            Some(20) if body[1] == 3 => {
                let request = String::from_utf8_lossy(&body[2..]).into_owned();
                let piece: usize = request
                    .split("5:piecei")
                    .nth(1)
                    .and_then(|r| r.split('e').next())
                    .unwrap()
                    .parse()
                    .unwrap();
                let part = shared.info.chunks(16 * 1024).nth(piece).unwrap();
                let head = format!(
                    "d8:msg_typei1e5:piecei{piece}e10:total_sizei{}ee",
                    shared.info.len()
                );
                // The id the engine asked to be answered with.
                send(&mut stream, 20, &[&[2], head.as_bytes(), part]).await?;
            }
            _ => {}
        }
    }
}
