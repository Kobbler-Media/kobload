use std::net::{Ipv4Addr, SocketAddr};
use std::process::ExitCode;
use std::sync::Arc;

use engine_kit::{init_logging, terminated};
use kobload_torrent::{AppState, ConfigPull, Engine, LibraryOptions, Settings, router};

#[tokio::main]
async fn main() -> ExitCode {
    init_logging();
    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!(%error, "kobload-torrent stopped");
            ExitCode::FAILURE
        }
    }
}

async fn run() -> Result<(), Box<dyn std::error::Error>> {
    let settings = Settings::from_env()?;
    let pull = ConfigPull::new(
        &settings.kobload_url,
        &settings.control_key,
        &settings.data_dir,
    );
    let options = LibraryOptions {
        data_dir: settings.data_dir,
        download_dir: settings.download_dir,
        free_space_floor: settings.free_space_floor,
        direct_port: settings.direct_port,
    };
    let engine = Arc::new(Engine::start(options, pull.stored().clone()).await?);
    let state = AppState::new(
        Arc::clone(&engine),
        &settings.control_key,
        &settings.stream_secret,
    );
    tokio::spawn(pull.run(Arc::clone(&engine), state.refresh()));
    tokio::spawn(Arc::clone(&engine).tend());
    let addr = SocketAddr::from((Ipv4Addr::UNSPECIFIED, settings.port));
    let listener = tokio::net::TcpListener::bind(addr).await?;
    tracing::info!(%addr, kobload = settings.kobload_url, "serving");
    tokio::select! {
        served = axum::serve(listener, router(state).into_make_service()).into_future() => served?,
        () = terminated() => tracing::info!("shutting down"),
    }
    engine.shutdown().await;
    Ok(())
}
