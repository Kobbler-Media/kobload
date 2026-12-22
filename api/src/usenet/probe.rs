use std::sync::Arc;
use std::time::{Duration, Instant};

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{ClientConfig, DigitallySignedStruct, RootCertStore, SignatureScheme};
use tokio::io::{
    AsyncBufRead, AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader, Lines,
};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;

const TIMEOUT: Duration = Duration::from_secs(15);
// A busy group whose newest post is a full binary article on every provider we know.
const SPEED_GROUP: &str = "alt.binaries.test";
const SPEED_BUDGET: Duration = Duration::from_secs(10);
const SPEED_MAX_BYTES: u64 = 8 * 1024 * 1024;

pub struct ProbeTarget<'a> {
    pub host: &'a str,
    pub port: u16,
    pub tls: bool,
    pub verify_cert: bool,
    pub username: &'a str,
    pub password: &'a str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpeedSample {
    pub bytes: u64,
    pub elapsed: Duration,
}

impl SpeedSample {
    pub fn bytes_per_second(&self) -> u64 {
        let ms = self.elapsed.as_millis().max(1) as u64;
        self.bytes.saturating_mul(1000) / ms
    }
}

#[derive(Debug, Clone)]
pub struct ProbeReport {
    pub greeting: String,
    pub speed: Result<SpeedSample, String>,
}

// The reply reaches the admin UI, so it never echoes credentials.
pub async fn probe(target: &ProbeTarget<'_>) -> Result<String, String> {
    timed(target, run(target, false))
        .await
        .map(|report| format!("Logged in: {}", report.greeting))
}

/// Logs in, then times the download of one recent article so the check can say how fast
/// this account is. A failed timing never fails the login.
pub async fn probe_with_speed(target: &ProbeTarget<'_>) -> Result<ProbeReport, String> {
    timed(target, run(target, true)).await
}

async fn timed(
    target: &ProbeTarget<'_>,
    work: impl std::future::Future<Output = Result<ProbeReport, String>>,
) -> Result<ProbeReport, String> {
    tokio::time::timeout(TIMEOUT + SPEED_BUDGET, work)
        .await
        .unwrap_or_else(|_| {
            Err(format!(
                "No answer from {}:{} within {}s",
                target.host,
                target.port,
                TIMEOUT.as_secs()
            ))
        })
}

async fn run(target: &ProbeTarget<'_>, speed: bool) -> Result<ProbeReport, String> {
    let tcp = TcpStream::connect((target.host, target.port))
        .await
        .map_err(|e| format!("Could not connect to {}:{}: {e}", target.host, target.port))?;
    if !target.tls {
        return converse(tcp, target, speed).await;
    }
    let name = ServerName::try_from(target.host.to_string())
        .map_err(|_| format!("{} is not a valid TLS server name", target.host))?;
    let stream = TlsConnector::from(Arc::new(tls_config(target.verify_cert)?))
        .connect(name, tcp)
        .await
        .map_err(|e| format!("TLS handshake failed: {e}"))?;
    converse(stream, target, speed).await
}

async fn converse<S: AsyncRead + AsyncWrite + Unpin>(
    stream: S,
    target: &ProbeTarget<'_>,
    speed: bool,
) -> Result<ProbeReport, String> {
    let (read, mut write) = tokio::io::split(stream);
    let mut lines = BufReader::new(read).lines();
    let login = tokio::time::timeout(TIMEOUT, async {
        let greeting = reply(&mut lines).await?;
        if !greeting.starts_with("200") && !greeting.starts_with("201") {
            return Err(format!("Unexpected greeting: {greeting}"));
        }
        send(&mut write, &format!("AUTHINFO USER {}", target.username)).await?;
        let mut login = reply(&mut lines).await?;
        if login.starts_with("381") {
            send(&mut write, &format!("AUTHINFO PASS {}", target.password)).await?;
            login = reply(&mut lines).await?;
        }
        Ok((greeting, login))
    })
    .await
    .map_err(|_| {
        format!(
            "No answer from {}:{} within {}s",
            target.host,
            target.port,
            TIMEOUT.as_secs()
        )
    })??;
    let (greeting, login) = login;
    if !login.starts_with("281") {
        send(&mut write, "QUIT").await.ok();
        return Err(format!("Login refused: {}", login.trim()));
    }
    let greeting = greeting.get(4..).unwrap_or_default().trim().to_string();
    let speed = if speed {
        let mut reader = lines.into_inner();
        tokio::time::timeout(SPEED_BUDGET, sample_speed(&mut reader, &mut write))
            .await
            .unwrap_or_else(|_| Err("The test download took too long".to_string()))
    } else {
        Err("not measured".to_string())
    };
    send(&mut write, "QUIT").await.ok();
    Ok(ProbeReport { greeting, speed })
}

async fn sample_speed<R: AsyncBufRead + Unpin, W: AsyncWrite + Unpin>(
    reader: &mut R,
    write: &mut W,
) -> Result<SpeedSample, String> {
    send(write, &format!("GROUP {SPEED_GROUP}")).await?;
    let group = raw_line(reader).await?;
    let last = group
        .strip_prefix("211 ")
        .and_then(|rest| rest.split_whitespace().nth(2))
        .ok_or_else(|| format!("The server has no {SPEED_GROUP} to test with"))?
        .to_string();
    let started = Instant::now();
    send(write, &format!("BODY {last}")).await?;
    let status = raw_line(reader).await?;
    if !status.starts_with("222") {
        return Err(format!("The test article was refused: {}", status.trim()));
    }
    let mut bytes = 0u64;
    let mut line = Vec::new();
    loop {
        line.clear();
        let n = reader
            .read_until(b'\n', &mut line)
            .await
            .map_err(|e| format!("Connection lost: {e}"))?;
        if n == 0 {
            return Err("The server closed the connection".to_string());
        }
        if line == b".\r\n" || line == b".\n" {
            break;
        }
        bytes += n as u64;
        if bytes >= SPEED_MAX_BYTES {
            break;
        }
    }
    Ok(SpeedSample {
        bytes,
        elapsed: started.elapsed(),
    })
}

async fn raw_line<R: AsyncBufRead + Unpin>(reader: &mut R) -> Result<String, String> {
    let mut line = Vec::new();
    let n = reader
        .read_until(b'\n', &mut line)
        .await
        .map_err(|e| format!("Connection lost: {e}"))?;
    if n == 0 {
        return Err("The server closed the connection".to_string());
    }
    Ok(String::from_utf8_lossy(&line).trim_end().to_string())
}

async fn reply<R: AsyncBufRead + Unpin>(lines: &mut Lines<R>) -> Result<String, String> {
    lines
        .next_line()
        .await
        .map_err(|e| format!("Connection lost: {e}"))?
        .ok_or_else(|| "The server closed the connection".to_string())
}

async fn send<W: AsyncWrite + Unpin>(write: &mut W, line: &str) -> Result<(), String> {
    write
        .write_all(format!("{line}\r\n").as_bytes())
        .await
        .map_err(|e| format!("Connection lost: {e}"))
}

fn tls_config(verify_cert: bool) -> Result<ClientConfig, String> {
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let builder = ClientConfig::builder_with_provider(provider.clone())
        .with_safe_default_protocol_versions()
        .map_err(|e| e.to_string())?;
    let config = if verify_cert {
        let roots = RootCertStore {
            roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
        };
        builder.with_root_certificates(roots).with_no_client_auth()
    } else {
        builder
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(AnyCertificate(provider)))
            .with_no_client_auth()
    };
    Ok(config)
}

#[derive(Debug)]
struct AnyCertificate(Arc<rustls::crypto::CryptoProvider>);

impl ServerCertVerifier for AnyCertificate {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(
            message,
            cert,
            dss,
            &self.0.signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(
            message,
            cert,
            dss,
            &self.0.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}
