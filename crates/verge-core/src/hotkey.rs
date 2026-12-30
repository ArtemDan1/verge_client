//! Глобальное сочетание клавиш: `ctrl+alt+shift+meta+V`. Клавиша физическая —
//! на русской раскладке это то же сочетание; `meta` — Cmd или Win.

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hotkey {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub meta: bool,
    /// `A`–`Z`, `0`–`9`, `F1`–`F12` или `Space`.
    pub key: String,
}

fn function_key(key: &str) -> bool {
    key.strip_prefix('F').is_some_and(|n| n.parse().is_ok_and(|n: u8| (1..=12).contains(&n)))
}

impl Hotkey {
    pub fn parse(value: &str) -> Option<Self> {
        let mut parts: Vec<&str> = value.split('+').map(str::trim).collect();
        let key = parts.pop().filter(|_| !parts.is_empty())?;
        let single = key.len() == 1 && key.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit());
        if !(single || function_key(key) || key == "Space") {
            return None;
        }
        let mut hotkey = Self { ctrl: false, alt: false, shift: false, meta: false, key: key.to_string() };
        for part in parts {
            match part.to_ascii_lowercase().as_str() {
                "ctrl" => hotkey.ctrl = true,
                "alt" => hotkey.alt = true,
                "shift" => hotkey.shift = true,
                "meta" => hotkey.meta = true,
                _ => return None,
            }
        }
        // Без Ctrl/Alt/Cmd перехватывался бы обычный ввод во всех приложениях;
        // F-клавиши для набора не нужны.
        (hotkey.ctrl || hotkey.alt || hotkey.meta || function_key(key)).then_some(hotkey)
    }

    fn join(&self, meta: &str) -> String {
        let mods = [(self.ctrl, "ctrl"), (self.alt, "alt"), (self.shift, "shift"), (self.meta, meta)];
        let mut parts: Vec<&str> = mods.iter().filter(|(on, _)| *on).map(|(_, name)| *name).collect();
        parts.push(&self.key);
        parts.join("+")
    }

    /// Запись для регистрации в системе.
    pub fn accelerator(&self) -> String {
        self.join("super")
    }
}

impl fmt::Display for Hotkey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.join("meta"))
    }
}
