use verge_core::log::{LogEntry, LogLevel, LogOrigin};
use verge_core::message::Msg;

fn parse(raw: &str) -> LogEntry {
    LogEntry::parse(raw, LogOrigin::Singbox)
}

#[test]
fn parses_singbox_line_with_zone_date_time_and_level() {
    let e = parse("+0300 2026-07-25 12:34:56 INFO router: loaded rule-set geoip-ru");
    assert_eq!(e.level, LogLevel::Info);
    assert_eq!(e.time.as_deref(), Some("12:34:56"));
    assert_eq!(e.source.as_deref(), Some("router"));
    assert_eq!(e.message, "loaded rule-set geoip-ru");
}

#[test]
fn parses_line_without_date() {
    let e = parse("12:00:01 ERROR dns: lookup failed");
    assert_eq!(e.level, LogLevel::Error);
    assert_eq!(e.time.as_deref(), Some("12:00:01"));
    assert_eq!(e.source.as_deref(), Some("dns"));
    assert_eq!(e.message, "lookup failed");
}

#[test]
fn warning_becomes_warn() {
    assert_eq!(parse("2026-07-25 01:02:03 WARNING x: y").level, LogLevel::Warn);
}

#[test]
fn line_without_time_guesses_level_from_text() {
    let e = parse("tun start failed: helper unavailable\r");
    // Время подставит окно по моменту получения.
    assert_eq!(e.time, None);
    assert!(e.received > 0);
    assert_eq!(e.level, LogLevel::Error);
    assert_eq!(e.message, "tun start failed: helper unavailable");
}

#[test]
fn plain_message_is_info() {
    let e = parse("sing-box started");
    assert_eq!(e.level, LogLevel::Info);
    assert_eq!(e.source, None);
    assert_eq!(e.message, "sing-box started");
}

#[test]
fn app_message_keeps_key_and_takes_level_from_it() {
    let e = LogEntry::app(Msg::new("xrayFailedFallback"));
    assert_eq!((e.origin, e.level), (LogOrigin::App, LogLevel::Error));
    assert_eq!(e.msg, Some(Msg::new("xrayFailedFallback")));
    // Сырой текст: уровень по самому тексту, а не по имени ключа.
    let raw = LogEntry::app(Msg::new("rawError").arg("error", "all good"));
    assert_eq!(raw.level, LogLevel::Info);
}
