//! Всё состояние — один `state.json`.

use std::{fs, io, path::Path};

use crate::models::PersistedState;

fn sibling(path: &Path, suffix: &str) -> std::path::PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

/// Нет файла — состояние по умолчанию. Нечитаемый файл откладывается в
/// `.broken`: иначе первое же сохранение затёрло бы профили пустым состоянием.
pub fn load_state(path: &Path) -> io::Result<PersistedState> {
    let text = match fs::read(path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Default::default()),
        Err(e) => return Err(e),
    };
    match serde_json::from_slice(&text) {
        Ok(state) => Ok(state),
        Err(_) => {
            fs::rename(path, sibling(path, ".broken"))?;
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
