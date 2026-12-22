use std::fmt::Write as _;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use kob_usenet::{Causes, Engine, Purpose};

use crate::metrics::family;

const FIRST_BYTE: &str = "kobload_usenet_stream_first_byte_seconds";
const WAITS: &str = "kobload_usenet_stream_wait_seconds_total";
const BOUNDS_MS: [u64; 10] = [50, 100, 200, 400, 800, 1200, 2000, 4000, 8000, 16000];

#[derive(Default)]
struct Histogram {
    buckets: [AtomicU64; BOUNDS_MS.len()],
    count: AtomicU64,
    micros: AtomicU64,
}

impl Histogram {
    fn record(&self, took: Duration) {
        for (bucket, bound) in self.buckets.iter().zip(BOUNDS_MS) {
            if took <= Duration::from_millis(bound) {
                bucket.fetch_add(1, Ordering::Relaxed);
            }
        }
        self.count.fetch_add(1, Ordering::Relaxed);
        let micros = u64::try_from(took.as_micros()).unwrap_or(u64::MAX);
        self.micros.fetch_add(micros, Ordering::Relaxed);
    }
}

/// From an HTTP read's request to its first bytes from the engine.
#[derive(Default)]
pub struct FirstBytes {
    play: Histogram,
    cache: Histogram,
}

impl FirstBytes {
    pub fn record(&self, purpose: Purpose, took: Duration) {
        match purpose {
            Purpose::Play => self.play.record(took),
            Purpose::Cache => self.cache.record(took),
            Purpose::Warm => {}
        }
    }
}

const fn by_cause(waits: &Causes) -> [(&'static str, u64); 10] {
    [
        ("budget", waits.budget),
        ("admission", waits.permit),
        ("connection", waits.connection),
        ("pipeline", waits.pipeline),
        ("provider", waits.latency),
        ("transfer", waits.transfer),
        ("decode", waits.decode),
        ("disk", waits.disk),
        ("shared", waits.shared),
        ("other", waits.other),
    ]
}

pub fn render_streams(out: &mut String, engine: &Engine, first: &FirstBytes) {
    family(
        out,
        FIRST_BYTE,
        "histogram",
        "One HTTP read, from its request to its first bytes from the engine.",
    );
    for (purpose, h) in [("play", &first.play), ("cache", &first.cache)] {
        for (bound, bucket) in BOUNDS_MS.iter().zip(&h.buckets) {
            let _ = writeln!(
                out,
                "{FIRST_BYTE}_bucket{{purpose=\"{purpose}\",le=\"{}\"}} {}",
                Duration::from_millis(*bound).as_secs_f64(),
                bucket.load(Ordering::Relaxed)
            );
        }
        let count = h.count.load(Ordering::Relaxed);
        let sum = Duration::from_micros(h.micros.load(Ordering::Relaxed)).as_secs_f64();
        let _ = writeln!(
            out,
            "{FIRST_BYTE}_bucket{{purpose=\"{purpose}\",le=\"+Inf\"}} {count}\n\
             {FIRST_BYTE}_sum{{purpose=\"{purpose}\"}} {sum}\n\
             {FIRST_BYTE}_count{{purpose=\"{purpose}\"}} {count}"
        );
    }
    family(
        out,
        WAITS,
        "counter",
        "Time the article requests of finished reads spent, by what they waited on.",
    );
    for (label, purpose) in [("play", Purpose::Play), ("cache", Purpose::Cache)] {
        for (cause, nanos) in by_cause(&engine.stream_waits(purpose)) {
            let _ = writeln!(
                out,
                "{WAITS}{{purpose=\"{label}\",cause=\"{cause}\"}} {}",
                Duration::from_nanos(nanos).as_secs_f64()
            );
        }
    }
}
