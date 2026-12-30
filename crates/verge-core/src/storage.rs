//! Всё состояние — один `state.json`.

use std::path::{Path, PathBuf};
use std::{fs, io};

use serde::Deserialize;
use serde_json::Value;

use crate::models::{NodeConfig, PersistedState};

fn sibling(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

/// Разбор `state.json`. Нода, которую нельзя прочитать (Dart не ограничивает,
/// например, порт), пропускается, а не уносит с собой все профили.
pub fn parse_state(text: &[u8]) -> Option<PersistedState> {
    if let Ok(state) = serde_json::from_slice(text) {
        return Some(state);
    }
    let mut json: Value = serde_json::from_slice(text).ok()?;
    for profile in json.get_mut("profiles")?.as_array_mut()? {
        let selected = profile["selectedNodeIndex"].as_u64();
        let Some(nodes) = profile.get_mut("nodes").and_then(Value::as_array_mut) else { continue };
        let mut kept = Vec::new();
        let mut moved = None;
        for (index, node) in std::mem::take(nodes).into_iter().enumerate() {
            if NodeConfig::deserialize(&node).is_err() {
                continue;
            }
            if selected == Some(index as u64) {
                moved = Some(kept.len());
            }
            kept.push(node);
        }
        *nodes = kept;
        profile["selectedNodeIndex"] = moved.into();
    }
    serde_json::from_value(json).ok()
}

/// Первое свободное из `.broken`, `.broken.1`, …: прежнюю копию не затираем.
fn backup_path(path: &Path) -> PathBuf {
    let mut backup = sibling(path, ".broken");
    let mut index = 1;
    while backup.exists() {
        backup = sibling(path, &format!(".broken.{index}"));
        index += 1;
    }
    backup
}

/// Нет файла — состояние по умолчанию. Нечитаемый файл откладывается в
/// `.broken`: иначе первое же сохранение затёрло бы профили пустым состоянием.
pub fn load_state(path: &Path) -> io::Result<PersistedState> {
    let text = match fs::read(path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Default::default()),
        Err(e) => return Err(e),
    };
    match parse_state(&text) {
        Some(state) => Ok(state),
        None => {
            fs::rename(path, backup_path(path))?;
            Ok(Default::default())
        }
    }
}

/// Запись через временный файл и rename — атомарная замена.
pub fn save_state(path: &Path, state: &PersistedState) -> io::Result<()> {
    let tmp = sibling(path, ".tmp");
    fs::write(&tmp, serde_json::to_vec(state)?)?;
    fs::rename(tmp, path)
}
