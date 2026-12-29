// Allow unused items in test utilities - not all tests use all helpers
#![allow(dead_code)]
#![allow(unused_imports)]
// Disable some clippy lints for test code
#![allow(clippy::collapsible_if)]
#![allow(clippy::expect_fun_call)]

pub mod client;
pub mod debrid_mock;
pub mod entry_points;
pub mod grab;
pub mod mocks;
pub mod provider_fakes;
pub mod resolve_fixture;
pub mod sab;
pub mod server;
pub mod sport;
pub mod stream_fixtures;
pub mod torrents;
pub mod transmission;
pub mod tv_watch;
pub mod usenet;
pub mod usenet_jobs;
pub mod video_host;

pub use client::*;
pub use mocks::*;
pub use server::*;
