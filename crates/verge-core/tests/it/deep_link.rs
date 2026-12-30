use verge_core::deep_link::parse_verge_link;

fn parsed(raw: &str) -> Option<(String, String)> {
    parse_verge_link(raw).map(|r| (r.url, r.name))
}

fn pair(url: &str, name: &str) -> Option<(String, String)> {
    Some((url.into(), name.into()))
}

#[test]
fn import_link_carries_url_and_name() {
    assert_eq!(parsed("verge://import/https%3A%2F%2Fexample.com%2Fsub?name=Test"), pair("https://example.com/sub", "Test"));
    // Без имени — хост подписки.
    assert_eq!(parsed(" verge://import/https%3A%2F%2Fsub.example.com%2Fx "), pair("https://sub.example.com/x", "sub.example.com"));
    assert_eq!(parsed("verge://import/http%3A%2F%2Fexample.com%2Fs?name=%20"), pair("http://example.com/s", "example.com"));
}

#[test]
fn anything_else_is_dropped() {
    for raw in [
        "clash://import/https%3A%2F%2Fexample.com",
        "verge://open/https%3A%2F%2Fexample.com",
        "verge://import/ftp%3A%2F%2Fexample.com",
        "verge://import/file%3A%2F%2F%2Fetc%2Fpasswd",
        "verge://import/",
        "not a url",
    ] {
        assert_eq!(parsed(raw), None, "{raw}");
    }
}
