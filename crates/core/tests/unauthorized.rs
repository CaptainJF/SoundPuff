use soundpuff_core::api::is_unauthorized_text;

#[test]
fn a_refused_token_is_recognised() {
    assert!(is_unauthorized_text("HTTP 401 Unauthorized"));
    assert!(!is_unauthorized_text("HTTP 404 Not Found"));
    assert!(!is_unauthorized_text("error sending request: dns error"));
}
