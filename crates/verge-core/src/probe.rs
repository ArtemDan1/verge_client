//! Замер HTTP-запросом — проверка, есть ли интернет через прокси.

use std::time::{Duration, Instant};

use reqwest::{Client, ClientBuilder, Proxy};

/// Клиент через локальный прокси движка; `None` — строго напрямую.
pub(crate) fn through(builder: ClientBuilder, proxy_port: Option<u16>) -> reqwest::Result<Client> {
    match proxy_port {
        Some(port) => builder.proxy(Proxy::all(format!("http://127.0.0.1:{port}"))?),
        None => builder.no_proxy(),
    }
    .build()
}

pub async fn http_latency(url: &str, proxy_port: Option<u16>, timeout: Duration) -> Option<u64> {
    let client = through(Client::builder().timeout(timeout), proxy_port).ok()?;
    let start = Instant::now();
    let response = client.get(url).send().await.ok()?;
    (response.status().as_u16() < 400).then(|| start.elapsed().as_millis() as u64)
}
