//! Новые версии из GitHub Releases и версии вшитых движков.

use std::cmp::Ordering;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use reqwest::Client;
use serde::Serialize;
use serde_json::Value;

use crate::message::Msg;

const LATEST: &str = "https://api.github.com/repos/ArtemDan1/verge_client/releases/latest";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub version: String,
    pub release_url: String,
    /// Установщик под эту ОС.
    pub asset_url: String,
}

/// Версии приложения — дата релиза ГГГГ.М.Д; старые 1.x меньше любой даты.
pub fn compare_versions(a: &str, b: &str) -> Ordering {
    let parse = |v: &str| -> Vec<u64> {
        let v = v.trim().trim_start_matches(['v', 'V']);
        let v = v.split('+').next().unwrap_or_default();
        v.split('.').map(|p| p.trim().parse().unwrap_or(0)).collect()
    };
    let (mut a, mut b) = (parse(a), parse(b));
    let len = a.len().max(b.len());
    a.resize(len, 0);
    b.resize(len, 0);
    a.cmp(&b)
}

pub async fn check(current: &str) -> Result<Option<UpdateInfo>, Msg> {
    // Имя ассета в релизе задаёт человек, поэтому смотрим только расширение.
    check_at(LATEST, current, if cfg!(windows) { ".exe" } else { ".pkg" }).await
}

pub async fn check_at(url: &str, current: &str, suffix: &str) -> Result<Option<UpdateInfo>, Msg> {
    let failed = |error: String| Msg::new("updateCheckFailed").arg("error", error);
    let builder = Client::builder().timeout(Duration::from_secs(20)).user_agent("verge");
    let client = crate::probe::through(builder, None).map_err(|e| failed(e.to_string()))?;
    let request = client.get(url).header("Accept", "application/vnd.github+json");
    let response = request.send().await.map_err(|e| failed(e.without_url().to_string()))?;
    // Нет опубликованных релизов — это не ошибка.
    match response.status().as_u16() {
        200 => {}
        404 => return Ok(None),
        status => return Err(failed(format!("GitHub API {status}"))),
    }
    let body = response.bytes().await.map_err(|e| failed(e.without_url().to_string()))?;
    let release: Value = serde_json::from_slice(&body).map_err(|e| failed(e.to_string()))?;
    let text = |key: &str| release[key].as_str().unwrap_or_default().to_string();
    let installer = release["assets"].as_array().into_iter().flatten().find_map(|a| {
        let fits = a["name"].as_str().is_some_and(|n| n.to_lowercase().ends_with(suffix));
        a["browser_download_url"].as_str().filter(|_| fits)
    });
    let version = text("tag_name");
    let newer = compare_versions(&version, current) == Ordering::Greater;
    let offered = installer.filter(|_| newer);
    Ok(offered.map(|asset| UpdateInfo { version, release_url: text("html_url"), asset_url: asset.into() }))
}

/// Качает установщик в `dir`; `progress` — проценты, каждый по разу.
pub async fn download(url: &str, dir: &Path, progress: impl Fn(u8)) -> Result<PathBuf, Msg> {
    let failed = |error: String| Msg::new("updateDownloadFailed").arg("error", error);
    let io = |e: std::io::Error| failed(e.to_string());
    let net = |e: reqwest::Error| failed(e.without_url().to_string());
    // Без общего срока: файл большой, а обрыв ловит срок на чтение.
    let builder = Client::builder()
        .connect_timeout(Duration::from_secs(20))
        .read_timeout(Duration::from_secs(30))
        .user_agent("verge");
    let client = crate::probe::through(builder, None).map_err(net)?;
    let mut response = client.get(url).send().await.map_err(net)?;
    if !response.status().is_success() {
        return Err(failed(format!("HTTP {}", response.status().as_u16())));
    }
    std::fs::create_dir_all(dir).map_err(io)?;
    let path = dir.join(if cfg!(windows) { "Verge-update-setup.exe" } else { "Verge-update.pkg" });
    let mut file = std::fs::File::create(&path).map_err(io)?;
    let total = response.content_length().unwrap_or(0);
    let (mut received, mut reported) = (0u64, None);
    while let Some(chunk) = response.chunk().await.map_err(net)? {
        file.write_all(&chunk).map_err(io)?;
        received += chunk.len() as u64;
        let percent = (total > 0).then(|| (received * 100 / total).min(100) as u8);
        if percent.is_some() && percent != reported {
            reported = percent;
            progress(percent.expect("проверено"));
        }
    }
    Ok(path)
}

/// Версия — это слово с номером `word` в первой строке вывода `<движок> version`.
pub fn engine_version(output: &str, word: usize) -> String {
    let first = output.lines().next().unwrap_or_default();
    first.split_whitespace().nth(word).unwrap_or("unknown").to_string()
}

/// Версии sing-box и Xray из каталога движков.
pub fn engine_versions(engines_dir: &Path) -> (String, String) {
    let version = |name: &str, word| {
        let path = engines_dir.join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
        engine_version(&crate::subscription::output(path, &["version"]), word)
    };
    (version("sing-box", 2), version("xray", 1))
}
