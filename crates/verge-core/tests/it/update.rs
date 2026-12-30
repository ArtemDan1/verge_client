use std::cmp::Ordering;

use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use verge_core::update::{UpdateInfo, check_at, compare_versions, engine_version};

#[test]
fn versions_compare_by_parts() {
    for (a, b, expected) in [
        ("1.0.1", "1.0.0", Ordering::Greater),
        ("1.2.0", "1.1.9", Ordering::Greater),
        ("1.0.0", "1.0.1", Ordering::Less),
        // Ведущий v, суффикс +build и недостающие части не в счёт.
        ("v1.0.0", "1.0.0", Ordering::Equal),
        ("1.0.0+5", "1.0.0+9", Ordering::Equal),
        ("1.0", "1.0.0", Ordering::Equal),
        // Версии-даты новее старой нумерации и сравниваются по дате.
        ("v2026.11.3", "1.2.2", Ordering::Greater),
        ("2026.11.3", "2026.10.31", Ordering::Greater),
        ("2027.1.1", "2026.12.31", Ordering::Greater),
    ] {
        assert_eq!(compare_versions(a, b), expected, "{a} {b}");
    }
}

async fn github(status: &'static str, body: String) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/latest", listener.local_addr().unwrap());
    tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut buffer = [0; 2048];
        let _ = stream.read(&mut buffer).await;
        let head = format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
        let _ = stream.write_all(format!("{head}{body}").as_bytes()).await;
    });
    url
}

fn release(tag: &str, assets: &[&str]) -> String {
    let assets: Vec<_> = assets.iter().map(|name| json!({"name": name, "browser_download_url": "https://gh/x"})).collect();
    json!({"tag_name": tag, "html_url": "https://gh/rel", "assets": assets}).to_string()
}

async fn checked(body: String, current: &str, suffix: &str) -> Option<UpdateInfo> {
    check_at(&github("200 OK", body).await, current, suffix).await.unwrap()
}

#[tokio::test]
async fn newer_release_with_installer_is_offered() {
    let info = checked(release("v1.0.1", &["Verge-1.0.1.pkg"]), "1.0.0+1", ".pkg").await;
    assert_eq!(info, Some(UpdateInfo { version: "v1.0.1".into(), release_url: "https://gh/rel".into() }));
    // Имя ассета задаёт человек: важен только суффикс.
    let assets = ["Verge_1.1.0_macos.pkg", "Verge_1.1.0_windows_x64.EXE"];
    assert!(checked(release("1.1.0", &assets), "1.0.0", ".exe").await.is_some());
}

#[tokio::test]
async fn same_version_or_missing_installer_is_not_offered() {
    assert_eq!(checked(release("v1.0.0", &["a.pkg"]), "1.0.0+1", ".pkg").await, None);
    assert_eq!(checked(release("v2.0.0", &["notes.txt"]), "1.0.0", ".pkg").await, None);
}

#[tokio::test]
async fn no_releases_is_not_an_error_but_other_statuses_are() {
    assert_eq!(check_at(&github("404 Not Found", String::new()).await, "1.0.0", ".pkg").await.unwrap(), None);
    let error = check_at(&github("503 Unavailable", String::new()).await, "1.0.0", ".pkg").await.unwrap_err();
    assert_eq!(error.key, "updateCheckFailed");
}

#[test]
fn engine_version_is_a_word_of_the_first_line() {
    assert_eq!(engine_version("sing-box version 1.14.1\n\nEnvironment: go1.26", 2), "1.14.1");
    assert_eq!(engine_version("Xray 26.3.27 (Xray, Penetrates Everything.) d2758a0", 1), "26.3.27");
    assert_eq!(engine_version("", 1), "unknown");
}
