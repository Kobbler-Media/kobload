mod dates_test;
mod engine_test;
mod filters_test;
mod html_test;
mod parse_test;
mod session_test;
mod template_test;

use wiremock::{Match, Request};

/// Cookies go out in no fixed order.
struct CookieHolds(&'static str);

impl Match for CookieHolds {
    fn matches(&self, request: &Request) -> bool {
        request
            .headers
            .get("cookie")
            .and_then(|v| v.to_str().ok())
            .is_some_and(|cookies| cookies.split("; ").any(|c| c == self.0))
    }
}
