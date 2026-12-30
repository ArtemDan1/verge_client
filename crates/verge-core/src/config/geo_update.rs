//! Обновление geo-наборов: скачивание свежих `.srs` на место вшитых.

use std::fs;
use std::path::Path;
use std::time::Duration;

use super::geo;

/// Бинарный `.srs` sing-box начинается с этой сигнатуры.
const MAGIC: &[u8] = b"SRS";

#[derive(Debug, PartialEq, Eq)]
pub struct GeoUpdateResult {
    pub updated: usize,
    pub failed: Vec<String>,
}

/// По возможности через локальный прокси: прямой путь к
/// raw.githubusercontent.com в РФ блокируется.
pub async fn update_all(dir: &Path, proxy_port: Option<u16>) -> GeoUpdateResult {
    update_from(dir, proxy_port, geo::url).await
}

fn client(proxy_port: Option<u16>) -> reqwest::Result<reqwest::Client> {
    let builder = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(60));
    crate::probe::through(builder, proxy_port)
}

/// Скачивает один набор. Негодный ответ рабочий файл не перезаписывает.
async fn update_one(client: &reqwest::Client, url: String, file: &Path) -> Option<()> {
    let response = client.get(url).send().await.ok()?;
    if response.status().as_u16() != 200 {
        return None;
    }
    let bytes = response.bytes().await.ok()?;
    if !bytes.starts_with(MAGIC) {
        return None;
    }
    let tmp = file.with_extension("srs.tmp");
    fs::write(&tmp, bytes).ok()?;
    fs::rename(tmp, file).ok()
}

async fn update_from(dir: &Path, proxy_port: Option<u16>, url: impl Fn(&str) -> String) -> GeoUpdateResult {
    let mut result = GeoUpdateResult { updated: 0, failed: Vec::new() };
    let client = client(proxy_port).ok().filter(|_| fs::create_dir_all(dir).is_ok());
    for tag in geo::tags() {
        let done = match &client {
            Some(client) => update_one(client, url(tag), &dir.join(format!("{tag}.srs"))).await,
            None => None,
        };
        match done {
            Some(()) => result.updated += 1,
            None => result.failed.push(tag.to_string()),
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    use super::*;

    /// HTTP-сервер (он же прокси): отвечает `body` и запоминает первые строки.
    async fn serve(body: &'static [u8]) -> (u16, Arc<Mutex<Vec<String>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        tokio::spawn(async move {
            loop {
                let (mut stream, _) = listener.accept().await.unwrap();
                let log = log.clone();
                tokio::spawn(async move {
                    let mut buffer = [0; 2048];
                    let n = stream.read(&mut buffer).await.unwrap();
                    let request = String::from_utf8_lossy(&buffer[..n]).into_owned();
                    log.lock().unwrap().push(request.lines().next().unwrap_or_default().to_string());
                    let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                    let _ = stream.write_all(head.as_bytes()).await;
                    let _ = stream.write_all(body).await;
                });
            }
        });
        (port, seen)
    }

    #[tokio::test]
    async fn updates_every_set() {
        let dir = tempfile::tempdir().unwrap();
        let (port, _) = serve(b"SRS\x01new").await;
        let result = update_from(dir.path(), None, |tag| format!("http://127.0.0.1:{port}/{tag}.srs")).await;
        assert_eq!(result, GeoUpdateResult { updated: 16, failed: vec![] });
        assert_eq!(std::fs::read(dir.path().join("geosite-category-ru.srs")).unwrap(), b"SRS\x01new");
    }

    #[tokio::test]
    async fn response_without_srs_signature_keeps_old_file() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("geoip-ru.srs"), b"SRS old").unwrap();
        let (port, _) = serve(b"not-srs").await;
        let result = update_from(dir.path(), None, |tag| format!("http://127.0.0.1:{port}/{tag}.srs")).await;
        assert_eq!((result.updated, result.failed.len()), (0, 16));
        assert_eq!(std::fs::read(dir.path().join("geoip-ru.srs")).unwrap(), b"SRS old");
        assert!(!dir.path().join("geoip-ru.srs.tmp").exists());
    }

    #[tokio::test]
    async fn downloads_through_given_proxy() {
        let dir = tempfile::tempdir().unwrap();
        let (port, seen) = serve(b"SRS").await;
        let result = update_from(dir.path(), Some(port), |tag| format!("http://sets.invalid/{tag}.srs")).await;
        assert_eq!(result.updated, 16);
        assert!(seen.lock().unwrap()[0].starts_with("GET http://sets.invalid/"));
    }
}
