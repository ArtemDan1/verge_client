//! `verge://import/<url-encoded ссылка подписки>?name=<имя>`.

use percent_encoding::percent_decode_str;
use serde::Serialize;
use url::Url;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ImportRequest {
    pub url: String,
    pub name: String,
}

/// Ссылку присылает кто угодно: всё, кроме импорта http(s), отбрасывается.
pub fn parse_verge_link(raw: &str) -> Option<ImportRequest> {
    let link = Url::parse(raw.trim()).ok()?;
    if link.scheme() != "verge" || link.host_str() != Some("import") {
        return None;
    }
    let path = link.path();
    let encoded = path.strip_prefix('/').unwrap_or(path);
    let url = percent_decode_str(encoded).decode_utf8().ok()?.into_owned();
    let subscription = Url::parse(&url).ok()?;
    if !matches!(subscription.scheme(), "http" | "https") {
        return None;
    }
    let host = subscription.host_str()?.to_string();
    let name = link.query_pairs().find(|(key, _)| key == "name").map(|(_, v)| v.trim().to_string());
    Some(ImportRequest { url, name: name.filter(|n| !n.is_empty()).unwrap_or(host) })
}
