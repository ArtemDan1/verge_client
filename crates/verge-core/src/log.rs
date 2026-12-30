//! Разбор строк лога: время, уровень, подсистема и текст.

use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;

use crate::message::Msg;

/// Кто написал строку — для фильтра: смешанный поток иначе нечитаем.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LogOrigin {
    #[default]
    App,
    Singbox,
    Xray,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LogLevel {
    Trace,
    Debug,
    #[default]
    Info,
    Warn,
    Error,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct LogEntry {
    /// Порядковый номер в буфере.
    pub id: u64,
    /// «ЧЧ:ММ:СС» из самой строки; без него окно покажет время получения.
    pub time: Option<String>,
    /// Миллисекунды с начала эпохи.
    pub received: i64,
    pub level: LogLevel,
    pub origin: LogOrigin,
    /// Подсистема sing-box (`router`, `dns`, `inbound/tun`…), если видна.
    pub source: Option<String>,
    pub message: String,
    /// Сообщение самого приложения: переводит окно, `message` тогда пуст.
    pub msg: Option<Msg>,
}

/// Отрезает слово, за которым есть пробел, если оно подходит.
fn take<'a>(line: &'a str, fits: impl Fn(&str) -> bool) -> Option<(&'a str, &'a str)> {
    let line = line.trim_start();
    let (word, rest) = line.split_once(char::is_whitespace)?;
    fits(word).then(|| (word, rest.trim_start()))
}

/// Совпадает ли начало с образцом: `0` — любая цифра, остальное буквально.
fn shaped(word: &str, shape: &str) -> bool {
    word.len() == shape.len()
        && word.bytes().zip(shape.bytes()).all(|(c, s)| if s == b'0' { c.is_ascii_digit() } else { c == s })
}

fn is_clock(word: &str) -> bool {
    let (clock, fraction) = word.split_once('.').unwrap_or((word, "0"));
    shaped(clock, "00:00:00") && !fraction.is_empty() && fraction.bytes().all(|c| c.is_ascii_digit())
}

fn level_of(word: &str) -> Option<LogLevel> {
    Some(match word.to_ascii_uppercase().as_str() {
        "TRACE" => LogLevel::Trace,
        "DEBUG" => LogLevel::Debug,
        "INFO" => LogLevel::Info,
        "WARN" | "WARNING" => LogLevel::Warn,
        "ERROR" | "FATAL" | "PANIC" => LogLevel::Error,
        _ => return None,
    })
}

/// Уровень по тексту: наши сообщения и паники Go отдельного слова не несут.
fn guess_level(text: &str) -> LogLevel {
    let text = text.to_lowercase();
    if ["error", "fatal", "panic", "failed"].iter().any(|w| text.contains(w)) {
        LogLevel::Error
    } else if text.contains("warn") {
        LogLevel::Warn
    } else {
        LogLevel::Info
    }
}

fn split_source(line: &str) -> Option<(&str, &str)> {
    let (source, rest) = line.split_once(':')?;
    let valid = (1..=40).contains(&source.len())
        && source.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"_./[]-".contains(&c))
        && rest.starts_with(char::is_whitespace);
    valid.then(|| (source, rest.trim_start()))
}

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

impl LogEntry {
    pub fn parse(raw: &str, origin: LogOrigin) -> Self {
        let line = raw.replace('\r', "");
        let line = line.trim_end();
        let mut rest = line;
        let zone = |w: &str| w.len() == 5 && (w.starts_with('+') || w.starts_with('-')) && shaped(&w[1..], "0000");
        if let Some((_, after)) = take(rest, zone) {
            rest = after;
        }
        if let Some((_, after)) = take(rest, |w| shaped(w, "0000-00-00")) {
            rest = after;
        }
        let mut time = None;
        if let Some((clock, after)) = take(rest, is_clock) {
            time = Some(clock[..8].to_string());
            rest = after;
        }
        let mut level = None;
        if let Some((word, after)) = take(rest, |w| level_of(w).is_some()) {
            level = level_of(word);
            rest = after;
        }
        let level = level.unwrap_or_else(|| guess_level(rest));
        let mut source = None;
        if let Some((found, after)) = split_source(rest) {
            source = Some(found.to_string());
            rest = after;
        }
        let message = if rest.is_empty() { line } else { rest }.to_string();
        Self { time, received: now(), level, origin, source, message, ..Default::default() }
    }

    /// Строка лога от самого приложения.
    pub fn app(msg: Msg) -> Self {
        // Сырой текст несёт смысл в себе, у остальных — в имени ключа.
        let text = match msg.args.get("error") {
            Some(error) if msg.key == "rawError" => error,
            _ => msg.key,
        };
        Self { received: now(), level: guess_level(text), msg: Some(msg), ..Default::default() }
    }
}
