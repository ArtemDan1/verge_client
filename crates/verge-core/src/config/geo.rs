//! Вшитые geo-наборы (.srs).

use std::{fs, io, path::Path, path::PathBuf};

macro_rules! set {
    ($tag:literal) => {
        ($tag, include_bytes!(concat!("../../../../assets/rule-sets/", $tag, ".srs")))
    };
}

/// Теги сверены с релиз-ветками SagerNet/sing-geosite и sing-geoip.
const CATALOG: [(&str, &[u8]); 16] = [
    set!("geosite-category-ru"),
    set!("geoip-ru"),
    set!("geosite-category-ads-all"),
    set!("geosite-private"),
    set!("geosite-google"),
    set!("geosite-telegram"),
    set!("geosite-youtube"),
    set!("geosite-netflix"),
    set!("geosite-openai"),
    set!("geosite-spotify"),
    set!("geosite-meta"),
    set!("geosite-twitter"),
    set!("geosite-discord"),
    set!("geosite-category-porn"),
    set!("geoip-cn"),
    set!("geosite-cn"),
];

pub(super) fn tags() -> impl Iterator<Item = &'static str> {
    CATALOG.iter().map(|(tag, _)| *tag)
}

pub(super) fn known(tag: &str) -> bool {
    CATALOG.iter().any(|(t, _)| *t == tag)
}

/// Откуда sing-box качает набор, если локальной папки нет.
pub(super) fn url(tag: &str) -> String {
    let repo = if tag.starts_with("geoip-") { "sing-geoip" } else { "sing-geosite" };
    format!("https://raw.githubusercontent.com/SagerNet/{repo}/rule-set/{tag}.srs")
}

/// Кладёт недостающие наборы в `data_dir/rule-sets`. Существующие не трогает —
/// их может обновлять автообновление.
pub fn install_geo_assets(data_dir: &Path) -> io::Result<PathBuf> {
    let dir = data_dir.join("rule-sets");
    fs::create_dir_all(&dir)?;
    for (tag, bytes) in CATALOG {
        let file = dir.join(format!("{tag}.srs"));
        if !file.exists() {
            fs::write(file, bytes)?;
        }
    }
    Ok(dir)
}
