use axum::body::Body;
use axum::http::response::Builder;
use axum::http::{HeaderMap, Response, StatusCode, header};

use crate::range::{Span, span};

/// How a request for a file of `len` bytes is answered.
pub enum Head {
    /// Send `count` bytes from `start`. `ranged` when the client asked for a part.
    Serve {
        reply: Builder,
        start: u64,
        count: u64,
        ranged: bool,
    },
    Unsatisfiable(axum::http::Result<Response<Body>>),
}

pub fn head(headers: &HeaderMap, path: &str, len: u64) -> Head {
    let reply = Response::builder().header(header::ACCEPT_RANGES, "bytes");
    let range = headers.get(header::RANGE).and_then(|v| v.to_str().ok());
    let (start, count, ranged) = match span(range, len) {
        Span::Unsatisfiable => {
            return Head::Unsatisfiable(
                reply
                    .status(StatusCode::RANGE_NOT_SATISFIABLE)
                    .header(header::CONTENT_RANGE, format!("bytes */{len}"))
                    .body(Body::empty()),
            );
        }
        Span::Full => (0, len, false),
        Span::Partial { start, end } => (start, end - start + 1, true),
    };
    let content_type = mime_guess::from_path(path).first_or_octet_stream();
    let mut reply = reply
        .header(header::CONTENT_TYPE, content_type.as_ref())
        .header(header::CONTENT_LENGTH, count);
    if ranged {
        reply = reply.status(StatusCode::PARTIAL_CONTENT).header(
            header::CONTENT_RANGE,
            format!("bytes {start}-{}/{len}", start + count - 1),
        );
    }
    Head::Serve {
        reply,
        start,
        count,
        ranged,
    }
}
