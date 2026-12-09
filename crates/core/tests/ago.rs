use soundpuff_core::{ago, ago_secs};

#[test]
fn ago_reads_api_times() {
    assert_eq!(ago("not a time"), "");
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
    assert_eq!(ago_secs(now - 2 * 3600), "2時間前");
    assert_eq!(ago("1970-01-01T00:00:00Z"), ago_secs(0));
}
