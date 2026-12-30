use std::path::{Path, PathBuf};

use serde_json::Value;

fn sources(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, found);
        } else if path.extension().is_some_and(|e| e == "rs") {
            found.push(path);
        }
    }
}

/// Ключ без перевода окно показало бы как есть.
#[test]
fn every_message_key_exists_in_arb() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    sources(&root.join("crates/verge-core/src"), &mut files);
    sources(&root.join("app/src-tauri/src"), &mut files);
    let keys: Vec<String> = files
        .iter()
        .flat_map(|path| {
            let text = std::fs::read_to_string(path).unwrap();
            text.split("Msg::new(\"")
                .skip(1)
                .map(|rest| rest.split('"').next().unwrap().to_string())
                .collect::<Vec<_>>()
        })
        .collect();
    assert!(keys.len() > 10, "сообщения не нашлись: {keys:?}");

    for language in ["ar", "de", "en", "es", "fa", "fr", "pt", "ru", "tr", "zh"] {
        let text = std::fs::read_to_string(root.join(format!("lib/l10n/app_{language}.arb"))).unwrap();
        let arb: Value = serde_json::from_str(&text).unwrap();
        for key in &keys {
            assert!(arb.get(key).is_some(), "в app_{language}.arb нет ключа {key}");
        }
    }
}
