//! Подписки: загрузка по ссылке, разбор трёх форматов и заголовков ответа.

mod device;
pub(crate) use device::output;
mod headers;
mod parse;

pub use device::{DeviceIdentity, parse_mac_model, parse_os_version, resolve_hwid, windows_model};
pub use headers::{parse_meta, parse_userinfo};
pub use parse::{parse_share_link, parse_subscription};

use std::{collections::BTreeMap, time::Duration};

use crate::message::Msg;
use crate::models::{NodeConfig, SubscriptionInfo, SubscriptionMeta};

#[derive(Debug)]
pub struct SubscriptionError(pub Msg);

impl std::fmt::Display for SubscriptionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl std::error::Error for SubscriptionError {}

impl From<reqwest::Error> for SubscriptionError {
    fn from(e: reqwest::Error) -> Self {
        // Ссылка подписки содержит личный токен — в текст ошибки он не должен попасть.
        let e = e.without_url();
        // Сама reqwest говорит только «error sending request»: причина глубже.
        let mut text = e.to_string();
        let mut source = std::error::Error::source(&e);
        while let Some(cause) = source {
            text = format!("{text}: {cause}");
            source = cause.source();
        }
        Self(Msg::new("rawError").arg("error", text))
    }
}

#[derive(Debug, Clone)]
pub struct LoadResult {
    pub nodes: Vec<NodeConfig>,
    pub info: Option<SubscriptionInfo>,
    pub meta: Option<SubscriptionMeta>,
}

/// Панели (Remnawave и др.) выбирают формат ответа по началу User-Agent: с этим
/// приходит Xray JSON с полными outbound'ами, с другими — share-ссылки без
/// VLESS-шифрования и finalmask, и Xray-ноды перестают работать.
const USER_AGENT: &str = "v2rayNG/1.8.0";
const MAX_REDIRECTS: usize = 10;

/// Не-HTTP ввод (вставленные ссылки, base64) разбирается как само содержимое.
pub async fn load_subscription(url: &str, device: &DeviceIdentity) -> Result<LoadResult, SubscriptionError> {
    let parsed = url::Url::parse(url.trim()).ok();
    let (body, headers) = match parsed {
        Some(u) if matches!(u.scheme(), "http" | "https") => fetch(u, device).await?,
        _ => (url.to_string(), BTreeMap::new()),
    };
    Ok(LoadResult {
        nodes: parse_subscription(&body)?,
        info: headers.get("subscription-userinfo").and_then(|v| parse_userinfo(v)),
        meta: parse_meta(&headers),
    })
}

/// Редиректы ведём вручную: анти-бот прослойки ставят cookie и редиректят на
/// тот же URL, поэтому cookie копятся между запросами.
async fn fetch(
    mut url: url::Url,
    device: &DeviceIdentity,
) -> Result<(String, BTreeMap<String, String>), SubscriptionError> {
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(30))
        .build()?;
    let mut cookies = BTreeMap::new();
    for _ in 0..=MAX_REDIRECTS {
        let mut request = client.get(url.clone()).header("User-Agent", USER_AGENT);
        for (name, value) in device.headers() {
            request = request.header(name, value);
        }
        if !cookies.is_empty() {
            let line: Vec<String> = cookies.iter().map(|(k, v)| format!("{k}={v}")).collect();
            request = request.header("Cookie", line.join("; "));
        }
        let response = request.send().await?;
        let status = response.status().as_u16();
        let location = response.headers().get("location").and_then(|v| v.to_str().ok()).map(str::to_string);
        if let (301 | 302 | 303 | 307 | 308, Some(location)) = (status, location) {
            for cookie in response.headers().get_all("set-cookie") {
                let pair = String::from_utf8_lossy(cookie.as_bytes()).split(';').next().unwrap_or("").to_string();
                if let Some((name, value)) = pair.split_once('=') {
                    cookies.insert(name.trim().to_string(), value.trim().to_string());
                }
            }
            url = url.join(&location).map_err(|e| SubscriptionError(Msg::new("rawError").arg("error", e)))?;
            continue;
        }
        if status != 200 {
            return Err(SubscriptionError(Msg::new("rawError").arg("error", format!("HTTP {status}"))));
        }
        let headers = response
            .headers()
            .iter()
            .map(|(k, v)| (k.to_string(), String::from_utf8_lossy(v.as_bytes()).into_owned()))
            .collect();
        return Ok((response.text().await?, headers));
    }
    Err(SubscriptionError(Msg::new("tooManyRedirects")))
}
